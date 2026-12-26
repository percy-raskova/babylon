"""Verify PER-388/PER-393 trial evidence and compare independent national campaigns."""

from __future__ import annotations

import csv
import json
import sys
from fractions import Fraction
from itertools import product
from pathlib import Path


def require(condition: bool, reason: str) -> None:
    if not condition:
        raise ValueError(reason)


def ppm(numerator: int, denominator: int) -> int | None:
    return int(Fraction(numerator * 1_000_000, denominator)) if denominator else None


def observations(file: Path, machines: bool, credit: bool, periods: int) -> list[dict]:
    text = file.read_text(encoding="utf-8")
    tag = f"machines: {str(machines).lower()}, credit: {str(credit).lower()}"
    require("test result: ok. 1 passed;" in text, f"{file} did not run one passing trial")
    require(
        "session=adjusted/national-tick seed=319" in text,
        f"{file} has a different start",
    )
    require(
        f"PER388 qualified Arm {{ {tag} }} periods={periods}" in text,
        f"{file} failed to finish",
    )
    rows = [
        json.loads(line.partition("PER388 row ")[2])
        for line in text.splitlines()
        if "PER388 row " in line
    ]
    require(len(rows) == periods, f"{file} has {len(rows)} closes")
    debt = 0
    for n, row in enumerate(rows, 1):
        label = f"{file} period {n}"
        require(row["arm"] == {"machines": machines, "credit": credit}, f"{label} wrong arm")
        require(row["period"] == n, f"{label} missing or repeated close")
        require(len(row["receipt_digest"]) == 32, f"{label} receipt digest")
        require(
            row["cash_and_reserves"] == rows[0]["cash_and_reserves"],
            f"{label} money moved",
        )
        bills = row["bills"]
        flow = bills["flow"]
        require(bills["opening"] == debt, f"{label} broken debt chain")
        debt += (
            flow["drawn"]
            - flow["returned"]
            - flow["paid"]
            - flow["cancelled"]
            - flow["written_off"]
        )
        require(debt == bills["closing"] >= 0, f"{label} principal failed to reconcile")
        require(
            credit or (not bills["pairs"] and not any(flow.values())),
            f"{label} credit is off",
        )
        eq = row["machinery"]
        require(
            machines or (not eq["pending"] and not eq["steps"]),
            f"{label} machines are off",
        )
        h = row["hours"]
        surplus = h["living"] - h["variable"]
        require(h["surplus"] == surplus, f"{label} surplus")
        ratios = {
            "capital_per_labor_ppm": (h["capital"], h["living"]),
            "organic_composition_ppm": (h["constant"], h["variable"]),
            "profit_on_capital_ppm": (surplus, h["capital"] + h["variable"]),
            "profit_on_cost_ppm": (surplus, h["constant"] + h["variable"]),
        }
        for key, pair in ratios.items():
            require(ppm(*pair) == h[key], f"{label} {key}")
    require(
        any(row["machinery"]["steps"] for row in rows) == machines,
        f"{file} mechanization inactive",
    )
    require(
        any(row["bills"]["flow"]["drawn"] for row in rows) == credit,
        f"{file} no bill draws",
    )
    require(
        any(row["bills"]["flow"]["paid"] + row["bills"]["flow"]["cancelled"] for row in rows)
        == credit,
        f"{file} no next-period settlements",
    )
    return rows


def slope(rows: list[dict]) -> str:
    points = [
        (r["period"], r["hours"]["profit_on_capital_ppm"])
        for r in rows
        if r["hours"]["profit_on_capital_ppm"] is not None
    ]
    n = len(points)
    if n < 2:
        return "n/a"
    x = sum(i for i, _ in points)
    y = sum(j for _, j in points)
    fit = Fraction(
        n * sum(i * j for i, j in points) - x * y,
        n * sum(i * i for i, _ in points) - x * x,
    )
    return f"{float(fit):.3f}"


def compare(directory: Path, periods: int) -> None:
    require(175 <= periods <= 260, "a short run cannot qualify")
    arms = {
        (m, c): observations(
            directory / f"arm-{str(m).lower()}-{str(c).lower()}.log", m, c, periods
        )
        for m, c in product((False, True), repeat=2)
    }
    require(
        len({rows[0]["cash_and_reserves"] for rows in arms.values()}) == 1,
        "opening cash differs",
    )
    with Path("trial.csv").open("w", encoding="utf-8", newline="") as stream:
        writer = None
        for rows in arms.values():
            for row in rows:
                flat = {k: v for k, v in row.items() if not isinstance(v, dict)}
                flat["receipt_digest"] = bytes(row["receipt_digest"]).hex()
                for key in ("arm", "machinery", "hours", "bills"):
                    flat.update({k: v for k, v in row[key].items() if not isinstance(v, dict)})
                flat.update(row["bills"]["flow"])
                if writer is None:
                    writer = csv.DictWriter(stream, fieldnames=list(flat))
                    writer.writeheader()
                writer.writerow(flat)
    print("### National campaign comparison")
    print(
        "\nAll arms use adjusted/national-tick, seed 319. Money is in microdollars. "
        "The reported rates use producing sites worldwide. Employment counts county residents after moves."
    )
    print(
        "\n| Machines | Bills | Jobs at 52 | Jobs at 174 | Final jobs | Jobs low (turn) | Steps | "
        "Units installed | Final K/L (ppm) | Final profit (ppm) | Profit slope (ppm/turn) | Peak KiB |"
    )
    print("|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for (m, c), rows in arms.items():
        end = rows[-1]
        low = min(rows, key=lambda r: r["jobs"])
        installed = sum(r["machinery"]["units_installed"] for r in rows)
        peak = max((r["peak_kib"] for r in rows if r["peak_kib"] is not None), default="n/a")
        print(
            f"| {m} | {c} | {rows[51]['jobs']} | {rows[173]['jobs']} | {end['jobs']} | "
            f"{low['jobs']} ({low['period']}) | {end['machinery']['steps']} | {installed} | "
            f"{end['hours']['capital_per_labor_ppm']} | {end['hours']['profit_on_capital_ppm']} | "
            f"{slope(rows)} | {peak} |"
        )
    print(
        "\n| Machines | Period | Jobs with bills minus jobs without | Drawn | Paid | Cancelled | Written off | Outstanding |"
    )
    print("|---|---:|---:|---:|---:|---:|---:|---:|")
    for m in (False, True):
        for n in (52, 174, periods):
            rows = arms[m, True][:n]
            delta = rows[-1]["jobs"] - arms[m, False][n - 1]["jobs"]
            sums = [
                sum(r["bills"]["flow"][k] for r in rows)
                for k in ("drawn", "paid", "cancelled", "written_off")
            ]
            print(
                f"| {m} | {n} | {delta:+} | "
                + " | ".join(map(str, sums))
                + f" | {rows[-1]['bills']['closing']} |"
            )
    print(
        "\nBill flows are cumulative. Reciprocal cancellations retire both principals. "
        "Profit slopes describe the observations. Runtime and memory cover material replay and labor accounting only."
    )


if __name__ == "__main__":
    compare(Path(sys.argv[1]), int(sys.argv[2]))
