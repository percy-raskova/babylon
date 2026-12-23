# Rent purposes schema ceremony — 2026-12-23

Part of PER-426 (ADR430). Rent moves between a tenant, a strike's account, a landlord, its lender
and its owners. The stored money journal names every purpose it admits, so its two checks gain six.
No census row was edited by hand.

## What changed in source

- `current_schema.sql`: the function `babylon_state.money_movement_values_v1` and the purpose
  CHECK of `babylon_state.money_movement_total_v1` name `rent`, `rent_withheld`,
  `rent_released`, `rent_returned`, `mortgage_payment` and `rent_take` (tags 14 to 19 of
  `cash_purpose_tag` in `contracts/committed_material_tick_v4.yaml`). They take the shape of the
  other cash purposes.

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `8c1ed733e0b52d0ee21b6218de781d73ed2229e34fb6a9c3ac316e92dacc032c` | `ae49c235ca15875a69ecf2d1931cf40c2208ac2e1bbe11a134f0dce432c84bcb` |
| schema marker | `937df9e3e62da55de0713e7a550ec21569d60b728d0fb3a97b92ab9ceacfb792` | `358fb4b2764a00feca1baee92200f7561a9b1677f0dac9d94ba1b3a8534fa699` |
| census rows | 254 | 254 |
| `relation\|babylon_state\|money_movement_total_v1` | `e473575908a35570835a1357ad40852818e191c7dad17cc9f21ec32e776a42fa
60e007b16ea272ac2c9f08daed0a1fdaf2a955accdaf124d2a985f28e3ed3284` | `8360a15ad01630b8c2c37d8aefd3d94239da86fa791f8ca9396a9c6be7c3e028
60e007b16ea272ac2c9f08daed0a1fdaf2a955accdaf124d2a985f28e3ed3284` |
| `routine\|babylon_state\|money_movement_values_v1` | `539b5c9397cd173ae1f58801cea03719e8639edb2e1e3c77dffa78c1c2a0a297` | `109068a5d42863df1ce6b359255954f50c9676e33b931191f8c729ec8a3e0ce4` |

## Census and predecessor

The census ran in a disposable container of the pinned PostGIS image (PostgreSQL 17.11), with
pgvector 0.8.5 built from the pinned source and `docker/postgres/initdb`. It lacked the h3
extension, which no installed schema creates. A script outside the repository installed the three
migration files into an empty database, granted the reader and observer roles what the runtime
grants them, and ran `postgres_catalog.sql` once for each of the four role variants.

The method was proved first on the old layout: from the tree at `9e554cf56` it gave all four
committed fixtures row for row, the old marker and the four old footprints. On the new layout each
variant differs in exactly the two rows above.

In `inspection_copy/source.rs` the old layout is the fifteenth predecessor, `BEFORE_RENT`. It
holds every table the current layout holds.

## The proof

A new national game was created in the installed database, played one period, closed, reopened and
read back by the native client, with rent in its journal. A database at the old layout is refused,
unchanged, so a game saved before this change does not open after it.
