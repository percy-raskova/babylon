//! The household pools that stood with the movement, or would inform, as a period closed, kept for
//! the next period's Contact fights in their county (ADR368, ADR369, both as amended 2026-12-18).
use std::collections::BTreeSet;

use babylon_practice_contract::{
    EngagementBook, EngagementCardKind, EngagementInformant, EngagementSanctuary, StateForces,
    ENGAGEMENT_INFORMANT_CARDS_MAX, ENGAGEMENT_PAID_WHOLE_BPS, ENGAGEMENT_SANCTUARY_CARDS_MAX,
};

use super::organization;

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
