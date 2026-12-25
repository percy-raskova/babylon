+++
date = "2026-12-25T03:07Z"
topics = ["old-version", "architecture"]
status = "accepted"
decided_by = "claude: she approved the removal; which files hold these parts is upkeep"
issue = "PER-353"
replaces = ["ADR228: no screen ever read the dossier", "ADR237: a strike is called through the organizer's own orders", "ADR242: nothing in the game wrote or read the claim"]
changes = ["ADR227: the budget's storage stays, its price list and its receipt leave", "ADR235: the batch stays, its language-neutral contract file leaves", "ADR236: the allocation stays, its language-neutral contract file leaves"]
open = []
readings = []
+++
# The parts that no program used leave the code

The Director agreed on 25 December 2026 that the parts she once approved and the game never uses may leave:
"Yes, all three parts". Each of these was read by its own tests alone.

| What left | What it was | What does the work in the game |
| --- | --- | --- |
| `rust/crates/babylon-rtd` and its contract files | The contract of a Detroit and Windsor page | The Archive's county pages |
| `strike.rs`, `slice_split.rs` and `codec.rs` of the practice contract, with their contract files | Early drafts of the organizer's acts | `organizer/`, and `babylon_kernel::shares` for a split |
| `tick_commit_claim.rs` | A lock on saving that nothing took | The commit itself, which writes its marker last |
| `spatial_reference_installer.rs` | An installer of seven tables that nothing read | `h3_reference_installer.rs` |
| `rust/crates/bsl-test` | A harness that only its own tests ran | Each crate's own tests |
| `production_evidence_v3` and `v4` vectors and their maker | Examples of two old save formats | The live format's tests |
| `national_periphery_trace.rs` | A printout of a switch that is off | None |

Two tests of the budget's storage and the tests of the organization limits stay, because the game's loader
runs that code.

Read any of them in commit `0a079d3df`.
