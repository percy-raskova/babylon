# Client interface gate

Use Superpowers subagent-driven development for this implementation. The Director directed on
2026-11-29 that the client's interface structure become Babylon's official architecture. This plan
delivers stage 0 of PER-372: the gate that holds the old patterns at their ceilings.

## Goal

A change that adds a mode flag, a colour literal, a rounded corner, a deprecated interaction read,
or a state outside `navigation/` to `rust/crates/babylon-client/src` fails `mise run check:static`
and the commit hook. A change that removes one must lower the ceiling in the same commit.

## Spec

`docs/agents/client-interface.md` is the binding specification, section "The gate".
`ai/decisions/ADR350_client_interface_architecture.yaml` records the decision. Where this plan and
the specification differ, the specification wins.

## Global Constraints

- The tool uses the Python standard library only (`tomllib`, `re`, `argparse`, `subprocess`,
  `dataclasses`, `pathlib`). It runs under plain `python3` in a commit hook with no virtual
  environment.
- Follow `tools/check_worktree_contract.py` for shape: `from __future__ import annotations`, full
  type hints, small pure functions that return error strings, one `main(argv)` that returns the
  exit code. Use frozen dataclasses. Do not pass raw dictionaries between functions.
- Do not change any file under `rust/`, except to create
  `rust/crates/babylon-client/interface_gate.toml`.
- Do not set `PYTHONPATH`. Run Python through `mise exec -- uv run --frozen`.
- Do not run Sphinx, `cargo`, `mise run check`, or `mise run ci:*`.
- Use TDD: write a failing test, show it fail, make it pass.
- Commit with `mise run commit -- "feat(tools): hold client interface patterns at their ceilings"`.
  The body ends with `Part of PER-372`. Check afterwards that `HEAD` moved.

### Task 1: The gate tool, its ceilings, its tests and its wiring

The whole-branch review of this lane changed this task on 2026-11-29. The text below is the
current requirement. The section "Changes after the whole-branch review" lists what moved.

**Files**

- Create `tools/check_client_interface.py`.
- Create `rust/crates/babylon-client/interface_gate.toml`.
- Create `tests/unit/tools/test_check_client_interface.py`.
- Modify `.mise.toml`, `.pre-commit-config.yaml` and `docs/agents/commands.md`.

**Counting**

The scan root is the constant `rust/crates/babylon-client/src` in the tool. The ceilings file
does not name it. The tool reads every `*.rs` file under the root, in sorted order, and counts
regular expression matches in its production text.

- Skip a file whose name matches `(^|_)tests?(_|\.rs$)|^test_support\.rs$|_fixture\.rs$`.
- Production text is the file with each test module block removed. A test module block is an
  inline module under `#[cfg(test)]`: a line that is exactly `#[cfg(test)]`, then zero or more
  attribute lines that start with `#[` at column 0, then a line that matches
  `^(?:pub(?:\([\w:]+\))? )?mod \w+ \{(\})?$`. The block runs from the `#[cfg(test)]` line to the
  next line that is exactly `}`. If the module line ends in `{}`, the block ends on that line.
  The module's name does not matter: `mod protest {` with no `#[cfg(test)]` is production text.
- Lines after a block count. Keep line numbers stable: replace a removed line with an empty line.
- Remove line comments: delete `(?<!:)//.*$` from each line, so `"embedded://x"` is not cut.
- A measure skips a file whose path relative to the root, in POSIX form, equals an `exempt` entry
  or starts with one.
- If the root does not exist or holds no counted `.rs` file, print
  `source root not found or empty: <path>` to standard error and exit 1. Print no other error.

The eight measures and their expressions, exact:

| Measure | Expression |
| --- | --- |
| `colour_literals` | `\bColor::(?:(?:srgb\|srgba\|srgb_u8\|srgba_u8\|srgb_from_array\|linear_rgb\|linear_rgba\|hsl\|hsla\|hsv\|hsva\|hwb\|hwba\|lab\|laba\|lch\|lcha\|oklab\|oklaba\|oklch\|oklcha\|xyz\|xyza\|hex)\(\|(?:WHITE\|BLACK)\b)\|\b(?:Srgba\|LinearRgba\|Hsla\|Hsva\|Hwba\|Laba\|Lcha\|Oklaba\|Oklcha\|Xyza)(?:::(?:new\|rgb\|rgba\|hex\|rgb_u8\|rgba_u8\|[A-Z][A-Z0-9_]*)\b\|\s*\{)\|\bpalettes::(?:css\|tailwind\|basic)\b` |
| `rounded_corners` | `\bBorderRadius(?:::(?!ZERO\b)\w+\|\s*\{)` |
| `mode_flags` | `^\s*(?:pub(?:\([\w:]+\))?\s+)?(?:\w+_)?(?:open\|visible\|expanded\|shown\|hidden\|collapsed)\s*:\s*bool\b` with `re.MULTILINE` |
| `deprecated_interaction` | `\b(?:Deprecated)?Interaction\b` |
| `state_types_outside_navigation` | `derive\([^)]*\b(?:States\|SubStates)\b[^)]*\)\|\bimpl\s+ComputedStates\s+for\b` |
| `state_writes_outside_navigation` | `\bNextState\b\|\.set_state(?:_if_different)?\s*\(` |
| `modal_guard_tokens` | `\b(?:menu_open\|splash_visible\|comparison_open)\b` |
| `hand_built_nodes` | `\bNode\s*\{` |

The table escapes each `|` as `\|` for Markdown. The expressions use a plain `|`.

**Ceilings file**

`rust/crates/babylon-client/interface_gate.toml`, with a header comment that names ADR350,
PER-372 and `docs/agents/client-interface.md`, and states the two rules: lower a ceiling in the
commit that lowers the count; raise one, or add an exempt path, only with an `[[allowance]]` row.

```toml
[measure.colour_literals]
rule = "UI-05"
ceiling = 25
enforced = true
exempt = ["palette.rs", "observer_theme.rs"]

[measure.rounded_corners]
rule = "UI-05"
ceiling = 3
enforced = true

[measure.mode_flags]
rule = "UI-01"
ceiling = 26
enforced = true

[measure.deprecated_interaction]
rule = "UI-06"
ceiling = 90
enforced = true

[measure.state_types_outside_navigation]
rule = "UI-02"
ceiling = 0
enforced = true
exempt = ["navigation/"]

[measure.state_writes_outside_navigation]
rule = "UI-02"
ceiling = 0
enforced = true
exempt = ["navigation/"]

[measure.modal_guard_tokens]
rule = "UI-03"
ceiling = 236
enforced = false

[measure.hand_built_nodes]
rule = "UI-06"
ceiling = 193
enforced = false
```

These ceilings are the counts on `dev` at `56483608e` under the rules above. The finished tool
must report exactly these eight counts on this checkout. If a count differs, the counting code is
wrong: fix the code, not the number. An allowance row has one of these two forms, and the file
ships with none:

```toml
[[allowance]]
measure = "colour_literals"
amount = 2
issue = "PER-123"
reason = "One sentence that says why the count had to rise."

[[allowance]]
measure = "colour_literals"
exempt = "theme/"
issue = "PER-123"
reason = "One sentence that says why this path is exempt."
```

**Checks**

1. The file must name exactly the eight measures above. A missing or unknown measure is an error.
   `ceiling` is a non-negative integer, `enforced` a boolean, `rule` matches `^UI-\d{2}$`, and
   `exempt` is an optional list of strings. A `root` key, or any other unknown key, is an error.
2. Each allowance row needs a known `measure`, an `issue` that matches `^PER-\d+$`, a non-empty
   `reason`, and exactly one of `amount` (a positive integer) or `exempt` (a non-empty string).
3. Enforced measure, count above ceiling: error. The message names the measure, the count, the
   ceiling and its rule, and tells the reader to run `--list <measure>` to see each use.
4. Enforced measure, count below ceiling: error. The message tells the reader to set
   `ceiling = <count>` in `interface_gate.toml` in the same commit.
5. Reported measure (`enforced = false`): never an error for its count.
6. Rise check against a base copy of the ceilings file:
   - A ceiling above its base value is an error unless `amount` allowance rows that are in the
     current file and not in the base file cover the rise for that measure (their amounts sum to
     at least the rise).
   - An `exempt` entry that the base does not have is an error unless an `exempt` allowance row
     for that measure and that path is in the current file and not in the base file.
   - A measure that is enforced in the base and reported now is an error.
   - A measure with no base entry has no rise check.
7. The base copy comes from `git show <merge-base>:<ceilings path>`, where `<merge-base>` is
   `git merge-base HEAD <base ref>` and the base ref defaults to `origin/dev`. If the ref, the
   merge base or the file at that commit is absent, print one line that says the rise check was
   skipped and why, and continue. Do not fail. A base copy in an older form (for example with a
   `root` key or the measure name `mode_flag_fields`) also gives the skip line, not a failure.

**Command line**

- `python3 tools/check_client_interface.py` checks the repository that holds the tool.
- `--root PATH` sets the repository root. `--base REF` sets the base ref.
- `--list MEASURE` prints each match as `<path from repo root>:<line>: <trimmed source line>` and
  exits 0. It performs no check. The line is the line of the first visible character of the match.
- A normal run prints one line for each measure: name, count, ceiling, and `enforced` or
  `reported`. Errors go to standard error, one for each line, and the exit code is 1. A clean run
  exits 0.

**Tests**

Build small source trees under `tmp_path`. Do not read the real client source in a test. Cover:

- Production text: a `#[cfg(test)]` module block, a `*_tests.rs` file and a line comment add
  nothing. A pattern on a line after a closed test module block counts. A `#[cfg(test)]` module
  whose name has no "test" in it is removed. `mod protest {` with no `#[cfg(test)]` is counted.
  `#[cfg(test)]` then `mod tests {}` on one line does not remove the code below it. An attribute
  line between `#[cfg(test)]` and the module line still gives a block. A colour literal after
  `"embedded://x"` on the same line counts.
- Each measure counts one positive sample and ignores one near miss. Positive samples include
  `commands.set_state(Mode::A)`, `NextState::Pending(Mode::A)`, `DeprecatedInteraction`,
  `palettes::css::GOLD`, `Srgba::WHITE`, `Srgba { red: 1.0, .. }`, `Color::hsv(`, `hidden: bool`,
  `collapsed: bool` and `BorderRadius { top_left: Val::Px(4.0), ..default() }`. Near misses
  include `BorderRadius::ZERO`, `Color::NONE`, `palette::GOLD`, `ComputedStates` in a `use` line,
  a `count: usize` field and an `enabled: bool` field.
- Exempt paths: a colour literal in `palette.rs` and a `States` derive in `navigation/state.rs`
  add nothing; the same lines in `map.rs` count.
- Enforced: above the ceiling fails, below fails with the "lower the ceiling" message, equal
  passes. Reported: any count passes.
- Configuration: an unknown measure, a missing measure, a `root` key and a malformed allowance
  row each fail. An allowance row with both `amount` and `exempt`, or with neither, fails.
- Rise check as pure function calls: a rise with no allowance fails; a covering allowance passes;
  an allowance that is also in the base does not cover; a new `exempt` entry with no allowance
  fails and with an `exempt` allowance passes; enforced to reported fails; a new measure has no
  check.
- Base loading in a temporary git repository: the merge-base copy loads; a missing base ref gives
  the skip line and exit 0.
- End to end through `main` in a temporary git repository: a ceiling raised with no allowance
  exits 1 and names the measure.
- A missing source root exits 1 with the "source root not found or empty" message and no
  "below ceiling" message.
- `--list` prints the path and line number of each match, and names the right line for a flag
  that follows an empty line.

**Wiring**

- `.mise.toml`: add the task below next to `check:dynamic-linking-fence`, and add
  `"check:client-interface"` to the `depends` list of `check:static`.

  ```toml
  [tasks."check:client-interface"]
  description = "Client interface gate (ADR350): old interface patterns stay at their ceilings"
  run = "uv run --frozen python tools/check_client_interface.py"
  ```

- `.pre-commit-config.yaml`: add a local hook beside the other Rust hooks.

  ```yaml
  - id: client-interface-gate
    name: client interface gate (ADR350)
    entry: python3 tools/check_client_interface.py
    language: system
    pass_filenames: false
    files: ^(rust/crates/babylon-client/(src/.*\.rs|interface_gate\.toml)|tools/check_client_interface\.py)$
  ```

- `docs/agents/commands.md`: add one line for `mise run check:client-interface` where the other
  check tasks are listed.

**Changes after the whole-branch review**

- `state_writes_outside_navigation` also counts `set_state` and `set_state_if_different`, and
  `NextState` in any form.
- `deprecated_interaction` also counts `DeprecatedInteraction`. Its ceiling is 90.
- `colour_literals` also counts the other colour constructors, colour type constants and struct
  literals, and the `palettes::css`, `tailwind` and `basic` modules.
- `mode_flag_fields` is now `mode_flags`, because a parameter and a command payload count too. It
  also counts `hidden` and `collapsed`. Its ceiling is 26.
- `rounded_corners` also counts a `BorderRadius { .. }` struct literal.
- A test module is an inline module under `#[cfg(test)]`, whatever its name.
- The scan root is a constant in the tool, a missing root is its own error, and a new `exempt`
  path needs an allowance row.

**Verification**

Run each command and report its output:

```bash
mise run test:q -- tests/unit/tools/test_check_client_interface.py
mise run check:client-interface
mise exec -- uv run --frozen ruff check tools/check_client_interface.py tests/unit/tools/test_check_client_interface.py
mise exec -- uv run --frozen ruff format --check tools/check_client_interface.py tests/unit/tools/test_check_client_interface.py
mise exec -- uv run --frozen pre-commit validate-config
mise run test:q -- tests/unit/tools
```

The last command proves that no existing contract test on `.mise.toml` or the hook configuration
broke. If one fails because it pins a task list, update that pin and say so in the report.
