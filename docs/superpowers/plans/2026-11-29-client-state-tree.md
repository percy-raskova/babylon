# The state tree for screens, menus and overlays (stage 2, part B)

Linear: PER-372. Lane: `refactor/client-interface-architecture`. This plan changes
`rust/crates/babylon-client`. It does not change what the player sees: part C rebuilds the menus
on the kit.

## Goal

Which screen, menu page, overlay and popover is showing is one Bevy state tree, and one reducer
changes it. The six fields that hold these modes today are gone: `OpeningPresentation.stage`,
`menu_page` and `launch_pending`, and `ObserverUiState.menu_open`, `splash_visible`,
`comparison_open` and `disclosure`. The repeated guard on three of them is gone with them.

## Spec

- `docs/agents/client-interface.md`: rules UI-01 to UI-04, the state tree and the gate. It
  outranks this plan. The controller changes its tree text for the two points below in the
  commit that starts this plan.
- `ai/decisions/ADR350_client_interface_architecture.yaml`.
- The trace of today's machine, taken at `0a136a3ea`: every writer, every transition, every guard
  site by kind, the menus, the tests. A task brief repeats what its implementer needs.

Two points where the traced code changes the tree that the specification drew:

- Starting a campaign is a mode of the title screen. Today `launch_pending` holds it. It becomes
  the sub-state `Launch` under `Screen::Title`.
- No route in the interface reaches a comparison during a game. `Overlay` has no `Comparison`
  value. `Comparing` is the title's comparison page.

## The tree

```text
Screen                Warning (default) · Intro · Title · InGame
├─ under Title:   TitleMenu   Home (default) · SavedGames · Campaigns · Settings · Comparison
├─ under Title:   Launch      Idle (default) · Pending
└─ under InGame:  Overlay     None (default) · PauseMenu · Settings
                  └─ under Overlay::None:  Popover   None (default) · TimeControls · LensPicker
Computed: WorldLive = Screen::InGame and Overlay::None.  Comparing = TitleMenu::Comparison.
```

`Screen::Title` can hold a loaded campaign: the pause menu's "Main menu" and the "Observer
campaigns" control go to the title and keep the world, and "Continue" returns to it. The session
stays a resource.

## Transitions the reducer allows

Each row is one value of the `Navigate` message. An intent that no row allows from the current
position is refused: the reducer changes nothing, and counts the refusal so a test can see it.

| Intent | From | To |
| --- | --- | --- |
| `ContinueWarning` | Warning | Intro |
| `FinishIntro` | Intro | Title, Home |
| `OpenTitlePage(page)` | Title, Home | Title, `page` (SavedGames, Campaigns or Settings) |
| `Back` | Title, SavedGames or Campaigns or Settings | Title, Home |
| `Back` | Title, Comparison | Title, SavedGames |
| `Back` | InGame, Overlay::Settings | InGame, PauseMenu |
| `BeginLaunch` | Title, Launch::Idle | Title, Launch::Pending |
| `LaunchReady` | Title, Launch::Pending | InGame |
| `LaunchFailed` | Title, Launch::Pending | Title, Launch::Idle |
| `ContinueGame` | Title, Home, Launch::Idle, and the session can continue | InGame |
| `TogglePause` | InGame, Overlay::None | InGame, PauseMenu |
| `TogglePause` | InGame, PauseMenu, and the session can continue | InGame, Overlay::None |
| `OpenGameSettings` | InGame, PauseMenu | InGame, Overlay::Settings |
| `MainMenu` | InGame, PauseMenu | Title, Home |
| `ObserverCampaigns` | InGame | Title, Campaigns |
| `Compare` | Title, SavedGames | Title, Comparison |
| `Quit` | InGame | InGame, PauseMenu |
| `Quit` | any other | no change |
| `TogglePopover(kind)` | InGame, Overlay::None | Popover `kind`, or None when `kind` is open |
| `ClosePopover` | InGame, Overlay::None | Popover None |

Entering a state gives its sub-states their defaults, so opening an overlay closes the popover
with no code. Where today's code makes a transition that this table lacks, the implementer of
the task that meets it stops and reports it; the controller rules.

## Global Constraints

- Behaviour stays the same. A step that the player or the control protocol can see today must
  come out the same, with one allowed difference: the state that `advance` reaches one frame
  after a menu closes can now be reached in the same frame. Any other difference is a finding to
  report, not a choice to make.
- UI-02: state types live in `src/navigation/`, and only the reducer there writes `NextState` or
  calls `set_state`. `python3 tools/check_client_interface.py` holds both counts at zero.
- Do not add a boolean whose name ends in `open`, `visible`, `expanded`, `shown`, `hidden` or
  `collapsed`. Do not add a status enum. Do not add a colour literal or a rounded corner.
- The control protocol's wire stays as it is: the same field names, value words and types
  (`opening_stage`, `menu_page`, `menu_open`, `splash_visible`, `comparison_open`). Reviewed
  fixtures under `tests/fixtures/national_qualification_v3`, `_v4` and `_v5` and the tool
  `tools/devtools/national_windowed_qualification.py` read them. Do not change those files.
- Bevy is 0.20. Do not write an API from memory. Read the installed source under
  `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/bevy_state-0.20.0/` (states, sub-states,
  computed states, `StateTransition`, `in_state`, `DespawnOnExit`) before you use it.
- Rust follows `docs/agents/rust-style.md`. A non-leaf module file holds only `mod` and `pub use`
  lines. Do not import a free function: call `module::function`. Import a type and use its bare
  name. Every public item has a doc comment. `unwrap` is denied in production code. No `test_`
  prefix in production source.
- Loud failure: no silent default. A missing state where one must exist is a bug to surface.
- Delete what a task replaces. No alias, shim or compatibility layer survives the plan. The one
  temporary piece is the legacy mirror of Task 2, which Task 7 deletes.
- Do not change `rust/crates/babylon-interface`, `docs/`, `ai/`, `AGENTS.md`, `tools/` or
  `tests/fixtures/`. The gate's ceiling file `rust/crates/babylon-client/interface_gate.toml`
  changes only where a task says so, in the commit that changes the count.
- Cargo on this machine is a managed wrapper with one shared build folder. Run every command in
  the foreground with the longest tool timeout (600000 ms). Start nothing in the background. Use
  no sleep or wait loop. Put `CARGO_BUILD_JOBS=4` on every cargo command. From `rust/`:
  `cargo fmt --all -- --check`;
  `CARGO_BUILD_JOBS=4 cargo clippy -p babylon-client --all-targets --locked -- -D warnings -D clippy::cognitive_complexity`;
  `CARGO_BUILD_JOBS=4 cargo test -p babylon-client --locked` (the first build of the client's
  tests is long; if one command passes the tool's time limit, report that and stop: the
  controller runs it). From the repository root: `mise run check:bsl-sentinels` and
  `python3 tools/check_client_interface.py`. Never run `--workspace`,
  `mise run rust:check-no-docs`, `mise run check`, `mise run ci:rust`, Sphinx or `cargo doc`.
- Do not start the client, the engine or a database. The controller plays the result.
- Do not set `PYTHONPATH`. Prefix `mise` commands with `env -u PYTHONPATH -u VIRTUAL_ENV`.
- Use TDD: write the failing test first and record its failing output.
- Commit with `git add` of this task's files by name, then
  `env -u PYTHONPATH -u VIRTUAL_ENV mise run commit -- -` with the message on stdin, a
  conventional subject with scope `client`, and a body that ends with `Part of PER-372`. Run
  `git log -1 --oneline` to check that the commit exists. Do not push. Do not use `git stash`,
  `git add -A` or `git add -f`.
- Do not write a report file. Return the report as text.

### Task 1: The navigation module

**Files**: new `src/navigation.rs` (module and `pub use` lines only) and files under
`src/navigation/`; `src/lib.rs` or `src/main.rs` for the module line; `src/app.rs` for the plugin.

**Requirement**

- The state types of "The tree", with the sub-state sources and defaults shown, and the two
  computed states.
- The `Navigate` message with the intents of the table, and a reducer that applies the table. It
  is the only code that writes a `NextState`. The two rows that depend on the session read
  whether the session can continue the way `observer_title::can_continue` does today.
- A transition takes effect at once: after the reducer runs in a frame, every later system of
  that frame sees the new position. Read in the Bevy source how the `StateTransition` schedule
  can be run for this, and say what you did. The reducer runs after the systems that send
  intents and before `ObserverSet::Paint`.
- A read-only view for the rest of the client: a system parameter `Navigation` that answers the
  current screen, title page, launch mode, overlay and popover, and whether the world is live,
  and a small `Copy` value, `NavigationSnapshot`, with the same answers, so that a pure function
  and a test can take a position without a Bevy world. Give the snapshot named constructors for
  the positions tests need most (in a live game; on the title's home page; under the pause menu;
  on the warning).
- Test support under `#[cfg(test)]`: a function that puts a test app at a tree position in one
  call, and one that sends an intent and applies it.
- A plugin that registers all of it. Add it in `app.rs` before the plugins that will send or read
  navigation. Nothing sends or reads it yet.

**Tests** (failing first): one test for each row of the table, from its `From` to its `To`; the
refused cases (each intent from one position that does not allow it); entering an overlay
resets the popover; leaving `Title` and returning gives `Home` and `Launch::Idle`; `WorldLive`
and `Comparing` at each position; the snapshot agrees with the states; a transition is visible
to a system that runs later in the same frame.

**Verification**: the three Rust legs and the two repository checks.

### Task 2: Every writer sends an intent

**Files**: `src/observer_opening.rs`, `src/observer_warning.rs`, `src/observer_title.rs`,
`src/observer_io/runtime.rs`, `src/campaign_browser/state.rs`, `src/production/navigation.rs`,
`src/organizer/ui.rs`, a new `src/navigation/legacy.rs`, and the tests of these modules.

**Requirement**

- Every production write of the seven fields becomes a `Navigate` intent sent to the reducer.
  The brief lists each write with its file and line. After this task no module outside
  `navigation/` writes any of the seven fields.
- `advance` in `observer_opening.rs` no longer moves to the game because a menu flag is false.
  The paths that relied on it send the intent that says what happened: a finished launch sends
  `LaunchReady`; "Continue" sends `ContinueGame`; a comparison that closes because its campaign
  changed sends what its outcome is today.
- The eighteen hand clears of `disclosure` become `ClosePopover` intents, except where the table
  already closes the popover (an overlay opening).
- A temporary mirror in `navigation/legacy.rs` writes the seven old fields from the tree after
  the reducer runs, so every reader that this task does not touch still works. The mirror is the
  only writer of the old fields. State in a comment at its top that Task 7 deletes it.
- Tests that drove a writer and then read an old field keep passing through the mirror. A test
  that set an old field to place the app now places it with the test support of Task 1.

**Tests** (failing first): for each of the five writer modules, one test per transition it
starts, sent the way the player starts it (the button's command or the key), ending at the tree
position of the table; the mirror gives the old fields the values the old code gave at each of
these positions: warning, intro, title home, each title page, launching, comparison, live game,
pause menu, in-game settings, each popover.

**Verification**: the three Rust legs and the two repository checks.

### Task 3: The map and the world scenes read the tree

**Files**: `src/map_network.rs`, `src/map_scene.rs`, `src/map_symbols.rs`,
`src/map_relationships.rs`, `src/money_map/state.rs`, `src/observer_map3d.rs`,
`src/observer_performance.rs`, and their tests.

**Requirement**: each read of an old field in these files becomes a read of `Navigation` or of a
`NavigationSnapshot`. A system whose whole body sits behind the three-flag guard runs in
`WorldLive` instead. A guard mixed with other conditions keeps the other conditions. Tests place
the app with the test support, or pass a snapshot. After this task these files do not name any
of the seven fields.

**Tests**: every changed system keeps a test that it does not act under the pause menu, on the
title and on the warning, and that it acts in a live game.

**Verification**: the three Rust legs and the two repository checks.

### Task 4: Production, history, the session log, the dossier card and the wiki read the tree

**Files**: `src/production/view.rs`, `src/production/navigation.rs`, `src/production/tests.rs`,
`src/observer_history/panel.rs`, `src/session_log.rs`, `src/ui/dossier_card.rs`,
`src/wiki/page.rs`, and their tests.

**Requirement**: as Task 3. A predicate that a system and an observer share takes a snapshot, so
both paths read the tree the same way. The session log's telemetry keeps its field names in its
output and takes their values from the snapshot.

**Tests**: as Task 3, and one test for each shared predicate through its observer path.

**Verification**: the three Rust legs and the two repository checks.

### Task 4b: The tree has its own change signal

Added on 2026-11-30, after Task 4. The plan did not foresee it.

**Why**: many systems re-run only when `ObserverUiState` or `OpeningPresentation` changes
(`ui.is_changed()` and its like). Since Task 2 that signal comes from the legacy mirror, which
writes the seven old fields after each move. Task 7 deletes the mirror. A system that reads the
tree but still waits for the old resource to change would then never notice a move: a stale
focus admission, a panel that stays painted under the pause menu. The signal moves to the tree
while the mirror still exists.

**Files**: `src/navigation/view.rs`, `src/navigation/view_tests.rs`, and every file whose reads
Tasks 3 and 4 moved that has a system, a run condition or a `SystemParam` method using change
detection on `ObserverUiState` or `OpeningPresentation`, with their tests.

**Requirement**

- `Navigation::is_changed()`: true when the position moved since the asking system last ran,
  and on that system's first run. It is built from the change ticks of the five state resources
  the view holds, not from the computed states. A refused intent, an accepted intent that leaves
  the position where it was, and a frame with no intent do not report a change.
- In the files of Tasks 3 and 4: every system, run condition and `SystemParam` method that uses
  change detection on one of the two old resources, and whose result depends on the position,
  also asks the tree. Where it keeps the old resource only for its change signal, the parameter
  goes and the tree's signal replaces it.
- Tasks 5 and 6 do the same in their own files as they move the reads.
- The mirror is not changed in this task. Silencing it is a test instrument here (see Tests) and
  becomes permanent as the first step of Task 7.

**Tests** (failing first): the signal after each kind of move, and its absence on a frame with no
move, after a refused intent and after an accepted intent that moves nothing. For the systems:
with the mirror silenced in the working tree only (its writes bypass change detection), the
tests of the files in scope show which systems leaned on the mirror; each such system gets a
test that settles at one position, moves to a position where its result differs, and asserts
the result followed; the signal then makes them pass, and the silencing is taken out again
before the commit.

**Verification**: the three Rust legs and the two repository checks.

### Task 5: The organizer reads the tree, and the wire is derived

**Files**: `src/organizer/ui.rs`, `src/organizer/board.rs`, `src/organizer/qualification_input.rs`,
a new `src/organizer/qualification_wire.rs`, `rust/crates/babylon-client/interface_gate.toml`,
and their tests.

**Requirement**

- As Task 3 for the organizer's own reads.
- The control protocol's admission predicates (`available`, `presentation_available`,
  `period_proof_available`, `state`) take a snapshot.
- The five wire fields are written in one place, `qualification_wire.rs`: a function from a
  snapshot to the wire's state words. It gives, at each tree position, the words the old fields
  gave. No other file names the five wire fields.
- The gate gets one allowance row with an `exempt` path for `organizer/qualification_wire.rs`,
  issue PER-372, and a reason that says the file is the wire contract of the control protocol.

**Tests** (failing first): the wire words at each position of Task 2's list equal the words the
old code gave there (take the expected words from the old code before you delete its reads);
each admission predicate at a position that admits it and at one that refuses it.

**Verification**: the three Rust legs, the two repository checks, and
`mise run test:q -- tests/unit/tools/test_national_windowed_qualification.py tests/unit/tools/test_national_storage_qualification.py`.

### Task 6: The shell, the title, the warning, the opening, the campaign browser and audio read the tree

**Files**: `src/observer_ui.rs`, `src/observer_title.rs`, `src/observer_warning.rs`,
`src/observer_opening.rs`, `src/campaign_browser/state.rs`, `src/observer_audio/settings.rs`,
`src/observer_io.rs`, `src/observer_io/runtime.rs`, and their tests.

**Requirement**: as Task 3 for every remaining read. The menus stay spawned once and hidden;
what shows them is now the tree. The command gate in the runtime ("while the comparison is open
every command is dropped", "on the warning only Quit passes") reads the tree. Code that read a
missing `OpeningPresentation` as "in a game" reads the tree, which always exists.

**Tests**: as Task 3; the visibility of each menu root at each position of Task 2's list.

**Verification**: the three Rust legs and the two repository checks.

### Task 7: Delete the old fields

**Files**: `src/observer_opening.rs`, `src/observer_ui.rs`, `src/navigation/legacy.rs` (deleted),
every file that still names an old field, `rust/crates/babylon-client/interface_gate.toml`,
`tools/check_client_interface.py` and its tests only if the gate's switch needs them.

**Requirement**

- First, in a commit of its own: the mirror writes the old fields without raising change
  detection, the whole client suite runs, and every system that still leaned on the mirror's
  signal asks the tree (`Navigation::is_changed()`, Task 4b). Then the deletion.
- Delete the seven fields, `OpeningStage`, `MenuPage`, and the mirror. `OpeningPresentation`
  keeps what is not a mode (the intro's elapsed time), or goes if nothing is left.
- `ObserverDisclosure` goes if `Popover` replaces every use; keep what the lens drawer needs
  that is not a mode.
- The gate: `modal_guard_tokens` counts only the exempt wire file, so its ceiling is zero and it
  turns enforced; `mode_flags` falls by the flags this plan removed, in this commit. State each
  count before and after in the report.
- `rg` finds none of `menu_open`, `splash_visible`, `comparison_open`, `launch_pending`,
  `OpeningStage` or `MenuPage` in `src/` outside `organizer/qualification_wire.rs`.

**Tests**: the whole client test suite passes. No test names a deleted field.

**Verification**: the three Rust legs, the two repository checks, and
`env -u PYTHONPATH -u VIRTUAL_ENV mise run check:static`.
