# Street purposes schema ceremony — 2026-12-24

Part of PER-427 (ADR490). What is sold on the street and what is taken move between households,
and from shops. The stored money journal names every purpose it admits, so its two checks gain two.
No census row was edited by hand.

## What changed in source

- `current_schema.sql`: the function `babylon_state.money_movement_values_v1` and the purpose
  CHECK of `babylon_state.money_movement_total_v1` name `street_sale` and `theft` (tags 20 and 21
  of `cash_purpose_tag` in `contracts/committed_material_tick_v4.yaml`). They take the shape of the
  other cash purposes.

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `af49a24769ffa31b52e2e4828fbecfb53aeacd83086092203268ac007c5e772a` | `300fdb2371fd5d03b52aa2721b6e4e40794a5102d0c0632fbbddd214069c2c8e` |
| schema marker | `859fecb219d6e3c74747797b7f650fd7cb9c204b6a8f695bb584a9c9ca11b31d` | `3f2ba021c2085b8b264f22a113fad2a96c8c3d3d90ece459b9735f200f29fc7b` |
| census rows | 258 | 258 |
| `relation\|babylon_state\|money_movement_total_v1` | `8360a15ad01630b8c2c37d8aefd3d94239da86fa791f8ca9396a9c6be7c3e028` | `6dc95fecf41ff129d2d746f4c5e4d7deaad2b3e66807e8b1ff35fa00df0c6278` |
| `routine\|babylon_state\|money_movement_values_v1` | `109068a5d42863df1ce6b359255954f50c9676e33b931191f8c729ec8a3e0ce4` | `56a47884d29b928652e9adb490da68ddd97de22aff3d5d798f10d5df9f2f9f5d` |

## Census and predecessor

The census ran in a disposable container of the pinned PostGIS image (PostgreSQL 17.11), with
pgvector 0.8.5 built from the pinned source and `docker/postgres/initdb`. It lacked the h3
extension, which no installed schema creates. A script outside the repository installed the three
migration files into an empty database, granted the reader and observer roles what the runtime
grants them, and ran `postgres_catalog.sql` once for each of the four role variants.

The method was proved first on the old layout: from the tree at `eb8cadb95` it gave all four
committed fixtures row for row, the old marker and the four old footprints. On the new layout each
variant differs in exactly the two rows above. The fixtures' headers also take the present digest
of `observer_reader.rs`, which had moved since they were last written.

The figures above were taken again on 2026-12-25, when the street joined the layout that writes each
name once (`02d7d3c3d`), by the same script: again only the two rows differ in each variant.

In `inspection_copy/source.rs` that layout is the nineteenth predecessor, `BEFORE_STREET`. It
holds every table the current layout holds.
