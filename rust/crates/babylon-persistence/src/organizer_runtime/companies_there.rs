//! Which company holds a workplace that the organization knows from the inside (ADR570 S8).
//!
//! A company's list of plants isn't in the papers. Our members know who they work for, and an investigation of a
//! workplace finds it out, so the player's own view says it of those workplaces and of no other.

use babylon_material_circuit::{AccountId, CircuitAccounting, MaterialCircuitState, SiteId};
use babylon_practice_contract::{OrganizerStrikeTerms, OrganizerView};
use babylon_tick::material_world::MaterialWorldRegister;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A workplace that the organization knows from the inside, and the company that holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompanyThere {
    pub workplace: OrganizerStrikeTerms,
    /// The company's identity, as the share market has it.
    pub company: [u8; 32],
}

/// The company that holds `site`. A school or a household's own work has none.
fn holder(state: &MaterialCircuitState, site: SiteId) -> Option<[u8; 32]> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return None;
    };
    economy
        .financial
        .ownership
        .iter()
        .find_map(|claim| match claim.beneficiary {
            AccountId::Company(company) if claim.issuer_site_id == site => Some(company.as_bytes()),
            _ => None,
        })
}

/// Our own workplace, those where our members work and those we have investigated, each with its company.
pub(crate) fn read(register: &MaterialWorldRegister, view: &OrganizerView) -> Vec<CompanyThere> {
    let own = register
        .organizer_config()
        .and_then(|config| config.strike)
        .into_iter();
    let investigated = view.investigated_workplaces.iter().map(|row| row.workplace);
    // A workplace where we have members can have been investigated too.
    let known: BTreeMap<_, _> = own
        .chain(view.other_strike_workplaces.iter().copied())
        .chain(investigated)
        .map(|workplace| ((workplace.site_id, workplace.unit_id), workplace))
        .collect();
    known
        .into_values()
        .filter_map(|workplace| {
            let company = holder(register.state(), SiteId::from_bytes(workplace.site_id))?;
            Some(CompanyThere { workplace, company })
        })
        .collect()
}
