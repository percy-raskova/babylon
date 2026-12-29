//! Replay a Wayne playthrough from the player's commands alone, without its database.
//! The world checks, snapshots, strikes and expected actions are comparisons, never inputs.
//! Set `BABYLON_PLAYTHROUGH_REPLAY` to the complete JSONL from `wayne_playthrough`
//! with `BABYLON_PLAYTHROUGH_WORLD=on`. Run the ignored test with `--nocapture`.
//! Continuous and interrupted records are valid, with an order waiting at the save or none. Check the expected length
//! and planned pauses separately when qualifying a database restart.

use std::collections::BTreeSet;
use std::env;
use std::fmt::Debug;
use std::fs::File;
use std::io::{BufRead, BufReader};

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_practice_contract::OrganizerCommitment;
use babylon_tick::material_replay::{IdentifiedMaterialTick, MaterialReplaySession};
use babylon_tick::replay_session::ReplayCommitDisposition;
use babylon_tick::strike_reading::{StrikeEnd, Walkout};
use serde::Deserialize;
use serde_json::{json, Value};

use super::wayne_playthrough_tests::{CAMPAIGN, SEED};
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::organizer_runtime::strike_ledger::{self, StrikeLedger, StrikeRow, ToldStrike};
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
    strikes: Option<RecordedStrikes>,
}

impl Close {
    fn told(&self) -> Option<&[StrikeRow]> {
        self.strikes
            .as_ref()
            .map(|record| record.strikes.as_slice())
    }
}

#[derive(Deserialize)]
struct OpeningView {
    pending: bool,
    walkouts: Option<Vec<WorkplaceWalkout>>,
}

#[derive(Deserialize)]
struct RecordedStrikes {
    strikes: Vec<StrikeRow>,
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

/// The record must tell of the same strikes as the replayed game. One that leaves them out fits only a game with none.
fn same_strikes<T: PartialEq + Debug>(
    recorded: Option<&[T]>,
    replayed: &[T],
    when: &str,
) -> Result<(), String> {
    match recorded {
        Some(recorded) if recorded == replayed => Ok(()),
        Some(recorded) => Err(format!(
            "{when}, the record tells of {recorded:?} and the replay of {replayed:?}"
        )),
        None if replayed.is_empty() => Ok(()),
        None => Err(format!("{when}, the record leaves out {replayed:?}")),
    }
}

fn at_checkpoint(live: &Session, checkpoint: &Checkpoint, tail: Option<&[u8]>) {
    same_strikes(
        Some(&checkpoint.walkouts),
        &strike_ledger::reported(live),
        "at the save",
    )
    .unwrap_or_else(|difference| panic!("{difference}"));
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
    same_strikes(
        row.snapshot.walkouts.as_deref(),
        &strike_ledger::reported(live),
        &format!("before turn {next}"),
    )
    .unwrap_or_else(|difference| panic!("{difference}"));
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
    let told = strike_ledger::on_the_graph(live);
    assert_eq!(told, strikes.strikes(), "all strikes through turn {next}");
    same_strikes(
        row.world_close.told(),
        &strike_ledger::rows(&told),
        &format!("after turn {next}"),
    )
    .unwrap_or_else(|difference| panic!("{difference}"));
    if let Some(last) = told.iter().max_by_key(|strike| strike.began) {
        println!(
            "REPLAY turn {next} matched {} strikes, the last from turn {} for {} turns, {}",
            told.len(),
            last.began,
            last.turns,
            last.end
        );
    }
    println!("REPLAY turn {next} matched admission, actions, graph, world and receipts");
}

/// The game as the record's opening founds it.
fn founded(session: &str, seed: i64) -> Session {
    assert_eq!(seed, SEED);
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(CAMPAIGN)),
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from(session).expect("session name"),
        ReplaySeed::new(seed),
    )
    .expect("the same opening")
    .into_session()
    .expect("fresh replay")
}

fn replay(mut rows: impl Iterator<Item = Row>) {
    let Some(Row::Opening { session, seed }) = rows.next() else {
        panic!("missing campaign opening")
    };
    let mut live = founded(&session, seed);
    let mut nonces = BTreeSet::new();
    let mut strikes = StrikeLedger::default();
    let mut tail: Option<Vec<u8>> = None;
    // The save the player reopened with no order waiting, until the game goes on from it. A player may close it again,
    // play on, or set an order and quit.
    let mut reopened: Option<Box<Checkpoint>> = None;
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
                if let Some(saved) = &reopened {
                    assert_eq!(checkpoint.envelope, saved.envelope, "an order is no turn");
                }
                let Some(Row::Resume {
                    completed,
                    checkpoint: saved,
                }) = rows.next()
                else {
                    panic!("a submitted command must reopen")
                };
                assert_eq!(completed, live.completed_tick());
                assert_eq!(checkpoint, saved);
                println!(
                    "REPLAY the save of turn {completed} reopened as it was, its order waiting"
                );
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
                if let Some(saved) = &reopened {
                    assert_eq!(&checkpoint, saved, "a save reopened and closed");
                }
                let Some(row) = rows.next() else { return };
                let Row::Resume {
                    completed,
                    checkpoint: saved,
                } = row
                else {
                    panic!("only a reopen may follow a save")
                };
                assert_eq!(live.completed_tick(), completed);
                assert_eq!(checkpoint, saved, "the save of turn {completed}");
                println!("REPLAY the save of turn {completed} reopened as it was");
                reopened = Some(saved);
                continue;
            }
            // The game stopped with no save of its own, as a killed one does, and reopened at its last turn.
            Row::Resume {
                completed,
                checkpoint,
            } => {
                assert!(tail.is_some(), "a turn must close before a game reopens");
                assert_eq!(live.completed_tick(), completed);
                assert!(
                    checkpoint.pending.is_none(),
                    "a saved order needs its pause and reopen"
                );
                at_checkpoint(&live, &checkpoint, tail.as_deref());
                println!("REPLAY the last turn, {completed}, reopened as it was");
                reopened = Some(checkpoint);
                continue;
            }
            Row::Opening { .. } => panic!("unexpected opening inside a campaign"),
        };
        assert!(
            nonces.insert(period.commitment.command.nonce),
            "reused command nonce"
        );
        play(&mut live, &period, &mut strikes);
        tail = Some(period.world_close.identity);
        reopened = None;
    }
}

/// A turn whose record tells of `strikes` and of the last walkout, as the playthrough writes them.
fn turn_with(strikes: &[ToldStrike], walkouts: &[WorkplaceWalkout]) -> Value {
    json!({
        "snapshot": {"pending": false, "walkouts": walkouts},
        "world_close": {
            "receipts_match": true,
            "identity": [],
            "strikes": {"as_the_books_tell": true, "strikes": strike_ledger::rows(strikes)},
        },
    })
}

#[test]
fn a_record_whose_walkout_was_changed_does_not_match() {
    let strikes = [ToldStrike {
        site: [1; 32],
        began: 10,
        turns: 2,
        end: "WON",
        parts: [([2; 32], (640, 2)), ([3; 32], (160, 1))].into(),
    }];
    let walkouts = [WorkplaceWalkout {
        workplace: None,
        walkout: Walkout {
            began: 10,
            turns: 2,
            hours: 800,
            end: StrikeEnd::Won,
        },
    }];
    let read = |turn: &Value| -> Result<(), String> {
        let view: OpeningView =
            serde_json::from_value(turn["snapshot"].clone()).expect("the recorded view");
        let close: Close =
            serde_json::from_value(turn["world_close"].clone()).expect("the recorded close");
        same_strikes(view.walkouts.as_deref(), &walkouts, "before the turn")?;
        same_strikes(
            close.told(),
            &strike_ledger::rows(&strikes),
            "after the turn",
        )
    };
    let record = turn_with(&strikes, &walkouts);
    assert_eq!(read(&record), Ok(()));
    for (field, changed) in [
        ("/world_close/strikes/strikes/0/site/0", json!(9)),
        ("/world_close/strikes/strikes/0/began", json!(11)),
        ("/world_close/strikes/strikes/0/turns", json!(3)),
        ("/world_close/strikes/strikes/0/end", json!("WENT_BACK")),
        ("/world_close/strikes/strikes/0/hours", json!(799)),
        (
            "/world_close/strikes/strikes/0/groups/0/household/0",
            json!(9),
        ),
        ("/world_close/strikes/strikes/0/groups/0/hours", json!(639)),
        ("/world_close/strikes/strikes/0/groups/1/periods", json!(2)),
        ("/world_close/strikes/strikes", json!([])),
        ("/world_close/strikes", Value::Null),
        ("/snapshot/walkouts/0/walkout/began", json!(11)),
        ("/snapshot/walkouts/0/walkout/turns", json!(3)),
        ("/snapshot/walkouts/0/walkout/hours", json!(799)),
        (
            "/snapshot/walkouts/0/walkout/end",
            json!(StrikeEnd::WentBack),
        ),
        ("/snapshot/walkouts", json!([])),
        ("/snapshot/walkouts", Value::Null),
    ] {
        let mut turn = record.clone();
        *turn.pointer_mut(field).expect(field) = changed;
        assert!(read(&turn).is_err(), "{field} was changed");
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
