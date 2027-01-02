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
names another Babylon crate. `babylon-client` depends on the crate since stage 2 and installs it
with `KitClientPlugin`. The state tree lives in `babylon-client/src/navigation/`.

## Rules

Each rule states when it binds. A rule that waits for a stage gives the interim instruction.

**UI-01. A mode is a state.** Which screen, menu page, overlay, workspace, rail or map mode is
showing is a Bevy state: `States`, `SubStates` or `ComputedStates`. Do not add a boolean whose
name ends in `open`, `visible`, `expanded`, `shown`, `hidden` or `collapsed`. Binds now. Add a
value to the existing enum for that choice in place of a flag.

The gate reads names, so it is a proxy. A struct field, a function parameter and a command
payload with such a name all count: pass the enum value. A mode under another name, such as
`enabled: bool` or an `Option`, passes the gate and still breaks this rule.

**UI-02. One module changes state.** State types live in `navigation/`. Only its reducer changes
a state, through `NextState` or `set_state`. A screen sends a command message and the reducer
decides the transition. Binds now. Stage 2 created `navigation/` and its reducer.

**UI-03. Input reads a derived state.** A system that must not run under a menu, splash or
comparison acts only in the derived `WorldLive` state. Binds now. A system with no change
detection, no `Local`, no message reader and no removal reader takes
`run_if(in_state(WorldLive))`. Any other system, and an observer, keeps the guard in its body
and reads `Navigation::world_live()`: a system that does not run does not advance its change
ticks, and its first run after the menu would see every change made under it. The old flags
`menu_open`, `splash_visible` and `comparison_open` are deleted. The gate holds their names at
zero outside `organizer/qualification_wire.rs`, which writes them as wire words.

**UI-04. An entity leaves with its state.** A menu, panel or dialog carries `DespawnOnExit` for
the state that shows it. A heavy scene, such as the map, hides by state and stays spawned.
Binds for each surface when it moves to the kit. The menus, the warning and the intro that
stage 2 left hand-built still hide by state and stay spawned.

**UI-05. The theme owns the look.** Colour, size, space, type style and stroke come from theme
tokens. In `babylon-interface` this binds now: a widget takes each value from `theme`, and the
gate holds colour literals outside `theme/` and rounded corners at zero. In `babylon-client` two
parts bind now. Do not write a colour literal outside `palette.rs` and `observer_theme.rs`,
which stay the client's colours until a screen moves to the kit. Do not round a corner: the
design has no radius. Size, space, type style and stroke bind for a client screen when that
screen moves to the kit.

A trade is drawn in the colour of its family, with the trade's name beside it, on every screen.
`trade_family::TradeFamily` gives the family of a trade, its name and its colour: materials and
power, factories and building, food, shops and services, care and public. A new trade joins a
family and brings no colour. Where a screen filters by trade, it filters by family.

**UI-06. Controls come from the kit.** Build a control or a frame from a kit widget. Kit widgets
use Bevy's headless widgets, `Activate` observers, and the `Hovered` and `Pressed` components.
Do not add a read of the deprecated `Interaction` component. The `Interaction` rule binds now in
both crates. The kit rule binds now in `babylon-interface`. In `babylon-client` it binds for the
title's home page and the pause menu, which are kit screens, and for each screen when it moves to
the kit. A control on a screen that has not moved stays hand-built with `ui::pressable()` and a
button component that an existing handler reads, and the gate counts the hand-built `Node` trees
and holds the count at its ceiling.

**UI-07. One loader pattern.** A read follows the wiki card contract in `wiki/card.rs`. Its key
is one committed observation: the campaign, the subject, the period, the foundation, the tick
identity and the view (`CardRequest`). Its result is rows, or missing with the reason, or refused
with the named refusal (`CardOutcome`). It never shows an invented value, a default or a zero.
One status type holds idle, in flight and failed, as `WikiFetchState` does. Binds now for a wiki
card: add one file under `wiki/cards/`, its module line and one registry line. Binds at stage 5
for the other loaders, which then take this form. Until then, do not add a status enum.

The closed turn on screen has one key, `TurnOnScreen` in `src/turn_on_screen.rs` (ADR578): the game,
the view, the period and what the store calls them. Build it with `TurnOnScreen::of` and nowhere
else. A loader's own key is that and what it asks for beside it, like a county or a household. It
sends for what it wants with `Errand` in `src/errand.rs` (ADR579), which keeps the read that is under
way and hands the answer back with its key. Don't spawn a task for a read of the store yourself.

What a whole turn holds is read once and shared. `TurnMoney` in `src/turn_money.rs` brings the
payments of the turn on screen as one graph of places and kinds, and the money map and the ties are
two pictures of it (ADR574). A screen that shows payments takes its picture from there, with the
kinds of `PaidFor`, and adds no query of its own. The laws that such pictures keep are in
`babylon-persistence/src/turn_graph.rs` (ADR571).

**UI-08. One subject identity.** The identity of a game subject is `ArchivePageRef` from
`babylon-persistence`: a subject kind and an id. The wiki and the Archive dossier use it now.
Each drawn thing that stands for a game subject carries it, and one resource holds the current
selection. Do not add a subject or selection type for one screen. Binds now for the wiki and the
dossier. Binds at stage 5 for the other screens.

That resource is `Selection` in `src/selection.rs` (ADR570). A screen reads what is picked there and
writes it there, by the thing's game identity and never by a row of a file. The county stands there
now, for every screen, and so do the picked workplace and the household whose receipt is open. A
thing is in one place: `pick` stands the player in its county, and `stand_in` another county lets
go of it. A screen that still keeps a choice of its own moves it there, and the commit that moves it
deletes the old copy.

The bar at the foot of every workspace (`src/glance/`) names what is picked, with one number of it from
each screen. A new screen gets a `Stop` in `glance/reading.rs`: its name, its workspace and what it says of
a plant, a company, a county and nothing. Take the number out of the reading that the screen draws, and give
words where there is none. Whatever stands at the foot of a workspace rises by `glance::RISE` to leave it its line.

A name on a page that stands for a thing in the game picks it: put `glance::named::on_paper` on the text node of the
name. It is the kit's `link`, and it stays lit while its thing is picked. A page adds no button that leads to
another screen: the bar does that.

A company's page is the plate `MarketPlate::Company` of the market, and `Navigate::ShowCompany` opens it for the
company that is picked (ADR570 S8). In the organization's view a screen says which company holds a workplace only
through `glance::Whose`, which knows it for the workplaces in the snapshot's `companies_there`. A screen that offers a
walkout takes the call from `organizer/call_there.rs`, so its forecast is the one on the cards of Where to strike and
its press drafts the same order.

A subject kind is retained or live (ADR354), and `ArchiveSubjectKind::retained` says which. The
Archive stores a page for a retained kind: county, place, workplace and organization. It stores
nothing for a live kind: agency, stoppage and class. A live subject has the same identity type. Its
id is the agency's actor id, `<organization actor id>-<called period>` for a stoppage, and
`<county FIPS>-<class tag>` for a class. Do not add a second identity type for a live subject, and
do not pass one to the Archive: each Archive constructor and the Archive reader refuse it. A live
subject has a wiki page and no Archive dossier page: the wiki reads no Archive for it, and the page
states a title, a question and a status of its own. A card of a live kind composes from its
request, which carries what the organizer's view holds of the subject (`OrganizerKnowledge`), or
reads the full observer's readers in the full view. A class card reads nothing: the request of a
class page carries the county's class hypergraph (`ClassReading`) from the client's one reading
of it (`class_graph/read.rs`), which the Classes workspace draws. The page takes it for its own
campaign, period, county, foundation and tick identity, in the full view only, and waits for that
one read where the client does not hold the graph yet. The Director accepted ADR354 on
2026-12-16, with its one exception to ADR353: normal play may leave out a card that only the full
view can read when the page's text already says so.

**UI-09. Perspective is a state.** The page states which view it shows. A play campaign opens
in the known-only view. An observer campaign opens in the full view. A full-view value never
appears on a known-only page. At the reader, the view is `ObserverVisibility`, and a wiki card
request carries it and cites it. Binds now. The Director ruled on 2026-11-29 that the view sets
the palette. Inside a game the `Perspective` state sets the kit's `Theme` resource, and no other
client code writes it. Outside a game the menus keep the play palette (ruling R3 of stage 3).
Development runs in god mode (ruling of 2026-12-03). The `GodMode` resource in `navigation/` is
on by default. At start-up `--god-mode` or `BABYLON_GOD_MODE` sets it, else `[debug] god_mode` in
the player's settings file (PER-414). The God mode row of the settings page changes it at once.
Out of god mode an organizer campaign in the full view switches back to the known-only view. In
god mode a play campaign still opens in the known-only view, and the player can switch it to the
full view. God mode makes more views reachable. It does not put two views on one page, and no
campaign request, save or hash reads it.

**UI-10. A screen answers a decision question.** Register each screen in
`crate::decision_surface` and state its question, as the constitution requires. Binds now.

## Theme and kit

Stage 1 created `rust/crates/babylon-interface`. Stage 2 gave it cut corners, a menu list and a
dialog, and moved two client screens onto it: the title's home page and the pause menu. The
section "A kit surface in the client" gives the rules for such a screen.

**Tokens.** `tokens.json` in the crate is the repository's source for each colour, space, size,
cut, stroke, shadow and type value. It carries the design system's token values.
`mise run interface:theme` writes `src/theme/generated.rs` from it, and
`mise run check:interface-theme` fails when the two differ. Do not edit the generated file. The
generator refuses a section, a token key, a style key or a shadow form that it does not know.

The Director ruled on 2026-11-29 that this file leads the design system. Change a token here
first, then update the design system from it. Seven tokens are here and not yet in the design
system's file. Five are sizes: `size-key`, `size-nameplate`, `size-plate-nameplate`,
`size-card-min` and `size-dialog`. Two are type styles: `body-sm-strong` and `readout-xs`. The
gold key's hover frame takes the ink colour here, and the design system owes the same change.

**Theme.** The `Theme` resource holds the play palette or the observer palette. A widget names a
`ColorToken` in a themed component, and the painting systems paint the entity when the theme or
the component changes. A widget builds text with `text::text` from a `TypeStyle`. The crate
embeds its fonts.

The public set `InterfaceSystems` orders the systems in `Update`. `Follow` holds each system
that changes a token or a text from state, such as the look of a key. `Paint` holds the painting
systems and runs after it. A system that writes the `Theme` resource runs before
`InterfaceSystems::Follow`. So does a system that writes `PartState`, `MenuListSelection` or
`RowUnavailable`. A later writer is painted one frame late.

The view badge takes its words from the theme: KNOWN ONLY in the play palette and FULL VIEW in
the observer palette. In the client one system writes the `Theme` resource:
`perspective_theme::follow_view` gives it the palette of the `Perspective` state inside a game
and the play palette outside one (UI-09). It runs after `NavigationSet::AfterInstall` and before
`InterfaceSystems::Follow`. The gallery writes its own `Theme`.

**Kit.** A widget is a function that spawns its entities and returns the root or its named
slots. These widgets exist: plate, card, well, HUD bar, view badge, chip, key, key hints,
missing state, ramp rule, menu list, menu dialog, statement dialog and link, which is a name that can be pressed. The key uses Bevy's
headless button and has five looks: rest, hover, pressed, focus and disabled. Add
`InterfaceThemePlugin` and then `KitPlugin`, after `DefaultPlugins`. The kit reads
`ButtonInput<KeyCode>`, so Bevy's input plugin must be present.

A widget carries a `TabIndex` only. The page root, or the plate of a dialog, owns the
`TabGroup`. A key outside a tab group cannot take keyboard focus. A disabled key stays in the
tab order and shows the focus ring, and it does not activate. `FirstFocus` marks the one entity
of a page or a dialog that holds keyboard focus when it opens.

**Cut parts.** The plate, the card, the key and the chip have cut corners. The kit draws each
frame, tab, block and shadow from the tokens at run time as a nine-sliced image. The crate ships
no image file for them. `PartState` on the root of a plate or a card sets its frame and tab:
neutral, selected or critical. A plate takes a body padding, `Padded` or `Flush`, and can have
a footer. A flush body needs a title, and the kit panics without one.

**Blocks.** A block is a control that stands proud of its plate. `CutBlockSpec` names its edge, its
face, a wash and a rise, and the kit draws it as it draws a frame. The rise says the state: lifted
under the pointer, down when it is pressed, latched while it is the choice made, flat while it is
shut. A client screen does not write the spec. It gives the control `ui::block(accent)` and sets
`Block` to say how the control stands, and `ui/block.rs` draws it. Do not write a state as a word
after a control's name, and do not write a control's `BackgroundColor` or `BorderColor`.

**Plates of the client.** `ui::plate()` holds a screen's part, `ui::glass()` lies over the map and
`ui::sheet()` is printed paper. A screen that is still laid out by hand takes one of the three.

**Cards.** `CardStock` is what a card is made of: handbill, form, ticket, clipping, bill, index
or pamphlet. ADR410 gives each kind of card its stock. `print_face`, `print_strip` and `print_back` in
`kit/card_face.rs` print a card on the node that keeps its place. `CardMotion` moves the drawing
and never the place, so the pointer and the layout do not feel it. It triggers `CardCue` when a card
lands, and the client plays the sound. `kit/card_table.rs` lays cards out, and its `gauge` prints a
bar on one: how far something gets toward a mark, at least and at most. `PrintedStock` stretches
a sheet over a panel of any size, and `CardStock::panel_margins` keeps the words clear of what is
printed at its edges. The sheets, the glyphs
and the sounds are made by `design/bevy-assets/cards/make_cards.py`, and `cards.toml` beside it
pins them.

**Φ, the sign of imperial rent.** `imperial_rent(ImperialRent { worked, worth, bright, lost }, side)`
in `kit/imperial_rent.rs` is the one sign of imperial rent, wherever it is shown (ADR413). Give it
the hours worked for a wage (V), the hours the pay is worth at the world's average pay (W), how
brightly it burns and the share of Φ lost, and change the `ImperialRent` component to move it. `side` is the
whole picture with its glow: the iron is seven eighths of it high, and it reads down to 48 pixels.
Write the number in words beside it. Take W and Φ from the class rules' reading and work out
neither, so that the sign and the class line agree. Where the reading has no hours, draw no sign.
`organizer/empire/sign.rs` lays it over the home map with the county's hours, and it opens the head of
the empire (`organizer/empire/plate.rs`), where it is the great eye (ADR414). `empire/reading.rs` says
what each part of that plate reads, with no system in it. A figure that the page of the world abroad
doesn't hold is not drawn, and no screen says that the two jaws hold the same.
Φ alone may glow, have depth and move by itself. Give nothing else that look.

**The camera.** A scene that turns takes its pose from `orbit::Hand`, which reads the mouse and the keys,
and draws to its part of the window with `orbit::draw_to` (ADR576). It keeps its own pose and bounds, and
reads no mouse of its own. The map alone stands behind a gate of its own, for the organizer's desk.

**Tables.** A board whose cards lie on the table takes the whole window: `organizer/table_room.rs`
lays the wood and makes the room for Contact and for Doctrine. Add an inspector to `place` and `make_room` there and
call `table_room::boards` for the next one.

**Rules.** A rule of the game is told by a tooltip over the thing it rules, not by a paragraph on the
screen (ADR410 L8). `organizer/contact_tips.rs` does it for Contact, `organizer/doctrine_tips.rs`
for the lines and `Tip::Arrows` in
`classes/tooltip.rs` for the class arrows. Keep on the screen only what the player cannot undo.

**The plate of the classes.** `classes/scene.rs` hangs one printed sheet behind the graph
(`PlateSheet`) and gives every body a contour. Every colour there is a printing ink of
`observer_theme.rs`, deep enough to read on paper, and the camera's own tone mapping is off so that
an ink on the plate is the ink in the file. A label stands on a slip of the same paper. The classes
carry their names; `classes/callouts.rs` sets every other name at the side with a ruled line.

**Its other side, the topology.** `ClassesPlate::Standing` shows where a county's people stand (ADR500) and what they
gave the turn's hours to (ADR573). One read brings the class graph and the hours: `ClassGraphReading::topology()`.
`classes/standing.rs` and `classes/topology.rs` say what a reading holds and where each part goes, with no system in
them. `classes/things.rs` keeps the `Picture` that both views draw and the bar reads, `classes/wells.rs` draws the plate
and the names, and `classes/topology_card.rs` writes the card beside it. The organization's own view is the same picture
over the workplaces that it knows from the inside (`KnownTopology`), so take what you show from `Picture` and never from
the full reading. A part is placed by a count and never by a force. Hang what you add under `WellsRoot`, which carries
the scale, and name a group by its `FinalDemandPrincipalId`: a new period replaces the parts, so an entity or an index
does not last. A tie is shown and no rule reads it: keep a screen from saying that a tie changes what happens. Φ carries
no figure there where a part of the county's hours is missing. `Navigate::TurnPlate` turns to the next side.

**Everybody's hours.** `ClassesPlate::Day` shows the 672 hours of a turn from the Earth down to a household group
(ADR573 H9). `classes/day.rs` says what each row holds and `classes/day_sheet.rs` draws it. Every level is the sum of its
parts, so add days with `Everybody::sum` and never average an average: `day::each` divides once, at the end. What pay
buys back comes from `Everybody::buys_back`. The county is the one of the selection, and only the level over it is kept
apart. The hours are read from the view that the game saves of each closed turn (`SavedReadings::county_day`), so a
county opens without the books of the whole world. `ClassesCommand::Show` opens the workspace on any side of the plate, and the bar has a cell for the topology and
one for the day.

**What we ask of our members.** The foot of that sheet sets the hours a turn that each member household gives, and where
the hours left over go (ADR573 H14, R261231). `organizer/members_hours.rs` reads the view and writes the one row of the
meeting's order, and `classes/members_band.rs` draws the keys. The most that can be asked is
`OrganizerMembersHours::most`: never write a number of hours into the window. `OrganizerAction::MembersGive` is the one
organizer action that a screen of Classes may write, and it changes the draft.

**Its last side.** `ClassesPlate::Ties` shows what ties a place to every other (ADR522). `classes/ties.rs`
holds the numbers, with no system in it, `classes/ties_read.rs` takes them (the payments from `TurnMoney`, the people
read after), and `classes/web.rs` draws the gates. The county is the one the player stands in (`Selection`). To open the web of a county from another screen, send
`ClassesCommand::Web`, or `ObserverCommand::CountyWeb` for the selected one. A county that shares its books
opens as the place that holds them, so name it with `place_name` and never by the county alone.

**Adding to a screen that already wears the look.** Use these pieces and bring no colour, border or
painter of your own.

- A line of news goes in `workspace_copy::bulletin`. Write one plain sentence on what happened, and
  leave the figures to the board that holds them (ADR410 L10). `partner_copy::plain` tells a report
  in a sentence, for the dispatch and for the county's panel.
- Write a button, a card and a status in the player's words: what we do, what it lets us do, what we
  do not know yet (ADR410 L11). `doctrine::lets_us` says it for a line of the tree, and an act that a
  first turn needs goes in `organizer/next_move.rs`.
- A new practice takes an arm in `action_style::choice`, `glyph` and `stock`. Its card, its glyph and
  its accent follow on every page.
- Words on a board are `ui::text` in `theme::PAPER`, with `ObserverFontRole::Display` for a heading. A
  control is `ui::button`. Words on a printed sheet are `theme::PRINT`.
- A reading that takes a sheet of its own takes an arm in `report_view.rs`, where the paper is chosen.
- The button that opens a board goes on one of the four `SHELVES` of `organizer/board.rs`. A shelf with
  no board to open hides its heading.
- A group of a county's households is named by `household_names::plain`, and never by its budget's key.
- A flow, a class or an owner in the class hypergraph takes its colour from `visuals::medium_colour`
  or `scene::class_colour`. A new medium takes a named colour in `observer_theme.rs`.
- A colour that means something new is a token in `tokens.json`, and
  `tools/generate_interface_theme.py` writes it into the kit.

**Menu list.** `MenuListSelection` on the list root is the one selection. `RowUnavailable` on a
row is the one switch for its availability. Do not write `InteractionDisabled` on a row: the
kit panics when the two differ. The list root is one tab stop and takes Up, Down, Home, End,
Enter and Space. A row sends Bevy's `Activate` on Enter, on Space or on a press. `Activate`
does not bubble. Put your own component on each row, observe `Activate`, and read the entity of
the event.

A key that the list or a dialog handles goes no further. The kit stops its focused-input event
and clears the key from the just-pressed set of `ButtonInput<KeyCode>` for that frame. A reader
of `pressed()` or of the raw key messages still sees the key.

**Dialog.** A dialog is a UI root with no parent, and its backdrop covers the window. Do not
give the root a parent: the kit panics. One dialog is open at a time, and the kit panics on a
second. Each dialog of the game must therefore be a value of the `Overlay` state. The caller
despawns the dialog. Put the state-scoped despawn marker on the root itself. Escape on a menu
dialog triggers Bevy's `RequestClose` on the root. Escape on a statement dialog activates the
safe key. The kit keeps keyboard focus inside the dialog while the dialog lives. A menu dialog
has a status line under its list: the entity `MenuDialogSlots.status`, marked `DialogStatus`. The
caller writes its `Text`, and its wrapper takes no room while the text is empty.

**Gallery.** From `rust/`, `cargo run -p babylon-interface --example gallery` shows the kit in
one window and needs no database. It has six pages: `parts`, `menus`, `dialogs`, `cards`,
`rent`, which shows Φ in made-up readings, and `tables`.
`--page <name>` opens a page, and the keys `1` to `6` change the page. On `dialogs` the
`D` key changes between the menu dialog and the statement dialog. `--theme observer` opens the
observer palette, and the `T` key changes the palette.

`--tour` runs the tour of the opened page. The `cards`, `rent` and `tables` pages have no
tour. The tour writes pointer and keyboard input inside
the program and does not move the pointer of the desktop. It first prints the size of the
page's content and the size of the window, and it fails when the content does not fit. At each
step it prints the state that the real components report, and it exits with code 1 when a step
does not report its state. The tour does not judge the picture: capture the window at each step
to see the look. A script that runs a tour must find the `tour: passed` line and exit code 0.

The kit does not have these parts of the design system yet:

- Structure: frame, tabs, popover, scroll area and inspector.
- Data: gauge, signal row, wiki link and load states.
- Input: text input, checkbox, radio and slider.
- Bars: context strip and phase readout.
- Marks: icons. An unavailable row has no absent mark, and a critical tab has no warning mark.

The kit also owes this work:

- Accessibility. No part sets a role or a name. Bevy does not re-export `accesskit`, and the
  dependency fence of the crate allows Bevy only.
- A list whose rows come and go. A selected row that is despawned panics. The label and the
  count of a row cannot change after the spawn.
- More than one dialog at a time.

The Director approved the look of the kit on 2026-11-29 with one condition: the cut-corner
frame exists before a client screen takes the kit. Stage 2 built it. Bevy compiles the drawing
pipeline of a gradient and of a sliced image when each is first used, so a cut part is blank for
about half a second in a new window. The client warms those pipelines with a plate it spawns at
start-up (see the next section). Add a part when a stage needs it, and add it to the gallery in
the same change.

**Tables and charts.** `kit/table_row.rs` lays a line of a table that can be pressed: `table_heading` over the table and
`table_row` for each line, with the same `TableCell` widths, so their columns meet. `RowChosen` keeps the line lit whose
subject shows beside the table. `kit/columns.rs` draws a figure over time as columns on one line, `mark` a hair line
across it, and `bar` a sum beside another by one scale. The caller writes the cells' texts and redraws a chart whole.

## A kit surface in the client

A kit surface is a screen or a dialog of the client that is built from the kit. The title's home
page (`src/title_home.rs`) and the pause menu (`src/pause_menu.rs`) are kit surfaces. The client
installs the kit with `KitClientPlugin` (`src/kit_surface/`), after `DefaultPlugins`. These rules
bind a kit surface:

- **Declaration.** The root of a kit tree carries `KitSurface(SurfaceId)`. One system gives every
  `Text` and `ImageNode` under that root that declares none the `DeclaredSurface` that UI-10
  requires. A kit part
  never carries the client's declaration itself.
- **Lifetime.** A kit surface is spawned on entering the state that shows it and carries
  `DespawnOnExit` for that state (UI-04). The title's illustration is the exception: it stays
  spawned and hides by state.
- **Keyboard.** While a kit surface is the modal one, the client's focus policy names no modal
  root. The kit's plate owns the Tab trap, and the kit's dialog keeps the keyboard. A page that is
  not a dialog keeps the keyboard on its own list itself, when nothing holds the keyboard
  (`title_home::keep_focus_on_list`). After
  a dialog, the pause menu remembers the control that had the keyboard when it opened from the
  live game and gives it back on Resume. If there was none, or it is gone, the world has the keys.
- **Order.** A system that writes `Theme`, `PartState`, `MenuListSelection` or `RowUnavailable`
  runs before `InterfaceSystems::Follow`. The client orders `Follow` after `ObserverSet::Paint` and
  `NavigationSet::AfterInstall`.
- **One dialog.** A second `DialogRoot` panics, so every dialog belongs to one `Overlay` value.
- **One selectable row.** A menu list needs one row that can be selected, so an action that must
  stay possible, such as Quit, stays available.
- **Activation.** Read which row was activated from the entity of the `Activate` trigger, never
  from `MenuListSelection`. A row activates on press. The row machinery that the home page and
  the pause menu share is in `src/observer_title.rs`: `TitleControlsPlugin`, `Standing`,
  `status_sentence`, the `Activate` observer and the upkeep of each row's availability.
- **Warm-up.** `KitClientPlugin` spawns a kit plate behind the warning screen at start-up, and it
  leaves with the warning. The plate holds a sliced frame, a cut shadow, a nameplate tab and
  a ramp rule, so the pipelines of a sliced image and of a gradient are first used there, before
  the title shows.

## The state tree

The agent designed this tree from the traced code on `dev` at `56483608e` and the in-game wiki
lane at `5702fcec6`. A stage can change a name when the code shows a better one. Change this
page in the same commit.

```text
Screen                          replaces OpeningStage and splash_visible
├─ Warning
├─ Intro                        the Production stage, renamed
├─ Title
│  ├─ TitleMenu                 Home · SavedGames · Campaigns · Settings · Comparison
│  └─ Launch                    Idle · Pending; replaces launch_pending
└─ InGame
   ├─ Overlay                   None · PauseMenu · Settings
   │  └─ Popover                None · TimeControls · LensPicker · InterfaceTour (exists while Overlay is None)
   ├─ MapLevel                  Country · State(one state); how close the World map stands (ADR520)
   └─ Workspace                 built at stage 3; replaced PrimaryView
      ├─ Map
      │  ├─ MapRail             Inspector · Dossier · History; built at stage 3
      │  └─ MapLayer            Relationships · Money · Readings; not built yet
      │     └─ MoneyMode        Unscoped · Flow · Freight · CountyAccounts · Company; not built yet
      ├─ Production
      │  └─ ProductionRail      Closed · Readings · History; built at stage 3
      ├─ Organizer
      │  └─ OrganizerInspector  Closed · the twenty-three readings · History; built at stage 3
      ├─ Classes                the class hypergraph of one county (ADR342)
      │  ├─ ClassesRail         Closed · History
      │  └─ ClassesPlate        Economy · Standing · Ties; the side of the plate (ADR500, ADR522)
      ├─ Circulation            the money and the work of the whole country (ADR524)
      │  └─ CirculationRail     Closed · History
      └─ Market                 what every company's shares cost
         └─ MarketRail          Closed · History
Perspective                     FullObserver · PlayerKnowledge; a root state, built at stage 3
```

Four keys and their buttons open a workspace, from any other: M the map, P the workplaces, G the
classes and Y the money (ADR575). They work with a button in focus too, and a text field keeps its
letters. P opens the production view in the full view. In the organization's own view, which has no
books, it opens "Where to organize".

`MapLevel` stands beside `Workspace` and not under `Map`, because the open state outlives a visit to
another workspace. `Navigation::open_state()` gives it. A control sends
`ObserverCommand::OpenState`, `OpenSelectedState` or `WholeCountry`, and the command handler asks the
reducer and records the way back. The open state holds the selected county: code that selects a
county sends nothing, because `map_level.rs` opens the state of a county selected outside the open one.

The wiki page is not a workspace. It is a panel that shows with `MapRail::Dossier` (ruling R1
of stage 3). A link that opens a wiki page from another workspace asks the reducer for
`Place::Map(MapRail::Dossier)` and writes `WikiPageRequested`: the organizer's
`OrganizerAction::OpenWikiPage` and the Classes workspace's `ClassesCommand::OpenPage` do so. The
county's dossier and a subject page carry the "Archive wiki" control, which answers the keyboard
and the mouse.

A wiki page paints what a reader needs once. Cards that share one missing reason or one refusal
state it once, and the first of them says how many other cards it stands for. One line under the
cards cites the view and the period, because every card of a page reads the page's
one request. A template places a card that only the full view reads with `full_view_card`, beside
text that states that limit. The known-only page paints nothing in that place while the card
holds no rows (UI-09), and the card's refusal stays in its data. The question line says that the
Archive page is being read only while a read is in flight. An Archive with no page of the subject
is an ordinary answer and is not painted as a fault. A page whose read is under way shows its own
text at once, up to its first card, with the line that says it is being read under it: a template
needs only the title, the view and the period.

The cards zone is in the body face, because it holds prose and names. Bevy's exact face holds
U+0020 to U+007E only. A test in `wiki/page.rs` reads the shipped faces and fails when a page
text holds a character that its face lacks. The open page lies over the map: `WikiPageCover`
keeps the wheel and a drag over the page from the map's navigator. A newly opened page starts at
the top, and a repaint of the page already shown keeps the reader's place.
The page's controls stand over the part that scrolls (`WikiPageBody`), so Close is in view however
long the page is. Escape closes the open page first, and the menu opens at the next press.

Money is rounded for reading everywhere with `human_numbers::money`: `$91.1 million` and
`$2.4 billion`, whole dollars from $1,000, and cents only under that, as for a wage. Under ten
cents it keeps two significant figures, so a small price never reads as nothing. The stored number
stays exact. No page prints an identity code: a good, a workplace and a company go by name, and
codes stand only in the folded technical evidence.

A tooltip (ADR353, ADR354) reads only what the client holds in memory and never the database. A
tooltip key is an opaque string: a screen spells its own keys and resolves them. The body and the
page mark of a link come from `src/tooltip.rs`, which every screen's tooltips share. A click on a
link closes every box (`TooltipState::close_all`). A screen whose tooltips show full-view values
closes them when the view no longer shows those values (UI-09), as `classes/tooltip.rs` does.

A box never covers the anchor it opened from while a side of the anchor has room for it. The kit
opens a box under its anchor, else above it, else to its right, else to its left, `SPACE_4` away,
so the pointer reaches the box inside the close delay. The size of a box is known only after
layout, so the kit spawns a box hidden, and shows it in its place once two updates measure the
same size. Where no side has room, the box is moved into the window over its anchor, and a click
on the box where a covered link lies asks for that link's page.

The kit does not limit the height of a box. A screen therefore keeps each box short. A tooltip of
the Classes workspace lists the four strongest ties of its node, says how many more there are,
and ends with the link to the class's wiki page, whose card lists every tie. A tooltip line puts
its count before its link, because the pieces of a line wrap as wholes and a piece must not open a
line with punctuation. The class reading counts the household nodes of the graph, and each is a
household group (ADR342): the tooltips, the class cards and the class page name that count
"household groups".

`MoneyMode` values carry their choice: `Flow` holds money or labour, and map or Sankey.
`Freight` holds map or network. `Company` holds parent, consolidated or investment. These are
the eleven legal modes of the money map.

Two derived states replace repeated conditions. `WorldLive` is `Screen::InGame` with
`Overlay::None`. `Comparing` is the comparison page of the title menu.

Stage 2 changed the drawn tree in two places, from the traced code. Starting a campaign is a
mode of the title screen, so `Launch` is a sub-state of `Screen::Title`. No route in the
interface reaches a comparison during a game, so `Overlay` has no comparison value.

The organizer's interface tour (PER-336) is the `Popover::InterfaceTour` value, not an overlay:
the tour points at the live workspace, so the world stays live under it. `Navigation::touring()`
reads it, and `Navigation::world_takes_input()` is false while it shows, so the map and the
production view take no pointer or key. Three intents move it: `OpenInterfaceTour`,
`CloseInterfaceTour`, and `ReplayInterfaceTour`, which leaves the settings overlay first. The
table refuses `TogglePopover` and `ClosePopover` while the tour shows, so no other popover
replaces it.

`Screen::Title` can hold a loaded campaign. The pause menu's "Main menu" and the "Observer
campaigns" control go to the title and keep the world, and "Continue" returns to it. One
`Navigate` message carries each intent to move in the tree, and one reducer in `navigation/`
allows or refuses it.

How the tree works in code:

- `Navigate` is the one message that asks for a move. The table of allowed moves is
  `navigation/table.rs`. The reducer refuses any other move and counts the refusal.
- The reducer runs at three points of `Update`: `NavigationSet::AfterInput`, `AfterReceive` and
  `AfterInstall`, each after the `ObserverSet` of that name. Order a system that sends an intent
  before one of these points. An intent sent after `AfterInstall` applies in the next frame.
- A system reads the position through the `Navigation` system parameter, and a pure function
  takes a `NavigationSnapshot`. `Navigation::is_changed()` is the change signal: a system that
  repaints only on a change, and whose output depends on the position, asks it.
- `organizer/qualification_wire.rs` derives the control protocol's state words from a snapshot.
  No other production file names those words.
- A comparison that closes because the session's context changed under it enters the game
  (`Navigate::ComparisonInvalidated`), whether or not the session can continue. The old flags
  did the same by a fall-through. The Director has not ruled on it.

Stage 3 built `Workspace`, its three rails and `Perspective`. These points say how they work:

- **A place.** `Place` is a workspace with its rail, as one value: `Place::Map(MapRail)`,
  `Place::Production(ProductionRail)`, `Place::Organizer(OrganizerInspector)` or
  `Place::Classes(ClassesRail)`, and so for each later workspace. One intent,
  `Navigate::Show(place)`, moves the workspace and the rail together. One rail shows at a time.
- **A rail forgets.** A rail takes its default when its workspace is entered, and the workspace
  is taken anew when the game is entered: the organizer's for an organizer campaign and the map
  for any other (ruling R2). `Navigation::scene()` gives that workspace outside a game, for a
  system that draws the world behind the comparison page.
- **History** is a value of each rail. In the organizer's workspace it is
  `OrganizerInspector::History` (ruling R4): the board's Trends button opens it, opening an
  inspector closes it, and Back closes whichever is open. It is not a reading:
  `OrganizerInspector::is_reading()` is false for it, and the board under it takes input.
- **The meeting** (PER-401) is the reading `OrganizerInspector::Meeting`. The board's
  "Organization meeting" button opens it with `Navigate::Show`, at the live period of a
  campaign that keeps an organization book. Its word in the control protocol is `"Meeting"`.
  The answers stay in the personal draft, and a reviewed ruling carries them. In god mode the
  reading adds the contract's rule and consequence texts. `organizer/meeting_cards.rs` lays a
  card for each act and each unanswered detention, with its two answers under it, and a
  membership card for each member the notice names. "Pay support" and "Absorb" answer a
  detention, and the ruling's meeting order carries the supported members. A detention that
  allows no support offers neither. A member's card names them to learn (ADR503), and a cadre's
  takes them off the job or sends them back, beside what the job pays (ADR505); the order carries
  both. Under the cards the reading adds up the answers and lists each member's cold contacts.
- **The events** (PER-381, ADR340) are the reading `OrganizerInspector::Events`. The board's
  "Events of the period" button opens it with `Navigate::Show`. It lists the events of the
  viewed period and what each came after. The read is the full observer's, so the reading
  shows events only in the full view, and the known-only view names the refusal (UI-09). In
  god mode a decision shows its stored body, and an event shows its draws and identities.
  Two bodies have a typed panel (PER-403, `organizer/decision_panel.rs`): City PD's detention
  shows "Who was chosen", the ranking it chose from with the chosen member marked, and the
  State's adoption of a tree node shows "Formula", the threat now against the threat at its
  last adoption. Any other body shows its fields.
  Outside god mode a decision is only its kind (E16 of the events design). Its word in the
  control protocol is `"Events"`.
- **The closing report** (PER-403) is the reading `OrganizerInspector::ClosingReport`. It
  opens once when an organizer campaign completes, through the board's own action, and the
  board's "Closing report" button reopens it. It reads the session and the last committed
  organizer snapshot. A value the client does not hold is stated as not known, with the
  reason (UI-07). Its word in the control protocol is `"ClosingReport"`.
- **The strike fund** (PER-403) is the page `OrganizerInspector::StrikeFund`. The board's
  "Strike fund" button opens it at the live period of a campaign that offers a call of a
  stoppage. It answers "How long can we pay the members who stop?" from the committed organizer
  view. One sentence says how long the fund lasts if every member household stops, and five
  cards (`organizer/fund_cards.rs`) say what we have, the dues in, the strike pay out, the
  pay a strike would cost us and what else the money pays for; the rules are in boxes. The view
  has no hours for members who joined at work, so with such members everyone's pay is told from the
  dues of the period that closed, which are a share of it. What came in and went out comes from the
  closed period's committed receipts, and the closing report repeats them for the final period.
  A figure the view does not carry is stated as not known, with what is missing (UI-07). Its
  word in the control protocol is `"StrikeFund"`. The news of a period says what the fund paid in
  strike pay (`strike_fund::paid_news`).
- **How a strike ended** (`organizer/strike_over.rs`) is the page `OrganizerInspector::StrikeOver`. It
  opens once by itself in the period in which we learn that a strike of ours was won or lost. The
  pages of what is decided (`organizer/ending.rs`) open one after the other: a strike's end, a vote on
  our bill, a count; and a notice of a detention waits for them; the board's button reopens it in that period. One
  sentence says the result, over a picture of its own for a win and for a loss. Under it stand the
  members whom the books show walking out, by the strike pay they drew, and nobody else. Four cards
  say what it brought, how the walkout went, what it cost us and what comes next.
- **A gift under review** (`organizer/aid_cards.rs`): over the paper of a plan for local aid or remote
  solidarity, one sentence says what may go and to whom, and that nothing would go where the givers
  have no food to spare. Four cards say what the food takes, who pays the money, who gets it and
  when, and what we ask of them after. A plan already set shows the same cards.
- **A strike that spreads** (ADR506): the calls of the standing strike are read through
  `strike_sites::standing_calls`, never from `view.strike` alone, which holds the first one. The page,
  the news and the review of calling it off name every workplace it stands at. A card whose workplace
  the strike stands at sends members who work elsewhere to it, or brings them back
  (`strike_sites::help_at`, from `view.strike_help`).
- **An ask people aren't ready for** (`strike_sites::out_of_reach`): a strike can win only with an
  ask that needs more agitation than there's been. Where to strike then says so on the card and in
  its first sentence, and the home screen sends the player to agitate, not to call.
- **A crew about to leave** (`organizing_demand::runs_out`): a crew leaves in the fourteenth period after
  the organizer last talked at its workplace, where nothing is won and no strike of ours stands. The home
  screen names it three periods ahead, over the control that opens Where to organize. In the last period to
  go back in it is the next move, except where a strike can be called.
- **Where to organize** (ADR360) is the reading `OrganizerInspector::OrganizeSites`. The
  board's "Where to organize" button opens it at the live period of a campaign that captured the
  workplaces of its county. It answers "Where do we organize next, and what do we know of each
  workplace?": each workplace of the county by its label, our members' households there, the
  period we investigated it, and the forecast of a call there (W, L, L against W and whether each
  ask wins). The known view shows the forecast only where we have investigated or have members;
  the full view in god mode shows it at every workplace (UI-09). A forecast the view does not
  carry is stated as not known (UI-07). Under each workplace, "Investigate" and "Organize here"
  draft the act there; drafting one closes the reading. Its word in the control protocol is
  `"OrganizeSites"`.
- **The City PD detention notice** (PER-403) is the reading `OrganizerInspector::Detention`.
  A detention of a member that begins in the live period pauses play, as a new City PD
  check-in does, and the reading opens once through the board's own action. The board's "City
  PD detention" button reopens it while the meeting notice names a detention or cold contacts.
  It answers "What did we lose, for how long?": who was taken, from which period, the periods
  left, the release, and each member's cold contacts with the period they open again. It gives
  no sign of whom City PD watches. Its word in the control protocol is `"Detention"`.
- **The doctrine and State trees** (PER-403) are the reading `OrganizerInspector::Doctrine`.
  The board's "Doctrine and the State" button opens it at the live period. It answers "Which
  line do we declare, and what can the police do to us now, as far as we know?". It draws the
  practice contract's doctrine catalog: four trunks of three nodes, each with what it requires,
  excludes, costs and grants. In a game that plays the tree the page studies a node or takes it
  up. A node with no work in play is "not open yet" and costs nothing (ADR411 N1,
  `DOCTRINE_NOT_OPEN`): the change that gives it its work takes it off that list. It lists the six nodes of the State's tree in
  line order and names a node only when the organizer view says City PD has used it on the
  organization. The client receives no holding of the State, so the full view keeps that rule
  and says so (UI-09). Its word in the control protocol is `"Doctrine"`.
- **The campaign** (ADR364, elections and government design G.3) is the reading
  `OrganizerInspector::Campaign`. The board's "Campaign" button opens it at the live period of a
  game that holds the county's government. It answers "Which road do we take for each seat, whom
  must we reach before its count, and what does it cost us?": each seat with its holder and line,
  the cycle's dates with the periods left to each, our hours and fund, our programme, filings,
  door order and reach, a petition's signatures against the statute's minimum, the roads and the
  closed road of a new party, and each count the page holds, opened on its rows.
  `organizer/campaign_cards.rs` lays the dates, the programmes, the doors, the members' hours and
  the seats as cards, with the campaign's acts under them (declare, file for a seat on each open
  road, canvass, send the members to doors or back to work). An act the contract would refuse has
  no button, and its card says why by the refusal's name. `organizer/sheets.rs` is the card that
  this board, the meeting and Where to organize share: use it for a new board. The
  known page comes on the organizer's snapshot; in god mode the full view reads
  `ObserverEconomyReader::county_government` (`organizer/government_read.rs`). A value the page
  does not hold is stated as not held, by name (UI-07). Its word in the control protocol is
  `"Campaign"`.
- **Jails and prisons** (ADR450 to ADR452) is the reading `OrganizerInspector::Prisons`. The
  board's "Jails and prisons" button opens it where the world holds one. It answers "Who is held,
  who stands with them, and where do our members' hours do the most?": one sentence on how things
  stand, and `organizer/prisons.rs` lays a card for each of the four places that press (ours,
  those that have risen, the most crowded) with the orders that send our members' hours there.
  "Every jail and prison" (`OrganizerInspector::PrisonRoll`) lays a card for every place. The
  rules of an uprising stand in boxes over their headings (`organizer/rule_boxes.rs`). How many
  are organized inside, and how prisoners stand against guards, show at the place where our own
  members work and in the full view alone (UI-09). The period's news tells an uprising that
  began, stands or ended. Its words in the control protocol are `"Prisons"` and `"PrisonRoll"`.
- **The land** (ADR440, ADR441) is the reading `OrganizerInspector::Land`. The board's "The land"
  button opens it at the live period of a game whose farms stand on land. It answers "How much
  soil does farming leave us, and whose soil does this country eat from?" from the committed page
  of the land. `organizer/land_cards.rs` lays a card for common land, one for the country as a whole, one
  for Michigan and the states most worn, and one for each region abroad that is worn. Common land's card drafts the members'
  standing order: to tend it, or back to their workplaces. The hours they gave come from the
  organizer view, and the soil they put back and the food they grew from the page.
- **Tenants and landlords** (ADR430, ADR434) is the reading `OrganizerInspector::Tenants`.
  `organizer/tenant_cards.rs` lays a card for each landlord, one with a rent strike first and then
  the one that lacks the fewest homes to win, with the orders its tenants can take now. Under them
  stand the county as a whole and each kind of landlord that is too many to meet, without orders.
- **The government** (ADR364, design G.3) is the reading `OrganizerInspector::Government`. The
  board's "Government" button opens it. It answers "Who holds the county, what law is in force
  over us, and what can our seats do this period?". `organizer/government_cards.rs` lays what a player
  can act on first: our seats, each bill of our programme with the control that moves it, what a bill
  needs, the last vote and the county's money. The law the game follows, and any law the county made,
  stands on cards below. Laws nothing in the game follows yet, Michigan's election law and the closed
  roads are folded into boxes over their headings. The record under the cards holds the roll call seat
  by seat, the lapses, and the county's ledger, which a seat opens.
  Its word in the control protocol is `"Government"`.
- **How the commission voted** (ADR364, `organizer/county_vote.rs`) is the page
  `OrganizerInspector::CountyVote`, in the period in which the commission votes on a bill of ours, or
  drops it because we hold no seat. The result stands over a picture of its own, for a law and for a
  bill that failed or that Michigan voids. A slip for each seat shows whose it is and how it voted. Four
  cards say what changes and for how many people, how the vote went, what it took and what comes next.
- **How the county voted** (ADR364, design G.3) is the reading `OrganizerInspector::Election`. Its head
  (`organizer/election_page.rs`) is laid the same way: the seats we won, a slip for each seat with the
  votes, what the seats let us do, whom we reached and what comes next. A
  count that is news in the live period, the primary's or the general's, pauses play and opens it
  once, as a detention does; the board's "How the county voted" button reopens it while a count is
  news. Under the head stands the count: each seat's count by row (kept, switched,
  without an hour, stayed home, never reached) and, after a primary, each line's nominee. It has
  no action. A god-mode event page opens the county's decision bodies (a count, the incumbents'
  filing, a roll call, a row of law, a lapsed bill) on their rows
  (`organizer/county_government_panel.rs`). Its word in the control protocol is `"Election"`.
- **The agitation readiness lens** (PER-403) is the value `MapLens::Readiness` of the World
  map's lens, in `map_readiness.rs`. The key `8` and the lens picker's "Readiness [8]" control
  choose it, and an organizer campaign reaches it on the World map in either view. It answers
  "Where are people ready to act with us, and how ready?" from the rows of readiness on the
  committed organizer view: it draws the hexagon of each H3 cell that holds readiness in one
  of five hard bands (1, 2-3, 4-6, 7-9, 10-16), by the highest class standing there. The map
  legend names the bands in their colours and reads the cell under the pointer or the clicked
  cell. A campaign with no organizer's view, and a period the view is not of, are stated as
  not known and draw nothing (UI-07). The band colours are `READINESS_BANDS` in
  `observer_theme.rs`. A cell's boundary comes from `H3CellId::boundary_degrees` in the
  kernel, projected to the atlas's EPSG:5070.
- **The soil lens** (ADR440) is the value `MapLens::Soil` of the World map's lens, in
  `map_soil.rs`. The key `9` and the lens picker's "Soil [9]" control choose it. It answers
  "Where has farming used up the soil?": every county wears its state's reading, how many of
  every 10,000 parts of the soil its farms opened with are gone, from the committed page of
  the land. A state without surveyed farmland is not modeled, and a period the page is not
  of is not known (UI-07). The places abroad are on the land board.
- **The classes** (ADR342) are the workspace `Workspace::Classes`, for the class hypergraph
  of Wayne County. The command `ClassesCommand::Open` in `src/classes.rs` enters it with
  `Navigate::Show`, and the G key sends that command while the world takes input. The
  shell's button "Classes [G]" (`classes::OPEN_LABEL`) asks for it too, by pointer or from the
  keyboard: it sends `ObserverCommand::Classes` through the shell's own button handlers, and
  the plugin's `navigate` admits that as `Open`. The button sits in the organizer workspace's
  masthead and in the top bar of the map, the production view and the classes workspace, and
  its words are the hint for the key. No campaign opens in it. Its rail holds History only. Its surface is `SurfaceId::ClassHypergraph`. The
  full view shows every company. The known-only view shows the county's public statistics:
  the totals of each class (not where its persons survive, ADR366, which no public statistic counts), the workforce groups, and every owner as one node with no company
  named. Its word in the control protocol's `primary_view` is `"Classes"`.
  The read is `src/class_graph/read.rs`. The resource `ClassGraphReading` holds the key of
  one committed observation of the county, and the graph or the named refusal. The view
  decides the reading: the full view reads `county_class_graph_for_frame`, and the known-only
  view reads `county_public_class_graph_for_frame`, which sums the stored graph in persistence
  and returns no company. A sum over fewer than two units (`PUBLIC_UNITS`) is one unit's own
  figure, so the public reading withholds it and counts what it withheld. A reading that
  answers another view than its key is refused and never held. The read runs only in the
  workspace, and the reading empties when the workspace ends and turns with the view.
  The scene is `src/classes/`. `mapping.rs` turns a reading into nodes and hyperedges: a node
  for each class that holds a household, each workforce group and each owner, and a hyperedge
  that joins a group or an owner to the classes that share households with it. Households
  decide whether a class is present, not persons: the ownership and the public revenue hold
  money and no person. A class with no household has no node, and one line of the overlay
  names it. An owner shows the label of its company from the roster of the foundation, or the
  name of its graph node where the roster does not hold it. One line of the overlay
  (`SceneNote`) reads the arrows, what the public reading withheld, and the classes with no
  household. `ClassesPlugin` installs the Rapier layout of
  `src/class_layout.rs`, and `scene.rs` draws each part where the layout puts it, on render
  layer 3 with a camera of its own. The scene draws the flows of ADR322's bridge as unlit
  arrows with cone heads, apart from the lit hyperedge rods: from each class with hours, an
  arrow of the hours it worked into the county's production (a pale mark at the centre of the
  workforce groups), and an arrow of the hours it commanded back through wages. One scale
  covers all of them, and each class's label reads both numbers. No arrow joins one class to
  another. A thin gold arrow carries each owner's distributions out of production; it is
  money, so its width measures nothing, and the scene's note says so. The camera is active only in the workspace, and it takes
  the pointer and the keys as the map's camera does (`src/orbit.rs`). The parts stay spawned
  and hide by state (UI-04). An equal reading is not laid out again. `labels.rs` is a kit
  surface that leaves with the workspace. It puts a kit text at each node. While no graph is
  read, it shows the reason in a kit missing-state frame, and no number (UI-07). A label takes
  the pointer and anchors the tooltip of its node (`tooltip.rs`), which reads the drawn scene
  and nothing else. A class's tooltip links its wiki page, the class page of ADR354.
- **The money and the work** (ADR524) are the workspace `Workspace::Circulation`: two maps over
  each other, opened by `Money [Y]`. `src/circulation/read.rs` reads a period's payments, books
  and staffing in the full view alone, and `reading.rs` sums them by place. `rivers.rs` finds the
  way of each payment from neighbour to neighbour and keeps it for the game, so only a number
  changes a river. `picture.rs` (the country) and `close.rs` (one place) turn the reading into
  parts and names with arithmetic alone, `scene.rs` draws them on render layer 4, and `names.rs`
  leaves out a name that has no room.
- **The share market** (`D261225-every-company-has-a-share-price`) is the workspace `Workspace::Market`: what
  every company's shares cost, what moved each price, and one company close. The `$` key opens it, read as the sign
  and not as a key of one keyboard, and so does "The market [$]" on the shelf "The wider world", which stays shut until
  shares have prices. `src/market/read.rs` holds the market of one committed period for both views, because the papers
  print it (UI-09). While the market of a new period is being written down, the last one stays and what shows says
  which period it is of. `words.rs` turns a reading into words with arithmetic alone, and `page.rs` lays its parts
  once: a reading changes only what they say, and the table shows as many lines as the window has room for.
- **The strip of the share market** (`src/market/strip.rs`) stands under the top bar of every workspace, on
  `observer_layout::UNDER_THE_BARS`: start what a workspace holds there and never at a number of your own. It names the
  Babylon 100, the three prices that moved most with a strike first, and what a loan costs. A press on a company sends
  `MarketCommand::Open` with its line, and the page opens at it.
- **The dossier** is a rail of the map only. The Archive command does nothing in another
  workspace.
- **`Reach`.** The reducer applies an intent after the system that sent it. A system whose
  handlers move the place and then read it works on a `Reach`: it starts at the position, the
  handlers move and read it, and the system asks for the place once with `Reach::ask`.
- **`Perspective`** is a root state. The session keeps the view privately in the key of its
  reads, and `ObserverSession::set_perspective` changes it, pauses playback and invalidates the
  reads. The player's switch is the intent `Navigate::SwitchPerspective`. The session's own
  changes (an organizer campaign admitted, one left) are synchronous. One function,
  `navigation/reducer.rs` `follow_session`, brings the state into line with the session at each
  reducer point. A system reads the view from `Navigation::perspective()`; a read request takes
  it from `ObserverSession::context()`.
- The control protocol's words `inspector`, `archive_open`, `history_open` and
  `production_details_open` keep their names and values, derived in
  `organizer/qualification_wire.rs`.

The rows of this table down to `OrganizerInspector`, and the `Perspective` row, are done.
`OpeningPresentation` now holds only the intro's clock, and `PopoverKind` replaced
`ObserverDisclosure`.

| Today | Becomes |
| --- | --- |
| `OpeningPresentation.stage`, `splash_visible` | `Screen` |
| `menu_page`, `menu_open`, `comparison_open` | `TitleMenu` on the title screen, `Overlay` in a game |
| `launch_pending` | `Launch` |
| `disclosure` and its clears by hand | `Popover`, which a new overlay closes without code |
| `PrimaryView` | `Workspace` |
| `archive_open`, `history_open` | `MapRail`; History also in `ProductionRail` and `OrganizerInspector` |
| `ProductionNavigation.details_open` | `ProductionRail` |
| `OrganizerClient.inspector` field | `OrganizerInspector`, sub-state of `Workspace::Organizer` |
| `MapLens` variants | `MapLayer`; the metric, kind and good stay in a resource |
| `MoneyView` freight, books, company, diagram and measure flags | `MoneyMode` |
| `Perspective` session field | `Perspective` state |
| `WikiNavigation.current` with `archive_open` | stays a resource; the page is a panel that shows with `MapRail::Dossier` |
| `WikiFetchState` and the other loader status types | the one status type of UI-07 |

These stay resources: `SessionPhase`, which one module already writes; lens settings; the road
layer and network sector; preferences; page numbers; the wiki's back and forward page stack; and
the two expand toggles of the economy panel.

## Saved workspace

The Director ruled on 2026-11-29 that the player's workspace in a campaign is saved in the
database: the last page, the bookmarks and the watchlist. The Director also ruled who writes
it: the client sends a save-workspace command over the pipe, and the engine process writes it.
The client gets no database write and no new database role. Nothing saves while no engine is
connected. ADR351 records both rulings. Stage 3 did not build the command: it needs a table and
an engine command that ADR351 has not added, and the points below are not ruled.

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
| `colour_literals` | UI-05 | 26 | enforced | stages 3 to 6, as each screen takes theme tokens |
| `rounded_corners` | UI-05 | 6 | enforced | stage 6 |
| `mode_flags` | UI-01 | 17 | enforced | stage 4 takes four; thirteen have no stage |
| `deprecated_interaction` | UI-06 | 90 | enforced | stage 6 |
| `state_types_outside_navigation` | UI-02 | 0 | enforced | stays at 0 |
| `state_writes_outside_navigation` | UI-02 | 0 | enforced | stays at 0 |
| `modal_guard_tokens` | UI-03 | 0 | enforced | stays at 0 |
| `hand_built_nodes` | UI-06 | 274 | enforced | stages 3 to 6, as each screen takes the kit |

A reported measure prints its count and does not fail. The stage that supplies its replacement
turns it to enforced. Every measure is enforced now. `hand_built_nodes` was reported until stage
2, because a client screen could not use the kit before the client depended on the crate. A lane
that adds a hand-built node raises the count and needs an allowance row.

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
| 2 | Delivered: the cut-corner frame, menu list and dialog in the kit; the kit in the client; `Screen`, `TitleMenu`, `Overlay` and `Popover`; the title's home page and the pause menu on the kit; `WorldLive` replaces the repeated guard; `hand_built_nodes` enforced |
| 3 | Delivered: `Workspace`, `MapRail`, `ProductionRail` and `OrganizerInspector` as states; `Perspective` as a state that sets `Theme` in a game; `mode_flags` from 23 to 17. Not built: the save-workspace command |
| 4 | `MapLayer` and `MoneyMode` |
| 5 | One loader pattern and one subject identity |
| 6 | Each screen on the kit: organizer, production, observer |

Stage 1 added the crate and touched no existing screen.

Stage 2 is delivered in three parts.

- **The kit.** The cut-corner frames, drawn from tokens at run time, the plate, card, key and
  chip, the menu list, the menu dialog with its status line and the statement dialog, `FirstFocus`,
  and gallery pages with a scripted tour.
- **The state tree.** `src/navigation/`, described in "The state tree".
- **The kit in the client.** The client depends on the kit (`KitClientPlugin`, `KitSurface` and the
  warm-up plate, in `src/kit_surface/`). The title's home page and the pause menu are kit
  surfaces, and they share the row machinery in `src/observer_title.rs`. `hand_built_nodes` is
  enforced at its count.

Stage 2 did not move the rest. The settings, the saved games, the campaigns and the comparison
pages and the in-game settings are still hand-built, and UI-04 and UI-06 bind each when it moves.
The HUD and every workspace are untouched. The title keeps its illustration and its column at
the right: the design's title lockup is not built.

A lane that merges after stage 2 converts its own new flags and guards to the state tree, and
records an allowance row for each hand-built node or colour literal it adds.

Stage 3 is delivered in `src/navigation/` and the files that held the old fields. It removed
`PrimaryView`, `archive_open`, `history_open`, `ProductionNavigation.details_open`,
`OrganizerClient.inspector` and the public `perspective` field of the session. The Director
ruled four points on 2026-12-03: the wiki page stays a panel (R1), a sub-state forgets its value
when its parent is left (R2), `Theme` follows `Perspective` only inside a game (R3), and History
in the organizer's workspace is a value of `OrganizerInspector` (R4). The rails' panels are
still hand-built and hide by state; UI-04 and UI-06 bind them at stage 6. The save-workspace
command of "Saved workspace" is not built.

Stages 4 to 6 change files that lanes in flight also change. The Director has not ruled their
order.
