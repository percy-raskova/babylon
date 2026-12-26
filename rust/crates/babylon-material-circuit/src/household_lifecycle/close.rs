//! Carry the household close forward to the next material opening.
use super::model::{
    HouseholdLifecycleBook, HouseholdLifecycleReceipt, ResidentAges, Result, StarvedHousehold,
    INVALID,
};
use crate::{
    CircuitAccounting, HouseholdTimeAccounting, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, RecurringEconomy, StarvationReceipt,
};
impl MaterialCircuitState {
    /// Household-specific resident positions, when the source modeled age composition.
    #[must_use]
    pub fn household_lifecycle(&self) -> Option<&HouseholdLifecycleBook> {
        let CircuitAccounting::Monetary(e) = &self.accounting else {
            return None;
        };
        let HouseholdTimeAccounting::Modeled(t) = &e.household_time else {
            return None;
        };
        t.lifecycle.as_ref()
    }
}
/// What a close did to every resident account, and the part of its deaths that hunger caused.
type LifecycleClose = (Vec<HouseholdLifecycleReceipt>, Vec<StarvationReceipt>);

/// Close every resident account. `starved` names each account at most once, in the order of its
/// principals; an account it does not name lost nobody to hunger.
pub(crate) fn close(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    starved: &[StarvedHousehold],
) -> Result<LifecycleClose> {
    if starved
        .windows(2)
        .any(|p| p[0].principal_id >= p[1].principal_id)
    {
        return Err(INVALID);
    }
    let nobody = |starved: &[StarvedHousehold]| {
        if starved.is_empty() {
            Ok((vec![], vec![]))
        } else {
            Err(INVALID)
        }
    };
    let CircuitAccounting::Monetary(e) = &mut state.accounting else {
        return nobody(starved);
    };
    let HouseholdTimeAccounting::Modeled(t) = &mut e.household_time else {
        return nobody(starved);
    };
    let Some(life) = t.lifecycle.as_mut() else {
        return nobody(starved);
    };
    let recurring = e.recurring.as_mut().ok_or(INVALID)?;
    let cohorts = &mut recurring.households;
    let mut results = Vec::with_capacity(life.positions.len());
    let mut hunger = Vec::with_capacity(starved.len());
    let mut waiting = starved.iter().peekable();
    for p in &mut life.positions {
        let index = cohorts
            .binary_search_by_key(&p.principal_id, |r| r.principal_id)
            .map_err(|_| INVALID)?;
        let c = &mut cohorts[index];
        if c.persons != p.ages.persons()? {
            return Err(INVALID);
        }
        let dying = waiting
            .next_if(|row| row.principal_id == p.principal_id)
            .map_or(0, |row| row.persons);
        let (row, deaths) = p.advance(life.rates, state.period, c.households, dying)?;
        if deaths != ResidentAges::default() {
            hunger.push(StarvationReceipt {
                period: state.period,
                principal_id: p.principal_id,
                deaths,
            });
        }
        c.persons = row.closing.persons()?;
        c.households = row.closing_households;
        results.push(row);
    }
    if waiting.next().is_some() {
        return Err(INVALID);
    }
    if let Some(periods) = life.purchase_buffer_periods {
        rebase_purchases(catalog, recurring, life, periods)?;
    }
    Ok((results, hunger))
}

pub(super) fn rebase_purchases(
    catalog: &MaterialCatalog,
    recurring: &mut RecurringEconomy,
    life: &HouseholdLifecycleBook,
    periods: u64,
) -> Result<()> {
    for purchase in &mut recurring.household_purchases {
        if life.position(purchase.principal_id).is_none() {
            continue;
        }
        let key = (purchase.principal_id, purchase.good_id, purchase.unit_id);
        let Ok(need) = catalog
            .household_needs
            .binary_search_by_key(&key, |v| (v.principal_id, v.good_id, v.unit_id))
        else {
            // A purchase row for a want alone stays as written.
            continue;
        };
        let cohort = recurring
            .households
            .binary_search_by_key(&purchase.principal_id, |v| v.principal_id)
            .map_err(|_| INVALID)?;
        let units =
            catalog.household_needs[need].required_quantity(&recurring.households[cohort])?;
        purchase.maximum_purchase = units
            .checked_mul(periods)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        purchase.target_closing_stock =
            if crate::services::is_service(catalog, purchase.good_id, purchase.unit_id) {
                0
            } else {
                units
            };
    }
    Ok(())
}
