# Schema ceremony: hours that store nothing — 2026-12-24

Part of PER-425 (ADR322 H2). The labor ledger can send hours to an end of its own, because
hours of lending, renting out and guarding go into no good. The stored ledger has to accept
that end. No census row was edited by hand.

## What changed in source

`babylon_state.labor_node_identity_v1` in `current_schema.sql`: the check on `purpose` lists
`stores_nothing` beside the ledger's other ends. No table, column, view or routine is added.

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `b353c84e8cd5e47cfb26a6d22bb8828040794bd13bdb7437449a50d181c3182c` | `7ed4eee61a15440a0bf9ece79feff019abe63d0d7f58a0e57553a8ed50745b60` |
| schema marker (`current_schema_sha256`) | `c4774b8d725513205cc7eba978047105c018d6143807b65040fedbc8d06d6552` | `eec514653eacd858444cd4fbf810334e4d0b314789f767cf2a4effa7a6a82c6f` |
| census rows | 258 | 258 |

## Census and predecessor

The census ran as in `named-actors-schema-ceremony-2026-12-23.md`: a disposable container of
the pinned PostGIS image (PostgreSQL 17.11) with pgvector 0.8.5 and without h3, the three
migration files in an empty database, and `postgres_catalog.sql` once for each of the four
role variants.

It was taken a second time after homes and rent went into `dev` (`db005d851`), whose layout is
the one before this change. The table above compares with that layout.

In every variant of the new layout one row changes,
`relation|babylon_state|labor_node_identity_v1`, and none is added or removed. The header line
of `current_schema.sql` moves with it, and so does one of `observer_reader.rs`, which was
already stale on `dev`. The two fresh-schema fixtures do not change.

In `inspection_copy/source.rs` the old layout is the seventeenth entry in `SOURCES`. It holds
every table the new one holds. `CURRENT_MARKER` and `CURRENT_FOOTPRINTS` name the new layout.

## Drift

| file | lines in | lines out |
| --- | --- | --- |
| rust/crates/babylon-persistence/src/fixtures/current_schema_census.txt | 3 | 3 |
| rust/crates/babylon-persistence/src/fixtures/current_schema_observer_census.txt | 3 | 3 |
| rust/crates/babylon-persistence/src/fixtures/current_schema_reader_census.txt | 3 | 3 |
| rust/crates/babylon-persistence/src/fixtures/current_schema_reader_observer_census.txt | 3 | 3 |

## Existing databases

The repository keeps one current schema and no migrations. A database installed before this
change carries the old marker, so the new build refuses it in plain words and changes nothing
in it. A game saved before this change does not open in the new build.
