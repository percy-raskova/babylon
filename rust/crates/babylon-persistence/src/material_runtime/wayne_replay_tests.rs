//! Replay a Wayne playthrough from the player's commands alone, without its database.
//! The world checks, snapshots and expected actions are comparisons, never inputs.
//! Set `BABYLON_PLAYTHROUGH_REPLAY` to the complete JSONL from `wayne_playthrough`
//! with `BABYLON_PLAYTHROUGH_WORLD=on`. Run the ignored test with `--nocapture`.
//! Continuous and interrupted records are valid. Check the expected length
//! and planned pauses separately when qualifying a database restart.

use std::collections::BTreeSet;
use std::env;
use std::fs::File;
use std::io::{BufRead, BufReader};

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_practice_contract::OrganizerCommitment;
use babylon_tick::material_replay::{IdentifiedMaterialTick, MaterialReplaySession};
use babylon_tick::replay_session::ReplayCommitDisposition;
use serde::Deserialize;

use super::wayne_playthrough_tests::{CAMPAIGN, SEED};
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::organizer_runtime::strike_ledger::{self, StrikeLedger};
use crate::organizer_runtime::WorkplaceWalkout;
use babylon_tick::material_world;
use uuid::Uuid;

type Session = MaterialReplaySession<HypergraphStore>;

#[derive(Debug, Deserialize, PartialEq, Eq)]
struct Checkpoint {
    world: [u8; 32],
    register: [u8; 32],
    tail: Option<Vec<u8>>,
    envelope: Option<[u8; 32]>,
    snapshot: [u8; 32],
    pending: Option<OrganizerCommitment>,
    walkouts: Vec<WorkplaceWalkout>,
}

#[derive(Deserialize)]
struct Close {
    receipts_match: bool,
    identity: Vec<u8>,
}

#[derive(Deserialize)]
struct OpeningView {
    pending: bool,
}

#[derive(Deserialize)]
struct RecordedTurn {
    snapshot: OpeningView,
    period: u64,
    resolves: u64,
    commitment: OrganizerCommitment,
    actions: Vec<u8>,
    committed: Committed,
    world_close: Close,
}

#[derive(Deserialize)]
struct Committed {
    tick: u64,
}

#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Row {
    Opening {
        session: String,
        seed: i64,
    },
    Period(Box<RecordedTurn>),
    Pending {
        checkpoint: Box<Checkpoint>,
        commitment: Box<OrganizerCommitment>,
        actions: Vec<u8>,
        expected_tick: Vec<u8>,
    },
    Resume {
        completed: u64,
        checkpoint: Box<Checkpoint>,
    },
    Final {
        checkpoint: Box<Checkpoint>,
    },
}

fn at_checkpoint(live: &Session, checkpoint: &Checkpoint, tail: Option<&[u8]>) {
    assert_eq!(live.material().digest(), checkpoint.register);
    assert_eq!(
        live.current_world_hash().expect("replayed world"),
        checkpoint.world
    );
    assert_eq!(checkpoint.tail.as_deref(), tail);
    assert_eq!(checkpoint.envelope.is_some(), tail.is_some());
}

/// Rebuild the action bytes, then the complete tick identity, before publishing.
fn play(live: &mut Session, row: &RecordedTurn, strikes: &mut StrikeLedger) {
    let period = live.completed_tick();
    assert!(live.horizon().can_advance(period));
    assert_eq!(row.period, period);
    let next = period.checked_add(1).expect("next period");
    assert_eq!(row.commitment.command.expected_period, period);
    assert_eq!((row.resolves, row.committed.tick), (next, next));
    let config = live.material().organizer_config().expect("organizer");
    let state = live.material().organizer_state().expect("player");
    // Read back as the game reads a saved order, which an earlier build may have accepted.
    let admitted =
        babylon_practice_contract::admit_accepted(config, state, &row.commitment.command)
            .expect("admit the recorded choice at the replayed opening");
    assert_eq!(admitted, row.commitment, "turn {next}");
    let actions = babylon_practice_contract::organizer_action_batch(
        config,
        state,
        Some(&admitted),
        live.graph_session().session_identity().clone(),
    )
    .expect("reconstruct the actions");
    assert_eq!(
        actions.canonical_bytes(),
        row.actions.as_slice(),
        "turn {next}"
    );
    let identity = IdentifiedMaterialTick::decode(&row.world_close.identity)
        .expect("a complete stored identity");
    assert!(row.world_close.receipts_match);
    let tick = live
        .prepare_advance_with_organizer(&actions, Some(&admitted))
        .expect("replay the recorded command");
    assert_eq!(tick.identity(), &identity, "turn {next}");
    assert_eq!(
        tick.identity().canonical_bytes(),
        row.world_close.identity.as_slice()
    );
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("receipts from the replayed command");
    strikes.period(live.material(), &receipts.withheld);
    drop(receipts);
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, ()>(ReplayCommitDisposition::Committed)
    })
    .expect("publish the replayed turn");
    assert_eq!(live.completed_tick(), next);
    assert_eq!(
        live.current_world_hash().expect("closed world"),
        identity.result_world_hash()
    );
    assert_eq!(
        strike_ledger::on_the_graph(live),
        strikes.strikes(),
        "all strikes through turn {next}"
    );
    println!("REPLAY turn {next} matched admission, actions, graph, world and receipts");
}

fn replay(mut rows: impl Iterator<Item = Row>) {
    let Some(Row::Opening { session, seed }) = rows.next() else {
        panic!("missing campaign opening")
    };
    assert_eq!(seed, SEED);
    let campaign = CampaignId::from_uuid(Uuid::from_u128(CAMPAIGN));
    let mut live = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from(session.as_str()).expect("session name"),
        ReplaySeed::new(seed),
    )
    .expect("the same opening")
    .into_session()
    .expect("fresh replay");
    let mut nonces = BTreeSet::new();
    let mut strikes = StrikeLedger::default();
    let mut tail: Option<Vec<u8>> = None;
    loop {
        let period = match rows.next().expect("a final checkpoint after the last turn") {
            Row::Period(row) => {
                assert!(
                    !row.snapshot.pending,
                    "a saved order needs its pause and reopen"
                );
                row
            }
            Row::Pending {
                checkpoint,
                commitment,
                actions,
                expected_tick,
            } => {
                at_checkpoint(&live, &checkpoint, tail.as_deref());
                assert_eq!(checkpoint.pending.as_ref(), Some(commitment.as_ref()));
                let Some(Row::Resume {
                    completed,
                    checkpoint: saved,
                }) = rows.next()
                else {
                    panic!("a submitted command must reopen")
                };
                assert_eq!(completed, live.completed_tick());
                assert_eq!(checkpoint, saved);
                let Some(Row::Period(row)) = rows.next() else {
                    panic!("a reopened command must resolve")
                };
                assert!(
                    row.snapshot.pending,
                    "the reopened turn must use the saved order"
                );
                assert_eq!(row.commitment, *commitment);
                assert_eq!(row.actions, actions);
                assert_eq!(row.world_close.identity, expected_tick);
                row
            }
            Row::Final { checkpoint } => {
                assert!(tail.is_some(), "an empty record proves no replay");
                assert!(checkpoint.pending.is_none());
                at_checkpoint(&live, &checkpoint, tail.as_deref());
                while let Some(reopened) = rows.next() {
                    let Row::Resume {
                        completed,
                        checkpoint: saved,
                    } = reopened
                    else {
                        panic!("only a final reopen may follow the last turn")
                    };
                    assert_eq!(live.completed_tick(), completed);
                    assert_eq!(checkpoint, saved);
                    let Some(Row::Final { checkpoint: last }) = rows.next() else {
                        panic!("an incomplete final reopen")
                    };
                    assert_eq!(last, checkpoint);
                }
                return;
            }
            Row::Opening { .. } | Row::Resume { .. } => {
                panic!("unexpected opening inside a campaign")
            }
        };
        assert!(
            nonces.insert(period.commitment.command.nonce),
            "reused command nonce"
        );
        play(&mut live, &period, &mut strikes);
        tail = Some(period.world_close.identity);
    }
}

#[test]
#[ignore = "requires a Wayne record with world checks, one national tick per player command"]
fn recorded_wayne_commands_replay_from_founding() {
    let path = env::var_os("BABYLON_PLAYTHROUGH_REPLAY").expect("path to the Wayne record");
    let reader = BufReader::new(File::open(path).expect("open the Wayne record"));
    replay(reader.lines().enumerate().map(|(index, line)| {
        serde_json::from_str(&line.expect("read one record"))
            .unwrap_or_else(|e| panic!("invalid Wayne record on line {}: {e}", index + 1))
    }));
}
