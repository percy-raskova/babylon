# Client Interface Architecture

This page is the governed specification for the Bevy client's interface structure (PER-372).
ADR350 records the decision and the reasoning. `tools/check_client_interface.py` enforces the
rules that can be measured, through `mise run check:client-interface`.

Read this page before you add a screen, a mode, a panel, a control, a colour or a database read
to `rust/crates/babylon-client`, or a widget or a token to `rust/crates/babylon-interface`.

## What the client is

The game world does not live in Bevy. The Rust engine and PostgreSQL own it. The client reads
committed periods and holds each read as a snapshot in a resource. Entities and components are
drawn things only. Player intent leaves the client as a typed command message. This shape stays.

The in-game wiki (`src/wiki/`, ADR352) is the first part of the client built to one contract. A
wiki page is the Archive dossier page for a subject and an ordered list of typed cards. Rules
UI-07, UI-08 and UI-09 take their form from that card contract.

## Layers

A layer can use the layers below it. It cannot name a layer above it.

| Layer | Home | Owns |
| --- | --- | --- |
| Screens | `babylon-client`, one plugin for each workspace | Layout of one workspace from kit widgets |
| Navigation | `babylon-client/src/navigation/` | The state tree and the one reducer that changes it |
| Read models | `babylon-client` resources and wiki cards | Snapshots of committed periods, one loader pattern |
| Kit | `babylon-interface` crate, `kit` module | Widgets: frame, plate, key, tabs, list, card, dialog |
| Theme | `babylon-interface` crate, `theme` module | Colour, size, space, type and stroke tokens |
| Reads | `babylon-persistence` reader | Authenticated reads of committed periods |

The kit and the theme depend on Bevy only. They cannot name a game subject, a snapshot or the
reader. Stage 1 created the `babylon-interface` crate, and a test in it fails when its manifest
names another Babylon crate. `babylon-client` does not depend on the crate yet. Stage 2 adds the
dependency. The `navigation` module does not exist yet. Stage 2 creates it.

## Rules

Each rule states when it binds. A rule that waits for a stage gives the interim instruction.

**UI-01. A mode is a state.** Which screen, menu page, overlay, workspace, rail or map mode is
showing is a Bevy state: `States`, `SubStates` or `ComputedStates`. Do not add a boolean whose
name ends in `open`, `visible`, `expanded`, `shown`, `hidden` or `collapsed`. Binds now. Before
stage 2, add a value to the existing enum for that choice in place of a flag.

The gate reads names, so it is a proxy. A struct field, a function parameter and a command
payload with such a name all count: pass the enum value. A mode under another name, such as
`enabled: bool` or an `Option`, passes the gate and still breaks this rule.

**UI-02. One module changes state.** State types live in `navigation/`. Only its reducer changes
a state, through `NextState` or `set_state`. A screen sends a command message and the reducer
decides the transition. Binds now. Stage 2 creates `navigation/` and its reducer. Before stage 2,
do not add a Bevy state anywhere.

**UI-03. Input reads a derived state.** A system that must not run under a menu, splash or
comparison runs in the derived `WorldLive` state. Binds at stage 2. Until then, use the existing
guard on `menu_open`, `splash_visible` and `comparison_open`; the gate reports its count.

**UI-04. An entity leaves with its state.** A menu, panel or dialog carries `DespawnOnExit` for
the state that shows it. A heavy scene, such as the map, hides by state and stays spawned.
Binds at stage 2 for each state as it lands.

**UI-05. The theme owns the look.** Colour, size, space, type style and stroke come from theme
tokens. In `babylon-interface` this binds now: a widget takes each value from `theme`, and the
gate holds colour literals outside `theme/` and rounded corners at zero. In `babylon-client` two
parts bind now. Do not write a colour literal outside `palette.rs` and `observer_theme.rs`,
which stay the client's colours until a screen moves to the kit. Do not round a corner: the
design has no radius. Size, space, type style and stroke bind for a client screen when that
screen moves to the kit.

**UI-06. Controls come from the kit.** Build a control or a frame from a kit widget. Kit widgets
use Bevy's headless widgets, `Activate` observers, and the `Hovered` and `Pressed` components.
Do not add a read of the deprecated `Interaction` component. The `Interaction` rule binds now in
both crates. The kit rule binds now in `babylon-interface`. In `babylon-client` it binds from
stage 2, which adds the kit to the client. Until stage 2 lands, give a new client control
`ui::pressable()` and a button component that an existing handler reads, and the gate reports
the count of hand-built `Node` trees.

**UI-07. One loader pattern.** A read follows the wiki card contract in `wiki/card.rs`. Its key
is one committed observation: the campaign, the subject, the period, the foundation, the tick
identity and the view (`CardRequest`). Its result is rows, or missing with the reason, or refused
with the named refusal (`CardOutcome`). It never shows an invented value, a default or a zero.
One status type holds idle, in flight and failed, as `WikiFetchState` does. Binds now for a wiki
card: add one file under `wiki/cards/`, its module line and one registry line. Binds at stage 5
for the other loaders, which then take this form. Until then, do not add a status enum.

**UI-08. One subject identity.** The identity of a game subject is `ArchivePageRef` from
`babylon-persistence`: a subject kind and an id. The wiki and the Archive dossier use it now.
Each drawn thing that stands for a game subject carries it, and one resource holds the current
selection. Do not add a subject or selection type for one screen. Binds now for the wiki and the
dossier. Binds at stage 5 for the other screens.

**UI-09. Perspective is a state.** The page states which view it shows. A play campaign opens
in the known-only view. An observer campaign opens in the full view. A full-view value never
appears on a known-only page. At the reader, the view is `ObserverVisibility`, and a wiki card
request carries it and cites it. Binds now for a wiki card. The state binds at stage 3. The
Director ruled on 2026-11-29 that the view sets the palette. From stage 3 the state sets the
kit's `Theme` resource, and no other code writes it.

**UI-10. A screen answers a decision question.** Register each screen in
`crate::decision_surface` and state its question, as the constitution requires. Binds now.

## Theme and kit

Stage 1 created `rust/crates/babylon-interface`. No client screen uses it yet.

**Tokens.** `tokens.json` in the crate is the repository's source for each colour, space, size,
cut, stroke, shadow and type value. It carries the design system's token values.
`mise run interface:theme` writes `src/theme/generated.rs` from it, and
`mise run check:interface-theme` fails when the two differ. Do not edit the generated file. The
generator refuses a section, a token key, a style key or a shadow form that it does not know.

The Director ruled on 2026-11-29 that this file leads the design system. Change a token here
first, then update the design system from it. Three size tokens are here and not yet in the
design system's file: `size-key`, `size-nameplate` and `size-card-min`.

**Theme.** The `Theme` resource holds the play palette or the observer palette. A widget names a
`ColorToken` in a themed component, and the painting systems paint the entity when the theme or
the component changes. A widget builds text with `text::text` from a `TypeStyle`. The crate
embeds its fonts.

The public set `InterfaceSystems` orders the systems in `Update`. `Follow` holds each system
that changes a token or a text from state, such as the look of a key. `Paint` holds the painting
systems and runs after it. A system that writes the `Theme` resource runs before
`InterfaceSystems::Follow`.

The view badge takes its words from the theme: KNOWN ONLY in the play palette and FULL VIEW in
the observer palette. From stage 3 the `Perspective` state sets the `Theme` resource, and no
other code writes it (UI-09). Until then only the gallery writes it.

**Kit.** A widget is a function that spawns its entities and returns the root or its named
slots. These widgets exist: plate, card, well, HUD bar, view badge, chip, key, key hints,
missing state and ramp rule. The key uses Bevy's headless button and has five looks: rest,
hover, pressed, focus and disabled. Add `InterfaceThemePlugin` and then `KitPlugin`, after
`DefaultPlugins`.

A widget carries a `TabIndex` only. The page root, or the plate of an overlay, owns the
`TabGroup`. A key outside a tab group cannot take keyboard focus. A disabled key stays in the
tab order and shows the focus ring, and it does not activate.

**Gallery.** From `rust/`, `cargo run -p babylon-interface --example gallery` shows each widget
in one window and needs no database. `--theme observer` opens the observer palette, and the `T`
key changes the palette. `--tour` writes pointer and keyboard input inside the program and does
not move the pointer of the desktop. At each step it prints the state that the key reports, and
it exits with code 1 when a step does not report its state. The tour does not judge the
picture: capture the window at each step to see the look. A script that runs the tour must
find the `tour: passed` line and exit code 0.

The kit does not have these parts of the design system yet:

- Structure: cut corners, frame, tabs, menu list, dialog, popover, scroll area and inspector.
- Data: data table, gauge, signal row, wiki link and load states.
- Input: text input, checkbox, radio and slider.
- Bars: context strip and phase readout.

The Director approved the look of the kit on 2026-11-29 with one condition: the cut-corner
frame exists before a client screen takes the kit. Stage 2 builds it first. Until then the kit
draws square corners. Add a part when a stage needs it, and add it to the gallery in the same
change.

## The state tree

The agent designed this tree from the traced code on `dev` at `56483608e` and the in-game wiki
lane at `5702fcec6`. A stage can change a name when the code shows a better one. Change this
page in the same commit.

```text
Screen                          replaces OpeningStage and splash_visible
├─ Warning
├─ Intro                        the Production stage, renamed
├─ Title
│  └─ TitleMenu                 Home · SavedGames · Campaigns · Settings · Comparison
└─ InGame
   ├─ Overlay                   None · PauseMenu · Settings · Comparison
   │  └─ Popover                None · TimeControls · LensPicker (exists while Overlay is None)
   └─ Workspace                 replaces PrimaryView
      ├─ Map
      │  ├─ MapRail             Inspector · Dossier · History
      │  └─ MapLayer            Relationships · Money · Readings
      │     └─ MoneyMode        Unscoped · Flow · Freight · CountyAccounts · Company
      ├─ Production
      │  └─ ProductionRail      Closed · Readings · History
      ├─ Organizer
      │  └─ OrganizerInspector  the nine existing values
      └─ Archive                the in-game wiki page; its page stack stays in WikiNavigation
Perspective                     FullObserver · PlayerKnowledge
```

`MoneyMode` values carry their choice: `Flow` holds money or labour, and map or Sankey.
`Freight` holds map or network. `Company` holds parent, consolidated or investment. These are
the eleven legal modes of the money map.

Two derived states replace repeated conditions. `WorldLive` is `Screen::InGame` with
`Overlay::None`. `Comparing` is the comparison page in either menu.

| Today | Becomes |
| --- | --- |
| `OpeningPresentation.stage`, `splash_visible` | `Screen` |
| `menu_page`, `menu_open`, `comparison_open` | `TitleMenu` on the title screen, `Overlay` in a game |
| `disclosure` and its clears by hand | `Popover`, which a new overlay closes without code |
| `PrimaryView` | `Workspace` |
| `archive_open`, `history_open` | `MapRail` |
| `ProductionNavigation.details_open` | `ProductionRail` |
| `OrganizerInspector` resource | sub-state of `Workspace::Organizer` |
| `MapLens` variants | `MapLayer`; the metric, kind and good stay in a resource |
| `MoneyView` freight, books, company, diagram and measure flags | `MoneyMode` |
| `Perspective` session field | `Perspective` state |
| `WikiNavigation.current` with `archive_open` | `Workspace::Archive`; today a panel over the map |
| `WikiFetchState` and the other loader status types | the one status type of UI-07 |

These stay resources: `SessionPhase`, which one module already writes; lens settings; the road
layer and network sector; preferences; page numbers; the wiki's back and forward page stack; and
the two expand toggles of the economy panel.

## Saved workspace

The Director ruled on 2026-11-29 that the player's workspace in a campaign is saved in the
database: the last page, the bookmarks and the watchlist. The Director also ruled who writes
it: the client sends a save-workspace command over the pipe, and the engine process writes it.
The client gets no database write and no new database role. Nothing saves while no engine is
connected. ADR351 records both rulings. Stage 3 is the first stage that needs the command.

`babylon_meta.watchlist` exists. `babylon_meta.jumplist` and `babylon_meta.breadcrumb` exist
too; they hold the Archive's navigation history. `babylon-persistence` has typed reads and
replaces for all three, and no client code calls them yet. No table holds bookmarks, the open
page, the workspace or a rail.

These points are proposed and not ruled. Save only what sits under `Workspace`, the current
subject, the three lists and the open wiki page. Never save an overlay, a menu, a popover, the
comparison or `SessionPhase`. Restore is a request that the navigation reducer can refuse, and it checks the
known-only reader first (UI-09). Preferences for one machine go in a local file under the
personal state directory, where the client already saves which campaign to continue.

## The gate

`mise run check:client-interface` counts each measure in the production source of
`rust/crates/babylon-client/src`. `rust/crates/babylon-client/interface_gate.toml` holds the
ceilings. An enforced count must equal its ceiling. A count above the ceiling fails. A count
below the ceiling fails until the same commit lowers the ceiling, so each ceiling only goes down.
A ceiling can rise, and a measure can gain an exempt path, only with an allowance row that names
its Linear issue and reason.

| Measure | Rule | Ceiling | State | Falls at |
| --- | --- | --- | --- | --- |
| `colour_literals` | UI-05 | 26 | enforced | stages 2 to 6, as each screen takes theme tokens |
| `rounded_corners` | UI-05 | 6 | enforced | stage 6 |
| `mode_flags` | UI-01 | 26 | enforced | stages 2 to 4 |
| `deprecated_interaction` | UI-06 | 90 | enforced | stage 6 |
| `state_types_outside_navigation` | UI-02 | 0 | enforced | stays at 0 |
| `state_writes_outside_navigation` | UI-02 | 0 | enforced | stays at 0 |
| `modal_guard_tokens` | UI-03 | 239 | reported | stage 2, then enforced |
| `hand_built_nodes` | UI-06 | 204 | reported | stage 2, then enforced |

A reported measure prints its count and does not fail. The stage that supplies its replacement
turns it to enforced. `hand_built_nodes` stays reported after stage 1, because a client screen
cannot use the kit until the client depends on the crate. Stage 2 adds the dependency and turns
the measure to enforced. A lane that then adds a hand-built node needs an allowance row.

The gate also scans `rust/crates/babylon-interface/src`. A colour literal outside `theme/`, a
rounded corner and a deprecated `Interaction` name must each count zero there. The tool fixes
these at zero, so no ceiling and no allowance row applies. A missing kit root fails the gate.
`--list <measure> --kit` prints the counted lines.

Each measure counts spellings in text. `python3 tools/check_client_interface.py --list <measure>`
prints every counted line. A spelling that the expressions do not know passes the gate and still
breaks the rule. Add the spelling to the tool when you find one.

## Stages

Each stage is its own delivery under PER-372. A stage shows its screens in the real window and
compares them with the design system before the next stage starts.

| Stage | Delivery |
| --- | --- |
| 0 | This page, ADR350 and the gate |
| 1 | Theme tokens in the repository, a generated theme, the first kit widgets and a gallery |
| 2 | The cut-corner frame, menu list and dialog in the kit; the kit in the client; `Screen`, `TitleMenu`, `Overlay` and `Popover`; the title and pause menus on the kit; `WorldLive` replaces the repeated guard |
| 3 | `Workspace` and its rails; `Perspective` as a state |
| 4 | `MapLayer` and `MoneyMode` |
| 5 | One loader pattern and one subject identity |
| 6 | Each screen on the kit: organizer, production, observer |

Stage 1 added the crate and touched no existing screen. It did not add the crate to the client.

The Director ruled on 2026-11-29 that stage 2 starts now on this lane, and that stage 2 moves
the title and pause menus onto the kit. Stage 2 adds the dependency and both plugins, and shows
the kit beside the client's own plugins in the real window. Stage 2 changes 21 client files.
The households-and-homes lane changes 5 of them. That lane resolves those files, and converts
its own new flags and guards, when it merges.

Stages 3 to 6 change files that lanes in flight also change. The Director has not ruled their
order.
