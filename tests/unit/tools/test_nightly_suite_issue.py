"""Contracts for the nightly full-suite issue reporter."""

from __future__ import annotations

import io
import json
import zipfile

import pytest
from tools import nightly_suite_issue as reporter


def _report_zip(failures: list[dict[str, str]], count: int | None = None) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as bundle:
        bundle.writestr("latest.json", json.dumps({"summary": "abc/run-1/summary.json"}))
        bundle.writestr(
            "abc/run-1/summary.json",
            json.dumps(
                {
                    "failures": failures,
                    "failure_count": len(failures) if count is None else count,
                }
            ),
        )
    return buffer.getvalue()


@pytest.mark.parametrize(
    ("result", "open_issue", "action"),
    [
        ("failure", None, "open"),
        ("failure", 7, "comment"),
        ("success", 7, "close"),
        ("success", None, "none"),
        ("cancelled", 7, "none"),
        ("skipped", None, "none"),
    ],
)
def test_one_issue_tracks_red_and_green_runs(
    result: str, open_issue: int | None, action: str
) -> None:
    assert reporter.plan(result, open_issue) == action


def test_open_issue_is_found_by_title_prefix_not_pull_requests() -> None:
    issues = [
        {"number": 12, "title": "Nightly full suite failing on dev"},
        {"number": 3, "title": "Nightly full suite failing on dev", "pull_request": {}},
        {"number": 9, "title": "Unrelated nightly-red note"},
        {"number": 10, "title": "Nightly full suite failing on dev"},
    ]
    assert reporter.find_open_issue(issues) == 10
    assert reporter.find_open_issue([]) is None


def test_failed_jobs_lists_only_red_conclusions() -> None:
    jobs = [
        {"name": "CI / Rust Validation", "conclusion": "failure"},
        {"name": "CI / PostgreSQL Contract (archive)", "conclusion": "timed_out"},
        {"name": "CI / Rust Lint", "conclusion": "success"},
        {"name": "CI / Python Tooling Tests", "conclusion": "skipped"},
        {"name": "Report to the nightly issue", "conclusion": None},
    ]
    assert reporter.failed_jobs(jobs) == [
        "CI / PostgreSQL Contract (archive)",
        "CI / Rust Validation",
    ]


def test_rust_failures_follow_the_latest_report_pointer() -> None:
    archive = _report_zip([{"test": "babylon-tick::organizer_replay replays"}], count=3)
    assert reporter.rust_failures(archive) == (["babylon-tick::organizer_replay replays"], 3)
    assert reporter.rust_failures(None) == ([], 0)
    assert reporter.rust_failures(b"not a zip") == ([], 0)


def test_failure_body_names_run_jobs_and_bounded_tests() -> None:
    tests = [f"crate::test_{index}" for index in range(reporter.MAX_LISTED + 5)]
    body = reporter.render_failure(
        "https://github.com/o/r/actions/runs/1", "abc123", ["CI / Rust Validation"], tests, 80
    )
    assert "https://github.com/o/r/actions/runs/1" in body
    assert "`abc123`" in body
    assert "- CI / Rust Validation" in body
    assert "Failing Rust tests (80):" in body
    assert body.count("- `crate::test_") == reporter.MAX_LISTED
    assert f"- and {80 - reporter.MAX_LISTED} more" in body


def test_titles_share_the_stable_prefix() -> None:
    assert reporter.TITLE.startswith(reporter.TITLE_PREFIX)
    assert reporter.LABEL == "nightly-red"
    assert reporter.RED_LABEL == "red"
    assert [name for name, _, _ in reporter.LABELS] == ["nightly-red", "red"]


@pytest.mark.parametrize(
    ("result", "existing", "writes"),
    [
        (
            "failure",
            [],
            [
                "POST repos/o/r/labels",
                "POST repos/o/r/labels",
                "POST repos/o/r/issues",
                "gh issue pin 9 --repo o/r",
            ],
        ),
        (
            "failure",
            [{"number": 4, "title": reporter.TITLE}],
            [
                "POST repos/o/r/labels",
                "POST repos/o/r/labels",
                "POST repos/o/r/issues/4/comments",
                "POST repos/o/r/issues/4/labels",
                "gh issue pin 4 --repo o/r",
            ],
        ),
        (
            "success",
            [{"number": 4, "title": reporter.TITLE}],
            [
                "gh issue unpin 4 --repo o/r",
                "POST repos/o/r/issues/4/comments",
                "PATCH repos/o/r/issues/4",
            ],
        ),
        ("success", [], []),
        ("cancelled", [{"number": 4, "title": reporter.TITLE}], []),
    ],
)
def test_main_writes_only_the_planned_issue_calls(
    monkeypatch: pytest.MonkeyPatch,
    result: str,
    existing: list[dict[str, object]],
    writes: list[str],
) -> None:
    for name, value in {
        "GITHUB_REPOSITORY": "o/r",
        "GITHUB_RUN_ID": "1",
        "GITHUB_RUN_ATTEMPT": "1",
        "GITHUB_SHA": "abc",
        "GITHUB_SERVER_URL": "https://github.com",
        "SUITE_RESULT": result,
    }.items():
        monkeypatch.setenv(name, value)
    recorded: list[str] = []
    payloads: list[dict[str, object]] = []

    def fake_gh(*args: str, payload: dict[str, object] | None = None, check: bool = True):
        method = args[1] if args[0] == "-X" else ("POST" if payload is not None else "GET")
        endpoint = args[2] if args[0] == "-X" else args[0]
        if method != "GET":
            recorded.append(f"{method} {endpoint}")
            payloads.append(payload or {})
            stdout = json.dumps({"number": 9}).encode() if endpoint == "repos/o/r/issues" else b""
        elif endpoint.startswith("repos/o/r/issues?"):
            stdout = "\n".join(json.dumps(issue) for issue in existing).encode()
        elif "/jobs" in endpoint:
            stdout = json.dumps({"name": "CI / Rust Validation", "conclusion": "failure"}).encode()
        else:
            stdout = b""
        return reporter.subprocess.CompletedProcess(args, 0, stdout=stdout, stderr=b"")

    def fake_gh_issue(repo: str, *args: str) -> None:
        recorded.append(" ".join(["gh issue", *args, "--repo", repo]))

    monkeypatch.setattr(reporter, "_gh", fake_gh)
    monkeypatch.setattr(reporter, "_gh_issue", fake_gh_issue)
    assert reporter.main() == 0
    assert recorded == writes
    if "POST repos/o/r/issues" in writes:
        created = payloads[recorded.index("POST repos/o/r/issues")]
        assert created["title"] == reporter.TITLE
        assert created["labels"] == ["nightly-red", "red"]
        assert "CI / Rust Validation" in str(created["body"])
    if "POST repos/o/r/issues/4/labels" in writes:
        assert payloads[recorded.index("POST repos/o/r/issues/4/labels")] == {"labels": ["red"]}


def test_pin_failure_warns_without_failing_the_job(
    monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]
) -> None:
    calls: list[list[str]] = []

    def fake_run(command: list[str], **_: object):
        calls.append(command)
        return reporter.subprocess.CompletedProcess(command, 1, stdout=b"", stderr=b"denied")

    monkeypatch.setattr(reporter.subprocess, "run", fake_run)
    reporter._gh_issue("o/r", "pin", "4")
    assert calls == [["gh", "issue", "pin", "4", "--repo", "o/r"]]
    assert "warning: gh issue pin 4 failed: denied" in capsys.readouterr().err
