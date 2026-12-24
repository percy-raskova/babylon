# Named actors schema ceremony — 2026-12-23

Part of PER-425 (ADR420, step 1). An act names its actor and its target by id. Two
tables now hold the name for each of those ids, so that the database and the game's
pages can say who did what to whom. No census row was edited by hand.

## What changed in source

- `babylon_state.actor_v1`: one row per organization and State apparatus of a
  campaign (id, kind, name).
- `babylon_state.workplace_v1`: one row per workplace an act can be done to (site,
  unit of hours, name): the organization's own and the others of its county.
- `public.v_observer_actor_v1` and `public.v_observer_workplace_v1`: the full
  observer's views of both. The known-preview reader holds none.

The founding transaction writes the rows from the captured foundation. Opening a
campaign builds them again from the saved foundation and refuses rows that differ
(ADR420 K6, the storage law).

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `8c1ed733e0b52d0ee21b6218de781d73ed2229e34fb6a9c3ac316e92dacc032c` | `6f2bb53374a21a7170c205f56886d6211a09520dd8ec6a761377e1dd0c0ae8b7` |
| SHA256 of `current_views.sql` | `96d6b961423ae06ffb9ae5d4b155144b2473b1d4ad9718e4e2bae59e921925cd` | `046bc65851255eeb40d15b4855815498daa0f98c4d3a4c331ccf1d7b1e128d43` |
| schema marker (`current_schema_sha256`) | `937df9e3e62da55de0713e7a550ec21569d60b728d0fb3a97b92ab9ceacfb792` | `dc57902549ef1075767f2fab93b43819aa0feb096b4c0c574f408f5156671e39` |
| census rows | 254 | 258 |

## Census and predecessor

The census ran in a disposable container of the pinned PostGIS image (PostgreSQL
17.11), with pgvector 0.8.5 built from the pinned source and `docker/postgres/initdb`.
It lacked the h3 extension, which no installed schema creates. A script outside the
repository installed the three migration files into an empty database, provisioned the
reader and observer roles with the grants the runtime gives them, and ran
`postgres_catalog.sql` under the runtime's limits and search path, once for each of
the four role variants.

The method was proved first on the old layout: from the tree at `9e554cf56` it gave
all four committed fixtures row for row, the old marker and the four old footprints.

In every variant of the new layout:

- added: `relation|babylon_state|actor_v1`, `relation|babylon_state|workplace_v1`,
  `view|public|v_observer_actor_v1`, `view|public|v_observer_workplace_v1`;
- changed: `relation|babylon_state|campaign`, which the two foreign keys reference.

Four header source lines move in each file: `current_schema.sql`,
`current_views.sql`, `reader.rs` and `observer_reader.rs`. The last two had
already been stale on `dev`. The two fresh-schema fixtures do not change.

In `inspection_copy/source.rs` the old layout is the fifteenth entry in `SOURCES`. It
holds every table but the two new ones. `CURRENT_MARKER` and `CURRENT_FOOTPRINTS` name
the new layout.

## Drift

| file | lines in | lines out |
| --- | --- | --- |
| rust/crates/babylon-persistence/src/fixtures/current_schema_census.txt | 9 | 5 |
| rust/crates/babylon-persistence/src/fixtures/current_schema_observer_census.txt | 9 | 5 |
| rust/crates/babylon-persistence/src/fixtures/current_schema_reader_census.txt | 9 | 5 |
| rust/crates/babylon-persistence/src/fixtures/current_schema_reader_observer_census.txt | 9 | 5 |

## Existing databases

The repository keeps one current schema and no migrations. A database installed before
this change carries the old marker, so the new build refuses it, says in plain words that
another version made its saved games, and changes nothing in it. This was checked on a
database that the runtime of `9e554cf56` had set up. A game saved before this change does
not open in the new build.
