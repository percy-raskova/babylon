# Wear receipt rows schema ceremony — 2026-12-03 (closed)

Part of PER-370. The source change was committed first. The census and the
inspection-copy steps were then done on a task-owned PostgreSQL 17.11
database (see "Census and predecessor", below). No census row was edited by
hand.

## Ruling

The Director ruled by decision card on 3 December 2026: "Lift it, with the
schema change". A period stores one equipment wear receipt for each installed
cohort it wore, and the installed cohorts have their own bound of 524,288
rows. The material register ceiling stays at 1,000,000,000 bytes (ADR269 is
unchanged).

## What changed in source

The stored wear family (zero-based family 30, tag 31) takes the installed
cohorts' bound in place of the general 65,536 rows.

| figure | before | after |
| --- | --- | --- |
| wear receipt rows a period | 65,536 | 524,288 |
| canonical receipts, site format | 925,434,745 | 1,006,175,097 |
| canonical receipts, company format | 947,585,922 | 1,028,326,274 |
| stored receipt package, site format | 925,437,040 | 1,006,177,392 |
| stored receipt package, company format and SQL check | 947,588,276 | 1,028,328,628 |

Every byte figure moves by 458,752 rows x 176 bytes = 80,740,352 bytes. The
stored package stays under PostgreSQL's `bytea` limit of 1,073,741,823 bytes
by 45,413,195 bytes.

One SQL line changes, in `babylon_state.material_tick_v3`:

```sql
receipt_storage_bytes bytea NOT NULL CHECK (octet_length(receipt_storage_bytes) <= 1028328628),
```

No receipt domain, receipt version, wire format or content digest changes.

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `0714163581618098323575052269269a206ed5501d20c8c7e6e26736e7ebca34` | `56d8ff96e231b0f481b7624e004cc8bd40db1859691ae0b700366dac204a265f` |
| schema marker (`current_schema_sha256`) | `39e625875539577ccce7d0768d20f01c6084aa08d56df890dcd26486369afedb` | `054466c710ca4a34b98c33b3b677ceed72e622775d612753a916cc58fb95b942` |
| census row `relation|babylon_state|material_tick_v3` | `75a8ce8978a44c4b354847466fd6a2f2127a5ba0dbeb02397d887904cf8889b2` | `4e9c1b4624bd828317995a859114a1d10ac3b5dbd8c52c10d449cac3df134e62` |

A throwaway PostgreSQL 16 cluster holding only this table and its parent was
read with `postgres_catalog.sql`. Between the old and the new table the
census payload of `material_tick_v3` differs in one field: the definition of
the check on `receipt_storage_bytes`. PostgreSQL 16 does not reproduce the
17.11 digest, so that run proves the extent of the change and not the new
digest. The cluster was deleted.

## Census and predecessor

The census ran on 3 December 2026 in a container that
`tools/run_rust_postgres.sh` created and removed. It used the pinned image
(PostgreSQL 17.11, PostGIS 3.5.7), an anonymous volume and a random canary.
The runner's ignored test
`live_fresh_install_is_atomic_idempotent_and_all_current_role_configs_are_admitted`
installed the current schema and provisioned the reader and observer roles.
That produced the four role variants. A temporary capture, never committed,
wrote the rows that `read_census_rows` returned. The capture also let the
install continue past the census check, which still held the old fixtures.
The capture was removed before any test below.

In each of the four variants the census matched the old fixture in every row
but one, `relation|babylon_state|material_tick_v3`. Its new digest is the same
in all four. Row order and row count (250) are unchanged. Two source
lines in each header move:

- `# source|current_schema.sql|`: the new SHA256 above.
- `# source|observer_reader.rs|`: `97d50c47...` to `9a87bc01...`. This line
  was already stale on `origin/dev`: `observer_reader.rs` changed after the
  fixtures were last taken, and no test reads `.rs` source lines. The census
  ran against the file as it is now, so the header records it.

The two fresh-schema fixtures do not change.

In `inspection_copy/source.rs`, the old layout is the sixth entry in
`SOURCES`, with marker `39e62587...` and the four footprints the old fixtures
give (`3f39105e...`, `5e2c844d...`, `b755f50d...`, `eb616d22...`). It holds
the membership value table, so `WITHOUT_MEMBER_VALUES` and `carries` do not
change. The unit test on that table now checks the five oldest predecessors
only. The live test
`predecessor_inspection_copies_only_the_named_campaign_without_adopting_its_database`
first restores the old bound on `receipt_storage_bytes` in its private source
and sets the old marker. Then it copies from that layout before the existing
steps go back further. `CURRENT_MARKER` is
`054466c710ca4a34b98c33b3b677ceed72e622775d612753a916cc58fb95b942`. The four
`CURRENT_FOOTPRINTS` are:

- `dea51ef2d59e521d004fb0336a6fa1dd0e04327a67faccb7ff6c166b6c034289`
- `b80862c6e67e2f64b86a6463ab24639b3e512467dd11dfe00d3870f159f46c44`
- `e67f2354159cfed6fe6357303e4d1239427ede9431821f6f8d05a01406b09862`
- `5d8f34f8988ebe71b6129ffb930a7bc74e0f6e8a81f0612ff25cd15221499d76`

## Checks

| check | result |
| --- | --- |
| `current_census_provenance_matches_exact_constructed_sources`, `the_current_layout_is_the_one_this_file_names` | 2 passed |
| `cargo test -p babylon-persistence --locked` | 1,293 passed, 0 failed, 174 ignored |
| live focus `money_journal` (money journal, inspection copy, financial writer) | 5 passed, 0 failed |
| live schema tests (focus `reference_integrity`) | `current_schema::live_tests` 9 passed; `reference_integrity` 3 passed; 0 failed |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings -D clippy::cognitive_complexity` | clean |
| `mise run check:bsl-sentinels` | exit 0, no E-SENTINEL |

## Drift

Built with `tools/generate_ceremony_message.py::build_drift_table`. The three
changed lines in each file are the two header lines and the one census row
named above.

| file | status | rows (old→new) | changed cells | max \|Δ\| |
| --- | --- | --- | --- | --- |
| rust/crates/babylon-persistence/src/fixtures/current_schema_census.txt | modified | n/a | 3 | n/a |
| rust/crates/babylon-persistence/src/fixtures/current_schema_reader_census.txt | modified | n/a | 3 | n/a |
| rust/crates/babylon-persistence/src/fixtures/current_schema_observer_census.txt | modified | n/a | 3 | n/a |
| rust/crates/babylon-persistence/src/fixtures/current_schema_reader_observer_census.txt | modified | n/a | 3 | n/a |

## Existing databases

The repository keeps one current schema and no migrations
(`docs/agents/governance.md`: refuse existing incompatible databases before
mutation; never migrate, reset or delete them). A database installed before
this change carries the old marker and is refused by the new build. Its
campaigns stay readable through the inspection copy once step 2 names the old
layout as a predecessor. No stored receipt or register needs rewriting: every
package stored under the old bound is valid under the new one.
