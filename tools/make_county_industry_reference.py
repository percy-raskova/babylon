#!/usr/bin/env python3
"""The industries of each county that turn what comes out of the ground into goods, 2024.

The game runs twelve trades, and the trade tables keep a county's jobs at the three or four
digits those trades need. That is too coarse to tell an iron mine from a gravel pit or a car
plant from a dress shop. This table keeps the finer names the land and raw materials design
needs, from the six-digit rows of the Bureau of Labor Statistics' county jobs (QCEW) as the
project's reference release holds them.

The bureau withholds a count that would show one employer's. The release fills those in, within
the bureau's own totals, and marks them. Where the bureau publishes the whole of an industry in a
county, this table takes that figure from the committed jobs basis (`published`). Elsewhere it adds
the release's rows. When a filled-in count is among them the row is `placed` if the bureau publishes
the wider industry around it in that county, so the fill had a real total to stay within, and
`withheld`, with no jobs at all, if it doesn't: Wayne's power stations would otherwise read as 65
people. Workplace counts are always the bureau's own.
"""

from __future__ import annotations

import argparse
import csv
import gzip
import io
import json
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Final

from make_national_county_reference import (
    ROOT,
    ReferenceBuildError,
    ensure_output_paths,
    provenance_path,
    sha256,
)

INDUSTRIES: Final = ROOT / "contracts/county_industries_v1.json"
COUNTIES: Final = ROOT / "src/babylon/data/reference/economy/national_county_reference_2024.csv.gz"
BASIS: Final = (
    ROOT / "src/babylon/data/reference/economy/national_qcew_function_basis_v2_2024.parquet"
)
ARTIFACT_OUT: Final = (
    ROOT / "src/babylon/data/reference/economy/county_industry_reference_2024.csv.gz"
)
METADATA_OUT: Final = ARTIFACT_OUT.with_name("county_industry_reference_2024.metadata.json")
COLUMNS: Final = ("county_geoid", "industry", "workplaces", "jobs", "jobs_rule")
RELEASE_FILES: Final = (
    "dim_county.parquet",
    "dim_industry.parquet",
    "dim_time.parquet",
    "fact_qcew_annual.parquet",
)
YEAR: Final = 2024
# From the bureau's own count to none at all; a row takes the weakest of its parts.
JOBS_RULES: Final = ("published", "placed", "withheld")


@dataclass(frozen=True)
class Row:
    """One industry in one county."""

    county: str
    industry: str
    workplaces: int
    jobs: int | None
    rule: str


@dataclass(frozen=True)
class Cell:
    """One six-digit row of the release: one county, code and ownership."""

    county: str
    naics: str
    workplaces: int
    jobs: int
    filled_in: bool


def industry_of(document: Mapping[str, Any]) -> dict[str, tuple[str, ...]]:
    """Each industry's NAICS prefixes. No code may fall under two industries."""
    found: dict[str, tuple[str, ...]] = {}
    seen: dict[str, str] = {}
    for entry in document["industries"]:
        key, prefixes = str(entry["key"]), tuple(str(p) for p in entry["naics"])
        if key in found or not prefixes:
            raise ReferenceBuildError(f"county_industries: {key}")
        for prefix in prefixes:
            for other, owner in seen.items():
                if prefix.startswith(other) or other.startswith(prefix):
                    raise ReferenceBuildError(f"county_industries_overlap: {prefix} {owner}/{key}")
            seen[prefix] = key
        found[key] = prefixes
    return found


def fold(
    cells: list[Cell],
    industries: Mapping[str, tuple[str, ...]],
    published: Mapping[tuple[str, str], tuple[int, int]],
) -> list[Row]:
    """The county rows of each industry, in county order and the contract's industry order. `published`
    holds the workplaces and jobs of a code in a county where the bureau publishes the whole of it."""
    order = {key: at for at, key in enumerate(industries)}
    prefixes = [(prefix, key) for key, own in industries.items() for prefix in own]
    owner = dict(prefixes)
    whole: dict[tuple[str, str], tuple[int, int, str]] = {}
    for (county, code), (workplaces, jobs) in published.items():
        if code in owner:
            had = whole.get((county, owner[code]), (0, 0, "published"))
            whole[(county, owner[code])] = (had[0] + workplaces, had[1] + jobs, had[2])
    for cell in cells:
        if cell.workplaces < 0 or cell.jobs < 0:
            raise ReferenceBuildError(f"county_industries_negative: {cell.county}/{cell.naics}")
        prefix = next((p for p in owner if cell.naics.startswith(p)), None)
        if prefix is None or (cell.county, prefix) in published:
            continue
        rule = "published"
        if cell.filled_in and cell.workplaces > 0:
            around = any(
                (cell.county, prefix[:length]) in published for length in range(2, len(prefix))
            )
            rule = "placed" if around else "withheld"
        had = whole.get((cell.county, owner[prefix]), (0, 0, "published"))
        whole[(cell.county, owner[prefix])] = (
            had[0] + cell.workplaces,
            had[1] + cell.jobs,
            max(had[2], rule, key=JOBS_RULES.index),
        )
    return [
        Row(county, key, count, None if rule == "withheld" else jobs, rule)
        for (county, key), (count, jobs, rule) in sorted(
            whole.items(), key=lambda item: (item[0][0], order[item[0][1]])
        )
        if count > 0
    ]


def read_release(folder: Path) -> list[Cell]:
    """The year's six-digit rows of the reference release."""
    import pandas as pd  # noqa: PLC0415

    times = pd.read_parquet(folder / "dim_time.parquet")
    year = times[times["is_annual"].astype(bool) & (times["year"] == YEAR)]
    if len(year) != 1:
        raise ReferenceBuildError("county_industries_year")
    codes = pd.read_parquet(folder / "dim_industry.parquet").set_index("industry_id")["naics_code"]
    fips = pd.read_parquet(folder / "dim_county.parquet").set_index("county_id")["fips"]
    rows = pd.read_parquet(
        folder / "fact_qcew_annual.parquet",
        columns=["county_id", "industry_id", "establishments", "employment", "is_imputed"],
        filters=[("time_id", "==", int(year["time_id"].iloc[0]))],
    )
    if rows[["establishments", "employment"]].isna().any().any():
        raise ReferenceBuildError("county_industries_blank")
    return [
        Cell(str(fips[c]), str(codes[i]), int(e), int(j), bool(m))
        for c, i, e, j, m in rows.itertuples(index=False, name=None)
    ]


def read_published() -> dict[tuple[str, str], tuple[int, int]]:
    """The codes the bureau publishes whole in a county: every ownership's row is there and none of
    them is withheld."""
    import pandas as pd  # noqa: PLC0415

    rows = pd.read_parquet(BASIS)
    rows = rows[rows["row_role"] == "county_leaf"]
    open_rows = (rows["disclosure_code"] == "") & rows["annual_avg_jobs"].notna()
    whole = rows.assign(open=open_rows).groupby(["area_fips", "naics_code"], sort=True)
    sums = whole.agg(
        all_open=("open", "all"),
        workplaces=("annual_avg_establishments", "sum"),
        jobs=("annual_avg_jobs", "sum"),
    )
    return {
        (str(county), str(code)): (int(row.workplaces), int(row.jobs))
        for (county, code), row in sums[sums["all_open"]].iterrows()
    }


def national_counties() -> set[str]:
    """The game's own counties."""
    with gzip.open(COUNTIES, "rt", encoding="utf-8", newline="") as handle:
        reader = csv.reader(handle)
        header = next(reader)
        at = header.index("county_geoid")
        return {line[at] for line in reader}


def csv_bytes(rows: list[Row]) -> bytes:
    text = io.StringIO()
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(COLUMNS)
    for row in rows:
        jobs = "" if row.jobs is None else row.jobs
        writer.writerow((row.county, row.industry, row.workplaces, jobs, row.rule))
    packed = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=packed, compresslevel=9, mtime=0) as out:
        out.write(text.getvalue().encode("ascii"))
    return packed.getvalue()


def build(release: Path, artifact_out: Path, metadata_out: Path) -> dict[str, Any]:
    inputs = tuple(release / name for name in RELEASE_FILES)
    ensure_output_paths((artifact_out, metadata_out), (*inputs, INDUSTRIES, COUNTIES, BASIS))
    document = json.loads(INDUSTRIES.read_text(encoding="utf-8"))
    industries = industry_of(document)
    known = national_counties()
    every = fold(read_release(release), industries, read_published())
    rows = [row for row in every if row.county in known]
    if not rows:
        raise ReferenceBuildError("county_industries_empty")
    artifact_out.write_bytes(csv_bytes(rows))
    metadata = {
        "contract": "CountyIndustryReference2024V1",
        "issue": "PER-405",
        "artifact": {
            "path": provenance_path(artifact_out),
            "format": "csv.gz",
            "columns": list(COLUMNS),
            "rows": len(rows),
            "bytes": artifact_out.stat().st_size,
            "sha256": sha256(artifact_out),
        },
        "coverage": {
            "counties": len({row.county for row in rows}),
            "counties_with_no_listed_industry": sorted(known - {row.county for row in rows}),
            "by_jobs_rule": {rule: sum(row.rule == rule for row in rows) for rule in JOBS_RULES},
            "rows_outside_the_game_s_counties": len(every) - len(rows),
        },
        "evidence_class": {
            "workplaces": "Observed",
            "jobs": "Observed where published, Derived where placed, blank where withheld",
        },
        "inputs": {
            "release": "ci-data-v8",
            "files": {path.name: sha256(path) for path in inputs},
            "industries_sha256": sha256(INDUSTRIES),
            "published_basis_sha256": sha256(BASIS),
        },
        "license": "Bureau of Labor Statistics, QCEW: United States government work, public domain",
        "native_readers": ["babylon-persistence::county_industries"],
        "regeneration": (
            "UV_PROJECT_ENVIRONMENT=.venv mise exec -- uv run --frozen python "
            "tools/make_county_industry_reference.py <folder of the release's parquet files>"
        ),
    }
    metadata_out.write_text(json.dumps(metadata, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return metadata


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("release", type=Path)
    parser.add_argument("--artifact-out", type=Path, default=ARTIFACT_OUT)
    parser.add_argument("--metadata-out", type=Path, default=METADATA_OUT)
    args = parser.parse_args()
    metadata = build(args.release, args.artifact_out, args.metadata_out)
    print(json.dumps({**metadata["artifact"], **metadata["coverage"]}, indent=1)[:900])  # noqa: T201


if __name__ == "__main__":
    main()
