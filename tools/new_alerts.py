#!/usr/bin/env python3
"""Fail a pull request that brings a security alert which the branch it goes into does not have.

GitHub scans the pull request as it would be after the merge. An alert that is open there and not open on the target
branch is new, wherever in the code it stands. A dismissed alert is not open, so a false alarm that somebody
dismissed on GitHub does not come back.
"""

from __future__ import annotations

import json
import os
import sys
import urllib.parse
import urllib.request
from collections.abc import Callable, Iterable
from pathlib import Path
from typing import Any, Final

PAGE: Final = 100
MOST_PAGES: Final = 20


def _page(ref: str, number: int) -> list[dict[str, Any]]:
    asked = urllib.parse.urlencode(
        {"state": "open", "ref": ref, "per_page": PAGE, "page": number, "tool_name": "CodeQL"}
    )
    call = urllib.request.Request(  # noqa: S310
        f"{os.environ['GITHUB_API_URL']}/repos/{os.environ['GITHUB_REPOSITORY']}/code-scanning/alerts?{asked}",
        headers={"Authorization": f"Bearer {os.environ['GITHUB_TOKEN']}"},
    )
    with urllib.request.urlopen(call, timeout=30) as answer:  # noqa: S310
        found: list[dict[str, Any]] = json.load(answer)
    return found


def open_alerts(
    ref: str, page: Callable[[str, int], list[dict[str, Any]]] = _page
) -> list[dict[str, Any]]:
    """Every alert that is open on a branch or a pull request."""
    alerts: list[dict[str, Any]] = []
    for number in range(1, MOST_PAGES + 1):
        found = page(ref, number)
        alerts += found
        if len(found) < PAGE:
            return alerts
    raise RuntimeError(f"{ref} has more than {PAGE * MOST_PAGES} open alerts")


def new_alerts(
    here: Iterable[dict[str, Any]], there: Iterable[dict[str, Any]]
) -> list[dict[str, Any]]:
    """The alerts of the pull request that its target branch does not have."""
    known = {alert["number"] for alert in there}
    return [alert for alert in here if alert["number"] not in known]


def line(alert: dict[str, Any]) -> str:
    """One alert in a line: where it stands, what it says, and its page."""
    seen = alert["most_recent_instance"]
    where = seen["location"]
    return (
        f"{where['path']}:{where['start_line']}  {alert['rule']['id']}  "
        f"{seen['message']['text'].splitlines()[0]}  {alert['html_url']}"
    )


def main() -> int:
    """Compare the pull request with the branch it goes into."""
    event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
    pull = event["pull_request"]
    target = pull["base"]["ref"]
    found = new_alerts(
        open_alerts(f"refs/pull/{pull['number']}/merge"), open_alerts(f"refs/heads/{target}")
    )
    if not found:
        print(f"No security alert here that {target} does not have.")
        return 0
    print(f"{len(found)} security alert(s) here that {target} does not have:")
    for alert in found:
        print(f"  {line(alert)}")
    print(
        "Repair the code. If an alert is a false alarm, say so to the owner, who can dismiss it on its page;\n"
        "then run this job again. No push is needed."
    )
    return 1


if __name__ == "__main__":
    sys.exit(main())
