# Statement claim lines ceremony — 2026-12-16 (closed)

Part of PER-379 and PER-393. Slug `statement-claim-lines-2026-12-16`.
Branch `claude/statement-claim-lines`, built on PR #1246
(`claude/service-use-mismatch`), which is built on PR #1245
(`claude/money-purposes-check`). Both merged into dev on 2026-12-16 (UTC), and dev
was merged into this branch at `1098c9a86`.

The source change, the first census and the proof below were made in the
cloud container, where the pinned runner image does not build; the cloud
commits carry no `Baselines:` trailer. The steps at the end confirmed the
census on the Director's computer, and the commit that closes this record
carries the trailer. "Checks on the Director's computer" has the results.

## What was refused

A national game published no period of its money journal.
`MoneyJournalWriter::publish` refused period 1 with
`Observer(InvalidProjection)`, so the observer's money map, business cards,
production accounting and company investment showed nothing for the shipped
Wayne campaign. This is the refusal the last ceremony's record left open
("The stored debt game's journal"), after PR #1246 removed the recorded-labor
refusal in front of it.

`CompanyBooks::open` refused the game's opening with
`SiteBooks(BalanceSheetMismatch)`. The circuit's net-asset law
(`babylon-material-circuit/src/valuation/validation.rs`) counts three kinds
of claim between accounts that the site balance sheet had no line for:

| claim | from | at the opening of the shipped game |
| --- | --- | --- |
| advance on an equipment order not yet delivered | PER-379, PR #1121 | 423 orders, 41.07 billion dollars |
| bill between businesses | PER-393, PR #1163 | none: bills are off in the game |
| claim on a public account's debt book | ADR362, PR #1242 | Wayne's lenders hold 534.04 million dollars |

## What changed in source

- **Circuit.** `MaterialCircuitState::account_claims` lists those claims
  (`AccountClaim`, `AccountClaimKind`), and the net-asset law reads the same
  list. No value the law computes changes.
- **Site balance sheet** (`SiteBalanceSheet`): five lines, read from that
  list. Assets: `equipment_advances_paid`, `bills_receivable`,
  `public_debt_held`. Liabilities: `equipment_advances_received`,
  `bills_payable`. A public account has no statements, so what the county
  owes has no line.
- **Company balance** (`CompanyBalance`): `advances` and `public_debt`;
  bills join `receivables`. A claim between two members of one company is
  eliminated with the wages that already were.
- **Three refusals behind the first, of the same kind:**
  - the opening company books compared a member's cash and capital with the
    treasury's sweep, which is taken before the seeded advances move cash
    and before the seeded debt becomes its holder's capital (363 members);
  - a company close priced an equipment sale at the order's rest price,
    while the sale's proceeds hold the advance of each unit too (717 sales
    in period 1);
  - the stored statements had no place for the lines (below).
- **SQL.** `migrations/current_schema.sql`: a stored site statement has 70
  lines a site (it had 60), in the order of the struct: opening balance 1 to
  20, closing balance 21 to 40, income 41 to 62, cash flow 63 to 66, the
  four equity lines 67 to 70. `site_postings_valid_v1` checks the same five
  equations at their new places, a block holds 2,240 numbers, and
  `site_statement_v1` names the 70 columns.
  `company_statement_balance_v1` gains `advances_micros` and
  `public_debt_micros`. `migrations/current_views.sql`:
  `v_observer_site_statement_v1` lists the 70 columns.
  `src/money_journal/site_sources.sql` and `site_statement_blocks.sql` write
  and read 70.
- **Readers.** `money_journal/statement_lines.rs`; the client's command
  output (`babylon-client/src/site_financial_statements.rs`), the business
  balance sheet and accounts cards, the production accounting reading and
  the money map's company page.
- `src/inspection_copy/source.rs` and the four census fixtures: see the
  census below.

## What did not need to change

- **The five equations of the site check.** No equation was added. Total
  assets and total liabilities are still summed in Rust, where the sheet is
  reconciled.
- **The money journal's purposes, receipts, account kinds.** Unchanged since
  the last ceremony.
- **The archive.** `current_archive.sql` is unchanged.
- **Inspection copies.** No inspection copy carries a statement table, so
  the old layout crosses as before: only a campaign at its founding.

## What the stored layout change moves

"Before" is `a3b2d6b98` (PR #1246), whose layout the Director's computer
confirmed on 2026-12-15.

| item | before | after |
| --- | --- | --- |
| SHA256 of `current_schema.sql` | `cfafd07052c9af87fec10cc7d5858740e15001c7338ab5e267f290c26a6ee817` | `dea7de3f5e58654119c77f83dbf21a9b068e71d7ff93f71ca104b12b0d0598a3` |
| SHA256 of `current_views.sql` | `9b88496c592efdf6485bc2c5f69f203cd37a89cd4510ef46012b775ba2637057` | `94230ff978c1525fac9339bf309a7c6983538c64a68fe48f19c4f9bf6291ab7a` |
| schema marker | `0182cab12e79f71d78a9ea5247504fb82d382615e4040c00c1cb453875f1ac46` | `6c969d0c23b8a0feb0895526a52232b53f54d926ef2300586160049665cc5231` |
| census rows | 248 | 248 |
| `relation\|babylon_state\|company_statement_balance_v1` | `42c0ac1d21edd1f8b9c6bcd6dab38e09e677ec232789c9c5bb9ab17d10768be6` | `c08c114c7259aa1779862c2b4887f5cf8c2b406b6a6dd7f0f3d1fc26825b91ff` |
| `relation\|babylon_state\|site_statement_block_v1` | `9bed2683cdb08ede23a1f05a0edf7efea926695df7165ccec3c604e53e01c546` | `560dc2a10cc134e30a7e734cb6651cc46b57cb27a1680ab806145c33702ec177` |
| `routine\|babylon_state\|site_postings_valid_v1` | `46f8db96bdfebc7904b3e5dab513252d2cd8350440c185576177bb0a92bc4038` | `2a8c7e68cd2428881187bd05631397984676e2cc9ccb0a3fceb3a430bd066178` |
| `view\|babylon_state\|site_statement_v1` | `0f4886f959fe33b810fa0a23d9d672a30318689813854f52d52dcfd4f06a2257` | `2af06237a8523286a0f7797eff8d1a3fbadcacc0a48d1c96291702a3b397270d` |
| `view\|public\|v_observer_company_statement_balance_v1` | `6e4fa79a3aba05ff41bcb8000959905b0716e7faf59ddc8711cc773e7532a123` | `296d3aadbe523797c8761751dfb5e08311b92705fa7f79bf6937a7bc1c4b1c76` |
| `view\|public\|v_observer_site_statement_v1` | `60fccd8f24a1d1a6c39ecab124fea3ca556b812cae66b13d4d1a91caea28763e` | `9c3841db8be093155536ec0b30d87e1bbb9b7fa184813826b449f016b6c07e85` |

The six digests are the owner variant's. The same six rows, and no others,
change in each of the other three variants.

## The census (in the cloud, to be confirmed)

Taken through an uncommitted copy of `tools/run_rust_postgres.sh` (focus
`reference_integrity`; the container has no `mise`) on the image
`sha256:d25fb7fe658c12f9f93082ec35c2ddd70491c8109216aa6fcc1818425e1fd09d`:
the pinned PostGIS base with pgvector and the builtin C.UTF-8 initdb,
PostgreSQL 17.11, without h3. This is the image of the last ceremony, whose
census the pinned image then confirmed row for row. The capture block of
step 1 was in `verify_current_census_timed` for the run and was never
committed. The run ended as step 1 expects: 8 passed, 1 failed (the drift
test).

Five captures, each named by the SHA-256 of its content:

| capture | variant |
| --- | --- |
| `bc7dcb150790f40ec7a6bd65985e3f0bd4a76edbac7e5352ce7205a5b918898e` | owner |
| `9cb38dbac23bd99086434e3cb3cd25747ad8a6db3dd664c9fbf11d7f394bd2b0` | reader |
| `cdd41e787201291fcc22032f523c585523ca750cafb309fc3e119d97bc46f760` | observer |
| `d0d0babd5eb3ccdcdcbb535ca2f30d48e809ac92057293f10c4436613b95c704` | reader and observer |
| `1ab7f53848d97610669ee3728bef25d1604e143a2bf0357fee740f2ab96f2fe6` | the drift test's deliberate `ADD COLUMN` on `babylon_meta.current_schema`; set aside |

No row was written by hand: each fixture is the ten `#` lines of the old
fixture, with the two new source digests, followed by its capture.

The old layout (`0182cab1...`) is the twelfth inspection-copy predecessor
(`BEFORE_STATEMENT_CLAIM_LINES`). `carries` gives it history checkpoints and
the causal event tables.

New marker
`6c969d0c23b8a0feb0895526a52232b53f54d926ef2300586160049665cc5231`;
footprints in fixture order:

- `05c45b5a8c1a9ccb9022a680a4beb084b5f9dc950f6e785fb4f206891b15570f`
- `512bd24764e9a6846ef78382535f460c98775296700fa245021c0e3b1880f54d`
- `1541041e3ce9f1403b3686dd3e714199e9d4af4e8d94e3ab1eed8ce14216597e`
- `bed8f00dbbd73bd32c15963c31455c3d72bd5aa00da698f4fa23a8c4b9162aef`

## The proof

**In memory, written first.** `tests/national_opening_books.rs`
(`the_national_game_s_site_and_company_books_reconcile_from_the_opening`,
ignored with the other national runs, about two minutes) founds the shipped
national game, opens the site and company books and closes two periods on
the real tick.

| | result |
| --- | --- |
| before the change | failed: `the opening company books are refused: SiteBooks(BalanceSheetMismatch)` |
| after | passed: 8,691 sites and 121 companies reconcile at the opening and after each close |

| register | advances outstanding | bills | public debt held |
| --- | --- | --- | --- |
| opening | 41.07 billion | 0 | 534.04 million |
| after period 1 | 92.16 billion | 0 | 534.04 million |
| after period 2 | 287.66 billion | 0 | 488.34 million |

At each register advances paid equal advances received, bills receivable
equal bills payable, and the debt the lenders hold equals what the county
owes.

Unit tests (`site_financial_statements/tests.rs`):
`the_claims_the_net_asset_law_counts_are_lines_of_the_sheet` and
`a_claim_between_two_sites_is_one_s_asset_and_the_other_s_debt`. Three
circuit tests pin the list of claims.

**In a database.** The live test
`county_debt::the_national_game_with_county_debt_is_created_played_and_reopened`
now publishes each period's journal with `MoneyJournalWriter` and reads the
debt lines back. Run in the cloud on the image above: passed in 835 seconds.

| period | journal | debt rows in `money_movement_total_v1` | county owes after |
| --- | --- | --- | --- |
| 1 | 488,672 movements published | none | 534.04 million |
| 2 | 539,264 movements published | `public_debt_repayment`, 23 movements, 47.04 million | 488.34 million |
| 3 | 548,586 movements published | `public_debt_interest`, 23 movements, 1.34 million; `public_debt_repayment`, 23 movements, 13.02 million | 475.28 million |

The test also requires that a lender's stored site statement of the last
period holds the claim the debt book holds, before and after the close, and
that the stored company balances hold public debt and advances.

This closes what the last ceremony left open: a stored national game with
county debt publishes its journal, and period 2 holds a
`public_debt_repayment` row.

## Existing databases

The repository keeps one current schema and no migrations. A database at
the old layout (`0182cab1...`) is refused by the new build, unchanged
(`CurrentSchema(CurrentCensusMismatch)`), and the old build refuses a new
database. So a stored game made before this change does not open after it.
Widening a played database in place would be a migration, which the
repository forbids without the Director's word. This was not run again
here: the refusal is the one the last ceremony measured, by the same code.

## Not done here

- **The county has no statements.** Public accounts have none, so the
  county's side of its debt is read from the debt book, not from a sheet.
- **Cash flow class of an advance.** The buyer's advance is reserved under
  a record of its own, so the statement of cash flows classes it with
  reserve movements and not with investing. The sheet reconciles; the class
  is a question for a later change.
- **Advances grow fast.** 41 billion at the opening, 288 billion after two
  periods. That is the game's economy, not this change, and is worth a
  look.

## Checks in the cloud

Cloud container, 4 cores, PostgreSQL 17.11. Live runs went through the
uncommitted runner copy; each started and removed its own container.

| check | result |
| --- | --- |
| `national_opening_books` before the change | failed: `SiteBooks(BalanceSheetMismatch)` |
| `national_opening_books` after | passed (137 s) |
| `current_schema::live_tests::` with the capture in | 8 passed, 1 failed (the drift test), as step 1 expects |
| `cargo test -p babylon-persistence --lib --locked` | 936 passed, 0 failed, 85 ignored |
| `cargo test -p babylon-material-circuit --locked` | passed |
| client tests of the cards, the accounting reading, the command output and the money map | 109 passed |
| live `county_debt::` | 1 passed (835 s); run before a last refactor that changes no behaviour (a helper split out, a function path qualified) |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --exclude babylon-client --all-targets --locked -- -D warnings -D clippy::cognitive_complexity` | clean |
| `cargo clippy -p babylon-client --all-targets --locked -- -D warnings`, `cargo build -p babylon-client --locked` | clean |
| `cargo run -p bsl-lint --locked -- all` | exit 0 |
| `python3 tools/check_client_interface.py` | exit 0 |
| `python3 tools/check_baseline_ceremony.py --range` over this branch's commits | no violation |

Not run in the cloud: the live focuses `money_journal`, `runtime`, `reader`
and `client` whole, and `reference_catalog` (needs h3). No pinned value
moved: no baseline or pinned digest was re-pinned other than the census
fixtures, the marker and the footprints.

## Steps that close this on the Director's computer

### 0. Prepare

```bash
# in the Director's checkout of the repository
git fetch origin claude/statement-claim-lines
git worktree add ../babylon-statement-claim-lines origin/claude/statement-claim-lines
cd ../babylon-statement-claim-lines
git switch -c claude/statement-claim-lines --track origin/claude/statement-claim-lines
mise install --locked && mise run install
docker info >/dev/null             # the runner needs a Docker daemon
```

The branch holds PR #1245 and PR #1246. If they have merged, merge dev in
first; the SQL sources must not change by that merge, or the census is
taken again (step 1, second case).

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
       let directory = "/tmp/babylon-census-statement-claim-lines";
       std::fs::create_dir_all(directory).expect("the capture directory");
       std::fs::write(format!("{directory}/{name}.txt"), text).expect("the capture");
       return Ok(());
   }
   ```

2. Run the fresh-install test:

   ```bash
   rm -rf /tmp/babylon-census-statement-claim-lines
   BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
   ```

   Expected while the capture is in: the phase `reference_integrity` ends
   with `status=101`, 8 passed and 1 failed. The one failure is
   `live_current_identity_shape_owner_and_privilege_drift_refuse_before_writes`.
   The `reference_catalog` phase does not run. Only the captures matter.

3. The directory must hold exactly five files, each named by the SHA-256 of
   its content. If the pinned image agrees with the cloud image, as it did
   for every row of the last ceremony, they are:

   | file | variant |
   | --- | --- |
   | `bc7dcb150790f40ec7a6bd65985e3f0bd4a76edbac7e5352ce7205a5b918898e.txt` | owner |
   | `9cb38dbac23bd99086434e3cb3cd25747ad8a6db3dd664c9fbf11d7f394bd2b0.txt` | reader |
   | `cdd41e787201291fcc22032f523c585523ca750cafb309fc3e119d97bc46f760.txt` | observer |
   | `d0d0babd5eb3ccdcdcbb535ca2f30d48e809ac92057293f10c4436613b95c704.txt` | reader and observer |
   | `1ab7f53848d97610669ee3728bef25d1604e143a2bf0357fee740f2ab96f2fe6.txt` | the drift test's `ADD COLUMN`: set aside |

4. Compare the committed fixtures with the captures. This prints the four
   names above when the census is confirmed:

   ```bash
   cd rust/crates/babylon-persistence/src/fixtures
   for f in current_schema_census current_schema_reader_census \
            current_schema_observer_census current_schema_reader_observer_census; do
     grep -v '^#' "$f.txt" | sha256sum | cut -c1-64
   done
   ls /tmp/babylon-census-statement-claim-lines
   cd -
   ```

   - All four present among the captures: the census is confirmed. Change
     nothing in the fixtures.
   - Any of the four missing: stop and report which rows differ
     (`diff <(grep -v '^#' FIXTURE) CAPTURE`). Against the fixtures of
     `a3b2d6b98` each variant may differ only in the six rows of the table
     under "What the stored layout change moves". If that holds, write each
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
cargo test -p babylon-persistence --test national_opening_books --locked -- --ignored --nocapture
cd ..
```

Expected: the lib suite passes with none failed (936 passed and 85 ignored
in the cloud at this branch), the two layout tests among them
(`current_census_provenance_matches_exact_constructed_sources`,
`the_current_layout_is_the_one_this_file_names`). The national test prints
two `NATIONAL BOOKS` lines with the amounts of "The proof" and passes.

### 3. Live focuses

```bash
BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
BABYLON_POSTGRES_LIVE_FOCUS=money_journal mise run test:rust-postgres
BABYLON_POSTGRES_LIVE_FOCUS=county_debt mise run test:rust-postgres
```

| focus | phases and tests expected to pass |
| --- | --- |
| `reference_integrity` | `reference_integrity` 9 (the fresh install matches the new fixtures); `reference_catalog` 3 (needs h3; the cloud could not run it) |
| `money_journal` | `money_journal` 4; `inspection_copy` 1; `financial_writer_concurrency` 1. These write and read stored site statements of 70 lines and the stored company balance; the cloud did not run this focus whole |
| `county_debt` | 1: the national game created, three periods committed and reopened, each period's journal published. It prints `COUNTY DEBT DB 2: public_debt_repayment, 23 movements, 47041961513698 micros` |

Every phase must report `status=0`. `county_debt` took 835 seconds in the
cloud; its cap is 3,600.

Wider, if wanted, since every stored-game focus installs the new schema:
`runtime`, `reader`, `client`. If one stops at a stored statement, report
its text: that is a reader this change missed.

### 4. See it in the game

```bash
mise run play -- --new --preset national-world
```

After the first period the observer's money map and the business cards of
a Wayne business show values. A machine maker's balance sheet shows
"Advances received on equipment"; a Wayne lender's shows "Public debt
held".

### 5. Static checks

```bash
cd rust
cargo fmt --all -- --check
cargo clippy --workspace --exclude babylon-client --all-targets --locked -- -D warnings -D clippy::cognitive_complexity
cargo clippy -p babylon-client --all-targets --locked -- -D warnings
cargo run -p bsl-lint --locked -- all
cd ..
python3 tools/check_client_interface.py
```

### 6. Close the record

1. In this file: change "(open)" in the title to "(closed)", and add a
   section "Checks on the Director's computer" with the image id the runner
   prints, the PostgreSQL version, the five capture names, and one row for
   each focus with its counts.
2. Commit, with the trailer, and a drift table only if a fixture changed:

   ```bash
   git add reports/statement-claim-lines-ceremony-2026-12-16.md
   git commit   # subject: test(baselines): close the statement claim lines ceremony
                # last lines of the body:
                #   Part of PER-379, PER-393
                #
                #   Baselines: blessed(statement-claim-lines-2026-12-16)
   git push origin claude/statement-claim-lines
   ```

   If step 1 changed a fixture, stage the fixtures and `source.rs` too and
   put a drift table in the body (`build_drift_row` and `build_drift_table`
   of `tools/generate_ceremony_message.py`, called from Python on the staged
   fixture paths). Commit types are conventional only (Commitizen in CI).

## Checks on the Director's computer

Run on 2026-12-15 and 2026-12-16 (local time) in a separate worktree, one
focus at a time, on the pinned runner image `babylon-postgres-runtime:local`
(`sha256:4c3de37865a70b6e93021bd6c3ca874229d4dcaa2fdf18e089ce7efc4f0ae39a`),
PostgreSQL 17.11.

**Two heads.** The census and the national books test ran at `18e6efabf`,
before the computer was restarted. Dev was then merged in at `1098c9a86`.
That merge brings nine files of virtual display tooling (tasks, tools, docs
and one Python test) and no file under `rust/`, `contracts/` or `content/`.
The SQL sources have the digests of the table above, and the marker
computed from them is still `6c969d0c...`, so the census was not taken
again. The lib tests, the live focuses and the static checks ran at
`1098c9a86`.

**The census is confirmed.** The capture run ended as step 1 expects (8
passed, 1 failed: the drift test) and wrote exactly five files, each named by
the SHA-256 of its content:

| capture | variant |
| --- | --- |
| `bc7dcb150790f40ec7a6bd65985e3f0bd4a76edbac7e5352ce7205a5b918898e` | owner |
| `9cb38dbac23bd99086434e3cb3cd25747ad8a6db3dd664c9fbf11d7f394bd2b0` | reader |
| `cdd41e787201291fcc22032f523c585523ca750cafb309fc3e119d97bc46f760` | observer |
| `d0d0babd5eb3ccdcdcbb535ca2f30d48e809ac92057293f10c4436613b95c704` | reader and observer |
| `1ab7f53848d97610669ee3728bef25d1604e143a2bf0357fee740f2ab96f2fe6` | the drift test's `ADD COLUMN`; set aside |

The first four are the digests of the four committed fixtures, so no fixture,
footprint or marker changed here. The capture block was removed and the tree
was clean before any other check ran.

| check | result |
| --- | --- |
| `cargo test -p babylon-persistence --lib --locked` | 936 passed, 0 failed, 85 ignored, at both heads |
| `national_opening_books` | 1 passed; the advances and the public debt held of "The proof" at the opening and after periods 1 and 2; 8,691 sites and 121 companies |
| `reference_integrity` | `reference_integrity` 9; `reference_catalog` 3. All passed. |
| `money_journal` | `money_journal` 4; `inspection_copy` 1; `financial_writer_concurrency` 1. All passed. |
| `county_debt` | 1 passed (1,383 s) |
| static checks of step 5 | all exit 0; `bsl-lint` printed only its report-only warnings |

`county_debt` published the journal of each period, with the counts the cloud
measured:

| period | journal | debt rows in `money_movement_total_v1` | county owes after |
| --- | --- | --- | --- |
| 1 | 488,672 movements | none | 534.04 million |
| 2 | 539,264 movements | `public_debt_repayment`, 23 movements, 47,041,961,513,698 micros | 488.34 million |
| 3 | 548,586 movements | `public_debt_interest`, 23 movements, 1,344,863,813,964 micros; `public_debt_repayment`, 23 movements, 13,022,595,779,899 micros | 475.28 million |

**Not run.**

- The optional focuses `runtime`, `reader` and `client` were skipped. A
  reader of stored statements that only they reach is not checked here.
- Step 4, looking at the new lines in the game, was not done.

**One run that gave no result.** The first capture run reached its
900-second cap waiting for the shared build lane. No test had failed, and it
was run again from the start.
