# Mechanization on Reinvestment (PER-388) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or
> superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax.

**Goal:** When a business reinvests realized surplus, it may take one step along a mechanization range for its
process. A step cuts labour hours per batch by d and, at the business's prices of that moment, what a unit costs
by g; its industry opens each next step by building machines. There is no capital tech tree. The switch is off
by default; with it off every byte is the same.

**Ruling.** The Director dropped the capital tech tree on 2026-12-05 ("yes! lets do it") and chose (card,
23:34Z) "Small steps, opening near the edge": each step cuts hours per unit 10%; the first step pays once wages
rise about 10% against machine prices from each industry's opening; hours can fall to a quarter of the opening.
Thread calls (Director told, may overrule): the whole process steps (no vintages) and must buy the extra
machines first; steps only go forward. Parameters are captured catalog content (`Designed`). The switch is not
added to `adjust_market_clearing` (the best stack).

**Ruling (2026-12-06, the Director's economy delegation): cheaper steps, paced by building.** Measured: wages
fall against machine prices on the tick, so steps fixed at the opening (labour-saving, capital-using, paying only
after a wage rise) never paid; no business stepped in 52 periods. Following Capital (competition and extra
surplus value drive firms to cheaper methods whatever wages do), each step now cuts unit cost at today's prices,
its machine intensity worked out from the business's own wage and machine price when it decides; and an
industry's next step opens only after it has built enough machines. This replaces the opening derivation of e
and the first-step rise.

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

Notation: d = `hours_cut_bps`, g = `cost_cut_bps` (0 < g < d < 10,000), both over 10,000. Step k runs from 0 to
`max_steps`. A step's machine factor f = (1−e)/(1−d) is the batches a machine runs after it over those before.

1. **Hours factor, derived from k:** hf_0 = 10^9 ppb, hf_k = floor(hf_{k-1} × (10000−d) / 10000);
   h_k = max(1, floor(h_0 × hf_k / 10^9)), h_0 the catalog's `LaborCoefficient.quantity_per_batch`.
2. **Machine factor, stored.** Each `ProcessTechnique` row stores the cumulative machine factor mf (ppb, u64) of
   the step it stands at (10^9 at step 0) and, while a step is pending, `pending_machine_factor_ppb`. Every reader
   of a machine's rate (`technique::rate`, `aim`, `process_capacities`, `rescale`, the recorded-labour fold, the
   tick, the persistence projections) reads the stored factor.
3. **Capacity, shares, units, service** as before, at the stored factor: cohort c contributes
   x_c = min(units_c × B0 × mf, remaining_c × 10^9) in u128; capacity floor(Σ x_c / 10^9); shares by the running
   sum; units_for(b) = ceil(b × 10^9 / (B0 × mf)); a new machine's service S = max(1, floor(S0 × mf / 10^9)).
4. **The step's factor, at today's prices.** With w the site's wage of an hour of the process's labour
   (`recurring::spare_money::wages`) and p the machine price the decision reckons at (`Evidence::reckoning_price`),
   a batch at the step it stands at costs L + W, L = w × h_k, W = p / (S0 × mf / 10^9) (materials cancel). The next
   cumulative factor m is the largest with w × h_{k+1} + p / (S0 × m / 10^9) ≥ (1−g)(L + W):
   `m = floor(10^4 × p × 10^9 × mf / A)`, `A = w × S0 × mf × ((10^4−g) × h_k − 10^4 × h_{k+1}) + (10^4−g) × p × 10^9`,
   in i128 (`technique::next_machine_factor`). Rounding down makes the step cut the cost by at most g; one ppb more
   would cut it by more than g. With h_{k+1} = (1−d) h_k exactly this is f = W / ((d−g) L + (1−g) W): low wages
   give a mild step (f near or above 1, few extra machines), high wages a heavy one. No step where w ≤ 0, no
   price, A ≤ 0, m = 0 (e ≥ 1), m × (10^4−d) ≥ 10^4 × mf (e ≤ 0), or on overflow of i128 or u64.
5. **The profit test stays:** `step_pays` with the derived services S_k (at mf) and S_{k+1} (at m):
   w × (h_k − h_{k+1}) × S_k × S_{k+1} > p × (S_k − S_{k+1}).
6. **When a step is considered.** All must hold: the switch; the process has a range, is not pending and is below
   `max_steps`; k < its industry's `open_steps` (rule 8); a factor exists (rule 4) and the step pays (rule 5); the
   site's surplus left pays the extra machines, max(0, units_for(planned, at m) − installed units with service
   left), before `rise` spends the rest. Any business with surplus may mechanize; the full-capacity gate applies to
   `rise` alone; the rule does not require `equipment_from_realized_surplus`.
7. **Timing: pending, then taking effect.** The decision writes `pending = true` and the pending factor m. While
   pending, the purchase target, `plan_needs` and the installation target aim at m. At the start of
   `equipment::invest` in each later close, a pending step takes effect when the process's installed cohorts with
   service left, rescaled to m, run its standing plan: the step becomes k+1, mf becomes m, the pending mark and
   factor clear, and each cohort's remaining service becomes max(1, floor(remaining × m / mf)). One step a period,
   forward only.
8. **Paced by building.** An industry is the `EquipmentDefinition` a process is bound to (one per trade under
   schema 8). Sparse state rows `IndustryFrontier { definition_id, open_steps: u16, built_since_open: u64 }`.
   Every unit that finishes installation in the industry (new or replacement; `equipment/installation.rs`, where
   `finish_project` installs a cohort) adds to `built_since_open`. At the end of installation each close, an
   industry whose count reaches ceil(`unlock_share_bps` × `opening_units` / 10^4) (at least 1) and whose
   `open_steps` is below the most `max_steps` of its processes' ranges opens one step (at most one a close) and
   keeps the excess. The opening has `open_steps = 0` everywhere (no period-1 cascade).
9. **Displaced labour** leaves through the existing path: the next plan asks `batches × h_{k+1}` hours and
   staffing moves `employed − target` to the reserve.

## Storage, versions and ceremony

**Catalog.** `MarketClearingPolicy` gains `mechanize_on_reinvest: bool`,
`mechanization: Vec<MechanizationRange { process_id, hours_cut_bps: u16, cost_cut_bps: u16, max_steps: u16 }>`
(by process) and `mechanization_industries: Vec<MechanizationIndustry { definition_id, opening_units: u64,
unlock_share_bps: u16 }>` (by definition). A policy with the switch writes catalog version **40**, after every flag
version (36 to 39; 37 and 39 are PER-395's, 38 PER-393's), and the ranges then the industries as a tail at the
very end of the catalog bytes. Validation refuses: ranges or industries without the switch; a range for a process
with no equipment binding or whose definition has no industry row; duplicate or unsorted rows; d of 0 or
≥ 10,000; g of 0 or ≥ d; `max_steps` of 0 or > 64; an industry of a definition not in the catalog, with
`opening_units` 0, or `unlock_share_bps` outside 1..=10,000.

**State.** `EquipmentPosition` gains `techniques: Vec<ProcessTechnique { process_id, step: u16, pending: bool,
machine_factor_ppb: u64, pending_machine_factor_ppb: u64 }>` and `frontiers: Vec<IndustryFrontier>`, both
sparse. Encoded after `accounting` at the end of the state frame when either is not empty (techniques, then
frontiers); a bit in `state_version` gives **29**–**34** for 22, 24–28. Both empty writes today's version and
bytes. Validation refuses: rows when the switch is off; step > `max_steps`; step 0 not pending; pending at
`max_steps`; a factor of 0, or other than 10^9 at step 0; a pending factor without pending or none with it; a
step (or pending step) past its industry's `open_steps`; a frontier without an industry row or open past its
ranges' `max_steps`; unsorted rows. This PR is unreleased: the row encoding changed in place.

**Persistence storage.** `state_storage/schema.rs`: after `accounting`, `if techniques { rows(77); rows(78) }`.
`layout.rs` row 77: width 51 (process 32, step u16, pending u8, factor u64, pending factor u64), field
`(0, Identity(K::Process))`; row 78 (`FRONTIERS`, the highest stored section): width 42 (definition 32, open
steps u16, built u64), field `(0, Identity(K::EquipmentDefinition))`. Existing stored bytes unchanged; nothing
under `tests/baselines/` changes, so no baseline ceremony. Contract text and `MATERIAL_CIRCUIT_SOURCE_SHA256`
change with the code.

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
cost_cut_bps = 200
unlock_share_bps = 1000
floor_hours_bps = 2500
```

**Opening** (`opening/mechanization.rs`, ruling of 2026-12-06): writes only the ranges and the industries. Each
business (equipment binding) of a private trade whose recipe asks labour gets a range {d, g, `max_steps`},
`max_steps` the largest k with hf_k ≥ `floor_hours_bps` × 10^5 (13 at d = 1000). Each industry of a ranged process
gets a row with `opening_units` = the units of every installed opening cohort of every process bound to its
definition and `unlock_share_bps`; a range whose industry holds no machine at the opening is left out. Nothing of
a step's machines is derived at the opening. Admission bounds: d and floor in 1..=9999, g in 1..d, unlock share
in 1..=10000.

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
2. **Catalog switch and ranges (version 39, now 40 after PER-395's 39).** RED: `the_mechanization_version_follows_thirty_six_and_its_ranges_end_the_bytes`,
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
   **As built (superseded by the cheaper-steps rule of 2026-12-06 above: the opening no longer derives e).**
   `NationalGamePolicy.mechanization: Option<GameMechanization>` is `Some` exactly when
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
