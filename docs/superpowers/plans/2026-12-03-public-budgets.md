# Public Budgets Follow Receipts (PER-380, first step)

**Ruling.** Under the delegation of 3 December 2026 the ruling for public accounts is: "set budgets with
floating balances for all public accounts; the budget follows recent receipts as the neutral start; deficits
covered by public debt". This step builds the first half only. No public debt and no lending instrument is
built.

**Branch.** `feature/PER-380-budgets-follow-receipts`, from the head of `feature/PER-379-accumulation`.

## How public accounts worked before

- *Taxes.* Each tax row is a rate on a base of the period, collected as far as the payer's free cash pays
  (`financial/close.rs::collect_taxes`).
- *Spending.* A public account that spends capped in order pays its standing rows in their order, each its
  `amount_per_period`, up to `period_cap` and its cash above its floor (`public_funding`, `fund_capped`). The
  opening writes the rows and the cap once (`opening/financial.rs`); in the country the cap is the sum of the
  rows. Spending does not read receipts.
- *The national fund* spends in proportion (`PublicSpendingRule::CashInProportion`): its free cash, with no
  cap, over its standing rows and its programs' dues (`fund_in_proportion`). It is the same function
  `public_funding` and another branch of it.

## The rule

**Flag.** `MarketClearingPolicy::public_budgets_follow_receipts`, catalog version 21, default off.

1. *The close writes the budget.* After the taxes and the payouts of a close, the `period_cap` of each budget
   that spends capped in order becomes what its account received in the period: the taxes collected for it
   (`TaxReceipt::collected`), and what the workplaces and the companies it owns paid it
   (`DistributionReceipt::paid` and `CompanyDistributionReceipt::paid` whose beneficiary is the account). An
   account that received nothing has a budget of nothing (`financial/follow.rs::received`, `write_budgets`,
   called from `FinancialClose::follow_receipts`).
2. *The open spends it.* From period 2 the funding offers the whole budget to the account's standing rows:
   each row `floor(budget x amount / sum of the amounts)`, and the micro-units still left one each to the rows
   in their order (`follow::offers`). The rows are paid in their order what the cash above the floor still
   covers (`FinancialClose::fund_from_receipts`). In period 1 the funding is as without the flag.
3. *The balance floats.* Nothing makes an account spend the cash it holds, and nothing lets it spend more
   than it holds.

**Applies to** every capped public account: the counties', abroad's and the dependencies'. The national fund
is not changed.

**No stored field.** The budget is kept in `PublicBudget.period_cap`, which a state already stores. Under the
flag its meaning is "what the account received in the closed period" from the first close on. The opening's
cap is not kept after period 1. `amount_per_period` is never rewritten, so the rows keep the opening's
proportions.

**Open choices made.**

1. *Receipts are read from the close's receipts, not from the income statement.* The statement books the same
   amounts (`tax_income`, `distribution_income`), but a world without valuation has no statement.
2. *A row's receipt.* The tick refuses a receipt whose `requested` is zero. A row's receipt requests its
   standing amount, or the offer where that is more; `unfunded` is requested less paid. So under a budget
   below the rows `unfunded` measures the distance to the standing row.
3. *The county review* (`babylon-tick`, `county_review_execution.rs`) shows `period_cap` as the account's
   spending limit. Under the flag that figure is the next period's budget. A campaign with a county review
   and this flag was first played live under PER-371: the county pays the lines it announced, and the twins'
   limits match until their cash or tax receipts part (`county_review_playthroughs.rs`).

## Measured

Thirteen periods of the rebuilt country, three makers a home process where part 1 is asked
(`the_mended_country_counts_the_parts_asked_for`; `COUNT_PARTS` takes "7" for this flag). People at work in
thousands; goods and services made in thousand millions of dollars at the prices posted at the open.

| Set | Close 1 | Close 5 | Close 9 | Close 13 | Goods at 13 | Services at 13 |
| --- | --- | --- | --- | --- | --- | --- |
| Mend, parts 1 to 4, no ceiling | 162,273.9 | 134,849.4 | 124,868.7 | 118,052.9 | 142.185 | 519.466 |
| The same with the flag | 162,273.9 | 134,835.8 | 124,042.4 | 116,607.0 | 140.469 | 508.429 |
| Mend alone | 162,394.5 | 137,868.7 | 123,492.4 | 109,520.0 | 122.679 | 451.807 |
| Mend alone with the flag | 162,394.5 | 137,750.0 | 123,347.8 | 107,299.2 | 119.410 | 436.463 |

The flag does not slow the fall. On the full stack people at work at close 13 are 1.2% fewer with it, and
on the mend alone 2.0% fewer. The money total is equal at every close and no period is refused in the four
runs. With every flag off the eight-period count is line for line the one before (161,707.0 down to
55,479.5).

The public accounts, in thousand millions of dollars (cash at the close; received and spent in the period).
The standing rows ask 162.433 a period of the counties' 316 accounts and 3,213.548 of abroad's 12.

| Set | Close | Counties: cash | received | spent | Abroad: cash | received | spent |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Full stack | 1 | 342.100 | 179.666 | 162.433 | 6,006.446 | 2,792.897 | 3,213.548 |
| | 5 | 350.292 | 153.950 | 161.946 | 5,192.042 | 2,976.568 | 3,213.217 |
| | 9 | 323.999 | 148.635 | 156.528 | 5,267.483 | 3,057.929 | 3,056.633 |
| | 13 | 302.146 | 143.329 | 147.024 | 5,583.139 | 2,950.011 | 3,041.590 |
| Full stack with the flag | 1 | 342.100 | 179.666 | 162.433 | 6,006.446 | 2,792.897 | 3,213.548 |
| | 5 | 351.025 | 188.592 | 198.984 | 5,484.323 | 2,270.774 | 2,512.366 |
| | 9 | 349.200 | 186.766 | 190.912 | 5,708.273 | 2,494.725 | 2,644.116 |
| | 13 | 342.650 | 180.216 | 180.963 | 6,210.888 | 2,997.340 | 2,932.018 |
| Mend alone | 1 | 342.120 | 179.686 | 162.433 | 6,017.121 | 2,803.573 | 3,213.548 |
| | 5 | 362.888 | 157.070 | 162.006 | 5,692.745 | 3,297.640 | 3,188.081 |
| | 9 | 338.682 | 148.281 | 157.312 | 5,856.084 | 3,142.327 | 3,207.290 |
| | 13 | 324.418 | 148.291 | 146.073 | 6,467.561 | 3,264.353 | 3,090.056 |
| Mend alone with the flag | 1 | 342.120 | 179.686 | 162.433 | 6,017.121 | 2,803.573 | 3,213.548 |
| | 5 | 360.300 | 197.866 | 206.392 | 5,957.621 | 2,744.072 | 2,442.604 |
| | 9 | 353.882 | 191.448 | 197.012 | 6,213.053 | 2,999.505 | 3,086.056 |
| | 13 | 350.203 | 187.769 | 186.810 | 6,752.877 | 3,539.328 | 3,273.059 |

What the figures show:

- In every group and at every close of the full stack, the change of cash is received less spent, to the last
  digit printed. So taxes and payouts are all that a public account receives, and the rule's receipts are its
  whole income.
- *The counties* received more than their rows ask at close 1 (179.666 against 162.433). Under the flag they
  spend it: about 180 to 199 a period, where without it they spend their rows or less and receive 143 to 154
  at closes 5, 9 and 13.
  Their cash stays at about 345; without the flag it falls from 342 to 302.
- *Abroad* received less than its rows ask at close 1 (2,792.897 against 3,213.548). Under the flag it cuts
  its spending to that, receives less again, and reaches 2,203.711 at close 4 before it turns. It is back to
  2,932.018 at close 13. Without the flag abroad spends about 3,040 to 3,214 from its stock of cash. Abroad's
  public spending is about twenty times the counties', so in dollars its cut is larger than the counties'
  rise (at close 5: 701 less against 37 more). Which of the two moves the count was not traced.
- *The counties part.* The counties' sum hides a spread. On the full stack with the flag the county accounts
  whose budget is under what their rows ask are 27 of 316 after close 1, 108 after close 5, 149 after close 9
  and 173 after close 13; abroad's are 10 of 12 after close 1 and 5 after close 13. Without the flag no cap
  moves.
- *The stock of cash is idle.* Under the flag an account spends what it received and no more, so the cash it
  was opened with (two periods of its rows) is never drawn on. That is what the second half of the ruling,
  deficits covered by public debt, would change. It is not built.

## Not built, not changed

- Public debt and every lending instrument.
- The national fund and its programs (`opening/fund.rs::wire`, `fund_in_proportion`).
- The tax rows, the standing rows and their order.
- No state field, no state wire change and no schema change.
