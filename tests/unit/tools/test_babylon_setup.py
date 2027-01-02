"""Only a verified Debian package can reach authorization or change setup choices."""

from __future__ import annotations

import json
import os
import shutil
import stat
import subprocess
import zipfile
from pathlib import Path

import pytest
from tools.release import babylon_setup as setup
from tools.release import package_setup
from tools.release import setup_preferences as prefs
from tools.release.package_linux import BINARIES


def test_invalid_preferences_can_be_replaced_only_after_confirmation(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setenv("XDG_CONFIG_HOME", str(tmp_path))
    target = tmp_path / "babylon/setup.json"
    target.parent.mkdir()
    target.write_text("not JSON")
    initial, warning = setup.initial_choices()
    assert initial == prefs.Preferences(False, False, False)
    assert "replace" in warning
    assert target.read_text() == "not JSON"


def test_preferences_are_strict_private_and_do_not_touch_saves(tmp_path: Path) -> None:
    env = {"XDG_CONFIG_HOME": str(tmp_path)}
    assert prefs.load(env) is None
    chosen = prefs.Preferences(False, True, False)
    prefs.save(env, chosen)
    path = tmp_path / "babylon/setup.json"
    assert json.loads(path.read_text()) == {
        "version": 1,
        "narration": False,
        "city_pd": True,
        "sound": False,
    }
    assert stat.S_IMODE(path.stat().st_mode) == 0o600
    assert prefs.load(env) == chosen
    assert prefs.location({"XDG_CONFIG_HOME": "relative", "HOME": str(tmp_path)}) == (
        tmp_path / ".config/babylon/setup.json"
    )
    for bad in (
        "{}",
        "null",
        "[true]",
        "{",
        '{"version":1,"narration":false,"city_pd":0,"sound":true}',
        '{"version":2,"narration":false,"city_pd":false,"sound":true}',
        '{"version":true,"narration":false,"city_pd":false,"sound":true}',
        '{"version":1,"narration":true,"city_pd":false,"sound":true,"other":1}',
        '{"version":1,"narration":true,"city_pd":false,"sound":true,"sound":false}',
    ):
        path.write_text(bad)
        with pytest.raises(ValueError):
            prefs.load(env)
        assert path.read_text() == bad


@pytest.fixture
def deb(tmp_path: Path) -> Path:
    # Exercise dpkg-deb against a tiny real package. No test invokes apt or privileged helpers.
    tree = tmp_path / "staging"
    control = tree / "DEBIAN"
    control.mkdir(parents=True)
    # dpkg-deb requires 0755–0775 even when the runner creates private files by default.
    control.chmod(0o755)
    (tree / "DEBIAN/control").write_text(
        "Package: babylon\nVersion: 0.6.0\nArchitecture: amd64\n"
        "Description: setup fixture\nMaintainer: Babylon <test@example.org>\n"
    )
    (tree / "DEBIAN/md5sums").write_text(
        "0123456789abcdef0123456789abcdef  usr/lib/babylon/fixture\n"
    )
    package = tmp_path / "babylon_0.6.0_amd64.deb"
    subprocess.run(["/usr/bin/dpkg-deb", "--build", str(tree), str(package)], check=True)
    package.with_suffix(".deb.sha256").write_text(f"{setup.digest(package)}  {package.name}\n")
    return package


def test_bundle_binds_the_package_and_all_five_sounds(deb: Path, tmp_path: Path) -> None:
    assets = tmp_path / "sounds"
    assets.mkdir()
    for name in ("wizard", "forward", "back", "disk", "complete"):
        (assets / f"{name}.ogg").write_bytes(b"OggS" + name.encode())
    app = package_setup.build(deb, assets)
    assert app.name == "babylon-setup-0.6.0.pyz"
    assert app.with_suffix(".pyz.sha256").read_text() == f"{setup.digest(app)}  {app.name}\n"
    for path in (app, Path(setup.__file__)):
        result = subprocess.run(
            ["/usr/bin/python3", "-I", "-B", str(path), "--help"],
            cwd=tmp_path,
            check=True,
            capture_output=True,
            text=True,
        )
        assert "--configure" in result.stdout and "--preview" in result.stdout
    with zipfile.ZipFile(app) as z:
        assert setup.digest(deb).encode() in z.read("__main__.py")
        assert z.read("assets/setup/wizard.ogg") == b"OggSwizard"
        assert len([p for p in z.namelist() if p.endswith(".ogg")]) == 5
        assert all(not p.endswith(".deb") for p in z.namelist())
    with pytest.raises(ValueError):
        package_setup.build(deb, assets)
    changed = tmp_path / "other" / deb.name
    changed.parent.mkdir()
    shutil.copy(deb, changed)
    changed.with_suffix(".deb.sha256").write_text("0" * 64 + f"  {deb.name}\n")
    with pytest.raises(ValueError, match="checksum"):
        package_setup.build(changed, assets)


def test_changed_or_substituted_package_never_requests_authorization(
    deb: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(os, "getuid", lambda: 1000)
    monkeypatch.setattr(os, "geteuid", lambda: 1000)
    monkeypatch.setattr(setup, "authorize", lambda _p: pytest.fail("unexpected operation"))
    package = setup.Package(deb, "0.6.0", setup.digest(deb))
    renamed = deb.rename(deb.with_suffix(".original"))
    deb.symlink_to(renamed)
    with pytest.raises((ValueError, OSError)):
        setup.install(package, lambda _s: None)
    deb.unlink()
    shutil.copy(renamed, deb)
    deb.write_bytes(deb.read_bytes() + b"!")
    with pytest.raises(ValueError, match="checksum"):
        setup.install(package, lambda _s: None)
    other = deb.parent / "babylon_0.6.1_amd64.deb"
    shutil.copy(renamed, other)
    with pytest.raises(ValueError, match="identity"):
        setup.install(setup.Package(other, "0.6.1", setup.digest(other)), lambda _s: None)


def _installed_programs(deb: Path, monkeypatch: pytest.MonkeyPatch, fault: str) -> None:
    prefix = deb.parent / "usr"
    monkeypatch.setattr(setup, "SYSTEM_PREFIX", prefix)
    installed = prefix / "lib/babylon"
    (installed / "bin").mkdir(parents=True)
    for name in ("babylon", *(f"bin/{binary}" for binary in BINARIES)):
        program = installed / name
        program.touch(mode=0o755)
    command = prefix / "bin/babylon"
    command.parent.mkdir()
    if fault != "same-missing-link":
        target = "bin/babylon-client" if fault == "same-wrong-link" else "babylon"
        command.symlink_to(f"../lib/babylon/{target}")
    if fault == "same-launcher-mode":
        (installed / "babylon").chmod(0o644)
    if fault == "same-client-mode":
        (installed / "bin/babylon-client").chmod(0o644)


@pytest.mark.parametrize(
    "fault",
    [
        "none",
        "cancel",
        "changed",
        "version",
        "inventory",
        "file",
        "same",
        "same-damaged",
        "same-missing-link",
        "same-wrong-link",
        "same-launcher-mode",
        "same-client-mode",
        "query",
    ],
)
def test_only_apt_is_authorized_and_the_result_must_match(
    deb: Path, monkeypatch: pytest.MonkeyPatch, fault: str
) -> None:
    package = setup.Package(deb, "0.6.0", setup.digest(deb))
    monkeypatch.setattr(os, "getuid", lambda: 1000)
    monkeypatch.setattr(os, "geteuid", lambda: 1000)
    monkeypatch.setenv("APT_CONFIG", "/untrusted")
    _installed_programs(deb, monkeypatch, fault)
    real_run = subprocess.run
    authorized: list[Path] = []
    stages: list[str] = []

    def run(args: list[str], **kwargs: object) -> subprocess.CompletedProcess[bytes]:
        assert kwargs["env"] == {"PATH": "/usr/sbin:/usr/bin:/sbin:/bin", "LC_ALL": "C"}
        assert kwargs["cwd"] == "/"
        assert kwargs["stdin"] == subprocess.DEVNULL
        if args[0] == "/usr/bin/dpkg-deb":
            assert kwargs["capture_output"] is True
            assert kwargs["timeout"] == 300 and kwargs["check"] is False
            return real_run(
                args,
                stdin=subprocess.DEVNULL,
                capture_output=True,
                env=setup.SYSTEM_ENV,
                cwd="/",
                timeout=300,
                check=False,
            )
        if args[0] == "/usr/bin/dpkg-query" and args[1] == "--show" and not authorized:
            if fault == "query":
                return subprocess.CompletedProcess(args, 2, stdout=b"")
            if fault.startswith("same"):
                return subprocess.CompletedProcess(
                    args, 0, stdout=b"install ok installed\tbabylon\t0.6.0\tamd64\n"
                )
            return subprocess.CompletedProcess(args, 1, stdout=b"")
        if args[0] == "/usr/bin/pkexec":
            assert not fault.startswith("same") and fault != "query"
            assert list(args[:-1]) == [
                "/usr/bin/pkexec",
                "--disable-internal-agent",
                "/usr/bin/apt-get",
                "--yes",
                "--no-remove",
                "install",
            ]
            staged = Path(args[-1])
            assert staged.name == deb.name
            assert staged != deb and staged.is_absolute() and not staged.is_symlink()
            assert stat.S_IMODE(staged.parent.stat().st_mode) == 0o700
            assert stat.S_IMODE(staged.stat().st_mode) == 0o400
            authorized.append(staged)
            # A download folder replacement while the system prompt is open cannot change apt's input.
            deb.write_bytes(b"swapped")
            assert setup.digest(staged) == package.sha256
            if fault == "changed":
                staged.chmod(0o600)
                staged.write_bytes(b"changed")
            return subprocess.CompletedProcess(args, 126 if fault == "cancel" else 0)
        assert (authorized or fault.startswith("same")) and fault != "cancel"
        if args[0] == "/usr/bin/dpkg-query" and args[1] == "--show":
            out = b"install ok installed\tbabylon\t0.6.0\tamd64\n"
            if fault == "version":
                out = out.replace(b"0.6.0", b"0.6.1")
        elif list(args) == ["/usr/bin/dpkg-query", "--control-show", "babylon", "md5sums"]:
            out = (
                b"x"
                if fault == "inventory"
                else (deb.parent / "staging/DEBIAN/md5sums").read_bytes()
            )
        else:
            assert list(args) == ["/usr/bin/dpkg", "--verify", "babylon"]
            out = b"damaged" if fault in ("file", "same-damaged") else b""
        return subprocess.CompletedProcess(args, 0, stdout=out)

    monkeypatch.setattr(subprocess, "run", run)
    if fault in ("none", "same"):
        setup.install(package, stages.append)
        assert len(stages) == 3
        assert ("already installed" in stages[1]) == (fault == "same")
    else:
        with pytest.raises(ValueError):
            setup.install(package, stages.append)
    if fault.startswith("same") or fault == "query":
        assert not authorized
    else:
        assert len(authorized) == 1 and not authorized[0].exists()


def test_setup_refuses_a_root_desktop_even_before_reading_the_download(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    monkeypatch.setattr(os, "geteuid", lambda: 0)
    with pytest.raises(ValueError, match="regular desktop account"):
        setup.install(setup.Package(tmp_path / "unused", "0.6.0", ""), lambda _s: None)


def test_no_sound_device_is_required_and_the_opening_never_loops(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    cues = []

    def missing(args: list[str], **kwargs: object) -> None:
        assert args[0] == "/usr/bin/paplay"
        cues.append(Path(args[1]).stem)
        raise FileNotFoundError

    monkeypatch.setattr(subprocess, "Popen", missing)
    sounds = setup.Sounds(tmp_path)
    sounds.play("forward", False)
    assert not cues
    sounds = setup.Sounds(tmp_path)
    for name in ("forward", "back", "forward", "disk", "complete"):
        sounds.play(name, True)
    sounds.stop()
    assert cues == ["wizard", "back", "forward", "disk", "complete"]
