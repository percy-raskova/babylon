#!/usr/bin/env python3
"""Write the game's farmland table (ADR440) from the soil survey and the arable land of each country.

Each place with farmland opens with its acres, how fast its use wears the soil against how fast soil comes back
(the erosion measured on its cropland over the loss a soil can bear), and that bearable loss. The numbers
that are the game's own, the pace, the lasting share and the farm share, are written here with their reasons.
"""

from __future__ import annotations

import argparse
import csv
import gzip
import json
from collections import defaultdict
from decimal import ROUND_HALF_EVEN, Decimal
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
ECONOMY = ROOT / "src/babylon/data/reference/economy"
EROSION = ECONOMY / "cropland_erosion_reference_2022.csv"
ARABLE = ECONOMY / "arable_land_reference_2021.csv"
COUNTERPARTS = ECONOMY / "international_counterpart_reference_2024.csv.gz"
SOURCES = ROOT / "tools/farmland_2022_sources.json"
TABLE_OUT = ROOT / "content/scenarios/national-rebuilt/land.toml"

ACRES_PER_HECTARE = Decimal("2.47105381")
POUNDS_PER_TON = 2000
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
# A place's `open_wear_ppm` is how fast its farming wears the soil against how fast soil comes back, in millionths:
# the tons that cropland there loses to water and wind over the tons it can lose and stay as it is. Above 1,000,000
# the soil of the opening cannot last at the opening's work. `bearable_pounds` is that bearable loss, an acre a year.
#
# Alaska and the District of Columbia have no cropland in the survey, and the Pacific dependencies no row at all, so
# no soil wears there.
#
# farm_share_bps: Derived. The part of a food batch's hours that is work on the land and not in a plant: 1,186,143
#   of the 3,276,552 jobs of the game's food trade in the 2024 census of employment (NAICS 111, 112, 114, 1151 and
#   1152 against 311 and 3121). The census counts hired hands and not the farmers themselves, so the true part is
#   larger.
# pace_ppm: Derived. The part of the plough layer that a period of bearable work takes, and that a period gives back.
#   The bearable loss is 5 tons an acre a year and an acre's plough layer, its top 6.7 inches, weighs 1,000 tons (Penn
#   State Extension): 5 parts in 13,000 a period, or 385 in a million. Good care makes about that much topsoil again,
#   an inch of 167 tons an acre in some 30 years (Iowa State University Extension). So `land/soil` is the part of the
#   opening's plough layer that is left, and it agrees with the tons the player reads.
# lasting_bps: Designed (Amendment AO). The part of each loss that never comes back. Gameplay: rest and care bring a
#   worn field most of the way back and never the whole way. Realism: soil that blows or washes away is gone, and what
#   comes back is new soil made from what lies under it; no survey says how much poorer that is. Effort: one number for
#   every place, which a mod can change.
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


def place(key: str, acres: Decimal, wear: Decimal, pounds: int) -> str:
    """One row of the table."""
    return (
        "\n[[land.place]]\n"
        f'place = "{key}"\n'
        f"acres = {whole(acres)}\n"
        f"open_wear_ppm = {whole(wear * 1_000_000)}\n"
        f"bearable_pounds = {pounds}\n"
    )


def table() -> str:
    """The whole table: the game's numbers, the states, the Caribbean and the regions abroad."""
    sources = json.loads(SOURCES.read_text(encoding="utf-8"))
    bearable = Decimal(sources["tolerable_loss"]["value_tons_per_acre_per_year"])
    numbers = {
        "farm_share_bps": 3620,
        "lasting_bps": 1000,
        "pace_ppm": 385,
        "hand_grams_per_hour": 1290,
        "hand_hours_per_household": 20,
    }
    text = HEADER + "".join(f"{key} = {value}\n" for key, value in numbers.items())
    for row in erosion_rows():
        tons = Decimal(row["sheet_rill_tons_per_acre"]) + Decimal(row["wind_tons_per_acre"])
        text += f"\n# {row['name']}" + place(
            row["place"],
            Decimal(row["cropland_thousand_acres"]) * 1000,
            tons / bearable,
            whole(bearable * POUNDS_PER_TON),
        )
    abroad = sources["erosion_abroad"]
    cropland = Decimal(abroad["cropland_mg_per_hectare"]) / Decimal(abroad["world_mg_per_hectare"])
    tolerable = Decimal(abroad["tolerable_mg_per_hectare"])
    acres = acres_abroad()
    for region, continent in CONTINENT.items():
        rate = cropland * Decimal(abroad["continents_mg_per_hectare"][continent])
        text += place(
            region,
            acres[region],
            rate / tolerable,
            whole(tolerable * POUNDS_PER_MG / ACRES_PER_HECTARE),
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
