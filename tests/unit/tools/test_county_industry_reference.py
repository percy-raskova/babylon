"""The industries of each county: whose count is the bureau's own and whose is filled in."""

from __future__ import annotations

import csv
import gzip
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))
import make_county_industry_reference as mk  # type: ignore[import-not-found]  # noqa: E402

INDUSTRIES = {"iron_mines": ("212210",), "car_plants": ("3361",), "steel_mills": ("3311", "33151")}


def test_a_published_whole_wins_over_filled_in_parts() -> None:
    cells = [
        mk.Cell("26163", "336110", 24, 22_000, True),
        mk.Cell("26163", "336120", 4, 3_000, True),
        mk.Cell("26163", "331110", 6, 1_089, True),
        mk.Cell("26163", "331511", 2, 100, False),
        mk.Cell("26163", "722511", 9, 90, False),
        mk.Cell("26103", "212210", 2, 593, False),
    ]
    published = {("26163", "3361"): (28, 25_938), ("26163", "331"): (35, 2_101)}
    rows = mk.fold(cells, INDUSTRIES, published)
    assert rows == [
        mk.Row("26103", "iron_mines", 2, 593, "published"),
        mk.Row("26163", "car_plants", 28, 25_938, "published"),
        mk.Row("26163", "steel_mills", 8, 1_189, "placed"),
    ]


def test_a_fill_with_no_published_total_around_it_gives_no_jobs() -> None:
    cells = [mk.Cell("26163", "212210", 1, 65, True), mk.Cell("26163", "336110", 0, 0, False)]
    assert mk.fold(cells, INDUSTRIES, {}) == [mk.Row("26163", "iron_mines", 1, None, "withheld")]


def test_a_code_under_two_industries_is_refused() -> None:
    document = {
        "industries": [{"key": "a", "naics": ["331"]}, {"key": "b", "naics": ["3311"]}],
    }
    with pytest.raises(mk.ReferenceBuildError, match="county_industries_overlap"):
        mk.industry_of(document)


def test_the_committed_table_is_the_one_the_metadata_names() -> None:
    metadata = json.loads(mk.METADATA_OUT.read_text(encoding="utf-8"))
    assert metadata["artifact"]["sha256"] == mk.sha256(mk.ARTIFACT_OUT)
    assert metadata["inputs"]["industries_sha256"] == mk.sha256(mk.INDUSTRIES)
    with gzip.open(mk.ARTIFACT_OUT, "rt", encoding="ascii", newline="") as handle:
        rows = list(csv.DictReader(handle))
    assert len(rows) == metadata["artifact"]["rows"]
    wayne = {r["industry"]: r for r in rows if r["county_geoid"] == "26163"}
    # The bureau publishes Wayne's car plants whole; its chip plants it does not.
    assert (wayne["car_plants"]["jobs"], wayne["car_plants"]["jobs_rule"]) == ("25938", "published")
    assert wayne["chips"]["jobs_rule"] == "placed"
    # Its power stations sit in a sector the bureau withholds, so no number is made up for them.
    assert (wayne["power_stations"]["jobs"], wayne["power_stations"]["jobs_rule"]) == (
        "",
        "withheld",
    )
    iron = {r["county_geoid"]: int(r["workplaces"]) for r in rows if r["industry"] == "iron_mines"}
    assert {"27137", "26103"} <= set(iron)
