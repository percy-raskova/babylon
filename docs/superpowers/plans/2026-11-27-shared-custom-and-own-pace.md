# Shared Custom and Each Place's Own Pace Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

Drafted once on 27 November 2026 against `81d569253`, for the code as it will stand after the stage 5 plan's
Tasks 14g, 14h, 14i, 14l, 14n, 14k, 14j and 14m (built now, before this plan). Each task names the ones it leans on.
Checked once against the code by an independent reader the same evening; its findings are worked in below
(amendment 1), and the lead's rulings on what the draft left open are in the last section. A second reader then
checked Task 1 alone as amended; Task 1 was rewritten from its findings (amendment 2). Task 1 was then built and
its print read; the section `The gate after Task 1` near the end holds what it showed and what the lead ruled, and
Tasks 2, 3, 6 and 7 carry those rulings (amendment 3). Tasks 9 and 12 to 15 are rewritten from the same rulings
before they are built; until that amendment lands they are NOT to be built.

**Goal:** On the rebuilt country's first day every private seller and every shop is asked what its people and
machines can make, within 1%, and no short market pays more than 1% above posted prices in all. A household buys
each thing from several sellers (its own place's first), each part carrying its share of the household's money,
and what one seller cannot serve moves on to the next in the same period. Housing, private care and the shops run
at their own state's or place's pace, and their prices follow it. The shipped world of schema 7 keeps every byte.

**Architecture:** Rows by seller, the form built for workplaces on 26 November (stage 5 Task 7f), taken to
households. (1) Task 1 counts and tries on the compiled opening, with no engine change, and returns to the lead.
(2) The engine learns, in small steps that each keep the shipped bytes: two catalog tables that are empty for the
shipped world (each row's opening share, each seller's opening reach), a seller's reach, the split, order ids by
seller, the household's list and its requests by seller, the purse split (C5), the carry (C6), and its own readers.
(3) The persistence readers and the fund's benefit read several rows. (4) The national compiler deals the rows
(C2, C3) under a switch in a side file beside the rebuilt scenario. (5) The compiler applies the pace from that
side file; a recorder writes it by playing period 1 until it rests. (6) The proof: the played test of period 1 and
two small-world tests.

**Tech Stack:** Rust (`babylon-material-circuit`, `babylon-persistence`, one read in `babylon-tick`), TOML. No
Python, no builder run, no file under `contracts/`.

**Spec:** `docs/superpowers/specs/2026-11-27-shared-custom-and-own-pace-design.md` (approved 27 November 2026),
rules C1 to C9 and P1 to P5, section 5 (proofs 1 to 4), section 6 (its question RULED: "Each seller sees its share
(Recommended)"; calls 1 to 7), section 7.
Record: `ai/decisions/ADR327_shared_custom_now_own_pace_agencies_as_agents.yaml` (S1, S2, S4).
Kept: ADR326 S3 (the benefit is each place's own cost) and S5 (three services cross state lines);
ADR312 P2 and P12 (public provision does not clear by price); ADR313 O5 as amended by ADR327; ADR314 A4 held.

**Build order:** run A: Task 1 alone, then the lead's gate (it fixes the rounding and the bound). Run B: Tasks 2 to
9. Run C: Tasks 10 to 12. Run D: Tasks 13 and 14 (the recorder runs last in D). Run E: Tasks 15 and 16.

## Global Constraints

- Work only in `/media/user/dev-ssd/worktrees/households-homes/babylon`, branch `codex/households-and-homes`; `cd`
  first in every command. Never push. No secrets, no `.env`, nothing read from `/media/user/data/babylon-data`.
- One cargo, mise or pytest process on the whole machine at a time; never `-j`. Long runs go to the background with
  a log in the scratch directory and an `END <name> status=$?` marker, waited for on that marker.
- **Shipped bytes.** A policy of schema 7 gives every byte it gives today: catalog, opening, foundation, state,
  receipts. `binary(shipped_world_bytes)` of `babylon-persistence` never moves. If it must, stop and tell the lead.
- **One row a product is today's arithmetic** (C9): the same order ids, the same bids, the same receipts.
- **Every task that changes an engine or persistence crate runs** `binary(shipped_world_bytes)` and
  `binary(national_household_units)` of `babylon-persistence`.
- **Pins that may move:** a pin of the rebuilt country (`national_twelve_trades.rs`, `national_household_units.rs`,
  `national_rebuilt_opening.rs`) once in each of Tasks 12, 13 and 14, listed in the commit body. Never: the shipped
  world's pins, the census pin `CENSUS_TEXT_SHA256` (`tests/national_opening_census.rs:21`), the adjustment
  bench's digests (`tests/adjustment_bench/`), any literal of `binary(market_clearing)` or `binary(small_world)`.
- **Inputs, never outputs:** `content/scenarios/national-rebuilt/defines.toml`, the builder under `tools/`, the
  census `src/babylon/data/reference/economy/national_opening_census_v13.json.gz`, stage 1's tables.
- No file under `contracts/` is touched. `economic_catalog/preset.rs` and `economic_catalog/compile.rs` are not
  touched.
- **Speed.** A played period of the rebuilt country takes about 13 seconds before this plan. Every lookup this
  plan adds is a map or a sorted run built once a period, never a scan inside a market. Task 12 prints the seconds
  of each played period; above 60 seconds a period the builder stops and returns blocked with the times, and the
  lead profiles before the recorder (which plays period 1 up to eight times) is run.
- **Not yet called.** An item a task adds for a later task carries `#[cfg_attr(not(test), expect(dead_code, reason =
  "called from Task N"))]`, in the form the crate already uses; the later task removes it (an `expect` that is no
  longer met fails the lint, so it cannot be forgotten).
- **Rust:** explicit types; typed errors (`MaterialCircuitError`, `NationalOpeningError`); no floating point;
  `Currency` is `i128` micros; quantities `u64`, products in `u128`; overflow refused with `Arithmetic`, never
  clamped; no panic or `unwrap` outside tests; functions at most 100 lines, cognitive complexity at most 25; no
  `mod.rs`. Every division names its rounding; down unless a task says otherwise.
- **Every split** is floors plus largest remainder, ties to the lower seller id (`services/requirements.rs`
  `input_shares`). No hash-map order decides anything: `BTreeMap` and sorted `Vec` only.
- **Scoped gate**, one leg at a time, from `rust/`: `mise exec -- cargo fmt --all -- --check`; `mise exec -- cargo
  clippy --workspace --all-targets --locked -- -D warnings -D clippy::cognitive_complexity`; the task's binaries
  with `mise run rust:test:q -- -p <crate> -E 'binary(<name>)'`; `mise run rust:test:q -- -p <crate>` once per
  changed crate; `mise run check:bsl-sentinels`.
- Commit one unit of work: `git add <files>`, `PYTHONPATH=src mise exec -- git commit -q -F <file>`, then check
  that `git log --oneline -1` moved. The body ends with `Part of PER-371` and a `Co-Authored-By` line. Never
  `git add -f`; `mise run check:hygiene` before a commit that adds a file; a committed file under 1,048,576 bytes.
- No verdict on the long run. Markdown at 120 columns.

## Review Focus

1. **Money spent twice across sellers.** If a part's purse were the live cash, a household could spend at its
   first seller what its later sellers count on. Expected: the parts of a product never sum above the purse taken
   at its first market, and money carried with an unserved part is what that part did not spend. Test: Task 6,
   `the_parts_never_spend_more_than_the_purse` (a property), Task 16 `a_short_seller_takes_only_its_share`.
2. **A weight that reads the plan.** `potential_output` (`services/close.rs:527`) and the market's supply follow
   the plan and the funded asks; a weight read from them would feed on last period's custom. Expected: the weight
   reads people at work and machines only. Test: Task 3, `a_low_plan_keeps_the_weight`.
3. **The carry makes a market short.** Moved custom bid on top of a full market would raise its price for every
   buyer. Expected: carried units are admitted only into the room left after the market's own asks. Test: Task 7,
   `carries_take_only_the_room_left`.
4. **The compiler's opening reach is not the engine's.** The weight compares today's reach with the opening's; a
   compiler figure that differs from the engine's period 1 figure would cut or raise every weight from day one.
   Expected: equal for every reach row. Test: Task 12, `the_opening_reach_is_the_engine_s`.
5. **The census follows the dealing.** The census reads one seller a product (`tests/support/opening_census.rs`
   `purchases`, `SellersDiffer`) and is the builder's input. Expected: the census scenario has no side file, so
   it keeps one row a product and its pin. Test: Task 12 runs `the_census_does_not_follow_the_numbers` unchanged.

## File Structure

Engine, `rust/crates/babylon-material-circuit/`:
- `src/clearing/rule.rs`, `src/model.rs`, `src/lib.rs`: the two tables on `MarketClearingPolicy` and their row types
  (Task 2); the exports of Tasks 3 and 4.
- `src/wire/catalog.rs`: the catalog's tail of version 12 (Task 2).
- `src/catalog.rs`, `src/recurring/validation.rs`: rows unique by seller, shares and reaches checked (Task 2).
- `src/custom.rs` (new), `src/custom/{reach,split,purse,carry}.rs` (new): a seller's reach, the weight, the split
  (Task 3), the purse (Task 6), the carry (Task 7).
- `src/recurring/households.rs`, `src/tiers/records.rs`: goods order ids by seller (Task 4); intents, bids and
  receipts by row (Tasks 5 to 7).
- `src/tiers/lists.rs`: the household's list, one item a seller (Tasks 4 to 6).
- `src/services/{admission,tiers,close}.rs`: service requests, seats and carries by row (Tasks 5 to 7).
- `src/transition/state.rs`: opens `SharedCustom` beside the lists (Task 5).
- `src/adjustment/restart.rs`, `src/household_lifecycle/close.rs`, `src/collection.rs`: the engine's own readers
  (Task 8).
- As the lead rules: `src/recurring/households.rs`, `src/tiers/lists.rs`, or
  `rust/crates/babylon-tick/src/material_world/register.rs` with `babylon-persistence/tests/sql_material_bounds.rs`:
  the goods bound (Task 9).
- `tests/small_world.rs`, `tests/small_world/{support.rs, shared_custom.rs (new)}`: shuts and short (Task 16).

Persistence, `rust/crates/babylon-persistence/`:
- `tests/support/shared_custom_count.rs` (new) and one ignored test in `tests/national_household_units.rs`: the
  count and the try (Task 1).
- `src/observer_reader/household.rs`, `src/production_projection/{lifecycle,households}/*.rs`,
  `src/organizer_runtime/material_preview.rs`, `src/qualification_audit/production_renewal.rs`, and
  `tests/support/{household_accounts,national_household_controls,supply_chain}.rs`: readers sum over sellers
  (Task 10).
- `src/national_economy/opening/fund.rs`: the benefit by shares (Task 11).
- `src/national_economy/policy/{admission,builder_keys,game}.rs`: the side file's `[opening_custom]` table (Tasks 12,
  13).
- `src/national_economy/opening/{dealing,markets,templates}.rs`: the dealing, the rows, the shares, the reaches
  (Task 12).
- `src/national_economy/opening/pace.rs` (new), `opening/{actors,markets,templates,build}.rs`: the pace (Task 13).
- `tests/national_opening_pace.rs` (new): the recorder and its pin (Task 14).
- `tests/national_household_units.rs`: the scenario read with its side file (Task 12); the proof (Task 15).

Content: `content/scenarios/national-rebuilt/opening-custom.toml` (new): the switch (Task 12) and the pace table
(Task 14), beside the rebuilt scenario, which is not edited.

---

### Task 1: Count and try on the rebuilt country (test)

Commit `test(persistence): count and try shared custom on the rebuilt opening`.

**Why.** The lead's counts (27 November): 98,473 purchase rows with every seller of the own place and never fewer
than two, against `MAX_HOUSEHOLD_NEEDS` 131,072 (`model.rs:43`, `recurring/validation.rs:45`); goods 33,210 rows,
at three orders a row 99,630 hand-overs. Before a rule is fixed the lead needs every bound counted and the rounding
of C4 to C6 seen on the country's own rows (design section 7).

**What the 65,536 protects.** Read at `81d569253`:
- `recurring/households.rs:925` sits in `complete_household_orders`, the hand-over WITHOUT a market policy; the
  transition calls it only when `catalog.market_clearing.is_none()` (`transition/state.rs:1246-1255`). The rebuilt
  country never runs it.
- With a market policy, `complete_purchases` (`households.rs:688-783`) checks `check_order_principal_limits`
  (`transition/state.rs:103-124`: open retail orders at most `MAX_MATERIAL_CIRCUIT_ROWS`) for each sale, and retires
  every order at the end of its market: that bounds ONE market's sales, not a period's.
- NO REGISTER LIMIT BINDS THE REBUILT COUNTRY TODAY. The tick's register refuses any transition that has market
  clearings, household wants or tiers (`babylon-tick/src/material_world/register.rs:1900-1907`: "The stored records
  do not yet carry the market's receipt; a later change teaches them"), and the bench never calls the register
  (`tests/support/country_bench.rs`, its header: "No register checks"). The register's family limits
  (`receipt_row_limit`, `register.rs:1648-1663`: family 7 `local_fulfillments`, one per hand-over, and family 13
  `household_demand` at 65,536; family 6 `handling` 131,072; family 19, service performance, 196,608) bind on the
  day the register learns the market's receipts. That is later work (the game's own turn), and it is ruled there.
- The bounds that bind NOW are the engine's own: `check_order_principal_limits` for each market
  (`households.rs:699-707`), `MAX_SERVICE_RECEIPTS_PER_PERIOD` (`services/admission.rs:753`: performance rows, one
  per request, zero ones included), `MAX_HOUSEHOLD_NEEDS`, `MAX_SERVICE_CONNECTIONS` and `MAX_SERVICE_ORDERS`.

**The choices for the goods bound, for the day the register learns market receipts (this task picks none; it
counts, so that day's task has the figures):**
- (a) **Fewer orders a row:** a household's need and wants of one good at one shop handed over as one order. Touches
  the goods order ids (`households.rs:23-33`, `tiers/records.rs:13-25`), `Sale.want` and `use_at_purchase`
  (a want is used at once, a need goes to the pantry: one order must carry both parts), the want receipts that join
  by order id, the organizer reports that join by order id (`babylon-tick/.../organizer_reports.rs:140-170`), and
  the hours of Task 14h (`ceil` once an order: fewer orders hold back fewer hours).
- (b) **A want bought at fewer shops than a need:** wants of goods at the account's row of largest share only.
  Touches the list (want items by seller), the split (C4 for wants), the carry (C6 for wants), and the shop's asks
  (Task 15's 99% to 101% counts wants at one shop).
- (c) **A larger bound under schema 8:** family 7 (and 13 if demand goes by row) raised. Touches
  `receipt_row_limit`, `maximum_material_receipt_bytes`, `tests/sql_material_bounds.rs` (pins every family's
  limit), receipt storage. A larger stored tick is a change of the stored layout's bounds: it needs all three live
  database focuses (`reader`, `runtime`, `money_journal`). A limit by schema needs the receipt format to know the
  schema (`MaterialReceiptFormat`).

**Decision.** An ignored test, `count_and_try_shared_custom`, `#[ignore = "counts and tries shared custom on the
rebuilt country"]`, in `rust/crates/babylon-persistence/tests/national_household_units.rs` beside Task 14j's test
(that file already holds `Scenario::TwelveTrades`, its capture and the `include_bytes!` of the defines, which are
private to it), its prototype in the new `tests/support/shared_custom_count.rs`. It reads only public rows of the
compiled catalog and opening state (`CompiledEconomicOpening { catalog, state, .. }`). No `src/` change.

Where each figure is read (all public; the check of 27 November named them):
- purchase rows: the state's `recurring.household_purchases` (`principal_id`, `retailer_site_id`,
  `maximum_purchase`, `target_closing_stock`); needs `catalog.household_needs` (`required_quantity`); wants
  `catalog.market_clearing.wants_of(principal)` and `HouseholdWant::quantity(cohort)`;
- opening cash: `opening.households[].opening_cash`; places: `opening.households[].location` and
  `opening.sites[].location`;
- who sells what and at what price: `recurring.offers` (`unit_price`); shops: `catalog.merchants` of role Retail; a
  service's moment: `CommodityKind::PeriodService { stage }` in `catalog.commodities`;
- people's hours: `state.labor` (site, unit, period 1, `available`); labor and units a batch:
  `catalog.labor_coefficients` and `catalog.process_outputs`; machines' batches:
  `state.capacities[].available_batches`; the opening plan: `state.production_commitments` (planned batches of
  period 1); a shop's block: `catalog.handling_coefficients` (`hours_per_unit`, `units`);
- the paying order: `catalog.market_clearing.paying_order`; workplaces' service rows: `catalog.service_inputs` and
  `state.service_connections`; the areas: `NationalGamePolicy::parse(<the defines' text>)`, its public
  `country_services` and `place_services`.
`tests/support/country_sizes.rs` and `country_rules.rs` already read several of these: use them.

**Words used below.**
- PUBLIC PROVISION is a product with no place in `paying_order`. It is left out of everything here.
- The AREA of a product: the country for a product in `country_services` (utility, leisure, business services);
  the account's state for the other services (housing, household services); the account's own place for goods.
- An account's ASK of a product is what it uses a period: its need's `required_quantity`, at most the row's
  `maximum_purchase`, plus each want's `quantity` for the account's cohort. The first period's top-up of a pantry
  (`target_closing_stock` less the opening stock) is NOT in the ask; the print gives it as a total by good.
- A service seller's REACH, in the product's units: `min(machines' batches, floor(period 1 labor hours / labor hours
  a batch)) x units a batch`, for the process of the site whose output is the product; a process with no labor
  coefficient is limited by its machines only. A SHOP's reach is its period 1 labor hours (`merchant.labor_unit_id`);
  it is never turned into units.
- A workplace's ASK of a service at a provider, as the engine works it (`services/requirements.rs` `input_shares`,
  which is private, so the prototype does the same arithmetic): the requirement is the sum over the service's
  `catalog.input_coefficients` of the buyer's planned batches of period 1 times the quantity a batch; it is shared
  over the buyer's `catalog.service_inputs` rows of that service by `quantity_per_period` (floors, largest
  remainder, ties to the lower provider id), each share at most its row's `maximum_purchase`. Goods have no
  workplace asks at shops: a retail market holds households only.
- Every split is floors plus largest remainder. Ties go to the lower seller id among sellers and to the lower
  account id among accounts. Whole numbers only; a printed ratio or mean is in millionths, rounded down.

**The dealing** (C2 and C3; Task 12 builds the same rule in the compiler):
- GOODS. Each account's ask of a good is split over the shops of its place in proportion to their hours, the same
  proportions for each good. Nothing is cut for capacity: a place whose shops are asked more hours than they hold is
  what the place's pace is for (P2). Where every shop of the place has no hours, split equally. A shop's opening
  stock is not read: the compiler sizes it from its custom, and Task 12 sizes it again.
- SERVICES, place by place. `A` is the place's accounts' asks, `K` its sellers' reach. If `K >= A`, each account's
  ask is split over the place's sellers by reach. If `K < A`, each account gets `ask x K / A` (dealt over the place's
  accounts by largest remainder), split over the place's sellers by reach, and its REST goes on.
- THE REST. Room is a seller's reach less the units already dealt to it, never below 0. After every place's own
  dealing, accounts take turns, the largest rest first, then the lower account id. An account visits the places of
  its area in this order: the place of the seller it is dealt today, if that is another place; for a country area the
  other places of its own state by location id; then the remaining places of the area by location id. In a place it
  takes from the sellers with room in proportion to their room, never above it, and goes on while it has rest left.
- WHAT NO SELLER OF THE AREA HAS ROOM FOR is dealt over the sellers of the account's own place by reach (equally
  where all their reach is 0); where its place has no seller, over the rows it already holds by their size; an
  account that holds none keeps the seller it has today. So every unit is dealt and an account's rows sum to its
  ask. The print counts these units by product and state: they are the asks beyond the area's reach, which the pace
  (housing, household services) or the country's balance (the other three) must carry.
- C3. An account with one row whose area holds two sellers gets one unit at another seller, taken from its own row:
  the first seller in its visiting order. An account whose ask is 1 keeps one row. A row of 0 units is dropped.
- An area with no seller at all leaves the account's row of today.
- Carved accounts (donors, recipients, the support claimant) cannot be told apart from public rows; the prototype
  deals them like any account. Task 12 keeps them at one row (ruling 7), so its counts will be a little lower.
- The visiting order is the prototype's own; Task 12 uses the compiler's nearest (`network.nearest` over the places
  with room left, repeated, as `deal_by_room` walks). Its counts are printed beside these, never asserted equal.

**The try** plays period 1 for the SERVICES by arithmetic on the opening state. Goods are not moved: every shop of a
place is asked the same share of its hours by construction, and item 8 gives their hours. It asserts nothing about
the economy. For a service, `asks[s]` is the households' parts at `s` plus the workplaces' asks at `s`. In a market
that is short, every ask is cut in proportion, households' and workplaces' alike. That is for this count only: in the
engine the price rule decides who is cut.
- Case T (today, the anchor): the rows as compiled, one seller a product, nothing moved, supply R. Its figures are
  set beside what the lead read from a played period on 27 November: asks beyond a seller's reach were 14% of the
  asks of household services, 11% of housing and 8% of utility.
- Supply R: a seller serves at most its reach. Supply P: at most its plan's ceiling, `min(reach, planned batches of
  period 1 x units a batch)`. P is a ceiling, not the market's exact supply (the engine also reads inputs and what
  buyers can fund), and nothing is owed at the opening.
- Way F (forward): markets clear in the engine's order, by seller id. What an account's part lost in a short market
  goes to its next rows in seller order, into the room left after their own asks, never above it; what its last row
  cannot serve is unmet.
- Way O (order-free, before the markets open): where `asks[s] > supply[s]`, the excess, at most the households'
  parts there, leaves those parts in proportion to them. Each account offers what left to its rows at sellers with
  room, split by those rows' shares. A seller whose offers fit its room takes all; else its room is dealt over the
  offering accounts by their offers. Repeat while an account has units left and a row with room; at most as many
  rounds as the most rows an account holds. What is still left returns to the short rows it left, in proportion to
  what left each.
- Four cases beside T: R with F, R with O, P with F, P with O. Moved units are not cut for cash.
Way F is what the draft's Task 7 builds. It leaves a need unmet when the short seller is an account's last and an
earlier one had room, which the design does not allow (C6: "a need goes unmet only when all of an account's
sellers are short"; section 2: nothing may depend on the order of the sellers' ids). The cases show what each way
leaves before the lead rules.

- [ ] **Step 1: the test.** It prints, in this order, each item under a line `== <number> <name>`, at most 400
  lines in all (a long list is its count and its 10 largest), and asserts only that it ran:
  1. Rows: by product, domestic rows, accounts by rows held (1, 2, 3 to 5, 6 to 10, above 10), rows added by C3,
     rows dropped at 0, accounts whose ask is below their row count; the units no seller of the area had room for, by
     product and state; the pantry top-up by good; foreign and dependency rows (unchanged); the total against
     131,072 (`MAX_HOUSEHOLD_NEEDS`, and state storage family 33, `state_storage/layout.rs:135-145`).
  2. Service connections (households' new plus workplaces' as compiled) against `MAX_SERVICE_CONNECTIONS` 131,072.
  3. Share rows (rows of keys with more than one row) and reach rows (sellers with a share row).
  4. Markets: household goods markets and service markets (seller and product pairs), and the members of a market
     (the most, and the mean in millionths).
  5. Orders a period at period 1's asks, each against the ENGINE's bound that binds now and, beside it, the
     register's family limit that will bind later: goods hand-overs (rows times the need and want tiers with a part
     above 0) against family 7's 65,536 and family 6's 131,072; the most open orders in one goods market
     (`check_order_principal_limits`, with `MAX_MATERIAL_ORDER_PRINCIPALS`, `transition/state.rs:103-124`); goods
     demand receipts by row against family 13's 65,536; service requests (households' need and wants by row, plus
     workplaces') against `MAX_SERVICE_RECEIPTS_PER_PERIOD` 196,608, and those with a quantity above 0 against
     `MAX_SERVICE_ORDERS` 131,072; money transfers at two a sale against `MAX_MONEY_TRANSFERS_PER_PERIOD` 1,441,792.
     Want receipts have no register family today (the register refuses wants): print `none`.
  6. The try, for case T and the four cases, by service: the asks; the units asked beyond supply before the moving;
     the units moved; the units asked beyond supply after it; the households' units and the accounts left unmet.
     For every private service seller, asked over reach in millionths after the moving: by service the count below
     990,000, between 990,000 and 1,010,000, and above, and the 10 furthest each way with their site and place. By
     state, for housing and for household services: asked over reach in millionths (the pace's first figure): the
     count of states, the 5 highest and the 5 lowest. Money: for every account and product in the paying order, the
     posted cost of its ask against the money held for it (opening cash less the posted cost of the asks of the
     products before it in `paying_order`, never below 0; the period's own pay is left out, so this is an
     indicator): the count where the cost passes the money, and by product the sum of what passes.
  7. Rounding: for keys with more than one row, the purse split's remainder micros (largest, sum), the units split's
     remainder units (largest, sum), and the largest part over its share in millionths. The purse split BY UNITS
     against BY POSTED COST (units times the seller's posted price): the keys where the two differ by more than 1% of
     the purse, and the largest difference.
  8. The shops' hours: for every shop, its people's hours; the hours its orders are charged as the engine charges
     them (a ceiling of `quantity x hours_per_unit / units` for each order, the need and each want tier of each row:
     `merchant_admission.rs:48-61`); the orders; and the hours Task 14h's offer holds back, counted as
     `Offer::supply`'s callers count the orders (`price_needs` and `price_rungs` in `recurring/households.rs`: read
     them, and say in the hand-off how you counted). By place: charged over held and held back over held, in
     millionths: the count of places, the 5 highest and the 5 lowest; the 10 shops where the hold-back is the
     largest share of the hours.
  9. How long the test took, and anything it could not read (`could not read: <what>, <why>`).
- [ ] **Step 2: run it once**, in the background with an end marker, the log in the scratch directory: `mise run
  rust:test:q -- -p babylon-persistence --run-ignored ignored-only --no-capture -E
  'test(count_and_try_shared_custom)'`.
- [ ] **Step 3: the gate.** `cargo fmt --all --check`; clippy as the hook runs it (workspace, all targets, locked,
  warnings denied); `-p babylon-persistence -E 'binary(national_household_units)'` and `-E
  'binary(shipped_world_bytes)'` (no pin moves); `mise run check:hygiene`; `mise run check:bsl-sentinels` with no
  E-SENTINEL.
- [ ] **Step 4: commit** with the printed lines in the body, which ends `Part of PER-371`. The lead then fixes the
  way custom moves, the purse's weight, a shop's `able` and the bounds from the print, and amends Tasks 6, 7, 9 and
  12 before anything else is built.

### Task 2: Each row's opening share and each seller's opening reach (engine)

Commit `feat(material-circuit): a market policy may hold each row's share and each seller's reach`.

**Why.** C1 needs a row's opening share and C4 a seller's opening reach. Neither exists. D-a: they live where the
shipped world has nothing.

**Decision.** On `MarketClearingPolicy` (`clearing/rule.rs:14`): `pub household_shares: Vec<HouseholdPurchaseShare>`
and `pub seller_reaches: Vec<SellerOpeningReach>`, both canonical (sorted by their keys), empty by default.
- `HouseholdPurchaseShare { principal_id: FinalDemandPrincipalId, seller_site_id: SiteId, good_id: GoodId,
  unit_id: UnitId, weight: u64 }`, key `(principal_id, good_id, unit_id, seller_site_id)`. The share is a WEIGHT,
  not a count of units (the gate after Task 1): the rows of a key take its ask in proportion to their weights.
  The compiler writes weights that sum to 1,000,000,000,000 for a key, so a weight keeps its digits when it is
  cut for a smaller reach.
- `SellerOpeningReach { site_id: SiteId, good_id: GoodId, unit_id: UnitId, opening_reach: u64 }`: units a period for
  a service provider; hours for a shop (one row a shop and good, the same hours on each).
- `MarketClearingPolicy::shares_of(principal, good, unit) -> &[HouseholdPurchaseShare]` (a binary-searched run, as
  `wants_of`), `reach_of(site, good, unit) -> Option<u64>`.

**Where it lives and why no stored byte moves.** The policy is part of the catalog's bytes (`wire/catalog.rs`
`bytes`, the digest that travels with every state): adjustments, spare money, wants and scales are written there
behind version tags. The new tables follow the same form: `SHARED_CUSTOM_CATALOG_SCHEMA_VERSION: u16 = 12`, written
right after the domain bytes (after 10 and 11 where those are written) only when `household_shares` is not empty,
and a tail after the want scales' tail: the count of shares (`u32`), each row's 32+32+32+32 bytes and `u64`, then
the count of reaches and each row. Empty tables write no tag and no tail, so a schema 7 catalog writes today's
bytes. Unlike Task 14n's switch, these numbers decide what is bought, so they belong in the digest. The catalog is
captured as bytes, not as SQL rows: no stored layout changes, no live database focus is needed.

Validation (`catalog.rs` `validate_market_clearing`, and `recurring/validation.rs`):
- Purchase rows are unique on `(principal, good, unit, retailer)` (today `(principal, good, unit)`, `:135-137`); the
  set of keys still equals needs plus wants (`:145-151`). Two rows of one key: `DuplicateRow` today, accepted now
  only when the key has share rows.
- A key with more than one row has exactly one share row for each of its rows and the rows' `target_closing_stock`,
  `maximum_purchase` and `enabled` are equal; a key with one row has none; every share's seller has a reach row
  for the product; `weight > 0`; a reach of 0 under a share is refused. All refusals
  `FinalDemandInvariant`; more than `MAX_HOUSEHOLD_NEEDS` shares or reaches, `RowLimit`.
- Reach rows with an empty share table are refused (they would lie outside the digest: the tag is written only
  when there are shares).
- A share row for a product with no place in the paying order is refused: such a product's markets sort by seller
  first (`households.rs:327-338`, the key `(usize::MAX, seller, good, unit)`), so they are not contiguous, and Task
  6 needs a product's markets to be.
- The canonical order: `canonicalize` sorts purchase rows by `(principal, good, unit)` only
  (`recurring/validation.rs:23-24`), so two rows of a key would keep the order they came in. The seller's site id
  becomes the last part of that sort key (one row a key: the same order as today).

**Files:** `clearing/rule.rs`, `model.rs` (the two row types), `lib.rs` (exports), `wire/catalog.rs`, `catalog.rs`,
`recurring/validation.rs`, and their tests. The policy is written as a struct literal in about twenty places in
three crates (`git grep -n 'MarketClearingPolicy {' -- rust/crates`: the engine's sources and tests,
`babylon-circuit-worlds/src/doubled/catalog.rs`, `babylon-persistence` `opening/templates.rs` and
`tests/support/country_rules.rs`); each gains the two empty tables, as Task 14n's switch was added to them.

**Interfaces.** Later tasks read `shares_of` and `reach_of`. Task 12 writes both tables.

- [ ] **Step 1: the failing tests.** (a) `one_row_a_product_keeps_its_bytes`: a catalog of the market-clearing fixture
  with empty tables writes the bytes it writes today (compared with a literal digest taken before the change).
  (b) `shares_write_version_twelve`: the fixture with a key of two rows, shares 6 and 4, reaches 100 and 50: the
  bytes start with the domain, `0`, then `00 0c`; the tail holds `2` shares and `2` reaches in key order.
  (c) Refusals, one test each: a second row without shares; a share for a single row; a share with no reach;
  `weight == 0`; rows of one key with different caps.
- [ ] **Step 2: the types, the tail and the checks**, then `binary(market_clearing)`, the engine's default tests,
  `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 3: A seller's reach, a row's weight and the split (engine)

Commit `feat(material-circuit): a seller's reach and the split of an ask over its rows`.

**Why.** C4 needs "what a seller can make" from its people and machines, never its plan (D-e). The engine has no
such figure: `ServiceMarketReceipt.available_capacity` (`services/market.rs:52-60`) is machines only, and the stage's
supply is `potential_output` (`services/close.rs:527`), which follows the plan and the funded asks
(`production.rs:179-241`).

**Decision.** New module `custom.rs` with `custom/reach.rs` and `custom/split.rs`.
- `pub fn seller_reach(catalog: &MaterialCatalog, state: &MaterialCircuitState, period: u64, site: SiteId, good:
  GoodId, unit: UnitId) -> Result<u64, MaterialCircuitError>`. The caller names the period whose labor rows are
  read: the engine passes the period it plays, a test of the compiled opening passes 1 (the opening state holds
  period 1's rows). Below, `state.period` reads `period`. A service provider (the process output of `site`): `min(
  capacity::process_available(catalog, state, process, site, state.period), floor(labor.available /
  LaborCoefficient.quantity_per_batch)) x ProcessOutput.quantity_per_batch`, labor the `state.labor` row of
  `(state.period, site, coefficient.unit_id)` (0 when absent). A shop (a merchant): the `state.labor` row of
  `(state.period, site, merchant.labor_unit_id)` as `Offer::new` reads it before any owed order (`clearing/supply.rs`),
  in hours; its stock (an input) and its room are not read. Public, so Task 12's test can call it on the compiled
  opening. Read once a period, at the opening of the household moment (after `fund_attendance`).
- `pub(crate) fn row_weight(weight: u64, opening_reach: u64, reach: u64) -> Result<u64, _>`:
  `floor(weight x min(reach, opening_reach) / opening_reach)` in `u128`. Never above the share; 0 when shut.
- `pub(crate) fn largest_remainder(total: u128, weights: &[u128]) -> Result<Vec<u128>, _>`: the weights in seller id
  order; floors of `total x w / W`, the rest one each to the largest remainders, the lower index on a tie; all 0 when
  `W == 0`. `input_shares` keeps its own body (its caps differ) and its tests prove the two agree on a cap-free row.
- `pub(crate) struct SharedCustom` (in `custom.rs`), built by `SharedCustom::open(catalog, state)`: for every key with
  share rows, its rows in seller id order with their weights. `is_shared(key) -> bool`; `parts(key, total: u64) ->
  Result<Vec<(SiteId, u64)>, _>`. Nothing calls it yet: the items carry the `expect(dead_code)` of the Global
  Constraints, which Task 5 removes.

**Files:** `custom.rs`, `custom/reach.rs`, `custom/split.rs`, `lib.rs`, tests beside them.

**Interfaces.** Tasks 5 to 7 use `SharedCustom`, `parts`, `largest_remainder`; Tasks 12, 14, 15 use `seller_reach`.

- [ ] **Step 1: the failing tests.** `row_weight(60, 100, 50) == 30`, `(60, 100, 150) == 60`, `(60, 100, 0) == 0`.
  `largest_remainder(10, [3, 3, 1]) == [4, 4, 2]` (30/7 = 4 r 2, 30/7 = 4 r 2, 10/7 = 1 r 3: floors 9, the one left
  to the third). `largest_remainder(1, [1, 1]) == [1, 0]` (the tie to the lower id). `largest_remainder(5, [0, 0])
  == [0, 0]`. `parts` for an ask of 10 over shares 6 and 4, the second seller's reach halved (weights 6 and 2): 60/8
  = 7 r 4, 20/8 = 2 r 4, floors 9, the tie to the lower id: `[8, 2]`. `a_low_plan_keeps_the_weight`: a clinic whose
  `planned_batches` is 1 and whose people could run 6 has the reach of 6 batches. A shop: its period's labor hours.
- [ ] **Step 2: the functions**, the engine's default tests, `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 4: A goods order names its seller where a product has several (engine)

Commit `feat(material-circuit): a household's goods order names its shop when it has several`.

**Why.** Goods order ids leave the retailer out (`recurring/households.rs:23-33`, `tiers/records.rs:13-25`): two rows
of one product would share an order id, and `household_intents` refuses `DuplicateRow` (`households.rs:238-240`).
Service ids already carry the provider (`services/admission.rs:28-44`, `tiers/records.rs:28-45`).

**Decision.** `pub fn recurring_household_seller_order_id(period: u64, key: (FinalDemandPrincipalId, GoodId,
UnitId), seller: SiteId) -> OrderId` with the domain `babylon.recurring-household-order.v2\0` and the seller after
the key; `pub fn recurring_household_seller_want_order_id(period, key, seller, tier: WantTier) -> OrderId`, domain
`babylon.recurring-household-want-order.v2\0`. `pub(crate) fn household_order_id(period, key, seller, shared: bool)`
picks v2 when `shared`, v1 otherwise, and the same for wants. Every place that makes a goods need or want id calls
it (`household_intents`, `bare_want_intents`, `admit_household_orders`, `tiers/lists.rs` `need_item`/`want_item`).
One row: the v1 id, byte for byte.

Every place that works a goods order id out again from rows must call the same function with the row's seller and
whether the key has share rows, or it would silently stop matching the v2 orders. The check found six beyond the
makers: `households.rs:1065` (`consume_household_needs`) and `:1115` (`refuse_open_want_orders`) in the engine; in
`babylon-persistence`, `material_storage/descriptors.rs:75`, `material_storage/descriptor_controls.rs:21`,
`qualification_audit/economic.rs:382` and `qualification_audit/production_renewal.rs:486`. Find any other with
`git grep -n -E 'recurring_household(_want)?_order_id' -- rust/crates` and list each in the commit body with what
it now passes. So the picker is public: `pub fn household_order_id(..)` and its want twin.

**Files:** `recurring/households.rs`, `tiers/records.rs`, `tiers/lists.rs`, `lib.rs`, the four persistence files
above, tests.

**Interfaces.** Task 5 makes one intent per row with `household_order_id`.

- [ ] **Step 1: the failing tests.** A literal v1 id for period 3 and a fixed key, unchanged. Two sellers give two
  distinct v2 ids, each different from v1. The want ids likewise for both tiers.
- [ ] **Step 2: the functions and the callers**, `binary(market_clearing)`, the engine's default tests,
  `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 5: Each row asks its part; the list holds one item a seller (engine)

Commit `feat(material-circuit): a household asks each of its sellers its part`.

Leans on Task 14h (`Offer::supply` takes the orders of the market) and 14i (`LimitIndex`): a market's members and
rungs are counted after this task's split.

**Why.** With several rows each would ask the whole need: services `requests` (`services/admission.rs:105-147`)
takes `required.min(maximum_purchase)` for every row; `want_requests` and `bare_want_intents` take the first row of a
key (`admission.rs:164-169`, `households.rs:465-470`); `HouseholdLists` holds one item a product
(`tiers/lists.rs:476-500` `first_by_key`) and `settle` refuses a second settle (`:325-337`).

**Decision.**
- `SharedCustom::open` is called in `transition/state.rs` right after `HouseholdLists::open` (`:1665`) and handed to
  `sell_household_goods` (in `Selling`) and to `ServiceClose::new` (beside its lists).
- Goods: for a shared key, `household_intents` computes the product's `desired` once (its stock, the rows' common
  target) and `requested = desired.min(cap)`, then gives each row its `parts(key, requested)`, one `Intent` a row
  with `household_order_id(.., shared = true)`; `required_quantity`, `opening_stock` and `desired_quantity` are the
  product's on every row. A want's quantity of a shared key is split by `parts` the same way.
- Services: a shared key's need request is `parts(key, required.min(cap))`, one `Request` a row; each want of a
  shared key one request a row by `parts`. `first_by_key` and the first-row maps are replaced by the rows of a key.
- The list: `HouseholdLists.bare_needs` is keyed by product today and is keyed by seller as well, as the items
  are. Items keyed `(principal, tier, good, unit, seller)`; `rungs(principal, good, unit, seller, need)` and
  `settle(principal, good, unit, seller, bought, price)`. `reserve` is unchanged: it already leaves out the same
  product (`item.product() != want.product()`), and `cost_still` sums each part at its own seller's posted price.
- Demand receipts: one `HouseholdDemandReceipt` a goods row (its `retailer_site_id` and part as
  `requested_quantity`). Service grants stay summed by `(account, good, unit)` (`services/close.rs:343-353`).
- Each part still bids the live cash, as today. Task 6 replaces that; until then the engine's default tests and the
  shipped world do not reach a shared key.

**Files:** `transition/state.rs`, `recurring/households.rs`, `services/admission.rs`, `services/tiers.rs`,
`services/close.rs`, `tiers/lists.rs`, tests.

**Interfaces.** `SharedCustom` is in `Selling` and `ServiceClose`; Tasks 6 and 7 add its purse and carry.

- [ ] **Step 1: the failing tests** (engine, a household with two clinics and two shops, shares 6 and 4 each, full
  reach): the care need of 10 makes two requests of 6 and 4 with provider ids in them; a comfort of 5 makes 3 and 2
  (5 x 6 / 10 = 3 r 0, 5 x 4 / 10 = 2 r 0); a food need of 10 with a target of 2 and a stock
  of 0 asks 12 split 7 and 5 (72/10 = 7 r 2, 48/10 = 4 r 8: floors 11, the one left to the second); the list holds
  four care items (need and comfort at each clinic); a second clinic's reach at half makes the need 8 and 2. One row a
  product: every request, intent, rung and receipt equal to today's (the existing `market_clearing` literals).
- [ ] **Step 2: the change**, `binary(market_clearing)`, `binary(small_world)`, the engine's default tests,
  `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 6: Each part carries its share of the purse (engine, C5)

Commit `feat(material-circuit): each of a household's sellers sees its share of its purse`.

**Why.** Ruled 27 November (section 6): "The need still bids everything the household has, split among its
sellers by what it asks of each. A short clinic can take only its share of a patient's money." Today a bid's purse
is the live cash: `price_needs` and `price_rungs` (`households.rs:560, 607`), `services/tiers.rs` `seat_of`
(`:159`) and `fund_market` (`:317`).

**Decision.** In `custom/purse.rs`, on `SharedCustom`:
- `purse(&mut self, key, seller, live: Currency) -> Result<Currency, _>`: at the product's first market of the
  period (the first call for the key) the live cash is taken once as `P`, and split over the key's rows by the
  POSTED COST of what each row asks: its need part plus its want parts, in units, times the row's posted price
  (the gate after Task 1: 9,578 of 15,146 keys differ by more than 1% of the purse between a split by units and
  one by cost, because an account's sellers post different prices). `largest_remainder` in micros, ties to the
  lower seller id. So each part can pay the same fraction of its posted cost.
  Later calls return the row's share. The markets of a product WITH A PLACE IN THE PAYING ORDER are contiguous
  inside a moment (they are keyed `(place, seller, good, unit)`, `households.rs:327-338`, `admission.rs:398-422`;
  Task 2 refuses shares for a product without a place), so between a product's first and
  last market only that product spends, and a share is never above the live cash; a share above it is refused
  (`MarketClearingInvariant`).
- `reserve_part(key, seller, reserve: Currency) -> Result<Currency, _>`: a want rung's reserve (`lists.reserve` plus
  the tax ahead) split by the same posted costs, largest remainder in micros. A rung of a shared key bids with
  that part.
- An account with no asked units for a key has purse 0 at each row. One row: the live cash and the whole reserve,
  as today.
- The four call sites read `purse` and `reserve_part` for a shared key and today's figures otherwise.

**Files:** `custom/purse.rs`, `custom.rs`, `recurring/households.rs`, `services/tiers.rs`, tests.

**Interfaces.** Task 7 adds to the share what an earlier row did not spend.

- [ ] **Step 1: the failing tests.** Where nothing else is said the rows post one price, so a split by cost is a
  split by units. Two prices: purse $100, parts of 6 and 4 units at posted $10 and $15 cost $60 and $60: shares $50
  and $50 (by units they would be $60 and $40). Purse $100 and parts of 7 and 3 units: shares $70 and $30. Purse
  100 micros and
  parts of 1 and 2: 100/3 = 33 r 1, 200/3 = 66 r 2, floors 99, the micro left to the second: 33 and 67. A reserve of
  $10 over parts 7 and 3: $7 and $3. `the_parts_never_spend_more_than_the_purse`: a property over two to four rows,
  purses and posted prices drawn over a small range: the sum paid over a product's markets never passes `P`. The
  short clinic: cash $1,000, parts 6 and 4 at posted $10, clinic A supplies 3 (its plan; its reach is 6): A's price
  is the lowest above $10 at which `floor(600 / p) <= 3`, so $150.000001, and A is paid $450.000003 (under the whole
  purse it would be $250.000001 and $750.000003).
- [ ] **Step 2: the change**, `binary(market_clearing)`, `binary(small_world)`, the engine's default tests,
  `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 7: What a seller could not serve moves on (engine, C6)

Commit `feat(material-circuit): what a seller could not serve moves to the household's other sellers`.

**Why.** C6: "a need goes unmet only when all of an account's sellers are short", and nothing may depend on the
order of the sellers' ids (design section 2). Markets clear one after another and a market cannot clear twice
(`MarketTable::record` refuses a second row for a seller, `clearing/table.rs:103-118`). Moving forward in seller
order would strand what an account's LAST seller could not serve. Ruled at the gate after Task 1: custom moves
FORWARD, and a product's SHORT MARKETS CLEAR FIRST.

**Decision.** In `custom/carry.rs`, on `SharedCustom`:
- **The order.** For a product with share rows, the markets of a moment clear in the order of their shortage:
  `asks - supply` as a signed figure, the largest first, ties to the lower seller id. Asks are the members' own asks
  of the period (the households' parts and, for a service, the workplaces' requests). Supply is what the market
  offers (a service: its potential less what it owes, `services/admission.rs`; a shop: `Offer::supply` for the
  market's orders). Both are worked for every market of the product BEFORE any of them clears: a product's markets
  are different sellers, so one does not change another's supply. A product without share rows keeps today's order,
  so the shipped world keeps every byte. The product's markets stay contiguous (Task 2).
- **What moves.** After a row's market, what the row did not get of its need and of each want tier, and the money
  of its purse share (its share plus what it carried in) that it did not spend, go into the key's carry:
  `settle(key, seller, Settled { asked_need: u64, bought_need: u64, asked_wants: [u64; 2], bought_wants: [u64; 2],
  paid: Currency })`.
- **Where it goes.** At the key's next row in the clearing order, before that market is priced,
  `carry(key) -> Carry { need: u64, wants: [u64; 2], money: Currency }` is offered. ROOM is `supply - (the sum of
  the market's members' own asks)`, at least 0. If the carried units of all its members fit, each takes all; else
  the room is dealt over the members by their carried units, `largest_remainder`, ties to the lower account id.
  What a member takes raises that row's list item (`wanted`, `still`) and its request (`requested`) of the same
  tier, need first, BEFORE the market is priced, and its money is added to that row's purse. So `settle` and the
  performance receipt never see more bought than asked at a row (`tiers/lists.rs:333`, `services/model.rs:166,
  205`). What is not taken stays in the carry for the row after. Caps never cut: every row of a key carries the
  product's whole cap (Task 2, Task 12).
- After the key's last row the carry is dropped. What a HOUSEHOLD could not get is counted once for the product:
  asked less what all its rows served.
- **Whose demand it is.** Nothing is corrected. The units stay asked at the seller that could not serve them (its
  market was short and records it) and are sold at the seller that served them, so both sellers' next plans see
  them for one period (`recurring/firms.rs:539, 703`, `recurring/prices.rs:202`, `services/market.rs:214`,
  `adjustment/restart.rs:401`). Task 16 prints both plans.
- A service market offers what its seller's PLAN makes, less what it owes. A seller planned to its own asks has
  almost no room, so inside a period little moves; across periods custom moves by C4's weights.
- Goods and services alike; the ledger lives in `SharedCustom`, which crosses the goods moment and both service
  moments.

**Files:** `custom/carry.rs`, `custom.rs`, `recurring/households.rs`, `services/admission.rs`, `services/tiers.rs`,
tests.

**Interfaces.** Task 16's small world reads the result through receipts; Task 15 through the market records.

- [ ] **Step 1: the failing tests.** The short clinic of Task 6 continued: A (supply 3, asked 6) is the shorter and
  clears first, selling 3 of 6 for $450.000003; clinic B (posted $10, supply 20, its own ask 4) has room 16, takes
  the carry of 3 with $149.999997; the household bids 7 at B with $549.999997 and buys 7 for $70: the need of 10 is
  met. `the_order_of_ids_does_not_decide`: the same world with the two clinics' ids swapped serves every account
  the same units at the same prices. `carries_take_only_the_room_left`: at a market of room 5, two accounts carry 4
  and 3: 20/7 = 2 r 6 and 15/7 = 2 r 1, floors 4, the one left to the first: 3 and 2; the market is not short and its
  price is the posted one. What the key's last row could not serve is offered nowhere and the receipts show the
  need unmet by it. One row: nothing carried, today's order of markets, today's literals.
- [ ] **Step 2: the change**, `binary(market_clearing)`, `binary(small_world)`, the engine's default tests,
  `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 8: The engine's own readers of one seller a product (engine)

Commit `fix(material-circuit): the restart, the lifecycle and the collection read every seller of a product`.

**Why.** `adjustment/restart.rs:343-347` keeps the first retailer of a key (`first_by`) and prices an owner's need
there (`:853`); `household_lifecycle/close.rs:61-80` `rebase_purchases` sets every row's cap to the whole need
(right, by Task 2's equal caps); `collection.rs:253` requires one row of the donor's need (`one(..)`).

**Decision.** The restart: an owner's need of a shared key is priced at each row's posted price for its part
(`parts(key, quantity)` at the period's weights), summed. `rebase_purchases`: unchanged, plus a test that every row
of a key keeps one cap. The collection: the donor's rows of the need, which by Task 2 share their cap, target and
`enabled`; it reads the first and refuses rows that differ (`CollectionInvariant`). Carved accounts (donors,
recipients, the support claimant) get one row from the compiler (Task 12), so this path is a check.

**Files:** `adjustment/restart.rs`, `household_lifecycle/close.rs`, `collection.rs`, tests.

- [ ] **Step 1: the failing tests.** An owner with a care need of 10, parts 6 and 4 at posted $10 and $12: its need
  is $60 + $48 = $108 (today the first row's $100). Two rows with equal caps rebase together. One row: today's.
- [ ] **Step 2: the change**, `binary(restart_price_range)`, the engine's default tests, `shipped_world_bytes`,
  `national_household_units`. The adjustment bench's digests are not run here (one row everywhere there).
- [ ] **Step 3: commit.**

### Task 9: The goods bound, as the lead rules after Task 1 (engine)

Commit `fix(material-circuit): <as ruled>`.

**Built only if Task 1 shows a bound of the ENGINE passed** (item 5 of its print). No register limit binds the
rebuilt country today (Task 1). If no engine bound is passed, this task is NOT built: the lead files Task 1's
counts against the register's family limits with the register's own later task (the game's own turn), where
options (a) to (c) of Task 1 are ruled.

**Decision, if built.** The lead writes the ruled option into this task before run B reaches it. For each option
the step that follows is: (a) one order a row for a need and its wants: `Sale` carries `need` and `want` parts, the
hand-over credits only the need to the pantry and `use_at_purchase` takes the want part; (b) the wants of a shared
goods key go to its row of largest share (ties lower seller id) and `parts` is not applied to them; (c) a limit
moves under schema 8 with the test that pins it.

- [ ] **Step 1: the failing test** the ruled option names, on the engine fixture of two shops, with a figure from
  Task 1's print.
- [ ] **Step 2: the change**, the engine's default tests, `shipped_world_bytes`, `national_household_units`, and for
  (c) `mise run rust:test:q -- -p babylon-persistence -E 'binary(sql_material_bounds)'`.
- [ ] **Step 3: commit.**

### Task 10: The readers of the stored world sum over sellers (readers)

Commit `fix(persistence): readers of a household's purchases sum over its sellers`.

**Why.** C8: "What an account bought of a product is the sum over its sellers; the price it paid is the average by
units." Readers keep one row a key: `observer_reader/household.rs:485-504`; `production_projection/lifecycle/
period.rs:156-174`, `lifecycle/services.rs:199-214`, `households/projection.rs:213-230`,
`households/services.rs:73-101`;
`organizer_runtime/material_preview.rs:353-370`; `qualification_audit/production_renewal.rs:683-690`; and test
support `household_accounts.rs:202-224`, `national_household_controls.rs:451`, `supply_chain.rs:148`.

**Decision.** Each reader groups by `(principal, good, unit)` over every row and receipt of the key: quantities summed,
the price paid `floor(sum(quantity x price) / sum(quantity))` (0 units: the first row's posted price, as today's
reader shows it), the seller shown as the row of largest part (ties lower site id). No stored row and no column
changes. Already right and not touched: service grants (`services/close.rs:343-353`), organizer reports joining by
order id, the County Review's configured unit price, the hours ledger.

**Files:** the files above and their tests.

- [ ] **Step 1: the failing tests.** For each reader, a fixture with two rows of care (6 at $10, 4 at $12.50): bought
  10, paid `floor((60 + 50) / 10)` = $11 a unit, the seller the first. One row: today's output, byte for byte.
- [ ] **Step 2: the change**, then `-p babylon-persistence` (default tests), `shipped_world_bytes`,
  `national_household_units`.
- [ ] **Step 3: commit.**

### Task 11: The benefit is the needs at the account's own sellers, by their shares (compiler)

Commit `fix(economy): the benefit prices each need at the account's sellers by their shares`.

**Why.** C8 and ADR326 S3: "what its needs cost at its own sellers' prices, by their shares". `opening/fund.rs:
302-330` maps `(principal, good, unit)` to one seller and keeps the LAST row silently.

**Decision.** `purchases(builder)` maps a key to its rows `Vec<(SiteId, u64)>` (seller, opening share; one row with
share = the whole). `needs_cost`: a need's units are split by `largest_remainder` over the shares, each part times its
seller's opening `unit_price`, summed; then the existing rounding up to a micro and the share of 10,000. A key with
rows but no shares is `Policy`.

**Files:** `opening/fund.rs` and its tests.

- [ ] **Step 1: the failing test.** A need of 3 units over shares 2 and 1 at $5 and $8: 2 x 5 + 1 x 8 = $18 (today
  the last row's $24). One row: today's amount. On `Scenario::TwelveTrades` before Task 12 every amount unchanged.
- [ ] **Step 2: the change**, the opening's own tests, `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 12: The compiler deals each account its sellers (compiler)

Commit `feat(economy): an account buys from the sellers it reaches, by their shares`.

Leans on Tasks 14g (a shop's room), 14l and 14n (workplaces' restocking by shares, untouched here) and 14k (pools
fitted to the opening's own traffic: the shops' restocking follows the new shop totals).

**Why.** `opening/markets.rs` `households` (`:501-595`) writes one row and one connection an account and product;
`dealing.rs` `deal_services` and `deal_shops` deal whole buyers (`:792-900`).

**Decision.**
- **The switch.** A side file `content/scenarios/national-rebuilt/opening-custom.toml`, new, starting with
  `[opening_custom]` and `shared = true` (later Task 14's `[[opening_custom.pace]]` rows). The policy admits the table
  under schema 8 only (`policy/{admission,builder_keys,game}.rs`), as `NationalGamePolicy.opening_custom:
  Option<OpeningCustom>`, `OpeningCustom { shared: bool, pace: Vec<PaceRow> }`. `Scenario::TwelveTrades` in
  `national_household_units.rs` reads the defines and the side file joined (`defines + "\n" + side`), so the
  committed defines and `preset.rs` stay as they are. The census reads the defines alone: one row a product, its
  pin unchanged.
- **The dealing**, under `policy.trades == TradeSet::Twelve` and `shared`: `dealing::deal_shared(builder, providers,
  network) -> Result<SharedDealt>`, `SharedDealt = BTreeMap<(GoodId, UnitId, FinalDemandPrincipalId), Vec<(SiteId,
  u64)>>`, by Task 1's rule as the lead fixed it, "nearest" by `network.nearest(location, CargoClass::General, ..)`
  (`dealing.rs:603-611`) over the places with room left, repeated, as `deal_by_room` walks (`dealing.rs:385-455`).
  Public provision keeps `deal_services`' one row. Carved accounts take one row: their
  parent's seller of largest share, ties lower site id. Foreign and dependency accounts are as today.
- **The rows:** one `HouseholdPurchasePolicy` a dealt seller, each with the product's whole `maximum_purchase` and
  `target_closing_stock` (today's figures); one `ServiceConnection` a service row; the shops' `retail_requirements`
  summed by each row's share (a want of goods by its share as well), and so are `retail_hours` (`markets.rs:348`)
  and `retail_stock` (`:635`), which count whole accounts today. `check_bounds` and `check_service_bounds` as
  today; a share table past `MAX_HOUSEHOLD_NEEDS` is `Bounds`.
- **The tables:** `household_shares` for every key of more than one row; `seller_reaches` for every seller with a
  share, its `opening_reach` worked by the compiler from its own figures (a provider: `min(its machines' batches,
  floor(employed x hours a person / labor hours a batch)) x units a batch`; a shop: `employed x hours a person`).
  Both tables are written into the market policy AFTER the dealing, as `wire_wants` writes the wants
  (`build.rs:602-615`): the policy itself is built from the policy file alone in `Builder::new` (`build.rs:393`),
  before `markets::wire` (`:290`).

**Files:** `policy/{admission,builder_keys,game}.rs`, `opening/{dealing,markets,templates}.rs`, the side file,
`tests/national_household_units.rs` (the joined input), their tests.

**Interfaces.** Task 13 adds pace rows to `OpeningCustom`; Task 14 writes the side file; Task 15 plays it.

- [ ] **Step 1: the failing tests.** Pure: a place with sellers of reach 60 and 40 and accounts asking 30 and 20 gives
  18 and 12, then 12 and 8; a place with one seller of reach 30 and an account asking 40 takes 30 at home and 10 from
  the nearest place (room 60 - 30 = 30 and 40 - 20 = 20): 6 and 4; an account alone with one seller and an area of
  two gets 1 unit at the other. On `Scenario::TwelveTrades`: every domestic account's rows of a product sum to its
  ask; no row has a share of 0; every account with two sellers in its area holds two rows; the counts are printed
  beside Task 1's (the two use different "nearest", so they are not asserted equal);
  `the_opening_reach_is_the_engine_s`: for every reach row, `seller_reach(.., 1, ..)` on the compiled opening
  equals it.
  Without the side file: every row and byte as before this task.
- [ ] **Step 2: the dealing**, the opening's own tests, `the_census_does_not_follow_the_numbers` and the census tests
  unchanged, `shipped_world_bytes`, `national_household_units` (a pin of the rebuilt country may move once: list it),
  and the ignored `the_rebuilt_opening_closes_its_first_periods` (Task 14j) once, its print and the seconds of each
  period in the commit body. Above 60 seconds a period: stop and return blocked with the times (Global
  Constraints, Speed).
- [ ] **Step 3: commit.**

### Task 13: Each state's and place's pace in the compiler (compiler)

Commit `feat(economy): housing, care and the shops work at their own pace`.

**Why.** P1 to P3. One `RecipeTemplate` a trade (`opening/templates.rs:64-72`), one set of handling rows
(`actors.rs:533-548`), `own_price` divides by the recipe's units (`markets.rs:1127-1153`). A shop's block of 5 hours
per 52 units (`defines.toml:641-642`) moves in steps of 1/52, 1.9%.

**Decision.** `[[opening_custom.pace]]` rows: `{ process = "construction_housing" | "household_services", state =
"<two-digit fips>", pace_ppm = <u32> }` and `{ shops = "<hub geoid>", pace_ppm = <u32> }`; at most one row a pair;
others refused (`Policy`). New `opening/pace.rs`:
- `units_per_batch(n: u64, pace_ppm: u32) -> Result<u64>`: `round_half_up(n x pace_ppm / 1_000_000)`, at least 1.
  Every site of the trade in the state gets its own `ProcessOutput.quantity_per_batch`; its labor hours, machines
  and inputs a batch stay the country's (P1). A state with no row keeps `n`. THE SEAT: a site's figure is copied
  from its process's `RecipeTemplate` when the catalog is compiled (`economic_catalog/compile.rs:149-158`, not
  touched). So `templates.rs` makes one more template for each trade and state whose pace row is not 1,000,000:
  the trade's hours, machines and inputs a batch, its own output; a site's process names its state's template.
- `shop_block(handling: GameHandling, pace_ppm: u32) -> Result<GameHandling>`: `hours x 100` hours per
  `round_half_up(units x 100 x pace_ppm / 1_000_000)` units, so a step is 1/5,200 for food. Every shop of the place
  gets its own handling rows (the engine reads them by site already). A place with no row keeps the scenario's block.
- `own_price` takes the site's own units a batch: `p_s = floor((p x n x 10_000 + (w_s - w_n) x L x (10_000 + m)) /
  (10_000 x n_s))` (`div_euclid`); with `n_s == n` it is today's `p + floor(..)` exactly. A shop's charge is
  `handling_charge` on its own block. What its providers charge stays the country's figure (P3). Of the batch
  counts in `markets.rs`, `:326` reads the output's units a batch and takes the site's own; `:316` and `:714` divide
  by the labor hours a batch, which stay the country's. Two more readers take the site's own units a batch:
  `opening/financial.rs:507` (the opening receipts behind "every place opens even") and `opening/actors.rs:439`.
  `refuse_under_cost` stays on the national recipe (O5).
- The reaches and the dealing of Task 12 are worked at each site's own pace, so `the_opening_reach_is_the_engine_s`
  still holds and a state's dealt asks meet its reach.
- Power, leisure and offices' work have no pace row (P5); a row for them is refused.

**Files:** `opening/pace.rs`, `opening/{actors,markets,templates,build}.rs`, the policy files, tests.

- [ ] **Step 1: the failing tests.** `units_per_batch(1000, 1_043_210) == 1043`; `shop_block((5, 52), 970_000) ==
  (500, 5044)`; `(5, 52)` at 1,000,000 gives `(500, 5200)`. `own_price` for p $2.000000, n 1000, n_s 1043, a wage gap
  of $1.500000 an hour, L 97, margin 1,500: `floor((20,000,000,000,000 + 1,673,250,000,000) / 10,430,000)` =
  2,077,972 micros (at n_s 1000: 2,167,325, today's). The charge at $20 an hour on (500, 5044):
  `ceil(10,000,000,000 / 5044)` = 1,982,554 micros; on (500, 5200) 1,923,077, today's on (5, 52). A side file with no
  pace row compiles every byte of Task 12's opening.
- [ ] **Step 2: the change**, the opening's own tests, `shipped_world_bytes`, `national_household_units` (a pin of
  the rebuilt country may move once).
- [ ] **Step 3: commit.**

### Task 14: The pace recorder (test)

Commit `test(persistence): record each state's and place's pace from the first period`.

**Why.** P4: "A recorder plays the opening's first period, reads what each state's sellers and each place's shops
were asked and could make, writes the pace, and repeats until it rests."

**Decision.** `rust/crates/babylon-persistence/tests/national_opening_pace.rs`, ignored test
`record_national_opening_pace`, `#[ignore = "writes content/scenarios/national-rebuilt/opening-custom.toml; run once,
by name"]`. Round `k` (from pace 1,000,000 everywhere): compile `Scenario::TwelveTrades` with the side file of round
`k`, play period 1 (`RuleSet::AllSixWithBenefits`, as Task 14j), and for every pair read `asked` (the requested
units of the sellers' markets: services `ServiceMarketReceipt.requested_quantity`; shops the hours their orders are
charged as the engine charges them, `apply_handling`: a ceiling for each order, the need and each want tier of each
row) and `able` (services: `seller_reach` at period 1, summed; shops: their people's hours less the hours Task
14h's offer holds back, which is what the offer can hand over; the lead confirms this from item 8 of Task 1's
print). It prints what was admitted beside what was asked.
`pace_ppm(k+1) = round_half_up(pace_ppm(k) x asked / able)`. It rests when every pair's `asked / able` lies within
995,000 to 1,005,000 ppm; at most 8 rounds, else it fails and prints the last table. It writes the side file (the
`[opening_custom]` header kept, rows sorted) and prints its sha256. The non-ignored
`the_committed_pace_is_its_digest` asserts the file's text has `PACE_TEXT_SHA256`, as the census pins its text
(`national_opening_census.rs:21, 202`). Recorded again whenever the numbers change.

**Files:** `tests/national_opening_pace.rs`, the side file.

- [ ] **Step 1: the recorder and the pin test**; run the recorder once in the background; it prints each round's
  pairs out of band and the time.
- [ ] **Step 2: the pin**, `national_household_units` (a pin of the rebuilt country may move once: list it),
  `shipped_world_bytes`; `mise run check:hygiene`.
- [ ] **Step 3: commit** the file and the tests, the rounds' print in the body.

### Task 15: Day one is at rest (test, proof 1)

Commit `test(persistence): the rebuilt opening rests seller by seller on day one`.

**Decision.** `the_rebuilt_opening_rests_seller_by_seller` in `national_household_units.rs`, `#[ignore = "one
period of the rebuilt country"]`, beside Task 14j's test, reusing its run. For period 1 it asserts: every private
service seller (housing, household services, utility, leisure, business services; public provision left out, D-j)
and every shop with people at work is asked between 990,000 and 1,010,000 ppm of its `seller_reach` (`asked` as in
Task 14); `sum((clearing_price - quote_price) x sold_quantity)` over the period's short markets, all moments, is at
most 1% of `sum(quote_price x sold_quantity)` over every market. It prints the time of the period, what was
admitted beside what was asked, and the 10 sellers furthest from 1,000,000 ppm. Then
`binary(shipped_world_bytes)`, the ignored
`the_bench_digests_before_the_squares` of the same file, and the engine's adjustment bench
(`-p babylon-material-circuit --test adjustment_bench --run-ignored only`) once each, every digest as
committed after Task 14m (proof 4).

- [ ] **Step 1: the test, run once.** A seller outside the band is a FINDING: print it, keep the work, return
  blocked.
- [ ] **Step 2: commit** with the print in the body.

### Task 16: A seller shuts; a seller is short (test, proofs 2 and 3)

Commit `test(material-circuit): a household's custom moves when its clinic shuts or is short`.

**Decision.** `tests/small_world/shared_custom.rs`, included from `tests/small_world.rs`. `support.rs` gains a world
with a second clinic in the place (site index 4) and the household rows by seller with shares, and
`run_driven_sites(world, employed: impl Fn(u64) -> Vec<u64>)`, which `run_driven` calls (every existing literal
stays).
- `a_seller_that_shuts_hands_its_custom_on`: two clinics, shares 6 and 4 of each account; in period 3 clinic 2's
  people are 0. From period 3 clinic 1 is asked every account's whole need; no account's need of care goes unmet for
  want of a seller while clinic 1's reach covers it; clinic 2 is asked nothing.
- `a_short_seller_takes_only_its_share`: clinic 1 plans half of what it is asked with its people and machines
  whole; clinic 2's plan stands above its own asks by at least what clinic 1 cannot serve (the world sets its planned
  batches so: a service market offers only what its plan makes); in that period clinic 2 serves the rest, and
  clinic 1 is paid no more than each buyer's purse share for it. The test prints both clinics' plans for the next
  period and what, if anything, stayed unmet, and it is run with the short clinic as the lower id and as the
  higher id: no account's outcome may differ between the two.

- [ ] **Step 1: the tests**, `binary(small_world)` with every existing test unchanged, the engine's default tests.
- [ ] **Step 2: commit.**

## Ruled by the lead on 27 November, after the one check

1. **The goods bound.** No register limit binds today (Task 1). Task 9 is built only if an engine bound is passed.
   The register's family limits are ruled with the register's own task.
2. **C3 and zero shares:** as Task 1 has it. An account whose ask is 1 keeps one row; a row whose share rounds to 0
   is dropped; never fewer than two rows where the area holds two sellers and the ask is 2 or more.
3. **How custom moves inside a period:** forward, a product's short markets first (the gate after Task 1, R4).
   My first ruling (forward only, in seller order) did not stand against the design's own words.
4. **Moved custom takes only the room left** after a market's own asks; it never makes a market short.
5. **"Asked"** is the requested units before cash; the recorder and the proof also print what was admitted.
6. **The switch and the pace** live in the side file beside the rebuilt scenario, joined to the defines by the
   test support. A loader for the shipped path is later work (the game's own turn).
7. **A carved account keeps one row,** at its parent's seller of largest share.
8. **A shop's reach is its people's hours.** Its room is not read (Task 14g sizes the room to those hours).
9. **The pace is recorded now, and again after the builder's own run** (the stage 5 plan's Tasks 14e and 14f).
10. **Public schools and hospitals get the pace with household services** and keep their staff (ADR327, S4), until
    the agencies are built.
11. **The recorder rests at 0.5% a pair,** at most 8 rounds.

## The gate after Task 1 (28 November)

What the print showed (commits `bfd7574fe` and `8ddb164e7`; the print is in the first commit's body):
- The task's definition of an account's ask (its need plus each want's quantity in full) is NOT what sellers are
  asked: a want's quantity is what the account would take if it could pay. Counted so, households ask leisure
  for ten times its sellers' reach. The moved cases stand on those inflated asks and do not settle the two ways.
- With every account holding every seller of its place: purchase rows 83,759 against 131,072; service
  connections 85,848 against 131,072; service requests 190,386 against 196,608; service orders with a quantity
  164,306 against `MAX_SERVICE_ORDERS` 131,072, which does not fit if a period's orders stand at once.
- A seller's room ignored the workplaces' asks at it, so the dealt cases start worse than today for utility.
- A split of the purse by units and one by posted cost differ by more than 1% of the purse for 9,578 of 15,146
  keys. Task 14h's hold-back is 66,993 of 4,564,095,680 shop hours; it passes 1% of a place's hours in three tiny
  places.

Ruled by the lead from it:
- **R1.** A share is a weight. The dealing and the pace read each place's DAY-ONE FUNDED DEMAND of each product
  (what its households bought and could pay for in the played first period), written by the recorder into one
  committed table. Want quantities are never read as demand.
- **R2.** Every account of a place holds every seller of the place, by the same weights.
- **R3.** Task 9 raises the engine's bounds on service orders and receipts, the stored side keeping its own
  figures, if a reading of the code confirms that the bound binds and that no stored byte moves.
- **R4.** Custom moves forward inside a period, a product's short markets first (Task 7).
- **R5.** The purse is split by posted cost (Task 6).
- **R6.** A shop's "able" is what its offer can hand over: its hours less the hours the offer holds back.
- **R7.** A seller's room for households is its reach less the workplaces' asks at it.
- **R8.** The three services sold across the country are dealt so that every seller is asked the same share of
  its reach; a share outside 99% to 101% is brought to the Director (P5 gives those three no pace).

## Still to write before Tasks 9 and 12 to 15 are built

- Tasks 12, 13 and 14 around the one recorded table of day-one funded demand (R1, R2, R7, R8), checked once by an
  independent reader.
- Task 9 as R3, after the reading of the code.
- Task 15's proof on funded demand, with R6 for the shops.

## The rules and proofs, task by task

| Rule or proof | Task |
|---|---|
| C1 rows by seller, each with its opening share | 2, 12 |
| C2 whom an account reaches | 1, 12 |
| C3 never one seller alone | 1, 12 |
| C4 the split by weight, people and machines | 3, 5 |
| C5 each seller sees its share of the purse and the hold-back | 6 |
| C6 what a seller cannot serve moves on | 7 |
| C7 each market clears as today | 5, 6, 7 (no change to `clearing/`), 15 |
| C8 one household, one record; the benefit by shares | 5, 8, 10, 11 |
| C9 the shipped world keeps every byte | 2 to 13 (each runs `shipped_world_bytes`), 15 |
| P1 a seller's own pace | 13 |
| P2 by state, and by place for shops | 13, 14 |
| P3 the price follows the seller's own cost | 13 |
| P4 the recorder | 14 |
| P5 three services keep the country's pace | 13 |
| Proof 1 day one at rest | 15 |
| Proof 2 a seller shuts | 16 |
| Proof 3 a seller is short | 7, 16 |
| Proof 4 nothing else moved | every task; 15 runs the bench digests |
| Proof 5 the long run | not here (D-k; the opening design's section 8) |
