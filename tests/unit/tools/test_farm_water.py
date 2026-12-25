"""What the wells' figures come to from their sources (ADR511)."""

from __future__ import annotations

import tomllib
from decimal import Decimal

import pytest
from tools import farm_water, make_farmland_reference

pytestmark = pytest.mark.unit


def crop(**cells: str) -> dict[str, str]:
    row = dict.fromkeys(
        (
            "acres_2017",
            "quantity_2017",
            "watered_acres_2017",
            "watered_yield_2018",
            "sales_thousand_dollars",
        ),
        "",
    )
    return row | {"acres_2022": "100", "watered_acres_2022": "50"} | cells


def test_a_dry_acre_gives_what_the_watered_ones_leave_of_the_harvest() -> None:
    # 50 acres at 200 are 10,000 of the 15,000, so the other 50 gave 100 each.
    row = crop(
        acres_2017="100", quantity_2017="15000", watered_acres_2017="50", watered_yield_2018="200"
    )
    assert farm_water.dry_part(row) == Decimal("0.5")


def test_a_crop_that_is_nearly_all_watered_gives_nothing_dry() -> None:
    assert farm_water.dry_part(crop(watered_acres_2022="91")) == 0


def test_a_crop_that_no_source_measures_dry_has_no_figure() -> None:
    assert farm_water.dry_part(crop()) is None


def test_the_part_owed_to_water_is_what_the_dry_land_would_not_have_grown() -> None:
    row = crop(
        sales_thousand_dollars="300",
        acres_2017="100",
        quantity_2017="15000",
        watered_acres_2017="50",
        watered_yield_2018="200",
    )
    # Two thirds of the crop grew on the watered half, and half of that grows without water: 100 of the 300, and of
    # farm sales of 1,000.
    owed = farm_water.owed_to_water([row], Decimal(1000))
    assert round(owed, 9) == Decimal("0.1")


def test_only_the_states_with_a_published_stock_have_wells() -> None:
    wells = farm_water.wells()
    assert set(wells) == {"06", "08", "20", "31", "35", "40", "46", "48", "56"}
    land = tomllib.loads(make_farmland_reference.table())["land"]
    assert {row["place"] for row in land["place"] if "wells_loss_bps" in row} == set(wells)


def test_the_wells_fall_as_fast_as_the_survey_measured() -> None:
    # Texas lost 39.6 million acre-feet from 2000 to 2019 of the 311 million it then had left.
    texas = farm_water.wells()["48"]
    assert round((texas.pumped - texas.refill) * 13, 4) == Decimal("0.0067")
    # South Dakota's rose.
    dakota = farm_water.wells()["46"]
    assert dakota.refill > dakota.pumped
