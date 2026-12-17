# Event store tables schema ceremony — 2026-12-10 (closed)

Part of PER-381. The source change was committed first (`e458015ae`). The
census and the inspection-copy steps were then done on a task-owned
PostgreSQL 17.11 database (see "Census and predecessor", below). No census
row was edited by hand.

## What changed in source

`e458015ae` stores each committed period's causal events with its marker:

- `babylon_state.causal_event_v1`: one row per event (campaign, period,
  ordinal, event id, the marker's tick content hash, the event's canonical
  JSON).
- `babylon_state.event_decision_v1`: one decision body per digest an event's
  cause names.
- `public.v_observer_causal_event_v1` and `public.v_observer_event_decision_v1`:
  two full-observer views over committed periods only. They join the observer
  role's grants; the known-preview reader holds none.

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `56d8ff96e231b0f481b7624e004cc8bd40db1859691ae0b700366dac204a265f` | `6e1b0a88907a39f4fe185d210933620868849c8227c1f7635098e6c6c4d49e97` |
| SHA256 of `current_views.sql` | `17cebfb93200227e4577764419f9883388ad5cc2e62952652b3d40a10d0c9363` | `efcee5ca65ccd68350790510fcf99c98b029eda93d4621c7587a05b8bc0f74be` |
| schema marker (`current_schema_sha256`) | `054466c710ca4a34b98c33b3b677ceed72e622775d612753a916cc58fb95b942` | `b7ea01e5ed0d203c1d686cee4ede541077325dd628bf59d4b0995c97c45addb9` |
| census rows | 250 | 254 |

## Three repairs the census and live tests required

The ceremony could not close on `e458015ae` as it stood. Three defects of
that commit were repaired here, each the smallest change that lets the
commit's own design hold:

1. **The observer role could not be provisioned.** The privilege census
   (`READER_PRIVILEGE_CENSUS_SQL` in `reader.rs`) and the observer's
   held-authority query (`HELD_SQL` in `observer_reader/observer.rs`) name
   every public view they look at. Neither named the two new views, so
   `provision_observer_role` granted them and then could not see the grant,
   and refused with `Authority`. The fresh-install test failed there. Both
   lists now name the two views. Because `reader.rs` is a census header
   source, its `# source|reader.rs|` line moves (`ad36d985...` to
   `db8cf6ff...`).
2. **The inspection copy read the new tables from a predecessor.** `history()`
   in `inspection_copy/rows.rs` copied every `HISTORY` table without asking
   `carries`, so a copy from any older layout failed on
   `babylon_state.causal_event_v1`. It now skips a table the source layout
   does not carry, as `period()` already did.
3. **The live causal events test made one login twice.** It asked for a
   reader login with the same suffix as its observer login on the same
   target, so the second `CREATE ROLE` collided. The reader login now has its
   own suffix (`causalpreview`).

## Census and predecessor

The census ran on 9–10 December 2026 in a container that
`tools/run_rust_postgres.sh` (focus `reference_integrity`) created and
removed. It used the pinned image (PostgreSQL 17.11), an anonymous volume and
a random canary. The runner's ignored test
`live_fresh_install_is_atomic_idempotent_and_all_current_role_configs_are_admitted`
installed the current schema and provisioned the reader and observer roles,
which produced the four role variants. A temporary capture in
`verify_current_census_timed`, never committed, wrote the rows that
`read_census_rows` returned, named by test thread, and let the install
continue past the census check that still held the old fixtures. The capture
was removed before any test below.

The test's fourteen captures held four distinct censuses. Each matched
exactly one old fixture in all rows but six, which named the variant: owner,
reader, reader and observer, observer. In every variant:

- added: `relation|babylon_state|causal_event_v1`,
  `relation|babylon_state|event_decision_v1`,
  `view|public|v_observer_causal_event_v1`,
  `view|public|v_observer_event_decision_v1`;
- changed: `relation|babylon_state|campaign` and
  `relation|babylon_state|tick_commit` (the two tables the new foreign keys
  reference; their digests are the same in all four variants).

The two view rows are equal in the owner and reader variants and equal in the
observer and reader-and-observer variants: only the observer grant differs.
Three header source lines move in each file: `current_schema.sql`,
`current_views.sql` and `reader.rs`. The two fresh-schema fixtures do not
change.

In `inspection_copy/source.rs`, the old layout is the seventh entry in
`SOURCES`, with marker `054466c7...` and the four footprints that the
preceding ceremony set (`dea51ef2...`, `b80862c6...`, `e67f2354...`,
`5d8f34f8...`). It lacks both causal event tables, which `carries` already
decides for every entry in `SOURCES`. The membership-value unit test now
counts the five oldest predecessors against `SOURCES.len() - 2`. The live test
`predecessor_inspection_copies_only_the_named_campaign_without_adopting_its_database`
first drops the two views and the two tables in its private source and sets
the old marker, then copies from that layout before the existing steps go
back further. `CURRENT_MARKER` is
`b7ea01e5ed0d203c1d686cee4ede541077325dd628bf59d4b0995c97c45addb9`. The four
`CURRENT_FOOTPRINTS` are:

- `52d9c916c52a6ae2454240531f3f39398847f9d569e1ca9072f2d2953d2e0299`
- `e622ff0b93b89ac657f91cc603572e09d753942f108934a83b194da790be08b0`
- `7893dc099e92c5f35c7205644ba52db315e2d72468a751dfcf37fd9124397dfd`
- `e9c24a4dfb4f7cec2d3b5cd39040575ea80abc805c2e102c1cb229c236d5c119`

## Checks

| check | result |
| --- | --- |
| `current_census_provenance_matches_exact_constructed_sources`, `the_current_layout_is_the_one_this_file_names` | 2 passed |
| `cargo test -p babylon-persistence --locked` | 1,395 passed, 0 failed, 193 ignored |
| live focus `reference_integrity` | `current_schema::live_tests` 9 passed; `reference_integrity` 3 passed; 0 failed |
| live focus `money_journal` (money journal, inspection copy, financial writer) | 5 passed, 0 failed |
| live focus `reader`, `reader_role_live` | 7 passed, 0 failed |
| live focus `reader`, `observer_material_live` | 26 passed, 1 failed (below); `committed_organizer_events_read_back_only_to_the_full_observer` passed |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings -D clippy::cognitive_complexity` | clean |
| `cargo run -p bsl-lint --locked -- all` | exit 0, no errors (existing W-SENTINEL warnings only) |

The one failure, `adjusted_country::the_adjusted_country_is_created_played_and_reopened`
(`period 1 is not reopened: Graph(EconomicCatalog(Identity))`), fails the
same way on `c8a4f294b`, the parent of `e458015ae`, run alone with the
`adjusted_country` focus. It is older than the event store and is not
repaired here. Because the `reader` focus stops at that failure, its later
`michigan_county_cards` phase did not run.

## Drift

Built with `tools/generate_ceremony_message.py::build_drift_table`. That tool
counts lines that differ by position, so the four inserted census rows shift
every later line and the count is 223. By content (`git diff`), each file
changes in three header lines and two census rows and gains four census rows
(9 lines in, 5 lines out), as named above.

| file | status | rows (old→new) | changed cells | max \|Δ\| |
| --- | --- | --- | --- | --- |
| rust/crates/babylon-persistence/src/fixtures/current_schema_census.txt | modified | n/a | 223 | n/a |
| rust/crates/babylon-persistence/src/fixtures/current_schema_reader_census.txt | modified | n/a | 223 | n/a |
| rust/crates/babylon-persistence/src/fixtures/current_schema_observer_census.txt | modified | n/a | 223 | n/a |
| rust/crates/babylon-persistence/src/fixtures/current_schema_reader_observer_census.txt | modified | n/a | 223 | n/a |

## Existing databases

The repository keeps one current schema and no migrations
(`docs/agents/governance.md`: refuse existing incompatible databases before
mutation; never migrate, reset or delete them). A database installed before
this change carries the old marker and is refused by the new build. Its
campaigns stay readable through the inspection copy, which names the old
layout as a predecessor and copies no causal events from it: that layout
stored none.
