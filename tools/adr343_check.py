#!/usr/bin/env python3
"""Check ADR343's six economy criteria against recorded play-throughs.

ADR343 holds the economy good enough for a game when six criteria pass over 52
periods on the real tick under three session names. This checker reads:

- one JSON-lines record per session name from the Wayne play driver
  (``material_runtime::wayne_playthrough_tests::wayne_playthrough``), played with
  ``BABYLON_PLAYTHROUGH_POLICY=hold`` (nobody acts) and
  ``BABYLON_PLAYTHROUGH_WORLD=on`` (each close's receipts economy by economy);
- optionally, the printed output of the paired stoppage runs of
  ``a_strike_moves_its_suppliers_and_buyers_on_the_tick`` (``STRIKE-READ`` lines),
  one with the stoppage and one without, for criterion 4.

It prints a Markdown table (criterion, measured value, threshold, result) and
writes the same result as JSON. A result is PASS, FAIL, ERROR (the input cannot
answer: a run is short, refused, or of the wrong kind) or NOT MEASURED (nothing
recorded can answer it yet). The exit status is 1 when any criterion is FAIL or
ERROR.

Criterion 2 judges the closes before the first region abroad breaks away, and
reports the ones from then on without failing them (ADR392 B11, the Director's
ruling of 2026-12-23): what a break does to jobs at home is the game's subject.

Thresholds: criterion 2's limits are the Director's (ADR343 G6). Every other
number below is Designed by this checker, because ADR343 gives the criterion in
words only; each is named in its row and in ``THRESHOLDS``.

usage: python3 -I tools/adr343_check.py --run A.jsonl --run B.jsonl --run C.jsonl \\
    [--strike-on ON.log --strike-off OFF.log] [--defines content/.../defines.toml] \\
    [--periods 52] [--min-sessions 3] [--json-out report.json] [--markdown-out report.md]
"""

from __future__ import annotations

import argparse
import json
import math
import re
import sys
import tomllib
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

PASS = "PASS"  # noqa: S105 - a verdict, not a secret
FAIL = "FAIL"
ERROR = "ERROR"
NOT_MEASURED = "NOT MEASURED"

DEFAULT_DEFINES = Path("content/scenarios/national-rebuilt/defines.toml")

# Criterion 2 (ADR343 G6, the Director's amended limits).
WORST_TURN = -0.06
WORST_YEAR = -0.15
FIRST_TWO_YEARS = -0.15
YEAR = 13
TWO_YEARS = 26
# Criterion 3 (Designed): a fall is a run of closes down by at least FALL_MIN
# from a peak; it recovers when the closes after its trough regain at least
# RECOVERY_SHARE of it.
FALL_MIN = 0.01
RECOVERY_SHARE = 0.25
# Criterion 4 (Designed, ADR343 G9): both lines come from the run without a
# stoppage. A figure's normal swing is the change from one close to the next that
# NORMAL_SHARE of that run's changes stay within. The stoppage moves the buyers
# when the goods they get of the kind it stops fall short of the run without it by
# at least WELL_PAST normal swings, and the suppliers when their output falls short
# by more than one, within the stoppage and the MOVE_AFTER closes after it. The
# effect fades when, over the last FADE_WINDOW closes, the buyers' goods are back
# inside their normal swing at every close and the suppliers' output is inside its
# own in all. The buyers' output is reported and judges nothing: other makers fill
# most of the gap, so it moves little.
NORMAL_SHARE = 0.9
WELL_PAST = 2.0
MOVE_AFTER = 2
FADE_WINDOW = 4
READ_FOR = {"suppliers": "made", "buyers": "bought_its_goods"}
# Criterion 6 (Designed): the periphery survives when its members at work never
# fall below SURVIVE of the opening. A region is periphery when its hour is paid
# below PERIPHERY_WAGE_BPS of the country's: the gap in pay is what sets the two
# apart (ADR334 V4), and no region stands near the line (Russia 4,583, remaining
# Europe 5,833).
SURVIVE = 0.5
PERIPHERY_WAGE_BPS = 5_000

THRESHOLDS: dict[str, float | int] = {
    "worst_turn": WORST_TURN,
    "worst_year": WORST_YEAR,
    "first_two_years": FIRST_TWO_YEARS,
    "fall_min": FALL_MIN,
    "recovery_share": RECOVERY_SHARE,
    "normal_share": NORMAL_SHARE,
    "well_past": WELL_PAST,
    "move_after": MOVE_AFTER,
    "fade_window": FADE_WINDOW,
    "survive": SURVIVE,
}


@dataclass(frozen=True)
class Result:
    """One criterion's answer for one run or for every run together."""

    status: str
    measured: str
    detail: dict[str, Any] = field(default_factory=dict)


@dataclass(frozen=True)
class Record:
    """One play-through record: its opening and its periods in order."""

    path: str
    opening: dict[str, Any]
    periods: list[dict[str, Any]]
    final: dict[str, Any] = field(default_factory=dict)

    @property
    def first_break(self) -> int | None:
        """The first close in which a region abroad had broken away (ADR392), or None."""
        pages = [row.get("abroad") or {} for row in [*self.periods, self.final]]
        since = [
            int(region["loss"]["since"])
            for page in pages
            for region in page.get("regions", [])
            if region.get("loss")
        ]
        return min(since, default=None)

    @property
    def session(self) -> str:
        return str(self.opening.get("session", "?"))

    @property
    def policy(self) -> str:
        return str(self.opening.get("policy", "?"))


def load_record(path: Path) -> Record:
    """Read a record; a resumed period replaces the cut one, a line cut by a kill is skipped."""
    rows: list[dict[str, Any]] = []
    for line in path.read_text().splitlines():
        if not line.strip():
            continue
        try:
            rows.append(json.loads(line))
        except json.JSONDecodeError:
            continue
    opening = next((r for r in rows if r.get("kind") == "opening"), None)
    if opening is None:
        raise ValueError(f"{path}: no opening line")
    by_period: dict[int, dict[str, Any]] = {}
    for row in rows:
        if row.get("kind") == "period":
            by_period[int(row["period"])] = row
    final = next((r for r in reversed(rows) if r.get("kind") == "final"), {})
    return Record(str(path), opening, [by_period[p] for p in sorted(by_period)], final)


def _pct(value: float) -> str:
    return f"{value * 100:+.2f}%"


def _committed(record: Record) -> list[int]:
    return [p["period"] for p in record.periods if "tick" in (p.get("committed") or {})]


def complete(record: Record, periods: int) -> str | None:
    """Why the record cannot answer for ``periods`` closes, or None when it can."""
    numbers = [p["period"] for p in record.periods]
    if numbers != list(range(len(numbers))):
        return f"periods recorded out of order or with gaps: {numbers[:5]}..."
    if len(numbers) < periods:
        return f"{len(numbers)} of {periods} periods recorded"
    refused = [p["period"] for p in record.periods if "tick" not in (p.get("committed") or {})]
    if refused:
        return f"periods refused at commit: {refused}"
    return None


def criterion_1(record: Record, periods: int) -> Result:
    """It plays: the game opens, every turn commits, and money is the opening's at every close."""
    money = record.opening.get("money")
    if money is None:
        return Result(ERROR, "the opening records no money total")
    committed = _committed(record)
    changed = [p["period"] + 1 for p in record.periods if p.get("money_close") != money]
    detail = {"committed": len(committed), "money_changed_at": changed}
    measured = (
        f"{len(committed)}/{periods} turns committed; money exact at "
        f"{len(record.periods) - len(changed)}/{len(record.periods)} closes"
    )
    if len(committed) < periods or len(record.periods) < periods:
        return Result(FAIL, measured, detail)
    if changed:
        return Result(FAIL, f"{measured} (first change at close {changed[0]})", detail)
    return Result(PASS, measured, detail)


def counties_series(record: Record) -> list[float]:
    """Counties' members at work: the opening, then each close."""
    series = [float(record.opening["people"]["counties"])]
    series += [float(p["people_close"]["counties"]) for p in record.periods]
    return series


def pacing(series: list[float], start: int = 1) -> dict[str, Any]:
    """Criterion 2's three readings, as ADR343 G6 measured them, for the falls that end at ``start`` or later."""
    turns = [(series[i] / series[i - 1] - 1, i) for i in range(start, len(series))]
    worst_turn = min(turns, default=(0.0, 0))
    years = [
        (series[i] / series[i - YEAR] - 1, i - YEAR, i)
        for i in range(max(start, YEAR), len(series))
    ]
    worst_year = min(years) if years else None
    first = series[: TWO_YEARS + 1]
    return {
        "worst_turn": worst_turn[0],
        "worst_turn_close": worst_turn[1],
        "worst_year": None if worst_year is None else worst_year[0],
        "worst_year_closes": None if worst_year is None else [worst_year[1], worst_year[2]],
        "first_two_years_low": min(first) / series[0] - 1,
        "end": series[-1] / series[0] - 1,
    }


def criterion_2(record: Record, periods: int) -> Result:
    """It's paced: no turn loses more than 6% of jobs, no year 15%, the first two years within 15%.

    The limits hold until a region abroad breaks away. The closes from then on are measured and reported.
    """
    if record.policy != "hold":
        return Result(ERROR, f"policy {record.policy!r}: criterion 2 reads a run where nobody acts")
    why = complete(record, max(periods, TWO_YEARS))
    if why:
        return Result(ERROR, why)
    series = counties_series(record)
    first_break = record.first_break
    reading = pacing(series[:first_break])
    year = reading["worst_year"]
    measured = (
        f"worst turn {_pct(reading['worst_turn'])} (close {reading['worst_turn_close']}); "
        f"worst 13 {'none yet' if year is None else _pct(year)}; "
        f"first 26 low {_pct(reading['first_two_years_low'])}"
    )
    if first_break is not None:
        after = pacing(series, first_break)
        reading |= {"first_break": first_break, "after_break": after}
        after_year = after["worst_year"]
        measured += (
            f"; a region abroad broke away in close {first_break}, and from then on, not judged: "
            f"worst turn {_pct(after['worst_turn'])} (close {after['worst_turn_close']}), "
            f"worst 13 {'none yet' if after_year is None else _pct(after_year)}"
        )
    ok = (
        reading["worst_turn"] >= WORST_TURN
        and (year is None or year >= WORST_YEAR)
        and reading["first_two_years_low"] >= FIRST_TWO_YEARS
    )
    return Result(PASS if ok else FAIL, measured, reading)


def falls(series: list[float]) -> list[dict[str, Any]]:
    """Each fall of at least FALL_MIN: its peak, trough, the next high after it, and the share regained."""
    found: list[dict[str, Any]] = []
    i = 0
    last = len(series) - 1
    while i < last:
        while i < last and series[i + 1] >= series[i]:
            i += 1
        peak = i
        while i < last and series[i + 1] <= series[i]:
            i += 1
        trough = i
        if series[peak] <= 0 or trough == peak:
            continue
        drop = series[trough] / series[peak] - 1
        if drop > -FALL_MIN:
            continue
        j = trough
        while j < last and series[j + 1] >= series[j]:
            j += 1
        regained = (series[j] - series[trough]) / (series[peak] - series[trough])
        found.append(
            {"peak": peak, "trough": trough, "high": j, "drop": drop, "regained": regained}
        )
    return found


def criterion_3(record: Record, periods: int) -> Result:
    """It can turn: at least one fall recovers by itself."""
    if record.policy != "hold":
        return Result(ERROR, f"policy {record.policy!r}: criterion 3 reads a run where nobody acts")
    why = complete(record, periods)
    if why:
        return Result(ERROR, why)
    found = falls(counties_series(record))
    if not found:
        return Result(FAIL, "no fall of 1% or more to recover from", {"falls": []})
    best = max(found, key=lambda f: f["regained"])
    measured = (
        f"{len(found)} falls; best: close {best['peak']}->{best['trough']} "
        f"{_pct(best['drop'])}, {best['regained'] * 100:.0f}% regained by close {best['high']}"
    )
    status = PASS if best["regained"] >= RECOVERY_SHARE else FAIL
    return Result(status, measured, {"falls": found})


STRIKE_LINE = re.compile(r"^STRIKE-READ p(\d+) (\S+) struck=(true|false) .*$")
STRIKE_CHOSEN = re.compile(r"^STRIKE-READ chosen (\S+):")
FIELD = re.compile(r"(\w+)=(-?\d+)")


@dataclass(frozen=True)
class StrikeRun:
    """The ``STRIKE-READ`` lines of one stoppage run, by period."""

    chosen: str | None
    periods: dict[int, dict[str, Any]]


def load_strike(path: Path) -> StrikeRun:
    """Read the workplace chosen and each period's line: struck, and each group's figures."""
    chosen: str | None = None
    periods: dict[int, dict[str, Any]] = {}
    for line in path.read_text().splitlines():
        line = line.strip()
        pick = STRIKE_CHOSEN.match(line)
        if pick:
            chosen = pick.group(1)
            continue
        match = STRIKE_LINE.match(line)
        if not match:
            continue
        groups: dict[str, dict[str, int]] = {}
        for part in line.split("|")[1:]:
            name, _, rest = part.strip().partition(":")
            groups[name.strip()] = {k: int(v) for k, v in FIELD.findall(rest)}
        periods[int(match.group(1))] = {
            "site": match.group(2),
            "struck": match.group(3) == "true",
            "groups": groups,
        }
    return StrikeRun(chosen, periods)


def _deviation(on: int, off: int) -> float:
    if off == 0:
        return 0.0 if on == 0 else 1.0
    return on / off - 1


def _normal_swing(run: StrikeRun, group: str) -> float:
    """The change between closes that NORMAL_SHARE of a run's changes stay within, for a group's figure."""
    figure = READ_FOR[group]
    closes = [run.periods[p]["groups"][group][figure] for p in sorted(run.periods)]
    changes = sorted(
        abs(_deviation(after, before)) for before, after in zip(closes, closes[1:], strict=False)
    )
    return changes[math.ceil(NORMAL_SHARE * len(changes)) - 1] if changes else 0.0


def criterion_4(on: StrikeRun | None, off: StrikeRun | None) -> Result:
    """It answers: a stoppage moves the workplace's suppliers and buyers, and the effect fades."""
    if on is None or off is None:
        return Result(NOT_MEASURED, "no paired stoppage run given (--strike-on, --strike-off)")
    if not on.periods or not off.periods:
        return Result(ERROR, "a stoppage run printed no STRIKE-READ lines")
    if on.chosen is None or on.chosen != off.chosen:
        return Result(
            ERROR, f"the two runs chose different workplaces: {on.chosen} and {off.chosen}"
        )
    struck = sorted(p for p, row in on.periods.items() if row["struck"])
    if not struck:
        return Result(ERROR, "the stoppage run withheld no period")
    shared = sorted(set(on.periods) & set(off.periods))
    window = [p for p in shared if struck[0] <= p <= struck[-1] + MOVE_AFTER]
    tail = [p for p in shared if p > struck[-1] + MOVE_AFTER][-FADE_WINDOW:]
    if len(tail) < FADE_WINDOW:
        return Result(ERROR, f"{len(tail)} closes after the stoppage; the fade reads {FADE_WINDOW}")
    detail: dict[str, Any] = {"struck": struck, "window": window, "tail": tail}
    pairs = {
        (group, figure): {
            p: (
                on.periods[p]["groups"][group][figure],
                off.periods[p]["groups"][group][figure],
            )
            for p in shared
        }
        for group, figure in (*READ_FOR.items(), ("buyers", "made"))
    }
    fell = {key: max(0.0, *(-_deviation(*rows[p]) for p in window)) for key, rows in pairs.items()}
    suppliers, buyers = (pairs[item] for item in READ_FOR.items())
    swing = {group: _normal_swing(off, group) for group in READ_FOR}
    moved = {group: fell[group, figure] for group, figure in READ_FOR.items()}
    faded = {
        "suppliers": abs(
            _deviation(sum(suppliers[p][0] for p in tail), sum(suppliers[p][1] for p in tail))
        ),
        "buyers": max(abs(_deviation(*buyers[p])) for p in tail),
    }
    output = fell["buyers", "made"]
    detail.update({"swing": swing, "moved": moved, "faded": faded, "buyers_output": output})
    measured = (
        f"p{struck[0]}-p{struck[-1]} struck; the goods its buyers get fall {moved['buyers']:.1%} (normal swing {swing['buyers']:.1%}), "
        f"its suppliers' output {moved['suppliers']:.1%} (normal swing {swing['suppliers']:.1%}); over the "
        f"last {FADE_WINDOW} closes buyers within {faded['buyers']:.1%}, suppliers {faded['suppliers']:.1%} "
        f"in all; its buyers' output falls {output:.1%}"
    )
    ok = (
        moved["buyers"] > 0
        and moved["buyers"] >= WELL_PAST * swing["buyers"]
        and moved["suppliers"] > swing["suppliers"]
        and all(faded[group] <= swing[group] for group in READ_FOR)
    )
    return Result(PASS if ok else FAIL, measured, detail)


def criterion_5() -> Result:
    """It explains itself: judged by reading god mode's work-change pages, not by a number."""
    return Result(
        NOT_MEASURED,
        "a reading of god mode's work-change lines, not recorded by the driver",
    )


def periphery_regions(defines: Path) -> set[str]:
    """The regions abroad whose hour is paid below the periphery line of the country's."""
    regions = tomllib.loads(defines.read_text())["counterpart"]
    return {
        region
        for region, table in regions.items()
        if int(table["wage_fraction_bps"]) < PERIPHERY_WAGE_BPS
    }


def criterion_6(record: Record, periods: int, periphery: set[str]) -> Result:
    """Imperialism shows: the periphery survives, works more hours a dollar, and its owners' profit flows back."""
    if record.policy != "hold":
        return Result(ERROR, f"policy {record.policy!r}: criterion 6 reads a run where nobody acts")
    why = complete(record, periods)
    if why:
        return Result(ERROR, why)
    opening = record.opening.get("people_by_economy")
    if opening is None:
        return Result(NOT_MEASURED, "the record holds no members at work by economy")

    def at_work(by: dict[str, Any]) -> float:
        return sum(float(v) for k, v in by.items() if k in periphery)

    base = at_work(opening)
    lows = [at_work(p["people_by_economy_close"]) for p in record.periods]
    low = min(lows) / base if base else 0.0
    survives = base > 0 and low >= SURVIVE
    read = [p.get("world_close") for p in record.periods]
    worlds: list[dict[str, Any]] = [w for w in read if w is not None]
    if len(worlds) < len(read):
        return Result(
            NOT_MEASURED,
            f"periphery at work low {low * 100:.0f}% of the opening; "
            "no receipts read (BABYLON_PLAYTHROUGH_WORLD=on)",
        )
    mismatched = [
        p["period"]
        for p, w in zip(record.periods, worlds, strict=True)
        if not w.get("receipts_match")
    ]
    if mismatched:
        return Result(
            ERROR, f"receipts read differ from the committed ones at periods {mismatched}"
        )
    hours = {"core": 0, "periphery": 0}
    wages = {"core": 0, "periphery": 0}
    back = 0
    out = 0
    for w in worlds:
        for economy, value in w["hours"].items():
            if economy == "counties":
                hours["core"] += int(value)
            elif economy in periphery:
                hours["periphery"] += int(value)
        for economy, value in w["wages_micros"].items():
            if economy == "counties":
                wages["core"] += int(value)
            elif economy in periphery:
                wages["periphery"] += int(value)
        for source, target, paid in w["owner_payouts_across"]:
            if source in periphery and target == "counties":
                back += int(paid)
            elif source == "counties" and target in periphery:
                out += int(paid)
    if min(wages.values()) <= 0 or min(hours.values()) <= 0:
        return Result(ERROR, f"no hours or wages recorded: hours {hours}, wages {wages}")
    ratio = (hours["periphery"] / wages["periphery"]) / (hours["core"] / wages["core"])
    flows_back = back > 0 and back > out
    detail = {
        "periphery": sorted(periphery),
        "periphery_low_share": low,
        "hours": hours,
        "wages_micros": wages,
        "hours_a_dollar_ratio": ratio,
        "payouts_periphery_to_counties_micros": back,
        "payouts_counties_to_periphery_micros": out,
    }
    measured = (
        f"periphery at work low {low * 100:.0f}% of opening; hours a dollar periphery/core "
        f"{ratio:.2f}; owners' payouts periphery->counties ${back / 1e12:.2f}M vs "
        f"counties->periphery ${out / 1e12:.2f}M"
    )
    ok = survives and ratio > 1 and flows_back
    return Result(PASS if ok else FAIL, measured, detail)


CRITERIA: list[tuple[int, str, str]] = [
    (1, "It plays", "every turn commits; money equal to the opening at every close"),
    (
        2,
        "It's paced",
        "until a region abroad breaks away: worst turn >= -6%; worst 13 closes >= -15%; "
        "first 26 closes >= -15% (G6, ADR392 B11)",
    ),
    (3, "It can turn", f"a fall >= {FALL_MIN:.0%} regains >= {RECOVERY_SHARE:.0%} (Designed)"),
    (
        4,
        "It answers",
        f"the goods its buyers get fall >= {WELL_PAST:.0f} normal swings and its suppliers' output > 1; "
        f"over the last {FADE_WINDOW} closes both are back inside theirs (Designed, G9)",
    ),
    (5, "It explains itself", "god mode shows why a fall happens"),
    (
        6,
        "Imperialism shows",
        f"periphery at work >= {SURVIVE:.0%} of opening; hours a dollar periphery/core > 1; "
        "payouts periphery->counties > counties->periphery (Designed)",
    ),
]


def combine(results: dict[str, Result], sessions_needed: int) -> Result:
    """Every run must pass, under at least ``sessions_needed`` session names."""
    statuses = [r.status for r in results.values()]
    measured = "; ".join(f"{name}: {r.measured}" for name, r in results.items())
    detail = {name: {"status": r.status, **r.detail} for name, r in results.items()}
    if ERROR in statuses:
        return Result(ERROR, measured, detail)
    if FAIL in statuses:
        return Result(FAIL, measured, detail)
    if statuses and all(s == NOT_MEASURED for s in statuses):
        return Result(NOT_MEASURED, measured, detail)
    if len(results) < sessions_needed:
        return Result(
            ERROR, f"{len(results)} of {sessions_needed} session names; {measured}", detail
        )
    return Result(PASS, measured, detail)


def evaluate(
    records: list[Record],
    *,
    periods: int,
    sessions_needed: int,
    periphery: set[str],
    strike_on: StrikeRun | None = None,
    strike_off: StrikeRun | None = None,
) -> dict[str, Any]:
    """Every criterion's result, and the overall verdict."""
    by_session: dict[str, Record] = {}
    for record in records:
        if record.session in by_session:
            raise ValueError(f"two records under one session name: {record.session}")
        by_session[record.session] = record
    per_run = {
        1: lambda r: criterion_1(r, periods),
        2: lambda r: criterion_2(r, periods),
        3: lambda r: criterion_3(r, periods),
        6: lambda r: criterion_6(r, periods, periphery),
    }
    rows: list[dict[str, Any]] = []
    for number, name, threshold in CRITERIA:
        if number in per_run:
            result = combine(
                {s: per_run[number](r) for s, r in by_session.items()}, sessions_needed
            )
        elif number == 4:
            result = criterion_4(strike_on, strike_off)
        else:
            result = criterion_5()
        rows.append(
            {
                "criterion": number,
                "name": name,
                "threshold": threshold,
                "status": result.status,
                "measured": result.measured,
                "detail": result.detail,
            }
        )
    statuses = {row["status"] for row in rows}
    overall = ERROR if ERROR in statuses else FAIL if FAIL in statuses else PASS
    return {
        "overall": overall,
        "periods": periods,
        "sessions": sorted(by_session),
        "thresholds": THRESHOLDS,
        "criteria": rows,
    }


def markdown(report: dict[str, Any]) -> str:
    """The table for a job summary or an issue."""
    lines = [
        f"### ADR343 economy criteria: {report['overall']}",
        "",
        f"{report['periods']} periods; sessions: {', '.join(report['sessions']) or 'none'}",
        "",
        "| # | Criterion | Measured | Threshold | Result |",
        "|---|---|---|---|---|",
    ]
    for row in report["criteria"]:
        measured = str(row["measured"]).replace("|", "/")
        lines.append(
            f"| {row['criterion']} | {row['name']} | {measured} | {row['threshold']} | "
            f"**{row['status']}** |"
        )
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--run", action="append", default=[], type=Path, help="a hold record")
    parser.add_argument("--strike-on", type=Path, help="output of the run with the stoppage")
    parser.add_argument("--strike-off", type=Path, help="output of the run without it")
    parser.add_argument("--defines", type=Path, default=DEFAULT_DEFINES)
    parser.add_argument("--periods", type=int, default=52)
    parser.add_argument("--min-sessions", type=int, default=3)
    parser.add_argument("--json-out", type=Path)
    parser.add_argument("--markdown-out", type=Path)
    args = parser.parse_args(argv)
    if (args.strike_on is None) != (args.strike_off is None):
        parser.error("--strike-on and --strike-off go together")
    report = evaluate(
        [load_record(path) for path in args.run],
        periods=args.periods,
        sessions_needed=args.min_sessions,
        periphery=periphery_regions(args.defines),
        strike_on=load_strike(args.strike_on) if args.strike_on else None,
        strike_off=load_strike(args.strike_off) if args.strike_off else None,
    )
    text = markdown(report)
    print(text)
    if args.json_out:
        args.json_out.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n")
    if args.markdown_out:
        args.markdown_out.write_text(text)
    return 0 if report["overall"] == PASS else 1


if __name__ == "__main__":
    sys.exit(main())
