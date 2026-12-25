#!/usr/bin/env python3
"""Write the game's farmland table (ADR440) from the soil survey and the arable land of each country.

Each place with farmland opens with its acres, how fast its use wears the soil against how fast soil comes back
(the erosion measured on its cropland over the soil that forms there), and the soil that forms. The numbers
that every place shares, the pace, the yield that soil carries and the farm share, are written here with their reasons.
Where a state's well water is published, `tools/farm_water.py` adds its wells (ADR511).
"""

from __future__ import annotations

import argparse
import csv
import gzip
import json
from collections import defaultdict
from decimal import ROUND_HALF_EVEN, Decimal
from pathlib import Path

from tools import farm_water

ROOT = Path(__file__).resolve().parents[1]
ECONOMY = ROOT / "src/babylon/data/reference/economy"
EROSION = ECONOMY / "cropland_erosion_reference_2022.csv"
ARABLE = ECONOMY / "arable_land_reference_2021.csv"
COUNTERPARTS = ECONOMY / "international_counterpart_reference_2024.csv.gz"
SOURCES = ROOT / "tools/farmland_2022_sources.json"
TABLE_OUT = ROOT / "content/scenarios/national-rebuilt/land.toml"

ACRES_PER_HECTARE = Decimal("2.47105381")
POUNDS_PER_TON = 2000
MM_PER_INCH = Decimal("25.4")
PERIODS_A_YEAR = 13
POUNDS_PER_MG = Decimal("2204.62262")
#: The published totals that the transcribed survey has to add up to.
TOTAL_THOUSAND_ACRES = Decimal("364294.8")
NATIONAL_RATES = {
    "sheet_rill_tons_per_acre": Decimal("2.67"),
    "wind_tons_per_acre": Decimal("2.08"),
}
#: The continent whose erosion each region abroad takes, in the game's order of regions.
CONTINENT = {
    "canada": "north_america",
    "mexico": "north_america",
    "china": "asia",
    "russia": "europe",
    "india": "asia",
    "japan": "asia",
    "european_union": "europe",
    "remaining_europe": "europe",
    "latin_america_caribbean": "south_america",
    "west_asia_north_africa": "asia",
    "sub_saharan_africa": "africa",
    "remaining_asia_pacific": "asia",
}

HEADER = """\
# The farmland of the country and of the regions abroad (ADR440). Written by tools/make_farmland_reference.py from
# the 2022 National Resources Inventory (USDA NRCS, public domain), the arable land of each country in 2021 (FAO by
# the World Bank, CC BY 4.0) and the erosion of Borrelli and others (2017, CC BY 4.0); see
# tools/farmland_2022_sources.json. The game captures this file after `abroad.toml`.
#
# A place's `open_wear_ppm` is how fast its farming wears the soil against how fast soil forms, in millionths: the tons
# that cropland there loses to water and wind over the tons that form. Above 1,000,000 the soil of the opening cannot
# last at the opening's work. `formed_pounds` is the soil that forms on an acre in a year: Derived. 0.036 millimeters, the
# mean of the studies that Montgomery gathered (2007, PNAS, doi 10.1073/pnas.0611508104, table 1), of a plough layer
# of 6.7 inches that weighs 2,000,000 pounds an acre (Penn State Extension). The Department of Agriculture's tolerable
# loss, 5 tons an acre a year, is a limit for planning and not soil that grows back.
#
# Abroad the erosion is by water alone, since the source has no wind: a continent's mean, brought to cropland by the
# world's ratio of the two. So dry and windy land abroad wears faster than this table says.
#
# Alaska and the District of Columbia have no cropland in the survey, and the Pacific dependencies no row at all, so
# no soil wears there.
#
# Where the well water under a state is published (the eight states over the High Plains aquifer, and California for its
# Central Valley), its wells follow (ADR511; Geological Survey and Department of Agriculture, public domain). No other
# place has a published stock, so its wells never fall and the game says it has no figure. All three are Derived:
#   wells_pumped_ppb is what the farms pump in a period and wells_refill_ppb what comes back in one, in billionths of the
#   water left as the game opens: what farms pumped from wells in 2023, less what the aquifer lost a year from 2000 to
#   2019 (California: 2001 to 2008).
#   wells_loss_bps is the part of the harvest lost with all of that water: by its sales, what grows on watered land over
#   what the same land gives dry, times the part of the farms' water that comes from their own wells.
#
# farm_share_bps: Derived. The part of a food batch's hours that is work on the land and not in a plant: 1,186,143
#   of the 3,276,552 jobs of the game's food trade in the 2024 census of employment (NAICS 111, 112, 114, 1151 and
#   1152 against 311 and 3121). The census counts hired hands and not the farmers themselves, so the true part is
#   larger.
# pace_ppb: Derived. The soil that forms in a period, in billionths of the plough layer: formed_pounds of 2,000,000,
#   over thirteen periods. `land/soil` is the part of the opening's plough layer that is left, so it agrees with the
#   tons the player reads. It is the one number that sets the speed of the soil, wearing and forming alike: a mod that
#   sets 162720 plays the soil ten times faster.
# yield_loss_bps: Derived. The part of the harvest lost with the whole plough layer: about 4% for each 10 centimeters,
#   which the authors of a review of field trials call realistic (Bakker, Govers and Rounsevell 2004), over 17
#   centimeters. The review finds that the loss steepens as soil goes on being lost where fertilizer covers the
#   missing nutrients, and gives no curve in its summary, so this is a straight line: a little much for the first
#   centimeters and too little for the last.
# hand_grams_per_hour: Measured. The food an hour of work by hand grows: 1.29 kg in the mean of thirteen gardens in
#   New South Wales weighed for a year (McDougall and others 2019, doi 10.1073/pnas.1809707115). What members of the
#   player's organization grow on common land (ADR441); a farm with its machines and inputs makes ten times that.
# hand_hours_per_household: Measured. The hours a period of four weeks that a household gives to its food garden: 4.9 a
#   week in the mean of a survey of 2,559 households (Harris Interactive for the National Gardening Association, 2009).
#   A member household gives this once the members are sent to common land, or the hours it has free where it has fewer.
[land]
"""


class FarmlandError(ValueError):
    """A source that does not add up or a place that no region holds."""


def erosion_rows() -> list[dict[str, str]]:
    """The survey's rows, once their acres and rates add up to the published national figures."""
    with EROSION.open(newline="", encoding="utf-8") as stream:
        rows = list(csv.DictReader(stream))
    acres = sum((Decimal(row["cropland_thousand_acres"]) for row in rows), Decimal())
    if acres != TOTAL_THOUSAND_ACRES:
        raise FarmlandError(f"the survey's acres are {acres}, not {TOTAL_THOUSAND_ACRES}")
    for field, published in NATIONAL_RATES.items():
        lost = sum(
            (Decimal(row[field]) * Decimal(row["cropland_thousand_acres"]) for row in rows),
            Decimal(),
        )
        if abs(lost / acres - published) > Decimal("0.01"):
            raise FarmlandError(f"{field} comes to {lost / acres}, not {published}")
    return rows


def acres_abroad() -> dict[str, Decimal]:
    """The arable acres of each region abroad: every country of its membership that the source reports."""
    with gzip.open(COUNTERPARTS, "rt", encoding="utf-8", newline="") as stream:
        region_of = {
            row["iso_alpha2"]: row["counterpart_id"]
            for row in csv.DictReader(stream)
            if row["iso_alpha2"]
        }
    acres: dict[str, Decimal] = defaultdict(Decimal)
    seen: set[str] = set()
    with ARABLE.open(newline="", encoding="utf-8") as stream:
        for row in csv.DictReader(stream):
            country = row["iso_alpha2"]
            if country in seen or country not in region_of:
                raise FarmlandError(f"{row['iso_alpha3']} is twice in the source or in no region")
            seen.add(country)
            if region := region_of[country]:
                acres[region] += Decimal(row["hectares"]) * ACRES_PER_HECTARE
    if set(acres) != set(CONTINENT):
        raise FarmlandError(f"regions without land: {set(CONTINENT) ^ set(acres)}")
    return acres


def whole(value: Decimal) -> int:
    """The nearest whole number."""
    return int(value.quantize(Decimal(1), rounding=ROUND_HALF_EVEN))


def wells_of(key: str, wells: dict[str, farm_water.Wells]) -> str:
    """The lines of a place's wells, or nothing where no stock is published."""
    if (row := wells.get(key)) is None:
        return ""
    return (
        f"wells_loss_bps = {whole(row.loss * 10_000)}\n"
        f"wells_pumped_ppb = {whole(row.pumped * 1_000_000_000)}\n"
        f"wells_refill_ppb = {whole(row.refill * 1_000_000_000)}\n"
    )


def place(key: str, acres: Decimal, wear: Decimal, pounds: int) -> str:
    """One row of the table."""
    return (
        "\n[[land.place]]\n"
        f'place = "{key}"\n'
        f"acres = {whole(acres)}\n"
        f"open_wear_ppm = {whole(wear * 1_000_000)}\n"
        f"formed_pounds = {pounds}\n"
    )


def table() -> str:
    """The whole table: the game's numbers, the states, the Caribbean and the regions abroad."""
    sources = json.loads(SOURCES.read_text(encoding="utf-8"))
    layer = sources["plough_layer"]
    layer_mm = Decimal(layer["inches"]) * MM_PER_INCH
    pounds = Decimal(layer["tons_per_acre"]) * POUNDS_PER_TON
    formed = Decimal(sources["soil_formed"]["mm_per_year"]) / layer_mm * pounds
    numbers = {
        "farm_share_bps": 3620,
        "yield_loss_bps": whole(
            Decimal(sources["yield_loss"]["percent_per_10_cm"]) * layer_mm / 100 * 100
        ),
        "pace_ppb": whole(formed / pounds / PERIODS_A_YEAR * 1_000_000_000),
        "hand_grams_per_hour": 1290,
        "hand_hours_per_household": 20,
    }
    text = HEADER + "".join(f"{key} = {value}\n" for key, value in numbers.items())
    wells = farm_water.wells()
    for row in erosion_rows():
        tons = Decimal(row["sheet_rill_tons_per_acre"]) + Decimal(row["wind_tons_per_acre"])
        text += f"\n# {row['name']}" + place(
            row["place"],
            Decimal(row["cropland_thousand_acres"]) * 1000,
            tons * POUNDS_PER_TON / formed,
            whole(formed),
        )
        text += wells_of(row["place"], wells)
    abroad = sources["erosion_abroad"]
    cropland = Decimal(abroad["cropland_mg_per_hectare"]) / Decimal(abroad["world_mg_per_hectare"])
    acres = acres_abroad()
    for region, continent in CONTINENT.items():
        rate = cropland * Decimal(abroad["continents_mg_per_hectare"][continent])
        text += place(
            region,
            acres[region],
            rate * POUNDS_PER_MG / ACRES_PER_HECTARE / formed,
            whole(formed),
        )
    return text


def main() -> int:
    """Write the table, or with --check say whether the one written is the sources' own."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="compare, and write nothing")
    parser.add_argument("--out", type=Path, default=TABLE_OUT)
    args = parser.parse_args()
    text = table()
    if args.check:
        return int(args.out.read_text(encoding="utf-8") != text)
    args.out.write_text(text, encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
