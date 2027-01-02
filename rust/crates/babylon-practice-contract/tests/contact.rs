//! Contact with a few cards whose totals can be counted by hand: who wins each lane, who acts first, what the
//! State's dice weigh, and what becomes of those left behind.
//!
//! The State plays by its dice, so a test that needs a card on the table looks for the keys whose dice play it, and
//! says so when it finds none.

use babylon_practice_contract::EngagementStrength::{Heavy, Solid, Thin};
use babylon_practice_contract::{
    EngagementAct, EngagementCard, EngagementCardKind as Kind, EngagementFate, EngagementOutcome,
    EngagementProgress, EngagementResult, EngagementRound, EngagementSetup, EngagementSide,
    EngagementStrength as Strength, EngagementTurn, EngagementWord, OrganizationMemberId,
    ENGAGEMENT_PASS,
};
use std::cmp::Ordering;
use std::collections::BTreeSet;

fn card(kind: Kind, strength: Strength, tag: u8) -> EngagementCard {
    EngagementCard::derive(kind, &[tag], strength, 0)
}

fn member(kind: Kind, strength: Strength, tag: u8) -> EngagementCard {
    EngagementCard {
        member: Some(OrganizationMemberId::from_bytes([tag; 32])),
        ..card(kind, strength, tag)
    }
}

/// The fight of `hand` against `deck` under one key: `plays` by hand, or by the engine.
fn fight(
    hand: &[EngagementCard],
    deck: &[EngagementCard],
    key: u16,
    plays: Option<&[u8]>,
) -> EngagementProgress {
    let [high, low] = key.to_be_bytes();
    let mut bytes = [0; 32];
    (bytes[0], bytes[1]) = (high, low);
    let setup = EngagementSetup {
        movement_hand: hand.to_vec(),
        state_deck: deck.to_vec(),
        state_on_top: vec![],
        key: bytes,
    };
    babylon_practice_contract::replay_engagement(&setup, plays.unwrap_or(&[]), plays.is_none())
        .expect("the fight is legal")
}

fn result(progress: &EngagementProgress) -> &EngagementResult {
    progress.result().expect("the fight is over")
}

/// The State's one card, played by the end of `round`.
fn shown_by(progress: &EngagementProgress, round: EngagementRound) -> bool {
    progress.turns.iter().any(|turn| {
        turn.side == EngagementSide::State && turn.card.is_some() && turn.round <= round
    })
}

fn first_in(progress: &EngagementProgress, round: EngagementRound) -> &EngagementTurn {
    progress
        .turns
        .iter()
        .find(|turn| turn.round == round)
        .expect("the round has turns")
}

/// The fights, among the first hundred keys, in which the State's one card is on the table by the end of `round`.
fn answered(
    ours: EngagementCard,
    theirs: EngagementCard,
    round: EngagementRound,
) -> Vec<EngagementProgress> {
    let fights: Vec<_> = (0..100)
        .map(|key| fight(&[ours], &[theirs], key, Some(&[0])))
        .filter(|progress| shown_by(progress, round))
        .collect();
    assert!(!fights.is_empty(), "no key plays the State's card");
    fights
}

#[test]
fn three_weights_more_than_the_state_annihilate_and_two_do_not() {
    let alone = |hand: &[EngagementCard], plays: &[u8]| {
        let progress = fight(hand, &[], 0, Some(plays));
        let result = result(&progress);
        (result.outcome, result.decisive)
    };
    let cadre = |strength, tag| card(Kind::Cadre, strength, tag);
    assert_eq!(
        alone(&[cadre(Solid, 1)], &[0]),
        (EngagementOutcome::Clean, false)
    );
    assert_eq!(
        alone(&[cadre(Heavy, 1)], &[0]),
        (EngagementOutcome::Clean, true)
    );
    let pair = [cadre(Solid, 1), cadre(Thin, 2)];
    assert_eq!(alone(&pair, &[0, 1]), (EngagementOutcome::Clean, true));
}

#[test]
fn one_card_each_on_the_street_and_the_heavier_wins_contact() {
    let patrol = card(Kind::Patrol, Solid, 9);
    for (ours, won, outcome) in [
        (Thin, false, Some(EngagementOutcome::Blown)),
        // Level: nobody took the street, and the action was not broken up.
        (Solid, false, None),
        (Heavy, true, None),
    ] {
        for progress in answered(card(Kind::Cadre, ours, 1), patrol, EngagementRound::Contact) {
            assert_eq!(
                progress.rounds[1],
                (EngagementRound::Contact, won),
                "{ours:?}"
            );
            let result = result(&progress);
            assert!(!result.decisive, "one weight more is no annihilation");
            assert_eq!(result.captured, vec![]);
            match outcome {
                Some(outcome) => assert_eq!(result.outcome, outcome),
                None => assert_ne!(result.outcome, EngagementOutcome::Blown, "{ours:?}"),
            }
        }
    }
}

#[test]
fn the_word_goes_to_whoever_said_more() {
    let story = card(Kind::Narrative, Solid, 9);
    for (ours, word) in [
        (Thin, EngagementWord::Lost),
        (Solid, EngagementWord::Even),
        (Heavy, EngagementWord::Won),
    ] {
        for progress in answered(
            card(Kind::Supporter, ours, 1),
            story,
            EngagementRound::Break,
        ) {
            assert_eq!(result(&progress).word, word, "{ours:?}");
        }
    }
}

/// Eyes let a side see the other act: whoever won Approach acts second in Contact, and whoever lost Contact acts
/// first in Break.
#[test]
fn the_side_that_won_a_round_acts_second_in_the_next() {
    let more = [card(Kind::Cadre, Thin, 1), card(Kind::Cadre, Solid, 2)];
    let level = [card(Kind::Supporter, Thin, 1), card(Kind::Cadre, Solid, 2)];
    let deck = [
        card(Kind::Investigator, Solid, 8),
        card(Kind::Patrol, Solid, 9),
    ];
    let mut met = BTreeSet::new();
    for (hand, key) in (0..100).flat_map(|key| [(&more, key), (&level, key)]) {
        let progress = fight(hand, &deck, key, None);
        let won = progress.rounds[0].1;
        let first = first_in(&progress, EngagementRound::Contact).side;
        assert_eq!(first == EngagementSide::State, won);
        let lead = street(&progress, EngagementSide::Movement)
            .cmp(&street(&progress, EngagementSide::State));
        let first = first_in(&progress, EngagementRound::Break).side;
        assert_eq!(
            first == EngagementSide::State,
            lead == Ordering::Greater,
            "{lead:?}"
        );
        met.insert((won, lead));
    }
    // Both ways of Approach, and Contact won and level.
    assert!(met.iter().any(|(won, _)| *won) && met.iter().any(|(won, _)| !*won));
    assert!([Ordering::Greater, Ordering::Equal]
        .iter()
        .all(|wanted| met.iter().any(|(_, lead)| lead == wanted)));
}

/// What a side had on the street when Contact closed: one, two or three for each card.
fn street(progress: &EngagementProgress, side: EngagementSide) -> i32 {
    progress
        .turns
        .iter()
        .filter(|turn| turn.side == side && turn.round <= EngagementRound::Contact)
        .filter_map(|turn| turn.card)
        .filter(|card| matches!(card.kind, Kind::Cadre | Kind::Patrol))
        .map(|card| match card.strength {
            Thin => 1,
            Solid => 2,
            Heavy => 3,
        })
        .sum()
}

/// The State presses where it is not ahead and waits where it is: four to one, either way.
#[test]
fn the_state_presses_until_it_is_ahead() {
    let deck = [card(Kind::Patrol, Solid, 8), card(Kind::Patrol, Heavy, 9)];
    let (mut pressed, mut waited) = (0, 0);
    for key in 0..100 {
        // One thin card in Approach and nothing after: any patrol puts the State ahead.
        let progress = fight(&[card(Kind::Cadre, Thin, 1)], &deck, key, Some(&[0]));
        let mut patrols = 0;
        for turn in &progress.turns {
            if turn.side == EngagementSide::State && turn.round == EngagementRound::Contact {
                if let Some(draw) = &turn.draw {
                    let ahead = patrols > 0;
                    for row in &draw.odds {
                        let waits = row.act == EngagementAct::Pass;
                        let weight = if waits == ahead { 4 } else { 1 };
                        assert_eq!(row.weight, weight, "{:?}, ahead: {ahead}", row.act);
                    }
                    *(if ahead { &mut waited } else { &mut pressed }) += 1;
                }
            }
            if turn.side == EngagementSide::State && turn.card.is_some() {
                patrols += 1;
            }
        }
    }
    assert!(
        pressed > 0 && waited > 0,
        "{pressed} pressed, {waited} waited"
    );
}

#[test]
fn a_fight_handed_over_leads_with_its_strongest_card() {
    for strongest in 0..3 {
        let hand: Vec<_> = (0..3)
            .map(|at| {
                card(
                    Kind::Investigation,
                    if at == strongest { Heavy } else { Thin },
                    at,
                )
            })
            .collect();
        let progress = fight(&hand, &[], 0, None);
        assert_eq!(progress.turns[0].act, EngagementAct::Play(strongest));
    }
    // With nothing that sees, it commits the weakest it has rather than refuse battle.
    let hand = [card(Kind::Cadre, Heavy, 1), card(Kind::Cadre, Thin, 2)];
    assert_eq!(
        fight(&hand, &[], 0, None).turns[0].act,
        EngagementAct::Play(1)
    );
}

/// Of the members left behind, three are taken for one killed.
#[test]
fn most_of_those_left_behind_are_captured() {
    let hand = [
        member(Kind::Cadre, Thin, 1),
        member(Kind::Supporter, Thin, 2),
    ];
    let deck = [
        card(Kind::Patrol, Heavy, 7),
        card(Kind::Patrol, Heavy, 8),
        card(Kind::Investigator, Heavy, 9),
    ];
    let (mut captured, mut killed) = (0, 0);
    for key in 0..2_000 {
        for loss in &result(&fight(&hand, &deck, key, None)).lost {
            match loss.fate.expect("a member has a fate") {
                EngagementFate::Captured => captured += 1,
                EngagementFate::Killed => killed += 1,
            }
        }
    }
    assert!(killed > 200, "{killed} killed are too few to judge by");
    let taken_for_ten_killed = captured * 10 / killed;
    assert!(
        (26..=34).contains(&taken_for_ten_killed),
        "{captured} taken, {killed} killed"
    );
}

#[test]
fn an_order_to_stand_down_costs_nothing() {
    let hand = [member(Kind::Cadre, Thin, 1)];
    let progress = fight(
        &hand,
        &[card(Kind::Patrol, Heavy, 9)],
        0,
        Some(&[ENGAGEMENT_PASS]),
    );
    let result = result(&progress);
    assert_eq!(
        (result.outcome, result.word),
        (EngagementOutcome::Aborted, EngagementWord::Even)
    );
    assert!(result.lost.is_empty() && !result.came_through());
}
