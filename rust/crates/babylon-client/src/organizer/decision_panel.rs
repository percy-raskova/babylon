//! The typed panels of a god-mode event page (ADR340, ADR344, PER-403).
//!
//! In god mode a decision shows its stored body. Two bodies have a panel of their own.
//! City PD's decision to detain stores the ranking it chose from, so the page shows "Who was
//! chosen". Its resolution drew the detention's length, and the body stores the odds of that
//! draw, so the page shows "Odds" after the ranking (ADR340 D4). The State's decision to adopt
//! a tree node stores the threat it perceived and the threat it remembers, so the page shows
//! "Formula". The county's government bodies (a count, the incumbents' filing, a roll call, a
//! row of law and a lapsed motion) open on their rows (`county_government_panel`). Any other body
//! keeps the generic list of its fields, and so does a body that does not parse.
//!
//! The event page asks for a panel in god mode only, so odds never show outside it.
//!
//! This module is pure: it reads no resource and no database.
use crate::human_numbers;
use babylon_persistence::runtime_session::OrganizationMemberId;
use babylon_practice_contract::{
    CityPdDecision, DecisionKind, DetentionDecisionBody, DrawOdds, EventCost, EventDecision,
    ForceDecisionBody, PendingDetention, PerceivedThreat, DETENTION_LENGTH_SLOT,
    DETENTION_WATCH_PERIODS,
};
use serde::Deserialize;
use std::cmp::Ordering;
use std::fmt::Write as _;

/// The panel of `decision`, each line indented as a field of a body is, or `None` for a body
/// that has no panel of its own.
pub(super) fn panel(decision: &EventDecision) -> Option<String> {
    match decision.kind {
        DecisionKind::CityPdDecision => {
            serde_json::from_slice::<DetentionDecisionBody>(&decision.body_json)
                .ok()
                .and_then(|body| {
                    let mut text = who_was_chosen(&body.pending(), RANKING_RULE)?;
                    text.push_str(&odds(&body.odds));
                    Some(text)
                })
        }
        // A state or federal force's detention body is City PD's with the force (ADR347 C.8).
        DecisionKind::ForceDecision => {
            serde_json::from_slice::<ForceDecisionBody>(&decision.body_json)
                .ok()
                .and_then(|body| {
                    let mut text = who_was_chosen(&body.pending(), FORCE_RANKING_RULE)?;
                    text.push_str(&odds(&body.odds));
                    Some(text)
                })
        }
        DecisionKind::StateTreeDecision => {
            serde_json::from_slice::<StateTreeBody>(&decision.body_json)
                .ok()
                .map(|body| formula(&body))
        }
        DecisionKind::CountyBudgetVote => super::county_budget_panel::panel(decision),
        DecisionKind::CountyDebtDecision => super::county_debt_panel::panel(decision),
        DecisionKind::LandlordDecision => super::tenants::landlord_panel(decision),
        DecisionKind::CountyElection
        | DecisionKind::CountyFiling
        | DecisionKind::CountyRollCall
        | DecisionKind::CountyLaw
        | DecisionKind::CountyMotionLapsed => super::county_government_panel::panel(decision),
        DecisionKind::OrganizationMembership
        | DecisionKind::OrganizerCommitment
        | DecisionKind::OrganizerStandingWork => None,
    }
}

fn line(text: &mut String, words: &str) {
    let _ = write!(text, "\n    {words}");
}

fn counted(count: u64, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 { one } else { many }
    )
}

fn cost_words(cost: EventCost) -> String {
    format!(
        "{} and {}",
        counted(cost.hours, "hour", "hours"),
        human_numbers::money(cost.money_micros)
    )
}

fn member(id: [u8; 32]) -> String {
    OrganizationMemberId::from_bytes(id).party_name()
}

const RANKING_RULE: &str = "City PD ranks the members its file documents by their documented ties, most first, and a tie breaks to the lower member id. It takes the first whose public acts outrun the new ties that watching them brings.";

/// The state and federal forces keep the rule they had (ADR347 C.4).
const FORCE_RANKING_RULE: &str = "The force ranks the members the file documents by their documented ties, most first, and takes the first. A tie breaks to the lower member id.";

/// The ranking a force detained from, in its stored order, with the chosen member marked.
/// `None` when the body's decision is not a detention.
fn who_was_chosen(pending: &PendingDetention, rule: &str) -> Option<String> {
    let CityPdDecision::Detain(intent) = &pending.decision.decision else {
        return None;
    };
    let mut text = String::new();
    line(&mut text, "WHO WAS CHOSEN");
    line(&mut text, rule);
    for (index, row) in pending.ranking.iter().enumerate() {
        let chosen = if row.participant_id == intent.target_member_id {
            " · CHOSEN"
        } else {
            ""
        };
        line(
            &mut text,
            &format!(
                "{} · {} · organization {} · {} · in the last {DETENTION_WATCH_PERIODS} periods {} and {}{chosen}",
                index + 1,
                member(row.participant_id),
                row.organization_id,
                counted(row.documented_ties, "documented tie", "documented ties"),
                counted(row.new_ties, "new tie", "new ties"),
                counted(row.new_acts, "public act", "public acts"),
            ),
        );
    }
    if !pending
        .ranking
        .iter()
        .any(|row| row.participant_id == intent.target_member_id)
    {
        line(
            &mut text,
            &format!(
                "The ranking does not hold the member the decision names, {}.",
                member(intent.target_member_id)
            ),
        );
    }
    line(
        &mut text,
        &format!(
            "Decided at the close of period {} · the detention begins in period {}",
            intent.source_period, intent.resolve_period
        ),
    );
    line(
        &mut text,
        &format!(
            "Price · {} · the force had {}",
            cost_words(EventCost {
                hours: intent.price_hours,
                money_micros: intent.price_micros,
            }),
            cost_words(pending.available)
        ),
    );
    Some(text)
}

const LENGTH_DRAW: &str = "Length of the detention · drawn from the campaign's seed, keyed by the session, the period and the member";

/// The words of one outcome of the draw `slot`: a detention's length in periods, or else the
/// outcome's own number.
fn outcome_words(slot: &str, outcome: u64) -> String {
    if slot == DETENTION_LENGTH_SLOT {
        counted(outcome, "period", "periods")
    } else {
        format!("Outcome {outcome}")
    }
}

/// A chance as the stored fraction and as a percentage cut to two places, with no rounding up.
fn chance_words(numerator: u64, denominator: u64) -> String {
    let fraction = format!(
        "{} in {}",
        human_numbers::grouped(u128::from(numerator)),
        human_numbers::grouped(u128::from(denominator))
    );
    if denominator == 0 {
        return fraction;
    }
    let hundredths = u128::from(numerator) * 10_000 / u128::from(denominator);
    format!("{fraction} · {}.{:02}%", hundredths / 100, hundredths % 100)
}

/// The odds of each draw the decision's resolution took, with the outcome drawn marked, or
/// nothing for a body that records no odds. Odds that are not a whole distribution are shown
/// as stored, with no outcome marked, and the panel says so.
fn odds(draws: &[DrawOdds]) -> String {
    let mut text = String::new();
    if draws.is_empty() {
        return text;
    }
    line(&mut text, "ODDS");
    for draw in draws {
        let whole = draw.validate().is_ok();
        line(
            &mut text,
            &if draw.slot == DETENTION_LENGTH_SLOT {
                format!("{LENGTH_DRAW} · draw {}", draw.slot)
            } else {
                format!("Draw {}", draw.slot)
            },
        );
        for row in &draw.outcomes {
            let mark = if whole && row.outcome == draw.drawn {
                " · DRAWN"
            } else {
                ""
            };
            line(
                &mut text,
                &format!(
                    "{} · {}{mark}",
                    outcome_words(&draw.slot, row.outcome),
                    chance_words(row.numerator, row.denominator)
                ),
            );
        }
        if !whole {
            line(
                &mut text,
                "These odds are shown as stored. They are not a whole distribution.",
            );
        }
    }
    text
}

/// The stored body of the State's tree decision, as the practice contract's
/// `StateTreeDecisionBody` writes it. The contract only writes that type, so the client reads
/// it here; a test parses the contract's own body, and a body with another field has no panel.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StateTreeBody {
    open_cases: u64,
    known_members: u64,
    public_acts_last_13: u64,
    remembered_open_cases: u64,
    remembered_known_members: u64,
    remembered_public_acts_last_13: u64,
    last_adoption_period: Option<u64>,
    available: EventCost,
}

const FORMULA_RULE: &str = "The State adopts the next node when the perceived threat is greater than at its last adoption, in the product order (no count lower, at least one higher), and the force's paid hours and money cover the node's cost plus its upkeep.";

/// The rule of the State's adoption, and each count of the threat at the last adoption
/// against the count now.
fn formula(body: &StateTreeBody) -> String {
    let counts = [
        ("Open cases", body.remembered_open_cases, body.open_cases),
        (
            "Known members",
            body.remembered_known_members,
            body.known_members,
        ),
        (
            "Public acts documented in the last 13 turns",
            body.remembered_public_acts_last_13,
            body.public_acts_last_13,
        ),
    ];
    let mut text = String::new();
    line(&mut text, "FORMULA");
    line(&mut text, FORMULA_RULE);
    line(
        &mut text,
        &body.last_adoption_period.map_or_else(
            || "Threat · at the opening, before any adoption → now".to_owned(),
            |period| format!("Threat · at the last adoption, in period {period} → now"),
        ),
    );
    let (mut lower, mut higher) = (0_u32, 0_u32);
    for (name, then, now) in counts {
        let change = match now.cmp(&then) {
            Ordering::Greater => {
                higher += 1;
                "higher"
            }
            Ordering::Less => {
                lower += 1;
                "lower"
            }
            Ordering::Equal => "the same",
        };
        line(&mut text, &format!("{name} · {then} → {now} · {change}"));
    }
    line(&mut text, &grown_words(body, lower, higher));
    line(
        &mut text,
        &format!("The force had · {}", cost_words(body.available)),
    );
    text
}

fn are(count: u32) -> &'static str {
    if count == 1 {
        "is"
    } else {
        "are"
    }
}

/// Whether the threat has grown, by the contract's own comparison, with the counts behind it.
fn grown_words(body: &StateTreeBody, lower: u32, higher: u32) -> String {
    let now = PerceivedThreat {
        open_cases: body.open_cases,
        known_members: body.known_members,
        public_acts_last_13: body.public_acts_last_13,
    };
    let then = PerceivedThreat {
        open_cases: body.remembered_open_cases,
        known_members: body.remembered_known_members,
        public_acts_last_13: body.remembered_public_acts_last_13,
    };
    if now.has_grown_since(&then) {
        format!(
            "The threat has grown: no count is lower and {higher} {} higher.",
            are(higher)
        )
    } else {
        format!(
            "The threat has not grown: {lower} {} lower and {higher} {} higher.",
            are(lower),
            are(higher)
        )
    }
}

#[cfg(test)]
#[path = "decision_panel_tests.rs"]
mod tests;
