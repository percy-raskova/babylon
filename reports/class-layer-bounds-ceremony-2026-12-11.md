# Class layer bounds ceremony — 2026-12-11 (closed)

Part of PER-405. Slug `class-layer-bounds-2026-12-11`.

## The ruling

The Director ruled on 2026-12-11 02:30Z: "Raise the 64 MiB bounds in two
contracts and add an exact money lane for memberships, in one baseline
ceremony; ADR342 stays whole." An earlier ruling (2026-12-10 21:36Z) set the
graph ceiling at 128 MiB. The Director also set 1 GiB of memory as the most
the hypergraph may hold.

The Director ruled again on 2026-12-11 08:17Z, on the card "Also raise the
stored-tick limits so the class game can be saved?": "Raise them in the same
ceremony" ("committed_material_tick_v3 graph row batch 128 to 256 MiB (rows
are 188 MB) and the checkpoint section CHECK 64 to 128 MiB; schema checked
live on your computer"). That ruling is the section "The stored-tick bounds"
below. It closes what this record first left open as a third contract.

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
- `3c6720d6` raises the bounds below.
- `b53ed504` stores a membership's money in its own table (see "Stored
  membership money").
- The last commit raises the stored-tick bounds (see "The stored-tick
  bounds").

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

## The stored-tick bounds (ruling of 08:17Z)

| bound | where | before | after | measured (class game, periods 1 to 3) |
| --- | --- | --- | --- | --- |
| committed period's graph row batch | `MAX_COMMITTED_GRAPH_ROW_BATCH_BYTES`; `graph` in `contracts/committed_material_tick_v3.yaml` | 134,217,728 | 268,435,456 | 188,203,122 (806,306 rows) |
| one stored checkpoint section | `checkpoint_section_v1.decoded_length` CHECK in `current_schema.sql`; `MAX_CHECKPOINT_SECTION_BYTES` (new) in `checkpoint_reference.rs`; `section_maximum_bytes` in the contract | 67,108,864 | 134,217,728 | 112,410,455 (section 1, the stable graph state) |
| full checkpoint row family | `MAX_COMMITTED_CHECKPOINT_ROW_BATCH_BYTES` (new); `graph_full_checkpoint` in the contract; a checkpoint row's key and payload in `semantic_codec.rs` | 67,108,864 | 134,217,728 | 122,276,747 (nine rows) |
| six component families together (Derived) | `MAX_COMMITTED_COMPONENT_BODY_BYTES` | 469,762,048 | 671,088,640 | about 316.5 MB |
| complete committed period (Derived) | `MAX_COMMITTED_MATERIAL_TICK_BYTES` | 2,498,088,505 | 2,699,415,097 | 867,512,575 (period 3) |

The full checkpoint row family is a mirror of the section bound: its nine
rows carry the nine sections whole, so a section past 64 MiB cannot be
stored unless its row and its family hold it. The other four families keep
67,108,864 bytes each.

The contract's `maximum_complete_bytes` moves from 2,417,348,153 to
2,618,674,745, the same two additions. It was already 80,740,352 bytes below
the Rust constant before this ceremony: its basis names 947,585,922 receipt
bytes, and Rust has held 1,028,326,274 since the wear receipt ceremony of
2026-12-03. That difference is not part of the ruling and is left as found.

### Every bound on the way to a stored period

`the_class_game_prepares_its_first_periods_for_storage` founds the class
game, closes three periods and prepares each for storage as
`advance_and_commit` does before it opens the database: the full checkpoint,
the stored section references, the six row families and the complete
envelope. Measured on each of the three periods (the graph does not grow):

| what is stored | bound | class game | room |
| --- | --- | --- | --- |
| graph rows (family 1) | 268,435,456 bytes | 188,203,122 | 80,232,334 |
| graph and H3 state rows (family 2) | 67,108,864 bytes | 605,456 | |
| event rows (family 3) | 67,108,864 bytes | 5,319,924 | |
| choice receipt rows (family 4) | 67,108,864 bytes | 83,875 | |
| full checkpoint rows (family 5) | 134,217,728 bytes | 122,276,747 | 11,940,981 |
| rows of all families | 1,048,576 rows | 818,280 | 230,296 |
| checkpoint section 1, stable graph state | 134,217,728 bytes | 112,410,455 | 21,807,273 |
| checkpoint section 3, resolver manifest | 134,217,728 bytes | 9,074,634 | |
| checkpoint section 9, semantic state | 134,217,728 bytes | 788,713 | |
| checkpoint sections 2 and 4 to 8 | 134,217,728 bytes | 113; 1,775; 17; 8; 64; 32 | |
| material register (canonical) | 1,000,000,000 bytes | 131,710,460 (period 2) | |
| material receipts (canonical) | 1,028,326,274 bytes | 420,150,307 (period 3) | |
| complete envelope | 2,699,415,097 bytes | 867,512,575 (period 3) | |
| graph nodes; node attribute rows (`graph_node_manifest_v1`) | 262,144; 524,288 | within, as the stable graph state encodes under the same limits | |

No bound refuses in memory after the raise. No further limit needs to be
raised for the class game's first three periods.

Two things to know, neither raised here:

1. **The full checkpoint family is the tightest bound.** It holds the graph
   section plus 9.9 MB of other sections, so it refuses when the stable graph
   state passes about 124.3 MB, before the graph reaches its own 128 MiB
   bound. The class game has 11.9 MB of room there and 230,296 rows of room
   under the 1,048,576-row limit. A larger class layer meets these two first.
2. **Three bounds are checked only by PostgreSQL** and are not measured here:
   the stored (packed) register, receipt and lookup columns of
   `material_tick_v3` (1,003,922,634; 1,028,328,628; 1,003,907,274 bytes).
   Their canonical sources are 13% and 41% of those bounds. The live run
   prints the stored sizes.

### Checks of this commit

- RED before the raise: `the_class_game_founds` failed on the graph batch
  (`BatchBytes`, limit 134,217,728), and the period test failed where the
  full checkpoint is captured (`SemanticCodec`: the 64 MiB row).
- GREEN after: see "Checks" at the end.

| file | status | rows (old→new) | changed cells | max \|Δ\| |
| --- | --- | --- | --- | --- |
| contracts/committed_material_tick_v3.yaml | modified | n/a | 721 | n/a |

The changed-cell count is positional: two inserted lines shift every later
line. By content the contract changes four lines and gains two.

ADR269 gains a second amendment dated 2026-12-11 that cites the ruling of
08:17Z.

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

The schema marker moved from `b7ea01e5...ddb9` to `2f1ee91f...6c43` with
that commit. The checkpoint section CHECK moves it again, to
`16d8d8ba760695a9dccc557a3d0daaffcbe0c178cce4498abbfed8fd68b94647`. No
database was installed with `2f1ee91f...`, so the one predecessor to admit is
`b7ea01e5...`.

## The live half (run 2026-12-11 on the Director's computer)

Run in a worktree on the dev SSD, PostgreSQL 17.11 in the pinned runner image,
every focus through `BABYLON_POSTGRES_LIVE_FOCUS=<focus> mise run test:rust-postgres`.

### The census

The capture run (`reference_integrity`, capture block in, never committed) wrote
five files to `/tmp/babylon-census`, not four. The fifth is the catalog of
`live_current_identity_shape_owner_and_privilege_drift_refuse_before_writes`
after its deliberate `ALTER TABLE babylon_meta.current_schema ADD COLUMN extra
text`: with the capture's early return that alteration was admitted, so that
test failed while the capture was in, and its capture differs from the owner
census in that one row and in the four rows below. It was set aside. The four
role variants were the other four files:

| fixture | rows | differs from the old fixture in |
| --- | --- | --- |
| `current_schema_census.txt` (owner) | 256 | the four rows below, no others |
| `current_schema_reader_census.txt` | 256 | the four rows below, no others |
| `current_schema_observer_census.txt` | 256 | the four rows below, no others |
| `current_schema_reader_observer_census.txt` | 256 | the four rows below, no others |

- added: `relation|babylon_state|graph_hyperedge_member_currency_v1`,
  `view|public|v_observer_graph_hyperedge_member_currency_v1`;
- changed: `relation|babylon_state|checkpoint_section_v1`,
  `relation|babylon_state|graph_hyperedge_member_v1`.

No `tick_commit` or `campaign` row changed. The `#` lines carry the new
SHA256 of `current_schema.sql` (`290adbac...8b`), `current_views.sql`
(`74207724...44`), `reader.rs` (`02b428d6...5d`), `observer_reader.rs`
(`c1a312f0...b0`) and `observer_tick_components.rs` (`ff0dba6c...4d`);
`current_archive.sql`, `postgres_catalog.sql` and `postgres_catalog.rs` are
unchanged.

The four footprints of the new layout (`CURRENT_FOOTPRINTS`, fixture order):
`6836bda5dcc1f60ed591e5d831a46bd237591ab39ff9b72ad62acb59fbc70e4b`,
`1dfae6f446e189b7db255e7de7f24503ad8ad561fc5929fe1e0b22de8ad12b38`,
`7c6197eb3384af731ac7ee20c378156c2b53e5d9132a40dd68aef175dead91ae`,
`a125c185d970a04d25f895a183a256d5bbe4900d5b354ef604fe880208ea9db7`.
`CURRENT_MARKER` is `16d8d8ba...4647`; `b7ea01e5...ddb9` is the eighth
admitted predecessor.

### The focuses

| focus | phases | result |
| --- | --- | --- |
| `reference_integrity` | current schema live; reference catalog | 9 passed; 3 passed |
| `money_journal` | money journal; inspection copy; financial writer concurrency | 3 passed; 1 passed (the new `b7ea01e5` predecessor copy first); 1 passed |
| `runtime` | runtime; event storage; territory storage; material writer bounds; material open | 7; 3; 2; 1; 5 passed |
| `territory` | territory storage; commit recovery; exact rows; full observer | 2; 1; 1; 1 passed |
| `class_graph` | the three class graph tests | 3 passed (1,038 s) |

`reference_integrity` and `territory` ran on `91b0c926`; `class_graph`,
`money_journal` and `runtime` ran again on `b9f8ae9b` after two repairs the
class game found:

1. On `91b0c926` the three-period test was refused at the first read with
   `ScenarioMismatch`: the catalog's decode check forced `strike: None`, so a
   campaign that weighs the pay fight refused its own bytes. Repaired in
   `8fb9379a`.
2. On `8fb9379a` the three periods were stored and read, and the reopen at
   period 3 was refused with `Register(Wire)`: the organizer evidence decoder
   refused City PD frames tagged 2 or 3. Repaired in `b9f8ae9b`.

Neither repair changes the schema; the census stands.

### The class game in the database

`the_class_game_keeps_three_periods_and_reads_wayne_from_each` founds the
`national-world-classes` game, commits periods 1 to 3 with
`advance_and_commit`, reads Wayne (26163) from each as the full observer and
reopens the campaign at period 3. No stored bound refused. Wayne's class
persons, as read (9 households each period; a temporary print, not
committed):

| class | period 1 | period 2 | period 3 |
| --- | --- | --- | --- |
| Proletariat | 765,478 | 749,512 | 645,293 |
| Labour aristocracy | 0 | 7,654 | 7,849 |
| Labour reserve | 63,360 | 71,672 | 175,696 |
| Lumpen | 178,450 | 177,586 | 176,499 |
| Ownership | 0 (2 households) | 0 (2 households) | 0 (2 households) |
| Public revenue | 0 (7 households) | 0 (7 households) | 0 (7 households) |

## How the live half was run

The container that wrote this record had PostgreSQL 16.15 and no Docker daemon,
so the steps below ran on the Director's computer (results above). Until they
were done, two offline tests failed by design, as they did after `e458015ae`: `current_census_provenance_matches_exact_constructed_sources`
and `the_current_layout_is_the_one_this_file_names`.

The way is that of the event store ceremony
(`reports/event-store-tables-schema-ceremony-2026-12-10.md`, commit
`e01e6ff2`). No census row is written by hand.

### 0. Prepare

```bash
git fetch origin claude/project-thread-7fs0g0
git worktree add ../babylon-class-limits FETCH_HEAD
cd ../babylon-class-limits
git switch -c class-layer-limits   # or check the branch out, if it exists
mise install --locked && mise run install
docker info >/dev/null             # the runner needs a Docker daemon
```

Every live command below is `mise run test:rust-postgres`
(`tools/run_rust_postgres.sh`) with `BABYLON_POSTGRES_LIVE_FOCUS` set. The
runner builds the pinned image, starts its own container on an anonymous
volume with a random canary, and removes it. Run one focus at a time.

### 1. Take the census of the four role variants

1. Put a temporary capture into `verify_current_census_timed` in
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
       std::fs::create_dir_all("/tmp/babylon-census").expect("the capture directory");
       std::fs::write(format!("/tmp/babylon-census/{name}.txt"), text).expect("the capture");
       return Ok(());
   }
   ```

   (Import `babylon_kernel::content_digest` there if the file does not hold
   it outside its tests.) The early `return Ok(())` lets the install go on
   past the census check, which still holds the old fixtures.
2. Run the fresh-install test, which installs the schema and provisions the
   reader and observer roles:

   ```bash
   rm -rf /tmp/babylon-census
   BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
   ```

   The test is
   `current_schema::live_tests::live_fresh_install_is_atomic_idempotent_and_all_current_role_configs_are_admitted`.
   Other tests of the focus may fail while the capture is in; only the
   captures matter.
3. `/tmp/babylon-census` must hold exactly four files (the name is the
   SHA256 of the content, so equal censuses fall together). More or fewer:
   stop.
4. Match each capture to one old fixture in
   `rust/crates/babylon-persistence/src/fixtures/`
   (`current_schema_census.txt` owner, `current_schema_reader_census.txt`,
   `current_schema_observer_census.txt`,
   `current_schema_reader_observer_census.txt`): for each capture,
   `diff <(grep -v '^#' FIXTURE) CAPTURE | grep -c '^[<>]'` is smallest for
   its variant. Each capture must differ from its fixture in these rows and
   no others:
   - added: `relation|babylon_state|graph_hyperedge_member_currency_v1` and
     `view|public|v_observer_graph_hyperedge_member_currency_v1`;
   - changed: `relation|babylon_state|checkpoint_section_v1` (the CHECK) and
     `relation|babylon_state|graph_hyperedge_member_v1` (the table the new
     foreign key references). A changed `tick_commit` or `campaign` row is
     not expected.

   Any other difference: stop and report it; do not edit a row.
5. Write each new fixture as the ten `#` lines of the old one followed by its
   capture. In the `#` lines replace the SHA256 of every source that changed,
   taken with `sha256sum`: `migrations/current_schema.sql`
   (`290adbacc8a50ad2f1bb11ca71d46bb6e66253300f138420db69421c0ebbfe8b` at
   this commit), `migrations/current_views.sql` (`74207724...6944`),
   `src/reader.rs`, `src/observer_reader.rs` and
   `src/observer_tick_components.rs`. `current_archive.sql`,
   `postgres_catalog.sql` and `postgres_catalog.rs` did not change. The two
   `fresh_schema_census*.txt` fixtures do not change.
6. Remove the capture: `git checkout rust/crates/babylon-persistence/src/current_schema.rs`.
7. `cd rust && cargo test -p babylon-persistence --lib --locked -- current_census`
   must pass (`current_census_provenance_matches_exact_constructed_sources`,
   `current_census_configurations_pin_every_object_and_only_role_grants_differ`).

### 2. Admit the old layout and name the new one

All in `rust/crates/babylon-persistence/src/inspection_copy/source.rs`, in
the order its comment on `CURRENT_MARKER` gives:

1. Add an eighth entry to `SOURCES` (`[SourceSchema; 8]`) with the values the
   constants hold now, commented `b53ed504^, 254 catalog objects: the layout
   before membership money and the 128 MiB checkpoint section`:
   marker `b7ea01e5ed0d203c1d686cee4ede541077325dd628bf59d4b0995c97c45addb9`,
   footprints `52d9c916c52a6ae2454240531f3f39398847f9d569e1ca9072f2d2953d2e0299`,
   `e622ff0b93b89ac657f91cc603572e09d753942f108934a83b194da790be08b0`,
   `7893dc099e92c5f35c7205644ba52db315e2d72468a751dfcf37fd9124397dfd`,
   `e9c24a4dfb4f7cec2d3b5cd39040575ea80abc805c2e102c1cb229c236d5c119`.
2. Repair `carries`. It says a layout lacks the causal event tables when its
   marker is in `SOURCES`; `b7ea01e5...` is now in `SOURCES` and does hold
   them. Make the causal event test exclude `BEFORE_MEMBER_MONEY`
   (`... && marker != BEFORE_MEMBER_MONEY`). The `MEMBER_MONEY` branch may
   then be `!SOURCES.iter().any(|source| source.marker == marker)` alone.
3. Unit tests in the same file: `WITHOUT_MEMBER_VALUES.len()` equals
   `SOURCES.len() - 3`; `no_admitted_predecessor_carries_the_causal_event_tables`
   becomes "no predecessor but the last"; keep
   `only_the_layout_of_membership_money_carries_its_table`.
4. Set `CURRENT_MARKER` to
   `16d8d8ba760695a9dccc557a3d0daaffcbe0c178cce4498abbfed8fd68b94647`. Run
   `cargo test -p babylon-persistence --lib --locked -- inspection_copy::source`:
   `the_current_layout_is_the_one_this_file_names` prints the four footprints
   of the new fixtures as the left side of its second assertion. Set
   `CURRENT_FOOTPRINTS` to them, in fixture order. The run must then pass,
   `the_current_layout_is_not_its_own_predecessor` included.

### 3. The live predecessor test

In `rust/crates/babylon-persistence/tests/observer_material_live/inspection_copy.rs`
add `check_predecessor_membership_money`, shaped as
`check_predecessor_event_store_tables` is, and call it first in
`predecessor_inspection_copies_only_the_named_campaign_without_adopting_its_database`
(before `check_predecessor_event_store_tables`; each step goes one layout
further back). In the private source it runs:

```sql
DROP VIEW public.v_observer_graph_hyperedge_member_currency_v1;
DROP TABLE babylon_state.graph_hyperedge_member_currency_v1;
ALTER TABLE babylon_state.checkpoint_section_v1
  DROP CONSTRAINT checkpoint_section_v1_decoded_length_check,
  ADD CONSTRAINT checkpoint_section_v1_decoded_length_check
    CHECK (decoded_length BETWEEN 0 AND 67108864);
```

then sets `babylon_meta.current_schema.schema_sha256` to `b7ea01e5...`,
copies the campaign, and asserts `report.source_schema == marker`, two
committed periods and unchanged markers. (`check_predecessor_wear_receipt_bound`
restores a bound the same way.) If the copy refuses with `SourceSchema`, the
restored catalog does not have the old footprint: read the constraint's name
with `\d babylon_state.checkpoint_section_v1` and compare the census; do not
loosen the admission.

Run it with the focus the comment in `source.rs` names:

```bash
BABYLON_POSTGRES_LIVE_FOCUS=money_journal mise run test:rust-postgres
```

Its `inspection_copy` phase runs `inspection_copy::` of
`observer_material_live`. Pass: the `money_journal`, `inspection_copy` and
`financial_writer_concurrency` phases report `status=0`.

### 4. The schema and the stored membership rows

```bash
BABYLON_POSTGRES_LIVE_FOCUS=reference_integrity mise run test:rust-postgres
BABYLON_POSTGRES_LIVE_FOCUS=runtime mise run test:rust-postgres
BABYLON_POSTGRES_LIVE_FOCUS=territory mise run test:rust-postgres
```

`reference_integrity` runs `current_schema::live_tests::` (the fresh install
now matches the new fixtures) and `--test reference_integrity`. `runtime`
runs `runtime::live_tests::live_`, among them
`live_membership_values::stored_membership_rows_read_back_inside_one_transaction`.
`territory` runs the two `tick_components::` tests, which count the
observer's component views (the money view is one of them).

### 5. The class graph focus, with the class game in a database

```bash
BABYLON_POSTGRES_LIVE_FOCUS=class_graph mise run test:rust-postgres
```

This runs the three ignored tests of
`tests/observer_material_live/class_graph.rs`, one after another, with a
3,600-second limit:

- `a_campaign_without_the_class_hypergraph_refuses_the_county_reading`;
- `the_country_with_classes_reads_wayne_as_its_committed_graph_holds_it`
  (the ten-trade country, one period);
- `the_class_game_keeps_three_periods_and_reads_wayne_from_each` (new in this
  commit): it founds the class game (`national_class_game_catalog_input`,
  the `national-world-classes` preset's game) in an owned database, commits
  periods 1 to 3 with `advance_and_commit`, reads Wayne (26163) from each
  through `ObserverEconomyReader::county_class_graph_for_frame` as the full
  observer, compares each reading with the session's own graph, and reopens
  the campaign at period 3. It prints one `CLASS GAME DB` line a period.

Pass: `test result: ok. 3 passed` and `phase=class_graph ... status=0`.
In memory the game founds in about a minute and closes a period in under a
minute; the database adds the writes of 806,306 graph rows a period.

A refusal here names what is left. `CampaignConflict` from
`advance_and_commit` on period 1 would be a bound of the stored period;
a PostgreSQL error naming a `material_tick_v3_..._check` constraint would be
one of the three packed columns ("Every bound on the way to a stored
period", point 2). Report it; do not raise a bound.

To watch the game in the client instead, `mise run play -- --preset
national-world-classes` founds the same game against `BABYLON_RUNTIME_DSN`.

### 6. Close

1. `cd rust && cargo fmt --all -- --check`
2. `cd rust && cargo test -p babylon-persistence --locked` (no failure
   left; the two by-design failures are gone).
3. `cd rust && cargo clippy -p babylon-persistence --all-targets --locked -- -D warnings -D clippy::cognitive_complexity`
4. `cd rust && cargo run -p bsl-lint --locked -- google-rust-style` (0 `E-`).
5. Stage the four fixtures, `source.rs`, `inspection_copy.rs` and this
   record (set its title to closed and add the census section: PostgreSQL
   version, rows per variant, the rows added and changed, the four
   footprints). Build the drift table with
   `tools/generate_ceremony_message.py` (`build_drift_row` on each staged
   fixture, then `build_ceremony_message` with slug
   `class-layer-bounds-2026-12-11`), and commit with the trailer
   `Baselines: blessed(class-layer-bounds-2026-12-11)`.

## Checks

Of the bounds commit (`3c6720d6`):

- RED before the raise: `the_class_game_founds` failed (limit 67,108,864),
  the codec test did not compile (no `MAX_FOUNDATION_GRAPH_BYTES`), and
  `every_shared_refusal_is_executed` failed on the contract bound.
- GREEN after: `cargo test -p babylon-tick --test tick_content_hash_contract`
  (11 passed); `cargo test -p babylon-persistence --lib -- foundation
  the_class_game_founds` (27 passed).

Of the stored-tick bounds commit, in this container:

| check | result |
| --- | --- |
| `cargo test -p babylon-persistence --lib --locked` | 880 passed, 2 failed (the two by-design failures above), 82 ignored |
| `the_class_game_founds`, `the_class_game_prepares_its_first_periods_for_storage` | 2 passed (163 s) |
| `the_national_game_captures_todays_bytes` | passed; the shipped bytes are unchanged |
| `committed_tick_envelope::tests`, `material_envelope` tests, `a_section_holds_128_mib_in_the_schema_the_reference_and_the_row` | passed |
| `--test persistence_semantic_vectors`; `--test runtime_foundation_checkpoint_contract` | 4 passed; 8 passed |
| `--test national_class_reading`: `the_shipped_world_keeps_its_first_period_with_the_setting_off`, `the_game_reads_its_relations_into_the_class_hypergraph` | 2 passed (153 s); the shipped first-period world hash is unchanged |
| `cargo test -p babylon-tick --test tick_content_hash_contract` | 11 passed |
| `cargo fmt --all -- --check` | clean |
| `cargo clippy -p babylon-persistence --all-targets --locked -- -D warnings -D clippy::cognitive_complexity` | clean |
| `cargo run -p bsl-lint --locked -- google-rust-style` | 0 `E-` (existing `W-SENTINEL` warnings only) |

Not run here: every ignored live test, the new
`the_class_game_keeps_three_periods_and_reads_wayne_from_each` among them (it
compiles under clippy's `--all-targets`). The whole
`cargo test -p babylon-persistence` was not linked here: its integration
binaries do not fit this container's disk.

Of the closing commit (live half), on `b9f8ae9b` with the four fixtures,
`source.rs` and the live predecessor test:

| check | result |
| --- | --- |
| `cargo fmt --all -- --check` | clean |
| `cargo test -p babylon-persistence --lib --locked` | 884 passed, 0 failed, 82 ignored (the two by-design failures are gone) |
| `cargo test -p babylon-persistence --lib --locked -- current_census`; `-- inspection_copy::source` | 2 passed; 7 passed |
| `cargo clippy -p babylon-persistence --all-targets --locked -- -D warnings -D clippy::cognitive_complexity` | clean |
| `cargo run -p bsl-lint --locked -- google-rust-style` | 0 `E-` (existing `W-SENTINEL` warnings only) |
| live focuses | see "The focuses" above |
