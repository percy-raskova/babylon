//! Contact, the movement's combat card duel: decks, the duel's rules and its determinism.
use std::collections::{BTreeMap, BTreeSet};

use babylon_practice_contract::{
    EngagementAct, EngagementCard, EngagementCardKind, EngagementError, EngagementFileCase,
    EngagementInformant, EngagementLane, EngagementOutcome, EngagementOutsideForce,
    EngagementResult, EngagementRound, EngagementSanctuary, EngagementSetup, EngagementSide,
    EngagementStateSide, EngagementStatus, EngagementStrength, EngagementWord, ForceKind,
    MemberRole, MemberSlice, OrganizationMember, OrganizationMemberId, OrganizationRoster,
    OrganizerInvestigatedWorkplace, OrganizerStrikeTerms, ENGAGEMENT_FATE_WEIGHTS,
    ENGAGEMENT_HAND_MAX, ENGAGEMENT_PAID_WHOLE_BPS, ENGAGEMENT_PASS, ENGAGEMENT_PLAY_MAX,
    ENGAGEMENT_RESERVE_PEOPLE_MAX,
};

fn person(kind: EngagementCardKind, strength: EngagementStrength, tag: u8) -> EngagementCard {
    let mut card = EngagementCard::derive(kind, &[tag], strength, 1);
    card.member = Some(OrganizationMemberId::from_bytes([tag; 32]));
    card
}

fn thing(kind: EngagementCardKind, strength: EngagementStrength, tag: u8) -> EngagementCard {
    EngagementCard::derive(kind, &[tag], strength, 0)
}

fn mixed_hand() -> Vec<EngagementCard> {
    vec![
        person(EngagementCardKind::Organizer, EngagementStrength::Solid, 1),
        person(EngagementCardKind::Cadre, EngagementStrength::Heavy, 2),
        person(EngagementCardKind::Supporter, EngagementStrength::Solid, 3),
        thing(
            EngagementCardKind::Investigation,
            EngagementStrength::Solid,
            4,
        ),
        thing(EngagementCardKind::Readiness, EngagementStrength::Solid, 5),
    ]
}

fn police(force: ForceKind, cards: u64) -> EngagementOutsideForce {
    EngagementOutsideForce {
        force,
        positions: 40,
        cards,
    }
}

fn county_side() -> EngagementStateSide {
    EngagementStateSide {
        county: *b"26163",
        period: 7,
        investigators: 2,
        cases: vec![
            EngagementFileCase {
                case_id: [9; 32],
                observed_receipt: true,
                brings_officers: true,
                open: true,
                observed_period: 6,
            },
            EngagementFileCase {
                case_id: [10; 32],
                observed_receipt: false,
                brings_officers: false,
                open: false,
                observed_period: 5,
            },
        ],
        outside: vec![police(ForceKind::StatePolice, 1)],
        paid_bps: ENGAGEMENT_PAID_WHOLE_BPS,
        patrols_away: 0,
        ultra_left: false,
        informants: Vec::new(),
        faction: None,
    }
}

fn setup(seed: u8) -> EngagementSetup {
    EngagementSetup {
        movement_hand: mixed_hand(),
        state_deck: babylon_practice_contract::state_deck(&county_side()),
        state_on_top: babylon_practice_contract::state_on_top(&county_side(), 1),
        key: [seed; 32],
    }
}

#[test]
fn replay_is_deterministic() {
    for seed in 0..32 {
        let first = babylon_practice_contract::replay_engagement(&setup(seed), &[], true)
            .expect("auto duel");
        let second = babylon_practice_contract::replay_engagement(&setup(seed), &[], true)
            .expect("auto duel");
        assert_eq!(first, second);
        assert!(first.result().is_some(), "an auto duel always finishes");
    }
}

#[test]
fn state_hand_is_six_cards_drawn_from_its_deck_and_all_it_holds_on_top() {
    let mut setup = setup(3);
    let spare = (60..66).map(|tag| thing(EngagementCardKind::Qrf, EngagementStrength::Heavy, tag));
    setup.state_deck.extend(spare);
    let progress =
        babylon_practice_contract::replay_engagement(&setup, &[], true).expect("auto duel");
    let (drawn, on_top) = progress.state_hand.split_at(ENGAGEMENT_HAND_MAX);
    for card in drawn {
        assert!(setup.state_deck.contains(card));
    }
    assert_eq!(on_top, setup.state_on_top.as_slice());
    let distinct: BTreeSet<_> = progress.state_hand.iter().map(|card| card.id).collect();
    assert_eq!(distinct.len(), progress.state_hand.len());
}

#[test]
fn passing_first_in_approach_aborts_cleanly() {
    let progress =
        babylon_practice_contract::replay_engagement(&setup(1), &[ENGAGEMENT_PASS], false)
            .expect("aborted");
    let result = progress.result().expect("finished");
    assert_eq!(result.outcome, EngagementOutcome::Aborted);
    assert_eq!(result.lost, Vec::new());
    assert_eq!(result.captured, Vec::new());
    assert_eq!(progress.turns.len(), 1);
}

#[test]
fn a_duel_waits_for_the_movement_and_resumes() {
    let setup = setup(5);
    let waiting =
        babylon_practice_contract::replay_engagement(&setup, &[], false).expect("waiting");
    match &waiting.status {
        EngagementStatus::AwaitingMovement { round, open } => {
            assert_eq!(*round, EngagementRound::Approach);
            assert_eq!(open.len(), setup.movement_hand.len());
        }
        EngagementStatus::Finished(_) => panic!("a duel with no plays cannot have finished"),
    }
    let mut plays = Vec::new();
    for _ in 0..ENGAGEMENT_PLAY_MAX {
        let progress = babylon_practice_contract::replay_engagement(&setup, &plays, false)
            .expect("legal plays");
        match progress.status {
            EngagementStatus::Finished(_) => return,
            EngagementStatus::AwaitingMovement { open, .. } => {
                plays.push(open.first().copied().unwrap_or(ENGAGEMENT_PASS));
            }
        }
    }
    panic!("the duel never finished");
}

#[test]
fn illegal_and_trailing_plays_are_refused() {
    let setup = setup(2);
    assert_eq!(
        babylon_practice_contract::replay_engagement(&setup, &[9], false),
        Err(EngagementError::IllegalPlay)
    );
    assert_eq!(
        babylon_practice_contract::replay_engagement(&setup, &[0, 0], false),
        Err(EngagementError::IllegalPlay)
    );
    assert_eq!(
        babylon_practice_contract::replay_engagement(&setup, &[ENGAGEMENT_PASS, 0], false),
        Err(EngagementError::TrailingPlays)
    );
    assert_eq!(
        babylon_practice_contract::replay_engagement(&setup, &[0], true),
        Err(EngagementError::AutoWithPlays)
    );
}

#[test]
fn malformed_hands_are_refused() {
    let mut empty = setup(1);
    empty.movement_hand.clear();
    assert_eq!(
        babylon_practice_contract::replay_engagement(&empty, &[], true),
        Err(EngagementError::HandSize)
    );
    let mut big = setup(1);
    big.movement_hand = (0..7)
        .map(|tag| person(EngagementCardKind::Cadre, EngagementStrength::Heavy, tag))
        .collect();
    assert_eq!(
        babylon_practice_contract::replay_engagement(&big, &[], true),
        Err(EngagementError::HandSize)
    );
    let mut wrong = setup(1);
    wrong.movement_hand.push(thing(
        EngagementCardKind::Patrol,
        EngagementStrength::Solid,
        40,
    ));
    assert_eq!(
        babylon_practice_contract::replay_engagement(&wrong, &[], true),
        Err(EngagementError::WrongSide)
    );
}

#[test]
fn overwhelming_force_annihilates_and_captures() {
    let side = EngagementStateSide {
        cases: Vec::new(),
        outside: Vec::new(),
        investigators: 0,
        ..county_side()
    };
    for seed in 0..16 {
        let setup = EngagementSetup {
            movement_hand: (0..6)
                .map(|tag| person(EngagementCardKind::Cadre, EngagementStrength::Heavy, tag))
                .collect(),
            state_deck: babylon_practice_contract::state_deck(&side),
            state_on_top: babylon_practice_contract::state_on_top(&side, 6),
            key: [seed; 32],
        };
        let progress =
            babylon_practice_contract::replay_engagement(&setup, &[0, 1, 2, 3, 4, 5], false)
                .expect("finished");
        let result = progress.result().expect("finished");
        assert!(result.decisive, "18 Street against at most 8 annihilates");
        assert_eq!(result.outcome, EngagementOutcome::Clean);
        let patrols_played = progress
            .turns
            .iter()
            .filter_map(|turn| turn.card)
            .filter(|card| card.kind == EngagementCardKind::Patrol)
            .count();
        assert_eq!(result.captured.len(), patrols_played);
        for card in &result.captured {
            assert_eq!(card.kind, EngagementCardKind::Captured);
            assert_eq!(card.strength, EngagementStrength::Thin);
            assert_eq!(card.side(), EngagementSide::Movement);
        }
    }
}

#[test]
fn outcomes_follow_the_rounds() {
    for seed in 0..=255 {
        let progress = babylon_practice_contract::replay_engagement(&setup(seed), &[], true)
            .expect("auto duel");
        let result = progress.result().expect("finished");
        let contact = progress
            .rounds
            .iter()
            .find(|(round, _)| *round == EngagementRound::Contact)
            .map(|(_, won)| *won);
        match result.outcome {
            EngagementOutcome::Aborted => panic!("the engine never refuses battle"),
            EngagementOutcome::Blown => assert_eq!(contact, Some(false)),
            EngagementOutcome::Clean => assert!(result.escaped && result.lost.is_empty()),
            EngagementOutcome::Costly => assert!(!result.escaped && !result.lost.is_empty()),
        }
        assert_eq!(result.escaped, result.lost.is_empty());
        for loss in &result.lost {
            // A member's card draws a fate, except the organizer's, who always slips away.
            assert_eq!(
                loss.fate.is_some(),
                loss.card.member.is_some() && loss.card.kind != EngagementCardKind::Organizer
            );
            if let Some(draw) = loss.draw {
                assert_eq!(
                    (draw.captured_weight, draw.killed_weight),
                    ENGAGEMENT_FATE_WEIGHTS
                );
            }
        }
        for turn in &progress.turns {
            if let Some(draw) = &turn.draw {
                assert!(draw.odds.iter().any(|row| row.act == EngagementAct::Pass));
                assert_eq!(
                    draw.total,
                    draw.odds.iter().map(|row| row.weight).sum::<u32>()
                );
            }
        }
        if !result.reserves_spent.is_empty() {
            assert_eq!(result.reserves_spent, vec![ForceKind::StatePolice]);
        }
    }
}

/// The organization comes through a City PD action only where the State failed at Contact and the
/// county did not read the action the State's way (the Word lane): a fight lost, refused, or won
/// on the street but lost in the county's reading proves nothing.
#[test]
fn only_a_fight_the_state_failed_and_the_county_did_not_read_its_way_comes_through() {
    let result = |outcome, word| EngagementResult {
        outcome,
        approach_won: false,
        decisive: false,
        escaped: outcome == EngagementOutcome::Clean,
        word,
        lost: vec![],
        captured: vec![],
        reserves_spent: vec![],
        readiness_played: 0,
    };
    for outcome in [
        EngagementOutcome::Clean,
        EngagementOutcome::Costly,
        EngagementOutcome::Blown,
        EngagementOutcome::Aborted,
    ] {
        for word in [
            EngagementWord::Won,
            EngagementWord::Even,
            EngagementWord::Lost,
        ] {
            let held = matches!(
                outcome,
                EngagementOutcome::Clean | EngagementOutcome::Costly
            );
            assert_eq!(
                result(outcome, word).came_through(),
                held && word != EngagementWord::Lost,
                "{outcome:?} with the Word {word:?}"
            );
        }
    }
}

fn count(cards: &[EngagementCard], kind: EngagementCardKind) -> usize {
    cards.iter().filter(|card| card.kind == kind).count()
}

#[test]
fn the_state_draws_officers_and_holds_what_it_knows_on_top() {
    let side = county_side();
    let drawn = babylon_practice_contract::state_deck(&side);
    assert_eq!(count(&drawn, EngagementCardKind::Patrol), 3);
    assert_eq!(count(&drawn, EngagementCardKind::Qrf), 1);
    assert_eq!(drawn.len(), 4, "nothing but officers is drawn");
    let sent = drawn
        .iter()
        .find(|card| card.kind == EngagementCardKind::Qrf)
        .expect("the state police");
    assert_eq!(sent.force, Some(ForceKind::StatePolice));
    assert_eq!(sent.people, ENGAGEMENT_RESERVE_PEOPLE_MAX);
    let on_top = babylon_practice_contract::state_on_top(&side, 0);
    assert_eq!(count(&on_top, EngagementCardKind::Investigator), 2);
    assert_eq!(count(&on_top, EngagementCardKind::Dossier), 1);
    assert_eq!(count(&on_top, EngagementCardKind::Narrative), 1);
    assert_eq!(on_top.len(), 4);
    let dossier = on_top
        .iter()
        .find(|card| card.kind == EngagementCardKind::Dossier)
        .expect("a dossier");
    assert_eq!(dossier.strength, EngagementStrength::Heavy);
    let ultra = babylon_practice_contract::state_on_top(
        &EngagementStateSide {
            ultra_left: true,
            ..county_side()
        },
        0,
    );
    assert_eq!(ultra.len(), on_top.len() + 1);
    for cards in [&drawn, &ultra] {
        assert!(cards.windows(2).all(|pair| pair[0].id < pair[1].id));
    }
}

#[test]
fn a_patrol_answers_each_of_the_first_two_cadre_and_none_where_the_police_are_not_paid() {
    let officers = |paid_bps, cadre| {
        let side = EngagementStateSide {
            paid_bps,
            ..county_side()
        };
        let of = |cards: Vec<EngagementCard>| {
            cards
                .iter()
                .filter(|card| card.kind == EngagementCardKind::Patrol)
                .map(|card| card.people)
                .sum::<u64>()
        };
        (
            of(babylon_practice_contract::state_deck(&side)),
            of(babylon_practice_contract::state_on_top(&side, cadre)),
        )
    };
    let whole = ENGAGEMENT_PAID_WHOLE_BPS;
    assert_eq!(
        [0, 1, 2, 3, 6].map(|cadre| officers(whole, cadre)),
        [(6, 0), (6, 2), (6, 4), (6, 4), (6, 4)]
    );
    // Whoever is paid for a part of its hours sends a whole shift or none, and whoever is paid nothing sends none.
    assert_eq!(officers(5_000, 2), (6, 4));
    assert_eq!(officers(0, 2), (0, 0));
}

/// Of a hundred fights, the shift is on duty for as many as the county pays for, and more pay never takes it off one.
#[test]
fn a_shift_answers_as_often_as_the_county_pays_for_it() {
    let on_duty = |paid_bps, fight: u16| {
        let mut key = [0; 32];
        key[..2].copy_from_slice(&fight.to_be_bytes());
        let side = EngagementStateSide {
            paid_bps,
            ..county_side()
        };
        let answering = side.answering(key);
        assert_eq!(
            EngagementStateSide {
                paid_bps,
                ..answering.clone()
            },
            side
        );
        match answering.paid_bps {
            0 => false,
            paid => {
                assert_eq!(paid, ENGAGEMENT_PAID_WHOLE_BPS);
                true
            }
        }
    };
    let fights = 0..4_000_u16;
    for (paid_bps, from, to) in [
        (0, 0, 0),
        (3_334, 1_240, 1_430),
        (5_000, 1_900, 2_100),
        (7_500, 2_910, 3_090),
        (ENGAGEMENT_PAID_WHOLE_BPS, 4_000, 4_000),
    ] {
        let came = fights.clone().filter(|fight| on_duty(paid_bps, *fight));
        assert!((from..=to).contains(&came.count()), "{paid_bps}");
    }
    assert!(fights
        .clone()
        .all(|fight| !on_duty(3_334, fight) || on_duty(5_000, fight)));
}

#[test]
fn a_case_counts_through_the_year_of_its_act_and_no_longer() {
    let filed = |observed_period, open| EngagementFileCase {
        case_id: [u8::try_from(observed_period).expect("small"); 32],
        observed_receipt: true,
        brings_officers: false,
        open,
        observed_period,
    };
    let held = |period| {
        babylon_practice_contract::state_on_top(
            &EngagementStateSide {
                period,
                cases: vec![filed(3, true), filed(4, false)],
                ..county_side()
            },
            0,
        )
    };
    assert_eq!(filed(3, true).last_period(), 15);
    let known = |period| {
        let cards = held(period);
        (
            count(&cards, EngagementCardKind::Dossier),
            count(&cards, EngagementCardKind::Narrative),
        )
    };
    assert_eq!([15, 16, 17].map(known), [(1, 1), (0, 1), (0, 0)]);
}

#[test]
fn closed_cases_tell_one_story_and_the_file_shows_its_acts_before_its_notices() {
    let side = EngagementStateSide {
        cases: (0..9)
            .map(|tag| EngagementFileCase {
                case_id: [tag; 32],
                observed_receipt: tag % 2 == 1,
                brings_officers: tag % 2 == 1,
                open: tag < 6,
                observed_period: 7 - u64::from(tag % 4),
            })
            .collect(),
        ..county_side()
    };
    let cards = babylon_practice_contract::state_on_top(&side, 0);
    assert_eq!(count(&cards, EngagementCardKind::Narrative), 1);
    let heavy = cards
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Dossier)
        .filter(|card| card.strength == EngagementStrength::Heavy)
        .count();
    assert_eq!(count(&cards, EngagementCardKind::Dossier), 4);
    assert_eq!(heavy, 3, "all three open cases that document an act");
}

#[test]
fn each_documented_act_brings_officers_from_outside_in_turn_less_those_still_away() {
    use ForceKind::{Federal, StatePolice};
    let forces = [(StatePolice, 40), (Federal, 9)];
    let sent = |acts, away: &[(ForceKind, u64)]| {
        babylon_practice_contract::outside_forces(&forces, acts, |kind| {
            away.iter()
                .filter(|(force, _)| *force == kind)
                .map(|(_, cards)| *cards)
                .sum()
        })
        .iter()
        .map(|row| (row.force, row.cards))
        .collect::<Vec<_>>()
    };
    assert_eq!(sent(0, &[]), vec![]);
    assert_eq!(sent(1, &[]), vec![(StatePolice, 1)]);
    assert_eq!(sent(2, &[]), vec![(StatePolice, 1), (Federal, 1)]);
    assert_eq!(sent(3, &[]), vec![(StatePolice, 2), (Federal, 1)]);
    for acts in 4..8 {
        assert_eq!(sent(acts, &[]), vec![(StatePolice, 2), (Federal, 2)]);
    }
    assert_eq!(sent(2, &[(StatePolice, 1)]), vec![(Federal, 1)]);
    assert_eq!(
        sent(3, &[(StatePolice, 1)]),
        vec![(StatePolice, 1), (Federal, 1)]
    );
    assert_eq!(
        babylon_practice_contract::outside_forces(&[], 3, |_| 0),
        vec![],
        "a campaign that carries no other force is sent none"
    );
}

#[test]
fn ultra_left_counts_recent_fights() {
    assert!(!babylon_practice_contract::ultra_left(&[1, 2, 3, 4], 10));
    assert!(babylon_practice_contract::ultra_left(&[1, 2, 3, 4, 5], 10));
    assert!(!babylon_practice_contract::ultra_left(&[1, 2, 3, 4, 5], 20));
    assert!(!babylon_practice_contract::ultra_left(
        &[10, 11, 12, 13, 14],
        10
    ));
}

fn roster() -> OrganizationRoster {
    let organization = 42;
    let mut members = BTreeMap::new();
    for member in [
        OrganizationMember::new(organization, [1; 32], 0, MemberRole::Organizer, 10),
        OrganizationMember::new(organization, [2; 32], 1, MemberRole::Cadre, 10),
        OrganizationMember::new(organization, [3; 32], 1, MemberRole::Cadre, 10),
        OrganizationMember::new(organization, [4; 32], 2, MemberRole::Supporter, 5),
        OrganizationMember::slice_of(
            organization,
            [5; 32],
            MemberSlice {
                site_id: [6; 32],
                unit_id: [7; 32],
                households: 12,
                invited_period: 3,
                apart: None,
            },
            3,
        ),
    ] {
        members.insert(member.id, member);
    }
    OrganizationRoster::new(organization, 40, members).expect("a valid roster")
}

#[test]
fn movement_deck_reads_the_organizing_layer() {
    let roster = roster();
    let held = OrganizationMember::new(42, [3; 32], 1, MemberRole::Cadre, 10).id;
    let unavailable: BTreeSet<_> = [held].into_iter().collect();
    let investigated = [OrganizerInvestigatedWorkplace {
        workplace: OrganizerStrikeTerms {
            site_id: [8; 32],
            unit_id: [9; 32],
        },
        period: 2,
    }];
    let captured = [thing(
        EngagementCardKind::Captured,
        EngagementStrength::Thin,
        77,
    )];
    let deck = babylon_practice_contract::movement_deck(
        &roster,
        &unavailable,
        &investigated,
        9,
        1,
        &captured,
        &[],
    );
    let count = |kind| deck.iter().filter(|card| card.kind == kind).count();
    assert_eq!(count(EngagementCardKind::Organizer), 1);
    assert_eq!(
        count(EngagementCardKind::Cadre),
        1,
        "the held cadre is not dealt"
    );
    assert_eq!(count(EngagementCardKind::Supporter), 1);
    assert_eq!(count(EngagementCardKind::Workplace), 1);
    assert_eq!(count(EngagementCardKind::Investigation), 1);
    assert_eq!(
        count(EngagementCardKind::Readiness),
        2,
        "9 units make two cards"
    );
    assert_eq!(count(EngagementCardKind::Captured), 1);
    let slice = deck
        .iter()
        .find(|card| card.kind == EngagementCardKind::Workplace)
        .expect("the slice");
    assert_eq!(slice.strength, EngagementStrength::Heavy);
    assert_eq!(slice.people, 12);
    assert!(deck
        .iter()
        .all(|card| card.side() == EngagementSide::Movement));
    assert!(deck.windows(2).all(|pair| pair[0].id < pair[1].id));
}

#[test]
fn households_standing_with_the_movement_give_it_sanctuary() {
    let sanctuary = [
        EngagementSanctuary {
            household: [5; 32],
            persons: 2,
            of: 90,
            county: *b"26163",
        },
        EngagementSanctuary {
            household: [6; 32],
            persons: 40,
            of: 50,
            county: *b"26163",
        },
        EngagementSanctuary {
            household: [7; 32],
            persons: 0,
            of: 70,
            county: *b"26163",
        },
        EngagementSanctuary {
            household: [8; 32],
            persons: 30,
            of: 60,
            county: *b"26163",
        },
    ];
    let deck = babylon_practice_contract::movement_deck(
        &roster(),
        &BTreeSet::new(),
        &[],
        0,
        1,
        &[],
        &sanctuary,
    );
    let mut cards: Vec<_> = deck
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Sanctuary)
        .map(|card| {
            (
                card.people,
                card.strength,
                card.lane(),
                card.side(),
                card.member,
            )
        })
        .collect();
    cards.sort_unstable_by_key(|card| card.0);
    assert_eq!(
        cards,
        vec![
            (
                2,
                EngagementStrength::Thin,
                EngagementLane::Eyes,
                EngagementSide::Movement,
                None
            ),
            (
                30,
                EngagementStrength::Solid,
                EngagementLane::Eyes,
                EngagementSide::Movement,
                None
            ),
            (
                40,
                EngagementStrength::Heavy,
                EngagementLane::Eyes,
                EngagementSide::Movement,
                None
            ),
        ],
        "a household with no one standing with the movement shelters no one"
    );
    let again = babylon_practice_contract::movement_deck(
        &roster(),
        &BTreeSet::new(),
        &[],
        0,
        1,
        &[],
        &sanctuary,
    );
    assert_eq!(deck, again, "the same households deal the same cards");
}

#[test]
fn the_movement_deck_deals_at_most_four_sanctuary_cards_from_the_pools_with_the_most() {
    let sanctuary: Vec<EngagementSanctuary> = (1..=7)
        .map(|byte| EngagementSanctuary {
            household: [byte; 32],
            persons: u64::from(byte) * 10,
            of: 100,
            county: *b"26163",
        })
        .collect();
    let deck = babylon_practice_contract::movement_deck(
        &roster(),
        &BTreeSet::new(),
        &[],
        0,
        1,
        &[],
        &sanctuary,
    );
    let mut persons: Vec<u64> = deck
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Sanctuary)
        .map(|card| card.people)
        .collect();
    persons.sort_unstable();
    assert_eq!(
        persons,
        vec![40, 50, 60, 70],
        "the four pools with the most persons standing with the movement"
    );
    assert_eq!(
        babylon_practice_contract::ENGAGEMENT_SANCTUARY_CARDS_MAX,
        babylon_practice_contract::ENGAGEMENT_INFORMANT_CARDS_MAX,
        "Sanctuary is capped like the State's informants"
    );
}

#[test]
fn households_city_pd_runs_informants_from_sit_at_the_states_table() {
    let pool = |tag: u8, persons: u64, of: u64| EngagementInformant {
        household: [tag; 32],
        persons,
        of,
        county: *b"26163",
    };
    let side = EngagementStateSide {
        informants: vec![
            pool(5, 2, 90),
            pool(6, 40, 50),
            pool(7, 0, 70),
            pool(8, 30, 60),
        ],
        ..county_side()
    };
    let deck = babylon_practice_contract::state_on_top(&side, 0);
    let without = babylon_practice_contract::state_on_top(&county_side(), 0);
    assert_eq!(
        deck.len(),
        without.len() + 3,
        "a pool of no one gives no card"
    );
    let mut cards: Vec<_> = deck
        .iter()
        .filter(|card| card.kind == EngagementCardKind::Informant)
        .map(|card| {
            (
                card.people,
                card.strength,
                card.lane(),
                card.side(),
                card.force,
                card.member,
            )
        })
        .collect();
    cards.sort_unstable_by_key(|card| card.0);
    let eyes = |people, strength| {
        (
            people,
            strength,
            EngagementLane::Eyes,
            EngagementSide::State,
            Some(ForceKind::CityPd),
            None,
        )
    };
    assert_eq!(
        cards,
        vec![
            eyes(2, EngagementStrength::Thin),
            eyes(30, EngagementStrength::Solid),
            eyes(40, EngagementStrength::Heavy),
        ],
        "the share who would inform sets the word, the persons the number"
    );
    assert_eq!(deck, babylon_practice_contract::state_on_top(&side, 0));
    assert!(deck.windows(2).all(|pair| pair[0].id < pair[1].id));
    let crowded = EngagementStateSide {
        informants: (0..10).map(|tag| pool(tag, 10, 20)).collect(),
        ..county_side()
    };
    assert_eq!(
        babylon_practice_contract::state_on_top(&crowded, 0)
            .iter()
            .filter(|card| card.kind == EngagementCardKind::Informant)
            .count(),
        babylon_practice_contract::ENGAGEMENT_INFORMANT_CARDS_MAX,
        "the deck holds at most the file cards' cap of informants"
    );
}
