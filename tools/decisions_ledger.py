#!/usr/bin/env python3
"""Regenerate or check the ADR table in ``ai/decisions/LEDGER.md``.

The ledger is the one file an agent searches before it proposes a design or
asks the Director a question. Its hand-written sections hold rulings that live
outside an ADR. Its ADR table is generated here from ``ai/decisions/index.yaml``
and each record's supersession fields, so the table can never drift from the
records: ``--check`` fails when the committed table differs from a fresh one.
"""

from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path
from typing import Final

import yaml

ROOT: Final = Path(__file__).resolve().parents[1]
DECISIONS: Final = Path("ai/decisions")
INDEX: Final = DECISIONS / "index.yaml"
LEDGER: Final = DECISIONS / "LEDGER.md"
BEGIN: Final = "<!-- BEGIN GENERATED ADR TABLE: tools/decisions_ledger.py -->"
END: Final = "<!-- END GENERATED ADR TABLE -->"
MAX_TITLE: Final = 240
SUPERSESSION_KEYS: Final = (
    "supersedes",
    "partially_supersedes",
    "supersedes_scope",
    "supersedes_scope_of",
)
_ADR_NUMBER: Final = re.compile(r"\bADR[-_ ]?(\d{3})\b")
_KEY_NUMBER: Final = re.compile(r"^ADR(\d{3})")


class LedgerError(Exception):
    """The ledger or the ADR records cannot be read as expected."""


def _number(key: str) -> int:
    match = _KEY_NUMBER.match(key)
    if match is None:
        raise LedgerError(f"index key {key!r} does not start with ADR and three digits")
    return int(match.group(1))


def _record_body(path: Path) -> dict[str, object]:
    loaded = yaml.safe_load(path.read_text(encoding="utf-8"))
    if not isinstance(loaded, dict):
        return {}
    if len(loaded) == 1:
        (only,) = loaded.values()
        if isinstance(only, dict):
            return only
    return loaded


def _superseders(root: Path, index: dict[str, dict[str, object]]) -> dict[int, set[int]]:
    """Map each ADR number to the ADRs whose supersession fields name it."""
    found: dict[int, set[int]] = {}
    for key, entry in index.items():
        file_name = entry.get("file")
        if not isinstance(file_name, str):
            continue
        path = root / DECISIONS / file_name
        if not path.is_file():
            raise LedgerError(f"{key}: index names {file_name}, which does not exist")
        body = _record_body(path)
        newer = _number(key)
        for field in SUPERSESSION_KEYS:
            text = str(body.get(field, ""))
            for match in _ADR_NUMBER.finditer(text):
                older = int(match.group(1))
                if older != newer:
                    found.setdefault(older, set()).add(newer)
    return found


def _one_line(text: object) -> str:
    flat = " ".join(str(text).split()).replace("|", "/")
    if len(flat) > MAX_TITLE:
        return flat[: MAX_TITLE - 1].rstrip() + "…"
    return flat


def render_table(root: Path) -> str:
    """Return the generated ADR table, newest ADR first."""
    loaded = yaml.safe_load((root / INDEX).read_text(encoding="utf-8"))
    if not isinstance(loaded, dict) or not isinstance(loaded.get("decisions"), dict):
        raise LedgerError(f"{INDEX} has no `decisions` mapping")
    index: dict[str, dict[str, object]] = loaded["decisions"]
    superseders = _superseders(root, index)
    rows = sorted(index.items(), key=lambda item: (_number(item[0]), item[0]), reverse=True)
    lines = [
        "| ADR | Date | Status | Ruling | Later ADRs that supersede it in whole or part |",
        "| --- | --- | --- | --- | --- |",
    ]
    for key, entry in rows:
        number = _number(key)
        later = ", ".join(f"ADR{n:03d}" for n in sorted(superseders.get(number, set())))
        file_name = entry.get("file")
        label = f"ADR{number:03d}"
        cell = f"[{label}]({file_name})" if isinstance(file_name, str) else label
        lines.append(
            f"| {cell} | {entry.get('date', '')} | {entry.get('status', '')} "
            f"| {_one_line(entry.get('title', ''))} | {later} |"
        )
    return "\n".join(lines) + "\n"


def _splice(ledger_text: str, table: str) -> str:
    start = ledger_text.find(BEGIN)
    stop = ledger_text.find(END)
    if start < 0 or stop < start:
        raise LedgerError(f"{LEDGER} must contain the markers {BEGIN!r} and {END!r}, in order")
    return ledger_text[: start + len(BEGIN)] + "\n\n" + table + "\n" + ledger_text[stop:]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if the table is stale")
    parser.add_argument("--repo", type=Path, default=ROOT)
    args = parser.parse_args(argv)
    path = args.repo / LEDGER
    try:
        current = path.read_text(encoding="utf-8")
        fresh = _splice(current, render_table(args.repo))
    except (LedgerError, OSError, yaml.YAMLError) as error:
        print(f"decisions ledger: {error}", file=sys.stderr)
        return 1
    if args.check:
        if fresh != current:
            print(
                f"decisions ledger: the ADR table in {LEDGER} is out of date with {INDEX}.\n"
                "Run `mise run decisions:ledger` and commit the result.",
                file=sys.stderr,
            )
            return 1
        return 0
    if fresh != current:
        path.write_text(fresh, encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main())
