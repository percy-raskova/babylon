"""Per-period table and per-run summary of a Wayne play-through record (wayne_playthrough_tests.rs JSON lines).

usage: python3 -I summary.py RECORD.jsonl [...]
Prints, per record: a per-period table, then membership, strikes, City PD, doctrine, money, verbs, wall time,
and ADR343 criteria 1-3 (and the abroad figure for 6).
"""

import json
import sys
from collections import Counter, defaultdict


def load(path):
    rows = []
    for line in open(path):
        line = line.strip()
        if not line:
            continue
        try:
            rows.append(json.loads(line))
        except json.JSONDecodeError:
            pass  # a line cut by a kill
    opening = next(r for r in rows if r["kind"] == "opening")
    by_period = {}
    for r in rows:
        if r["kind"] == "period":
            by_period[r["period"]] = r  # a resumed period replaces the cut one
    periods = [by_period[p] for p in sorted(by_period)]
    final = next((r for r in rows if r["kind"] == "final"), None)
    resumes = [r for r in rows if r["kind"] == "resume"]
    return opening, periods, final, resumes


def m(x):
    return None if x is None else int(x) / 1e6


def criteria(series):
    ps = [p for p, _ in series]
    w = [x for _, x in series]
    turns = [((w[i] - w[i - 1]) / w[i - 1], ps[i]) for i in range(1, len(w))]
    turn = min(turns)
    yr = (
        min(((w[i + 13] - w[i]) / w[i], ps[i], ps[i + 13]) for i in range(len(w) - 13))
        if len(w) > 13
        else (0, 0, 0)
    )
    f26 = min(w[:27]) / w[0] - 1
    falls = []
    i = 0
    while i < len(w) - 1:
        while i < len(w) - 1 and w[i + 1] >= w[i]:
            i += 1
        peak = i
        while i < len(w) - 1 and w[i + 1] <= w[i]:
            i += 1
        trough = i
        if w[peak] == 0:
            break
        drop = (w[trough] - w[peak]) / w[peak]
        if drop <= -0.01:
            j = trough
            while j < len(w) - 1 and w[j + 1] >= w[j]:
                j += 1
            back = (w[j] - w[trough]) / (w[peak] - w[trough])
            falls.append((ps[peak], ps[trough], ps[j], drop * 100, back * 100))
    return turn, yr, f26, falls, w


def choice_name(r):
    c = r["choice"]
    if isinstance(c, str):
        return c
    k = next(iter(c))
    if r.get("choice_slug"):
        return f"{k}:{r['choice_slug']}"
    v = c[k]
    if k == "call_strike":
        return (
            f"call_strike({v.get('asked_steps')}{'@' + 'other' if v.get('workplace') else '@own'})"
        )
    if k in ("organize_at", "inquiry") and isinstance(v, dict):
        return k
    return k


def id_text(value):
    """An id as the record writes it: 32 bytes as a list of numbers, shown as its first 8 hex digits; text as it is."""
    if isinstance(value, list):
        return bytes(value).hex()[:8]
    return value


def detention_counts(periods):
    """How many periods each detention stood on the meeting, by member, first period, length and answer."""
    dets = Counter()
    for r in periods:
        for d in (r["snapshot"]["view"].get("meeting") or {}).get("detentions", []):
            dets[
                (id_text(d["member"]), d["from_period"], d.get("periods"), str(d.get("answer")))
            ] += 1
    return dets


def workers(rec):
    roster = (rec or {}).get("roster") or []
    return sum(x.get("households", 1) for x in roster)


def main(path):
    opening, periods, final, resumes = load(path)
    name = opening["session"]
    out = []
    p = out.append
    p(f"# {name} ({opening['line']})  record {path}")
    p(
        f"founded {opening['founded_s']:.0f}s; resumes: {len(resumes)} {[(r['completed'], round(r['founded_s'])) for r in resumes]}"
    )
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

    money0 = opening.get("money")
    p("")
    p(
        "p | choice | why | outcome(s) | org cash open->close | money exact | workers(roster rows/slices/slice hh) | call | held doctrine | PD threat [cases,known,acts13] / tree / decision / held det | counties at work | turn s"
    )
    calls = []
    members_series = []
    pd_rows = []
    money_bad = []
    for r in periods:
        v = r["snapshot"]["view"]
        per = r["period"]
        rc = r.get("recruit_close") or {}
        wk = workers(rc)
        members_series.append(
            (per + 1, wk, rc.get("members"), rc.get("slices"), rc.get("slice_households"))
        )
        call = rc.get("strike_call")
        held = [h["node"] for h in (v.get("doctrine") or {}).get("held", [])]
        pd = (r.get("city_pd_close") or {}).get("summary") or {}
        dec = (pd.get("decision") or {}).get("kind")
        tree = (pd.get("tree") or {}).get("held")
        det = (pd.get("detention") or {}).get("held") or []
        open_cases = sum(1 for c in pd.get("cases", []) if c.get("open"))
        pd_rows.append(
            (
                per + 1,
                pd.get("threat"),
                tree,
                dec,
                len(det),
                open_cases,
                len(pd.get("cases", [])),
                pd.get("recent_visits"),
            )
        )
        mc = r.get("money_close")
        exact = mc == money0
        if not exact:
            money_bad.append((per + 1, mc))
        name_c = choice_name(r)
        if name_c.startswith("call_strike"):
            calls.append((per, name_c))
        outs = ",".join(outcome_by_period.get(per + 1, ["?"]))
        err = "" if "tick" in (r.get("committed") or {}) else f" COMMIT ERROR {r.get('committed')}"
        err += (
            ""
            if "resolves" in (r.get("submitted") or {})
            else f" SUBMIT ERROR {r.get('submitted')}"
        )
        p(
            f"{per} | {name_c} | {r['why']} | {outs} | {m(r['organization_cash_open']):.2f}->{m(r['organization_cash_close']):.2f} | "
            f"{'ok' if exact else 'CHANGED'} | {wk}({rc.get('members')}/{rc.get('slices')}/{rc.get('slice_households')}) | "
            f"{(call or {}).get('asked_steps')}@{(call or {}).get('workplace') or 'own' if call else '-'} | {','.join(held)} | "
            f"{pd.get('threat')} / {tree} / {dec} / {len(det)} | {r['people_close']['counties']:.0f} | {r['seconds']['turn']:.0f}{err}"
        )

    # Membership
    p("\n## Membership (workers = sum of roster households, one worker each; ADR348)")
    changes = []
    last = None
    for per, wk, rows, sl, hh in members_series:
        key = (wk, rows, sl, hh)
        if key != last:
            changes.append(
                f"p{per}: {wk} workers ({rows} roster rows, {sl} slices, {hh} slice households)"
            )
            last = key
    p("; ".join(changes))
    if periods:
        peak = max(members_series, key=lambda x: x[1])
        p(f"peak {peak[1]} workers at p{peak[0]}; end {members_series[-1][1]}")
        rc = periods[-1].get("recruit_close") or {}
        p("final roster: " + json.dumps(rc.get("roster")))
        inv = Counter()
        for r in periods:
            for i in (r.get("recruit_close") or {}).get("decisions") or []:
                inv[json.dumps(i)[:160]] += 1
        p(f"slice decisions seen (distinct): {len(inv)}")
        for k in list(inv)[:20]:
            p(f"  {k}")

    # Strikes
    p("\n## Strike calls")
    for per, c in calls:
        p(f"  p{per}: {c}")
    strike_outs = Counter(
        o
        for outs in outcome_by_period.values()
        for o in outs
        if "strike" in o or "win" in o or "won" in o
    )
    p(f"strike-related outcomes: {dict(strike_outs)}")
    standing = [(r["period"], (r.get("recruit_close") or {}).get("strike_call")) for r in periods]
    p("call standing by period: " + ", ".join(f"p{a}:{b['asked_steps']}" for a, b in standing if b))
    contracts = [(r["period"], (r.get("recruit_close") or {}).get("contracts")) for r in periods]
    p(
        f"contracts (won agreements) end: {contracts[-1][1] if contracts else None}; first >0: {next((a for a, b in contracts if b), None)}"
    )

    # City PD
    p("\n## City PD (threat = [open cases, known members, public acts last 13])")
    lastk = None
    for per, threat, tree, dec, ndet, opn, ncases, _visits in pd_rows:
        key = (json.dumps(threat), json.dumps(tree), dec, ndet, opn, ncases)
        if key != lastk:
            p(
                f"  p{per}: threat {threat} tree {tree} decision {dec} cases {opn}/{ncases} open, detained {ndet}"
            )
            lastk = key
    vis = Counter()
    for r in periods:
        for x in ((r.get("city_pd_close") or {}).get("summary") or {}).get("recent_visits") or []:
            vis[(x["case"], x["resolve"], x["outcome"])] += 1
    p(f"  visits (case, resolve, outcome): {sorted(vis)}")
    p(f"  detentions on the meeting: {sorted(detention_counts(periods))}")
    sup = [
        (r["period"], r.get("meeting")) for r in periods if (r.get("meeting") or {}).get("support")
    ]
    p(f"  bail/support paid by the meeting order: {sup}")

    # Doctrine
    p("\n## Doctrine")
    lasth = None
    for r in periods:
        held = [h["node"] for h in (r["snapshot"]["view"].get("doctrine") or {}).get("held", [])]
        if held != lasth:
            p(f"  p{r['period']}: held {held}")
            lasth = held
    study = [
        (rec["period"], rec.get("doctrine_study"), rec["outcome"], rec.get("hours_spent"))
        for rec in receipts.values()
        if "doctrine" in rec["outcome"] or rec.get("doctrine_study")
    ]
    p(f"  doctrine receipts (period, study, outcome, hours): {sorted(study, key=lambda x: x[0])}")

    # Money
    p("\n## Money")
    p(
        f"  total money opening {money0}; periods where the total differs: {money_bad if money_bad else 'none'} ({len(periods)} periods checked)"
    )
    odd = []
    for i, r in enumerate(periods):
        d = int(r["organization_cash_close"]) - int(r["organization_cash_open"])
        nxt = snaps[i + 1] if i + 1 < len(snaps) else None
        c = ((nxt or {}).get("strike") or {}).get("fund", {}).get("closed") or {}
        dues = int(c.get("dues_micros", 0))
        pay = int(c.get("strike_pay_micros", 0))
        resid = d - dues + pay
        if resid:
            odd.append((r["period"], m(d), m(dues), m(pay), m(resid), choice_name(r)))
    p(
        f"  org cash changes not dues - strike pay (period, delta, dues, pay, residual, choice): {odd}"
    )

    # Verbs
    p("\n## Verbs: offers (label: state count) and choices")
    offered = defaultdict(Counter)
    for r in periods:
        for pv in r["previews"]:
            lab = pv["label"]
            for pre in ("investigate@", "organize-at@", "declare:", "call-strike-"):
                if lab.startswith(pre):
                    lab = pre + "*"
            offered[lab][pv.get("refusal") or pv.get("error") or "OPEN"] += 1
    for lab in sorted(offered):
        p(f"  {lab}: " + ", ".join(f"{k} {n}" for k, n in offered[lab].most_common()))
    ch = Counter(choice_name(r).split(":")[0].split("(")[0] for r in periods)
    p("  chosen: " + ", ".join(f"{k} {n}" for k, n in ch.most_common()))
    p(
        "  receipt outcomes: "
        + ", ".join(
            f"{k} {n}"
            for k, n in Counter(
                o for outs in outcome_by_period.values() for o in outs
            ).most_common()
        )
    )
    whys = Counter(r["why"] for r in periods)
    p("  why: " + "; ".join(f"{k} {n}" for k, n in whys.most_common()))

    # Criteria
    p("\n## ADR343")
    commit_err = [r["period"] for r in periods if "tick" not in (r.get("committed") or {})]
    p(
        f"  C1 plays: {len(periods)} turns committed, commit errors {commit_err}, money exact {len(periods) - len(money_bad)}/{len(periods)} -> {'PASS' if len(periods) >= 52 and not money_bad and not commit_err else 'FAIL/INCOMPLETE'}"
    )
    series = [(0, opening["people"]["counties"])] + [
        (r["period"] + 1, r["people_close"]["counties"]) for r in periods
    ]
    if len(series) > 14:
        turn, yr, f26, falls, w = criteria(series)
        ok = turn[0] >= -0.06 and yr[0] >= -0.15 and f26 >= -0.15
        p(
            f"  C2 paced (counties at work): worst turn {turn[0] * 100:.2f}% (p{turn[1]}); worst 13 {yr[0] * 100:.2f}% (p{yr[1]}-p{yr[2]}); first 26 low {f26 * 100:.2f}%; end {w[-1] / 1e6:.1f}M vs open {w[0] / 1e6:.1f}M ({(w[-1] / w[0] - 1) * 100:.1f}%) -> {'PASS' if ok else 'FAIL'}"
        )
        rec = [f for f in falls if f[4] > 0]
        p(
            "  C3 turns: falls >=1%: "
            + "; ".join(f"p{f[0]}->p{f[1]} {f[3]:.1f}% back by p{f[2]} {f[4]:.0f}%" for f in falls)
            + f" -> {'PASS' if rec else 'FAIL'}"
        )
        turn, yr, f26c, falls, w = criteria(series[1:])
        p(
            f"  C2 as crit.py (p1 close base): worst turn {turn[0] * 100:.2f}%; worst 13 {yr[0] * 100:.2f}%; first 26 low {(min(w[:26]) / w[0] - 1) * 100:.2f}% -> {'PASS' if turn[0] >= -0.06 and yr[0] >= -0.15 and min(w[:26]) / w[0] - 1 >= -0.15 else 'FAIL'}"
        )
    wa = [(0, opening["people"]["wayne_residents"])] + [
        (r["period"] + 1, r["people_close"]["wayne_residents"]) for r in periods
    ]
    if len(wa) > 14:
        turn, yr, f26, falls, w = criteria(wa)
        p(
            f"  Wayne residents at work: worst turn {turn[0] * 100:.2f}% (p{turn[1]}); worst 13 {yr[0] * 100:.2f}%; first 26 low {f26 * 100:.2f}%; end {w[-1]:.0f} vs open {w[0]:.0f}"
        )
    ab = [opening["people"]["abroad"]] + [r["people_close"]["abroad"] for r in periods]
    p(
        f"  C6 (part) abroad at work: open {ab[0] / 1e6:.0f}M, low {min(ab) / 1e6:.0f}M, end {ab[-1] / 1e6:.0f}M"
    )
    p(
        "  C4, C5: not measured by this driver (C4 needs a paired same-seed run; C5 is a god-mode reading)"
    )
    secs = [r["seconds"]["turn"] for r in periods]
    if secs:
        adv = [r["seconds"]["advance"] for r in periods]
        p(
            f"\n## Wall time: per turn mean {sum(secs) / len(secs):.1f}s, min {min(secs):.1f}s, max {max(secs):.1f}s (advance mean {sum(adv) / len(adv):.1f}s); total {sum(secs) / 60:.1f} min + founding {opening['founded_s']:.0f}s"
        )
    if final:
        p(f"## Final: cash ${m(final.get('organization_cash')):.2f}")
    print("\n".join(out))


if __name__ == "__main__":
    for path in sys.argv[1:]:
        main(path)
        print()
