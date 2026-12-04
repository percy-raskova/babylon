# A Fund for Equipment Before the Owners Are Paid (PER-370)

**Ruling.** "Make accumulation work"; the reinvested share is each business's own decision of a period, out
of its realized surplus.

**Branch.** `feature/PER-370-accumulation-before-payout`, from `origin/dev` with the earnings prints.

## Why

The owners are paid first (`financial/close.rs::distribute`, called at `transition/state.rs` before the
equipment decision), by a fixed fraction of retained earnings and net income: 10000 bps for every workplace
of the rebuilt country. The equipment decision then expands from `expansion_earnings_fraction_bps` of what
is left (`valuation/equipment.rs::investment_earnings`), which is nothing unless the cap or the cash floor of
the owners' pay happened to bind. At close 13 of the stack 1,2,3,4,5,8,9, of 753 counties' processes whose
plan asked for more machines and whose free cash was a machine's price, 38 had a budget. No term of the rule
reads the plan.

## The rule

**Flag.** `MarketClearingPolicy::equipment_fund_before_payout`, catalog version 24, default off.

1. *The fund.* Before the owners are paid, each workplace with an equipment policy sets aside
   `min(net income of the period where above zero, price of the machines asked, cash - floor)`
   (`equipment/fund.rs::of`, `set_aside`).
   - *The machines asked* are the expansion units of the equipment decision before its budget: the plan's
     target less what is installed, in installation, on hand and on order, less the replacement
     (`equipment/investment.rs::plan_needs`, with the decision's own `target`, `position` and `asked`), at the
     price the decision reckons a machine at.
   - *On order* is read as the decision of the same close will read it: where any maker may fill an order,
     the unsent units of last close's orders are withdrawn by the decision, so they are not counted.
   - *The floor* is the cash floor of the workplace's equipment policy. In the rebuilt country it is one
     period's payroll, the same number as the floor of the owners' pay.
2. *Losses carried do not enter.* The fund reads `CostClose::period_surplus`, not retained earnings.
3. *The owners' pay* of every workplace is declared, under the flag, on `max(0, net income of the period) -
   fund`, within the same fraction and cap, from the cash above the same floor less the fund
   (`financial/close.rs::distribute`). Retained earnings of earlier closes are never paid out, and losses
   carried do not lower the pay of a period.
4. *The budget.* The decision's expansion budget is `max(fund, positive retained earnings after the owners'
   pay)` (`investment.rs::earnings`); the fraction is not read. A fund under a machine's price is read again at
   the next close, and a period's loss lowers what was saved. Replacement and the cash that admits an order
   are as before.
5. *No account, no state field, no wire tail.* The fund lives in the close's costs (`ActiveCosts::funds`)
   between the two steps of one close. It stays in the workplace's cash and retained earnings.

## Two readings the ruling did not spell out

- *The owners' cash.* "Same cap and floor" is kept, and the fund is taken off the cash above the floor
  before the owners' pay reads it. Without that, a workplace short of cash would pay its owners the cash the
  fund had just set aside.
- *The first wording* paid the owners on retained earnings and net income less the fund, and read the fund
  alone as the budget. A close then paid out what the close before had kept, and a fund under a machine's
  price bought nothing and was not read again. Items 3 and 4 above replace it (the second ruling: money held
  back accumulates until it reaches the size a machine needs).
- *What "saved" reads.* Retained earnings do not fall when a machine is bought: the machine is an asset. So
  the budget can read as saved what was already spent on machines; the cash that admits an order bounds it.
  Telling the two apart would need a stored field, which the ruling avoids.
- *Losses carried and the owners.* A workplace with losses carried paid its owners nothing before. Under the
  flag it pays them the period's net income less the fund.

## Tests

- `equipment/fund.rs` (unit): the least of the three terms; nothing from no income, no machine or no cash.
- `tests/equipment_orders/fund.rs`: without the flag everything is paid and nothing expands; the fund is the
  machine's price and the owner is paid the rest; losses carried do not block it; a plan that asks for no
  machine pays as before with every receipt equal; the income bounds it; the cash above the equipment floor
  bounds it; the owners' cap and floor bind on what is left; an unsent order is funded again and each close
  pays the owner 80 of 100; what was retained before is not paid out; funds under a machine's price add up
  to one; losses carried block neither the fund nor the owners' pay of the period; money is conserved.
- `catalog.rs`: the flag writes version 24 after 23, and gives its own digest.

## Measure

Country bench, 13 closes, `COUNT_PARTS=1,2,3,4,5,8,9,10` and `COUNT_REPRODUCTION=1`, against the stack
without part 10 (people at work 136,602.6 at close 13).
