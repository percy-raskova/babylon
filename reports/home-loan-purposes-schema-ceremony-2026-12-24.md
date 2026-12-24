# Home loan purposes schema ceremony — 2026-12-24

Part of PER-426 (ADR431). An owner pays interest and principal on a home loan, and a landlord pays a
lender for a home. The stored money journal names every purpose it admits, so its two checks gain
three. No census row was edited by hand.

## What changed in source

- `current_schema.sql`: the function `babylon_state.money_movement_values_v1` and the purpose
  CHECK of `babylon_state.money_movement_total_v1` name `home_loan_interest`,
  `home_loan_principal` and `home_purchase` (tags 20 to 22 of `cash_purpose_tag` in
  `contracts/committed_material_tick_v4.yaml`). They take the shape of the other cash purposes.

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `b353c84e8cd5e47cfb26a6d22bb8828040794bd13bdb7437449a50d181c3182c` | `5311249e332d5c2fb59e234f8b39a121f05fa877f8e0f80436603efa8a6cf5fb` |
| schema marker | `c4774b8d725513205cc7eba978047105c018d6143807b65040fedbc8d06d6552` | `2376b9d1cc16726db745cf62f3949698434c569fa8552ac244c5a4d49f00456e` |
| census rows | 258 | 258 |
| `relation\|babylon_state\|money_movement_total_v1` | `8360a15ad01630b8c2c37d8aefd3d94239da86fa791f8ca9396a9c6be7c3e028` | `9fe555cb03a4047c94e4ce3d1aef13b683123894f11322a05af1d6f7d8fc3876` |
| `routine\|babylon_state\|money_movement_values_v1` | `109068a5d42863df1ce6b359255954f50c9676e33b931191f8c729ec8a3e0ce4` | `f2d3b3a8e41530761406799d05df699f34542884e16adc53f5e4ddb8f1d93693` |

## Census and predecessor

The census ran in a disposable container of the pinned PostGIS image, by the method of
`rent-purposes-schema-ceremony-2026-12-23.md`. Each of the four role variants differs from its
committed fixture in exactly the two rows above.

In `inspection_copy/source.rs` the old layout is the seventeenth predecessor, `BEFORE_HOME_LOANS`.
It holds every table the current layout holds.

A database at the old layout is refused, unchanged, so a game saved before this change does not open
after it.
