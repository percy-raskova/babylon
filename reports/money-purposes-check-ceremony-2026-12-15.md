# Money purposes check ceremony — 2026-12-15 (closed)

Part of PER-393. Slug `money-purposes-check-2026-12-15`. ADR362 names the
work: its R10 leaves "the money journal's SQL CHECK for purposes 8 to 13, in
one ceremony on the Director's database".

The source change, the first census and the proof below were made in the
cloud container, where the pinned runner image does not build. The steps at
the end confirmed the census and ran the reference catalog on the Director's
computer on 2026-12-15, and closed this record; "Checks on the Director's
computer" has the results.

## What was refused

The game writes thirteen cash purposes (`CashTransferPurpose`, tags 1 to 13
in `babylon-tick` `monetary_receipt.rs`). The journal names each of them
(`MoneyPurpose`, nineteen names with the six reservation purposes). The
stored journal named only the first seven cash purposes, in the two places
where SQL lists purposes:

| SQL | constraint | what it refused |
| --- | --- | --- |
| function `babylon_state.money_movement_values_v1`, called by the CHECK on `money_movement_block_v1` | `money_movement_block_v1_check1` | any block holding a movement of purpose 8 to 13 |
| the purpose CHECK on `babylon_state.money_movement_total_v1` | `money_movement_total_v1_purpose_check` | any period total of purpose 8 to 13 |

| tag | purpose | written by |
| --- | --- | --- |
| 8 | `trade_credit` | bills between businesses (PR #1163) |
| 9 | `trade_credit_payment` | payment of a bill |
| 10 | `organization_payment` | bail and doctrine money |
| 11 | `public_debt_sale` | a county sells bonds (ADR362) |
| 12 | `public_debt_interest` | interest to the holders |
| 13 | `public_debt_repayment` | repayment from idle cash |

The journal is published after the period commits, by its own writer. So a
stored game committed such a period and then could not publish its journal.

## What changed in source

- `rust/crates/babylon-persistence/migrations/current_schema.sql`: both
  lists name the thirteen cash purposes. The six new ones take the shape of
  the other cash purposes: no reference kind, no reference id, payer and
  recipient distinct (`transfer_cash` refuses identical parties for every
  purpose).
- `contracts/committed_material_tick_v4.yaml`: `cash_purpose_tag` named tags
  1 to 7; it now names 8 to 13 as `monetary_receipt.rs` writes them. Nothing
  reads that list by machine.
- `src/money_journal/tests.rs`:
  `the_stored_journal_admits_every_purpose_the_journal_writes` reads the two
  lists from `current_schema.sql` and requires exactly the purposes
  `MoneyPurpose` writes. The cash purposes are walked by an exhaustive
  match, so a fourteenth is a compile error until it is added, and then a
  test failure until the SQL names it.
- `tests/observer_material_live/money_journal.rs` and `movement_blocks.rs`:
  the live test
  `money_journal::the_installed_journal_admits_a_movement_and_a_total_of_every_cash_purpose`
  (focus `money_journal`) founds a Michigan campaign in an installed
  database, inserts one movement block and one period total of each cash
  purpose and of an unknown one, each in a savepoint, and requires that only
  the unknown purpose is refused, by a CHECK, in both tables. It leaves no
  row.
- `src/inspection_copy/source.rs` and the four census fixtures: see the
  census below.

## What did not need to change

- **Receipt families and kinds.** Receipts are stored as bytes
  (`material_tick_v3.receipt_storage_bytes`, a size CHECK only). Family 46
  (adjustments, with kind 13 for public debt) and family 51 (organization
  payments) are decoded in Rust (`receipt_storage/layout.rs`). No SQL check
  names a receipt family or kind for them. The one SQL list of families,
  `company_realization_entry_v1.family IN (26,27,38,39)`, is for company
  entries from distributions and contributions and is not touched by these
  purposes.
- **`money_movement_block_v1`.** Its CHECK calls the function by name; the
  table's census row is unchanged.
- **Account kinds.** `economic_flow_account_v1.account_kind` already names
  the five kinds of cash account a movement can pay from or to (site,
  household, organization, public, company). An organization payment and a
  county's debt use no other kind.
- **The labor journal.** `labor_movement_values_v1` lists receipt family
  names, but those are the nineteen of `LaborReceiptFamily`, the receipts
  that carry labor hours. The list is complete, and the new money purposes
  carry no hours.
- **Views and the archive.** No view and no archive statement lists
  purposes. `current_views.sql` and `current_archive.sql` are unchanged.
- **The statement of cash flows.** `site_financial_statements/projection.rs`
  already classifies all thirteen purposes, in Rust.

## What the stored layout change moves

"Before" is dev at `3859e23cd`.

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `bb8fda5badc078f423ef70426bedabdd3e53c5e949decc119a2c287a89e3a972` | `cfafd07052c9af87fec10cc7d5858740e15001c7338ab5e267f290c26a6ee817` |
| schema marker | `a0bdc08c70f77ce6c0eda3d1d6d34db41c27aec8a8d77a59df64e1611b49d3f1` | `0182cab12e79f71d78a9ea5247504fb82d382615e4040c00c1cb453875f1ac46` |
| census rows | 248 | 248 |
| `routine\|babylon_state\|money_movement_values_v1` | `cbfc91fa18a271684430e0f98543b93bd2db239c454829e9689a11118d25882f` | `539b5c9397cd173ae1f58801cea03719e8639edb2e1e3c77dffa78c1c2a0a297` |
| `relation\|babylon_state\|money_movement_total_v1` | `33ae9669d50d2072537ee6ed71a073c685bd36ca27070aaae96d9a8e5343b1b6` | `e473575908a35570835a1357ad40852818e191c7dad17cc9f21ec32e776a42fa` |

No other source the census names changed.

## The census (in the cloud, to be confirmed)

Taken through an uncommitted copy of `tools/run_rust_postgres.sh` (focus
`reference_integrity`, `mise run db:bootstrap` replaced by
`babylon-runtime bootstrap`, as the container has no `mise`) on the image
`sha256:d25fb7fe658c12f9f93082ec35c2ddd70491c8109216aa6fcc1818425e1fd09d`:
the pinned PostGIS base with pgvector and the builtin C.UTF-8 initdb the
pinned entrypoint forces, PostgreSQL 17.11, without h3. The capture block of
`reports/class-layer-bounds-ceremony-2026-12-11.md`, writing to a private
directory, was in `verify_current_census_timed` for the run and was never
committed.

Five captures, each named by the SHA-256 of its content:

| capture | variant |
| --- | --- |
| `ad02381a437be4a5acc3e5d338b63d439f64b81fcd20fe695a6d6c3bd093b787` | owner |
| `cdb566777360925634c5b8d04dab35eece78a246e68fa707f2e396aab001d5a1` | reader |
| `1fe14c8244f14f29bb49821125d931885704613b1b480ae23c1b4c1c43715858` | observer |
| `6589ad721d17e32bf47e46bbc8444eb54e5779840ba445039aea6e5ed6217a5c` | reader and observer |
| `2f8b235ca353f44a22e0b6d204490927d5e4905009f4b8124871b64a4d996bf1` | the drift test's deliberate `ADD COLUMN` on `babylon_meta.current_schema`; set aside |

Against dev's fixtures (made on the pinned runner image on 2026-12-12) each
variant differs in exactly the two rows of the table above and no others.
The other 246 rows are byte for byte the runner's. No row was written by
hand: each fixture is the ten `#` lines of dev's fixture, with the new
`current_schema.sql` digest, followed by its capture.

Before the change, the build of dev installed fresh databases on both cloud
images (the runner copy above and the measuring server the proof used) and
passed its census check against dev's fixtures. So the cloud images and the
pinned image agree on all 248 rows of the old layout.

The old layout (`a0bdc08c...`) is the eleventh inspection-copy predecessor
(`BEFORE_MONEY_PURPOSES`). It holds every table the current layout holds, so
`carries` gives it history checkpoints and the causal event tables. As for
every predecessor, only a campaign at its founding crosses.

New marker `0182cab12e79f71d78a9ea5247504fb82d382615e4040c00c1cb453875f1ac46`;
footprints in fixture order:

- `01ded333950eb16426783e0bc6ca194040f01443f102acbe153b80500dfd8d83`
- `8548bf492baf921fb25a7825a75c854264d7bfec537e3e26ebd76ce447ba7ba4`
- `316ffa8f5e9bd3fe8c19b4604ad378d6c25459a9d76801b0a5622dae5e58a4fa`
- `f500b40a2e3cd7bf3b6e093c7e03bc2253b747aa0cda174e03f02cfd28c1d344`

## The proof

**In SQL, on a database each build installed.** `babylon-runtime bootstrap`
made a fresh database with the build before the change and another with the
build after it (PostgreSQL 17.11, both dropped afterwards). The same script
ran on each: it calls the function with one cash movement of each purpose,
then inserts one row of each purpose into `money_movement_block_v1` and
`money_movement_total_v1` inside a transaction it rolls back. The inserts
ran with `session_replication_role = replica`, which sets aside the foreign
keys to a campaign and leaves every CHECK in force.

| tag | purpose | before: block / total | after: block / total |
| --- | --- | --- | --- |
| 1 to 7 | `tax` to `mutual_aid` | accepted / accepted | accepted / accepted |
| 8 | `trade_credit` | refused / refused | accepted / accepted |
| 9 | `trade_credit_payment` | refused / refused | accepted / accepted |
| 10 | `organization_payment` | refused / refused | accepted / accepted |
| 11 | `public_debt_sale` | refused / refused | accepted / accepted |
| 12 | `public_debt_interest` | refused / refused | accepted / accepted |
| 13 | `public_debt_repayment` | refused / refused | accepted / accepted |
| none | `no_such_purpose` | refused / refused | refused / refused |

Every refusal named `money_movement_block_v1_check1` or
`money_movement_total_v1_purpose_check`. Before, 7 movements were stored
inside the transaction; after, 13. No row was left in either database.

**In the tests, written first.**

| test | before the SQL change | after |
| --- | --- | --- |
| `money_journal::tests::the_stored_journal_admits_every_purpose_the_journal_writes` (offline) | failed: the function named 7 cash purposes, the journal writes 13 | passed |
| `money_journal::the_installed_journal_admits_a_movement_and_a_total_of_every_cash_purpose` (live, a real Michigan campaign, foreign keys in force) | failed: purposes 8 to 13 refused by both tables | passed: only `no_such_purpose` refused, by both |

## Existing databases

The repository keeps one current schema and no migrations. A database at
the old layout is refused by the new build, unchanged, and the old build
refuses a new database:

| build | database | `babylon-runtime bootstrap` |
| --- | --- | --- |
| after | before (`a0bdc08c...`) | `CurrentSchema(CurrentCensusMismatch)`, exit 1; the marker is still `a0bdc08c...` |
| before | after (`0182cab1...`) | `CurrentSchema(CurrentCensusMismatch)`, exit 1 |

So a stored game made before this change does not open after it. Widening
a played database in place would be a migration, which the repository
forbids without the Director's word.

## Not proven here, and a second refusal found

> **Note, 2026-12-15, after dev was merged at `00c62e957`.** PR #1243 (debt
> state storage) has since landed. The state storage carries the debt books,
> the national game is created in a database, and the focus `county_debt`
> plays three periods of it. The refusal `Storage(State(Version))` described
> in this section and in step 4 is gone. The journal of that game is still
> not published, for another reason: see "The stored debt game's journal"
> at the end. The text below is kept as it was written.

No live test on dev plays a stored game through a period that holds a debt
movement, a bill or an organization payment and then publishes its journal.
The two checks this ceremony widens are proven; the journal's other checks
(the site statement equations among them) have not met such movements in
SQL.

A test that does so for the county debt was written here and run: the
national game (`national_game_catalog_input`, whose policy turns
`[credit.public_debt]` on) created in a database, two periods, each
period's journal published. It did not reach the journal. The game is
refused at its creation, before any SQL:

```text
DurableMaterialRuntime::create -> Storage(State(Version))
```

The state storage (`state_storage/schema.rs`, `versions`) admits circuit
state versions 22 to 34. A state that holds debt books is version 35 to 46
(`MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION`). ADR362 lists the
storage of the book as not built. The existing live test
`adjusted_country::the_adjusted_country_is_created_played_and_reopened`
creates the same game and fails the same way on this branch; this branch
does not touch that code, so it fails on dev at `3859e23cd` too.

So widening the journal's checks is needed for a stored game with county
debt, and is not enough: the state storage must first carry the debt
books. That is another change, outside this ceremony. Step 4 below is the
play to make once it lands. The test written here is not committed, since
it cannot pass yet.

## Checks in the cloud

Cloud container, 4 cores, PostgreSQL 17.11. Live runs went through the
uncommitted runner copy described under the census; each started and removed
its own container.

| check | result |
| --- | --- |
| `cargo test -p babylon-persistence --lib --locked -- money_journal::tests` with the tests in and the SQL unchanged | 2 passed, 1 failed: `the_stored_journal_admits_every_purpose_the_journal_writes` (7 names against 13) |
| the new live test with the SQL unchanged | failed: purposes 8 to 13 refused by `money_movement_block_v1` and by `money_movement_total_v1` |
| `cargo test -p babylon-persistence --lib --locked -- money_journal::tests current_census inspection_copy::source` after the change and the census | 13 passed, 0 failed |
| fresh install of the new layout (`babylon-runtime bootstrap`, census check included) on both cloud images | installed, marker `0182cab1...` |
| the new live test after the change | passed |
| `current_schema::live_tests::` (focus `reference_integrity`), capture removed | 9 passed, 0 failed (256 s) |
| focus `money_journal`, whole | `money_journal` 4 passed (372 s), the new test among them; `inspection_copy` 1 passed; `financial_writer_concurrency` 1 passed |
| reference catalog (`--test reference_integrity`) | 3 failed, as in the cloud at the last ceremony: the image has no h3 4.5.0 (`disposable harness runtime profile must match the pinned oracle`) |
| `cargo fmt --all -- --check` | clean |
| `cargo test -p babylon-persistence --lib --locked` | 1,013 tests: 928 passed, 0 failed, 85 ignored (the live tests) |
| `cargo clippy -p babylon-persistence --all-targets --locked -- -D warnings -D clippy::cognitive_complexity` | clean |
| `cargo run -p bsl-lint --locked -- all` | exit 0; 329 report-only warnings, none in a file this branch touches |
| `python3 tools/check_baseline_ceremony.py --range origin/dev..HEAD` | no violation |
| `adjusted_country::the_adjusted_country_is_created_played_and_reopened` | failed at creation with `Storage(State(Version))`; see "Not proven here" |

## Steps that close this on the Director's computer

### 0. Prepare

```bash
# in the Director's checkout of the repository
git fetch origin claude/money-purposes-check
git worktree add ../babylon-money-purposes origin/claude/money-purposes-check
cd ../babylon-money-purposes
git switch -c claude/money-purposes-check --track origin/claude/money-purposes-check
mise install --locked && mise run install
docker info >/dev/null             # the runner needs a Docker daemon
```

Every live command is `mise run test:rust-postgres`
(`tools/run_rust_postgres.sh`) with `BABYLON_POSTGRES_LIVE_FOCUS` set. The
runner builds the pinned image, starts its own container with a random
canary, and removes it. Run one focus at a time. The worktree has its own
`rust/target`, so nothing is shared with another worktree.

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
       let directory = "/tmp/babylon-census-money-purposes";
       std::fs::create_dir_all(directory).expect("the capture directory");
       std::fs::write(format!("{directory}/{name}.txt"), text).expect("the capture");
       return Ok(());
   }
   ```

2. Run the fresh-install test:

   ```bash
   rm -rf /tmp/babylon-census-money-purposes
   BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
   ```

   Expected while the capture is in: the phase `reference_integrity` ends
   with `status=101`, 8 passed and 1 failed. The one failure is
   `live_current_identity_shape_owner_and_privilege_drift_refuse_before_writes`
   (the capture's early return admits the drift it plants). The
   `reference_catalog` phase does not run. Only the captures matter.

3. The directory must hold exactly five files. The name of each is the
   SHA-256 of its content. If the pinned image agrees with the cloud image,
   as it did for every row of the last ceremony, they are:

   | file | variant |
   | --- | --- |
   | `ad02381a437be4a5acc3e5d338b63d439f64b81fcd20fe695a6d6c3bd093b787.txt` | owner |
   | `cdb566777360925634c5b8d04dab35eece78a246e68fa707f2e396aab001d5a1.txt` | reader |
   | `1fe14c8244f14f29bb49821125d931885704613b1b480ae23c1b4c1c43715858.txt` | observer |
   | `6589ad721d17e32bf47e46bbc8444eb54e5779840ba445039aea6e5ed6217a5c.txt` | reader and observer |
   | `2f8b235ca353f44a22e0b6d204490927d5e4905009f4b8124871b64a4d996bf1.txt` | the drift test's `ADD COLUMN` on `babylon_meta.current_schema`: set aside |

4. Compare the committed fixtures with the captures. This prints the four
   names above when the census is confirmed:

   ```bash
   cd rust/crates/babylon-persistence/src/fixtures
   for f in current_schema_census current_schema_reader_census \
            current_schema_observer_census current_schema_reader_observer_census; do
     grep -v '^#' "$f.txt" | sha256sum | cut -c1-64
   done
   ls /tmp/babylon-census-money-purposes
   cd -
   ```

   - All four present among the captures: the census is confirmed. Change
     nothing in the fixtures.
   - Any of the four missing: stop and report which rows differ
     (`diff <(grep -v '^#' FIXTURE) CAPTURE`). Against dev's fixtures each
     variant may differ only in
     `routine|babylon_state|money_movement_values_v1` and
     `relation|babylon_state|money_movement_total_v1`. If that holds, write
     each fixture as its ten `#` lines followed by its capture, set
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

Expected: 928 passed, 0 failed, 85 ignored (the live tests). The three
that follow the layout pass:
`current_census_provenance_matches_exact_constructed_sources`,
`the_current_layout_is_the_one_this_file_names` and
`the_stored_journal_admits_every_purpose_the_journal_writes`.

### 3. Live focuses

```bash
BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
BABYLON_POSTGRES_LIVE_FOCUS=money_journal mise run test:rust-postgres
BABYLON_POSTGRES_LIVE_FOCUS=runtime mise run test:rust-postgres
```

| focus | phases and tests expected to pass |
| --- | --- |
| `reference_integrity` | `reference_integrity` 9 (`current_schema::live_tests::`: the fresh install now matches the new fixtures); `reference_catalog` 3 (needs h3; the cloud could not run it) |
| `money_journal` | `money_journal` 4, one of them new: `money_journal::the_installed_journal_admits_a_movement_and_a_total_of_every_cash_purpose`; `inspection_copy` 1; `financial_writer_concurrency` 1 |
| `runtime` | `runtime` 7; `event_storage` 3; `territory_storage` 2; `material_writer_bounds` 1; `material_open` 5 |

Every phase must report `status=0`. `reference_integrity` took 485 seconds
warm at the last ceremony and has a 900-second cap: run it once to warm the
build if it hits the cap cold.

The new live test is the direct proof: it founds a Michigan campaign in an
installed database, inserts one movement block and one period total of each
of the thirteen cash purposes, and requires that only an unknown purpose is
refused, by a CHECK, in both tables. Before the change it failed with the
six purposes 8 to 13 refused by both tables.

Wider, if wanted (the layout changed, so every stored-game focus installs
the new schema): `territory`. See step 4 before running `reader` or
`adjusted_country`.

### 4. The stored game that really owes: not yet possible

> Out of date since PR #1243: see the note under "Not proven here".

The checks above prove the two SQL checks. They do not play a stored game
through a period that holds a debt movement and publish its journal, and
at this commit no stored game can: the national game, whose policy turns
the county debt on (`[credit.public_debt]` in
`content/scenarios/national-rebuilt/game.toml`), is refused when it is
created in a database, with `Storage(State(Version))`. The state storage
admits circuit state versions 22 to 34 and a state with debt books is 35
to 46. That is not SQL and not this ceremony's to change.

Two things follow for this ceremony:

- Do not expect `adjusted_country`, or the `observer_material_live` phase
  of `reader` (which runs the same test), to pass. They fail at
  `adjusted_country::the_adjusted_country_is_created_played_and_reopened`
  with that error on this branch and, by the same code, on dev.
  `session_progress` plays the national game through the launcher and
  will meet the same refusal.
- Once the state storage carries the debt books, play the national game
  in a stored game with the projections worker, which publishes the
  journal:

  ```bash
  mise run play -- --new --preset national-world
  ```

  ADR362's play in memory has Wayne repaying from idle cash in periods 2
  to 7. With the campaign id of the played game:

  ```sql
  SELECT resolve_tick, purpose, movement_count, amount_micros
  FROM babylon_state.money_movement_total_v1
  WHERE campaign_id = '<campaign>'
    AND purpose IN ('trade_credit','trade_credit_payment','organization_payment',
                    'public_debt_sale','public_debt_interest','public_debt_repayment')
  ORDER BY resolve_tick, purpose;
  ```

  A row with a `public_debt_` purpose closes this. If the projections
  worker stops with an error instead, report its text and the period:
  that is a further check to widen.

### 5. Static checks

```bash
cd rust
cargo fmt --all -- --check
cargo clippy -p babylon-persistence --all-targets --locked -- -D warnings -D clippy::cognitive_complexity
cargo run -p bsl-lint --locked -- all
cd ..
```

### 6. Close the record

1. In `reports/money-purposes-check-ceremony-2026-12-15.md`: change
   "(open)" in the title to "(closed)", and fill the section "Checks on the
   Director's computer" with the image id the runner prints
   (`babylon-postgres-runtime:local`, `sha256:...`), the PostgreSQL version,
   the five capture names, and one row for each focus with its counts.
2. ADR362 (`ai/decisions/ADR362_a_short_county_chooses_creditors_or_city_pd.yaml`)
   says twice that the journal's check refuses these purposes and waits for
   its ceremony (the last sentence of R10, and "Not built" in
   `implementation_status`). Amend both to say the ceremony of 2026-12-15
   widened it.
3. Commit, with the trailer and a drift table only if a fixture changed:

   ```bash
   git add reports/money-purposes-check-ceremony-2026-12-15.md \
           ai/decisions/ADR362_a_short_county_chooses_creditors_or_city_pd.yaml
   git commit   # subject: test(baselines): close the money purposes check ceremony
                # last lines of the body:
                #   Part of PER-393
                #
                #   Baselines: blessed(money-purposes-check-2026-12-15)
   git push origin claude/money-purposes-check
   ```

   If step 1 changed a fixture, stage the fixtures and `source.rs` too and
   put a drift table in the body. Build it with `build_drift_row` and
   `build_drift_table` of `tools/generate_ceremony_message.py`, called from
   Python on the staged fixture paths: its command line looks only under
   `tests/baselines/` and finds nothing here. Commit types are conventional only (Commitizen in CI).

## Checks on the Director's computer

Run on 2026-12-15 at `00c62e957` (the branch with dev `fe8f0875d` merged
in), in a separate worktree, one focus at a time, on the pinned runner image
`babylon-postgres-runtime:local`
(`sha256:4c3de37865a70b6e93021bd6c3ca874229d4dcaa2fdf18e089ce7efc4f0ae39a`),
PostgreSQL 17.11.

**The census is confirmed.** The capture run ended as step 1 expects (8
passed, 1 failed: the drift test) and wrote exactly five files, each named by
the SHA-256 of its content:

| capture | variant |
| --- | --- |
| `ad02381a437be4a5acc3e5d338b63d439f64b81fcd20fe695a6d6c3bd093b787` | owner |
| `cdb566777360925634c5b8d04dab35eece78a246e68fa707f2e396aab001d5a1` | reader |
| `1fe14c8244f14f29bb49821125d931885704613b1b480ae23c1b4c1c43715858` | observer |
| `6589ad721d17e32bf47e46bbc8444eb54e5779840ba445039aea6e5ed6217a5c` | reader and observer |
| `2f8b235ca353f44a22e0b6d204490927d5e4905009f4b8124871b64a4d996bf1` | the drift test's `ADD COLUMN`; set aside |

The first four are the digests of the four committed fixtures, so no fixture,
footprint or marker changed here. The capture block was removed and the tree
was clean before any other check ran.

| check | result |
| --- | --- |
| `cargo test -p babylon-persistence --lib --locked` | 933 passed, 0 failed, 85 ignored |
| `reference_integrity` | `reference_integrity` 9; `reference_catalog` 3. All passed. |
| `money_journal` | `money_journal` 4, with `the_installed_journal_admits_a_movement_and_a_total_of_every_cash_purpose`; `inspection_copy` 1; `financial_writer_concurrency` 1. All passed. |
| `runtime` | `runtime` 7; `event_storage` 3; `territory_storage` 2; `material_writer_bounds` 1; `material_open` 5. All passed. |
| `county_debt` (not asked for by the steps) | 1 passed: the national game created, three periods committed and reopened. The county repays in periods 2 and 3 (owed 534.0, then 488.3, then 475.3 million dollars). |
| `cargo fmt --all -- --check`, `cargo clippy` and `bsl-lint` as in step 5 | all exit 0; `bsl-lint` printed only its report-only warnings |

**The lib count.** Step 2 expects 928 passed. That was measured at
`e08eb9caa`, before dev was merged in. The merge adds five offline tests
under `babylon-persistence/src` and removes none, all from PR #1243; PR #1244
adds none there. 928 + 5 = 933:

- `state_storage/debt.rs`: `the_books_are_walked_to_their_last_byte`,
  `a_book_s_order_and_memory_flag_are_of_a_known_kind`,
  `no_book_and_counts_past_the_circuit_s_bound_are_refused`
- `state_storage/tests.rs`:
  `every_state_version_the_circuit_decodes_is_a_version_the_store_walks`,
  `a_state_with_debt_books_is_stored_with_the_books_last_and_whole`

**Two runs that gave no result.** In the first pass the `reference_catalog`
phase reached its 600-second cap while compiling, and the `money_journal`
focus reached its cap waiting to build: other checkouts had taken the shared
build lane. No test had failed in either. Both were run again from the start,
and the table gives those runs.

### The stored debt game's journal: not proven, refused for another reason

The `county_debt` focus commits and reopens the game. It does not publish the
money journal, so it does not show the widened check at work. A temporary
copy of its test, never committed, also published each period's journal. It
stopped at period 1, before the county's first repayment:

```text
PROBE period 1 journal refused: Observer(RecordedLabor(ReceiptMismatch("service use")))
```

This is not the check this ceremony widens, and no SQL refused a money
purpose. The journal's writer first reads the committed period through the
observer, and the recorded-labor fold
(`babylon-recorded-labor/src/services/close.rs`, `finish`) refuses that
period's service receipts. This branch changes nothing in that fold. The
cause was not traced, and dev was not run to compare.

So the two SQL checks are proven for all thirteen purposes, and it is still
not proven that a stored national game with county debt publishes its journal.
At this commit it does not. Once the fold accepts that period, publish the
journal of the `county_debt` game through period 2, and look for a
`public_debt_repayment` row in `money_movement_total_v1`.
