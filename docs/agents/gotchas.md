# Common Gotchas

`tick_commit` marks durability; `MAX(tick)` does not. A failed detached tick
must publish neither graph changes nor receipts. `dynamic_hex_state` is sparse:
read `v_hex_state_asof` through the authenticated observation boundary.

Reference SQLite and Parquet are data preparation artifacts. The production
game writes PostgreSQL through Rust. Retired Python `WorldState`, graph
conversion, and `model_copy` advice is no longer an engine implementation guide.
For retained Pydantic data tools, `model_copy(update=...)` skips validation.

## Postgres Data Volumes Are Lineage-Bound

The container default is `babylon-pg-alpine-c-utf8-v2`. Fresh clusters use
Postgres 17's built-in `C.UTF-8` locale provider and receive an exact lineage
marker only after initialization and every init script complete successfully.
Startup accepts an empty data directory or that exact marked lineage. It rejects
every other nonempty directory before changing ownership, mode, or content.
This is an accidental/recoverability lineage fence, not an adversarial
attestation. A process that can write `PGDATA` can forge both the marker and
cluster metadata. The contract protects operators from accidental physical
reuse across incompatible image/libc lineages; it is not a security boundary.
The injected check is deliberately fail-before-chown. No wrapper or fallback is
allowed to run around the digest-pinned upstream entrypoint.

Keep both retired volumes outside Compose. Preserve the Debian volume
`babylon-pg-data` and the PostGIS 3.5 volume `babylon-pg-alpine-c-utf8-v1`.
Keep them unchanged and never attach either to the current image.
`mise run db:nuke` removes only the current Compose volume. It does not remove
either retired volume or a bind-mounted `BABYLON_PG_DATA` directory.

The repository does not automate physical-volume migration. If an old volume
contains valuable data, keep it unchanged. Plan an offline logical dump/restore
with the original image for that volume (`pg_dump`/`pg_restore` or `pg_dumpall`).
Use this process to recover data. A logical restore assigns new column
versions. A copy can match every row and still fail the runtime check on
reopen. To preserve the original catalog, use a physical backup with the
same image lineage. Keep the original until you check recovery. `REINDEX`,
collation metadata refresh and extension updates cannot make physical reuse
safe across different C libraries.

The image uses Alpine 3.24.4, Postgres 17.12 and PostGIS 3.7.0. It includes
H3 and H3/PostGIS 4.5.0, `pgvector` 0.8.5 and the built-in `C.UTF-8` locale.
The image contract pins the base and source archive checksums. The build takes all
published Alpine fixes. Rebuilds can differ in their package revisions.
The exact lineage marker is
`babylon-postgres-lineage-v1|postgres=17|locale-provider=builtin|locale=C.UTF-8|encoding=UTF8|postgis=3.7.0|h3=4.5.0|h3_postgis=4.5.0|vector=0.8.5`.

Postgres 17.12 stores a WAL position in each column's `pg_attver` option.
[The Postgres notes on column versions](https://github.com/postgres/postgres/blob/REL_17_12/src/backend/catalog/README.attver.md)
explain why two installs of the same schema have different values. The live
census requires one positive version per column, checks the WAL upper bound
and rejects decreasing versions within a row type. Across installs, the
digest compares relative version ranks and every user option. Columns
created together must still have the same rank. This includes columns of
named composite types.

The installer records a SHA-256 of the full raw options in
`babylon_meta.current_schema.raw_attributes_sha256` in the same transaction
as the schema identity. On every reopen, even after a lost acknowledgment,
the runtime checks that digest before it writes. It rejects any mismatch
and never replaces the original digest. Only the inspection tool can
read an older schema with a known identity and matching catalog.

After changing the base image, measure both fresh databases (with and
without `babylon_intel`) and the owner, reader, observer and combined grant
layouts on independent installs. Compare every logical row. Check that
local fingerprints distinguish installations and that a user option
such as `n_distinct` still causes rejection. Record the current catalog
sources and image provenance in the fixtures. The game schema marker
changes only when the schema sources change.
