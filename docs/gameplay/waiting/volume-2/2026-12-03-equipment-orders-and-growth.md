# Equipment Orders and Growth (PER-379) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** Four rules for how equipment orders reach capital goods makers and how a workplace grows, each
behind its own flag of the market policy that no world asks for.

**Ruling:** On 3 December 2026 the Director delegated the economy's design decisions on the condition that
the result is an engaging, dynamic, emergent game. The four rulings below were made under that delegation.
They cover these four parts and nothing else. A catalog that does not ask keeps every byte.

**Evidence:** PER-379; PER-370, the comments of 3 December ("the two drains knocked out", "the equipment
backlog traced", "the buildable-only stack does not hold"). The probes are in `per370-probes/` in the project
files (`F-buildable-rules.patch`: Q is part 3, T the knockout of part 1, P/A the wrong form of part 4). They
show where each part sits. They are not the code to ship.

**What the four parts do not do.** They are not expected to make the country hold over 260 periods. The
fiscal rules (PER-380) come next. No test in this plan asserts that the country holds, and nothing is tuned.

**Tech Stack:** Rust (`babylon-material-circuit`; the opening and tests of `babylon-persistence`);
`contracts/material_circuit_v4.yaml`.

## The four rulings and the rule built for each

### Part 3: an order is bounded by the buyer's free cash (built first)

**Ruling.** An order is bounded by the buyer's own free cash after next period's wages and inputs, and waits
until that cash reaches the technical minimum for the purchase.

**Rule.** In `equipment/investment.rs::decision` the cash that may buy equipment is the site's cash, less the
policy's cash floor, less the site's need of a period, never under zero. The need of a period is the sum over
the site's processes of `batches x (labour of a batch x the wage + each input of a batch x its price)`.
`batches` is the process's standing plan, within what its equipment can run in the next period. A service
input is priced as the bound on hiring prices it (the rows' weighted posted price). A goods input is priced at
the posted prices of the site's restocking rows, weighted by the rows' maximum purchase and rounded up. An
input with no row costs nothing. The order waits by itself: the units admitted are whole machines the free
cash pays, so cash under one machine's price orders none, and the need is asked again at the next close.

**Where.** New leaf `equipment/need.rs` (the need of a period, by site); `decision` reads it under the flag.

**Flag.** `MarketClearingPolicy::equipment_from_free_cash`, catalog version 15.

**Open choices made.**

1. *Which plan is "next period's".* The equipment decision runs at the close before the next plan is made, so
   that the makers' plans of the same close count the new orders. The need is therefore reckoned on the
   standing plan (made at the last close), within the equipment of the next period. Moving the decision after
   the plans would hide a period's orders from the makers' plans. The probe did the same: it read the need the
   bound on hiring had reckoned one close earlier.
2. *What the need counts.* The ruling says wages and inputs. The probe counted wages and service inputs, on
   the hours the engine asked (which stocked inputs cut). The built rule counts goods inputs too and does not
   cut the plan by stocked inputs. It is the more careful buyer. Task 3 measures the difference.
3. *The technical minimum* is the price of one machine at the maker the order goes to. Nothing else is
   indivisible in an equipment purchase.

### Part 1: any maker with stock may fill an equipment order

**Ruling.** Any maker with stock may fill an equipment order, chosen by the buyer each period. No dealt maker
and no fixed shares.

**Rule.** Under the flag, at each close, in `equipment/investment.rs::invest`:

1. *The ask is renewed.* The units of a standing equipment order that its maker has not sent are withdrawn
   (the order shrinks to what was sent, and reserved money for those units returns to the buyer). An order is
   no longer bound to a maker for longer than one pass of sending.
2. *The buyer chooses.* The makers a buyer may choose are the suppliers of the catalog's supply ways for
   `(buyer, equipment good, unit)` that post an offer, the buyer itself never. A maker's spare stock is its
   stock of the good less the units asked of it and not sent (standing orders, then the orders of this pass,
   in the order of the policies). The decision is reckoned at each maker's posted price, cheapest first, the
   lower site id on a tie; the first maker whose spare stock covers the units admitted at its price gets the
   order. Where none covers it, the order goes to the maker with the most spare stock (which may be under
   zero: the shortest queue), the lower price then the lower site id on a tie, so that the makers' plans
   still see what is wanted.
3. One order a process a period, as today (`equipment_purchase_order_id`). `InvestmentReceipt.supplier_site_id`
   names the maker chosen.

**The ways.** The engine ships only along a supply way of the catalog (`SupplierRoute`, keyed by buyer and
supplier), and the opening writes one way a buyer. So "any maker" is, in the engine, any maker the buyer has a
way to. The national opening gains an optional table `[equipment_ways] makers = N` (absent: today's one maker
and today's bytes): each home process that buys its machines at home gets ways to its N nearest makers by
route, the dealt one first. The dealt maker stays in `InvestmentPolicy.supplier_site_id` and is read only
where the flag is off.

**The MonetaryInvariant of the probe.** Read in code: the probe sent an order to "the county seller with the
most stock above its orders" without excluding the buyer. A capital goods maker buys machines too. When it was
itself that seller, `PurchaseEscrow::new` refused equal parties (`distinct_parties`), which the circuit maps to
`MonetaryInvariant`. The probe patch does not apply to today's `dev`, so this is not reproduced by a run; a
unit test pins the refusal, and the built rule never offers a buyer itself.

**Flag.** `MarketClearingPolicy::equipment_from_any_maker`, catalog version 16.

### Part 4: growth

**Ruling.** No ceiling stored from the opening. Material and service inputs follow the labour employed, and
installed equipment sets the cap, which can stretch with hours and intensity. Nothing props production at its
opening level in either direction.

**Rule.** "The labour employed" was first built as the hours a workplace's people attended in the period.
The follow-up of 2026-12-03 changed the goods part to the labour the standing plan asks (see "As rebuilt"
below).

1. *Service inputs* are bought inside the period, after hiring. Under the flag a business's request for a
   service input is the need of the batches committed to its labour, with no ceiling: `quantity_per_period` and
   `maximum_purchase` no longer cap it. Where a buyer has several rows, `quantity_per_period` stays as the
   weight that shares the request among them.
2. *The ask made before hiring.* A workplace asks for people before it has them, so inputs cannot follow
   people who are not yet there. Under the flag the ask counts a service input at the need of the batches it
   asks for (no ceiling), in `planning_grants`, in the bound on hiring (`adjustment/bound.rs::maker`, with and
   without the mend's market reading) and in the restart test (`adjustment/restart.rs`). What the market can
   make still bounds it. Equipment (`process_available`), the plan and money bound the ask as today.
3. *Goods inputs* are bought a period ahead, at restocking, before the next hiring. Under the flag the rows
   of a goods input of a process at the buyer are sized, at each restocking, to the labour employed: each
   row's target and maximum purchase are multiplied by `need / opening need`, rounded up. `need` is what the
   site's processes use of the good in a period if every hour attended is worked, and at least one batch of
   each process. `opening need` is the sum of the rows' maximum purchases, which the opening wrote as one
   period's need. The opening's figures stay only as the buffer in periods (target over need, 2 in the
   country) and as the makers' shares. The buffer is what lets the ask rise above the people at work: up to
   the buffer's multiple a period.
4. Rows for goods that no process at the buyer uses (a merchant's stock, installation inputs) are unchanged.

**Flag.** `MarketClearingPolicy::inputs_follow_labour`, catalog version 17.

**Open choices made.**

1. *Hours attended, not the plan and not the commitment.* The plan was probed and was worse. The commitment
   is cut by short inputs, so a target that followed it would fall with every shortage. **Overturned by
   measurement in the follow-up:** sized to the hours attended the country fell to 72,907.3 thousand at work at
   close 13; sized to the standing plan it holds 105,219.5.
2. *One batch at least.* Without it a workplace with no people and no stock could never ask for people again.
   One batch is the technical minimum of production; it is not an opening figure.
3. *Not built: stretching the cap with hours and intensity.* Equipment sets the cap today
   (`batches_per_unit_per_period`). A rule for longer hours or harder work belongs to the pay fight (PER-371,
   PER-375) and is not in the four parts.
4. *Not touched: `InvestmentPolicy.maximum_installed_units`.* It is also sized to the opening workforce and
   caps the machines a process may hold. It is not among the ceilings the ruling names, so it stays. It is
   reported, with a count of the processes at it. **The follow-up sets it aside under its own flag**,
   `equipment_without_opening_ceiling` (catalog version 19).

**As rebuilt in the follow-up (branch `feature/PER-379-equipment-grows`).**

- *Goods inputs (same flag, version 17).* `need` is now the use of the batches the standing plan asks labour
  for: the plan's batches that the process's capacity can run in the next period, as many as the site's cash
  at the restocking pays for in a batch's wages and stored inputs (the site's processes in order of id, each
  after the ones before it), and at least one. The restocking runs before the next plan is made, so the plan
  read is the standing one, as in part 3. Three diagnostic runs of thirteen periods, on code that was not
  kept, placed the fall: with the goods part switched off and the service part kept, 111,217.6 thousand at
  work at close 13 (the mend alone: 109,520.0); with only the maximum purchase sized to the hours attended and
  the target stock left at the opening's, 88,721.6; with both sized, 72,907.3.
- *Equipment without the opening's ceiling (version 19).* The aim of the equipment decision is
  `ceil(planned batches / batches_per_unit_per_period)` or the replacement target where that is more;
  `maximum_installed_units` is not read. Orders stay bounded by `maximum_purchase_per_period`, the earnings
  budget, the buyer's cash and the makers' stock. The field and its validation stay. A plan is itself held
  within what the installed equipment runs wherever the engine makes it (rule A6, the bound on hiring), so the
  flag asks for more machines only where a plan the market set stands above the equipment; in the country that
  moved the count by about a tenth of one percent.

**Accumulation (branch `feature/PER-379-accumulation`).**

- *The purchase limit goes with the ceiling (version 19).* Under `equipment_without_opening_ceiling`
  `maximum_purchase_per_period` is not read either: it is an opening figure, and only the equipment decision
  read it. The full stack at close 13: 118,052.9 thousand at work (118,266.5 with the limit).
- *Equipment from realized surplus (`equipment_from_realized_surplus`, version 20).* A process whose plan is
  some batches and no fewer than its installed cohorts run, and whose output on hand above its accepted orders
  is within its buffer (`output_stock`, `accepted_output_orders` and `output_buffer`, as the investment
  receipt already carries them), aims at `floor(surplus / price)` machines more than its plan needs. Surplus
  is the site's net income of the closed period as its income statement books it
  (`IncomeStatement::net_income`), shared among the site's processes in the order of the policies. Price is
  the cheapest posted to the buyer. No field is stored.
- *The installation had to follow.* The installation decision aims at the plan's machines too, so a machine
  bought past the plan would never be installed. Under the same flag, at a site that posts no price for a
  machine, the units held that no decision asks for raise the target of the site's first process at its bound.
  The persistence projection admits a target above the plan's under the flag only.
- *Measured.* Thirteen periods on the full stack: 117,889.7 thousand at work at close 13 with the flag,
  118,052.9 without. About 1,100 of 7,642 buying processes stand at their bound with output sold at a close;
  about 750 of them have free cash of one machine and about 35 an earnings budget of one. The earnings
  budget (retained earnings and the period's net income less distributions, times the policy's share) is
  what holds the order: 56 processes ordered past their plan in thirteen closes.

### Part 2: the buyer's money leaves circulation at delivery (built last)

**Ruling.** The buyer's money leaves circulation at delivery, not at order. Instalments that the maker spends
as it builds are acceptable if that is what the monetary book needs.

**Rule (as built).** Under the flag an equipment order reserves no money. In each close, before the pass that
sends standing orders, each such order is funded for the units its buyer's cash pays, orders in order of id:
at the maker's posted price where no unit was sent before, which is then fixed for the order, else at the
order's price. A maker is asked only for funded units. After the pass the money of the funded units the maker
did not send returns to the buyer, so the order's principal holds exactly the units sent. A local hand-over is
delivered and paid in the same close. Units on a route stay reserved while they travel, are paid to the maker
at arrival and returned for units lost, as today.

**Departure from the first draft of this plan.** The draft funded the units inside the sending pass
(`fund_sent_units`). The valuation reads an order's price from its principal while the pass runs, and the pass
holds no list of money transfers, so the principal is opened before the pass and cut back after it
(`equipment/delivery.rs`, `MonetaryBook::add_purchase_units`). Between the two steps the buyer's money for
units a maker may not send is in the reserve; it is back before the buyer restocks.

**What the book needs, and why not instalments.** The book has no credit: a machine cannot arrive unpaid. The
valuation books have no receivable or payable term (the credit probe of 3 December was refused by
`ValuationInvariant`), so an advance to the maker would need a new term in them. Funding at sending needs
neither. The departure from the letter of the ruling is the reserve of machines on the road, which the
counts measure.

**Stored format.** No field is added. `PurchaseEscrow.quantity` of such an order is the units sent so far, not
the units ordered, and an order of which nothing was sent has no principal. `payments/settlement.rs::validate`
accepts both forms under the flag and only the first without it.

**Flag.** `MarketClearingPolicy::equipment_paid_at_delivery`, catalog version 18.

## Catalog versions

Version 14 is the mend's and 13 is left to rule A5 (draft #1090). This plan takes 15, 16, 17 and 18, each
written right after the domain bytes and after 14, in rising order, before every other version. A5's branch
changes the same version tail, the contract and its digest; the second to merge rebases them.

## Global constraints

- Work only in `/home/claude/wt-379`, branch `feature/PER-379-equipment-orders-and-growth`. Never push.
- One cargo process at a time. `CARGO_TARGET_DIR=/home/claude/wt-379/rust/target`.
- No pinned value of an existing test changes. No assertion is loosened.
- Quantities are `u64`, money is `i128` millionths; arithmetic is checked.
- A contract line changes with `MATERIAL_CIRCUIT_SOURCE_SHA256` in the same commit.
- If a part contradicts its ruling when built or measured, or needs a change outside the four, stop and report.

## Tasks

### Task 1: The four flags and their catalog versions

- [ ] Tests first (`catalog.rs`): each flag writes its version in place; the digests differ; none set, the
  bytes are today's.
- [ ] Add the four flags to `MarketClearingPolicy`; every hand-built policy sets `false`. Nothing reads them.
- [ ] `wire/catalog.rs`: versions 15 to 18. Contract lines and digest. The byte pin of the mend
  (`tests/market_clearing/market_inputs.rs`) is unchanged.

### Task 2: Part 3, tests first

- [ ] `tests/productive_equipment.rs`: a buyer whose cash covers its wages and inputs and one machine above
  them orders one; with less it orders none and asks again; without the flag it orders as today.
- [ ] Unit tests of the need of a period (`equipment/need.rs`).
- [ ] Build; the pins are unchanged.

### Task 3: The bench and the count of part 3

- [ ] `RuleSet` gains the mend with each part, and the mend with all parts built so far. `count_closes` prints
  at each close people at work, goods and services made, the county purchase reserve, the capital goods
  makers' units waiting, sent and in stock, and money.
- [ ] Flags off: the eight-period count gives the baseline (161,707.0; 154,021.7; 138,600.3; 124,152.4;
  109,242.5; 95,772.1; 78,181.5; 55,479.5 thousands).
- [ ] An ignored thirteen-period count for each set. It asserts money constant, no period refused, no account
  under zero, and no band failed that passes without the flag.
- [ ] Report to the lead. Go on.

### Task 4: Part 1, tests first

- [ ] Small worlds: two makers, one with stock; the order goes to the one with stock; a cheaper maker with
  stock is preferred; with no stock anywhere the shortest queue; a maker never orders from itself; a standing
  order's unsent units are withdrawn and refunded.
- [ ] The opening's `[equipment_ways]`; absent, the opening's bytes are unchanged (the existing digests pin it).
- [ ] Build; count with the mend and part 1, and with parts 3 and 1. Report.

### Task 5: Part 4, tests first

- [ ] Service requests without a ceiling; shares by weight; the bound and the restart test without a ceiling.
- [ ] Goods rows sized to the hours attended, in both directions, with the one-batch floor.
- [ ] Build; counts; report, with the count of processes at `maximum_installed_units`.

### Task 6: Part 2, tests first

- [ ] `monetary_accounts.rs`: `add_purchase_units` extends a principal; refuses short cash; money conserved.
- [ ] Small worlds: no reserve at order; a local hand-over pays the maker in the pass; a routed lot is
  reserved while it travels; the sending stops at the buyer's cash; validation accepts both forms under the
  flag only.
- [ ] Build; counts alone and with every part; report.

### Task 7: Checks

- [ ] `cargo fmt --all -- --check`; clippy for the touched crates; `bsl-lint` with no `E-SENTINEL` line.
