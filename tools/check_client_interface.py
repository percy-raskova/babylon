#!/usr/bin/env python3
"""Client interface gate (ADR350): old interface patterns stay at their ceilings.

Counts eight text patterns in the production source of the Bevy client and
compares each count with a ceiling in ``interface_gate.toml``. Stdlib-only, so
it runs under plain ``python3``. Also invocable as
``mise run check:client-interface``. Specification:
``docs/agents/client-interface.md``, section "The gate".
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
import tomllib
from collections.abc import Sequence
from dataclasses import dataclass
from pathlib import Path

CEILINGS_PATH = "rust/crates/babylon-client/interface_gate.toml"
SCAN_ROOT = "rust/crates/babylon-client/src"
KIT_ROOT = "rust/crates/babylon-interface/src"
DEFAULT_BASE_REF = "origin/dev"

MEASURE_PATTERNS: dict[str, re.Pattern[str]] = {
    "colour_literals": re.compile(
        r"\bColor::(?:(?:srgb|srgba|srgb_u8|srgba_u8|srgb_from_array|linear_rgb|linear_rgba"
        r"|hsl|hsla|hsv|hsva|hwb|hwba|lab|laba|lch|lcha|oklab|oklaba|oklch|oklcha|xyz|xyza|hex)\("
        r"|(?:WHITE|BLACK)\b)"
        r"|\b(?:Srgba|LinearRgba|Hsla|Hsva|Hwba|Laba|Lcha|Oklaba|Oklcha|Xyza)"
        r"(?:::(?:new|rgb|rgba|hex|rgb_u8|rgba_u8|[A-Z][A-Z0-9_]*)\b|\s*\{)"
        r"|\bpalettes::(?:css|tailwind|basic)\b"
    ),
    "rounded_corners": re.compile(r"\bBorderRadius(?:::(?!ZERO\b)\w+|\s*\{)"),
    "mode_flags": re.compile(
        r"^\s*(?:pub(?:\([\w:]+\))?\s+)?(?:\w+_)?(?:open|visible|expanded|shown|hidden|collapsed)"
        r"\s*:\s*bool\b",
        re.MULTILINE,
    ),
    "deprecated_interaction": re.compile(r"\b(?:Deprecated)?Interaction\b"),
    "state_types_outside_navigation": re.compile(
        r"derive\([^)]*\b(?:States|SubStates)\b[^)]*\)|\bimpl\s+ComputedStates\s+for\b"
    ),
    "state_writes_outside_navigation": re.compile(
        r"\bNextState\b|\.set_state(?:_if_different)?\s*\("
    ),
    "modal_guard_tokens": re.compile(r"\b(?:menu_open|splash_visible|comparison_open)\b"),
    "hand_built_nodes": re.compile(r"\bNode\s*\{"),
}

_SKIPPED_FILE = re.compile(r"(^|_)tests?(_|\.rs$)|^test_support\.rs$|_fixture\.rs$")
_CFG_TEST = "#[cfg(test)]"
_MODULE_LINE = re.compile(r"^(?:pub(?:\([\w:]+\))? )?mod \w+ \{(\})?$")
_LINE_COMMENT = re.compile(r"(?<!:)//.*$")
_RULE = re.compile(r"^UI-\d{2}$")
_ISSUE = re.compile(r"^PER-\d+$")


@dataclass(frozen=True)
class MeasureConfig:
    name: str
    rule: str
    ceiling: int
    enforced: bool
    exempt: tuple[str, ...]


# Fixed in the tool, not in the ceilings file: the kit crate allows none of these.
KIT_MEASURES: tuple[MeasureConfig, ...] = (
    MeasureConfig("colour_literals", "UI-05", 0, True, ("theme/",)),
    MeasureConfig("rounded_corners", "UI-05", 0, True, ()),
    MeasureConfig("deprecated_interaction", "UI-06", 0, True, ()),
)


@dataclass(frozen=True)
class Allowance:
    measure: str
    amount: int | None
    exempt: str | None
    issue: str
    reason: str


@dataclass(frozen=True)
class GateConfig:
    measures: tuple[MeasureConfig, ...]
    allowances: tuple[Allowance, ...]


@dataclass(frozen=True)
class SourceFile:
    relative_path: str
    text: str


@dataclass(frozen=True)
class Match:
    relative_path: str
    line: int
    source_line: str


def _test_module_end(lines: list[str], start: int) -> int | None:
    """Index of the last line of a ``#[cfg(test)]`` module that starts at ``start``."""
    index = start + 1
    while index < len(lines) and lines[index].startswith("#["):
        index += 1
    if index >= len(lines):
        return None
    module = _MODULE_LINE.match(lines[index])
    if module is None:
        return None
    if module.group(1):
        return index
    while index < len(lines) and lines[index] != "}":
        index += 1
    return min(index, len(lines) - 1)


def production_text(raw: str) -> str:
    """Line comments and test module blocks removed; removed lines stay empty."""
    lines = raw.splitlines()
    kept: list[str] = []
    index = 0
    while index < len(lines):
        end = _test_module_end(lines, index) if lines[index] == _CFG_TEST else None
        if end is None:
            kept.append(_LINE_COMMENT.sub("", lines[index]))
            index += 1
        else:
            kept.extend([""] * (end - index + 1))
            index = end + 1
    return "\n".join(kept)


def read_sources(root: Path) -> tuple[SourceFile, ...]:
    """Production text of every counted ``*.rs`` file under ``root``, sorted."""
    sources: list[SourceFile] = []
    for path in sorted(root.rglob("*.rs")):
        if _SKIPPED_FILE.search(path.name):
            continue
        sources.append(
            SourceFile(path.relative_to(root).as_posix(), production_text(path.read_text()))
        )
    return tuple(sources)


def _is_exempt(relative_path: str, exempt: tuple[str, ...]) -> bool:
    return any(relative_path == entry or relative_path.startswith(entry) for entry in exempt)


def find_matches(measure: MeasureConfig, sources: Sequence[SourceFile]) -> tuple[Match, ...]:
    """Every match of the measure's expression outside its exempt paths."""
    pattern = MEASURE_PATTERNS[measure.name]
    found: list[Match] = []
    for source in sources:
        if _is_exempt(source.relative_path, measure.exempt):
            continue
        lines = source.text.split("\n")
        for hit in pattern.finditer(source.text):
            text = hit.group()
            first_visible = hit.start() + len(text) - len(text.lstrip())
            line = source.text.count("\n", 0, first_visible) + 1
            found.append(Match(source.relative_path, line, lines[line - 1].strip()))
    return tuple(found)


def _toml_error(table: dict[str, object], key: str, kind: type, label: str) -> str | None:
    value = table.get(key)
    if not isinstance(value, kind) or (kind is int and isinstance(value, bool)):
        return f"{label}: `{key}` must be {kind.__name__}"
    return None


def parse_config(text: str) -> tuple[GateConfig | None, tuple[str, ...]]:
    """Parse and validate the ceilings file; errors come back as messages."""
    try:
        data = tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        return None, (f"{CEILINGS_PATH}: invalid TOML: {error}",)
    errors: list[str] = []
    for key in sorted(set(data) - {"measure", "allowance"}):
        errors.append(f"unknown key `{key}`: the scan root is fixed in the tool; remove it")
    raw_measures = data.get("measure", {})
    if not isinstance(raw_measures, dict):
        raw_measures = {}
        errors.append("`measure` must be a table")
    for name in sorted(set(raw_measures) - set(MEASURE_PATTERNS)):
        errors.append(f"unknown measure `{name}`: remove it from {CEILINGS_PATH}")
    for name in sorted(set(MEASURE_PATTERNS) - set(raw_measures)):
        errors.append(f"missing measure `{name}`: add a [measure.{name}] table to {CEILINGS_PATH}")
    measures: list[MeasureConfig] = []
    for name in MEASURE_PATTERNS:
        table = raw_measures.get(name)
        if not isinstance(table, dict):
            continue
        label = f"measure.{name}"
        for key in sorted(set(table) - {"rule", "ceiling", "enforced", "exempt"}):
            errors.append(f"{label}: unknown key `{key}`")
        problems = [
            _toml_error(table, "ceiling", int, label),
            _toml_error(table, "enforced", bool, label),
            _toml_error(table, "rule", str, label),
        ]
        ceiling, rule, exempt = table.get("ceiling"), table.get("rule"), table.get("exempt", [])
        if isinstance(ceiling, int) and not isinstance(ceiling, bool) and ceiling < 0:
            problems.append(f"{label}: `ceiling` must not be negative")
        if isinstance(rule, str) and not _RULE.match(rule):
            problems.append(f"{label}: `rule` must look like UI-05")
        if not isinstance(exempt, list) or not all(isinstance(entry, str) for entry in exempt):
            problems.append(f"{label}: `exempt` must be a list of strings")
        failed = [problem for problem in problems if problem]
        errors.extend(failed)
        if not failed:
            measures.append(MeasureConfig(name, rule, ceiling, table["enforced"], tuple(exempt)))
    allowances: list[Allowance] = []
    raw_allowances = data.get("allowance", [])
    for index, row in enumerate(
        raw_allowances if isinstance(raw_allowances, list) else [], start=1
    ):
        allowance, problem = _parse_allowance(row, index)
        if problem:
            errors.append(problem)
        elif allowance:
            allowances.append(allowance)
    if errors:
        return None, tuple(errors)
    return GateConfig(tuple(measures), tuple(allowances)), ()


def _parse_allowance(row: object, index: int) -> tuple[Allowance | None, str | None]:
    label = f"allowance row {index}"
    if not isinstance(row, dict):
        return None, f"{label}: must be a table"
    unknown = sorted(set(row) - {"measure", "amount", "exempt", "issue", "reason"})
    if unknown:
        return None, f"{label}: unknown key `{unknown[0]}`"
    measure, amount, exempt = row.get("measure"), row.get("amount"), row.get("exempt")
    issue, reason = row.get("issue"), row.get("reason")
    if measure not in MEASURE_PATTERNS:
        return None, f"{label}: `measure` must name a known measure"
    if (amount is None) == (exempt is None):
        return None, f"{label}: give exactly one of `amount` or `exempt`"
    if amount is not None and (
        not isinstance(amount, int) or isinstance(amount, bool) or amount < 1
    ):
        return None, f"{label}: `amount` must be a positive integer"
    if exempt is not None and (not isinstance(exempt, str) or not exempt):
        return None, f"{label}: `exempt` must be a non-empty string"
    if not isinstance(issue, str) or not _ISSUE.match(issue):
        return None, f"{label}: `issue` must look like PER-123"
    if not isinstance(reason, str) or not reason.strip():
        return None, f"{label}: `reason` must say why the allowance is needed"
    return Allowance(measure, amount, exempt, issue, reason), None


def check_counts(config: GateConfig, counts: dict[str, int]) -> tuple[str, ...]:
    """Enforced measures must equal their ceiling; reported ones never fail."""
    errors: list[str] = []
    for measure in config.measures:
        count = counts[measure.name]
        if not measure.enforced:
            continue
        if count > measure.ceiling:
            errors.append(
                f"{measure.name}: count {count} is above ceiling {measure.ceiling} ({measure.rule}); "
                f"run `--list {measure.name}` to see each use and remove the new one"
            )
        elif count < measure.ceiling:
            errors.append(
                f"{measure.name}: count {count} is below ceiling {measure.ceiling} ({measure.rule}); "
                f"set `ceiling = {count}` in interface_gate.toml in the same commit"
            )
    return tuple(errors)


def check_rise(current: GateConfig, base: GateConfig) -> tuple[str, ...]:
    """A ceiling rises only with allowance rows added since the base."""
    errors: list[str] = []
    base_measures = {measure.name: measure for measure in base.measures}
    new_rows = [row for row in current.allowances if row not in base.allowances]
    for measure in current.measures:
        before = base_measures.get(measure.name)
        if before is None:
            continue
        if before.enforced and not measure.enforced:
            errors.append(
                f"{measure.name}: enforced in the base and reported now; keep it enforced"
            )
        rise = measure.ceiling - before.ceiling
        covered = sum(
            row.amount or 0 for row in new_rows if row.measure == measure.name and row.amount
        )
        if rise > 0 and covered < rise:
            errors.append(
                f"{measure.name}: ceiling rose from {before.ceiling} to {measure.ceiling} "
                f"without an [[allowance]] row covering {rise}; add one that names its PER issue"
            )
        for path in measure.exempt:
            if path in before.exempt:
                continue
            if not any(row.measure == measure.name and row.exempt == path for row in new_rows):
                errors.append(
                    f"{measure.name}: new exempt path `{path}` needs an [[allowance]] row "
                    f'with `exempt = "{path}"` that names its PER issue'
                )
    return tuple(errors)


def load_base_config(root: Path, base_ref: str) -> tuple[GateConfig | None, str | None]:
    """The ceilings file at the merge base, or a reason the rise check is skipped."""
    merge_base = _git(root, ["merge-base", "HEAD", base_ref])
    if merge_base is None:
        return None, f"no merge base with {base_ref}"
    text = _git(root, ["show", f"{merge_base.strip()}:{CEILINGS_PATH}"])
    if text is None:
        return None, f"{CEILINGS_PATH} is absent at the merge base with {base_ref}"
    config, errors = parse_config(text)
    if config is None:
        return None, f"the base copy of the ceilings file is invalid: {errors[0]}"
    return config, None


def _git(root: Path, arguments: list[str]) -> str | None:
    try:
        proc = subprocess.run(
            ["git", *arguments], cwd=root, capture_output=True, text=True, check=False, timeout=30
        )
    except (OSError, subprocess.TimeoutExpired):
        return None
    return proc.stdout if proc.returncode == 0 else None


def main(argv: Sequence[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parent.parent)
    parser.add_argument("--base", default=DEFAULT_BASE_REF)
    parser.add_argument("--list", dest="list_measure", metavar="MEASURE")
    parser.add_argument("--kit", action="store_true", help="with --list: list the kit crate")
    args = parser.parse_args(argv)
    if args.kit and args.list_measure is None:
        parser.error("--kit only works with --list MEASURE")
    root: Path = args.root

    try:
        text = (root / CEILINGS_PATH).read_text()
    except OSError as error:
        print(f"cannot read {CEILINGS_PATH}: {error}", file=sys.stderr)
        return 1
    config, config_errors = parse_config(text)
    if config is None:
        print("\n".join(config_errors), file=sys.stderr)
        return 1

    scan_root = root / SCAN_ROOT
    sources = read_sources(scan_root)
    if not sources:
        print(f"source root not found or empty: {scan_root}", file=sys.stderr)
        return 1
    kit_sources = read_sources(root / KIT_ROOT)
    if not kit_sources:
        print(f"kit source root not found or empty: {root / KIT_ROOT}", file=sys.stderr)
        return 1
    if args.list_measure is not None:
        measures = KIT_MEASURES if args.kit else config.measures
        listed = kit_sources if args.kit else sources
        prefix = (KIT_ROOT if args.kit else SCAN_ROOT) + "/"
        selected = next((m for m in measures if m.name == args.list_measure), None)
        if selected is None:
            print(f"unknown measure `{args.list_measure}`", file=sys.stderr)
            return 1
        for hit in find_matches(selected, listed):
            print(f"{prefix}{hit.relative_path}:{hit.line}: {hit.source_line}")
        return 0

    counts = {m.name: len(find_matches(m, sources)) for m in config.measures}
    for measure in config.measures:
        state = "enforced" if measure.enforced else "reported"
        print(f"{measure.name}: {counts[measure.name]} (ceiling {measure.ceiling}, {state})")
    errors = list(check_counts(config, counts))
    for measure in KIT_MEASURES:
        count = len(find_matches(measure, kit_sources))
        print(f"kit {measure.name}: {count} (must be 0)")
        if count:
            errors.append(
                f"babylon-interface {measure.name}: count {count} must be 0 ({measure.rule}); "
                f"run `--list {measure.name} --kit` to see each use and remove it"
            )
    base, skipped = load_base_config(root, args.base)
    if base is None:
        print(f"rise check skipped: {skipped}")
    else:
        errors.extend(check_rise(config, base))
    for error in errors:
        print(error, file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
