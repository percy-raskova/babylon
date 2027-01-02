//! The typed panels of a god-mode event page: City PD's ranking behind a detention, and the
//! formula behind an adoption of a node of the State's tree.
use crate::navigation::GodMode;
use crate::organizer::event_page::{self, PeriodRecord};
use babylon_persistence::CampaignNames;
use babylon_practice_contract::{
    CausalEvent, CityPdDecision, CityPdDecisionReceipt, CityPdDetentionIntent, DecisionKind,
    DetentionDecisionBody, DetentionDraw, DrawOdds, DrawOutcomeOdds, EventActor, EventCause,
    EventCost, EventDecision, EventKind, EventTarget, ForceKind, PendingDetention, PerceivedThreat,
    RankedParticipant, StateTreeDecisionBasis, StateTreeMemory,
};
use serde_json::json;

const RANKING: [u8; 32] = [0x1a; 32];
const TREE: [u8; 32] = [0x2b; 32];
const VISIT: [u8; 32] = [0x3c; 32];

fn act(ordinal: u32, digest: [u8; 32]) -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::StateApparatus(4)),
        cell: None,
        practice: None,
        target: Some(EventTarget::Actor(EventActor::StateApparatus(4))),
        site: None,
        causes: vec![EventCause::Decision(digest)],
        draws: vec![],
        writes: vec![],
        cost: EventCost {
            hours: 40,
            money_micros: 960_000_000,
        },
        period: 15,
        ordinal,
    }
}

fn ranked(byte: u8, documented_ties: u64, new_acts: u64) -> RankedParticipant {
    RankedParticipant {
        participant_id: [byte; 32],
        organization_id: 90,
        documented_ties,
        recent_records: new_acts,
        new_ties: 1,
        new_acts,
        former_member: false,
    }
}

/// City PD detains the member `chosen` from a ranking of three, two of them tied.
fn pending(chosen: u8) -> PendingDetention {
    PendingDetention {
        decision: CityPdDecisionReceipt {
            decision_id: [0x77; 32],
            campaign_id: [0x01; 16],
            actor_id: 4,
            period: 14,
            decision_basis_digest: [0x78; 32],
            decision: CityPdDecision::Detain(CityPdDetentionIntent {
                intent_id: [0x79; 32],
                schema_version: 3,
                campaign_id: [0x01; 16],
                actor_id: 4,
                authority_id: [0x02; 16],
                config_digest: [0x7a; 32],
                target_member_id: [chosen; 32],
                organization_id: 90,
                ranking_digest: RANKING,
                source_period: 14,
                resolve_period: 15,
                price_hours: 24,
                price_micros: 576_000_000,
            }),
            roll: None,
        },
        ranking: vec![ranked(0xa1, 5, 2), ranked(0xb2, 3, 1), ranked(0xc3, 3, 0)],
        available: EventCost {
            hours: 120,
            money_micros: 2_880_000_000,
        },
    }
}

fn detention_decision(chosen: u8) -> EventDecision {
    EventDecision::from_body(RANKING, DecisionKind::CityPdDecision, &pending(chosen))
        .expect("a JSON body")
}

/// The detention decision as City PD's period files it: the ranking and the odds of `odds`.
fn detention_decision_with(odds: Vec<DrawOdds>) -> EventDecision {
    EventDecision::from_body(
        RANKING,
        DecisionKind::CityPdDecision,
        &DetentionDecisionBody::new(&pending(0xa1), odds),
    )
    .expect("a JSON body")
}

/// The odds of a detention's length that drew `periods`.
fn length_odds(periods: u64) -> DrawOdds {
    babylon_practice_contract::detention_length_odds(DetentionDraw {
        periods,
        drawn: periods - 1,
    })
}

fn tree_decision(memory: StateTreeMemory) -> EventDecision {
    let threat_now = PerceivedThreat {
        open_cases: 1,
        known_members: 9,
        public_acts_last_13: 0,
    };
    let basis = StateTreeDecisionBasis {
        threat_now: &threat_now,
        memory: &memory,
        payer: ForceKind::CityPd,
        available: EventCost {
            hours: 160,
            money_micros: 3_840_000_000,
        },
    };
    EventDecision::from_body(TREE, DecisionKind::StateTreeDecision, &basis.body())
        .expect("a JSON body")
}

fn page(events: &[CausalEvent], decisions: &[EventDecision], god_mode: GodMode) -> String {
    event_page::page(
        &PeriodRecord {
            period: 15,
            events,
            decisions,
            names: &CampaignNames::default(),
        },
        None,
        god_mode,
    )
}

fn assert_lines(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(
            text.lines().any(|found| found.trim_start() == *line),
            "{line:?} is missing: {text}"
        );
    }
}

#[test]
fn a_detention_shows_who_was_chosen_from_the_ranking_in_order() {
    let text = page(&[act(0, RANKING)], &[detention_decision(0xa1)], GodMode::On);
    assert_lines(
        &text,
        &[
            "WHO WAS CHOSEN",
            "City PD ranks the members its file documents by their documented ties, most first, and a tie breaks to the lower member id. It takes the first whose public acts outrun the new ties that watching them brings.",
            "1 · Leslie Anvil · organization 90 · 5 documented ties · in the last 3 periods 1 new tie and 2 public acts · CHOSEN",
            "2 · Rowan Kiln · organization 90 · 3 documented ties · in the last 3 periods 1 new tie and 1 public act",
            "3 · Avery Arrow · organization 90 · 3 documented ties · in the last 3 periods 1 new tie and 0 public acts",
            "Decided at the close of period 14 · the detention begins in period 15",
            "Price · 24 hours and $576.00 · the force had 120 hours and $2,880",
        ],
    );
    assert_eq!(text.matches("· CHOSEN").count(), 1, "{text}");
    // The typed panel stands in place of the generic dump of the same body.
    assert!(!text.contains("ranking[0].documented_ties"), "{text}");
}

#[test]
fn a_chosen_member_the_ranking_does_not_hold_is_said_and_no_row_is_marked() {
    let text = page(&[act(0, RANKING)], &[detention_decision(0xee)], GodMode::On);
    assert_eq!(text.matches("· CHOSEN").count(), 0, "{text}");
    assert_lines(
        &text,
        &["The ranking does not hold the member the decision names, Rene Cable."],
    );
}

#[test]
fn an_adoption_shows_the_formula_and_the_threat_now_against_the_last_adoption() {
    let memory = StateTreeMemory {
        threat_at_last_adoption: PerceivedThreat {
            open_cases: 0,
            known_members: 7,
            public_acts_last_13: 0,
        },
        last_adoption_period: Some(9),
    };
    let text = page(&[act(0, TREE)], &[tree_decision(memory)], GodMode::On);
    assert_lines(
        &text,
        &[
            "FORMULA",
            "The State adopts the next node when the perceived threat is greater than at its last adoption, in the product order (no count lower, at least one higher), and the force's paid hours and money cover the node's cost plus its upkeep.",
            "Threat · at the last adoption, in period 9 → now",
            "Open cases · 0 → 1 · higher",
            "Known members · 7 → 9 · higher",
            "Public acts documented in the last 13 turns · 0 → 0 · the same",
            "The threat has grown: no count is lower and 2 are higher.",
            "The force had · 160 hours and $3,840",
        ],
    );
    assert!(!text.contains("remembered_open_cases"), "{text}");

    // The opening: the State has adopted nothing, and its memory is the zero threat.
    let text = page(
        &[act(0, TREE)],
        &[tree_decision(StateTreeMemory::default())],
        GodMode::On,
    );
    assert_lines(
        &text,
        &[
            "Threat · at the opening, before any adoption → now",
            "Known members · 0 → 9 · higher",
        ],
    );
}

#[test]
fn another_city_pd_decision_keeps_the_generic_fields() {
    let visit = EventDecision::from_body(
        VISIT,
        DecisionKind::CityPdDecision,
        &json!({"decision": {"kind": "no_cases"}, "period": 14}),
    )
    .expect("a JSON body");
    let text = page(&[act(0, VISIT)], &[visit], GodMode::On);
    assert_lines(&text, &["decision.kind · no_cases", "period · 14"]);
    assert!(!text.contains("WHO WAS CHOSEN"), "{text}");
}

#[test]
fn outside_god_mode_no_ranking_and_no_formula_shows() {
    let text = page(
        &[act(0, RANKING), act(1, TREE)],
        &[
            detention_decision(0xa1),
            tree_decision(StateTreeMemory::default()),
        ],
        GodMode::Off,
    );
    for hidden in [
        "WHO WAS CHOSEN",
        "FORMULA",
        "a1a1a1a1",
        "documented",
        "Threat",
    ] {
        assert!(!text.contains(hidden), "{hidden:?} leaks: {text}");
    }
}

#[test]
fn a_detention_shows_the_odds_of_its_length_and_the_length_drawn() {
    let text = page(
        &[act(0, RANKING)],
        &[detention_decision_with(vec![length_odds(2)])],
        GodMode::On,
    );
    assert_lines(
        &text,
        &[
            "WHO WAS CHOSEN",
            "1 · Leslie Anvil · organization 90 · 5 documented ties · in the last 3 periods 1 new tie and 2 public acts · CHOSEN",
            "ODDS",
            "Length of the detention · drawn from the campaign's seed, keyed by the session, the period and the member · draw detention-length",
            "1 period · 1 in 3 · 33.33%",
            "2 periods · 1 in 3 · 33.33% · DRAWN",
            "3 periods · 1 in 3 · 33.33%",
        ],
    );
    assert_eq!(text.matches("· DRAWN").count(), 1, "{text}");
    // The odds follow the ranking, and the typed panel stands in place of the generic fields.
    assert!(
        text.find("WHO WAS CHOSEN") < text.find("ODDS"),
        "the ranking comes first: {text}"
    );
    assert!(!text.contains("odds[0]"), "{text}");
}

#[test]
fn a_detention_body_with_no_odds_shows_no_odds_section() {
    let text = page(&[act(0, RANKING)], &[detention_decision(0xa1)], GodMode::On);
    assert_lines(&text, &["WHO WAS CHOSEN"]);
    assert!(!text.contains("ODDS"), "{text}");
    let bare = page(
        &[act(0, RANKING)],
        &[detention_decision_with(vec![])],
        GodMode::On,
    );
    assert_eq!(bare, text, "a body that records no odds is the old body");
}

#[test]
fn a_draw_the_client_has_no_words_for_shows_its_slot_and_exact_fractions() {
    let odds = DrawOdds {
        slot: "some-later-draw".to_owned(),
        outcomes: vec![
            DrawOutcomeOdds {
                outcome: 0,
                numerator: 5,
                denominator: 8,
            },
            DrawOutcomeOdds {
                outcome: 7,
                numerator: 3,
                denominator: 8,
            },
        ],
        drawn: 0,
    };
    let text = page(
        &[act(0, RANKING)],
        &[detention_decision_with(vec![length_odds(1), odds])],
        GodMode::On,
    );
    assert_eq!(text.matches("ODDS").count(), 1, "one section: {text}");
    assert_lines(
        &text,
        &[
            "1 period · 1 in 3 · 33.33% · DRAWN",
            "Draw some-later-draw",
            "Outcome 0 · 5 in 8 · 62.50% · DRAWN",
            "Outcome 7 · 3 in 8 · 37.50%",
        ],
    );
}

#[test]
fn odds_that_are_no_whole_distribution_are_shown_as_stored_and_said_to_be_so() {
    let mut odds = length_odds(3);
    odds.outcomes.pop();
    let text = page(
        &[act(0, RANKING)],
        &[detention_decision_with(vec![odds])],
        GodMode::On,
    );
    assert_lines(
        &text,
        &[
            "1 period · 1 in 3 · 33.33%",
            "2 periods · 1 in 3 · 33.33%",
            "These odds are shown as stored. They are not a whole distribution.",
        ],
    );
    assert_eq!(text.matches("· DRAWN").count(), 0, "{text}");
}

#[test]
fn outside_god_mode_no_odds_show() {
    let text = page(
        &[act(0, RANKING)],
        &[detention_decision_with(vec![length_odds(2)])],
        GodMode::Off,
    );
    for hidden in ["ODDS", "1 in 3", "33.33%", "DRAWN", "detention-length"] {
        assert!(!text.contains(hidden), "{hidden:?} leaks: {text}");
    }
}
