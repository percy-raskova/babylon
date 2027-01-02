#!/usr/bin/env python3
"""Launch one persistent economic observer session with separate read capabilities."""

from __future__ import annotations

import argparse
import ipaddress
import json
import math
import os
import re
import select
import subprocess
import sys
import time
from collections.abc import Callable, Mapping
from dataclasses import dataclass, replace
from functools import partial
from pathlib import Path
from typing import TYPE_CHECKING, Final, Literal
from uuid import UUID, uuid4

import psycopg
from psycopg import sql
from psycopg.conninfo import conninfo_to_dict, make_conninfo

# The launcher runs as a script, so its own folder is on the path in a checkout and in the package.
if TYPE_CHECKING or __package__:
    from tools import decision_model
else:
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import decision_model

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_DEFINES = ROOT / "content" / "scenarios" / "michigan" / "defines.toml"
DEFAULT_MODS = ROOT / "content" / "mods"
# Match the packaged database volume lineage, including builds with the same game version.
PREVIEW_STORAGE = "v2"
DEFAULT_RUNTIME_DSN = "host=127.0.0.1 port=5433 dbname=babylon_test user=test password=test"
OBSERVER_CAPTURE_FILTER = "session=debug,babylon_client=debug"
# The runtime's database statement timeout is 120 seconds. EOF/Stop gets time
# to finish a transaction before any exact-child termination is attempted.
RUNTIME_SHUTDOWN_GRACE_SECONDS = 150
# The name that tools/release/package_linux.py gives the image: the start of its own digest.
DATABASE_IMAGE = re.compile(r"babylon-postgres:[0-9a-f]{16}")
RUNTIME_SESSION_PROTOCOL_VERSION: int = 30
ADVANCE_STAGES = (
    "preparing_commitments",
    "resolving_economy",
    "preparing_storage",
    "saving_period",
)
CHILD_SIGNAL_WAIT_SECONDS = 10
# How often the open window's helper is looked at, and the least time between two starts of it.
PUBLISHER_LOOK_SECONDS = 1.0
PUBLISHER_REST_SECONDS = 10.0
READ_LOGINS = (
    ("babylon_observer_game", "babylon_observer", "babylon_observer_game"),
    ("babylon_preview_game", "babylon_reader", "babylon_preview_game"),
)


def distribution_identity(root: Path) -> tuple[str, str]:
    """Read the release identity used to isolate this installation's saved worlds."""
    try:
        manifest_path = root / "release.json"
        if manifest_path.stat().st_size > 65_536:
            raise ValueError("oversized release manifest")
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
        version = manifest["version"]
        if (
            not isinstance(version, str)
            or re.fullmatch(r"(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)", version)
            is None
        ):
            raise ValueError("invalid release version")
        if manifest["schema"] != 1 or manifest["platform"] != "linux-x86_64":
            raise ValueError("unsupported release manifest")
    except (OSError, ValueError, TypeError, KeyError) as error:
        raise ObserverLaunchError("cannot read this distribution's release identity") from error
    return version, f"babylon-preview-{PREVIEW_STORAGE}-{os.getuid()}-{version.replace('.', '-')}"


def distribution_compose(root: Path) -> list[str]:
    """Use only this release's compose file, project, and persisted volume."""
    _, project = distribution_identity(root)
    return [
        "docker",
        "compose",
        "--project-name",
        project,
        "--file",
        str(root / "distribution" / "compose.yaml"),
        "--env-file",
        "/dev/null",
    ]


def load_database_image(root: Path, environment: Mapping[str, str]) -> None:
    """Give Docker the finished database image that came with this download, once.

    The image was built, scanned and played before release (ADR401), so the player's computer builds and
    fetches nothing. Its name carries its own digest: a changed image has another name.
    """
    try:
        manifest = json.loads((root / "release.json").read_text(encoding="utf-8"))
        image = manifest["database_image"]
        if not isinstance(image, str) or DATABASE_IMAGE.fullmatch(image) is None:
            raise ValueError("invalid database image name")
    except (OSError, ValueError, TypeError, KeyError) as error:
        raise ObserverLaunchError("cannot read this distribution's database image") from error
    inspect = ["docker", "image", "inspect", "--format", "{{.Id}}", image]
    try:
        present = subprocess.run(
            inspect, cwd=root, env=dict(environment), capture_output=True, timeout=30, check=False
        )
    except (OSError, subprocess.SubprocessError) as error:
        raise ObserverLaunchError("Docker does not answer") from error
    if present.returncode == 0:
        return
    print("Setting up the game's database. This happens once.", file=sys.stderr, flush=True)
    _run(
        ["docker", "load", "--quiet", "--input", str(root / "docker" / "database-image.tar.gz")],
        root,
        environment,
        "loading the game's database",
    )


def player_data(environment: Mapping[str, str]) -> Path:
    """The player's own data folder, which no version of the game replaces."""
    base = Path(environment.get("XDG_DATA_HOME", str(Path.home() / ".local/share")))
    if not base.is_absolute():
        raise ObserverLaunchError("XDG_DATA_HOME must be absolute")
    return base / "babylon"


def distribution_mods(root: Path, environment: Mapping[str, str]) -> Path:
    """The player's own mods folder, made with its guide on the first launch.

    An installed game is read-only and the next version replaces it, so the folder that a new game reads
    its added rules from belongs to the player and outlives the installation.
    """
    folder = player_data(environment) / "mods"
    try:
        folder.mkdir(parents=True, exist_ok=True)
        guide = folder / "README.md"
        if not guide.exists():
            guide.write_bytes((root / "content" / "mods" / "README.md").read_bytes())
    except OSError as error:
        raise ObserverLaunchError(f"cannot prepare the mods folder {folder}: {error}") from error
    return folder


def start_narrator_download(
    root: Path, environment: Mapping[str, str]
) -> subprocess.Popen[bytes] | None:
    """The optional helper receives the player's directories and no database credentials."""
    if (
        environment.get("BABYLON_LOCAL_NARRATION") != "1"
        or environment.get("BABYLON_NO_MODELS") == "1"
        or decision_model.offline(environment)
    ):
        return None
    child = {
        key: environment[key]
        for key in ("HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "BABYLON_OFFLINE", "HF_HUB_OFFLINE")
        if key in environment
    }
    child["BABYLON_DOWNLOAD_PARENT"] = str(os.getpid())
    try:
        return subprocess.Popen(
            [sys.executable, "-I", "-B", str(root / "tools/narrator_model.py")],
            cwd=root,
            env=child,
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            close_fds=True,
        )
    except OSError as error:
        print(
            f"Narration download unavailable ({error}). Factual reports remain available.",
            file=sys.stderr,
        )
        return None


def prepare_decision_model(environment: Mapping[str, str], *, required: bool) -> bool:
    """Bring City PD's model before the game opens, unless the player named their own files."""
    if (
        environment.get("BABYLON_NO_MODELS") == "1"
        or environment.get("BABYLON_DECISION_MODEL") == "0"
    ):
        if required:
            raise ObserverLaunchError("the required decision model was disabled")
        return False
    server = environment.get("BABYLON_LLAMA_SERVER")
    weights = environment.get("BABYLON_D1_WEIGHTS")
    folder = player_data(environment) / "models"
    if server or weights or decision_model.offline(environment):
        # Custom paths suppress downloads. Each remaining managed file still needs its pin.
        managed = decision_model.DecisionModel.under(folder)
        ready = managed.installed(
            check_server=not server or Path(server) == managed.server,
            check_weights=not weights or Path(weights) == managed.weights,
        )
    else:
        ready = decision_model.prepare(folder, environment, sys.stderr)
    if required and not ready:
        raise ObserverLaunchError(
            "City PD's decision model is not ready. Check its server and weights."
        )
    return ready


DOCKER_ACCESS_HELP = """your account cannot use Docker yet.
Babylon keeps its saves in a local Docker database. To allow it, run:

  sudo usermod -aG docker "$USER"

then sign out and sign in again. Anyone in the docker group can control this
computer as root, so add only an account you trust with that."""
DOCKER_SERVICE_HELP = """the Docker service is not running.
Start it with:

  sudo systemctl enable --now docker"""


def require_docker(root: Path, environment: Mapping[str, str]) -> None:
    """Refuse with what to run when Docker is missing, stopped or closed to this account."""
    for command, missing in (
        (["docker", "version", "--format", "{{.Server.Version}}"], "Docker is not installed."),
        (["docker", "compose", "version"], "Docker's Compose plugin is not installed."),
    ):
        try:
            result = subprocess.run(
                command,
                cwd=root,
                env=dict(environment),
                capture_output=True,
                text=True,
                timeout=30,
                check=False,
            )
        except FileNotFoundError as error:
            raise ObserverLaunchError(f"{missing} See README.md.") from error
        except (OSError, subprocess.SubprocessError) as error:
            raise ObserverLaunchError("Docker does not answer") from error
        if result.returncode == 0:
            continue
        detail = result.stderr.strip()
        if "permission denied" in detail.lower():
            raise ObserverLaunchError(DOCKER_ACCESS_HELP)
        if "daemon" in detail.lower():
            raise ObserverLaunchError(DOCKER_SERVICE_HELP)
        raise ObserverLaunchError(f"{missing} See README.md.\n{detail}")


def distribution_docker_environment(root: Path, environment: Mapping[str, str]) -> dict[str, str]:
    """Ignore other compose projects and require a local Docker daemon."""
    common = {
        key: value
        for key, value in _clean_environment(environment).items()
        if not key.startswith("COMPOSE_") and key != "BABYLON_PG_DATA"
    }
    # A remote Docker daemon would create the database on another machine even
    # though every native connection is confined to this machine's loopback.
    try:
        endpoint = common.get("DOCKER_HOST") if not common.get("DOCKER_CONTEXT") else None
        if not endpoint:
            endpoint = subprocess.run(
                ["docker", "context", "inspect", "--format", "{{.Endpoints.docker.Host}}"],
                cwd=root,
                env=common,
                check=True,
                capture_output=True,
                text=True,
                timeout=10,
            ).stdout.strip()
        if not endpoint.startswith("unix://"):
            raise ValueError("Docker must use a local Unix socket")
    except FileNotFoundError as error:
        raise ObserverLaunchError("Docker is not installed. See README.md.") from error
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        raise ObserverLaunchError(
            "the preview requires a local Docker Unix-socket context"
        ) from error
    return common


def distribution_environment(root: Path, environment: Mapping[str, str]) -> dict[str, str]:
    """Start the packaged local database and resolve its assigned loopback port."""
    version, _ = distribution_identity(root)
    common = distribution_docker_environment(root, environment)
    require_docker(root, common)
    # City PD's model is one download for every version, so it stays out of the version's folder.
    model = decision_model.DecisionModel.under(player_data(environment) / "models")
    common["BABYLON_GAME_VERSION"] = version
    common["BABYLON_LLAMA_SERVER"] = common.get("BABYLON_LLAMA_SERVER") or str(model.server)
    common["BABYLON_D1_WEIGHTS"] = common.get("BABYLON_D1_WEIGHTS") or str(model.weights)
    for variable, default in (
        ("XDG_STATE_HOME", ".local/state"),
        ("XDG_DATA_HOME", ".local/share"),
    ):
        base = Path(environment.get(variable, str(Path.home() / default)))
        if not base.is_absolute():
            raise ObserverLaunchError(f"{variable} must be absolute")
        common[variable] = str(base / "babylon-preview" / PREVIEW_STORAGE / version)
    try:
        compose = distribution_compose(root)
        load_database_image(root, common)
        _run(
            [
                *compose,
                "up",
                "--detach",
                "--wait",
                "--wait-timeout",
                "120",
                "babylon-pg",
            ],
            root,
            common,
            "preview database startup",
        )
        address = subprocess.run(
            [*compose, "port", "babylon-pg", "5432"],
            cwd=root,
            env=common,
            check=True,
            capture_output=True,
            text=True,
            timeout=10,
        ).stdout.strip()
        match = re.fullmatch(r"127\.0\.0\.1:([1-9][0-9]{0,4})", address)
        if match is None or int(match[1]) > 65_535:
            raise ValueError("Docker did not return one loopback port")
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        raise ObserverLaunchError(
            "cannot prepare this preview's local Docker database; the lines above say what stopped it."
        ) from error
    parameters = _target_parameters(DEFAULT_RUNTIME_DSN)
    parameters["port"] = match[1]
    common["BABYLON_RUNTIME_DSN"] = make_conninfo(**parameters)
    return common


# The last lines of a refused economy status that a launch error carries.
STATUS_STDERR_LINES = 20
# Where each national preset's households live, as (domestic locations, one in every county). The
# shipped ten-trade world keeps a location in every county; a new national game opens the rebuilt
# country, whose households live in the map's 187 pooled places, each at its hub county (opening
# stage 5, O15; PER-371).
HOUSEHOLD_LOCATIONS: Final[Mapping[str, tuple[int, bool]]] = {
    "national-economy": (3144, True),
    "national-world": (187, False),
    "national-world-classes": (187, False),
}
# A national game reaches its verdict at period 260 (ADR341 P3); the observer's national economy has no end.
CAMPAIGN_DURATIONS: Final[Mapping[str, Mapping[str, object]]] = {
    "national-economy": {"kind": "continuous"},
    "national-world": {"kind": "finite", "final_period": 260},
    "national-world-classes": {"kind": "finite", "final_period": 260},
}


class ObserverLaunchError(ValueError):
    """A launcher refusal safe to display without credentials."""


@dataclass(frozen=True)
class ReaderCredentials:
    """Separate database capabilities admitted by the native readers."""

    observer_dsn: str
    known_dsn: str


def _campaign(value: str) -> UUID:
    try:
        campaign = UUID(value)
    except ValueError as error:
        raise ObserverLaunchError("campaign must be a canonical UUID") from error
    if str(campaign) != value or campaign.int == 0:
        raise ObserverLaunchError("campaign must be a nonzero canonical UUID")
    return campaign


def preference_path(environment: Mapping[str, str]) -> Path:
    """Locate the user's continuation preference outside the checkout."""
    state_home = environment.get("XDG_STATE_HOME")
    base = Path(state_home) if state_home else Path.home() / ".local" / "state"
    if not base.is_absolute():
        raise ObserverLaunchError("XDG_STATE_HOME must be absolute")
    return base / "babylon" / "observer-campaign"


def earlier_game_version(environment: Mapping[str, str], version: str) -> str | None:
    """The newest version before this one that holds a game of the player's.

    Each installed version keeps its own database and saves, and an update removes the version before
    it, so a player whose game stands in another version is told so and not that they have none.
    """
    saves = Path(environment["XDG_STATE_HOME"]).parent
    found = []
    for folder in saves.iterdir() if saves.is_dir() else ():
        numbers = re.fullmatch(r"([0-9]+)\.([0-9]+)\.([0-9]+)", folder.name)
        if numbers and preference_path({"XDG_STATE_HOME": str(folder)}).is_file():
            found.append(tuple(int(number) for number in numbers.groups()))
    current = tuple(int(number) for number in version.split("."))
    earlier = [candidate for candidate in found if candidate < current]
    return ".".join(str(number) for number in max(earlier)) if earlier else None


@dataclass(frozen=True)
class NewCampaignTarget:
    """An explicit request to found one absent campaign after the runtime Hello."""

    campaign: UUID
    preset: Literal[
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
    ]
    # The player has no saved game: the campaign only stands behind the title.
    first_launch: bool = False
    # The version that holds the player's earlier game, where this one has none.
    earlier_version: str | None = None
    seed: int | None = None


@dataclass(frozen=True)
class OpenCampaignTarget:
    """An explicit existing-only campaign request; it never authorizes founding."""

    campaign: UUID


def _new_target(campaign: UUID, preset: str | None) -> NewCampaignTarget:
    if preset is None or preset == "standard":
        return NewCampaignTarget(campaign, "standard")
    if preset == "national-economy":
        return NewCampaignTarget(campaign, "national-economy")
    if preset == "national-world":
        return NewCampaignTarget(campaign, "national-world")
    if preset == "national-world-classes":
        return NewCampaignTarget(campaign, "national-world-classes")
    if preset == "delayed":
        return NewCampaignTarget(campaign, "delayed")
    if preset == "shared-freight-ample":
        return NewCampaignTarget(campaign, "shared-freight-ample")
    if preset == "shared-freight-constrained":
        return NewCampaignTarget(campaign, "shared-freight-constrained")
    if preset == "statewide-baseline":
        return NewCampaignTarget(campaign, "statewide-baseline")
    if preset == "statewide-freight-constraint":
        return NewCampaignTarget(campaign, "statewide-freight-constraint")
    if preset == "statewide-packaging-shortage":
        return NewCampaignTarget(campaign, "statewide-packaging-shortage")
    if preset == "statewide-both":
        return NewCampaignTarget(campaign, "statewide-both")
    if preset == "statewide-maintenance-baseline":
        return NewCampaignTarget(campaign, "statewide-maintenance-baseline")
    if preset == "statewide-maintenance-labor-shortage":
        return NewCampaignTarget(campaign, "statewide-maintenance-labor-shortage")
    if preset == "statewide-maintenance-parts-shortage":
        return NewCampaignTarget(campaign, "statewide-maintenance-parts-shortage")
    if preset == "statewide-maintenance-both":
        return NewCampaignTarget(campaign, "statewide-maintenance-both")
    if preset == "organize-in-wayne":
        return NewCampaignTarget(campaign, "organize-in-wayne")
    raise ObserverLaunchError("unknown material scenario preset")


def select_initial_target(
    environment: Mapping[str, str],
    *,
    state_file: Path,
    explicit: str | None = None,
    new: bool = False,
    preset: str | None = None,
    seed: int | None = None,
) -> NewCampaignTarget | OpenCampaignTarget:
    """Choose New or Open without writing the saved continuation pointer."""
    if new:
        if explicit is not None:
            raise ObserverLaunchError("new and existing campaign targets are mutually exclusive")
        return replace(_new_target(uuid4(), preset), seed=seed)
    if seed is not None:
        raise ObserverLaunchError("--seed applies only to a new campaign; use --new")
    selected = explicit if explicit is not None else environment.get("BABYLON_CAMPAIGN_ID")
    if selected is None:
        try:
            if state_file.stat().st_size > 64:
                raise ObserverLaunchError("saved campaign preference is oversized")
            selected = state_file.read_text(encoding="ascii").strip()
        except FileNotFoundError:
            return replace(_new_target(uuid4(), preset), first_launch=preset is None)
        except (OSError, UnicodeError) as error:
            raise ObserverLaunchError("cannot read saved campaign preference") from error
    if preset is not None:
        raise ObserverLaunchError("--preset applies only to a new campaign; use --new")
    return OpenCampaignTarget(_campaign(selected))


def _clean_environment(environment: Mapping[str, str]) -> dict[str, str]:
    return {
        key: value
        for key, value in environment.items()
        if not key.upper().startswith("PG")
        and not key.startswith(
            ("BABYLON_NATIONAL_STORAGE_", "BABYLON_STORAGE_", "BABYLON_POSTGRES_")
        )
        and key
        not in {
            "BABYLON_RUNTIME_DSN",
            "BABYLON_OBSERVER_DSN",
            "BABYLON_READER_DSN",
            "BABYLON_SESSION_STDIO",
            "BABYLON_CAMPAIGN_ID",
            "BABYLON_DOSSIER_DEMO_PASSWORD",
        }
    }


# The game's programs give freed memory back at once. By default their allocator keeps it a while, and a
# program that rests between turns kept over a gigabyte that it had finished with (ADR465).
MEMORY_ENVIRONMENT: Final[Mapping[str, str]] = {"MIMALLOC_PURGE_DELAY": "0"}


def child_environments(
    environment: Mapping[str, str],
    credentials: ReaderCredentials,
) -> tuple[dict[str, str], dict[str, str]]:
    """Separate writer and reader authority; only client arguments select a target."""
    common = {**_clean_environment(environment), **MEMORY_ENVIRONMENT}
    runtime = {
        **common,
        "BABYLON_RUNTIME_DSN": environment.get("BABYLON_RUNTIME_DSN", DEFAULT_RUNTIME_DSN),
    }
    client = {
        **common,
        # EnvFilter replaces an identical target with its last directive.
        # Keep ambient engine filters; observer capture is always explicit.
        "RUST_LOG": f"{environment.get('RUST_LOG', '').strip() or 'warn'},{OBSERVER_CAPTURE_FILTER}",
        "BABYLON_SESSION_STDIO": "1",
        "BABYLON_OBSERVER_DSN": credentials.observer_dsn,
        "BABYLON_READER_DSN": credentials.known_dsn,
    }
    for name in ("BABYLON_LOCAL_NARRATION", "BABYLON_NARRATOR_DATA_HOME"):
        runtime.pop(name, None)
    for name in ("BABYLON_LLAMA_SERVER", "BABYLON_D1_WEIGHTS"):
        client.pop(name, None)
        if runtime.get("BABYLON_DECISION_MODEL") == "0" or runtime.get("BABYLON_NO_MODELS") == "1":
            runtime.pop(name, None)
    return runtime, client


def _target_parameters(dsn: str) -> dict[str, str]:
    try:
        parameters: dict[str, str] = {}
        for key, value in conninfo_to_dict(dsn).items():
            if not isinstance(value, str):
                raise ValueError("connection parameter must be text")
            parameters[key] = value
        host = parameters.get("host", "")
        if not (host.startswith("/") or ipaddress.ip_address(host).is_loopback):
            raise ValueError("not loopback")
        if set(parameters) - {"host", "port", "dbname", "user", "password"}:
            raise ValueError("unsupported startup parameter")
        if not all(parameters.get(key) for key in ("port", "dbname", "user", "password")):
            raise ValueError("incomplete explicit connection")
        if not 0 < int(parameters["port"]) <= 65_535:
            raise ValueError("invalid port")
    except (psycopg.Error, ValueError) as error:
        raise ObserverLaunchError(
            "runtime DSN requires one explicit local database target"
        ) from error
    return parameters


def provision_readers(runtime_dsn: str) -> ReaderCredentials:
    """Provision only local LOGIN memberships after Rust installs the reader schemas."""
    parameters = _target_parameters(runtime_dsn)
    try:
        with psycopg.connect(runtime_dsn, connect_timeout=10, options="") as connection:
            for name, group, password in READ_LOGINS:
                if (
                    connection.execute(
                        "SELECT 1 FROM pg_catalog.pg_roles WHERE rolname = %s", (name,)
                    ).fetchone()
                    is None
                ):
                    connection.execute(
                        sql.SQL(
                            "CREATE ROLE {} LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS"
                        ).format(sql.Identifier(name))
                    )
                connection.execute(
                    sql.SQL(
                        "ALTER ROLE {} LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS PASSWORD {}"
                    ).format(sql.Identifier(name), sql.Literal(password))
                )
                connection.execute(
                    sql.SQL("GRANT {} TO {}").format(sql.Identifier(group), sql.Identifier(name))
                )
                connection.execute(
                    sql.SQL("GRANT SET ON PARAMETER event_triggers TO {}").format(
                        sql.Identifier(name)
                    )
                )
    except psycopg.Error as error:
        raise ObserverLaunchError("local observer read-role provisioning failed") from error
    targets = {key: parameters[key] for key in ("host", "port", "dbname")}
    dsns = [
        make_conninfo(**targets, user=name, password=password) for name, _, password in READ_LOGINS
    ]
    return ReaderCredentials(dsns[0], dsns[1])


def _run(args: list[str], root: Path, environment: Mapping[str, str], label: str) -> None:
    try:
        subprocess.run(args, cwd=root, env=dict(environment), check=True)
    except (OSError, subprocess.CalledProcessError) as error:
        raise ObserverLaunchError(f"{label} failed") from error


def database_reachable(runtime_dsn: str) -> bool:
    """Check the exact local database with a short read-only connection."""
    _target_parameters(runtime_dsn)
    try:
        with psycopg.connect(runtime_dsn, connect_timeout=3, options="") as connection:
            connection.execute("SET TRANSACTION READ ONLY")
            connection.execute("SELECT 1")
    except psycopg.Error:
        return False
    return True


def prepare(
    root: Path, environment: Mapping[str, str], *, no_build: bool, distribution: bool = False
) -> tuple[Path, Path, ReaderCredentials]:
    """Start the local DB and install Rust authority before any client connects."""
    runtime_dsn = environment.get("BABYLON_RUNTIME_DSN", DEFAULT_RUNTIME_DSN)
    _target_parameters(runtime_dsn)
    common = _clean_environment(environment)
    target = Path(environment.get("CARGO_TARGET_DIR", "target"))
    if not target.is_absolute():
        target = root / "rust" / target
    common["CARGO_TARGET_DIR"] = str(target)
    binary_dir = root / "bin" if distribution else target / "debug"
    runtime, client = binary_dir / "babylon-runtime", binary_dir / "babylon-client"
    if not database_reachable(runtime_dsn):
        if distribution or _target_parameters(runtime_dsn) != _target_parameters(
            DEFAULT_RUNTIME_DSN
        ):
            raise ObserverLaunchError(
                "requested local database is unavailable; start or create that database and retry"
            )
        _run(["mise", "run", "db:up"], root, common, "local database startup")
        if not database_reachable(runtime_dsn):
            raise ObserverLaunchError("default local database is still unavailable after db:up")
    if not no_build and not distribution:
        _run(
            [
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
            ],
            root / "rust",
            common,
            "observer build",
        )
    writer = {**common, "BABYLON_RUNTIME_DSN": runtime_dsn}
    # Rust classifies and verifies the exact fresh/current schema before any
    # schema, reference, or role mutation. An incompatible database refuses.
    _run([str(runtime), "bootstrap"], root, writer, "Rust current schema bootstrap")
    _run([str(runtime), "provision-readers"], root, writer, "reader role provisioning")
    return runtime, client, provision_readers(runtime_dsn)


def _stop(child: subprocess.Popen[bytes]) -> None:
    if child.poll() is None:
        try:
            child.terminate()
        except ProcessLookupError:
            pass  # The exact child exited between poll and signal; still reap it.
        try:
            child.wait(timeout=CHILD_SIGNAL_WAIT_SECONDS)
        except subprocess.TimeoutExpired:
            try:
                child.kill()
            except ProcessLookupError:
                pass
            try:
                child.wait(timeout=CHILD_SIGNAL_WAIT_SECONDS)
            except subprocess.TimeoutExpired as error:
                raise ObserverLaunchError(
                    "observer child did not exit after bounded shutdown; "
                    "reopen the campaign to reconcile committed progress"
                ) from error


# What names the folder of the saved full views, and the game whose views they are.
VIEW_PLACE = ("HOME", "XDG_CACHE_HOME", "BABYLON_GAME_VERSION")


def _start_projections(
    binary: Path,
    root: Path,
    writer: Mapping[str, str],
    reader: Mapping[str, str],
) -> subprocess.Popen[bytes] | None:
    """Start the independent publisher of the economic records."""
    environment = {
        **MEMORY_ENVIRONMENT,
        "BABYLON_RUNTIME_DSN": writer["BABYLON_RUNTIME_DSN"],
        "BABYLON_OBSERVER_DSN": reader["BABYLON_OBSERVER_DSN"],
    }
    # It saves each period's full view where the client looks for it (ADR399).
    environment |= {name: reader[name] for name in VIEW_PLACE if name in reader}
    try:
        return subprocess.Popen(
            [str(binary), "watch-database", "--session-stdin"],
            cwd=root,
            env=environment,
            stdin=subprocess.PIPE,
            stdout=subprocess.DEVNULL,
            stderr=None,
            close_fds=True,
        )
    except OSError:
        print(
            "Economic projections could not start. A later session can catch up.", file=sys.stderr
        )
        return None


class _Publisher:
    """The publisher of the economic records, started again whenever it stops while the game is open.

    The system stops it first when memory runs out. It loses nothing: it goes on from the committed periods.
    """

    def __init__(self, start: Callable[[], subprocess.Popen[bytes] | None]) -> None:
        self._start = start
        self.child = start()
        self._started = time.monotonic()

    def keep(self) -> None:
        if self.child is not None and self.child.poll() is None:
            return
        if time.monotonic() - self._started < PUBLISHER_REST_SECONDS:
            return
        if self.child is not None:
            code = self.child.returncode
            print(
                f"Economic projections stopped with code {code}. Starting them again.",
                file=sys.stderr,
            )
            if self.child.stdin is not None:
                self.child.stdin.close()
        self.child = self._start()
        self._started = time.monotonic()


def _play_until_closed(client: subprocess.Popen[bytes], publisher: _Publisher | None) -> int:
    """Wait for the window to close, however long that takes, and keep its helper going meanwhile."""
    if publisher is None:
        return client.wait()
    while True:
        try:
            return client.wait(timeout=PUBLISHER_LOOK_SECONDS)
        except subprocess.TimeoutExpired:
            publisher.keep()


def _finish_projections(child: subprocess.Popen[bytes]) -> None:
    """Allow final committed periods to publish, then reap this exact owned child."""
    try:
        assert child.stdin is not None
        try:
            child.stdin.write(b"Q")
            child.stdin.flush()
        except BrokenPipeError:
            pass
        finally:
            try:
                child.stdin.close()
            except BrokenPipeError:
                pass
        code = child.wait(timeout=15)
        if code:
            print(f"Economic projections stopped with code {code}.", file=sys.stderr)
    except subprocess.TimeoutExpired:
        print("Economic projections will resume from committed periods on launch.", file=sys.stderr)
    finally:
        _stop(child)


def _finish_runtime(child: subprocess.Popen[bytes]) -> int:
    """After client EOF, allow one graceful commit/close window before signals."""
    try:
        return child.wait(timeout=RUNTIME_SHUTDOWN_GRACE_SECONDS)
    except subprocess.TimeoutExpired as error:
        _stop(child)
        raise ObserverLaunchError(
            "runtime shutdown deadline exceeded; "
            "reopen the campaign to reconcile committed progress"
        ) from error


def run_lifecycle(
    runtime: Path,
    root: Path,
    environment: Mapping[str, str],
    defines: Path,
    target: NewCampaignTarget | OpenCampaignTarget,
    timings_us: dict[str, int] | None = None,
    *,
    operation_timeout: float = RUNTIME_SHUTDOWN_GRACE_SECONDS,
    mods: Path | None = None,
    last_period: int = 1,
    advance: bool | None = None,
) -> tuple[str, dict[str, object]]:
    """Exercise the installed lifecycle protocol with one bounded native process.

    A new game plays its first period and an opened one plays none, unless `advance` says otherwise. The
    process must leave the game at `last_period`.
    """
    if (
        type(operation_timeout) not in {int, float}
        or not math.isfinite(operation_timeout)
        or operation_timeout <= 0
    ):
        raise ObserverLaunchError("lifecycle operation deadline must be finite and positive")
    child = subprocess.Popen(
        [
            str(runtime),
            "session",
            "--stdio",
            "--defines",
            str(defines),
            *(["--mods", str(mods)] if mods is not None else []),
        ],
        cwd=root,
        env=dict(environment),
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE,
    )
    assert child.stdin is not None and child.stdout is not None
    output = child.stdout
    buffer = b""

    def scope_matches(actual: object, expected: dict[str, object]) -> bool:
        return (
            isinstance(actual, dict)
            and set(actual) == {"epoch", "campaign_id"}
            and type(actual.get("epoch")) is int
            and actual == expected
        )

    def receive(
        kind: str,
        request_id: int | None = None,
        *,
        advance_scope: dict[str, object] | None = None,
        advance_tick: int | None = None,
    ) -> dict[str, object]:
        nonlocal buffer
        deadline = time.monotonic() + operation_timeout
        stage_index = 0
        while True:
            while b"\n" not in buffer:
                if len(buffer) >= 4096:
                    raise ObserverLaunchError(
                        "installation check received an oversized protocol row"
                    )
                remaining = deadline - time.monotonic()
                if remaining <= 0 or not select.select([output], [], [], remaining)[0]:
                    raise ObserverLaunchError(
                        "installation check timed out waiting for the runtime"
                    )
                chunk = os.read(output.fileno(), 4096)
                if not chunk:
                    raise ObserverLaunchError(
                        "installation check runtime exited before acknowledgement"
                    )
                buffer += chunk
            line, buffer = buffer.split(b"\n", 1)
            if len(line) >= 4096:
                raise ObserverLaunchError("installation check received an oversized protocol row")
            message = json.loads(line)
            if not isinstance(message, dict):
                raise ObserverLaunchError("installation check received an invalid protocol row")
            if message.get("type") == "error":
                raise ObserverLaunchError(
                    f"installation check runtime refused: {message.get('code')}"
                )
            if message.get("type") == "advance_progress":
                if (
                    kind != "committed"
                    or advance_scope is None
                    or advance_tick is None
                    or set(message) != {"type", "request_id", "scope", "resolve_tick", "stage"}
                    or type(message.get("request_id")) is not int
                    or message.get("request_id") != request_id
                    or not scope_matches(message.get("scope"), advance_scope)
                    or type(message.get("resolve_tick")) is not int
                    or message.get("resolve_tick") != advance_tick
                    or stage_index >= len(ADVANCE_STAGES)
                    or message.get("stage") != ADVANCE_STAGES[stage_index]
                ):
                    raise ObserverLaunchError(
                        "installation check received invalid advance progress"
                    )
                stage_index += 1
                continue
            if (
                message.get("type") == kind
                and (request_id is None or type(message.get("request_id")) is int)
                and message.get("request_id") == request_id
            ):
                if kind == "committed" and stage_index != len(ADVANCE_STAGES):
                    raise ObserverLaunchError("installation check commit omitted advance stages")
                return message
            if message.get("type") not in {"switching", "archive_progress"}:
                raise ObserverLaunchError(
                    "installation check received an unexpected protocol response"
                )

    def send(kind: str, request_id: int, scope: object, **fields: object) -> None:
        assert child.stdin is not None
        row = {
            "type": kind,
            "protocol_version": RUNTIME_SESSION_PROTOCOL_VERSION,
            "request_id": request_id,
            "scope": scope,
            **fields,
        }
        child.stdin.write(json.dumps(row).encode("ascii") + b"\n")
        child.stdin.flush()

    try:
        hello = receive("hello")
        if (
            type(hello.get("protocol_version")) is not int
            or hello.get("protocol_version") != RUNTIME_SESSION_PROTOCOL_VERSION
        ):
            raise ObserverLaunchError(
                f"installation check requires runtime session protocol {RUNTIME_SESSION_PROTOCOL_VERSION}"
            )
        if not scope_matches(hello.get("scope"), {"epoch": 0, "campaign_id": None}):
            raise ObserverLaunchError("installation check Hello changed campaign scope")
        new = isinstance(target, NewCampaignTarget)
        requested = {"type": "new" if new else "open", "campaign_id": str(target.campaign)}
        if isinstance(target, NewCampaignTarget):
            requested["preset"] = target.preset
        opening_started = time.monotonic_ns()
        send("switch", 1, hello["scope"], target=requested)
        ready = receive("ready", 1)
        if timings_us is not None:
            timings_us["opening" if new else "reopen"] = (
                time.monotonic_ns() - opening_started
            ) // 1000
        tail = ready["tail"]
        scope = ready["scope"]
        if not isinstance(scope, dict) or not scope_matches(
            scope, {"epoch": 1, "campaign_id": str(target.campaign)}
        ):
            raise ObserverLaunchError("installation check Ready changed campaign scope")
        foundation = ready.get("foundation_digest")
        if not isinstance(foundation, str) or re.fullmatch(r"[0-9a-f]{64}", foundation) is None:
            raise ObserverLaunchError("installation check foundation identity was absent")
        if new:
            if (
                not isinstance(tail, dict)
                or type(tail.get("resolve_tick")) is not int
                or tail != {"resolve_tick": 0, "tick_content_hash": None, "world_hash": None}
            ):
                raise ObserverLaunchError(
                    "installation check New did not return an empty durable tail"
                )
        advanced = new if advance is None else advance
        if advanced:
            advance_started = time.monotonic_ns()
            send("advance", 2, scope, expected_tail=tail)
            committed = receive("committed", 2, advance_scope=scope, advance_tick=last_period)
            if timings_us is not None:
                timings_us["advance_commit_ack"] = (time.monotonic_ns() - advance_started) // 1000
            if not scope_matches(committed.get("scope"), scope):
                raise ObserverLaunchError("installation check commit changed campaign scope")
            tail = committed["tail"]
        if not isinstance(tail, dict):
            raise ObserverLaunchError("installation check durable tail is not an object")
        if (
            type(tail.get("resolve_tick")) is not int
            or tail.get("resolve_tick") != last_period
            or type(tail.get("tick_content_hash")) is not str
            or re.fullmatch(r"[0-9a-f]{64}", tail["tick_content_hash"]) is None
            or type(tail.get("world_hash")) is not str
            or re.fullmatch(r"[0-9a-f]{64}", tail["world_hash"]) is None
        ):
            raise ObserverLaunchError(
                "installation check did not observe one hashed committed period"
            )
        stop_id = 3 if advanced else 2
        send("stop", stop_id, scope)
        stopped = receive("stopped", stop_id)
        if not scope_matches(stopped.get("scope"), scope):
            raise ObserverLaunchError("installation check Stop changed campaign scope")
        child.stdin.close()
        if _finish_runtime(child) != 0:
            raise ObserverLaunchError("installation check runtime shutdown failed")
        return foundation, tail
    finally:
        if not child.stdin.closed:
            child.stdin.close()
        if child.poll() is None:
            _finish_runtime(child)
        child.stdout.close()


def _national_economy_status(
    client: Path,
    root: Path,
    reader: Mapping[str, str],
    campaign: UUID,
    expected: tuple[str, dict[str, object]],
    preset: str = "national-world",
) -> dict[str, object]:
    """Read the authenticated economic consumer after a real process restart."""
    result = subprocess.run(
        [str(client), "--headless", "--campaign", str(campaign), "economy", "status"],
        cwd=root,
        env=dict(reader),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=False,
        timeout=RUNTIME_SHUTDOWN_GRACE_SECONDS,
    )
    if result.returncode != 0:
        said = " | ".join(result.stderr.strip().splitlines()[-STATUS_STDERR_LINES:])
        for key, secret in reader.items():
            if key.endswith("_DSN") and secret:
                said = said.replace(secret, "<reader setting>")
        said = re.sub(r"(password\s*=\s*)\S+", r"\1<redacted>", said)
        raise ObserverLaunchError(
            f"national economy status refused (exit {result.returncode}): {said or 'no stderr'}"
        )
    status = json.loads(result.stdout)
    exact = {
        "record": "economy-status",
        "schema_version": 2,
        "campaign_id": str(campaign),
        "resolve_tick": 1,
        "foundation_digest": expected[0],
        "tick_content_hash": expected[1]["tick_content_hash"],
        "visibility": "full_observer",
        "duration": dict(CAMPAIGN_DURATIONS[preset]),
        "county_count": 3144,
        "exact_national_roster": True,
        "domestic_household_locations": HOUSEHOLD_LOCATIONS[preset][0],
        "households_cover_national_roster": HOUSEHOLD_LOCATIONS[preset][1],
        "completed_material_balance": True,
    }
    if not isinstance(status, dict):
        raise ObserverLaunchError(
            "national economic snapshot has incomplete scope or mismatched identity: "
            "the status is not an object"
        )
    wrong = [
        key
        for key, value in exact.items()
        if type(status.get(key)) is not type(value) or status[key] != value
    ]
    if wrong:
        shown = "; ".join(f"{key} is {status.get(key)!r}, expected {exact[key]!r}" for key in wrong)
        raise ObserverLaunchError(
            f"national economic snapshot has incomplete scope or mismatched identity: {shown}"
        )
    positive = (
        "household_cohorts",
        "sites",
        "household_goods_accounts",
        "household_service_accounts",
        "completed_household_goods_accounts",
        "completed_household_service_accounts",
        "price_accounts",
    )
    if any(type(status.get(key)) is not int or status[key] <= 0 for key in positive):
        raise ObserverLaunchError(
            "national economic snapshot has no completed household or market accounts"
        )
    if any(
        type(status.get(key)) is not str or re.fullmatch(r"[0-9a-f]{64}", status[key]) is None
        for key in ("nominal_world_hash", "envelope_digest")
    ):
        raise ObserverLaunchError("national economic snapshot lacks authenticated hash evidence")
    if status["nominal_world_hash"] != expected[1]["world_hash"]:
        raise ObserverLaunchError(
            "national economic snapshot has incomplete scope or mismatched identity: "
            f"nominal_world_hash is {status['nominal_world_hash']}, "
            f"tick 1 recorded {expected[1]['world_hash']}"
        )
    if type(status.get("read_elapsed_us")) is not int or status["read_elapsed_us"] < 0:
        raise ObserverLaunchError("national economic snapshot has invalid read timing")
    return status


def city_pd_answer(environment: Mapping[str, str]) -> dict[str, object]:
    """The last thing the game wrote down about asking City PD's model, which must be an answer."""
    log = preference_path(environment).with_name("decision-log.jsonl")
    try:
        entry = json.loads(log.read_text(encoding="utf-8").splitlines()[-1])
    except (OSError, IndexError, ValueError) as error:
        raise ObserverLaunchError(f"City PD's model was never asked: no answer in {log}") from error
    if entry.get("asked") is not True or not entry.get("odds"):
        raise ObserverLaunchError(f"City PD's model gave no odds: {entry.get('reason')}")
    return {key: entry[key] for key in ("source_period", "running", "millis", "odds")}


def play_on_the_decision_model(
    runtime: Path, root: Path, writer: Mapping[str, str], campaign: UUID
) -> dict[str, object]:
    """Play the second period, the first that City PD can pay for, on the model's answer.

    The save must then open to the same period with no model installed: it stands on its own record.
    """
    target = OpenCampaignTarget(campaign)
    played = run_lifecycle(
        runtime, root, writer, Path("/dev/null"), target, last_period=2, advance=True
    )
    answer = city_pd_answer(writer)
    if answer["source_period"] != 1:
        raise ObserverLaunchError("City PD's model answered another period")
    without = {
        **writer,
        "BABYLON_LLAMA_SERVER": "/dev/null/none",
        "BABYLON_D1_WEIGHTS": "/dev/null",
    }
    if run_lifecycle(runtime, root, without, Path("/dev/null"), target, last_period=2) != played:
        raise ObserverLaunchError("a period played on the model opened differently without it")
    return answer


def check_installation(
    runtime: Path,
    client: Path,
    root: Path,
    writer: Mapping[str, str],
    reader: Mapping[str, str],
    defines: Path,
    preset: str | None,
    mods: Path | None = None,
    *,
    decision_model_required: bool = False,
) -> int:
    """Prove New, one period, process restart, Open, and the real native reader."""
    campaign = uuid4()
    target = _new_target(campaign, preset)
    timings_us: dict[str, int] = {}
    first = run_lifecycle(runtime, root, writer, defines, target, timings_us=timings_us, mods=mods)
    reopened = run_lifecycle(
        runtime,
        root,
        writer,
        Path("/dev/null"),
        OpenCampaignTarget(campaign),
        timings_us=timings_us,
    )
    if reopened != first:
        raise ObserverLaunchError(
            "installation check reopened a different foundation or durable tail"
        )
    result = subprocess.run(
        [str(client), "--headless", "--campaign", str(campaign), "tick", "status"],
        cwd=root,
        env=dict(reader),
        stdin=subprocess.DEVNULL,
        capture_output=True,
        text=True,
        check=True,
        timeout=RUNTIME_SHUTDOWN_GRACE_SECONDS,
    )
    status = json.loads(result.stdout)
    if (
        not isinstance(status, dict)
        or status.get("campaign_id") != str(campaign)
        or (
            type(status.get("durable_tick")) is not int
            or status.get("durable_tick") != 1
            or status.get("tick_content_hash") != first[1]["tick_content_hash"]
        )
    ):
        raise ObserverLaunchError(
            "installation check native reader disagrees with the committed period"
        )
    economy_snapshot = (
        _national_economy_status(client, root, reader, campaign, first, target.preset)
        if target.preset in HOUSEHOLD_LOCATIONS
        else None
    )
    city_pd = (
        play_on_the_decision_model(runtime, root, writer, campaign)
        if decision_model_required
        else None
    )
    print(
        json.dumps(
            {
                "check": "passed",
                "campaign_id": str(campaign),
                "preset": target.preset,
                "periods": 2 if city_pd is not None else 1,
                "foundation_digest": first[0],
                "tail": first[1],
                "reopened_without_defines": True,
                "lifecycle_timings_us": timings_us,
                **({"economy_snapshot": economy_snapshot} if economy_snapshot is not None else {}),
                **({"city_pd_model": city_pd} if city_pd is not None else {}),
            }
        )
    )
    return 0


def run_pair(
    runtime_binary: Path,
    client_binary: Path,
    root: Path,
    runtime_environment: Mapping[str, str],
    client_environment: Mapping[str, str],
    *,
    defines_path: Path,
    initial_target: NewCampaignTarget | OpenCampaignTarget,
    mods_path: Path | None = None,
    analytics_binary: Path | None = None,
    on_publisher_started: Callable[[subprocess.Popen[bytes]], None] | None = None,
    qualification_control: Path | None = None,
    on_started: Callable[[subprocess.Popen[bytes], subprocess.Popen[bytes]], None] | None = None,
    on_spawned: Callable[[Literal["runtime", "client"], subprocess.Popen[bytes]], None]
    | None = None,
    on_stopped: Callable[[], None] | None = None,
) -> int:
    """Cross-connect two anonymous pipes; the parent never reads or forwards protocol bytes."""
    if (qualification_control is None) != (on_started is None):
        raise ObserverLaunchError(
            "qualification requires its control socket and owned-process observer"
        )
    if (on_spawned is not None or on_stopped is not None) and on_started is None:
        raise ObserverLaunchError("qualification process observations require the owned pair")
    if qualification_control is not None and not qualification_control.is_absolute():
        raise ObserverLaunchError("qualification control socket must be absolute")
    descriptors: list[int] = []
    publisher: _Publisher | None = None
    runtime: subprocess.Popen[bytes] | None = None
    client: subprocess.Popen[bytes] | None = None
    runtime_shutdown_started = False
    try:
        requests = os.pipe()
        descriptors.extend(requests)
        responses = os.pipe()
        descriptors.extend(responses)
        runtime_args = [str(runtime_binary), "session", "--stdio", "--defines", str(defines_path)]
        if mods_path is not None:
            runtime_args += ["--mods", str(mods_path)]
        runtime = subprocess.Popen(
            runtime_args,
            cwd=root,
            env=dict(runtime_environment),
            stdin=requests[0],
            stdout=responses[1],
            stderr=None,
            close_fds=True,
        )
        if on_spawned is not None:
            on_spawned("runtime", runtime)
        if isinstance(initial_target, NewCampaignTarget):
            client_args = [
                str(client_binary),
                "--new-campaign",
                str(initial_target.campaign),
                "--preset",
                initial_target.preset,
            ]
            if initial_target.seed is not None:
                client_args += ["--seed", str(initial_target.seed)]
            if initial_target.first_launch:
                client_args.append("--first-launch")
                if initial_target.earlier_version is not None:
                    client_args += ["--earlier-game", initial_target.earlier_version]
        else:
            client_args = [str(client_binary), "--campaign", str(initial_target.campaign)]
        if qualification_control is not None:
            client_args.extend(["--qualification-control", str(qualification_control)])
        client = subprocess.Popen(
            client_args,
            cwd=root,
            env=dict(client_environment),
            stdin=responses[0],
            stdout=requests[1],
            stderr=None,
            close_fds=True,
        )
        if on_spawned is not None:
            on_spawned("client", client)
        for descriptor in descriptors:
            os.close(descriptor)
        descriptors.clear()
        if analytics_binary is not None:
            publisher = _Publisher(
                partial(
                    _start_projections,
                    analytics_binary,
                    root,
                    runtime_environment,
                    client_environment,
                )
            )
        if on_publisher_started is not None:
            if publisher is None or publisher.child is None:
                raise ObserverLaunchError("qualified session cannot start its economic publisher")
            on_publisher_started(publisher.child)
        if on_started is not None:
            # Bind these actual owned children only after parent pipe ends are
            # closed. A failed observation follows the same exact-child cleanup.
            on_started(runtime, client)
        # The user may keep the game open indefinitely. The client bounds its
        # explicit Quit handshake; closing it also sends EOF through the pipe.
        try:
            if on_started is None:
                client_code = _play_until_closed(client, publisher)
            else:
                client_code = client.wait(timeout=RUNTIME_SHUTDOWN_GRACE_SECONDS)
        except subprocess.TimeoutExpired:
            raise ObserverLaunchError(
                "qualification native client did not exit within shutdown grace"
            ) from None
        runtime_shutdown_started = True
        runtime_code = _finish_runtime(runtime)
        return client_code if client_code != 0 else runtime_code
    except OSError as error:
        raise ObserverLaunchError("cannot start observer processes") from error
    finally:
        for descriptor in descriptors:
            os.close(descriptor)
        try:
            try:
                if client is not None:
                    _stop(client)
            finally:
                if runtime is not None and not runtime_shutdown_started:
                    _finish_runtime(runtime)
        finally:
            if publisher is not None and publisher.child is not None:
                _finish_projections(publisher.child)
            if on_stopped is not None and all(
                child is None or child.poll() is not None for child in (client, runtime)
            ):
                on_stopped()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    identity = parser.add_mutually_exclusive_group()
    identity.add_argument("--campaign", help="open this exact campaign UUID")
    identity.add_argument(
        "--new", action="store_true", help="start another campaign and preserve prior worlds"
    )
    parser.add_argument("--no-build", action="store_true", help="use existing native binaries")
    parser.add_argument("--distribution", action="store_true", help=argparse.SUPPRESS)
    parser.add_argument(
        "--stop-database", action="store_true", help="stop this preview's database and retain saves"
    )
    parser.add_argument(
        "--smoke",
        action="store_true",
        help="verify New, one period, restart, and native reads without a window",
    )
    parser.add_argument(
        "--decision-model",
        action="store_true",
        help="with --smoke, fetch City PD's decision model first and require its answer",
    )
    parser.add_argument(
        "--defines",
        type=Path,
        default=DEFAULT_DEFINES,
        help="TOML values for new Michigan controls; national uses pinned policy, Open uses saved parameters",
    )
    parser.add_argument(
        "--mods",
        type=Path,
        help="folder of .bsl rule files a new national game adds; Open runs its saved rules",
    )
    parser.add_argument(
        "--preset",
        choices=(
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
        ),
        help="choose a new world's material preset; requires New rather than Open",
    )
    parser.add_argument(
        "--seed",
        type=int,
        help="the whole number a new campaign's dice are rolled from; without it, the tests' own",
    )
    args = parser.parse_args(argv)
    try:
        environment = dict(os.environ)
        if args.stop_database:
            if not args.distribution:
                raise ObserverLaunchError(
                    "--stop-database is available in the downloadable preview"
                )
            _run(
                [*distribution_compose(ROOT), "stop", "babylon-pg"],
                ROOT,
                distribution_docker_environment(ROOT, environment),
                "preview database stop",
            )
            return 0
        if args.mods is None:
            args.mods = distribution_mods(ROOT, environment) if args.distribution else DEFAULT_MODS
        user_environment = environment
        if args.distribution:
            environment = distribution_environment(ROOT, user_environment)
            if args.decision_model or not args.smoke:
                if not prepare_decision_model(user_environment, required=args.decision_model):
                    # Fail closed even if a damaged managed file remains on disk.
                    environment["BABYLON_DECISION_MODEL"] = "0"
        initial_target = None
        if args.smoke and args.campaign is not None:
            raise ObserverLaunchError("--smoke creates a new campaign and cannot use --campaign")
        if args.smoke and args.seed is not None:
            raise ObserverLaunchError("--smoke keeps the fixed dice and cannot use --seed")
        if not args.smoke:
            initial_target = select_initial_target(
                environment,
                state_file=preference_path(environment),
                explicit=args.campaign,
                new=args.new,
                preset=args.preset,
                seed=args.seed,
            )
            if (
                args.distribution
                and isinstance(initial_target, NewCampaignTarget)
                and initial_target.first_launch
            ):
                version, _ = distribution_identity(ROOT)
                initial_target = replace(
                    initial_target, earlier_version=earlier_game_version(environment, version)
                )
        runtime, client, credentials = prepare(
            ROOT, environment, no_build=args.no_build, distribution=args.distribution
        )
        writer_environment, reader_environment = child_environments(environment, credentials)
        if args.smoke:
            return check_installation(
                runtime,
                client,
                ROOT,
                writer_environment,
                reader_environment,
                args.defines.expanduser().resolve(),
                args.preset,
                args.mods.expanduser().resolve(),
                decision_model_required=args.decision_model,
            )
        assert initial_target is not None
        # Never echo the ambient filter: field selectors may contain private values.
        print(f"Observer log targets enabled: {OBSERVER_CAPTURE_FILTER}", file=sys.stderr)
        download = None
        if args.distribution and environment.get("BABYLON_LOCAL_NARRATION") == "1":
            reader_environment["BABYLON_NARRATOR_DATA_HOME"] = str(
                player_data(user_environment).parent
            )
            download = start_narrator_download(ROOT, user_environment)
        try:
            return run_pair(
                runtime,
                client,
                ROOT,
                writer_environment,
                reader_environment,
                defines_path=args.defines.expanduser().resolve(),
                initial_target=initial_target,
                mods_path=args.mods.expanduser().resolve(),
                analytics_binary=runtime.with_name("babylon-economic-projections"),
            )
        finally:
            if download is not None:
                _stop(download)
    except (ObserverLaunchError, OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"Observer launch refused: {error}", file=sys.stderr)
        return 1
    except KeyboardInterrupt:
        return 130


if __name__ == "__main__":
    raise SystemExit(main())
