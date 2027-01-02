//! The council of an oppressed nation's owners, and the contracts that a county buys it off with (ADR484, carrying out
//! R1.2 and R1.3 of ADR367).
//!
//! The council is a faction. It is made of the owners among the people of the oppressed nations, it is drawn apart
//! from the player's organization, and nobody of it stands on that organization's roster for being one of it. When the
//! hours those nations' people spend against the order weigh on the county's police, the rule `nation/set-aside` puts
//! part of the force's pay aside for contracts with the council's businesses. What the owners win that way is part of
//! what going along pays them, and it never counts for national liberation.

use crate::material_staffing::StaffingEffectContext;
use crate::nations::{self, NationsError};
use babylon_bsl::structural_verbs::{PendingWrite, WriteTarget};
use babylon_bsl::types::BslType;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, MaterialCircuitState,
    MaterialCircuitTransition, PublicProgramTerms, SetAsideClaim, SiteId,
};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, NationsError>;

/// The council's node type: one where a county's policy names a council, else none.
pub const OWNERS_COUNCIL: &str = "OWNERS_COUNCIL";
/// The part of the force's pay set aside for the council's contracts, in basis points: the rule `nation/set-aside`
/// writes it.
pub const SET_ASIDE: &str = "owners-council/set-aside-bps";
/// Whole-number fields of the council's node: the owners it is made of; the hours that the oppressed nations' people
/// spent in the period against those who hold power over them, and the hours the county's police are paid for; the part
/// set aside, how far it moves in a period and the most it can be; and the period in which it last began, 0 while
/// nothing is set aside.
pub const COUNCIL_COUNTS: [&str; 7] = [
    "owners-council/people",
    "owners-council/pressure",
    "owners-council/force-hours",
    SET_ASIDE,
    "owners-council/step-bps",
    "owners-council/most-bps",
    "owners-council/since",
];
/// What the contracts paid the council's people in the period.
pub const COUNCIL_PAID: &str = "owners-council/paid";

/// A county's police as its public body pays them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ForcePay {
    /// The workplace that the county pays the force at.
    pub site: SiteId,
    /// The whole force's pay for a period, in micros.
    pub micros: i128,
    /// The hours that it pays for.
    pub hours: u64,
}

/// The council as the period opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Council {
    node: NodeId,
    set_aside_bps: u64,
    step_bps: u64,
    most_bps: u64,
    since: u64,
    /// The household accounts that own a business.
    owners: BTreeSet<FinalDemandPrincipalId>,
}

/// The household accounts that own a part of any business.
pub(crate) fn owners(state: &MaterialCircuitState) -> BTreeSet<FinalDemandPrincipalId> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return BTreeSet::new();
    };
    let claims = economy.financial.ownership.iter();
    claims
        .filter_map(|claim| match claim.beneficiary {
            AccountId::Household(owner) => Some(owner),
            _ => None,
        })
        .collect()
}

impl Council {
    /// The council on the graph; none where it holds no node of one.
    ///
    /// # Errors
    /// Refuses an undeclared field, more than one council, or a stored figure that is not whole.
    pub(crate) fn open(
        graph: &impl GraphSubstrate,
        context: StaffingEffectContext<'_>,
        owners: BTreeSet<FinalDemandPrincipalId>,
    ) -> Result<Option<Self>> {
        let node = match graph.nodes(OWNERS_COUNCIL)[..] {
            [] => return Ok(None),
            [node] => node,
            _ => return Err(NationsError::Missing("one owners' council")),
        };
        for field in COUNCIL_COUNTS {
            nations::declared(context, field, &BslType::Int, false)?;
        }
        nations::declared(context, COUNCIL_PAID, &BslType::Currency, false)?;
        Ok(Some(Self {
            node,
            set_aside_bps: nations::node_count(graph, node, SET_ASIDE)?.min(10_000),
            step_bps: nations::node_count(graph, node, "owners-council/step-bps")?,
            most_bps: nations::node_count(graph, node, "owners-council/most-bps")?,
            since: nations::node_count(graph, node, "owners-council/since")?,
            owners,
        }))
    }

    /// Those of `people` who are of the council: whoever lives in an account that owns a business.
    fn members(
        &self,
        people: &BTreeMap<FinalDemandPrincipalId, u64>,
    ) -> Vec<(FinalDemandPrincipalId, u64)> {
        people
            .iter()
            .filter(|(account, people)| **people > 0 && self.owners.contains(account))
            .map(|(account, people)| (*account, *people))
            .collect()
    }

    /// What this period's contracts take out of the police force's pay, and whom they pay: the owners among the
    /// `oppressed`, each account's people of the oppressed nations.
    ///
    /// # Errors
    /// `Arithmetic` past the integers' range.
    pub(crate) fn contracts(
        &self,
        oppressed: &BTreeMap<FinalDemandPrincipalId, u64>,
        force: ForcePay,
    ) -> Result<Option<SetAsideClaim>> {
        let asked = force
            .micros
            .checked_mul(i128::from(self.set_aside_bps))
            .ok_or(NationsError::Arithmetic)?
            / 10_000;
        let to = self.members(oppressed);
        Ok((asked > 0 && !to.is_empty()).then(|| SetAsideClaim {
            site: force.site,
            asked: Currency::from_micro_units(asked),
            to,
        }))
    }

    /// The council's figures as the period closes.
    ///
    /// # Errors
    /// `Arithmetic` past the integers' range.
    pub(crate) fn writes(
        &self,
        period: u64,
        transition: &MaterialCircuitTransition,
        oppressed: &BTreeMap<FinalDemandPrincipalId, u64>,
        (pressure, force_hours): (u64, u64),
    ) -> Result<Vec<PendingWrite>> {
        let since = match (self.set_aside_bps, self.since) {
            (0, _) => 0,
            (_, 0) => period,
            (_, since) => since,
        };
        let counts = [
            self.members(oppressed).iter().map(|row| row.1).sum(),
            pressure,
            force_hours,
            self.set_aside_bps,
            self.step_bps,
            self.most_bps,
            since,
        ];
        let at = WriteTarget::Node(self.node);
        let mut writes = COUNCIL_COUNTS
            .into_iter()
            .zip(counts)
            .map(|(field, value)| nations::count(at.clone(), field, value))
            .collect::<Result<Vec<_>>>()?;
        writes.push(nations::money(at, COUNCIL_PAID, paid(transition)));
        Ok(writes)
    }
}

/// What the period's contracts paid, in micros.
fn paid(transition: &MaterialCircuitTransition) -> i128 {
    let CircuitAccounting::Monetary(economy) = &transition.state.accounting else {
        return 0;
    };
    let programs = &economy.financial.programs;
    let Some(contracts) = programs
        .iter()
        .find(|program| program.terms == PublicProgramTerms::SetAside)
    else {
        return 0;
    };
    let rows = transition.public_programs.iter();
    rows.filter(|row| row.program == contracts.key)
        .map(|row| row.paid.micro_units())
        .sum()
}

#[cfg(test)]
#[path = "owners_council_tests.rs"]
mod tests;
