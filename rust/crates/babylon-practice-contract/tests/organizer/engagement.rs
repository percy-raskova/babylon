//! The household pools that stood with the movement as a period closed, kept for the next period's
//! Contact fights (ADR368).
use std::collections::BTreeSet;

use babylon_practice_contract::{
    EngagementCardKind, EngagementInformant, EngagementSanctuary, StateForces,
    ENGAGEMENT_INFORMANT_CARDS_MAX,
};

use super::organization;

const fn pool(byte: u8, persons: u64, of: u64) -> EngagementSanctuary {
    EngagementSanctuary {
        household: [byte; 32],
        persons,
        of,
    }
}

#[test]
fn a_kept_sanctuary_is_dealt_by_the_next_periods_deck_and_offer_and_fight_read_the_same_cards() {
    let config = organization::config();
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let held = BTreeSet::new();
    let before = babylon_practice_contract::organizer_movement_deck(&config, &state, 1, &held);
    babylon_practice_contract::keep_engagement_sanctuary(&mut state, &[]);
    assert_eq!(
        state.engagement, None,
        "no pool standing with the movement opens no engagement book"
    );
    babylon_practice_contract::keep_engagement_sanctuary(
        &mut state,
        &[pool(9, 40, 50), pool(4, 0, 10), pool(2, 5, 90)],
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
    let deck = babylon_practice_contract::organizer_movement_deck(&config, &state, 1, &held);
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
        babylon_practice_contract::organizer_movement_deck(&config, &state, 1, &held),
        "the offer and the fight read the same opening state, so the same cards"
    );
    babylon_practice_contract::keep_engagement_sanctuary(&mut state, &[]);
    assert_eq!(
        state.engagement.as_ref().map(|book| book.sanctuary.len()),
        Some(0),
        "a period where no pool stands with the movement clears the sanctuary"
    );
}

const fn informers(byte: u8, persons: u64, of: u64) -> EngagementInformant {
    EngagementInformant {
        household: [byte; 32],
        persons,
        of,
    }
}

#[test]
fn the_pools_with_the_most_informers_are_kept_and_dealt_only_while_the_state_holds_the_informant() {
    let config = organization::config();
    let mut state =
        babylon_practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    babylon_practice_contract::keep_engagement_informants(&mut state, &[informers(3, 0, 10)]);
    assert_eq!(
        state.engagement, None,
        "no pool that would inform opens no engagement book"
    );
    let pools: Vec<EngagementInformant> = (1..=7)
        .map(|byte| informers(byte, u64::from(byte % 4) * 10, 100))
        .collect();
    babylon_practice_contract::keep_engagement_informants(&mut state, &pools);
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
    let without = babylon_practice_contract::engagement_state_side(None, &state, &forces, 3, false);
    assert!(
        without.informants.is_empty(),
        "a State without the informant node runs none"
    );
    let with = babylon_practice_contract::engagement_state_side(None, &state, &forces, 3, true);
    assert_eq!(with.informants, book.informants);
    let deck = babylon_practice_contract::state_deck(&with);
    assert_eq!(
        deck.len(),
        babylon_practice_contract::state_deck(&without).len() + ENGAGEMENT_INFORMANT_CARDS_MAX
    );
    assert!(deck
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Informant)
        .all(|card| card.people >= 20));
}
