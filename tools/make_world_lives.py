#!/usr/bin/env python3
"""Each region's ages, births and deaths in the national scenario, from published figures (ADR475).

The World Bank's World Development Indicators, tables 2.1 (population dynamics, 2024, ages 2025)
and 2.18 (mortality, under five 2023, adults 2017-22), one row a country in
``world_lives_reference_2024.csv``; the people each country counts are the UN's, from the
repository's own ``world_population_reference_2024.csv.gz``. Run with ``--write`` to put the
regions' ``lives`` rows and the country's own rates into the scenario and its template, and with
``--check`` to refuse a scenario that holds anything else.

How a region's row follows from its countries, each weighted by its people:

* Single years of age are taken as equal inside the published 0-14 band, so under 16 is 16/15 of
  it and 16-17 is 2/15; 65 and over is as published and 18-64 is the rest.
* Births a period: the published births over 13 periods, on the people aged 18-64.
* Deaths under 16: births times the published under-five rate. Deaths at 5 to 15 are not in the
  two tables and are left inside the oldest band's.
* Deaths at 16-64: the yearly rate that gives the published chance of dying between 15 and 60.
* Deaths at 65 and over: what is left of the published deaths of all ages.
"""

from __future__ import annotations

import argparse
import csv
import gzip
import math
import re
import sys
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
REFERENCE = ROOT / "src/babylon/data/reference/economy"
LIVES = REFERENCE / "world_lives_reference_2024.csv"
PEOPLE = REFERENCE / "world_population_reference_2024.csv.gz"
SCENARIO = ROOT / "content/scenarios/national-rebuilt/defines.toml"
TEMPLATE = ROOT / "tools/national_opening_v13_defines.toml.in"

PERIODS_PER_YEAR = 13
MILLION = 1_000_000
UNITED_STATES = "United States of America"
DEPENDENCY = "dependency"
DOMESTIC = "domestic"


@dataclass(frozen=True)
class Lives:
    """One region's row: ages in ten-thousandths, births and deaths per million a period."""

    ages_bps: tuple[int, int, int, int]
    births: int
    deaths: tuple[int, int, int, int]


@dataclass(frozen=True)
class Country:
    """One published row with the country's people."""

    people: int
    young: float
    old: float
    births: float
    deaths: float
    under_five: float
    adult: float


def countries() -> dict[str, list[Country]]:
    """The published rows by region, with the people the UN counts there."""
    with gzip.open(PEOPLE, "rt", encoding="utf-8", newline="") as handle:
        people = {
            row["source_area_name"]: (int(row["population_persons"]), region_of(row))
            for row in csv.DictReader(handle)
            if row["population_persons"]
        }
    with LIVES.open(encoding="utf-8", newline="") as handle:
        rows = list(csv.DictReader(handle))
    # No under-five rate is published for the dependencies or Hong Kong: the United States' and
    # China's stand in.
    under_five = {row["country"]: row["under_five_deaths_per_1000_births"] for row in rows}
    regions: dict[str, list[Country]] = defaultdict(list)
    for row in rows:
        count, region = people[row["un_area_name"]]
        stand_in = "United States" if region == DEPENDENCY else "China"
        # The two tables give adult deaths by sex; the people here are taken as half and half.
        chance = (
            float(row["adult_male_deaths_per_1000"]) + float(row["adult_female_deaths_per_1000"])
        ) / 2000
        regions[region].append(
            Country(
                people=count,
                young=float(row["ages_0_14_percent"]) / 100,
                old=float(row["ages_65_up_percent"]) / 100,
                births=float(row["births_per_1000"]) / 1000,
                deaths=float(row["deaths_per_1000"]) / 1000,
                under_five=float(under_five[row["country"]] or under_five[stand_in]) / 1000,
                adult=-math.log(1 - chance) / 45,
            )
        )
    return regions


def region_of(row: dict[str, str]) -> str:
    """The game's region of a UN area: a counterpart, a dependency, or the country itself."""
    if row["counterpart_id"]:
        return row["counterpart_id"]
    return DOMESTIC if row["source_area_name"] == UNITED_STATES else DEPENDENCY


def lives(rows: list[Country]) -> Lives:
    """One region's row from its countries."""
    total = sum(row.people for row in rows)
    births = sum(row.people * row.births for row in rows) / total
    deaths = sum(row.people * row.deaths for row in rows) / total
    young = sum(row.people * row.young for row in rows) / total
    old = sum(row.people * row.old for row in rows) / total
    under_16, teens = young * 16 / 15, young * 2 / 15
    adults = 1 - under_16 - teens - old

    grown = [row.people * (1 - row.young * 16 / 15 - row.old) for row in rows]
    adult_rate = sum(n * row.adult for n, row in zip(grown, rows, strict=True)) / sum(grown)
    child_deaths = sum(row.people * row.births * row.under_five for row in rows) / total
    old_deaths = deaths - child_deaths - adult_rate * (teens + adults)

    ages = [round(share * 10_000) for share in (under_16, teens, adults, old)]
    ages[2] += 10_000 - sum(ages)
    return Lives(
        ages_bps=(ages[0], ages[1], ages[2], ages[3]),
        births=period(births / adults),
        deaths=(
            period(child_deaths / under_16),
            period(adult_rate),
            period(adult_rate),
            period(old_deaths / old),
        ),
    )


def period(yearly: float) -> int:
    """A yearly rate as whole people per million in a four-week period."""
    return round(yearly * MILLION / PERIODS_PER_YEAR)


def written(row: Lives) -> str:
    """The ``lives`` line of a region."""
    return (
        f"lives = {{ ages_bps = {list(row.ages_bps)}, "
        f"births_per_million_working_age = {row.births}, "
        f"deaths_per_million = {list(row.deaths)} }}"
    )


def scenario(text: str, rows: dict[str, Lives]) -> str:
    """The scenario's text with every region's row and the country's own rates."""
    for region, row in rows.items():
        if region == DOMESTIC:
            continue
        table = "[dependency]" if region == DEPENDENCY else f'[counterpart."{region}"]'
        start = text.index(table + "\n") + len(table) + 1
        end = text.find("\n[", start)
        body = re.sub(r"^lives = .*\n", "", text[start:end], flags=re.MULTILINE)
        anchor = re.search(r"^persons_per_household = .*\n", body, flags=re.MULTILINE)
        if anchor is None:
            raise ValueError(f"{table} has no persons_per_household")
        body = body[: anchor.end()] + written(row) + "\n" + body[anchor.end() :]
        text = text[:start] + body + text[end:]
    own = rows[DOMESTIC]
    text = replace(text, "births_per_million_working_age_per_period", str(own.births))
    return replace(text, "deaths_per_million_per_period", str(list(own.deaths)))


def replace(text: str, key: str, value: str) -> str:
    """The text with the one line of ``key`` set."""
    text, found = re.subn(rf"^{key} = .*$", f"{key} = {value}", text, flags=re.MULTILINE)
    if found != 1:
        raise ValueError(f"{key} stands {found} times")
    return text


def main() -> int:
    """Write the rows, or refuse a scenario that holds others."""
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--write", action="store_true")
    mode.add_argument("--check", action="store_true")
    arguments = parser.parse_args()
    rows = {region: lives(found) for region, found in countries().items()}
    stale = []
    for path in (SCENARIO, TEMPLATE):
        text = path.read_text(encoding="utf-8")
        expected = scenario(text, rows)
        if arguments.write:
            path.write_text(expected, encoding="utf-8")
        elif text != expected:
            stale.append(str(path.relative_to(ROOT)))
    if stale:
        print("births, deaths and ages differ from the published figures: " + ", ".join(stale))
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
