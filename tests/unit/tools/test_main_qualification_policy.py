"""Contracts for the Director-controlled dev-to-main qualification path."""

from __future__ import annotations

import json
import os
import subprocess
from pathlib import Path
from typing import Any

import pytest
import yaml
from tools.check_main_qualification_event import (
    QualificationEventError,
    validate_event,
)
from tools.pr_policy import (
    DEV_CHECK_MANIFEST,
    GITHUB_ACTIONS_PRODUCER,
    MAIN_CHECK_MANIFEST,
    MAIN_QUALIFICATION_CHECK_MANIFEST,
)

ROOT = Path(__file__).resolve().parents[3]
WORKFLOW_PATH = ROOT / ".github" / "workflows" / "main.yml"
CI_WORKFLOW_PATH = ROOT / ".github" / "workflows" / "ci.yml"
POLICY_PATH = ROOT / ".github" / "settings" / "pr-policy.json"
PROMOTE_PATH = ROOT / "tools" / "promote.sh"
MISE_PATH = ROOT / ".mise.toml"


def _workflow() -> dict[str, Any]:
    payload = yaml.safe_load(WORKFLOW_PATH.read_text(encoding="utf-8"))
    assert isinstance(payload, dict)
    return payload


def _triggers(workflow: dict[str, Any]) -> dict[str, Any]:
    payload = workflow.get("on", workflow.get(True))
    assert isinstance(payload, dict)
    return payload


@pytest.mark.parametrize(
    ("event_name", "ref", "base_ref"),
    [
        ("pull_request", "refs/pull/1/merge", "main"),
        ("workflow_dispatch", "refs/heads/dev", ""),
    ],
)
def test_only_main_pr_and_dev_dispatch_are_accepted(
    event_name: str,
    ref: str,
    base_ref: str,
) -> None:
    validate_event(event_name=event_name, ref=ref, base_ref=base_ref)


@pytest.mark.parametrize(
    ("event_name", "ref", "base_ref"),
    [
        ("pull_request", "refs/pull/2/merge", "dev"),
        ("workflow_dispatch", "refs/heads/main", ""),
        ("workflow_dispatch", "refs/heads/feature/test", ""),
        ("push", "refs/heads/main", ""),
        ("schedule", "refs/heads/dev", ""),
    ],
)
def test_every_other_event_branch_combination_is_rejected(
    event_name: str,
    ref: str,
    base_ref: str,
) -> None:
    with pytest.raises(QualificationEventError):
        validate_event(event_name=event_name, ref=ref, base_ref=base_ref)


def test_workflow_runs_before_main_merge_and_can_be_proved_on_dev() -> None:
    workflow = _workflow()
    triggers = _triggers(workflow)

    assert set(triggers) == {"pull_request", "workflow_dispatch"}
    assert triggers["pull_request"] == {"branches": ["main"]}
    assert "push" not in triggers

    jobs = workflow["jobs"]
    event_job = jobs["event-contract"]
    event_step = next(
        step
        for step in event_job["steps"]
        if step.get("name") == "Accept only a main PR or exact dev proof"
    )
    assert "tools/check_main_qualification_event.py" in event_step["run"]


def test_main_manifest_is_ci_plus_unique_qualification_extension() -> None:
    dev_contexts = {requirement.context for requirement in DEV_CHECK_MANIFEST}
    extension_contexts = {requirement.context for requirement in MAIN_QUALIFICATION_CHECK_MANIFEST}
    main_contexts = {requirement.context for requirement in MAIN_CHECK_MANIFEST}

    assert dev_contexts.isdisjoint(extension_contexts)
    assert main_contexts == dev_contexts | extension_contexts
    assert all(context.startswith("Main Qualification / ") for context in extension_contexts)


def test_only_explicit_advisories_accept_a_failure_conclusion() -> None:
    for requirement in MAIN_CHECK_MANIFEST:
        if requirement.kind == "advisory":
            assert "FAILURE" in requirement.allowed_conclusions
        else:
            assert requirement.allowed_conclusions == frozenset({"SUCCESS"})


def test_every_manifest_entry_declares_the_canonical_actions_producer() -> None:
    assert GITHUB_ACTIONS_PRODUCER.integration_id == 15368
    assert GITHUB_ACTIONS_PRODUCER.slug == "github-actions"
    assert all(
        requirement.producer == GITHUB_ACTIONS_PRODUCER for requirement in MAIN_CHECK_MANIFEST
    )


def test_container_image_scan_is_blocking_and_fail_closed() -> None:
    workflow = _workflow()
    job = workflow["jobs"]["trivy-image"]
    requirement = next(
        requirement
        for requirement in MAIN_QUALIFICATION_CHECK_MANIFEST
        if requirement.context == "Main Qualification / Container Image Scan"
    )
    scan = next(step for step in job["steps"] if step.get("name") == "Scan the built image")

    # A cached layer would hide what this download ships today.
    build = next(step for step in job["steps"] if "bake-action@" in step.get("uses", ""))
    assert "babylon-pg.no-cache=true" in build["with"]["set"]
    assert "cache-from" not in build["with"]["set"]
    assert job["name"] == requirement.context
    assert "continue-on-error" not in job
    assert requirement.kind == "blocking"
    assert requirement.allowed_conclusions == frozenset({"SUCCESS"})
    assert scan["with"] == {
        "scan-type": "image",
        "image-ref": "babylon-pg:ci",
        "severity": "HIGH,CRITICAL",
        "exit-code": "1",
        "cache": "true",
    }


@pytest.mark.parametrize(
    ("workflow_name", "scan_job", "package_job"),
    [("main.yml", "trivy-image", "native-package"), ("debian-package.yml", "image", "package")],
)
def test_the_package_ships_the_very_image_that_passed_the_scan(
    workflow_name: str, scan_job: str, package_job: str
) -> None:
    jobs = yaml.safe_load((ROOT / ".github/workflows" / workflow_name).read_text())["jobs"]
    names = [step.get("name") for step in jobs[scan_job]["steps"]]
    order = [
        "Build babylon-pg with every published fix",
        "Scan the built image",
        "Write the scanned image for the download",
        "Hand the scanned image to the package",
    ]
    assert [name for name in names if name in order] == order
    scan, hand_over = jobs[scan_job]["steps"][-3], jobs[scan_job]["steps"][-1]
    assert all("if" not in step for step in jobs[scan_job]["steps"])
    assert scan["with"]["image-ref"] == "babylon-pg:ci"
    assert scan_job in jobs[package_job]["needs"]
    steps = {step.get("name"): step for step in jobs[package_job]["steps"]}
    taken = steps["Take the scanned database image"]["with"]
    assert taken["name"] == hand_over["with"]["name"] == "database-image"
    assert f"--database-image {taken['path']}" in steps["Assemble the versioned download"]["run"]


def _nightly_release_run() -> dict[str, Any]:
    path = ROOT / ".github/workflows/nightly-release-run.yml"
    return yaml.safe_load(path.read_text(encoding="utf-8"))


def test_the_nightly_rehearsal_starts_the_release_run_and_reports_it() -> None:
    workflow = _nightly_release_run()
    # GitHub raises no `workflow_run` event for a run that a workflow's own token started.
    assert set(_triggers(workflow)) == {"schedule", "workflow_dispatch"}
    assert workflow["permissions"] == {}
    start, report = workflow["jobs"]["start"], workflow["jobs"]["report"]
    assert start["permissions"] == {"actions": "write"}
    assert "workflows/main.yml/dispatches" in start["steps"][0]["run"]
    assert "-f ref=dev" in start["steps"][0]["run"]
    assert report["needs"] == "start"
    assert report["if"] == "always() && github.ref == 'refs/heads/dev'"
    assert report["permissions"] == {"actions": "read", "contents": "read", "issues": "write"}
    checkout, step = report["steps"]
    assert checkout["with"] == {"ref": "dev", "persist-credentials": False}
    assert step["run"] == "python3 tools/nightly_suite_issue.py"
    assert step["env"]["SUITE_NAME"] == "release run"
    # A night without a result is a red night.
    assert step["env"]["SUITE_RESULT"] == "${{ needs.start.outputs.conclusion || 'failure' }}"


@pytest.mark.parametrize("conclusion", ["success", "failure", "timed_out"])
def test_the_nightly_rehearsal_follows_the_run_that_it_started(
    tmp_path: Path, conclusion: str
) -> None:
    """Run both steps against a GitHub that loses one answer and then ends the run."""
    fake = tmp_path / "gh"
    fake.write_text(
        "#!/usr/bin/env bash\n"
        'case "$*" in *dispatches*) echo 4711; exit;; esac\n'
        '[[ "$*" == *actions/runs/4711* ]] || exit 9\n'
        'n="$(cat "$FAKE/asked" 2>/dev/null || echo 0)"; echo $((n + 1)) > "$FAKE/asked"\n'
        "case $n in 0) echo 'in_progress none 1 abc';; 1) exit 1;;\n"
        f"*) echo 'completed {conclusion} 1 abc';; esac\n",
        encoding="utf-8",
    )
    (tmp_path / "sleep").write_text("#!/bin/sh\n", encoding="utf-8")
    for tool in (fake, tmp_path / "sleep"):
        tool.chmod(0o755)
    output = tmp_path / "output"
    environment = {
        "PATH": f"{tmp_path}:{os.environ['PATH']}",
        "FAKE": str(tmp_path),
        "GITHUB_REPOSITORY": "owner/game",
        "GITHUB_OUTPUT": str(output),
        "RUN_ID": "4711",
    }
    for step in _nightly_release_run()["jobs"]["start"]["steps"]:
        subprocess.run(["bash", "-e", "-c", step["run"]], env=environment, check=True, timeout=20)
    assert output.read_text(encoding="utf-8").split() == [
        "run_id=4711",
        f"conclusion={conclusion}",
        "attempt=1",
        "sha=abc",
    ]


def test_a_nightly_rehearsal_that_does_not_start_fails(tmp_path: Path) -> None:
    fake = tmp_path / "gh"
    fake.write_text("#!/bin/sh\necho null\n", encoding="utf-8")
    fake.chmod(0o755)
    done = subprocess.run(
        ["bash", "-e", "-c", _nightly_release_run()["jobs"]["start"]["steps"][0]["run"]],
        env={
            "PATH": f"{tmp_path}:{os.environ['PATH']}",
            "GITHUB_REPOSITORY": "owner/game",
            "GITHUB_OUTPUT": str(tmp_path / "output"),
        },
        check=False,
        capture_output=True,
        timeout=20,
    )
    assert done.returncode == 1
    assert not (tmp_path / "output").exists()


def test_retired_ai_suite_has_no_qualification_job() -> None:
    assert not (ROOT / "tests/ai").exists()
    assert "ai-tests" not in _workflow()["jobs"]
    assert "not requires_ollama" in MISE_PATH.read_text(encoding="utf-8")


def test_workflow_emits_every_qualification_context_once() -> None:
    jobs = _workflow()["jobs"]
    names = []
    for job in jobs.values():
        if "uses" in job:
            called = yaml.safe_load((ROOT / job["uses"]).read_text(encoding="utf-8"))
            names.extend(f"{job['name']} / {child['name']}" for child in called["jobs"].values())
        else:
            names.append(job["name"])
    expected = [requirement.context for requirement in MAIN_QUALIFICATION_CHECK_MANIFEST]

    assert len(names) == len(set(names))
    assert set(names) == set(expected)
    for job_id, job in jobs.items():
        if job_id == "native-package":
            # The package carries the image that passed the scan, so a failed scan stops it.
            assert job["needs"] == ["event-contract", "trivy-image"]
        elif job_id != "event-contract":
            assert job["needs"] == ["event-contract"]


def test_main_ruleset_requires_the_complete_blocking_manifest() -> None:
    policy = json.loads(POLICY_PATH.read_text(encoding="utf-8"))
    ruleset = policy["main_ruleset"]
    rules = {rule["type"]: rule for rule in ruleset["rules"]}
    checks = rules["required_status_checks"]["parameters"]
    pull_request = rules["pull_request"]["parameters"]
    code_scanning = rules["code_scanning"]["parameters"]
    configured = {
        (entry["context"], entry["integration_id"]) for entry in checks["required_status_checks"]
    }
    expected = {
        (requirement.context, requirement.producer.integration_id)
        for requirement in MAIN_CHECK_MANIFEST
        if requirement.kind == "blocking"
    }

    assert ruleset["conditions"] == {"ref_name": {"exclude": [], "include": ["refs/heads/main"]}}
    assert checks["strict_required_status_checks_policy"] is True
    assert configured == expected
    assert pull_request["allowed_merge_methods"] == ["merge"]
    assert pull_request["required_review_thread_resolution"] is True
    assert code_scanning == {
        "code_scanning_tools": [
            {
                "tool": "CodeQL",
                "alerts_threshold": "all",
                "security_alerts_threshold": "all",
            }
        ]
    }


def test_direct_push_promotion_script_is_retired() -> None:
    assert not PROMOTE_PATH.exists()


def test_shared_pr_blocking_pg_tier_is_rust_only_after_cutover() -> None:
    """The PR gate cannot retain the deleted Python writer's test subset."""
    assert '[tasks."test:integration-pg"]' not in MISE_PATH.read_text(encoding="utf-8")

    workflow = yaml.safe_load(CI_WORKFLOW_PATH.read_text(encoding="utf-8"))
    shard = workflow["jobs"]["pg-integration-shards"]
    assert shard["strategy"] == {
        "fail-fast": False,
        "max-parallel": 4,
        "matrix": "${{ fromJSON(needs.scope.outputs.pg-matrix) }}",
    }
    steps = shard["steps"]
    assert [step.get("run") for step in steps if step.get("run")] == ["tools/run_rust_postgres.sh"]
    assert not any(step.get("uses") == "./.github/actions/bootstrap-python" for step in steps)
    assert not any(step.get("uses") == "./.github/actions/fetch-reference-db" for step in steps)
    aggregator = workflow["jobs"]["ci-gate"]
    assert "pg-integration-shards" in aggregator["needs"]
    assert aggregator["if"] == "always()"
    assert aggregator["steps"][-1]["env"]["CI_NEEDS"] == "${{ toJSON(needs) }}"
    assert aggregator["steps"][-1]["run"] == "python3 tools/ci_scope.py --verify"
