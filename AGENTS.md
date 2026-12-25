# Repository Rules for Agents

`AGENTS.md` is the only canonical instruction file and holds all rules.
`CLAUDE.md` is a deprecated shim. Keep this live configuration below 200 lines.
Use `NORTH_STAR.md` for game direction, `docs/concepts/architecture.rst` for the
live boundary, and `docs/agents/governance.md` for contributor authority.

## Settled decisions come first

Before you propose a design or ask the Director a question, ask the record:

```bash
python3 tools/decisions.py about evictions     # what holds: the Director's rulings, then the designs
python3 tools/decisions.py said evictions      # the Director's words
python3 tools/decisions.py pending evictions   # what waits on open branches
```

Then check git history (section 4 of `ai/decisions/LEDGER.md` lists the deleting commits).
Port settled work and cite it. Ask only what these leave open.

Write a ruling down the hour it is given, in its own pull request (`decisions.py new ruling`). Never edit one in dev;
write a later one that replaces it. An ADR needs its file alone: `LEDGER.md` and `index.yaml` are frozen.

## Babylon

Babylon is an entertainment-first emergent political-economy game, not a forecast
or scientific reproduction. Theory constrains causes but does not predetermine
results. Determinism proves computational identity, not scientific truth.
Historical cases test causal signatures and counterfactual behavior. Bevy offers observer campaigns and a bounded native Wayne organizer loop.

Linear project P-PER-1 tracks the v1 goal, a playable country, in four
milestones (the Director's ruling of 2026-12-03):

1. **The country holds.** The economy is good enough for a game: six
   criteria pass over 52 periods on the real tick (ADR343, PER-370). The
   260-period proof stays as the later proof, not the gate. Then the circuit
   becomes composable BSL phases (PER-377, ADR339).
1. **Interface stage 3** (PER-372).
1. **The pay fight** (PER-371, PER-375, PER-376).
1. **A Wayne organizer campaign on the country** (PER-366, PER-369).

ADR250's gate list stays as history in Linear's "Old plan" milestones. File new
work under milestones 1 to 4.

The Director's rulings of 2026-12-03 and 2026-12-17 (game length, god mode,
the action grammar, scope for the 2027-01-08 checkpoint) are in `ai/decisions/rulings/`.
Version 0.6.0 carries every feature in work and the cards; the design book is `docs/gameplay/`.

Read `CONSTITUTION.md` v4.6.0 before a change to game law. ADR221 maps its predecessors and preserves history. `ai/mantras.yaml` restates its orientation; where they differ, the Constitution governs.

## Constitutional compact

- Equal input bytes must produce equal output bytes and hashes.
- The dialectic is primitive. BSL cannot add a mathematical primitive.
- Each formal element needs a material relation. Geography stays fixed.
- Political claims use overlays. Public hyperedges stay first-class.
- AI can parse, retrieve, and narrate. Only the engine judges mechanics.
  A pinned decision model can also supply, between periods, the odds of one
  non-player actor's choice among the acts the rules open to it, from what
  that actor may know, as Amendment AJ states.
- Classify substantive values as `Observed`, `Derived`, `Calibrated`, or `Designed`.
- An external-event rule can add only an allowed pressure, burden, or capacity effect.
  It cannot write downstream results.
- No functional form — sigmoid included — may be imposed on mechanics. A response shape must emerge.
  Amendment AO: a Designed number may stand in its place only if it passes the play test: it
  facilitates interesting gameplay, does not detract from the realism, and making a principled
  simulation-grade number would be way more effort than the reward. Name AO and state all three.
- Each game display must answer a decision question. An administrative display
  cannot pass a game milestone.

Stop and ask the Director before a new primitive, weaker prohibition, or change to the reserved theory line. Do not infer live authority from an old ADR.

## Working method

Split independent work across subagents where your harness has them. The Superpowers skills are optional: use them only where they are installed. Cloud sessions do not have them.

Rust follows the Google Rust Style Guide, summarized with the EXC-01 to EXC-05 register in `docs/agents/rust-style.md`. Only that register allows an exception.

<!-- Vale: this paragraph preserves literal file, task, and rule identifiers. -->
<!-- vale Vale.Spelling = NO -->
<!-- vale ste.UnapprovedWords = NO -->
<!-- vale ste.NounClusters = NO -->
Client interface work follows `docs/agents/client-interface.md` (ADR350). Read it before you add a screen, mode, panel, control, colour, or read to `babylon-client`, or a widget or token to `babylon-interface`. Do not add an open, visible, or hidden flag: until stage 2 lands, add a value to the existing mode enum, and from stage 2 a mode is a Bevy state in `navigation/`. Colour comes from `palette.rs` or `observer_theme.rs`. `mise run check:client-interface` holds the old patterns at ceilings in `interface_gate.toml`. An enforced count must equal its ceiling. Lower a ceiling in the commit that lowers its count. Raise one only with an allowance row and its PER issue.
<!-- vale ste.NounClusters = YES -->
<!-- vale ste.UnapprovedWords = YES -->
<!-- vale Vale.Spelling = YES -->

## Live architecture

<!-- Vale: these paragraphs preserve literal crate, schema, and Linear identifiers. -->
<!-- vale ste.UnapprovedWords = NO -->
<!-- vale ste.NounClusters = NO -->
The game binaries are `babylon-runtime` (crate `babylon-persistence`, the authoritative runtime) and `babylon-client`. `rust/wiring.toml` is the authoritative list of what they reach; on 2026-12-17 the live crates were kernel, graph, bsl, material-circuit, circuit-worlds, recorded-labor, practice-contract, tick, persistence, client and interface. Every BSL rule declares one causal role and evidence class. Built-in declarations must match `GOVERNED_RULE_ATTRIBUTIONS`. Unknown mod and fixture IDs remain self-declared.

Mechanics have typed effects. Recognizers, external events, and intents are exact-allowlist and default-deny. Restricted production footprints must equal their unique allowance rows, so CI rejects dead permissions. Executable shocks remain absent. The bounded organizer intent is explicitly allowlisted.

Same-rank rules compose sequentially. `MaterialReplaySession` publishes material state, graph, events, and event-then-write `AuditReceipt` rows, completed time, and `NominalWorldHash` only after the detached tick succeeds. `GraphStateHash` stays graph-only. The Bevy viewer shows the world hash.

Rust's executable `phase_order.rs` owns the causal schedule. The removed Python engine is recoverable at `p27-python-freeze`. BSL citations read that Git tag. Historical detector labels are not promised outcomes.

Reference Parquet and deterministic SQLite are build artifacts. Retained Python builds reference data and runs repository and operator tools.

Rust owns the three-schema boundary, marker-last commits, checkpoint restart, and Archive dirty receipts. The semantic Archive worker and restricted reader supply cited county, place, workplace and organization dossiers, including retained historical pages. These capabilities leave Gate 3 acceptance open. ADR250 places the Gate 4 economic circuit before Gate 5 player actions and next-period intents. Gate 6 adds governed events and COVID.

<!-- Vale: the accepted Linear status uses a passive state label. -->
<!-- vale strunk.ActiveVoice = NO -->
<!-- vale ste.PassiveVoice = NO -->
PER-48 is decided.
<!-- vale ste.PassiveVoice = YES -->
<!-- vale strunk.ActiveVoice = YES -->
The one-way cutover is complete. Rust owns authoritative game-managed Postgres. Python retains only current data, repository, and operator consumers. It has no simulation engine, mutable game SQLite, transition reader, or Django browser.
<!-- vale ste.NounClusters = YES -->
<!-- vale ste.UnapprovedWords = YES -->

## Source rules

Rust/BSL owns material effects. Author numeric circuit values in the selected scenario's existing `defines.toml`. National terms belong in `content/scenarios/national/defines.toml`. The runtime captures typed parameters in each new campaign. Keep evidence classes explicit (ADR258).
A new crate, rule file, phase, event producer or feature needs a row in `rust/wiring.toml` with its producer, consumer, effect and status.
The `bsl-lint wiring` check enforces this; the pre-commit wiring gate (`docs/agents/wiring-gate.md`) runs it and refuses a new floating row without a PER issue and `target`. `mise run wiring:report` lists the subsystems the game does not reach.

Use native public hyperedges, strict types, explicit errors, specific type-ignore codes, and production vocabulary. Do not use a `test_` prefix in production source.

Use TDD: show RED, make it pass, then refactor. Keep game data typed and immutable. Python models use frozen Pydantic types. `model_copy(update=...)` skips validation. Pass dependencies explicitly.

Do not run Sphinx, `cargo doc`, or a CI task that generates documentation unless the Director requests it. This includes local `mise run ci:rust`. The pre-push hook runs `mise run rust:check-no-docs` when Rust or its gate definitions change. Use only targeted Vale and format checks on changed prose.

## Tests and behavior contracts

Run the smallest applicable test first and do not overlap heavy gates. `pytest` covers retained data, repository, and operator tools. Delete implementation-coupled tests with obsolete code. Preserve independently needed byte and schema contracts and check the consuming Rust path.

```bash
mise run test:q -- tests/unit/path/to/test_file.py
mise run check
cd rust && cargo fmt --all -- --check
cd rust && cargo test -p <changed-crate> --locked
mise run rust:check-no-docs
```

Run `check` for the Python gate. For Rust changes, run the applicable format, scoped test, clippy, and BSL-sentinel legs separately without documentation.
Mechanics changes also run their Rust conformance and replay contracts. Reject `NaN`, infinity, unchecked overflow, and an iteration order that can change.

Do not edit a baseline to hide a fault. An intentional baseline change requires its ceremony, trailer, and `tools/generate_ceremony_message.py` record.

## Git and merge rules

<!-- Vale: these paragraphs preserve exact Linear fields and Git terms. -->
<!-- vale Vale.Spelling = NO -->
<!-- vale ste.UnapprovedWords = NO -->
<!-- vale ste.NounClusters = NO -->
Linear alone owns current issue identity, scope, status, priority, dependencies, horizon, milestones, schedule, and work. GitHub owns source, PRs, reviews, and historical evidence. The team closed GitHub Project #7 and Project #8. They are historical inputs. The migration is complete, and PER-15 is complete. Neither board is live.

Papers in `docs/gameplay/waiting/` wait for the feature their folder names. They do not say what the game does today.

Create regular lanes from `dev` and target `dev`. Use `feature/`, `fix/`, `docs/`, `refactor/`, `test/`, a `codex/PER-123-short-name` lane, or the `claude/` branch a cloud harness assigns. Link the PER identity as `docs/agents/governance.md` directs: `Part of PER-N` for partial delivery and `Fixes PER-N` only for final acceptance. Never commit directly to `dev` or `main`.

During active development, game updates can break older saves, authored content, APIs, and serialized formats. Keep one current implementation. Do not spend work on compatibility or migrations solely to preserve older versions unless the Director explicitly requests it. Refuse unsupported inputs with a specific error. Delete obsolete code. Do not add shims, aliases, adapters, or deprecated paths.

A critical hotfix alone can branch from and target `main`. Its Director-only merge requires a `dev` backport. For a release, prove `origin/main` is an ancestor of `origin/dev`, then qualify exact `dev` with `main.yml`. After the Director merge, return main through `release:prepare-dev-sync` before `release:tag` can publish.
<!-- vale ste.NounClusters = YES -->
<!-- vale Vale.Spelling = YES -->
Use `type(scope): description`, one logical unit, and the required co-author trailer. Commit with `mise run commit -- "type(scope): description"`; where mise is missing, use plain `git commit` (hooks still run; never `--no-verify`).

Before merge, pin green CI to the PR head SHA. Copilot evidence is advisory. An unresolved review thread blocks.
<!-- vale ste.UnapprovedWords = YES -->
Merge with `mise run pr:merge -- N`. Where it cannot run (no GraphQL in a cloud session, or open code-scanning alerts it refuses on), merge through the REST merge endpoint with `merge_method=merge` and the head `sha`, after the same evidence: CI Gate green on that head, the branch up to date, no unresolved review thread. Do not use `gh pr merge --auto`. The Director controls all merges to `main`.

**Proposal of 25 December 2026, not a rule until the Director decides:** `docs/agents/governance.md` blocks each merge while an alert is open, and the paragraph above permits one. Rule 1: no merge while an alert is open on `dev`. Rule 2, which Claude recommends: a merge uses the scan of its own pull request, `New Security Alerts` must pass, and an old alert does not block it. Until then, both texts stay as they are.

Keep unrelated user changes unchanged. Report an unrelated fault unless the owner expands scope.

## Toolchain and host safety

Use native libraries and `.mise.toml`, `mise.lock`, and `.python-version` pins (ADR252). Install with `mise install --locked` and `mise run install`.
Before you add, pin or update anything Babylon fetches, read `docs/agents/dependencies.md`. `mise run check:pins` enforces it.
Run Cargo from `rust/` to use `rust-toolchain.toml`. Reference tools use `mise exec -- uv run --frozen python` in the project `.venv`. The builder checks SQLite 3.53.1.

Do not set `PYTHONPATH`. Run heavy gates uncapped and serially. Keep `BLAS=1`.

`earlyoom` is the host backstop. Use `mise run mcp:reap`. Do not use broad `pkill`.

## Important traps

<!-- Vale: this block preserves exact identifiers from recurring failures. -->
<!-- vale Vale.Spelling = NO -->
<!-- vale ste.UnapprovedWords = NO -->
<!-- vale ste.NounClusters = NO -->
Read `docs/agents/gotchas.md` for per-tick `WorldState.events`, graph round-trip loss, shared-graph order, Pydantic runtime checks, immutability, and dependency injection.

- `dynamic_hex_state` is sparse. Read `v_hex_state_asof`. `tick_commit`, not
  `MAX(tick)`, marks durability.
- `end-of-file-fixer` can add a trailing newline. Use a tolerant comparison or
  a precise exclusion.
- Workflow `args` can arrive absent or stringified. Parse first. Use a hard
  fallback only for known values.
<!-- vale ste.NounClusters = YES -->
<!-- vale ste.UnapprovedWords = YES -->
<!-- vale Vale.Spelling = YES -->

## Records

Never rewrite an old ADR or report. Add an ADR for a new architecture decision.
A finished paper can leave the tree. [`docs/history.md`](docs/history.md) names the commit that still holds it.
Linear owns status and tasks. Check source and executable evidence before claiming behavior.
