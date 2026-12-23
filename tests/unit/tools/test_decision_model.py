"""City PD's decision model: fetched once, pinned by digest, and never a reason not to play."""

from __future__ import annotations

import hashlib
import io
import re
import tarfile
from pathlib import Path
from types import SimpleNamespace
from typing import Any

import pytest
from tools import decision_model as model


def _published(body: bytes) -> model.Download:
    return model.Download("a file", "https://example.invalid/file", len(body), _sha(body))


def _sha(body: bytes) -> str:
    return hashlib.sha256(body).hexdigest()


class Publisher:
    """A web server of one file, which can lose the line and can ignore a range."""

    def __init__(self, body: bytes, *, cut: int | None = None, ranges: bool = True) -> None:
        self.body, self.cut, self.ranges = body, cut, ranges
        self.asked: list[str | None] = []

    def __call__(self, request: Any, *, timeout: float) -> Any:
        assert timeout > 0
        wanted = request.get_header("Range")
        self.asked.append(wanted)
        start = int(wanted.removeprefix("bytes=").removesuffix("-")) if wanted else 0
        status = 206 if wanted and self.ranges else 200
        body = self.body[start:] if status == 206 else self.body
        if self.cut is not None:
            body, self.cut = body[: self.cut], None
        return _Reply(status, io.BytesIO(body))


class _Reply:
    def __init__(self, status: int, body: io.BytesIO) -> None:
        self.status, self.read = status, body.read

    def __enter__(self) -> _Reply:
        return self

    def __exit__(self, *_: object) -> None:
        return None


def test_a_cut_download_goes_on_from_where_it_stopped(tmp_path: Path) -> None:
    body = bytes(range(256)) * 40
    publisher = Publisher(body, cut=6_000)
    target = tmp_path / "weights"
    with pytest.raises(model.DecisionModelError, match="stopped at 6,000 bytes"):
        model.fetch(_published(body), target, io.StringIO(), opener=publisher)
    assert not target.exists()
    out = io.StringIO()
    model.fetch(_published(body), target, out, opener=publisher)
    assert publisher.asked == [None, "bytes=6000-"]
    assert target.read_bytes() == body
    assert list(tmp_path.iterdir()) == [target]
    assert "(100%)" in out.getvalue()


def test_a_publisher_without_ranges_sends_the_file_from_its_start(tmp_path: Path) -> None:
    body = b"model" * 900
    target = tmp_path / "weights"
    (tmp_path / "weights.part").write_bytes(body[:1_000])
    model.fetch(_published(body), target, io.StringIO(), opener=Publisher(body, ranges=False))
    assert target.read_bytes() == body


def test_another_file_of_the_same_size_is_refused_and_deleted(tmp_path: Path) -> None:
    body = b"the tested model"
    with pytest.raises(model.DecisionModelError, match="not the file that the game was tested"):
        model.fetch(
            _published(body), tmp_path / "weights", io.StringIO(), opener=Publisher(body[::-1])
        )
    assert list(tmp_path.iterdir()) == []


def _archive(path: Path) -> None:
    with tarfile.open(path, "w:gz") as tar:
        for name in ("llama-server", "libllama.so.1", "LICENSE", "llama-cli"):
            body = name.encode()
            member = tarfile.TarInfo(f"{model.SERVER_FOLDER}/{name}")
            member.size, member.mode = len(body), 0o755
            tar.addfile(member, io.BytesIO(body))


def test_the_program_brings_its_libraries_and_licence_and_nothing_else(tmp_path: Path) -> None:
    archive = tmp_path / "server.tar.gz"
    _archive(archive)
    model.unpack_server(archive, tmp_path)
    folder = tmp_path / model.SERVER_FOLDER
    assert {entry.name for entry in folder.iterdir()} == {
        "llama-server",
        "libllama.so.1",
        "LICENSE",
    }
    assert model.DecisionModel.under(tmp_path).server.stat().st_mode & 0o100


def test_a_failed_fetch_says_why_and_lets_the_game_open(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    def lost(*_: object, **__: object) -> None:
        raise model.DecisionModelError("the program did not arrive: no route to host")

    monkeypatch.setattr(model, "fetch", lost)
    out = io.StringIO()
    settings = {"XDG_CONFIG_HOME": str(tmp_path / "config")}
    assert model.prepare(tmp_path / "models", settings, out) is False
    words = " ".join(out.getvalue().split())
    assert "Playing without City PD's decision model: the program did not arrive" in words
    assert "$10 million a year" in words

    def skipped(*_: object, **__: object) -> None:
        raise KeyboardInterrupt

    monkeypatch.setattr(model, "fetch", skipped)
    assert model.prepare(tmp_path / "models", settings, out) is False


def test_a_full_disk_is_said_before_anything_is_fetched(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(model.shutil, "disk_usage", lambda _: SimpleNamespace(free=10**9))
    monkeypatch.setattr(model, "fetch", lambda *_: pytest.fail("fetched onto a full disk"))
    with pytest.raises(model.DecisionModelError, match=r"needs 2\.9 GB of free disk"):
        model.install(tmp_path, io.StringIO())


def test_a_player_who_turned_the_model_off_is_not_made_to_fetch_it(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    folder = tmp_path / "config/babylon"
    folder.mkdir(parents=True)
    environment = {"XDG_CONFIG_HOME": str(tmp_path / "config")}
    assert model.wanted(environment)
    (folder / "settings.toml").write_text("[decision_model]\nenabled = false\n", encoding="utf-8")
    assert not model.wanted(environment)
    monkeypatch.setattr(model, "install", lambda *_: pytest.fail("fetched a model turned off"))
    out = io.StringIO()
    assert model.prepare(tmp_path / "models", environment, out) is False
    assert out.getvalue() == ""


def test_the_pinned_weights_are_the_ones_the_live_checks_measure() -> None:
    assert re.search(r"/resolve/[0-9a-f]{40}/", model.WEIGHTS.url), "a branch changes its file"
    root = Path(model.__file__).resolve().parents[1]
    for check in ("live_server.rs", "live_lane.rs"):
        source = (root / "rust/crates/babylon-decision/tests" / check).read_text(encoding="utf-8")
        assert model.WEIGHTS.sha256 in source
        assert f"llama.cpp {model.SERVER_FOLDER.removeprefix('llama-')} " in source
