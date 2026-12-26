"""Reject unpaired 85-period runs and report each policy's observed effects."""

from pathlib import Path
import re
import sys


STAGES = ("control", "debt", "hours", "returns")
FIELDS = """period creditors service_due service_paid grant asked funded shift
grant_hours force_hours full_hours county_cash county_debt county_providers
county_returned county_received jobs reserve public_jobs empty empty_wayne
empty_federal empty_state empty_local short short_wayne unfunded federal state
fund_paid fund_cash support providers public_cash debt sold interest repaid
conserved""".split()


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read(stage, path, sha):
    lines = path.read_text().splitlines()
    require(lines[0] == f"CITY85_SHA stage={stage} sha={sha}", f"{stage} wrong head")
    require(lines[-1] == f"CITY85_PASS stage={stage} turns=85", f"{stage} did not reopen")
    require(len(lines) == 88, f"{stage} expected 85 turns, opening, head and successful close")
    prefix = f"CITY85_OPEN stage={stage} hash="
    require(lines[1].startswith(prefix), f"{stage} missing initial world hash")
    opening = lines[1][len(prefix):]
    require(re.fullmatch(r"\[[0-9a-f]{2}(, [0-9a-f]{2}){31}\]", opening), "bad world hash")
    series = []
    for period, line in enumerate(lines[2:-1], 1):
        label = f"{stage} turn {period}"
        header = f"CITY85 stage={stage} "
        require(line.startswith(header), f"{label} wrong stage")
        pairs = [field.split("=") for field in line[len(header):].split()]
        require([key for key, _ in pairs] == FIELDS, f"{label} column mismatch")
        r = {key: int(amount) for key, amount in pairs}
        require(r["period"] == period, f"{label} missing or duplicated")
        require(0 <= r["service_paid"] <= r["service_due"], f"{label} county debt")
        require(0 <= r["grant"] <= r["asked"] and r["asked"] > 0, f"{label} payroll")
        require(r["creditors"] in (0, 1), f"{label} debt order")
        require(r["empty"] == r["empty_federal"] + r["empty_state"] + r["empty_local"],
                f"{label} office ownership")
        require(0 <= r["empty_wayne"] <= r["empty"] <= 958, f"{label} empty offices")
        require(0 <= r["short_wayne"] <= r["short"] <= 958, f"{label} unfunded offices")
        require(0 <= r["public_jobs"] <= r["jobs"], f"{label} Wayne employment")
        if stage != "returns":
            for key in ("federal", "state", "county_returned", "county_received"):
                require(r[key] == 0, f"{label} grant return outside trial")
        # Derive the expected hours from receipts independently of the force tree.
        full = r["full_hours"]
        money = full * r["grant"] // r["asked"]
        require(r["grant_hours"] == money, f"{label} grant-only hours")
        hours = full * min(r["funded"], r["shift"]) // max(r["shift"], 1)
        expected = min(money, hours) if stage in ("hours", "returns") else money
        require(r["force_hours"] == expected, f"{label} force hours")
        series.append(r)
    return opening, series


def first(rows, predicate):
    return next((r["period"] for r in rows if predicate(r)), "none")


def compare(folder, sha):
    require(re.fullmatch("[0-9a-f]{40}", sha), "bad commit")
    runs = {}
    openings = set()
    for stage in STAGES:
        opening, series = read(stage, folder / f"{stage}.txt", sha)
        openings.add(opening)
        runs[stage] = series
    require(len(openings) == 1, "mismatched opening worlds")
    totals = {r["conserved"] for rows in runs.values() for r in rows}
    require(len(totals) == 1, "different total cash and reserves")
    for stage in STAGES[1:3]:
        require(runs[stage][0] == runs["control"][0], f"{stage} opening payments differ")
    for key in ("fund_paid", "grant", "asked"):
        require(runs["returns"][0][key] == runs["hours"][0][key],
                f"returns displaced ordinary opening {key}")
    for key in ("federal", "state"):
        require(any(r[key] > 0 for r in runs["returns"]), f"missing {key} returns")
    print(f"Verified {sha}, seed 319, 85 aligned periods per stage. Cash in micro-units.")
    for stage, rows in runs.items():
        print(f"\n{stage}")
        print("First partial police grant with creditors first",
              first(rows, lambda r: r["creditors"] and 0 < r["grant"] < r["asked"]))
        print("First force reduction from paid hours",
              first(rows, lambda r: r["force_hours"] < r["grant_hours"]))
        print("First office with no cash", first(rows, lambda r: r["empty"] > 0))
        print("First office with unfunded labor", first(rows, lambda r: r["short"] > 0))
        for field in ("grant", "force_hours", "service_paid", "federal", "state",
                      "county_returned", "county_received", "support", "unfunded"):
            print(f"  {field} total={sum(r[field] for r in rows)}")
        for field in ("county_cash", "county_debt", "jobs", "public_jobs", "empty",
                      "empty_wayne", "short", "short_wayne", "fund_cash"):
            values = [r[field] for r in rows]
            print(f"  {field} min={min(values)} max={max(values)} final={values[-1]}")
    for earlier, later in (("control", "debt"), ("debt", "hours"),
                           ("hours", "returns"), ("control", "returns")):
        print(f"\n{later} minus {earlier}")
        for field in ("grant", "force_hours", "county_cash", "county_debt",
                      "county_providers", "jobs", "public_jobs", "empty", "short",
                      "empty_wayne", "short_wayne", "fund_cash", "support"):
            changes = [b[field] - a[field] for a, b in zip(runs[earlier], runs[later], strict=True)]
            when = next((i for i, change in enumerate(changes, 1) if change), "none")
            print(f"  {field} first_change={when} min_delta={min(changes)} "
                  f"max_delta={max(changes)} final_delta={changes[-1]}")
    print("An unchanged series does not establish that a policy was exercised.")


if __name__ == "__main__":
    compare(Path(sys.argv[1]), sys.argv[2])
