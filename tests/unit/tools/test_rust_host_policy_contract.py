"""Repository contract for Babylon's versioned Codex Rust host bundle.

The Babylon policy governs its two leased intermediate build directories.
"""

from __future__ import annotations

import hashlib
import os
import re
import shlex
import shutil
import subprocess
import tarfile
import tomllib
from pathlib import Path

import pytest
import yaml

REPO_ROOT = Path(__file__).resolve().parents[3]
HOST_ROOT = REPO_ROOT / ".codex" / "host"
ADR_KEY = "ADR336_host_policy_v15"
ADR_PATH = REPO_ROOT / "ai" / "decisions" / f"{ADR_KEY}.yaml"
ADR_INDEX_PATH = REPO_ROOT / "ai" / "decisions" / "index.yaml"
POLICY_V12_SHA256 = {
    "cargo": "d1b3dc2124ab6ff0e064034629a6fadde0299b8a820082a80c082b11e66b63a0",
    "cargo-config.py": "efd74452a2c521dfc9a38810e75f6605fadfa987af66f547f3bc89b5077380e0",
    "install.sh": "c6408ed8592248b9aa9c9f4b08a4e3474db5b1ef4d87a8246eb6ac8e411683de",
    "policy.sh": "5a251a80414a41758fbba69b416412205d0f52be86cec3898de115c71ad39019",
    "systemd/codex-rust-babylon.slice": "db18f20360e1b04cf2cd3c2e1a60e6f72df4d23141028c8b0be1e5b533c05da8",
    "systemd/codex-rust-nnsims.slice": "ab60acb7148fb1effd1cf8c4370744a536cd6cc7cbf09eef5bdb0e3083a7d51a",
    "systemd/codex-rust.slice": "54958cafc2b9073b8bdeceda78511a738e70fd78e555e0746741ec8ead4f1171",
}

POLICY_V13_SHA256 = {
    "cargo": "daed14c184f307fbe93a643e0886f1cc2015184e16e619bd9badd7a029f9c504",
    "cargo-config.py": "efd74452a2c521dfc9a38810e75f6605fadfa987af66f547f3bc89b5077380e0",
    "install.sh": "c1df783af6f515675e13b5c83fc1e196e2a75b396b536b03e7ff7e9eb45b7675",
    "policy.sh": "6d92ebafa2b03bbcb6492c1db958846090ee64ee30bdd239fd6c4e1e5b933080",
    "systemd/codex-rust-babylon.slice": "631c681ae9b1a89bf8d3e7163f2bc1e05a983e7cb40aebafe42638a4afa66643",
    "systemd/codex-rust-nnsims.slice": "6745aeecf6603df6fe76aff3d0b02d5f3344de1241635a1139c517b9ef9a3d90",
    "systemd/codex-rust.slice": "52fa6bff4cdaa472d45b003a51215091d2ee29a27ef193e45cf0461f5cfe5647",
    "tests/installer-contract.sh": "f4adb80b4a6c426b0686bf83f486471258a1057cc7f30ffcbd750b93689017cf",
    "tests/policy-contract.sh": "4bb1d4abba225c924fbcd7753c5dd1ccf736cbdaad99a3ce6b6cb782783a6ff0",
}

POLICY_V14_SHA256 = {
    "cargo": "be7cf26b263ca15c8cdde614f49258227a14cce709fb0191428d5fdb02b2f74a",
    "cargo-config.py": "66161ba5bb78db3e5ac578086796bc4a3ff063e0dbeca386cd04762bcc6773f6",
    "install.sh": "1eac44c57c35d78c1ebd285712b3e02c9d5bd766be82f06032f2d370fed88861",
    "policy.sh": "cf5025d22f28dff8f9236c1034e7188bc67b27fe9e4bd457f0ca537ba8ae87c1",
    "systemd/codex-rust-babylon.slice": "204282fb8b403456aa1a85579f78a463395ef44ea1c9892c06a6d27a02eb719e",
    "systemd/codex-rust-nnsims.slice": "fa89db7566aa895dcb85c102483d467e16021a3bad4cea0135326501118bc857",
    "systemd/codex-rust.slice": "cd674d21f9622663e151c39b5bd21ac17183bf43af05b760ac6a090f2d539c28",
    "tests/installer-contract.sh": "3375b0969075fc4c146758887a3e6bea2417dc38ee37ae5f55f61b4e4bdb2e3d",
    "tests/policy-contract.sh": "71320e2385d3184ddbde60360001c1561772f4816d4f7e488544e2301188549c",
}

POLICY_V15_SHA256 = {
    "cargo": "36ada131160aaa9ca828b092620aafc0ac5b7fbd8880b6112882bcb2a4970348",
    "cargo-config.py": "66161ba5bb78db3e5ac578086796bc4a3ff063e0dbeca386cd04762bcc6773f6",
    "install.sh": "1eac44c57c35d78c1ebd285712b3e02c9d5bd766be82f06032f2d370fed88861",
    "policy.sh": "7a3b46f027cc0fcd5bd2e27c76e0caed24b1fe8f553a497e8645ee7680f31ab5",
    "systemd/codex-rust-babylon.slice": "c99b6c7b0fce64ad112fa9e331309e1bb47c4078b70861f0d1d4c50e0d747bde",
    "systemd/codex-rust-nnsims.slice": "58e921cf75bdfb77086373f9b372aa3adad6d280ff93c97c3ac442e4ea847371",
    "systemd/codex-rust.slice": "00d5014807295d3053b60c3990edb5198d2b97cbe5e74d5a0ce9791bb5646cff",
    "tests/installer-contract.sh": "5d25224152f62e4e17e71d2a8831efadb9507cc927a0aa2c1b93632b106dc016",
    "tests/policy-contract.sh": "00c91702f6fcd3e59464f708307a1486195b0a2f0c4823750a115add02b50538",
}
HOST_POLICY_FIXTURES = REPO_ROOT / "tests" / "fixtures" / "host-policy"

_WORKTREE_ENV_FIXTURE = """\
# Test-only support for policy v11's inherited NNS worktree assertions.
codex_fixture_git_root="$(
  /usr/bin/env \
    -u GIT_DIR \
    -u GIT_WORK_TREE \
    -u GIT_COMMON_DIR \
    -u GIT_INDEX_FILE \
    -u GIT_OBJECT_DIRECTORY \
    -u GIT_ALTERNATE_OBJECT_DIRECTORIES \
    -u GIT_NAMESPACE \
    -u GIT_CEILING_DIRECTORIES \
    -u GIT_DISCOVERY_ACROSS_FILESYSTEM \
    -u GIT_CONFIG \
    -u GIT_CONFIG_COUNT \
    -u GIT_CONFIG_PARAMETERS \
    /usr/bin/git -C "$PWD" rev-parse --show-toplevel 2>/dev/null || true
)"
if [ -z "$codex_fixture_git_root" ] || [ ! -d "$codex_fixture_git_root" ]; then
  echo "cannot resolve the NNSims worktree root" >&2
  return 1
fi
if [ -n "${CODEX_WORKTREE_PATH:-}" ] &&
  [ "$(readlink -f -- "$CODEX_WORKTREE_PATH")" != "$(readlink -f -- "$codex_fixture_git_root")" ]; then
  echo "CODEX_WORKTREE_PATH does not name the active Git worktree" >&2
  return 1
fi
codex_fixture_suffix="$(printf '%s' "$codex_fixture_git_root" | sha256sum | cut -c 1-12)"
export COMPOSE_PROJECT_NAME="nnsims_codex_${codex_fixture_suffix}"
export POSTGRES_HOST_PORT=0
unset codex_fixture_git_root codex_fixture_suffix
"""

_SCCACHE_STATS_FIXTURE = """\
#!/bin/sh
# Test-only support for policy v11's inherited NNS cache assertions.
set -eu
script_path="$(readlink -f -- "$0")"
fixture_root="$(dirname -- "$(dirname -- "$(dirname -- "$script_path")")")"
. "$fixture_root/.codex/host/policy.sh"
cache_root="$(codex_rust_cache_root)"
printf 'cache=%s\n' "$(codex_rust_cache_dir nnsims "$cache_root")"
printf 'socket=%s\n' "$(codex_rust_server_socket nnsims "$cache_root")"
printf 'slice=%s\n' "$CODEX_RUST_NNSIMS_SLICE"
"""


def _sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def _bundle_mismatches(root: Path, pins: dict[str, str]) -> list[str]:
    return [
        relative
        for relative, expected in pins.items()
        if not (path := root / relative).is_file() or _sha256(path) != expected
    ]


def _yaml_mapping(path: Path) -> dict[str, object]:
    value = yaml.safe_load(path.read_text(encoding="utf-8"))
    assert isinstance(value, dict)
    return value


def _live_policy_version() -> str:
    policy = (HOST_ROOT / "policy.sh").read_text(encoding="utf-8")
    versions = re.findall(r"^CODEX_RUST_HOST_POLICY_VERSION=([0-9]+)$", policy, re.MULTILINE)
    assert len(versions) == 1
    return versions[0]


def _archive_digests(path: Path) -> dict[str, str]:
    with tarfile.open(path) as archive:
        original = {}
        for member in archive.getmembers():
            if member.isfile():
                file = archive.extractfile(member)
                assert file is not None
                original[member.name] = hashlib.sha256(file.read()).hexdigest()
    return original


@pytest.mark.unit
@pytest.mark.parametrize(
    ("fixture", "pins"),
    (
        ("v12.tar.gz", POLICY_V12_SHA256),
        ("v13.tar.gz", POLICY_V13_SHA256),
        ("v14.tar.gz", POLICY_V14_SHA256),
    ),
)
def test_original_upgrade_fixtures_match_reviewed_bytes(fixture: str, pins: dict[str, str]) -> None:
    """Check each prior installed source byte before exercising the real upgrade."""
    installed = {name: digest for name, digest in pins.items() if not name.startswith("tests/")}
    assert _archive_digests(HOST_POLICY_FIXTURES / fixture) == installed


@pytest.mark.unit
def test_policy_v15_bundle_matches_reviewed_bytes() -> None:
    """A changed bundle must receive review and a new policy version."""
    actual_files = {
        path.relative_to(HOST_ROOT).as_posix() for path in HOST_ROOT.rglob("*") if path.is_file()
    }
    assert actual_files == set(POLICY_V15_SHA256)
    assert _bundle_mismatches(HOST_ROOT, POLICY_V15_SHA256) == []


@pytest.mark.unit
def test_accepted_decision_and_index_name_the_live_policy_version() -> None:
    """A policy bump must update the accepted authority, not only executable bytes."""
    version = _live_policy_version()
    decision = _yaml_mapping(ADR_PATH)[ADR_KEY]
    assert isinstance(decision, dict)
    index = _yaml_mapping(ADR_INDEX_PATH)
    decisions = index["decisions"]
    assert isinstance(decisions, dict)

    title = "Babylon gets a second Cargo build lane on the fast disk"
    assert version == "15"
    assert decision["title"] == title
    assert decision["issue"] == "PER-368"
    assert decisions[ADR_KEY] == {
        "title": title,
        "status": "accepted",
        "date": "2026-11-29",
        "file": ADR_PATH.name,
    }
    toolchain = tomllib.loads((REPO_ROOT / "rust/rust-toolchain.toml").read_text())
    channel = toolchain["toolchain"]["channel"]
    policy = (HOST_ROOT / "policy.sh").read_text()
    assert f"printf '%s\\n' +{channel}" in policy


# Where the shell contracts may stage their storage, most preferred first. GitHub's runners keep
# /tmp on the root mount. systemd mounts /dev/shm as a filesystem of its own, so a runner and a
# developer's machine stage on the same kind of mount.
_CONTRACT_STAGING_CANDIDATES = ("/dev/shm", "/tmp")


def _mount_target(directory: str) -> str:
    """Name the mount point of the filesystem that holds a folder."""
    return subprocess.check_output(
        ["findmnt", "--first-only", "--noheadings", "--output", "TARGET", "--target", directory],
        text=True,
    ).strip()


def _contract_staging() -> tuple[str, str]:
    """Pick the temporary folder the contracts stage storage in, and name the mount that holds it.

    The policy contract names ``/`` as a mounted volume that does not hold lane b's storage. On the
    root mount that is false: the dispatcher rightly admits the storage and the case has nothing to
    refuse. So the staging mount must not be the root mount, and scripts must be able to run there.
    """
    refused = []
    for candidate in _CONTRACT_STAGING_CANDIDATES:
        if not Path(candidate).is_dir() or not os.access(candidate, os.W_OK | os.X_OK):
            refused.append(f"{candidate} is not a writable folder")
        elif os.statvfs(candidate).f_flag & os.ST_NOEXEC:
            refused.append(f"{candidate} is mounted noexec")
        elif (mount := _mount_target(candidate)) == "/":
            refused.append(f"{candidate} lies on the root mount")
        else:
            return candidate, mount
    pytest.fail(
        "the host policy contracts need a temporary folder on a mount of its own where scripts "
        "may run, and none of these serves: " + "; ".join(refused)
    )


@pytest.mark.unit
def test_contract_staging_takes_the_first_folder_off_the_root_mount(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """A folder on the root mount is passed over for the next one."""
    mounts = dict(zip(_CONTRACT_STAGING_CANDIDATES, ("/", "/elsewhere"), strict=True))
    monkeypatch.setattr(os, "access", lambda *_: True)
    monkeypatch.setattr(os, "statvfs", lambda _: os.statvfs_result((0,) * 10))
    monkeypatch.setattr(Path, "is_dir", lambda _: True)
    monkeypatch.setitem(globals(), "_mount_target", mounts.__getitem__)
    assert _contract_staging() == (_CONTRACT_STAGING_CANDIDATES[1], "/elsewhere")


@pytest.mark.unit
def test_contract_staging_refuses_a_machine_with_only_the_root_mount(
    monkeypatch: pytest.MonkeyPatch,
) -> None:
    """Staging on the root mount would leave the contract a case with nothing to refuse."""
    monkeypatch.setattr(os, "access", lambda *_: True)
    monkeypatch.setattr(os, "statvfs", lambda _: os.statvfs_result((0,) * 10))
    monkeypatch.setattr(Path, "is_dir", lambda _: True)
    monkeypatch.setitem(globals(), "_mount_target", lambda _: "/")
    with pytest.raises(pytest.fail.Exception, match="lies on the root mount"):
        _contract_staging()


@pytest.mark.unit
@pytest.mark.parametrize("contract", ("policy-contract.sh", "installer-contract.sh"))
def test_host_shell_contracts_pass(contract: str, tmp_path: Path) -> None:
    """Run the bundle hermetically without installing its NNS-only helpers in Babylon."""
    fixture_codex = tmp_path / ".codex"
    fixture_host = fixture_codex / "host"
    shutil.copytree(HOST_ROOT, fixture_host)
    # Exercise real mount checks on the fixture filesystem. Only the copied policy
    # uses fixture paths and a checksum for a local stand-in release asset.
    staging, mount = _contract_staging()
    asset = tmp_path / "budget-asset"
    asset.write_text("#!/bin/sh\nexit 0\n")
    policy = fixture_host / "policy.sh"
    source = policy.read_text()
    source = source.replace(
        "CODEX_RUST_BABYLON_MOUNT=/media/user/data",
        f"CODEX_RUST_BABYLON_MOUNT={shlex.quote(mount)}",
    )
    source = re.sub(
        r"^CODEX_RUST_BUDGET_ROOT=.*$",
        'CODEX_RUST_BUDGET_ROOT="${HOST_CONTRACT_BUDGET_ROOT:?}"',
        source,
        flags=re.MULTILINE,
    )
    source = re.sub(
        r"^CODEX_RUST_BUDGET_SHA256=.*$",
        f"CODEX_RUST_BUDGET_SHA256={_sha256(asset)}",
        source,
        flags=re.MULTILINE,
    )
    # Lane b's storage and the host's owners file move under the contract's
    # temporary root. A missed substitution would let a contract read the real
    # owners file, so each one must apply exactly once.
    for name, value in (
        ("CODEX_RUST_BABYLON_LANE_B_MOUNT", shlex.quote(mount)),
        ("CODEX_RUST_BABYLON_LANE_B_ROOT", '"${HOST_CONTRACT_LANE_B_ROOT:?}"'),
        ("CODEX_RUST_BABYLON_LANE_B_OWNERS", '"${HOST_CONTRACT_LANE_B_OWNERS:?}"'),
    ):
        source, replaced = re.subn(rf"^{name}=.*$", f"{name}={value}", source, flags=re.MULTILINE)
        assert replaced == 1, f"policy.sh does not define {name} exactly once"
    policy.write_text(source)
    fixture_scripts = fixture_codex / "scripts"
    fixture_scripts.mkdir()
    support = {
        "worktree-env.sh": _WORKTREE_ENV_FIXTURE,
        "sccache-stats.sh": _SCCACHE_STATS_FIXTURE,
    }
    for name, source in support.items():
        support_path = fixture_scripts / name
        support_path.write_text(source, encoding="utf-8")
        support_path.chmod(0o755)

    completed = subprocess.run(
        [str(fixture_host / "tests" / contract)],
        cwd=REPO_ROOT,
        env={
            **os.environ,
            "TMPDIR": staging,
            "HOST_CONTRACT_BUDGET_ASSET": str(asset),
            "HOST_CONTRACT_V12": str(HOST_POLICY_FIXTURES / "v12.tar.gz"),
            "HOST_CONTRACT_V13": str(HOST_POLICY_FIXTURES / "v13.tar.gz"),
            "HOST_CONTRACT_V14": str(HOST_POLICY_FIXTURES / "v14.tar.gz"),
        },
        check=False,
        capture_output=True,
        text=True,
        timeout=60,
    )
    assert completed.returncode == 0, completed.stdout + completed.stderr


@pytest.mark.unit
def test_dev_symbols_are_opt_in_and_routine_builds_omit_incremental_state() -> None:
    """Keep ordinary workspace backtraces small and full symbols available on demand."""
    with (REPO_ROOT / "rust" / "Cargo.toml").open("rb") as stream:
        profiles = tomllib.load(stream)["profile"]
    assert profiles["dev"]["debug"] == "line-tables-only"
    assert profiles["dev"]["incremental"] is False
    assert profiles["dev"]["package"]["*"]["debug"] is False
    assert profiles["dev-dylib"]["inherits"] == "dev"
    with (REPO_ROOT / ".mise.toml").open("rb") as stream:
        tasks = tomllib.load(stream)["tasks"]
    assert "--profile dev-dylib" in tasks["rust:client-dev-dylib"]["run"]
    assert profiles["full-debug"]["inherits"] == "dev"
    assert profiles["full-debug"]["debug"] == "full"


@pytest.mark.unit
def test_bundle_identity_checker_detects_drift(tmp_path: Path) -> None:
    """Negative control: the identity check must bite on changed bytes."""
    policy = tmp_path / "policy.sh"
    policy.write_bytes(b"version=7\n")
    pin = {"policy.sh": _sha256(policy)}
    assert _bundle_mismatches(tmp_path, pin) == []

    policy.write_bytes(b"version=7 # divergent bytes\n")
    assert _bundle_mismatches(tmp_path, pin) == ["policy.sh"]


@pytest.mark.unit
def test_python_tooling_leaves_the_immutable_host_bundle_alone() -> None:
    """Repository lint and auto-fixes must not reinterpret installed policy bytes."""
    with (REPO_ROOT / "pyproject.toml").open("rb") as stream:
        ruff_excludes = tomllib.load(stream)["tool"]["ruff"]["exclude"]
    assert ".codex/host/" in ruff_excludes

    source = (REPO_ROOT / ".pre-commit-config.yaml").read_text(encoding="utf-8")
    for hook_id in ("ruff", "ruff-format"):
        marker = f"      - id: {hook_id}\n"
        assert marker in source
        hook = source.split(marker, maxsplit=1)[1].split("      - id:", maxsplit=1)[0]
        assert r"exclude: ^\.codex/host/" in hook


@pytest.mark.unit
def test_codex_environment_is_tracked_policy_not_ignored_local_state() -> None:
    """Fresh Babylon worktrees must receive the installer and its actions."""
    environment = REPO_ROOT / ".codex" / "environments" / "environment.toml"
    ignored = subprocess.run(
        ["git", "check-ignore", "--no-index", "--quiet", str(environment)],
        cwd=REPO_ROOT,
        check=False,
        timeout=30,
    )
    assert ignored.returncode == 1, ".codex returned to ignored local-only state"
    assert environment.is_file()

    source = environment.read_text(encoding="utf-8")
    for required in (
        ".codex/host/install.sh",
        ".codex/host/cargo-config.py",
        "CODEX_RUST_SCCACHE_BOOTSTRAP=1",
        "codex_rust_cache_dir babylon",
        "codex_rust_server_socket babylon",
        "rustup toolchain install 1.99.1",
        '"$CODEX_WORKTREE_PATH/rust/target"',
        "mise run check:worktree-contract",
        'export PATH="$codex_rust_dispatcher_bin:$codex_rust_cargo_home/bin:$PATH"',
    ):
        assert required in source, f"Codex environment lost {required}"
    dispatcher_path = 'export PATH="$codex_rust_dispatcher_bin:$codex_rust_cargo_home/bin:$PATH"'
    installer = (
        'CODEX_RUST_CACHE_ROOT="$codex_cache_root" "$CODEX_WORKTREE_PATH/.codex/host/install.sh"'
    )
    assert source.index(dispatcher_path) < source.index(installer)


@pytest.mark.unit
def test_repository_entrypoints_do_not_override_dispatcher_owned_resources() -> None:
    """Native Mise must not recreate the retired cross-repository cache."""
    entrypoints = {
        ".mise.toml": (REPO_ROOT / ".mise.toml").read_text(encoding="utf-8"),
    }
    prohibited_assignments = (
        r"^\s*RUSTC_WRAPPER\s*=",
        r"^\s*export\s+RUSTC_WRAPPER=",
        r"^\s*SCCACHE_DIR\s*=",
        r"^\s*export\s+SCCACHE_DIR=",
        r"^\s*SCCACHE_CACHE_SIZE\s*=",
        r"^\s*export\s+SCCACHE_CACHE_SIZE=",
    )
    for name, source in entrypoints.items():
        for assignment in prohibited_assignments:
            assert re.search(assignment, source, flags=re.MULTILINE) is None, (
                f"{name} overrides dispatcher-owned resources: {assignment}"
            )

    assert re.findall(
        r'^CARGO_BUILD_JOBS = "([0-9]+)"$', entrypoints[".mise.toml"], re.MULTILINE
    ) == ["8"]
    environment = (REPO_ROOT / ".codex/environments/environment.toml").read_text(encoding="utf-8")
    assert (
        'export PATH="$codex_rust_dispatcher_bin:$codex_rust_cargo_home/bin:$PATH"' in environment
    )
    assert 'export PATH="$HOME/.local/bin:' not in entrypoints[".mise.toml"]
    assert "nix develop" not in entrypoints[".mise.toml"]


@pytest.mark.integration
def test_native_mise_prefers_installed_managed_cargo() -> None:
    """Native Mise preserves the managed Cargo dispatcher and rustup tools."""
    cargo = shutil.which("cargo")
    if cargo is None:
        pytest.skip("Cargo is unavailable")
    cargo_path = Path(cargo).resolve()
    data_root = Path(os.environ.get("XDG_DATA_HOME", Path.home() / ".local" / "share"))
    policy_root = data_root / "codex-rust-host"
    if policy_root not in cargo_path.parents:
        pytest.skip("the managed Codex Cargo shim is not installed on this host")
    cargo_home = Path(os.environ.get("CARGO_HOME", Path.home() / ".cargo")).resolve()

    expected_target = REPO_ROOT / "rust" / "target"
    proof = subprocess.run(
        [
            "mise",
            "exec",
            "--",
            "sh",
            "-c",
            'test "$(readlink -f -- "$(command -v cargo)")" = "$EXPECTED_MANAGED_CARGO" && '
            'test "$(command -v rustc)" = "$EXPECTED_RUSTUP_BIN/rustc" && '
            'test "$(command -v cargo-clippy)" = "$EXPECTED_RUSTUP_BIN/cargo-clippy" && '
            'test "$(command -v rustfmt)" = "$EXPECTED_RUSTUP_BIN/rustfmt" && '
            "cd rust && "
            'test "$(rustc --version)" = "$(rustup run 1.99.1 rustc --version)" && '
            "CODEX_RUST_HOST_DRY_RUN=1 cargo metadata --locked --no-deps --format-version 1; "
            'inspection_status="$?"; test "$inspection_status" -eq 88',
        ],
        cwd=REPO_ROOT,
        check=False,
        capture_output=True,
        text=True,
        timeout=120,
        env={
            **os.environ,
            "EXPECTED_MANAGED_CARGO": str(cargo_path),
            "EXPECTED_RUSTUP_BIN": str(cargo_home / "bin"),
        },
    )
    assert proof.returncode == 0, proof.stdout + proof.stderr
    assert "repository=babylon" in proof.stdout
    assert f"target={expected_target}" in proof.stdout
    assert "jobs=8" in proof.stdout
