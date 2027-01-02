//! The county's yearly vote of its budget, as news (ADR331 G8, G15): what each of its first-class rows was set
//! before and is set for the coming year.
//!
//! The vote is an act of the county administration at the close of a budget period, caused by the decision body this
//! module writes. A voted budget is a public record, so anybody may read the body.

use serde::{Deserialize, Serialize};

use crate::{CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind, EventTarget};

/// What the county's vote writes.
pub const COUNTY_BUDGET_VOTED: &str = "county_budget_voted";

/// The rule of the vote, as the page shows it.
pub const COUNTY_BUDGET_RULE: &str = "Each office is set what its plan costs now: its wages, its supplies and the wear of its machines, less its fees. An office that went short this turn can be set more and not less.";

/// One row of the budget, a turn: what it was set until now, and what it is set for the coming year.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyBudgetRow {
    pub label: String,
    #[serde(with = "crate::state_opponent_decimal")]
    pub before_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub after_micros: i128,
}

/// The county's vote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CountyBudgetVote {
    /// The period whose close took the vote.
    pub period: u64,
    /// The period whose close takes the next one.
    pub next_vote: u64,
    /// The first-class rows of the county's account, in the order it pays them.
    pub rows: Vec<CountyBudgetRow>,
}

impl CountyBudgetVote {
    /// The decision's digest: the body's JSON under its domain.
    ///
    /// # Panics
    ///
    /// Never: the body has no map key and no field that can fail to serialize.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        let mut preimage = b"babylon.county-budget-vote.v1\0".to_vec();
        preimage.extend_from_slice(
            &serde_json::to_vec(self).expect("a vote has no map key and no fallible field"),
        );
        babylon_kernel::content_digest::sha256_of(&preimage)
    }
}

/// The county's vote as an act of its administration `actor`, at `ordinal`.
///
/// # Errors
/// The event schema's refusal.
pub fn county_budget_event(
    vote: &CountyBudgetVote,
    actor: u64,
    ordinal: u32,
) -> Result<CausalEvent, EventError> {
    let event = CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::StateApparatus(actor)),
        cell: None,
        practice: None,
        target: Some(EventTarget::Actor(EventActor::StateApparatus(actor))),
        site: None,
        causes: vec![EventCause::Decision(vote.digest())],
        draws: vec![],
        writes: vec![COUNTY_BUDGET_VOTED.to_owned()],
        cost: EventCost::default(),
        period: vote.period,
        ordinal,
    };
    crate::event::validate_shape(&event)?;
    Ok(event)
}

#[cfg(test)]
mod tests {
    use super::{county_budget_event, CountyBudgetRow, CountyBudgetVote, COUNTY_BUDGET_VOTED};
    use crate::{DecisionKind, EventCause};

    #[test]
    fn a_vote_is_one_act_of_the_county_that_names_its_whole_budget() {
        let vote = CountyBudgetVote {
            period: 13,
            next_vote: 26,
            rows: vec![CountyBudgetRow {
                label: "Municipal offices".into(),
                before_micros: 5,
                after_micros: 7,
            }],
        };
        let event = county_budget_event(&vote, 42, 3).expect("an act");
        assert_eq!(event.causes, [EventCause::Decision(vote.digest())]);
        assert_eq!(event.writes, [COUNTY_BUDGET_VOTED]);
        assert_eq!((event.period, event.ordinal), (13, 3));
        let other = CountyBudgetVote {
            next_vote: 27,
            ..vote.clone()
        };
        assert_ne!(vote.digest(), other.digest());
        assert_eq!(
            "county_budget_vote".parse::<DecisionKind>(),
            Ok(DecisionKind::CountyBudgetVote)
        );
    }
}
