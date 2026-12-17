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
Tasks 2, 3, 6 and 7 carry those rulings (amendment 3). A reader checked Tasks 6 and 7 as amended, and a reader
read the engine's bounds on service orders; Tasks 6, 7, 9 and 12 to 15 are written from those findings and the
gate's rulings (amendment 4). A reader then checked Tasks 9 and 12 to 15 once against the code, and the lead
counted the saved rows of 27 November's played runs; those tasks are written again from both (amendment 5; the
section `Ruled by the lead on 28 November, after the check of the compiler tasks`). A second, narrow check of
the new parts followed; its findings are worked in, and Task 5b mends an error of the lead's in Task 3 that it
exposed. Tasks 2 to 5 are built (`6da79ce94`, `8a33dca4b` with `4b5591f96`, `3b4722906`, `0bb9a157d`); what their
builders handed over is in Tasks 5b, 6, 7 and 10 below.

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

**Tech Stack:** Rust (`babylon-material-circuit`, `babylon-persistence`, two stored bounds in `babylon-tick`), TOML. No
Python, no builder run, no file under `contracts/`.

**Spec:** `docs/superpowers/specs/2026-11-27-shared-custom-and-own-pace-design.md` (approved 27 November 2026),
rules C1 to C9 and P1 to P5, section 5 (proofs 1 to 4), section 6 (its question RULED: "Each seller sees its share
(Recommended)"; calls 1 to 7), section 7.
Record: `ai/decisions/ADR327_shared_custom_now_own_pace_agencies_as_agents.yaml` (S1, S2, S4).
Kept: ADR326 S3 (the benefit is each place's own cost) and S5 (three services cross state lines);
ADR312 P2 and P12 (public provision does not clear by price); ADR313 O5 as amended by ADR327; ADR314 A4 held.

**Build order:** run A: Task 1 alone, then the lead's gate (done). Run B: Tasks 2 to 5, then 5b and 6 to 9. Run C: Tasks
16, 10, 11 and 12 (the small world proves the engine's shared custom before the country is dealt on it). Run D:
Tasks 13 and 14 (the recorder runs last in D). Run E: Task 15.

## Global Constraints

- Work only in `/media/user/dev-ssd/worktrees/households-homes/babylon`, branch `codex/households-and-homes`; `cd`
  first in every command. Never push. No secrets, no `.env`, nothing read from `/media/user/data/babylon-data`.
- One cargo, mise or pytest process of yours at a time; never `-j`. Since 29 November this checkout builds in a
  folder of its own (host policy v15, ADR336), sharing 8 processors and 20 GB with one other checkout. Long runs go
  to the background with a log in the scratch directory and an `END <name> status=$?` marker, waited for on that
  marker.
- **Shipped bytes.** A policy of schema 7 gives every byte it gives today: catalog, opening, foundation, state,
  receipts. `binary(shipped_world_bytes)` of `babylon-persistence` never moves. If it must, stop and tell the lead.
- **One row a product is today's arithmetic** (C9): the same order ids, the same bids, the same receipts.
- **Every task that changes an engine or persistence crate runs** `binary(shipped_world_bytes)` and
  `binary(national_household_units)` of `babylon-persistence`.
- **Pins that may move:** a pin of the rebuilt country (`national_twelve_trades.rs`, `national_household_units.rs`,
  `national_rebuilt_opening.rs`) once in each of Tasks 12 and 14, listed in the commit body (Task 13 moves none:
  the committed side file holds no demand row until Task 14). Never: the shipped world's pins, the census pin
  `CENSUS_TEXT_SHA256` (`tests/national_opening_census.rs:21`), the adjustment bench's digests
  (`tests/adjustment_bench/`), any literal of `binary(market_clearing)` or `binary(small_world)`, a byte ceiling,
  SQL bound or family limit of the stored record.
- **Inputs, never outputs:** `content/scenarios/national-rebuilt/defines.toml`, the builder under `tools/`, the
  census `src/babylon/data/reference/economy/national_opening_census_v13.json.gz`, stage 1's tables.
- No file under `contracts/` is touched. `economic_catalog/preset.rs` and `economic_catalog/compile.rs` are not
  touched.
- **Speed.** A played period of the rebuilt country takes about 13 seconds before this plan. Every lookup this
  plan adds is a map or a sorted run built once a period, never a scan inside a market. Task 12 prints the seconds
  of each played period; above 60 seconds a period the builder stops and returns blocked with the times, and the
  lead profiles before the recorder (which plays period 1 up to twelve times) is run.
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
- `src/transition/state.rs`: opens `SharedCustom` beside the lists (Task 5); takes the reaches before attendance
  is funded (Task 5b).
- `src/adjustment/restart.rs`, `src/household_lifecycle/close.rs`, `src/collection.rs`: the engine's own readers
  (Task 8).
- `src/model.rs`, `src/services/model.rs`, `src/transition/state.rs` (a test), `tests/order_principal_limits.rs`,
  and `rust/crates/babylon-tick/src/material_world/register.rs` with its test `tests/recurring_receipt_wire.rs`:
  the bounds on a period's service orders and receipts, the stored side keeping its own (Task 9).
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
- `src/national_economy/opening/custom.rs` (new), `opening/{dealing,markets,build}.rs`: the dealing, the rows, the
  shares, the reaches (Task 12); the dealing that reads demand (Task 13).
- `src/national_economy/opening/pace.rs` (new), `opening/{actors,markets,templates,build}.rs`,
  `tests/support/economy_health.rs`: the pace (Task 13).
- `tests/national_household_units.rs`: the scenario read with its side file (Task 12); the recorder and its pin
  (Task 14); the proof (Task 15).

Content: `content/scenarios/national-rebuilt/opening-custom.toml` (new): the switch (Task 12) and the table of
day-one demand (Task 14), beside the rebuilt scenario, which is not edited.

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

### Task 5b: A seller's reach reads its people, not the hours its plan called in (engine)

Commit `fix(material-circuit): a seller's reach reads its people before the attendance plan`.

**Why.** C4: "The weight reads people and machines, never the seller's plan: a plan follows last period's custom
and would feed on itself." Task 3 reads the period's labor row "after `fund_attendance`", and `fund_attendance`
(`payments/attendance.rs:278-358`) sets that row's `available` to the hours ATTENDED: the attendance plan's
`planned_hours`, capped by the row and by what cash pays. So in every period after the first a seller that planned
fewer hours would lose that share of its weight, the loop C4 forbids; Task 3's test `a_low_plan_keeps_the_weight`
holds only because it writes the labor row by hand. The error is the lead's, in Task 3's text; the second reader
of the compiler tasks found it.

**As built.** `SharedCustom` lives in `custom/shared.rs`. Task 5 opens it in `close_funded_production`, just before
`HouseholdLists::open` and AFTER `fund_attendance`, and hands it by reference to `HouseholdLists::open`,
`sell_household_goods` and `ServiceClose::new`. Its builder saw the same thing from the other side: "a poor shop's
reach, and so its weight, falls with its cash".

**Decision.** A seller's people's hours are the period's labor rows AS THE PERIOD OPENS, before `fund_attendance`
changes them: what the members it employs offer this period. The transition takes every seller's reach there
(`SharedCustom::open`, or the reaches it reads, moves before the call of `fund_attendance`) and carries it to the
household moment and to both service moments; nothing else of `SharedCustom` changes. `seller_reach` keeps its
signature; its doc says that it is handed the state before attendance is funded, as the compiled opening's state
is. A member who offers no hours counts for none, so a workplace nobody works at weighs nothing. Machines as
before. One row a product: nothing reads a reach, and every byte is today's.

**Files:** `custom.rs`, `custom/reach.rs`, `transition/state.rs`, tests.

- [ ] **Step 1: the failing tests**, each through a played period (a transition, not a labor row written by hand)
  of a world with two clinics and share rows: Task 5's fixture, or the small world with a second clinic. (If you
  add that second clinic to `tests/small_world/support.rs`, add exactly what Task 16 describes, so that Task 16
  uses it.) `a_low_attendance_plan_keeps_the_weight`: a clinic whose attendance plan for the period is half its
  people's hours keeps its opening share of every account's ask (today its weight halves).
  `nobody_at_work_weighs_nothing`: its members offer no hours in the period: its weight is 0 and the other clinic
  is asked every account's whole part.
- [ ] **Step 2: the change**, `binary(small_world)`, `binary(market_clearing)`, the engine's default tests,
  `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 6: Each part carries its share of the purse (engine, C5)

Commit `feat(material-circuit): each of a household's sellers sees its share of its purse`.

**Why.** Ruled 27 November (section 6): "The need still bids everything the household has, split among its
sellers by what it asks of each. A short clinic can take only its share of a patient's money." Today a bid's purse
is the live cash: `price_needs` and `price_rungs` (`households.rs:560, 610`), `services/tiers.rs` `seat_of`
(`:159`) and `fund_market` (`:317`), `services/admission.rs` `price_stage_market` (its `purse` closure, `:549-557`)
and the branch of `funded_at_quotes` without a list (`:509-523`).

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
- SIX call sites read `purse` and `reserve_part` for a shared key and today's figures otherwise: `price_needs`,
  `price_rungs`, `seat_of`, `fund_market`, `price_stage_market`, and the branch of `funded_at_quotes` without a
  list. `funded_at_quotes(&self)` runs BEFORE `admit_stage` (`production.rs:437`, then `:453`) on a cloned list
  with scratch cash, and `purse` changes `SharedCustom` (its first call fixes `P`): so that pass works on its own
  clone of `SharedCustom`, and its `P` is the scratch cash. Without that the seller of the lowest id would spend
  the whole scratch cash and the later sellers' potential would be capped too low.

- As built by Task 5, `SharedCustom` is passed by reference and stored in neither `Selling` nor `ServiceClose`:
  this task adds what it needs there (it mutates it: `&mut`). And the list's `want_items` picks a version 1 or 2
  order id by `custom.is_shared(key)` where the intents pick it by `household_key_is_shared(catalog, key)`: both
  take the one from the catalog (one source), where the list has the catalog in reach.

**Files:** `custom/purse.rs`, `custom/shared.rs`, `recurring/households.rs`, `services/tiers.rs`,
`services/admission.rs`, `tiers/lists.rs`, tests.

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
FORWARD, and a product's SHORT MARKETS CLEAR FIRST. Checked once against the code by an independent reader, whose
findings are in the text below.

**Decision.** In `custom/carry.rs`, on `SharedCustom`:
- **Shortage.** For a market: `asks` is the sum, over the members that would bid (wanted units above 0 and a purse
  above 0), of all their rungs' wanted units (the need and each want; for a service the workplaces' requests too).
  `supply` is, for a service, `potential[key]` less `owed[key]` (`services/admission.rs`); for goods,
  `offer.supply(site, good, unit, orders)` with `orders` the bids of `price_needs` (`households.rs:570`) or the rungs
  of `price_rungs` (`:630-637`). Shortage is `asks - supply`, signed.
- **The order.** For a product with share rows, the markets of a moment clear in the order of their shortage, the
  largest first, ties to the lower seller id. The shortages of all the product's markets are worked at the
  product's first market, after the earlier products have cleared (a shop's hours are one pool for its goods,
  `clearing/supply.rs:204-207`, so an earlier product changes a later product's supply; sellers of ONE product
  never change each other's). That ordering pass clears and settles nothing: bids are built again after the carry.
  Only the walk over a product's run changes (`into_values()` at `households.rs:348`; the loop over
  `phase_markets` in `admit_stage`): the `by_market` key, `MarketTable::record` and the `LimitIndex` stay. A product
  without share rows keeps today's order, so the shipped world keeps every byte.
- **What moves.** After a row's market, the key's carry takes: what the row did not get of its need and of each
  want tier; the money of its purse share (its share plus what it carried in) that it did not spend (the purse
  used less price times units bought); and the RESERVE PARTS of its want rungs, one for Comfort and one for Luxury
  (there are exactly two tiers, `recurring/model.rs:105-108`). `Carry { need: u64, wants: [u64; 2], money: Currency,
  reserves: [Currency; 2] }`. A want rung bids only above its reserve (`tiers/lists.rs:281-285`), and the reserve
  protects the items ahead of it in other products: money that moved on without it could be spent twice.
- **Where it goes.** Money and reserves move WHOLE to the key's next row in the clearing order, whether or not that
  row takes any units: its purse is its own share plus the carried money, and each want rung's reserve is its own
  `reserve_part` plus the carried reserve of the same tier. Units move only into ROOM: `supply - (the sum of the
  market's members' own asks)`, at least 0, with `supply` worked for the order count AFTER the carry (the offer's
  hold-back grows with the orders, `clearing/supply.rs:163-167`). The room is dealt TIER BY TIER: the carried need
  of all members first, then Comfort, then Luxury; within a tier by carried units, `largest_remainder`, ties to
  the lower ACCOUNT id (this split is over accounts, not sellers). What is not taken stays in the carry for the row
  after. After the key's last row the carry is dropped: unspent money simply stays in the account's cash.
- **Raising and lowering.** What a member takes at row B raises B's figures BEFORE B's market is priced, and lowers
  A's, so each unit is counted once in the household's own records:
  - the list: `HouseholdLists::raise(principal, good, unit, seller, tier, n)` adds to B's item (`wanted`, `still`)
    and `lower(..)` takes from A's (a want's `wanted`, a need's `still`). Without the lowering the tier receipts
    would count a moved want twice (`tiers/records.rs:150-166, 204-210`: wanted 13 against bought 10 where the
    household got all 10) and A's `still` would go on reserving money for a unit already served at B.
  - goods: `intents[i].requested_quantity` of B's row is raised inside the loop over markets, before
    `sell_market`. `ClearedMarket` (`households.rs:400`) today drops what each member bought of each want tier: it
    returns them, since the carry needs them. `Selling` (`:392`) gains `&mut SharedCustom`.
  - services: requests are read through shared references for the whole phase (`admit_stage` takes
    `&[Request]`, `phase_markets` returns `Vec<&Request>`, and `Buyer`, `Taken` and `Cleared` hold `&Request`,
    `services/tiers.rs:14-33`), so nothing can change `requested` there. `SharedCustom` holds the moved units by
    order id and tier, and `Buyer::need`, `household_seat` (`tiers.rs:86`), `Taken.requested` (`tiers.rs:274`) and
    `book_order` read the request's figure plus that. (If indices into `&mut [Request]` come out simpler, use them
    and say so.) The market's own records are worked from the raised asks, so a performance receipt never shows
    more admitted than requested (`services/model.rs:166, 205`) and `ServiceMarketReceipt::validate` holds
    (`:207`).
- **Whose demand it is.** The MARKET records are not corrected: the units stay asked at the seller that could not
  serve them (its market was short and records it) and are sold at the seller that served them, so both sellers'
  next plans see them for one period (`recurring/firms.rs:658, 822`, `recurring/prices.rs:202`,
  `services/market.rs:214`, `adjustment/restart.rs:401`). Task 16 prints both plans.
- A service market offers what its seller's PLAN makes, less what it owes. A seller planned to its own asks has
  almost no room, so inside a period little moves; across periods custom moves by C4's weights.
- Goods and services alike; the ledger lives in `SharedCustom`, which crosses the goods moment and both service
  moments. `sell_household_goods` is 101 lines today (`households.rs:289-389`): the ordering step is its own
  function.

**Files:** `custom/carry.rs`, `custom.rs`, `recurring/households.rs`, `services/admission.rs`, `services/tiers.rs`,
`services/close.rs`, `tiers/lists.rs`, tests.

**Interfaces.** Task 16's small world reads the result through receipts; Task 15 through the market records.

- [ ] **Step 1: the failing tests.** The short clinic of Task 6 continued: A (supply 3, asked 6) is the shorter and
  clears first, selling 3 of 6 for $450.000003; clinic B (posted $10, supply 20, its own ask 4) has room 16, takes
  the carry of 3 with $149.999997; the household bids 7 at B with $549.999997 and buys 7 for $70: the need of 10 is
  met, and its list shows wanted 10, bought 10. `the_order_of_ids_does_not_decide`: the same world with the two
  clinics' ids swapped serves every account the same units at the same prices (compare SORTED receipts: transfers,
  fulfillments and handling rows come in clearing order). `carries_take_only_the_room_left`: at a market of room 5
  whose block is one unit, two accounts carry a need of 4 and of 3: 20/7 = 2 r 6 and 15/7 = 2 r 1, floors 4, the one
  left to the first: 3 and 2; the market is not short and its price is the posted one. `a_need_goes_before_a_want`:
  room 3, one account carries a need of 2 and another a comfort of 5: the need takes 2, the comfort 1.
  `a_reserve_moves_with_its_money`: a want rung that could not buy at A bids at B above its own reserve part plus
  A's, never below. What the key's last row could not serve is offered nowhere, the receipts show the need unmet by
  it, and the money is back in cash. One row: nothing carried, today's order of markets, today's literals.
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

### Task 9: The engine holds a period's service orders and receipts of several sellers (engine)

Commit `fix(material-circuit): room for the service orders of several sellers a household`.

**Why.** With every account holding every seller of its place, Task 1 counted 164,306 service orders with a
quantity in one period and 190,386 requests. The orders of BOTH service stages stand in `state.service_orders`
until `services.finish` (`transition/state.rs:1430-1459`; `services/close.rs:437-439` is the only place they
leave), and every push of an order with a quantity is first checked against `MAX_SERVICE_ORDERS` = 131,072
(`services/admission.rs:634-643`, `transition/state.rs:111`): the 131,073rd is refused with `RowLimit`. The requests
stand 6,222 under `MAX_SERVICE_RECEIPTS_PER_PERIOD` = 196,608 (`services/model.rs:150`), before the second rows of
C3 and before the rows a short place takes elsewhere (Task 13): that bound is passed too.

**Decision.**
- `MAX_SERVICE_ORDERS` becomes 262,144 (`model.rs:15`) and `MAX_SERVICE_RECEIPTS_PER_PERIOD` 393,216 (`6 x
  MAX_MATERIAL_CIRCUIT_ROWS`). What follows from them in the ENGINE follows: `MAX_MATERIAL_ORDER_PRINCIPALS`
  (`model.rs:24`), `MAX_WORKING_INVENTORY_ROWS` (`inventory.rs:12`), `MAX_WORKING_CARRYING_STOCKS`
  (`valuation/book.rs:22`), `MAX_COMPANY_BASIS_MOVEMENTS` (`valuation/company_basis.rs:80-82`). No encoded byte
  moves: a limit only refuses, and a count is written as the rows' own number (`wire/state.rs:106-110`). Tests
  that hold yesterday's figures follow: `tests/period_services/order_limits.rs:17` (`SERVICE_LIMIT`, which reads
  the constant from now on) and the literals at `inventory.rs:93` and `valuation/book.rs:361`, each listed in the
  commit body with its old and new value. `babylon-persistence` `production_observation/freight_orders.rs:41,
  66` reads twice `MAX_MATERIAL_ORDER_PRINCIPALS` as a count held in memory: it grows, and nothing pins it.
- THE STORED SIDE KEEPS ITS FIGURES. In `babylon-tick` `material_world/register.rs` the two family limits that read
  those engine constants (`:1653`, family 19, service receipts; `:1659`, family 38, company basis movements) read
  two constants of the register's own, `STORED_SERVICE_RECEIPTS_PER_PERIOD = 196_608` and
  `STORED_COMPANY_BASIS_MOVEMENTS = 1_769_472`, with one comment: the stored record's bounds are ruled when the
  register learns the market's receipts. So `maximum_material_receipt_bytes`, `MAX_MATERIAL_TICK_RECEIPT_BYTES`,
  the SQL bound (`current_schema.sql:1094`), `MAX_RECEIPT_STORAGE_BYTES` and every pin of them stay as they are.
  `babylon-tick/tests/recurring_receipt_wire.rs:263` reads the stored constant. The state layout holds its own
  literals already (`babylon-persistence` `state_storage/layout.rs:259`, `:103`) and is not touched. A period's
  orders are gone at `finish`, before a state is stored.
- `tests/order_principal_limits.rs:77` takes `identity(2 * FAMILY)` as a fresh service id, which the larger family
  now fills (the reserve would answer `DuplicatePurchase`, not the `RowLimit` it asserts): it takes an id above
  every family.

**Files:** engine `model.rs`, `services/model.rs`, `transition/state.rs` (the test), `tests/order_principal_limits.rs`,
`tests/period_services/order_limits.rs`, the two literals in `inventory.rs` and `valuation/book.rs`;
`babylon-tick` `src/material_world/register.rs`, `tests/recurring_receipt_wire.rs`.

- [ ] **Step 1: the failing tests.** In `transition/state.rs`: `check_order_principal_limits(0, 0, 131_073)` is
  `Ok` and `(0, 0, 262_145)` is `RowLimit` (today the first is refused; the monetary book checks only the combined
  bound, `accounts.rs:466`, so the test belongs here). The receipts bound is checked inline on a whole state
  (`services/admission.rs:335, 754`), and a state of 200,000 requests is no unit test: assert
  `MAX_SERVICE_RECEIPTS_PER_PERIOD == 6 * MAX_MATERIAL_CIRCUIT_ROWS`; Task 12's played period proves the rest.
  In `babylon-tick`: the two family limits are the literals 196,608 and 1,769,472.
- [ ] **Step 2: the constants and the test's id**, then the engine's default tests, `-p babylon-tick` (default
  tests: every byte ceiling and pin as it is), and of `babylon-persistence` `binary(shipped_world_bytes)`,
  `binary(national_household_units)`, `binary(sql_material_bounds)` and the library's own tests (`--lib`: the
  envelope's pins). If any pin, byte ceiling or SQL figure moves, stop and return blocked=true with it.
- [ ] **Step 3: commit.** No live database focus is run for this task: no stored figure moves.

### Task 9b: What the reviewers of Tasks 5b to 9 left open (engine)

Commit `fix(material-circuit): the carry scans nothing inside a market`.

**Why.** The reviewers approved Tasks 5b to 9 and left findings that a Global Constraint or the plan's own text
names. They are mended before a world deals several sellers. Added on 28 November, after run B2.

**Decision.**
1. `pass_on_market` (`recurring/households.rs`) filters the market's wants once for every member
   (`wants.iter().filter(..)`): members times wants inside one market. It reads each member's bought want units
   from a map built once for the market, as `price_rungs` does (Global Constraints: never a scan inside a market).
2. `restart_stopped` (`adjustment/restart.rs`) is 112 lines. It is split so that no function is over 100 lines,
   with no change of behavior.
3. `the_order_of_ids_does_not_decide` compares the SORTED money transfers, fulfillments and handling rows of the
   two worlds, mapped by role, as Task 7's text asks; today it compares a count and two triples.
4. A played test asserts Task 7's sentence: what the key's last row could not serve is offered nowhere, the
   receipts show the need unmet by it, and the money is back in cash.
5. `tiers/lists.rs` `want_items`: a `debug_assert_eq!` between its two sources of "shared" (the custom and the
   catalog), so that they cannot drift apart unseen.
6. `tests/order_principal_limits.rs`: the fresh service id is derived from `MAX_SERVICE_ORDERS`, not written as
   `4 * FAMILY`. `babylon-tick` `register.rs`: each of the two stored constants of Task 9 has its own comment.

Nothing of any world moves; no pin, digest or literal moves; a world with one row a product keeps every byte.

**Files:** `recurring/households.rs`, `recurring/households_tests.rs`, `tiers/lists.rs`, `adjustment/restart.rs`,
`tests/order_principal_limits.rs`, `babylon-tick` `src/material_world/register.rs` (comments only), tests.

- [ ] **Step 1: the tests** of decisions 3 and 4. If the test of decision 4 shows the engine wrong, that is a
  FINDING: keep your work and return blocked=true.
- [ ] **Step 2: the change**, the engine's default tests, `binary(restart_price_range)`, `babylon-tick`'s
  default tests, `shipped_world_bytes`, `national_household_units`.
- [ ] **Step 3: commit.**

### Task 10: The readers of the stored world sum over sellers (readers)

Commit `fix(persistence): readers of a household's purchases sum over its sellers`.

**Why.** C8: "What an account bought of a product is the sum over its sellers; the price it paid is the average by
units." Readers keep one row a key: `observer_reader/household.rs:485-504`; `production_projection/lifecycle/
period.rs:156-174`, `lifecycle/services.rs:199-214`, `households/projection.rs:213-230`,
`households/services.rs:73-101`;
`organizer_runtime/material_preview.rs:353-370`; `qualification_audit/production_renewal.rs:683-690` and
`qualification_audit/economic.rs:382` (its insert by key refuses a second row of a key, `Refusal::Duplicate`); and test
support `household_accounts.rs:202-224`, `national_household_controls.rs:451`, `supply_chain.rs:148`.

**Decision.** Each reader groups by `(principal, good, unit)` over every row and receipt of the key: quantities summed,
the price paid `floor(sum(quantity x price) / sum(quantity))` (0 units: the first row's posted price, as today's
reader shows it), the seller shown as the row of largest part (ties lower site id). No stored row and no column
changes. Task 4 left three readers that hold no catalog passing `shared = false` to the order-id picker: the two
audit readers (`production_renewal.rs`, `economic.rs`) now know a key's sellers from the rows they sum and pass the
truth; `material_storage/descriptors.rs` writes a version 2 id as a 33-byte literal, which loses nothing
and stays. Already right and not touched: service grants (`services/close.rs:343-353`), organizer reports joining by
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

### Task 12: The compiler deals each account the sellers of its place (compiler)

Commit `feat(economy): an account buys from every seller of its place`.

Leans on Tasks 2 to 9 (the engine's rows by seller; Task 9's bounds: a played period makes about 164,000 service
orders and over 190,000 requests), and on the stage 5 plan's Tasks 14g, 14l, 14n and 14k (the shops' restocking
and the pools follow the new shop totals).

**Why.** `opening/markets.rs` `households` (`:502-595`) writes one row and one connection an account and product;
`dealing.rs` deals whole buyers by persons (`buyers` `:662-710`, `deal_shops` `:792-837`, `deal_services`
`:843-910`). Gate R2: every account of a place holds every seller of the place, by the same weights. Gate R7: a
seller's room for households is net of the workplaces' asks.

**Decision.**
- **The switch.** A side file `content/scenarios/national-rebuilt/opening-custom.toml`, new: `[opening_custom]` and
  `shared = true`. The policy admits the table under schema 8 only (`policy/{admission,builder_keys,game}.rs`), as
  `NationalGamePolicy.opening_custom: Option<OpeningCustom>`, `OpeningCustom { shared: bool, room_ppm: Option<u32>,
  country_pace: Option<bool>, demand: Vec<DemandRow> }` (Task 13 reads the last three; here a `room_ppm`, a
  `country_pace` or a demand row is `Policy`).
  `Scenario::TwelveTrades` in `national_household_units.rs` reads the defines and the side file joined (`defines +
  "\n" + side`), so the committed defines and `preset.rs` stay as they are. The census reads the defines alone:
  one row a product, its pin unchanged.
- **Words** (all worked in `markets::wire` BEFORE `households`, `:170`; none reads a price or a household row).
  - A service seller's REACH is Task 3's figure as the compiler works it: `min(its machines' batches of period 1,
    floor(labor hours / labor hours a batch)) x units a batch`. Labor hours are `ActorContext.employed x
    policy.work_hours_per_person`; labor hours a batch `recipes[f].labor_hours_per_batch`; the machines' batches
    are the sum over the site's cohorts of `min(units x batches_per_unit_per_period, remaining_service_batches)`,
    by `equipment.rs`'s own cohort sizing, as `economic_catalog/compile.rs:256-262` installs them
    (`equipment::wire` itself runs later, `:182`). A fallback retailer (`:233-302`) makes its own product with the
    hours its retailing leaves (`:304-341`): its labor hours here are net of those.
  - The WORKPLACES' ASKS at a seller come from the rows `producers` later writes (`:177`, `push_service_input`
    `:839`): `dealt`, `dealing::exports` and `dealing::service_rows`, the rows of buyers abroad included. A buying
    workplace's requirement of an input is `ActorContext.planned_batches x recipes[f].inputs[key]`, shared over its
    rows by the rule of `services/requirements.rs` `input_shares` (caps = the rows' caps). `dealing::exports` is
    called today from `producers` (`:726`), after `households`: call it once before, and hand its result down (it
    only fills the `preferences.services` cache).
  - A seller's NET REACH is its reach less the workplaces' asks at it, never below 0.
  - A shop's reach is its hours, `employed x hours a person` (a fallback retailer's: its retail hours). Its net
    reach is those less the hours its offer can lose (gate R6), counted from above: for each of its goods whose
    block holds more than one unit, one hour for every rung an account holding a row at it can bid (one for its
    need and one for each want item of the good in its list: `tiers/lists.rs:267-289`). The engine holds back
    `orders - 1` hours in each good's market (`clearing/supply.rs:163-174`) and rounds each sale's hours up
    (`:205`), and it counts only the accounts with cash and a wish: this figure is never under the engine's.
- **The dealing** (new `opening/custom.rs`, `deal_shared(builder, ..) -> Result<SharedDealt>`, `SharedDealt =
  BTreeMap<(GoodId, UnitId, FinalDemandPrincipalId), Vec<(SiteId, u64)>>`), under `TradeSet::Twelve` and `shared`,
  for each account of the country that is not carved and each product other than public provision:
  - one row for every seller of the product in the account's own place whose reach is above 0, with weights in
    proportion to net reach; where every net reach in the place is 0, in proportion to reach. A seller of reach 0
    holds no row, and a place whose sellers all have reach 0 counts as a place with no seller;
  - where its place has no seller of the product, the one seller today's chain gives it (`markets.rs:522-526`);
  - C3, for SERVICES only (a household's shop must be in its own place: `recurring/validation.rs:203-205`): an
    account with one row of a service, whose area holds another seller of reach above 0, gets a second row at the
    seller of largest net reach (ties to the lower site id) in the nearest other place of the area that holds one.
    The area is the state for housing and household services; for utility, leisure and business services the
    places of its own state come first, then the country's. `network.nearest` (`routes.rs:99`) takes
    `CargoClass::General` and gives a LOCATION among those it is handed; where it gives none, the place of the
    lowest key. The second row's weight is 1,000,000, taken from the first row;
  - a key's weights sum to 1,000,000,000,000 (largest remainder, ties to the lower seller id); a row whose weight
    comes to 0 is dropped.
  Every account of a place so holds the same sellers by the same weights. Public provision keeps `deal_services`'
  one row. A carved account takes one row: its parent's seller of largest weight, ties to the lower site id.
  Accounts of a dependency or of a region abroad are as today.
- **The rows:** one `HouseholdPurchasePolicy` a dealt seller, each with the product's whole `maximum_purchase` and
  `target_closing_stock` (today's figures); one `ServiceConnection` a service row; the sort of the purchase rows
  (`markets.rs:196-198`) takes the seller as its last key. What sizes a shop from its custom takes each account's
  figure by its weight at the shop (largest remainder over the account's rows): `retail_requirements` and
  `retail_stock` (`:636`). `retail_hours` (`:349`) serves only a fallback retailer, the one shop of its place, and
  stays.
- **The tables:** `household_shares` for every key with more than one row (its weights); `seller_reaches` for every
  seller with a share row, `opening_reach` = its REACH (not the net figure: C4 compares what the seller can make
  with what it could at the opening; a fallback retailer's is what the engine reads, all its hours). Both are
  written into the market policy at the END of `markets::wire`, after `shop_offers` and before the sorts
  (`:187-198`), so that `financial::wire` and `fund::wire` (`build.rs:293`) read them: Task 11's benefit refuses a
  key of several rows without shares. `check_bounds` and `check_service_bounds` as today; a share table past
  `MAX_HOUSEHOLD_NEEDS` is `Bounds`.
- **The played periods' print** (`print_first_period`, Task 14j) gains the split by scope: for each moment and
  each of the country, the dependencies and abroad (`economy_health::scope`), the short markets, their supply,
  their demand at the posted price, what they were paid above posted prices and the posted value of what they
  sold; and the fifteen markets paid most above, each with its place and product.

**Files:** `policy/{admission,builder_keys,game}.rs`, `opening/{custom,dealing,markets,build}.rs`, the side file,
`tests/national_household_units.rs` (the joined input, the print), their tests.

**Interfaces.** Task 13 reads `OpeningCustom.room_ppm`, `country_pace` and `demand`, and replaces the weights where
the table is present; Task 14 writes the side file's rows; Task 15 plays it.

- [ ] **Step 1: the failing tests.** Pure: a place with sellers of net reach 60 and 40 gives every account of the
  place the weights 600,000,000,000 and 400,000,000,000; a seller of reach 100 with workplaces' asks of 40 has a net
  reach of 60; a place whose sellers all have a net reach of 0 and reaches 30 and 10 gives 750,000,000,000 and
  250,000,000,000; a seller of reach 0 beside one of reach 10 holds no row; an account whose place holds one seller
  of a service, with another in its area, holds 999,999,000,000 and 1,000,000; an account whose place holds one
  SHOP holds that shop alone; a carved account holds one row; two rows of a key are written in seller order. On
  `Scenario::TwelveTrades` with the side file: every account of the country that is not carved holds a row for
  every seller of its place with a reach, of every product but public provision; every key's weights sum to
  1,000,000,000,000; the counts of rows, connections, share rows and reach rows are printed beside Task 1's (83,759
  purchase rows, 85,848 connections); `the_opening_reach_is_the_engine_s`: for every reach row,
  `seller_reach(.., 1, ..)` on the compiled opening equals it. Without the side file: every row and byte as before
  this task.
- [ ] **Step 2: the dealing**, the opening's own tests, `binary(national_opening_census)` unchanged,
  `shipped_world_bytes`, `national_household_units` (a pin of the rebuilt country may move once: list it), and the
  ignored `the_rebuilt_opening_closes_its_first_periods` (Task 14j) once, read with the side file, its print and
  the seconds of each period in the commit body. A refusal with `RowLimit` or above 60 seconds a period: stop and
  return blocked with which bound or the times (Global Constraints, Speed).
- [ ] **Step 3: commit.**

### Task 13: The opening follows each place's own day-one demand (compiler)

Commit `feat(economy): the opening follows each place's own day-one demand`.

**Why.** Gate R1: want quantities are not demand; the dealing across places and the pace read what each place's
households BOUGHT AND COULD PAY FOR on day one, which only a played period gives (Task 14 records it). P1 to P3:
housing, care and the shops work at their own pace and price. C2: what a place's sellers cannot make for its
households comes from sellers with room elsewhere in the product's area. Gate R8: the three services sold across
the country are dealt so that every seller is asked the same share of its reach. Counted on the saved rows of 27
November's played runs: a market that opened short by one part in two thousand paid nine times its posted price (a
need bids the whole purse, and a purse holds savings); and the regions abroad, one seller a product each, opened
short of leisure by 2% to 6% and paid a hundred times the posted price. So the pace leaves a little room at every
paced seller, and it reaches the dependencies and the regions abroad. One `RecipeTemplate` a trade today
(`opening/templates.rs`), one set of handling rows (`actors.rs`), `own_price` divides by the recipe's units
(`markets.rs`). A shop's block of 5 hours per 52 units moves in steps of 1/52, 1.9%.

**As Task 12 built it** (read on 28 November against `57257c77b`; the lines of this task were written before
it, so names bind and line numbers do not). `markets::wire` runs: `luxury_scales`, `open_prices`,
`local_retailers`; `post_offers`, ONE loop that posts every site's price and offer (`site_price`,
`value_output_stock`, `set_offer`) and collects the providers by product (`sites_by_good`, sites with people at
work); `ProviderLocations`; `deal_services`, `deal_shops`, `dealing::exports`; `custom::deal`
(`workplace_asks`, then `Reaches::read` with `read_shops` and `held_back`, then `deal_shared`); `households`,
`producers`, `equipment::wire`, `deal_goods`, `shop_offers`, `open_at_restocking_target`;
`shared.write_tables`; the sorts and the bounds. Nothing between `post_offers` and `custom::deal` reads a price
or an offer; the first readers of posted prices are `service_cash` (inside `producers`), `equipment::wire` and
`shop_offers`. `site_price(builder, actor)` is called once, in `post_offers`; `own_price(trade, national,
site_wage, national_wage, recipe)` divides by the recipe's `output_units_per_batch`, the country's;
`handling_charge(handling, wage)` is called in `retail_stock` on the scenario's block. In `custom.rs`,
`service_reach`, `net_reach` and `shop_net_reach` work in units at the country's units a batch;
`service_figures` gives `reach`, `net` and `engine` (the engine's own figure). `OpeningCustom { shared, room_ppm,
country_pace, demand }` is admitted by the policy, and `room_ppm`, `country_pace` or a demand row is refused
today with `NationalGamePolicyError::Profile("opening_custom")` (`policy/builder_keys.rs`).

**Decision.** `[opening_custom]` gains `room_ppm` (0 to 20,000), `country_pace` (true or false) and
`[[opening_custom.demand]]` rows `{ place = "<the place, as the opening prints its location>", product = "<the
commodity's key>", units = <u64> }`. The
products are the eight that households or workplaces buy, public provision left out: `food`, `materials`,
`consumer_goods`, `utility`, `housing`, `household_services`, `business_services`, `leisure`. The table is whole or
absent: with one row present, `room_ppm` and `country_pace` are present and every place the opening has (the
country's, the dependencies', the regions abroad) has a row for each of the eight (0 is a row). A table that is
not so is refused where it can be seen: a pair twice, an unknown product, `room_ppm` out of its range, rows
without the two settings, or a setting without rows when the policy is read
(`NationalGamePolicyError::Profile("opening_custom")`, the refusal Task 12 gives all three keys today); an
unknown place or a missing pair by the compiler, which alone knows the opening's places
(`NationalOpeningError::Policy`). Task 12's two tests in `tests/national_game_policy.rs` (the keys refused; the
committed file read as `None`, `None` and no row) are rewritten to this.
With no demand row Task 12's opening is compiled byte for byte. With the table:

1. **Areas.** A place of the country belongs to its state and to the country. A dependency and a region abroad
   are each a place, a state and a country of their own (each holds one place, one seller a trade, one shop and
   one pooled household account). `dealing::state()` (`dealing.rs:149-154`) answers only for a county, and its
   callers read `None` as abroad: it is NOT extended. A new `area(location)` gives a place's state key and
   country key (a county: its state and the country; a dependency or a region: itself, twice).
2. **What is paced, and over which area** (new `opening/pace.rs`):
   - the shops of a place (their goods together, in hours): the place;
   - housing and household services: the state;
   - utility, business services and leisure: one figure for a whole country. In a dependency or a region abroad
     that is the region itself: one seller has no country to balance in. In the country it is the country, where
     `country_pace` is true; where it is false they have no pace there, as P5 reads to the letter. (Task 14's
     committed file says true: RULED by the Director on 28 November, ADR330 T1; see R14.)
3. **The figures.** For a paced service and its area, `D` is the table's units over the area's places, `W` the
   workplaces' asks at the area's sellers and `R` those sellers' reach at the country's recipe (Task 12's words):
   `pace_ppm = ceil((D + W) x (1,000,000 + room_ppm) / R)`; an area with `R = 0` has no pace. For the shops of a
   place: `pace_ppm = ceil(H x (1,000,000 + room_ppm) / A)`, `H` the hours the place's demand takes at the
   scenario's blocks (the sum over its goods of `units x hours / units of the block`, worked as one fraction) and
   `A` the shops' net reach. A region's `W` counts every workplace that buys there, the country's included
   (business services cross a border: the scenario's `crossing_services`, `dealing.rs:561-571`).
   - `units_per_batch(n: u64, pace_ppm: u64) -> Result<u64>`: `ceil(n x pace_ppm / 1,000,000)`, at least 1. A paced
     site's process yields that; its labor hours, machines and inputs a batch stay the country's (P1).
   - `shop_block(handling: GameHandling, pace_ppm: u64) -> Result<GameHandling>`: `hours x 100` hours per
     `ceil(units x 100 x pace_ppm / 1,000,000)` units, so a step is 1/5,200 for food.
   Every rounding is up: a paced seller can make what it is asked and the room on top.
   `R`, `A` and every `reach_s` of this task's formulas are at the COUNTRY's units a batch and the scenario's
   block (Task 12's `service_reach`, `net_reach`, `shop_net_reach`). Task 12 reads them for the counties only:
   `equipment::opening_batches`, `Reaches::read`, `read_shops` and `held_back` skip every other location. They
   are extended to every location, and a site's machines are read from the definition INSTALLED at it (a
   region's lone maker of machines has its own), not from the trade's. With no demand row nothing reads the new
   figures, and no row or byte moves.
   The products of the last line of item 2 keep their PRICE a unit: their pace changes the units a batch and
   nothing else (item 5).
4. **The seat.** As built, every offer and price is posted BEFORE the workplaces' asks and the reaches are
   worked, and the pace needs both. The order of `wire` becomes: the providers (split from `post_offers`);
   `deal_services`, `deal_shops`, `dealing::exports`; the workplaces' asks and the reaches at the country's
   recipe (split from `custom::deal`); the pace; the offers and prices (the rest of `post_offers`, with
   `site_price` at each site's own units); `deal_shared`, reading the demand; then `households` and the steps
   after it as today; `write_tables` last. The dealing reads no price, so the order can change; if a step reads
   something the new order moved, stop and say so.
   A site's units a batch are copied from its process's `RecipeTemplate` when the catalog is compiled
   (`economic_catalog/compile.rs`, not touched). The templates are compiled in `Builder::new` (`build.rs`),
   before any actor, demand or reach exists. So the pace APPENDS to `builder.opening.recipes`, from inside
   `wire`, one more template for each trade and area whose units a batch differ from the country's (the trade's
   hours, machines and inputs a batch, its own output), and rewrites the paced site's
   `ProcessInstallation.recipe` in `builder.opening.sites[..].processes` (installed in `actors.rs`). A
   template's `recipe_id` is the trade's position in `trades.functions()` plus one (`templates.rs`): the new
   ones follow the trades', in the order of trade and then area key. A paced shop's handling rows are
   rewritten with its place's block. `tests/support/economy_health.rs` groups wages by recipe content: it
   groups by the site's `function` (a `Recipe` holds no trade), so that a state's template does not split a
   trade in the bench's row, and its `products()` prints a trade once, at the country's template.
5. **The price** (P3), for housing, household services and the shops. `site_price` passes the site's own units a
   batch to `own_price`:
   `p_s = floor((p x n x 10,000 + (w_s - w_n) x L x (10,000 + m)) / (10,000 x n_s))` (`div_euclid`); with `n_s ==
   n` it is today's `p + floor(..)` exactly. A shop's charge is `handling_charge` on its own block. What its
   providers charge stays the country's figure (P3), and `refuse_under_cost` stays on the national recipe (O5).
   For utility, business services and leisure `own_price` is passed the COUNTRY's units a batch, wherever they
   are paced: their price a unit is today's, and the trade's margin takes the difference. (A want that is bought
   with what money is left, as leisure is in the country, asks for more units when its price falls: a price that
   followed its pace would never rest.)
   The places that size stored outputs (`value_output_stock` in `post_offers`, the fallback retailer in
   `local_retailers`, the installation in `actors.rs`) read the site's own units where they read units a batch
   (a service stores nothing: no figure of theirs moves).
6. **The dealing that reads demand** (in `opening/custom.rs`; services of the country; it replaces Task 12's
   weights). A dependency and a region abroad hold one seller a product and their accounts one row: nothing is
   dealt there.
   - A seller's TARGET is `T_s = floor(reach_s x (D + W) / R)`, with `D`, `W` and `R` over its state for housing
     and household services and over the country for utility, leisure and business services: the pace's own
     figures, before the room (R8: every seller of the country is asked the same share of its reach, whether or
     not `country_pace` gives it the units to make them). Its capacity
     for households is `C_s = T_s - W_s`, never below 0; a seller whose workplaces ask its whole target has no
     household row.
   - For a place `p`, `K_p` is the sum of its sellers' `C` and `D_p` its row. Its lack is `D_p - K_p` where that
     is above 0, its room `K_p - D_p` where that is.
   - The short places take turns, the largest lack first, ties to the lower place key. A short place takes from
     the places of the product's area that still have room, the nearest first (`network.nearest` over them,
     repeated; for a country area the places of its own state first; a place nothing reaches comes last, by
     key), from each `min(what it still lacks, that place's room left)`. What it takes from a place is laid on that
     place's sellers one at a time, the largest `C` left first (ties to the lower site id), each up to its `C`
     left: a short place so adds the fewest rows. What no place of the area has room for stays with the short
     place's own sellers, in proportion to `C`; where their `C` are all 0, in proportion to their reach; where
     the place has no seller of the product, with the sellers of the nearest place of the area that has one, in
     proportion to their reach. (`network.nearest(buyer, cargo, places)` skips a place with no route and takes
     the lower location on a tie.)
   - Every account of `p` then holds: each seller of `p` for `(C_s - what others took at it) x h / (K_p - what
     others took in p)`, with `h = min(D_p, K_p - what others took in p)`; each seller elsewhere for what `p` took
     at it; and its part of what stayed. Those parts over `D_p` are the weights: 1,000,000,000,000 in all, largest
     remainder, ties to the lower seller id, a weight of 0 dropped.
   - A place whose row is 0 keeps Task 12's weights. Every other place takes its turn, a place with no seller of
     the product or whose sellers' `C` are all 0 among them: its lack is its whole row. (Left on Task 12's
     weights, such a place would load other places' sellers outside their targets.) The carved accounts are as
     in Task 12. C3's second seller is the one of largest `C` left among the area's other sellers (ties to the
     lower site id), and Task 12's choice where none has any. Kept from Task 12: `with_second`, `second_seller`,
     `second_choice`, `largest`, `parts`, and `weigh` for the shops and for a place whose row is 0; replaced:
     the weights of the country's services (`weigh` in `Worked::place`). `check_bounds` and
     `check_service_bounds` refuse rows past the engine's bounds (`Bounds`), and the tests print the rows by
     product.
7. **The shops** keep Task 12's weights (net reach); nothing crosses a place.
8. The reach rows of `seller_reaches` are written at each site's OWN units a batch, so
   `the_opening_reach_is_the_engine_s` still holds: the engine's `seller_reach` multiplies by the site's
   `quantity_per_batch`, which the rewritten template changes. A shop's reach is hours: its row does not move.
   The figures the pace and the targets read stay at the country's (item 3), so there is no circle.

**Files:** `opening/{pace,custom,actors,markets,templates,build,equipment}.rs`, the policy files,
`tests/support/economy_health.rs`, `tests/national_game_policy.rs`, tests.

- [ ] **Step 1: the failing tests.** With `room_ppm = 3000` and `country_pace = true`. The pace: a state with D 900,
  W 100 and R 800 has
  1,253,750 ppm; a place whose demand takes 5,200 hours where its shops' net reach is 5,000 has 1,043,120 ppm.
  `units_per_batch(1000, 1_253_750) == 1254`; `(800, 1_000_001)` gives 801; `(1000, 1_000_000)` gives 1000.
  `shop_block((5, 52), 1_043_120) == (500, 5425)`; `(5, 52)` at 1,000,000 gives `(500, 5200)`. `own_price` for p
  $2.000000, n 1000, n_s 1254, a wage $1.500000 an hour above the trade's, L 97, margin 1,500:
  `floor(21,673,250,000,000 / 12,540,000)` = 1,728,329 micros (at n_s 1000: 2,167,325, today's; with the wage
  $1.500000 BELOW the trade's and n_s 1000: 1,832,675, today's). The charge at $20 an hour on (500, 5425):
  `ceil(10,000,000,000 / 5425)` = 1,843,318 micros; on (500, 5200) 1,923,077, today's on (5, 52). The dealing: two
  places of one state, `p` with sellers of `C` 60 and 40 and demand 120, `q` with one seller of `C` 50 and demand
  30: every account of `p` holds 500,000,000,000 and 333,333,333,333 at its own sellers and 166,666,666,667 at
  `q`'s (the one left to the largest remainder), every account of `q` holds `q`'s seller and C3's row, and the
  sellers are asked 60, 40 and 50 (`q`'s less the millionth its accounts give C3's row). The fewest rows: `r`
  lacks 30 and takes it from `t`, whose sellers have `C` 50
  and 20 and whose demand is 40: the 30 lie on the first; `t`'s accounts hold its sellers by 500,000,000,000
  each; they are asked 50 and 20. The country's share: R 1,000, W 100 and D 760: a seller of reach 100 with
  workplaces' asks of 10 has a target of 86 and `C` 76; its pace is `ceil(860 x 1,003,000 / 1,000)` = 862,580 ppm
  and its price a unit is the price without the table; with `country_pace = false` it has no pace and the same
  target. A place whose row is 0 keeps Task 12's weights. A place with no seller of the product and a row of 30
  takes the 30 from the nearest place with room. A dependency and a region abroad have a reach (the four
  readers cover every location) and a pace from their own rows. A table with a pair twice is refused by the
  policy, one with a missing pair or an unknown place by the compiler; a side file with no demand row compiles
  every byte of Task 12's opening.
  `a_made_up_table_compiles`: on `Scenario::TwelveTrades` with the side file and a table made in the test (a
  service: each place's sellers' net reach summed, times 9/10 for a place of even rank by key and 11/10 for an
  odd one; food and materials: the place's accounts' need units; consumer goods: a fifth of their want units),
  the opening compiles and its catalog validates, every key's weights sum to 1,000,000,000,000, every reach row
  equals `seller_reach(.., 1, ..)`, and the rows by product are printed and within the engine's bounds.
- [ ] **Step 2: the change**, the opening's own tests, `shipped_world_bytes`, `national_household_units`. NO PIN
  MOVES in this task: the committed side file holds no demand row until Task 14.
- [ ] **Step 3: commit.**

### Task 14: The recorder of day-one demand (test)

*Not built. Replaced by Task 21 (R27, R30); kept as the record of what was tried on 28 November, and for
what a test can read and the units counted twice, which Task 21 keeps.*

Commit `test(persistence): record each place's day-one demand`.

**Why.** P4: "A recorder plays the opening's first period, reads what each state's sellers and each place's shops
were asked and could make, writes the pace, and repeats until it rests." Gate R1: what it reads and writes is each
place's funded demand; the compiler works the pace and the dealing from that one table (Task 13).

**What a test can read.** The engine publishes a clearing receipt only for a SHORT market
(`clearing/table.rs`, `MarketClearingReceipt` with `supply`, `demand_at_quote` and `sold_quantity`); a market
without one sold everything that was asked and could be paid for at its posted price. The clearings are on the
played period itself (`stepped.market_clearings`), not among its receipts. Sales by buyer are in the period's
receipts. Services:
`receipts.service_performance` (`buyer: AccountId`, `provider_site_id`, `good_id`, `unit_id`, `requested_quantity`,
`admitted_quantity`; a want has rows of its own). A household's `requested_quantity` is its need before cash, and
for a want what it could pay for; a workplace's is its whole share before cash (`services/tiers.rs:271-285`).
Goods: `receipts.local_fulfillments` (`LocalRetailFulfillmentReceipt`: `retailer_site_id`, `demand_principal_id`,
`good_id`, `unit_id`, `quantity`; every sale, of a need or of a want). `receipts.household_demand` holds the NEEDS
only (`recurring/households.rs:364-380`) and is not read. Household goods markets hold households only (shops
restock at `Restocking`).

**Decision.** In `rust/crates/babylon-persistence/tests/national_household_units.rs` (it holds the scenario and Task
14j's played test), the ignored test `record_national_opening_demand`, `#[ignore = "writes
content/scenarios/national-rebuilt/opening-custom.toml; run once, by name"]`. Round 0 compiles with `shared = true`
and no demand row. Round `k` compiles with the table of round `k - 1`, `room_ppm = 3000` and `country_pace =
true`, plays period 1 (`RuleSet::AllSixWithBenefits`, as Task 14j) and reads, for every place and each of the eight
products, what its households asked and could pay for at the posted price:
- what they bought: every unit a household account was admitted (a service) or handed (a good), counted at the
  place of the buying account (`opening.households[i].location`), whether the market was short or not;
- and, for a short market, what households were priced out of there: `demand_at_quote - supply`, less, for a
  service, what the workplaces asked and did not get (their `requested_quantity` less `admitted_quantity`),
  never below 0. It is split over the places of the market's household buyers in proportion to their
  `requested_quantity` there (a good: to the shop's own place). The test prints the short markets with a buyer
  from another place, and those with a workplace among their buyers (the figure is exact where each workplace
  could pay for its share).
- **Units counted twice.** A unit that a short seller could not serve and that another seller of the account
  then served (C6; the engine carries custom in a played period since Task 16) is in the short market's
  priced-out units and in the other seller's sales, at the same place. Nothing in the receipts tells an order's
  own part from what moved into it (`requested_quantity` at the second seller is its own part plus what moved
  in). So each round also works, for every pair, an upper bound of the units counted twice: over the place's
  accounts, the lesser of what the account was priced out of at its short sellers (its share by
  `requested_quantity`) and what it was admitted or handed at its other sellers of the product whose market
  was NOT short (a short market has no room and takes no carry, so two short sellers of one account count
  nothing twice). The round's print gives the bound by product and scope.
It rests when, for every pair of more than 1,000 units, the figure differs from the table it compiled with by at
most 2,000 ppm AND the bound of the units counted twice is at most 2,000 ppm of the figure; at most 12 rounds,
else it fails and prints the pairs still moving and the pairs whose bound is too large. Each round builds the
scenario's text in memory (`defines + "\n" + side`, as the support joins them) and compiles that: the
committed side file is read with `include_bytes!` and is stale until the test binary is built again. It writes
the side file (the
`[opening_custom]` header, `shared = true`, `room_ppm = 3000` and `country_pace = true` kept, the demand rows
sorted by place then product) and prints its sha256; for each round the pairs still moving, the largest move, the
short markets by
moment and scope and the seconds; and at the end each pace as Task 13 works it (by place for the shops, by state,
by region outside the country), the country's share for utility, business services and leisure, and the rows by
product. The non-ignored `the_committed_demand_is_its_digest` asserts the file's text has `DEMAND_TEXT_SHA256`, as
the census pins its text (`national_opening_census.rs:21, 202`). Recorded again whenever the numbers change: now,
and after the builder's own run (the stage 5 plan's Tasks 14e and 14f).

**Files:** `tests/national_household_units.rs`, a helper in `tests/support/`, the side file, and
`tests/national_game_policy.rs` (its test of the committed side file's settings follows the file).

- [ ] **Step 1: the recorder and the pin test**; run the recorder once in the background; it prints each round out
  of band and the time. If it does not rest, keep the work and the print and return blocked=true: do not widen the
  band or the rounds.
- [ ] **Step 2: the pin**, `national_household_units` (a pin of the rebuilt country may move once: list it),
  `shipped_world_bytes`; `mise run check:hygiene`.
- [ ] **Step 3: commit** the file and the tests, the rounds' print in the body.

### Task 15: Day one is at rest (test, proof 1)

*Not built. Replaced by Task 22 (R27, R30).*

Commit `test(persistence): the rebuilt opening rests seller by seller on day one`.

**Decision.** `the_rebuilt_opening_rests_seller_by_seller` in `national_household_units.rs`, `#[ignore = "one
period of the rebuilt country"]`, beside Task 14j's test, read with the committed side file. What a seller's
product was ASKED on day one is its receipt's `demand_at_quote` where its market was short, and what it sold
otherwise (Task 14's receipts; never the want quantities, gate R1). PACED sellers are those Task 13 paces under
the committed side file: every seller of housing and of household services, every service seller of a dependency
or of a region abroad, every shop, and, with `country_pace = true`, the country's sellers of utility, business
services and leisure. LARGE means a `seller_reach(.., 1, ..)` above 10,000 units, or for a shop above 10,000 hours:
below that a household's part is a few units and whole numbers alone move a seller by a percent. Left out of the
first two points and listed apart: a seller whose reach is 0 (its area has no pace: the dependency with no
observed residents is one), and a seller whose workplaces alone ask its whole target (Task 13). For period 1 it
asserts:
- no market of a large paced seller is short (it has no clearing receipt);
- every large, PRIVATE paced service seller with people at work is asked between 990,000 and 1,000,000 ppm of its
  reach, and every large shop with people at work has the hours its goods were asked for, at its own blocks,
  between 990,000 and 1,000,000 ppm of its net reach (its hours less the hours it can lose, gate R6);
- with `country_pace = false`: for utility, business services and leisure in the country, every large seller with
  people at work is within 10,000 ppm of the country's share (asked over reach, the country's sellers together);
- what short markets were paid above posted prices, `sum((clearing_price - quote_price) x sold_quantity)` over
  every receipt of the period (all moments, all scopes, sellers of every size), is at most 1% of the posted value
  of everything households bought in the period (each purchase's units at its seller's posted price: the
  opening's offer, or the receipt's `quote_price`).
If `country_pace` is false and the country's share of one of the three is outside 990,000 to 1,000,000 ppm, the
test prints `FINDING` with the three shares and what their short markets were paid above posted prices, and
leaves those products' markets out of the last point: rule P5 gives them no pace, and the share is the Director's
to hear (gate R8). The builder then returns blocked=true with the print. It prints the time of the period; the
public and the small sellers outside the band, with their short markets and what those were paid above posted
prices; the 10 large sellers furthest from their band; and what was paid above posted prices by moment and scope.
Then `binary(shipped_world_bytes)`, the ignored `the_bench_digests_before_the_squares` of the same file, and the
engine's adjustment bench (`-p babylon-material-circuit --test adjustment_bench --run-ignored only`) once each,
every digest as committed after the lead moved them for Task 14m (proof 4).

- [ ] **Step 1: the test, run once.** A paced seller outside its band, or a short market of one, is a FINDING:
  print it, keep the work, return blocked.
- [ ] **Step 2: commit** with the print in the body.

### Task 16: A provider with room takes carried custom (engine and test, proofs 2 and 3)

Commit `fix(material-circuit): a provider with room takes the custom a short one turns away`.

**Why, found by this task's own first build** (28 November; the builder stopped as told and kept its work). In a
played period no service market has room for carried custom. `execute_production` (`production.rs`) caps a stage's
batches by `ServiceClose::funded_at_quotes` before the stage's markets are admitted: what each provider's OWN buyers
could fund at the posted prices. So a provider's supply at its market is at most its own funded asks, and the room
of `carry_into_market` (`supply - own asks`) is 0. In the kept small world (plans 12 and 28, asks 24 and 16) clinic
2 performed 16 and 12 units of need stayed unmet, with clinic 2 planned, staffed and supplied for 28. That breaks C6
("as far as they have room") and the design's proof 3. Task 7's tests did not show it: they hand the stage its
potential output directly (`staged(potential)`), past the cap. This plan's sentence "a service market offers only
what its plan makes" was wrong: it offers the least of its plan, its people and inputs, and its own funded asks.

The price design of 20 November says "The batches of a stage are still capped by what buyers could fund at the
posted prices", so that no provider runs batches for need nobody pays for. That purpose is kept: a provider that may
be carried to runs the batches its ADMITTED orders need, its own buyers' and the carried ones', and none besides.

**Decision.**
1. **A product open to a carry is not capped by its own funded asks.** In `execute_production`, for a stage under a
   market policy, a provider's product `(provider, good, unit)` is OPEN TO A CARRY when one of the stage's requests
   at that provider is a household's request of a shared key (`shared_request`, private today: give the close an
   accessor). The set is built once for the stage. For such a product the cap of `funded_at_quotes` is lifted: its
   batches are its plan's, limited by capacity, upkeep, people and inputs as for any process. Every other product
   keeps `funded_at_quotes` as its cap, to the unit.
2. **It runs only what it was asked.** After `admit_stage` and before `ServiceClose::allocate`, the batches of each
   product open to a carry are cut, product by product, to what its admitted orders need: `min(batches,
   ceil(admitted / quantity_per_batch))`, `admitted` the sum of `admitted_quantity` over the period's performance
   receipts of that provider's product, the orders funded before the stage among them. No batch is run, and no
   input or hour is used up, for output nobody was admitted for. What a provider bought and called in BY ITS PLAN
   before the stage (power, offices' work, its people's hours) is not changed: that follows its plan, as today.
3. **No other code moves.** `clearing_order`, `room_left`, `deal_room`, the purse and the receipts stay as Tasks 6
   and 7 built them. A market with more supply than asks clears at its posted price and serves every ask. With no
   share rows no product is open to a carry, so a world with one row a product keeps every byte.
   In a world WITH share rows four things follow from the two decisions, and none is a fault (the check of 28
   November read them from the code): (a) a run's markets are ordered by their shortage against what each
   provider could make, no longer against its own funded asks; (b) a provider whose buyers bring money passed on
   from an earlier row is no longer made short by a cap that did not count that money; (c) where earlier short
   markets took more of the buyers' money than the scratch pass foresaw, the provider runs what was admitted
   and no longer makes output that expires; (d) the plan for the next period counts carried units at both
   providers: the short one plans for what it was asked, the one with room for what it served (24 and 28 here,
   for a need of 40). That is the plan rule as it stands (a plan follows last period's custom); it settles the
   period after, and the test prints it. A site with two processes of one stage that share its hours would
   split them by the lifted request; no compiled world and no small world has such a site (one process a site).
4. **The small world**, kept from the first build (`git status`; the same work as a patch:
   `task16-wip.patch` beside this run's files). `tests/small_world/shared_custom.rs`, included from
   `tests/small_world.rs`; `support.rs` holds the world of two clinics (site index 4, shares 6 and 4 of each
   account, a reach table of 40 each) and `run_driven_sites`, with every existing literal and test unchanged.

**The tests** (all in `tests/small_world/shared_custom.rs`; each prints what it holds):
- `a_seller_that_shuts_hands_its_custom_on` (as first built): in period 3 clinic 2's people are 0. From period 3
  clinic 1 is asked every account's whole need and clinic 2 nothing. What stays unmet in a period is the need less
  what clinic 1 performed, never more: its plan follows last period's asks, so it grows into the custom over the
  next periods (the first build printed 24, 32 and 39 performed of 40 in periods 3 to 5). The test holds those
  three periods' plans, performed units and unmet units as literals.
- `a_short_seller_takes_only_its_share`: the heavy clinic (share 6, asked 24) plans 12 with its people and machines
  whole; the light one (share 4, asked 16) plans 28. In that period the heavy clinic performs 12 and the light one
  28, its own 16 and the 12 carried; no account's need is unmet; no account pays the heavy clinic more than its
  purse share there (C5: its cash at the product's first market times the posted cost of what it asks of that
  clinic over the posted cost of what it asks of both); and the 12 carried units are paid at the light clinic's
  posted price. The test prints both markets' prices, both clinics' plans for the next period, and what each
  account paid each clinic. A second case has the light clinic short (plans 32 and 8): 32 and 8 performed, nothing
  unmet.
- `the_order_of_clinic_ids_does_not_decide`: the first case's world and its mirror, in which the two clinic ids
  swap their shares and their plans (`SecondClinic.shares` and `plans`). By ROLE (the heavy short clinic, the
  light clinic with room, each account that buys care) the asked, performed and unmet units, the two prices and
  what each account paid are equal in period 1. This is the design's third failure condition for services. The
  two clinics are not alike in one thing the mirror does not swap: clinic 1's staff are a consuming account and
  clinic 2's are not. So the equality is asserted for period 1, where no purse binds; say in the hand-off if
  that difference shows in any figure, and do not hide it by changing the world.
- `a_clinic_with_room_runs_only_what_it_is_asked`: plans 24 and 28, nobody short. Clinic 2 performs its own 16,
  runs only the batches 16 units need (its production receipt), and no more of its output expires than a batch's
  rounding (its service output receipt; the kept `Care::read` reads neither yet). This guards decision 2. It
  passes before the engine change too (the cap gave the same figures): say so in the hand-off.

**Files:** `production.rs`, `services/close.rs`, `services/admission.rs` (only if the set of decision 1 is built
there), `tests/small_world.rs`, `tests/small_world/{support,shared_custom}.rs`.

- [ ] **Step 1: the failing test.** With the kept work in the tree, run `binary(small_world)`:
  `a_short_seller_takes_only_its_share` fails at clinic 2's performed units, left 16, right 28, and every earlier
  test passes. Add the other assertions and tests above; show which fail before the change.
- [ ] **Step 2: the change** (decisions 1 and 2), then `binary(small_world)` with every existing literal
  unchanged, the engine's default tests, `binary(market_clearing)`, `shipped_world_bytes`,
  `national_household_units`. If the light clinic still performs fewer than 28, the cause is a FINDING: print the
  stage's cap, batches before and after people and inputs, and the market's supply, asks and room; keep the work
  and return blocked=true.
- [ ] **Step 3: commit** (one commit: the engine change with its tests).

### Task 16b: The two clinics change places, and nothing else does (test, the design's third failure condition)

Commit `test(material-circuit): two clinics change ids and every figure follows its role`.

**Why.** The design fails "if what a seller is asked or paid came to depend on the order of the sellers' ids". Task
16's `the_order_of_clinic_ids_does_not_decide` plays the short-heavy world and a mirror that swaps the two clinics'
shares and plans, and it had to leave out the short market's price and what each account paid: they differ
(274,000,001 against 292,500,001 micros a unit; account 13 is dealt 2 units against 3). The builder's cause is that
the mirror is not the same world: clinic 1's staff (`worker(CLINIC)`) are a consuming account paid for the hours
its plan calls in, and clinic 2's staff (`worker(4)`) hold no needs and no cash, and the mirror does not swap them.
That cause is likely and it is not proved. Until a true mirror gives equal figures, the failure condition is open
for services.

**Decision.**
1. **A true mirror.** `support.rs` gains what makes the mirrored world the plain world with the two clinic ids
   exchanged in EVERYTHING that names them: each account's shares, the plans of period 1, the opening reaches, and
   which clinic each of the two staff accounts works at and is paid by, so that the consuming staff work at the
   short clinic in both worlds or at the clinic with room in both. Choose the smaller way and say which: (a) a
   switch on `SecondClinic` that seats `worker(CLINIC)` at site 4 and `worker(4)` at the first clinic, or (b) both
   staffs alike (both consuming, the world still forty persons, or neither). Every existing world, test and
   literal keeps its bytes: the switch is off wherever it is not asked for.
2. **Everything by role.** `the_order_of_clinic_ids_does_not_decide` plays the pair for period 1 and asserts, with
   the heavy short clinic and the light clinic with room as the two roles: what each account asked of, was
   performed by and left unmet at each role's clinic; the price each market cleared at; what each account paid
   each role's clinic; each clinic's batches run and output expired; and both clinics' plans for the next period.
   Accounts are compared by what they are (the short clinic's staff, the other clinic's staff, each other
   account), never by number where the mirror moves them. No figure is left out.
3. **The purse share, made to bind** (Task 16's reviewer: the bound in `a_short_seller_takes_only_its_share` is
   loose, about 1.6 thousand million micros against 1.1 paid). If the period's money transfers give each account's
   cash when the care market opens (their order in the receipts), the test asserts that no account pays the short
   clinic more than that cash times the posted cost of what it asks of the short clinic over the posted cost of
   what it asks of both, and prints by how much the bound holds. If the receipts do not give that order, say so in
   the hand-off and leave the loose bound: do not guess the cash.

If the true mirror still differs by role in any figure, that is a FINDING against the design's failure condition:
print both worlds by role, keep the work, and return blocked=true. Do not mend the engine and do not narrow the
assertion.

**Files:** `tests/small_world/support.rs`, `tests/small_world/shared_custom.rs`. No engine file.

- [ ] **Step 1: the test** of decision 2 on today's mirror: it fails at the short market's price (the red run).
- [ ] **Step 2: the true mirror** (decision 1), then decision 3; `binary(small_world)` with every existing literal
  unchanged, the engine's default tests.
- [ ] **Step 3: commit.**

### Task 17: The bound on hiring counts a wage only for hours somebody is paid for (engine)

Commit `fix(material-circuit): the bound on hiring counts no wage for unpaid hours`.

**Why.** Counted on 29 November on the rebuilt country, with households opened on a going period's money: nobody is
let go at the first close, and 13.58 million are let go at the second, set by the first close's bound on hiring. At
the privately owned sellers of household services the bound cut 1,286.9 million hours by its Money limit at 309 of
632 workplaces, though their money held (425.2 to 422.2 thousand million dollars) and their sellers were asked for
99.3% of what they could make. Of the 7,116.2 million hours their people offered, 4,499.5 were funded: the rest is
the work of working owners and unpaid family, who are paid nothing (`payments/attendance.rs:19-42`,
`LaborCompensation`). The bound reckons a batch's labor at `per_batch_labor x wage` (`adjustment/bound.rs:416-425`,
`maker`; the merchants at `:580-586`), and `wage` is `recurring::spare_money::wages` (`spare_money.rs:241-251`): "the
largest `Wage` rate of each (site, labor unit)". So every hour is charged the wage, also the hours nobody is paid
for, and a workplace of mostly owners is judged unable to pay hours that cost it nothing. Payroll itself splits a
workplace's planned hours over its members by the hours each offers (`payments/attendance.rs:322-338`), and the
price limit already reckons an hour at what the workplace paid for it (`clearing/limit.rs:155-171`,
`wage_of_hours`). The small test economy has no small owner (ADR318), so the bench never showed it. A probe of this
change on the same country cut the Money limit there from 1,286.9 million hours at 309 workplaces to 109.3 at 28.
This mends a defect inside rule A6 ("the hours ... its money can use"); no rule changes.

**Decision.**
1. **What an hour costs a workplace.** `spare_money::wages` gives, for each (site, labor unit) that has at least
   one member on a wage (the keys it gives today, no more and no fewer: a pair of owners alone has no key, as
   today, and the spare money still plans nothing more there), the mean of its members' rates: a `Wage(rate)`
   member at its rate, a `WorkingOwner` and an `UnpaidFamily` member at nothing, each weighted by the hours the
   member offered in the period that closes (`economy.member_labor`, the rows of `state.period`,
   `available_hours`: the weight payroll splits by), rounded UP to the micro-unit so that the test never
   undercounts. The hours of the period being planned cannot be read there: staffing makes them after the bound
   (`staffing/place.rs:510-528`, installed by `transition/state.rs:990-998`). Where no member of a pair offered
   hours in the closing period, the pair keeps the largest `Wage` rate of its terms, as today. The function's
   comment and, if it helps, its name say what it now gives.
2. **Its readers.** The bound on hiring (`adjustment/bound.rs:630`) and the plans from spare money
   (`recurring/spare_money.rs:605`) read the new figure. The restart (`adjustment/restart.rs:481`) calls the same
   function and its figure does not move: it tests only workplaces whose people offered no hours
   (`restart.rs:111-113`), and those keep the largest rate. A test of this task pins that.
3. **Left alone, by name:** the two other reckonings of "the largest wage of a site": `transition/state.rs:862-868`
   (`staff_in_places`), which feeds the stop rule's limit on persons (`adjustment/standing.rs:285`) and the order
   of hosts in place staffing (`staffing/place.rs:466-479`). The contract's words "at its wage"
   (`contracts/material_circuit_v4.yaml:244`) stand and the file is not edited.
4. **Two wage rates at one (site, unit)** give their weighted mean. No committed world that asks for the bound, the
   spare money or the restart holds two (the rebuilt country puts every member of a workplace in one labor unit at
   one wage; the doubled world has one rate a host site), so no digest moves. If one does, stop and tell the lead.

**Tests.** `bound.rs` holds tests of pure functions only; start from `tests/market_clearing/service_support.rs`
(`ServiceFixture`) as `tests/market_clearing/shared_providers.rs:91` (`the_hiring_bound_counts_both_providers`, the
one test that reads the bound's rows) does, and add an owner's term and a `MemberLaborCapacityRow` of period 1.
- `a_working_owner_s_hours_cost_the_bound_no_wage` (red before this task): a maker of 10 hours a batch at a wage
  of 20,000,000 micros an hour; two members who offered the same hours, one on that wage and one a working owner;
  no service input; capacity for at least 5 batches, a request of 50 hours, money 500,000,000 micros. The bound
  allows 5 batches with limit `None`; before this task it allowed 2 (200,000,000 a batch) and said `Money`.
- `a_workplace_of_owners_alone_is_never_cut_for_wages` (a guard: green before and after): every member a working
  owner, money 0, no service input: the bound cuts nothing, and `wages` holds no key for the pair.
- `a_workplace_on_wages_alone_is_bound_as_before`: `the_hiring_bound_counts_both_providers` keeps its figures.
- `the_spare_money_reads_the_same_hour`: the half-owner workplace's period outlay and its raised batch are reckoned
  at 100,000,000 micros a batch.
- `the_restart_still_reckons_a_stopped_workplace_at_its_largest_wage`: on the restart's own fixture
  (`restart.rs:1660-1760`, members with no hours) the batch cost is as before.
- The adjustment bench's digests do not move (`-p babylon-material-circuit --test adjustment_bench --run-ignored
  only`, once): none of its worlds has a working owner.

**Files:** `rust/crates/babylon-material-circuit/src/recurring/spare_money.rs`, `src/adjustment/bound.rs` and
`src/adjustment/restart.rs` only as far as the call needs, `tests/market_clearing/`. No persistence file, no
contract. No default test pins a played period of the rebuilt country, so no pin moves.

- [ ] **Step 1: the tests**; the first is red, the others green.
- [ ] **Step 2: the function.**
- [ ] **Step 3: the scoped gate**, `binary(shipped_world_bytes)` and `binary(national_household_units)` of
  `babylon-persistence`, the adjustment bench once; commit.

### Task 18: Freight lots have a bound of their own (engine)

Commit `feat(material-circuit): freight lots have a bound of their own`.

**Why.** A calm country keeps about as many freight lots on the road as the engine's general row bound allows:
58,336 at the first close and 64,484 at the second on a going period's money, and 65,696 on today's opening, where
`MAX_MATERIAL_CIRCUIT_ROWS = 65_536` refused the second period (`RowLimit` at `valuation/close.rs:313`). The engine
has raised a family's bound for the measured country before (`model.rs:15-36`); this does it again.

**Decision.** `pub const MAX_FREIGHT_LOTS: usize = 262_144;` in `model.rs`, with a comment in the form of its
neighbours ("Designed ceiling after a calm national close held 65,696 freight lots"). It bounds the state's freight
lots, and the state's and the aid book's lots together. The aid book's own lots keep the general bound, so that the
bound on a period's aid receipts (`MAX_AID_RECEIPTS_PER_PERIOD`, which the stored record reads as its family limit
34, `babylon-tick/src/material_world/register.rs:1666`) and the aid book's wire do not move. The places, counted on
29 November by a probe that lifted them until the country ran, and checked by a second reader (line numbers of
`c3ece121d`; names bind):
- `transition/state.rs:153-165`: the state's row limits (the freight length leaves the shared array and gets its
  own check); `:207` the `take` of `validate_unique_rows` (with more lots than the general bound it answered
  `DuplicateRow`); `:368` the `take` of `validate_orders_and_freight`; `:539` the `take` over lots in
  `process_due_freight` (it silently dropped lots past the bound);
- `aid.rs:219-227` and `transition/outbound/orders.rs:1044-1052`: the aid lots and the state's lots together are
  at most `MAX_FREIGHT_LOTS`, and the aid lots alone at most `MAX_MATERIAL_CIRCUIT_ROWS`, each refused with
  `RowLimit` as today;
- `valuation/book.rs:88` (`from_snapshot`) and `valuation/close.rs:313` (`dispatch`) and `:417` (`dispatch_aid`):
  the cost book holds the state's and the aid book's lots (`valuation/validation.rs:42`), at most
  `MAX_FREIGHT_LOTS`;
- the wire: the state's freight (`wire/state.rs:258-271` and `:374`) and the cost book's (`wire/valuation.rs:35`,
  `:89`) through `append_bounded_rows` and `decode_bounded_rows`. `wire/aid.rs` is not touched;
- two derived bounds: `MAX_WORKING_INVENTORY_ROWS` (`inventory.rs:12-13`: one of its two general bounds is freight,
  so `MAX_INVENTORY_ROWS + MAX_SERVICE_ORDERS + MAX_MATERIAL_CIRCUIT_ROWS + MAX_FREIGHT_LOTS`) and
  `MAX_COMPANY_BASIS_MOVEMENTS` (`valuation/company_basis.rs:80-82`: a lot's dispatch, loss and arrival each move
  a basis, `valuation/close.rs:355-372`, `505-528`; say in the hand-off which part of its `16 x` is lots and raise
  that part; the stored record keeps its own figure for it, `register.rs:1651`).
Not raised, by name: `MAX_AID_RECEIPTS_PER_PERIOD` and `MAX_MONEY_TRANSFERS_PER_PERIOD` (stored family limits);
the stored families of arrivals, losses and deliveries, which fall to the general bound (`register.rs:1668`): no
rebuilt period is stored yet, and the task that first stores one rules them. If you find a bound of the general
size on a period's dispatch, arrival or handling receipts in the engine, name it in the hand-off and leave it. A
world under 65,536 lots gives every byte it gives today: no bound is written into a byte or a digest.

**Tests.** Copy the form of `tests/monetary_wire/order_principal_limits.rs:100-160` (rows past the general bound
in a default test) and `wire/row_limits_tests.rs:17-48` (ids from an index); a lot needs an order and a route, and
in a monetary state a cost-book row, so use `PhysicalControl`. A state with `MAX_MATERIAL_CIRCUIT_ROWS + 2` freight
lots of distinct orders is admitted, encodes and decodes to itself, and `validate_unique_rows` accepts it;
`MAX_FREIGHT_LOTS + 1` lots is `RowLimit` at admission and `WireLimit` at decode; two lots of one order and
dispatch period are still `DuplicateRow`; aid lots past the general bound are still `RowLimit`.

**Files:** the engine files named above and their tests. No persistence file, no `babylon-tick` file, no contract.

- [ ] **Step 1: the tests**, red.
- [ ] **Step 2: the constant and its uses.** `grep -n MAX_MATERIAL_CIRCUIT_ROWS` over the engine's `src` once
  more and list in the hand-off every use you changed.
- [ ] **Step 3: the scoped gate**, `binary(shipped_world_bytes)`, the adjustment bench once; commit.

### Task 19: A company pays on at the same close, where the world asks for it (engine)

Commit `feat(material-circuit): a company pays on what its workplaces paid it at the same close`.

**Why.** Counted on 28 November: the country's workplaces paid their owners $472 thousand million at the first
close, $440 of it to 121 companies, and a company pays at a close only what it held when the close began
(`financial/close.rs:328-403`, `distribute`: every workplace's budget is taken at `:340-353`, `company::pay` runs
at `:354-355`, then the workplaces pay their owners at `:356-401`). So households receive a company's share one
period late, and an opening can never be a going period: a company opens with no earnings to pay
(`valuation/book.rs:57-62`), so the first close pays households less than every later one. The pay fight reads what
workplaces pay their company (PF7), not what the company holds, so it is not touched.

**Decision.**
1. **A seventh rule a market policy may name:** `AdjustmentRule::CompaniesPassOn`, tag 7, last in the order, needs
   none (`adjustment/policy.rs:8-63`: the enum, `tag`, the `NEEDS_NONE` arm of `needs`; its comment says it is not
   a rule of ADR314 but the lead's ruling of 29 November, R25, listed here because this list is the engine's
   switchboard and a catalog that does not name it keeps every byte). Nothing decodes the list
   (`wire/catalog.rs:108-124` writes the tag); `catalog.rs:384` admits through `admit`.
2. **What it does.** In `distribute`, a world that asks for it calls `company::pay` AFTER the workplaces have paid
   their owners at that close. The workplace loop posts the cash and the income at once (`close.rs:382-388`), so a
   company's `eligible_earnings` and its money then hold what its workplaces just paid it; nothing else moves, and
   everything of `company::pay` stays: its protected contributions, its claims, its floors and remainders, its
   receipts. A world that does not ask is paid in today's order, to the byte.
3. **The two matches outside the engine** take the seventh, or the workspace does not build:
   `babylon-circuit-worlds/src/runner/rules.rs:63-72` (`rule_name`: "companies-pass-on") and
   `babylon-client/src/small_world/rules.rs:94-101` (`SceneRule::of` gives `None` for it: the small world on the
   screen has no company and shows no switch for it; change its return to an `Option` and its callers with it).
4. **Where it is written down.** `contracts/material_circuit_v4.yaml`, the line `ADR314_adjustments` (`:221-227`):
   the seventh rule is added with its tag, and the stale words "a rule not yet built is refused" go. The contract
   is pinned: `MATERIAL_CIRCUIT_SOURCE_SHA256` (`src/wire/state.rs:30-34`, asserted by
   `tests/weighted_freight.rs:382-386`) changes with it, as it did for the sixth rule (`145b1485f`). That constant
   feeds no byte of a state or a catalog. This task alone may edit that contract (R25).
5. **The country's bench** gains a set of its own: `RuleSet::Country` in
   `babylon-persistence/tests/support/country_rules.rs`, the six with benefits and this rule. `AllSix` and
   `AllSixWithBenefits` keep their lists, so the ignored pinned rows of `the_bench_digests_before_the_squares`
   (`tests/national_household_units.rs:2278-2410`) do not move. No test plays the new set yet: Task 14 does.

**Tests.**
- Paying on: the company fixture of `tests/financial_circuit.rs:735-830` (one company over its workplaces, which
  pins today's order: paid nothing at the first close, then paid) has no market policy, and the rule lives only in
  `market_clearing.adjustments`. Give a copy of that fixture the smallest market policy that names this rule; if
  a market policy cannot stand there without a recurring economy, build the pair on the smallest fixture that has
  both and say which. With `earnings_bps = 10_000`, no future contribution and no opening money of the company:
  at the first close the owner receives what the workplaces paid the company at that close, the company ends the
  close with no money, and money is exact.
- Today's order: the same world without the rule keeps `financial_circuit.rs`'s figures.
- `refuse_combinations` admits the rule alone and after every admitted list, in tag order only; the tests that
  list the six (`catalog.rs:1072-1108`, `:1110-1130`) take the seventh.
- The catalog's bytes: a list with tag 7 writes it after tag 6; a catalog without it is unchanged
  (`binary(shipped_world_bytes)`, the adjustment bench's digests).

**Files:** `src/adjustment/policy.rs`, `src/adjustment.rs`, `src/financial/close.rs`, `src/catalog.rs` (tests),
`src/wire/state.rs` (the pinned digest), `contracts/material_circuit_v4.yaml`, `tests/financial_circuit.rs` or the
fixture you name; `babylon-circuit-worlds/src/runner/rules.rs`; `babylon-client/src/small_world/rules.rs` and its
callers; `babylon-persistence/tests/support/country_rules.rs` and its users' `match`es.

- [ ] **Step 1: the tests**, red.
- [ ] **Step 2: the rule, the order of payment, the two matches, the contract and its digest.**
- [ ] **Step 3: the scoped gate** (the whole workspace's clippy), `binary(shipped_world_bytes)`,
  `binary(national_household_units)`, the default tests of `babylon-circuit-worlds` and of `babylon-client`'s
  small world, the adjustment bench once; commit.

### Task 20: A household opens with what a going period leaves it (policy, compiler)

Commit `feat(economy): a household opens with a going period's money`.

**Why.** The opening gives a household two periods of the cost of its needs (`opening/actors.rs:280`; the homes
design's call 5). In the rebuilt country a household spends what is left on comforts and luxuries (ADR313, O7:
"only what is left after the last tier is kept"), so that money is spent on day one and never again: counted on 28
and 29 November, the counties' households open with $564 thousand million and buy for $1,223 on day one against an
income after tax of $739, and from the second period they hold only what the last close paid them. Opened with
that ($150 thousand million), they buy for $840 on day one and $849 in the second period, and every trade's pace
comes out near 1.

**Decision.**
1. **The side file carries the money.** `[opening_custom]` gains rows `cash`, each `{ household, micros }`:
   `household` is the household's own name, the local name of its subject key (`household-<label>-<hex of its
   location>`, `opening/actors.rs:200` and `:511-527`; an aid child's and the support claimant's are their own,
   `opening/aid.rs:58-104`, `opening/claimant.rs:76-78`), which is unique and stable where a place and a budget
   label are not (aid children and the claimant share their parent's label and place, and the grain's positions
   fold into one place). `micros` is what it opens with.
2. **The policy admits them** on the road of the demand rows (`policy/builder_keys.rs:177-217`, `RawOpeningCustom`;
   `policy/game.rs`, `OpeningCustom.cash: Vec<CashRow>`; `policy/admission.rs:454,508`): sorted by `household`, no
   name twice, refused without `shared = true` (`Profile("opening_custom")`). Cash rows are whole or absent on
   their own: a file may hold them without demand rows, and demand rows without them.
3. **The compiler applies them last,** where `Demand::read` reads its rows (`opening/pace.rs:198-245`), after every
   household, aid child and claimant exists and after the aid seed is taken: a parent's money is carved after
   `actors.rs:280` (`:317-321`, `:341-342`; `aid.rs:361-386`; `claimant.rs:115`), so a row applied there would not
   be what the household opens with. Where the side file holds cash rows, every household account of every scope
   (counties, dependencies, regions abroad: one pooled household a location, `opening/external.rs:55-75`) opens
   with its row's money in place of what the carving left it; the aid organizations keep their seed. A household
   with no row, and a row that names no household, are each refused with a typed error that carries the name
   (a new variant of `NationalOpeningError`, not the untyped `Policy`). A side file with no cash row opens as
   today, to the byte. `economic_catalog/compile.rs` is not touched: a household's opening money becomes its
   account there as today.

**Tests:** a made side file gives two households of one place, one of them an aid child, their rows' money and the
rest of the opening unchanged; a missing row, a name twice and a row for no household are each refused by name;
`a_side_file_with_no_demand_row_keeps_every_byte_of_the_dealt_opening` (`tests/national_household_units.rs:3438-
3466`) still holds both pins with no cash row. The committed side file holds no cash row until Task 14, so no pin
moves here.

**Files:** `policy/game.rs`, `policy/builder_keys.rs`, `policy/admission.rs`, `opening/pace.rs` or a small module
beside it for the rows, the compiler's error type, `tests/national_game_policy.rs`,
`tests/national_household_units.rs`. (Those two test files hold a blocked task's unfinished work; the run's notes
say how to treat it.)

- [ ] **Step 1: the tests**, red.
- [ ] **Step 2: the rows, the admission and the compiler.**
- [ ] **Step 3: the scoped gate**, `binary(shipped_world_bytes)`, `binary(national_household_units)`; commit.

### Task 24: A rebuilt scenario's text may hold a household table (policy)

Commit `fix(economy): a rebuilt scenario's text may hold a household table`.

**Why.** Found by Task 20's builder. The policy refuses a text above 262,144 bytes (`MAX_POLICY_BYTES_SCHEMA_8`,
the stage 5 plan's E4), a ceiling set when the scenario was its defines alone: 43,066 bytes today. A going day
one adds the day-one demand of 187 places (about 138,000 bytes) and a row of money for each of 1,918 households
(about 192,000): about 373,000 bytes with the defines. Nothing stored leans on the ceiling: a captured source
row may hold 32 MiB (`economic_catalog/codec.rs`, `MAX_SOURCE_BYTES`).

**Decision.** `MAX_POLICY_BYTES_SCHEMA_8` is `1_048_576`: what the repository allows a committed file. Its
comment says so. `MAX_POLICY_BYTES` (schema 7 and earlier) stays 65,536, and every refusal of a text of schema 7
stays as it is. The builder under `tools/` keeps its own `POLICY_BOUND` of 262,144 for the defines it writes and
is not edited; the hand-off notes that its comment ("it moves only with that bound") is mended when the stage 5
plan's Task 14e next edits the builder.

**Tests** (`tests/national_game_policy.rs`, the test that pins both ceilings, near its `padded` helper): the
literal follows; a text of schema 8 padded to exactly the ceiling parses and one byte more is `Bounds`, by `parse`
and by `from_captured_bytes`; a text of schema 7 padded to 70,000 bytes is still `Bounds`. New and red before this
task: `a_text_of_schema_8_between_the_old_and_the_new_ceiling_parses`, the fixture padded to 300,000 bytes.

**Files:** `rust/crates/babylon-persistence/src/national_economy/policy/game.rs` (the constant and its comment),
`tests/national_game_policy.rs`. A doc comment or test elsewhere in the crate that names 262,144 as THIS ceiling
follows and is listed; no other figure of 262,144 is this ceiling (row limits of other things use the same
number).

- [ ] **Step 1: the test**, red. **Step 2: the constant.**
- [ ] **Step 3:** `binary(national_game_policy)`, `binary(national_household_units)`,
  `binary(shipped_world_bytes)`, the scoped gate; commit.

### Task 21: The recorder of a going day one (test; replaces Task 14)

Commit `test(persistence): record a going day one's demand and money`.

**Why.** R23 and R27. Task 14's recorder played the opening with the money the defines give and held every pair to
0.2%. It did not rest in sixty rounds, though its totals had settled by round 18: about 125 small pairs change
between two values every round. A probe that carried the households' money with the table, compiled each round
with the mean of two rounds and rested on totals rested in 18 rounds, and every pace came out near 1.

**Where its builder starts.** The unfinished recorder of 28 November is kept outside the repository, as a patch on
the tree as Task 20 left it; the run's notes give its path. The builder lays it over the tree first (`git apply
--3way`; a hunk that does not lay is joined by hand, keeping both sides, and named in the hand-off). `git status
--short` then shows it: the helper `tests/support/demand_record.rs` (the
reading of a played period, the table, the side file's text, the bound of the units counted twice, the pace
lines), `tests/support/shared_only_side.toml`, and in the two test files the round (`play_round`, `print_round`,
`print_paces`), the pin `DEMAND_TEXT_SHA256` with its test `the_committed_demand_is_its_digest`, the two `DEALT`
pins moved onto the shared-only side text, `the_side_file_switches_shared_custom_on` reading the committed file's
rows, and `record_national_opening_demand`. What Task 14 says under "What a test can read" and of the units
counted twice stands and is built there. This task changes the rounds, the rest and what is written; it keeps the
reading.

**Decision.**
1. **A round.** Round 0 compiles the defines with the side text `shared = true` alone (`SHARED_ONLY_SIDE`), as
   today. Round `k >= 1` compiles `defines + "\n" + side_k`, where `side_k` holds `shared = true`, `room_ppm =
   3000`, `country_pace = true`, the demand rows `T_k` and the cash rows `C_k`. Each round plays period 1 under
   `RuleSet::Country` (Task 19; `play_round` plays `AllSixWithBenefits` today, and Task 19 left `#[expect(
   dead_code, reason = "played from Task 14")]` on the variant in `tests/support/country_bench.rs`, which goes
   now) and reads:
   - `R_k`, the table the reading gives (`demand_record::table`, as today);
   - `P_k`, what each household account of the opening was paid as an owner at that close: the sum of `paid` over
     `stepped.receipts.distributions` and `.company_distributions` whose `beneficiary` is the household; 0 where
     it was paid nothing. Every household of `opening.households`, of every scope, has a figure. Most are 0 (in
     the probe 1,268 of 1,918): a household that owns no share is paid its wages and its public transfers inside
     the period and spends them there. What a household kept after its last tier is not carried into the next
     round: it grows every round, and the rounds would never rest.
2. **The next round.** `T_1 = R_0`; for `k >= 1`, `T_(k+1)` is the mean of `T_k` and `R_k`, pair by pair, rounded
   down (a pair that one of them lacks counts 0 there). `C_(k+1) = P_k`: a household opens the next round with
   what the last close paid it (R23). A household is named in a cash row by the `local_name` of its
   `household.subject` (`StableElementKey::Node { local_name, .. }`, as `tests/national_twelve_trades.rs` reads
   it); the test never builds the name, and it is the name Task 20's compiler matches a row by
   (`CashRow { household, micros }`, `opening/cash.rs`). `micros` is a `u64`: a figure that does not fit is
   refused by the recorder with the household's name, never clamped.
3. **Rest.** A round `k >= 1` is STILL when, for each of the eight products, the counties' totals of `T_k` and of
   `T_(k+1)` are equal or differ by less than 5,000 parts in a million of the first, and the counties'
   households' money in `C_k` and in `C_(k+1)` is equal or differs by less than 5,000 parts in a million of the
   first. Whole numbers, in `u128`: `was == now || abs_diff x 1,000,000 < 5,000 x was`. The counties are the
   places whose location `tests/support/economy_health.rs` `scope` calls `domestic`: a table's key is a place's
   bare label and a cash row's a household's name, so the test maps each to its location through
   `opening.households` first. The recorder rests after two still rounds in a row. At most 32 rounds:
   `demand_record::MAX_ROUNDS` is raised from 12, and the rest's constant `STILL_PPM: u128 = 5_000` stands beside
   `BAND_PPM`. The pairs outside `BAND_PPM` (`moving`, given the table the round COMPILED) and the bound of the
   units counted twice are still printed each round; they no longer decide the rest. The check that a period
   takes at most 60 seconds stays.
4. **What it writes.** When round `k` is the second still round, the side file is `side_k`: the text that round
   compiled, so the committed file is a round that was played. The settings, then the demand rows by place then
   product, as today, then the cash rows by household as ONE inline array with a row a line (`cash = [`, a line
   `{ household = "...", micros = N },` a household, `]`): a block a household is a quarter larger. The file
   comes to about 330,000 bytes; Task 24 gives the text its room. `demand_record::side_text` takes the table and
   the cash. It prints the file's bytes, its rows of each kind and its sha256; `DEMAND_TEXT_SHA256` takes that
   digest.
5. **The print of a round:** for each product the counties' total of the table it compiled, of what it recorded
   and of the next table; the counties' households' money at the open (the compiled `opening_cash` of that
   round's opening) and what they were paid at the close; the short markets by moment and scope and what they
   were paid above posted prices (`sum((clearing_price - quote_price) x sold_quantity)`); the pairs outside the
   band and the largest move; the bound of the units counted twice by product and scope; whether the round is
   still; the seconds of the compile and of the period. At the end, each pace as Task 13 works it and the rows by
   product, as today.

**Tests** (default):
- In the helper's own `#[cfg(test)]` module: `the_mean_of_two_tables_rounds_down`: `{(a, food): 5, (b, food): 0}`
  and `{(a, food): 8, (b, food): 1}` give `{(a, food): 6, (b, food): 0}`; `{(a, food): 5}` and `{(b, food): 9}`
  give `{(a, food): 2, (b, food): 4}`. And `a_round_is_still_under_five_thousand_parts`: 1,000,000 then 1,004,999
  is still; 1,000,000 then 1,005,000 is not; 1,000,000 then 995,001 is still; 0 then 0 is still; 0 then 1 is not.
- Beside the pin, where the defines are at hand: `the_side_text_carries_the_cash_rows`: a table of two pairs and
  two households' money give a text that `NationalGamePolicy::parse` (joined to the defines) admits and reads back
  to the same rows.
- `the_committed_demand_is_its_digest` (as today, with the new digest), and in `tests/national_game_policy.rs`
  `the_side_file_switches_shared_custom_on`: the committed file's demand rows as the unfinished work asserts them,
  and its cash rows: not empty, sorted by household, no name twice.

**Files:** `tests/national_household_units.rs`, `tests/support/demand_record.rs`,
`tests/support/shared_only_side.toml`, `tests/national_game_policy.rs`,
`content/scenarios/national-rebuilt/opening-custom.toml`.

- [ ] **Step 1: the helper's tests**, red; then `mean`, the rest and the side text.
- [ ] **Step 2: the rounds.** Run the recorder once by name, in the background, with a log (a round is about
  half a minute; the probe rested in 18). If it does not rest in 32 rounds, keep the work and the log and return
  blocked=true: do not change the band, the rounds, the room or the mean.
- [ ] **Step 3: the pin and the gate:** `DEMAND_TEXT_SHA256`; `binary(national_household_units)` (a pin that reads
  the committed side file may move once: list each with its old and new value; the two `DEALT` pins read
  `SHARED_ONLY_SIDE` and do not move), `binary(national_game_policy)`, `binary(shipped_world_bytes)`,
  `mise run check:hygiene` (the side file stays under 1,048,576 bytes: say its size).
- [ ] **Step 4: commit** the file and the tests; in the body the lines of the two still rounds, the paces and the
  file's digest.

### Task 23: A public body keeps its staff (engine)

Commit `fix(material-circuit): a public provider keeps its staff while its money pays them`.

**Why.** Ruled twice and not built. ADR327, S4: "UNTIL THE AGENCIES ARE BUILT, a public body keeps the staff the
data gives it and pays them from its budget." ADR325, N3: a public provider "hires within its grant and is cut
when its public body runs short". Counted on 29 November: the country's 959 public providers (9.3 million people)
are asked on day one for 77% of what their people can do, because the data puts public jobs where the offices are
and the asks where people live, one unit a person, bought in the buyer's own place. At the first close they plan
88% of their hours and the bound's `Inputs` limit takes 6% more, so 1.51 million are let go at the second close,
though no public body ran short of money (no `Money` row among the 959).

**Decision.** In a world whose market policy asks for the bound on hiring (`AdjustmentRule::HiringWithinMeans`),
for a public provider:
- **The world asks:** read inside `services::market::update` with `adjustment::asks(&policy.adjustments,
  AdjustmentRule::HiringWithinMeans)`. The plan is made (`ServiceClose::plan`) before `transition/state.rs` reads
  the rule, so the gate cannot sit there.
- **A public provider** is the engine's own test, `adjustment::policy::is_shared_service` (a market policy, a
  period service, and no place in the order of paying), which the resting price and the owner's restart have
  used since the N3 task. It is private to `adjustment`: re-export it from `src/adjustment.rs`.
1. **Its plan for the next period is what its people can make:** `floor(hours / labor hours a batch) x units a
   batch`, where `hours` are what its members offered in the closing period (`economy.member_labor`, the rows of
   `state.period`, `available_hours`, joined to `economy.employment` for the site and the unit, as
   `adjustment/rest.rs` `sites_with_hours` reads them; never `state.labor[..].available`, which falls as hours are
   used). It is capped by the batches of `capacity::process_available(catalog, state, process, site,
   next_period)`, and it is never under today's plan (`requested_quantity.max(future)`, the public branch of
   `planned_quantity`).
2. **The bound on hiring does not cut it for its service inputs:** in `maker`, the line that lowers `by_inputs`
   is skipped for it; the input's cost is still added to `per`, so the money test is whole, and the `Capacity`
   and `Money` limits stand. `rebound` calls `bound_hiring` and needs nothing more. So its staff are kept while
   its money pays them, and it is cut when its public body runs short, as N3 says.

**What follows, and is meant.** With its plan raised the provider also commits, and asks for, the service inputs
of every batch its people can make, as it does in period 1 of the opening (which plans `employed x hours a person
/ labor a batch`); what it does not use is used up unused. An office keeps its rooms and its light whether or not
people come. Its grant is sized for that (payroll, wear and inputs of its whole capacity), and its providers keep
the custom they open with. Its goods inputs still cap its labor request where its stock is short; Task 22's
count shows whether that happens in the country. What it performs in a played period is still what it is asked
for and can get inputs for. No other seller changes, and a world that does not ask for the bound plays every byte
it plays today. The 863 public-owned sellers of household services live on their sales, not on a budget, and stay
under the sellers' rules until the agencies are designed; the hand-off says so.

**Tests,** on `tests/market_clearing/service_support.rs` (`ServiceFixture`: it has `PUBLIC`, left out of the
order, beside the private `LOCAL`, with `adjustments` and `public_capacity`; the N3 task's own fixtures are
private to their modules). `PUBLIC` gains a service input for the second test. State the fixture's own figures
in the hand-off.
- `a_public_provider_plans_for_all_its_people`: `PUBLIC`'s members offered the hours of 100 units and it was
  asked for 60: it plans 100 for the next period and asks for all its people's hours; `LOCAL`, with the same
  people and the same asks, plans 60.
- `a_public_provider_is_not_cut_for_its_inputs`: the provider of `PUBLIC`'s service input performed 60 for it and
  plans 60% of what it performed. The bound leaves `PUBLIC`'s hours whole, limit `None` (before this task: the
  hours of 36, `Inputs`). A private buyer of the same provider, with capacity above what its inputs feed, is
  cut, limit `Inputs`.
- `a_public_provider_is_cut_when_its_money_runs_short`: money for half its batches: half its hours, limit `Money`.
- `a_world_without_the_bound_plans_a_public_provider_as_before`: the same fixture without the rule plans 60.
- The adjustment bench's digests do not move (`-p babylon-material-circuit --test adjustment_bench --run-ignored
  only`, once): no world of the bench, of the small worlds or of the client has a public provider.

**Files:** `rust/crates/babylon-material-circuit/src/services/market.rs` (the plan), `src/adjustment/bound.rs`,
`src/adjustment.rs` (the re-export), `tests/market_clearing/service_support.rs` and a test file beside it. No
persistence file. The shipped country has public providers, so the ignored pinned rows of
`the_bench_digests_before_the_squares` move with this task for the sets that ask for the bound; this task neither
runs nor edits them, and Task 22 pins them again (R35).

- [ ] **Step 1: the tests**, the first two red.
- [ ] **Step 2: the plan and the bound.**
- [ ] **Step 3: the scoped gate**, `binary(shipped_world_bytes)`, `binary(national_household_units)`, the
  adjustment bench once; commit.

### Task 22: The first periods, counted (test; replaces Task 15)

Commit `test(persistence): the rebuilt country's first periods, counted`.

Built after Task 23, so that its print is the country as the three tasks leave it.

**Why.** Task 15 asked every large seller to be within 1% on day one. The counts of 29 November showed that this
is not what decides whether people keep their work: with the going period's table the sellers of household
services were asked for 99.3% of what their people could make, and the layoffs came from the bound on hiring, from
trades the opening does not pace, and from each close's cuts feeding the next. The Director's word of 28 November
is a proof loosened to what play needs. So day one is proved by trade, and the first eight closes are counted
beside it, by cause, so that every later mend is read from the same table (R29).

**Decision.** The ignored test `the_rebuilt_opening_closes_its_first_periods` (the stage 5 plan's Task 14j) plays
EIGHT periods under `RuleSet::Country` with the committed side file (today: three, under `AllSixWithBenefits`,
and it asserts three rows), and keeps what it asserts today (no period refused; `assert_money_totals_equal`). Its
ignore reason becomes `"eight periods of the rebuilt country"`. The new tables take the place of
`print_first_period` wherever the two would print the same figure; the hand-off says what was kept of it.

After step `k` it prints "close `k`", from that step's published receipts and the state only:
- **A line of the period:** people at work at the close and let go at it (the counties' `jobs` "all" as
  `bench_row` gives them); what households bought, were paid in wages, in payouts and in public transfers, and
  paid in tax (`receipts.money_transfers` by purpose); their money at the open (`bench.state()` before the step)
  and at the close; the short markets and what they were paid above posted prices; the state's freight lots and
  the aid book's.
- **A line for each trade and ownership that has a workplace.** The trade as `bench_row` reads it
  (`format!("{:?}", site.function)`); a workplace is public where an `opening.institutions.ownership` claim on it
  has an `AccountId::Public` beneficiary (as `tests/support/opening_census.rs` reads it), else private. It prints
  the workplaces; people at the open and the close; hours offered, planned and used in the period
  (`LaborUseReceipt`: `available_hours`, `planned_hours`, `used_hours`); the hours the bound was asked for and
  allowed for the NEXT period, and for each `HiringLimit` the rows and the hours cut. The bound's rows are
  `stepped.adjustments`, the `AdjustmentReceipt::HiringBound` among them; after step `k` their `period` reads
  `k + 1`; a row has one `limit`, and the hours it cut are `asked_hours - bound_hours`.
- **THE GAP BY CAUSE** on the same line, in hours, by workplace and summed: `plan` = hours offered in period `k`
  less hours asked, where that is above 0; `capacity`, `inputs`, `money`, `other` = the hours each limit cut;
  and `asked above offered` = hours asked less hours offered, where that is above 0 (a workplace that wants more
  people). People leave one close after the cut that sets them free (staffing keeps the larger of this request
  and the last close's), so the gap of close `k` is read beside the people let go at close `k + 1`; the table's
  header says so.
- **A line for each trade that makes a storable good** (a process output of `CommodityKind::Storable`): batches
  planned for the period and run (`ProductionReceipt`: `planned_batches`, `produced_batches`); units shipped and
  waiting on orders, the closing stock, the output buffer and the batches planned for the next period
  (`ProductionPlanReceipt`: `dispatched_quantity`, `unshipped_quantity`, `closing_output_stock`, `output_buffer`,
  `planned_batches`); and, for the makers of equipment, the machines the counties' workplaces asked to replace
  and to add at that close, the machines admitted and their money (`InvestmentReceipt`:
  `replacement_requested_units`, `expansion_requested_units`, `admitted_units`, times `unit_price`).
Hours are printed in millions with one decimal worked in whole numbers, people in thousands, money in millions of
dollars; no floating point.

It asserts the lead's bands, each a floor under what the mends gave in the probe of 29 November, so that a later
change that loses one is seen. A miss is a FINDING: print it, keep the work, return blocked=true.
1. **Day one, by trade.** In period 1, for every trade that has a private workplace, its private workplaces
   together use at least 940,000 parts in a million of the hours their people offered (probe: the lowest is
   extraction, 954,300; household services 971,500; business services 984,300). Public workplaces are printed and
   not held (probe: public provision 774,400, public leisure 878,000).
2. **The first close's money test.** At close 1 the `Money` limit cuts at most 30,000 parts in a million of the
   hours offered at the private workplaces of household services (probe: 15,400; before Task 17: 180,800).
3. **The second close.** The people at work after period 2 are at least 940,000 parts in a million of those at
   work after period 1 (probe: 948,000 before Task 23, which keeps 1.5 million more; before Task 17: 916,100).
   And the public providers (the workplaces of `PublicProvisioning`) let go at most 10,000 parts in a million of
   their people at the second close: period 2's separations over the people they opened period 2 with (probe,
   before Task 23: 162,600).
4. **Short markets on day one.** Over period 1's market clearings whose seller is a workplace of the counties, all
   moments summed, `sum(sold_quantity x (clearing_price - quote_price))` is at most 80,000 parts in a million of
   what the counties' households paid for what they bought (built: 54,304, of it local services 28,342, utility
   16,630, household goods 8,780 and restocking 553; the probe's table gave 36,900; R37). The design's 1% is not
   met and is not asserted; the test prints the figure beside the design's, each moment's part, and the same sum
   for sellers abroad apart.
The bands are constants at the head of the test, each with its probe figure in its comment. Nothing is asserted of
periods 3 to 8: they are printed.

Then, once each: `binary(shipped_world_bytes)` and the engine's adjustment bench (`-p babylon-material-circuit
--test adjustment_bench --run-ignored only`), every digest as committed (proof 4); and the ignored
`the_bench_digests_before_the_squares` of the same file, which plays the SHIPPED country under five rule sets.
Tasks 17 and 23 changed what the bound on hiring does where a workplace has unpaid owners or is a public
provider, and the shipped country has both. So in that test the rows of `None` and `Market`, which do not ask for
the bound, hold as committed (a move there is a FINDING: stop), and the rows of `NoSeekers`, `AllSix` and
`AllSixWithBenefits` are pinned again from this one run, each with its old and its new digest in the commit body
(R35). Nothing else is pinned again.

**Files:** `tests/national_household_units.rs` and a helper in `tests/support/` for the tables.

- [ ] **Step 1: the tables and the bands.**
- [ ] **Step 2: run it once**, in the background with a log (about five minutes of play). The whole print goes in
  the hand-off.
- [ ] **Step 3: the three long checks**, once each; pin again only what the text above allows.
- [ ] **Step 4: commit**; in the body the eight period lines, the gap by cause of closes 1 and 2, and the rows
  pinned again.

## Ruled by the lead on 27 November, after the one check

1. **The bounds.** No register limit binds today (Task 1). The engine's bounds on a period's service orders and
   receipts do: Task 9 raises both. The register's family limits are ruled with the register's own task.
2. **C3 and zero shares:** in weights, as Task 12 has it (the gate's R1 made a share a weight): a second row of a
   millionth of the ask for a service; a row whose weight comes to 0 is dropped.
3. **How custom moves inside a period:** forward, a product's short markets first (the gate after Task 1, R4).
   My first ruling (forward only, in seller order) did not stand against the design's own words.
4. **Moved custom takes only the room left** after a market's own asks; it never makes a market short.
5. **"Asked"** is what buyers ask and can pay for at the posted price (the gate after Task 1, R1; my first
   ruling, the requested units before cash, counted wants nobody could pay for).
6. **The switch and the table of day-one demand** live in the side file beside the rebuilt scenario, joined to
   the defines by the test support. A loader for the shipped path is later work (the game's own turn).
7. **A carved account keeps one row,** at its parent's seller of largest share.
8. **A shop's reach is its people's hours.** Its room is not read (Task 14g sizes the room to those hours).
9. **The pace is recorded now, and again after the builder's own run** (the stage 5 plan's Tasks 14e and 14f).
10. **Public schools and hospitals get the pace with household services** and keep their staff (ADR327, S4), until
    the agencies are built.
11. **The recorder rests at 0.2% a pair,** at most 12 rounds (Task 14; tighter than the room of R9, which a
    table 0.5% off would use up).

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
- **R3.** Task 9 raises the engine's bound on a period's service orders. A reading of the code confirmed that a
  period's orders of both stages stand at once, that the raise moves no encoded byte, and that the stored side
  holds its own figures. The bound on service receipts stood 6,222 above the count: Task 9 raises it too (R15).
- **R4.** Custom moves forward inside a period, a product's short markets first (Task 7).
- **R5.** The purse is split by posted cost (Task 6).
- **R6.** A shop's "able" is what its offer can hand over: its hours less the hours the offer holds back.
- **R7.** A seller's room for households is its reach less the workplaces' asks at it.
- **R8.** The three services sold across the country are dealt so that every seller is asked the same share of
  its reach; a share outside 99% to 101% is brought to the Director (P5 gives those three no pace).

## Ruled by the lead on 28 November, after the check of the compiler tasks

The check's twelve findings are worked into Tasks 9 and 12 to 15. Beside them the lead counted the saved rows of
27 November's played runs, and ruled:

- **R9. The pace leaves room.** `room_ppm = 3000`: a paced seller can make three parts in a thousand more than it
  is asked. On those rows a market short by one part in two thousand paid nine times its posted price; the
  emulation whose figures the design's proof 1 quotes left 1%.
- **R10. The dependencies and the regions abroad are paced too,** each as a place, a state and a country of its
  own, for every service and for the shops. Left alone their leisure opened 2% to 6% short and paid a hundred
  times the posted price ($637 thousand million in one period); the emulation paced them by seller.
- **R11. C3 is for services,** and its second row carries a millionth of the ask: in a period where that is less
  than a unit it asks nothing, and it is there when the first seller is short or shut.
- **R12. A short place takes what it lacks from the fewest sellers,** the largest room first, so that the rows
  stay inside the engine's bounds.
- **R13. A seller whose workplaces ask its whole target** holds no household row; the proof lists such sellers.
- **R14. Utility, business services and leisure get one pace for the whole country each,** as one setting of the
  side file (`country_pace = true`), and their price a unit stays. RULED by the Director on 28 November: "Pace
  now, close it later (Recommended)" (ADR330, T1); it was the lead's call until then. Rule
  P5 reads "keep the country's pace ... balance there". On 27 November's rows the country's shares were 99.6%
  (utility), 99.7% (business services) and 105.4% (leisure): leisure would open over-asked at every seller, proof
  1 could not hold, and a need-bearing trade a few tenths of a percent from short is one rounding from a price
  several times the posted one. With `false` the three have no pace in the country, as P5 reads to the letter,
  and the proof prints a FINDING. Their price does not follow this pace: leisure is bought with what money is
  left, so a cheaper unit is asked for more and the recorder would never rest; the trade's margin takes the
  difference: leisure's sellers take in about 5.4% more than their costs assume (about $4.5 thousand million a
  month on 27 November's rows; what is left over their direct costs goes from about $11 to about $16 thousand
  million), the other two a few tenths of a percent less. An earlier text of this ruling said "about 5% more
  for leisure's owners": that was a share of sales, not of what the owners keep. The next working-out of the
  country's numbers closes the gap at its source (stage 5 plan, Task 14f, decision 5). When the three country
  shares read 1 the setting goes off and P5 holds to the letter.
- **R15. Task 9 raises the bound on a period's service receipts too,** the stored side keeping both its figures.
- **R16. Task 16 is built before the compiler tasks,** so that the engine's shared custom is proved in the small
  world before the country is dealt on it.
- **R17. A seller's reach reads its people before the attendance plan** (Task 5b). Task 3 said "after
  `fund_attendance`", which is the plan's own hours: the lead's error against C4, found by the second check.
- **R18. The proof asserts its bands for large sellers** (a reach above 10,000 units or hours) and prints the
  rest: below that, whole numbers alone move a seller by a percent. The sum paid above posted prices counts
  sellers of every size.
- **R19. A finding for the builder's own run, not for this plan.** Counted on the played first period at
  `7d2de3219` (a throwaway split of Task 14j's print by scope): of $14.0 thousand thousand million paid above
  posted prices, $12.6 is consumer goods in the twelve regions abroad, each short by 88%; leisure abroad $0.64;
  the country's shops $0.67, its care and leisure $0.04, its power and housing $0.02. Counted again at
  `49bfe8a60` with the shops' own books: on day one households ask their shops for nearly their whole lists of
  goods (abroad all of it; at home 99% of the food list, 96% of materials and 88% of consumer goods). A shop's
  hours go to its goods in the order of its markets: food and materials are handed over in full and consumer
  goods get the hours left (abroad 12% of what is asked, at 55 to 104 times the posted price). The hours those
  asks need are 1.51 times the hours at work in the shops abroad and 1.34 times at home. The recorder will
  therefore give shops a pace near those figures: expect it. A pace that far from 1 across a whole scope is a
  finding for the builder's own run (stage 5 plan, Task 14f, decision 5): either households hold more money
  for goods than the builder's tiers assume, or they spend it in another order than the builder counts. An
  earlier text here said "about twice", from 27 November's rows: on that day's engine the same shop abroad
  handed over four times as many consumer goods. For period 2 the shops abroad hire up to what is asked (from
  97.7 to 147.4 thousand million hours) and the shops at home from 4.59 to 5.78 of the 6.14 asked, so the
  shortage is mostly a matter of day one.

- **R20. A provider with room takes carried custom (Task 16, amended on 28 November).** The small world's first
  build found that in a played period no service market had room for carried custom: a stage's batches are capped
  by each provider's own funded asks before its markets are admitted (the price design of 20 November, section 5).
  Ruled by the lead, inside C6 and with no rule of either design changed: a product open to a carry is not capped
  before its market, and its batches are cut to what its admitted orders need after it, so that still no provider
  runs a batch for need nobody pays for. Task 7's tests handed the stage its potential output and so did not show
  the fault; this plan's sentence that a service market offers what its plan makes was wrong. The goods carry is
  not touched: a shop sells from stock. One independent reader tried to refute the mend against the code before
  it was built and found nothing blocking; what follows from it in a world with share rows is listed in the
  task's decision 3. Told to the Director.

- **R21. The id-order proof for clinics is closed by a true mirror (Task 16b, 28 November).** Task 16's mirrored
  pair differed in the short market's price and in what accounts paid, for a likely cause that was not proved: the
  two clinics' staff accounts are of different kinds and the mirror did not swap them. A cause is counted before
  it is stated, and this one bears on a failure condition of the approved design, so the lead does not count proof
  3 as closed on it. Task 16b builds the mirror in which only the ids change and asserts every figure by role.

- **R22. Tasks 13 and 14 follow the code as Task 12 built it (28 November).** One reader checked both tasks
  against `57257c77b` before a builder saw them; every figure of Task 13's examples followed, and six sentences
  did not stand. Ruled by the lead in mending them: (a) the pace sits between the workplaces' asks and the
  posting of offers, so `post_offers` and `custom::deal` are each split; (b) the paced templates are appended
  inside `wire`, since the trades' templates are compiled before any reach exists; (c) the reaches are read for
  every location, a dependency and a region abroad among them, or they could not be paced; (d) the pace and
  the targets read reaches at the country's units a batch, and only the reach rows are at a site's own; (e)
  only a place whose row is 0 keeps Task 12's weights: a place with no capacity takes its turn like any short
  place, and what no place has room for goes by reach where no `C` is left; (f) a table is refused by the
  policy where the policy can see the fault and by the compiler where only it can; (g) the recorder cannot
  count once a unit that moved from a short seller to another (the receipts do not tell an order's own part
  from what moved in), so it works an upper bound of the units counted twice and rests only when that bound is
  inside its band.

## Ruled by the lead on 29 November, after six counts of the first periods

The recorder of Task 14 did not rest on 28 November, and the lead counted why before mending it. Six runs on the
rebuilt country (the recorder to sixty rounds; the payouts of the first closes; eight periods under five settings;
an opening that repeats itself; the first two closes workplace by workplace; one mended rule) gave this:

- The recorder's totals settle by round 18. What never passed was its rest test: about 125 small pairs change
  between two values every round.
- Day one was a spree. The counties' households open with $564 thousand million and buy for $1,223 against an
  income after tax of $739; from the second period they hold only what the last close paid them. Opened with that
  ($150), they buy for $840 on day one and $849 in the second period, the rounds rest in 18, and every pace comes
  out near 1 (household services 1.04, housing 1.06, the shops 0.99; utility 1.005, business services 1.002,
  leisure 0.929 for the country).
- A company pays its owners a period late, so the first close paid households $32 where the second paid $508.
- The engine's general row bound refuses a calm country's freight lots (65,696 against 65,536).
- The bound on hiring charges a wage on owners' unpaid hours. With that mended in a probe, the second close lets
  8.4 million go where it let 13.6 million go.
- Sellers fit their buyers on day one: household services are asked for 99.3% of what their people can make.

Ruled on that, and built by Tasks 17 to 20 before the recorder is written again:

- **R23. The opening is a going period.** Each household opens with what the last close paid it (Task 20 carries the
  rows; the recorder writes them). ADR313's O7 already has it: only what is left after the last tier is kept. This
  replaces, for a world whose side file holds cash rows, the homes design's call 5 ("two periods of its needs"),
  which was the lead's own call there. Told to the Director.
- **R24. The bound on hiring counts a wage only for paid hours (Task 17).** A defect inside rule A6, mended; no rule
  changes. The stop rule's limit and the order of hosts keep the largest wage and are named there.
- **R25. A company pays on at the same close, where the world asks (Task 19).** The lead's ruling, not a rule of
  ADR314: a seventh switch in the engine's list, so that every existing world keeps its bytes. For this task alone
  the plan's constraints are lifted so far: it edits `contracts/material_circuit_v4.yaml` with its pinned digest,
  and one file each of `babylon-circuit-worlds` and `babylon-client`. The pay fight reads what workplaces pay their
  company (PF7) and is not touched.
- **R26. Freight lots have a bound of their own (Task 18),** 262,144. The aid book's lots keep the general bound, so
  no limit of the stored record moves.
- **R27. The recorder (Task 14) and the proof of day one (Task 15) are written again after these four are built,**
  once, with one check: the recorder carries the households' money with the table, writes the mean of two rounds,
  rests on plain totals, and plays `RuleSet::Country`. The unfinished work of 28 November is kept as a patch and is
  where its builder starts. The texts of Tasks 14 and 15 above stand until then as the record of what was tried.
- **R28. No pin of the rebuilt country moves in Tasks 17 to 20.** The committed side file gains no row until the
  recorder runs.
- **R29. Not mended by these, and counted.** With all four in a probe, 8.4 million are still let go at the second
  close: the makers of machines 2.5 (they are sent orders for 44% of what they make), public provision 1.5 (asked
  for 88% of what its people can do), household services 1.9, the makers of food, goods and materials 1.5,
  business services 0.5. And the slide then feeds itself: 153.0 million at work after the second period, 138.4
  after the third, 108.5 after the fifth, 73.5 after the eighth. Leisure is bought last and takes the first loss
  (its sellers are asked for 71% of their hours in the second period), and sellers who pay idle hours run short of
  money for the next period's. Public transfers halve in the fifth period while the fund still holds a quarter of
  its money: why is not counted. What follows from that is not this plan's to rule: every trade's own pace by the
  recorder (the lead's call under ADR330's "pace now, close it later", to be brought to the Director), the design
  of the machines' orders, and the measurement of one calm year and of one year after a single stoppage, brought
  to the Director with its figures.

## Ruled by the lead on 29 November, later: what the counts of the open trades gave

While Tasks 17 to 20 were built, two readers counted the two largest trades R29 names, from committed files and
the probes' logs. Their reports are kept with the lead's notes; what binds is here.

- **R30. Task 21 replaces Task 14** (the recorder rests on totals, compiles the mean of two rounds and carries the
  households' money), and **Task 22 replaces Task 15** (day one is proved by trade, and the first eight closes are
  counted by cause). The design's first proof asked every seller to be within 1% on day one; the lead's bands in
  Task 22 are looser and are floors under what was counted. Told to the Director.
- **R31. A public body keeps its staff (Task 23).** Not a new rule: ADR327's S4 and ADR325's N3, which the engine
  did not yet do. It holds for the engine's public providers (the 959 sites of public provision). The 863
  public-owned sellers of household services live on sales and stay as they are until the agencies are designed.
  The check gave the lead a choice: keep only the people, or keep the plan whole. The plan is kept whole: the
  provider goes on asking for the rooms, the light and the offices' work of its whole staff, as it does in the
  opening's first period and as its grant is sized, so its providers keep the custom they open with.
- **R32. The order is Task 24, Task 21, Task 23, Task 22.**
- **R36. The scenario's text gets room for a household table (Task 24).** Task 20's builder found that the money
  of 1,918 households does not fit under the policy's ceiling of 262,144 bytes, which the stage 5 plan (E4) set
  when the scenario was its defines alone. Nothing stored leans on it. It becomes 1,048,576, what the repository
  allows a committed file. The other road, a table of only the households that are paid something, would make a
  household the table forgets open with nothing, unseen; the lead did not take it.
- **R35. The shipped country's long records follow the bound.** The ignored `the_bench_digests_before_the_squares`
  pins five periods of the shipped country under each rule set. Tasks 17 and 23 change the bound on hiring where a
  workplace has unpaid owners or is a public provider, and the shipped country has both; so the rows of the sets
  that ask for the bound (`NoSeekers`, `AllSix`, `AllSixWithBenefits`) are pinned again once, in Task 22, with
  the old and the new digests listed, and the rows of `None` and `Market` hold. This amends R28, which spoke of
  the tests that run by default.
- **R33. The makers of machines: the design is not short of buyers; the built opening is.** Counted from the
  builder's own record: 88,978 machines wear out a period, 41% are bought abroad, and the country's makers can
  make 62,034, so the design keeps them busy ("about one in a hundred is replaced each period ... and the makers
  of capital goods have customers from the first period"). Played: the country's workplaces ask for 40,295 at the
  first close and 50,350 at the second, an order is placed at a close and ships in the next period, so the makers
  ship nothing in period 1, plan a sixth of their work and let five in six of their people go. Why the asks run
  at half the designed wear is not counted (ADR327 lists it as open: "machine orders come due an eighth of a
  workplace's machines at a time and wait a period"). Task 22 prints the asks period by period; the mend is
  written from that print. And no machine is sold abroad in the built country: every order the makers held at
  the first two closes came from a workplace of the counties (26,598, then 38,125 waiting, to the unit), while
  the builder still counts 16,500 machines a period sold abroad. That was found on 27 November and its mend is
  ruled: machines are netted (the stage 5 plan's Task 14e, decision 5: "the country buys abroad what it bought
  less what it sold"). Tasks 14e and 14f of that plan (the builder's rules mended, the numbers again) are not
  built; the world-outside plan carries them in its Task 12. Until then the makers are sized for sales the game
  cannot make, and every count of the first periods reads with that in it. No new buyer is designed.
- **R34. A reading, not yet counted: a workplace that runs low cannot grow back.** The bound on hiring gives a
  buyer of a service its share of what each provider plans, by what the buyer took in the closed period
  (`adjustment/bound.rs`, `offered`), and a provider plans what it was asked in that period. A buyer that took
  little for one period is then held to little: the makers of machines ask 183 million hours at the second close
  and are allowed 17; the makers of food ask 491 at the third and are allowed 314, under what they worked. With
  several providers the worst one decides (`services/requirements.rs`, `shared_availability`: "a safe bound, not
  always the largest"). If the count bears it out, this is what makes one round of layoffs cause the next. It is
  an engine rule measured on the bench, so its mend is proved on the bench rows before it is built, and the
  Director hears it first.

- **R37. Band 4 is set from the built count.** Task 22's first run stopped on it. The lead had put the ceiling at
  50,000 parts in a million from the probe's table (36,900). The recorder's own table gives 54,304: two tables
  that both rest on totals differ that much seller by seller. The ceiling is 80,000, all moments summed as the
  probe summed them: a guard against the spree's return, not a proof of rest. It is tightened when the three
  country services are closed (the stage 5 plan's Task 14f), where utility's part belongs.
- **R38. The first eight periods of the built country, counted (Task 22).** People at work after each period, in
  millions: 161.7, 154.6, 141.5, 126.5, 112.3, 97.2, 80.1, 68.1. Public providers keep their staff (0.4% let go
  at the second close, where it was 16%). The hours that workplaces may not ask of their people, by cause, in
  millions, at closes 1, 2, 3 and 6: the workplace's own plan 931, 2,644, 3,062, 3,508; the limit from its
  suppliers of services 216, 599, 2,007, 4,814; its money 135, 144, 32, 147. Read from the print:
  - The first cut, at close 1, is 5% of all hours. The makers of machines plan a sixth of their work (399 of the
    931: R33). Every service trade plans one or two hundredths under its people: by the lead's reading, the
    pace's room and the table's slack, which the bound turns into people let go.
  - Leisure is bought last. Pay falls by a twentieth in period 2 and leisure's custom by three tenths (2,499 to
    1,749 million hours used); 4.7 million of its people are let go at the third close.
  - From the third close the limit from suppliers (R34) is between a third and more than a half of all the hours
    cut, and the trades it cuts are asking for MORE hours than their people offer: the makers of food ask 497
    with 446 offered and are allowed 301; the makers of machines ask 250 with 73 offered and are allowed 38. So
    R34's reading holds by trade; it is not yet counted workplace by workplace.
  - What short markets are paid above posted prices grows from 46 to over 300 thousand million dollars a period
    while buying falls from 846 to 486: the country runs short of goods and services while its people are let go.
  None of this is mended in this plan. On 29 November the Director ruled that the pay fight's first part and the
  country take turns (ADR335). The country's line goes on with the numbers worked out again (the stage 5 plan's
  Tasks 14e and 14f); the limit from suppliers is an engine rule measured on the bench, and goes to the Director
  with a proposal before it is touched.
- **R39. Where R33, R37 and R38 point at the numbers (29 November).** They name the stage 5 plan's Tasks 14e and
  14f. Two independent readers checked those tasks against the code, and they are replaced. Task 14p of that plan
  is the builder's mended rules, the compiler's wage and the numbers written again, in one commit (machines netted
  is its decision 5). Task 14q records a going day one again and counts the first eight periods again, with two
  sums of the hours the limit from suppliers cuts (R34). Read "Tasks 14e and 14f" in R33 and R38 as "Tasks 14p and
  14q". The world outside's Task 12 no longer carries them: it writes the numbers once more, with the cards. Band
  4 (R37) is tightened where the three country services are closed, which is the world outside's Task 13,
  decision 5, not Task 14f.

- **R40. R34 read again by an independent reader (30 November): it holds in part.** The ratchet is real, and it
  sits in the provider's plan, not in the share inside the bound. A private provider of a service plans only from
  the period that closed (`services/market.rs`, `planned_quantity`: what was owed and funded, or orders already
  placed, and a business places none), and inside the next period its batches are capped by that plan. Where the
  plan covers last period's custom the bound gives a buyer all the headroom, which is what it took. So a buyer is
  held at what it took, and any dip sticks. That is what ADR314's rule A5 was written against ("plans are made
  through the whole chain of supply, by orders placed at the close"); A5 is planned
  (`2026-11-21-adjust-1b-plans-through-the-chain.md`) and not built, held by the lead on 22 November because its
  prototype gained nothing on the small test world without credit. A result of the small world is no fact about
  the country (ADR335, T2). Two things R34 does not explain: from the third close the makers of goods are allowed
  fewer hours than they used, and inside every period the run falls under what the last close allowed (the makers
  of machines, period 2: allowed 83.9 million hours, used 6.8). So the next step is a count, not a mend: the stage
  5 plan's Task 14r counts what stops work inside a period. The reading of which term of the bound made each cut
  is designed and waits for that print. No rule is touched before the Director hears the proposal.

## The rules and proofs, task by task

| Rule or proof | Task |
|---|---|
| C1 rows by seller, each with its opening share | 2, 12 |
| C2 whom an account reaches | 1, 12 |
| C3 never one seller alone | 1, 12 |
| C4 the split by weight, people and machines | 3, 5, 5b |
| C5 each seller sees its share of the purse and the hold-back | 6 |
| C6 what a seller cannot serve moves on | 7, 16 |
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
| Proof 3 a seller is short | 7, 16, 16b |
| Proof 4 nothing else moved | every task; 15 runs the bench digests |
| Proof 5 the long run | not here (D-k; the opening design's section 8) |
