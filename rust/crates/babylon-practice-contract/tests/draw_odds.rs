//! The odds a keyed draw was taken from, as a decision body records them (ADR340 D4, PER-403).

use std::collections::BTreeSet;

use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    CityPdDecision, CityPdDecisionReceipt, CityPdDetentionIntent, DetentionDecisionBody,
    DetentionDraw, DrawOdds, DrawOddsError, DrawOutcomeOdds, EventCost, PendingDetention,
    RankedParticipant, CITY_PD_DETENTION_SCHEMA_VERSION, DETENTION_LENGTH_SLOT,
    DETENTION_LONGEST_PERIODS,
};

fn third(outcome: u64) -> DrawOutcomeOdds {
    DrawOutcomeOdds {
        outcome,
        numerator: 1,
        denominator: 3,
    }
}

fn pending() -> PendingDetention {
    PendingDetention {
        decision: CityPdDecisionReceipt {
            decision_id: [0x77; 32],
            campaign_id: [0x01; 16],
            actor_id: 4,
            period: 14,
            decision_basis_digest: [0x78; 32],
            decision: CityPdDecision::Detain(CityPdDetentionIntent {
                intent_id: [0x79; 32],
                schema_version: CITY_PD_DETENTION_SCHEMA_VERSION,
                campaign_id: [0x01; 16],
                actor_id: 4,
                authority_id: [0x02; 16],
                config_digest: [0x7a; 32],
                target_member_id: [0xa1; 32],
                organization_id: 90,
                ranking_digest: [0x1a; 32],
                source_period: 14,
                resolve_period: 15,
                price_hours: 24,
                price_micros: 576_000_000,
            }),
            roll: None,
        },
        ranking: vec![RankedParticipant {
            participant_id: [0xa1; 32],
            organization_id: 90,
            documented_ties: 5,
            recent_records: 0,
            new_ties: 0,
            new_acts: 1,
            former_member: false,
        }],
        available: EventCost {
            hours: 120,
            money_micros: 2_880_000_000,
        },
    }
}

#[test]
fn a_detention_length_is_one_of_three_lengths_at_one_in_three_each() {
    let odds = practice_contract::detention_length_odds(DetentionDraw {
        periods: 2,
        drawn: 4,
    });
    assert_eq!(
        odds,
        DrawOdds {
            slot: DETENTION_LENGTH_SLOT.to_owned(),
            outcomes: vec![third(1), third(2), third(3)],
            drawn: 2,
        }
    );
    assert_eq!(odds.validate(), Ok(()));
    // The stream refuses the one value that would make the lengths unequal, so the values it
    // accepts split into three classes of one size: the fraction is exact, not rounded.
    assert_eq!(DETENTION_LONGEST_PERIODS, 3);
    assert_eq!(u64::MAX % DETENTION_LONGEST_PERIODS, 0);
}

#[test]
fn the_odds_of_a_real_draw_name_the_length_it_drew() {
    let session = ReplaySessionId::try_from("draw-odds").expect("a session");
    let mut lengths = BTreeSet::new();
    for member in 0..32_u8 {
        let draw = practice_contract::draw_detention_length(
            &session,
            ReplaySeed::new(319),
            5,
            [member; 32],
        )
        .expect("the draw is keyed");
        let odds = practice_contract::detention_length_odds(draw);
        assert_eq!(odds.drawn, draw.periods);
        assert_eq!(odds.validate(), Ok(()));
        lengths.insert(draw.periods);
    }
    assert_eq!(
        lengths.into_iter().collect::<Vec<_>>(),
        vec![1, 2, 3],
        "the keyed draws reach each outcome the odds name and no other"
    );
}

#[test]
fn odds_that_are_no_whole_distribution_are_refused() {
    let whole = DrawOdds {
        slot: "a-draw".to_owned(),
        outcomes: vec![
            DrawOutcomeOdds {
                outcome: 0,
                numerator: 1,
                denominator: 2,
            },
            DrawOutcomeOdds {
                outcome: 1,
                numerator: 1,
                denominator: 3,
            },
            DrawOutcomeOdds {
                outcome: 2,
                numerator: 1,
                denominator: 6,
            },
        ],
        drawn: 1,
    };
    assert_eq!(whole.validate(), Ok(()), "unlike fractions sum exactly");
    let with = |change: &dyn Fn(&mut DrawOdds)| {
        let mut odds = whole.clone();
        change(&mut odds);
        odds.validate()
    };
    assert_eq!(
        with(&|odds| odds.outcomes.clear()),
        Err(DrawOddsError::NoOutcome)
    );
    assert_eq!(with(&|odds| odds.slot.clear()), Err(DrawOddsError::NoSlot));
    assert_eq!(
        with(&|odds| odds.outcomes[0].denominator = 0),
        Err(DrawOddsError::Fraction)
    );
    assert_eq!(
        with(&|odds| odds.outcomes[0].numerator = 0),
        Err(DrawOddsError::Fraction),
        "an outcome that cannot be drawn is not listed"
    );
    assert_eq!(
        with(&|odds| odds.outcomes[0].numerator = 3),
        Err(DrawOddsError::Fraction),
        "no outcome is more than certain"
    );
    assert_eq!(
        with(&|odds| odds.outcomes[2].outcome = 1),
        Err(DrawOddsError::OutcomeOrder),
        "outcomes are listed once, in order"
    );
    assert_eq!(
        with(&|odds| odds.outcomes[2].denominator = 7),
        Err(DrawOddsError::NotWhole)
    );
    assert_eq!(
        with(&|odds| odds.drawn = 9),
        Err(DrawOddsError::DrawnNotListed)
    );
    assert_eq!(
        with(&|odds| {
            odds.outcomes[0].denominator = u64::MAX;
            odds.outcomes[1].denominator = u64::MAX - 1;
            odds.outcomes[2].denominator = u64::MAX - 2;
        }),
        Err(DrawOddsError::Arithmetic)
    );
}

#[test]
fn a_body_without_odds_keeps_the_bytes_a_pending_detention_stores() {
    let pending = pending();
    let stored = serde_json::to_vec(&pending).expect("the pending detention is JSON");
    let bare = DetentionDecisionBody::new(&pending, vec![]);
    assert_eq!(
        serde_json::to_vec(&bare).expect("the body is JSON"),
        stored,
        "the optional field is not written, so a body with no odds is byte for byte the old body"
    );
    assert_eq!(
        serde_json::from_slice::<DetentionDecisionBody>(&stored).expect("an old body reads"),
        bare
    );

    let odds = practice_contract::detention_length_odds(DetentionDraw {
        periods: 3,
        drawn: 2,
    });
    let body = DetentionDecisionBody::new(&pending, vec![odds.clone()]);
    let bytes = serde_json::to_vec(&body).expect("the body is JSON");
    assert!(
        bytes.starts_with(&stored[..stored.len() - 1]),
        "the odds follow the fields the body already had"
    );
    let text = String::from_utf8(bytes.clone()).expect("JSON is text");
    assert!(
        text.ends_with(
            r#","odds":[{"slot":"detention-length","outcomes":[{"outcome":1,"numerator":1,"denominator":3},{"outcome":2,"numerator":1,"denominator":3},{"outcome":3,"numerator":1,"denominator":3}],"drawn":3}]}"#
        ),
        "{text}"
    );
    let read: DetentionDecisionBody = serde_json::from_slice(&bytes).expect("the body reads");
    assert_eq!(read, body);
    assert_eq!(read.pending(), pending);
    assert_eq!(read.odds, vec![odds]);
}
