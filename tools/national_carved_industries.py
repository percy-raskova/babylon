#!/usr/bin/env python3
"""Single industries carved out of a wider code of the jobs basis, 2024.

A trade of one material needs finer codes than the twelve-trade cut keeps: a copper mine has to stand
apart from an oil field, and a copper smelter from a steel mill. This table holds the six-digit rows of
the Bureau of Labor Statistics' county jobs (QCEW) for each code the mapping carves, as the project's
reference release holds them, and `carve` takes them out of the wider code of the version 2 basis. What
is left under the wider code is the rest of it, so a county's jobs, payroll and workplaces stay what
the bureau publishes and no other trade moves.

The bureau withholds a count that would show one employer's. Where it publishes the wider code in that
county, the release's fill has a real total to stay within and is taken as `placed` (disclosure `D`).
Where the wider code is withheld too, the carved code stays withheld (`N`) and only its count of
workplaces is known.
"""

from __future__ import annotations

import argparse
import csv
import gzip
import io
import json
from collections import defaultdict
from collections.abc import Container, Iterable, Mapping, Sequence
from dataclasses import dataclass, field, replace
from pathlib import Path
from typing import Any, Final

import make_national_qcew_function_basis as basis
import make_national_qcew_function_basis_v2 as v2
from make_national_county_reference import (
    ROOT,
    ReferenceBuildError,
    _unique_object,
    ensure_output_paths,
    provenance_path,
    sha256,
)
from make_national_qcew_function_basis_v2 import SourceRow

MAPPING_V3_PATH: Final = ROOT / "contracts/national_qcew_function_mapping_v3.json"
FUNCTION_IDS_V3: Final = (
    "food",
    "extraction",
    "copper",
    "chips",
    "iron_ore",
    "steel",
    "lithium",
    "cobalt",
    "energy_utilities",
    "manufacturing",
    "consumer_goods",
    "capital_goods",
    "cars",
    "construction_housing",
    "distribution_transport",
    "household_services",
    "leisure_hospitality",
    "business_services",
    "public_provisioning",
)
ARTIFACT_OUT: Final = (
    ROOT / "src/babylon/data/reference/economy/national_carved_industries_2024.csv.gz"
)
METADATA_OUT: Final = ARTIFACT_OUT.with_name("national_carved_industries_2024.metadata.json")
COLUMNS: Final = (
    "county_geoid",
    "ownership_code",
    "naics_code",
    "establishments",
    "jobs",
    "payroll_usd",
    "filled_in",
)
RELEASE_FILES: Final = (
    "dim_county.parquet",
    "dim_industry.parquet",
    "dim_time.parquet",
    "fact_qcew_annual.parquet",
)
# The release's id of private ownership. No carved code has a public workplace in 2024.
PRIVATE_ID: Final = 5
PRIVATE_CODE: Final = "5"
YEAR: Final = 2024
WEEKS: Final = 52
# The basis's aggregation levels of a six-digit code: county 78, state 58, nation 18.
SIX_DIGIT_LEVEL: Final = {"county_leaf": 78, "state_leaf": 58, "nation_leaf": 18}


@dataclass(frozen=True)
class CarvedCell:
    county: str
    ownership: str
    naics: str
    establishments: int
    jobs: int
    payroll_usd: int
    filled_in: bool


@dataclass(frozen=True)
class CarvedMapping(basis.FunctionMapping):
    """The mapping with its carved codes: each six-digit code and the wider code it comes out of."""

    carved: Mapping[str, str]
    # The counties a carved code is read in, for a code too wide to take whole: elsewhere it stays in the wider one.
    counties: Mapping[str, frozenset[str]] = field(default_factory=dict)

    def level(self, code: str) -> int:
        return SIX_DIGIT_LEVEL["county_leaf"] if code in self.carved else super().level(code)


def validate_mapping_v3(document: dict[str, Any]) -> CarvedMapping:
    """The version 2 checks, with the carved codes as the only ones that may lie inside another."""
    if (
        document.get("contract") != "NationalQcewFunctionMappingV3"
        or document.get("evidence_class") != "Designed"
        or document.get("source_vintage") != YEAR
    ):
        raise ReferenceBuildError("function_mapping_identity")
    if set(document.get("ownership_codes", {})) != set(basis.OWNERSHIP_CODES):
        raise ReferenceBuildError("function_mapping_ownership")
    functions = document.get("functions", [])
    if [item.get("id") for item in functions] != list(FUNCTION_IDS_V3):
        raise ReferenceBuildError("function_mapping_functions")
    carved = document.get("carved_naics_codes", {})
    codes: dict[str, str] = {}
    for function in functions:
        if not function.get("qualification") or not function.get("naics_codes"):
            raise ReferenceBuildError("function_mapping_qualification")
        for code in function["naics_codes"]:
            if code not in carved:
                basis.aggregation_level(code)
            if code in codes or code == "99":
                raise ReferenceBuildError(f"duplicate_naics: {code}")
            codes[code] = function["id"]
    if document.get("residual_naics_codes") != ["99"]:
        raise ReferenceBuildError("function_mapping_residual")
    for code, wider in carved.items():
        if len(code) != 6 or not code.isdigit() or code not in codes or wider not in codes:
            raise ReferenceBuildError(f"carved_naics: {code}")
        if not code.startswith(wider) or codes[code] == codes[wider]:
            raise ReferenceBuildError(f"carved_naics: {code}/{wider}")
    counties = document.get("carved_counties", {})
    for code, places in counties.items():
        if code not in carved or not places or len(set(places)) != len(places):
            raise ReferenceBuildError(f"carved_counties: {code}")
    selected = frozenset((*codes, "99"))
    for code in selected:
        for other in selected - {code}:
            if carved.get(other) == code:
                continue
            if other.startswith(code) or (
                code in basis.SECTORS and basis.parent_sector(other) == code
            ):
                raise ReferenceBuildError(f"overlapping_naics: {code}/{other}")
    return CarvedMapping(
        document,
        codes,
        selected,
        dict(sorted(carved.items())),
        {code: frozenset(places) for code, places in sorted(counties.items())},
    )


def load_mapping_v3(path: Path = MAPPING_V3_PATH) -> CarvedMapping:
    return validate_mapping_v3(json.loads(path.read_bytes(), object_pairs_hook=_unique_object))


def _weekly(payroll: int, jobs: int) -> int:
    """The mean weekly wage of a derived row: payroll over jobs and weeks, half up."""
    return 0 if jobs == 0 else (2 * payroll + jobs * WEEKS) // (2 * jobs * WEEKS)


def _known(row: SourceRow) -> bool:
    return row.annual_avg_jobs is not None and row.annual_payroll_usd is not None


def _derived(row: SourceRow, establishments: int, jobs: int, payroll: int) -> SourceRow:
    return replace(
        row,
        disclosure_code="D",
        annual_avg_establishments=establishments,
        annual_avg_jobs=jobs,
        annual_payroll_usd=payroll,
        mean_weekly_wage_usd=_weekly(payroll, jobs),
    )


def carve_leaf(
    wider: SourceRow, cells: Sequence[CarvedCell], alone: Container[str] = ()
) -> list[SourceRow]:
    """One county's wider code and what is carved out of it. Workplaces, jobs and payroll add up to the
    wider row's own; a carved code that would leave the rest with jobs and no workplace takes all.

    A withheld wider row leaves the carved jobs unknown, and the opening gives such a workplace the average of its
    industry. A code in `alone` is read in one county, so nobody else is there to average: it takes the release's
    fill."""
    left = [
        wider.annual_avg_establishments,
        wider.annual_avg_jobs or 0,
        wider.annual_payroll_usd or 0,
    ]
    known = _known(wider)
    out: list[SourceRow] = []
    for cell in sorted(cells, key=lambda cell: cell.naics):
        establishments = min(cell.establishments, left[0])
        if establishments == 0:
            continue
        row = replace(wider, naics_code=cell.naics, agglvl_code=SIX_DIGIT_LEVEL["county_leaf"])
        whole = establishments == left[0]
        if known:
            jobs = left[1] if whole else min(cell.jobs, left[1])
            payroll = left[2] if whole else min(cell.payroll_usd, left[2])
            left[1] -= jobs
            left[2] -= payroll
            row = _derived(row, establishments, jobs, payroll)
        elif cell.naics in alone and cell.jobs > 0:
            row = _derived(row, establishments, cell.jobs, cell.payroll_usd)
        else:
            row = replace(row, annual_avg_establishments=establishments)
        left[0] -= establishments
        out.append(row)
    if not out:
        return [wider]
    if left[0] > 0:
        rest = (
            _derived(wider, left[0], left[1], left[2])
            if known
            else replace(wider, annual_avg_establishments=left[0])
        )
        out.append(rest)
    return out


def carve(
    rows: Iterable[SourceRow], cells: Iterable[CarvedCell], mapping: CarvedMapping
) -> tuple[SourceRow, ...]:
    """The version 2 basis with the carved codes taken out of their wider codes, in the basis's order.

    A state's and the nation's carved row is the sum of its counties' known ones; the wider row there
    keeps the rest. The pay table reads those rows only for a county whose own pay is unknown."""
    wider_codes = frozenset(mapping.carved.values())
    by_county: dict[tuple[str, str, str], list[CarvedCell]] = defaultdict(list)
    for cell in cells:
        if cell.naics not in mapping.carved:
            raise ReferenceBuildError(f"carved_cell: {cell.naics}")
        by_county[(cell.county, cell.ownership, mapping.carved[cell.naics])].append(cell)
    out: list[SourceRow] = []
    outside: list[SourceRow] = []
    sums: dict[tuple[str, str, str], list[int]] = {}
    for row in rows:
        if row.naics_code not in wider_codes or row.row_role == "county_parent":
            out.append(row)
        elif row.row_role == "county_leaf":
            found = by_county.pop((row.area_fips, row.ownership_code, row.naics_code), [])
            for item in carve_leaf(row, found, mapping.counties):
                out.append(item)
                if item.naics_code in mapping.carved and _known(item):
                    for area in (f"{item.area_fips[:2]}000", v2.NATION_AREA):
                        total = sums.setdefault(
                            (area, item.ownership_code, item.naics_code), [0, 0, 0]
                        )
                        total[0] += item.annual_avg_establishments
                        total[1] += item.annual_avg_jobs or 0
                        total[2] += item.annual_payroll_usd or 0
        else:
            outside.append(row)
    left_over = [key for key, found in by_county.items() if any(c.establishments for c in found)]
    if left_over:
        raise ReferenceBuildError(f"carved_without_wider: {sorted(left_over)[0]}")
    for row in outside:
        taken = [0, 0, 0]
        for code, wider in mapping.carved.items():
            total = sums.get((row.area_fips, row.ownership_code, code))
            if wider != row.naics_code or total is None:
                continue
            level = SIX_DIGIT_LEVEL[row.row_role]
            out.append(_derived(replace(row, naics_code=code, agglvl_code=level), *total))
            taken = [a + b for a, b in zip(taken, total, strict=True)]
        if taken == [0, 0, 0] or not _known(row):
            out.append(row)
            continue
        rest = [
            max(0, (value or 0) - part)
            for value, part in zip(
                (row.annual_avg_establishments, row.annual_avg_jobs, row.annual_payroll_usd),
                taken,
                strict=True,
            )
        ]
        out.append(_derived(row, *rest))
    return tuple(sorted(out, key=lambda row: row.key))


def read_release(folder: Path, mapping: CarvedMapping, counties: set[str]) -> list[CarvedCell]:
    """The year's rows of the carved codes in the reference release, for the game's own counties."""
    import pandas as pd  # noqa: PLC0415

    times = pd.read_parquet(folder / "dim_time.parquet")
    year = times[times["is_annual"].astype(bool) & (times["year"] == YEAR)]
    if len(year) != 1:
        raise ReferenceBuildError("carved_year")
    codes = pd.read_parquet(folder / "dim_industry.parquet").set_index("industry_id")["naics_code"]
    codes = codes[codes.isin(list(mapping.carved))]
    fips = pd.read_parquet(folder / "dim_county.parquet").set_index("county_id")["fips"]
    rows = pd.read_parquet(
        folder / "fact_qcew_annual.parquet",
        columns=[
            "county_id",
            "ownership_id",
            "industry_id",
            "establishments",
            "employment",
            "total_wages_usd",
            "is_imputed",
        ],
        filters=[
            ("time_id", "==", int(year["time_id"].iloc[0])),
            ("industry_id", "in", [int(i) for i in codes.index]),
        ],
    )
    if rows.drop(columns="is_imputed").isna().any().any():
        raise ReferenceBuildError("carved_blank")
    if (rows["ownership_id"] != PRIVATE_ID).any():
        raise ReferenceBuildError("carved_ownership")
    cells = [
        CarvedCell(
            str(fips[c]), PRIVATE_CODE, str(codes[i]), int(e), int(j), int(round(w)), bool(m)
        )
        for c, _, i, e, j, w, m in rows.itertuples(index=False, name=None)
        if str(fips[c]) in counties
        and str(fips[c]) in mapping.counties.get(str(codes[i]), counties)
    ]
    return sorted(cells, key=lambda c: (c.county, c.ownership, c.naics))


def read_cells(path: Path = ARTIFACT_OUT) -> list[CarvedCell]:
    """The committed table, checked against its metadata digest."""
    metadata = json.loads(path.with_name(METADATA_OUT.name).read_bytes())
    if metadata["artifact"]["sha256"] != sha256(path):
        raise ReferenceBuildError("carved_digest")
    with gzip.open(path, "rt", encoding="utf-8", newline="") as handle:
        reader = csv.reader(handle)
        if tuple(next(reader)) != COLUMNS:
            raise ReferenceBuildError("carved_header")
        return [
            CarvedCell(c, o, n, int(e), int(j), int(p), filled == "1")
            for c, o, n, e, j, p, filled in reader
        ]


def read_basis_v3() -> tuple[tuple[SourceRow, ...], CarvedMapping]:
    """The committed version 2 basis with the committed carved codes taken out of it."""
    mapping = load_mapping_v3()
    return carve(v2.read_basis_v2(), read_cells(), mapping), mapping


def build(
    release: Path, *, artifact_out: Path = ARTIFACT_OUT, metadata_out: Path = METADATA_OUT
) -> dict[str, Any]:
    ensure_output_paths((artifact_out, metadata_out), (MAPPING_V3_PATH, v2.ARTIFACT_OUT))
    mapping = load_mapping_v3()
    rows = v2.read_basis_v2()
    counties = {row.area_fips for row in rows if row.row_role == "county_leaf"}
    cells = read_release(release, mapping, counties)
    text = io.StringIO(newline="")
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(COLUMNS)
    for c in cells:
        writer.writerow(
            (
                c.county,
                c.ownership,
                c.naics,
                c.establishments,
                c.jobs,
                c.payroll_usd,
                int(c.filled_in),
            )
        )
    encoded = text.getvalue().encode("ascii")
    with (
        artifact_out.open("wb") as raw,
        gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=9) as packed,
    ):
        packed.write(encoded)
    carved = [row for row in carve(rows, cells, mapping) if row.naics_code in mapping.carved]
    leaves = [row for row in carved if row.row_role == "county_leaf"]
    metadata = {
        "contract": "NationalCarvedIndustries2024V1",
        "issue": "PER-405",
        "year": YEAR,
        "workplaces_evidence_class": "Observed",
        "filled_in_values_evidence_class": "Derived",
        "artifact": {
            "path": provenance_path(artifact_out),
            "sha256": sha256(artifact_out),
            "bytes": artifact_out.stat().st_size,
            "rows": len(cells),
        },
        "regeneration": "python tools/national_carved_industries.py --release <folder of ci-data-v8>",
        "sources": {
            "release": {
                "tag": "ci-data-v8",
                "files": {name: sha256(release / name) for name in RELEASE_FILES},
                "publisher": "U.S. Bureau of Labor Statistics, Quarterly Census of Employment and Wages, 2024 annual averages",
                "license": "U.S. government work, public domain",
            },
            "function_mapping": {
                "path": provenance_path(MAPPING_V3_PATH),
                "sha256": sha256(MAPPING_V3_PATH),
            },
        },
        "coverage": {
            code: {
                "counties": sum(row.naics_code == code for row in leaves),
                "workplaces": sum(
                    row.annual_avg_establishments for row in leaves if row.naics_code == code
                ),
                "jobs_in_counties_where_the_wider_code_is_published": sum(
                    row.annual_avg_jobs or 0 for row in leaves if row.naics_code == code
                ),
                "workplaces_with_no_jobs_figure": sum(
                    row.annual_avg_establishments
                    for row in leaves
                    if row.naics_code == code and not _known(row)
                ),
            }
            for code in mapping.carved
        },
        "semantics": {
            "filled_in": "1 where the bureau withholds the county's count and the release filled it in, within the bureau's own totals.",
            "carving": "The game reads a filled-in count only where the bureau publishes the wider code in that county, and as placed. Elsewhere the jobs stay unknown and only the workplaces count.",
        },
    }
    metadata_out.write_text(json.dumps(metadata, indent=2, sort_keys=True) + "\n")
    return metadata


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--release", type=Path, required=True)
    args = parser.parse_args()
    print(json.dumps(build(args.release)["coverage"], sort_keys=True))


if __name__ == "__main__":
    main()
