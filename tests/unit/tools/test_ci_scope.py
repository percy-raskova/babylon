"""Changed input and failed-prerequisite contracts for the CI release split."""

from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

import pytest
import yaml
from tools import ci_scope
from tools.ci_scope import scope, verify_results
from tools.pr_policy import DEV_CHECK_MANIFEST, MAIN_CHECK_MANIFEST


def test_merge_manifests_require_successful_aggregate_and_release_evidence() -> None:
    assert [(check.context, check.allowed_conclusions) for check in DEV_CHECK_MANIFEST] == [
        ("CI Gate", frozenset({"SUCCESS"}))
    ]
    assert "Main Qualification / PostgreSQL Determinism Bundle" in {
        check.context for check in MAIN_CHECK_MANIFEST
    }


def test_live_workflow_cannot_bypass_the_selected_job_receipt() -> None:
    root = Path(__file__).resolve().parents[3]
    workflow = yaml.safe_load((root / ".github/workflows/ci.yml").read_text())
    gate = workflow["jobs"]["ci-gate"]
    assert gate["if"] == "always()"
    assert set(gate["needs"]) == set(workflow["jobs"]) - {"ci-gate"}
    assert gate["steps"][-1]["run"] == "python3 tools/ci_scope.py --verify"


def test_main_qualification_always_selects_every_lane() -> None:
    assert scope([], full=True) == dict.fromkeys(("full", "rust", "python", "postgres"), True)


@pytest.mark.parametrize("event_name", ["pull_request", "workflow_dispatch", "schedule"])
def test_release_events_emit_the_complete_database_matrix(tmp_path: Path, event_name: str) -> None:
    event = tmp_path / "event.json"
    event.write_text(json.dumps({"pull_request": {"base": {"ref": "main"}}}))
    output = tmp_path / "output"
    subprocess.run(
        [sys.executable, str(Path(__file__).resolve().parents[3] / "tools/ci_scope.py")],
        env={
            "GITHUB_EVENT_NAME": event_name,
            "GITHUB_EVENT_PATH": str(event),
            "GITHUB_OUTPUT": str(output),
        },
        check=True,
        capture_output=True,
    )
    emitted = dict(line.split("=", 1) for line in output.read_text().splitlines())
    assert all(json.loads(emitted[flag]) for flag in ("full", "rust", "python", "postgres"))
    assert json.loads(emitted["pg-matrix"])["focus"] == [
        "runtime_smoke",
        "reference_integrity",
        "runtime",
        "archive",
        "reader",
        "client",
        "money_journal",
        "organizer",
        "city_pd_atomic",
        "city_pd_history",
        "city_pd_nonwitness",
        "money_journal_shipped",
    ]


def test_dev_native_changes_keep_the_fast_database_smoke(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    event = tmp_path / "event.json"
    event.write_text(
        json.dumps(
            {"pull_request": {"base": {"ref": "dev", "sha": "base"}, "head": {"sha": "head"}}}
        )
    )
    output = tmp_path / "output"
    monkeypatch.setenv("GITHUB_EVENT_NAME", "pull_request")
    monkeypatch.setenv("GITHUB_EVENT_PATH", str(event))
    monkeypatch.setenv("GITHUB_OUTPUT", str(output))
    monkeypatch.setattr(sys, "argv", ["ci_scope.py"])
    monkeypatch.setattr(
        ci_scope.subprocess,
        "run",
        lambda *args, **_kwargs: subprocess.CompletedProcess(
            args, 0, stdout=b"rust/crates/babylon-tick/tests/organizer_replay.rs\0"
        ),
    )

    ci_scope.main()

    emitted = dict(line.split("=", 1) for line in output.read_text().splitlines())
    assert not json.loads(emitted["full"])
    assert json.loads(emitted["rust"]) and json.loads(emitted["postgres"])
    assert json.loads(emitted["pg-matrix"])["focus"] == ["runtime_smoke"]


def test_a_live_database_test_that_changes_runs_its_own_shard() -> None:
    persistence = "rust/crates/babylon-persistence"
    assert ci_scope.live_shards(
        [
            f"{persistence}/tests/observer_material_live/organizer.rs",
            f"{persistence}/src/runtime.rs",
            f"{persistence}/src/archive_revision/worker/live_tests/revisions.rs",
        ]
    ) == ["runtime", "archive", "organizer"]
    assert ci_scope.live_shards([f"{persistence}/src/runtime/live_tests/city_pd_atomic.rs"]) == [
        "city_pd_atomic"
    ]
    assert ci_scope.live_shards([f"{persistence}/src/money_journal/storage.rs"]) == [
        "money_journal",
        "money_journal_shipped",
    ]
    assert ci_scope.live_shards([f"{persistence}/src/archive_revision/worker.rs"]) == []
    assert ci_scope.live_shards(
        [
            f"{persistence}/src/money_journal/labor_flows/groups.sql",
            f"{persistence}/tests/observer_material_live/recorded_labor.rs",
        ]
    ) == ["money_journal", "money_journal_shipped"]
    root = Path(__file__).resolve().parents[3]
    for source in ci_scope.LIVE_TEST_SHARDS:
        assert list(root.glob(f"{source.rstrip('/')}*")), source


def test_the_split_money_journal_runs_each_of_its_tests_in_one_job() -> None:
    root = Path(__file__).resolve().parents[3]
    runner = (root / "tools/run_rust_postgres.sh").read_text()
    whole, shipped = (
        runner.split(f"\n    {job})\n", 1)[1].split("\n      ;;", 1)[0]
        for job in ci_scope.SPLIT_SHARDS["money_journal"]
    )
    skipped = re.findall(r"--skip money_journal::(\S+)", whole)
    assert skipped == re.findall(r"\b(the_shipped_game_\w+)", shipped)
    source = root / "rust/crates/babylon-persistence/tests/observer_material_live/money_journal.rs"
    assert skipped == re.findall(
        r"^fn (the_shipped_game_\w+)\(\)", source.read_text(), re.MULTILINE
    )
    assert '"money_journal::$shipped_test"' in shipped
    assert "--exact" in shipped
    limits = [re.search(r"run_phase \S+ (\d+)", text) for text in (whole, shipped)]
    assert [limit and limit.group(1) for limit in limits] == ["1800", "1800"]


def test_weekly_database_matrix_admits_focused_dispatch_and_session_smoke() -> None:
    root = Path(__file__).resolve().parents[3]
    workflow = yaml.safe_load((root / ".github/workflows/weekly-pg-integration.yml").read_text())
    dispatch = workflow[True]["workflow_dispatch"]["inputs"]["focus"]
    assert dispatch["default"] == "all"
    assert dispatch["options"] == [
        "all",
        "reader",
        "statewide_qualified",
        "organizer",
        "session_progress",
    ]
    matrix = " ".join(workflow["jobs"]["runtime-contracts"]["strategy"]["matrix"].split())
    focused_branches = re.findall(r"inputs.focus == '([^']+)' && '([^']+)'", matrix)
    assert {focus: json.loads(value) for focus, value in focused_branches} == {
        "reader": {"focus": ["reader"]},
        "statewide_qualified": {"focus": ["statewide_qualified"]},
        "organizer": {"focus": ["organizer"]},
        "session_progress": {"focus": ["session_progress"]},
    }
    fallback = re.search(r"\|\| '([^']+)'\) \}\}$", matrix)
    assert fallback is not None, "the scheduled workflow needs its complete default matrix"
    assert json.loads(fallback.group(1))["focus"] == [
        "runtime_smoke",
        "reference_integrity",
        "runtime",
        "archive",
        "reader",
        "client",
        "statewide_qualified",
        "organizer",
        "session_progress",
        "city_pd_atomic",
        "city_pd_history",
        "city_pd_nonwitness",
    ]
    job = workflow["jobs"]["runtime-contracts"]
    assert job["timeout-minutes"] == 105
    assert job["strategy"]["max-parallel"] == 4
    step = next(step for step in job["steps"] if step.get("run") == "tools/run_rust_postgres.sh")
    assert step["timeout-minutes"] == 95
    runner = (root / "tools/run_rust_postgres.sh").read_text()
    phase_limits = {
        name: int(seconds)
        for name, seconds in re.findall(
            r"run_phase (runtime_build|fresh_bootstrap|session_client_build|session_progress|session_progress_national) (\d+)",
            runner,
        )
    }
    assert phase_limits == {
        "runtime_build": 600,
        "fresh_bootstrap": 180,
        "session_client_build": 1500,
        "session_progress": 600,
        "session_progress_national": 1200,
    }
    # Reserve 600 seconds for bounded container/SQL probes and cleanup.
    assert sum(phase_limits.values()) + 600 <= step["timeout-minutes"] * 60


@pytest.mark.parametrize("path", ["docs/guide.rst", "README.md", "reports/proof.md"])
def test_prose_does_not_start_database_or_compiler(path: str) -> None:
    assert not any(scope([path], full=False).values())


@pytest.mark.parametrize("path", ["specs/001/plan.yaml", "reports/old.json", "ai/state.yaml"])
def test_history_starts_the_python_tests_alone(path: str) -> None:
    assert scope([path], full=False) == {
        "full": False,
        "rust": False,
        "python": True,
        "postgres": False,
    }


def test_a_decision_record_still_reaches_the_rust_registry_check() -> None:
    assert scope(["ai/decisions/ADR999_new.yaml"], full=False)["rust"]


@pytest.mark.parametrize("path", ["rust/crates/babylon-client/src/main.rs", "rust/Cargo.lock"])
def test_native_changes_compile_and_exercise_a_real_database(path: str) -> None:
    assert scope([path], full=False) == {
        "full": False,
        "rust": True,
        "python": False,
        "postgres": True,
    }


def test_authored_toml_changes_invalidate_runtime_and_database_validation() -> None:
    assert scope(["content/michigan.toml"], full=False) == {
        "full": False,
        "rust": True,
        "python": True,
        "postgres": True,
    }


@pytest.mark.parametrize(
    "path", ["tools/ci_scope.py", ".github/workflows/ci.yml", "unknown.input", "docs/build.sh"]
)
def test_unknown_and_gate_inputs_select_all_lanes(path: str) -> None:
    plan = scope([path], full=False)
    assert all(plan[key] for key in ("rust", "python", "postgres"))


@pytest.mark.parametrize("outcome", ["failure", "cancelled", "skipped", "missing"])
def test_failed_or_missing_selected_job_cannot_pass(outcome: str) -> None:
    plan = scope([], full=True)
    results = dict.fromkeys(
        [
            "scope",
            "fast-gate",
            "ceremony-gate",
            "gitleaks",
            "trivy-config",
            "rust-lint",
            "rust-gate",
            "test-unit",
            "security",
            "pg-integration-shards",
        ],
        "success",
    )
    if outcome == "missing":
        results.pop("rust-gate")
    else:
        results["rust-gate"] = outcome
    with pytest.raises(ValueError, match="rust-gate"):
        verify_results(plan, results)


def test_only_explicitly_unselected_jobs_may_skip() -> None:
    plan = scope(["README.md"], full=False)
    results = dict.fromkeys(
        ["scope", "fast-gate", "ceremony-gate", "gitleaks", "trivy-config"], "success"
    )
    results.update(
        dict.fromkeys(
            ["rust-lint", "rust-gate", "test-unit", "security", "pg-integration-shards"], "skipped"
        )
    )
    verify_results(plan, results)
    results["fast-gate"] = "skipped"
    with pytest.raises(ValueError, match="fast-gate"):
        verify_results(plan, results)


@pytest.mark.parametrize("outcome", ["failure", "cancelled", "skipped", "missing"])
def test_rust_lint_is_required_whenever_rust_is_selected(outcome: str) -> None:
    """The fail-fast lint job carries rustfmt, Clippy and the BSL sentinels."""
    plan = scope(["rust/crates/babylon-tick/src/lib.rs"], full=False)
    results = dict.fromkeys(
        [
            "scope",
            "fast-gate",
            "ceremony-gate",
            "gitleaks",
            "trivy-config",
            "rust-lint",
            "rust-gate",
            "pg-integration-shards",
        ],
        "success",
    )
    results.update(dict.fromkeys(["test-unit", "security"], "skipped"))
    verify_results(plan, results)
    if outcome == "missing":
        results.pop("rust-lint")
    else:
        results["rust-lint"] = outcome
    with pytest.raises(ValueError, match="rust-lint"):
        verify_results(plan, results)


def test_nightly_caller_runs_the_complete_ci_workflow() -> None:
    """The nightly lane reuses ci.yml, whose scope treats its schedule event as full."""
    root = Path(__file__).resolve().parents[3]
    ci = yaml.safe_load((root / ".github/workflows/ci.yml").read_text())
    nightly = yaml.safe_load((root / ".github/workflows/nightly-full-suite.yml").read_text())
    assert "workflow_call" in ci[True]
    assert set(nightly[True]) == {"schedule", "workflow_dispatch"}
    assert nightly["permissions"] == {}
    assert nightly["jobs"]["ci"]["uses"] == "./.github/workflows/ci.yml"
    assert nightly["jobs"]["ci"]["permissions"] == {"contents": "read"}
    report = nightly["jobs"]["report"]
    assert report["needs"] == "ci"
    assert report["if"] == "always() && github.ref == 'refs/heads/dev'"
    assert report["permissions"] == {"actions": "read", "contents": "read", "issues": "write"}
    assert report["steps"][-1]["env"]["SUITE_RESULT"] == "${{ needs.ci.result }}"
    assert report["steps"][-1]["run"] == "python3 tools/nightly_suite_issue.py"
    # The caller's group must differ from ci.yml's own, or the two runs deadlock.
    assert nightly["concurrency"]["group"] != ci["concurrency"]["group"]


@pytest.mark.parametrize("outcome", ["success", "failure", "cancelled", "skipped"])
def test_unrecognized_job_receipt_cannot_bypass_the_gate(outcome: str) -> None:
    plan = scope([], full=True)
    results = dict.fromkeys(
        [
            "scope",
            "fast-gate",
            "ceremony-gate",
            "gitleaks",
            "trivy-config",
            "rust-lint",
            "rust-gate",
            "test-unit",
            "security",
            "pg-integration-shards",
        ],
        "success",
    )
    results["additional-contract"] = outcome
    with pytest.raises(ValueError, match="unexpected job receipts: additional-contract"):
        verify_results(plan, results)


@pytest.mark.parametrize(
    "path", ["tools/rust_test_report.py", "tests/unit/tools/test_rust_test_report.py"]
)
def test_the_rust_test_selection_runs_the_rust_tests_it_selects(path: str) -> None:
    plan = scope([path], full=False)
    assert plan["rust"] and plan["python"]


@pytest.mark.parametrize(
    ("event_name", "event", "every"),
    [
        (
            "pull_request",
            {"pull_request": {"base": {"ref": "dev", "sha": "a"}, "head": {"sha": "b"}}},
            False,
        ),
        ("push", {"before": "a", "after": "b"}, True),
        ("schedule", {}, True),
    ],
)
def test_a_merge_and_a_night_run_the_slow_rust_tests_too(
    monkeypatch: pytest.MonkeyPatch,
    tmp_path: Path,
    event_name: str,
    event: dict[str, object],
    every: bool,
) -> None:
    (tmp_path / "event.json").write_text(json.dumps(event))
    monkeypatch.setenv("GITHUB_EVENT_PATH", str(tmp_path / "event.json"))
    monkeypatch.setenv("GITHUB_EVENT_NAME", event_name)
    monkeypatch.setenv("GITHUB_OUTPUT", str(tmp_path / "output"))
    monkeypatch.setattr("sys.argv", ["ci_scope.py"])
    changed = subprocess.CompletedProcess([], 0, stdout=b"rust/crates/a/src/lib.rs\0")
    monkeypatch.setattr(ci_scope.subprocess, "run", lambda *_, **__: changed)

    ci_scope.main()

    lines = (tmp_path / "output").read_text().splitlines()
    assert f"every-rust-test={json.dumps(every)}" in lines
    assert "rust=true" in lines
