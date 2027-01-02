# Ledger schema integration, 26 December 2026

Part of PER-425, ADR322 H2. The [24 December ceremony](hours-that-store-nothing-schema-ceremony-2026-12-24.md)
describes #1387 at `842799d4535f104b6ed897b4e1bfaf4f21f8ead1`. This candidate applies its
`stores_nothing` purpose to `cf46d45a96ddcad69d3220093c359e8204d9929e`.

## Layout

The inspection reader keeps all 18 predecessors. The former current layout becomes the
nineteenth with its four role footprints. Only a founding can cross by inspection.
An older saved campaign still cannot resume under the new marker.

| Identity | SHA-256 |
| --- | --- |
| Previous marker | `859fecb219d6e3c74747797b7f650fd7cb9c204b6a8f695bb584a9c9ca11b31d` |
| Candidate marker | `48c91f9f2d012b6b2b3d49972472b4bf772448c2a6663ef6e5b9b645b4ac0f0d` |
| Candidate `current_schema.sql` | `864b337a7ae59e49b437107f4448e799eeeedeb8c41e0c7fd7eb266f2717b373` |

Each 258-row census keeps the base entries except for `babylon_state.labor_node_identity_v1`.
That entry comes from #1387's PostgreSQL 17.11 fixture. Its table and indexes match the
candidate byte for byte. The headers track the new SQL and correct a stale
`observer_reader.rs` digest. The two fresh-schema fixtures stay unchanged.

## Evidence and remaining checks

Independent calculations reproduced both inputs' markers and all eight footprints.
An isolated Rust harness passed nine inspection tests and three schema tests using the
repository parser and system SHA-256. The full locked crate still needs verification.

A separate single-user PostgreSQL 17.12 diagnostic omitted the PostGIS point and its index.
The raw catalog differed from the pinned fixtures. Excluding host-generated `pg_attver`
options from that diagnostic alone reproduced both labor relation digests. Production
catalog checks remain exact. The pinned four-role census and live save checks remain open.

Run from the repository root with the locked dependencies and the pinned disposable image.
Verify all four grants, old-save refusal without writes, inspection and recorded labor.

```sh
set -e
(
  cd rust
  cargo test --locked -p babylon-persistence --lib current_schema::tests::
  cargo test --locked -p babylon-persistence --lib inspection_copy::source::tests::
)
for focus in reference_integrity money_journal reader
do
  BABYLON_POSTGRES_LIVE_FOCUS="$focus" bash tools/run_rust_postgres.sh
done
```
