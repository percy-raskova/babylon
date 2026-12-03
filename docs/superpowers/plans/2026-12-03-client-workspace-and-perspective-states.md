# Workspace, its rails and Perspective as states (stage 3)

Linear: PER-372. Lane: `feature/PER-372-stage-3-workspace-states`, from `dev` at `410fd790a`.
This plan changes `rust/crates/babylon-client` only.

> **Status: ruled.** The Director ruled on 2026-12-03 on the three open questions of the first
> form of this plan (section "Rulings"). The tasks below follow the rulings.

## Goal

Which workspace shows, which rail is open in it and which view the page shows are Bevy states in
`src/navigation/`, and the one reducer changes them. The fields that hold these modes today are
gone: the `PrimaryView` resource, `ObserverUiState.archive_open` and `history_open`,
`ProductionNavigation.details_open`, `OrganizerClient.inspector` and
`ObserverSession.perspective`. The `Perspective` state sets the kit's `Theme` resource.
`mode_flags` falls from 23 to 17.

## Spec

- `docs/agents/client-interface.md`. It outranks this plan. The sections this plan cites:
  "Rules" (UI-01 to UI-04, UI-09), "Theme and kit", "The state tree" (the tree, the table
  "Today / Becomes", the list "These stay resources"), "Saved workspace", "The gate" and
  "Stages" (row 3: "`Workspace` and its rails; `Perspective` as a state").
- `ai/decisions/ADR350_client_interface_architecture.yaml`, decision items 3, 5, 7, 8 and 9.
- `ai/decisions/ADR351_campaign_workspace_in_database.yaml` for what this plan leaves out.
- The pattern: `2026-11-29-client-state-tree.md` and `2026-11-30-kit-in-the-client.md`.

## Today's machine, traced at `410fd790a`

| Mode | Holder today | Writers (production) |
| --- | --- | --- |
| Workspace | `PrimaryView` resource: `Organizer`, `Map` (default), `Production`. 444 uses in 48 files | `observer_io/runtime.rs` (campaign reset to `Map`; organizer admission to `Organizer`), `production/navigation.rs`, `organizer/ui.rs`, `organizer/archive_nav.rs`, `visit_history/runtime.rs` |
| Archive dossier | `ObserverUiState.archive_open` | `observer_io/runtime.rs` (`ObserverCommand::Archive` toggles it), `production/navigation.rs`, `organizer/ui.rs`, `organizer/archive_nav.rs`, `visit_history/runtime.rs` |
| History | `ObserverUiState.history_open` | `observer_io/runtime.rs` (`toggle_history`), `production/navigation.rs`, `organizer/ui.rs`, `organizer/archive_nav.rs`, `visit_history/runtime.rs` |
| Production readings | `ProductionNavigation.details_open` | `production/navigation.rs`, `production/shared_navigation.rs`, `visit_history/runtime.rs` |
| Organizer inspector | `OrganizerClient.inspector`: `OrganizerInspector`, thirteen values. 322 uses in 34 files | `organizer/` (15 writes), `visit_history/runtime.rs` through `OrganizerClient` |
| View | `ObserverSession.perspective`: `FullObserver` (default), `PlayerKnowledge` | `ObserverSession::set_perspective`, called in `observer_io/runtime.rs` (the `Perspective` command; organizer admission; leaving an organizer campaign) and `observer_io.rs` |
| Wiki page | `WikiNavigation.current` with `archive_open` | `wiki/page.rs` |

Facts of the trace that the design must meet:

1. The three flags are global. They do not belong to a workspace. `history_open` shows in the
   map view and in the production view, and `ProductionCommand::Open` and
   `ProductionCommand::Map` change the view and leave it as it was.
2. Two flags can be true at once. `ObserverCommand::Archive` does not close History, and
   `ProductionCommand::Reading` does not close History. A second flag then waits under the
   first: closing History shows the readings again.
3. The wiki page is a panel over the middle half of the window (`wiki/page.rs`, left and right
   25%). It shows when `archive_open` holds and the world is live. The county dossier card shows
   under the same condition. `organizer/archive_nav.rs` opens both together on purpose.
4. `PrimaryView` and every flag survive a visit to the title. The pause menu's "Main menu" and
   the title's "Continue" do not write them.
5. `PrimaryView` is written while the title still shows: the organizer admission sets
   `Organizer` during `Launch::Pending`.
6. `set_perspective` also pauses playback and invalidates the session's reads.
7. The kit's `Theme` is `Theme::play()` from start-up, and no client code writes it. The
   title's home page and the pause menu are the client's two kit surfaces.
8. The back-stack of PER-336 (`visit_history/`) captures a route (view, county, organizer
   route, production route, archive, popover, History, and two toggles) and restores it by
   writing the fields. The interface tour (`organizer/interface_tour_runtime.rs`) reads
   `archive_open` and `history_open`.

## Decisions the specification gives

| # | Decision | Source |
| --- | --- | --- |
| D1 | `Workspace` is a sub-state of `Screen::InGame` with the values `Map`, `Production`, `Organizer`. It replaces `PrimaryView`. | "The state tree", tree and table row `PrimaryView`; ADR350 decision 3 |
| D2 | `MapRail` under `Workspace::Map`: `Inspector` (default), `Dossier`, `History`. It replaces `archive_open` and `history_open` on the map. One rail shows at a time: fact 2 goes. | Tree; table row "`archive_open`, `history_open`"; UI-01 |
| D3 | `ProductionRail` under `Workspace::Production`: `Closed` (default), `Readings`, `History`. It replaces `details_open` and `history_open` in the production view. The reading section, `county_open` and the page numbers stay in `ProductionNavigation`. | Tree; table row `details_open`; "These stay resources" (page numbers) |
| D4 | `OrganizerInspector` becomes a sub-state of `Workspace::Organizer` with the values the enum has today. The tree says nine. The code has thirteen, and the page lets a stage follow the code. | Tree; table row `OrganizerInspector`; "A stage can change a name when the code shows a better one" |
| D5 | `Perspective` is a root state, not under `Screen`: `FullObserver`, `PlayerKnowledge`. It replaces the session field. A play campaign opens known-only and an observer campaign opens full, as the code does today. | Tree, last line; UI-09; table row `Perspective`; ADR350 decision 7 |
| D6 | The `Perspective` state sets `Theme`, and no other code writes it. The system that writes it runs before `InterfaceSystems::Follow`. | UI-09; "Theme and kit" (Theme, the order of `Follow`); ADR350 decision 7 |
| D7 | State types live in `navigation/`. Every write becomes a `Navigate` intent. New rows join `navigation/table.rs`. Both UI-02 counts stay at zero. | UI-02; "How the tree works in code" |
| D8 | A system that acts in one workspace takes the state as its condition under the rule of UI-03: `run_if` only with no change detection, `Local` or reader; else a guard in the body. `Navigation::is_changed()` covers the new states. | UI-03; "How the tree works in code" |
| D9 | The rails' panels stay hand-built and stay spawned: they hide by state. UI-04 and UI-06 bind them when they move to the kit, at stage 6. No node is added. | UI-04; UI-06; "Stages", row 6 |
| D10 | `evidence_open` and `economic_details_open` stay in `ObserverUiState`. The lens, the road layer and the network sector stay. `MapLayer` and `MoneyMode` wait for stage 4. | "These stay resources"; "Stages", row 4 |
| D11 | The control protocol's wire keeps its words (`archive_open`, `history_open`, `production_details_open`), derived from a snapshot in `organizer/qualification_wire.rs`. | "How the tree works in code"; the allowance row for that file |
| D12 | The save-workspace command is not built here. It needs a table and an engine command that ADR351 has not added, and its open questions are not ruled. The section "Stages" must say so when stage 3 is marked delivered. | "Saved workspace"; ADR351 `open_questions` |

## The 23 counted mode flags

`python3 tools/check_client_interface.py --list mode_flags` at `410fd790a`.

Stage 3 converts six. The ceiling ends at **17**. No open question changes this number.

| Line | Flag | Becomes |
| --- | --- | --- |
| `observer_ui.rs:161` | `archive_open` | `MapRail::Dossier` |
| `observer_ui.rs:164` | `history_open` | `MapRail::History`, `ProductionRail::History` |
| `production/view.rs:72` | `details_open` | `ProductionRail::Readings` |
| `observer_performance.rs:97` | `history_open` | the rail value in the performance scope key |
| `observer_performance.rs:98` | `archive_open` | the same value |
| `observer_performance.rs:99` | `details_open` | the same value |

Stage 4 (`MapLayer`, `MoneyMode`) owns four, all in `money_map/`: `company.rs:26`
`investment_open`, `state.rs:571` `open` (the payload of `CompanyInvestment`), `household.rs:78`
`open` and `industry.rs:17` `expanded`. The tree names the first two under
`MoneyMode::Company`. It does not name the last two, and the stage 4 plan decides them.

Thirteen have no stage in the tree and stay: `campaign_browser/state.rs:107`, `:1059` and
`:1060`; `map_household_food.rs:127`; `map_network_peers.rs:17`;
`observer_history/panel.rs:950`; `observer_progress.rs:59`; `observer_ui.rs:166`
`evidence_open` and `:167` `economic_details_open` (D10); `production/view.rs:67` and `:1952`
`county_open`; `ui/dossier_card.rs:227` `details_open` and `:228` `technical_open`.

## Rulings

The specification left three choices open. The Director ruled on each on 2026-12-03.

| # | Question | Ruling |
| --- | --- | --- |
| R1 | Is the wiki page a workspace in stage 3? | No. The wiki page stays a panel in stage 3. `Workspace` has three values, and the page shows under `MapRail::Dossier`. |
| R2 | Does a sub-state forget its value when its parent is left? | Yes, as `Popover` does now. `MapRail`, `ProductionRail` and `OrganizerInspector` take their defaults when their workspace is entered, and `Workspace` takes its value anew when the game is entered. |
| R3 | Which palette does the title show? | `Theme` follows `Perspective` only inside a game. The menus outside a game keep one look, the play palette. |

One point follows from R2 and the trace, and the Director did not rule it by name. Entering the
game gives the workspace the campaign opens in: `Organizer` for an organizer campaign and `Map`
for any other. Today the organizer admission sets the view while the title still shows (fact
5), and a sub-state cannot hold a value there. The reducer reads the session for it, as it
reads whether the session can continue.

## Ruling R4: History in the organizer's workspace

Found while building Task 2. The Director ruled on 2026-12-03, by decision card: **A**.
`History` is a value of `OrganizerInspector`. Opening Trends closes an open inspector, and
opening an inspector closes Trends. Back closes whichever is open.

The organizer's board has a `Trends` button (`organizer/board.rs`) that sends
`ObserverCommand::History`. `fit_viewport` in `observer_ui.rs` lays the History region over
the organizer's scene. So today History opens inside the organizer's workspace, and
`history_open` is independent of the organizer's inspector: both can show at once, and Back
closes the inspector first and History second.

The specification's tree gives `Workspace::Organizer` one sub-state, `OrganizerInspector`,
and moves `history_open` to `MapRail::History` and `ProductionRail::History`. It does not
say where the organizer's History goes. The choices:

- **A.** `History` becomes a value of `OrganizerInspector`. The tree keeps its drawn shape.
  The player sees one change: opening Trends closes an open inspector, and the reverse.
- **B.** `Workspace::Organizer` gets a second sub-state for History. Nothing changes for the
  player. The tree gains a state the specification did not draw.
- **C.** Trends leaves the organizer for the map at `MapRail::History`. The tree keeps its
  shape. The player leaves the board to read trends.

Each choice reaches the `mode_flags` ceiling of 17.

## Decision: who changes the view when a campaign is admitted

Found at the start of Task 5 and decided on 2026-12-03 by the coordinator, not by the
Director: choice A. The Director can overrule it.

Task 5 says every change of the view is a `Navigate::SetPerspective` intent, and the reducer
pauses playback and invalidates the session in the step that changes the state. That holds
for the player's own switch (`ObserverCommand::Perspective`). It does not hold for the three
changes the session makes itself:

- `admit_campaign` sets the known-only view for an organizer campaign
  (`observer_io/runtime.rs`).
- `CampaignReset::switching` sets the full view when the session leaves an organizer campaign.
- `ObserverSession::admitted` sets the full view for a new national-economy campaign
  (`observer/lifecycle.rs`), by a plain write with no invalidation.

These run inside `receive`, which takes up to eight runtime responses in one frame. Code that
runs after the change and before the reducer's next point reads the session's read key:
`audit.reopened_ready` checks the session, the continuation preference stores
`state.generation`, and a later response of the same frame is admitted against the key. An
intent applied at `NavigationSet::AfterReceive` moves the view and the generation after all of
that.

The view is also part of the session's read key. `context()`, `accepts()` and `installed()`
build or compare it in about 500 places, among them pure code with no world and the public
tests in `tests/observer_session.rs`.

The choices:

- **A.** The state is the mode, and the session keeps the view only as a private part of its
  read key. The player's switch is an intent: the reducer changes the state and re-keys the
  session in one step. The three session changes stay synchronous in the session, and the
  reducer brings the state after them at its next point. The table row "`Perspective` session
  field" is then true of the mode and not of the key.
- **B.** The session field goes. `context`, `accepts` and `installed` take the view as an
  argument, and every change is an intent. The three session changes then land after the code
  listed above, and that code must be reordered or re-keyed. This is the plan as written.
- **C.** As B, and the reducer gains a way to apply a change of the view at once from inside
  `receive`. No other state has one.

**Decided: A.** The reason: it is how the state is wired and changes nothing the player
sees, and B or C re-key about 500 call sites for no gain in behaviour. As built:

- `Perspective` is a root state in `navigation/state.rs`. `Navigation::perspective()` reads
  it, and `Navigation::is_changed()` covers it.
- The session's field is private to `observer/`. `ObservationContext.perspective` stays the
  key of a read.
- `Navigate::SwitchPerspective` is the player's switch. It names no view, so two switches in
  one frame apply in order. The reducer calls `ObserverSession::set_perspective`.
- `reducer::follow_session` is the one place that writes the state. Every reducer point ends
  there, and a point runs when the state differs from the session's view, with or without an
  intent.
- Tests: `observer_io/lifecycle_tests.rs` proves the state holds the session's view after the
  reducer's point for the player's switch and for each of the three changes the session
  makes. `navigation/perspective_tests.rs` names the production files that call
  `set_perspective` and the files that read the key through `context().perspective`.
- Twelve files read the key. They ask whether data, a route or a log line belongs to the
  session's reads. The view control's caption, the identity line, the lens row, the money
  map and the palette read the state.

## Changes the player sees

- One rail at a time (D2, D3). Opening the Archive dossier while History shows closes History.
  Closing History in the production view no longer shows readings that were open under it.
- A rail closes when the player leaves its workspace (R2). History that was open on the map is
  closed in the production view, and the reverse. The production readings are closed when the
  player returns to production.
- A visit to the title forgets the workspace (R2). "Continue" opens the campaign's own
  workspace with every rail closed.
- In the organizer's workspace Trends and an inspector do not show together (R4). Opening one
  closes the other, and Back closes the one that is open.
- The Archive command acts only on the map (D2: the dossier is a rail of `Workspace::Map`).
  Before, the `I` key in the production view showed the county dossier over it and hid the
  readings; now it does nothing there. The Archive button was already offered only on the map.
  The plan and the rulings do not name this case: the other choice is that the command enters
  the map with the dossier. It is one branch in `observer_io/runtime.rs`.
- An inspector opened in the organizer's workspace while Trends shows closes Trends, and
  closing the inspector does not bring Trends back (R4).
- A wiki page that is open when the player leaves the map's dossier is closed, as before. A
  visit to the title now leaves the dossier too (R2), so the page is closed when the game is
  entered again.
- In a game the kit surfaces take the palette of the view (D6, R3): the pause menu of a game in
  the full view shows the observer palette.
- Behind the comparison page the world is drawn as the workspace the campaign opens in (R2):
  the organizer's board and map for an organizer campaign and the map for any other. Before,
  it was drawn as the view the player had left, which could be the production scene, or the
  map in an organizer campaign.

## Global Constraints

- Client crate only. Do not change `rust/crates/babylon-interface` unless a task names a kit
  file, and do not change the engine, `babylon-persistence`, a contract, `tests/fixtures/` or
  `tools/`.
- Behaviour that the player or the control protocol sees stays the same, except the changes
  listed above. Any other difference is a finding to report.
- UI-02: only `navigation/` holds a state type or writes a state. Both counts stay at zero.
- Do not add a boolean whose name ends in `open`, `visible`, `expanded`, `shown`, `hidden` or
  `collapsed`, a status enum, a colour literal, a rounded corner, a hand-built node or a read of
  `Interaction`. Convert; do not add.
- A commit that removes a counted flag lowers `mode_flags` in `interface_gate.toml` in the same
  commit. The gate fails a count below its ceiling.
- PER-336 keeps working: the back-stack restores every route it restores today, and the
  interface tour stays `Popover::InterfaceTour` with its three intents.
- The wire of the control protocol keeps its field names, value words and types.
- Delete what a task replaces in the task that replaces it. No mirror, alias or shim: each task
  moves one mode whole, its writers, its readers and its tests.
- Bevy is 0.20. Read the installed `bevy_state-0.20.0` source before you use an API.
- Rust follows `docs/agents/rust-style.md`: no `mod.rs`; a non-leaf module file holds only
  `mod` and `pub use`; call `module::function` and do not import a free function; a doc comment
  on every public item; no `unwrap` in production; no `test_` prefix in production source.
- TDD: write the failing test first and record its failing output. Never delete, skip or weaken
  a test. A test that set an old field to place the app places it with the test support.
- Before every commit, from `rust/`: `cargo fmt --all -- --check`;
  `cargo clippy -p babylon-client -p babylon-interface --all-targets --locked -- -D warnings`;
  `cargo run -q -p bsl-lint --locked -- all` with no `E-SENTINEL` line;
  `cargo test -p babylon-client --locked`. From the repository root:
  `python3 tools/check_client_interface.py`. Never Sphinx, `cargo doc` or `--no-verify`.
- One commit for each task, scope `client`, the body ending `Part of PER-372`. No push.

## File structure

- `src/navigation/state.rs`: `Workspace`, `MapRail`, `ProductionRail`, `OrganizerInspector`
  (moved from `organizer/client.rs`) and `Perspective` (moved from `observer/session.rs`).
- `src/navigation/place.rs`: `Place`, a workspace with its rail, the payload of the one intent.
- `src/navigation/intent.rs`, `table.rs`, `reducer.rs`, `snapshot.rs`, `view.rs`, `plugin.rs`,
  `support.rs`: the new intents, rows, answers, constructors and positions.
- `src/navigation/workspace_tests.rs` and `perspective_tests.rs`: new test modules.
- `src/perspective_theme.rs`: the one system that writes `Theme` (Task 6).
- Changed, not created: the files that name `PrimaryView`, the three flags,
  `OrganizerClient.inspector` or `ObserverSession.perspective`, `interface_gate.toml`, and
  `docs/agents/client-interface.md` in the last task.

## Tasks

The first form of this plan moved writers and readers in separate tasks behind a temporary
mirror, as stage 2 did. The tasks now move one mode each, with no mirror: the compiler names
every site, and each commit leaves one holder for each mode.

### Task 1: The states, the intent and the rows

**Files**: the files of `src/navigation/`, new `place.rs` and `workspace_tests.rs`.

**Requirement**: the four state types of D1 to D4, the rails as sub-states of their workspace
(R2). `Navigate::Show(Place)`: be in this workspace with this rail. The table allows it in a
game and refuses it elsewhere. A move that enters the game names the workspace the campaign
opens in. The answers `workspace()`, `map_rail()`, `production_rail()`,
`organizer_inspector()` and `place()` on `Navigation` and `NavigationSnapshot`;
`is_changed()` covers the new states; a constructor for a live game at a place; `positions()`
grows. Until Tasks 2 to 4 the old holders stay and nothing sends the intent.

**Tests** (failing first): `Show` from each workspace to each place; refused outside a game;
one rail at a time; a rail is its default after its workspace is left and entered again;
entering the game opens `Organizer` for an organizer campaign and `Map` for another, for
`LaunchReady`, `ContinueGame` and `ComparisonInvalidated`; the snapshot agrees with the states;
`is_changed()` after a move of each new state and its absence after a refused intent.

### Task 2: `Workspace` replaces `PrimaryView`

**Files**: every file that names `PrimaryView`.

**Requirement**: each write becomes `Navigate::Show`; each read asks `Navigation` or a
snapshot (D8); the resource and its type go. The back-stack's route holds a `Workspace`.
**Tests**: each test that inserted the resource places the app; each test that read it reads
the position. A test for each writer, sent the way the player starts it.

### Task 3: The rails replace the three flags

**Files**: every file that names `archive_open`, `history_open` or
`ProductionNavigation.details_open`; `interface_gate.toml`.

**Requirement**: as Task 2 for `MapRail` and `ProductionRail`. The performance scope key holds
the place. The wire words of D11 and the session log's field names stay, derived from the
position. `mode_flags` and its ceiling fall from 23 to 17 in this commit.

### Task 4: `OrganizerInspector` is a state

**Files**: every file that names `OrganizerClient.inspector`.

**Requirement**: as Task 2. The enum moves to `navigation/state.rs` and the field goes.

### Task 5: Perspective is a state

**Files**: `navigation/`, `navigation/perspective_tests.rs`, `observer/session.rs`,
`observer_io/runtime.rs`, `observer_io/lifecycle_tests.rs`, and the files that read the view.

**Requirement** (D5, and the decision above): the root state and
`Navigate::SwitchPerspective`. The reducer re-keys the session, which pauses playback and
invalidates its reads (fact 6), and the state follows the session at every reducer point.
The session keeps the view as a private part of its read key. **Tests** (failing first): the
row; the state holds the session's view after each change; a change pauses and invalidates
once; a request made in one view is refused as stale after the change, as today.

### Task 6: The view sets the palette

**Files**: new `src/perspective_theme.rs`, `src/kit_surface/plugin.rs`, `src/lib.rs`.

**Requirement** (D6, R3): one system writes `Theme`, before `InterfaceSystems::Follow`: the
palette of the view in a game, the play palette elsewhere. **Tests** (failing first): the theme
at each position of `positions()` in each view; the pause menu of a game in the full view is
painted in the observer palette in the frame it opens; no other production file writes `Theme`.

### Task 7: The specification says what was built

**Files**: `docs/agents/client-interface.md`.

**Requirement**: the tree as built; the three rulings; `mode_flags` at 17 in the gate table;
row 3 of "Stages" marked delivered with what it delivered and with D12; UI-09 and "Theme and
kit" in the present tense. It joins the commit that completes the stage.

## Exit criteria

- `Workspace`, `MapRail`, `ProductionRail`, `OrganizerInspector` and `Perspective` are states in
  `navigation/`, and a state test names every legal transition (ADR350 `verification`).
- `mode_flags` counts 17 at a ceiling of 17. Every other measure equals its ceiling of today:
  `colour_literals` 26, `rounded_corners` 6, `deprecated_interaction` 90, `hand_built_nodes` 272
  and the three zero measures.
- The five legs and the gate pass on the final head.
- The back-stack and the interface tour of PER-336 pass their tests.
- Not checked here: the look in the real window against the design system, and any test that
  needs a native screen capture or a live PostgreSQL. The controller plays the result.
