"""Where the people of each county work: people from the survey, pay bands from the payroll record."""

from __future__ import annotations

import csv
import gzip
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
import make_county_commuting_reference as mk  # type: ignore[import-not-found]  # noqa: E402


def row(home: str, work: str, workers: int, margin: int) -> tuple[object, ...]:
    """A line of the survey's table; it writes a workplace's state with three digits."""
    return (home[:2], home[2:], "", "", f"0{work[:2]}", work[2:], "", "", workers, margin)


def test_a_workplace_abroad_and_an_empty_pair_are_left_out() -> None:
    abroad = ("26", "163", "", "", "301", None, "Canada", None, 2_000, 300)
    table = [
        ("Table 1", *[None] * 9),
        mk.HEADER,
        row("26163", "26125", 175_108, 3_500),
        row("26163", "26001", 0, 30),
        abroad,
        ("Source: the bureau", *[None] * 9),
    ]
    assert mk.survey_pairs(table) == {("26163", "26125"): (175_108, 3_500)}


def test_a_table_without_its_header_or_with_a_pair_twice_is_refused() -> None:
    with pytest.raises(mk.ReferenceBuildError, match="county_commuting_header"):
        mk.survey_pairs([row("26163", "26125", 1, 1)])
    twice = [mk.HEADER, row("26163", "26125", 1, 1), row("26163", "26125", 2, 1)]
    with pytest.raises(mk.ReferenceBuildError, match="county_commuting_row"):
        mk.survey_pairs(twice)


def test_the_payroll_record_gives_a_share_and_never_a_count() -> None:
    survey = {
        ("26163", "26125"): (100, 9),
        ("26163", "26163"): (300, 9),
        ("26163", "72001"): (5, 9),
    }
    payroll = {("26163", "26125"): (1_000, 505), ("26125", "26163"): (10, 1)}
    known = {"26163", "26125"}
    assert mk.join(survey, payroll, known) == [
        mk.Pair("26163", "26125", 100, 9, 51),
        mk.Pair("26163", "26163", 300, 9, None),
    ]
    with pytest.raises(mk.ReferenceBuildError, match="county_commuting_band"):
        mk.join(survey, {("26163", "26125"): (1, 2)}, known)


def test_the_committed_table_is_the_one_the_metadata_names() -> None:
    metadata = json.loads(mk.METADATA_OUT.read_text(encoding="utf-8"))
    assert metadata["artifact"]["sha256"] == mk.sha256(mk.ARTIFACT_OUT)
    with gzip.open(mk.ARTIFACT_OUT, "rt", encoding="ascii", newline="") as handle:
        rows = list(csv.DictReader(handle))
    assert len(rows) == metadata["artifact"]["rows"]
    workers = sum(int(r["workers"]) for r in rows)
    assert workers == metadata["coverage"]["workers"]
    assert {r["home_geoid"] for r in rows} == mk.national_counties()
