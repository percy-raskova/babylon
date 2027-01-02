"""The desktop and unattended launcher honor model choices before discovery."""

from __future__ import annotations

import hashlib
import os
import subprocess
import sys
from dataclasses import replace
from pathlib import Path

import pytest
from tools import decision_model
from tools import run_observer_session as launcher
from tools.release import setup_preferences as choices


@pytest.mark.parametrize("key", ["BABYLON_OFFLINE", "HF_HUB_OFFLINE"])
def test_offline_launch_avoids_both_downloads(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, key: str
) -> None:
    def unexpected(*_args: object, **_kwargs: object) -> None:
        pytest.fail("offline launch attempted a download")

    environment = {key: " True ", "BABYLON_LOCAL_NARRATION": "1", "XDG_DATA_HOME": str(tmp_path)}
    monkeypatch.setattr(decision_model, "prepare", unexpected)
    monkeypatch.setattr(subprocess, "Popen", unexpected)
    launcher.prepare_decision_model(environment, required=False)
    assert launcher.start_narrator_download(tmp_path, environment) is None


@pytest.mark.parametrize("override", ["BABYLON_LLAMA_SERVER", "BABYLON_D1_WEIGHTS"])
def test_one_city_pd_override_still_checks_the_managed_file_without_downloading(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch, override: str
) -> None:
    environment = {"XDG_DATA_HOME": str(tmp_path), override: "/player/custom"}
    files = decision_model.DecisionModel.under(tmp_path / "babylon/models")
    managed = files.weights if override == "BABYLON_LLAMA_SERVER" else files.server
    digest = hashlib.sha256(b"good").hexdigest()
    monkeypatch.setattr(
        decision_model, "WEIGHTS", replace(decision_model.WEIGHTS, size=4, sha256=digest)
    )
    monkeypatch.setattr(
        decision_model, "_server_manifest", lambda: ({"llama-server": (4, digest)}, {})
    )
    monkeypatch.setattr(decision_model, "prepare", lambda *_: pytest.fail("unexpected download"))
    assert not launcher.prepare_decision_model(environment, required=False)
    managed.parent.mkdir(parents=True)
    managed.write_bytes(b"fake")
    managed.chmod(0o700)
    assert not launcher.prepare_decision_model(environment, required=False)
    with pytest.raises(launcher.ObserverLaunchError, match="decision model is not ready"):
        launcher.prepare_decision_model(environment, required=True)
    managed.write_bytes(b"good")
    assert launcher.prepare_decision_model(environment, required=True)


def test_only_the_reader_sees_narration_and_only_the_writer_sees_city_pd() -> None:
    writer, reader = launcher.child_environments(
        {
            "BABYLON_LOCAL_NARRATION": "1",
            "BABYLON_NARRATOR_DATA_HOME": "/player",
            "BABYLON_LLAMA_SERVER": "/actor/server",
            "BABYLON_D1_WEIGHTS": "/actor/model",
        },
        launcher.ReaderCredentials("observer", "known"),
    )
    assert writer["BABYLON_D1_WEIGHTS"] == "/actor/model"
    assert reader["BABYLON_NARRATOR_DATA_HOME"] == "/player"
    assert "BABYLON_NARRATOR_DATA_HOME" not in writer
    assert "BABYLON_LOCAL_NARRATION" not in writer
    assert "BABYLON_D1_WEIGHTS" not in reader
    assert "BABYLON_LLAMA_SERVER" not in reader


@pytest.mark.parametrize(
    ("narration", "police", "override", "expected"),
    [
        (True, False, False, "10"),
        (False, True, False, "01"),
        (True, True, True, "00"),
        (False, False, False, "00"),
    ],
)
def test_desktop_settings_are_independent(
    tmp_path: Path, narration: bool, police: bool, override: bool, expected: str
) -> None:
    environment = {"HOME": str(tmp_path)}
    choices.save(environment, choices.Preferences(narration, police, False))
    if override:
        environment["BABYLON_NO_MODELS"] = "1"
    result = start(tmp_path, environment, "--from-menu")
    assert result.returncode == 0, result.stderr
    assert result.stdout.strip() == expected


def test_setup_appears_before_any_download_and_only_for_desktop(tmp_path: Path) -> None:
    environment = {"HOME": str(tmp_path)}
    unattended = start(tmp_path, environment)
    assert unattended.returncode == 0
    assert unattended.stdout.strip() == "00"
    first = start(tmp_path, environment, "--from-menu")
    assert first.returncode == 0, first.stderr
    assert first.stdout.splitlines() == ["configure", "10"]
    again = start(tmp_path, environment, "--from-menu")
    assert again.stdout.strip() == "10"


def test_unavailable_desktop_wizard_leaves_factual_play_available(tmp_path: Path) -> None:
    result = start(tmp_path, {"HOME": str(tmp_path), "NO_TK": "1"}, "--from-menu")
    assert result.returncode == 0
    assert result.stdout.splitlines() == ["configure", "00"]
    assert not (tmp_path / ".config/babylon/setup.json").exists()


def test_cancel_never_starts_the_game_or_fetches_a_model(tmp_path: Path) -> None:
    result = start(tmp_path, {"HOME": str(tmp_path), "CANCEL": "1"}, "--from-menu")
    assert result.stdout.splitlines() == ["configure"]
    assert not (tmp_path / ".config/babylon/setup.json").exists()


def start(root: Path, environment: dict[str, str], *args: str) -> subprocess.CompletedProcess[str]:
    entry = root / "babylon"
    entry.write_bytes((launcher.ROOT / "tools/release/distribution/babylon").read_bytes())
    tools = root / "tools"
    tools.mkdir(exist_ok=True)
    (tools / "setup_preferences.py").write_bytes(Path(choices.__file__).read_bytes())
    (tools / "babylon_setup.py").write_text(
        "import os, sys, pathlib\n"
        "assert sys.argv[1:] == ['--configure']\n"
        "print('configure')\n"
        "if os.getenv('CANCEL'): raise SystemExit(1)\n"
        "if os.getenv('NO_TK'): raise SystemExit(2)\n"
        "sys.path.insert(0, str(pathlib.Path(__file__).parent))\n"
        "import setup_preferences as p\n"
        "p.save(os.environ,p.Preferences(True,False,False))\n"
    )
    (tools / "run_observer_session.py").write_text(
        "import os\n"
        "def main(args):\n"
        "    assert args == ['--distribution']\n"
        "    print(os.getenv('BABYLON_LOCAL_NARRATION','?') + "
        "os.getenv('BABYLON_DECISION_MODEL','?'))\n"
        "    return 0\n"
    )
    return subprocess.run(
        [sys.executable, "-I", "-B", str(entry), *args],
        env={"PATH": os.defpath, **environment},
        text=True,
        capture_output=True,
        input="\n",
        check=False,
        timeout=10,
    )
