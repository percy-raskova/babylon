# Observer history checkpoint ceremony — 2026-12-12 (closed)

No issue yet (observer load). Slug `observer-history-checkpoint-2026-12-12`.
ADR346 records the decision.

## The ruling

The Director approved, on 2026-12-12, the design "Store a checked summary
each period": with each committed period the runtime stores the state the
observer's reader holds after folding that period; a cold read loads it,
checks it against an authenticated binding, and folds only the periods after
it. A checkpoint that fails its check is refused, never replayed around.

## What changed in source

- `babylon_state.history_checkpoint_v1` (campaign, period, `checkpoint_bytes`
  at most 268,435,456 bytes), foreign-keyed to `material_tick_v3`, and
  `public.v_observer_history_checkpoint_v1`, a full-observer view of
  committed periods. The view is named in the observer's component views,
  the privilege census (`reader.rs`) and `HELD_SQL`.
- `history_checkpoint.rs`: the canonical bytes (domain
  `babylon.observer-history-checkpoint.v1\0`, period, foundation digest, the
  period's and the previous period's lookup chains, then the four order maps
  in strict key order, nothing trailing) and the runtime's fold.
- Family 9 of the committed material tick envelope (v3 when written, v4 since
  the merge of dev at `4273ddec3`, see below): the SHA-256 of the checkpoint
  bytes, 49 bytes with framing, present only when the period stores a
  checkpoint. `MAX_COMMITTED_MATERIAL_TICK_BYTES` moves from 2,430,979,641
  (dev's v4 bound) to 2,430,979,690.
- The observer's cold read, warm reuse and production history panel resume
  from a checkpoint (see ADR346 R3 and R4).

The tick content hash and the world hashes do not change. A period stored
without a checkpoint has an envelope byte-identical to before.

## What the stored layout change moves

"Before" is dev at `4273ddec3` (the graph keyframe layout, PR #1225); "after"
is this branch merged with it.

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `b801dc1224f16ac2bc16ccbc537d398cbdb8198b0985fbfc080b75cd3919f8f6` | `bb8fda5badc078f423ef70426bedabdd3e53c5e949decc119a2c287a89e3a972` |
| SHA256 of `current_views.sql` | `310b9d889e9e1406558acbdcff5227da513a7c3ea3cd7401a5f7812e480826d9` | `9b88496c592efdf6485bc2c5f69f203cd37a89cd4510ef46012b775ba2637057` |
| SHA256 of `reader.rs` | `bdb1566917a27d99ad6a7a505b239d7062956fdfadaeb0d01c55a9c9f3da84ff` | `08bb0ca55ad640782ea70269a46a7e78e3fa7185eadc2554bbdf17b24f481da2` |
| SHA256 of `observer_tick_components.rs` | `e936689764a2adc96aca1c44fad8258ee66c28daaad1415babf03232b02f8051` | `139eebcf7e9d39e801cb90166b42240644088253b8a361eb7345aa941bfffdab` |
| schema marker | `2f9fd18247c97767fca28a29aa68872476a3fa1dc3685a6ffb58dd4bc78593fc` | `a0bdc08c70f77ce6c0eda3d1d6d34db41c27aec8a8d77a59df64e1611b49d3f1` |
| census rows | 246 | 248 |
| `maximum_complete_bytes` in `contracts/committed_material_tick_v4.yaml` | 2,430,979,641 | 2,430,979,690 |

## The merge with dev (graph keyframes, envelope v4)

PR #1225 merged to dev at `4273ddec3` while this record was open. It moved
the committed material tick envelope to v4 (`tick_commit` layout 4), dropped
the eight wide graph tables, added graph component digests and keyframes, and
made its own layout (`16d8d8ba...`, the one this branch was built on) the
ninth inspection-copy predecessor. Merging it here:

- Family 9 now rides in the v4 envelope: `contracts/committed_material_tick_v4.yaml`
  carries it, and the bound is dev's 2,430,979,641 plus 49.
- The component view list, `HELD_SQL` and the live component test hold dev's
  twenty views plus `v_observer_history_checkpoint_v1` (21).
- Inspection copy: `16d8d8ba...` stays the ninth predecessor under dev's name
  (`BEFORE_KEYFRAME`); dev's layout `2f9fd182...` becomes the tenth
  (`BEFORE_HISTORY_CHECKPOINT`). It holds the causal event tables and not
  membership money. Only the current layout holds `history_checkpoint_v1`.
  Dev retired the live predecessor-copy test (a predecessor period holds no
  keyframe, so only a founding crosses), so the step of this branch that
  restored `16d8d8ba...` in that test is gone with it.
- **A repair the live focuses found.** `v_observer_history_checkpoint_v1`
  still filtered `envelope_layout_version = 3`. Every period is now layout
  4, so the full observer saw no checkpoints: the component test found the
  view empty, and every cold read that should resume from a checkpoint was
  refused (`InvalidProjection`) in `money_journal`, `territory`, `reader`,
  `reader_recovery` and `production_history`. The view now reads layout 4,
  like dev's other component views, and the census was taken again.

## The census (on the Director's computer)

Taken with `tools/run_rust_postgres.sh` (focus `reference_integrity`) on the
pinned runner image (`babylon-postgres-runtime:local`, image
`sha256:4c3de37865a70b6e93021bd6c3ca874229d4dcaa2fdf18e089ce7efc4f0ae39a`,
PostgreSQL 17.11), with the capture block of
`reports/class-layer-bounds-ceremony-2026-12-11.md` in
`verify_current_census_timed` (never committed), writing to a private
directory so as not to touch another ceremony's `/tmp/babylon-census`.

Five captures: the four role variants and the drift test's deliberate
`ADD COLUMN` on `babylon_meta.current_schema` (set aside). Against dev's
fixtures at `4273ddec3`, each variant differs in exactly these rows and no
others:

- added: `relation|babylon_state|history_checkpoint_v1` and
  `view|public|v_observer_history_checkpoint_v1`;
- changed: `relation|babylon_state|material_tick_v3` (the table the new
  foreign key references).

The first capture (with the view still on layout 3) gave the table and the
`material_tick_v3` rows byte for byte equal to the cloud census of this
branch, and both view rows equal too, so the cloud image and the pinned image
agree on them. The second capture, after the view repair, differs from the
first in the view row alone. No row was written by hand; each fixture is the
ten `#` lines of dev's fixture, with the four changed source digests above,
followed by its capture.

New marker `a0bdc08c70f77ce6c0eda3d1d6d34db41c27aec8a8d77a59df64e1611b49d3f1`;
footprints in fixture order:

- `d7fdb0d2aa4ba23222f525a1fcb8b303fe204c84707308f4cf9f94b31dfa060c`
- `ef0527e298da065bed0323efd4438132cb57ae39de995f1339d99df854fbae81`
- `8307fd39d831546d356f000ec9a3913f4e240cd1b994bcfdcae1b13da98b7e31`
- `28b13de8982b8f3c17f2ff83941720447ff9d73600c5299c8cada40158a0f513`

## Measured on the national game

`national-world` preset (`content/scenarios/michigan/defines.toml`), release
build, the same cloud container, PostgreSQL 17.11. "Before" is `a3ec8180`
(dev) on campaign `6031ce00...`; "after" is this branch on a fresh campaign
`374eea4b...` of the same preset. The probe times one
`ObserverEconomyReader::snapshot` with a fresh cursor.

| cold read of period 5 | before | after |
| --- | --- | --- |
| wall time | 100.0 s | 68.9 s and 74.0 s (two runs) |
| history stage (`HistoryLoad`) | 47.9 s | 13.8 s and 15.8 s |
| peak resident memory | 4.24 GB | 4.26 GB |

The history stage no longer grows with the period: it decodes two stored
rows and one checkpoint wherever the campaign stands. The other ~55 s
(staffing, the current projection, the authenticated envelopes) is
unchanged.

The writer, per period (one run, with other tests on the machine):

| period | checkpoint bytes | checkpoint fold and encode | advance |
| --- | --- | --- | --- |
| 1 | 28,271,999 | 6.9 s | 52.6 s |
| 2 | 44,198,295 | 6.3 s | 63.0 s |
| 3 | 54,886,327 | 9.6 s | 73.8 s |
| 4 | 57,088,647 | 9.4 s | 73.3 s |
| 5 | 56,542,199 | 7.4 s | 67.1 s |

The checkpoint settles near 57 MB, which is why the bound is 256 MiB and
not 64 MiB: a first cut at 64 MiB left 15% of room. The writer's peak
resident memory over the five periods was 4.70 GB.

Snapshot bytes (serde JSON SHA-256) of a cold read (from the checkpoint,
periods 2 to 5; period 1 has no checkpoint before it and replays) equal
those of a cursor carried from the founding (a replay) at every period:

| period | bytes | SHA-256 |
| --- | --- | --- |
| 1 | 465,733,868 | `ad26aa5b...f0ab` |
| 2 | 631,707,389 | `4b56f65c...7410` |
| 3 | 641,093,131 | `0bd8ec03...5766` |
| 4 | 641,079,919 | `0b5bbc58...4b82` |
| 5 | 635,071,758 | `544a1488...b599` |

## Checks on the Director's computer (2026-12-12, after the merge)

Pinned runner image `babylon-postgres-runtime:local`
(`sha256:4c3de37865a70b6e93021bd6c3ca874229d4dcaa2fdf18e089ce7efc4f0ae39a`),
PostgreSQL 17.11, one focus at a time with
`BABYLON_POSTGRES_LIVE_FOCUS=<focus> mise run test:rust-postgres`, in a
separate worktree with its own target directory.

| check | result |
| --- | --- |
| `cargo clippy -p babylon-persistence --all-targets --locked -- -D warnings` | clean |
| `cargo test -p babylon-persistence --lib --locked` | before the census: 909 passed, and the three census tests failed as expected. After it: **912 passed, 0 failed** (84 ignored: the live tests). `national_class_reading::the_shipped_world_keeps_its_first_period_with_the_setting_off` passes on dev now. |
| `reference_integrity` | current schema live 9; reference catalog 3. **All passed.** |
| `runtime` | runtime 7; event_storage 3; territory_storage 2; material_writer_bounds 1; material_open 5. **All passed.** |
| `money_journal` | money_journal 3; inspection_copy 1; financial_writer_concurrency 1. **All passed.** |
| `territory` | territory_storage 2; commit recovery 1; exact rows require the matching commit marker 1; full observer requires every view 1. **All passed.** |
| `reader` | reader_role_live 7; observer_material_live 31 (with `history_cursor::a_cold_read_from_a_checkpoint_is_the_replayed_read` and `adjusted_country::the_adjusted_country_is_created_played_and_reopened`, which dev repaired); michigan_county_cards 1; production_history 4; statewide_synthetic 1. **All passed.** |
| `reader_recovery` | 6. **All passed.** |
| `production_history` | 4, with `production_history_resumes_from_the_checkpoint_before_its_window`. **All passed.** |

The first round of focuses, before the view repair, is what found it:
`runtime` passed and `money_journal`, `territory`, `reader`,
`reader_recovery` and `production_history` failed as described above.
`reference_integrity` then hit its 900-second phase cap on a cold build
(5.5 minutes of it compiling); warm, it took 485 seconds.

## Checks in the cloud (before the merge)

- `cargo test -p babylon-persistence --locked`: every target passes but
  `national_class_reading::the_shipped_world_keeps_its_first_period_with_the_setting_off`,
  which fails identically (`6915bfec...` against `420f002c...`) on
  `origin/dev`.
- The national game in memory, three periods
  (`the_national_game_keeps_its_world_and_resumes_from_its_checkpoints_as_a_full_replay`,
  ignored): each period's identity bytes equal a session's that stores no
  checkpoint; every checkpoint equals the observer's own fold and resumes to
  the full replay's history and projection. 562 s, 5.7 GB.
- Live, on the image above, through `tools/run_rust_postgres.sh` with
  `BABYLON_POSTGRES_IMAGE_ID` (and `mise run db:bootstrap` replaced by
  `babylon-runtime bootstrap` in an uncommitted copy, as the container has no
  `mise`):

  | focus | result |
  | --- | --- |
  | `reference_integrity` | current schema live 9 passed; reference catalog 3 failed: the image has no h3 4.5.0 (`disposable harness runtime profile must match the pinned oracle`) |
  | `runtime` | passed |
  | `money_journal` | money journal 3, inspection copy 1, financial writer concurrency 1: passed |
  | `territory` | passed |
  | `reader_recovery` | passed |
  | `production_history` | passed, with `production_history_resumes_from_the_checkpoint_before_its_window` |
  | `reader` | 30 passed; `adjusted_country::the_adjusted_country_is_created_played_and_reopened` fails on `origin/dev` too: it expects receipts of `BabylonReceiptStorageV6`, dev writes V7 |

  `history_cursor::a_cold_read_from_a_checkpoint_is_the_replayed_read` runs
  in `reader`.
