# Class-hours keyframe ceremony — 2026-12-17 (closed)

Part of PER-412. Slug `la-ledger-2026-12-17`. Branch
`claude/project-thread-wu0rku` (PR #1230), with dev merged in at `a9c5f47`.

The census below was taken in the cloud container, where the pinned runner
image does not build; the census commit carries no `Baselines:` trailer.
The pinned image confirmed it on GitHub on 2026-12-19, and the record is
closed on that run (see "Closed on the pinned image" below). The steps at the
end, for the Director's computer, were not run and are no longer needed. The
commit that closes this record carries the trailer.

An earlier session took this census on 2026-12-12 against an older dev. That
commit is not available, and dev's layout has moved since (the statement
claim lines ceremony, `reports/statement-claim-lines-ceremony-2026-12-16.md`).
The census was taken again against the merged code. The rows it changes are
the ones that session recorded: the table and the guard routine added,
`tick_commit` and the `plpgsql` entry changed.

## What changed in the stored layout

`migrations/current_schema.sql` gains the table
`babylon_state.class_hours_keyframe_v1` (PER-412, `committed_material_tick_v4`).
A register with the class layer's ledger stores the ledger's frame by
reference in every period; only the tail and the period before it keep the
frame itself, as one zstd keyframe in this table. Committing period T deletes
the keyframes older than T-1 in the marker's transaction. A world without the
ledger stores no row here.

- The table: one row per campaign and period, a foreign key to
  `babylon_state.tick_commit` (deferrable), `frame` stored `EXTERNAL`,
  no grant to anyone (`REVOKE ALL ... FROM PUBLIC`).
- Two triggers on it reuse existing guards:
  `graph_chunk_insert_guard_v1` after insert and
  `graph_lookup_immutable_v1` before update.
- A new routine, `babylon_state.class_hours_keyframe_delete_guard_v1`,
  refuses the deletion of a keyframe at or past the campaign's last committed
  period (`class_hours_keyframe_tail_delete`), with its trigger before delete.

`current_views.sql` and `current_archive.sql` are unchanged. No view reads
the table, and no inspection copy carries it.

"Before" is dev at `2ab7364`, whose layout the Director's computer
confirmed on 2026-12-16 (the statement claim lines ceremony).

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `dea7de3f5e58654119c77f83dbf21a9b068e71d7ff93f71ca104b12b0d0598a3` | `92b42b3eb31a68205af49eb8ac9f048bd360da8edb46921d30337e13dac6e35f` |
| SHA256 of `current_views.sql` | `94230ff978c1525fac9339bf309a7c6983538c64a68fe48f19c4f9bf6291ab7a` | unchanged |
| schema marker | `6c969d0c23b8a0feb0895526a52232b53f54d926ef2300586160049665cc5231` | `68726bba6a5cbda22c5ab3ea94cedd238dcb33c3339f237e7a00576628fa5f47` |
| census rows | 248 | 250 |
| `extension\|pg_extension\|plpgsql` | `b96b67bc0bd6d97d8c66e2c6fca01200d51e33330f6e6d6ec711134a9192e396` | `2068f134c1dbe8691015dfb2381a9665352a9904deb6d99e4f5b02b8cd4550d3` |
| `relation\|babylon_state\|class_hours_keyframe_v1` | (none) | `c60245283942e678f7b99a890832f0e2949616cf0ce356c40b7e2d44331de17a` |
| `relation\|babylon_state\|tick_commit` | `072d1e36f9e13218a68ba83f1f7320317d4e702227e09fe6cf60904a3a266bb0` | `66daa7ee2200ffad4aa116782ed507fc32ce46a9b97e75cbb638a2621fcc4f70` |
| `routine\|babylon_state\|class_hours_keyframe_delete_guard_v1` | (none) | `60ba4b19b71356b36f979ce840e9ce5d4e8040ae7c3b0beb28bcae904b3324bb` |

The four digests are the owner variant's. The same four rows, with the same
digests, and no others, change in each of the other three variants. The
table grants nothing to the reader or the observer, so its row is the same
in all four. `tick_commit` changes because the new foreign key references
it.

## The census (in the cloud, confirmed on 2026-12-19)

Taken through an uncommitted copy of `tools/run_rust_postgres.sh` (focus
`reference_integrity`, with `mise run db:bootstrap` replaced by
`babylon-runtime bootstrap`, as the container has no `mise`; the focus
`reference_integrity` does not reach that line) with
`BABYLON_POSTGRES_IMAGE_ID` set to the image
`sha256:3523dd1c58f3532dc54bc6e63effeb25fe37112bbadbeceaad7d7e34de1846fc`.
The image was built in the container, as the repo's
`docker/postgres/Dockerfile` cannot be (the proxy blocks the github.com
archives and the Alpine package mirror):

- the pinned base `postgis/postgis:17-3.5-alpine@sha256:08f4b1e1...`
  (PostgreSQL 17.11, PostGIS 3.5.7);
- pgvector 0.8.5, its source taken from the `ADD` layer of
  `pgvector/pgvector:0.8.5-pg17` and compiled with gcc in `rust:alpine`
  against the base's headers;
- the repo's `docker/postgres/patch-entrypoint.awk` applied to the
  entrypoint, so initdb runs with `--locale-provider=builtin
  --builtin-locale=C.UTF-8 --encoding=UTF8` and writes the lineage marker
  (its `su-exec` line turned back to the base's `gosu`, as `su-exec` cannot
  be installed);
- no h3.

It is not the image `sha256:d25fb7fe...` of the last two ceremonies, which
is gone with its container. It agrees with the pinned image on every row
both layouts share: the 246 rows this change does not touch are byte for
byte the fixtures the pinned image confirmed on 2026-12-16.

The capture block of step 1 below, writing to
`/tmp/babylon-census-la-ledger`, was in `verify_current_census_timed` for
the run and was never committed. The run ended as step 1 expects: the phase
`reference_integrity` with 8 passed, 1 failed (the drift test).

Five captures, each named by the SHA-256 of its content:

| capture | variant |
| --- | --- |
| `37b4a3e0d806304ec5d0d1f23da3858c9725485e17dc2b0e38f577e84679b715` | owner |
| `22e869a87d9b852f2018319e79b438e9ab1b39ba6c753917705b0d4ceef798df` | reader |
| `fc45955704a98cab275d8f84500cc52cd290fb1f7365cef0f0c0785730887833` | observer |
| `51b1532b5eb2a8e51b386941b7cfe1bf3db753656451380779a38ad7ff57385b` | reader and observer |
| `d01d476023931cd36bf09659a33db9c71e9682f04d41b045e9054601a4c02a32` | the drift test's deliberate `ADD COLUMN` on `babylon_meta.current_schema`; set aside |

No row was written by hand: each fixture is the ten `#` lines of dev's
fixture, with the new `current_schema.sql` digest, followed by its capture.
Each fixture's diff is five lines added and three removed.

The old layout (`6c969d0c...`) is the thirteenth inspection-copy
predecessor (`BEFORE_CLASS_HOURS_KEYFRAME` in
`src/inspection_copy/source.rs`). It holds every table an inspection copy
carries, so `carries` gives it history checkpoints and the causal event
tables, and no membership money. As for every predecessor, only a campaign
at its founding crosses.

New marker
`68726bba6a5cbda22c5ab3ea94cedd238dcb33c3339f237e7a00576628fa5f47`;
footprints in fixture order:

- `f1dff543faa4774cdc800fdd632e762c9411ff7de7bbfc5eb38285d0585c0c06`
- `2edac1c7f23614c4a89d3ec90e984766df194cae6cc5541e93e1c2e77c95fc50`
- `408784b03f20c158452ee572367dfb1ecbaee92e2938df7eef5b0c5c54afbb67`
- `2433eb0523e8922a62387fa01fd04d01c56eb55065bea6f367baacb0c0cdc1e8`

## Existing databases

The repository keeps one current schema and no migrations. A database at
the old layout (`6c969d0c...`) is refused by the new build
(`CurrentSchema(CurrentCensusMismatch)`), and the old build refuses a new
database. So a stored game made before this change does not open after it.
This was not run again here: the refusal is the one the earlier ceremonies
measured, by the same code.

## Checks in the cloud

Cloud container, 4 cores, PostgreSQL 17.11, at the census commit. Live runs
went through the uncommitted runner copy; each started and removed its own
container.

| check | result |
| --- | --- |
| `current_schema::live_tests::` (focus `reference_integrity`) with the capture in | 8 passed, 1 failed (the drift test), as step 1 expects |
| `cargo test -p babylon-persistence --lib --locked -- current_census inspection_copy::source` | 10 passed, 0 failed |
| `cargo test -p babylon-persistence --lib --locked` | at the census: 962 passed, 3 failed, 85 ignored (below); after `4abce21`: 965 passed, 0 failed, 85 ignored |
| `cargo test -p babylon-tick --locked` | after `4abce21`: 959 passed, 0 failed |
| focus `reference_integrity` again after `ae44678` (section 80 in the SQL comment) | `reference_integrity` 9 passed; `reference_catalog` 3 failed for want of h3, as above |
| focus `reference_integrity`, capture removed | `reference_integrity` 9 passed (263 s); `reference_catalog` 3 failed, as in the cloud at the last ceremonies: the image has no h3 4.5.0 (`disposable harness runtime profile must match the pinned oracle`) |
| focus `money_journal` (bootstrap installed marker `68726bba...`) | `money_journal` 4 passed (385 s); `inspection_copy` 1 passed; `financial_writer_concurrency` 1 passed |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --all-targets --locked -- -D warnings -D clippy::cognitive_complexity` | clean |

**Three lib tests the merge of dev broke, fixed in `4abce21`.** Dev's public
debt books took state section 79 (`state_storage/debt.rs`, ADR362), so the
ledger frame is section 80; `the_class_game_prepares_its_first_periods_for_storage`
and the SQL comment on the new table said 79. The two
`doctrine_purchase_tests` rebuilt the game's opening without the class
ledger and stopped with `Graph(MaterialBase(ClassReading(Ledger)))`; the
rebuilt opening now opens the ledger on its moved money. The comment's fix
moves the `current_schema.sql` source line and the marker only (`ae44678`):
no census row changes.

Not run in the cloud: the live focus `class_graph` (the class game's
keyframes, below) and `reference_catalog` (needs h3).

## Closed on the pinned image (2026-12-23)

The Nightly Full Suite builds `docker/postgres/Dockerfile` and runs the focus
`reference_integrity` on dev. Its fresh-install test installs the schema and
compares the database with the fixtures in all four role variants. The
comparison is exact, so a pass confirms the four fixtures. No capture was
taken: the capture block of step 1 was not needed.

| run | dev at | layout | `reference_integrity` | `reference_catalog` |
| --- | --- | --- | --- | --- |
| 50438469844, 2026-12-19 | `73af6bd26` | this record's (`68726bba...`) | 9 passed | 3 passed |
| 50576373601, 2026-12-20 | `5562c8e38` | current (`937df9e3...`) | 9 passed | 3 passed |
| 50964494594, 2026-12-22 | `5562c8e38` | current (`937df9e3...`) | 9 passed | 3 passed |

Each run used the image
`sha256:a2251b3c793a2fb94fd94acf7e4980c5dedf271067a7e4dfe1e48055c674b716`
(PostgreSQL 17.11, h3 4.5.0). At `73af6bd26` the schema source and the owner
fixture have the digests this record gives (`92b42b3e...`, `37b4a3e0...`).
Other shards of these nightly runs failed; the suite as a whole was red.

This layout is no longer the current one. `54ad25c37` (PR #1289, ADR370) added
the table of the player's continuation on 2026-12-18, and dev's marker is now
`937df9e3e62da55de0713e7a550ec21569d60b728d0fb3a97b92ab9ceacfb792`. The
class-hours keyframe table and its delete guard have the same digests in the
current fixtures.

The focus `class_graph`, which this record listed as not run, ran on
2026-12-23 in a cloud container at dev `1d1134106` on the current layout:
3 passed, 0 failed (376 s), among them
`class_graph::the_class_game_keeps_three_periods_and_reads_wayne_from_the_last_two`.
That container used an image built like the one above, without h3, not the
pinned image. The focus `money_journal` was not run again.

## Steps for the Director's computer (superseded, not run)

The section above replaces these steps. They stay as the record of what was
asked.

### 0. Prepare

```bash
# in the Director's checkout of the repository
git fetch origin claude/project-thread-wu0rku
git worktree add ../babylon-la-ledger origin/claude/project-thread-wu0rku
cd ../babylon-la-ledger
git switch -c claude/project-thread-wu0rku --track origin/claude/project-thread-wu0rku
mise install --locked && mise run install
docker info >/dev/null             # the runner needs a Docker daemon
```

If dev has moved since `2ab7364`, merge it in first; the three SQL sources
must not change by that merge (the SHA-256s of the table above), or the
census is taken again (step 1, second case).

Every live command is `mise run test:rust-postgres`
(`tools/run_rust_postgres.sh`) with `BABYLON_POSTGRES_LIVE_FOCUS` set. Run
one focus at a time, and keep other checkouts off the shared build lane.

### 1. Confirm the census on the pinned image

1. Put the temporary capture into `verify_current_census_timed` in
   `rust/crates/babylon-persistence/src/current_schema.rs`, straight after
   `actual.retain(|entry| entry != intel);`. It is never committed:

   ```rust
   {
       use std::fmt::Write as _;
       let mut text = String::new();
       for entry in &actual {
           let key = entry.key();
           let kind = match key.kind() {
               postgres_catalog::CatalogObjectKind::Database => "database",
               postgres_catalog::CatalogObjectKind::Domain => "domain",
               postgres_catalog::CatalogObjectKind::Extension => "extension",
               postgres_catalog::CatalogObjectKind::Relation => "relation",
               postgres_catalog::CatalogObjectKind::Routine => "routine",
               postgres_catalog::CatalogObjectKind::Schema => "schema",
               postgres_catalog::CatalogObjectKind::SchemaGrant => "schema_grant",
               postgres_catalog::CatalogObjectKind::UserType => "user_type",
               postgres_catalog::CatalogObjectKind::View => "view",
               other => panic!("a kind no census fixture holds: {other:?}"),
           };
           writeln!(text, "{kind}|{}|{}|{}", key.schema(), key.name(), entry.digest_hex())
               .expect("writing to a string cannot fail");
       }
       let name = crate::qualification_audit::trade::hex(&content_digest::sha256_of(
           text.as_bytes(),
       ));
       let directory = "/tmp/babylon-census-la-ledger";
       std::fs::create_dir_all(directory).expect("the capture directory");
       std::fs::write(format!("{directory}/{name}.txt"), text).expect("the capture");
       return Ok(());
   }
   ```

2. Run the fresh-install test:

   ```bash
   rm -rf /tmp/babylon-census-la-ledger
   BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
   ```

   Expected while the capture is in: the phase `reference_integrity` ends
   with `status=101`, 8 passed and 1 failed. The one failure is
   `live_current_identity_shape_owner_and_privilege_drift_refuse_before_writes`
   (the capture's early return admits the drift it plants). The
   `reference_catalog` phase does not run. Only the captures matter.

3. The directory must hold exactly five files, each named by the SHA-256 of
   its content. If the pinned image agrees with the cloud image, as it did
   for every row of the last ceremonies, they are:

   | file | variant |
   | --- | --- |
   | `37b4a3e0d806304ec5d0d1f23da3858c9725485e17dc2b0e38f577e84679b715.txt` | owner |
   | `22e869a87d9b852f2018319e79b438e9ab1b39ba6c753917705b0d4ceef798df.txt` | reader |
   | `fc45955704a98cab275d8f84500cc52cd290fb1f7365cef0f0c0785730887833.txt` | observer |
   | `51b1532b5eb2a8e51b386941b7cfe1bf3db753656451380779a38ad7ff57385b.txt` | reader and observer |
   | `d01d476023931cd36bf09659a33db9c71e9682f04d41b045e9054601a4c02a32.txt` | the drift test's `ADD COLUMN`: set aside |

4. Compare the committed fixtures with the captures. This prints the four
   names above when the census is confirmed:

   ```bash
   cd rust/crates/babylon-persistence/src/fixtures
   for f in current_schema_census current_schema_reader_census \
            current_schema_observer_census current_schema_reader_observer_census; do
     grep -v '^#' "$f.txt" | sha256sum | cut -c1-64
   done
   ls /tmp/babylon-census-la-ledger
   cd -
   ```

   - All four present among the captures: the census is confirmed. Change
     nothing in the fixtures.
   - Any of the four missing: stop and report which rows differ
     (`diff <(grep -v '^#' FIXTURE) CAPTURE`). Against dev's fixtures at
     `2ab7364` each variant may differ only in the four rows of the table
     under "What changed in the stored layout". If that holds, write each
     fixture as its ten `#` lines followed by its capture, set
     `CURRENT_FOOTPRINTS` in `src/inspection_copy/source.rs` from what
     `the_current_layout_is_the_one_this_file_names` prints, and say so in
     the record. Never edit a row by hand.

5. Remove the capture and check the tree is clean:

   ```bash
   git checkout rust/crates/babylon-persistence/src/current_schema.rs
   git status --short        # nothing
   ```

### 2. Offline tests

```bash
cd rust
cargo test -p babylon-persistence --lib --locked
cd ..
```

Expected: the layout tests pass
(`current_census_provenance_matches_exact_constructed_sources`,
`current_census_configurations_pin_every_object_and_only_role_grants_differ`,
`the_current_layout_is_the_one_this_file_names`,
`the_current_layout_is_not_its_own_predecessor` and the `carries` tests of
`inspection_copy::source`). In the cloud the suite gave 965 passed, 0
failed, 85 ignored.

### 3. Live focuses

```bash
BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
BABYLON_POSTGRES_LIVE_FOCUS=class_graph mise run test:rust-postgres
BABYLON_POSTGRES_LIVE_FOCUS=money_journal mise run test:rust-postgres
```

| focus | phases and tests expected to pass |
| --- | --- |
| `reference_integrity` | `reference_integrity` 9 (the fresh install matches the new fixtures); `reference_catalog` 3 (needs h3; the cloud could not run it) |
| `class_graph` | 3, among them `class_graph::the_class_game_keeps_three_periods_and_reads_wayne_from_the_last_two`, which stores the ledger's keyframes, finds only the last two periods' kept, and has the delete guard refuse `class_hours_keyframe_tail_delete`. About a quarter of an hour. It may stop where the lib test `the_class_game_prepares_its_first_periods_for_storage` stops (section 80 against 79); if so, report its text |
| `money_journal` | `money_journal` 4; `inspection_copy` 1; `financial_writer_concurrency` 1. `source.rs` asks for this focus whenever the predecessor list changes |

Every phase must report `status=0`.

### 4. Static checks

```bash
cd rust
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings -D clippy::cognitive_complexity
cargo run -p bsl-lint --locked -- all
cd ..
```

### 5. Close the record

1. In this file: change "(open)" in the title to "(closed)", and add a
   section "Checks on the Director's computer" with the image id the runner
   prints, the PostgreSQL version, the five capture names, and one row for
   each focus with its counts.
2. Commit, with the trailer, and a drift table only if a fixture changed:

   ```bash
   git add reports/la-ledger-ceremony-2026-12-17.md
   git commit   # subject: test(baselines): close the class-hours keyframe ceremony
                # last lines of the body:
                #   Part of PER-412
                #
                #   Baselines: blessed(la-ledger-2026-12-17)
   git push origin claude/project-thread-wu0rku
   ```

   If step 1 changed a fixture, stage the fixtures and `source.rs` too and
   put a drift table in the body (`build_drift_row` and `build_drift_table`
   of `tools/generate_ceremony_message.py`, called from Python on the staged
   fixture paths; its changed-cell count is positional, so two inserted rows
   count every later line). Commit types are conventional only (Commitizen
   in CI).
