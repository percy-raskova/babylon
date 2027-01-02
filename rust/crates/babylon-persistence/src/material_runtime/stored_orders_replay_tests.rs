//! Replay a stored campaign from its orders alone: found it again from its seed, resolve the orders the player gave
//! in the window, and compare every turn with the one the game committed.
//!
//! `BABYLON_RUNTIME_DSN` names the database, and `BABYLON_REPLAY_CAMPAIGN` the campaign's id. The test reads the
//! campaign's rows once and then plays in memory. A campaign with mods is refused at its
//! foundation, because the mods folder is not part of the orders.
use std::env;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_practice_contract::{CityPdRecordedOdds, OrganizerCommitment};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::replay_session::ReplayCommitDisposition;
use postgres::{Client, NoTls};
use uuid::Uuid;

use super::material_storage::OpeningRegister;
use super::{runtime, MaterialComponentIdentity, MaterialReadAuthority, StoredTickReadSource};
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::organizer_runtime::{self, CapturedOrganizerCommand};

/// One committed turn as the database holds it.
struct StoredTurn {
    /// The odds a decision model gave City PD for the turn. The game asks a model once, before the turn, and keeps
    /// what City PD rolled on (ADR329): an input of the turn like our order, and nothing the turn works out.
    odds: Option<CityPdRecordedOdds>,
    order: Option<OrganizerCommitment>,
    actions: Vec<u8>,
    identity: Vec<u8>,
}

struct Stored {
    session: String,
    seed: i64,
    foundation: Vec<u8>,
    turns: Vec<StoredTurn>,
}

fn read(client: &mut Client, campaign: CampaignId) -> Stored {
    let opening = client
        .query_one(
            "SELECT c.replay_session_id, c.rng_seed, f.foundation_sha256
             FROM babylon_state.campaign c
             JOIN babylon_state.material_campaign_foundation_v3 f USING (campaign_id)
             WHERE c.campaign_id=$1",
            &[campaign.as_uuid()],
        )
        .expect("the stored campaign");
    let rows = client
        .query(
            "SELECT t.resolve_tick, a.exact_action_batch_bytes, m.identity_bytes
             FROM babylon_state.tick_commit t
             JOIN babylon_state.tick_action_batch_v1 a USING (campaign_id, resolve_tick)
             JOIN babylon_state.material_tick_v3 m USING (campaign_id, resolve_tick)
             WHERE t.campaign_id=$1 ORDER BY t.resolve_tick",
            &[campaign.as_uuid()],
        )
        .expect("the committed turns");
    let turns = rows
        .iter()
        .zip(1_u64..)
        .map(|(row, turn)| {
            assert_eq!(
                u64::try_from(row.get::<_, i64>(0)),
                Ok(turn),
                "a turn is missing"
            );
            let order = organizer_runtime::capture_pending(client, campaign, turn)
                .and_then(CapturedOrganizerCommand::admit)
                .expect("the order of the turn");
            if let Some((_, consumed)) = &order {
                assert_eq!(*consumed, i64::try_from(turn).ok(), "turn {turn}");
            }
            StoredTurn {
                odds: None,
                order: order.map(|(order, _)| order),
                actions: row.get(1),
                identity: row.get(2),
            }
        })
        .collect();
    Stored {
        session: opening.get(0),
        seed: opening.get(1),
        foundation: opening.get(2),
        turns,
    }
}

/// The odds City PD rolled on in `turn`, out of the decision the save keeps for it.
fn recorded_odds(
    client: &mut Client,
    campaign: CampaignId,
    turn: u64,
    authority: MaterialReadAuthority<'_, '_>,
) -> Option<CityPdRecordedOdds> {
    let stored = runtime::read_stored_material_tick_rows(
        client,
        StoredTickReadSource::Runtime,
        campaign,
        turn,
        authority,
    )
    .expect("the stored turn");
    let decision = stored.register.city_pd()?.state.last_decision.as_ref()?;
    let roll = decision.roll.as_ref()?;
    Some(CityPdRecordedOdds {
        actor_id: decision.actor_id,
        source_period: roll.source_period,
        record_sha256: roll.record_sha256,
        acts: roll.acts.clone(),
    })
}

fn play(live: &mut MaterialReplaySession<HypergraphStore>, stored: &StoredTurn) {
    let next = live.completed_tick() + 1;
    let config = live.material().organizer_config().expect("organizer");
    let state = live.material().organizer_state().expect("player");
    if let Some(order) = &stored.order {
        let admitted = babylon_practice_contract::admit_organizer(config, state, &order.command)
            .expect("the replayed turn opens the same choice");
        assert_eq!(&admitted, order, "turn {next}");
    }
    let actions = babylon_practice_contract::organizer_action_batch(
        config,
        state,
        stored.order.as_ref(),
        live.graph_session().session_identity().clone(),
    )
    .expect("the turn's actions");
    assert_eq!(actions.canonical_bytes(), stored.actions, "turn {next}");
    let tick = live
        .prepare_advance_with_recorded_odds(
            &actions,
            stored.order.as_ref(),
            None,
            stored.odds.as_ref(),
        )
        .expect("the turn resolves");
    assert_eq!(
        tick.identity().canonical_bytes(),
        stored.identity.as_slice(),
        "turn {next}"
    );
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, ()>(ReplayCommitDisposition::Committed)
    })
    .expect("the turn publishes");
}

#[test]
#[ignore = "needs BABYLON_RUNTIME_DSN and the BABYLON_REPLAY_CAMPAIGN stored there"]
fn a_stored_campaign_replays_from_its_seed_and_orders() {
    let id: Uuid = env::var("BABYLON_REPLAY_CAMPAIGN")
        .expect("a campaign's id")
        .parse()
        .expect("a UUID");
    let campaign = CampaignId::from_uuid(id);
    let dsn = env::var("BABYLON_RUNTIME_DSN").expect("the runtime database");
    let mut client = Client::connect(&dsn, NoTls).expect("the runtime database answers");
    let mut stored = read(&mut client, campaign);
    assert!(!stored.turns.is_empty(), "no turn proves no replay");
    let foundation = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from(stored.session.as_str()).expect("the session's name"),
        ReplaySeed::new(stored.seed),
    )
    .expect("the opening");
    assert_eq!(
        foundation.digest().as_slice(),
        stored.foundation,
        "the opening"
    );
    let opening = OpeningRegister::from_opening(&foundation.register).expect("the opening's names");
    let components = MaterialComponentIdentity::from_foundation(&foundation.graph_foundation);
    let authority = MaterialReadAuthority::cold(
        foundation.graph.stable_resolver().scenario_scope(),
        foundation.digest(),
        &components,
        &opening,
        foundation.material_catalog(),
        foundation.graph.stable_resolver(),
    );
    for (row, turn) in stored.turns.iter_mut().zip(1_u64..) {
        row.odds = recorded_odds(&mut client, campaign, turn, authority);
    }
    println!(
        "REPLAY {} of {} turns carry a model's odds for City PD",
        stored.turns.iter().filter(|row| row.odds.is_some()).count(),
        stored.turns.len()
    );
    let mut live = foundation.into_session().expect("a fresh game");
    for (row, turn) in stored.turns.iter().zip(1_u64..) {
        play(&mut live, row);
        assert_eq!(live.completed_tick(), turn);
        println!(
            "REPLAY turn {turn} matched its actions and its whole identity{}",
            if row.order.is_some() {
                ", with an order"
            } else {
                ""
            }
        );
    }
}
