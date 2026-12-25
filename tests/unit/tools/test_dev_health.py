"""The next merge waits while dev's own Rust tests are red."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from tools import dev_health


def _push(number: int, status: str = "completed") -> dict[str, Any]:
    return {
        "id": number,
        "status": status,
        "head_sha": f"{number:040x}",
        "html_url": f"run/{number}",
    }


def _job(conclusion: str | None, name: str = dev_health.JOB) -> dict[str, Any]:
    return {
        "name": name,
        "status": "in_progress" if conclusion is None else "completed",
        "conclusion": conclusion,
    }


def _red(*pushes: tuple[dict[str, Any], list[dict[str, Any]]]) -> int | None:
    jobs = {push["id"]: found for push, found in pushes}
    red = dev_health.red_push([push for push, _ in pushes], jobs.__getitem__)
    return red and red["id"]


@pytest.mark.parametrize("ending", ["failure", "timed_out"])
def test_a_failed_push_holds_the_next_merge(ending: str) -> None:
    assert _red((_push(2), [_job(ending)]), (_push(1), [_job("success")])) == 2


def test_one_red_half_is_enough_and_both_have_to_end() -> None:
    crates, programs = f"{dev_health.JOB} (crates)", f"{dev_health.JOB} (programs)"
    assert _red((_push(1), [_job("success", crates), _job("failure", programs)])) == 1
    assert _red((_push(1), [_job("success", crates), _job("success", programs)])) is None
    older = (_push(1), [_job("failure", crates)])
    assert (
        _red((_push(2, "in_progress"), [_job("success", crates), _job(None, programs)]), older)
        is None
    )
    assert _red((_push(2), [_job("success", crates), _job("cancelled", programs)]), older) == 1


def test_the_newest_push_decides() -> None:
    assert _red((_push(2), [_job("success")]), (_push(1), [_job("failure")])) is None


def test_a_newer_push_that_still_runs_may_be_the_repair() -> None:
    older = (_push(1), [_job("failure")])
    assert _red((_push(2, "in_progress"), [_job(None)]), older) is None
    assert _red((_push(2, "queued"), []), older) is None


def test_a_push_that_ran_no_rust_test_hides_no_failure() -> None:
    failed = (_push(1), [_job("failure")])
    papers = (_push(3), [_job("skipped"), _job("success", "Fast Gate")])
    stopped = (_push(2), [_job("cancelled")])
    assert _red(papers, stopped, failed) == 1
    assert _red((_push(2), [_job("success", "Fast Gate")]), failed) == 1


@pytest.mark.parametrize(
    ("description", "expected"),
    [
        ("Nothing about it.", 1),
        ("Repairs dev: yes", 1),
        ("- Repairs dev: the homes test read the old rent", 0),
    ],
)
def test_only_the_repair_goes_in_while_dev_is_red(
    description: str, expected: int, tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    event = tmp_path / "event.json"
    event.write_text(json.dumps({"pull_request": {"body": description}}))
    monkeypatch.setenv("GITHUB_EVENT_PATH", str(event))
    monkeypatch.setattr(dev_health, "current_description", lambda _: description)
    answers = {"workflow_runs": [_push(1)], "jobs": [_job("failure")]}
    monkeypatch.setattr(dev_health, "_api", lambda _: answers)
    assert dev_health.main() == expected
