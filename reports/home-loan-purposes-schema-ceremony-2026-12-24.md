# Home loan purposes schema ceremony — 2026-12-24

Part of PER-426 (ADR431). An owner pays interest and principal on a home loan, and a landlord pays a
lender for a home. The stored money journal names every purpose it admits, so its two checks gain
three. No census row was edited by hand.

## What changed in source

- `current_schema.sql`: the function `babylon_state.money_movement_values_v1` and the purpose
  CHECK of `babylon_state.money_movement_total_v1` name `home_loan_interest`,
  `home_loan_principal` and `home_purchase` (tags 22 to 24 of `cash_purpose_tag` in
  `contracts/committed_material_tick_v4.yaml`). They take the shape of the other cash purposes.

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `b4282bddaceeb2e25563c4d72ee9e962477bc411a5b447c6f9269ca21dc0b839` | `bafe912b70c5db2cd74901b28c5d080198aa24f1b89d5ef70104a61434969cfa` |
| schema marker | `d83a2c6c5722f3c7f844b2ba2d8d258a828439c469bfee198a9412f8a19ffe6b` | `01d4965f7d8a1dba4625bc3b2d7334ffa218833ddc8c53d9b7666cb7abb49255` |
| census rows | 258 | 258 |
| `relation\|babylon_state\|money_movement_total_v1` | `6dc95fecf41ff129d2d746f4c5e4d7deaad2b3e66807e8b1ff35fa00df0c6278` | `9a963869f6f826e5fe979acb9edf4f0ea6fcb12a3563476fa2ae5d201e73b026` |
| `routine\|babylon_state\|money_movement_values_v1` | `56a47884d29b928652e9adb490da68ddd97de22aff3d5d798f10d5df9f2f9f5d` | `dd89f0748f089ce1c9fa990b23a0c2e364d632fe7a0a60c0582226e4bf89077a` |

## Census and predecessor

The census ran in a disposable container of the pinned PostGIS image, by the method of
`rent-purposes-schema-ceremony-2026-12-23.md`. Each of the four role variants differs from its
committed fixture in exactly the two rows above.

The figures were taken again on 2026-12-30, when home loans joined the layout with the street's two
purposes (`d87c473f6`). The same script gave the old layout's marker and four footprints first, and
again only the two rows differ in each variant.

In `inspection_copy/source.rs` the old layout is the twenty-first predecessor, `BEFORE_HOME_LOANS`.
It holds every table the current layout holds.

A database at the old layout is refused, unchanged, so a game saved before this change does not open
after it.
