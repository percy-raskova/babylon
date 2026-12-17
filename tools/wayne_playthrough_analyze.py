"""Summarize a Wayne play-through record (JSON lines from wayne_playthrough_tests.rs).

usage: python3 -I analyze.py RECORD.jsonl [...]
"""

import json
import sys
from collections import Counter, defaultdict


def load(path):
    rows = [json.loads(line) for line in open(path) if line.strip()]
    opening = next(r for r in rows if r["kind"] == "opening")
    periods = [r for r in rows if r["kind"] == "period"]
    final = next((r for r in rows if r["kind"] == "final"), None)
    return opening, periods, final


def criteria(series):
    """series: [(period, at_work)] with the opening first. ADR343 criterion 2 and 3 as crit.py reads them."""
    ps = [p for p, _ in series]
    w = [x for _, x in series]
    turns = [((w[i] - w[i - 1]) / w[i - 1], ps[i]) for i in range(1, len(w))]
    turn = min(turns)
    yr = (
        min(((w[i + 13] - w[i]) / w[i], ps[i], ps[i + 13]) for i in range(len(w) - 13))
        if len(w) > 13
        else None
    )
    f26 = min(w[:27]) / w[0] - 1  # the opening and the first 26 closes
    falls = []
    i = 0
    while i < len(w) - 1:
        while i < len(w) - 1 and w[i + 1] >= w[i]:
            i += 1
        peak = i
        while i < len(w) - 1 and w[i + 1] <= w[i]:
            i += 1
        trough = i
        drop = (w[trough] - w[peak]) / w[peak]
        if drop <= -0.01:
            j = trough
            while j < len(w) - 1 and w[j + 1] >= w[j]:
                j += 1
            back = (w[j] - w[trough]) / (w[peak] - w[trough])
            falls.append((ps[peak], ps[trough], ps[j], drop * 100, back * 100))
    return turn, yr, f26, falls, w


def money(m):
    return None if m is None else int(m) / 1e6


def main(path):
    opening, periods, final = load(path)
    name = opening["session"]
    print(
        f"# {name} ({opening['line']})  founded {opening['founded_s']:.0f}s, org cash ${money(opening['organization_cash']):.2f}"
    )
    # Receipts: every receipt any snapshot showed, by period.
    receipts = {}
    snaps = [r["snapshot"]["view"] for r in periods] + (
        [final["snapshot"]["view"]] if final else []
    )
    for view in snaps:
        for rec in view.get("receipts", []):
            receipts[bytes(rec["receipt_id"]).hex()] = rec
    outcome_by_period = defaultdict(list)
    for rec in receipts.values():
        outcome_by_period[rec["period"]].append(rec["outcome"])
    # Per-period lines.
    offered = defaultdict(Counter)
    print(
        "p | choice | why | outcome | cash open->close | dues/strike pay (closed) | readiness w/n | call | held nodes | detained/cold | PD nodes used | counties at work | Wayne | workplace | adv s"
    )
    for r in periods:
        v = r["snapshot"]["view"]
        p = r["period"]
        for pv in r["previews"]:
            offered[pv["label"]][pv.get("refusal") or pv.get("error") or "OPEN"] += 1
        choice = r["choice"] if isinstance(r["choice"], str) else next(iter(r["choice"]))
        if r.get("choice_slug"):
            choice += ":" + r["choice_slug"]
        elif isinstance(r["choice"], dict):
            choice += json.dumps(next(iter(r["choice"].values())))
        fund = (v.get("strike") or {}).get("fund") or {}
        closed = fund.get("closed") or {}
        ag = v.get("agitation") or {}
        call = (v.get("strike") or {}).get("call")
        held = [h["node"] for h in (v.get("doctrine") or {}).get("held", [])]
        meet = v.get("meeting") or {}
        det = [
            (d["member"], d["from_period"], d["periods"], d.get("answer"))
            for d in meet.get("detentions", [])
        ]
        cold = len(meet.get("cold", []))
        used = [u.get("node") for u in v.get("state_nodes_used", [])]
        pc = r["people_close"]
        print(
            f"{p} | {choice} | {r['why']} | {','.join(outcome_by_period.get(p + 1, ['?']))} | "
            f"{money(r['organization_cash_open']):.2f}->{money(r['organization_cash_close']):.2f} | "
            f"{money(int(closed.get('dues_micros', 0))):.2f}/{money(int(closed.get('strike_pay_micros', 0))):.2f} | "
            f"{ag.get('workplace_readiness')}/{ag.get('neighbourhood_readiness')} | {call} | {','.join(held)} | "
            f"{det}/{cold} | {used} | {pc['counties']:.0f} | {pc['wayne_residents']:.0f} | {pc['organizer_workplace']:.0f} | "
            f"{r['seconds']['advance']:.0f}"
            + ("" if "tick" in r["committed"] else f" COMMIT ERROR {r['committed']}")
            + ("" if "resolves" in r["submitted"] else f" SUBMIT ERROR {r['submitted']}")
        )
    print("\n## Offers over all periods (label: state -> periods)")
    for label in sorted(offered):
        print(f"- {label}: " + ", ".join(f"{k} {n}" for k, n in offered[label].most_common()))
    print("\n## Choices")
    for k, n in Counter(
        (
            r["choice_slug"]
            or (r["choice"] if isinstance(r["choice"], str) else next(iter(r["choice"])))
        )
        for r in periods
    ).most_common():
        print(f"- {k}: {n}")
    print("\n## Outcomes of the player's receipts")
    for k, n in Counter(o for outs in outcome_by_period.values() for o in outs).most_common():
        print(f"- {k}: {n}")
    # Money conservation and criteria.
    totals = [opening.get("money")] + [r.get("money_close") for r in periods]
    distinct = {t for t in totals if t is not None}
    print(
        f"\n## Criterion 1: {len(periods)} turns committed; total money distinct values: {len(distinct)} ({'conserved' if len(distinct) == 1 else 'CHANGED'})"
    )
    series = [(0, opening["people"]["counties"])] + [
        (r["period"] + 1, r["people_close"]["counties"]) for r in periods
    ]
    if len(series) > 14:
        turn, yr, f26, falls, w = criteria(series)
        print(
            f"## Criterion 2 (counties' members at work, graph after each close): worst turn {turn[0] * 100:.2f}% (p{turn[1]}); "
            f"worst 13 {yr[0] * 100:.2f}% (p{yr[1]}-p{yr[2]}); first 26 low {f26 * 100:.2f}%; end {w[-1] / 1e6:.1f}M vs open {w[0] / 1e6:.1f}M ({(w[-1] / w[0] - 1) * 100:.1f}%)"
        )
        ok = turn[0] >= -0.06 and yr[0] >= -0.15 and f26 >= -0.15
        print(f"   pass: {ok}")
        print("## Criterion 3 falls (peak->trough, back to, recovered):")
        for f in falls:
            print(f"   fall p{f[0]}->p{f[1]} {f[3]:.1f}%, back to p{f[2]}: {f[4]:.0f}% recovered")
        print(f"   pass (some fall >=1% recovers at least partly): {any(f[4] > 0 for f in falls)}")
        turn, yr, f26, falls, w = criteria(series[1:])
        print(
            f"## Criterion 2 as crit.py reads it (closes only, p1 close the base): worst turn {turn[0] * 100:.2f}% (p{turn[1]}); "
            f"worst 13 {yr[0] * 100:.2f}% (p{yr[1]}-p{yr[2]}); first 26 low {(min(w[:26]) / w[0] - 1) * 100:.2f}%; "
            f"pass: {turn[0] >= -0.06 and yr[0] >= -0.15 and min(w[:26]) / w[0] - 1 >= -0.15}"
        )
    wa = [(0, opening["people"]["wayne_residents"])] + [
        (r["period"] + 1, r["people_close"]["wayne_residents"]) for r in periods
    ]
    if len(wa) > 14:
        turn, yr, f26, falls, w = criteria(wa)
        print(
            f"## Wayne residents at work: worst turn {turn[0] * 100:.2f}% (p{turn[1]}); worst 13 {yr[0] * 100:.2f}%; first 26 low {f26 * 100:.2f}%; end {w[-1]:.0f} vs open {w[0]:.0f}"
        )
    ab = [(0, opening["people"]["abroad"])] + [
        (r["period"] + 1, r["people_close"]["abroad"]) for r in periods
    ]
    print(
        f"## Abroad at work: open {ab[0][1] / 1e6:.0f}M, low {min(x for _, x in ab) / 1e6:.0f}M, end {ab[-1][1] / 1e6:.0f}M"
    )
    secs = [r["seconds"]["turn"] for r in periods]
    if secs:
        print(
            f"## Wall time per turn: mean {sum(secs) / len(secs):.1f}s, min {min(secs):.1f}s, max {max(secs):.1f}s; total {sum(secs) / 60:.1f} min"
        )
    if final:
        fv = final["snapshot"]["view"]
        print(
            f"## Final: cash ${money(final['organization_cash']):.2f}; held {[h['node'] for h in (fv.get('doctrine') or {}).get('held', [])]}; PD used {fv.get('state_nodes_used')}"
        )
        print("   City PD:", final["city_pd"]["state_tree"][:400])
        print("   detention:", final["city_pd"]["detention"][:600])


if __name__ == "__main__":
    for path in sys.argv[1:]:
        main(path)
        print()
