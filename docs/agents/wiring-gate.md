# The Wiring Gate

The wiring gate stops a commit that leaves part of the game unwired. It enforces the wiring
doctrine of ADR109 and NORTH_STAR "Holism as a test" (PER-97). Every crate, BSL rule file,
causal phase, event producer and feature has a row in `rust/wiring.toml`. A row that is not
live says why, names the Linear issue that wires it in, and says when.

## What it checks

`bsl-lint wiring` reads the code and `rust/wiring.toml`. It fails when:

1. a subsystem in code has no row;
1. a row says `live`, `god-mode` or `off` but no game binary reaches its consumer;
1. a row's producer or consumer path or symbol no longer exists;
1. the floating ratchet breaks (next section);
1. a floating row waits for a pull request (`PR #123` in its `reason` or `tracking`) that has
   already merged: say `live`, or say what it waits for now;
1. a content file gives the households a nation (a `household/...` field, or a field with
   `:member NodeType/HOUSEHOLD`, whose name holds the word nation) before the nationalism guard
   ships as a `live` or `god-mode` row `feature/nationalism-guard` (ADR171 OQ9, ADR366 R8; the guard is defined in ADR367).

The gate also runs `mise run check:decisions-ledger`, which fails when the generated ADR
table in `ai/decisions/LEDGER.md` no longer matches `ai/decisions/index.yaml`. Fix it with
`mise run decisions:ledger`. That check is fast, so it runs on every commit.

## The floating ratchet

A row floats when its status is `off`, `test-only` or `not-built`. The number of floating
rows can go down or stay level. It cannot rise without a plan. A row that is new and floats,
or that moves from `live`, `god-mode` or `tooling` to a floating status, must carry both:

```toml
tracking = "PER-123"                 # the Linear issue that wires it in
target = "2 — Interface stage 3"     # a Linear milestone, or a date such as "2027-01-08"
```

Rows that floated before and still float are left alone. The check compares with a base
registry: the pull request's base in CI (`WIRING_BASE_REF`), and `origin/dev` on a local run.
It uses the merge base with `HEAD`, so a branch answers only for its own changes. A named base
that cannot be read fails the check.

## Where it runs

| Place | When | What |
| --- | --- | --- |
| Git pre-commit hook | Each commit that stages Rust, BSL or `rust/wiring.toml` | `mise run check:wiring-gate` |
| Claude Code and Codex hooks | Before each `git commit` or `git push` an agent runs | Blocks hook bypasses; runs the gate |
| CI, Rust Lint job | Each pull request and dev push | `bsl-lint all`, ratchet against the PR base |
| Nightly full suite | 03:30 UTC on dev | Opens a pinned, red-labelled issue when red |

Install the Git hooks with `mise run hooks`. The `CI Gate` check is required on `dev` and
`main`, and it fails when Rust Lint fails.

## When it refuses

The refusal names each problem as `file:line`, what is wrong, and the exact fix. Fix the
rows, `git add rust/wiring.toml`, and commit again. `mise run wiring:report` lists every row
by status.

The gate fails closed. When `mise` or `cargo` is missing, or the check cannot build, it
refuses the commit and prints how to install the toolchain: `mise install --locked`, then the
Rust toolchain named in `rust/rust-toolchain.toml`.

Do not bypass the gate. The agent hooks block `git commit --no-verify` or `-n`,
`git push --no-verify`, `SKIP=` and `core.hooksPath` overrides. CI runs the same check, and
dev refuses the merge.

## Adding a check

`check:wiring-gate` in `.mise.toml` is a list of commands. Add a commit-time check as one
more command. A check reads `WIRING_GATE_SCOPE` (`staged`, `worktree` or `all`) and exits at
once when nothing it reads has changed.
