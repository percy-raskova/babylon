"""Behavior contracts for the virtual-display install check and run wrapper."""

from __future__ import annotations

import os
import subprocess
from pathlib import Path

import pytest

REPO_ROOT = Path(__file__).resolve().parents[3]
INSTALLER = REPO_ROOT / "tools" / "install_virtual_display.sh"
WRAPPER = REPO_ROOT / "tools" / "run_on_virtual_display.sh"


def _write_executable(path: Path, content: str) -> None:
    """Write one executable test double."""
    path.write_text(content)
    path.chmod(0o755)


def _fake_bin(tmp_path: Path) -> Path:
    fake_bin = tmp_path / "bin"
    fake_bin.mkdir()
    return fake_bin


def _env(fake_bin: Path, **extra: str) -> dict[str, str]:
    env = {
        "PATH": f"{fake_bin}:/usr/bin:/bin",
        "HOME": os.environ.get("HOME", "/tmp"),
        "TMPDIR": str(fake_bin.parent),
    }
    env.update(extra)
    return env


def _run(args: list[str], env: dict[str, str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run(args, env=env, capture_output=True, text=True, timeout=30, check=False)


@pytest.mark.parametrize(("missing", "expected_status"), [("", 0), ("scrot", 1)])
def test_check_reports_missing_packages_without_sudo(
    tmp_path: Path, missing: str, expected_status: int
) -> None:
    fake_bin = _fake_bin(tmp_path)
    sudo_log = tmp_path / "sudo.log"
    _write_executable(
        fake_bin / "dpkg-query",
        "#!/usr/bin/env bash\n"
        'package="${!#}"\n'
        'if [[ "$package" == "$FAKE_MISSING" ]]; then exit 1; fi\n'
        "printf installed\n",
    )
    _write_executable(fake_bin / "apt-get", "#!/usr/bin/env bash\nexit 0\n")
    _write_executable(fake_bin / "sudo", f'#!/usr/bin/env bash\necho "$*" >> {sudo_log}\n')

    result = _run([str(INSTALLER), "--check"], _env(fake_bin, FAKE_MISSING=missing))

    assert result.returncode == expected_status, result.stderr
    assert not sudo_log.exists()
    if missing:
        assert f"missing: {missing}" in result.stderr


def test_install_asks_apt_only_for_missing_packages(tmp_path: Path) -> None:
    fake_bin = _fake_bin(tmp_path)
    sudo_log = tmp_path / "sudo.log"
    _write_executable(
        fake_bin / "dpkg-query",
        '#!/usr/bin/env bash\n[[ "${!#}" == xvfb ]] && exit 1\nprintf installed\n',
    )
    _write_executable(fake_bin / "apt-get", "#!/usr/bin/env bash\nexit 0\n")
    _write_executable(fake_bin / "sudo", f'#!/usr/bin/env bash\necho "$*" >> {sudo_log}\n')

    result = _run([str(INSTALLER)], _env(fake_bin))

    assert result.returncode == 0, result.stderr
    calls = sudo_log.read_text().splitlines()
    assert calls[-1].endswith("apt-get install -y --no-install-recommends xvfb")


@pytest.mark.parametrize(
    "args",
    [[], ["--size", "big", "true"], ["--bogus", "true"]],
    ids=["no-command", "bad-size", "unknown-option"],
)
def test_wrapper_rejects_bad_usage(tmp_path: Path, args: list[str]) -> None:
    result = _run([str(WRAPPER), *args], _env(_fake_bin(tmp_path)))
    assert result.returncode == 2


def test_wrapper_runs_the_command_off_the_desktop(tmp_path: Path) -> None:
    """A fake Xvfb reports display 7 on its -displayfd descriptor, as the real one does."""
    fake_bin = _fake_bin(tmp_path)
    _write_executable(
        fake_bin / "Xvfb",
        '#!/usr/bin/env bash\nprintf "7\\n" >&3\nexec sleep 30\n',
    )
    display_file = tmp_path / "display"
    probe = (
        'echo "D=$DISPLAY W=${WAYLAND_DISPLAY-unset} S=$XDG_SESSION_TYPE"; '
        'grep -q "type null" "$ALSA_CONFIG_PATH" && echo silent; '
        f"cat {display_file}; exit 3"
    )
    env = _env(fake_bin, WAYLAND_DISPLAY="wayland-0", BABYLON_VDISPLAY_GPU="1")

    result = _run(
        [str(WRAPPER), "--display-file", str(display_file), "--", "bash", "-c", probe], env
    )

    assert result.returncode == 3, result.stderr
    lines = result.stdout.splitlines()
    assert lines == ["D=:7 W=unset S=x11", "silent", ":7"]
    assert not display_file.exists()
    assert not list(tmp_path.glob("babylon-vdisplay.*"))


def test_wrapper_selects_lavapipe_when_present(tmp_path: Path) -> None:
    icds = sorted(Path("/usr/share/vulkan/icd.d").glob("lvp_icd*.json"))
    if not icds:
        pytest.skip("lavapipe is not installed on this host")
    fake_bin = _fake_bin(tmp_path)
    _write_executable(fake_bin / "Xvfb", '#!/usr/bin/env bash\nprintf "7\\n" >&3\nexec sleep 30\n')

    result = _run(
        [str(WRAPPER), "bash", "-c", 'echo "$VK_DRIVER_FILES|$VK_ICD_FILENAMES"'],
        _env(fake_bin),
    )

    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == f"{icds[0]}|{icds[0]}"
