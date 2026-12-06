//! Machines follow the staff (PER-378): where the market policy sets `equipment_follows_staff`, the machines a
//! purchase decision aims to hold (its plan's, or its replacement target where that is more) are no more than
//! the staff of the process's site can work, so a provider whose buyers ask for more than its people can make does
//! not order machines no one is there to run. A process with no labour, or a policy that does not set the flag, is
//! not capped.

use super::{ProductiveEquipment, Result};
use crate::{CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitState};
use crate::{ProcessId, SiteId, UnitId};
use std::collections::BTreeMap;

/// Whether the catalog's market policy caps machines at what the staff can work.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_follows_staff)
}

/// The most machines each process with labour may aim to hold: the batches its site's staff can work at each
/// labour unit its process uses (the fewest), `floor(hours its members offered in the closing period at the site
/// and unit / the process's hours a batch at that unit)`, over the batches a machine serves in a period, rounded
/// up. The hours are those the public plan counts (`services::market::staffed_plans`): every member employed at a
/// site and unit, with what that member offered this period. A process whose labour units all ask for no hours has
/// no row.
///
/// # Errors
/// `EquipmentInvariant` for a process without a definition; `Arithmetic` on overflow.
pub(super) fn workable(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    content: &ProductiveEquipment,
) -> Result<BTreeMap<ProcessId, u64>> {
    let mut found = BTreeMap::new();
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(found);
    };
    let mut offered: BTreeMap<_, u64> = BTreeMap::new();
    for row in economy
        .member_labor
        .iter()
        .filter(|row| row.period == state.period)
    {
        let hours = offered.entry(row.member_id).or_insert(0);
        *hours = hours
            .checked_add(row.available_hours)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut hours: BTreeMap<(SiteId, UnitId), u64> = BTreeMap::new();
    for terms in &economy.employment {
        let Some(&given) = offered.get(&terms.member_id) else {
            continue;
        };
        let at = hours.entry((terms.site_id, terms.unit_id)).or_insert(0);
        *at = at
            .checked_add(given)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut per_batch: BTreeMap<(ProcessId, UnitId), u64> = BTreeMap::new();
    for row in &catalog.labor_coefficients {
        let sum = per_batch.entry((row.process_id, row.unit_id)).or_insert(0);
        *sum = sum
            .checked_add(row.quantity_per_batch)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    for p in &content.investment_policies {
        let (binding, definition) = content.definition(p.process_id)?;
        let mut batches: Option<u64> = None;
        for (&(_, unit), &labor) in per_batch
            .range((p.process_id, UnitId::from_bytes([0; 32]))..)
            .take_while(|((process, _), _)| *process == p.process_id)
            .filter(|(_, &labor)| labor > 0)
        {
            let given = hours.get(&(binding.site_id, unit)).copied().unwrap_or(0);
            let covered = given / labor;
            batches = Some(batches.map_or(covered, |most| most.min(covered)));
        }
        if let Some(batches) = batches {
            found.insert(
                p.process_id,
                batches.div_ceil(definition.batches_per_unit_per_period.max(1)),
            );
        }
    }
    Ok(found)
}
