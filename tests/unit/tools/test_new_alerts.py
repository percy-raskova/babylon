"""A pull request that brings a security alert fails; one that only finds an old one does not."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import pytest
from tools import new_alerts


def _alert(number: int, path: str = "tools/a.py") -> dict[str, Any]:
    return {
        "number": number,
        "html_url": f"alert/{number}",
        "rule": {"id": "py/insecure-protocol"},
        "most_recent_instance": {
            "location": {"path": path, "start_line": 7},
            "message": {"text": "Insecure protocol.\nMore."},
        },
    }


def _run(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, open_on: dict[str, list[dict[str, Any]]]
) -> int:
    event = tmp_path / "event.json"
    event.write_text(json.dumps({"pull_request": {"number": 12, "base": {"ref": "dev"}}}))
    monkeypatch.setenv("GITHUB_EVENT_PATH", str(event))
    monkeypatch.setattr(new_alerts, "open_alerts", open_on.__getitem__)
    return new_alerts.main()


def test_an_alert_that_the_target_branch_lacks_fails_and_is_named(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path, capsys: pytest.CaptureFixture[str]
) -> None:
    here = {
        "refs/pull/12/merge": [_alert(3), _alert(9, "tools/b.py")],
        "refs/heads/dev": [_alert(3)],
    }
    assert _run(monkeypatch, tmp_path, here) == 1
    said = capsys.readouterr().out
    assert "tools/b.py:7  py/insecure-protocol  Insecure protocol.  alert/9" in said
    assert "alert/3" not in said


def test_an_alert_that_already_stands_on_the_target_branch_passes(
    monkeypatch: pytest.MonkeyPatch, tmp_path: Path
) -> None:
    here = {"refs/pull/12/merge": [_alert(3)], "refs/heads/dev": [_alert(3), _alert(4)]}
    assert _run(monkeypatch, tmp_path, here) == 0


def test_every_page_of_alerts_is_read() -> None:
    pages = [[_alert(n) for n in range(new_alerts.PAGE)], [_alert(new_alerts.PAGE)]]
    asked: list[tuple[str, int]] = []

    def page(ref: str, number: int) -> list[dict[str, Any]]:
        asked.append((ref, number))
        return pages[number - 1]

    assert len(new_alerts.open_alerts("refs/heads/dev", page)) == new_alerts.PAGE + 1
    assert asked == [("refs/heads/dev", 1), ("refs/heads/dev", 2)]


def test_a_list_without_an_end_is_refused() -> None:
    full = [_alert(n) for n in range(new_alerts.PAGE)]
    with pytest.raises(RuntimeError, match="open alerts"):
        new_alerts.open_alerts("refs/heads/dev", lambda _ref, _number: full)
