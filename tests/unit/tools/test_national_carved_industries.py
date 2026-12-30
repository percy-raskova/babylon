"""Carving one industry out of a wider code of the jobs basis keeps every total and marks what it derived."""

from __future__ import annotations

import sys
from dataclasses import replace
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "tools"))

import make_national_qcew_function_basis_v2 as v2  # noqa: E402
import national_carved_industries as carved  # noqa: E402
from make_national_county_reference import ReferenceBuildError  # noqa: E402

pytestmark = pytest.mark.unit

MINES = v2.SourceRow("county_leaf", "04021", "5", "21", 74, "", 19, 1292, 112_445_248, 1674)


def cell(naics: str, places: int, jobs: int, payroll: int) -> carved.CarvedCell:
    return carved.CarvedCell("04021", "5", naics, places, jobs, payroll, True)


def test_what_is_carved_and_what_is_left_add_up_to_the_wider_row() -> None:
    rows = carved.carve_leaf(MINES, [cell("212230", 6, 995, 83_837_520)])
    assert [row.naics_code for row in rows] == ["212230", "21"]
    assert {row.disclosure_code for row in rows} == {"D"}
    assert [row.annual_avg_establishments for row in rows] == [6, 13]
    assert [row.annual_avg_jobs for row in rows] == [995, 297]
    assert sum(row.annual_payroll_usd or 0 for row in rows) == 112_445_248


def test_a_withheld_wider_row_leaves_the_carved_jobs_unknown() -> None:
    withheld = replace(
        MINES,
        disclosure_code="N",
        annual_avg_jobs=None,
        annual_payroll_usd=None,
        mean_weekly_wage_usd=None,
    )
    rows = carved.carve_leaf(withheld, [cell("212230", 6, 995, 83_837_520)])
    assert [row.annual_avg_establishments for row in rows] == [6, 13]
    assert all(row.annual_avg_jobs is None and row.disclosure_code == "N" for row in rows)


def test_a_code_that_is_the_whole_of_its_wider_row_takes_all_of_it() -> None:
    rows = carved.carve_leaf(MINES, [cell("212230", 19, 900, 1)])
    assert [(row.naics_code, row.annual_avg_jobs, row.annual_payroll_usd) for row in rows] == [
        ("212230", 1292, 112_445_248)
    ]


def test_a_county_with_no_such_workplace_keeps_the_published_row() -> None:
    assert carved.carve_leaf(MINES, [cell("212230", 0, 5, 5)]) == [MINES]


def test_the_committed_tables_keep_every_total_of_the_basis() -> None:
    before = v2.read_basis_v2()
    after, mapping = carved.read_basis_v3()
    for role in ("county_leaf", "state_leaf", "nation_leaf"):
        for wider in sorted(set(mapping.carved.values())):
            codes = {wider, *(code for code, own in mapping.carved.items() if own == wider)}

            def totals(rows: tuple[v2.SourceRow, ...], codes: set[str] = codes) -> tuple[int, ...]:
                own = [r for r in rows if r.row_role == role and r.naics_code in codes]
                own = [r for r in own if r.disclosure_code != "N"]
                return sum(r.annual_avg_jobs or 0 for r in own), sum(
                    r.annual_payroll_usd or 0 for r in own
                )

            if role == "county_leaf":
                assert totals(before) == totals(after), wider
    wider_codes = set(mapping.carved.values())
    untouched = {row.key: row for row in before if row.naics_code not in wider_codes}
    assert untouched == {
        row.key: row for row in after if row.naics_code not in {*wider_codes, *mapping.carved}
    }


def test_a_carved_code_must_lie_in_a_code_of_another_trade() -> None:
    document = carved.load_mapping_v3().document
    for change in ({"212230": "331"}, {"999999": "21"}, {"212230": "211"}):
        with pytest.raises(ReferenceBuildError):
            carved.validate_mapping_v3(
                {**document, "carved_naics_codes": {**document["carved_naics_codes"], **change}}
            )
