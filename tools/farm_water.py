"""What the wells under a state's farms hold, how fast they are pumped and refill, and what the harvest owes them.

Only the states whose stock of well water is published have figures (ADR511): the eight over the High Plains aquifer,
and California for its Central Valley. `tools/make_farmland_reference.py` writes them into the game's farmland table.
"""

from __future__ import annotations

import csv
import json
from collections import defaultdict
from dataclasses import dataclass
from decimal import Decimal
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ECONOMY = ROOT / "src/babylon/data/reference/economy"
CROPS = ECONOMY / "watered_crops_reference_2022.csv"
WATER = ECONOMY / "farm_water_reference_2023.csv"
SOURCES = ROOT / "tools/farmland_2022_sources.json"

PERIODS_A_YEAR = 13
ACRE_FEET_PER_KM3 = Decimal("810713.194")
#: A crop with less than this part of its acres dry has no dry harvest to measure, and is taken not to grow dry there.
LEAST_DRY = Decimal("0.1")
ONE = Decimal(1)


class FarmWaterError(ValueError):
    """A source that does not add up."""


@dataclass(frozen=True)
class Wells:
    """One state's wells, against the water that is left in them as the game opens."""

    loss: Decimal
    """The part of the farms' sales that is lost with all of the water."""
    pumped: Decimal
    """What the farms pump in a period."""
    refill: Decimal
    """What comes back in a period."""


def _number(text: str) -> Decimal | None:
    return Decimal(text) if text else None


def dry_part(row: dict[str, str]) -> Decimal | None:
    """What an acre of the crop gives without water against one with it, or None where no source tells the two apart.

    The 2017 census counts each crop's whole harvest and its watered acres, and the 2018 irrigation survey what a
    watered acre gives. What is left of the harvest grew on the dry acres.
    """
    acres, watered = _number(row["acres_2022"]), _number(row["watered_acres_2022"])
    if acres and watered is not None and ONE - watered / acres < LEAST_DRY:
        return Decimal()
    read = ("acres_2017", "quantity_2017", "watered_acres_2017", "watered_yield_2018")
    acres, harvest, watered, rate = (_number(row[field]) for field in read)
    if not acres or harvest is None or watered is None or not rate:
        return None
    dry = acres - watered
    if dry / acres < LEAST_DRY:
        return Decimal()
    return min(ONE, max(Decimal(), (harvest - rate * watered) / dry / rate))


def owed_to_water(rows: list[dict[str, str]], sales: Decimal) -> Decimal:
    """The part of a state's farm sales that is lost where no field is watered."""
    grown = []
    for row in rows:
        sold, acres = _number(row["sales_thousand_dollars"]), _number(row["acres_2022"])
        watered = _number(row["watered_acres_2022"])
        if sold and acres and watered:
            grown.append((sold, watered / acres, dry_part(row)))
    measured = [(sold * part, dry) for sold, part, dry in grown if dry is not None]
    # A crop that no source measures dry gives what the state's measured crops do in the mean, by their sales.
    mean = sum((sold * dry for sold, dry in measured), Decimal()) / sum(
        sold for sold, _ in measured
    )
    lost = Decimal()
    for sold, part, dry in grown:
        dry = mean if dry is None else dry
        lost += sold * part * (ONE - dry) / (part + (ONE - part) * dry)
    return lost / sales


def _stocks() -> dict[str, tuple[Decimal, Decimal]]:
    """Each state's water left and its net loss a year, in acre-feet."""
    sources = json.loads(SOURCES.read_text(encoding="utf-8"))
    plains, valley = sources["high_plains_wells"], sources["central_valley_wells"]
    million = Decimal(1_000_000)
    rows = plains["million_acre_feet"]
    left = {
        place: Decimal(row["left_1980"])
        - (Decimal(row["lost_by_2019"]) - Decimal(row["lost_by_1980"]))
        for place, row in rows.items()
    }
    # The 2019 report gives the whole aquifer's water and no state's, so the states share it by what each has left.
    scale = Decimal(plains["left_2019_million_acre_feet"]) / sum(left.values())
    if abs(scale - ONE) > LEAST_DRY:
        raise FarmWaterError(f"the states' water comes to {ONE / scale} of the aquifer's")
    stocks = {}
    for place, row in rows.items():
        by_2000 = Decimal(row["lost_by_2000_km3"]) * ACRE_FEET_PER_KM3
        lost = (Decimal(row["lost_by_2019"]) * million - by_2000) / 19
        stocks[place] = (left[place] * scale * million, lost)
    since = Decimal(valley["lost_by_2008_km3"]) - Decimal(valley["lost_by_1961_km3"])
    stocks[valley["place"]] = (
        Decimal(valley["left_1961_million_acre_feet"]) * million - since * ACRE_FEET_PER_KM3,
        Decimal(valley["lost_a_year_2001_2008_km3"]) * ACRE_FEET_PER_KM3,
    )
    return stocks


def wells() -> dict[str, Wells]:
    """The wells of every state whose stock is published, by its FIPS code."""
    crops: dict[str, list[dict[str, str]]] = defaultdict(list)
    with CROPS.open(newline="", encoding="utf-8") as stream:
        for row in csv.DictReader(stream):
            crops[row["place"]].append(row)
    with WATER.open(newline="", encoding="utf-8") as stream:
        water = {row["place"]: row for row in csv.DictReader(stream)}
    stocks = _stocks()
    if not set(stocks) == set(crops) == set(water):
        raise FarmWaterError("the sources do not name the same states")
    found = {}
    for place, (left, lost) in sorted(stocks.items()):
        row = water[place]
        pumped = Decimal(row["wells_acre_feet"])
        part = pumped / Decimal(row["water_acre_feet"])
        owed = owed_to_water(crops[place], Decimal(row["farm_sales_thousand_dollars"]))
        found[place] = Wells(
            loss=owed * part,
            pumped=pumped / PERIODS_A_YEAR / left,
            refill=max(Decimal(), pumped - lost) / PERIODS_A_YEAR / left,
        )
    return found
