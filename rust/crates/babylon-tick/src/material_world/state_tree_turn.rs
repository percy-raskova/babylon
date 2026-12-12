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

use std::collections::BTreeMap;

use babylon_practice_contract::{
    CityPdCase, CityPdConfig, EventCost, ForceKind, PerceivedThreat, StateAdoptionDecision,
    StateForces, StateTreeMemory, StateTreeRecord, TreeNodeId,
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
    /// The force whose paid time the decision read: the payer of the next node
    /// in line, or City PD when nothing is left (ADR347 C.2).
    pub payer: ForceKind,
    /// What that force had after its upkeep, which the decision read.
    pub available: EventCost,
    /// What City PD has left after its upkeep and the cost of any node it
    /// adopted, which its detention reads.
    pub remaining: EventCost,
    /// What each force the campaign carries has left after its upkeep and the
    /// cost of any node it adopted.
    pub forces_remaining: BTreeMap<ForceKind, EventCost>,
    /// The upkeep each force paid this period; a force that paid none is absent.
    pub upkeep_paid: BTreeMap<ForceKind, EventCost>,
    /// Nodes whose upkeep could not be paid, dropped from the holding.
    pub lapsed: Vec<TreeNodeId>,
}

impl StateTreeTurn {
    /// What `force` has left after this turn; nothing for a force the campaign
    /// does not carry.
    #[must_use]
    pub fn remaining_of(&self, force: ForceKind) -> EventCost {
        self.forces_remaining
            .get(&force)
            .copied()
            .unwrap_or_default()
    }
}

/// The State's tree turn at the end of `period`. `known_members` is the
/// number of members City PD's file names.
///
/// Each held node's upkeep is charged to its payer's paid time, City PD's from
/// `config` and the state and federal forces' from `forces`, and a node whose
/// payer cannot keep it lapses with every node that requires it. The adoption
/// check reads the paid time the next node's payer has left (ADR347 C.2). A
/// node whose force the campaign does not carry can be neither kept nor
/// adopted.
///
/// # Errors
///
/// Returns [`CityPdRegisterError::Limit`] when a force's hours overflow, and
/// [`CityPdRegisterError::Decision`] when an adoption the decision chose is
/// refused.
pub fn state_tree_turn(
    config: &CityPdConfig,
    forces: &StateForces,
    cases: &[CityPdCase],
    record: &StateTreeRecord,
    known_members: u64,
    period: u64,
) -> Result<StateTreeTurn, CityPdRegisterError> {
    let catalog = babylon_practice_contract::state_tree_catalog();
    let budgets = forces
        .paid_time(&config.payroll(None))
        .map_err(|_| CityPdRegisterError::Limit)?;
    let settlement = babylon_practice_contract::settle_upkeep_by_payer(
        &catalog,
        &record.holding,
        babylon_practice_contract::state_tree_payer,
        &budgets,
    );
    let payer = babylon_practice_contract::state_tree_next_in_line(&catalog, &settlement.holding)
        .and_then(|node| babylon_practice_contract::state_tree_payer(&node.id))
        .unwrap_or(ForceKind::CityPd);
    let available = settlement
        .remaining
        .get(&payer)
        .copied()
        .unwrap_or_default();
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
    let mut forces_remaining = settlement.remaining;
    let next = match &decision {
        StateAdoptionDecision::Adopt(id) => {
            let spent = catalog.get(id).ok_or(CityPdRegisterError::Decision)?.cost;
            if let Some(left) = forces_remaining.get_mut(&payer) {
                *left = EventCost {
                    hours: left.hours.saturating_sub(spent.hours),
                    money_micros: left
                        .money_micros
                        .checked_sub(spent.money_micros)
                        .ok_or(CityPdRegisterError::Limit)?
                        .max(0),
                };
            }
            StateTreeRecord {
                holding: babylon_practice_contract::adopt(
                    &catalog,
                    &settlement.holding,
                    id,
                    available,
                )
                .map_err(|_| CityPdRegisterError::Decision)?,
                memory: StateTreeMemory::after_adoption(threat, period),
            }
        }
        StateAdoptionDecision::Hold(_) => StateTreeRecord {
            holding: settlement.holding,
            memory: record.memory,
        },
    };
    Ok(StateTreeTurn {
        record: next,
        decision,
        threat,
        payer,
        available,
        remaining: forces_remaining
            .get(&ForceKind::CityPd)
            .copied()
            .unwrap_or_default(),
        forces_remaining,
        upkeep_paid: settlement.paid,
        lapsed: settlement.lapsed,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use babylon_practice_contract::{
        CityPdCaseSource, CityPdCaseStatus, ForceDetention, ForceJurisdiction, ForcePayroll,
        StateHoldReason, CITY_PD_SCHEMA_VERSION, DETAIN_KNOWN_ORGANIZERS, FEDERAL_CHARGES,
        FUSION_CENTER, WATCH_THE_WORKPLACE,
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
        let first = state_tree_turn(
            &force,
            &StateForces::default(),
            &open_cases(1),
            &opening(),
            0,
            3,
        )
        .expect("a turn");
        assert!(
            held(&first.record, DETAIN_KNOWN_ORGANIZERS),
            "one open case adopts node 2"
        );
        assert_eq!(first.record.memory.last_adoption_period, Some(3));
        let same = state_tree_turn(
            &force,
            &StateForces::default(),
            &open_cases(1),
            &first.record,
            0,
            4,
        )
        .expect("a turn");
        assert_eq!(
            same.decision,
            StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown),
            "the same file adopts nothing more"
        );
        assert!(!held(&same.record, WATCH_THE_WORKPLACE));
        assert!(
            same.upkeep_paid[&ForceKind::CityPd].hours > 0,
            "the held nodes' upkeep is paid"
        );
        let grown = state_tree_turn(
            &force,
            &StateForces::default(),
            &open_cases(2),
            &same.record,
            0,
            5,
        )
        .expect("a turn");
        assert!(
            held(&grown.record, WATCH_THE_WORKPLACE),
            "a second open case adopts node 3"
        );
    }

    #[test]
    fn a_force_without_the_hours_holds_and_drops_what_it_cannot_keep() {
        let none = config(0);
        let turn = state_tree_turn(
            &none,
            &StateForces::default(),
            &open_cases(1),
            &opening(),
            0,
            3,
        )
        .expect("a turn");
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
        let counted = state_tree_turn(&force, &StateForces::default(), &cases, &opening(), 0, 16)
            .expect("a turn");
        assert_eq!(
            (counted.threat.open_cases, counted.threat.strikes_last_13),
            (2, 1),
            "period 4 is within the 13 periods that end with period 16"
        );
        let forgotten = state_tree_turn(&force, &StateForces::default(), &cases, &opening(), 0, 17)
            .expect("a turn");
        assert_eq!(forgotten.threat.strikes_last_13, 0);
    }

    #[test]
    fn the_opening_file_is_not_growth() {
        let cases = open_cases(1);
        let opening = StateTreeRecord {
            memory: StateTreeMemory::after_adoption(PerceivedThreat::from_city_pd(&cases, 0, 0), 0),
            ..opening()
        };
        let turn = state_tree_turn(
            &config(3529),
            &StateForces::default(),
            &cases,
            &opening,
            0,
            1,
        )
        .expect("a turn");
        assert_eq!(
            turn.decision,
            StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown),
            "the case the campaign opens with does not advance the tree"
        );
    }

    fn force(kind: ForceKind, actor_id: u64, positions: u64) -> ForcePayroll {
        let wage = 24_000_000;
        ForcePayroll {
            kind,
            actor_id,
            jurisdiction: match kind {
                ForceKind::CityPd => ForceJurisdiction::Place(*b"26163"),
                ForceKind::StatePolice => ForceJurisdiction::State(*b"26"),
                ForceKind::Federal => ForceJurisdiction::Nation,
            },
            positions,
            hours_per_position: 160,
            hourly_wage_micros: wage,
            payroll_micros: i128::from(positions) * 160 * wage,
            payroll_site_account_id: [30; 32],
            detention: Some(
                ForceDetention::priced(
                    kind,
                    8,
                    wage,
                    kind.allows_support().then_some((1, 20_000_000)),
                )
                .expect("the terms price"),
            ),
        }
    }

    /// The state and federal forces at the given positions.
    pub(in crate::material_world) fn forces(state: u64, federal: u64) -> StateForces {
        StateForces {
            state_police: Some(force(ForceKind::StatePolice, 2, state)),
            federal: Some(force(ForceKind::Federal, 3, federal)),
        }
    }

    /// Play turns from the opening, one more open case each period, and return
    /// the turns.
    fn grow(forces: &StateForces, periods: u8) -> Vec<StateTreeTurn> {
        let pd = config(3529);
        let mut record = opening();
        let mut turns = Vec::new();
        for period in 1..=periods {
            let turn = state_tree_turn(
                &pd,
                forces,
                &open_cases(period),
                &record,
                0,
                u64::from(period),
            )
            .expect("a turn");
            record = turn.record.clone();
            turns.push(turn);
        }
        turns
    }

    #[test]
    fn the_state_adopts_the_fusion_center_then_federal_charges_as_its_threat_grows() {
        let turns = grow(&forces(3856, 1100), 4);
        let adopted: Vec<_> = turns
            .iter()
            .map(|turn| match &turn.decision {
                StateAdoptionDecision::Adopt(id) => Some(id.as_str().to_owned()),
                StateAdoptionDecision::Hold(_) => None,
            })
            .collect();
        assert_eq!(
            adopted,
            [
                DETAIN_KNOWN_ORGANIZERS,
                WATCH_THE_WORKPLACE,
                FUSION_CENTER,
                FEDERAL_CHARGES
            ]
            .map(|slug| Some(slug.to_owned()))
        );
        let payers: Vec<_> = turns.iter().map(|turn| turn.payer).collect();
        assert_eq!(
            payers,
            [
                ForceKind::CityPd,
                ForceKind::CityPd,
                ForceKind::StatePolice,
                ForceKind::Federal
            ],
            "each adoption reads its payer's paid time"
        );
        let fusion = &turns[2];
        assert_eq!(
            fusion.available,
            EventCost {
                hours: 3856 * 160,
                money_micros: 3856 * 160 * 24_000_000
            },
            "the state force's whole paid time, which nothing yet charges"
        );
        assert_eq!(
            fusion.remaining_of(ForceKind::StatePolice).hours,
            3856 * 160 - 40,
            "the state force pays the fusion center's cost"
        );
        assert_eq!(
            fusion.remaining,
            fusion.remaining_of(ForceKind::CityPd),
            "City PD's detention reads City PD's own time"
        );
        let federal = &turns[3];
        assert_eq!(
            federal
                .upkeep_paid
                .get(&ForceKind::StatePolice)
                .map(|cost| cost.hours),
            Some(8),
            "the state force keeps the fusion center"
        );
        assert_eq!(
            federal.remaining_of(ForceKind::Federal).hours,
            1100 * 160 - 40,
            "the federal force pays federal charges' cost"
        );
        let after = state_tree_turn(
            &config(3529),
            &forces(3856, 1100),
            &open_cases(5),
            &federal.record,
            0,
            5,
        )
        .expect("a turn");
        assert_eq!(
            after.decision,
            StateAdoptionDecision::Hold(StateHoldReason::NothingLeft)
        );
        assert_eq!(after.upkeep_paid.len(), 3, "each force keeps its own nodes");
    }

    #[test]
    fn a_node_whose_force_cannot_pay_is_not_adopted() {
        let none = grow(&StateForces::default(), 3);
        assert_eq!(
            none[2].decision,
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay),
            "a campaign without the state force never adopts the fusion center"
        );
        assert_eq!(none[2].payer, ForceKind::StatePolice);
        assert_eq!(none[2].available, EventCost::default());
        // A force with too few positions for the cost and a year's upkeep holds.
        let short = grow(&forces(0, 1100), 3);
        assert_eq!(
            short[2].decision,
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay)
        );
    }

    #[test]
    fn a_lapse_of_the_fusion_center_takes_federal_charges_with_it() {
        let turns = grow(&forces(3856, 1100), 4);
        let all_held = turns[3].record.clone();
        let lapsed = state_tree_turn(
            &config(3529),
            &StateForces {
                state_police: None,
                ..forces(3856, 1100)
            },
            &open_cases(4),
            &all_held,
            0,
            5,
        )
        .expect("a turn");
        assert_eq!(
            lapsed.lapsed,
            [FUSION_CENTER, FEDERAL_CHARGES]
                .map(|slug| TreeNodeId::new(slug).expect("an authored slug"))
                .to_vec(),
            "node 6 lapses with node 5 though the federal force could pay"
        );
        assert!(held(&lapsed.record, WATCH_THE_WORKPLACE));
        assert!(!held(&lapsed.record, FEDERAL_CHARGES));
    }

    #[test]
    fn before_node_three_the_turn_is_city_pds_alone() {
        // With or without the forces, the turns up to node 3 read and leave the same.
        let with = grow(&forces(3856, 1100), 2);
        let without = grow(&StateForces::default(), 2);
        for (with, without) in with.iter().zip(&without) {
            assert_eq!(with.record, without.record);
            assert_eq!(with.decision, without.decision);
            assert_eq!(with.available, without.available);
            assert_eq!(with.remaining, without.remaining);
        }
    }
}
