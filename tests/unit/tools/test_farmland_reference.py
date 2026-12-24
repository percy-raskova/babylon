"""The game's farmland table is what its sources come to (ADR440)."""

from __future__ import annotations

import csv
import tomllib
from decimal import Decimal
from pathlib import Path

import pytest
from tools import make_farmland_reference as farmland

pytestmark = pytest.mark.unit


def test_the_committed_table_is_the_one_the_sources_give() -> None:
    assert farmland.TABLE_OUT.read_text(encoding="utf-8") == farmland.table()


def test_every_state_with_cropland_the_caribbean_and_every_region_has_a_row() -> None:
    land = tomllib.loads(farmland.table())["land"]
    places = [row["place"] for row in land["place"]]
    assert len(places) == len(set(places)) == 62
    assert "caribbean" in places
    assert set(farmland.CONTINENT) < set(places)
    assert not {"02", "11"} & set(places), "the survey has no row for Alaska or the District"


def test_a_state_opens_at_its_erosion_over_the_soil_that_forms() -> None:
    land = tomllib.loads(farmland.table())["land"]
    rows = {row["place"]: row for row in land["place"]}
    # 423 pounds of soil form on an acre in a year. Texas loses 9.35 tons, Michigan 2.73.
    assert rows["48"]["open_wear_ppm"] == 44_199_528
    assert rows["26"]["open_wear_ppm"] == 12_905_317


def test_a_survey_that_does_not_add_up_is_refused(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    with farmland.EROSION.open(newline="", encoding="utf-8") as stream:
        rows = list(csv.DictReader(stream))
    rows[0]["cropland_thousand_acres"] = str(Decimal(rows[0]["cropland_thousand_acres"]) + 1)
    changed = tmp_path / "survey.csv"
    with changed.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.DictWriter(stream, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)
    monkeypatch.setattr(farmland, "EROSION", changed)
    with pytest.raises(farmland.FarmlandError, match="acres"):
        farmland.erosion_rows()
