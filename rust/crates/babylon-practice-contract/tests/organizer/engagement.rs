//! The household pools that stood with the movement as a period closed, kept for the next period's
//! Contact fights (ADR368).
use std::collections::BTreeSet;

use babylon_practice_contract::{EngagementCardKind, EngagementSanctuary};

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
