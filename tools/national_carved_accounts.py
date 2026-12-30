#!/usr/bin/env python3
"""The twelve-trade accounts of 2024 with a trade of one material taken out (the land and raw materials
design, approved 24 December 2026).

Exact: every figure is an integer of thousands of dollars or a fraction, and each rounding says its rule.
What a carved trade sells, buys and earns comes out of the wider trades it was counted in, so the totals
of the country's accounts and of every other trade's purchases stay as the Bureau of Economic Analysis
publishes them.
"""

from __future__ import annotations

import argparse
import csv
import gzip
import io
import json
import math
from collections import defaultdict
from collections.abc import Mapping
from fractions import Fraction
from pathlib import Path
from typing import Any, Final

import make_national_trade_accounts as accounts
import make_national_trade_pay as pay
import national_carved_industries as v3
from make_national_cohort_reference import pinned_input
from make_national_county_reference import (
    ROOT,
    ReferenceBuildError,
    ensure_output_paths,
    provenance_path,
    sha256,
)

CARVING: Final = ROOT / "contracts/national_carved_accounts_v1.json"
ARTIFACT_OUT: Final = (
    ROOT / "src/babylon/data/reference/economy/national_carved_accounts_2024.csv.gz"
)
METADATA_OUT: Final = ARTIFACT_OUT.with_name("national_carved_accounts_2024.metadata.json")
BLOCKS: Final = ("use", "supply", "industry", "jobs")
BASIS: Final = 10_000

Table = dict[tuple[str, str, str], int]


def half_up(value: Fraction) -> int:
    """To the nearest whole number, a half going up."""
    return math.floor(value + Fraction(1, 2))


def scale_to_2024(entry: Mapping[str, Any]) -> Fraction:
    """2024 dollars for a 2017 dollar of the material: the price and the tonnage used, each 2024 over 2017."""
    price, tons = entry["price_cents_per_pound"], entry["apparent_consumption_kilotons"]
    return (
        Fraction(price["2024"])
        / Fraction(price["2017"])
        * Fraction(tons["2024"])
        / Fraction(tons["2017"])
    )


def quantities(entry: Mapping[str, Any]) -> tuple[int, int, int]:
    """Sales at home, imports and exports of the material in 2024, USD thousands, beyond its makers' own trade
    with one another. A material whose tonnage is surveyed is read net of exports by its import reliance. One
    whose trade is only known in dollars has each flow of 2017 carried forward by that flow's own growth, and
    its exports stand apart. Rounding rule: imports and exports half up, home output the rest."""
    if "net_import_reliance_bps" in entry:
        total = sum(entry["sales_2017_usd_millions"].values()) * 1000
        sales = half_up(total * scale_to_2024(entry))
        return sales, half_up(Fraction(sales * entry["net_import_reliance_bps"], BASIS)), 0
    inside = sum(m["bought_inside"] for m in entry["makers"].values())
    abroad = sum(m["bought_inside_from_abroad"] for m in entry["makers"].values())
    flows = entry["trade_2017_usd_millions"]
    outside = {
        "output": flows["output"] - inside + abroad,
        "imports": flows["imports"] - abroad,
        "exports": flows["exports"],
    }
    grown = {
        name: half_up(
            Fraction(value * 1000 * entry["growth_usd_millions"][name]["2024"], entry["growth_usd_millions"][name]["2017"])
        )
        for name, value in outside.items()
    }
    return (
        grown["output"] + grown["imports"] - grown["exports"],
        grown["imports"],
        grown["exports"],
    )


def outside_output(entry: Mapping[str, Any]) -> int:
    """What the material's makers sold beyond one another in 2017, USD millions."""
    makers = entry["makers"].values()
    return sum(
        m["output"] - m["bought_inside"] + m["bought_inside_from_abroad"] for m in makers
    )


def _move(table: Table, key: tuple[str, str, str], to: tuple[str, str, str], value: int) -> None:
    if value < 0 or table[key] < value:
        raise ReferenceBuildError(f"carved_accounts: {'/'.join(key)}")
    table[key] -= value
    table[to] = table.get(to, 0) + value


def carve(table: Table, trade: str, entry: Mapping[str, Any], jobs: Mapping[str, tuple[int, int]]) -> None:
    """Takes `trade` out of the accounts in place. `jobs` is each wider trade's part of its jobs and payroll."""
    sales, imports, exports = quantities(entry)
    output = sales + exports - imports
    wider = {m["from"] for code, m in entry["makers"].items() if code == entry["sold_code"]}.pop()
    supply = {
        name: table[("supply", wider, name)]
        for name in ("commodity_output", "imports", "total_supply")
    }
    # The wider trade's sales carry its trade and transport margins: they leave with the goods.
    margin = Fraction(supply["total_supply"], supply["commodity_output"] + supply["imports"])
    for column in {key[2] for key in table if key[0] == "use"}:
        table.setdefault(("use", trade, column), 0)
    for name in {key[2] for key in table if key[0] == "supply"}:
        table.setdefault(("supply", trade, name), 0)
    buyers = entry["buyers"]
    weights = entry.get("buyer_weights") or {b: entry["sales_2017_usd_millions"][b] for b in buyers}
    supplied = half_up((sales + exports) * margin)
    table[("supply", trade, "total_supply")] = supplied
    table[("supply", wider, "total_supply")] -= supplied
    sent = half_up(exports * margin)
    _move(table, ("use", wider, "exports"), ("use", trade, "exports"), sent)
    home = supplied - sent
    left = home
    for at, buyer in enumerate(buyers):
        # Rounding rule: down, the last buyer takes what is left.
        part = left if at == len(buyers) - 1 else home * weights[buyer] // sum(weights.values())
        _move(table, ("use", wider, buyer), ("use", trade, buyer), part)
        left -= part
    for name, value in (("commodity_output", output), ("imports", imports)):
        _move(table, ("supply", wider, name), ("supply", trade, name), value)
    for name in ("trade_margins", "transport_margins", "import_duties", "product_taxes", "product_subsidies"):
        # The rest of the gap between sales and total supply, in the wider trade's own proportions, half up.
        share = Fraction(sales + exports, supply["commodity_output"] + supply["imports"])
        value = half_up(table[("supply", wider, name)] * share)
        table[("supply", wider, name)] -= value
        table[("supply", trade, name)] = value
    made = Fraction(output, outside_output(entry) * 1000)
    for product in {key[1] for key in table if key[0] == "use"}:
        table.setdefault(("use", product, trade), 0)
    for name in {key[2] for key in table if key[0] == "industry"}:
        table.setdefault(("industry", trade, name), 0)
    for maker in entry["makers"].values():
        for product, value in maker["inputs"].items():
            _move(
                table,
                ("use", product, maker["from"]),
                ("use", product, trade),
                half_up(value * 1000 * made),
            )
        _move(
            table,
            ("industry", maker["from"], "gross_operating_surplus"),
            ("industry", trade, "gross_operating_surplus"),
            half_up(maker["gross_operating_surplus"] * 1000 * made),
        )
    for source, (persons, payroll) in jobs.items():
        _move(table, ("jobs", source, "jobs"), ("jobs", trade, "jobs"), persons)
        _move(
            table,
            ("jobs", source, "annual_payroll_usd"),
            ("jobs", trade, "annual_payroll_usd"),
            payroll,
        )
    for name in ("jobs_public", "annual_payroll_public_usd"):
        table.setdefault(("jobs", trade, name), 0)


def carved_jobs() -> dict[str, dict[str, tuple[int, int]]]:
    """Each carved trade's jobs and payroll by the wider trade they were counted in: the published and
    placed jobs of its codes over every county, as the pay table counts them."""
    rows, mapping = v3.read_basis_v3()
    leaves: dict[tuple[str, str], list[Any]] = defaultdict(list)
    parents: dict[tuple[str, str], dict[str, Any]] = defaultdict(dict)
    for row in rows:
        if row.row_role == "county_leaf":
            leaves[(row.area_fips, row.ownership_code)].append(row)
        elif row.row_role == "county_parent":
            parents[(row.area_fips, row.ownership_code)][row.naics_code] = row
    totals: dict[str, dict[str, list[int]]] = defaultdict(lambda: defaultdict(lambda: [0, 0]))
    for key, members in leaves.items():
        members.sort(key=lambda row: row.naics_code)
        placed = pay.place_withheld(members, parents.get(key, {}))
        for row in members:
            if row.naics_code not in mapping.carved:
                continue
            trade = mapping.function_for(row.naics_code) or ""
            source = mapping.function_for(mapping.carved[row.naics_code]) or ""
            jobs, payroll = placed.get(
                row.naics_code, (row.annual_avg_jobs or 0, row.annual_payroll_usd or 0)
            )
            totals[trade][source][0] += jobs
            totals[trade][source][1] += payroll
    return {
        trade: {source: (pair[0], pair[1]) for source, pair in sorted(by.items())}
        for trade, by in sorted(totals.items())
    }


def build(
    *, artifact_out: Path = ARTIFACT_OUT, metadata_out: Path = METADATA_OUT
) -> dict[str, Any]:
    ensure_output_paths((artifact_out, metadata_out), (CARVING, accounts.ARTIFACT_OUT))
    document = json.loads(CARVING.read_bytes())
    table: Table = {}
    units: dict[tuple[str, str], str] = {}
    with gzip.open(accounts.ARTIFACT_OUT, "rt", encoding="utf-8", newline="") as handle:
        reader = csv.reader(handle)
        header = next(reader)
        for block, row, column, unit, value in reader:
            if block in BLOCKS:
                table[(block, row, column)] = int(value)
                units[(block, column)] = unit
    before = {block: sum(v for k, v in table.items() if k[0] == block) for block in BLOCKS}
    jobs = carved_jobs()
    if set(jobs) != set(document["carved"]):
        raise ReferenceBuildError("carved_accounts: trades")
    for trade, entry in document["carved"].items():
        carve(table, trade, entry, jobs[trade])
        units[("use", trade)] = "usd_thousands"
    if {b: sum(v for k, v in table.items() if k[0] == b) for b in BLOCKS} != before:
        raise ReferenceBuildError("carved_accounts: totals")
    text = io.StringIO(newline="")
    writer = csv.writer(text, lineterminator="\n")
    writer.writerow(header)
    for (block, row, column), value in sorted(
        table.items(), key=lambda item: (BLOCKS.index(item[0][0]), item[0])
    ):
        writer.writerow((block, row, column, units[(block, column)], value))
    encoded = text.getvalue().encode("ascii")
    with (
        artifact_out.open("wb") as raw,
        gzip.GzipFile(filename="", mode="wb", fileobj=raw, mtime=0, compresslevel=9) as packed,
    ):
        packed.write(encoded)
    metadata = {
        "contract": "NationalCarvedAccounts2024V1",
        "issue": "PER-405",
        "evidence_class": "Derived",
        "artifact": {
            "path": provenance_path(artifact_out),
            "sha256": sha256(artifact_out),
            "bytes": artifact_out.stat().st_size,
            "rows": len(table),
        },
        "regeneration": "python tools/national_carved_accounts.py",
        "sources": {
            "accounts": pinned_input(accounts.ARTIFACT_OUT, accounts.METADATA_OUT),
            "carved_industries": pinned_input(v3.ARTIFACT_OUT, v3.METADATA_OUT),
            "carving": {"path": provenance_path(CARVING), "sha256": sha256(CARVING)},
        },
        "carved_jobs": {
            trade: {source: {"jobs": pair[0], "payroll_usd": pair[1]} for source, pair in by.items()}
            for trade, by in jobs.items()
        },
        "semantics": {
            "blocks": "use, supply, industry and jobs of the twelve-trade accounts, with each carved trade as a row and a column of its own. The make and split blocks are left out: the opening reads neither.",
            "totals": "Every block adds up to what it did before the carving. What a carved trade sells leaves its wider trade's row with the wider trade's own margins; what it buys leaves the wider trade's column.",
        },
    }
    metadata_out.write_text(json.dumps(metadata, indent=2, sort_keys=True) + "\n")
    return metadata


def main() -> None:
    argparse.ArgumentParser(description=__doc__).parse_args()
    print(json.dumps(build()["carved_jobs"], sort_keys=True))


if __name__ == "__main__":
    main()
