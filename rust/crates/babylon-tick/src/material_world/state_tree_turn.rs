//! The State's tree in City PD's period (ADR344 R3, PER-387).
//!
//! At the end of each period City PD's State first pays the upkeep of the
//! nodes it holds, then decides whether to adopt the next node in line. Its
//! budget is the force's paid time: the positions and hours its payroll
//! already pays for, at that payroll. Perceived threat is what City PD has
//! documented (Q3): its open cases, the members its file names and the
//! organization's public acts it has documented in the last 13 periods
//! (ADR344 R4): held agitation, completed contacts and called strikes, each
//! read from the venue's public record by a paid visit (`city_pd_execution`).
//! Its file names a member only once a meeting lead or a captured public
//! record does (the detention record's file). A called strike is public from
//! node 1: the venue publishes the call whatever the State holds. Steady
//! public work raises the count; an act leaves it 13 periods after it
//! happened, so quiet periods let it fall.

use std::collections::{BTreeMap, BTreeSet};

use babylon_material_circuit::{CircuitAccounting, DebtBook, MaterialCircuitState};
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

/// The force's paid time in one period: its positions' hours at its payroll, each times the share of the
/// payroll paid, `paid` over `asked`, rounded down (ADR362 R7, the Director's ruling of 2026-12-10). `None`, a
/// force whose payroll is paid inside its site's grant, has the whole.
///
/// # Errors
/// Refuses a share that is not a part of what was asked, and a product that does not fit.
pub fn force_budget_paid(
    config: &CityPdConfig,
    paid: Option<(i128, i128)>,
) -> Result<EventCost, CityPdRegisterError> {
    let hours = config
        .payroll_positions
        .checked_mul(config.payroll_hours_per_position)
        .ok_or(CityPdRegisterError::Limit)?;
    let Some((paid, asked)) = paid else {
        return Ok(EventCost {
            hours,
            money_micros: config.payroll_micros,
        });
    };
    if asked <= 0 || paid < 0 || paid > asked {
        return Err(CityPdRegisterError::Payroll);
    }
    let share = |whole: i128| -> Result<i128, CityPdRegisterError> {
        whole
            .checked_mul(paid)
            .map(|n| n / asked)
            .ok_or(CityPdRegisterError::Limit)
    };
    Ok(EventCost {
        hours: u64::try_from(share(i128::from(hours))?).map_err(|_| CityPdRegisterError::Limit)?,
        money_micros: share(config.payroll_micros)?,
    })
}

/// The force's paid share at the last opening, from Wayne's debt book (ADR362 R7): `None` where the county keeps
/// no book or its funding has not yet paid the force's own row.
#[must_use]
pub fn force_share(config: &CityPdConfig, material: &MaterialCircuitState) -> Option<(i128, i128)> {
    let CircuitAccounting::Monetary(money) = &material.accounting else {
        return None;
    };
    money
        .financial
        .debt_books
        .iter()
        .find(|book| book.account.as_bytes() == config.public_account_id)
        .and_then(DebtBook::force_share)
}

/// The State's tree turn at the end of `period`. `known_members` is the
/// number of members City PD's file names, and `detained` the forces that
/// began a detention in a period before `period`
/// ([`babylon_practice_contract::CityPdDetentionRecord::detained_before`]): a
/// node a higher tier pays for is adopted only once the tier below it has
/// detained (the Director's ruling of 2026-12-16).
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
    detained: &BTreeSet<ForceKind>,
    period: u64,
) -> Result<StateTreeTurn, CityPdRegisterError> {
    state_tree_turn_paid(
        config,
        None,
        forces,
        cases,
        record,
        known_members,
        detained,
        period,
    )
}

/// [`state_tree_turn`] on City PD's paid time: `paid` is the payroll paid and asked at the last opening
/// ([`force_share`]), `None` for a force paid whole. The state and federal forces keep their whole
/// paid time: no account pays them before state budgets exist (ADR347 B.2).
///
/// # Errors
///
/// As [`state_tree_turn`], and [`CityPdRegisterError::Payroll`] for a share outside nothing to the whole.
#[allow(
    clippy::too_many_arguments,
    reason = "each reading of City PD's close is supplied by the register that owns it"
)]
pub fn state_tree_turn_paid(
    config: &CityPdConfig,
    paid: Option<(i128, i128)>,
    forces: &StateForces,
    cases: &[CityPdCase],
    record: &StateTreeRecord,
    known_members: u64,
    detained: &BTreeSet<ForceKind>,
    period: u64,
) -> Result<StateTreeTurn, CityPdRegisterError> {
    let catalog = babylon_practice_contract::state_tree_catalog();
    let mut budgets = forces
        .paid_time(&config.payroll(None))
        .map_err(|_| CityPdRegisterError::Limit)?;
    // City PD's paid time follows the share of its payroll the county paid (ADR362 R7). The
    // state and federal forces' payrolls are named, not moved, so each has its whole.
    budgets.insert(ForceKind::CityPd, force_budget_paid(config, paid)?);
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
    let threat = PerceivedThreat::from_city_pd(cases, known_members, period);
    let decision = babylon_practice_contract::decide_state_adoption(
        &catalog,
        &settlement.holding,
        &record.memory,
        &threat,
        detained,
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
        FUSION_CENTER, INFORMANT, WATCH_THE_WORKPLACE,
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
            payroll_site_hours: None,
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
            &BTreeSet::new(),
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
            &BTreeSet::new(),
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
            &BTreeSet::new(),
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
            &BTreeSet::new(),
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

    /// The case City PD opened when its visit of `acquired` read the venue's record of the
    /// organization's public act of `observed`.
    pub(in crate::material_world) fn documented(
        source: u8,
        observed: u64,
        acquired: u64,
    ) -> CityPdCase {
        let mut case = CityPdCase {
            source_id: [source; 32],
            source_kind: CityPdCaseSource::ObservedOrganizerReceipt,
            source_receipt_id: Some([source.wrapping_add(100); 32]),
            case_source_witness_id: Some([source.wrapping_add(200); 32]),
            observed_period: observed,
            acquired_period: acquired,
            ..open_cases(1).remove(0)
        };
        case.case_id = babylon_practice_contract::city_pd_case_id(&case).expect("a case identity");
        case
    }

    /// City PD's file after a visit each period from period 2 to `period` read the act the
    /// organization did in public in each period of `acts`: each visit that documented something
    /// closed the case it visited and opened one on each act it read.
    pub(in crate::material_world) fn file_after(acts: &[u64], period: u64) -> Vec<CityPdCase> {
        let mut file = open_cases(1);
        for (index, &act) in acts.iter().enumerate() {
            let acquired = act + 1;
            if acquired > period {
                break;
            }
            for case in &mut file {
                case.status = CityPdCaseStatus::Closed;
            }
            let source = u8::try_from(index + 1).expect("a few acts");
            file.push(documented(source, act, acquired));
        }
        file
    }

    #[test]
    fn steady_public_work_adopts_node_two_then_node_three() {
        let force = config(3529);
        let opening = StateTreeRecord {
            memory: StateTreeMemory::after_adoption(
                PerceivedThreat::from_city_pd(&open_cases(1), 0, 0),
                0,
            ),
            ..opening()
        };
        // The organization agitates every period from period 1; its organizer is the one member
        // City PD's file names once the first record is read.
        let acts: Vec<u64> = (1..=12).collect();
        let second = state_tree_turn(
            &force,
            &StateForces::default(),
            &file_after(&acts, 2),
            &opening,
            1,
            &BTreeSet::new(),
            2,
        )
        .expect("a turn");
        assert_eq!(second.threat.public_acts_last_13, 1);
        assert!(
            held(&second.record, DETAIN_KNOWN_ORGANIZERS),
            "the first documented act adopts node 2"
        );
        let third = state_tree_turn(
            &force,
            &StateForces::default(),
            &file_after(&acts, 3),
            &second.record,
            1,
            &BTreeSet::new(),
            3,
        )
        .expect("a turn");
        assert_eq!(
            (third.threat.open_cases, third.threat.public_acts_last_13),
            (1, 2),
            "one case stays open while the count of documented acts climbs"
        );
        assert!(
            held(&third.record, WATCH_THE_WORKPLACE),
            "the second documented act adopts node 3"
        );
        let fourth = state_tree_turn(
            &force,
            &StateForces::default(),
            &file_after(&acts, 4),
            &third.record,
            1,
            &below_detained(),
            4,
        )
        .expect("a turn");
        assert_eq!(fourth.threat.public_acts_last_13, 3);
        assert!(
            held(&fourth.record, INFORMANT),
            "the third documented act adopts node 4, City PD's informant (ADR369)"
        );
        let fifth = state_tree_turn(
            &force,
            &StateForces::default(),
            &file_after(&acts, 5),
            &fourth.record,
            1,
            &below_detained(),
            5,
        )
        .expect("a turn");
        assert_eq!(fifth.threat.public_acts_last_13, 4);
        // The next node, the fusion center, is the state force's to pay for (ADR347 C.2), and
        // this campaign carries no state force, so even after City PD has detained it holds.
        assert_eq!(
            fifth.decision,
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay)
        );
    }

    #[test]
    fn quiet_periods_let_the_count_fall_and_the_state_waits_for_work_past_its_memory() {
        let force = config(3529);
        // The State adopted node 2 in period 3, remembering two documented acts.
        let mut record = opening();
        record.holding = babylon_practice_contract::adopt(
            &babylon_practice_contract::state_tree_catalog(),
            &record.holding,
            &TreeNodeId::new(DETAIN_KNOWN_ORGANIZERS).expect("an authored slug"),
            EventCost {
                hours: 100_000,
                money_micros: 1_000_000_000_000,
            },
        )
        .expect("node 2 adopts");
        record.memory = StateTreeMemory::after_adoption(
            PerceivedThreat {
                open_cases: 1,
                known_members: 1,
                public_acts_last_13: 2,
            },
            3,
        );
        // Three acts in periods 1 to 3, then quiet until period 20.
        let quiet = [1, 2, 3];
        let count = |period| {
            state_tree_turn(
                &force,
                &StateForces::default(),
                &file_after(&quiet, period),
                &record,
                1,
                &BTreeSet::new(),
                period,
            )
            .expect("a turn")
            .threat
            .public_acts_last_13
        };
        assert_eq!(count(4), 3);
        assert_eq!(
            count(14),
            2,
            "the act of period 1 leaves the count in period 14"
        );
        assert_eq!(count(16), 0, "quiet periods let the count fall to nothing");
        let cooled = state_tree_turn(
            &force,
            &StateForces::default(),
            &file_after(&quiet, 19),
            &record,
            1,
            &BTreeSet::new(),
            19,
        )
        .expect("a turn");
        assert_eq!(
            cooled.decision,
            StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown)
        );
        // Work resumes in period 19: the State adopts only once the count passes the two acts
        // it remembered at its last adoption.
        let resumed = [1, 2, 3, 19, 20, 21];
        let mut decisions = Vec::new();
        for period in 20..=22 {
            let turn = state_tree_turn(
                &force,
                &StateForces::default(),
                &file_after(&resumed, period),
                &record,
                1,
                &BTreeSet::new(),
                period,
            )
            .expect("a turn");
            decisions.push((turn.threat.public_acts_last_13, turn.decision));
        }
        assert_eq!(
            decisions,
            [
                (
                    1,
                    StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown)
                ),
                (
                    2,
                    StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown)
                ),
                (
                    3,
                    StateAdoptionDecision::Adopt(
                        TreeNodeId::new(WATCH_THE_WORKPLACE).expect("an authored slug")
                    )
                ),
            ]
        );
    }

    #[test]
    fn a_case_opened_from_a_stoppage_counts_as_an_open_case_not_a_second_act() {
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
        cases.push(documented(10, 4, 5));
        let force = config(3529);
        let counted = state_tree_turn(
            &force,
            &StateForces::default(),
            &cases,
            &opening(),
            0,
            &BTreeSet::new(),
            5,
        )
        .expect("a turn");
        assert_eq!(
            (
                counted.threat.open_cases,
                counted.threat.public_acts_last_13
            ),
            (3, 1),
            "the venue's record of the call is the one act; its stoppage case is an open case"
        );
    }

    #[test]
    fn an_unpaid_force_drops_every_node_and_a_paid_one_keeps_them() {
        let force = config(3529);
        let payroll = force.payroll_micros;
        let paid = state_tree_turn_paid(
            &force,
            Some((payroll, payroll)),
            &StateForces::default(),
            &open_cases(1),
            &opening(),
            0,
            &BTreeSet::new(),
            3,
        )
        .expect("a turn");
        assert_eq!(
            paid,
            state_tree_turn(
                &force,
                &StateForces::default(),
                &open_cases(1),
                &opening(),
                0,
                &BTreeSet::new(),
                3
            )
            .expect("a turn")
        );
        let unpaid = state_tree_turn_paid(
            &force,
            Some((0, payroll)),
            &StateForces::default(),
            &open_cases(1),
            &opening(),
            0,
            &BTreeSet::new(),
            3,
        )
        .expect("a turn");
        assert_eq!(
            unpaid.decision,
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay)
        );
        assert!(
            unpaid.record.holding.is_empty(),
            "an unpaid force keeps no node"
        );
        assert_eq!(unpaid.available, EventCost::default());
    }

    #[test]
    fn a_partly_paid_force_has_that_share_of_its_time() {
        let force = config(10);
        let payroll = force.payroll_micros;
        let budget = force_budget_paid(&force, Some((payroll / 3, payroll))).expect("a budget");
        // 10 positions x 160 hours, a third paid: 533 hours, rounded down.
        assert_eq!(budget.hours, 533);
        assert_eq!(budget.money_micros, payroll / 3);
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
            &BTreeSet::new(),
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

    /// City PD and the state force have each detained in an earlier period, so each tier above
    /// may join.
    pub(in crate::material_world) fn below_detained() -> BTreeSet<ForceKind> {
        BTreeSet::from([ForceKind::CityPd, ForceKind::StatePolice])
    }

    /// Play turns from the opening, one more open case each period, and return
    /// the turns, City PD and the state force having each detained before.
    fn grow(forces: &StateForces, periods: u8) -> Vec<StateTreeTurn> {
        grow_after(forces, periods, &below_detained())
    }

    /// [`grow`] with the forces of `detained` having detained before.
    fn grow_after(
        forces: &StateForces,
        periods: u8,
        detained: &BTreeSet<ForceKind>,
    ) -> Vec<StateTreeTurn> {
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
                detained,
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
        let turns = grow(&forces(3856, 1100), 5);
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
                INFORMANT,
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
                ForceKind::CityPd,
                ForceKind::StatePolice,
                ForceKind::Federal
            ],
            "each adoption reads its payer's paid time"
        );
        let fusion = &turns[3];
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
        let federal = &turns[4];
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
            &open_cases(6),
            &federal.record,
            0,
            &below_detained(),
            6,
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
        let none = grow(&StateForces::default(), 4);
        assert_eq!(
            none[3].decision,
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay),
            "a campaign without the state force never adopts the fusion center"
        );
        assert_eq!(none[3].payer, ForceKind::StatePolice);
        assert_eq!(none[3].available, EventCost::default());
        // A force with too few positions for the cost and a year's upkeep holds.
        let short = grow(&forces(0, 1100), 4);
        assert_eq!(
            short[3].decision,
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay)
        );
    }

    #[test]
    fn a_lapse_of_the_fusion_center_takes_federal_charges_with_it() {
        let turns = grow(&forces(3856, 1100), 5);
        let all_held = turns[4].record.clone();
        let lapsed = state_tree_turn(
            &config(3529),
            &StateForces {
                state_police: None,
                ..forces(3856, 1100)
            },
            &open_cases(5),
            &all_held,
            0,
            &below_detained(),
            6,
        )
        .expect("a turn");
        assert_eq!(
            lapsed.lapsed,
            [FUSION_CENTER, FEDERAL_CHARGES]
                .map(|slug| TreeNodeId::new(slug).expect("an authored slug"))
                .to_vec(),
            "node 6 lapses with node 5 though the federal force could pay"
        );
        assert!(held(&lapsed.record, INFORMANT));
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

    #[test]
    fn a_higher_tier_joins_only_after_the_tier_below_has_detained() {
        let decisions = |detained: &BTreeSet<ForceKind>| -> Vec<StateAdoptionDecision> {
            grow_after(&forces(3856, 1100), 5, detained)
                .into_iter()
                .map(|turn| turn.decision)
                .collect()
        };
        let adopt = |slug: &str| {
            StateAdoptionDecision::Adopt(TreeNodeId::new(slug).expect("an authored slug"))
        };
        let waiting = StateAdoptionDecision::Hold(StateHoldReason::TierBelowHasNotDetained);
        // No force has detained: City PD's nodes come as the threat grows, and the state force
        // waits for City PD's first detention however the threat grows.
        assert_eq!(
            decisions(&BTreeSet::new()),
            [
                adopt(DETAIN_KNOWN_ORGANIZERS),
                adopt(WATCH_THE_WORKPLACE),
                adopt(INFORMANT),
                waiting.clone(),
                waiting.clone()
            ]
        );
        // City PD has detained and the organization outlasted it: the state force joins, and
        // the federal force waits for the state force's own detention.
        assert_eq!(
            decisions(&BTreeSet::from([ForceKind::CityPd])),
            [
                adopt(DETAIN_KNOWN_ORGANIZERS),
                adopt(WATCH_THE_WORKPLACE),
                adopt(INFORMANT),
                adopt(FUSION_CENTER),
                waiting
            ]
        );
        // A detention by the state force alone opens nothing: the fusion center waits for City
        // PD's.
        let skipped = grow_after(
            &forces(3856, 1100),
            4,
            &BTreeSet::from([ForceKind::StatePolice]),
        );
        assert_eq!(
            skipped[3].decision,
            StateAdoptionDecision::Hold(StateHoldReason::TierBelowHasNotDetained)
        );
        assert_eq!(
            skipped[3].record.memory.last_adoption_period,
            Some(3),
            "a turn that waits remembers nothing new"
        );
    }
}
