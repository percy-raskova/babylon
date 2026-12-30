//! The household pools that stood with the movement, or would inform, as a period closed, kept for
//! the next period's Contact fights in their county (ADR368, ADR369, both as amended 2026-12-18).
use std::collections::BTreeSet;

use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_practice_contract as practice;
use babylon_practice_contract::{
    ActEvents, EngagementBook, EngagementCard, EngagementCardKind, EngagementInformant,
    EngagementOutcome, EngagementSanctuary, EngagementStateSide, EngagementStatus, EventCause,
    OrganizationMemberId, OrganizerActParties, OrganizerChoice, OrganizerEngagement,
    OrganizerEngagementRefusal, OrganizerMeetingOrder, OrganizerOutcome, StateForces,
    CADRE_TRAINING_TURNS, ENGAGEMENT_HAND_MAX, ENGAGEMENT_INFORMANT_CARDS_MAX,
    ENGAGEMENT_PAID_WHOLE_BPS, ENGAGEMENT_PASS, ENGAGEMENT_PLAY_MAX,
    ENGAGEMENT_SANCTUARY_CARDS_MAX, ENGAGEMENT_UNUSED,
};

use super::cadre::Game;
use super::{agitation, growth, organization, support};

const WAYNE: [u8; 5] = *b"26163";
const OAKLAND: [u8; 5] = *b"26125";

const fn pool(byte: u8, persons: u64, of: u64) -> EngagementSanctuary {
    pool_in(WAYNE, byte, persons, of)
}

const fn pool_in(county: [u8; 5], byte: u8, persons: u64, of: u64) -> EngagementSanctuary {
    EngagementSanctuary {
        household: [byte; 32],
        persons,
        of,
        county,
    }
}

#[test]
fn a_kept_sanctuary_is_dealt_by_the_next_periods_deck_and_offer_and_fight_read_the_same_cards() {
    let config = organization::config();
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let held = BTreeSet::new();
    let before =
        babylon_practice_contract::organizer_movement_deck(&config, &state, 1, Some(WAYNE), &held);
    babylon_practice_contract::keep_engagement_sanctuary(&mut state, &[], Some(WAYNE));
    assert_eq!(
        state.engagement, None,
        "no pool standing with the movement opens no engagement book"
    );
    babylon_practice_contract::keep_engagement_sanctuary(
        &mut state,
        &[pool(9, 40, 50), pool(4, 0, 10), pool(2, 5, 90)],
        Some(WAYNE),
    );
    let book = state
        .engagement
        .as_ref()
        .expect("a pool stands with the movement");
    assert_eq!(
        book.sanctuary,
        vec![pool(2, 5, 90), pool(9, 40, 50)],
        "kept in household order, the pool of no one dropped"
    );
    let deck =
        babylon_practice_contract::organizer_movement_deck(&config, &state, 1, Some(WAYNE), &held);
    let sanctuary: Vec<u64> = deck
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Sanctuary)
        .map(|card| card.people)
        .collect();
    assert_eq!(sanctuary.len(), 2);
    assert_eq!(
        deck.len(),
        before.len() + 2,
        "the rest of the deck is unchanged"
    );
    assert_eq!(
        deck,
        babylon_practice_contract::organizer_movement_deck(&config, &state, 1, Some(WAYNE), &held),
        "the offer and the fight read the same opening state, so the same cards"
    );
    babylon_practice_contract::keep_engagement_sanctuary(&mut state, &[], Some(WAYNE));
    assert_eq!(
        state.engagement.as_ref().map(|book| book.sanctuary.len()),
        Some(0),
        "a period where no pool stands with the movement clears the sanctuary"
    );
}

const fn informers(byte: u8, persons: u64, of: u64) -> EngagementInformant {
    informers_in(WAYNE, byte, persons, of)
}

const fn informers_in(county: [u8; 5], byte: u8, persons: u64, of: u64) -> EngagementInformant {
    EngagementInformant {
        household: [byte; 32],
        persons,
        of,
        county,
    }
}

#[test]
fn the_pools_with_the_most_informers_are_kept_and_dealt_only_while_the_state_holds_the_informant() {
    let config = organization::config();
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    babylon_practice_contract::keep_engagement_informants(
        &mut state,
        &[informers(3, 0, 10)],
        Some(WAYNE),
    );
    assert_eq!(
        state.engagement, None,
        "no pool that would inform opens no engagement book"
    );
    let pools: Vec<EngagementInformant> = (1..=7)
        .map(|byte| informers(byte, u64::from(byte % 4) * 10, 100))
        .collect();
    babylon_practice_contract::keep_engagement_informants(&mut state, &pools, Some(WAYNE));
    let book = state.engagement.as_ref().expect("some pool would inform");
    assert_eq!(book.informants.len(), ENGAGEMENT_INFORMANT_CARDS_MAX);
    assert_eq!(
        book.informants,
        vec![
            informers(2, 20, 100),
            informers(3, 30, 100),
            informers(6, 20, 100),
            informers(7, 30, 100),
        ],
        "the most informers first, ties by household, kept in household order"
    );
    let forces = StateForces::default();
    let without = babylon_practice_contract::engagement_state_side(
        None,
        ENGAGEMENT_PAID_WHOLE_BPS,
        &state,
        &forces,
        3,
        false,
        Some(WAYNE),
    );
    assert!(
        without.informants.is_empty(),
        "a State without the informant node runs none"
    );
    let with = babylon_practice_contract::engagement_state_side(
        None,
        ENGAGEMENT_PAID_WHOLE_BPS,
        &state,
        &forces,
        3,
        true,
        Some(WAYNE),
    );
    assert_eq!(with.informants, book.informants);
    let deck = babylon_practice_contract::state_on_top(&with, 0);
    assert_eq!(
        deck.len(),
        babylon_practice_contract::state_on_top(&without, 0).len() + ENGAGEMENT_INFORMANT_CARDS_MAX
    );
    assert_eq!(
        babylon_practice_contract::state_deck(&with),
        babylon_practice_contract::state_deck(&without),
        "informants never cost the State an officer"
    );
    assert!(deck
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Informant)
        .all(|card| card.people >= 20));
}

#[test]
fn a_fight_is_dealt_only_the_household_pools_of_its_county() {
    let config = organization::config();
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let held = BTreeSet::new();
    let bare =
        babylon_practice_contract::organizer_movement_deck(&config, &state, 1, Some(WAYNE), &held);
    // The close keeps only the pools of the county the organization fights in.
    babylon_practice_contract::keep_engagement_sanctuary(
        &mut state,
        &[pool_in(OAKLAND, 1, 90, 100), pool_in(WAYNE, 2, 5, 90)],
        Some(WAYNE),
    );
    babylon_practice_contract::keep_engagement_informants(
        &mut state,
        &[
            informers_in(OAKLAND, 3, 900, 1000),
            informers_in(WAYNE, 4, 20, 100),
        ],
        Some(WAYNE),
    );
    let book = state.engagement.as_ref().expect("some Wayne pool counts");
    assert_eq!(book.sanctuary, vec![pool_in(WAYNE, 2, 5, 90)]);
    assert_eq!(
        book.informants,
        vec![informers_in(WAYNE, 4, 20, 100)],
        "a larger pool elsewhere does not crowd out the county's own"
    );
    // A book that holds pools of two counties deals each fight its own county's alone.
    state.engagement = Some(EngagementBook {
        sanctuary: vec![pool_in(OAKLAND, 1, 90, 100), pool_in(WAYNE, 2, 5, 90)],
        informants: vec![
            informers_in(OAKLAND, 3, 900, 1000),
            informers_in(WAYNE, 4, 20, 100),
        ],
        ..EngagementBook::default()
    });
    let sanctuary_in = |county| {
        babylon_practice_contract::organizer_movement_deck(&config, &state, 1, county, &held)
            .iter()
            .filter(|card| card.kind == EngagementCardKind::Sanctuary)
            .map(|card| card.people)
            .collect::<Vec<_>>()
    };
    assert_eq!(sanctuary_in(Some(WAYNE)), vec![5]);
    assert_eq!(sanctuary_in(Some(OAKLAND)), vec![90]);
    assert_eq!(
        babylon_practice_contract::organizer_movement_deck(&config, &state, 1, None, &held),
        bare,
        "a fight in no known county is dealt no household card"
    );
    let forces = StateForces::default();
    let side = |county| {
        babylon_practice_contract::engagement_state_side(
            None,
            ENGAGEMENT_PAID_WHOLE_BPS,
            &state,
            &forces,
            3,
            true,
            county,
        )
        .informants
    };
    assert_eq!(side(Some(WAYNE)), vec![informers_in(WAYNE, 4, 20, 100)]);
    assert_eq!(
        side(Some(OAKLAND)),
        vec![informers_in(OAKLAND, 3, 900, 1000)]
    );
    assert_eq!(side(None), Vec::<EngagementInformant>::new());
}

#[test]
fn the_sanctuary_kept_is_at_most_four_pools_those_with_the_most() {
    let config = organization::config();
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let pools: Vec<EngagementSanctuary> = (1..=7)
        .map(|byte| pool(byte, u64::from(byte % 4) * 10, 100))
        .collect();
    babylon_practice_contract::keep_engagement_sanctuary(&mut state, &pools, Some(WAYNE));
    let book = state
        .engagement
        .as_ref()
        .expect("a pool stands with the movement");
    assert_eq!(book.sanctuary.len(), ENGAGEMENT_SANCTUARY_CARDS_MAX);
    assert_eq!(
        book.sanctuary,
        vec![
            pool(2, 20, 100),
            pool(3, 30, 100),
            pool(6, 20, 100),
            pool(7, 30, 100)
        ],
        "the most persons first, ties by household, kept in household order"
    );
    let held = BTreeSet::new();
    let dealt =
        babylon_practice_contract::organizer_movement_deck(&config, &state, 1, Some(WAYNE), &held)
            .iter()
            .filter(|card| card.kind == EngagementCardKind::Sanctuary)
            .count();
    assert_eq!(dealt, ENGAGEMENT_SANCTUARY_CARDS_MAX);
}

/// Bigger pools elsewhere and ties across the fourth place exercise the actual opening book.
fn household_cards(game: &mut Game) {
    let neighbors = [
        pool_in(OAKLAND, 40, 999, 1_000),
        pool(6, 20, 100),
        pool(5, 50, 100),
        pool(4, 40, 100),
        pool(3, 30, 100),
        pool(2, 20, 100),
        pool(1, 10, 100),
    ];
    let witnesses = [
        informers_in(OAKLAND, 41, 900, 1_000),
        informers(16, 7, 100),
        informers(15, 10, 100),
        informers(14, 9, 100),
        informers(13, 8, 100),
        informers(12, 7, 100),
        informers(11, 2, 100),
    ];
    practice::keep_engagement_sanctuary(&mut game.state, &neighbors, Some(WAYNE));
    practice::keep_engagement_informants(&mut game.state, &witnesses, Some(WAYNE));
    let book = game.state.engagement.as_ref().expect("the county book");
    assert_eq!(
        book.sanctuary,
        [
            pool(2, 20, 100),
            pool(3, 30, 100),
            pool(4, 40, 100),
            pool(5, 50, 100)
        ]
    );
    assert_eq!(
        book.informants,
        [
            informers(12, 7, 100),
            informers(13, 8, 100),
            informers(14, 9, 100),
            informers(15, 10, 100)
        ]
    );
}

struct Offer {
    deck: Vec<EngagementCard>,
    opposition: EngagementStateSide,
    key: [u8; 32],
}

fn deal(game: &Game) -> Offer {
    let config = growth::config(1);
    let period = game.state.period + 1;
    let deck = practice::organizer_movement_deck(
        &config,
        &game.state,
        agitation::HEXAGON,
        Some(WAYNE),
        &BTreeSet::new(),
    );
    // No City PD case file. The State still holds the Informant node in Wayne.
    let opposition = practice::engagement_state_side(
        None,
        ENGAGEMENT_PAID_WHOLE_BPS,
        &game.state,
        &StateForces::default(),
        period,
        true,
        Some(WAYNE),
    );
    let key = practice::engagement_key(
        &ReplaySessionId::try_from("contact/wayne").expect("identity"),
        ReplaySeed::new(319),
        period,
        config.controlled_actor_id,
    )
    .expect("seeded fight");
    Offer {
        deck,
        opposition,
        key,
    }
}

fn people(cards: &[EngagementCard], kind: EngagementCardKind) -> Vec<u64> {
    let mut counts: Vec<_> = cards
        .iter()
        .filter(|card| card.kind == kind)
        .map(|card| card.people)
        .collect();
    counts.sort_unstable();
    counts
}

fn load_hand(offer: &Offer, members: [OrganizationMemberId; 2]) -> OrganizerEngagement {
    let deck = &offer.deck;
    assert_eq!(
        people(deck, EngagementCardKind::Sanctuary),
        [20, 30, 40, 50]
    );
    let mut hand = [ENGAGEMENT_UNUSED; ENGAGEMENT_HAND_MAX];
    let players = members.into_iter().map(|member| {
        deck.iter()
            .position(|card| card.member == Some(member))
            .expect("a participant")
    });
    let neighbors = deck
        .iter()
        .enumerate()
        .filter(|(_, card)| card.kind == EngagementCardKind::Sanctuary)
        .map(|(at, _)| at);
    for (slot, at) in hand.iter_mut().zip(players.chain(neighbors)) {
        *slot = u8::try_from(at).expect("a small deck");
    }
    OrganizerEngagement {
        site: agitation::HEXAGON,
        deck: practice::engagement_deck_digest(deck),
        hand,
        plays: [ENGAGEMENT_UNUSED; ENGAGEMENT_PLAY_MAX],
        auto: false,
        seeks_faction: false,
    }
}

fn play_cards(offer: &Offer, mut command: OrganizerEngagement) -> OrganizerEngagement {
    let setup = practice::engagement_setup(&command, &offer.deck, &offer.opposition, offer.key)
        .expect("a loaded hand");
    assert_eq!(
        people(&setup.state_on_top, EngagementCardKind::Informant),
        [7, 8, 9, 10]
    );
    for turn in 0..=ENGAGEMENT_PLAY_MAX {
        let next = practice::replay_engagement(&setup, &command.plays[..turn], false)
            .expect("legal moves");
        match next.status {
            EngagementStatus::Finished(result) => {
                assert_ne!(result.outcome, EngagementOutcome::Aborted);
                assert_eq!(
                    people(&next.state_hand, EngagementCardKind::Informant),
                    [7, 8, 9, 10]
                );
                return command;
            }
            EngagementStatus::AwaitingMovement { open, .. } => {
                let Some(slot) = command.plays.get_mut(turn) else {
                    break;
                };
                *slot = open.first().copied().unwrap_or(ENGAGEMENT_PASS);
            }
        }
    }
    panic!("the duel exceeded its turn limit")
}

/// Fight the hand read from the admitted choice, then post the result to the period's journal.
fn post(game: &mut Game, command: OrganizerEngagement) -> ActEvents {
    let config = growth::config(1);
    let offer = deal(game);
    let choice = OrganizerChoice::Engage(command);
    let accepted = practice::admit_organizer(
        &config,
        &game.state,
        &support::command(&config, &game.state, choice),
    )
    .expect("admitted");
    game.play_with(choice, OrganizerMeetingOrder::default());
    let entry = game.journal.periods.last_mut().expect("the period");
    let receipt = entry.receipts.first().expect("the order's receipt");
    assert_eq!(receipt.outcome, OrganizerOutcome::Engaged);
    assert_eq!(receipt.commitment_id, Some(accepted.commitment_id));
    let OrganizerChoice::Engage(loaded) = receipt.choice else {
        panic!("the fight")
    };
    let record = practice::fight_engagement(
        &loaded,
        &offer.deck,
        &offer.opposition,
        offer.key,
        entry.period,
    );
    if record.refusal.is_none() {
        let cards: Vec<_> = command
            .hand
            .iter()
            .filter(|&&at| at != ENGAGEMENT_UNUSED)
            .map(|&at| offer.deck[usize::from(at)])
            .collect();
        assert_eq!(record.hand, cards);
    }
    practice::apply_engagement(&config, &mut game.state, &record).expect("post the fight");
    entry.engagement = Some(record);
    let events = practice::organizer_receipt_events(
        receipt,
        Some(entry),
        &OrganizerActParties::of(&config),
        accepted.commitment_id,
        0,
    )
    .expect("record the engagement");
    assert_eq!(
        events.act.causes,
        [EventCause::Decision(accepted.commitment_id)]
    );
    assert_eq!(events.act.site, Some(agitation::HEXAGON));
    let outcome = events.outcome.as_ref().expect("an outcome");
    assert_eq!(outcome.causes, [EventCause::Event(events.act.event_id())]);
    assert_eq!(outcome.writes, ["organizer/Engaged"]);
    events
}

#[test]
fn a_loaded_wayne_hand_and_its_causes_replay_through_a_learners_last_turn() {
    let mut game = Game::new();
    let teacher = game.bring_up_a_cadre();
    let learner = game.name_from_the_crew();
    for _ in 2..CADRE_TRAINING_TURNS {
        game.quiet_turn();
    }
    assert_eq!(game.cadre(), [teacher]);
    household_cards(&mut game);
    let offer = deal(&game);
    let hand = load_hand(&offer, [learner, teacher]);
    let mut skipped = game.reopen();
    let mut pass = hand;
    pass.plays[0] = ENGAGEMENT_PASS;
    post(&mut skipped, pass);
    let entry = skipped.journal.latest().expect("a period");
    assert_eq!(
        entry
            .engagement
            .as_ref()
            .and_then(|record| record.result())
            .expect("passed")
            .outcome,
        EngagementOutcome::Aborted
    );
    assert_eq!(skipped.cadre(), [teacher]);
    let mut stale = game.reopen();
    practice::keep_engagement_sanctuary(&mut stale.state, &[], Some(WAYNE));
    post(&mut stale, hand);
    assert_eq!(
        stale
            .journal
            .latest()
            .expect("a period")
            .engagement
            .as_ref()
            .expect("the refusal")
            .refusal,
        Some(OrganizerEngagementRefusal::DeckChanged)
    );
    assert_eq!(stale.cadre(), [teacher]);

    let mut automatic = game.reopen();
    post(&mut automatic, OrganizerEngagement { auto: true, ..hand });
    let played = automatic
        .journal
        .latest()
        .and_then(|entry| entry.engagement.as_ref())
        .expect("the automatic fight");
    assert!(played.auto);
    assert!(played.result().is_some());
    let saved_auto = automatic.reopen();
    assert_eq!(saved_auto.journal, automatic.journal);
    assert_eq!(saved_auto.state, automatic.state);

    let chosen = play_cards(&offer, hand);
    let mut from_save = game.reopen();
    let events = post(&mut game, chosen);
    assert_eq!(post(&mut from_save, chosen), events);
    assert_eq!(from_save.state, game.state);
    assert_eq!(from_save.journal, game.journal);
    assert!(game.cadre().contains(&learner));
    let mut following = game.reopen();
    assert_eq!(game.quiet_turn(), following.quiet_turn());
    assert_eq!(game.state, following.state);
    assert_eq!(game.journal, following.journal);
}
