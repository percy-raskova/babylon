#!/usr/bin/env python3
"""Make a pull request say why, wherever it drops a test, loosens one or changes a setting of the game.

A test can lose its teeth in a change that is about something else: it is removed, ignored, asserts less, leaves
the lane that runs on a pull request, or its number moves until it passes. None of that turns a check red. This
one compares a branch with the commit it left, lists each such change, and stays red until the description of the
pull request gives a reason for each, on a line that begins as the line this check prints.

It judges no reason. It makes the change visible to whoever reads the pull request.
"""

from __future__ import annotations

import argparse
import ast
import difflib
import json
import os
import re
import subprocess
import sys
import tomllib
import urllib.request
from collections import Counter
from collections.abc import Callable, Iterator
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Final

#: The section of the pull request template that the reasons belong in. Any other place in the text counts too.
SECTION: Final = "Tests and settings this change drops or moves"
#: A reason of fewer words says nothing.
MIN_REASON_WORDS: Final = 4
#: A file that loses more tests than this gets one line, with their number.
MAX_TESTS_NAMED: Final = 5
#: How many old and new values the report prints for a file.
MAX_VALUES_SHOWN: Final = 40

_LANES: Final = "tools/rust_test_report.py"
_RUST_TEST: Final = re.compile(r"^\s*#\[(?:\w+::)*test\b")
_RUST_FN: Final = re.compile(r"^(\s*)(?:pub(?:\([^)]*\))?\s+)?(?:async\s+)?fn\s+(\w+)")
_RUST_ASSERT: Final = re.compile(r"\b(?:debug_)?assert(?:_\w+)?!\s*[(\[{]")
#: What a scan for the end of an assert steps over whole: a string, a character.
_RUST_QUOTED: Final = re.compile(r"\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])'")
#: A limit with a name, in Rust or in Python.
_NAMED: Final = re.compile(
    r"^\s*(?:pub(?:\([^)]*\))?\s+)?(?:(?:const|static)\s+)?([A-Z][A-Z0-9_]*)\s*(?::[^=]*)?=\s*"
    r"(-?\d[\d_]*(?:\.\d+)?)\s*;?\s*$"
)
#: A literal that can move without the line around it changing: a digest, a number.
_LITERAL: Final = re.compile(r"\"[0-9a-f]{16,}\"|(?<![\w.])-?\d[\d_]*(?:\.\d[\d_]*)?(?:[eE]-?\d+)?")


@dataclass(frozen=True)
class Test:
    """One test of a file."""

    name: str
    body: str
    ignored: bool
    #: What it asserts, each with its numbers masked: a moved number is reported by itself.
    asserts: tuple[str, ...]


@dataclass(frozen=True)
class Finding:
    """One change that needs a reason: the start of its line, and what the report shows under it."""

    start: str
    details: tuple[str, ...] = ()


@dataclass(frozen=True)
class Change:
    """One changed file, by its path before and after. A side that does not exist is None."""

    old: str | None
    new: str | None
    before: str = field(default="", repr=False)
    after: str = field(default="", repr=False)

    @property
    def path(self) -> str:
        """The path to name it by: where it is now, or where it was."""
        return self.new or self.old or ""


def _masked(text: str) -> str:
    """The text on one line with its numbers masked, however it was broken over lines."""
    text = re.sub(r"\s+", " ", text)
    text = re.sub(r"([(\[{]) | ?,? ([)\]}])", lambda match: match[1] or match[2], text)
    return _LITERAL.sub("#", text)


def _rust_asserts(body: str) -> tuple[str, ...]:
    found = []
    for match in _RUST_ASSERT.finditer(body):
        depth, at = 1, match.end()
        while depth and at < len(body):
            if quoted := _RUST_QUOTED.match(body, at):
                at = quoted.end()
                continue
            depth += (body[at] in "([{") - (body[at] in ")]}")
            at += 1
        found.append(_masked(body[match.start() : at]))
    return tuple(found)


def rust_tests(text: str) -> list[Test]:
    """The `#[test]` functions of a formatted Rust file."""
    lines = text.splitlines()
    tests = []
    index = 0
    while index < len(lines):
        if not _RUST_TEST.match(lines[index]):
            index += 1
            continue
        start = index
        while index < len(lines) and not _RUST_FN.match(lines[index]):
            index += 1
        if index == len(lines):
            break
        match = _RUST_FN.match(lines[index])
        assert match is not None
        # The attributes stand on both sides of `#[test]`.
        while start > 0 and lines[start - 1].lstrip().startswith(("#[", "//")):
            start -= 1
        end = index
        while end < len(lines) - 1 and lines[end] != f"{match[1]}}}":
            end += 1
        body = "\n".join(lines[index + 1 : end])
        tests.append(
            Test(
                name=match[2],
                body=body,
                ignored=any(line.lstrip().startswith("#[ignore") for line in lines[start:index]),
                asserts=_rust_asserts(body),
            )
        )
        index = end + 1
    return tests


def _skips(decorators: list[ast.expr]) -> bool:
    return any(
        isinstance(node, ast.Attribute) and node.attr in {"skip", "skipif", "xfail"}
        for decorator in decorators
        for node in ast.walk(decorator)
    )


def python_tests(text: str) -> list[Test]:
    """The `test_` functions of a Python file."""
    tests = []

    def visit(nodes: list[ast.stmt], ignored: bool) -> None:
        for node in nodes:
            if isinstance(node, ast.ClassDef):
                visit(node.body, ignored or _skips(node.decorator_list))
            elif isinstance(node, ast.FunctionDef | ast.AsyncFunctionDef):
                if not node.name.startswith("test_"):
                    continue
                inside = list(ast.walk(node))
                asserts = [
                    ast.unparse(part.test) for part in inside if isinstance(part, ast.Assert)
                ]
                asserts += [
                    ast.unparse(part)
                    for part in inside
                    if isinstance(part, ast.Call)
                    and isinstance(part.func, ast.Attribute)
                    and part.func.attr == "raises"
                ]
                tests.append(
                    Test(
                        name=node.name,
                        body="\n".join(ast.unparse(part) for part in node.body),
                        ignored=ignored or _skips(node.decorator_list),
                        asserts=tuple(_masked(text) for text in asserts),
                    )
                )

    visit(ast.parse(text).body, ignored=False)
    return tests


def tests_of(path: str, text: str) -> list[Test]:
    """The tests a file holds, by its language."""
    if path.endswith(".rs"):
        return rust_tests(text)
    if path.endswith(".py") and "test" in Path(path).name:
        return python_tests(text)
    return []


def _test_part(path: str, text: str) -> list[str]:
    """The lines of a file whose numbers a test stands on: all of a test file, the test module of another Rust
    file, all of a tool that checks something, and nothing else."""
    lines = text.splitlines()
    name = Path(path).name
    if path.endswith(".rs"):
        if "/tests/" in path or name == "tests.rs" or name.endswith("_tests.rs"):
            return lines
        for index, line in enumerate(lines):
            if line.strip() == "#[cfg(test)]" and not "".join(
                lines[index + 1 : index + 2]
            ).rstrip().endswith(";"):
                return lines[index:]
        return []
    if path.endswith(".py") and (path.startswith("tests/") or re.search(r"tools/.*check", path)):
        return lines
    return []


def moved_literals(before: list[str], after: list[str]) -> list[str]:
    """Each line that kept its words and changed a number or a digest, as `old -> new`."""
    masked = [[_LITERAL.sub("#", line) for line in side] for side in (before, after)]
    moved = []
    matcher = difflib.SequenceMatcher(None, masked[0], masked[1], autojunk=False)
    for block in matcher.get_matching_blocks():
        for offset in range(block.size):
            old, new = before[block.a + offset], after[block.b + offset]
            if old == new or new.lstrip().startswith(("//", "#")):
                continue
            pairs = zip(_LITERAL.findall(old), _LITERAL.findall(new), strict=True)
            values = ", ".join(f"{a} -> {b}" for a, b in pairs if a != b)
            moved.append(f"{values}   in   {' '.join(new.split())}")
    old_limits, new_limits = (
        {match[1]: match[2] for line in side if (match := _NAMED.match(line))}
        for side in (before, after)
    )
    gone = [f"{name} = {old_limits[name]} -> gone" for name in old_limits if name not in new_limits]
    return moved + gone


def _flat(value: Any, at: str = "") -> Iterator[tuple[str, Any]]:
    if isinstance(value, dict):
        for key, inner in value.items():
            yield from _flat(inner, f"{at}.{key}" if at else key)
    elif isinstance(value, list) and value and all(isinstance(row, dict) for row in value):
        seen: Counter[str] = Counter()
        for row in value:
            # A row is known by its words, so that one more row does not move all the others.
            name = ",".join(str(cell) for cell in row.values() if isinstance(cell, str))
            seen[name] += 1
            ordinal = f"#{seen[name]}" if seen[name] > 1 else ""
            yield from _flat(row, f"{at}[{name}{ordinal}]")
    else:
        yield at, value


def moved_settings(before: str, after: str) -> list[str]:
    """Each setting of a file that changed or went, as `key: old -> new`. A new one is no change of an old one."""
    old, new = (dict(_flat(tomllib.loads(text))) for text in (before, after))
    return [
        f"{key}: {value} -> {new.get(key, 'gone')}"
        for key, value in old.items()
        if key not in new or new[key] != value
    ]


def _lane_targets(text: str) -> set[str]:
    for node in ast.walk(ast.parse(text)) if text else ():
        targets = node.targets if isinstance(node, ast.Assign) else [getattr(node, "target", None)]
        if any(getattr(target, "id", "") == "DEV_INTEGRATION_TARGETS" for target in targets):
            return {
                f"{package}:{name}"
                for package, names in ast.literal_eval(node.value).items()  # type: ignore[attr-defined]
                for name in names
            }
    return set()


def _plural(count: int, word: str) -> str:
    return f"{count} {word}{'' if count == 1 else 's'}"


def _removed(changes: list[Change]) -> Iterator[Finding]:
    held_now: Counter[str] = Counter()
    bodies_now: Counter[str] = Counter()
    held_before: Counter[str] = Counter()
    for change in changes:
        for test in tests_of(change.new or "", change.after):
            held_now[test.name] += 1
            bodies_now[test.body] += 1
        held_before.update(test.name for test in tests_of(change.old or "", change.before))
    for change in changes:
        # A test that moved to another file is still there, and so is one that only got another name.
        here = Counter(test.name for test in tests_of(change.new or "", change.after))
        lost = []
        for test in tests_of(change.old or "", change.before):
            if here[test.name] > 0:
                here[test.name] -= 1
            elif held_now[test.name] < held_before[test.name] and not bodies_now[test.body]:
                lost.append(test.name)
        path = change.old or ""
        if len(lost) > MAX_TESTS_NAMED:
            yield Finding(f"- `{path}` ({len(lost)} tests removed):", tuple(lost))
        else:
            yield from (Finding(f"- `{name}` (removed from `{path}`):") for name in lost)


def _switched_off(change: Change) -> Iterator[Finding]:
    before = {test.name: test for test in tests_of(change.old or "", change.before)}
    for test in tests_of(change.new or "", change.after):
        old = before.get(test.name)
        if test.ignored and (old is None or not old.ignored):
            yield Finding(f"- `{test.name}` (switched off):", (change.path,))


def _asserts_gone(change: Change) -> Iterator[Finding]:
    """Tests that stay but no longer assert something that they did, in a line for the file."""
    before = {test.name: test for test in tests_of(change.old or "", change.before)}
    details = []
    count = 0
    for test in tests_of(change.new or "", change.after):
        gone = Counter(before[test.name].asserts if test.name in before else ())
        gone -= Counter(test.asserts)
        count += bool(gone)
        details += [f"{test.name}: {text}" for text in gone]
    if count:
        yield Finding(
            f"- `{change.path}` ({_plural(count, 'test')} no longer asserting what it did):"
            if count == 1
            else f"- `{change.path}` ({count} tests no longer asserting what they did):",
            tuple(details),
        )


def findings(changes: list[Change]) -> list[Finding]:
    """Every change that needs a reason."""
    found = list(_removed(changes))
    for change in changes:
        found += _switched_off(change)
        if change.old is None:
            continue
        if change.new is not None:
            found += _asserts_gone(change)
            moved = moved_literals(
                _test_part(change.old, change.before), _test_part(change.new, change.after)
            )
            if moved:
                found.append(
                    Finding(
                        f"- `{change.path}` ({_plural(len(moved), 'line')} with a moved number):",
                        tuple(moved),
                    )
                )
        if change.old.startswith("content/") and change.old.endswith(".toml"):
            settings = moved_settings(change.before, change.after)
            if settings:
                found.append(
                    Finding(
                        f"- `{change.path}` ({_plural(len(settings), 'setting')} changed):",
                        tuple(settings),
                    )
                )
        if change.old == _LANES:
            gone = _lane_targets(change.before) - _lane_targets(change.after)
            found += [
                Finding(f"- `{name}` (no longer runs on a pull request):") for name in sorted(gone)
            ]
    return found


def unexplained(found: list[Finding], description: str) -> list[Finding]:
    """The findings with no line of the description that starts as theirs and goes on with a reason."""
    lines = [" ".join(line.replace("*", "-", 1).split()) for line in description.splitlines()]

    def explained(finding: Finding) -> bool:
        reasons = (line[len(finding.start) :] for line in lines if line.startswith(finding.start))
        return any(len(reason.split()) >= MIN_REASON_WORDS for reason in reasons)

    return [finding for finding in found if not explained(finding)]


def _git(*arguments: str) -> bytes:
    return subprocess.run(["git", *arguments], check=True, capture_output=True).stdout


def read_changes(base: str, head: str) -> list[Change]:
    """The files that differ between the commit a branch left and its head."""
    fork = _git("merge-base", base, head).decode().strip()
    rows = _git("diff", "--name-status", "-M", "-z", fork, head).decode().split("\0")
    changes = []
    index = 0

    def text(commit: str, path: str | None) -> str:
        if path is None or not path.endswith((".rs", ".py", ".toml")):
            return ""
        return _git("show", f"{commit}:{path}").decode("utf-8", "replace")

    while index < len(rows) - 1:
        status = rows[index]
        paths = rows[index + 1 : index + (3 if status[0] in "RC" else 2)]
        index += 1 + len(paths)
        old = None if status[0] in "AC" else paths[0]
        new = None if status[0] == "D" else paths[-1]
        changes.append(Change(old, new, text(fork, old), text(head, new)))
    return changes


def current_description(event: dict[str, Any]) -> str:
    """The description as it reads now: a job that runs again still holds the event of its first run."""
    request = event["pull_request"]
    body = request.get("body") or ""
    call = urllib.request.Request(  # noqa: S310  the address is GitHub's own, from its event
        request["url"], headers={"Accept": "application/vnd.github+json"}
    )
    if token := os.environ.get("GITHUB_TOKEN"):
        call.add_header("Authorization", f"Bearer {token}")
    try:
        with urllib.request.urlopen(call, timeout=20) as answer:  # noqa: S310
            return json.load(answer).get("body") or ""
    except (OSError, ValueError) as error:
        print(f"The description could not be read again ({error}); using the event's.")
        return str(body)


def report(
    found: list[Finding], missing: list[Finding], show: Callable[[str], None] = print
) -> None:
    """Print each finding with what changed, then the lines to fill in."""
    for finding in found:
        show(finding.start.removeprefix("- ").rstrip(":"))
        for line in finding.details[:MAX_VALUES_SHOWN]:
            show(f"    {line}")
        if len(finding.details) > MAX_VALUES_SHOWN:
            show(f"    and {len(finding.details) - MAX_VALUES_SHOWN} more")
    if missing:
        show(f'\nGive each of these a reason in the description, under "{SECTION}",')
        show("then run the failed jobs again. No push is needed.\n")
        for finding in missing:
            show(f"{finding.start} <why>")


def main() -> int:
    """Compare two commits, and hold the description to what changed between them."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base", help="a commit or branch; default: the pull request's")
    parser.add_argument("--head", default="HEAD")
    parser.add_argument("--description", type=Path, help="a file with the description")
    arguments = parser.parse_args()
    description = arguments.description.read_text() if arguments.description else ""
    base, head = arguments.base, arguments.head
    if base is None:
        event = json.loads(Path(os.environ["GITHUB_EVENT_PATH"]).read_text())
        if "pull_request" not in event:
            parser.error("--base is needed outside a pull request")
        base = event["pull_request"]["base"]["sha"]
        head = event["pull_request"]["head"]["sha"]
        description = current_description(event)
    found = findings(read_changes(base, head))
    missing = unexplained(found, description)
    report(found, missing)
    if not found:
        print("No test is dropped or loosened, and no setting changed.")
    elif not missing:
        print("\nEvery one has its reason.")
    return 1 if missing else 0


if __name__ == "__main__":
    sys.exit(main())
