# Observer history checkpoint ceremony — 2026-12-12 (open)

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
- Family 9 of the committed material tick envelope v3: the SHA-256 of the
  checkpoint bytes, 49 bytes with framing, present only when the period
  stores a checkpoint. `MAX_COMMITTED_MATERIAL_TICK_BYTES` moves from
  2,699,415,097 to 2,699,415,146.
- The observer's cold read, warm reuse and production history panel resume
  from a checkpoint (see ADR346 R3 and R4).

The tick content hash and the world hashes do not change. A period stored
without a checkpoint has an envelope byte-identical to before.

## What the stored layout change moves

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `290adbacc8a50ad2f1bb11ca71d46bb6e66253300f138420db69421c0ebbfe8b` | `df19dcc57d40c2a0622a897178e574c67e735955e294c59df70b5cd36a52a147` |
| SHA256 of `current_views.sql` | `74207724a035622cc03f71a2fb3306f92578cd1896334f15fa58576ff6986944` | `c33c98f576bc067d06ebbc19466f85f07fb804835019a899af8e4eebcf38a010` |
| SHA256 of `reader.rs` | `02b428d62ffde4cc888b847a97910da2c26aa13be6e96db9c17a27f27f624e5d` | `610ee558a92ddfd3289c9333d904730599861e38b87da3540e54d57fe3b98a3d` |
| SHA256 of `observer_tick_components.rs` | `ff0dba6cfdf7fcab580b24d47f9fd64c25529a5f757d02b2809cca0061bba084` | `091aff415595a9cda632909b6c1823370b851a381b133b9d8254803ba9c7f945` |
| schema marker | `16d8d8ba760695a9dccc557a3d0daaffcbe0c178cce4498abbfed8fd68b94647` | `3c1aaf55e0704da72fe4c500586b30b48917a00121953d08f69e47485970dd27` |
| census rows | 256 | 258 |
| `maximum_complete_bytes` in `contracts/committed_material_tick_v3.yaml` | 2,618,674,745 | 2,618,674,794 |

## The census (taken in the cloud, to be confirmed on the Director's computer)

The census was taken in the cloud container, not on the pinned runner
image, which does not build there (its h3 and pgvector sources come from
GitHub archives the container cannot reach). The image used was the pinned
`postgis/postgis:17-3.5-alpine` base digest with pgvector 0.8.5 copied in and
`POSTGRES_INITDB_ARGS="--locale-provider=builtin --builtin-locale=C.UTF-8
--encoding=UTF8"` set, as the pinned entrypoint forces. It has no h3
extension. `tools/run_rust_postgres.sh` (focus `reference_integrity`) ran on
it with `BABYLON_POSTGRES_IMAGE_ID` set and the temporary capture of the
class layer bounds record in `verify_current_census_timed`, never committed.

Five captures: the four role variants and the drift test's altered catalog
(set aside, as before). Each variant differs from its old fixture in exactly
these rows and no others:

- added: `relation|babylon_state|history_checkpoint_v1` and
  `view|public|v_observer_history_checkpoint_v1`;
- changed: `relation|babylon_state|material_tick_v3` (the table the new
  foreign key references).

Every other row, the `database`, `extension` and role rows included, equals
the fixture the runner image produced on 2026-12-11, so the census is
expected to reproduce on the pinned image. The four new footprints:
`f8060bdf5ed17113f9624f8058d0e565e101ad4e4713a9bfadd1b48a7f499d68`,
`a95a7466da6688912e42ef2c0520964b0d6d870b68be92572ab165e3eb05c516`,
`ed48c49b4232ffc114e594c4b9ed5c2b5a24ed0e44bf91db980ee1d6c005ed42`,
`cd6a3a90be58bb85bd9c3ada1fe84b409cea26337e402e372e3793283624627f`.
`16d8d8ba...` is the ninth admitted predecessor.

The live predecessor inspection copy now restores `16d8d8ba...` first (drop
the table and its view, set the marker) and writes its source campaign
without checkpoints, as every predecessor save is.

## Steps left for the Director's computer

Run in a worktree of `claude/observer-history-checkpoint` with the pinned
image (`mise install --locked && mise run install`, Docker running). One
focus at a time.

1. Confirm the census. Put the capture block of
   `reports/class-layer-bounds-ceremony-2026-12-11.md` (section "1. Take the
   census", step 1) into `verify_current_census_timed`, then:

   ```bash
   rm -rf /tmp/babylon-census
   BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
   ```

   For each of the four role captures, `diff <(grep -v '^#' FIXTURE)
   CAPTURE` must print nothing for its variant's fixture in
   `rust/crates/babylon-persistence/src/fixtures/`. Any difference: stop and
   report it; do not edit a row. Then
   `git checkout rust/crates/babylon-persistence/src/current_schema.rs`.
2. Run the focuses: `reference_integrity`, `runtime`, `money_journal`,
   `territory`, `reader`, `reader_recovery`, `production_history`. All must
   pass.
3. Close this record: set "(open)" to "(closed)", add the results, and
   commit with the trailer `Baselines: blessed(observer-history-checkpoint-2026-12-12)`.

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

## Checks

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
