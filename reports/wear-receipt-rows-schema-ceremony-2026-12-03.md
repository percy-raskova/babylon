# Wear receipt rows schema ceremony — 2026-12-03 (open)

Part of PER-370. This record is open: the source change is committed, and the
census step needs a live PostgreSQL 17.11 database that the authoring session
did not have. No census fixture and no inspection-copy constant was edited by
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
| census row `relation|babylon_state|material_tick_v3` | `75a8ce8978a44c4b354847466fd6a2f2127a5ba0dbeb02397d887904cf8889b2` | from the census below |

A throwaway PostgreSQL 16 cluster holding only this table and its parent was
read with `postgres_catalog.sql`. Between the old and the new table the
census payload of `material_tick_v3` differs in one field: the definition of
the check on `receipt_storage_bytes`. PostgreSQL 16 does not reproduce the
17.11 digest, so that run proves the extent of the change and not the new
digest. The cluster was deleted.

## Steps still open

These need a task-owned PostgreSQL 17.11 database with PostGIS, as the
earlier schema ceremonies used. Nothing here runs against a retained
database.

1. Take a fresh census in the four role variants. Expect every row to stay
   exact except `relation|babylon_state|material_tick_v3`, and the
   `# source|current_schema.sql|` line to carry the new SHA256 above. Replace
   the four `current_schema_*census.txt` fixtures. The two fresh-schema
   fixtures should not change.
2. In `inspection_copy/source.rs`, follow the order its comment gives: add the
   old marker and its four footprints to `SOURCES` as a predecessor, make the
   live predecessor test restore that layout and copy from it, then set
   `CURRENT_MARKER` to the new marker and `CURRENT_FOOTPRINTS` to the
   footprints of the new fixtures. No table is added, so `carries` does not
   change.
3. Run the live focus `money_journal` and the live schema tests.
4. Build the drift table with
   `tools/generate_ceremony_message.py::build_ceremony_message`, add it here,
   and close this record with the trailer
   `Baselines: blessed(wear-receipt-rows-2026-12-03)`.

Until step 2 is done, two offline tests fail by design:
`current_census_provenance_matches_exact_constructed_sources` and
`the_current_layout_is_the_one_this_file_names`.

## Existing databases

The repository keeps one current schema and no migrations
(`docs/agents/governance.md`: refuse existing incompatible databases before
mutation; never migrate, reset or delete them). A database installed before
this change carries the old marker and is refused by the new build. Its
campaigns stay readable through the inspection copy once step 2 names the old
layout as a predecessor. No stored receipt or register needs rewriting: every
package stored under the old bound is valid under the new one.
