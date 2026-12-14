# City PD on recorded model odds (PER-398, Amendment AN)

Ruled by percy, 2026-12-14: wire City PD's visit choice through the decision model now, behind an off
switch; merge only after percy has played it. GPU build wanted, with a player-facing CPU/GPU choice
(the settings menu is built in another thread and reads the setting this plan exposes).

Design law: `docs/superpowers/specs/2026-11-27-dice-for-actors-design.md` (A1 to A9), ADR329.
Bench evidence: PR #1237 body; `/media/user/dev-ssd/babylon-bench/d1-gguf/`.

## Shape

1. **Switch = a player setting, changeable any time** (percy, 2026-12-14, card on the settings
   thread PER-414). `$XDG_CONFIG_HOME/babylon/settings.toml`, `[decision_model] enabled`, `device`.
   The setting is read when the host asks between periods; what it decided is recorded per period
   (a row with source model, or no row = rotation), so a replay is exact whatever the setting is
   later. `CityPdConfig` does not change; with the setting off a campaign reproduces dev byte for
   byte.
2. **Ask between periods, outside the tick (A6).** After period N commits, the runtime host builds
   City PD's sheet from City PD's own register (its cases, its last visits, its cash, its file of
   public contacts) and asks the loopback server. The answer, or the fallback when the lane is off,
   missing or fails, is stored as a recorded input row `babylon_state.actor_odds_v1`
   (campaign, actor, source period N, `RecordedOdds` bytes, source = model | fallback, sha256), the
   same pattern as `organizer_command_v1`.
3. **Roll in N+1 (A5, "a period slower").** `decide_city_pd` at period N+1 with `RecordedOdds`
   takes the row for source period N: masses -> `allocate_tickets` -> one keyed draw
   (`KernelRng::for_carrier(session, seed, period, "city-pd-visit-roll", actor)`, as the detention
   length draw) -> the selected act. `wait` is a real outcome (`CityPdDecision::Waited`). The visit
   resolves in N+2. The decision receipt records the masses, pin digest, sheet digest, draw and
   selected act; replay reads the row and never asks again.
4. **Menu (A1)** = open cases City PD can afford, in a fixed order (case acquisition order, then
   case id), plus wait. Bench: menu order moves odds ~10 points, so the order is part of the form.
5. **Sheet (A2)** = `babylon-decision` City PD form v2 (sentences computed by the game). Fog: only
   City PD's own register. The form version is part of the pin.
6. **Model lane** (`babylon-decision::lane`): start/stop the pinned `llama-server` on loopback, CPU
   or GPU (`-ngl 99` with the Vulkan build), from `DecisionSettings::load()` (env
   `BABYLON_DECISION_DEVICE` > file > default cpu/off). A device change restarts the server at the
   next ask. GPU unavailable -> CPU, reported in `LaneStatus` (`$XDG_STATE_HOME/babylon/
   decision-lane-status.json`) for the settings row. The pins live in one place.

## Ceremony

`CityPdDecision` and `CityPdDecisionReceipt` are persisted, and a new table is
added: this needs the save-format ceremony (census of the four role captures, all live focuses).
Run when the machine is free, after the code is green. Rotation campaigns must reproduce their
existing hashes (no fixture blessing for them).

## Done when

- A Wayne campaign with the setting on plays: City PD's choice each period comes from a
  recorded roll, the receipt shows odds and roll, and a replay matches hash for hash with the server
  stopped.
- The switch off reproduces dev byte for byte.
- percy has playtested it (merge gate).
