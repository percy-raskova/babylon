"""The scenario's ages, births and deaths abroad are the published ones (ADR475)."""

from __future__ import annotations

import pytest
from tools import make_world_lives as lives

AGES = 10_000


@pytest.fixture(scope="module")
def regions() -> dict[str, list[lives.Country]]:
    return lives.countries()


def yearly(row: lives.Lives) -> tuple[float, float]:
    """Births and deaths a thousand people a year that a region's row gives at its own ages."""
    shares = [share / AGES for share in row.ages_bps]
    per_thousand = lives.PERIODS_PER_YEAR / 1000
    births = row.births * shares[2] * per_thousand
    deaths = sum(rate * share for rate, share in zip(row.deaths, shares, strict=True))
    return births, deaths * per_thousand


def test_the_scenario_and_its_template_hold_the_published_figures(
    regions: dict[str, list[lives.Country]],
) -> None:
    rows = {region: lives.lives(found) for region, found in regions.items()}
    for path in (lives.SCENARIO, lives.TEMPLATE):
        text = path.read_text(encoding="utf-8")
        assert lives.scenario(text, rows) == text


def test_every_region_gives_back_its_published_births_and_deaths(
    regions: dict[str, list[lives.Country]],
) -> None:
    for region, found in regions.items():
        people = sum(row.people for row in found)
        births, deaths = yearly(lives.lives(found))
        assert births == pytest.approx(
            sum(row.people * row.births for row in found) / people * 1000, abs=0.02
        ), region
        assert deaths == pytest.approx(
            sum(row.people * row.deaths for row in found) / people * 1000, abs=0.02
        ), region


def test_africa_has_three_times_the_births_of_the_european_union(
    regions: dict[str, list[lives.Country]],
) -> None:
    africa, _ = yearly(lives.lives(regions["sub_saharan_africa"]))
    europe, _ = yearly(lives.lives(regions["european_union"]))
    assert africa > 3 * europe


def test_no_country_or_region_is_left_out(regions: dict[str, list[lives.Country]]) -> None:
    assert len(regions) == 14
    assert sum(row.people for found in regions.values() for row in found) > 8_000_000_000


def test_a_changed_figure_is_refused(regions: dict[str, list[lives.Country]]) -> None:
    rows = {region: lives.lives(found) for region, found in regions.items()}
    text = lives.SCENARIO.read_text(encoding="utf-8")
    changed = text.replace(
        "births_per_million_working_age = 5229", "births_per_million_working_age = 5230"
    )
    assert changed != text
    assert lives.scenario(changed, rows) == text
