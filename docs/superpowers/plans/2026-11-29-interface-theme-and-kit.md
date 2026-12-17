# Interface theme and kit (stage 1)

Use Superpowers subagent-driven development for this implementation. The Director chose on
2026-11-29 to start stage 1 of PER-372 before the lane is pushed.

## Goal

A new crate, `babylon-interface`, holds the theme and the first kit widgets. Its colours, sizes
and type styles are generated from the design system's `tokens.json`. A gallery example shows
every widget in both themes with no database. No existing screen changes.

## Spec

`docs/agents/client-interface.md` is the binding specification (layers, UI-05, UI-06, stage 1).
`ai/decisions/ADR350_client_interface_architecture.yaml` records the decision. The look follows
the design system "Babylon Wiki Chrome"; this plan carries the rules a task needs.

## Global Constraints

- The crate depends on Bevy only. It must not depend on any `babylon-*` crate, name a game
  subject, or read a database.
- Bevy is 0.20. Its interface API differs from older versions. Do not write an API from memory.
  Read working code first: `rust/crates/babylon-client/src/ui/dossier_card.rs`,
  `src/wiki/page.rs`, `src/visual_assets/fonts.rs`, `src/observer_focus.rs`, and the installed
  source under `~/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/bevy_*-0.20.0/`.
- Rust follows `docs/agents/rust-style.md`. Import a type and use its bare name; do not use a
  module-qualified type inline. Every public item has a doc comment. No `unwrap` in production
  code. No `test_` prefix in production source.
- The look: every edge is hard. No `border_radius`. A shadow is `BoxShadow` with zero spread and
  zero blur. Every length is a whole pixel. No animation or tween: a state change is one frame.
- No colour literal outside `src/theme/`. Widgets take colours as `ColorToken` values.
- Do not change any file under `rust/crates/babylon-client/src`.
- Cargo on this machine is a managed wrapper with one shared build folder. Run only these legs,
  from `rust/`, one at a time, with the longest tool timeout, never in a wait loop:
  `cargo fmt --all -- --check`,
  `cargo clippy -p babylon-interface --all-targets --locked -- -D warnings -D clippy::cognitive_complexity`,
  `cargo test -p babylon-interface --locked`, and from the repository root
  `mise run check:bsl-sentinels`. The first build is cold and can take 20 minutes or more: run it
  in the background with its output in a log file that ends with an `exit=` line, and wait for
  the completion notice. Do not run `mise run rust:check-no-docs`, `mise run check`, a
  `--workspace` build, Sphinx or `cargo doc`.
- Do not set `PYTHONPATH`. Prefix `mise` commands with `env -u PYTHONPATH -u VIRTUAL_ENV`.
- Use TDD: write the failing test first and show it fail.
- Commit with `mise run commit -- -`, an explicit `git add` of this task's files, a conventional
  subject, and a body that ends with `Part of PER-372`. Check that `HEAD` moved.

### Task 1: The crate, the tokens and the generated theme constants

**Files**

- Create `rust/crates/babylon-interface/Cargo.toml`, `src/lib.rs`, `src/theme.rs`,
  `src/theme/generated.rs`, `tokens.json` and `tests/dependency_fence.rs`.
- Create `tools/generate_interface_theme.py` and `tests/unit/tools/test_generate_interface_theme.py`.
- Modify `rust/Cargo.toml`, `rust/Cargo.lock`, `.mise.toml` and `docs/agents/commands.md`.

**Tokens**

The controller has placed the design system's token file at
`rust/crates/babylon-interface/tokens.json`. Do not edit it. Its grammar:

- `color.themes` lists two ids, `play` and `observer`. `color.tokens` is a list of
  `{name, value, usage}`. A `value` is one string for both themes or `{play, observer}`. A string
  is `#rrggbb`, `rgba(r, g, b, a)` with `a` from 0 to 1, or `{other-token}`, an alias that takes
  the other token's value in the same theme.
- `spacing.tokens`, `size.tokens`, `cut.tokens` and `stroke.tokens` are lists of `{name, value}`
  with a value such as `8px`. `radius.tokens` holds only `radius-0`.
- `shadow.tokens` values have the form `4px 4px 0 #000000`.
- `type.groups` is a list of `{name, family, styles}`. A style has `name`, `fontSize` and
  `lineHeight` in `px`, `fontWeight`, and an optional `letterSpacing` in `em`.

**Generator**

`tools/generate_interface_theme.py` uses the standard library only. `python3
tools/generate_interface_theme.py` writes `rust/crates/babylon-interface/src/theme/generated.rs`.
`--check` writes nothing and exits 1 with one message if the file differs from what it would
write. A token the grammar does not cover is an error that names the token, not a silent skip.
The output is deterministic, formatted as `cargo fmt` leaves it, and starts with a comment that
says it is generated from `tokens.json` and must not be edited. It holds no Bevy type:

- `pub enum ThemeId { Play, Observer }`.
- `pub enum ColorToken` with one variant for each colour token in file order, in upper camel
  case (`plate-raised` becomes `PlateRaised`, `chrome-1` becomes `Chrome1`), with
  `pub const ALL: [Self; N]`, `pub const fn name(self) -> &'static str` (the token's name) and
  `pub const fn rgba(self, theme: ThemeId) -> [u8; 4]`. An alias is resolved. Alpha is rounded
  to the nearest of 0 to 255.
- `pub const` `f32` values: `SPACE_2` and the rest of the spacing tokens, `SIZE_HUD` and the rest
  of the size tokens, `CUT_SM`, `CUT_MD`, `CUT_LG`, `STROKE_HAIR`, `STROKE_FRAME`,
  `STROKE_HEAVY`, and the shadow offsets `SHADOW_KEY`, `SHADOW_CARD`, `SHADOW_PLATE` (the first
  length of each shadow value).
- `pub enum FontFamily { Display, Body, Script }`, `pub enum TypeStyle` with one variant for each
  style in file order, `pub const ALL`, `name`, and `pub const fn spec(self) -> TypeSpec`, where
  `pub struct TypeSpec { pub family: FontFamily, pub size: f32, pub line_height: f32, pub weight:
  u16, pub letter_spacing: f32 }`. `letter_spacing` is in pixels: the `em` value times the size.

`src/theme.rs` declares `mod generated;` and re-exports its public items. `src/lib.rs` declares
`pub mod theme;` and carries the crate doc comment: what the crate is, that it depends on Bevy
only, and that `theme/generated.rs` comes from `tokens.json`.

**Crate and workspace**

- `rust/Cargo.toml`: add the member `crates/babylon-interface`.
- The new crate uses the workspace `version`, `edition` and lints as the other crates do. In this
  task it has no dependency at all, so its build takes seconds. Task 3 adds Bevy.
- `tests/dependency_fence.rs` reads the crate's own `Cargo.toml` and fails if any dependency
  table names a `babylon-` crate.
- Unit tests in the crate: `ColorToken::ALL` has no duplicate name; `Field` in `Play` is
  `[26, 0, 0, 255]`; `PlateGlass` has alpha 237; `Well` equals `Field` in both themes;
  `TypeStyle::Nameplate` has size 15 and letter spacing 2.1 within 0.001.

**Wiring**

- `.mise.toml`: `interface:theme` runs the generator; `check:interface-theme` runs it with
  `--check` and joins the `depends` list of `check:static`. Add both to
  `docs/agents/commands.md`.
- Python tests build a small token file under `tmp_path`. Cover: hex, `rgba`, an alias, a
  one-string value, an unknown form (error names the token), `--check` on equal and on stale
  output, and deterministic output on two runs.

**Verification**

```bash
mise run test:q -- tests/unit/tools/test_generate_interface_theme.py
mise run check:interface-theme
cd rust && cargo fmt --all -- --check
cd rust && cargo clippy -p babylon-interface --all-targets --locked -- -D warnings -D clippy::cognitive_complexity
cd rust && cargo test -p babylon-interface --locked
mise run check:bsl-sentinels
```

Run one `cargo check -p babylon-interface` without `--locked` first, so `Cargo.lock` gains the new
package, and commit the lock file.

### Task 2: The gate covers the kit crate

**Files**

- Modify `tools/check_client_interface.py`, `tests/unit/tools/test_check_client_interface.py`
  and `.pre-commit-config.yaml`.

**Requirement**

The tool gains a second scan: `rust/crates/babylon-interface/src`, the constant `KIT_ROOT`. In
its production text, by the same counting rules, these three measures must be 0:
`colour_literals` outside `theme/`, `rounded_corners`, and `deprecated_interaction`. They are
fixed in the tool, not in the ceilings file, and take no allowance. A count above 0 is an error
that names the measure, says `babylon-interface`, and gives the `--list` hint. A missing kit root
is not an error: print one line that says the kit scan was skipped. A normal run prints one line
for each kit measure after the client lines. `--list <measure> --kit` lists the kit's matches.
The pre-commit hook's `files` pattern also matches `rust/crates/babylon-interface/src/.*\.rs`.

Tests, on trees under `tmp_path`: a colour literal in `kit/plate.rs` fails; the same in
`theme/generated.rs` passes; a `BorderRadius::all` fails; `DeprecatedInteraction` fails; a
missing kit root gives the skip line and exit 0; `--list colour_literals --kit` names the line.

**Verification**

```bash
mise run test:q -- tests/unit/tools/test_check_client_interface.py
mise run check:client-interface
mise exec -- uv run --frozen ruff check tools/check_client_interface.py tests/unit/tools/test_check_client_interface.py
mise exec -- uv run --frozen ruff format --check tools/check_client_interface.py tests/unit/tools/test_check_client_interface.py
mise exec -- uv run --frozen pre-commit validate-config
```

### Task 3: The theme at run time

**Files**

- Create under `rust/crates/babylon-interface/src/theme/`: `palette.rs`, `themed.rs`, `fonts.rs`
  and `text.rs`. Modify `src/theme.rs`, `src/lib.rs`, the crate's `Cargo.toml`, `rust/Cargo.toml`,
  `rust/Cargo.lock` and `rust/crates/babylon-client/Cargo.toml`.

**Requirement**

- Bevy comes in through the workspace. `rust/Cargo.toml` gains a `[workspace.dependencies]` entry
  for `bevy` with exactly the version, `default-features = false` and feature list that
  `babylon-client` has today. `babylon-client/Cargo.toml` and this crate both use
  `bevy = { workspace = true }`, so both share one Bevy build. Keep the client's comments and its
  `dynamic_linking` feature. Run `mise run check:dynamic-linking-fence` afterwards.
- `Theme` is a resource that holds a `ThemeId`. `Theme::play()`, `Theme::observer()`,
  `Theme::id()` and `Theme::color(ColorToken) -> Color`. This conversion in `palette.rs` is the
  one place that builds a `Color` from numbers.
- Themed components carry tokens, so one system can repaint a tree when the theme changes:
  `ThemedBackground(ColorToken)`; `ThemedBorder` with one token for each side and the
  constructors `all(token)` and `bevel(light, dark)` (light on top and left, dark on bottom and
  right); `ThemedText(ColorToken)`; `ThemedShadow { token, offset }`, a hard shadow that many
  pixels down and right; `ThemedOutline(ColorToken)`; and `ChromeBar { height }`.
- `ChromeBar` paints five hard bands from top to bottom: 2px of `Chrome1`, then `Chrome2` down to
  a lip 6px above the bottom, then 1px of `Chrome4`, 3px of `Chrome3` and a 2px foot of `Shadow`.
  A hard band is two gradient stops at the same pixel.
- One system, `apply_theme`, sets the Bevy colour components from the themed components. It runs
  for an entity whose themed component was added or changed, and for every themed entity when the
  `Theme` resource changes.
- Helper functions give a bundle that is right on the first frame: each returns the Bevy
  component already painted for a given `&Theme`, together with its themed component. Example:
  `background(theme, token) -> (BackgroundColor, ThemedBackground)`.
- `InterfaceFonts` is a resource with the three font handles. The plugin embeds
  `assets/fonts/BarlowCondensed-SemiBold.ttf`, `SourceSans3[wght].ttf` and
  `PinyonScript-Regular.ttf` under an embedded path of this crate's own, as
  `babylon-client/src/visual_assets/fonts.rs` embeds them under its path.
- `text(theme, fonts, style, token, string) -> impl Bundle` builds a text node for a
  `TypeStyle`: font, size, weight, line height, letter spacing and colour. `Nameplate`, `HudLabel`
  and `Micro` are upper-cased in code.
- `InterfaceThemePlugin` inserts `Theme::play()` if no theme exists, installs the fonts and adds
  `apply_theme`.

**Tests** (a headless `App`, no window): painting on add; repaint of every themed entity when the
resource changes from play to observer; `bevel` sides; the stop positions of a 28px chrome bar
(0, 2, 2, 22, 22, 23, 23, 26, 26, 28); upper-casing of the three styles and not of `Body`; the
plugin inserts a default theme and keeps an existing one.

**Verification**: the four Rust legs in Global Constraints, and
`mise run check:dynamic-linking-fence`. Report the wall time of the first cold build.

### Task 4: Kit containers and labels

**Files**

- Create `rust/crates/babylon-interface/src/kit.rs` and, under `src/kit/`, `plate.rs`, `card.rs`,
  `well.rs`, `hud_bar.rs`, `chip.rs`, `key_hints.rs`, `missing_state.rs` and `ramp_rule.rs`.
  Modify `src/lib.rs`.

**Requirement**

Each widget is a function that returns a bundle or spawns a small tree, takes `&Theme` (and
`&InterfaceFonts` where it has text), and uses only tokens and generated sizes. Square corners.

| Widget | Build |
| --- | --- |
| `plate` | `Plate` fill, 2px bevel `Chrome2` over `Chrome4`, `SHADOW_PLATE` hard shadow, `SPACE_16` padding, column layout |
| `card` | `Plate` fill, 2px bevel `Chrome2` over `Chrome4`, `SHADOW_CARD` shadow; a 28px `ChromeBar` nameplate at the top with a `Nameplate` label in `OnChrome`; a body padded `SPACE_16` with `SPACE_12` between rows; an optional question line in `Caption` and `Gold` |
| `well` | `Well` fill inside a 1px `Chrome4` line, no shadow, `SPACE_12` padding |
| `hud_bar` | a `ChromeBar` of height `SIZE_HUD` across its parent, row layout, `SPACE_16` side padding, labels in `HudLabel` and `OnChrome`; a view badge slot at the right end |
| `chip` | `PlateRaised` fill, 1px `Chrome4` line, `SPACE_4` by `SPACE_8` padding, `SHADOW_KEY` shadow, a `Micro` label |
| `key_hints` | a row of pairs: a key cap (`PlateRaised`, bevel `Chrome1` over `Chrome3`, a `Micro` label) and a `Caption` label in `InkMuted`, `SPACE_16` between pairs |
| `missing_state` | a 2px `Chrome4` frame, `InkFaint` text: a `HudLabel` kind line and a `BodySm` reason line |
| `ramp_rule` | a 4px bar of five equal hard bands from `Crimson` to `Gold`; the three middle bands are fixed mixes named in `theme/palette.rs` |

Each widget's root carries a marker component of its own name (`Plate`, `Card`, and so on).

**Tests** (headless): each widget spawns its marker, its themed components and the expected
child count; no spawned node has a non-zero border radius; a theme change repaints a card's
nameplate label.

**Verification**: the four Rust legs, then `mise run check:client-interface`.

### Task 5: The key

**Files**

- Create `rust/crates/babylon-interface/src/kit/key.rs`. Modify `src/kit.rs`.

**Requirement**

`key(theme, fonts, kind, label) -> impl Bundle`, with `KeyKind::{Plain, Primary, Chrome}`. A key
is Bevy's headless `Button` widget, so it sends `Activate` on a click and on the keyboard. It
does not read the deprecated `Interaction` component. `KitPlugin` adds what the headless widgets
need, if the app has not added it, and the key systems.

| State | Face | Frame | Label | Shadow |
| --- | --- | --- | --- | --- |
| rest, `Plain` | `PlateRaised` | bevel `Chrome1` over `Chrome3` | `Ink`, `Nameplate` | `SHADOW_KEY` |
| rest, `Primary` | `Gold` | bevel `Chrome1` over `Chrome3` | `OnGold` | `SHADOW_KEY` |
| rest, `Chrome` | a 36px `ChromeBar` | bevel `Chrome1` over `Chrome3` | `OnChrome` | `SHADOW_KEY` |
| hovered | unchanged | 2px `Gold` on all sides | unchanged | unchanged |
| pressed | unchanged | as hovered | unchanged | none, and the key sits 2px down and right |
| focused | unchanged | unchanged | unchanged | plus a 4px `Gold` outline, 2px outside |
| disabled | `Field` | 2px `Chrome4` on all sides | `InkFaint` | none |

One system sets these from the key's hover, press, focus and disabled state in one frame. A
disabled key sends no `Activate`.

**Tests** (headless): the rest look of each kind; hover, press and disabled looks through the
state components; a triggered `Activate` reaches an observer on an enabled key.

**Verification**: the four Rust legs, then `mise run check:client-interface`.

### Task 6: The gallery

**Files**

- Create `rust/crates/babylon-interface/examples/gallery.rs` and `src/gallery.rs`. Modify
  `src/lib.rs`.

**Requirement**

`gallery::spawn(commands, theme, fonts)` builds one page that shows every kit widget with real
sample text from the design system: a HUD bar with the view badge (`KNOWN ONLY` in play, `FULL
VIEW` in observer), a plate that holds two cards with questions, a well, three chips, a missing
state, a ramp rule, the three key kinds in rest and disabled states, and a key-hint footer. The
page ground is `Field`.

The example opens one 1366 by 768 window titled `Babylon interface gallery`, adds the two
plugins, and calls `gallery::spawn`. `--theme observer` starts in the observer theme. The `T` key
switches the theme and repaints the page without a respawn. `Escape` quits.
`--exit-after <seconds>` quits by itself, for a capture script.

**Tests** (headless): `gallery::spawn` builds at least one of each widget marker in both themes,
and no node in the page has a non-zero border radius.

**Verification**: the four Rust legs, then `cd rust && cargo build -p babylon-interface --example
gallery --locked`. Do not run the example: the controller opens the window and looks at it.
