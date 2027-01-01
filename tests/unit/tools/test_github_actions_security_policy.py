"""Security contracts for third-party GitHub Actions references."""

from __future__ import annotations

import re
import subprocess
from pathlib import Path
from typing import Any

import pytest
import yaml
from tools.pr_policy import SCOPED_CI_CHECKS

ROOT = Path(__file__).resolve().parents[3]
AUTOMATION_ROOTS = (ROOT / ".github" / "actions", ROOT / ".github" / "workflows")
USES_LINE = re.compile(r"^\s*(?:-\s*)?uses:\s*(?P<value>.*?)\s*$")
COMMENT_START = re.compile(r"\s+#")
PINNED_ACTION = re.compile(r"^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+(?:/[A-Za-z0-9_.-]+)*@[0-9a-f]{40}$")


def _action_use(line: str) -> tuple[str, str | None] | None:
    match = USES_LINE.match(line)
    if match is None:
        return None
    value = match.group("value")
    parts = COMMENT_START.split(value, maxsplit=1)
    reference = parts[0].strip()
    comment = parts[1].strip() if len(parts) == 2 else ""
    tag = comment.split(maxsplit=1)[0] if comment else None
    return reference, tag


def test_action_use_parser_keeps_version_tag_when_comment_has_details() -> None:
    line = "      - uses: actions/checkout@" + "a" * 40 + " # v7 (pinned release)"

    assert _action_use(line) == ("actions/checkout@" + "a" * 40, "v7")


def _automation_paths() -> list[Path]:
    return sorted(
        path
        for root in AUTOMATION_ROOTS
        for pattern in ("*.yml", "*.yaml")
        for path in root.rglob(pattern)
    )


def _workflow(name: str) -> dict[str, Any]:
    payload = yaml.safe_load((ROOT / ".github" / "workflows" / name).read_text(encoding="utf-8"))
    assert isinstance(payload, dict)
    return payload


def _triggers(workflow: dict[str, Any]) -> dict[str, Any]:
    payload = workflow.get("on", workflow.get(True))
    assert isinstance(payload, dict)
    return payload


def test_every_external_action_uses_a_documented_immutable_commit() -> None:
    violations: list[str] = []
    for path in _automation_paths():
        for line_number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
            action_use = _action_use(line)
            if action_use is None:
                continue
            reference, tag = action_use
            if reference.startswith(("./", "docker://")):
                continue
            if PINNED_ACTION.fullmatch(reference) is None or tag is None or not tag.startswith("v"):
                violations.append(f"{path.relative_to(ROOT)}:{line_number}: {line.strip()}")

    assert violations == []


_DECLARATION = re.compile(
    r"""(?P<attributes>(?:^[ \t]*(?:\#\[.*\]|//.*)\n)*)
        ^[ \t]*(?:(?:pub(?:\([^)]*\))?[ ])?mod[ ](?P<module>\w+);
                |include!\("(?P<included>[^"]+)"\);)""",
    re.MULTILINE | re.VERBOSE,
)


def test_every_rust_test_file_that_codeql_skips_is_built_for_tests_alone() -> None:
    """A shipped module with a test file's name would leave the scan without a word."""
    skipped = {path for path in ROOT.glob("rust/crates/**/*_tests.rs") if "tests" not in path.parts}
    declared: dict[tuple[str, str], list[bool]] = {}
    for source in ROOT.glob("rust/crates/**/*.rs"):
        crate = source.relative_to(ROOT / "rust/crates").parts[0]
        in_a_test = source in skipped or source.name == "tests.rs" or "tests" in source.parts
        for found in _DECLARATION.finditer(source.read_text(encoding="utf-8")):
            attributes = found["attributes"] or ""
            path = re.search(r'path\s*=\s*"([^"]+)"', attributes)
            name = found["included"] or (path[1] if path else f"{found['module']}.rs")
            for_tests = re.search(r"cfg\((?:all\()?test\b", attributes) is not None
            declared.setdefault((crate, Path(name).name), []).append(in_a_test or for_tests)
    shipped = [
        str(path.relative_to(ROOT))
        for path in sorted(skipped)
        if not all(
            declared.get((path.relative_to(ROOT / "rust/crates").parts[0], path.name), [False])
        )
    ]
    assert skipped
    assert shipped == []


def test_codeql_scans_pull_requests_and_protected_branches_with_least_privilege() -> None:
    workflow = _workflow("codeql.yml")
    triggers = _triggers(workflow)
    analyze = workflow["jobs"]["analyze"]
    matrix = analyze["strategy"]["matrix"]["include"]
    init = next(step for step in analyze["steps"] if step["name"] == "Initialize CodeQL")
    upload = next(step for step in analyze["steps"] if step["name"] == "Perform CodeQL Analysis")
    codeql_config = yaml.safe_load(init["with"]["config"])
    ignored_paths = codeql_config["paths-ignore"]

    assert triggers["pull_request"] == {"branches": ["main", "dev"]}
    assert triggers["push"] == {"branches": ["main", "dev"]}
    new_alerts = workflow["jobs"]["new-alerts"]
    assert new_alerts["needs"] == "analyze"
    assert new_alerts["if"] == "github.event_name == 'pull_request'"
    assert new_alerts["permissions"] == {"contents": "read", "security-events": "read"}
    assert "continue-on-error" not in new_alerts
    assert new_alerts["steps"][-1]["run"] == "python3 tools/new_alerts.py"
    assert workflow["concurrency"]["cancel-in-progress"] is True
    assert analyze["permissions"] == {
        "actions": "read",
        "contents": "read",
        "security-events": "write",
    }
    assert matrix == [
        {"language": "python", "build-mode": "none"},
        {"language": "rust", "build-mode": "none"},
        {"language": "actions", "build-mode": "none"},
        {"language": "javascript-typescript", "build-mode": "none"},
    ]
    assert init["with"]["languages"] == "${{ matrix.language }}"
    assert init["with"]["build-mode"] == "${{ matrix.build-mode }}"
    assert init["with"]["queries"] == "security-extended"
    assert "security-and-quality" not in str(init["with"])
    assert ignored_paths == [
        "design",
        "rust/**/tests/**",
        "rust/**/tests.rs",
        "rust/**/*_tests.rs",
    ]
    assert "src/frontend" not in ignored_paths
    assert all(any(ROOT.glob(path)) for path in ignored_paths)
    # The test-directory rule also covers the two malformed nested workspaces
    # that the extractor cannot parse.
    assert all(
        (ROOT / fixture).is_dir()
        for fixture in (
            "rust/crates/bsl-lint/tests/fixtures/sfs_non_authorability/reserved-rust/rust",
            "rust/crates/bsl-lint/tests/fixtures/sfs_non_authorability/reserved-two-hop-helper/rust",
        )
    )
    assert upload["with"] == {
        "category": "/language:${{ matrix.language }}",
        "upload": "always",
    }


@pytest.mark.parametrize(
    ("changed", "skipped"),
    [
        ("uv.lock", True),
        ("docs/page.md", True),
        ("rust/crates/a/src/lib.rs", False),
        ("rust/Cargo.lock", False),
        ("tools/helper.rs", False),
        (".github/workflows/codeql.yml", False),
    ],
)
def test_the_rust_scan_rests_only_when_a_pull_request_changes_no_rust(
    tmp_path: Path, changed: str, skipped: bool
) -> None:
    steps = _workflow("codeql.yml")["jobs"]["analyze"]["steps"]
    look = next(step for step in steps if step.get("id") == "rust")
    assert "github.base_ref == 'dev'" in look["if"]
    for name in ("Initialize CodeQL", "Perform CodeQL Analysis"):
        step = next(step for step in steps if step["name"] == name)
        assert step["if"] == "steps.rust.outputs.unchanged != 'true'"

    def git(*args: str) -> None:
        subprocess.run(  # noqa: S603
            ["git", "-c", "user.name=t", "-c", "user.email=t@t", *args],  # noqa: S607
            cwd=tmp_path,
            check=True,
            capture_output=True,
        )

    git("init", "-q", "-b", "dev")
    git("commit", "-q", "--allow-empty", "-m", "dev")
    git("checkout", "-q", "-b", "change")
    path = tmp_path / changed
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("changed")
    git("add", "-A")
    git("commit", "-q", "-m", "change")
    git("checkout", "-q", "dev")
    git("merge", "-q", "--no-ff", "-m", "merge", "change")
    output = tmp_path / "output"
    output.touch()
    subprocess.run(  # noqa: S603
        ["bash", "-e", "-c", look["run"]],  # noqa: S607
        cwd=tmp_path,
        check=True,
        env={"GITHUB_OUTPUT": str(output), "PATH": "/usr/bin:/bin"},
    )
    assert (output.read_text() == "unchanged=true\n") is skipped


def test_the_merge_command_knows_every_job_that_a_small_change_skips() -> None:
    """A job with a new name would refuse each pull request that rightly skips it."""
    jobs = _workflow("ci.yml")["jobs"].values()
    skippable = {job["name"] for job in jobs if "needs.scope.outputs" in str(job.get("if"))}
    assert len(skippable) == 5
    assert skippable <= SCOPED_CI_CHECKS


def test_pages_write_permissions_exist_only_on_the_deploy_job() -> None:
    workflow = _workflow("docs.yml")

    assert workflow["permissions"] == {"contents": "read"}
    assert "permissions" not in workflow["jobs"]["build"]
    assert workflow["jobs"]["deploy"]["permissions"] == {
        "pages": "write",
        "id-token": "write",
    }


def test_pip_audit_jobs_install_the_project_and_run_the_audit_policy() -> None:
    for name in ("ci.yml", "weekly-security.yml"):
        steps = _workflow(name)["jobs"]["security"]["steps"]
        bootstrap = next(
            step for step in steps if step.get("uses") == "./.github/actions/bootstrap-python"
        )
        audit = next(step for step in steps if step.get("run") == "mise run security:pip-audit")
        assert bootstrap.get("with", {}) == {}, name
        assert steps.index(bootstrap) < steps.index(audit), name


def test_source_release_has_no_distribution_secrets_or_inline_secret_shell_expansion() -> None:
    workflow = _workflow("release.yml")
    steps = workflow["jobs"]["release"]["steps"]
    for step in steps:
        assert "${{ secrets." not in step.get("run", "")
    secret_environments = [
        {key: value for key, value in step["env"].items() if "${{ secrets." in str(value)}
        for step in steps
        if any("${{ secrets." in str(value) for value in step.get("env", {}).values())
    ]
    assert secret_environments
    assert all(
        environment == {"GH_TOKEN": "${{ secrets.GITHUB_TOKEN }}"}
        for environment in secret_environments
    )
