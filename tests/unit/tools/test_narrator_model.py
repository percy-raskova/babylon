"""Exercise the optional launcher helper without sockets, real downloads or a running model."""

from __future__ import annotations

import fcntl
import hashlib
import io
import os
import re
import select
import subprocess
import sys
import tarfile
import urllib.error
import urllib.request
from dataclasses import replace
from email.message import Message
from pathlib import Path
from typing import Any

import pytest
from tools import decision_model
from tools.release import narrator_model as narrator

BODY = b"GGUF" + bytes(range(256)) * 100


class Reply(io.BytesIO):
    def __init__(self, body: bytes, expected: int, offset: int = 0) -> None:
        super().__init__(body)
        self.status = 206 if offset else 200
        self.headers = {"Content-Length": str(expected - offset)}
        if offset:
            self.headers["Content-Range"] = f"bytes {offset}-{expected - 1}/{expected}"


def _archive() -> bytes:
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        entry = tarfile.TarInfo(f"{decision_model.SERVER_FOLDER}/llama-server")
        entry.size = 4
        entry.mode = 0o755
        tar.addfile(entry, io.BytesIO(b"stub"))
        library = tarfile.TarInfo(f"{decision_model.SERVER_FOLDER}/libstub.so.1")
        library.size = 3
        tar.addfile(library, io.BytesIO(b"lib"))
        link = tarfile.TarInfo(f"{decision_model.SERVER_FOLDER}/libstub.so")
        link.type = tarfile.SYMTYPE
        link.linkname = "libstub.so.1"
        tar.addfile(link)
    return buf.getvalue()


class Publisher:
    def __init__(self, monkeypatch: pytest.MonkeyPatch) -> None:
        self.calls: list[tuple[str, str | None]] = []
        self.responses: list[Reply | OSError] = []
        self.server = _archive()
        for module, name, body in (
            (narrator, "WEIGHTS", BODY),
            (decision_model, "SERVER", self.server),
        ):
            pin = replace(
                getattr(module, name), size=len(body), sha256=hashlib.sha256(body).hexdigest()
            )
            monkeypatch.setattr(module, name, pin)
        files = {
            "llama-server": (4, hashlib.sha256(b"stub").hexdigest()),
            "libstub.so.1": (3, hashlib.sha256(b"lib").hexdigest()),
        }
        links = {"libstub.so": "libstub.so.1"}
        monkeypatch.setattr(decision_model, "_server_manifest", lambda: (files, links))
        monkeypatch.setattr(narrator, "_open", self)
        monkeypatch.setattr(narrator, "RETRY_SECONDS", 0)

    def __call__(self, request: urllib.request.Request, *, timeout: float) -> Reply:
        assert 0 < timeout <= decision_model.STALL_SECONDS
        address, offset = request.full_url, request.get_header("Range")
        self.calls.append((address, offset))
        if address in {
            decision_model.SERVER.url,
            decision_model.SERVER.copy(decision_model.COPIES),
        }:
            return Reply(self.server, len(self.server))
        assert address in {narrator.WEIGHTS.url, narrator.WEIGHTS.copy(decision_model.COPIES)}
        if self.responses:
            reply = self.responses.pop(0)
            if isinstance(reply, OSError):
                raise reply
            return reply
        return Reply(BODY, len(BODY))


@pytest.fixture
def publisher(monkeypatch: pytest.MonkeyPatch) -> Publisher:
    return Publisher(monkeypatch)


def _run(home: Path, **flags: str) -> int:
    return narrator.prepare({"HOME": str(home), **flags}, lambda: True)


def _folder(home: Path) -> Path:
    return home / ".local/share/babylon/models"


@pytest.mark.parametrize("damage", ["weights", "server", "library", "server_link", "none"])
def test_city_pd_rechecks_its_own_weights_and_the_shared_runtime_offline(
    tmp_path: Path, publisher: Publisher, monkeypatch: pytest.MonkeyPatch, damage: str
) -> None:
    from tools import run_observer_session as launcher

    assert _run(tmp_path) == 0
    publisher.calls.clear()
    files = decision_model.DecisionModel.under(_folder(tmp_path))
    files.weights.write_bytes(b"police")
    monkeypatch.setattr(
        decision_model,
        "WEIGHTS",
        replace(decision_model.WEIGHTS, size=6, sha256=hashlib.sha256(b"police").hexdigest()),
    )
    if damage == "weights":
        files.weights.write_bytes(b"broken")
    elif damage == "server":
        files.server.write_bytes(b"fake")
    elif damage == "library":
        (files.server.parent / "libstub.so.1").write_bytes(b"bad")
    elif damage == "server_link":
        files.server.rename(tmp_path / "moved")
        files.server.symlink_to(tmp_path / "moved")
    settings = {"XDG_DATA_HOME": str(tmp_path / ".local/share"), "BABYLON_OFFLINE": "1"}
    if damage == "none":
        assert launcher.prepare_decision_model(settings, required=True) is True
    else:
        assert launcher.prepare_decision_model(settings, required=False) is False
        with pytest.raises(launcher.ObserverLaunchError, match="decision model is not ready"):
            launcher.prepare_decision_model(settings, required=True)
    assert not publisher.calls


def test_a_second_installer_cannot_replace_the_other_lanes_files(
    tmp_path: Path, publisher: Publisher, monkeypatch: pytest.MonkeyPatch
) -> None:
    folder = _folder(tmp_path)
    folder.mkdir(parents=True)
    monkeypatch.setattr(decision_model, "fetch", lambda *_: pytest.fail("concurrent download"))
    fd = os.open(folder, os.O_DIRECTORY)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX)
        assert _run(tmp_path) == 2
        with pytest.raises(decision_model.DecisionModelError, match="already"):
            decision_model.install(folder, io.StringIO())
    finally:
        os.close(fd)
    assert not publisher.calls
    assert not list(folder.iterdir())


def test_pin_and_download_paths_are_immutable() -> None:
    assert re.fullmatch(
        r"https://huggingface\.co/LiquidAI/LFM3-1\.7B-GGUF/resolve/[a-f0-9]{40}/LFM3-1\.7B-Q4_K_M\.gguf",
        narrator.WEIGHTS.url,
    )
    assert re.fullmatch(r"[a-f0-9]{64}", narrator.WEIGHTS.sha256)
    assert narrator.WEIGHTS.size > 0
    assert narrator.WEIGHTS.url.rsplit("/", 1)[1] == narrator.FILENAME


def test_off_and_offline_do_not_even_open_the_models_directory(
    tmp_path: Path, publisher: Publisher
) -> None:
    assert narrator.prepare({"HOME": str(tmp_path)}, lambda: False) == 2
    assert _run(tmp_path, BABYLON_NO_MODELS="1") == 2
    assert _run(tmp_path, BABYLON_OFFLINE="1") == 2
    assert _run(tmp_path, HF_HUB_OFFLINE="Yes") == 2
    assert not publisher.calls
    assert not list(tmp_path.iterdir())


def test_narrator_alone_installs_checked_server_and_weights_once(
    tmp_path: Path, publisher: Publisher
) -> None:
    data = tmp_path / "XDG data"
    for _ in range(2):
        assert _run(tmp_path, XDG_DATA_HOME=str(data)) == 0
    folder = data / "babylon/models"
    assert (folder / narrator.FILENAME).read_bytes() == BODY
    paths = decision_model.DecisionModel.under(folder)
    assert paths.server.read_bytes() == b"stub" and os.access(paths.server, os.X_OK)
    assert not paths.weights.exists()
    assert publisher.calls == [(decision_model.SERVER.url, None), (narrator.WEIGHTS.url, None)]
    assert not list(folder.glob("*.part"))


def test_packaged_manifest_matches_the_server_pin() -> None:
    files, links = decision_model._server_manifest()
    assert {"llama-server", "libllama-server-impl.so", "libggml-vulkan.so"} <= files.keys()
    assert all(size > 0 and re.fullmatch(r"[a-f0-9]{64}", sha) for size, sha in files.values())
    assert files.keys().isdisjoint(links)
    for target in links.values():
        if target in links:
            target = links[target]
        assert target in files


@pytest.mark.parametrize("change", ["server", "library", "extra", "missing", "link", "hardlink"])
def test_installed_server_integrity_failure_never_fetches_or_replaces(
    tmp_path: Path, publisher: Publisher, change: str
) -> None:
    assert _run(tmp_path) == 0
    publisher.calls.clear()
    server = decision_model.DecisionModel.under(_folder(tmp_path)).server
    library = server.parent / "libstub.so.1"
    link = server.parent / "libstub.so"
    if change == "server":
        server.write_bytes(b"edit")
    elif change == "library":
        library.write_bytes(b"bad")
    elif change == "extra":
        (server.parent / "libggml-cpu-extra.so").write_bytes(b"extra")
    elif change == "missing":
        library.unlink()
    elif change == "link":
        link.unlink()
        link.symlink_to("llama-server")
    else:
        (tmp_path / "alias").hardlink_to(library)
    assert _run(tmp_path) == 1
    assert not publisher.calls
    assert server.read_bytes() == (b"edit" if change == "server" else b"stub")


def _refusal(code: int, url: str) -> urllib.error.HTTPError:
    return urllib.error.HTTPError(url, code, "refused", Message(), None)


@pytest.mark.parametrize("code", [404, 410])
def test_only_an_absent_publisher_file_can_resume_from_the_pinned_copy(
    tmp_path: Path, publisher: Publisher, code: int
) -> None:
    folder = _folder(tmp_path)
    folder.mkdir(parents=True)
    (folder / (narrator.FILENAME + ".part")).write_bytes(BODY[:97])
    publisher.responses = [_refusal(code, narrator.WEIGHTS.url), Reply(BODY[97:], len(BODY), 97)]
    assert _run(tmp_path) == 0
    assert publisher.calls[1:] == [
        (narrator.WEIGHTS.url, "bytes=97-"),
        (narrator.WEIGHTS.copy(decision_model.COPIES), "bytes=97-"),
    ]
    assert (folder / narrator.FILENAME).read_bytes() == BODY


@pytest.mark.parametrize("code", [401, 403, 408, 416, 429, 500, 503])
def test_other_refusals_never_change_the_source(
    tmp_path: Path, publisher: Publisher, code: int
) -> None:
    publisher.responses = [_refusal(code, narrator.WEIGHTS.url) for _ in range(narrator.ATTEMPTS)]
    assert _run(tmp_path) == 1
    assert {url for url, _ in publisher.calls[1:]} == {narrator.WEIGHTS.url}


def test_an_expired_redirect_does_not_establish_publisher_removal(
    tmp_path: Path, publisher: Publisher
) -> None:
    publisher.responses = [_refusal(404, "https://us.aws.cdn.hf.co/expired")]
    assert _run(tmp_path) == 1
    assert publisher.calls[1:] == [(narrator.WEIGHTS.url, None)]


def test_the_copy_needs_the_same_digest(tmp_path: Path, publisher: Publisher) -> None:
    publisher.responses = [_refusal(404, narrator.WEIGHTS.url), Reply(BODY[::-1], len(BODY))]
    assert _run(tmp_path) == 1
    assert publisher.calls[-1] == (narrator.WEIGHTS.copy(decision_model.COPIES), None)
    assert not (_folder(tmp_path) / narrator.FILENAME).exists()


def test_wrong_digest_never_reaches_the_final_name(tmp_path: Path, publisher: Publisher) -> None:
    publisher.responses = [Reply(BODY[::-1], len(BODY))]
    assert _run(tmp_path) == 1
    assert not (_folder(tmp_path) / narrator.FILENAME).exists()
    assert publisher.calls[1:] == [(narrator.WEIGHTS.url, None)]
    assert _run(tmp_path) == 0


def test_corrupt_server_archive_publishes_neither_file(
    tmp_path: Path, publisher: Publisher
) -> None:
    publisher.server = publisher.server[::-1]
    assert _run(tmp_path) == 1
    assert not (decision_model.DecisionModel.under(_folder(tmp_path)).server).exists()
    assert not (_folder(tmp_path) / narrator.FILENAME).exists()


def test_short_read_then_restart_resumes_verified_bytes(
    tmp_path: Path, publisher: Publisher
) -> None:
    publisher.responses = [Reply(BODY[:97], len(BODY)), TimeoutError(), TimeoutError()]
    assert _run(tmp_path) == 1
    assert not (_folder(tmp_path) / narrator.FILENAME).exists()
    assert len(publisher.calls) == 1 + narrator.ATTEMPTS
    publisher.responses = [Reply(BODY[97:], len(BODY), 97)]
    assert _run(tmp_path) == 0
    assert publisher.calls[-1] == (narrator.WEIGHTS.url, "bytes=97-")
    assert (_folder(tmp_path) / narrator.FILENAME).read_bytes() == BODY


@pytest.mark.parametrize("wrong", ["range", "length", "extra"])
def test_misleading_responses_cannot_publish(
    tmp_path: Path, publisher: Publisher, wrong: str
) -> None:
    reply = Reply(BODY, len(BODY))
    if wrong == "range":
        reply = Reply(BODY[2:], len(BODY), 2)
    elif wrong == "length":
        reply.headers["Content-Length"] = str(len(BODY) + 1)
    else:
        reply.write(BODY + b"!")
        reply.seek(0)
    publisher.responses = [reply]
    assert _run(tmp_path) == 1
    assert not (_folder(tmp_path) / narrator.FILENAME).exists()


def test_range_ignored_restarts_without_appending(tmp_path: Path, publisher: Publisher) -> None:
    publisher.responses = [Reply(BODY[:97], len(BODY)), Reply(BODY, len(BODY))]
    assert _run(tmp_path) == 0
    assert publisher.calls[-1] == (narrator.WEIGHTS.url, "bytes=97-")
    assert (_folder(tmp_path) / narrator.FILENAME).read_bytes() == BODY


@pytest.mark.parametrize("which", ["parent", "server", "part", "final", "hardlink", "fifo"])
def test_refuses_indirect_or_special_paths_without_network(
    tmp_path: Path, publisher: Publisher, which: str
) -> None:
    folder = _folder(tmp_path)
    victim = tmp_path / "other"
    victim.write_bytes(b"preserve")
    folder.mkdir(parents=True)
    part = folder / (narrator.FILENAME + ".part")
    if which == "parent":
        folder.rmdir()
        folder.symlink_to(tmp_path)
    elif which == "server":
        (folder / decision_model.SERVER_FOLDER).symlink_to(tmp_path)
    elif which == "part":
        part.symlink_to(victim)
    elif which == "final":
        (folder / narrator.FILENAME).symlink_to(victim)
    elif which == "hardlink":
        part.hardlink_to(victim)
    else:
        os.mkfifo(part)
    assert _run(tmp_path) == 1
    assert victim.read_bytes() == b"preserve"
    assert not publisher.calls


def test_no_transfer_with_unsafe_location_full_disk_or_other_launch(
    tmp_path: Path, publisher: Publisher, monkeypatch: pytest.MonkeyPatch
) -> None:
    assert _run(tmp_path, XDG_DATA_HOME="relative") == 1
    folder = _folder(tmp_path)
    folder.mkdir(parents=True)
    lock = os.open(folder, os.O_DIRECTORY)
    try:
        fcntl.flock(lock, fcntl.LOCK_EX)
        assert _run(tmp_path) == 2
    finally:
        os.close(lock)
    monkeypatch.setattr(decision_model, "SPARE_BYTES", 1 << 60)
    assert _run(tmp_path) == 1
    assert not publisher.calls


def test_setting_changed_while_receiving_blocks_publication(
    tmp_path: Path, publisher: Publisher
) -> None:
    wanted = True

    class SwitchOff(Reply):
        def read(self, *args: Any) -> bytes:
            nonlocal wanted
            wanted = False
            return super().read(*args)

    publisher.responses = [SwitchOff(BODY, len(BODY))]
    assert narrator.prepare({"HOME": str(tmp_path)}, lambda: wanted) == 2
    assert not (_folder(tmp_path) / narrator.FILENAME).exists()


@pytest.mark.parametrize(
    "url",
    [
        "http://huggingface.co/x",
        "file:///tmp/file",
        "https://bad.example/x",
        "https://bad.example@huggingface.co/path",
        "https://huggingface.co:8443/x",
    ],
)
def test_untrusted_redirect_is_refused_before_open(url: str) -> None:
    with pytest.raises(ValueError):
        narrator._check_url(url)


def test_corrupt_existing_model_is_never_activated_or_clobbered(
    tmp_path: Path, publisher: Publisher
) -> None:
    folder = _folder(tmp_path)
    folder.mkdir(parents=True)
    path = folder / narrator.FILENAME
    path.write_bytes(BODY[::-1])
    assert _run(tmp_path) == 1
    assert not publisher.calls
    assert path.read_bytes() == BODY[::-1]


def test_only_shared_server_is_missing(tmp_path: Path, publisher: Publisher) -> None:
    folder = _folder(tmp_path)
    folder.mkdir(parents=True)
    (folder / narrator.FILENAME).write_bytes(BODY)
    assert _run(tmp_path) == 0
    assert publisher.calls == [(decision_model.SERVER.url, None)]
    assert not list(folder.glob("*.part"))


@pytest.mark.parametrize("stop", ["setting", "terminate", "launcher"])
def test_player_can_stop_a_stalled_transfer(tmp_path: Path, stop: str) -> None:
    # The child signals its second read over a pipe. Only the real interruption
    # handlers can release it, even when setup is slow on a busy runner.
    folder = _folder(tmp_path)
    server = decision_model.DecisionModel.under(folder).server
    server.parent.mkdir(parents=True)
    server.write_bytes(b"server")
    server.chmod(0o700)
    partial = folder / (narrator.FILENAME + ".part")
    script = """
import hashlib, importlib, os, signal, sys, types
from pathlib import Path

sys.path.insert(0, sys.argv[1])
model = importlib.import_module("tools.release.narrator_model")
model.decision_model._server_manifest = lambda: ({"llama-server": (6, hashlib.sha256(b"server").hexdigest())}, {})
prefs = types.ModuleType("tools.release.setup_preferences")
prefs.load = lambda env: types.SimpleNamespace(narration=not Path("off").exists())
sys.modules[prefs.__name__] = prefs
class Stalled:
    status = 200
    headers = {}
    def __enter__(self):
        return self
    def __exit__(self, *_):
        return None
    def read(self, _count):
        if not hasattr(self, "sent"):
            self.sent = True
            return b"GGUF"
        print("waiting", flush=True)
        while True:
            signal.pause()
model._open = lambda *args, **kwargs: Stalled()
# Simulate reparenting, including during a blocked HTTP read.
parent = os.getppid()
os.getppid = lambda: 1 if Path("orphaned").exists() else parent
raise SystemExit(model.main())
"""
    child = subprocess.Popen(
        [
            sys.executable,
            "-I",
            "-B",
            "-c",
            script,
            str(Path(narrator.__file__).resolve().parents[2]),
        ],
        cwd=tmp_path,
        env={"HOME": str(tmp_path)},
        stdout=subprocess.PIPE,
    )
    assert child.stdout is not None
    try:
        readable, _, _ = select.select([child.stdout], [], [], 10)
        assert readable and child.stdout.readline() == b"waiting\n"
        if stop == "setting":
            (tmp_path / "off").touch()
        elif stop == "launcher":
            (tmp_path / "orphaned").touch()
        else:
            child.terminate()
        assert child.wait(timeout=3) == 2
        assert partial.read_bytes() == b"GGUF"
        assert not (folder / narrator.FILENAME).exists()
    finally:
        child.stdout.close()
        if child.poll() is None:
            child.kill()
            child.wait(timeout=3)
