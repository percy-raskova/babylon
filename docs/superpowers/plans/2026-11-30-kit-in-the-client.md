# The Kit in the Client Implementation Plan (stage 2, part C)

Part B (the state tree) is finished at `37ab10248`: the seven old fields and the legacy mirror
are gone, `OpeningPresentation` holds only the intro's clock, and `PopoverKind` is the payload
of `ObserverCommand::Disclosure`.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The Bevy client depends on `babylon-interface`, and its two menus that stop the world,
the title's home page and the pause menu, are built from kit parts and leave with their state.

**Architecture:** The client adds the theme plugin and the kit plugin beside its own plugins. A
kit surface is spawned on entering the state that shows it and carries `DespawnOnExit` for that
state (UI-04). A row of a kit menu carries the client's own action component, and one observer
of Bevy's `Activate` calls the same local helper that the pointer and the keys call today, so
every intent still goes through `Navigate` and the reducer (UI-02). While a kit surface is the
modal one, the client's focus policy names no modal root: the kit's plate owns the Tab trap and
the kit's dialog keeps the focus.

**Tech Stack:** Rust, Bevy 0.20 (`bevy_state`, `bevy_ui_widgets`, `bevy_input_focus`), the
crates `babylon-interface` (theme and kit) and `babylon-client`.

**Spec:** `docs/agents/client-interface.md` (rules UI-01 to UI-10, "Theme and kit", "The gate",
"Stages": stage 2). The design of the two screens is the design system's ScreenTitle and
ScreenPause; the repository's tokens lead it. Part A's hand-over notes are in
`.superpowers/sdd/part-a-final-review.md` ("For part C's plan") and
`.superpowers/sdd/part-a-interfaces.md` (the kit's public names); both are git-ignored working
notes in the lane's worktree.

## Global Constraints

- The state tree is finished (part B). State types live in `src/navigation/`; only its reducer
  writes a state. A new module reads `Navigation`, uses `OnEnter`, `OnExit`, `in_state` and
  `DespawnOnExit`, and sends `Navigate` or `ObserverCommand`. The gate holds
  `state_types_outside_navigation` and `state_writes_outside_navigation` at zero.
- UI-04: a kit surface carries `DespawnOnExit` for the state that shows it. The title's
  illustration stays spawned and hides by state, as today.
- UI-05, UI-06: a screen that moves to the kit takes colour, size, space, type style and stroke
  from `babylon_interface::theme` and its controls from `babylon_interface::kit`. No colour
  literal, no rounded corner, no new read of `Interaction`, no `ui::pressable()` in the code of
  the two screens.
- UI-10: every `Text` and every `ImageNode` the client shows carries a `DeclaredSurface`
  (`tests/decision_surface_contract.rs` checks it). Kit parts cannot carry it themselves; Task 2
  gives the client one way to declare a kit tree.
- Kit rules (from the kit's doc comments): `InterfaceThemePlugin` before `KitPlugin`, both after
  `DefaultPlugins`; a test app uses `InterfaceThemePlugin::headless()`. A system that writes
  `Theme`, `PartState`, `MenuListSelection` or `RowUnavailable` runs
  `.before(InterfaceSystems::Follow)`. Never write `InteractionDisabled` on a menu row. Which
  row was activated: read `activate.entity` in an observer of `Activate`, never
  `MenuListSelection`. A dialog's root is a UI root: never parent it. One `DialogRoot` at a
  time: a second one panics.
- The same sentences. A row's caption, a status sentence and a hint use the client's own words
  where the client has them today. A new sentence is listed in the task's report.
- Behaviour that a player or the control protocol can see stays the same except where a task
  says what changes. The control protocol's wire and the reviewed fixtures do not change.
- Rust follows `docs/agents/rust-style.md`: a non-leaf module file holds only `mod` and
  `pub use`; call a free function as `module::function`; import a type and use its bare name;
  a doc comment on every public item; no `unwrap` in production; no `test_` prefix in production
  source; no import inside a function body; no boolean named `*open`, `*visible`, `*shown`,
  `*hidden`, `*expanded`, `*collapsed`.
- Bevy is 0.20. Do not write an API from memory: read the installed source under
  `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/` (`bevy_state-0.20.0`,
  `bevy_ui_widgets-0.20.0`, `bevy_input_focus-0.20.0`) and the kit's own source.
- A test reads a message in the frame that wrote it, or records it with a system. Never read a
  message two or more `update` calls after its write.
- Commands: every command in the foreground with the longest tool timeout (600000 ms); nothing
  after a cargo command on its line; `CARGO_BUILD_JOBS=4` on every cargo command; cargo runs
  from `rust/`. Legs for the client: `cargo fmt --all -- --check`;
  `cargo clippy -p babylon-client --all-targets --locked -- -D warnings -D clippy::cognitive_complexity`;
  `cargo test -p babylon-client --locked`. Legs for the kit: the same two commands with
  `-p babylon-interface`. From the repository root: `python3 tools/check_client_interface.py`
  and `env -u PYTHONPATH -u VIRTUAL_ENV mise run check:bsl-sentinels`. Never `--workspace`,
  `cargo doc`, Sphinx, `mise run check`, `mise run ci:rust`, `mise run rust:check-no-docs`.
- Do not start the client, the engine or a database: the controller plays the result.
- Commit: `git add` the task's files by name, then
  `env -u PYTHONPATH -u VIRTUAL_ENV mise run commit -- -` with the message on stdin, scope
  `client` or `interface`, the body ending `Part of PER-372`. No push.

## Review Focus

1. Escape with keyboard focus inside the pause dialog resumes the game exactly once. The kit
   handles the key in `PreUpdate` and clears it; the title's own Escape branch must not send a
   second `ObserverCommand::Menu` in that frame, which would open the pause menu again.
2. Coming back to the title's home page (Back from a title page, Main menu from a game, a
   failed launch) builds one fresh page with the keyboard on the list. No second page exists,
   and no row of the old page can still be activated.
3. A row loses its availability while it is selected (Continue when a launch starts, Resume when
   the session fails): the selection moves, nothing panics, and an activation that arrives in
   the same frame is refused by the client's helper, as today.
4. A session that fails or closes while the pause menu shows: the dialog shows the engine's own
   sentence, Resume is unavailable, and Main menu and Quit game still work.
5. Quit from the pause menu: the dialog stays while the client closes, shows the closing
   sentence, and every row except Quit game is unavailable.

---

### Task 1: The menu dialog has a status line (kit)

**Files:**
- Modify: `rust/crates/babylon-interface/src/kit/dialog.rs`, `src/kit.rs` (re-export),
  `src/kit/plugin.rs` (one follow system), `src/gallery/dialogs.rs` (the sample)
- Test: the test modules of `dialog.rs` and `gallery/dialogs.rs`

**Interfaces:**
- Produces: `MenuDialogSlots.status: Entity`; marker `DialogStatus` (public, re-exported from
  `kit`). The status is a text entity of `TypeStyle::BodySm` in `ColorToken::InkMuted`, inside
  the plate's body under the list, in a wrapper padded `SPACE_16` at the sides and `SPACE_8`
  below. A caller writes its `Text`. While the text is empty the wrapper is `Display::None`.

- [ ] **Step 1: Failing tests** in `dialog.rs`:
  `a_menu_dialog_has_an_empty_status_line_that_takes_no_room` (after one update the wrapper of
  `slots.status` has `Display::None`, the text is `""`, style `BodySm`, token `InkMuted`);
  `a_status_line_with_words_shows_under_the_list` (write `Text::new("Finishing the current
  period…")`, update: wrapper `Display::Flex`, padding left and right `Px(16.0)`, bottom
  `Px(8.0)`, and the wrapper is the body's child after the list's wrapper);
  `a_status_line_that_is_emptied_takes_no_room_again`.
- [ ] **Step 2: Run** `cargo test -p babylon-interface --locked --lib dialog` and record the failures.
- [ ] **Step 3: Implement.** `menu_dialog` spawns the wrapper and the text; a follow system
  `follow_dialog_status` (in `InterfaceSystems::Follow`, on `Changed<Text>` with `DialogStatus`)
  sets the wrapper's display. The statement dialog does not change.
- [ ] **Step 4: Gallery.** The `dialogs` page's menu dialog writes the sample sentence
  `Finishing the current period…` into its status; its tour prints the status in the step that
  shows the menu dialog. Test: `the_gallery_menu_dialog_shows_a_status_sentence`.
- [ ] **Step 5: Verify**: the two kit legs, the gate, the sentinels. Commit
  `feat(interface): the menu dialog has a status line`.

### Task 2: The kit joins the client

**Files:**
- Modify: `rust/crates/babylon-client/Cargo.toml` (dependency
  `babylon-interface = { path = "../babylon-interface" }`), `rust/Cargo.lock` (the one new
  edge; build once without `--locked` to write it, then every leg runs `--locked`),
  `src/app.rs` (plugins), `src/decision_surface.rs` (the declaration of a kit tree),
  `src/lib.rs` if a module is added
- Create: `src/kit_surface.rs` (leaf module): the client's side of using a kit part
- Test: in `src/kit_surface.rs`; `tests/decision_surface_contract.rs` gains no exemption

**Interfaces:**
- Produces, in `crate::kit_surface`:
  - `KitSurface(pub SurfaceId)`: a component the client puts on the root of a kit tree it
    spawns. A system gives a `DeclaredSurface` with that id to every `Text` and `ImageNode`
    entity under the root that has none. It runs in `Update` after
    `NavigationSet::AfterInstall` and before `InterfaceSystems::Follow`, so a tree spawned in
    an `OnEnter` of this frame is declared in this frame. It never touches an entity outside
    such a tree, so a hand-built tree still fails the contract when one of its nodes declares
    nothing.
  - `KitClientPlugin`: adds `InterfaceThemePlugin::default()` and `KitPlugin` (or, for tests,
    `KitClientPlugin::headless()` with `InterfaceThemePlugin::headless()`), configures
    `InterfaceSystems::Follow` after `ObserverSet::Paint` and after
    `NavigationSet::AfterInstall`, adds the declaring system and the warm-up.
  - `test_support` for later tasks: `kit_app() -> App` (MinimalPlugins, input, the focus
    plugins the kit needs, `NavigationPlugin`, `KitClientPlugin::headless()`).
- Consumes: `babylon_interface::theme::{InterfaceThemePlugin, InterfaceSystems}`,
  `babylon_interface::kit::KitPlugin`, `crate::navigation::{NavigationSet, Screen}`.

- [ ] **Step 1: Failing tests** in `kit_surface.rs`:
  `a_kit_tree_under_a_declared_root_declares_every_text_and_image` (spawn a kit plate with a
  title under a root with `KitSurface(SurfaceId::TitleLockup)`, one update: every `Text` and
  `ImageNode` descendant has `DeclaredSurface` with that id);
  `a_text_outside_a_kit_tree_is_left_undeclared`;
  `a_part_added_later_is_declared_in_the_frame_it_appears`;
  `the_headless_client_has_no_kit` (build `AppMode::Headless` as `app.rs` tests do: no `Theme`
  resource).
- [ ] **Step 2: Implement** the dependency, the plugin and the system. In `app.rs` the windowed
  app adds `KitClientPlugin::default()` after `DefaultPlugins` and before the shell's plugins;
  the headless app adds nothing.
- [ ] **Step 3: Warm-up.** The spec: "The first client screen that shows a cut part must warm
  those pipelines before it shows." At start-up the plugin spawns one small titled kit plate
  (it holds a sliced frame, a shadow and a ramp) at the window's top left corner, below every
  other root in z-order (a negative `GlobalZIndex`), so the warning screen's opaque root covers
  it. It carries `KitSurface(SurfaceId::TitleLockup)` and `DespawnOnExit(Screen::Warning)`.
  Test: `the_warm_up_plate_exists_on_the_warning_and_is_gone_on_the_intro`. Whether it removes
  the blank half second is seen only in the window: the controller looks.
- [ ] **Step 4: The fence.** Run `env -u PYTHONPATH -u VIRTUAL_ENV mise run check:static`. If a
  layering or dependency check rejects the new edge, stop and report the check and its text.
- [ ] **Step 5: Verify**: the three client legs, the gate, the sentinels. Commit
  `feat(client): the client depends on the interface kit`.

### Task 3: The title's home page on the kit

**Files:**
- Create: `src/title_home.rs` (leaf module): the page, its rows, their availability, its status
  line, its hints
- Modify: `src/observer_title.rs` (the home page's hand-built tree and its painting go; the
  illustration, the Back button, `TitleAction`, `TitleInput`, the keys and the harness event
  stay; `TitleAction` and `TitleInput::activate` become `pub(crate)`), `src/observer_ui.rs`
  (`sync_focus_policy`: no modal root on the title's home page; the `titles` query goes),
  `src/lib.rs`, `src/app.rs` (the plugin)
- Test: in `src/title_home.rs`; the home rows' tests leave `observer_title.rs`

**Interfaces:**
- Consumes: Task 2's `KitSurface`, `kit_app`; `crate::observer_title::{TitleAction,
  TitleInput, TitleMenuRoot, can_continue}`; the kit's `plate`, `menu_list`, `key_hints`,
  `text::text`, `ramp_rule`, `FirstFocus`, `RowUnavailable`.
- Produces: `TitleHomePlugin`; `title_home::status_sentence(&Navigation, &ObserverSession,
  Option<&OperationProgress>) -> String` (today's status caption, moved here unchanged, for
  Task 4 to share).

**The page** (spawned in `OnEnter(TitleMenu::Home)`, every root `DespawnOnExit(TitleMenu::Home)`
and `KitSurface(SurfaceId::TitleLockup)`):

- The column keeps today's place over the illustration: absolute, left 56%, right 6%, top 13%,
  bottom 7%, marker `TitleMenuRoot`.
- `BABYLON` in `TypeStyle::GameTitle`, ink. `THE FALL OF AMERICA` in `TypeStyle::GameSubtitle`,
  `ColorToken::InkMuted`. One kit ramp rule under them. The window-relative title size and the
  red rule go: the theme owns the size now.
- A kit plate, titled `Main menu`, `BodyPadding::Flush`, with a footer, width `SIZE_DIALOG`,
  its root `TabGroup::modal()`. In its body a wrapper with `SPACE_8` above and below holds one
  menu list with `FirstFocus`. Rows, in order, with today's captions: `Continue`,
  `New Game · Wayne in the national world`, `Michigan · organizer control`, `Load Game`,
  `Observer Campaigns`, `Settings`, `Quit`. Each row carries its `TitleAction`. The footer
  holds `Completed periods are saved automatically.` in `BodySm`, `InkMuted`.
- Under the plate, `SPACE_24` below it: the status sentence, `BodySm`, `InkMuted`.
- At the foot of the window, a root of its own: kit key hints `Up` Previous, `Down` Next,
  `Enter` Select, `C` Continue, `N` New game, `Q` Quit.

**Behaviour:**

- One observer of `Activate` reads the row's `TitleAction` and calls `TitleInput::activate`.
  The keys `C`, `N`, `Q` and the harness event `ContinueTitle` keep their code.
- Availability: a row is unavailable exactly when today's `action_enabled` is false for it. A
  system before `InterfaceSystems::Follow` inserts or removes `RowUnavailable` when that
  changes. Its reason is the status sentence when it is not empty, else `Not available now`.
- The client's focus policy has no modal root at `Title, Home`.

- [ ] **Step 1: Failing tests** (names; each uses `kit_app` with the title's plugins):
  `the_home_page_exists_at_the_titles_home_and_nowhere_else` (walk the seventeen positions of
  `support::positions()`: one `TitleMenuRoot` at the two home positions, none elsewhere);
  `the_page_lists_seven_rows_in_todays_order_with_todays_captions`;
  `each_row_sends_what_its_action_sent` (a hand-written table: row, the `ObserverCommand` or
  `Navigate` it writes; trigger `Activate` on the row, read in the same frame);
  `rows_follow_the_session` (hand-written table over: no campaign, a campaign that can
  continue, a launch pending, quit requested: which rows carry `RowUnavailable`);
  `the_keyboard_is_on_the_list_when_the_page_opens` and
  `coming_back_builds_one_fresh_page_with_the_keyboard_on_the_list` (Review Focus 2: from
  SavedGames with `Back` and from the pause menu with `MainMenu`; the app carries
  `ObserverFocusPlugin` and a focus policy set as the shell sets it, so the client's own focus
  code runs against the kit's);
  `a_failed_launch_leaves_the_same_page_with_the_keyboard_on_the_list` (the page is not
  rebuilt: `TitleMenu::Home` did not change);
  `continue_becoming_unavailable_moves_the_selection_and_refuses_the_activation` (Review
  Focus 3); `every_text_and_image_of_the_page_declares_the_title_surface`;
  `the_focus_policy_names_no_modal_root_on_the_home_page`;
  `the_status_sentence_is_todays_at_each_session_phase` (hand-written table from today's
  `paint`).
- [ ] **Step 2: Run them, record the failures.**
- [ ] **Step 3: Implement** `title_home.rs`; remove the home tree, `TitleHeading`, the home
  arms of `action_visible`, the hover painting of home rows and the heading's `layout` arm
  from `observer_title.rs`; keep its seventeen-row tests for what remains.
- [ ] **Step 4: Verify**: the three client legs, the gate (`hand_built_nodes`,
  `deprecated_interaction` and `colour_literals` fall: lower each ceiling to its count in
  this commit), the sentinels, three more runs of the library tests. Commit
  `feat(client): the title's home page is built from the kit`.

### Task 4: The pause menu on the kit

**Files:**
- Create: `src/pause_menu.rs` (leaf module)
- Modify: `src/observer_title.rs` (`spawn_game_menu` and the four in-game actions' visibility
  arms go; the Escape branch for the pause stays as the fallback when the keyboard is not in
  the dialog), `src/observer_ui.rs` (the shell's menu loses its game column, its
  `CAMPAIGN MENU` caption and its visibility at the pause menu; `sync_focus_policy`: no modal
  root at the pause menu), `src/lib.rs`, `src/app.rs`
- Test: in `src/pause_menu.rs`; the shell's seventeen-row menu table loses the pause row's
  column

**Interfaces:**
- Consumes: Task 1's `MenuDialogSlots.status`; Task 2's `KitSurface`, `kit_app`; Task 3's
  `status_sentence`; `crate::observer_title::{TitleAction, TitleInput}`.
- Produces: `PauseMenuPlugin`.

**The dialog** (spawned in `OnEnter(Overlay::PauseMenu)`; its root carries
`DespawnOnExit(Overlay::PauseMenu)` and `KitSurface(SurfaceId::ObserverShell)`):
`menu_dialog` with `DialogBackdrop::Scrim`, width `SIZE_DIALOG`, title `Campaign menu`, rows
`Resume campaign`, `Settings`, `Main menu`, `Quit game` carrying `TitleAction::Resume`,
`GameSettings`, `MainMenu`, `GameQuit`; hints `Esc` Resume, `Up` Previous, `Down` Next, `Enter`
Select, `Q` Quit game. The status line shows `status_sentence`.

**Behaviour:**

- `Activate` on a row calls `TitleInput::activate`, as in Task 3 (one observer may serve both).
- `RequestClose` on the dialog's root calls `TitleInput::activate(TitleAction::Resume)`.
- Availability as Task 3: `Resume campaign` is unavailable when `action_enabled` is false.
- The dialog leaves with its state: Resume, Settings, Main menu and the reducer's own moves
  despawn it without code here.
- The keyboard after the dialog: on entering the pause menu remember which entity had the
  keyboard; on leaving it to `Overlay::None`, give the keyboard back to that entity when it
  still exists, else trigger `ObserverFocusWorld` (the world has the keys). On leaving it to
  the settings or the title, forget it. This replaces the return the client's focus memory did
  through its modal root. One difference from today, a ruling to report: when no control had
  the keyboard before the pause, the world has it after, where today the first control of the
  window took it.
- The client's focus policy has no modal root at the pause menu.

- [ ] **Step 1: Failing tests:**
  `the_dialog_exists_at_the_pause_menu_and_nowhere_else` (seventeen positions; exactly one
  `DialogRoot` at the pause menu); `the_dialog_lists_four_rows_with_todays_captions`;
  `each_row_sends_what_its_action_sent` (hand-written table);
  `one_escape_in_the_dialog_resumes_exactly_once` (Review Focus 1: send the key through Bevy's
  keyboard input so the kit's `PreUpdate` observer and the title's `Update` keys both run; one
  `ObserverCommand::Menu` is written in that frame, the position is the live game after the
  frame, and stays so after one more frame);
  `escape_when_resume_is_unavailable_keeps_the_dialog`;
  `a_failed_session_shows_its_sentence_and_keeps_main_menu_and_quit` (Review Focus 4);
  `quit_keeps_the_dialog_with_the_closing_sentence_and_only_quit_available` (Review Focus 5);
  `leaving_to_the_settings_or_the_title_removes_the_dialog`;
  `the_keyboard_returns_to_the_control_that_had_it` and
  `the_world_has_the_keys_after_a_pause_that_began_with_none`;
  `every_text_and_image_of_the_dialog_declares_the_shell_surface`;
  `the_shell_menu_does_not_show_at_the_pause_menu`.
- [ ] **Step 2: Run them, record the failures.**
- [ ] **Step 3: Implement.** Read how the client's other parentless UI roots reach the UI
  camera (`IsDefaultUiCamera` in `observer_ui.rs`) and make sure the dialog's root is drawn by
  the same camera.
- [ ] **Step 4: Verify** as Task 3 (ceilings fall in this commit). Commit
  `feat(client): the pause menu is a kit dialog`.

### Task 5: The gate is enforced and the spec says what was built

**Files:**
- Modify: `rust/crates/babylon-client/interface_gate.toml` (`hand_built_nodes`: ceiling at its
  count, `enforced = true`), `docs/agents/client-interface.md` (the "Theme and kit" opening
  sentence; a short section "A kit surface in the client" with the rules of this plan:
  `KitSurface`, spawn on enter and `DespawnOnExit`, no client modal root, writers before
  `Follow`, one dialog, the warm-up; the gate table's numbers and states; stage 2 as
  delivered), `tools/check_client_interface.py` and its tests only if turning the measure to
  enforced needs them
- Test: `tests/unit/tools/test_check_client_interface.py` when the tool changes

- [ ] **Step 1:** Set the ceiling, run the gate: it passes with the measure enforced.
- [ ] **Step 2:** Write the spec text. Run the targeted prose checks the repository has for
  that file (Vale and the format hook through the commit).
- [ ] **Step 3: Verify**: the gate, `env -u PYTHONPATH -u VIRTUAL_ENV mise run check:static`.
  Commit `docs(client): stage 2 delivered: the kit in the client and the enforced gate`.

## After the tasks (the controller)

Whole-branch review of part C, one fix wave. Then the played check of the real client: the
warning, the intro, the title's home page, a launch, the pause menu, Settings and back, Resume,
Main menu, Quit; a capture of the title and of the pause menu, each beside the design's
ScreenTitle and ScreenPause; the first frame of the title for the blank plate; the map under
the scrim (no hover reaction).
