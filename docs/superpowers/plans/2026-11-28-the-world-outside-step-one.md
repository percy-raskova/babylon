# The World Outside, Step One: the Border and the Cards Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

Drafted once on 28 November 2026 against `c3ece121d`, for the code as it will stand after the shared custom plan's
Tasks 14 and 15 (built now, as test-only work). Each task names what it leans on. Checked once against the code and
once against the design; both checks are folded in here, once. Line numbers are those of `c3ece121d`; names bind and
line numbers do not.

**Goal:** The world outside the country becomes a cast of twenty-nine traders at the twelve gateways, each with a
card the player can read, each selling at a price the engine's own rule gives at the card's wage and spending, purse
by purse, what it was paid the period before; the rebuilt opening is built on them and is again at rest on day one.

**Architecture:** A probe of today's border and a gate come first (Task 1). The engine then learns a border of shape
B: traders and their purses are sites with no process, goods enter at a trader by a declared inflow and leave at a
purse by a declared outflow, each with a receipt, and the card's hours enter the ledger as never measured (Tasks 2
to 8). The policy admits the cards in a side file and the compiler opens traders in place of the regions'
economies; then the builder sizes the cards from the repository's 2024 trade and writes the rebuilt opening on them
in one commit with the hours; after that the proofs of day one, the screen and the long runs follow (Tasks 9 to 18).

**Tech Stack:** Rust (`babylon-material-circuit`, `babylon-recorded-labor`, `babylon-persistence`, `babylon-client`,
one refusal in `babylon-tick`), Python (the builder under `tools/` and its tests), TOML, SQL (the Archive's own
migration). No file under `contracts/`.

**Spec:** `docs/superpowers/specs/2026-11-28-the-world-outside-traders-and-agents-design.md` (approved 28 November
2026), rules X1 to X27, section 8 (the Director's rulings, points 1 to 7), section 10 (holes, data, what is left to
the plan), section 11, step 1. Records: `ai/decisions/ADR333_the_world_outside_becomes_traders_and_agents.yaml` (W1 to
W6) and `ai/decisions/ADR334_the_world_outside_design_approved_holders_franchise_cast.yaml` (V1 to V9). The design and
both records are committed by the lead before Task 1 (at `c3ece121d` neither is in `ai/decisions/`; the last record
there is ADR331).
Kept: the shared custom plan's rules and its lead's rulings R1 to R22; the stage 5 plan's Tasks 14e and 14f as
decisions, planned again here against traders (Task 12); ADR312 (the price of a short market), ADR313 O6 and
O11 (trade balanced in money, by product), ADR314 (one money, no exchange rates), ADR326 S2, ADR330 T1.

**Build order:** run A: Task 1 alone, then the lead's gate. Run B: Tasks 2 to 8 (the engine and its small world).
Run C: Tasks 9 to 11 (the policy, the compiler; tested on made cards files). Run D: Task 12 (the builder, the
numbers again and the hours, one commit), then Tasks 13 and 14 (the proofs of day one). Run E: Tasks 15 to 17 (the
screen; the lead's scripted look ends it). Run F: Task 18 (the long proofs) last. The builder comes after the
compiler because its output cannot compile before the policy admits the cards (`policy/admission.rs:1179-1181`
refuses any count of counterparts but twelve), and a builder commit that leaves the committed scenario behind is
red (`tests/unit/tools/test_national_opening_numbers.py:33-34, 531-547`).

**Counts used throughout.** The cast is the twenty-four rows of the design's section 8, point 1: twenty-three states
and the European Union (counted from the table, `design` lines 405 to 428). The rest of a region is a trader where
the region keeps a member that no card holds: five regions (counted from
`contracts/international_counterpart_membership_v1.json`: `remaining_europe` loses Ukraine,
`latin_america_caribbean` El Salvador, Cuba and Venezuela, `west_asia_north_africa` six, `sub_saharan_africa` the
Congo, `remaining_asia_pacific` six; `european_union` is one card whole; the six one-member regions are each one
card). Twenty-four cards and five rests are twenty-nine traders. The lead's L2 says thirty; see "Open points".

## Global Constraints

- Work only in `/media/user/dev-ssd/worktrees/households-homes/babylon`, branch `codex/households-and-homes`; `cd`
  first in every command. Never push. No secrets, no `.env`, nothing read from `/media/user/data/babylon-data`.
- One cargo, mise or pytest process of yours at a time; never `-j`. Since 29 November this checkout builds in a
  folder of its own (host policy v15, ADR336), sharing 8 processors and 20 GB with one other checkout. Long runs go
  to the background with a log in the scratch directory and an `END <name> status=$?` marker, waited for on that
  marker. The builder under `tools/` runs about four minutes and never beside a cargo.
- **Shipped bytes.** A policy of schema 7 gives every byte it gives today: catalog, opening, foundation, state,
  receipts. `binary(shipped_world_bytes)` of `babylon-persistence` never moves. If it must, stop and tell the lead.
  `opening/external.rs` keeps every line that a schema 7 policy, or a schema 8 policy with no cards file, reaches.
- **No border is today's arithmetic.** A catalog with no trader writes and reads every byte it does today: the same
  catalog digest, the same state version, the same receipts. Every engine task proves it with the existing digests.
- **Every task that changes an engine or persistence crate runs** `binary(shipped_world_bytes)` and
  `binary(national_household_units)` of `babylon-persistence`.
- **Pins (L13).** A pin moves only in the one task named for it in the list below, and that task's commit body
  lists every pin it moved, old value and new. The shipped world's pins never move. No literal of an existing small
  world or bench of the engine moves (`tests/small_world/*.rs` as they stand, `tests/recurring_circuit/support.rs`,
  `tests/adjustment_bench/`, `binary(market_clearing)`): a new world gets new files. The material state's stored
  version steps once (Task 5). **One kind of line is allowed in those files:** a struct literal of a type that gains
  an empty field gains one line naming it empty (`border: BorderBook::default()`, `purses: Vec::new()`), as the
  shared custom plan's version 12 did (`6da79ce94`: "Every literal of the policy in the other crates gains the two
  empty tables"). No figure of a literal moves, and every digest of those worlds stays.

  The pins that move, each in one task:
  - Task 5 adds `MATERIAL_CIRCUIT_BORDER_STATE_SCHEMA_VERSION = 27` (engine `src/wire/state.rs`). Task 2 adds the
    catalog tail `BORDER_CATALOG_SCHEMA_VERSION = 13` (engine `src/wire/catalog.rs`). Neither moves a digest of a
    world without traders.
  - Task 12: the builder's output `content/scenarios/national-rebuilt/{defines.toml, defines.metadata.json}`, the new
    `opening-abroad.toml` and `opening-hours.toml` (with `HOURS_TEXT_SHA256`); the builder's hashes in
    `tests/unit/tools/test_national_opening_numbers.py:33-34, 531-547, 608-611`; `test_national_opening_abroad.py`
    (rewritten, with its pins); `DEALT_OPENING_CATALOG_DIGEST` and `DEALT_OPENING_FOUNDATION_DIGEST`
    (`national_household_units.rs:3432, 3434`); the scope counts of `the_twelve_trades_sizes` (`:2486-2496`: today 144
    foreign workplaces, 12 foreign household accounts, 72 dependency workplaces, 187 places with households; with
    traders the foreign rows go to 0 and the places by this plan's count to 175, read from the failing run); the
    abroad pins of `tests/national_twelve_trades.rs` and `tests/national_game_policy.rs`; the census pin
    `CENSUS_TEXT_SHA256` (`national_opening_census.rs:21`) with `data-artifacts.yaml:1659`, as the stage 5 plan's
    Task 14p, decision 12, rules a pin that follows the numbers (open point 14).
  - Task 13: `DEMAND_TEXT_SHA256` and the demand and cash rows of `opening-custom.toml` (the shared custom plan's
    Task 21; they moved last in the stage 5 plan's Task 14q).
  - Task 14: `reports/country-opening-v13/opening-report.json`.
  - Task 15: `RUNTIME_SESSION_PROTOCOL_VERSION` (`runtime_session/protocol.rs:44`, its test `:369`,
    `tools/run_observer_session.py:33`).
  - Task 16: the Archive's kind lists in `migrations/current_archive.sql`.

- **Speed (L14).** Task 1 prints the seconds of a played period of the rebuilt country before this plan, from a
  warm second run of period 1. Task 13 prints the same after. A period slower than before by more than a tenth stops
  the builder, who returns blocked with both times; the lead profiles. Every lookup this plan adds is a map or a
  sorted run built once a period, never a scan inside a market.
- **Inputs and outputs.** This plan DOES change the builder under `tools/`, the rebuilt scenario's defines and
  metadata (through the builder's own command only, Task 12), and adds two side files beside the rebuilt scenario.
  It does NOT touch `contracts/`, `content/scenarios/national/`, `tests/fixtures/national_capture.rs`, or the
  fifteen-row block of `economic_catalog/preset.rs` (`:62-82`, read by shape by `tools/postgres_national_lifecycle.sh
  :486-495`; a rebuilt-only source goes after the block, one `include_bytes!` a line).
- **Not yet called.** An item a task adds for a later task carries `#[cfg_attr(not(test), expect(dead_code, reason =
  "called from Task N"))]`, in the form the crate already uses; the later task removes it.
- **Rust:** explicit types; typed errors (`MaterialCircuitError`, `NationalOpeningError`,
  `NationalGamePolicyError`); no floating point; `Currency` is `i128` micros; quantities `u64`, products in `u128`;
  overflow refused with `Arithmetic`, never clamped; no panic or `unwrap` outside tests; functions at most 100 lines,
  cognitive complexity at most 25; no `mod.rs`. Every division names its rounding; down unless a task says otherwise.
- **Python** (the builder): every figure an `int` or a `Fraction`, never a `float`; every refusal a
  `ReferenceBuildError` with a fixed code before the first colon; every rounding names its rule where it is done.
- **Every split** is floors plus largest remainder, ties to the lower id (`services/requirements.rs` `input_shares`;
  `custom/split.rs` `largest_remainder`). No hash-map order decides anything: `BTreeMap` and sorted `Vec` only.
- **Scoped gate**, one leg at a time, from `rust/`: `mise exec -- cargo fmt --all -- --check`; `mise exec -- cargo
  clippy --workspace --all-targets --locked -- -D warnings -D clippy::cognitive_complexity`; the task's binaries
  with `mise run rust:test:q -- -p <crate> -E 'binary(<name>)'`; `mise run rust:test:q -- -p <crate>` once per
  changed crate; `mise run check:bsl-sentinels`. A task that changes `tools/`: the tools' unit tests under
  `tests/unit/tools/`, the slow ones once, at the end.
- Commit one unit of work: `git add <files>`, `PYTHONPATH=src mise exec -- git commit -q -F <file>`, then check
  that `git log --oneline -1` moved. The body ends with `Part of PER-371` and a `Co-Authored-By` line. Never
  `git add -f`; `mise run check:hygiene` before a commit that adds a file; a committed file under 1,048,576 bytes.
- **No verdict on 34, 100 or 200 periods.** Those runs are reported. The yardsticks ("A calm world stays still.
  Money and people are exact.") are judged at 400 (Task 18). Markdown at 120 columns.

## Review Focus

1. **Money made at the border.** A border inflow brings goods, never money; if a trader's takings were split before
   they were paid, or a purse spent its live cash and its receipts both, `conserved` would hold while a purse spent
   twice. Expected: the split moves exactly what the trader was paid this period, its cash closes at its opening
   cash, and a purse's bids of a period never sum above what it received the period before (its rows' reserve is
   never spent). Tests: Task 4,
   `a_trader_s_takings_leave_it_whole`; Task 5, `a_purse_never_orders_more_than_it_received`; Task 8,
   `money_is_exact_with_a_trader`.
2. **The net-assets identity at the border.** Border stock appears from outside the book; carried at the card's
   cost with no credit, every trader would fail `ValuationInvariant` at its first close. Expected: the inflow posts
   its carrying value as `border_income` and the split posts its payments as `border_outlay`, so a trader's net
   income is 0 every period. Test: Task 3, `border_stock_keeps_the_net_assets_identity`.
3. **A calm world that drifts by rounding.** Pay is units times hours times wage, floored; the surplus is split by
   largest remainder; a purse spends by shares, floored at each price. A micro lost each period would pile up in a
   trader's cash. Expected: every remainder stays in the purse that holds it and is spent the period after, and the
   small world's rows are equal from period 1 to 34. Test: Task 8, `a_calm_world_with_a_trader_stays_still`.
4. **A short market at the border that the trader caused.** A restock market reads a seller's supply once, from its
   stock less what it owes, when the market opens (`clearing/supply.rs:72-84`), before the period's new orders
   exist. A trader whose stock arrived only with the orders would open every market with supply 0. Expected: the
   inflow posts the trader's whole capacity before the restock market opens, the unsold leaves at the period's end,
   and only an order beyond capacity meets a short market. Tests: Task 3, `the_inflow_meets_what_is_ordered`; Task 8,
   `a_short_market_at_the_border_follows_the_engine_s_price`.
5. **A dependency read as abroad.** The compiler reads `dealing::state(..).is_none()` or `.is_some()` as "not a
   county" in sixteen lines (6 `is_none`, 10 `is_some`, counted by grep of `opening/dealing.rs` before `:1352` and
   `opening/custom.rs` before `:889`, test modules left out), seven more lines read it another way
   (`dealing.rs:177, 187, 593, 608, 620`; `custom.rs:614` and a let-else), and three matches join `Foreign(_) |
   Dependency(_)` (`build.rs:349`, `household_time.rs:132`, `lifecycle.rs:195`). Outside the compiler
   `qualification_audit/audit.rs:321` and `national_transport/validate.rs:73` read `Foreign`. With traders the two
   part: the dependencies stay simulated. Expected: every one of the twenty-six compiler lines is read and decided,
   region abroad or dependency, the two outside are read and named, and a dependency's workplaces, households and
   dealing are byte for byte today's. Test: Task 10, `the_dependencies_open_as_today`.

## File Structure

Engine, `rust/crates/babylon-material-circuit/`:
- `src/border.rs` (new), `src/border/{model,validation,inflow,split,purse,service}.rs` (new): the traders' table and
  its checks (Task 2), the inflow and outflow (Task 3), the split (Task 4), the purses' orders (Task 5), offices'
  work at the border (Task 6).
- `src/catalog.rs` (the field on `MaterialCatalogDefinition`, `:29-50`), `src/lib.rs`: the table on the catalog
  and its exports (Task 2), with the literal sweep of Task 2.
- `src/wire/catalog.rs`: the catalog's tail of version 13 (Task 2). `src/wire/state.rs`: the purses' book and
  state version 27 (Task 5). `src/financial/model.rs`: `FinancialInstitutions.purses` (Task 5).
- `src/valuation/{model,arithmetic,close,validation}.rs`: `border_income` and `border_outlay` (Task 3). No new cash
  purpose and no new public treatment (Task 4 reuses the existing ones).
- `src/recurring/validation.rs`: the border's checks that need the state (Task 2).
- `src/transition/state.rs`: the border's seats in the period (Tasks 3 to 6); `src/outbound/orders.rs`, `src/firms`
  (the replenishment of a purse, Task 5); `src/services/*` (Task 6).
- `tests/small_world.rs` (two `mod` lines), `tests/small_world/{border_probe.rs (Task 1), border_support.rs,
  border.rs (Task 8)}` (new); `Cargo.toml` (`babylon-recorded-labor` as a dev-dependency, Task 8).

Hours, `rust/crates/babylon-recorded-labor/src/`: `model.rs` (`LaborReceiptFamily::BorderInflow`,
`LaborReceiptFamily::BorderOutflow`), `fold.rs`, `phases.rs`, `border.rs` (new) and its tests (Task 7); the
`ReceiptView` sites `babylon-circuit-worlds/src/runner/hours.rs` and `babylon-persistence/src/recorded_labor/view.rs`.

Stored record, `rust/crates/babylon-tick/src/material_world/register.rs`: a period with border receipts is refused
as one with market clearings is (Task 3).

Builder, `tools/`:
- `national_opening_abroad.py`: the regions' solve replaced by the cards' sizes; the dependency's parts kept (Task 12).
- `national_opening_v13_abroad.toml.in` (new): the cards' template (Task 12).
- `national_opening_{recut,solve,units,tiers}.py`, `make_national_opening_numbers.py`: Task 14e's mends, the trade
  reference read, profit home counted (Task 12, which also writes their output). Tests:
  `tests/unit/tools/test_national_opening_*.py`.

Persistence, `rust/crates/babylon-persistence/`:
- `tests/support/border_probe.rs` (new) and one ignored test in `tests/national_household_units.rs` (Task 1).
- `src/national_economy/policy/{builder_keys,admission,game}.rs`: the `[abroad]` tables (Task 9).
- `src/national_economy/opening/traders.rs` (new), `opening/{build,markets,dealing,custom,pace,financial,
  household_time,lifecycle,routes}.rs`: traders in place of the regions (Tasks 10 and 11).
- `tests/national_household_units.rs`, `tests/support/{opening_ledger,economy_health,country_bench}.rs`,
  `tests/national_rebuilt_opening.rs`: the hours recorder (Task 12), the proofs (Tasks 13, 14, 18).
- `src/economic_catalog/preset.rs` (after the block), `src/runtime_session/{protocol,backend}.rs`, the state
  storage named in Task 15: a campaign of the rebuilt opening (Task 15).
- `src/archive.rs`, `src/trader_producer.rs` (new), `src/archive_campaign.rs`, `src/lib.rs`,
  `src/babylon_markdown.rs`, `src/archive_foundation_grants.rs`, `migrations/current_archive.sql`: the trader's
  dossier (Task 16).

Client, `rust/crates/babylon-client/src/`: `money_map/rail.rs`, `ui/dossier_card.rs`, `dossier.rs`, `cli.rs`,
`organizer/qualification_input.rs` (Task 17). `tools/run_observer_session.py` (Task 15).

Content, `content/scenarios/national-rebuilt/`: `opening-abroad.toml` (new; the cards, written by the builder) and
`opening-hours.toml` (new; the hours a unit, written by a recorder), both Task 12. Decision record: the dossier's
(Task 16).

---

## Group A: the probe (road to the screen: none; it gives the lead the numbers the gate rules on)

### Task 1: What crosses the border on day one (test only)

Commit `test(persistence): print what crosses the border on the rebuilt day one`.

**Why.** L11. The card's price rule, the table of shares and the opening purses are figures nobody has counted on
this commit. The design says why they matter: the regions abroad stand for everyone outside, with 23 times the
country's need for food and 18 times its machines in period 1 (design section 1, counted on 28 November), and the
opening's worst shortages are there. The shared custom plan's R19 counted, at `7d2de3219`, $12.6 of $14.0 thousand
thousand million paid above posted prices in period 1 as consumer goods in the twelve regions abroad. What a trader
replaces must be read before it is built.

**Files:**
- Create: `rust/crates/babylon-persistence/tests/support/border_probe.rs`;
  `rust/crates/babylon-material-circuit/tests/small_world/border_probe.rs`.
- Modify: `rust/crates/babylon-persistence/tests/national_household_units.rs` (one `mod` line, one ignored test);
  `rust/crates/babylon-material-circuit/tests/small_world.rs` (one `#[path]` `mod` line).

**Interfaces.** Consumes `Scenario::TwelveTrades`, `CountryBench::open_with(.., RuleSet::AllSixWithBenefits, ..)` and
`bench.step()` as `the_rebuilt_opening_closes_its_first_periods` uses them (`national_household_units.rs:2982`);
`opening::markets::own_price` through a test copy of its formula (it is `pub(super)`: the probe restates it and asserts
its copy against `markets.rs:1981-1993`'s figures, $2.264 and $6.824); `babylon_recorded_labor::fold_period` and
`opening_book` (`RL/fold.rs:95, 160`) with `Carry::Hours` (`RL/book.rs:11`);
`WorldReference::member(identity).goods_trade()` (`world_reference/artifact.rs:121`, `model.rs:127-142`). Produces
nothing a later task reads but its print.

**Decision.** `probe_the_border_on_day_one`, `#[ignore = "four periods of the rebuilt country; prints the border"]`,
compiled from the rebuilt defines joined to the committed `opening-custom.toml` (as the shared custom plan's Task 15
reads them), plays four periods and prints, out of band and into the file named by `BORDER_PROBE_PRINT` when set:
1. **What crosses, by region and product, on day one.** For each of the twelve regions and each of the six products
   that cross today (`food`, `resources`, `materials`, `consumer_goods`, `equipment`, `business_services`): imports
   (a region's site sells, a county or dependency buys) and exports (the reverse), each (a) as the opening deals it:
   the sum of `maximum_purchase` over the replenishment rows that cross, and for a service the rows' parts of their
   buyers' requirement at planned batches by `input_shares`; (b) as period 1 played it: the units dispatched and the
   service units admitted across the border, sorted by the locations of supplier and buyer as
   `qualification_audit/trade.rs:198-203` `direction` sorts them. Dollars: those units at the seller's posted price.
   Hours: the sum of the hours at work over the sum of the units made, over the region's sites of the product
   (installed recipe, planned batches), and the same over the country's sites. Also, per region, the units
   dispatched in period 1 against the units delivered in period 1 (a lot still in transit at the close would make
   a trader's takings lag its pay: Task 4, decision 2).
2. **The hours behind a home unit (L5).** For each product, over the country's makers: (a) direct hours only, a sum
   over a sum; (b) the ledger's recorded micro-hours over the units of the makers' closing positions, after period
   1, 2, 3 and 4 (`fold_period` with `Carry::Hours` from `opening_book`), with the part of those units flagged
   `unknown_opening`. Reader C read that a unit carries its maker's direct hours and those of its inputs and machines
   (`RL/production.rs:76-105`), and that an input from opening stock carries none and marks the unit unmeasured
   (`RL/model.rs:62-73`): (b) shows how far the full basis is from (a) as play replaces the opening's stock.
3. **Each region's money, in and out, in period 1.** Every account at the region (its sites, its pooled household,
   its public body): opening and closing cash; what the country paid it (goods, services) and what it paid the
   country; payouts and taxes inside the region; the claims that cross (Japan's on the Wayne plants and the Canadian
   plant's to Wayne, `opening/financial.rs:415-430`): shares and what they paid.
4. **How a dollar of a region's sales is split today.** Over each region's sites, period 1, from their income
   statements (`valuation/model.rs:54-77`): sales; pay (`wage` paid); inputs (`cost_of_goods_sold` less pay and
   wear capitalized); wear (`equipment_wear_capitalized`); owners (distributions paid); taxes (`tax_expense`); kept.
   Each in micros and in basis points of sales, two sums divided.
5. **The cards' prices beside today's.** For each card of section 8, point 1, and each product its gateway sells,
   `own_price` at the card's wage (twelfths written as twenty-fourths, `floor(national_wage(trade) x n / 24)` where
   the trade is the product's maker in `policy.recipes`) at the country's units a batch, against the region's posted
   price today, and beside each price the pay a unit (the hours a unit of item 2, (a) and (b), times the card's
   wage). A card for which the price is at or under its pay a unit is printed as `FINDING price <card> <product>`
   (Task 10 refuses such a card).
6. **The cards' sizes the builder will read.** For each card's identity (`m49:124` and so on, the EU as the sum of
   its 27 members, a rest as its region less its cards), the 2024 US imports and exports from
   `international_counterpart_reference_2024.csv.gz` as `WorldReference` carries them, two-way trade, and its part
   of its region's two-way trade in parts per million, floored. The five states under embargo (Iran, Venezuela,
   Yemen, Cuba, the DPRK) are printed with their 2024 figures and the note that L7 opens them at 0.
7. **Seconds.** Period 1 is played twice from the same opening (the second warm) and both times printed; this is
   the "before" of L14.

**The smallest border in the small world.** `the_smallest_border_today` in
`tests/small_world/border_probe.rs` (not ignored; it plays 34 periods of a four-site world, under a second). The
world is `World::plain()` with a fifth site at a location of its own: a farm at half the farm's wage, owned by a
household of its own (the stand-in for a purse), selling food to the shop, which orders three parts of its food from
the farm and one from the fifth site. Today's engine has no way back: the stand-in can buy nothing (a household buys
at a shop of its own location, `recurring/validation.rs:262-270`). Printed each period: the stand-in's cash, the
farm's sales, the shop's posted food price, food unmet, and the money total. Asserted: only that money is equal in
every row (`conserved` would refuse otherwise) and that the four-site world's own figures are not read. No literal of
`support.rs` moves: the test builds its world by editing the definition and state the support returns, in its own
file.

- [ ] **Step 1: write both tests.** Each asserts only that it ran and that money is equal in every row.
- [ ] **Step 2: run** `probe_the_border_on_day_one` once in the background (about four periods and two more of
  period 1), and `binary(small_world)` of `babylon-material-circuit`. Read the print against the list above; a
  number missing from it is a defect of the probe, mended before the commit.
- [ ] **Step 3: gate and commit** with the whole print in the body (or its first 400 lines and the file's sha256
  when longer). Then STOP: return to the lead for the gate below. Nothing else is built until the lead rules.

## The gate after Task 1 (what the lead decides; filled in by the lead)

The lead rules, from Task 1's print, on three things; each later task marks with **[gate]** what this may change.
It may change figures, never the shape (L4). G2, G5 and G6 are figures this plan needs beside L11's three.
- **G1. The card's posted price.** L4 (1) as written: `own_price` at the card's wage and the country's units a batch.
  Or a variant the print shows necessary (a card whose price is at or under its pay a unit, item 5).
- **G2. The hours a unit (L5).** The cards carry the ledger's own count (item 2 (b)), read after period N; the lead
  names N. Item 2 (a), direct hours only, is printed for comparison and is not a pick: an import with fewer hours
  than a home unit carries on the ledger would break the ruling "Every hour abroad counts as an hour at home on the
  ledger" (the design's section 8, point 3). Task 12's recorder writes the reading picked.
- **G3. The table of shares.** For each holder kind of section 8, point 1, the split of a card's surplus among its
  own owners, owners in the United States, owners in other states and its government, read against item 4's split
  of a region's dollar today; proposed figures are in "Designed figures for the lead to check" below.
- **G4. The opening purses.** L4 (4) as written (each purse holds one period's receipts at the opening's own flows,
  and beside them its rows out, which it never spends), against item 3's money of each region today; and the
  products of each purse's basket (form A of X4's lists is proposed below; form B is the alternative).
- **G5. The embargo.** L7 opens the five at 0 with the country. Item 6 prints Venezuela's 2024 trade, the largest of
  the five by the reference (read by this plan's writer: imports $6,021 million, exports $4,198 million in the
  repository's `international_counterpart_reference_2024.csv.gz`, row `m49:862`). The lead confirms or rules.
  Counting their trade in the rests (Task 12, decision 2) is this plan's call, not the design's (X13 sizes each
  trader by its own trade).
- **G6. The patron's row.** Its figure and its source (open point 3), checked against Israel's reading at the
  opening: the ruled word "franchise of the United States" (section 8, point 2) and the reading of Designed item 14
  (rows from patrons above what the country pays it). If the figure does not bear the word out, the lead brings it
  to the Director before Task 11.

## Group B: the engine's border (road to the screen: a trader's sales and purses are what the dossier counts)

### Task 2: A catalog may hold traders at the border (engine)

Commit `feat(material-circuit): a catalog may hold traders at the border`.

**Why.** X10 (shape B, chosen): a trader's offer is a declared inflow at the border and its order a declared
outflow, each with a receipt, the purses inside the game's book. The design weighed three shapes (section 6) and
evidence 1 found why A and C fail: every process needs labor (`MC/catalog.rs:275-318`, `validate_processes`), and the
finite sink's orders exist only at the opening. A trader is therefore a `Site` with a logistics node and NO process,
and its purses are `Site`s too: reader B counted 19 files and 37 matches on `AccountId::Company` outside tests, and a
sixth variant would touch all of them; a `Site` id touches none (reader B, section 2). A purse that buys the
country's goods must be a `Site`: an order is escrowed `Site(buyer)` to `Site(supplier)`
(`payments/settlement.rs:316-345`).

**Files:**
- Create: `src/border.rs`, `src/border/{model,validation}.rs`.
- Modify: `src/catalog.rs` (the field on `MaterialCatalogDefinition`, `:29-50`; the catalog-only check is called
  from `definition.validate()` in `MaterialCatalog::try_new`, `:83-94`), `src/lib.rs` (exports),
  `src/recurring/validation.rs` (the checks that need the state), `src/wire/catalog.rs` (the tail), the error enum
  (`BorderInvariant`).
- **The literal sweep.** `MaterialCatalogDefinition` has no `Default`, and every literal lists every field: by
  `grep 'MaterialCatalogDefinition {'` over `rust/crates`, less the struct and impl lines, 64 lines in 44 files
  (some are function signatures) in material-circuit, circuit-worlds, persistence and tick, among them
  `tests/small_world/support.rs:606` and `tests/recurring_circuit/support.rs:158`. Every literal gains
  `border: BorderBook::default()`, the one line Global Constraints allows; the commit body lists the files.
- Test: in-source tests of `src/border/validation.rs`, `src/recurring/validation.rs` and `src/wire/catalog.rs`.

**Interfaces** (produced; every one is read by Tasks 3 to 6):

```rust
pub struct BorderBook { pub traders: Vec<BorderTrader>, pub rows: Vec<BorderMoneyRow>, pub baskets: Vec<PurseBasket> }
pub struct BorderTrader {
    pub trader: SiteId,                          // sells; a node, no process, no replenishment row as buyer
    pub purses: BorderPurses,                    // three sites, each a node and no process
    pub offers: Vec<BorderOffer>,                // sorted by (good, unit), unique
    pub surplus: SurplusShares,
    pub home_owners: Vec<(FinalDemandPrincipalId, u64)>,  // weights of the share of owners in the United States
    pub other_owners: Vec<(SiteId, u64)>,        // weights of other states' owners: another trader's id
}
pub struct BorderPurses { pub people: SiteId, pub owners: SiteId, pub government: SiteId }
pub struct BorderOffer {
    pub good_id: GoodId, pub unit_id: UnitId,
    pub capacity_per_period: u64,                // units; for a service, the batch of Task 6
    pub micro_hours_per_unit: u64,               // the card's hours behind a unit, in millionths of an hour
    pub wage_per_hour: Currency,                 // the card's wage in the product's trade
}
pub struct SurplusShares { pub own_ppm: u32, pub home_ppm: u32, pub other_ppm: u32, pub government_ppm: u32 }
pub struct PurseBasket { pub purse: SiteId, pub rows: Vec<BasketRow> }   // rows sorted by (good, unit)
pub struct BasketRow { pub good_id: GoodId, pub unit_id: UnitId, pub share_ppm: u32 }
pub struct BorderMoneyRow { pub payer: SiteId, pub payee: SiteId, pub amount_per_period: Currency }
impl BorderBook {
    pub fn is_empty(&self) -> bool;
    pub fn validate(&self, catalog: &MaterialCatalogDefinition) -> Result<()>;             // the catalog's checks
    pub(crate) fn validate_state(&self, state: &MaterialCircuitState) -> Result<()>;      // the state's checks
}
```

**Decision.**
1. `MaterialCatalogDefinition.border: BorderBook` (read through `MaterialCatalog`'s `Deref`), empty by default; the
   shipped world and every existing world hold it empty. The catalog's wire writes `BORDER_CATALOG_SCHEMA_VERSION = 13`
   right after the domain bytes (after versions 10, 11 and 12 where those are written, `append_tail_versions`,
   `wire/catalog.rs:283-303`), then every byte the same catalog writes without it, then the tail: traders, rows,
   baskets, each in the sorted order above, every number big-endian at its width, a `SiteId` as its 32 bytes. An empty
   book writes nothing: no version, no tail (as the shared custom tables, version 12, `6da79ce94`). The contract
   `contracts/material_circuit_v4.yaml` is not changed, as version 12 did not change it.
2. **Checks** (`BorderInvariant`, each its own test), in two places, since `MaterialCatalog::try_new` sees only the
   definition (`catalog.rs:83-94`) while replenishment rows (`RecurringEconomy.replenishment`,
   `recurring/model.rs:13`) and final demand principals (`model.rs:574`) live in the state.
   - **The catalog's** (`BorderBook::validate`): a trader or purse id that is not a site with a
     `SiteLogisticsNode`, or that has a process, or that is used twice in the book; offers not sorted or repeated;
     `capacity_per_period == 0`; `micro_hours_per_unit == 0`; a wage not above 0; shares that do not sum to
     1,000,000; a weight of 0; an other owner that is not another trader of the book, or is the trader itself; a
     positive `home_ppm` with no home owner or a positive `other_ppm` with no other owner (and the reverse); a row
     with payer equal to payee, an amount not above 0, or a payer or payee that is not a purse; a basket whose shares
     do not sum to 1,000,000 or whose purse is not a purse.
   - **The state's** (`BorderBook::validate_state`, called where `recurring/validation.rs` checks replenishment
     rows): a trader that is a buyer of a replenishment row; a home owner principal that does not exist; a basket
     that names a product for which the purse holds no replenishment row (Task 5 orders on those rows); a purse with
     a replenishment row of a product not in its basket.
3. Nothing reads the book yet: `BorderBook` and its fields carry `expect(dead_code)` naming Task 3.

- [ ] **Step 1: the failing tests.** `an_empty_border_writes_today_s_bytes`: the catalog digests of
  `MC/catalog.rs:739-753` and the eight state digests of `tests/recurring_circuit/support.rs:567-576` are unchanged
  (run them; no figure of a literal edited, only the empty field added). `a_border_book_writes_its_tail`: a book of
  one trader, two offers, three purses, one row and three baskets writes the bytes the test lays out by hand
  (version 13, then the tail), and its catalog's digest differs from the same catalog without it (the catalog's
  wire has no decoder: `wire/catalog.rs` holds only `bytes`, `:305`). One test per refusal of decision 2.
- [ ] **Step 2: run them and see them fail. Step 3: implement.**
- [ ] **Step 4: scoped gate**, `binary(shipped_world_bytes)`, `binary(national_household_units)`. **Commit.**

### Task 3: Goods cross at a trader's border, with receipts (engine)

Commit `feat(material-circuit): goods cross at a trader's border with receipts`.

**Why.** Section 10's holes: the engine has no border inflow or outflow; the valuation needs a carrying value for
border stock; the state's stored version steps (Task 5; the rebuilt state writes 25 or 26 today,
`wire/state.rs:41-43`). X2: a trader "sells what is ordered up to its
capacity at its cost". Conservation of goods: a stock that appears without `produced` or `arrivals` fails the
persistence balance (`production_projection/material_balance/balance.rs:632-678`), and in the engine the net-assets
identity (`valuation/validation.rs:66-76`) needs every change of a stock's value posted.

**Files:**
- Create: `src/border/inflow.rs`.
- Modify: `src/transition/state.rs` (`dispatch_and_replenish`, `state.rs:1221-1319`, already 99 lines: this task
  first moves the replenishment dispatch, from the second `take_inventory` to its `publish_inventory`, into a helper
  of its own with no change of behavior, then adds its calls), `src/model.rs`
  (`MaterialCircuitTransition.border_receipts`, and every literal of the transition gains the empty field: the
  builder counts them by `grep 'MaterialCircuitTransition {'` and lists them in the commit body),
  `src/valuation/{model,arithmetic,close,validation}.rs`, `rust/crates/babylon-tick/src/material_world/register.rs`
  (the refusal).
- Test: `src/border/inflow.rs` in-source; `rust/crates/babylon-tick/tests/` one test of the refusal.

**Interfaces.** Consumes `BorderBook`. Produces:

```rust
pub enum BorderFlow { Inflow, Outflow }
pub struct BorderReceipt {
    pub flow: BorderFlow, pub site: SiteId, pub good_id: GoodId, pub unit_id: UnitId,
    pub quantity: u64, pub carrying_value: Currency,
}
// IncomeStatement gains two fields, both in `net_income` (valuation/arithmetic.rs:123-153):
pub border_income: Currency;   // added to income
pub border_outlay: Currency;   // subtracted
```

**Decision.**
1. **The inflow meets what is ordered.** A restock market reads a seller's supply once, its stock less what it owes,
   when `Offer::new` runs (`clearing/supply.rs:72-84`, `recurring/firms.rs:419`), and every product of the rebuilt
   `paying_order` clears by market (`firms.rs:526-563`; `content/scenarios/national-rebuilt/defines.toml:36`). The
   period's new orders do not exist then. So, in `dispatch_and_replenish`: (i) before the first dispatch, for every
   trader offer, `inflow = min(capacity_per_period, units due for dispatch at the trader - its stock)`, never below 0
   (orders of earlier periods still owed); (ii) right before `firms::replenish` builds its `Offer`, `inflow =
   capacity_per_period - inflow already this period`, so the market opens with the trader's whole capacity on
   offer; (iii) at the period's end, after the last settle, every unit still in a trader's stock leaves as an
   `Outflow` receipt at its carrying value, posted as `border_outlay` of the trader, so its net income stays 0 and
   it closes with no stock. An order beyond capacity meets what the engine does today for a short supplier.
2. **Carrying value.** `floor(quantity x micro_hours_per_unit x wage_per_hour / 1,000,000)` micros, computed in
   `u128`/`i128`, refused with `Arithmetic` on overflow. It is posted as the stock's value and as `border_income` of
   the trader. When the trader dispatches, `cost_of_goods_sold` takes the stock's value as the book does for every
   seller (average cost). So a trader's sales are income, its cost of goods is the card's pay, and the split of
   Task 4 posts what it pays out as `border_outlay`: its net income is 0 every period.
3. **The outflow.** A purse's arrivals of the period leave the book at the end of the arrivals' step: every unit
   that arrives at a purse site is an `Outflow` receipt, its stock's value posted as `border_outlay` of the purse.
   A purse closes every period with no stock.
4. **Nothing new is stored.** Income statements are period flows and are not stored today (the stored valuation is
   `opening_capital` and `retained_earnings`, `wire/valuation.rs:20-22`), and border stock is an inventory row as
   any. So this task writes no state version; version 27 comes with Task 5's purses, the only stored figure.
5. **Stored records.** The receipts live on the transition, as the market's clearing receipts do. The register
   refuses a period whose `border_receipts` is not empty, as it refuses one with market clearings
   (`babylon-tick/src/material_world/register.rs:1907-1910`), with the same `MaterialWorldError::Wire` and a comment
   naming the later work (the game's own turn).
6. A trader takes the engine's posted price of its `SellerOffer` and its short-market price as any seller; Task 10
   gives it a fixed quote (minimum equal to maximum, so `update_prices` does not move it). Nothing in this task
   reads a price.

- [ ] **Step 1: the failing tests**, in a world made in the test (one domestic buyer, one trader, one purse):
  `the_inflow_meets_what_is_ordered`, in a world with a market policy: capacity 100, 60 units ordered at the
  restock market: 100 flow in before the market, its clearing receipt shows supply 100 and no short market, 60 are
  dispatched, 40 leave as one `Outflow` at their value, and the trader closes with no stock; 140 ordered: 100 flow
  in, the market is short, and it clears as `clear_market` clears any short supplier.
  `border_stock_keeps_the_net_assets_identity`: 60 units at 2,500,000 micro-hours and $10.000000 an hour carry
  `floor(60 x 2,500,000 x 10,000,000 / 1,000,000)` = 1,500,000,000 micros ($1,500); after the sale the trader's
  `border_income` is $1,500, its `cost_of_goods_sold` $1,500, and `valuation::validate` passes.
  `a_purse_closes_with_no_stock`: 10 units arrive at a purse and leave as one `Outflow` receipt at their value.
  `the_register_refuses_a_border_period` (in `babylon-tick`).
- [ ] **Step 2: run them and see them fail. Step 3: implement.**
- [ ] **Step 4: scoped gate**, `binary(shipped_world_bytes)`, `binary(national_household_units)`, the engine's
  `binary(small_world)` and `binary(recurring_circuit)` with no literal moved. **Commit.**

### Task 4: A trader's takings are split into its purses (engine)

Commit `feat(material-circuit): split a trader's takings into its purses`.

**Why.** L4 (2): of each dollar a trader is paid, its working people's purse gets the pay for the hours behind the
units sold, at the card's wage; the rest is the surplus, split by the card's shares among its own owners, owners in
the United States, owners in other states, and its government. X4: "The share of owners in the United States is
paid into the country each period, profit brought home ... another state's owners are paid purse to purse." X13:
trade among traders is declared money rows, purse to purse, each period. X9: Washington's row to Israel is a
declared program row from the first period. Reader C: no rule splits each received dollar by declared shares
today (`financial/close.rs:328-398` pays a share of accumulated earnings), and a public allocation to a `Site` is
only a `ProviderOperatingGrant` (`financial/validation.rs:172-185`).

**Files:**
- Create: `src/border/split.rs`.
- Modify: `src/transition/state.rs` (the seat), `src/model.rs` (`MaterialCircuitTransition.border_splits`,
  `border_rows`, and the transition's literals as in Task 3).
- **No new cash purpose and no new public treatment.** `CashTransferPurpose` (`src/accounts.rs:220-228`) is matched
  with no wildcard in `babylon-tick/src/material_world/monetary_receipt.rs:61-80`,
  `babylon-persistence/src/money_journal/model.rs:268-276`, `site_financial_statements/projection.rs:298`,
  `babylon-client/src/site_financial_statements.rs:91` and `babylon-client/src/small_world/reading.rs:378`, and the
  journal's purposes are a SQL check list (`migrations/current_schema.sql:1824, 1852`);
  `PublicTransferTreatment` (`financial/model.rs:86-90`) is decoded at `wire/financial.rs:309` and
  `babylon-tick/src/material_world/financial_receipt.rs:109` and matched at
  `organizer_runtime/county_review.rs:87`. A new variant would reach all of them and the schema. So the split reuses
  the existing purposes and the patron's row the existing `ProviderOperatingGrant`, whose recipient is already a
  `Site` (`financial/validation.rs:172-185`).

**Interfaces.**

```rust
pub struct BorderSplitReceipt {
    pub trader: SiteId, pub takings: Currency, pub pay: Currency,
    pub own: Currency, pub home: Vec<(FinalDemandPrincipalId, Currency)>,
    pub other: Vec<(SiteId, Currency)>, pub government: Currency,
}
pub struct BorderRowReceipt { pub payer: SiteId, pub payee: SiteId, pub due: Currency, pub paid: Currency }
pub(crate) fn split_takings(state: &mut MaterialCircuitState, book: &BorderBook, costs: &mut CostClose)
    -> Result<(Vec<BorderSplitReceipt>, Vec<BorderRowReceipt>)>;
```

**Decision.**
1. **Seat.** After the last settle of `dispatch_and_replenish` and before `close_household_finance`
   (`transition/state.rs:1729`): every payment for a trader's goods of the period has then been settled, and the
   households of the country that hold a claim receive it before taxes and payouts are worked.
2. **Takings** = the trader's cash at the seat less its opening cash (Task 10 opens every trader with 0). **Pay** =
   the `cost_of_goods_sold` of the trader's sales this period, the carrying value of Task 3: units sold times the
   card's hours a unit times its wage. **Surplus** = takings less pay; below 0 is `BorderInvariant` (the compiler
   refuses a card whose price a unit is under its pay a unit, Task 10). A seller is paid on delivery
   (`payments/settlement.rs:429-431`): if Task 1's print shows units in transit at a region's close, takings lag
   pay, and the builder stops and returns blocked before this task.
3. **The split.** The surplus into own, home, other and government by `largest_remainder` over the four ppm shares
   (ties to the lower index in that order); home over `home_owners` weights (ties to the lower principal id); other
   over `other_owners` weights (ties to the lower trader id), each paid to that trader's OWNERS' purse. Each payment
   is `transfer_cash(Site(trader), recipient, amount, Cash(purpose))`, the purpose `HouseholdTransfer` for the
   people's pay, `OwnershipDistribution` for the own, home and other parts, and `PublicTransfer` for the
   government's part (a call of this plan, named in the commit body), posted as `border_outlay` of the trader and
   `border_income` of the recipient; an amount of 0 is not paid (the transfer refuses it). The trader closes at its
   opening cash.
4. **Rows among traders.** Then every `BorderMoneyRow`, in (payer, payee) order: `paid = min(due, payer's cash)`,
   the same transfer and postings, purpose `PublicTransfer`. In a calm world every row is paid whole (Task 11 opens
   each purse with its rows out and Task 5 never spends them); a row paid in part is a receipt, never a refusal.
5. **The patron's row** is a `PublicAllocation` of the existing treatment `ProviderOperatingGrant` whose recipient is
   a government purse (`AccountId::Site`, a pair the validation already admits). It is paid where public money is
   paid today (`financial/close.rs:129-173`, before households buy), so it is in the purse for the next period's
   orders. Washington's row to Israel is such an allocation (Task 11). `adjustment/restart.rs:485-505` collects the
   sites of such grants; the builder reads what it does with them and asserts in a test that a purse in that set
   changes nothing (it has no process and no hours), or stops and returns blocked.
6. A purse also receives distributions as any owner (`financial/close.rs:328-398`): Japan's claim on the Wayne
   plants pays Japan's owners' purse (X14; Task 11 writes the claim). Nothing here changes `distribute`.

- [ ] **Step 1: the failing tests**, worked: takings $1,000.000000 for 40 units at 2,000,000 micro-hours and $5 an
  hour: pay `40 x 2 x 5` = $400; surplus $600 at shares (own 300,000, home 200,000, other 100,000, government
  400,000) is $180, $120, $60, $240; home over weights 2 and 1: $80 and $40; other over one trader: $60 to that
  trader's owners' purse. With surplus $1.000001 (1,000,001 micros) the parts are 300,000, 200,000, 100,000 and
  400,001 micros (the one left to the largest remainder, government's). `a_trader_s_takings_leave_it_whole`: the
  trader closes at its opening cash and `conserved` holds. `a_row_short_of_cash_is_paid_in_part`: due $50, cash $30:
  paid $30, receipt says so. `a_patron_grant_reaches_a_purse`. `a_surplus_below_zero_is_refused`.
- [ ] **Step 2: run them and see them fail. Step 3: implement.**
- [ ] **Step 4: scoped gate**, `binary(shipped_world_bytes)`, `binary(national_household_units)`. **Commit.**

### Task 5: Every purse spends what it received the period before (engine)

Commit `feat(material-circuit): every purse spends what it received last period`.

**Why.** L4 (3) and X4: "each purse spends on the country's goods what it received the period before, by its
basket's shares ... So the world outside steadies the country." X2: a rest "spends on the country's goods all it
received the period before, by its basket's shares ... it never acts, so it never holds money back". Reader C: the
engine sizes every order by units; cash is only a bound (`clearing/rule.rs:~125-132`); no field holds last
period's receipts; "a purse buying by money shares is a new buyer kind".

**Files:**
- Create: `src/border/purse.rs`.
- Modify: `src/financial/model.rs` (`FinancialInstitutions.purses: Vec<PurseState>`, empty by default: an existing
  book of the state, with few literals: `grep 'FinancialInstitutions {'` finds them in
  `tests/financial_circuit.rs`, `tests/small_world/support.rs`, `tests/support/organizer_funding_control.rs`,
  `tests/market_clearing/support.rs`, `src/wire/financial.rs` and `babylon-tick/tests/staffed_material_replay/
  financial.rs`; each gains `purses: Vec::new()`, where `MaterialCircuitState` itself has 78 literal lines by the same
  grep), `src/wire/state.rs` (version 27 and its tail), the replenishment step that `dispatch_and_replenish` calls
  (`firms::replenish` and `restock_at_market_price`, `recurring/firms.rs:410-460`), `src/transition/state.rs`.

**Interfaces.**

```rust
pub struct PurseState { pub purse: SiteId, pub received: Currency, pub carried: Currency }  // sorted by purse
pub(crate) fn purse_orders(state: &MaterialCircuitState, book: &BorderBook, catalog: &MaterialCatalog)
    -> Result<BTreeMap<(SiteId, SiteId, GoodId, UnitId), u64>>;   // (purse, supplier, good, unit) -> units
```

**Decision.**
1. **What a purse may spend in period N** is `budget = received(N-1) + carried(N-1)`, held to its cash less its
   rows out of the period. At the opening (period 1) `received` is the purse's parts, claims and grants at the
   opening's flows, NOT its opening cash: its opening cash also holds its rows out (Task 11, decision 5), which it
   pays at the split's seat after it has ordered and never budgets; `carried` is 0.
2. **Its orders.** The budget is dealt over its basket's rows by `share_ppm` (`largest_remainder`, ties to the lower
   `(good, unit)`); a product's part over the purse's replenishment rows of that product by their opening
   `maximum_purchase` as weights (`largest_remainder`, ties to the lower supplier id); a row's units are `floor(part
   / the supplier's posted unit price)`, the price of its `SellerOffer` at the moment the purse orders. The rows'
   `maximum_purchase` of the period is that figure; the purse orders it whatever its stock (it holds none, Task 3).
   A purse whose budget is 0 orders nothing.
3. **What it received in period N** is every credit of the period to its cash: `border_income` from splits and
   rows, distributions, public transfers; less what it paid out in rows. Written at the close for period N+1.
   `carried` is the budget less what the purse paid for goods in the period.
4. **Seat: an ordinary member of the market.** All rows of one (place, supplier, good, unit) are cleared together by
   `clear_market` (`firms.rs:526-563`, members sorted by order id), so no buyer comes first. A purse's row enters
   its restock market as any member: its `desired` comes from `position` on the row's caps (`firms.rs:425`), set by
   decision 2. Its bid's purse is the buyer's cash today (`spendable`, `firms.rs:431`); for a purse's row only, it is
   held to that row's part of the budget, so a short market cannot spend the rows' reserve or another row's part. A
   domestic buyer's bid is unchanged. The price paid is the market's: the posted price when the market is not
   short, the short-market price when it is; what is not spent is `carried`.
5. **Version 27.** `MATERIAL_CIRCUIT_BORDER_STATE_SCHEMA_VERSION = 27`. A state whose `financial.purses` is not
   empty writes version 27 and then every tail it would write without them, with a one-byte flag each for the
   lifecycle book and the programs' tail, then the purses' tail, one row per purse in purse order.
   `state_version()` (`wire/state.rs:44-54`) takes only the state, so it reads `financial.purses` and returns 27
   when it is not empty, else what it returns today. The reader accepts 27 beside 22, 24, 25 and 26.
   `contracts/material_circuit_v4.yaml` is not changed (open point 5). Nothing else in the state moves.

- [ ] **Step 1: the failing tests.** Worked: received $100, carried $0.30, basket food 600,000 and consumer goods
  400,000; food at two suppliers with opening caps 30 and 10, posted $2.000000 and $2.500000; consumer goods at one
  supplier, $7.000000. Budget $100.30: food $60.18, goods $40.12 (100,300,000 micros: 60,180,000 and 40,120,000).
  Food over 3:1: $45.135 and $15.045, so 22 units at $2 (`floor(45,135,000 / 2,000,000)`) and 6 at $2.50; goods 5
  units at $7. Spent $44 + $15 + $35 = $94; carried $6.30. These figures hold when no market is short.
  `a_purse_never_orders_more_than_it_received`: a property over budgets, shares and prices, the amount bid never
  above the budget, and the rows' reserve never spent. `a_purse_bids_its_part_in_a_short_market`: a short market at
  a supplier, the purse's row paying at most its part. `a_purse_that_received_nothing_orders_nothing`.
  `the_state_writes_version_27_only_with_purses`: every existing world writes the version it writes today; the test
  world writes 27 and reads back equal.
- [ ] **Step 2: run them and see them fail. Step 3: implement.**
- [ ] **Step 4: scoped gate**, `binary(shipped_world_bytes)`, `binary(national_household_units)`. **Commit.**

### Task 6: Offices' work crosses the border both ways (engine)

Commit `feat(material-circuit): offices' work at the border, the unsold expiring`.

**Why.** X11: offices' work between businesses crosses today (ADR326 S2) and keeps crossing. Section 10: "A service
offered at the border needs its own form, since services expire in the period ... Offices' work offered as a batch
each period, the unsold expiring." Today a region's business services site sells to domestic workplaces and buys
from them as a workplace with a process (`opening/dealing.rs:1226-1300`, `exports`). With no workplace abroad,
the sellers abroad are traders and the buyers abroad are purses (X4: "its owners machines and offices' work").

**Files:** `src/border/service.rs` (new); the service market and its admission (`src/services/*`: reader C did not
read `services/market.rs` or `services/admission.rs`; the builder reads them first); `src/transition/state.rs`.

**Interfaces.** Consumes `BorderOffer` (for a service `capacity_per_period` is the batch) and `PurseBasket`.
Produces service performance receipts with `provider_site_id` a trader, and a purse's service requirement of the
period.

**Decision.**
1. **A trader as provider.** At each service stage, a trader's offer of a service holds `capacity_per_period` units
   for the period; orders are admitted up to it as for any provider; what is performed is posted as inflow and sale
   at once (an `Inflow` receipt and a performance receipt, its carrying value Task 3's rule); what is not performed
   expires, posts nothing and costs nothing (the card's people are paid for the hours behind units sold, L4 (2)).
2. **A purse as buyer.** A purse's requirement of a service for the period is Task 5's units for its service rows
   (`floor(part / the provider's posted price)`), entered where a workplace's requirement enters the stage (the
   builder names the function on reading); everything after (admission, shares among providers, payment) is the
   engine's as for a workplace.
3. **If the stage cannot take a buyer without a process,** or a provider without labor, without a change to a rule
   that a domestic buyer or provider meets, stop and return blocked with the place in the code. Do not widen a rule
   that the country's own workplaces pass through.

- [ ] **Step 1: the failing tests.** `offices_work_offered_at_the_border_expires_unsold`: batch 50, 30 ordered: 30
  performed and paid at the posted price, 20 gone, the trader's stock of the service 0, its pay the carrying value of
  30. `a_purse_buys_offices_work_by_money`: part $90 at $9.000000 is 10 units admitted. A domestic workplace's
  service rows and receipts in an existing world are unchanged (its digests).
- [ ] **Step 2: run them and see them fail. Step 3: implement. Step 4: scoped gate, commit.**

### Task 7: An import carries its card's hours, marked never measured (hours ledger)

Commit `feat(material-circuit): an import carries its card's hours, unmeasured`. (The commit touches
`babylon-recorded-labor`; its history uses `fix(recorded-labor)` once and the scopes this plan may use do not name
it, so the scope is the engine's.)

**Why.** X11 and L5: "An import carries its card's hours into the hours ledger, flagged as never measured, by the
field design's precedent (ruling 18)." The Director's ruling of section 8, point 3: "Every hour abroad counts as an
hour at home on the ledger, and the bribe is the gap in pay." Point 6: heights abroad are drawn from the cards'
declared hours, shown hollow as unmeasured. Reader C: the ledger's line `opening + direct == closing + released`
fails (`Conservation`, `RL/fold.rs:186-195`) for a unit that enters from outside, and `positions_of` must equal the
state's stocks at both ends.

**Files:** `rust/crates/babylon-recorded-labor/src/{model.rs,fold.rs,phases.rs,border.rs (new)}` and their in-source
tests (the crate has no `tests/` directory; its own tests are `src/tests.rs`, not read by this plan's readers); the
sites that build a `ReceiptView` (`grep 'ReceiptView {'`: `babylon-circuit-worlds/src/runner/hours.rs`,
`babylon-persistence/src/recorded_labor/view.rs`, and one test).

**Interfaces.** Produces `LaborReceiptFamily::BorderInflow` and `LaborReceiptFamily::BorderOutflow`, and a fold
phase `border::inflow(frame, catalog, view)` called before `circulation::outbound` in `fold_period`; a `Frame` field
`border_micro_hours` beside `direct_micro_hours`.

**Decision.**
1. **The inflow** credits `LaborNode::site(trader, good, unit)` with `quantity` and `LaborBasis {
   recorded_micro_hours: quantity x micro_hours_per_unit, unknown_opening: true }` in the hours run, and `quantity x
   MICROS_PER_UNIT` with `unknown_opening: true` in the units run, as an opening position is carried
   (`RL/fold.rs:64-97`). So an imported unit carries the card's hours, which on day one are the hours behind a home
   unit (Task 12), and it is hollow (sticky `LaborBasis::add`, `RL/model.rs:62-73`). A home unit made from it is
   hollow too: the precedent's own rule.
2. **Conservation.** The line becomes `opening + direct + border_in == closing + released + border_out`; a unit
   that leaves at a purse, or unsold at a trader at the period's end (Task 3, decision 1 (iii)), is released to
   `LaborNode::Sink` with `LaborDisposition::BorderOutflow` (new) and counted in `border_out`.
3. Every family and phase that exists keeps its arithmetic: a period with no border receipt folds to the same
   book, micro-hour for micro-hour.

- [ ] **Step 1: the failing tests.** `an_import_carries_its_card_s_hours_never_measured`: 10 units at 2,000,000
  micro-hours flow in: the trader's position holds 20,000,000 micro-hours flagged unknown; a buyer's position after
  the sale holds them, flagged; the period's conservation holds. `a_unit_leaving_at_a_purse_is_released`. An
  existing fold (the crate's own tests) is unchanged.
- [ ] **Step 2: run them and see them fail. Step 3: implement. Step 4: scoped gate** with
  `-p babylon-recorded-labor`, `-p babylon-circuit-worlds` and `-p babylon-persistence`. **Commit.**

### Task 8: A small world with a trader (engine proof)

Commit `test(material-circuit): a small world with a trader stays still, exact`.

**Why.** L12, the small world's five: money exact with a trader; a calm world with a trader stays still; an import
carries hours, marked never measured (Task 7 proves it in the ledger's own tests; here it is read on the world's
receipts); a short market at the border follows the engine's price of a short market; a trader that received
nothing orders nothing the period after.

**Files:** create `tests/small_world/{border_support.rs, border.rs}`; modify `tests/small_world.rs` (two `#[path]`
`mod` lines) and the engine's `Cargo.toml` (`babylon-recorded-labor` as a dev-dependency beside
`babylon-circuit-worlds`, `Cargo.toml:16-18`: `fold_period` is not reachable through circuit-worlds, whose
`src/lib.rs:13` re-exports only `Claim`, `ClaimError` and `ClaimHours`; `Cargo.lock` follows). No line of
`support.rs`, `quiet.rs` or any other world file changes but the empty fields of Tasks 2 and 5 (L13).

**Decision.** The world: the four sites of `World::plain()` (utility, farm, clinic, shop) and their people, with the
support's market policy on (its `market` flag, `support.rs:607`), built by `border_support.rs` from the support's own
`definition()` and `state()` with these additions, its own constants:
- a trader at a location of its own, with a logistics node and a route to the shop, offering food at a capacity of
  60 a period, with the farm's hours a unit and two thirds of the farm's wage (the world's own figures, read from the
  definition, never typed);
- the shop orders its food as two rows: the farm's and the trader's, the trader's cap a third of the shop's food
  order;
- three purses: people's, owners', government's, each with a route from the farm and a replenishment row of food;
  baskets all food; the surplus shares own 400,000, home 200,000 (to the world's owner household), other 0,
  government 400,000;
- each purse opens with one period's receipts at the world's opening flows (the support computes them from the
  opening's posted prices and caps: L4 (4)), and the trader with 0;
- the trader's quote fixed at its opening price by `own_price`'s formula at its wage, worked in the support as the
  compiler will (Task 10);
- a second trader under embargo, with no offer and three purses with no basket, and one row pair between its
  government purse and the first trader's government purse, the same amount each way; each purse opens with its
  rows out beside its parts (Task 11, decision 4).

Tests (each runs 34 periods unless said; a 34-period assertion here is a property of the engine, as the plain
world's `assert_still` is, never a verdict on the country):
- `money_is_exact_with_a_trader`: in every period the sum of every account's cash and reserves equals the opening's,
  and the trader closes at its opening cash.
- `a_calm_world_with_a_trader_stays_still`: every period's row (planned batches, hours attended, prices, food
  required, consumed and unmet, every purse's received and carried, every account's cash) equals period 1's, as
  `assert_still` asks of the plain world (`support.rs:1724-1757`); the figures are this world's, pinned from the
  first run in `border.rs`. Also asserted every period: the embargoed trader's purses order nothing, and the
  first trader's government purse's cash after the rows equals its cash before them (the pair drains no one).
- `an_import_carries_hours_never_measured`: the trader's inflow receipts each period equal its sales; folding
  period 1 (`babylon_recorded_labor::fold_period`, through the dev-dependency above) gives the shop's food position
  the trader's hours flagged unknown.
- `a_short_market_at_the_border_follows_the_engine_s_price`: with the shop's cap at the trader raised to 90 against
  capacity 60, the market at the trader is short and its clearing receipt's price is what `clear_market`
  (`clearing/rule.rs:243`) gives for that supply and those buyers: the test computes it with the rule's own function,
  not a copy.
- `a_trader_that_received_nothing_orders_nothing`: with the shop's row to the trader removed after period 1, the
  trader's takings of period 2 are 0, its purses' orders of period 3 are 0, and their cash then stays at what period
  2 left them.

- [ ] **Step 1: write the world and the five tests.** Run them; pin the calm world's row from the first run (its
  first period is the opening's balance, so a figure that differs from the support's computed opening flows by more
  than rounding is a FINDING: stop and report it).
- [ ] **Step 2: scoped gate**, `binary(small_world)` with no existing literal moved. **Commit.**

## Group C: the policy, the compiler and the builder (road to the screen: the cards file is what the dossier reads)

### Task 9: The policy admits the cards beside the rebuilt scenario (policy)

Commit `feat(economy): the policy admits the traders' cards as a side file`.

**Why.** L3: the cards' content is a new input file beside the rebuilt scenario (schema 8 only), admitted by the
policy as the side file `opening-custom.toml` is: parsed from the same joined bytes
(`policy/builder_keys.rs:90-135`, the field `opening_custom` at `:122` and `:135`, its reader `:177-209`).

**Files:** `src/national_economy/policy/{builder_keys,admission,game}.rs`; `tests/national_game_policy.rs`.

**Interfaces.** `NationalGamePolicy.abroad: Option<AbroadCards>`:

```rust
pub struct AbroadCards {
    pub cards: Vec<TraderCard>, pub rows: Vec<CardRow>, pub patron: Option<PatronRow>,
    pub direct_hours: Option<BTreeMap<String, u64>>,   // product key -> micro-hours a unit; `direct_until_recorded`
}
pub struct TraderCard {
    pub key: String,                        // `[a-z_]{1,48}`, unique
    pub name: String,                       // what a dossier titles it
    pub gateway: ForeignCounterpart,
    pub identities: Vec<String>,            // `m49:NNN`; empty for a rest
    pub holder: Holder,                     // OwnOwners, RulersOnACut, SettlerOwners, WorkingPeople
    pub wage_24ths: u8,                     // 1..=24
    pub embargo: bool,
    pub share_ppm: u32,
    pub surplus: CardSurplus,               // own, home, other, government, ppm, sum 1,000,000
    pub other_owners: Vec<(String, u32)>,   // card key, weight
    pub baskets: BTreeMap<PurseKind, Vec<(String, u32)>>,   // product key, ppm; PurseKind People, Owners, Government
    pub record: CardRecord,                 // 2024 imports and exports in micros, the source's name
    pub movement: Option<String>,           // place and kind, words only (L10)
    pub notes: Vec<String>,                 // one line a Designed figure (L3)
}
pub struct CardRow { pub payer: String, pub payee: String, pub purse: PurseKind, pub per_period_micros: i128 }
pub struct PatronRow { pub payee: String, pub per_period_micros: i128, pub note: String }
```

**Decision.**
1. The file is TOML joined after the defines and `opening-custom.toml` (`defines + "\n" + custom + "\n" +
   abroad`), its tables `[abroad]`, `[[abroad.card]]` with sub-tables, `[[abroad.row]]`, `[abroad.patron]` and
   `[abroad.direct_hours]` (written by the builder only while no hours file exists, Task 12, decision 5). It is
   read only under schema 8; a schema 7 policy with an `[abroad]` table is refused (`Profile("abroad")`). The joined
   text stays under `MAX_POLICY_BYTES_SCHEMA_8 = 1_048_576` (`policy/game.rs:228`).
2. With `[abroad]` present the twelve `[counterpart.*]` blocks must be absent (`Profile("abroad")` if any is
   there), and `counterparts` (`admission.rs:1174-1190`, today exactly twelve) holds none; without it, today's rule
   stands, byte for byte. The `[dependency]` block is required either way.
3. Refused by the policy (`Profile("abroad")`), where it can see the fault: a key twice; a gateway that is not one
   of the twelve; the shares of a gateway's cards not summing to 1,000,000; a card with `embargo = true` and a share
   above 0; a card with `embargo = true` and any basket (its purses buy nothing from the country, L7); `wage_24ths`
   outside 1 to 24; surplus shares not summing to 1,000,000; an other owner that is not a card,
   or the card itself; `other_ppm > 0` with no other owner; a basket whose shares do not sum to 1,000,000 or that
   names a product that does not cross (`food`, `resources`, `materials`, `consumer_goods`, `business_services`;
   `equipment` is refused: machines are netted, Task 12); a row whose payer or payee is not a card, or equal; a patron
   payee that is not a card; a card with no `notes` line for a Designed figure it holds (at least one line). Refused
   by the compiler, which alone knows the opening's products and identities: an identity the world reference does
   not hold (`NationalOpeningError::Policy`).
4. The committed rebuilt defines keep their twelve blocks until Task 12, so with no cards file every byte of the
   policy is today's. An hours file joined after the cards (Task 12) is read here too, as `[[abroad_hours]]` rows
   (`opening_hours: Option<BTreeMap<String, u64>>` on the policy), refused without `[abroad]`.

- [ ] **Step 1: the failing tests**, in `tests/national_game_policy.rs`: a made cards file of two gateways (one card
  and one rest each) joined to the committed defines with the counterpart blocks removed in the test's text, read
  back field by field; each refusal of decision 3 (among them `an_embargoed_card_with_a_basket_is_refused`); the
  committed scenario read with no cards file gives `abroad: None` and every existing policy pin of the file
  unchanged.
- [ ] **Step 2: run them and see them fail. Step 3: implement. Step 4: scoped gate**, `binary(national_game_policy)`,
  `binary(shipped_world_bytes)`, `binary(national_household_units)`. **Commit.**

### Task 10: The compiler opens traders in place of the regions (compiler, sellers)

Commit `feat(economy): the compiler opens traders in place of the regions`.

**Why.** L7: "The compiler deals the country's shops and workplaces to traders as it deals them to the regions'
sites today (routes, gateways and the import shares by product unchanged). A carved state takes its part of its
region's flows by its share of the region's two-way trade with the United States in the 2024 reference." L8: the
dependencies stay simulated; every test of "not a county" is split into region abroad and dependency. Today each
region opens one workplace a trade and one pooled household account (`opening/external.rs:22-55`, `add` `:57-118`):
144 foreign workplaces in the rebuilt scenario (reader B, `the_twelve_trades_sizes`, `national_household_units.rs
:2486-2496`).

**Files:**
- Create: `src/national_economy/opening/traders.rs`.
- Modify: `opening/build.rs` (the call at `:294`), `opening/markets.rs` (`provider_sites`, the foreign row of
  `procure` `:1180`, `foreign_share_bps` `:1144`, `site_price` for a trader), `opening/dealing.rs`
  (`crossing_regions` `:507`, `crossing_region`, the service provider abroad, `exports` `:1226`, `check_regions`),
  `opening/custom.rs`, `opening/pace.rs`, `opening/household_time.rs:132`, `opening/build.rs:349`,
  `opening/lifecycle.rs:195`, `opening/routes.rs`, `opening/financial.rs` (`scale`, `:523-533`, the price scale of
  any foreign site, which also reads `counterparts` and refuses `Policy` for a site at a gateway when there are
  none, as `markets.rs:1157-1165` does).
- Test: in-source tests of `traders.rs`; `tests/national_twelve_trades.rs` (new tests only).

**Interfaces.**

```rust
pub(super) struct Trader { pub site_id: SiteId, pub key: String, pub gateway: EconomicLocation,
    pub wage: BTreeMap<EconomicFunction, Currency>, pub share_ppm: u32 }
pub(super) fn world(builder: &mut Builder<'_>, source: &WorldReference, cards: &AbroadCards) -> Result<()>;
pub(super) fn card_price(builder: &Builder<'_>, trader: &Trader, key: &str) -> Result<Currency>;  // G1
```

**Decision.**
1. **Where.** `build.rs` calls `traders::world` when `policy.abroad` is `Some`, else `external::world` as today.
   `traders::world` adds the six dependencies by `external::add` exactly as today (made `pub(super)`; no other line of
   `external.rs` changes), then, for each gateway in `ForeignCounterpart::ALL` order and each of its cards in key
   order, one trader site: identity `sha256("NationalBorderTraderV1\0" + gateway canonical bytes + key)`, location
   `EconomicLocation::Foreign(gateway)`, a `SiteLogisticsNode` at the gateway's node, no process, opening cash 0,
   source `EconomicSiteSource::Designed { source_ownership: None, key: "border-trader" }`, name the card's `name`.
   A trader is not an `ActorContext` and not in `builder.actors`. A card under embargo opens a trader that sells
   nothing (no offer) and three purses (Task 11).
2. **What it sells.** Every product the gateway's region sold the country under today's rules: the cargo goods of
   `import_bps` (`food`, `resources`, `materials`, `consumer_goods`, `equipment`) and the crossing services
   (`business_services`, `crossing_services` of the defines). Its offer of a product: the card's price, G1, fixed:
   `GamePrice` with minimum and maximum equal to the opening price and a step of one micro.
3. **Dealing.** Where the compiler today chooses a region's site as a buyer's foreign supplier (the cargo goods'
   secondary supplier, `secondary_supplier` `:1079`; a crossing service's provider abroad, `crossing_region` and
   `service_provider` `:988`), it chooses the gateway exactly as today (the same rotation by the buyer's site id over
   the gateways that sell the product) and then deals the buyers of a gateway over its traders with sales: every
   buyer's row goes to one trader, by `dealing::deal` (`dealing.rs:134`), each trader's stall its `share_ppm` of the
   gateway's rows' caps. `dealing::deal` (`dealing.rs:126-145`) weighs a stall by its `employed` and refuses a stall
   with nobody at work, so a trader's stall carries its `share_ppm` in that field, and a trader under embargo (share
   0) is left out of the stalls. A buyer keeps one foreign row a product, as today, so the engine's bounds on rows
   are today's (`check_bounds`, `check_service_bounds`, `check_shop_bounds`).
4. **Capacity.** A trader's `capacity_per_period` of a product is the sum of its rows' per-period caps (a cargo
   good: `maximum_purchase`; a service: the rows' parts at planned batches, as `input_shares` deals them), times
   `1,000,000 + room_ppm` over 1,000,000, rounded up; `room_ppm` is `opening-custom.toml`'s, 0 where the side file
   holds none. The committed side file holds only `shared = true` at `c3ece121d`; the 3,000 is the shared custom
   plan's later work (its R9), not yet committed.
5. **The twenty-six tests of "not a county"** in the compiler, and the two outside it (Review Focus 5). Each is read and
   decided, and the decision is written in the commit body line by line: where the code reads
   `state(location).is_none()` or `Foreign(_) | Dependency(_)` to mean "a place outside the country that holds
   workplaces and households", it now means a dependency only, since a gateway holds neither (a trader is not an actor
   and no household is there); where it means "a seller abroad" (the foreign supplier of a row), it now means a trader.
   `pace.rs` paces no trader: its capacity is decision 4.
6. **Hours.** A trader's `micro_hours_per_unit` of a product is the hours file's row for the product (Task 12) when
   an hours file is joined, else the cards file's `[abroad.direct_hours]` row (`direct_until_recorded`, Task 12,
   decision 5), so the builder's first run compiles and the recorder can play it. A product with neither is refused
   (`Policy`). Task 12 asserts that the committed scenario joins an hours file.
7. **The Canadian plant's claim** (`financial.rs:423-427`) is not reached: there is no foreign site. Japan's claim
   on the Wayne plants is Task 11's.
8. **Refused by the compiler:** a card price at or under its pay a unit (`Price(trade)`), so no trader's surplus can
   be below 0 (Task 4).

- [ ] **Step 1: the failing tests.** With a made cards file and hours file, on `Scenario::TwelveTrades` with the
  blocks removed in the test: `the_traders_open_at_the_gateways`: twenty-nine trader sites (the count of section
  "Counts used throughout"), each at its gateway, none with a process; the six dependencies' workplaces and their
  household accounts. `the_dependencies_open_as_today`: every row of the opening at a dependency location (sites,
  staffing, households, replenishment and service rows, offers) equals the opening without cards, byte for byte.
  `a_carved_state_takes_its_share`: in a gateway of two traders of shares 600,000 and 400,000, the sums of their
  buyers' caps of each product lie within one buyer's largest row of those shares. `a_trader_s_price_is_its_card_s`:
  worked with `markets.rs:1967-1976`'s recipe (n 100, L 16, margin 1,400, national price $5.00, national wage
  $30.00) at 11/24 of the wage ($13.750000): `floor((5,000,000 x 100 x 10,000 + (13,750,000 - 30,000,000) x 16 x
  11,400) / (10,000 x 100))` = 2,036,000 micros, $2.036 a unit (the formula of `markets.rs:1268-1282`). Its card
  carries its own hours, 100,000 micro-hours a unit, so pay a unit is `100,000 x 13,750,000 / 1,000,000` =
  1,375,000 micros, under the price (at the recipe's 16 hours for 100 units, 0.16 x $13.75 = $2.20, the card would
  be refused). `a_price_under_pay_is_refused`: the same card at 160,000 micro-hours, pay $2.20 over $2.036.
  `a_trader_s_capacity_has_the_room`: rows of 600 and 400 at a made room of 3,000 give 1,003. Without a cards file
  the opening compiles byte for byte (its digests).
- [ ] **Step 2: run them and see them fail. Step 3: implement. Step 4: scoped gate**, `binary(national_twelve_trades)`,
  `binary(national_household_units)`, `binary(shipped_world_bytes)`, `binary(national_opening_census)`. NO PIN MOVES:
  the committed defines hold their blocks and there is no committed cards file until Task 12. **Commit.**

### Task 11: The compiler opens the purses, the exports, the claims and the rows (compiler)

Commit `feat(economy): the compiler opens the traders' purses and their flows`.

**Why.** L4 (3), (4), L6, L7 (exports dealt to purses the same way; households never cross the border; a state
under embargo lives on money rows with other traders), X9 (Washington's row from the first period), X14 (Japan's
claim on the Wayne plant stays and pays into Japan's owners' purse).

**Files:** `opening/traders.rs`, `opening/financial.rs` (`foreign_claim` `:415`, `private_owners` `:431`,
`private_claims` `:451`), `opening/dealing.rs` (`exports`), `opening/build.rs` (the border book into the opening),
the catalog's compile of `BorderBook` from the opening (`economic_catalog/compile.rs` copies the opening's tables:
the builder names the line; reader C did not read it).

**Decision.**
1. **Purses.** Three purse sites a trader: identity `sha256("NationalBorderPurseV1\0" + gateway bytes + key + kind)`
   for `people`, `owners`, `government`, at the gateway, each a node, no process, source key `"border-purse"`.
2. **What a purse buys.** Its basket (the cards file), one row a product dealt to domestic suppliers as the dealing
   deals a region's buying site today for that product (goods: `primary_supplier` and the routes; business services:
   `exports` by most room), its opening weight the units of decision 4 at the supplier's posted price. Households
   never cross: no household account is opened at a gateway, and no purse buys at a shop. A purse of a card under
   embargo has no basket (Task 9 refuses one) and so no replenishment row.
3. **Claims.** The home part of a card is dealt to household principals as `private_claims` deals a site's shares:
   Canada's over the private owners' accounts of Wayne's domain (today's claim, `financial.rs:423-427`), every other
   card's over every owner-exposure account of the country (`private_owners`, every domestic domain), by households,
   with `national_resident_allocation::apportion`. The other part over the cards file's other owners. Japan's claim
   on the Wayne plants (`financial.rs:420-421`, `cross_border_ownership_bps` of the plants) is written with the
   beneficiary `AccountId::Site(Japan's owners' purse)` and its equity row; the claim's size is today's.
4. **The opening purses (L4 (4)).** At the opening's own flows: for each trader, `takings = sum over its rows of the
   per-period cap times its price`; `pay` at its hours and wage; the surplus split as Task 4 splits it (the same
   function's arithmetic, called by the compiler through a pure helper the engine exports). Each purse opens with
   its parts, plus Japan's owners' purse the Wayne plants' payout at their opening cap (`payout_cap`,
   `financial.rs:369`), plus the patron row for Israel's government purse, plus its rows out (which equal its rows
   in, decision 5); each trader at 0. Its `received` for period 1 (Task 5, decision 1) is the same less its rows
   out: the rows' money is a reserve it never spends on goods.
5. **Rows.** Each row of the cards file is written as a `BorderMoneyRow` both ways (payer to payee and payee to
   payer, the same amount), so every trader's rows in and out are equal at the opening. A purse's opening cash holds
   its rows out.
6. **The patron row** is a `PublicAllocation` from the national fund's public account (`[fund]` of the defines;
   the opening has no federal account: open point 3), treatment `ProviderOperatingGrant` (Task 4, decision 5),
   recipient Israel's government purse, priority after every existing row of the fund, `amount_per_period` the cards
   file's figure. The fund's `period_cap` is raised by that amount so no existing row is cut. [gate G6]
7. **The border book** goes into the opening (`EconomicOpening.border`) and the catalog. Every product of every
   trader carries its hours and wage (Task 10).

- [ ] **Step 1: the failing tests.** `every_trader_s_book_opens_balanced`: for every trader, takings at the opening
  flows equal the sum of its purses' parts and its home and other parts; each purse's opening cash equals its parts
  plus claims and grants plus its rows out, and its `received` for period 1 the same less its rows out; the money
  total of the opening equals the catalog's. `japan_s_claim_pays_japan_s_owners_purse`.
  `canada_s_share_pays_wayne_s_owners`: Canada's home part is dealt over Wayne's private owners' accounts only.
  `an_embargoed_card_opens_on_its_rows`: its trader has no offer and no buyer row, its purses hold no basket and no
  replenishment row, hold their rows' amounts, and their rows in equal their rows out. `no_household_opens_abroad`.
  The opening compiles and its catalog validates (Task 2's checks), with a made cards file. Without one, byte for
  byte today's.
- [ ] **Step 2: run them and see them fail. Step 3: implement. Step 4: scoped gate** as Task 10. NO PIN MOVES.
  **Commit.**

### Task 12: The builder sizes the cards, and the rebuilt opening on them (builder and numbers, one commit)

Commit `feat(economy): the rebuilt opening on traders and the mended numbers`.

**Why.** L3 and X13: a trader's size is its share of two-way goods trade with the United States in dollars, from the
repository's own 2024 trade reference (the EU summed from its members); the builder reads it, the compiler takes the
result, no test reads the data drive. L6: the share of a card's surplus that belongs to owners in the United States
is counted by the builder as owners' income in the country's numbers. Section 10: "the builder's region solve
replaced and its dependency parts kept". The stage 5 plan's Task 14e found four rules judged on one party only
(public-owned income, a good's share bought abroad, machines sold abroad, a trade's wage). By the lead's decision of
29 November they are built before this plan, in that plan's Task 14p (the rules, the compiler's wage and the numbers,
one commit), and the side file is recorded again and the first periods counted in its Task 14q. This task takes
14p's rules as built, its decision 6 among them (it holds for the dependency), and writes the numbers ONCE MORE with
the cards and the hours. **One commit, so that it is green alone (L15):** a
builder change alone turns red the tests that hold the committed scenario against the builder's sources and template
(`tests/unit/tools/test_national_opening_numbers.py:33-34` pin the template's fact lines and hand-made sections;
`:531-547` the committed metadata's input digests; `:608-611` the committed bytes), and the builder's output alone
cannot compile before Tasks 9 to 11. The pins of the rebuilt country, which moved in the stage 5 plan's Task 14p,
move once more, here.

**Files:**
- Builder: `tools/national_opening_abroad.py` (the regions' solve, `regions` `:376`, `_Region` `:224`, `_model`
  `:152`, replaced by the cards' sizes; the dependency's parts kept), `tools/national_opening_{recut,solve,units,
  tiers}.py`, `tools/make_national_opening_numbers.py` (`build` `:1098-1146`, `_region_block` `:341`, `_luxury`
  `:352`, the balances `:621-668`, `metadata` `:860`, `_inputs` `:1086`), `tools/national_opening_v13_defines.toml.in`
  (the twelve counterpart blocks `:100-190`, from their comment at `:100` to the last block's marker at `:189`,
  removed; the `[dependency]` block at `:192` kept). Create `tools/national_opening_v13_abroad.toml.in` (the cards'
  template, `#@builder <name>` markers as the defines' template has them).
- Builder tests: `tests/unit/tools/test_national_opening_abroad.py` (rewritten for the cards), the other
  `tests/unit/tools/test_national_opening_*.py` where a mend names them, and their pins (below).
- Written by the builder's own command: the committed `content/scenarios/national-rebuilt/{defines.toml,
  defines.metadata.json}` and `opening-abroad.toml` (new); by the recorder: `opening-hours.toml` (new).
- Rust: `tests/national_household_units.rs` (the hours recorder and its pin test; the join of the four files in
  `twelve_trades_joined` `:129-133`); `tests/national_twelve_trades.rs` (`FIXTURE` `:36-37` joins the cards and the
  hours), `tests/support/opening_census.rs:222` (`census_scenario` joins the cards and the hours, never
  `opening-custom.toml`), the in-source tests that read the rebuilt text (`opening/{templates.rs:302,
  financial.rs:566,markets.rs:1852,equipment.rs:1050}`, `national_economy/grain/tests.rs:244`,
  `economic_catalog/capture.rs:756`); `opening/markets.rs` is not edited (`opening_national_wage` counts every hour
  at work since the stage 5 plan's Task 14p);
  `data-artifacts.yaml`.

**Interfaces.** New inputs read by the builder: `src/babylon/data/reference/economy/
international_counterpart_reference_2024.csv.gz` (`identity_id`, `counterpart_id`, `trade_row_status`,
`us_imports_annual_raw`, `us_exports_annual_raw`; 252 rows, 233 published, counted by reader of evidence 3),
`contracts/international_counterpart_membership_v1.json` (read, never written), and, when present,
`content/scenarios/national-rebuilt/opening-hours.toml`. New outputs: the cards file
`content/scenarios/national-rebuilt/opening-abroad.toml` beside the scenario, and `abroad` in the metadata.

```python
@dataclass(frozen=True)
class Card:            # one trader: a card of section 8, point 1, or a rest
    key: str; gateway: str; identities: tuple[str, ...]; holder: str; wage_24ths: int; embargo: bool
    share_ppm: int     # its part of its gateway's flows: computed
    imports_2024_micros: int; exports_2024_micros: int   # the record, from the reference
def cards(reference: Path, membership: Path, cast: Sequence[CastRow]) -> dict[str, Card]: ...
```

**Decisions, the builder:**
1. **The cast** is a constant of `national_opening_abroad.py`, copied from the design's section 8, point 1 (the
   ruled table, twenty-four rows) with the identity each row resolves to (L2): `m49:124` Canada, `m49:484` Mexico,
   `m49:156` China, `m49:643` Russia, `m49:356` India, `m49:392` Japan, the EU's 27 members (`counterpart_id ==
   "european_union"`, never an aggregate row: the repository's reference holds none, and the EU is the whole of its
   region), `m49:364` Iran, `m49:376` Israel (the one row with trade; `census:5082` and `census:5083`, Gaza and the
   West Bank, stay in the rest of their region, and Palestine, `m49:275`, has no card and no published trade),
   `m49:682` Saudi Arabia, `m49:048` Bahrain, `m49:222` El Salvador, `m49:158` Taiwan, `m49:804` Ukraine, `m49:036`
   Australia, `m49:554` New Zealand, `m49:192` Cuba, `m49:862` Venezuela, `m49:608` the Philippines, `m49:887`
   Yemen (one identity; the card is the government in Sanaa), `m49:818` Egypt, `m49:180` the Democratic Republic of
   the Congo, `m49:410` the Republic of Korea, `m49:408` the DPRK. Every identity was read in the membership contract
   by this plan's writer, with the gateway it lies in (Iran, Israel, Saudi Arabia, Bahrain, Yemen and Egypt in
   `west_asia_north_africa`; El Salvador, Cuba and Venezuela in `latin_america_caribbean`; Taiwan, Australia, New
   Zealand, the Philippines, Korea and the DPRK in `remaining_asia_pacific`; Ukraine in `remaining_europe`; the Congo
   in `sub_saharan_africa`). The builder asserts each lies where this list says (`cast_gateway: <key>`).
2. **Sizes.** A card's two-way trade is `us_imports + us_exports` of its identities, published rows only, in micros:
   `raw` millions times 1,000,000,000,000 micros a million dollars, as a `Fraction`, floored to the micro (the raw
   figures carry up to 18 decimals, so the product is not always whole). A rest is its gateway's members less the
   cards'. `share_ppm = floor(1,000,000 x two_way / gateway two_way)`, the remainders to the largest (ties to the
   lower key) so a gateway's shares sum to 1,000,000. A state under embargo (Iran, Venezuela, Yemen, Cuba, the DPRK:
   section 8, point 1) has `share_ppm = 0` and its 2024 trade is counted in its gateway's rest [gate G5]; its card
   keeps its 2024 figures as the record, and it has no basket (Task 9 refuses one).
3. **Prices of imports** are the card's (G1): in the solve, where a region's own price was blended
   (`_own_price`), each gateway's price of a product is the share-weighted price of its traders at their wages:
   `own_price` at `floor(national_wage x wage_24ths / 24)`, the country's units a batch. [gate G1]
4. **Exports.** The country's exports of each good go to the gateways by each gateway's share of the country's 2024
   US exports (`us_exports` summed over the gateway's published members, the only figure by place the reference
   has), then to its traders by `share_ppm`. A purse's basket shares are written in the cards file by G4's form.
5. **Profit home (L6).** For each card, `surplus = imports at the card's price - pay`, `pay = units x hours a unit x
   wage`, hours from `opening-hours.toml` [gate G2]; the part of owners in the United States is `surplus x home_ppm`
   (G3). It is owners' income in the country: added where `_claims` (`make_national_opening_numbers.py:737`) puts
   the Wayne plants' payouts today, by the dealing Task 11 uses (Canada's to Wayne's owners, every other card's to
   every owner account of the country by households). With no hours file the builder writes in the cards file a
   table `[abroad.direct_hours]`, one row a product that crosses: the direct hours a unit over the country's makers
   (the sum of hours at work over the sum of units at planned batches, floored to the micro-hour), with `basis =
   "direct_until_recorded"`, and works `pay` from it. The compiler reads that table only when no hours file is
   joined (Task 10, decision 6).
6. **The third balance** is `imports + patron row == exports + profit home`, each at written prices, at most 1/100
   of the imports (`balance: 3` otherwise). The patron row is the cards file's figure (open point 3).
7. **The stage 5 plan's Task 14p's decisions 1 to 5 and 7 stand as built** there (a trade's wage counts every hour at
   work; a public workplace earns none of its owners' imputed pay; each part's income by that rule, written once in
   `part_trade_income`; a good's share bought abroad is its share of home use, `Opening.home_share`; machines netted,
   `Settings.machine_trade`: no purse buys equipment, the country buys abroad what it bought less what it sold; the
   metadata follows). Where they read a region (`_own_price`'s blend at a region's price, the regions' part of the
   metadata), the traders' figures take the region's place. **14p's decision 6 stays for the dependency**, whose
   six places each hold their one maker of machines; it goes only with the last solve that reads `_model`.
8. **What goes:** the regions' job mix (`function_weights_bps`), `export_bps`, `participation_bps`,
   `opening_employment_bps`, `persons_per_household`, `wage_fraction_bps` and `price_scale_bps` of the twelve
   regions; the luxury rows `<key>:pooled-external` of the regions (`_luxury`); the regions' census lines read for
   the solve (`Census.abroad`, `national_opening_recut.py:283-320`). The dependency's block and its parts stay.
9. The builder's own checks pass as written; a check that fails is reported with its figures and not loosened.

**Decisions, the numbers again:**
10. **The compiler's wage and the tests' copies stand as the stage 5 plan's Task 14p built them** (its decisions 10
    and 11); the pins follow once more from one failing run, each listed with old and new value, as 14p's decision
    12 rules. The three country services are closed in Task 13 here (decision 5).
11. **The hours (L5, G2).** `record_card_hours`, `#[ignore = "writes content/scenarios/national-rebuilt/
    opening-hours.toml"]`, compiles the rebuilt defines as the builder wrote them in run (a), joined to
    `opening-custom.toml` and to the cards file of run (a) with its `direct_until_recorded` hours and NO hours file
    (so the policy admits it: Task 9, decision 2; Task 10, decision 6), plays the periods G2 names, and writes one row
    a product that crosses: `[[abroad_hours]] product = "<key>", micro_hours_per_unit = <u64>`, the sum over the
    country's own makers (never a trader) of the ledger's recorded micro-hours over the sum of their units, floored.
    The non-ignored `the_committed_hours_are_their_digest` pins its text by `HOURS_TEXT_SHA256`, and
    `the_committed_cards_carry_recorded_hours` asserts that the committed scenario joins an hours file.
12. **Order of the run.** (a) The builder into the repository (scenario, metadata, cards file with
    `direct_until_recorded` hours). (b) `record_card_hours`. (c) The builder again, reading the hours file: the
    defines' `[process.*]` blocks must be byte for byte those of (a) (asserted by a Python test that reads both runs'
    hashes, or the builder stops with `hours_moved_recipes`); the cards and metadata follow the recorded hours. (d)
    Every pin from one failing run.
13. **The census** is compiled from the defines joined to the cards and the hours. Its `abroad.<region>` rows then
    name the gateways' traders, and `CENSUS_TEXT_SHA256` moves with the census text as the stage 5 plan's Task 14p,
    decision 12, rules;
    the builder no longer reads those rows (decision 8).
14. **The cards file's Designed figures** are those of the section "Designed figures for the lead to check", as the
    gate ruled them; each with its one-line note. The cards file stays under `MAX_POLICY_BYTES_SCHEMA_8 = 1_048_576`
    with the defines and side files joined (`policy/game.rs:228`; at `da9ababed` 43,066 and 325,945 bytes by
    `wc -c`, so the cards and hours files have about 680,000).

- [ ] **Step 1: the failing tests** (Python, hand examples):
  - `a_card_s_share_is_its_two_way_trade`: a gateway of three members with two-way trade 6, 3 and 1 (millions), two
    of them cards: shares 600,000, 300,000 and the rest 100,000.
  - `an_embargoed_card_opens_at_zero`: the same with the first under embargo: 0, 300,000 and the rest 700,000 (the
    embargoed 6 counted in the rest); its record keeps 6.
  - `the_eu_is_its_members`: a gateway whose every member is the EU's gives one card of share 1,000,000 and no rest.
  - `every_cast_identity_lies_in_its_gateway` (reads the committed contract: a fact of the repository).
  - `the_card_s_wage_is_in_twenty_fourths`: national wage $30.000000, 11/24: 13,750,000 micros.
  - `the_third_balance_counts_profit_home`: imports 100, patron 2, profit home 10, exports 92: residual 0; exports
    91: residual 1, passed (1/100 of 100); exports 90: residual 2, refused.
  - The hand tests of the stage 5 plan's Task 14p stand as built, its decision 6's test among them.
- [ ] **Step 2: run them and see them fail. Step 3: implement** the builder. Run the tools' unit tests but the
  three that hold the committed files (`:33-34`, `:531-547`, `:608-611`), and the builder into a scratch folder
  first (`make_national_opening_numbers.py <scenario out> <metadata out>`, the cards file beside the scenario out).
- [ ] **Step 4:** run (a) to (c) of decision 12 into the repository, in the background, one log each; never beside a
  cargo.
- [ ] **Step 5:** run `binary(national_twelve_trades)`, `binary(national_game_policy)`,
  `binary(national_opening_census)`, `binary(national_opening)`, `binary(national_household_units)`,
  `binary(shipped_world_bytes)`, the crate, the tools' and the reference's unit tests (the slow ones once),
  `check:bsl-sentinels`. Move each pin of the table in Global Constraints marked Task 12, from one failing run; a test
  of a property that fails is reported with its figures, never loosened.
- [ ] **Step 6: gate**, `mise run check:hygiene`, **commit**. Hand over every pin, old and new; from the run: every
  card's share and 2024 record, each gateway's import price by product against today's region price, the solve
  before and after (the margin factor, the tax rate, the fund's share, the export factor), profit home by card, the
  written import shares, each trade's jobs, and the builder's four balances; every property test's printed figures;
  the hours by product against Task 1's print; and each trader's opening takings and purses.

## Group D: the proofs of day one (road to the screen: the prices and purses a player reads must be at rest)

### Task 13: Day-one demand recorded again, and day one at rest with traders (test)

Commit `test(persistence): the rebuilt opening rests on day one with traders`.

**Why.** L12: "the recorder of day-one demand run again and day one at rest again (Tasks 14 and 15 of the shared
custom plan, which are being built now as test-only work)". With traders no household lives at a gateway, so the
recorder's table loses the twelve regions' rows (that plan's Task 13, decision item 1: "a region abroad ... a place,
a state and a country of their own"; R10 paced them), and the pace of every place may move with the new numbers.
L14: the period's seconds after.

**Files:** `tests/national_household_units.rs` (the shared custom plan's `record_national_opening_demand` and
`the_rebuilt_opening_closes_its_first_periods`, amended only where named below), `tests/support/border_check.rs`
(new), `content/scenarios/national-rebuilt/opening-custom.toml` (the recorder's output), `tests/national_game_policy.rs`
(its test of the committed side file follows the file).

**Decision.**
1. **The recorder** runs as that plan's Task 21 rules, on the four files joined: rounds of `RuleSet::Country`, the
   mean of two tables rounded down, the households' money carried as cash rows. Its rows are every place that has
   households: the country's and the dependencies'. It rests after two still rounds in a row, a round still when the
   counties' totals of each product and the counties' households' money move less than 5,000 ppm
   (`demand_record::STILL_PPM`), at most 32 rounds (`demand_record::MAX_ROUNDS`); if it does not rest, keep the print
   and return blocked (do not widen the band or add rounds). `DEMAND_TEXT_SHA256` moves once more, here (it moved
   last in the stage 5 plan's Task 14q).
2. **The count of the first periods** runs as that plan's Task 22 rules (it replaced Task 15:
   `the_rebuilt_opening_closes_its_first_periods`, eight periods under `RuleSet::Country`, its four bands, the two
   sums of the hours cut by the suppliers' limit that the stage 5 plan's Task 14q added). A trader is no workplace of
   the counties and is in none of its lines; nothing else in it changes. Band 4 (what short markets at the counties'
   workplaces were paid above posted prices, against what the counties' households paid) keeps its sellers; the sum
   at the other sellers, the traders' included, is printed apart as it is today. A band that misses is a FINDING.
3. **New points, for period 1** (`border_check.rs`), asserted:
   - no market at a trader is short (it has no clearing receipt), since each trader's capacity holds the room of
     Task 10, decision 4;
   - every trader's split is exact: `takings == pay + own + home + other + government` to the micro, and each
     trader closes at its opening cash;
   - every purse's bids of period 1 are at most its budget (its opening cash less its rows out), its `received` of
     period 1 equals that budget within one micro a part (a calm opening: what it got is what it had), and every row
     among traders is paid whole;
   - the money total of every period equals the opening's.
   Printed, not asserted: for every trader, the hours its sales carried (units sold times the card's hours) and the
   hours in what its purses bought (the ledger's recorded micro-hours of the units that left at its purses, folded
   for period 1): the count X5 makes each period, and the X8 sums (what its owners' purse received from other books
   and from the Wayne plants; what owners abroad took out of its sales). These are the dossier's figures of later
   steps.
4. **Speed (L14).** Period 1 is played twice from the same opening and the second, warm, time printed beside Task
   1's. More than a tenth slower: stop and return blocked with both times.
5. **The three country services close** (the Director, 28 November: "Pace now, close it later", ADR330 T1; the
   stage 5 plan's Task 14f, decision 5, was not built). For each of utility, business services and leisure, what
   the country asks on day one over what its hours make at the posted price, WITHOUT the pace's room (the stage 5
   plan's Task 14q prints it, `PACE WITHOUT ROOM`), must lie between 990,000 and 997,000 ppm. At `da9ababed`, on
   the old numbers: utility about 996,870 (in), business services about 989,930 (just under), leisure about 893,120
   (far under; leisure is bought last, so its share is the residual of every other figure, the shared custom plan's
   R29 and R38). Where one does not lie in the window, the cause is counted first, from the builder's own balance
   of the households' account, the builder's rule is mended in Task 12's manner, and the numbers are written again
   (Task 12's run). When all three lie in it, `country_pace = false` is set in the recorder's side text
   (`demand_record::side_text`) and the recorder is run again (decision 1): the committed file is always a round
   that was played, never edited by hand. Then the count (decision 2) must still hold its bands, and band 4
   (`DAY_ONE_SHORT_CEILING_PPM`, 80,000) is tightened from that count's figure, as the shared custom plan's R37
   rules. What cannot be met goes to the Director with the three figures (the lead brings it; "Pace for good" was
   offered and not picked). The shops' pace of R19 (1.34 and 1.51) is stale: the going period gave the shops 0.99.

- [ ] **Step 1: the recorder**, run once in the background; it prints each round and the time.
- [ ] **Step 2: the count** (decision 2), run once; a band that misses, a short market at a trader, a split that is
  not exact, or a slow period is a FINDING: print it, keep the work, return blocked.
- [ ] **Step 3: gate**, `mise run check:hygiene`, **commit** the side file and the tests, the rounds' print and the
  proof's print in the body, with the pin `DEMAND_TEXT_SHA256` old and new.

### Task 14: The opening's own report, with traders (test)

Commit `test(persistence): the rebuilt opening's report counts the traders`.

**Why.** L12: "the opening's own report again". The stage 5 plan's Task 15 (its amendment 11 included) is the form;
its `AbroadLedger` is "sales and purchases by region and product, services too", its decision 4 reports "each
foreign region's and the dependency's own bodies", and its balance three is "exports against imports, services
counted". With traders a gateway has no body and the country's trade does not balance: it buys more than it sells by
the profit its owners bring home (L6).

**Files:** create `tests/national_rebuilt_opening.rs` and `tests/support/opening_ledger.rs` (the stage 5 plan's Task 15
is not built at `c3ece121d`: neither file exists; this task builds it as that plan writes it, with the changes
below), and `reports/country-opening-v13/opening-report.json` (written by its ignored recorder).

**Decision.** Every ruling of the stage 5 plan's Task 15 stands, with these changes only:
1. `AbroadLedger` is by trader and product: each trader's sales to the country at its posted price and its rows'
   caps a period (goods, and services by `input_shares`), its pay, each part of its surplus, each purse's opening
   cash and what its basket buys at the opening's posted prices; and by gateway, the sums.
2. Decision 4's "each foreign region's ... own bodies" is gone (none exist); the dependency's stay.
3. **Balance three** is `imports + the patron row == exports + profit home`, each residual at most 100 bps of the
   imports, against the builder's own figure in the metadata within 100 bps (Task 12, decision 6).
4. `every_trader_s_book_opens_balanced` from Task 11 is repeated on the committed scenario, and every trader's
   takings at the opening flows are reported against the builder's within 100 bps.
5. The report also gives, by trader: the 2024 record beside the opening's own takings a period and a year (13
   periods), so the dossier's figures (Task 16) can be checked by eye.

- [ ] **Step 1:** amend the tests and run them. A test that fails on a figure is reported with the figure, never
  loosened. **Step 2:** record the report. **Step 3: gate**, `mise run check:hygiene`, **commit**.

## Group E: the screen (road to the screen: this is it; it ends with the lead's scripted look)

What a player can see, plainly, before the later step called the game's own turn: a campaign of the rebuilt
opening, founded at tick 0, in which the rail lists the twenty-nine traders, each opening its dossier. No task of
this plan touches the production panel. No period of the rebuilt country can
be played or stored in the client: the stored record refuses a rebuilt period today for its programs, its market
clearings and its wants (`babylon-tick/src/material_world/register.rs:1880-1915`), and after Task 3 for its border
receipts. So the rail's money flows, the import prices paid and the Ticker wait for that step; only the opening's
posted prices and the cards' figures show.

### Task 15: A campaign founded on the rebuilt opening (persistence)

Commit `feat(persistence): found a campaign on the rebuilt opening at tick 0`.

**Why.** L9 and reader A, section 3: "The rebuilt scenario is loaded by tests only. The runtime founds a national
campaign from the SHIPPED defines only" (`runtime_session/backend.rs:277-312`, two national arms); no non-test code
reads `national-rebuilt`; the side-file join exists only in tests (`national_household_units.rs:129-134`).

**Files:** `src/economic_catalog/preset.rs` (after the fifteen-row block: the four rebuilt files, one
`include_bytes!` a line, and `national_rebuilt_catalog_input()` joining them in the policy's order and passing the
joined text to the existing `national_catalog_input_for(defines)`, `:50-56`, which takes any defines bytes),
`src/runtime_session/{protocol.rs,backend.rs}` (`RuntimeSessionPreset::NationalRebuilt`, wire name
`"national-rebuilt"`, `delivery()` none, a `new_foundation` arm), the client's `cli.rs` (`windowed_target`
`:566-610`, help `:90`), `observer_io.rs:866-880`, `observer/lifecycle.rs:243`, `tools/run_observer_session.py`
(the preset `Literal` `:198-215`, `_new_target` `:224-255`, the projections' set at `:499` and `:869`), the client's
test `cli.rs:1247-1270`.

**Decision.**
1. The new preset founds with `capture_national_campaign(national_rebuilt_catalog_input(), campaign)`, session id
   `"national-world"` and seed 319 as the shipped national arm does (`backend.rs:283-305`); its preset id stays
   `"national-world"` (compiler `national-world-v13`), so the header check and the observer catalog's filter need no
   change (reader A, section 3, item 3). A New of it opens the window as `FullObserver`, as a New of
   `NationalEconomy` does (`observer/lifecycle.rs:238-248`).
2. `RUNTIME_SESSION_PROTOCOL_VERSION` steps by one, 22 to 23 (`protocol.rs:44`, its test `:369`,
   `run_observer_session.py:33`).
3. **Storing tick 0.** Step 1 below founds a campaign in the live test database and stores its foundation. Whether
   the foundation's state passes the state storage was not read by this plan's readers: `state_storage/schema.rs
   :182-186` accepts versions 22 and 24 only, and the rebuilt state writes 25 or 26 today (it holds programs) and 27
   after Task 3. If the store refuses the version and nothing else, this task teaches the storage's parser to accept
   versions 25 to 27 at tick 0 only, reading the tails the engine's own reader reads, no row kind added. Any other
   refusal: stop, keep the print, return blocked; the lead rules (open point 6).

- [ ] **Step 1: the probe**, a live test `the_rebuilt_campaign_founds_at_tick_0` (ignored, the live tests' form):
  found, store, read back the foundation digest and the tick-0 snapshot (`observer.rs:708`). Print every refusal.
- [ ] **Step 2: the failing tests**: the protocol's round trip of the new name, the CLI's mapping, the Python
  launcher's preset list (its unit tests). **Step 3: implement. Step 4: scoped gate** with
  `binary(shipped_world_bytes)` and the client's tests. **Commit.**

### Task 16: A trader's dossier on the Archive (persistence)

Commit `feat(persistence): a trader's dossier on the Archive`.

**What the reader of a dossier sees.** A page titled with the trader's name ("Saudi Arabia", "the rest of West Asia and
North Africa"): who holds its government, in words ("held by rulers on a cut of what leaves the country"); its people
(the world reference's persons); what it sells the country, product by product, with its posted price a unit and its
capacity a period in units; for one period at the opening's flows, the dollars its sales bring and where they go: to its
working people, to its own owners, to owners in the United States, to owners in other states named, to its government;
the hours its sales carry a period; what its purses spend on the country's goods; its rows with other traders, named, in
dollars a period; Japan's claim on the Wayne plants on Japan's page; for Israel, the patron's row in dollars a period
and the words "franchise of the United States" (RULED, section 8, point 2; G6 checks that the row's figure bears them
out, Designed item 14); "under embargo: it trades nothing with the United States" for the five; the movement by place
and kind as text where the design names one (section 8, point 4), with no figure (L10). Beside them, as the record: "In
2024 the United States imported $X and exported $Y" from the repository's reference. No rate, no percent, no wage an
hour (X24: shares as dollars paid to each class, wage and hours as the period's totals).

**Why.** L9 and X24: the cast lives in the Wiki and on the rail; each card is a dossier on the existing Archive page
model (ADR249), a new subject kind with its own producer and a decision record. Do not build a second page system;
do not touch a "wiki" module (another lane extends the same Archive model on another branch). Reader A, section 2:
four page kinds, every id digits; "a trader key like canada cannot be an id today"; the list of what a new kind adds.

**Files:** `src/archive.rs` (`ArchiveSubjectKind::Trader` `:54`, `as_str` `:68`, the id rule `:85-107`,
`ArchiveAtomSubjectKind::Trader` `:855` with `as_str`, `tag` and `from_page_ref` `:932-940`, the grant match
`:1337-1352`, `decode_subject_kind` `:1625-1631` and the atom decoder, `hash_page_ref` `:1873-1879` with tag 6, the
evidence class pick `:1468-1474`, `ARCHIVE_KNOWLEDGE_SQL` `:44`); `migrations/current_archive.sql` (`:61-66, 98-103,
170, 209, 219-223, 384, 442`); `src/trader_producer.rs` (new, the form of `place_producer.rs`); `src/lib.rs`
(`:71, 121, 166-168`); `src/archive_campaign.rs` (`from_foundation` `:47`, a push beside the place producer `:91`);
`src/archive_foundation_grants.rs` (a grant row a trader); `src/babylon_markdown.rs` (`subject_id_width` `:72-78`
learns the trader's id rule); `ai/decisions/ADR<next>_traders_are_archive_subjects.yaml` and
`ai/decisions/index.yaml`. Tests: the producer's own, and the Archive's contract tests named by reader A, section 2,
item 9, run unchanged.

**Decision.**
1. **The id** of a trader page is its card key, `[a-z_]{1,48}`, the one non-digit id rule; its tag is 6.
2. **The producer** reads only the foundation: the captured policy's cards (`policy.abroad`) and the compiled
   opening's border book, prices and rows, and the world reference. It writes nothing but pages, through
   `archive_revision::publication::select_dirty_pages` as the county producer does. Every figure on a page is a
   sum read from those, at the opening's flows; no figure is typed in the producer.
3. **Known or fog.** The foundation grants every trader page as known (a dossier of a state is public), in the
   foundation grants' form.
4. **The record** is `ai/decisions/ADR<next>`, the next free number at the commit (ADR332 is free at `c3ece121d`;
   ADR333 and ADR334 are this design's): it amends ADR249's list of kinds (its R5 calls organizations "future
   kinds") by the trader, and records that the Archive contracts (`contracts/archive_page_v1.yaml :38-41, :70-76`,
   `archive_atom_v1.yaml :47-52`) are not changed by this plan (open point 7).
5. **If a contract test refuses the new kind** because a contract lists the kinds, stop and return blocked with the
   test's words: no file under `contracts/` is changed by this plan.

- [ ] **Step 1: the failing tests**: an id rule's test (`canada` passes, `Canada`, `can-ada`, a key of 49 bytes
  fail); a page of a made card renders the sentences above with the made figures and no `%` and no "per hour";
  Israel's page of the committed opening says "franchise of the United States", and its patron row exceeds what the
  country pays it at the opening's flows (if not, stop: G6 returns to the lead);
  every number on the page is one of the producer's sums (a test that recomputes them); the hash of a trader page
  ref with tag 6.
- [ ] **Step 2: run them and see them fail. Step 3: implement. Step 4: scoped gate**, the Archive's contract tests,
  `binary(shipped_world_bytes)`. **Commit.**

### Task 17: The rail's traders open their dossiers; the lead looks (client)

Commit `feat(client): the rail lists the traders and opens their dossiers`.

**What the player sees.** At the map's edge the rail lists the twenty-nine traders by name, grouped under their
gateways; choosing one opens its dossier card.

**Why.** L9: "The rail's entries become the traders." Reader A, section 1: the rail's twelve labels are a closed
match over the kernel's enum (`money_map/rail.rs:49-62`), and no rail control opens an Archive page; the card is
keyed to a selected county (`ui/dossier_card.rs:82-89`), and `SubjectPageRequest::target` is a four-arm match
(`:604-615`). The control socket has no action that opens an Archive subject other than a workplace or an
organization (`organizer/qualification_input.rs:106-180`).

**Files:** `money_map/rail.rs`, `ui/dossier_card.rs`, `dossier.rs` (`county_subject` `:170`; a trader subject),
`cli.rs` (`dossier show trader <key>`), `organizer/qualification_input.rs` (`Action::ArchiveTrader { key }`, beside
`ArchiveWorkplace` `:155`, and its wire name `"archive_trader"` beside `"archive_workplace"` `:2625`), the client's
tests.

**Decision.**
1. The rail gains a list of traders read from the Archive's trader pages that the reader can see (their roster,
   by gateway in `ForeignCounterpart::ALL` order, then key). The money rows of a gateway stay as today; at tick 0 of
   the rebuilt campaign there are none.
2. A trader row's control opens the dossier card on that subject; the card's request scope learns a subject that is
   not tied to a selected county.
3. `Action::ArchiveTrader { key }` opens it from a script; `capture_frame` takes the picture as it does today.
4. **The lead's scripted look** ends the group: a script over the control socket founds the rebuilt campaign (Task
   16), opens the dossiers of Saudi Arabia, Japan, Israel, Cuba and the rest of Sub-Saharan Africa and captures a
   frame of each, and of the rail. The lead looks before the next task. `ArchiveWorkplace` is allowed only on the
   map with the Archive open (`organizer/qualification_input.rs:2169-2172`), and whether organizer actions run in a
   `FullObserver` session was not read; if `ArchiveTrader` cannot run there, the builder finds the route the window
   takes and says it, or stops and returns blocked.

- [ ] **Step 1: the failing tests**: the rail lists a made roster in order; a row opens the subject; the action's
  wire round trip; `dossier show trader canada` builds the subject.
- [ ] **Step 2: run them and see them fail. Step 3: implement. Step 4: scoped gate** with the client's tests.
  **Commit**, then hand the script and its frames to the lead.

## Group F: the long proofs (road to the screen: none; they judge the yardsticks at 400)

### Task 18: The stage 5 plan's Tasks 16 to 18, once, with traders (test)

Commit (three, one a task as the stage 5 plan names them): `test(persistence): the country bench opens the
rebuilt opening`; `test(persistence): the rebuilt opening's records of 34 periods`; `test(persistence): the
rebuilt opening's runs of 400 periods`.

**Decision.** Run as the stage 5 plan writes them (`2026-11-25-opening-stage-5-the-countrys-numbers.md`, Tasks 16
to 18), amended only where they name the regions:
1. Stage 5's Task 16, decision 1: the rebuilt scenario is the four files joined (defines, `opening-custom.toml`,
   `opening-abroad.toml`, `opening-hours.toml`), by one support function shared with Task 12's loaders.
2. Stage 5's Task 16, decision 3: `the_rebuilt_sizes` counts traders and purses beside the workplaces (the foreign
   workplaces' row is 0; a row "traders 29, purses 87" is added from the first failing run).
3. Each record row carries, by gateway, the traders' takings, their purses' orders, and short markets at traders.
4. Stage 5's Task 17's and Task 18's records are reported, never judged, at 34, 100 and 200 periods. At 400 the
   lead reads the two yardsticks: "A calm world stays still. Money and people are exact." Nothing else is judged.

- [ ] Each of the three as its task in the stage 5 plan; refusals written into the records, never worked around;
  the hand-over gives the times beside Task 1's and Task 13's.

---

## Designed figures for the lead to check

Every figure step 1 needs that is not data. RULED marks the Director's (copied, never changed); "lead" marks a
decision of L1 to L15; "mine" marks this plan's proposal. No dollar figure below is typed: where a number comes from
data it says "computed by the builder" and names the data. The cards file carries each with a one-line note.

**Who holds each state, and its wage** (RULED, section 8, point 1: "As proposed (Recommended)"; wage as a share of
the United States wage, written in twenty-fourths so that halves of twelfths stay exact):

| Card | Held by | Wage (twelfths) | In 24ths | Gateway |
|---|---|---|---|---|
| Canada | its own owners | 10/12 | 20 | canada |
| Japan | its own owners | 11/12 | 22 | japan |
| European Union | its own owners | 11/12 | 22 | european_union |
| Australia | its own owners | 11/12 | 22 | remaining_asia_pacific |
| New Zealand | its own owners | 10/12 | 20 | remaining_asia_pacific |
| China | its own owners | 5/12 | 10 | china |
| Russia | its own owners | 5.5/12 | 11 | russia |
| Iran | its own owners | 3/12 | 6 | west_asia_north_africa |
| Taiwan | its own owners | 7/12 | 14 | remaining_asia_pacific |
| Republic of Korea | its own owners | 8/12 | 16 | remaining_asia_pacific |
| Venezuela | its own owners | 3/12 | 6 | latin_america_caribbean |
| Yemen (the government in Sanaa) | its own owners | 2/12 | 4 | west_asia_north_africa |
| Saudi Arabia | rulers on a cut | 4/12 | 8 | west_asia_north_africa |
| Bahrain | rulers on a cut | 4/12 | 8 | west_asia_north_africa |
| El Salvador | rulers on a cut | 2.5/12 | 5 | latin_america_caribbean |
| Mexico | rulers on a cut | 3.5/12 | 7 | mexico |
| India | rulers on a cut | 2.5/12 | 5 | india |
| Ukraine | rulers on a cut | 3/12 | 6 | remaining_europe |
| The Philippines | rulers on a cut | 3/12 | 6 | remaining_asia_pacific |
| Egypt | rulers on a cut | 3/12 | 6 | west_asia_north_africa |
| The Congo | rulers on a cut | 2/12 | 4 | sub_saharan_africa |
| Israel | its settler owners | 10/12 | 20 | west_asia_north_africa |
| Cuba | its working people | 3/12 | 6 | latin_america_caribbean |
| DPRK | its working people | 3/12 | 6 | remaining_asia_pacific |

Under embargo (RULED, the table's notes): Iran, Venezuela, Yemen, Cuba, the DPRK. The gateways are read from the
membership contract (Task 12, decision 1), not ruled.

**The rests' wages** (section 8, point 1, the sentence after the table: "The rest of each region keeps its region's
wage of today"): the rest of Europe 7/12 (14), of Latin America 3.5/12 (7), of West Asia and North Africa 4/12 (8),
Sub-Saharan Africa 2/12 (4), of Asia and the Pacific 4.5/12 (9). Today's figures in basis points are 5833, 2916,
3333, 1666 and 3750 (`content/scenarios/national-rebuilt/defines.toml:935, 944, 953, 962, 971`), each the floor of
the same twelfths.

**The hours a unit** (RULED, section 8, point 3: "Same hours, lower wage (Recommended)": "No new figures. Every hour
abroad counts as an hour at home on the ledger, and the bribe is the gap in pay." The design's own text then says
"Every card opens with the country's own hours a unit, product by product (its sum of hours over its sum of units,
never a mean of workplaces' rates)"). Which period of the ledger: G2 (the lead's). Written by Task 12's recorder.

**The price** (lead, L4 (1); G1): `own_price` at the card's wage, the country's units a batch. The quote is fixed
(minimum equal to maximum): a call of this plan. It does not cap a short market: `clear_market` takes the quote
and rises above it to the buyers' deepest purse with no band (`clearing/rule.rs:243-290`, read by the design check).

**The purses at the opening** (lead, L4 (4); G4): one period's receipts at the opening's own flows.

Mine, each with its reason in a line:
1. **The wage of a card in a trade:** `floor(national_wage(trade) x wage_24ths / 24)`, the trade the product's
   maker. Reason: the form `foreign_wage` uses today with basis points (`opening/external.rs:121-140`), exact for the
   ruled halves.
2. **A trader's capacity:** its dealt rows' caps a period times `1,000,000 + room_ppm`, rounded up, `room_ppm` the
   side file's 3,000. Reason: the room the lead ruled for every paced seller (the shared custom plan, R9).
3. **The split of the surplus, by holder** (G3). The government's part is 225,600 ppm for every holder but the
   working people's: the rebuilt defines' own `operating_income_tax_bps = 2256` (`defines.toml:39`), so no new
   figure. Then:
   - held by its own owners: the rest to its own owners; owners in the United States 0 (Canada excepted, item 4);
   - held by rulers on a cut: the rest to owners abroad, one half to owners in the United States and one half to
     owners in other states, its own owners 0. Reason: X7 reads the rulers' aim as "their cut of what leaves the
     country"; who owns what leaves is a Designed call, and halves are the plainest split until the gate reads
     Task 1's item 4;
   - held by its settler owners (Israel): the rest to its own owners. Reason: X9, "its aim is what its settler owners
     take, grants included";
   - held by its working people (Cuba, the DPRK): the whole surplus to the government's purse. Reason: no owner
     class holds it (X6);
   - a rest: as a state held by its own owners. Reason: a rest acts for nobody (X2); its money only has to circulate.
4. **Canada's share of owners in the United States:** `2000 bps` of its consumer goods' surplus, the defines'
   `cross_border_ownership_bps = 2000` (`defines.toml:43`) on the trade whose plant carries the claim today
   (`financial.rs:407-430`), paid to Wayne's owners. Reason: X14, "the claim on the Canadian plant becomes such a
   share"; the size is today's.
5. **Japan's claim on the Wayne plants:** today's, `cross_border_ownership_bps` of the plants, paid to Japan's
   owners' purse. Reason: design call 26 (made by the drafter), kept by L6.
6. **Owners in other states:** the five cards that the design expects to show as core (Canada, Japan, the EU,
   Australia, New Zealand; section 8, point 1, the reading approved with the pick), weighted by their 2024 two-way
   trade with the United States, computed by the builder. Reason: X8, "Canada, Japan, the EU, Australia and New
   Zealand open with such claims"; the trade is the only size the repository holds by state.
7. **Owners in the United States, who:** Canada's part to Wayne's owner accounts; every other card's to every owner
   account of the country, by households (`national_resident_allocation::apportion`). Reason: the compiler's own
   dealing of claims (`financial.rs:431-472`); no data says which places own what abroad.
8. **Money rows among traders** (lead, L7; X13, "Iran sells to its region and to China, as a row"): one pair for
   each state under embargo, each way the same amount a period, so every trader's rows in and out are equal (L4 (4)):
   Iran with China and with the rest of West Asia and North Africa (its amount in halves); Venezuela with China; Cuba
   with the rest of Latin America; the DPRK with China; Yemen with Iran. The amount a period: the state's 2024 two-way
   trade with the United States over the builder's 13 periods a year (`Settings.periods_per_year`,
   `national_opening_recut.py:207`), computed by the builder. Reason: the only size the repository has for each. A
   pair nets to 0, so an embargoed purse receives nothing to spend on the country's goods (Task 5, decision 3), and
   each purse opens holding its rows out as a reserve it never spends on goods (Task 11, decision 4).
9. **The patron's row to Israel** (lead, X9: "a declared program row from the federal account, a published figure
   used as a Designed number"): the amount is not in the design, the records or the repository's data, so this plan
   names none. The lead supplies it at the gate with its source. Payer: the national fund's account (open point 3).
10. **Each trader's products:** what its gateway's region sells the country today: the cargo goods of the defines'
    `import_bps` and the crossing service `business_services` (`defines.toml:28-29`); none for a state under
    embargo. Reason: X11, "what crosses stays what crosses today".
11. **Each purse's basket** (G4), two forms for the lead to pick:
    - A (proposed: X4's lists, design lines 112 to 113, "Its people buy food and consumer goods, its owners
      machines and offices' work, its government arms and what it runs on"): people's purse food and consumer goods;
      owners' purse business services and materials; government's purse resources and materials; inside a list, by
      the country's export values of those products at the opening, computed by the builder. Machines are left out of
      every basket (Task 14e's netting) and arms wait for step 3, so "materials" stands in for both: a correction of
      X4 for step 1 that the lead records with its reason and tells the Director as a small amendment (open point 17).
    - B (the alternative): every purse buys the country's export mix by value, computed by the builder. Reason: the
      country's exports by product then match the accounts whatever the split of G3. It sets X4's lists aside, which
      step 1 ("traders that spend by the purses' rule") does not ask.
12. **Exports over the gateways:** by each gateway's share of the 2024 US exports of its published members, then
    over its traders by `share_ppm`; computed by the builder. Reason: the only figure by place in the reference.
13. **The embargoed states' 2024 trade** is counted in their gateway's rest (G5). Reason: L7 opens them at 0, and the
    region's flows then stay the region's. A call of this plan, not the design's: X13 sizes each trader by its own
    trade.
14. **The check of "franchise":** Israel's dossier says "franchise of the United States" as RULED (section 8, point
    2). The plan checks the books bear it out: at the opening's flows Israel's rows from patrons in a period exceed
    what the country pays it (Task 16's test; G6 checks the figure first). Reason: X9, "a state paid mostly by such
    rows shows as its patron's franchise"; "mostly" read as more than its sales bring. Another state's dossier says it
    only when its books show the same.
15. **A card's people:** the persons of its identities in `world_population_reference_2024.csv.gz` (`WorldReference
    ::member(..).population()`), a rest its gateway's less its cards'. Data, not Designed.
16. **The movements** (RULED, section 8, point 4: "By place and kind (Recommended)"): text on the cards of Israel
    ("against the occupation in Palestine"), El Salvador, Bahrain, India ("in the forest belt"), the Philippines and
    the Congo. No figure (L10).

## What this plan does not build

Each with the step of the design's section 11 that owns it:
- Any act of a state or a rest, and any menu: the menus of X18 (sell or buy a step, tariff, embargo as an act, hold a
  purse back, seize, buy machines or arms, default, crack down or give way, invest, arm, sign a deal, ask for arms,
  start a fight, delink). Step 2.
- The ranking of acts and its what-if (X22), including its probe on one market. Step 2.
- Acts landing at home through Washington's budget and arms orders (X25, the agencies). Step 2.
- Movements' acts, members, hours and money, and a rising (X19, X20). Step 3. Step 1 names a movement by place and
  kind as text only (L10).
- Arms held and arms flows (X18, X20): equipment for force waits for the machines' orders design and step 2 or 3.
- The dice and the decision model (X1, X22, X23; Amendment AN). Step 4.
- Default (with credit), migration (X15, the border valve), a tariff at home (the electoral design), a blockade of a
  route or a port (the transport design). Not promised by the design's steps.
- The narrator's names for organizations (X27). With the movements, step 3.
- News a period ahead (X23). With the acts, step 2.
- The material balance's two border columns in the stored projection (`production_projection/material_balance/
  balance.rs:632-678`) and the trade audit rewritten for border receipts (`qualification_audit/trade.rs:152-156,
  427-440`): both read stored records, which refuse a rebuilt period; they come with the game's own turn, which
  stores it. The engine's own conservation of the border is built (Tasks 3 and 7).
- A stored record of a played period of the rebuilt country, the rail's money rows by trader, import prices paid
  and the Ticker: the game's own turn.
- The notes of the ruled table that are not facts of step 1's books: Ukraine "paid by patrons", Egypt "a patron's
  arms", Taiwan and Korea "armed by Washington", Korea "makes machines", Yemen "blockades the route". Patrons' rows
  other than Israel's and arms are steps 2 and 3; machines made abroad wait for the machines' orders design; a
  blockade is the transport design's. Step 1 carries the embargoes, Japan's claim and the movements' text.
- X10's two material balance columns and the trade audit (above), and each trader's own financial domain
  (design lines 175 to 176): a departure from X10 for step 1, which the lead names to the Director.
- X27's check that an invented name is never a real organization's: with the narrator's names, step 3.

## Open points for the lead

1. **The count.** L2 says "twenty-four states and the European Union" and "thirty traders". The table L2 says to copy
   exactly has twenty-four rows, twenty-three states and the EU (design lines 405 to 428; ADR334 V1 lists twelve, nine,
   one and two, the EU among the twelve). With five rests that is twenty-nine. ADR334 says "twenty-four states and
   the EU" twice (its lines 135 and 192), and the design once (line 85). The plan builds the table as written:
   twenty-nine traders. The design check counted the same; the lead may tell the Director the record is off by one.
2. **Israel "stored twice"** is a fact of the reference database (evidence 3, its section 3), not of the repository:
   `international_counterpart_reference_2024.csv.gz` holds one Israel row, `m49:376`, census code 5081, with trade.
   The plan uses it. Gaza and the West Bank (`census:5082`, `census:5083`) stay in the rest of their gateway.
3. **Washington's row.** The design says "from the federal account". The rebuilt opening has no federal account:
   its public accounts are one a financial domain (`opening/financial.rs:179-210`) and the national fund
   (`defines.toml:46-51`). The plan pays the row from the fund. And its figure is "a published figure" that is in
   neither the design, the records nor the repository's data: the lead supplies it, with its source, at the gate.
4. **The embargo against the 2024 data.** L7 opens the five at 0 with the country; the reference holds published
   2024 trade for all five (`m49:862` Venezuela, imports about $6,021 million, exports about $4,198 million; the
   others small). The plan counts it in the rests (G5).
5. **The engine's contract.** `contracts/material_circuit_v4.yaml:3-6` lists the state versions 22 to 26; the plan
   adds state version 27 and catalog tail 13 without changing it (L2), as the shared custom plan's catalog tail 12
   was added (`6da79ce94`) without it. The contract then no longer names every version. The pin
   `MATERIAL_CIRCUIT_SOURCE_SHA256` (`wire/state.rs:31-34`, checked by `tests/weighted_freight.rs:380-386`) does
   not move.
6. **Storing the rebuilt foundation was not read.** `state_storage/schema.rs:182-186` accepts state versions 22 and
   24; the rebuilt opening holds programs (version 25 or 26 today) and will write 27. Whether the foundation passes
   through that parser was not traced by this plan's readers. Task 15 teaches the parser versions 25 to 27 at tick 0
   only if that is the only refusal; anything more stops it.
7. **The Archive's contracts list the kinds.** L9 asks a new subject kind; L2 forbids any change under
   `contracts/`. `contracts/archive_page_v1.yaml:38-41, :70-76` and `archive_atom_v1.yaml:47-52` list the kinds and
   tags (reader A). The plan adds the kind in code and SQL only and stops if a contract test refuses (Task 16,
   decision 5). The lead may rule the two files an exception.
8. **The rail by trader.** The rail's money rows are keyed by the stored flow's location, `foreign:<gateway>`
   (`money_map/rail.rs:34-72`); how the money journal writes a location was not read. Step 1 lists traders from the
   Archive's roster and leaves money rows by gateway, which are empty for the rebuilt campaign until the game's own
   turn.
9. **Purses that buy offices' work.** The engine's service stage was not read (`services/market.rs`,
   `services/admission.rs`; reader C's "not read"). Task 6 may stop; if it does, business services cross into the
   country only, and the country's exports of offices' work fall to 0 until it is mended.
10. **Machines.** X4 lets owners' purses buy machines; Task 14e's netting (kept, Task 12, decision 7) leaves the
    country no machine exports, so no purse buys equipment in step 1. And imports of equipment from a trader: where
    a domestic process takes its machines from a supplier abroad through the investment supplier rather than a
    replenishment row, "the engine admits one maker of machines a process" (design section 10); not read.
11. **The hours' two passes** (Task 12, decision 12) assume that the builder's recipes do not depend on the hours a
    card carries. Asserted; if false, the builder and the recorder chase each other and the lead rules.
12. **L5 and reader C.** The hours behind a home unit in the ledger are its maker's and its inputs' and machines'
    (`RL/production.rs:76-105`), but an input from the opening's stock carries none and marks the unit unmeasured
    (`RL/model.rs:62-73`), so the full basis is reached only as play replaces the opening's stock. G2 picks.
13. **The design and its records** are not in the checkout at `c3ece121d` (`ai/decisions/` ends at ADR331; no
    `docs/superpowers/specs/2026-11-28-*`). The lead commits them before Task 1.
14. **The defines lose their twelve blocks** (Task 12, decision 8; Task 9, decision 2) because the cards replace
    them and the policy today demands exactly twelve; so the census is compiled with the cards (Task 12, decision 13)
    and its pin moves. If the lead wants the census to keep the regions, the blocks must stay as unread data.
15. **The stage 5 plan's Task 15 is not built** at `c3ece121d`; Task 14 here builds it as that plan writes it, with
    the trader changes. If it is built first by its own lane, Task 14 here amends it instead.
16. **L4 (1) beside L5: a price under pay.** `own_price` lowers the national price by the gap in wages times the
    recipe's direct hours (`opening/markets.rs:1268-1282`); pay a unit is the card's wage times the ledger's hours,
    which count inputs and machines too (`RL/production.rs:76-105`). Where the ledger's hours a unit exceed the
    direct ones enough, price is at or under pay and Task 10 refuses the card (its surplus would be below 0, Task
    4). Not counted on data. Task 1, item 5 prints price beside pay; G1 rules a variant if any card is flagged.
17. **X4's lists in step 1.** Form A of the baskets (Designed item 11) takes X4's lists less machines (netted, Task
    14e) and arms (step 3), with materials in their place. That is a correction of the approved design for step 1;
    the lead records it with its reason and tells the Director as a small amendment.
18. **The journal's words for border money.** To spare a new cash purpose, a new public treatment and a schema
    change (Task 4, Files), the split pays as `HouseholdTransfer`, `OwnershipDistribution` and `PublicTransfer`, and
    Washington's row is a `ProviderOperatingGrant` to a site. When a rebuilt period is first stored (the game's own
    turn), the money journal and the county review (`organizer_runtime/county_review.rs:87-100`) will read them
    under those names. The lead rules whether that is acceptable or a purpose is added then.
19. **Empty fields in frozen worlds (L13).** The border book and the purses' book are new fields of types with no
    `Default` (Tasks 2 and 5), so `tests/small_world/support.rs` and `tests/recurring_circuit/support.rs` each gain
    one line naming the field empty. No figure moves and every digest stays. The plan reads L13's "no literal moves"
    as allowing that line; the lead confirms.
20. **X26 on screen.** The design says the player "pays import prices" in step 1 (design line 278). No rebuilt
    period can be stored (`babylon-tick/src/material_world/register.rs:1880-1915`), so step 1 on screen is the
    tick-0 campaign only: cards, rail, posted prices. The lead may tell the Director step 1 is read-only on screen.
21. **Time of the long runs.** The only timing read: `three_periods_with_benefits_close`, three periods of the
    shipped census with all six rules, opening included, is marked "about two minutes"
    (`tests/national_household_units.rs:1999`, by the code check). At that rate one run of 400 periods (Task 18) is
    hours. Task 1 prints the seconds of a rebuilt period; the lead plans Task 18's time on that figure.
22. **The side file names the regions** (found 29 November, when the numbers were written before this plan). The
    committed `opening-custom.toml` holds demand rows of the twelve regions' places and cash rows of their pooled
    households. A traders' opening has neither, and the compiler refuses a demand row of a place it does not hold
    (`Policy`, `opening/pace.rs`) and a cash row that names no household (`UnknownCashHousehold`,
    `opening/cash.rs`). So Task 12's commit, as planned, is red in every default test that joins the committed
    side file (`Scenario::TwelveTrades`) until Task 13 records it again. Task 12's own run (b),
    `record_card_hours`, joins the committed side file too (decision 11), so it is refused before any pin moves;
    and a household of the traders' opening with no cash row is refused as `MissingCash`. Two ways are named and
    neither is ruled:
    Task 12 records the side file again in its own commit, after its numbers; or the tests' joins drop the
    regions' rows until Task 13. The lead rules before Task 12 is handed out, and a reader checks the ruling
    against the code.

## Ruled by the lead on 28 November, after the one check

Where a task's text and this section differ, this section binds. The Director's steer of the same afternoon stands
over all of it: "the goal is an entertaining game based on Marxist economic theory that's a political grand strategy
game with an economics component". Step 1 is plumbing for the cast that acts in steps 2 to 4; it gets the smallest
build that keeps the world calm and lets the cast be seen.

1. **The count.** Twenty-three states and the European Union are twenty-four cards; with five rests, twenty-nine
   traders. The design and ADR334 said "twenty-four states and the EU": the lead's count, corrected in both.
2. **The screen is cut to the least that shows the cast.** Task 15 stands (a campaign of the rebuilt opening at tick
   0). Task 16 adds NO Archive subject kind, no migration, no contract change and no decision record: it builds one
   reader of the cards from the stored foundation (the captured policy's cards, the compiled border book, the world
   reference) that returns, for each trader, the figures the dossier lists. Task 17 lists the traders on the rail
   and opens a plain card panel fed by that reader; the command `dossier show trader <key>` and the scripted action
   stand, named for the panel. A trader's page in the in-game wiki is owed to the wiki's own lane once its page model
   is on this branch, and will read the same reader. Group E's text is written again before its run.
3. **Israel's word is ruled, not derived.** "Franchise of the United States" stands on Israel's card because the
   Director ruled it (ADR334 V3). No test asserts that Washington's row exceeds what the country pays Israel. The
   reading "paid mostly by a patron" is for any OTHER state, shown only when its books bear it out, which needs
   patrons' rows that steps 2 and 3 bring. Gate G6 is then only the row's figure and its source.
4. **Washington's row.** $3.8 thousand million a year, the figure of the ten-year memorandum signed in 2016 ($38
   thousand million over ten years), paid in thirteenths a period and floored to the micro. Designed, with that
   record on the card. Paid from the national fund, since the rebuilt opening has no federal account.
5. **The embargo (G5).** The five open at 0 with the country. Their 2024 trade is counted in their gateway's rest.
6. **Baskets: form A,** less machines and arms, with materials in their place. No trader buys machines in step 1;
   that waits for the machines' orders design. Told to the Director as a small amendment of X4 for step 1.
7. **Hours (G2).** The ledger's own count, never direct hours alone. The period it is read after is ruled at the gate.
8. **One line naming a new field empty is allowed** in the frozen support files (open point 19). No figure moves.
9. **The journal's words for border money stand for step 1** (open point 18). A purpose of its own is ruled when a
   rebuilt period is first stored.
10. **The what-if of X22 waits for step 2,** with the ranking.
11. **The recorder (Task 13)** runs as the shared custom plan stands after its mends of 29 November, ruled there:
    the recorder did not rest in twelve rounds on 28 November, and the counts that followed found that the opening
    was not a going period. G4 already asks the same of the purses here: each opens with one period's receipts.
12. **The long runs (Task 18).** Four hundred periods are run once, for the one set the yardsticks are judged on.
    The other sets are reported at 34. The lead plans the time from Task 1's seconds.
13. **Told to the Director with this plan:** step 1 is read-only on screen (tick 0: the cast, the rail, posted
    prices); the border's stored columns and the trade audit come with the game's own turn; the table of Designed
    figures; that with the memorandum's figure Washington's row is far below what the country pays Israel for goods.

## The rules and proofs, task by task

- **X1 (cast; Amendment AN).** 24 cards and 5 rests, none rolls. Tasks 10, 11, 12. Proved by
  `every_cast_identity_lies_in_its_gateway`; `the_traders_open_at_the_gateways`.
- **X2 (rest without dice).** A rest spends all it received. Tasks 5, 10. Proved by
  `a_purse_never_orders_more_than_it_received`; `a_calm_world_with_a_trader_stays_still`.
- **X3 (a card, exact stocks).** The border book, the cards file. Tasks 2, 9, 11. Proved by
  `a_border_book_writes_its_tail`; `every_trader_s_book_opens_balanced`.
- **X4 (four purses; three in step 1).** Split and spending. Tasks 4, 5. Proved by `a_trader_s_takings_leave_it_whole`;
  `a_purse_that_received_nothing_orders_nothing`.
- **X5 (hours given and got back).** Counted and printed. Task 13. Proved by
  `the_rebuilt_opening_closes_its_first_periods` print (border points).
- **X6 (who holds a state).** A fact on the card. Tasks 9, 16. Proved by the policy's field test; the dossier's page
  test.
- **X8 (core read from the books).** Sums on the dossier. Tasks 11, 16. Proved by
  `japan_s_claim_pays_japan_s_owners_purse`; the dossier's sums test.
- **X9 (patron's row).** A `ProviderOperatingGrant` from the fund to Israel's government purse; the ruled word on
  its dossier. Tasks 4, 11, 16. Proved by `a_patron_grant_reaches_a_purse`; Israel's page test.
- **X10 (shape B; twelve gateways).** Inflow, outflow, receipts. Tasks 3, 10. Proved by
  `the_inflow_meets_what_is_ordered`; `border_stock_keeps_the_net_assets_identity`.
- **X11 (what crosses; hours never measured).** Six products; hours flagged. Tasks 6, 7, 8. Proved by
  `an_import_carries_its_card_s_hours_never_measured`; `an_import_carries_hours_never_measured`.
- **X12 (the engine sets the price).** The card's price, the short market. Tasks 8, 10. Proved by
  `a_trader_s_price_is_its_card_s`; `a_short_market_at_the_border_follows_the_engine_s_price`.
- **X13 (2024 trade; balanced books; rows).** Shares, rows both ways. Tasks 11, 12. Proved by
  `a_card_s_share_is_its_two_way_trade`; `an_embargoed_card_opens_on_its_rows`.
- **X14 (claims abroad as shares).** Canada's share; Japan's claim. Task 11. Proved by
  `japan_s_claim_pays_japan_s_owners_purse`.
- **X15 (a book counts people).** People on the card. Tasks 9, 16. Proved by the dossier's page test.
- **X16 (dependencies simulated).** The twenty-six tests split. Task 10. Proved by `the_dependencies_open_as_today`.
- **X17 (shipped bytes).** Every task. Tasks 2 to 17. Proved by `binary(shipped_world_bytes)`.
- **X24 (Wiki and rail; countable only).** Dossier, rail. Tasks 16, 17. Proved by the page test (no `%`, no "per
  hour"); the rail's roster test.
- **X26 (step 1 on screen).** Cards, rail, import prices posted. Tasks 15, 17. Proved by the lead's scripted look.
- **L12 money exact.** Small world, country. Tasks 8, 13. Proved by `money_is_exact_with_a_trader`; the money total of
  every period.
- **L12 calm stays still.** Small world; 400 periods. Tasks 8, 18. Proved by `a_calm_world_with_a_trader_stays_still`;
  the 400-period records.
- **L12 received nothing, orders nothing.** Small world. Task 8. Proved by
  `a_trader_that_received_nothing_orders_nothing`.
- **Day one at rest.** Country. Task 13. Proved by `the_rebuilt_opening_closes_its_first_periods` and its bands.
- **The opening's own report.** Country. Task 14. Proved by balance three; `every_trader_s_book_opens_balanced`.

## Left by the check

- Task 1: the probe's control of `own_price` at `$2.264` lies past `opening/markets.rs:2005`; its result was not read.
- Task 13: X5's hours given and got back and X8's readings are printed in a test only, never shown in step 1.
- Section 10's "first of all, the probe of the what-if" is deferred to step 2 with the ranking; the lead confirms.
- Task 14 builds the stage 5 plan's Task 15, which ADR333's amends do not name (they name its Tasks 16 to 18); kept
  as the support of Task 18.
- Task 16 grants every trader page as known. The in-game wiki ruling of 28 November ("known-only in play, full view
  in observer mode") was not read by either check and may bear on it.
- Task 6: the engine's service stage (`services/market.rs`, `services/admission.rs`) is still unread (open point 9).
