# The Service-Market Mend (PER-370) Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development
> (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use
> checkbox (`- [ ]`) syntax for tracking.

**Goal:** A business reaches the whole market of a service input, not only the provider its row ties it to.
Three parts, built together behind one flag of the market policy that no world asks for.

**Ruling:** The Director ruled on 3 December 2026, by decision card, "Build all three behind a flag". The
ruling covers these three parts and nothing else. No other engine rule changes. A catalog that does not ask
keeps every byte.

**Evidence:** PER-370, the comments of 3 December ("Where the collapse sits", "A buildable mend that holds
goods output", "the slow fall that remains"). The probe is `per370-probes/R.patch` in the project files, run as
`KNOCK=12f` ("R4"). It shows where each part sits and what it computes; it is not the code to ship.

**What the mend does not do.** The probes after R4 showed that the mend turns a collapse into a fall of about
2% a period. It does not make the country hold. No test in this plan asserts that it holds.

**Tech Stack:** Rust (`babylon-material-circuit`, tests of `babylon-persistence`);
`contracts/material_circuit_v4.yaml`.

## The three parts

1. **Re-matching at admission** (`services/admission.rs` `admit_stage`, new leaf `services/rematch.rs`).
   Under the flag every provider of a product in the order of paying offers what its plan can make in the
   stage, not only what its own buyers could fund; its batches are cut to what was admitted, as a product open
   to a carry is cut today (C6). After the stage's markets have cleared, what a business asked of its
   provider and was not admitted is offered to the other providers of the same product that have units left,
   the lowest posted price first (ties by site id), at that provider's posted price, in whole units, as far as
   the buyer's cash pays. It is offered only where the buyer's own provider has nothing left. Each sale is its
   own funded order with its own receipt. Households, wants and public provision are not re-matched.
2. **Market-wide hiring bound** (`adjustment/bound.rs` `maker`). Under the flag the inputs term reads, for
   each service input in the order of paying, what every provider of the product plans to make in the next
   period within its capacity, capped by the caps of the maker's own rows, in place of what its tied providers
   offer it.
3. **Service-input cash floor off** (`services/admission.rs` `requests`). Under the flag a business's
   request for a service input carries no cash floor, so no reader of the request applies
   `ServiceInputPolicy.cash_floor` to the business's purse.

**One flag, not three.** `MarketClearingPolicy::service_inputs_from_the_market`. The probes measured each part
alone as no better than the baseline (PER-370, 3 December: part 1 alone 34.3M people at close 13 against
35.5M). The ruling is for the three together. Three switches would add eight byte forms to pin and seven
rule sets nobody asked for.

**Stored format.** No state field, receipt or receipt field is added. A re-matched sale is a
`ServiceOrder` and a `ServicePerformanceReceipt` like any other; its order id is new
(`recurring_service_rematch_order_id`). A catalog that asks writes a catalog version right after the domain
bytes, before every other version, then the bytes the same catalog writes without it, as rule A5 does on its
draft branch. A5's draft claims version 13 and is not merged. This plan takes 14 and leaves 13 to A5. The two
branches both change `append_tail_versions`, the contract and its pinned digest, so the second to merge must
rebase them.

**Where the built rule departs from the probe.** Three places, each on purpose, so the built rule's figures
are its own and Task 4 measures them.

1. A request is re-matched only where the buyer's own provider has nothing left after its market. The probe
   offered every unmet request, also one that was short of money at a provider with units left.
2. Only products in the order of paying are opened to offer and read market-wide by the bound. The probe
   opened every commitment of the stage, public provision too, and read every service input market-wide.
   Public provision is shared in proportion and is never re-matched.
3. The bound caps the market's plans by the caps of the maker's rows: the admission never asks for more. The
   probe had no cap.

Measured over thirteen periods of the country, each departure put back alone: the second is the whole
difference from the probe's figures (109.5M people at work at close 13 against the probe's 112.5M). The
probe let public providers make their plan and cut it to what was admitted, in place of today's cap by what
buyers could fund at the posted prices. That is a change to public provision, outside the three parts and
outside the ruling, so it is not built. The first and the third departure change no figure by more than 4
thousand people.

The probe's process-wide switches, its trace and its thread-local cache are not built. What a provider has
left is read from the receipts once the markets have cleared, in place of a running count.

## Global constraints

- Work only in `/home/claude/wt-mend`, branch `feature/PER-370-service-market-mend`. Never push.
- One cargo process at a time. `CARGO_TARGET_DIR=/home/claude/babylon/rust/target`.
- No pinned value of an existing test changes. No assertion is loosened.
- Quantities are `u64`, money is `i128` millionths; arithmetic is checked.
- A contract line changes with `MATERIAL_CIRCUIT_SOURCE_SHA256` in the same commit.
- If a part needs a change outside the three, stop and report.

## Tasks

### Task 1: Pin the bytes of worlds that do not ask

- [ ] `tests/market_clearing/market_inputs.rs`: fingerprint service worlds without the flag (a business with one
  provider, with two, with the hiring bound, short of supply, with households) over three periods: catalog
  digest, each period's state digest and transition. Pin the hashes on the unchanged engine. Commit.

### Task 2: The flag and its catalog version

- [ ] Tests first (`catalog.rs`): a policy that asks writes 14 before the bytes without it; the digest changes.
- [ ] Add `service_inputs_from_the_market` to `MarketClearingPolicy`; every hand-built policy sets `false`.
- [ ] `wire/catalog.rs`: version 14. Contract lines and digest. Commit. The pin of Task 1 is unchanged.

### Task 3: The three parts, tests first

- [ ] `ServiceFixture` gains the flag, a floor on the business's rows, a price for the second utility and a
  second utility the business is not tied to (a cap of 0 at it).
- [ ] Part 3 test: a business with a floor buys what its cash above the floor pays; under the flag, what its
  cash pays.
- [ ] Part 1 tests: a short provider's unmet request is sold by the other provider at its posted price and the
  business makes its batches; without the flag nothing moves; a buyer whose own provider has units left is
  not re-matched; the sale stops at the buyer's cash.
- [ ] Part 2 tests: the bound counts the market's plans, capped by the rows' caps.
- [ ] Build each part; the pin of Task 1 is unchanged; the crate's tests pass.

### Task 4: The country's counts

- [ ] A rule set of the bench, the country's set with the flag.
- [ ] Flag off: `the_rebuilt_opening_closes_its_first_periods` gives the baseline people at work at closes 1
  to 8 (161,707.0; 154,021.7; 138,600.3; 124,152.4; 109,242.5; 95,772.1; 78,181.5; 55,479.5 thousands).
- [ ] An ignored thirteen-period count plays the country with and without the flag and prints people at work,
  goods made and services made at each close. It asserts money constant, no period refused, no band failed,
  and that people at work at close 13 with the flag is well above the figure without. It does not assert
  that the country holds.
- [ ] Report the figures against the probe's (162.4 / 142.2 / 127.4 / 112.5 M at closes 1/4/8/13; goods 124.9
  and services 326 at close 13; money 37,560.640) and explain each difference. Nothing is tuned to match.

### Task 5: Checks

- [ ] `cargo fmt --all -- --check`; clippy for the touched crates; `bsl-lint` with no `E-SENTINEL` line.
