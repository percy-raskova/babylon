//! The state force and the federal force, recomputed from the captured defines and the opening
//! each time a campaign is admitted (ADR347 B.1, E.2). Nothing here is stored.
//!
//! Each force takes City PD's payroll rule for its own QCEW owner: its payroll site is the
//! public-administration site of that owner in Michigan with the most employee persons, a tie
//! refuses, and so does a site that employs fewer persons than the force has positions. Under
//! one scenario wage the force is paid that wage; under observed wages, its site's wage. Its
//! payroll is positions × hours per person × wage, named and never moved.
//!
//! The state force's positions are Observed. The federal force's are Derived: the FBI publishes
//! no field office's headcount, so the force takes floor(national positions × Michigan persons ÷
//! national persons) of the opening's own household persons.

use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_practice_contract::{
    ForceDetention, ForceJurisdiction, ForceKind, ForcePayroll, StateForces,
};

use crate::economic_catalog::{EconomicCatalogError, EconomicOpening, EconomicSiteSeed};
use crate::national_economy::laws::Jurisdiction;
use crate::national_economy::{
    GameForcePolicy, GameWages, NationalGamePolicy, NATIONAL_SCENARIO_ID,
};

use std::result::Result as StdResult;

type Result<T> = StdResult<T, EconomicCatalogError>;

/// Michigan's two-digit Census prefix: both forces act on the Wayne campaign from Michigan.
const MICHIGAN: [u8; 2] = *b"26";

/// The stable actor key a force's acts are named by.
pub(crate) fn actor_key(kind: ForceKind) -> StableElementKey {
    let local_name = match kind {
        ForceKind::CityPd => "wayne-city-pd",
        ForceKind::StatePolice => "michigan-state-police",
        ForceKind::Federal => "federal-force-michigan",
    };
    StableElementKey::Node {
        scenario: NATIONAL_SCENARIO_ID.into(),
        local_name: local_name.into(),
    }
}

/// The forces the captured policy authors, each with its payroll site in `opening`.
/// `going_wage_micros` is the county review's going wage, where the organization's members live,
/// at which state support is priced. A policy that authors neither table carries neither force.
///
/// # Errors
/// Refuses a force whose payroll site the opening does not hold (none, a tie, or too few
/// employees), whose site pays no single wage, whose state support has no going wage, and an
/// overflow.
pub(crate) fn assemble(
    policy: &NationalGamePolicy,
    opening: &EconomicOpening,
    going_wage_micros: Option<i128>,
) -> Result<StateForces> {
    let state_police = policy
        .forces
        .state_police
        .as_ref()
        .map(|terms| {
            force(
                ForceKind::StatePolice,
                terms.positions,
                terms,
                policy,
                opening,
                going_wage_micros,
            )
        })
        .transpose()?;
    let federal = policy
        .forces
        .federal_force
        .as_ref()
        .map(|terms| {
            let positions = michigan_share(opening, terms.positions)?;
            force(
                ForceKind::Federal,
                positions,
                terms,
                policy,
                opening,
                going_wage_micros,
            )
        })
        .transpose()?;
    let forces = StateForces {
        state_police,
        federal,
    };
    forces
        .validate()
        .map_err(|_| EconomicCatalogError::Opening("a force's payroll does not hold"))?;
    Ok(forces)
}

fn force(
    kind: ForceKind,
    positions: u64,
    terms: &GameForcePolicy,
    policy: &NationalGamePolicy,
    opening: &EconomicOpening,
    going_wage_micros: Option<i128>,
) -> Result<ForcePayroll> {
    let site = payroll_site(opening, kind.owner(), positions)?;
    let wage = match policy.wages {
        GameWages::Single(wage) => wage.micro_units(),
        GameWages::Observed => super::city_pd::site_wage(opening, site.site_id)?,
    };
    let hours_per_position = policy.work_hours_per_person;
    let payroll_micros =
        babylon_practice_contract::force_payroll_micros(positions, hours_per_position, wage)
            .map_err(|_| EconomicCatalogError::Arithmetic)?;
    let support = match terms.detention_support_periods {
        Some(periods) => Some((
            periods,
            going_wage_micros.ok_or(EconomicCatalogError::Opening(
                "state police support needs the county review's going wage",
            ))?,
        )),
        None => None,
    };
    let detention = ForceDetention::priced(kind, terms.detention_hours, wage, support)
        .map_err(|_| EconomicCatalogError::Opening("a force's detention terms do not price"))?;
    let jurisdiction = match kind {
        ForceKind::CityPd => {
            return Err(EconomicCatalogError::Opening(
                "City PD is captured in its own configuration",
            ))
        }
        ForceKind::StatePolice => ForceJurisdiction::State(MICHIGAN),
        ForceKind::Federal => ForceJurisdiction::Nation,
    };
    Ok(ForcePayroll {
        kind,
        actor_id: super::city_pd::actor_id_of(&actor_key(kind))?,
        jurisdiction,
        positions,
        hours_per_position,
        hourly_wage_micros: wage,
        payroll_micros,
        payroll_site_account_id: site.site_id.as_bytes(),
        detention: Some(detention),
    })
}

fn in_michigan(location: EconomicLocation) -> bool {
    Jurisdiction::located(location).parent() == Some(Jurisdiction::State(MICHIGAN))
}

/// floor(`national_positions` × Michigan persons ÷ national persons), over the opening's domestic
/// households; a household abroad or in a dependency is outside the nation.
///
/// # Errors
/// Refuses an opening with no domestic person or no Michigan person, and an overflow.
pub(crate) fn michigan_share(opening: &EconomicOpening, national_positions: u64) -> Result<u64> {
    let mut michigan = 0_u64;
    let mut nation = 0_u64;
    for household in &opening.households {
        if matches!(
            Jurisdiction::located(household.location),
            Jurisdiction::Outside(_)
        ) {
            continue;
        }
        nation = nation
            .checked_add(household.persons)
            .ok_or(EconomicCatalogError::Arithmetic)?;
        if in_michigan(household.location) {
            michigan = michigan
                .checked_add(household.persons)
                .ok_or(EconomicCatalogError::Arithmetic)?;
        }
    }
    if michigan == 0 || nation == 0 {
        return Err(EconomicCatalogError::Opening(
            "federal force positions: the opening holds no Michigan or national persons",
        ));
    }
    // Integer division of non-negative operands is the floor the design names.
    let share = u128::from(national_positions)
        .checked_mul(u128::from(michigan))
        .ok_or(EconomicCatalogError::Arithmetic)?
        / u128::from(nation);
    u64::try_from(share).map_err(|_| EconomicCatalogError::Arithmetic)
}

/// The public-administration site of `owner` in Michigan with the most employee persons. The
/// choice reads the owner on the site's source and never an identifier, so a tie refuses.
pub(crate) fn payroll_site(
    opening: &EconomicOpening,
    owner: QcewOwnership,
    positions: u64,
) -> Result<&EconomicSiteSeed> {
    let mut best: Option<(u64, &EconomicSiteSeed)> = None;
    let mut tied = false;
    for site in &opening.sites {
        if !in_michigan(site.location)
            || site.function != EconomicFunction::PublicProvisioning
            || super::tiers::source_owner(&site.source) != Some(owner)
        {
            continue;
        }
        let employees = super::city_pd::employee_persons(opening, site.site_id)?;
        match best {
            Some((most, _)) if employees < most => {}
            Some((most, _)) if employees == most => tied = true,
            _ => {
                best = Some((employees, site));
                tied = false;
            }
        }
    }
    let Some((employees, site)) = best else {
        return Err(EconomicCatalogError::Opening(
            "force payroll site: no public-provisioning site of its owner in Michigan",
        ));
    };
    if tied {
        return Err(EconomicCatalogError::Opening(
            "force payroll site: two sites employ equally many persons",
        ));
    }
    if employees < positions {
        return Err(EconomicCatalogError::Opening(
            "force payroll site: it employs fewer persons than the force has positions",
        ));
    }
    Ok(site)
}

#[cfg(test)]
#[path = "forces_tests.rs"]
mod tests;
