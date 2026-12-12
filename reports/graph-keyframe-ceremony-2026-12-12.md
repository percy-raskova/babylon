# Graph keyframe ceremony — 2026-12-12

Part of PER-410 (storage) and PER-405 (classes in the shipped game). Slug
`graph-keyframe-2026-12-12`.

## The ruling

- **2026-12-12 06:14Z**, card "How should classes go into the shipped game for
  8 January?": the Director chose "Speed up saving first, then ship". The COPY
  change of `9c59d6bf2` (#1223) did the speed-up.
- **2026-12-12 07:52Z**, the storage principle: "we do need an audit trail
  insofar as it makes for reproducibility of the game and the ability to do
  save files … this is a video game." A committed period stores only what
  reproducibility and save files need, and anything derivable is recomputed.
- **2026-12-12 07:54Z**: "fix it now and fix it early rather than just rush to
  ship". Storage is tightened first, then classes are switched on in the
  shipped game, in one ceremony.

## What changed

| commit | what |
| --- | --- |
| `0f4326d6a` | A committed period no longer stores the relational graph rows. The graph family is nine component digests (each one's row count, body bytes and SHA-256). Checkpoint section 1 becomes a reference row. One zstd keyframe of the stable graph state is kept for the tail and the period before it, and committing period T deletes the keyframes before T-1. New tables `graph_component_digest_v1` and `graph_keyframe_v1` come with insert, immutability, tail-delete and marker-complete guards. The eight wide graph tables and their observer views are dropped. tick_commit moves to layout 4, the envelope domain to v4, and the graph and checkpoint row batches fall to 64 MiB. Reopen authenticates the tail keyframe. The class reading comes from the keyframe, and an older period answers `ClassHypergraphPeriodNotKept`. Inspection copy refuses a campaign with committed periods. |
| `aeae60a0d` | The client says that the class reading is kept for the last two periods only. |
| `f9ccb1cc4` | `committed_material_tick_v3` is retired for `committed_material_tick_v4`. Two semantic vectors are added (`graph_component_digest_v1`, `checkpoint_reference_v1`; 56 to 58 rows, new corpus digest). ADR269 gets an amendment dated 2026-12-12 for the bound changes, and the persistence reference is updated. |
| `9638fa61d` | `content/scenarios/national-rebuilt/game.toml` turns `[class_hypergraph]` on in the shipped national game. The class preset now returns the game's own input. |
| this commit | The live census of the new layout and the inspection-copy marker and footprints. Two repairs found by the live focuses, and one stale assertion that predates this branch (see below). |

### Repairs in this commit

1. **The keyframe prune never ran.** `PRUNE_GRAPH_KEYFRAMES` read
   `resolve_tick < $2 - 1`. PostgreSQL typed `$2` as `integer` (from `- 1`), and
   the runtime binds an `i64`, so the client refused to encode it before
   sending. Every commit failed at "prune graph keyframes" with a `Client`
   classification and no SQLSTATE: the three class_graph tests failed at their
   first commit. The query now reads `$2::bigint - 1`, and the offline pin in
   `graph_keyframe_tests.rs` was updated to match.
2. **`a_tampered_membership_digest_refuses_the_reopen` read "db error".**
   `postgres::Error`'s `Display` is "db error", and the trigger's message is
   reached through `as_db_error()`. The test now compares
   `as_db_error().map(DbError::message)` with `graph_keyframe_tail_delete`.
3. **`adjusted_country` asserted receipt format 23 (`BabylonReceiptStorageV6`).**
   Since `a3e38b75d` (2026-12-05, already in dev), a period that carries
   organizer orders is stored as format 24 (`BabylonReceiptStorageV7`). The test
   last changed on 2026-12-04. It now accepts format 23 or 24. This predates
   this branch.

No game rule changed.

## The census

The capture run (`reference_integrity`, with the capture block of the last
ceremony in and never committed) wrote five files to `/tmp/babylon-census`.
As in the last ceremony, the fifth is the drift test's deliberate
`ADD COLUMN` on `babylon_meta.current_schema`. It differs from the owner
capture in that one row and was set aside. The other four are the role
variants. Each has 246 catalog objects (the old fixtures had 256) and differs
from its old fixture in the same rows:

- **removed:** `graph_edge_v1`, `graph_edge_f64_v1`, `graph_hyperedge_v1`,
  `graph_hyperedge_f64_v1`, `graph_hyperedge_member_v1`,
  `graph_hyperedge_member_f64_v1`, `graph_hyperedge_member_currency_v1`,
  `graph_node_currency_v1`, and their eight `v_observer_*` views;
- **added:** `graph_component_digest_v1`, `graph_keyframe_v1`, the routines
  `graph_component_marker_complete_v1` and `graph_keyframe_delete_guard_v1`,
  and the views `v_observer_graph_component_digest_v1` and
  `v_observer_graph_keyframe_v1`;
- **changed:** `tick_commit`, `require_material_tick_v3`, the `plpgsql`
  extension entry, and nineteen observer views that depend on the changed
  relations.

No row was written by hand. The `#` lines carry the new SHA-256 of
`current_schema.sql` (`b801dc12…f6`), `current_views.sql` (`310b9d88…d9`),
`reader.rs` (`bdb15669…ff`) and `observer_tick_components.rs` (`e9366897…51`).
`current_archive.sql`, `postgres_catalog.sql`, `postgres_catalog.rs` and
`observer_reader.rs` are unchanged.

In `inspection_copy/source.rs`:

- The layout of dev `cc38e7366` (marker `16d8d8ba…4647`, 256 catalog objects)
  becomes the ninth admitted predecessor (`BEFORE_KEYFRAME`).
- A campaign of that layout crosses only at its founding: a committed
  predecessor period is refused with `PredecessorPeriods`.
- `carries` holds membership money and the causal event tables for it.
- `CURRENT_MARKER` is `2f9fd18247c97767fca28a29aa68872476a3fa1dc3685a6ffb58dd4bc78593fc`.
- `CURRENT_FOOTPRINTS`, in fixture order:
  - `17282f5a8ff60ace2c6a5147f66f341c7fe75aa41871ac92b87475aabee1f3b5`
  - `3add1008299c4006f52765bb50365ee20d8d674bf44c0ce4756a73b7730eb6aa`
  - `689165de67799fdf7030bcc38ceadbf6aad5b35b974c13a05802d464c7c185ed`
  - `a20c714f0d69c5da92454b07e27172a30c17b8decac0996c4e8c1bd12a20160b`

## Checks

All live focuses ran through `BABYLON_POSTGRES_LIVE_FOCUS=<focus> mise run
test:rust-postgres` on PostgreSQL 17.11 in the pinned runner image, on the
Director's computer.

| check | result |
| --- | --- |
| `cargo test -p babylon-persistence --lib --release` | before: 901 passed, and the two named census tests failed, as expected. After the census: 903 passed, 0 failed. |
| `class_graph` | before repair 1: 0 of 3 (prune). After: **3 passed**. |
| `reader` | reader_role_live 7; observer_material_live 30 (after repair 3); michigan_county_cards 1; production_history 3; statewide_synthetic 1. **All passed.** |
| `money_journal` | money_journal 3; inspection_copy 1; financial_writer_concurrency 1. **All passed.** |
| `runtime` | runtime 7; event_storage 3; territory_storage 2; material_writer_bounds 1; material_open 5 (after repair 2). **All passed.** On the first run, `live_material_commit_loss_reconciles_only_the_complete_persisted_candidate` found statistics after the failed first commit. It passed on both reruns, and this branch does not change the statistics refresh, so it looks like an autoanalyze race. |
| `organizer` | 4 of 5. `national_city_pd_published_agitation_and_its_case_survive_restart` is refused at its first step (`admit agitation command: OrganizerRefused`). **The same test fails the same way on dev's code** (`9c59d6bf2`, the code merged as `cc38e7366`, classes off). It is not this branch, and it was left alone because it is a game-rule question. |
| persistence lib after the repairs (`--release`) | **903 passed, 0 failed** (83 ignored: the live tests above). |

## Measured: the shipped game with classes on (release, the Director's computer)

Release build of this branch (runtime, projections, client). Fresh scratch
database `babylon_timing_keyframe`, preset `national-world` (now classes on),
founded and advanced through P8 in one runtime process over `--stdio` with
`BABYLON_TIMINGS=1`. RSS was sampled from `/proc` every 0.25 s.

Founding took 71.2 s, with RSS 1.67 GiB and a peak of 2.15 GiB. The database
was 213.6 MiB after founding.

| period | close (s) | resolve (s) | prepare storage (s) | save (s) | RSS after (GiB) | peak so far (GiB) | DB (MiB) | growth (MiB) |
|---|---|---|---|---|---|---|---|---|
| P1 | 80.3 | 58.8 | 13.0 | 8.5 | 3.11 | 3.34 | 261.3 | +47.7 |
| P2 | 86.7 | 65.5 | 13.6 | 7.6 | 4.95 | 5.39 | 320.0 | +58.7 |
| P3 | 88.6 | 62.2 | 18.4 | 8.0 | 4.94 | 5.91 | 375.5 | +55.6 |
| P4 | 89.7 | 62.7 | 19.7 | 7.3 | 4.96 | 5.91 | 418.0 | +42.4 |
| P5 | 83.7 | 58.7 | 17.5 | 7.5 | 4.94 | 5.91 | 460.4 | +42.4 |
| P6 | 87.5 | 62.1 | 17.5 | 7.9 | 4.95 | 5.91 | 503.0 | +42.6 |
| P7 | 88.4 | 60.8 | 19.4 | 8.2 | 4.96 | 5.91 | 546.1 | +43.0 |
| P8 | 87.5 | 60.6 | 19.1 | 7.8 | 4.97 | 5.91 | 589.5 | +43.4 |

Top 10 tables at P8 (`pg_total_relation_size`):

| table | MiB at P8 | added per period, P2–P8 |
|---|---|---|
| babylon_state.material_tick_v3 | 320.7 | 39.7–42.0 (mean 41.0) |
| babylon_state.campaign_foundation | 47.4 | 0 |
| babylon_state.material_campaign_foundation_v3 | 40.4 | 0 |
| babylon_ref.h3_cell | 38.5 | 0 |
| babylon_state.graph_keyframe_v1 | 36.0 | 0.1–11.8 (mean 3.5); two live keyframes of about 12.1 MB (112,410,455 bytes decoded), and the pruned rows wait for vacuum |
| babylon_state.graph_string_lookup_v1 | 27.6 | 0 |
| babylon_state.graph_node_lookup_v1 | 17.5 | 0 |
| babylon_ref.h3_reference_membership | 17.1 | 0 |
| babylon_meta.archive_page_revision_v2 | 4.5 | 0.0–3.2 |
| babylon_state.event_field_chunk_v1 | 3.2 | 0.4 |

The graph component digests are 72 rows and 7,557 bytes for eight periods.

Comparison with the earlier figures from the same computer, in release:

| | close per period | save | disk per period |
|---|---|---|---|
| shipped game, classes off (`a3ec8180`) | 62–74 s | 7–8 s | about 40 MiB |
| class game, wide tables (`a3ec8180`) | 245–263 s | 168–192 s | |
| class game, wide tables + COPY (`9c59d6bf2`) | 93–132 s (P1–P3), 116–120 s after | 32–52 s | about 280 MiB |
| **shipped game, classes on, keyframe (this branch)** | **80–90 s** | **7.3–8.5 s** | **about 43 MiB** |

With classes on, a period costs about 15 s more than the shipped game without
classes: the class reading in resolve, plus the keyframe. It now adds about
3 MiB to disk per period. Before, the class layer added about 240 MiB.

In the release client at P8 (window 1600×1000):

- The full-observer view loads in 322 s, and the client's peak RSS is 6.6 GiB.
- The class view draws at P8, and at P7 in history.
- At P6 it shows "The class reading is kept for the last two periods only;
  this period is older." The two pictures (`p8-class-view.png`,
  `p6-kept-two-periods-only.png`) are in the ceremony worktree's
  `reports/graph-keyframe-ceremony-2026-12-12/` on the Director's computer. They
  are not committed here. Three phone-sized pictures of the class view are on
  the orphan branch `claude/class-screens`.

## Afterwards

The scratch databases `babylon_render_12trade`, `babylon_timing_national`,
`babylon_timing_classes`, `babylon_timing_classes_copy` and
`babylon_timing_keyframe` were dropped after this record was written.
