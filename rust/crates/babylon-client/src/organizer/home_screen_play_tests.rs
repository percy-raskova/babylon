//! A newcomer who does what the home screen says, on the real tick and in memory. Each period the screen's own
//! functions read the view a player would have, the newcomer takes the step they name, and the period closes. City PD
//! plays its rotation, as it does where no model weighs its odds.
//!
//! `cargo test -p babylon-client --lib a_newcomer_does -- --ignored --nocapture`, with `BABYLON_TICK_PERIODS` periods,
//! `PLAY_SEED` for another game, `PLAY_LINE` for the last line named and not the first, and `PLAY_BESIDE` for a newcomer
//! who takes the other way to begin wherever one stands beside the next move.
use super::{
    doctrine, organize_sites, strike_sites, tenants, workspace, NextMove, Step, AGITATION, CALL,
};
use crate::observer::ObserverSession;
use crate::organizer::{next_move, tests, OrganizerClient};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_persistence::economic_catalog::{self, CapturedEconomicCatalog};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::runtime_session::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerCommitment, OrganizerInquiry,
    OrganizerView,
};
use babylon_practice_contract::{
    self as contract, OrganizerMeetingOrder, OrganizerRentStrikeEnd, OrganizerStrikeTerms, TreeKind,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{self, StrikeForecastReceipts};
use babylon_tick::replay_session::ReplayCommitDisposition;
use std::collections::BTreeSet;
use uuid::Uuid;

type Live = MaterialReplaySession<HypergraphStore>;

fn number(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|text| text.parse().ok())
}

fn seen(live: &Live, last: Option<&StrikeForecastReceipts>) -> OrganizerView {
    let register = live.material();
    let config = register.organizer_config().expect("the organizer");
    let mut view = contract::organizer_view(
        config,
        register.organizer_state().expect("the organizer"),
        register.organizer_journal().expect("the organizer"),
        config.controlled_actor_id,
    )
    .expect("the organizer's view");
    if let Some(last) = last {
        view.strike_forecast =
            material_world::strike_forecasts(register, last).expect("the forecast of our calls");
        view.county_forecast =
            material_world::county_forecasts(register, last).expect("the county's forecast");
    }
    view
}

/// The home screen at `view`: its client and its session, both at the live period and with nothing planned.
fn screen(view: OrganizerView) -> (OrganizerClient, ObserverSession) {
    let (mut client, mut session) = tests::ready();
    session.viewed_tick = view.period;
    session.durable_tick = view.period;
    client.draft = None;
    client.commitment = None;
    client.view = Some(view);
    (client, session)
}

fn admitted(live: &Live, choice: OrganizerChoice) -> Result<OrganizerCommitment, String> {
    let config = live.material().organizer_config().expect("the organizer");
    let state = live.material().organizer_state().expect("the organizer");
    contract::admit_organizer(
        config,
        state,
        &OrganizerCommand {
            meeting: OrganizerMeetingOrder::default(),
            allocation: OrganizerAllocation::None,
            campaign_id: config.campaign_id,
            actor_id: config.controlled_actor_id,
            authority_id: config.input_authority_id,
            expected_period: state.period,
            content_digest: config.content_digest,
            resource_digest: contract::organizer_resource_digest().expect("the resources"),
            nonce: [7; 16],
            choice,
        },
    )
    .map_err(|refusal| format!("{refusal:?}"))
}

/// The workplace of the county the screen names.
fn workplace(view: &OrganizerView, name: &str) -> OrganizerStrikeTerms {
    view.county_workplaces
        .iter()
        .find(|row| strike_sites::workplace_name(view, Some(row.workplace)) == name)
        .expect("the screen names a workplace of the county")
        .workplace
}

/// A line the screen names for the act it wants a line for: the first, or with `PLAY_LINE` the last.
fn line(view: &OrganizerView) -> OrganizerChoice {
    let notice = view.doctrine.as_ref().expect("the campaign plays the tree");
    let act = if notice.opens(AGITATION.0, AGITATION.1) {
        CALL.0
    } else {
        AGITATION.0
    };
    let catalog = contract::doctrine_tree_catalog();
    let held: BTreeSet<_> = notice.held.iter().map(|row| &row.node).collect();
    let named: Vec<_> = catalog
        .nodes()
        .filter(|node| doctrine::opens(node, act))
        .filter_map(|node| next_move::way_to(&catalog, &held, node)?.first().copied())
        .collect();
    let first = if number("PLAY_LINE").is_some() {
        named.last()
    } else {
        named.first()
    }
    .expect("a way is open");
    println!("  takes up {}", doctrine::node_name(&first.id));
    OrganizerChoice::DeclareDoctrine {
        node: first.id.identity(TreeKind::Doctrine),
    }
}

/// The largest ask people are ready for that the forecast calls won.
fn call(view: &OrganizerView) -> OrganizerChoice {
    let ready = strike_sites::ready_steps(view).unwrap_or(0);
    let (asked_steps, at) = view
        .strike_forecast
        .iter()
        .filter(|row| strike_sites::contract_at(view, row.workplace).is_none())
        .flat_map(|row| row.asks.iter().map(move |ask| (ask, row.workplace)))
        .filter(|(ask, _)| ask.wins_after.is_some() && ask.asked_steps <= ready)
        .map(|(ask, at)| (ask.asked_steps, at))
        .max_by_key(|(steps, _)| *steps)
        .expect("the screen sends us to a call that wins");
    OrganizerChoice::CallStrike {
        asked_steps,
        workplace: view.other_strike_workplaces.contains(&at).then_some(at),
    }
}

/// The landlord whose tenants the screen names, by the same reading it is named from: the one
/// named last, since news of another can lead.
fn landlord(view: &OrganizerView, words: &str) -> u64 {
    view.landlords
        .iter()
        .map(|row| row.landlord)
        .filter_map(|id| Some((words.rfind(&tenants::homes_name(view, id))?, id)))
        .max()
        .map(|(_, id)| id)
        .expect("the screen names a landlord")
}

/// What the newcomer does with the step the screen names.
fn follow(view: &OrganizerView, next: &NextMove) -> OrganizerChoice {
    match next.step {
        Some(Step::Line) => line(view),
        Some(Step::Agitate) => workspace::sited(view, workspace::AGITATE_AT_WORKPLACE),
        Some(Step::Call) => call(view),
        Some(Step::Organize) => organize_sites::known_win(view).map_or_else(
            || {
                organize_sites::first_to_investigate(view).map_or(OrganizerChoice::Hold, |name| {
                    OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace(view, &name)))
                })
            },
            |name| OrganizerChoice::OrganizeAt {
                workplace: workplace(view, &name),
            },
        ),
        Some(Step::Tenants) => {
            let landlord = landlord(view, &next.words);
            if tenants::ready_committee(view).is_some() {
                OrganizerChoice::CallRentStrike { landlord }
            } else {
                OrganizerChoice::MeetTenants { landlord }
            }
        }
        Some(Step::Meet | Step::Campaign | Step::Government) | None => OrganizerChoice::Hold,
    }
}

fn close(live: &mut Live, accepted: Option<&OrganizerCommitment>) -> StrikeForecastReceipts {
    let actions = contract::organizer_action_batch(
        live.material().organizer_config().expect("the organizer"),
        live.material().organizer_state().expect("the organizer"),
        accepted,
        live.graph_session().session_identity().clone(),
    )
    .expect("the period's actions");
    let tick = live
        .prepare_advance_with_organizer(&actions, accepted)
        .expect("the period closes");
    let receipts = material_world::decode_material_receipts(tick.material().receipt_bytes())
        .expect("the receipts");
    let last = StrikeForecastReceipts::of(&receipts);
    live.commit_prepared_and_publish(&mut CollectingSink::default(), tick, |_, _| {
        Ok::<_, &str>(ReplayCommitDisposition::Committed)
    })
    .expect("the period commits");
    last
}

/// What the forecast the engine makes says of the county's workplaces, whether or not the player has looked there: the
/// least ask that wins at each of the best three, and what readiness allows.
fn forecast(view: &OrganizerView) {
    let mut wins: Vec<_> = view
        .county_forecast
        .iter()
        .chain(&view.strike_forecast)
        .filter_map(|row| {
            let ask = row.asks.iter().find(|ask| ask.wins_after.is_some())?;
            let most = strike_sites::most_won(row)?;
            Some((
                ask.asked_steps,
                most,
                strike_sites::workplace_name(view, Some(row.workplace)),
            ))
        })
        .collect();
    wins.sort();
    wins.dedup();
    println!(
        "  ready for {:?} steps, readiness {:?}; {} workplaces would win: {:?}",
        strike_sites::ready_steps(view),
        view.agitation.map(|row| row.workplace_readiness_after_fade),
        wins.len(),
        wins.iter().take(4).collect::<Vec<_>>()
    );
}

/// What the period left behind: the organization, and each landlord whose tenants we have reached.
fn told(live: &Live, view: &OrganizerView) {
    let state = live.material().organizer_state().expect("the organizer");
    let held = state
        .organization
        .as_ref()
        .map_or(0, |book| book.detentions.len());
    println!(
        "  held by the police {held}, contracts won {}, call {:?}",
        view.won_contracts.len(),
        view.strike.as_ref().and_then(|notice| notice.call)
    );
    for row in &view.landlords {
        if row.organized > 0 || row.striking > 0 || row.strike_end.is_some() {
            println!(
                "  {}: {} of {} homes in the committee, {:?} win, {} striking for {}, rent ${}, ended {:?}",
                tenants::landlord_name(view, row.landlord),
                row.organized,
                row.let_homes,
                row.homes_to_win,
                row.striking,
                row.strike_periods,
                row.sitting_rent_micros / 1_000_000,
                row.strike_end
            );
        }
    }
}

#[test]
#[ignore = "a national game played by the home screen: about half a minute a period"]
fn a_newcomer_does_what_the_home_screen_says() {
    let beside_first = number("PLAY_BESIDE").is_some();
    let captured = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the national campaign");
    let mut live = captured
        .create_foundation(
            ReplaySessionId::try_from("adjusted/national-tick").expect("the session"),
            ReplaySeed::new(
                number("PLAY_SEED")
                    .map_or(319, |seed| i64::try_from(seed).expect("a dice number fits")),
            ),
        )
        .expect("the foundation")
        .into_session()
        .expect("a typed replay session");
    let mut last = None;
    let mut won = Vec::new();
    // Turns in a row in which the next move named nothing that can be won and no fight of ours stood.
    let mut aimless = 0;
    for period in 1..=number("BABYLON_TICK_PERIODS").unwrap_or(12) {
        let (client, session) = screen(seen(&live, last.as_ref()));
        let view = client.view.as_ref().expect("the view");
        let next = next_move::of(&client, &session).expect("the screen names a next move");
        let second = next_move::beside(&client, &session);
        let other = second.as_ref().map(|second| second.words.as_str());
        println!("TURN {period} | {} | beside: {other:?}", next.words);
        forecast(view);
        let fighting = view.landlords.iter().any(|row| row.striking > 0)
            || view.strike.as_ref().is_some_and(|row| row.call.is_some());
        aimless = if fighting || names_a_win(&next) {
            0
        } else {
            aimless + 1
        };
        assert!(
            aimless < 10,
            "ten turns with nothing to win: {}",
            next.words
        );
        let choice = match &second {
            Some(second) if beside_first => follow(view, second),
            _ => follow(view, &next),
        };
        let accepted = match admitted(&live, choice) {
            Ok(accepted) => Some(accepted),
            Err(refusal) => {
                println!("  REFUSED {choice:?}: {refusal}");
                None
            }
        };
        println!("  does {choice:?}");
        last = Some(close(&mut live, accepted.as_ref()));
        let after = seen(&live, last.as_ref());
        told(&live, &after);
        won.extend(
            after
                .landlords
                .iter()
                .filter(|row| row.strike_end == Some(OrganizerRentStrikeEnd::Won))
                .map(|row| (period, tenants::landlord_name(&after, row.landlord))),
        );
        if after.won_contracts.len() > view.won_contracts.len() {
            won.push((period, "at work".to_owned()));
        }
    }
    println!("STRIKES WON {won:?}");
    assert!(!won.is_empty(), "the screen led to no strike won");
}

/// Whether a next move says what can be won: whose tenants can beat their landlord, or where a strike would win.
fn names_a_win(next: &NextMove) -> bool {
    matches!(next.step, Some(Step::Tenants | Step::Call)) || next.words.contains("would win at")
}
