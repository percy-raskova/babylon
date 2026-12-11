//! The State's tree in City PD's period (ADR344 R3, PER-387).
//!
//! At the end of each period City PD's State first pays the upkeep of the
//! nodes it holds, then decides whether to adopt the next node in line. Its
//! budget is the force's paid time: the positions and hours its payroll
//! already pays for, at that payroll. Perceived threat is what City PD has
//! documented (Q3): its open cases, the members its file names and the
//! strikes its cases record in the last 13 periods. Its file names a member
//! only once a meeting lead or a captured public record does (the detention
//! record's file), and its cases record no strike until it holds
//! watch-the-workplace, which opens cases from strikes
//! (`city_pd_execution`); until then those counts are zero because nothing
//! documents them.

use babylon_practice_contract::{
    CityPdCase, CityPdConfig, EventCost, PerceivedThreat, StateAdoptionDecision, StateTreeMemory,
    StateTreeRecord, TreeNodeId,
};

use super::CityPdRegisterError;

/// Designed: the State weighs a node's upkeep over one year of periods, its
/// budget year, before adopting it.
pub const STATE_TREE_UPKEEP_HORIZON_PERIODS: u64 = 13;

/// What the State did with its tree in one period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateTreeTurn {
    /// The record after upkeep and any adoption.
    pub record: StateTreeRecord,
    /// The adoption decision.
    pub decision: StateAdoptionDecision,
    /// The threat the decision read.
    pub threat: PerceivedThreat,
    /// What the State had after upkeep, which the decision read.
    pub available: EventCost,
    /// What the State has left after upkeep and the cost of any node it adopted.
    pub remaining: EventCost,
    /// The upkeep paid this period.
    pub upkeep_paid: EventCost,
    /// Nodes whose upkeep could not be paid, dropped from the holding.
    pub lapsed: Vec<TreeNodeId>,
}

/// The force's paid time in one period: its positions' hours at its payroll.
fn force_budget(config: &CityPdConfig) -> Result<EventCost, CityPdRegisterError> {
    Ok(EventCost {
        hours: config
            .payroll_positions
            .checked_mul(config.payroll_hours_per_position)
            .ok_or(CityPdRegisterError::Limit)?,
        money_micros: config.payroll_micros,
    })
}

/// The State's tree turn at the end of `period`. `known_members` is the
/// number of members City PD's file names.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Limit`] when the force's hours overflow, and
/// [`CityPdRegisterError::Decision`] when an adoption the decision chose is
/// refused.
pub fn state_tree_turn(
    config: &CityPdConfig,
    cases: &[CityPdCase],
    record: &StateTreeRecord,
    known_members: u64,
    period: u64,
) -> Result<StateTreeTurn, CityPdRegisterError> {
    let catalog = babylon_practice_contract::state_tree_catalog();
    let budget = force_budget(config)?;
    let settlement = babylon_practice_contract::settle_upkeep(&catalog, &record.holding, budget);
    let available = EventCost {
        hours: budget.hours.saturating_sub(settlement.paid.hours),
        money_micros: budget
            .money_micros
            .checked_sub(settlement.paid.money_micros)
            .ok_or(CityPdRegisterError::Limit)?
            .max(0),
    };
    let threat = PerceivedThreat::from_city_pd(
        cases,
        known_members,
        babylon_practice_contract::stoppages_documented(cases, period),
    );
    let decision = babylon_practice_contract::decide_state_adoption(
        &catalog,
        &settlement.holding,
        &record.memory,
        &threat,
        available,
        STATE_TREE_UPKEEP_HORIZON_PERIODS,
    );
    let next = match &decision {
        StateAdoptionDecision::Adopt(id) => StateTreeRecord {
            holding: babylon_practice_contract::adopt(&catalog, &settlement.holding, id, available)
                .map_err(|_| CityPdRegisterError::Decision)?,
            memory: StateTreeMemory::after_adoption(threat, period),
        },
        StateAdoptionDecision::Hold(_) => StateTreeRecord {
            holding: settlement.holding,
            memory: record.memory,
        },
    };
    let spent = match &decision {
        StateAdoptionDecision::Adopt(id) => {
            catalog.get(id).ok_or(CityPdRegisterError::Decision)?.cost
        }
        StateAdoptionDecision::Hold(_) => EventCost::default(),
    };
    let remaining = EventCost {
        hours: available.hours.saturating_sub(spent.hours),
        money_micros: available
            .money_micros
            .checked_sub(spent.money_micros)
            .ok_or(CityPdRegisterError::Limit)?
            .max(0),
    };
    Ok(StateTreeTurn {
        record: next,
        decision,
        threat,
        available,
        remaining,
        upkeep_paid: settlement.paid,
        lapsed: settlement.lapsed,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use babylon_practice_contract::{
        CityPdCaseSource, CityPdCaseStatus, StateHoldReason, CITY_PD_SCHEMA_VERSION,
        DETAIN_KNOWN_ORGANIZERS, WATCH_THE_WORKPLACE,
    };

    use super::*;

    pub(in crate::material_world) fn config(positions: u64) -> CityPdConfig {
        CityPdConfig {
            schema_version: CITY_PD_SCHEMA_VERSION,
            campaign_id: [1; 16],
            actor_id: 1,
            authority_id: [2; 16],
            county: *b"26163",
            public_account_id: [3; 32],
            agency_account_id: [4; 32],
            investigator_household_account_id: [5; 32],
            investigator_entitlement_id: [6; 32],
            labor_unit_id: [7; 32],
            visit_hours: 1,
            hourly_wage_micros: 24_000_000,
            visit_cost_micros: 24_000_000,
            appropriation_micros: 24_000_000,
            appropriation_priority: 0,
            payroll_site_account_id: [18; 32],
            payroll_positions: positions,
            payroll_hours_per_position: 160,
            payroll_micros: i128::from(positions) * 160 * 24_000_000,
            visits_per_period: 1,
            content_digest: [8; 32],
            policy_source_digest: [9; 32],
        }
    }

    pub(in crate::material_world) fn open_cases(count: u8) -> Vec<CityPdCase> {
        (0..count)
            .map(|index| CityPdCase {
                case_id: [index; 32],
                actor_id: 1,
                subject_id: 41,
                county: *b"26163",
                public_venue_id: [1; 32],
                source_id: [index; 32],
                source_kind: CityPdCaseSource::CapturedPublicRecord,
                source_receipt_id: None,
                case_source_witness_id: None,
                observed_period: 0,
                acquired_period: 0,
                status: CityPdCaseStatus::Open,
            })
            .collect()
    }

    pub(in crate::material_world) fn opening() -> StateTreeRecord {
        StateTreeRecord {
            holding: babylon_practice_contract::state_tree_opening_holding(
                &babylon_practice_contract::state_tree_catalog(),
            ),
            memory: StateTreeMemory::default(),
        }
    }

    fn held(record: &StateTreeRecord, slug: &str) -> bool {
        record
            .holding
            .contains(&TreeNodeId::new(slug).expect("an authored slug"))
    }

    #[test]
    fn the_state_adopts_one_node_each_time_its_documented_threat_grows() {
        let force = config(3529);
        let first = state_tree_turn(&force, &open_cases(1), &opening(), 0, 3).expect("a turn");
        assert!(
            held(&first.record, DETAIN_KNOWN_ORGANIZERS),
            "one open case adopts node 2"
        );
        assert_eq!(first.record.memory.last_adoption_period, Some(3));
        let same = state_tree_turn(&force, &open_cases(1), &first.record, 0, 4).expect("a turn");
        assert_eq!(
            same.decision,
            StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown),
            "the same file adopts nothing more"
        );
        assert!(!held(&same.record, WATCH_THE_WORKPLACE));
        assert!(same.upkeep_paid.hours > 0, "the held nodes' upkeep is paid");
        let grown = state_tree_turn(&force, &open_cases(2), &same.record, 0, 5).expect("a turn");
        assert!(
            held(&grown.record, WATCH_THE_WORKPLACE),
            "a second open case adopts node 3"
        );
    }

    #[test]
    fn a_force_without_the_hours_holds_and_drops_what_it_cannot_keep() {
        let none = config(0);
        let turn = state_tree_turn(&none, &open_cases(1), &opening(), 0, 3).expect("a turn");
        assert_eq!(
            turn.decision,
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay)
        );
        assert_eq!(
            turn.lapsed.len(),
            1,
            "the root's upkeep goes unpaid and lapses"
        );
        assert!(turn.record.holding.is_empty());
    }

    #[test]
    fn a_case_opened_from_a_stoppage_is_a_strike_the_threat_counts_for_thirteen_periods() {
        let mut cases = open_cases(1);
        let mut strike = CityPdCase {
            source_id: [9; 32],
            source_kind: CityPdCaseSource::ObservedStoppage,
            observed_period: 4,
            acquired_period: 4,
            ..cases[0].clone()
        };
        strike.case_id =
            babylon_practice_contract::city_pd_case_id(&strike).expect("a case identity");
        cases.push(strike);
        let force = config(3529);
        let counted = state_tree_turn(&force, &cases, &opening(), 0, 16).expect("a turn");
        assert_eq!(
            (counted.threat.open_cases, counted.threat.strikes_last_13),
            (2, 1),
            "period 4 is within the 13 periods that end with period 16"
        );
        let forgotten = state_tree_turn(&force, &cases, &opening(), 0, 17).expect("a turn");
        assert_eq!(forgotten.threat.strikes_last_13, 0);
    }

    #[test]
    fn the_opening_file_is_not_growth() {
        let cases = open_cases(1);
        let opening = StateTreeRecord {
            memory: StateTreeMemory::after_adoption(PerceivedThreat::from_city_pd(&cases, 0, 0), 0),
            ..opening()
        };
        let turn = state_tree_turn(&config(3529), &cases, &opening, 0, 1).expect("a turn");
        assert_eq!(
            turn.decision,
            StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown),
            "the case the campaign opens with does not advance the tree"
        );
    }
}
