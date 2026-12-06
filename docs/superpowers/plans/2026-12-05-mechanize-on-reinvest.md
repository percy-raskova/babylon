# Mechanization on Reinvestment (PER-388) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax.

**Goal:** When a business reinvests realized surplus, it may take one step along a mechanization range for its
process. A step cuts labour hours per batch by d and workers per machine by e. There is no capital tech tree.
The switch is off by default; with it off every byte is the same.

**Ruling.** The Director dropped the capital tech tree on 2026-12-05 ("yes! lets do it") and chose (card,
23:34Z) "Small steps, opening near the edge": each step cuts hours per unit 10%; the first step pays once wages
rise about 10% against machine prices from each industry's opening; hours can fall to a quarter of the opening.
Thread calls (Director told, may overrule): the whole process steps (no vintages) and must buy the extra
machines first; steps only go forward. Parameters are captured catalog content (`Designed`; derived at the
national opening). The switch is not added to `adjust_market_clearing` (the best stack).

**Branch.** `claude/project-thread-7naejr` from `dev`.

**Crates:** `babylon-material-circuit`, `babylon-recorded-labor`, `babylon-tick`, `babylon-persistence`.
Contracts: `contracts/material_circuit_v4.yaml`.

## Why

Widening (more machines with the same recipe) keeps c/v flat; the profit-rate readout (PER-394, PR #1154)
measures c/v flat and r rising on the repair stack. The rise in composition comes from deepening: each worker
sets more means of production in motion because labour per unit falls (Capital I ch. 25, III ch. 13). This rule
lets the recipe change, chosen by each business for its own profit, so the composition and the rate of profit
move as a result, never by imposition.

## The rule

Notation: d = `hours_cut_bps`, e = `workers_per_machine_cut_bps`, both over 10,000. Step k runs from 0 to
`max_steps`. A step's machine factor f = (1-e)/(1-d).

1. **Factors, in parts per billion (ppb), applied one step at a time and rounded down.**
   - Hours factor: hf_0 = 10^9, hf_k = floor(hf_{k-1} × (10000-d) / 10000).
   - Machine factor: mf_0 = 10^9, mf_k = floor(mf_{k-1} × (10000-e) / (10000-d)).
   - Recomputed from k each time; neither is stored. Validation caps `max_steps` at 64.
2. **Hours per batch:** h_k = max(1, floor(h_0 × hf_k / 10^9)), h_0 the catalog's
   `LaborCoefficient.quantity_per_batch`.
3. **Machine capacity is rounded once per process, not per machine.**
   - Cohort c contributes x_c = min(units_c × B0 × mf_k, remaining_c × 10^9), in u128.
   - Process capacity is floor(Σ x_c / 10^9).
   - Cohort c's share is cum_c − cum_{c−1}, cum_c = floor(Σ_{j≤c} x_j / 10^9), in canonical cohort order.
     Production's allocation of wear among cohorts uses the same shares.
   - At k = 0 this equals Σ min(units × B0, remaining) exactly.
   - Why: the rebuilt opening gives capital goods B0 = 1; rounding each machine down would make a stepped
     machine run 0 batches.
4. **Machines a plan needs:** units_for(b, k) = ceil(b × 10^9 / (B0 × mf_k)). At k = 0 this is `b.div_ceil(B0)`.
5. **Service per new machine:** S_k = max(1, floor(S0 × mf_k / 10^9)). A machine's life in periods is
   unchanged; so wear per batch rises with a step (otherwise a step would always pay).
6. **Existing cohorts at the step:** remaining_service_batches becomes floor(remaining × mf_{k+1} / mf_k), at the
   close where the step takes effect. Carrying values are not touched.
7. **When the step pays.** w = the site's wage per hour for the process's labour unit
   (`recurring::spare_money::wages`), p = the machine price the decision reckons at
   (`Evidence::reckoning_price`). The step from k to k+1 pays when w×h_{k+1} + p/S_{k+1} < w×h_k + p/S_k,
   tested without division: w × (h_k − h_{k+1}) × S_k × S_{k+1} > p × (S_k − S_{k+1}), in i128. Materials
   cancel. If w ≤ 0 or no price, no step.
8. **When a step is considered.** All must hold: the policy sets the switch; the process is not pending and is
   below `max_steps`; the step pays (rule 7); the site's surplus covers the extra machines: extra =
   max(0, units_for(planned, k+1) − installed), installed the units of the process's cohorts with service left
   (the machines it already holds that run the plan at the next step are not bought again), cost = extra × p ≤ the
   site's surplus left (the `Evidence.surplus` entry that `rise` draws on, from `costs.period_surplus`). The step
   is paid first; `rise` then spends what remains.
   **Ruling (2026-12-06, Director's economy delegation):** any business with surplus may mechanize, not only one
   at its bound that sold its output; the full-capacity gate (`at_its_bound_and_sold`) applies to `rise` alone.
   `Evidence::mechanize` runs in every purchase `decision`, one per investment policy, before `rise` and outside
   any bound branch, so every process with machines, a policy and a range is considered each close. A business
   whose idle machines run the plan at the next step steps at no machine cost, so after a step takes effect its
   idle fleet can carry the next step pending in the same close.
   **Decided (lead):** the rule does not require `equipment_from_realized_surplus`. Mechanizing is its own
   reinvestment act out of realized surplus and must work on the adjusted stack, where that flag is off.
9. **Timing: pending, then taking effect.** The decision writes `pending = true` and does not change the step.
   While pending, the purchase target, `plan_needs` and the installation target aim at units_for(planned, k+1).
   At the start of `equipment::invest` in each later close, before any decision, the pending step takes effect
   when the process's installed cohorts (remaining > 0), at step k+1, run at least its standing planned
   batches: step becomes k+1, pending clears, cohorts are rescaled (rule 6). So at most one step per period, and
   output does not fall at the step. A pending step whose machines never arrive stays pending (measured in
   Task 10).
10. **Displaced labour** leaves through the existing path: next period's plan asks `batches × h_{k+1}` hours
    (`production::derive_shared_labor_requests`, called at `transition/state.rs:687`), then
    `staffing/transition.rs::advance_pool` moves `employed − target` to the reserve
    (`StaffingReceipt.separations`); under `SeekingInPlace`, `staffing/place.rs::staff_places`. No new code for
    the release.

## Storage, versions and ceremony

**Catalog.** `MarketClearingPolicy` gains `mechanize_on_reinvest: bool` and
`mechanization: Vec<MechanizationRange { process_id, hours_cut_bps: u16, workers_per_machine_cut_bps: u16,
max_steps: u16 }>`, sorted by process. A policy with the flag set writes version **39** after 36 (37 and 38 are held by PER-395 and PER-393)
(`AHEAD_CATALOG_SCHEMA_VERSION`); versions 29 and 31 stay unused. The ranges are a tail at the very end of the
catalog bytes (not in `flag_versions`, whose test assumes no tail). Validation refuses: ranges without the flag;
a range for a process with no equipment binding; duplicate or unsorted ranges; d or e of 0 or ≥ 10,000;
`max_steps` of 0 or > 64.

**State.** `EquipmentPosition` gains `techniques: Vec<ProcessTechnique { process_id, step: u16, pending: bool
}>`, sparse (only step > 0 or pending). Encoded after `accounting` at the end of the state frame only when not
empty; a new bit in `state_version` adds **29** (base), **30** (lifecycle), **31** (public programs), **32**
(both), following 24–26. An empty list writes today's version and bytes. Validation refuses rows when the
catalog flag is off; step > `max_steps`; step 0 not pending; pending at `max_steps`; unsorted rows.

**Persistence storage.** `state_storage/schema.rs::versions` returns three booleans; after `accounting`,
`if techniques { self.rows(77)? }`. `layout.rs` row 77: width 35 (process 32, step u16, pending u8), max
`MAX_MATERIAL_CIRCUIT_ROWS`, field `(0, Identity(K::Process))`. `register.rs:667`: highest stored section id
from `tail::SECTION` (75) to a named 77 (76 is held by PER-393). Existing stored bytes unchanged; no database CHECK change; nothing
under `tests/baselines/` changes, so no baseline ceremony. Contract files and `MATERIAL_CIRCUIT_SOURCE_SHA256`
change in the same commit as the code.

**No receipt change.** The step is read from the states before and after a close.

**Scenario.** The national game captures `defines.toml`, `opening-custom.toml` and `game.toml` byte for byte
(`economic_catalog/preset.rs::national_game_catalog_input`). **Decided (lead):** parameters go in a new side
file `content/scenarios/national-rebuilt/mechanization.toml`, appended only by the experiment, so the shipped
capture digest does not move. `RawEconomyAdjustment` gains `mechanize_on_reinvest: Option<bool>`, absent in the
shipped `game.toml`. Admission refuses the switch without the table and the table without the switch.

```toml
[mechanization]
evidence_class = "Designed"
hours_cut_bps = 1000
first_step_rise_bps = 1000
floor_hours_bps = 2500
```

**Opening derivation** (`opening/mechanization.rs`), per business (equipment binding) of a private trade.
**Ruling (2026-12-06):** each business's first step is set from its own opening, not its trade's national
average. r0 = (its recipe's `labor.hours_per_batch` × the wage its `opening.employment` terms pay for that labour
unit at its site) / its wear per batch; the wear is ceil(p / its definition's `service_batches_per_unit`), p the
price `Evidence::reckoning_price` reads at period 0: the cheapest opening offer of a maker it has a supplier route
to (not itself) where `equipment_from_any_maker`, else the offer of its `InvestmentPolicy.supplier_site_id`. Every
wage term of a site carries its one wage at the opening, so the mean `recurring::spare_money::wages` reads is that
wage. A business with no wage term (working owners and unpaid family only) or no machine price gets no range: it
could not reckon a step. R = r0 × (10000 + rise) / 10000; e = d(1+R)/(1+Rd) rounded up in bps so the first
step never pays below a 10% rise; `max_steps` = largest k with hf_k ≥ `floor_hours_bps` × 10^5 (13 at d = 1000).
Each later step needs the wage-to-machine ratio 1/(1−e) higher.

## Readers that must read the stepped value

Labour (via `technique::labour(catalog, state, process)` or `technique::labour_rows` → `Cow`, borrowed when no
steps): material-circuit `production.rs` (279, 625, 785), `valuation/close.rs:162`, `services/market.rs:264`,
`clearing/limit.rs:218,844`, `custom/reach.rs:47`, `recurring/sizing.rs:106,200`,
`recurring/spare_money.rs:220`, `adjustment/bound.rs:189`, `adjustment/restart.rs:328`,
`adjustment/restart_wages.rs:116`, `equipment/need.rs:126`; recorded-labor `production.rs:70` (from
`view.before`); tick `material_world/register.rs:1556`; persistence `production_projection/labor/projection.rs:250`,
`causes.rs:158`, `maintenance.rs:243`, `sites.rs:52`. Units-only readers (settlement, model, transition/state
1177, household_time, catalog validation, wire, tick bindings, compile) stay.

Machine rate (via `technique::MachineRate`: `capacity`, `shares`, `units_for`, `service_per_unit`; `aim` counts a
pending step): `capacity.rs:218`, `equipment/lookup.rs:68`, `valuation/equipment.rs:30`, `equipment/surplus.rs:125`,
`equipment/choice.rs:58` (aim), `equipment/investment.rs:259,369,418,424`, `equipment/ahead.rs`,
`equipment/installation.rs:258` and its `decision` (aim); recorded-labor `auxiliary/assets.rs:231`; persistence
`production_projection/equipment/{wear.rs:34, installation.rs:135, decisions.rs:58-62, facts.rs}`. Opening,
validation and wire readers stay at step 0.

## Global constraints

- One cargo process at a time, from `/home/claude/babylon/rust`.
- No pinned value or golden of an existing test changes, and no assertion is loosened.
- Quantities `u64`, money `i128` millionths; checked arithmetic, overflow refused
  (`MaterialCircuitError::Arithmetic`).
- Switch off: same catalog digests, state bytes, receipt bytes, world hashes and capture digests.
- Commit per task with `type(scope): description`, `Part of PER-388`, and the session's co-author trailer.

## Tasks

1. **`technique.rs`, pure arithmetic.** RED tests: `step_zero_is_the_catalog_exactly`,
   `factors_step_down_and_round_down`, `the_hours_floor_of_a_quarter_allows_thirteen_tenth_steps`,
   `cohort_shares_sum_to_the_process_capacity`, `one_machine_of_one_batch_keeps_its_share_across_cohorts`,
   `units_for_is_the_least_fleet_that_runs_the_plan`, `rescale_keeps_a_machine_s_life_in_periods`,
   `the_step_pays_only_when_the_next_unit_cost_is_lower`. Implement `MechanizationRange`, `hours_factor`,
   `machine_factor`, `hours`, `MachineRate`, `shares`, `units_for`, `service_per_unit`, `rescale`, `step_pays`.
2. **Catalog switch and ranges (version 39).** RED: `the_mechanization_version_follows_thirty_six_and_its_ranges_end_the_bytes`,
   `ranges_without_the_switch_are_refused`, `a_range_for_a_process_without_machines_is_refused`,
   `a_range_outside_its_bounds_is_refused`. Every hand-built policy sets `false` and `vec![]` (incl.
   `babylon-circuit-worlds/src/doubled/catalog.rs`). Contract and digest.
3. **Sparse state rows, versions 29–32, storage section 77.** RED: `a_state_without_techniques_writes_todays_version_and_bytes`,
   `each_technique_version_round_trips`, `technique_rows_under_a_catalog_without_the_switch_are_refused`,
   `a_step_zero_row_that_is_not_pending_is_noncanonical`; persistence
   `a_state_with_techniques_is_stored_and_restored`.
4. **Route the labour readers** in material-circuit. RED: `a_stepped_process_asks_fewer_hours_per_batch`,
   `a_stepped_batch_books_the_wages_of_its_hours`, `the_need_counts_stepped_hours`.
5. **Route the machine-rate readers** in material-circuit. RED: `a_stepped_fleet_runs_fewer_batches`,
   `wear_follows_the_cohort_shares`, `a_new_cohort_gets_the_stepped_service`,
   `a_pending_step_aims_the_installation_at_the_new_rate`.
6. **The decision and the step taking effect** (`equipment/mechanize.rs`: `asked_for`, `take_effect` first in
   `invest`, `consider` before `evidence.rise`; `Evidence::surplus_left` shared). RED in
   `tests/equipment_orders/mechanize.rs`: `a_business_at_its_bound_with_surplus_records_a_pending_step`,
   `no_step_when_the_next_unit_cost_is_not_lower`, `no_step_when_the_surplus_does_not_pay_the_extra_machines`,
   `the_step_takes_effect_once_the_fleet_runs_the_plan_and_output_does_not_fall`,
   `cohorts_service_is_rescaled_at_the_step`, `one_step_a_period_and_never_past_max_steps`,
   `the_step_releases_workers_to_the_reserve`, `the_step_is_paid_before_rise_from_one_surplus`,
   `without_the_switch_every_byte_is_the_same`.
7. **Recorded labour.** RED: `a_stepped_process_records_fewer_direct_hours_per_batch`,
   `a_step_remeasures_cohorts_and_keeps_their_hours`, `the_fold_conserves_hours_across_a_step`. A stage after
   `maintenance_and_installation` in `fold.rs::fold_period` takes each cohort node of a stepped process and
   credits it back at the rescaled quantity with the same basis (`Frame::take`, `Frame::credit`).
8. **Tick and persistence projections.** RED: `a_mechanized_period_projects`, `organizer_facts_count_stepped_hours`.
   `facts.rs` rescales tracked cohorts of a process whose step changed before comparing with `closing`.
9. **National opening and admission.** RED: `mechanization_is_admitted_only_with_the_switch`,
   `the_first_step_pays_only_above_a_tenth_rise`, `max_steps_holds_hours_at_a_quarter`,
   `the_national_game_captures_todays_bytes`. Ranges written only under the switch.
   **As built.** `NationalGamePolicy.mechanization: Option<GameMechanization>` is `Some` exactly when
   `[economy_adjustment] mechanize_on_reinvest = true` and the `[mechanization]` table are both written
   (`Profile("mechanization")` otherwise; `Evidence` for a table not `Designed`; cut and floor in 1..=9999).
   The ranges are written in `opening/build.rs` right after `markets::wire`, by `opening/mechanization.rs::wire`,
   not where `adjust_market_clearing` is applied (`templates::market_clearing`, in `Builder::new`): the wages,
   prices and machines they are derived from do not exist yet there. Every process with an equipment binding of a
   private trade (one with a margin) gets a range from its own business's opening (ruling of 2026-12-06, above);
   a business whose batch has no labour or no wear, with no wage or no machine price, whose cut would reach
   10,000, or whose floor allows no step gets none. On the shipped rebuilt country this gives 6,350 ranges (337
   businesses pay no wage, 18 have no maker's price; under the trade-wide rule it was 6,705), `max_steps` 13,
   cuts e from 1,246 to 9,692 bps. `no_mechanized_business_finds_its_first_step_paying_at_the_opening` reads the
   captured opening independently and finds none of the 6,350 paying at period 0 (under the trade-wide rule
   3,796 of 6,705 paid and 39 had no price).
   **How an experiment turns it on.** The game's captured input never reads `mechanization.toml`, so its
   defines bytes stay sha256 `9ced8d6e…73d9d` (pinned by `the_national_game_captures_todays_bytes`).
   `economic_catalog::national_mechanized_game_catalog_input()` returns the experiment's input: the game's
   `NationalGamePolicy` bytes (defines, `opening-custom.toml`, `game.toml`, a line apart) followed by
   `mechanize_on_reinvest = true\n\n` (a key of `game.toml`'s last table, `[economy_adjustment]`) and the bytes
   of `content/scenarios/national-rebuilt/mechanization.toml`; every other source is the game's. Task 10's
   `PROFIT_MECHANIZE=1` captures that input in place of `national_game_catalog_input()`. The policy's
   `source_digest` changes with the bytes; the grain identity does not, since the rebuilt country's
   `[companies]` names its inherited digest.
10. **Measurement, 52 periods, switch on vs off,** on `babylon-persistence/tests/national_profit_rate.rs` from
    PR #1154 (merge its branch locally, never push it here unless #1154 has merged). `PROFIT_MECHANIZE=1` appends
    the switch and `mechanization.toml`. Report c/v, s/v, r, people at work, processes stepped and pending,
    separations, money constant, no period refused. Run as tracked background tasks.
11. **Checks:** `cargo fmt --all -- --check`, clippy for the four crates, `bsl-lint` with no `E-SENTINEL`,
    conformance and replay contracts of the touched crates.
