#!/usr/bin/env python3
"""Where the people of each county work, 2016 to 2020.

The Census Bureau's survey asks people in which county they work, so its table counts people and
not payroll addresses. Every pair of the game's counties with at least one commuter is kept, the
home county itself among them, with the bureau's own estimate and margin of error.

The survey says nothing of pay in that table. The bureau's payroll record (LODES) counts the jobs
between the same two counties by three pay bands. Its counts are not used, because it places a job
at the employer's address; only the share of a pair's jobs in its highest band is (more than $3,333
a month). A pair the payroll record does not have is left blank.
"""

from __future__ import annotations

import argparse
import csv
import gzip
import io
import json
from collections.abc import Iterable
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

COUNTIES: Final = ROOT / "src/babylon/data/reference/economy/national_county_reference_2024.csv.gz"
ARTIFACT_OUT: Final = (
    ROOT / "src/babylon/data/reference/economy/county_commuting_reference_2020.csv.gz"
)
METADATA_OUT: Final = ARTIFACT_OUT.with_name("county_commuting_reference_2020.metadata.json")
COLUMNS: Final = ("home_geoid", "work_geoid", "workers", "margin", "top_band_percent")
SURVEY_URL: Final = (
    "https://www2.census.gov/programs-surveys/demo/tables/metro-micro/2020/"
    "commuting-flows-2020/table1.xlsx"
)
PAYROLL_URL: Final = "https://lehd.ces.census.gov/data/lodes/LODES8/"
HEADER: Final = (
    "State FIPS Code",
    "County FIPS Code",
    "State Name",
    "County Name",
    "State FIPS Code",
    "County FIPS Code",
    "State Name",
    "County Name",
    "Workers in Commuting Flow",
    "Margin of Error",
)
CONNECTICUT: Final = "09"


@dataclass(frozen=True)
class Pair:
    """The people who live in one county and work in another, or in the same one."""

    home: str
    work: str
    workers: int
    margin: int
    top_band_percent: int | None


def survey_pairs(rows: Iterable[tuple[Any, ...]]) -> dict[tuple[str, str], tuple[int, int]]:
    """Each pair of counties of the survey's table, with its workers and margin of error.

    A workplace abroad has no county code and is left out, as a workplace of Puerto Rico is later.
    """
    found: dict[tuple[str, str], tuple[int, int]] = {}
    inside = False
    for row in rows:
        if tuple(row[:10]) == HEADER:
            inside = True
            continue
        if not inside or row[1] is None or row[5] is None:
            continue
        # The table writes a workplace's state with three digits.
        key = (f"{row[0]}{row[1]}", f"{str(row[4])[-2:]}{row[5]}")
        workers, margin = int(row[8]), int(row[9])
        if key in found or workers < 0 or margin < 0 or len(key[0]) != 5 or len(key[1]) != 5:
            raise ReferenceBuildError(f"county_commuting_row: {key}")
        if workers > 0:
            found[key] = (workers, margin)
    if not inside:
        raise ReferenceBuildError("county_commuting_header")
    return found


def join(
    survey: dict[tuple[str, str], tuple[int, int]],
    payroll: dict[tuple[str, str], tuple[int, int]],
    known: set[str],
) -> list[Pair]:
    """The pairs of the game's own counties, in order. `payroll` holds each pair's jobs and those of
    them in the highest pay band."""
    pairs = []
    for (home, work), (workers, margin) in sorted(survey.items()):
        if home not in known or work not in known:
            continue
        jobs, top = payroll.get((home, work), (0, 0))
        if not 0 <= top <= jobs:
            raise ReferenceBuildError(f"county_commuting_band: {home}/{work}")
        percent = None if jobs == 0 else (200 * top + jobs) // (2 * jobs)
        pairs.append(Pair(home, work, workers, margin, percent))
    return pairs


def read_survey(table: Path) -> dict[tuple[str, str], tuple[int, int]]:
    import openpyxl  # noqa: PLC0415

    book = openpyxl.load_workbook(table, read_only=True)
    return survey_pairs(book.worksheets[0].iter_rows(values_only=True))


def payroll_files(folder: Path) -> list[Path]:
    """One year of each state's two files: jobs of its own residents and of people from elsewhere."""
    files = sorted(folder.glob("??_od_*_JT00_*.csv.gz"))
    kinds = {(path.name[:2], path.name.split("_")[2]) for path in files}
    if len(files) != len(kinds) or len(kinds) != 102:
        raise ReferenceBuildError(f"county_commuting_payroll_files: {len(files)}")
    return files


def read_payroll(folder: Path) -> dict[tuple[str, str], tuple[int, int]]:
    """Jobs between each pair of counties, and those of them in the highest pay band.

    Connecticut's old counties are read block by block into the planning regions that took their
    place, by the bureau's own crosswalk.
    """
    import pandas as pd  # noqa: PLC0415

    regions = pd.read_csv(
        folder / "ct_xwalk.csv.gz", usecols=["tabblk2020", "cty"], dtype=str
    ).set_index("tabblk2020")["cty"]
    total = None
    for path in payroll_files(folder):
        rows = pd.read_csv(
            path,
            usecols=["w_geocode", "h_geocode", "S000", "SE03"],
            dtype={"w_geocode": str, "h_geocode": str},
        )
        for side in ("h", "w"):
            block = rows[f"{side}_geocode"]
            county = block.str[:5]
            in_connecticut = county.str[:2] == CONNECTICUT
            county = county.where(~in_connecticut, block.map(regions))
            rows[side] = county
        part = rows.groupby(["h", "w"])[["S000", "SE03"]].sum()
        total = part if total is None else total.add(part, fill_value=0)
    if total is None:
        raise ReferenceBuildError("county_commuting_payroll_empty")
    return {(str(h), str(w)): (int(jobs), int(top)) for (h, w), jobs, top in total.itertuples()}


def national_counties() -> set[str]:
    """The game's own counties."""
    with gzip.open(COUNTIES, "rt", encoding="utf-8", newline="") as handle:
        reader = csv.reader(handle)
        at = next(reader).index("county_geoid")
        return {line[at] for line in reader}


def csv_bytes(pairs: list[Pair]) -> bytes:
    text = io.StringIO()
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(COLUMNS)
    for pair in pairs:
        percent = "" if pair.top_band_percent is None else pair.top_band_percent
        writer.writerow((pair.home, pair.work, pair.workers, pair.margin, percent))
    packed = io.BytesIO()
    with gzip.GzipFile(filename="", mode="wb", fileobj=packed, compresslevel=9, mtime=0) as out:
        out.write(text.getvalue().encode("ascii"))
    return packed.getvalue()


def build(survey: Path, payroll: Path, artifact_out: Path, metadata_out: Path) -> dict[str, Any]:
    files = payroll_files(payroll)
    crosswalk = payroll / "ct_xwalk.csv.gz"
    ensure_output_paths((artifact_out, metadata_out), (survey, *files, crosswalk, COUNTIES))
    known = national_counties()
    every = read_survey(survey)
    pairs = join(every, read_payroll(payroll), known)
    homes = {pair.home for pair in pairs}
    if homes != known:
        raise ReferenceBuildError(f"county_commuting_homes: {sorted(known - homes)[:5]}")
    artifact_out.write_bytes(csv_bytes(pairs))
    workers = sum(pair.workers for pair in pairs)
    metadata = {
        "contract": "CountyCommutingReference2020V1",
        "issue": "PER-405",
        "artifact": {
            "path": provenance_path(artifact_out),
            "format": "csv.gz",
            "columns": list(COLUMNS),
            "rows": len(pairs),
            "bytes": artifact_out.stat().st_size,
            "sha256": sha256(artifact_out),
        },
        "coverage": {
            "home_counties": len(homes),
            "workers": workers,
            "workers_outside_their_county": sum(p.workers for p in pairs if p.home != p.work),
            "workers_outside_their_state": sum(
                p.workers for p in pairs if p.home[:2] != p.work[:2]
            ),
            "workers_with_a_workplace_outside_the_game_s_counties": sum(
                n for (home, _), (n, _) in every.items() if home in known
            )
            - workers,
            "pairs_the_payroll_record_does_not_have": sum(
                p.top_band_percent is None for p in pairs
            ),
        },
        "evidence_class": {
            "workers": "Observed",
            "margin": "Observed: the bureau's margin of error at 90 percent",
            "top_band_percent": "Derived: jobs above $3,333 a month out of all of the pair's jobs",
        },
        "inputs": {
            "survey": {
                "name": "American Community Survey, 2016 to 2020, county to county commuting flows",
                "url": SURVEY_URL,
                "sha256": sha256(survey),
            },
            "payroll": {
                "name": "LEHD Origin-Destination Employment Statistics, version 8, all jobs",
                "url": PAYROLL_URL,
                "files": {path.name: sha256(path) for path in (*files, crosswalk)},
            },
        },
        "license": "United States Census Bureau: United States government work, public domain",
        "native_readers": ["babylon-persistence::national_commuting"],
        "regeneration": (
            "UV_PROJECT_ENVIRONMENT=.venv mise exec -- uv run --frozen python "
            "tools/make_county_commuting_reference.py <table1.xlsx> <folder of the payroll files>"
        ),
    }
    metadata_out.write_text(json.dumps(metadata, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return metadata


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("survey", type=Path)
    parser.add_argument("payroll", type=Path)
    parser.add_argument("--artifact-out", type=Path, default=ARTIFACT_OUT)
    parser.add_argument("--metadata-out", type=Path, default=METADATA_OUT)
    args = parser.parse_args()
    metadata = build(args.survey, args.payroll, args.artifact_out, args.metadata_out)
    print(json.dumps({**metadata["artifact"], **metadata["coverage"]}, indent=1))  # noqa: T201


if __name__ == "__main__":
    main()
