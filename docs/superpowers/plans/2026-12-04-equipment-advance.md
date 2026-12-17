# The Buyer Advances Part of the Price of Equipment at the Order (PER-379)

**Ruling.** The Director's card "Buyer advances part at order": when an equipment order is placed, the buyer
pays the maker a share of the order's price at once; the rest is paid at delivery. The share is one half and
is not tuned.

**Branch.** `feature/PER-379-equipment-advance`, from `origin/dev` with the two print commits of PER-378.

## Why

The trace of the rebuilt country (PER-378) found that under payment at delivery the makers of equipment are
the workplaces whose hiring the money cuts: they hold three quarters of the unsent orders and about one part
in a hundred of the goods makers' cash. An order paid only at delivery gives its maker no money to make the
machine with. The advance moves half the price to the maker in the close that places the order, which is
before the close computes the bound on hiring (`transition/state.rs`: `equipment::invest` runs before
`next_plans`).

## The rule

**Flag.** `MarketClearingPolicy::equipment_advance_at_order`, catalog version 22, default off. It acts only
beside `equipment_paid_at_delivery`; set without it, nothing changes.

1. *At the order.* In `equipment/investment.rs::invest` the buyer pays the maker, for each unit,
   `floor(price / 2)` of the price the order was decided at, or `floor(buyer's cash / units)` where that is
   less (`equipment/advance.rs::pay`; `EQUIPMENT_ADVANCE_PARTS = 2`).
2. *The record.* The advance is written as a second purchase principal, buyer to maker, of the units ordered
   at the advance of one unit, reserved and settled whole in that step. It holds no money. Its identity is
   `sha256("babylon.equipment-advance.v1" 0x00 order id)` (`equipment_advance_order_id`). It leaves the book
   when its order leaves the state (`recurring/firms.rs::retire_resolved_purchases`, `makers::withdraw_unsent`).
3. *The rest.* When the maker sends, `equipment/delivery.rs::fund_sendable` reserves the maker's posted price
   then, less the advance of a unit. A rest of nothing or less is not sent.
4. *Withdrawn unsent.* Under `equipment_from_any_maker`, `makers::withdraw_unsent` has the maker pay the
   advance of the unsent units back in the same close, in whole units, as far as its cash pays
   (`advance::pay_back`), through a principal maker to buyer under
   `sha256("babylon.equipment-advance-return.v1" 0x00 order id, period)` that is reserved, settled and retired
   in that step. The units whose advance it cannot pay back are not withdrawn: they stay on order with that
   maker, and the buyer's later decisions count them as coming.
5. *Lost on the way.* The advance of a lost unit is paid back whole when the loss is settled
   (`payments/settlement.rs::settle_deliveries`, `advance::pay_back_lost`). A maker whose cash does not pay it
   refuses the period (`EquipmentInvariant`).

**No stored field, no wire change.** The record is a row of the purchases table a state already stores. The
state's check of principals against orders counts the records (`advance::validate`).

**The derived identity cannot meet an order's.** Two guarantees. (a) Each derived identity is SHA-256 over a
domain of its own; an order identity and a derived one can be equal only as a collision of SHA-256. (b) The
engine does not rely on that: `advance::pay` refuses the period (`DuplicateRow`) where the record's identity
is already an order's or a principal's, and the book refuses a later principal under a standing record's
identity. Tests: `the_derived_identities_meet_no_order_identity`,
`an_order_whose_identity_is_a_record_s_is_refused`, `a_second_advance_on_one_order_is_refused`.

**The books.** The maker's sale and the buyer's cost of a delivered unit are the rest and the advance together
(`valuation/close.rs::purchase_amount`). Until a unit is delivered or its advance is paid back, the advance is
the buyer's asset and the maker's debt in the valuation identity (`valuation/validation.rs`,
`advance::outstanding`). The money total is equal at every step: every movement is a transfer of the book.

## Measured

Thirteen periods of the rebuilt country, three makers a home process
(`the_mended_country_counts_the_parts_asked_for`; `COUNT_PARTS` takes "8" for this flag). People at work in
thousands; goods and services made, stock and unsent orders in thousand millions of dollars at the prices
posted at the open. Equipment stock, unsent orders and the money cut are of the counties' goods makers.

| | Parts 1 to 5 | The same with the advance |
| --- | --- | --- |
| People at work, close 1 | 162,273.9 | 162,273.9 |
| close 5 | 134,849.4 | 134,944.8 |
| close 9 | 124,868.7 | 125,321.2 |
| close 13 | 118,052.9 | 118,417.1 |
| Goods made at close 13 | 142.185 | 152.621 |
| Services made at close 13 | 519.466 | 521.189 |
| Equipment orders unsent, close 1 / 5 / 13 | 12.791 / 35.212 / 72.479 | 12.791 / 32.394 / 40.615 |
| Equipment in the makers' stock, close 1 / 5 / 13 | 85.267 / 75.795 / 47.293 | 85.267 / 78.246 / 61.604 |
| Workplaces whose hiring the money cut, close 1 / 5 / 13 | 28 / 54 / 143 | 27 / 19 / 73 |
| Hours the money cut, close 1 / 5 / 13 (thousands) | 456 / 80,392 / 351,775 | 318 / 23,668 / 149,481 |
| Equipment units unsent in the whole country, close 13 | 541,211 on 1,253 orders | 456,448 on 1,197 orders |

The money total is equal at every close and no period is refused in either run. With the advance people at
work at close 13 are 0.3% more, goods made 7.3% more, unsent equipment orders 44% less and the hours the
money cut 58% less. The fall goes on: close 13 is below close 9, so the run was not carried to 26 periods.

The hours the money cut are printed for all the counties' goods makers together, not by product; the trace
before found the money-cut workplaces to be makers of equipment almost alone, and that was not counted again
here.

In the run with the advance the units waiting unsent at close 13 are 7,424 more than the units ordered in
that close (456,448 against 449,024); without it the two are equal at every close. Read as: those are units
left on order with makers that could not pay the advance back. That reading was not checked order by order.

## Consequences to weigh

- *An order can stand for good.* A maker with no cash and no machine keeps the order and the advance. Nothing
  later withdraws it: `withdraw_unsent` looks at the orders of the period before only.
- *A lost machine can refuse a period.* Where the maker cannot pay back the advance of a lost unit the period
  is refused. The country run lost none in such a state. A softer rule (the advance of a lost unit stays the
  maker's debt) needs a place to keep the debt once the order is gone.
- *A fallen price.* A maker whose posted price falls to the advance or below does not send.
- *Projections.* `economic_flows` reads the record as a payment of the buyer to the maker. It refuses a
  period in which an advance is paid back (`UnknownOrderPrincipal`): the return's principal stands in no book
  and has no receipt (`an_equipment_advance_resolves_and_its_return_is_refused`). The other readers of
  purchase principals were not run with the flag: `money_journal`, `site_financial_statements`,
  `company_statements/cash.rs`, `production_projection/lifecycle/{period,investment}.rs`,
  `qualification_audit/{economic,trade,production_renewal}.rs`, `observer_reader/household.rs`. A campaign
  with a persisted projection and this flag was not built or tested.
- *The row limit.* `MAX_MATERIAL_ORDER_PRINCIPALS` now also counts the records.

## Tests

- `rust/crates/babylon-material-circuit/src/equipment/advance.rs`: six unit tests (identities, refusals, the
  advance under short cash, the return in whole units).
- `rust/crates/babylon-material-circuit/tests/equipment_orders/advance.rs`: seven tests on the small world of
  the equipment orders, each through whole closes with the valuation identity checked.
- `rust/crates/babylon-material-circuit/src/catalog.rs`: the flag writes version 22 in its place.
- `rust/crates/babylon-persistence/src/economic_flows/tests.rs`: the projection test above.

## Not built, not changed

- The share is not tuned and is not a field of the policy.
- No state field, no state wire change and no schema change.
- Orders paid at the order (without `equipment_paid_at_delivery`) are as before.
