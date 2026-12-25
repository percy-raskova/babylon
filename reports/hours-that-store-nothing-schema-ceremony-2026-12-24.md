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
| SHA256 of `current_schema.sql` | `6f2bb53374a21a7170c205f56886d6211a09520dd8ec6a761377e1dd0c0ae8b7` | `3e06c49cb65c55b9bdd892e058744454b44742bf7af0f0cafab5eaa6498becee` |
| schema marker (`current_schema_sha256`) | `dc57902549ef1075767f2fab93b43819aa0feb096b4c0c574f408f5156671e39` | `468aabe46f315df3da6fc16dd8beda82a6c679897ba64c24ce998517047faf47` |
| census rows | 258 | 258 |

## Census and predecessor

The census ran as in `named-actors-schema-ceremony-2026-12-23.md`: a disposable container of
the pinned PostGIS image (PostgreSQL 17.11) with pgvector 0.8.5 and without h3, the three
migration files in an empty database, and `postgres_catalog.sql` once for each of the four
role variants.

The method was proved first on the old layout: from `dev` at `e14ec4b42` it gave all four
committed fixtures row for row, the old marker and the four old footprints.

In every variant of the new layout one row changes,
`relation|babylon_state|labor_node_identity_v1`, and none is added or removed. The header line
of `current_schema.sql` moves with it, and so does one of `observer_reader.rs`, which was
already stale on `dev`. The two fresh-schema fixtures do not change.

In `inspection_copy/source.rs` the old layout is the sixteenth entry in `SOURCES`. It holds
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
