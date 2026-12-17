"""Behavioral contracts for the decisions ledger's generated ADR table."""

from __future__ import annotations

import sys
from pathlib import Path

import pytest

TOOLS_DIR = Path(__file__).resolve().parents[3] / "tools"
sys.path.insert(0, str(TOOLS_DIR))

from decisions_ledger import BEGIN, END, main, render_table  # type: ignore[import-not-found]  # noqa: E402

pytestmark = pytest.mark.unit

REPO_ROOT = TOOLS_DIR.parent


def _write(repo: Path, relative: str, content: str) -> None:
    target = repo / relative
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(content, encoding="utf-8")


def _repo(tmp_path: Path) -> Path:
    _write(
        tmp_path,
        "ai/decisions/index.yaml",
        "decisions:\n"
        "  ADR001_old:\n"
        "    title: The old rule\n"
        "    status: accepted\n"
        "    date: '2026-01-01'\n"
        "    file: ADR001_old.yaml\n"
        "  ADR002_new:\n"
        "    title: |-\n"
        "      The new rule\n"
        "      with a | pipe\n"
        "    status: accepted\n"
        "    date: '2026-02-01'\n"
        "    file: ADR002_new.yaml\n",
    )
    _write(tmp_path, "ai/decisions/ADR001_old.yaml", "ADR001_old:\n  status: accepted\n")
    _write(
        tmp_path,
        "ai/decisions/ADR002_new.yaml",
        "ADR002_new:\n  supersedes:\n    - ADR001 in full\n",
    )
    _write(tmp_path, "ai/decisions/LEDGER.md", f"# Ledger\n\nhand text\n\n{BEGIN}\n{END}\n")
    return tmp_path


def test_table_lists_newest_first_and_names_the_superseding_adr(tmp_path: Path) -> None:
    table = render_table(_repo(tmp_path))
    rows = [line for line in table.splitlines() if line.startswith("| [ADR")]
    assert rows[0].startswith(
        "| [ADR002](ADR002_new.yaml) | 2026-02-01 | accepted | The new rule with a / pipe |"
    )
    assert rows[1].endswith("| ADR002 |")


def test_check_fails_until_regenerated_and_keeps_hand_text(tmp_path: Path) -> None:
    repo = _repo(tmp_path)
    assert main(["--check", "--repo", str(repo)]) == 1
    assert main(["--repo", str(repo)]) == 0
    assert main(["--check", "--repo", str(repo)]) == 0
    text = (repo / "ai/decisions/LEDGER.md").read_text(encoding="utf-8")
    assert "hand text" in text
    assert "[ADR001](ADR001_old.yaml)" in text


def test_missing_markers_fail(tmp_path: Path) -> None:
    repo = _repo(tmp_path)
    _write(repo, "ai/decisions/LEDGER.md", "# Ledger without markers\n")
    assert main(["--check", "--repo", str(repo)]) == 1


def test_committed_ledger_is_current() -> None:
    assert main(["--check", "--repo", str(REPO_ROOT)]) == 0
