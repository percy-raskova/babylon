//! Carry the household close forward to the next material opening.
use super::model::{
    HouseholdLifecycleBook, HouseholdLifecyclePosition, HouseholdLifecycleReceipt, JailedHousehold,
    Result, INVALID,
};
use crate::{
    CircuitAccounting, HouseholdTimeAccounting, JailReceipt, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, RecurringEconomy,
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
/// What a close did to every resident account, and those of its people who went to jail or came home (ADR493).
type LifecycleClose = (Vec<HouseholdLifecycleReceipt>, Vec<JailReceipt>);

/// Take the adults of `jailed` out of the account that `row` closed, and bring home those who come back.
pub(super) fn move_jailed(
    position: &mut HouseholdLifecyclePosition,
    row: &mut HouseholdLifecycleReceipt,
    jailed: &JailedHousehold,
) -> Result<JailReceipt> {
    let signed = |count| i64::try_from(count).map_err(|_| MaterialCircuitError::Arithmetic);
    position.jail(row.period, jailed.taken, jailed.home)?;
    row.closing = position.ages;
    row.from_jail = signed(jailed.home)? - signed(jailed.taken)?;
    row.closing_households = row.opening_households.min(row.closing.persons()?);
    row.validate()?;
    Ok(JailReceipt {
        period: row.period,
        principal_id: jailed.principal_id,
        taken: jailed.taken,
        looking: jailed.looking,
        idle: jailed.idle,
        home: jailed.home,
    })
}

/// Close every resident account. `jailed` names each account at most once, in the order of its principals, and only
/// accounts that somebody left for jail or came home to.
pub(crate) fn close(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    jailed: &[JailedHousehold],
) -> Result<LifecycleClose> {
    let sound = jailed
        .windows(2)
        .all(|pair| pair[0].principal_id < pair[1].principal_id)
        && jailed.iter().all(|row| {
            row.taken.max(row.home) > 0 && row.looking.saturating_add(row.idle) <= row.taken
        });
    if !sound || (!jailed.is_empty() && state.household_lifecycle().is_none()) {
        return Err(INVALID);
    }
    let CircuitAccounting::Monetary(e) = &mut state.accounting else {
        return Ok((vec![], vec![]));
    };
    let HouseholdTimeAccounting::Modeled(t) = &mut e.household_time else {
        return Ok((vec![], vec![]));
    };
    let Some(life) = t.lifecycle.as_mut() else {
        return Ok((vec![], vec![]));
    };
    let recurring = e.recurring.as_mut().ok_or(INVALID)?;
    let cohorts = &mut recurring.households;
    let mut results = Vec::with_capacity(life.positions.len());
    let mut jail = Vec::with_capacity(jailed.len());
    let mut waiting = jailed.iter().peekable();
    let (common, own) = (life.rates, &life.own_rates);
    for p in &mut life.positions {
        let index = cohorts
            .binary_search_by_key(&p.principal_id, |r| r.principal_id)
            .map_err(|_| INVALID)?;
        let c = &mut cohorts[index];
        if c.persons != p.ages.persons()? {
            return Err(INVALID);
        }
        let rates = own.get(&p.principal_id).copied().unwrap_or(common);
        let mut row = p.next(rates, state.period, c.households)?;
        if let Some(moved) = waiting.next_if(|moved| moved.principal_id == p.principal_id) {
            jail.push(move_jailed(p, &mut row, moved)?);
        }
        c.persons = row.closing.persons()?;
        c.households = row.closing_households;
        results.push(row);
    }
    if waiting.next().is_some() {
        return Err(INVALID);
    }
    life.workforce.follow(&mut results)?;
    if let Some(periods) = life.purchase_buffer_periods {
        rebase_purchases(catalog, recurring, life, periods)?;
    }
    Ok((results, jail))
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
