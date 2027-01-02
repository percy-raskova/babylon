"""Observer launcher capabilities, direct pipes, and campaign continuity."""

from __future__ import annotations

import io
import json
import os
import subprocess
from dataclasses import replace
from pathlib import Path
from typing import Any
from uuid import UUID

import pytest
from tools import run_observer_session as launcher

CAMPAIGN = UUID("81b979ee-a9c1-48fd-8835-06cbfe594675")


def test_packaged_preparation_uses_only_the_bundled_binaries(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
) -> None:
    calls: list[list[str]] = []
    monkeypatch.setattr(launcher, "database_reachable", lambda _: True)
    monkeypatch.setattr(launcher, "_run", lambda args, *_: calls.append(args))
    monkeypatch.setattr(
        launcher, "provision_readers", lambda _: launcher.ReaderCredentials("observer", "known")
    )
    runtime, client, _ = launcher.prepare(
        tmp_path, {"CARGO_TARGET_DIR": "/unrelated/build"}, no_build=False, distribution=True
    )
    assert runtime == tmp_path / "bin/babylon-runtime"
    assert client == tmp_path / "bin/babylon-client"
    assert calls == [[str(runtime), "bootstrap"], [str(runtime), "provision-readers"]]


def test_missing_packaged_database_cannot_start_the_developer_service(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
) -> None:
    monkeypatch.setattr(launcher, "database_reachable", lambda _: False)
    calls: list[object] = []
    monkeypatch.setattr(launcher, "_run", lambda *args: calls.append(args))
    with pytest.raises(launcher.ObserverLaunchError, match="database is unavailable"):
        launcher.prepare(tmp_path, {}, no_build=True, distribution=True)
    assert not calls


def test_packaged_database_owns_its_loopback_port_project_and_state(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
) -> None:
    (tmp_path / "release.json").write_text(
        json.dumps(
            {
                "schema": 1,
                "version": "0.4.0",
                "platform": "linux-x86_64",
                "database_image": "babylon-postgres:0123456789abcdef",
            }
        )
    )
    calls: list[tuple[list[str], dict[str, str]]] = []

    def run(args: list[str], **kwargs: Any) -> Any:
        calls.append((args, kwargs["env"]))
        return launcher.subprocess.CompletedProcess(args, 0, stdout="127.0.0.1:49177\n")

    monkeypatch.setattr(launcher.subprocess, "run", run)
    monkeypatch.setattr(launcher, "require_docker", lambda *_args: None)
    monkeypatch.setattr(launcher.os, "getuid", lambda: 4242)
    environment = launcher.distribution_environment(
        tmp_path,
        {
            "DOCKER_HOST": "unix:///run/docker.sock",
            "COMPOSE_FILE": "/private/compose.yaml",
            "COMPOSE_PROJECT_NAME": "unrelated",
            "BABYLON_PG_DATA": "/private/saves",
            "BABYLON_RUNTIME_DSN": "private credentials",
            "PGPASSWORD": "secret",
            "XDG_STATE_HOME": str(tmp_path / "state"),
            "XDG_DATA_HOME": str(tmp_path / "data"),
        },
    )
    assert launcher._target_parameters(environment["BABYLON_RUNTIME_DSN"])["port"] == "49177"
    assert environment["XDG_STATE_HOME"] == str(tmp_path / "state/babylon-preview/v2/0.4.0")
    assert environment["XDG_DATA_HOME"] == str(tmp_path / "data/babylon-preview/v2/0.4.0")
    assert environment["BABYLON_D1_WEIGHTS"] == str(
        tmp_path / "data/babylon/models/d1-2B-Q8_0.gguf"
    )
    # The image is already there, so the launch loads nothing; it never builds or fetches one.
    assert [args[:3] for args, _ in calls][0] == ["docker", "image", "inspect"]
    assert len(calls) == 3
    assert "--build" not in calls[1][0]
    assert calls[1][0][:5] == [
        "docker",
        "compose",
        "--project-name",
        "babylon-preview-v2-4242-0-4-0",
        "--file",
    ]
    for _, child_environment in calls:
        assert "COMPOSE_FILE" not in child_environment
        assert "COMPOSE_PROJECT_NAME" not in child_environment
        assert "BABYLON_PG_DATA" not in child_environment
        assert "PGPASSWORD" not in child_environment


@pytest.mark.parametrize("present", [True, False])
def test_a_first_launch_loads_the_database_that_came_with_the_download(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, present: bool
) -> None:
    image = "babylon-postgres:0123456789abcdef"
    (tmp_path / "release.json").write_text(json.dumps({"database_image": image}))
    calls: list[list[str]] = []

    def run(args: list[str], **_kwargs: Any) -> Any:
        calls.append(args)
        missing = args[:3] == ["docker", "image", "inspect"] and not present
        return launcher.subprocess.CompletedProcess(args, int(missing))

    monkeypatch.setattr(launcher.subprocess, "run", run)
    launcher.load_database_image(tmp_path, {})
    assert calls[0][-1] == image
    archive = str(tmp_path / "docker/database-image.tar.gz")
    assert calls[1:] == ([] if present else [["docker", "load", "--quiet", "--input", archive]])


@pytest.mark.parametrize("image", [None, "", "postgres:latest", "babylon-postgres:0123 --help"])
def test_a_download_without_its_own_database_image_is_refused(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, image: str | None
) -> None:
    (tmp_path / "release.json").write_text(json.dumps({"database_image": image}))
    monkeypatch.setattr(launcher, "_run", lambda *_args: pytest.fail("Docker was asked"))
    with pytest.raises(launcher.ObserverLaunchError, match="database image"):
        launcher.load_database_image(tmp_path, {})


@pytest.mark.parametrize("endpoint", ["tcp://host.example:2376", "ssh://host.example"])
def test_packaged_start_refuses_remote_docker_without_mutation(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    endpoint: str,
) -> None:
    calls: list[object] = []
    monkeypatch.setattr(launcher.subprocess, "run", lambda *args, **_kwargs: calls.append(args))
    with pytest.raises(launcher.ObserverLaunchError, match="local Docker"):
        launcher.distribution_docker_environment(tmp_path, {"DOCKER_HOST": endpoint})
    assert not calls


def test_selected_remote_context_cannot_hide_behind_a_local_docker_host(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
) -> None:
    monkeypatch.setattr(
        launcher.subprocess,
        "run",
        lambda *args, **_kwargs: launcher.subprocess.CompletedProcess(
            args, 0, stdout="ssh://remote.example\n"
        ),
    )
    with pytest.raises(launcher.ObserverLaunchError, match="local Docker"):
        launcher.distribution_docker_environment(
            tmp_path,
            {
                "DOCKER_HOST": "unix:///run/docker.sock",
                "DOCKER_CONTEXT": "remote",
            },
        )


def test_a_first_launch_makes_the_player_a_mods_folder_and_keeps_what_they_put_there(
    tmp_path: Path,
) -> None:
    root = tmp_path / "installed"
    (root / "content/mods").mkdir(parents=True)
    (root / "content/mods/README.md").write_text("the shipped guide")
    environment = {"XDG_DATA_HOME": str(tmp_path / "data")}

    folder = launcher.distribution_mods(root, environment)

    assert folder == tmp_path / "data/babylon/mods"
    assert (folder / "README.md").read_text() == "the shipped guide"
    (folder / "README.md").write_text("my notes")
    (folder / "mine.bsl").write_text("(rule mine)")
    assert launcher.distribution_mods(root, environment) == folder
    assert (folder / "README.md").read_text() == "my notes"
    assert (folder / "mine.bsl").read_text() == "(rule mine)"
    with pytest.raises(launcher.ObserverLaunchError, match="must be absolute"):
        launcher.distribution_mods(root, {"XDG_DATA_HOME": "relative"})


@pytest.mark.parametrize(
    ("failing", "stderr", "advice"),
    [
        ("version", "permission denied while trying to connect", 'sudo usermod -aG docker "$USER"'),
        ("version", "Cannot connect to the Docker daemon", "sudo systemctl enable --now docker"),
        (
            "compose",
            "docker: 'compose' is not a docker command.",
            "Compose plugin is not installed",
        ),
    ],
)
def test_a_launch_without_docker_says_what_to_run(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, failing: str, stderr: str, advice: str
) -> None:
    def answer(command: list[str], **_kwargs: object) -> subprocess.CompletedProcess[str]:
        refused = command[1] == failing
        return subprocess.CompletedProcess(command, int(refused), "", stderr if refused else "")

    monkeypatch.setattr(launcher.subprocess, "run", answer)
    with pytest.raises(launcher.ObserverLaunchError) as refusal:
        launcher.require_docker(tmp_path, {})
    assert advice in str(refusal.value)


def test_a_launch_without_the_docker_program_says_so(tmp_path: Path) -> None:
    with pytest.raises(launcher.ObserverLaunchError, match="Docker is not installed"):
        launcher.distribution_docker_environment(tmp_path, {"PATH": str(tmp_path)})


def test_installation_check_refuses_a_different_reopened_tail(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
) -> None:
    observations = iter(
        [
            ("foundation", {"resolve_tick": 1, "tick_content_hash": "a" * 64}),
            ("foundation", {"resolve_tick": 1, "tick_content_hash": "b" * 64}),
        ]
    )
    monkeypatch.setattr(launcher, "run_lifecycle", lambda *_args, **_kwargs: next(observations))
    with pytest.raises(launcher.ObserverLaunchError, match="different foundation or durable tail"):
        launcher.check_installation(
            tmp_path / "runtime", tmp_path / "client", tmp_path, {}, {}, tmp_path / "defines", None
        )


@pytest.mark.parametrize("exit_code", [20, 21, 22, 23])
def test_session_exit_never_cycles_the_native_process_pair(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, exit_code: int
) -> None:
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    monkeypatch.delenv("BABYLON_CAMPAIGN_ID", raising=False)
    calls: list[dict[str, Any]] = []

    def pair(*_args: Any, **kwargs: Any) -> int:
        calls.append(kwargs)
        return exit_code if len(calls) == 1 else 0

    monkeypatch.setattr(launcher, "run_pair", pair)
    monkeypatch.setattr(
        launcher,
        "prepare",
        lambda *_args, **_kwargs: (
            tmp_path / "runtime",
            tmp_path / "client",
            launcher.ReaderCredentials("observer", "known"),
        ),
    )
    assert launcher.main(["--new", "--no-build"]) == exit_code
    assert len(calls) == 1
    assert calls[0]["mods_path"] == launcher.DEFAULT_MODS.resolve()


def test_unadmitted_initial_target_never_replaces_the_saved_pointer(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    state = tmp_path / "babylon" / "observer-campaign"
    state.parent.mkdir()
    state.write_text(f"{CAMPAIGN}\n")
    monkeypatch.setattr(launcher, "run_pair", lambda *_args, **_kwargs: 1)
    monkeypatch.setattr(
        launcher,
        "prepare",
        lambda *_args, **_kwargs: (
            tmp_path / "runtime",
            tmp_path / "client",
            launcher.ReaderCredentials("observer", "known"),
        ),
    )
    assert launcher.main(["--new", "--no-build"]) == 1
    assert state.read_text() == f"{CAMPAIGN}\n"


def test_child_environments_do_not_inherit_writer_or_pg_authority() -> None:
    environment = {
        "PATH": "/usr/bin",
        "DISPLAY": ":0",
        "BABYLON_RUNTIME_DSN": "writer-secret",
        "BABYLON_CAMPAIGN_ID": str(CAMPAIGN),
        "PGPASSWORD": "other-secret",
        "PGSERVICEFILE": "/private/service",
        "BABYLON_OBSERVER_DSN": "stale-observer",
        "BABYLON_READER_DSN": "stale-reader",
        "RUST_LOG": "warn",
    }
    credentials = launcher.ReaderCredentials("observer-capability", "known-capability")
    runtime, client = launcher.child_environments(environment, credentials)
    assert runtime["BABYLON_RUNTIME_DSN"] == "writer-secret"
    assert "BABYLON_RUNTIME_DSN" not in client
    assert all(not key.upper().startswith("PG") for key in runtime | client)
    assert "BABYLON_READER_DSN" not in runtime and "BABYLON_OBSERVER_DSN" not in runtime
    assert client["BABYLON_OBSERVER_DSN"] == "observer-capability"
    assert client["BABYLON_READER_DSN"] == "known-capability"
    assert client["BABYLON_SESSION_STDIO"] == "1"
    assert "BABYLON_CAMPAIGN_ID" not in runtime and "BABYLON_CAMPAIGN_ID" not in client
    assert client["DISPLAY"] == ":0"
    assert client["RUST_LOG"] == "warn,session=debug,babylon_client=debug"
    assert runtime["RUST_LOG"] == "warn"
    assert environment["RUST_LOG"] == "warn"


@pytest.mark.parametrize(
    ("ambient", "effective"),
    [
        (None, "warn,session=debug,babylon_client=debug"),
        ("", "warn,session=debug,babylon_client=debug"),
        ("   ", "warn,session=debug,babylon_client=debug"),
        (
            "warn,wgpu=error,session=off,babylon_client=error,babylon_kernel=trace",
            "warn,wgpu=error,session=off,babylon_client=error,babylon_kernel=trace,"
            "session=debug,babylon_client=debug",
        ),
    ],
)
def test_observer_capture_targets_override_exact_ambient_filters_only_for_client(
    ambient: str | None, effective: str
) -> None:
    environment = {} if ambient is None else {"RUST_LOG": ambient}
    runtime, client = launcher.child_environments(
        environment, launcher.ReaderCredentials("observer", "known")
    )
    assert client["RUST_LOG"] == effective
    assert runtime.get("RUST_LOG") == ambient
    assert environment.get("RUST_LOG") == ambient


def test_a_new_version_names_the_newest_earlier_one_that_holds_a_game(tmp_path: Path) -> None:
    def save(version: str) -> None:
        pointer = launcher.preference_path({"XDG_STATE_HOME": str(tmp_path / version)})
        pointer.parent.mkdir(parents=True)
        pointer.write_text(f"{CAMPAIGN}\n")

    environment = {"XDG_STATE_HOME": str(tmp_path / "0.10.0")}
    assert launcher.earlier_game_version(environment, "0.10.0") is None
    (tmp_path / "0.9.9").mkdir()  # Launched, and no game was started in it.
    for version in ("0.5.0", "0.6.2", "0.10.0", "0.11.0", "not-a-version"):
        save(version)
    assert launcher.earlier_game_version(environment, "0.10.0") == "0.6.2"
    assert launcher.earlier_game_version(environment, "0.5.0") is None


def test_campaign_selection_and_new_preserve_existing_preference(tmp_path: Path) -> None:
    state = tmp_path / "campaign"
    first = launcher.select_initial_target({}, state_file=state)
    assert isinstance(first, launcher.NewCampaignTarget)
    assert first.preset == "standard" and first.campaign.int != 0
    # With no saved game the campaign only stands behind the title: Continue must not offer it.
    assert first.first_launch
    assert not state.exists()
    state.write_text(f"{first.campaign}\n")
    assert launcher.select_initial_target({}, state_file=state) == launcher.OpenCampaignTarget(
        first.campaign
    )
    assert launcher.select_initial_target(
        {}, state_file=state, explicit=str(CAMPAIGN)
    ) == launcher.OpenCampaignTarget(CAMPAIGN)
    second = launcher.select_initial_target({}, state_file=state, new=True, preset="delayed")
    assert isinstance(second, launcher.NewCampaignTarget)
    assert second.campaign != first.campaign and second.preset == "delayed"
    assert not second.first_launch
    assert second.seed is None
    again = launcher.select_initial_target({}, state_file=state, new=True, seed=482_913)
    assert isinstance(again, launcher.NewCampaignTarget)
    assert again.seed == 482_913
    with pytest.raises(launcher.ObserverLaunchError, match="--seed applies only to a new campaign"):
        launcher.select_initial_target({}, state_file=state, seed=482_913)
    assert state.read_text() == f"{first.campaign}\n"


def test_log_capture_notice_is_bounded_and_never_echoes_environment_secrets(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    monkeypatch.setenv("BABYLON_RUNTIME_DSN", "writer-secret")
    monkeypatch.setenv("RUST_LOG", 'warn,engine[span{key="private-filter"}]=trace')
    monkeypatch.setattr(launcher, "run_pair", lambda *_args, **_kwargs: 0)
    monkeypatch.setattr(
        launcher,
        "prepare",
        lambda *_args, **_kwargs: (
            tmp_path / "runtime",
            tmp_path / "client",
            launcher.ReaderCredentials("observer-secret", "known-secret"),
        ),
    )
    assert launcher.main(["--new", "--no-build"]) == 0
    captured = capsys.readouterr()
    assert captured.out == ""
    assert captured.err == "Observer log targets enabled: session=debug,babylon_client=debug\n"


@pytest.mark.parametrize("value", ["not-a-uuid", "", "0" * 32, str(CAMPAIGN).upper()])
def test_invalid_explicit_campaign_refuses(value: str, tmp_path: Path) -> None:
    with pytest.raises(launcher.ObserverLaunchError, match="campaign"):
        launcher.select_initial_target({}, state_file=tmp_path / "campaign", explicit=value)


def test_corrupt_saved_campaign_refuses_without_replacing_it(tmp_path: Path) -> None:
    state = tmp_path / "campaign"
    state.write_text("damaged")
    with pytest.raises(launcher.ObserverLaunchError, match="campaign"):
        launcher.select_initial_target({}, state_file=state)
    assert state.read_text() == "damaged"


@pytest.mark.parametrize("saved_pointer", [b"damaged", b"x" * 65])
def test_smoke_ignores_damaged_saved_campaign_preferences(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, saved_pointer: bytes
) -> None:
    monkeypatch.setenv("XDG_STATE_HOME", str(tmp_path))
    state = launcher.preference_path(dict(os.environ))
    state.parent.mkdir(parents=True, exist_ok=True)
    state.write_bytes(saved_pointer)
    runtime, client = tmp_path / "runtime", tmp_path / "client"
    calls: list[tuple[Any, ...]] = []
    monkeypatch.setattr(
        launcher,
        "prepare",
        lambda *_args, **_kwargs: (
            runtime,
            client,
            launcher.ReaderCredentials("observer", "known"),
        ),
    )

    def installation(*args: Any, decision_model_required: bool) -> int:
        assert not decision_model_required
        calls.append(args)
        return 0

    monkeypatch.setattr(launcher, "check_installation", installation)
    assert launcher.main(["--smoke", "--no-build"]) == 0
    assert len(calls) == 1
    assert calls[0][:2] == (runtime, client)
    assert state.read_bytes() == saved_pointer


def test_a_check_with_the_decision_model_needs_its_answer(tmp_path: Path) -> None:
    environment = {"XDG_STATE_HOME": str(tmp_path)}
    with pytest.raises(launcher.ObserverLaunchError, match="was never asked"):
        launcher.city_pd_answer(environment)
    log = tmp_path / "babylon/decision-log.jsonl"
    log.parent.mkdir()
    log.write_text('{"actor": "city_pd", "asked": false, "reason": "no open case"}\n')
    with pytest.raises(launcher.ObserverLaunchError, match="gave no odds: no open case"):
        launcher.city_pd_answer(environment)
    answer = {"source_period": 0, "running": "cpu", "millis": 900, "odds": [["wait", 10**9]]}
    with log.open("a") as file:
        file.write(json.dumps({"actor": "city_pd", "asked": True, "sheet": {}, **answer}) + "\n")
    assert launcher.city_pd_answer(environment) == answer


@pytest.mark.parametrize("same", [True, False])
def test_a_period_on_the_model_must_open_the_same_without_it(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, same: bool
) -> None:
    plays: list[tuple[str, bool | None]] = []

    def lifecycle(
        _runtime: Path, _root: Path, environment: dict[str, str], *_: object, **how: Any
    ) -> tuple[str, dict[str, object]]:
        assert how["last_period"] == 2
        plays.append((environment["BABYLON_LLAMA_SERVER"], how.get("advance")))
        return "f", {"world_hash": "a" if same or len(plays) == 1 else "b"}

    answer = {"source_period": 1, "running": "cpu", "millis": 9, "odds": [["wait", 10**9]]}
    monkeypatch.setattr(launcher, "run_lifecycle", lifecycle)
    monkeypatch.setattr(launcher, "city_pd_answer", lambda _: answer)
    writer = {"BABYLON_LLAMA_SERVER": "/models/llama-server"}

    def play() -> dict[str, object]:
        return launcher.play_on_the_decision_model(tmp_path, tmp_path, writer, CAMPAIGN)

    if same:
        assert play() == answer
    else:
        with pytest.raises(launcher.ObserverLaunchError, match="differently without it"):
            play()
    assert plays == [("/models/llama-server", True), ("/dev/null/none", None)]


@pytest.mark.parametrize("named", [False, True])
def test_the_first_launch_prepares_the_model_unless_the_player_named_a_file(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, named: bool
) -> None:
    folders: list[Path] = []

    def prepare(folder: Path, *_: object) -> bool:
        folders.append(folder)
        return False

    monkeypatch.setattr(launcher.decision_model, "prepare", prepare)
    environment = {"XDG_DATA_HOME": str(tmp_path)}
    if named:
        environment["BABYLON_D1_WEIGHTS"] = "/models/mine.gguf"
    launcher.prepare_decision_model(environment, required=False)
    assert folders == ([] if named else [tmp_path / "babylon/models"])
    if not named:
        with pytest.raises(launcher.ObserverLaunchError, match="decision model is not ready"):
            launcher.prepare_decision_model(environment, required=True)


@pytest.mark.parametrize(
    "preset", [None, "standard", "delayed", "shared-freight-ample", "shared-freight-constrained"]
)
def test_two_anonymous_pipes_connect_children_without_parent_forwarding(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, preset: str | None
) -> None:
    children: list[dict[str, Any]] = []
    fds: list[int] = []
    original_pipe = os.pipe

    def pipe() -> tuple[int, int]:
        pair = original_pipe()
        fds.extend(pair)
        return pair

    class Child:
        def __init__(self, args: list[str], **kwargs: Any) -> None:
            children.append({"args": args, **kwargs})
            self.returncode = 0

        def wait(self, timeout: float | None = None) -> int:
            return self.returncode

        def poll(self) -> int:
            return self.returncode

    monkeypatch.setattr(launcher.os, "pipe", pipe)
    monkeypatch.setattr(launcher.subprocess, "Popen", Child)
    code = launcher.run_pair(
        tmp_path / "runtime",
        tmp_path / "client",
        tmp_path,
        {"BABYLON_RUNTIME_DSN": "writer"},
        {"BABYLON_SESSION_STDIO": "1"},
        defines_path=tmp_path / "custom values.toml",
        initial_target=(
            launcher.OpenCampaignTarget(CAMPAIGN)
            if preset is None
            else replace(
                launcher._new_target(CAMPAIGN, preset),
                first_launch=preset == "standard",
                earlier_version="0.5.0" if preset == "standard" else None,
                seed=482_913 if preset == "delayed" else None,
            )
        ),
        mods_path=tmp_path / "my mods",
    )
    assert code == 0
    assert len(fds) == 4 and len(children) == 2
    runtime, client = children
    assert runtime["args"] == [
        str(tmp_path / "runtime"),
        "session",
        "--stdio",
        "--defines",
        str(tmp_path / "custom values.toml"),
        "--mods",
        str(tmp_path / "my mods"),
    ]
    assert client["args"] == (
        [str(tmp_path / "client"), "--campaign", str(CAMPAIGN)]
        if preset is None
        else [str(tmp_path / "client"), "--new-campaign", str(CAMPAIGN), "--preset", preset]
        + (["--seed", "482913"] if preset == "delayed" else [])
        + (["--first-launch", "--earlier-game", "0.5.0"] if preset == "standard" else [])
    )
    assert runtime["stdin"] == fds[0] and client["stdout"] == fds[1]
    assert client["stdin"] == fds[2] and runtime["stdout"] == fds[3]
    assert runtime["stderr"] is None and client["stderr"] is None
    assert runtime["close_fds"] and client["close_fds"]
    for fd in fds:
        with pytest.raises(OSError):
            os.fstat(fd)


@pytest.mark.parametrize(
    "preset",
    [None, "national-world", "national-world-classes", "national-economy", "delayed"],
)
def test_local_auto_publication_uses_separate_credentials_and_reaps_its_child(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, preset: str | None
) -> None:
    children = []

    class Child:
        def __init__(self, args, **kwargs):
            self.args, self.options = args, kwargs
            self.returncode = None
            self.stdin = io.BytesIO() if kwargs["stdin"] == subprocess.PIPE else None
            children.append(self)

        def wait(self, timeout=None):
            self.returncode = 0
            return self.returncode

        def poll(self):
            return self.returncode

    monkeypatch.setattr(launcher.subprocess, "Popen", Child)
    view_place = {"HOME": "/home/player", "XDG_CACHE_HOME": "/cache", "BABYLON_GAME_VERSION": "9"}
    writer, reader = launcher.child_environments(
        {
            "BABYLON_RUNTIME_DSN": "owner",
            "PGPASSWORD": "unwanted",
            **view_place,
        },
        launcher.ReaderCredentials("observer", "known"),
    )
    code = launcher.run_pair(
        tmp_path / "runtime",
        tmp_path / "client",
        tmp_path,
        writer,
        reader,
        defines_path=tmp_path / "defines",
        initial_target=(
            launcher.OpenCampaignTarget(CAMPAIGN)
            if preset is None
            else launcher.NewCampaignTarget(CAMPAIGN, preset)
        ),
        analytics_binary=tmp_path / "babylon-economic-projections",
    )
    assert code == 0
    runtime, client, worker = children
    assert worker.args == [
        str(tmp_path / "babylon-economic-projections"),
        "watch-database",
        "--session-stdin",
    ]
    for child in children:
        assert child.options["env"]["MIMALLOC_PURGE_DELAY"] == "0", "freed memory goes back at once"
    assert worker.options["env"]["BABYLON_RUNTIME_DSN"] == "owner"
    assert worker.options["env"]["BABYLON_OBSERVER_DSN"] == "observer"
    # The two name one folder of saved full views, for one version of the game (ADR399).
    assert view_place.items() <= worker.options["env"].items()
    assert view_place.items() <= client.options["env"].items()
    assert view_place.items() <= runtime.options["env"].items()
    assert (
        not {"PGPASSWORD", "BABYLON_READER_DSN", "BABYLON_SESSION_STDIO"}
        & worker.options["env"].keys()
    )
    assert worker.options["stdout"] == subprocess.DEVNULL and worker.options["close_fds"] is True
    assert "BABYLON_OBSERVER_DSN" not in runtime.options["env"]
    assert "BABYLON_RUNTIME_DSN" not in client.options["env"]
    assert worker.returncode == 0 and worker.stdin.closed


def test_a_publisher_that_stops_is_started_again_while_the_window_is_open(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    clock = [0.0]
    publishers: list[Any] = []

    class Child:
        def __init__(self, args: list[str], **kwargs: Any) -> None:
            self.args = args
            self.returncode: int | None = None
            self.stdin = io.BytesIO() if kwargs["stdin"] == subprocess.PIPE else None
            self.is_client = args[0].endswith("client")
            if args[0].endswith("projections"):
                publishers.append(self)

        def wait(self, timeout: float | None = None) -> int:
            if self.is_client and clock[0] < 100:
                clock[0] += 10
                if clock[0] == 20:
                    # The system takes it when memory runs out.
                    publishers[0].returncode = -9
                raise subprocess.TimeoutExpired(self.args, timeout or 0)
            self.returncode = 0 if self.returncode is None else self.returncode
            return self.returncode

        def poll(self) -> int | None:
            return self.returncode

    monkeypatch.setattr(launcher.subprocess, "Popen", Child)
    monkeypatch.setattr(launcher.time, "monotonic", lambda: clock[0])
    environment = {"BABYLON_RUNTIME_DSN": "owner", "BABYLON_OBSERVER_DSN": "observer"}
    code = launcher.run_pair(
        tmp_path / "runtime",
        tmp_path / "client",
        tmp_path,
        environment,
        environment,
        defines_path=tmp_path / "defines",
        initial_target=launcher.OpenCampaignTarget(CAMPAIGN),
        analytics_binary=tmp_path / "babylon-economic-projections",
    )
    assert code == 0
    first, second = publishers
    assert first.stdin.closed and first.args == second.args
    assert second.returncode == 0 and second.stdin.closed, "the new one is finished with the game"
    assert "stopped with code -9. Starting them again." in capsys.readouterr().err


def test_windowed_qualification_binds_owned_children_after_closing_parent_pipes(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    children: list[Any] = []
    descriptors: list[int] = []
    original_pipe = os.pipe

    def pipe() -> tuple[int, int]:
        pair = original_pipe()
        descriptors.extend(pair)
        return pair

    class Child:
        def __init__(self, args: list[str], **_kwargs: Any) -> None:
            self.args = args
            children.append(self)

        def wait(self, timeout: float | None = None) -> int:
            return 0

        def poll(self) -> int:
            return 0

    admitted: list[tuple[Any, Any]] = []

    def started(runtime: Any, client: Any) -> None:
        assert (runtime, client) == tuple(children)
        for descriptor in descriptors:
            with pytest.raises(OSError):
                os.fstat(descriptor)
        admitted.append((runtime, client))

    monkeypatch.setattr(launcher.os, "pipe", pipe)
    monkeypatch.setattr(launcher.subprocess, "Popen", Child)
    control = tmp_path / "control.sock"
    assert (
        launcher.run_pair(
            tmp_path / "runtime",
            tmp_path / "client",
            tmp_path,
            {},
            {},
            defines_path=tmp_path / "defines.toml",
            initial_target=launcher.OpenCampaignTarget(CAMPAIGN),
            qualification_control=control,
            on_started=started,
        )
        == 0
    )
    assert len(children) == 2 and len(admitted) == 1
    assert children[1].args[-2:] == ["--qualification-control", str(control)]


def test_qualification_quit_bounds_client_exit_and_cleans_exact_pair(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    children: list[Any] = []
    waits: list[tuple[int, float | None]] = []

    class Child:
        def __init__(self, _args: list[str], **_kwargs: Any) -> None:
            self.index = len(children)
            self.terminated = False
            children.append(self)

        def poll(self) -> int | None:
            return 0 if self.terminated else None

        def wait(self, timeout: float | None = None) -> int:
            waits.append((self.index, timeout))
            if self.index == 1 and not self.terminated and timeout is not None:
                raise launcher.subprocess.TimeoutExpired("owned-client", timeout)
            return 0

        def terminate(self) -> None:
            self.terminated = True

    monkeypatch.setattr(launcher.subprocess, "Popen", Child)
    with pytest.raises(launcher.ObserverLaunchError, match="exit"):
        launcher.run_pair(
            tmp_path / "runtime",
            tmp_path / "client",
            tmp_path,
            {},
            {},
            defines_path=tmp_path / "defines.toml",
            initial_target=launcher.OpenCampaignTarget(CAMPAIGN),
            qualification_control=tmp_path / "control.sock",
            on_started=lambda _runtime, _client: None,
        )
    assert waits[0] == (1, launcher.RUNTIME_SHUTDOWN_GRACE_SECONDS)
    assert children[1].terminated
    assert len(children) == 2


@pytest.mark.parametrize("mode", ["socket-only", "observer-only", "relative"])
def test_qualification_pair_refuses_incomplete_ownership_before_spawn(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, mode: str
) -> None:
    def child(*_args: Any, **_kwargs: Any) -> None:
        pytest.fail("invalid qualification setup must not spawn either child")

    monkeypatch.setattr(launcher.subprocess, "Popen", child)
    with pytest.raises(launcher.ObserverLaunchError, match="qualification"):
        launcher.run_pair(
            tmp_path / "runtime",
            tmp_path / "client",
            tmp_path,
            {},
            {},
            defines_path=tmp_path / "defines.toml",
            initial_target=launcher.OpenCampaignTarget(CAMPAIGN),
            qualification_control=None
            if mode == "observer-only"
            else Path("relative.sock")
            if mode == "relative"
            else tmp_path / "control.sock",
            on_started=None if mode == "socket-only" else lambda _runtime, _client: None,
        )


class ShutdownChild:
    def __init__(self, *, runtime: bool, behavior: str = "graceful") -> None:
        self.runtime = runtime
        self.behavior = behavior
        self.returncode: int | None = None
        self.calls: list[tuple[str, float | None]] = []
        self.signal: str | None = None

    def poll(self) -> int | None:
        return self.returncode

    def wait(self, timeout: float | None = None) -> int:
        self.calls.append(("wait", timeout))
        if not self.runtime:
            self.returncode = 0
        else:
            assert timeout is not None, "runtime shutdown must have a deadline"
            if self.behavior == "graceful":
                self.returncode = 0
            elif self.signal == "terminate" and self.behavior == "terminate":
                self.returncode = -15
            elif self.signal == "kill" and self.behavior != "unreapable":
                self.returncode = -9
            else:
                raise launcher.subprocess.TimeoutExpired("exact-observer-child", timeout)
        return self.returncode

    def terminate(self) -> None:
        self.calls.append(("terminate", None))
        self.signal = "terminate"

    def kill(self) -> None:
        self.calls.append(("kill", None))
        self.signal = "kill"


@pytest.mark.parametrize("behavior", ["graceful", "terminate", "kill"])
def test_runtime_shutdown_allows_commit_grace_before_bounded_exact_child_stop(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, behavior: str
) -> None:
    runtime = ShutdownChild(runtime=True, behavior=behavior)
    client = ShutdownChild(runtime=False)
    children = iter([runtime, client])
    monkeypatch.setattr(launcher.subprocess, "Popen", lambda *_args, **_kwargs: next(children))
    arguments = (tmp_path / "runtime", tmp_path / "client", tmp_path, {}, {})
    if behavior == "graceful":
        assert (
            launcher.run_pair(
                *arguments,
                defines_path=tmp_path / "defines.toml",
                initial_target=launcher.OpenCampaignTarget(CAMPAIGN),
            )
            == 0
        )
    else:
        with pytest.raises(launcher.ObserverLaunchError, match="runtime shutdown deadline"):
            launcher.run_pair(
                *arguments,
                defines_path=tmp_path / "defines.toml",
                initial_target=launcher.OpenCampaignTarget(CAMPAIGN),
            )
    # A normal game session has no time limit; shutdown starts after client EOF.
    assert client.calls == [("wait", None)]
    expected: list[tuple[str, float | None]] = [("wait", 150)]
    if behavior != "graceful":
        expected += [("terminate", None), ("wait", 10)]
    if behavior == "kill":
        expected += [("kill", None), ("wait", 10)]
    assert runtime.calls == expected


def test_interrupted_startup_closes_pipes_and_preserves_runtime_grace(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    runtime = ShutdownChild(runtime=True)
    launches = 0
    descriptors: list[int] = []
    original_pipe = os.pipe

    def pipe() -> tuple[int, int]:
        pair = original_pipe()
        descriptors.extend(pair)
        return pair

    def child(*_args: Any, **_kwargs: Any) -> ShutdownChild:
        nonlocal launches
        launches += 1
        if launches == 2:
            raise OSError("client unavailable")
        return runtime

    monkeypatch.setattr(launcher.subprocess, "Popen", child)
    monkeypatch.setattr(launcher.os, "pipe", pipe)
    with pytest.raises(launcher.ObserverLaunchError, match="cannot start observer processes"):
        launcher.run_pair(
            tmp_path / "runtime",
            tmp_path / "client",
            tmp_path,
            {},
            {},
            defines_path=tmp_path / "defines.toml",
            initial_target=launcher.OpenCampaignTarget(CAMPAIGN),
        )
    assert runtime.calls == [("wait", 150)]
    assert len(descriptors) == 4
    for descriptor in descriptors:
        with pytest.raises(OSError):
            os.fstat(descriptor)


def test_child_shutdown_has_a_deadline_even_after_kill() -> None:
    child = ShutdownChild(runtime=True, behavior="unreapable")
    with pytest.raises(launcher.ObserverLaunchError, match="child did not exit"):
        launcher._stop(child)  # type: ignore[arg-type]
    assert child.calls == [
        ("terminate", None),
        ("wait", 10),
        ("kill", None),
        ("wait", 10),
    ]


def test_preparation_verifies_current_schema_before_restricted_logins_without_ticks(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    calls: list[str] = []

    def run(args: list[str], root: Path, environment: dict[str, str], label: str) -> None:
        calls.append(args[-1])
        if args[0] == "mise":
            assert "BABYLON_RUNTIME_DSN" not in environment
        else:
            assert environment["BABYLON_RUNTIME_DSN"] == launcher.DEFAULT_RUNTIME_DSN
        assert all(not key.upper().startswith("PG") for key in environment)

    def provision(dsn: str) -> launcher.ReaderCredentials:
        calls.append("provision")
        assert dsn == launcher.DEFAULT_RUNTIME_DSN
        return launcher.ReaderCredentials("observer", "known")

    monkeypatch.setattr(launcher, "_run", run)
    monkeypatch.setattr(launcher, "database_reachable", lambda _: True, raising=False)
    monkeypatch.setattr(launcher, "provision_readers", provision)
    runtime, client, credentials = launcher.prepare(
        tmp_path, {"PGOPTIONS": "unsafe"}, no_build=True
    )
    assert calls == ["bootstrap", "provision-readers", "provision"]
    assert runtime == tmp_path / "rust/target/debug/babylon-runtime"
    assert client == tmp_path / "rust/target/debug/babylon-client"
    assert credentials.known_dsn == "known"


@pytest.mark.parametrize(
    "dsn",
    [
        "host=localhost port=5433 dbname=babylon_test user=test password=test",
        "host=198.51.100.1 port=5433 dbname=babylon_test user=test password=test",
        "host=127.0.0.1 port=5433 dbname=babylon_test user=test password=test options=unsafe",
        "service=writer",
    ],
)
def test_unapproved_connection_targets_refuse_before_database_access(dsn: str) -> None:
    with pytest.raises(launcher.ObserverLaunchError, match="explicit local"):
        launcher.provision_readers(dsn)


def test_provisioning_grants_only_distinct_reader_memberships(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    statements: list[str] = []

    class Connection:
        def __enter__(self) -> Connection:
            return self

        def __exit__(self, *args: Any) -> None:
            return None

        def execute(self, query: Any, parameters: Any = None) -> Connection:
            statements.append(query if isinstance(query, str) else query.as_string())
            return self

        def fetchone(self) -> None:
            return None

    monkeypatch.setattr(launcher.psycopg, "connect", lambda *_args, **_kwargs: Connection())
    credentials = launcher.provision_readers(launcher.DEFAULT_RUNTIME_DSN)
    assert 'GRANT "babylon_observer" TO "babylon_observer_game"' in statements
    assert 'GRANT "babylon_reader" TO "babylon_preview_game"' in statements
    assert not any("babylon_state" in query or "INSERT" in query for query in statements)
    for statement in statements:
        if statement.startswith("ALTER ROLE"):
            assert "NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS" in statement
    observer = launcher.conninfo_to_dict(credentials.observer_dsn)
    known = launcher.conninfo_to_dict(credentials.known_dsn)
    assert observer["user"] == "babylon_observer_game"
    assert known["user"] == "babylon_preview_game"
    assert observer["dbname"] == known["dbname"] == "babylon_test"


@pytest.mark.parametrize(
    "preset",
    [
        "standard",
        "delayed",
        "shared-freight-ample",
        "shared-freight-constrained",
        "statewide-baseline",
        "statewide-freight-constraint",
        "statewide-packaging-shortage",
        "statewide-both",
        "statewide-maintenance-baseline",
        "statewide-maintenance-labor-shortage",
        "statewide-maintenance-parts-shortage",
        "statewide-maintenance-both",
        "organize-in-wayne",
    ],
)
def test_first_launch_has_an_explicit_new_preset_but_saved_resume_cannot_override_it(
    tmp_path: Path, preset: str
) -> None:
    state = tmp_path / "campaign"
    target = launcher.select_initial_target({}, state_file=state, preset=preset)
    assert isinstance(target, launcher.NewCampaignTarget) and target.preset == preset
    assert not target.first_launch
    state.write_text(f"{CAMPAIGN}\n")
    with pytest.raises(launcher.ObserverLaunchError, match="--preset applies only"):
        launcher.select_initial_target({}, state_file=state, preset=preset)
    assert launcher.select_initial_target({}, state_file=state) == launcher.OpenCampaignTarget(
        CAMPAIGN
    )
    assert state.read_text() == f"{CAMPAIGN}\n"


def test_explicit_open_overrides_environment_and_saved_target_without_writing(
    tmp_path: Path,
) -> None:
    selected = UUID("fc7d28a0-a29a-49ea-bf3b-ef07ee163cd4")
    state = tmp_path / "campaign"
    state.write_text(f"{selected}\n")
    environment = {"BABYLON_CAMPAIGN_ID": str(CAMPAIGN)}
    assert launcher.select_initial_target(
        environment, state_file=state
    ) == launcher.OpenCampaignTarget(CAMPAIGN)
    assert launcher.select_initial_target(
        environment, state_file=state, explicit=str(selected)
    ) == launcher.OpenCampaignTarget(selected)
    assert state.read_text() == f"{selected}\n"


@pytest.mark.parametrize("available_after_start", [True, False])
def test_only_unavailable_default_target_starts_compose_and_rechecks(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    available_after_start: bool,
) -> None:
    probes = iter([False, available_after_start])
    calls: list[str] = []
    monkeypatch.setattr(launcher, "database_reachable", lambda _: next(probes))
    monkeypatch.setattr(launcher, "_run", lambda args, *_: calls.append(args[-1]))
    monkeypatch.setattr(
        launcher, "provision_readers", lambda _: launcher.ReaderCredentials("observer", "known")
    )
    if available_after_start:
        launcher.prepare(tmp_path, {}, no_build=True)
        assert calls == ["db:up", "bootstrap", "provision-readers"]
    else:
        with pytest.raises(launcher.ObserverLaunchError, match="still unavailable"):
            launcher.prepare(tmp_path, {}, no_build=True)
        assert calls == ["db:up"]


def test_unavailable_custom_target_does_not_start_another_database(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
) -> None:
    calls: list[str] = []
    monkeypatch.setattr(launcher, "database_reachable", lambda _: False)
    monkeypatch.setattr(launcher, "_run", lambda args, *_: calls.append(args[-1]))
    with pytest.raises(
        launcher.ObserverLaunchError, match="requested local database is unavailable"
    ):
        launcher.prepare(
            tmp_path,
            {
                "BABYLON_RUNTIME_DSN": "host=127.0.0.1 port=5433 dbname=observer_review user=test password=test"
            },
            no_build=True,
        )
    assert calls == []


def test_reachability_probe_uses_a_read_only_transaction(monkeypatch: pytest.MonkeyPatch) -> None:
    statements: list[str] = []

    class Connection:
        def __enter__(self) -> Connection:
            return self

        def __exit__(self, *args: Any) -> None:
            return None

        def execute(self, query: str) -> None:
            statements.append(query)

    monkeypatch.setattr(launcher.psycopg, "connect", lambda *_args, **_kwargs: Connection())
    assert launcher.database_reachable(launcher.DEFAULT_RUNTIME_DSN)
    assert statements == ["SET TRANSACTION READ ONLY", "SELECT 1"]


def test_prepare_builds_with_native_rustup_from_the_pinned_workspace(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
) -> None:
    calls: list[tuple[list[str], Path, dict[str, str]]] = []
    monkeypatch.setattr(launcher, "database_reachable", lambda _: True)
    monkeypatch.setattr(
        launcher, "provision_readers", lambda _: launcher.ReaderCredentials("observer", "known")
    )
    monkeypatch.setattr(
        launcher,
        "_run",
        lambda args, cwd, environment, _label: calls.append((args, cwd, dict(environment))),
    )
    launcher.prepare(tmp_path, {}, no_build=False)
    args, cwd, environment = calls[0]
    assert args == [
        "cargo",
        "build",
        "--locked",
        "-p",
        "babylon-persistence",
        "--bin",
        "babylon-runtime",
        "--bin",
        "babylon-economic-projections",
        "-p",
        "babylon-client",
        "--bin",
        "babylon-client",
    ]
    assert cwd == tmp_path / "rust"
    assert environment["CARGO_TARGET_DIR"] == str(tmp_path / "rust" / "target")


def _smoke_transcript_children(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    *,
    refused: bool = False,
    economic_report: dict[str, object] | None = None,
    protocol_version: int | float = 30,
    progress_rows: list[dict[str, Any]] | None = None,
    progress_before_ready: bool = False,
    ready_changes: dict[str, object] | None = None,
    row_changes: tuple[str, dict[str, object]] | None = None,
    durable_tick: object = 1,
    preset: str = "national-world",
) -> list[list[str]]:
    """Keep the real launcher/session code; replace only native process boundaries."""
    calls: list[list[str]] = []
    tail = {"resolve_tick": 1, "tick_content_hash": "a" * 64, "world_hash": "c" * 64}
    hello_scope = {"epoch": 0, "campaign_id": None}
    scope = {"epoch": 1, "campaign_id": str(CAMPAIGN)}

    class RuntimeChild:
        def __init__(self, args: list[str], **_kwargs: Any) -> None:
            new = not calls
            calls.append(args)
            self.stdin = (tmp_path / f"requests-{len(calls)}.jsonl").open("wb")
            rows: list[dict[str, Any]] = [
                {"type": "hello", "protocol_version": protocol_version, "scope": hello_scope}
            ]
            if refused:
                rows.append({"type": "error", "request_id": 1, "code": "invalid_defines"})
            else:
                progress = (
                    progress_rows
                    if progress_rows is not None
                    else [
                        {
                            "type": "advance_progress",
                            "request_id": 2,
                            "scope": scope,
                            "resolve_tick": 1,
                            "stage": stage,
                        }
                        for stage in (
                            "preparing_commitments",
                            "resolving_economy",
                            "preparing_storage",
                            "saving_period",
                        )
                    ]
                )
                if progress_before_ready:
                    rows.extend(progress)
                rows.append(
                    {
                        "type": "ready",
                        "request_id": 1,
                        "scope": scope,
                        "foundation_digest": "b" * 64,
                        "tail": {"resolve_tick": 0, "tick_content_hash": None, "world_hash": None}
                        if new
                        else tail,
                        **(ready_changes or {}),
                    }
                )
                if new:
                    rows.extend(progress)
                    rows.append(
                        {"type": "committed", "request_id": 2, "scope": scope, "tail": tail}
                    )
                rows.append(
                    {
                        "type": "stopped",
                        "request_id": 3 if new else 2,
                        "scope": scope,
                    }
                )
            if row_changes is not None and new:
                kind, changes = row_changes
                next(row for row in rows if row["type"] == kind).update(changes)
            read_fd, write_fd = os.pipe()
            self.stdout = os.fdopen(read_fd, "rb")
            with os.fdopen(write_fd, "wb") as output:
                output.write(b"".join(json.dumps(row).encode("ascii") + b"\n" for row in rows))

        def wait(self, timeout: float | None = None) -> int:
            return 0

        def poll(self) -> int:
            return 0

    def readback(args: list[str], **_kwargs: Any) -> Any:
        assert not refused, "a refused New cannot proceed to native readback"
        if args[-2:] == ["economy", "status"]:
            assert args[1:4] == ["--headless", "--campaign", str(CAMPAIGN)]
            return launcher.subprocess.CompletedProcess(
                args, 0, stdout=json.dumps(economic_report or _national_snapshot_report(preset))
            )
        assert args[1:] == ["--headless", "--campaign", str(CAMPAIGN), "tick", "status"]
        return launcher.subprocess.CompletedProcess(
            args,
            0,
            stdout=json.dumps(
                {
                    "campaign_id": str(CAMPAIGN),
                    "durable_tick": durable_tick,
                    "tick_content_hash": "a" * 64,
                }
            ),
        )

    monkeypatch.setattr(launcher, "uuid4", lambda: CAMPAIGN)
    monkeypatch.setattr(
        launcher,
        "prepare",
        lambda *_args, **_kwargs: (
            tmp_path / "runtime",
            tmp_path / "client",
            launcher.ReaderCredentials("observer", "known"),
        ),
    )
    monkeypatch.setattr(launcher.subprocess, "Popen", RuntimeChild)
    monkeypatch.setattr(launcher.subprocess, "run", readback)
    return calls


@pytest.mark.parametrize(
    "preset",
    [
        None,
        "standard",
        "delayed",
        "shared-freight-ample",
        "shared-freight-constrained",
        "statewide-baseline",
        "statewide-freight-constraint",
        "statewide-packaging-shortage",
        "statewide-both",
        "statewide-maintenance-baseline",
        "statewide-maintenance-labor-shortage",
        "statewide-maintenance-parts-shortage",
        "statewide-maintenance-both",
        "organize-in-wayne",
        "national-world",
        "national-world-classes",
        "national-economy",
    ],
)
def test_smoke_request_preserves_selected_preset_through_new_restart_and_readback(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    preset: str | None,
) -> None:
    calls = _smoke_transcript_children(
        monkeypatch,
        tmp_path,
        preset=preset if preset in launcher.HOUSEHOLD_LOCATIONS else "national-world",
    )
    defines = tmp_path / "captured defines.toml"
    args = ["--smoke", "--no-build", "--defines", str(defines)]
    if preset is not None:
        args.extend(["--preset", preset])
    assert launcher.main(args) == 0
    assert len(calls) == 2
    requests = [
        [
            json.loads(line)
            for line in (tmp_path / f"requests-{index}.jsonl").read_text().splitlines()
        ]
        for index in (1, 2)
    ]
    selected = preset or "standard"
    assert requests[0][0]["target"] == {
        "type": "new",
        "campaign_id": str(CAMPAIGN),
        "preset": selected,
    }
    assert requests[1][0]["target"] == {"type": "open", "campaign_id": str(CAMPAIGN)}
    assert [request["type"] for request in requests[0]] == ["switch", "advance", "stop"]
    assert [request["type"] for request in requests[1]] == ["switch", "stop"]
    # The check founds its campaign as New Game does: with the mods folder. Open never names one.
    assert calls[0][-4:] == ["--defines", str(defines), "--mods", str(launcher.DEFAULT_MODS)]
    assert calls[1][-2:] == ["--defines", "/dev/null"]
    report = json.loads(capsys.readouterr().out)
    assert report["preset"] == selected
    assert report["reopened_without_defines"] and report["periods"] == 1


def test_smoke_request_refusal_never_falls_back_to_another_preset(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    calls = _smoke_transcript_children(monkeypatch, tmp_path, refused=True)
    assert launcher.main(["--smoke", "--no-build", "--preset", "statewide-both"]) == 1
    assert len(calls) == 1
    request = json.loads((tmp_path / "requests-1.jsonl").read_text())
    assert request["target"]["preset"] == "statewide-both"
    output = capsys.readouterr()
    assert "invalid_defines" in output.err
    assert not output.out


def test_smoke_request_rejects_existing_campaign_before_preparing_services(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    calls: list[object] = []
    monkeypatch.setattr(launcher, "prepare", lambda *_args, **_kwargs: calls.append("prepare"))
    assert launcher.main(["--smoke", "--campaign", str(CAMPAIGN)]) == 1
    assert not calls
    assert "--smoke creates a new campaign and cannot use --campaign" in capsys.readouterr().err


@pytest.mark.parametrize("refused_phase", ["bootstrap", "provision-readers"])
def test_preparation_refuses_database_before_reader_mutations(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    refused_phase: str,
) -> None:
    calls: list[str] = []
    monkeypatch.setattr(launcher, "database_reachable", lambda _: True)

    def no_python_schema_admission(*_args: Any, **_kwargs: Any) -> None:
        raise AssertionError("schema admission belongs to the Rust verifier")

    def run(args: list[str], *_args: Any) -> None:
        calls.append(args[-1])
        if args[-1] == refused_phase:
            raise launcher.ObserverLaunchError(f"refused {refused_phase}")

    def provision(_dsn: str) -> launcher.ReaderCredentials:
        calls.append("login-mutation")
        return launcher.ReaderCredentials("observer", "known")

    monkeypatch.setattr(launcher.psycopg, "connect", no_python_schema_admission)
    monkeypatch.setattr(launcher, "_run", run)
    monkeypatch.setattr(launcher, "provision_readers", provision)
    with pytest.raises(launcher.ObserverLaunchError, match=f"refused {refused_phase}"):
        launcher.prepare(tmp_path, {}, no_build=True)
    assert calls == (
        ["bootstrap"] if refused_phase == "bootstrap" else ["bootstrap", "provision-readers"]
    )


def _national_snapshot_report(preset: str = "national-world") -> dict[str, object]:
    locations, every_county = launcher.HOUSEHOLD_LOCATIONS[preset]
    return {
        "record": "economy-status",
        "schema_version": 2,
        "campaign_id": str(CAMPAIGN),
        "resolve_tick": 1,
        "foundation_digest": "b" * 64,
        "tick_content_hash": "a" * 64,
        "nominal_world_hash": "c" * 64,
        "envelope_digest": "d" * 64,
        "visibility": "full_observer",
        "duration": dict(launcher.CAMPAIGN_DURATIONS[preset]),
        "county_count": 3144,
        "exact_national_roster": True,
        "domestic_household_locations": locations,
        "households_cover_national_roster": every_county,
        "external_household_locations": 18,
        "household_cohorts": 6324,
        "sites": 60634,
        "household_goods_accounts": 9486,
        "household_service_accounts": 9486,
        "completed_household_goods_accounts": 9486,
        "completed_household_service_accounts": 9486,
        "completed_material_balance": True,
        "price_accounts": 106000,
        "read_elapsed_us": 12345,
    }


@pytest.mark.parametrize("preset", ["national-world", "national-world-classes", "national-economy"])
def test_national_smoke_requires_the_authenticated_economic_snapshot(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    preset: str,
) -> None:
    _smoke_transcript_children(monkeypatch, tmp_path, preset=preset)
    assert launcher.main(["--smoke", "--no-build", "--preset", preset]) == 0
    report = json.loads(capsys.readouterr().out)
    assert report["economy_snapshot"] == _national_snapshot_report(preset)
    assert set(report["lifecycle_timings_us"]) == {"opening", "advance_commit_ack", "reopen"}
    assert all(
        type(value) is int and value >= 0 for value in report["lifecycle_timings_us"].values()
    )


@pytest.mark.parametrize(
    "field,value",
    [
        ("schema_version", 1),
        ("schema_version", True),
        ("schema_version", "2"),
        ("schema_version", 3),
        ("county_count", 83),
        ("exact_national_roster", False),
        ("domestic_household_locations", 186),
        ("domestic_household_locations", 3144),
        ("households_cover_national_roster", True),
        ("campaign_id", str(UUID(int=9))),
        ("resolve_tick", 0),
        ("foundation_digest", "e" * 64),
        ("tick_content_hash", "e" * 64),
        ("nominal_world_hash", "e" * 64),
        ("duration", {"kind": "finite", "final_period": 16}),
        ("completed_material_balance", False),
        ("completed_household_goods_accounts", 0),
        ("completed_household_service_accounts", 0),
        ("visibility", "known_preview"),
        ("envelope_digest", None),
        ("nominal_world_hash", None),
        ("read_elapsed_us", -1),
    ],
)
def test_national_smoke_refuses_incomplete_or_mismatched_economic_read(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    field: str,
    value: object,
) -> None:
    report = _national_snapshot_report()
    report[field] = value
    _smoke_transcript_children(monkeypatch, tmp_path, economic_report=report)
    assert launcher.main(["--smoke", "--no-build", "--preset", "national-world"]) == 1
    output = capsys.readouterr()
    assert not output.out
    assert "national economic snapshot" in output.err


@pytest.mark.parametrize("field", ["nominal_world_hash", "envelope_digest"])
def test_national_smoke_refuses_numeric_hash_evidence(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    capsys: pytest.CaptureFixture[str],
    field: str,
) -> None:
    report = _national_snapshot_report()
    report[field] = int("1" * 64)
    _smoke_transcript_children(monkeypatch, tmp_path, economic_report=report)
    assert launcher.main(["--smoke", "--no-build", "--preset", "national-world"]) == 1
    output = capsys.readouterr()
    assert not output.out
    assert "national economic snapshot lacks authenticated hash evidence" in output.err


def test_installation_check_admits_current_protocol_and_exact_progress_stream(
    monkeypatch, tmp_path, capsys
):
    _smoke_transcript_children(monkeypatch, tmp_path, protocol_version=30)
    assert launcher.main(["--smoke", "--no-build", "--preset", "standard"]) == 0
    for index in (1, 2):
        requests = [
            json.loads(line)
            for line in (tmp_path / f"requests-{index}.jsonl").read_text().splitlines()
        ]
        assert all(
            type(row["protocol_version"]) is int and row["protocol_version"] == 30
            for row in requests
        )
        assert requests[0]["scope"] == {"epoch": 0, "campaign_id": None}
        assert all(
            row["scope"] == {"epoch": 1, "campaign_id": str(CAMPAIGN)} for row in requests[1:]
        )
    assert json.loads(capsys.readouterr().out)["periods"] == 1


@pytest.mark.parametrize("durable_tick", [True, 1.0])
def test_installation_check_refuses_untyped_native_durable_tick(
    monkeypatch, tmp_path, capsys, durable_tick
):
    _smoke_transcript_children(monkeypatch, tmp_path, durable_tick=durable_tick)
    assert launcher.main(["--smoke", "--no-build", "--preset", "standard"]) == 1
    assert "native reader disagrees with the committed period" in capsys.readouterr().err


@pytest.mark.parametrize(
    "kind,changes,error",
    [
        ("hello", {"scope": {"epoch": False, "campaign_id": None}}, "Hello changed campaign scope"),
        ("hello", {"scope": {"epoch": 0.0, "campaign_id": None}}, "Hello changed campaign scope"),
        ("ready", {"request_id": True}, "unexpected protocol response"),
        ("ready", {"request_id": 1.0}, "unexpected protocol response"),
        ("committed", {"request_id": 2.0}, "unexpected protocol response"),
        ("stopped", {"request_id": 3.0}, "unexpected protocol response"),
        (
            "advance_progress",
            {"scope": {"epoch": True, "campaign_id": str(CAMPAIGN)}},
            "invalid advance progress",
        ),
        (
            "advance_progress",
            {"scope": {"epoch": 1.0, "campaign_id": str(CAMPAIGN)}},
            "invalid advance progress",
        ),
        (
            "committed",
            {"scope": {"epoch": True, "campaign_id": str(CAMPAIGN)}},
            "commit changed campaign scope",
        ),
        (
            "committed",
            {"scope": {"epoch": 1.0, "campaign_id": str(CAMPAIGN)}},
            "commit changed campaign scope",
        ),
        (
            "stopped",
            {"scope": {"epoch": True, "campaign_id": str(CAMPAIGN)}},
            "Stop changed campaign scope",
        ),
        (
            "stopped",
            {"scope": {"epoch": 1.0, "campaign_id": str(CAMPAIGN)}},
            "Stop changed campaign scope",
        ),
    ],
)
def test_installation_check_refuses_untyped_lifecycle_identity(
    monkeypatch, tmp_path, capsys, kind, changes, error
):
    _smoke_transcript_children(monkeypatch, tmp_path, row_changes=(kind, changes))
    assert launcher.main(["--smoke", "--no-build", "--preset", "standard"]) == 1
    assert error in capsys.readouterr().err


def test_lifecycle_refuses_numeric_committed_hash(monkeypatch, tmp_path):
    _smoke_transcript_children(
        monkeypatch,
        tmp_path,
        row_changes=(
            "committed",
            {"tail": {"resolve_tick": 1, "tick_content_hash": int("1" * 64)}},
        ),
    )
    with pytest.raises(launcher.ObserverLaunchError, match="one hashed committed period"):
        launcher.run_lifecycle(
            tmp_path / "runtime",
            tmp_path,
            {},
            tmp_path / "defines.toml",
            launcher.NewCampaignTarget(CAMPAIGN, "standard"),
        )


@pytest.mark.parametrize("world_hash", [None, "x" * 64, 7])
def test_lifecycle_requires_committed_world_hash(monkeypatch, tmp_path, world_hash):
    _smoke_transcript_children(
        monkeypatch,
        tmp_path,
        row_changes=(
            "committed",
            {"tail": {"resolve_tick": 1, "tick_content_hash": "a" * 64, "world_hash": world_hash}},
        ),
    )
    with pytest.raises(launcher.ObserverLaunchError, match="one hashed committed period"):
        launcher.run_lifecycle(
            tmp_path / "runtime",
            tmp_path,
            {},
            tmp_path / "defines.toml",
            launcher.NewCampaignTarget(CAMPAIGN, "standard"),
        )


@pytest.mark.parametrize(
    "version",
    [
        5,
        6,
        7,
        8,
        9,
        10,
        11,
        12,
        12.0,
        13,
        13.0,
        14,
        15,
        15.0,
        16,
        16.0,
        17,
        17.0,
        18,
        18.0,
        19,
        19.0,
        20,
        20.0,
        21,
        21.0,
        22,
        22.0,
        23,
        23.0,
        24,
        24.0,
        25,
        25.0,
        launcher.RUNTIME_SESSION_PROTOCOL_VERSION - 1,
        float(launcher.RUNTIME_SESSION_PROTOCOL_VERSION),
        launcher.RUNTIME_SESSION_PROTOCOL_VERSION + 1,
    ],
)
def test_installation_check_refuses_unsupported_or_untyped_version(
    monkeypatch, tmp_path, capsys, version
):
    _smoke_transcript_children(monkeypatch, tmp_path, protocol_version=version)
    assert launcher.main(["--smoke", "--no-build", "--preset", "standard"]) == 1
    assert "requires runtime session protocol 30" in capsys.readouterr().err


@pytest.mark.parametrize(
    "defect",
    [
        "request",
        "scope",
        "tick",
        "float_tick",
        "unknown_stage",
        "order",
        "duplicate",
        "missing",
        "before_ready",
        "extra",
    ],
)
def test_installation_check_refuses_invalid_interim_advance_progress(
    monkeypatch, tmp_path, capsys, defect
):
    rows = [
        {
            "type": "advance_progress",
            "request_id": 2,
            "scope": {"epoch": 1, "campaign_id": str(CAMPAIGN)},
            "resolve_tick": 1,
            "stage": stage,
        }
        for stage in (
            "preparing_commitments",
            "resolving_economy",
            "preparing_storage",
            "saving_period",
        )
    ]
    if defect == "request":
        rows[0]["request_id"] = 1
    if defect == "scope":
        rows[0]["scope"] = {"epoch": 2, "campaign_id": str(CAMPAIGN)}
    if defect == "tick":
        rows[0]["resolve_tick"] = 2
    if defect == "float_tick":
        rows[0]["resolve_tick"] = 1.0
    if defect == "unknown_stage":
        rows[0]["stage"] = "finished"
    if defect == "order":
        rows[0], rows[1] = rows[1], rows[0]
    if defect == "duplicate":
        rows.insert(1, rows[0].copy())
    if defect == "missing":
        rows.pop()
    if defect == "extra":
        rows[0]["guessed_percentage"] = 1
    _smoke_transcript_children(
        monkeypatch, tmp_path, progress_rows=rows, progress_before_ready=defect == "before_ready"
    )
    assert launcher.main(["--smoke", "--no-build", "--preset", "standard"]) == 1
    error = capsys.readouterr().err
    assert (
        "commit omitted advance stages" if defect == "missing" else "invalid advance progress"
    ) in error


def test_launcher_current_protocol_matches_rust_protocol_authority():
    import re

    source = (
        Path(__file__).resolve().parents[3]
        / "rust/crates/babylon-persistence/src/runtime_session/protocol.rs"
    ).read_text()
    match = re.search(r"pub const RUNTIME_SESSION_PROTOCOL_VERSION: u16 = ([0-9]+);", source)
    assert match is not None
    assert int(match.group(1)) == launcher.RUNTIME_SESSION_PROTOCOL_VERSION


@pytest.mark.parametrize(
    "changes",
    [
        {"tail": {"resolve_tick": 1, "tick_content_hash": "a" * 64}},
        {"tail": {"resolve_tick": False, "tick_content_hash": None}},
        {"scope": {"epoch": 1, "campaign_id": str(UUID(int=9))}},
        {"scope": {"epoch": True, "campaign_id": str(CAMPAIGN)}},
        {"foundation_digest": "invented"},
    ],
)
def test_lifecycle_refuses_an_unadmitted_ready_boundary(monkeypatch, tmp_path, changes):
    _smoke_transcript_children(monkeypatch, tmp_path, ready_changes=changes)
    with pytest.raises(launcher.ObserverLaunchError):
        launcher.run_lifecycle(
            tmp_path / "runtime",
            tmp_path,
            {},
            tmp_path / "defines.toml",
            launcher.NewCampaignTarget(CAMPAIGN, "national-world"),
        )
    requests = [
        json.loads(line) for line in (tmp_path / "requests-1.jsonl").read_text().splitlines()
    ]
    assert [row["type"] for row in requests] == ["switch"]


@pytest.mark.parametrize("deadline", [0, -1, True, float("nan"), float("inf")])
def test_lifecycle_refuses_invalid_operation_deadline_before_spawn(monkeypatch, tmp_path, deadline):
    calls: list[object] = []
    monkeypatch.setattr(launcher.subprocess, "Popen", lambda *a, **_kw: calls.append(a))
    with pytest.raises(launcher.ObserverLaunchError, match="deadline"):
        launcher.run_lifecycle(
            tmp_path / "runtime",
            tmp_path,
            {},
            tmp_path / "defines.toml",
            launcher.NewCampaignTarget(CAMPAIGN, "national-world"),
            operation_timeout=deadline,
        )
    assert not calls


def test_native_children_do_not_inherit_supervisor_credentials():
    private_names = (
        "BABYLON_NATIONAL_STORAGE_WRITER_DSN",
        "BABYLON_NATIONAL_STORAGE_OBSERVER_DSN",
        "BABYLON_NATIONAL_STORAGE_READER_DSN",
        "BABYLON_STORAGE_DSN",
        "BABYLON_STORAGE_CANARY",
        "BABYLON_POSTGRES_TEST_DSN",
        "BABYLON_POSTGRES_DISPOSABLE_CANARY",
        "BABYLON_POSTGRES_DISPOSABLE_ACK",
    )
    environment = dict.fromkeys(private_names, "supervisor-secret")
    environment.update(
        {
            "BABYLON_RUNTIME_DSN": "writer-only",
            "BABYLON_QUALIFICATION_POLICY": "/qualified/policy.json",
            "DISPLAY": ":0",
        }
    )
    runtime, client = launcher.child_environments(
        environment, launcher.ReaderCredentials("observer-only", "reader-only")
    )
    assert all(name not in runtime and name not in client for name in private_names)
    assert runtime["BABYLON_RUNTIME_DSN"] == "writer-only"
    assert "BABYLON_RUNTIME_DSN" not in client
    assert client["BABYLON_OBSERVER_DSN"] == "observer-only"
    assert client["BABYLON_READER_DSN"] == "reader-only"
    assert client["BABYLON_QUALIFICATION_POLICY"] == "/qualified/policy.json"
    assert client["DISPLAY"] == ":0"
    assert environment["BABYLON_STORAGE_CANARY"] == "supervisor-secret"


def test_partial_spawn_is_observed_before_second_spawn_failure_and_reaped(monkeypatch, tmp_path):
    events = []

    class Runtime:
        pid = 313

        def wait(self, timeout=None):
            events.append("reaped")
            return 0

        def poll(self):
            return 0

    def spawn(args, **kwargs):
        if args[0].endswith("runtime"):
            return Runtime()
        raise OSError("second child refused")

    monkeypatch.setattr(launcher.subprocess, "Popen", spawn)
    with pytest.raises(launcher.ObserverLaunchError, match="start"):
        launcher.run_pair(
            tmp_path / "runtime",
            tmp_path / "client",
            tmp_path,
            {},
            {},
            defines_path=tmp_path / "d",
            initial_target=launcher.OpenCampaignTarget(CAMPAIGN),
            on_started=lambda *_: pytest.fail("partial pair admitted"),
            qualification_control=tmp_path / "control.sock",
            on_spawned=lambda role, child: events.append((role, child.pid)),
            on_stopped=lambda: events.append("stopped"),
        )
    assert events == [("runtime", 313), "reaped", "stopped"]


def test_a_refused_economy_status_carries_the_clients_words(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    reader = {
        "BABYLON_OBSERVER_DSN": "host=db user=observer password=s3cret",
        "BABYLON_SESSION_STDIO": "1",
    }

    def refused(args: list[str], **_kwargs: Any) -> Any:
        return launcher.subprocess.CompletedProcess(
            args,
            2,
            stdout="",
            stderr=(
                "startup refused: host=db user=observer password=s3cret\n"
                "password = other\nthe archive reader refused row 10\n"
            ),
        )

    monkeypatch.setattr(launcher.subprocess, "run", refused)
    with pytest.raises(launcher.ObserverLaunchError) as refusal:
        launcher._national_economy_status(
            tmp_path / "client",
            tmp_path,
            reader,
            CAMPAIGN,
            ("d" * 64, {"tick_content_hash": "a" * 64}),
        )
    said = str(refusal.value)
    assert said == (
        "national economy status refused (exit 2): startup refused: <reader setting> | "
        "password = <redacted> | the archive reader refused row 10"
    )
    assert "s3cret" not in said and "other" not in said


def test_a_mismatched_economy_status_names_the_field(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    status = {
        "record": "economy-status",
        "schema_version": 2,
        "campaign_id": str(CAMPAIGN),
        "resolve_tick": 1,
        "foundation_digest": "d" * 64,
        "tick_content_hash": "a" * 64,
        "visibility": "full_observer",
        "duration": {"kind": "finite", "final_period": 260},
        "county_count": 3144,
        "exact_national_roster": True,
        "domestic_household_locations": 3144,
        "households_cover_national_roster": True,
        "completed_material_balance": True,
    }

    def answered(args: list[str], **_kwargs: Any) -> Any:
        return launcher.subprocess.CompletedProcess(args, 0, stdout=json.dumps(status), stderr="")

    monkeypatch.setattr(launcher.subprocess, "run", answered)
    with pytest.raises(launcher.ObserverLaunchError) as refusal:
        launcher._national_economy_status(
            tmp_path / "client",
            tmp_path,
            {"BABYLON_SESSION_STDIO": "1"},
            CAMPAIGN,
            ("d" * 64, {"tick_content_hash": "a" * 64}),
        )
    assert str(refusal.value) == (
        "national economic snapshot has incomplete scope or mismatched identity: "
        "domestic_household_locations is 3144, expected 187; "
        "households_cover_national_roster is True, expected False"
    )
