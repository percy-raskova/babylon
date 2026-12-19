import json
import sys

rows = [json.loads(line) for line in open(sys.argv[1]) if line.strip()]
per = [r for r in rows if r["kind"] == "period"]
fin = [r for r in rows if r["kind"] == "final"]
snaps = [r["snapshot"]["view"] for r in per] + [f["snapshot"]["view"] for f in fin]
odd = []
for i, r in enumerate(per):
    d = int(r["organization_cash_close"]) - int(r["organization_cash_open"])
    nxt = snaps[i + 1] if i + 1 < len(snaps) else None
    c = ((nxt or {}).get("strike") or {}).get("fund", {}).get("closed") or {}
    dues = int(c.get("dues_micros", 0))
    pay = int(c.get("strike_pay_micros", 0))
    resid = d - dues + pay
    if resid != 0:
        odd.append((r["period"] + 1, d, dues, pay, resid))
print(
    "periods with cash change not explained by dues - strike pay (resolved period, delta, dues, strike pay, residual):"
)
for o in odd:
    print(" ", o)
