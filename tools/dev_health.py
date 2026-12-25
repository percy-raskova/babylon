#!/usr/bin/env python3
"""Hold the next merge while dev's own tests are red.

The slowest Rust tests run on every push to dev and not on a pull request, so a fault that only they see shows up
after the merge. This check stays red on every pull request until dev is repaired. The pull request that repairs it
says so in its description, on a line of its own:

    Repairs dev: <what was broken, in a few words>

Pushes that ran no Rust test, such as a change of papers, say nothing about dev's health and are passed over.
"""

from __future__ import annotations

import json
import os
import re
import sys
import urllib.request
from collections.abc import Callable, Iterable
from pathlib import Path
from typing import Any, Final

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))

from tools.check_test_changes import current_description  # noqa: E402

#: The Rust tests run in two jobs side by side, "Rust Validation (crates)" and "Rust Validation (programs)".
JOB: Final = "Rust Validation"
RECENT_PUSHES: Final = 20
REPAIR: Final = re.compile(r"^\W*Repairs dev:\s*\S+(?:\s+\S+){2,}", re.MULTILINE)


def _api(path: str) -> dict[str, Any]:
    call = urllib.request.Request(  # noqa: S310
        f"{os.environ['GITHUB_API_URL']}/repos/{os.environ['GITHUB_REPOSITORY']}/actions/{path}",
        headers={"Authorization": f"Bearer {os.environ['GITHUB_TOKEN']}"},
    )
    with urllib.request.urlopen(call, timeout=20) as answer:  # noqa: S310
        found: dict[str, Any] = json.load(answer)
    return found


def red_push(
    runs: Iterable[dict[str, Any]], jobs_of: Callable[[int], list[dict[str, Any]]]
) -> dict[str, Any] | None:
    """The newest push that ran the Rust tests, if they failed there; none while a newer one still runs."""
    for run in runs:
        jobs = [job for job in jobs_of(run["id"]) if job["name"].startswith(JOB)]
        if not jobs:
            if run["status"] == "completed":
                continue
            return None
        if any(job["status"] != "completed" for job in jobs):
            return None
        ends = {job["conclusion"] for job in jobs}
        if ends - {"success", "skipped", "cancelled"}:
            return run
        if ends & {"skipped", "cancelled"}:
            continue
        return None
    return None


def main() -> int:
    """Refuse a pull request into dev while dev is red, unless it is the repair."""
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    recent = _api(f"workflows/ci.yml/runs?branch=dev&event=push&per_page={RECENT_PUSHES}")
    red = red_push(
        recent["workflow_runs"],
        lambda run: _api(f"runs/{run}/jobs?per_page=100")["jobs"],
    )
    if red is None:
        print("No failed Rust test stands on dev.")
        return 0
    print(f"dev's Rust tests failed at {red['head_sha'][:9]}: {red['html_url']}")
    if REPAIR.search(current_description(event)):
        print("This pull request says that it repairs dev, so it may go in.")
        return 0
    print(
        "Nothing else merges until dev is repaired. If this change repairs it, add a line to the description:\n"
        "    Repairs dev: <what was broken, in a few words>\n"
        "Then, or once dev is green, run this job again. No push is needed."
    )
    return 1


if __name__ == "__main__":
    sys.exit(main())
