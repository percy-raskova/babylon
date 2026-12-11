# Class layer bounds ceremony — 2026-12-11 (open: live census pending)

Part of PER-405. Slug `class-layer-bounds-2026-12-11`.

## The ruling

The Director ruled on 2026-12-11 02:30Z: "Raise the 64 MiB bounds in two
contracts and add an exact money lane for memberships, in one baseline
ceremony; ADR342 stays whole." An earlier ruling (2026-12-10 21:36Z) set the
graph ceiling at 128 MiB. The Director also set 1 GiB of memory as the most
the hypergraph may hold.

## Why

The `national-world-classes` preset (the twelve-trade national game with
`[class_hypergraph]` on) did not found: its stable graph state passed the
64 MiB ceiling. Once founded under scratch caps, its first period was refused
because one membership's wages (319,502,463,680,743,200 micro-units) have no
exact binary64.

## What changed

Commits of this ceremony, in order:

- `c8e6c600` gives memberships an exact Currency lane in babylon-graph
  (state hash section 0x09, stable graph state section 0x0A, each elided
  when empty). It adds tag 10 to `stable_graph_v1` in
  `contracts/tick_content_hash_v1.yaml`.
- `77a57857` makes BSL and the class reading write a membership's money to
  that lane.
- This commit raises the bounds below.

| bound | where | before | after | measured (class game opening) |
| --- | --- | --- | --- | --- |
| stable graph state bytes | `MAX_STABLE_GRAPH_STATE_BYTES`; `stable_graph_bytes` in `contracts/tick_content_hash_v1.yaml` | 67,108,864 | 134,217,728 | 112,410,455 |
| stable graph blob in a foundation record | `MAX_FOUNDATION_GRAPH_BYTES` (new) in `semantic_codec.rs`; every other blob keeps `MAX_BYTES` 67,108,864 | 67,108,864 | 134,217,728 | 112,410,455 |
| graph foundation | `MAX_CAMPAIGN_FOUNDATION_BYTES`; `graph_foundation_bytes` in `contracts/material_campaign_foundation_v3.yaml` | 67,108,864 | 134,217,728 | 127,684,806 |
| complete material foundation (Derived) | `MAX_MATERIAL_FOUNDATION_BYTES`; `maximum_complete_bytes` in the same contract | 1,067,109,101 | 1,134,217,965 | 214,248,848 |

The graph foundation has 6,532,922 bytes to spare. The national game with
classes off measures 32,493,592 stable graph state bytes, as before.

Not changed: the row and fact limits (attribute rows 524,288; fact units
1,048,576), the 1 GB register ceiling, the receipt envelopes, and the
tick-side byte limits (`prepared_combined_bytes`, `tick_combined_bytes`,
the identity section and material state limits). The class game founds and
closes its first three periods in memory without them.

## The vector row

`bound-stable-graph-bytes-maximum-plus-one-refusal` (row 145 of
`contracts/tick_content_hash_v1_vectors.jsonl`) could no longer reach the
limit with node binary64 rows alone: 524,288 rows of 145 bytes are
76,021,760 bytes. Its recipe now has 524,287 full binary64 rows, 380,366
full Currency rows of 153 bytes, and a final binary64 row with a 22-byte
name (accepted, 134,217,728 bytes) or a 23-byte name (refused). The fixture
and the measure in `tick_content_hash_vectors.rs` gained
`full_node_currency_rows`.

| file | status | rows (old→new) | changed cells | max \|Δ\| |
| --- | --- | --- | --- | --- |
| contracts/tick_content_hash_v1.yaml | modified | n/a | 1 | n/a |
| contracts/tick_content_hash_v1_vectors.jsonl | modified | n/a | 1 | n/a |
| contracts/material_campaign_foundation_v3.yaml | modified | n/a | 3 | n/a |

The table comes from `build_drift_row` and `build_drift_table` of
`tools/generate_ceremony_message.py`, called on the staged contract files.

## ADR269

ADR269's operational bounds are kept as decided on 2026-10-02. An amendment
dated 2026-12-11 cites the ruling and gives the new numbers.

## Checks

- RED before the raise: `the_class_game_founds` failed (limit 67,108,864),
  the codec test did not compile (no `MAX_FOUNDATION_GRAPH_BYTES`), and
  `every_shared_refusal_is_executed` failed on the contract bound.
- GREEN after: `cargo test -p babylon-tick --test tick_content_hash_contract`
  (11 passed); `cargo test -p babylon-persistence --lib -- foundation
  the_class_game_founds` (27 passed).

## Stored membership money (the commit after the bounds)

The durable form of the lane, in source only:

- `babylon_state.graph_hyperedge_member_currency_v1` (campaign, period,
  hyperedge, member, qname, `micro_units numeric(39,0)`), keyed and
  foreign-keyed as `graph_hyperedge_member_f64_v1` is.
- `public.v_observer_graph_hyperedge_member_currency_v1`, a full-observer
  view of committed periods. It is named in the observer's component views,
  the privilege census (`reader.rs`) and `HELD_SQL`.
- Tag 9 of the committed-tick graph rows
  (`stable_graph_hyperedge_member_currency_v1`). The shared vectors gain one
  row, `row-stable-graph-hyperedge-member-currency`, derived by hand from the
  binary64 membership row and the node Currency row. The corpus is 56 rows;
  its SHA256 moves from `f89715ce...52c3` to `ec13efdb...cf08`.
- The observer's class graph reader takes `class/income`, `workforce/wages`
  and `owners/distributions` from the money table and refuses a reading that
  lacks them there.
- The inspection copy does not ask a layout before this one for the table.

The schema marker moves from `b7ea01e5...ddb9` to `2f1ee91f...6c43`.

## Still open: the live half

This container has PostgreSQL 16.15 and no Docker daemon. The census is taken
on PostgreSQL 17.11, so it must run on the Director's computer:

1. Take the census of the four role variants and replace the four fixtures in
   `rust/crates/babylon-persistence/src/fixtures/`.
2. In `inspection_copy/source.rs`, admit `b7ea01e5...` as a predecessor and
   set `CURRENT_MARKER` and `CURRENT_FOOTPRINTS`; extend the live predecessor
   test.
3. Run the ignored live tests, among them `live_membership_values`,
   `tick_components` and `observer_material_live::class_graph`. None was run
   here.

Until then two offline tests fail by design, as they did after `e458015ae`:
`current_census_provenance_matches_exact_constructed_sources` and
`the_current_layout_is_the_one_this_file_names`.

## Still open: a third contract

The class game cannot be committed to PostgreSQL yet. Two durable bounds
stand in its way, and the ruling names neither:

| bound | where | limit | class game |
| --- | --- | --- | --- |
| committed period's graph row batch | `MAX_COMMITTED_GRAPH_ROW_BATCH_BYTES`; `graph` in `contracts/committed_material_tick_v3.yaml` | 134,217,728 | 188,203,122 |
| checkpoint section | `checkpoint_section_v1.decoded_length` CHECK; `graph_full_checkpoint` in the same contract | 67,108,864 | 112,410,455 (the graph section) |

The first needs more than 128 MiB, so it is a new decision for the Director.
`the_class_game_founds` asserts the refusal so the limit stays visible.
