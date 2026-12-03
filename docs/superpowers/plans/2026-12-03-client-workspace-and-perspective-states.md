# Workspace, its rails and Perspective as states (stage 3)

Linear: PER-372. Lane: `feature/PER-372-stage-3-workspace-states`, from `dev` at `410fd790a`.
This plan changes `rust/crates/babylon-client` only.

> **Status: stopped before Task 1.** The specification leaves three design choices open (section
> "Open questions"). Each one changes the state tree or what the player sees. The plan is
> written up to those points. No task starts until the Director rules on them.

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

## Open questions

Each question has two readings of the specification that differ in the tree or in what the
player sees. The plan does not choose.

### Q1. Is the wiki page a workspace in stage 3?

The tree lists `Archive` as a fourth value of `Workspace` ("the in-game wiki page"). The table
says "`WikiNavigation.current` with `archive_open` → `Workspace::Archive`; today a panel over the
map". The row for stage 3 says "`Workspace` and its rails".

- **Reading A.** Stage 3 adds `Workspace::Archive`. Opening a wiki page leaves
  `Workspace::Map`, so `MapRail` does not exist while the page shows. The county dossier card
  can no longer show beside the page (fact 3), and the map is not the live workspace under it.
  The page then needs an answer for what closes it and where the player lands.
- **Reading B.** Stage 3 keeps the page a panel under `MapRail::Dossier`. `Workspace` has three
  values. `Workspace::Archive` waits for the stage that moves the wiki to the kit. The player
  sees no change.

### Q2. Does a sub-state forget its value when its parent is left?

Bevy gives a sub-state its default each time its parent is entered. The specification uses
this on purpose for `Popover` ("which a new overlay closes without code"). It says nothing for
`Workspace` and the rails. Today nothing is forgotten (facts 1 and 4).

- **Reading A.** The states reset, as `Popover` does. A player who goes to the main menu from
  an organizer campaign and continues lands on `Workspace::Map`, or on `Organizer` if the
  reducer derives it from the session, with every rail closed. History closes when the player
  goes from the map to production. The production readings close when the player leaves
  production.
- **Reading B.** Nothing is forgotten. A direct change of workspace can carry the rail in its
  intent. The visit to the title cannot: `Workspace` does not exist on `Screen::Title`, so
  either a resource remembers a mode outside the tree (against UI-01 and ADR350 decision 3) or
  `Workspace` becomes a root state, which is a different tree from the one drawn.

### Q3. Which palette does the title show?

UI-09 and D6 say the `Perspective` state sets `Theme`. The state is a root state, so it has a
value on the warning, the intro and the title. Its default today is `FullObserver`, and the
comparison page of the title reads with it. `Theme` is the play palette everywhere today
(fact 7).

- **Reading A.** `Theme` follows `Perspective` at every position. The title's home page shows
  the observer palette from a cold start, and the play palette after the player returns from a
  play campaign. The pause menu of an observer campaign shows the observer palette.
- **Reading B.** `Theme` follows `Perspective` only in a game, and the title always shows the
  play palette. One system still writes `Theme`, from `Perspective` and `Screen`. The pause
  menu of an observer campaign shows the observer palette.

Under both readings the pause menu of an observer campaign changes palette. The specification
requires that change.

## Changes the player sees under every reading

- One rail at a time (D2, D3). Opening the Archive dossier while History shows closes History.
  Closing History in the production view no longer shows readings that were open under it.
- The pause menu of an observer campaign takes the observer palette (D6).

## Global Constraints

- Client crate only. Do not change `rust/crates/babylon-interface` unless a task names a kit
  file, and do not change the engine, `babylon-persistence`, a contract, `tests/fixtures/` or
  `tools/`.
- Behaviour that the player or the control protocol sees stays the same, except the changes
  listed above and the ruling on each open question. Any other difference is a finding to
  report.
- UI-02: only `navigation/` holds a state type or writes a state. Both counts stay at zero.
- Do not add a boolean whose name ends in `open`, `visible`, `expanded`, `shown`, `hidden` or
  `collapsed`, a status enum, a colour literal, a rounded corner, a hand-built node or a read of
  `Interaction`. Convert; do not add.
- A commit that removes a counted flag lowers `mode_flags` in `interface_gate.toml` in the same
  commit. The gate fails a count below its ceiling.
- PER-336 keeps working: the back-stack restores every route it restores today, and the
  interface tour stays `Popover::InterfaceTour` with its three intents.
- The wire of the control protocol keeps its field names, value words and types.
- Delete what a task replaces. The one temporary piece is the mirror of Task 2, which Task 7
  deletes.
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
- `src/navigation/intent.rs`, `table.rs`, `reducer.rs`, `snapshot.rs`, `view.rs`, `plugin.rs`,
  `support.rs`: the new intents, rows, answers, constructors and positions.
- `src/navigation/workspace_tests.rs` and `perspective_tests.rs`: new test modules.
- `src/navigation/legacy_workspace.rs`: the temporary mirror (Tasks 2 to 7).
- `src/perspective_theme.rs`: the one system that writes `Theme` (Task 9).
- Changed, not created: the 48 files that name `PrimaryView`, the 34 that name
  `OrganizerInspector`, the 43 that name `Perspective`, `interface_gate.toml`, and
  `docs/agents/client-interface.md` in Task 10.

## Tasks

The task list holds under every ruling. The rows of the table in Task 1 and the rule of
Task 9 wait for Q1, Q2 and Q3. This plan gains those rows in the commit that records the
rulings, before Task 1 starts.

### Task 1: The states, the intents and the rows (waits for Q1 and Q2)

**Files**: the files of `src/navigation/` and `workspace_tests.rs`.

**Requirement**: the four state types of D1 to D4; intents to open a workspace, to set each
rail, to set the organizer inspector and to restore a whole route in one message (for Task 6);
`LaunchReady` enters the workspace the admission asked for (fact 5); the answers
`workspace()`, `map_rail()`, `production_rail()` and `organizer_inspector()` on `Navigation`
and `NavigationSnapshot`; `is_changed()` covers the new states; named constructors and
`positions()` grow. Nothing sends or reads the new states yet.

**Tests** (failing first): one test for each new row from its `From` to its `To`; each new
intent refused at one position that does not allow it; one rail at a time; what a re-entry
gives (Q2); the snapshot agrees with the states; `is_changed()` after each kind of move and its
absence after a refused intent.

### Task 2: Every writer sends an intent

**Files**: `observer_io/runtime.rs`, `production/navigation.rs`,
`production/shared_navigation.rs`, `organizer/ui.rs`, `organizer/archive_nav.rs`,
`organizer/navigation.rs`, `visit_history/runtime.rs`, new `navigation/legacy_workspace.rs`.

**Requirement**: every production write of `PrimaryView`, `archive_open`, `history_open`,
`details_open` and `OrganizerClient.inspector` becomes an intent. A mirror in
`navigation/legacy_workspace.rs` writes the old fields from the tree after each reducer point,
and is their only writer.

**Tests** (failing first): for each writer module, one test for each transition it starts, sent
the way the player starts it, ending at the tree position; the mirror gives the old fields the
values the old code gave at each position of `positions()`.

### Task 3: The shell, the map and History read the tree

**Files**: `observer_ui.rs`, `observer_map3d.rs`, `map_symbols.rs`, `map_relationships.rs`,
`map_network.rs`, `money_map/state.rs`, `observer_history/panel.rs`, their tests.

**Requirement**: each read of an old field becomes a read of `Navigation` or of a snapshot
(D8). **Tests**: each changed system keeps a test that it acts in its workspace and rail and
does not act in another, and a test that it follows a move with the mirror silenced.

### Task 4: Production, the dossier card, the wiki, the session log and performance read the tree

**Files**: `production/*.rs`, `ui/dossier_card.rs`, `ui/dossier_navigation.rs`, `wiki/page.rs`,
`session_log.rs`, `observer_performance.rs`, `interface_gate.toml`, their tests.

**Requirement**: as Task 3. The performance scope key holds rail values in place of its three
flags: `mode_flags` and its ceiling fall to 20 in this commit. The session log keeps its field
names in its output.

### Task 5: The organizer reads the tree, and the wire is derived

**Files**: `organizer/*.rs`, their tests.

**Requirement**: as Task 3 for the organizer. `OrganizerClient.inspector` has no reader left
outside the mirror. The wire words of D11 come from a snapshot in `qualification_wire.rs`.
**Tests** (failing first): the wire words at each position equal the words the old fields gave.

### Task 6: The back-stack restores through the reducer

**Files**: `visit_history/*.rs`, `organizer/interface_tour_runtime.rs`, their tests.

**Requirement**: a `Route` holds tree values, and `restore` sends the one restore intent of
Task 1. The fall-backs ("That county is unavailable", "That period is unavailable") end at the
same positions as today. **Tests** (failing first): every route the tests of PER-336 restore
ends at the same position; the 1032 lines of interface tour tests pass unchanged in meaning.

### Task 7: Delete the old fields

**Files**: every file that still names one, `navigation/legacy_workspace.rs` (deleted),
`interface_gate.toml`.

**Requirement**: first, in the working tree only, the mirror writes without raising change
detection and the whole suite runs, so that no system leans on it. Then delete `PrimaryView`,
`archive_open`, `history_open`, `details_open`, `OrganizerClient.inspector` and the mirror.
`mode_flags` and its ceiling fall to 17. `rg` finds none of the deleted names in `src/` outside
`organizer/qualification_wire.rs`.

### Task 8: Perspective is a state

**Files**: `navigation/`, `perspective_tests.rs`, `observer/session.rs`,
`observer_io/runtime.rs`, `observer_io.rs`, and the files that read `session.perspective`.

**Requirement** (D5): the state, an intent to set it, and rows for the `Perspective` command,
the organizer admission and leaving an organizer campaign. The reducer pauses playback and
invalidates the session in the step that changes the state (fact 6).
`ObservationContext.perspective` stays: it is the key of a read, not a mode. The session field
goes. **Tests** (failing first): each row; a play campaign opens known-only and an observer
campaign opens full; a change pauses and invalidates once; a request made in one view is
refused as stale after the change, as today.

### Task 9: The view sets the palette (waits for Q3)

**Files**: new `src/perspective_theme.rs`, `src/kit_surface/plugin.rs`, `src/lib.rs`.

**Requirement** (D6): one system writes `Theme`, before `InterfaceSystems::Follow`.
**Tests** (failing first): the theme at each position of `positions()` in each view, by the
ruling on Q3; the pause menu of an observer campaign is painted in the observer palette in the
frame it opens; no other production file names `ResMut<Theme>`.

### Task 10: The specification says what was built

**Files**: `docs/agents/client-interface.md`.

**Requirement**: the tree as built; the three rulings; `mode_flags` at 17 in the gate table;
row 3 of "Stages" marked delivered with what it delivered and with D12; UI-09 and "Theme and
kit" in the present tense. It joins the commit of the last code task that completes the stage.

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
