//! What a seller can make from its people and machines.

use crate::capacity;
use crate::{GoodId, MaterialCatalog, MaterialCircuitError, MaterialCircuitState, SiteId, UnitId};

/// What `site` can make of a product in `period` from people and machines, never from its plan.
///
/// A service provider (the owner of a process that outputs the product): `min(machine batches, floor(labor hours
/// / hours a batch)) x units a batch`, the machine batches read as `process_available` reads them for `period`,
/// the labor row that of `(period, site, labor unit)` (0 when absent), the division rounded down. A shop (a
/// merchant): its labor hours of `period`, as an offer reads them before any owed order; its stock and room are
/// not read. The caller names the period whose labor rows are read: the engine passes the period it plays.
///
/// `state` is the state before attendance is funded, as the compiled opening's is: the labor row then holds the
/// hours the seller's members offer, and `fund_attendance` later sets it to the hours attended, which follow the
/// seller's plan.
///
/// # Errors
/// `ProcessInvariant` for a site that is neither a merchant nor the owner of a process that outputs the product;
/// `Arithmetic` on overflow.
pub fn seller_reach(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    period: u64,
    site: SiteId,
    good: GoodId,
    unit: UnitId,
) -> Result<u64, MaterialCircuitError> {
    let hours_of = |unit_id: UnitId| {
        state
            .labor
            .binary_search_by_key(&(period, site, unit_id), |row| {
                (row.period, row.site_id, row.unit_id)
            })
            .map_or(0, |index| state.labor[index].available)
    };
    if let Some(merchant) = catalog.merchants.iter().find(|row| row.site_id == site) {
        return Ok(hours_of(merchant.labor_unit_id));
    }
    let output = catalog
        .process_outputs
        .iter()
        .find(|row| row.site_id == site && row.good_id == good && row.unit_id == unit)
        .ok_or(MaterialCircuitError::ProcessInvariant)?;
    let machines = capacity::process_available(catalog, state, output.process_id, site, period)?;
    let coefficient = catalog
        .labor_coefficients
        .binary_search_by_key(&output.process_id, |row| row.process_id)
        .ok()
        .map(|index| &catalog.labor_coefficients[index])
        .ok_or(MaterialCircuitError::ProcessInvariant)?;
    let people = hours_of(coefficient.unit_id)
        .checked_div(coefficient.quantity_per_batch)
        .ok_or(MaterialCircuitError::ProcessInvariant)?;
    machines
        .min(people)
        .checked_mul(output.quantity_per_batch)
        .ok_or(MaterialCircuitError::Arithmetic)
}
