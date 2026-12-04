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
3. *The owners' pay* is declared as before on `max(0, retained + net income) - fund`, within the same cap,
   from the cash above the same floor less the fund.
4. *The budget.* The decision's expansion budget is the fund (`investment.rs::earnings`); the fraction is not
   read. Replacement and the cash that admits an order are as before.
5. *No account, no state field, no wire tail.* The fund lives in the close's costs (`ActiveCosts::funds`)
   between the two steps of one close. It stays in the workplace's cash and retained earnings.

## Two readings the ruling did not spell out

- *The owners' cash.* "Same cap and floor" is kept, and the fund is taken off the cash above the floor
  before the owners' pay reads it. Without that, a workplace short of cash would pay its owners the cash the
  fund had just set aside.
- *Retained earnings of a later close.* The owners' rule reads retained earnings and net income. What a
  close kept as its fund is retained earnings at the next close, and the owners' rule pays it out then where
  the cap and the cash allow (`tests/equipment_orders/fund.rs::
  an_order_its_maker_did_not_send_is_withdrawn_and_funded_again` shows 100 paid at the second close of a
  workplace with an income of 100 and a fund of 20). The ruling says the unspent fund stays retained and the
  owners are paid by the rule as it stands; this is that rule. The machine is then paid from the workplace's
  cash and the retained earnings do not grow by it.

## Tests

- `equipment/fund.rs` (unit): the least of the three terms; nothing from no income, no machine or no cash.
- `tests/equipment_orders/fund.rs`: without the flag everything is paid and nothing expands; the fund is the
  machine's price and the owner is paid the rest; losses carried do not block it; a plan that asks for no
  machine pays as before with every receipt equal; the income bounds it; the cash above the equipment floor
  bounds it; the owners' cap and floor bind on what is left; an unsent order is funded again; money is
  conserved.
- `catalog.rs`: the flag writes version 24 after 23, and gives its own digest.

## Measure

Country bench, 13 closes, `COUNT_PARTS=1,2,3,4,5,8,9,10` and `COUNT_REPRODUCTION=1`, against the stack
without part 10 (people at work 136,602.6 at close 13).
