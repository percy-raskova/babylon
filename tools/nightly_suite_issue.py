#!/usr/bin/env python3
"""Keep one GitHub issue in step with a nightly result on dev: the full suite, or the release run.

A red run opens the issue, or comments on the one already open. Either way
the issue carries the ``red`` label (created if missing) and is pinned to the
top of the repository's issue list: a red alert. A green run unpins and
closes it. A cancelled or skipped run changes nothing. The issue names the
failed jobs and the failing tests from the Rust nextest report. Stdlib only;
GitHub calls go through ``gh`` with the job's GITHUB_TOKEN (``gh api`` for
REST, ``gh issue pin``/``unpin`` for pinning, which REST does not offer).

The release run is a run of its own that a nightly workflow starts and waits for, so ``SUITE_NAME`` names
the suite and ``SUITE_RUN_ID``, ``SUITE_RUN_ATTEMPT`` and ``SUITE_SHA`` name the run that ended.
"""

from __future__ import annotations

import io
import json
import os
import subprocess
import sys
import zipfile
from collections.abc import Iterable, Mapping, Sequence
from typing import Any, Final

DEFAULT_SUITE: Final = "full suite"
LABEL: Final = "nightly-red"
LABEL_COLOR: Final = "b60205"
RED_LABEL: Final = "red"
RED_LABEL_COLOR: Final = "d73a4a"
LABELS: Final = (
    (LABEL, LABEL_COLOR, "A nightly run on dev is red"),
    (RED_LABEL, RED_LABEL_COLOR, "Red alert: a gate is failing on dev"),
)
#: CI runs the Rust tests in these two halves, each with a report of its own.
RUST_REPORT_PARTS: Final = ("crates", "programs")
MAX_LISTED: Final = 50
# A job's result says "failure" for each of these; a whole run's conclusion tells them apart.
RED_RESULTS: Final = frozenset({"failure", "timed_out", "startup_failure"})
FAILED_CONCLUSIONS: Final = frozenset(
    {"failure", "timed_out", "cancelled", "startup_failure", "action_required"}
)


def title(suite: str) -> str:
    """The issue's title, which also finds it again."""
    return f"Nightly {suite} failing on dev"


def failed_jobs(jobs: Iterable[Mapping[str, Any]]) -> list[str]:
    """Return the sorted names of jobs that ended red."""
    return sorted(
        str(job.get("name", "")) for job in jobs if job.get("conclusion") in FAILED_CONCLUSIONS
    )


def rust_failures(archive: bytes | None) -> tuple[list[str], int]:
    """Read failing test identities from a zipped ``reports/test-results/rust`` tree."""
    if not archive:
        return [], 0
    try:
        with zipfile.ZipFile(io.BytesIO(archive)) as bundle:
            pointer = json.loads(bundle.read("latest.json"))
            summary = json.loads(bundle.read(str(pointer["summary"])))
    except (KeyError, ValueError, zipfile.BadZipFile):
        return [], 0
    tests = [str(failure["test"]) for failure in summary.get("failures", []) if "test" in failure]
    return tests, int(summary.get("failure_count", len(tests)))


def render_failure(
    suite: str,
    run_url: str,
    sha: str,
    jobs: Sequence[str],
    tests: Sequence[str],
    test_count: int,
) -> str:
    """Render the issue body or comment for one red run."""
    lines = [f"The nightly {suite} failed on `dev` at `{sha}`.", "", f"Run: {run_url}", ""]
    lines.append("Failed jobs:")
    lines.extend(f"- {name}" for name in jobs[:MAX_LISTED])
    if not jobs:
        lines.append("- (none reported; see the run)")
    if tests:
        lines += ["", f"Failing Rust tests ({test_count}):"]
        lines.extend(f"- `{test}`" for test in tests[:MAX_LISTED])
        if test_count > min(len(tests), MAX_LISTED):
            lines.append(
                f"- and {test_count - min(len(tests), MAX_LISTED)} more in the run's report"
            )
        lines += ["", "Rerun one locally with `mise run rust:test:q -- -E 'test(=NAME)'`."]
    lines += ["", "This issue closes when a later nightly run is green."]
    return "\n".join(lines) + "\n"


def render_recovery(suite: str, run_url: str, sha: str) -> str:
    """Render the closing comment for a green run."""
    return f"The nightly {suite} is green again on `dev` at `{sha}`.\n\nRun: {run_url}\n"


def plan(result: str, open_issue: int | None) -> str:
    """Choose one action: open, comment, close or none."""
    if result == "success":
        return "close" if open_issue is not None else "none"
    if result in RED_RESULTS:
        return "comment" if open_issue is not None else "open"
    return "none"


def find_open_issue(suite: str, issues: Iterable[Mapping[str, Any]]) -> int | None:
    """Return the oldest open tracking issue, ignoring pull requests."""
    numbers = [
        int(issue["number"])
        for issue in issues
        if "pull_request" not in issue and issue.get("title") == title(suite)
    ]
    return min(numbers, default=None)


def _gh(
    *args: str, payload: Mapping[str, Any] | None = None, check: bool = True
) -> subprocess.CompletedProcess[bytes]:
    completed = subprocess.run(  # noqa: S603 -- fixed gh executable with repository-owned arguments
        ["gh", "api", *args, *(["--input", "-"] if payload is not None else [])],  # noqa: S607
        input=json.dumps(payload).encode() if payload is not None else None,
        capture_output=True,
        check=False,
    )
    if check and completed.returncode != 0:
        sys.stderr.write(completed.stderr.decode(errors="replace"))
        raise subprocess.CalledProcessError(completed.returncode, completed.args)
    return completed


def _gh_issue(repo: str, *args: str) -> None:
    """Run ``gh issue <args>`` for one issue; a failure warns but never fails the job."""
    completed = subprocess.run(  # noqa: S603 -- fixed gh executable with repository-owned arguments
        ["gh", "issue", *args, "--repo", repo],  # noqa: S607
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        sys.stderr.write(
            f"warning: gh issue {' '.join(args)} failed: "
            f"{completed.stderr.decode(errors='replace').strip()}\n"
        )


def _ensure_labels(repo: str) -> None:
    # An existing label answers 422; the issue writes below still apply it.
    for name, color, description in LABELS:
        _gh(
            f"repos/{repo}/labels",
            payload={"name": name, "color": color, "description": description},
            check=False,
        )


def _gh_json_lines(*args: str) -> list[dict[str, Any]]:
    output = _gh(*args).stdout.decode()
    return [json.loads(line) for line in output.splitlines() if line.strip()]


def _rust_report_archive(repo: str, run_id: str, sha: str, part: str) -> bytes | None:
    listed = _gh_json_lines(
        f"repos/{repo}/actions/runs/{run_id}/artifacts?name=rust-test-results-{part}-{sha}",
        "--jq",
        ".artifacts[] | {archive_download_url}",
    )
    if not listed:
        return None
    endpoint = str(listed[0]["archive_download_url"]).removeprefix("https://api.github.com/")
    download = _gh(endpoint, check=False)
    return download.stdout if download.returncode == 0 else None


def main() -> int:
    repo = os.environ["GITHUB_REPOSITORY"]
    suite = os.environ.get("SUITE_NAME", DEFAULT_SUITE)
    run_id = os.environ.get("SUITE_RUN_ID") or os.environ["GITHUB_RUN_ID"]
    attempt = os.environ.get("SUITE_RUN_ATTEMPT") or os.environ.get("GITHUB_RUN_ATTEMPT", "1")
    sha = os.environ.get("SUITE_SHA") or os.environ["GITHUB_SHA"]
    result = os.environ["SUITE_RESULT"]
    run_url = f"{os.environ['GITHUB_SERVER_URL']}/{repo}/actions/runs/{run_id}"

    issues = _gh_json_lines(
        f"repos/{repo}/issues?state=open&labels={LABEL}&per_page=100", "--jq", ".[]"
    )
    open_issue = find_open_issue(suite, issues)
    action = plan(result, open_issue)
    print(f"suite result={result} open issue={open_issue} action={action}")
    if action == "none":
        return 0
    if action == "close":
        assert open_issue is not None
        _gh_issue(repo, "unpin", str(open_issue))
        _gh(
            f"repos/{repo}/issues/{open_issue}/comments",
            payload={"body": render_recovery(suite, run_url, sha)},
        )
        _gh(
            "-X",
            "PATCH",
            f"repos/{repo}/issues/{open_issue}",
            payload={"state": "closed", "state_reason": "completed"},
        )
        return 0

    jobs = _gh_json_lines(
        f"repos/{repo}/actions/runs/{run_id}/attempts/{attempt}/jobs?per_page=100",
        "--paginate",
        "--jq",
        ".jobs[] | {name, conclusion}",
    )
    reports = [
        rust_failures(_rust_report_archive(repo, run_id, sha, part)) for part in RUST_REPORT_PARTS
    ]
    tests = [test for part_tests, _ in reports for test in part_tests]
    test_count = sum(count for _, count in reports)
    body = render_failure(suite, run_url, sha, failed_jobs(jobs), tests, test_count)
    _ensure_labels(repo)
    if action == "comment":
        assert open_issue is not None
        _gh(f"repos/{repo}/issues/{open_issue}/comments", payload={"body": body})
        _gh(f"repos/{repo}/issues/{open_issue}/labels", payload={"labels": [RED_LABEL]})
        _gh_issue(repo, "pin", str(open_issue))
        return 0
    created = _gh(
        f"repos/{repo}/issues",
        payload={"title": title(suite), "body": body, "labels": [LABEL, RED_LABEL]},
    )
    _gh_issue(repo, "pin", str(json.loads(created.stdout)["number"]))
    return 0


if __name__ == "__main__":
    sys.exit(main())
