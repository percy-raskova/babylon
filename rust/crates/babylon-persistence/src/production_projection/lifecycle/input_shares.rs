//! A business's service inputs where inputs follow the labour employed (PER-379), as the period reader reads
//! them: the writer's rule of `services/requirements.rs` (`input_requirements` and `uncapped_shares`). The
//! buyer's requirement of a service is the period's committed batches of its processes times each process's
//! units of the service a batch; its rows of the service share it by their weights (`quantity_per_period`), by
//! largest remainder in provider order, and nothing caps it.

use super::services::Key;
use super::{ProductionProjectionError, Result};
use babylon_material_circuit::{
    AccountId, CommodityKind, GoodId, MaterialCatalog, MaterialCircuitState, ServiceInputPolicy,
    SiteId, UnitId,
};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

/// Whether the catalog's market policy lets inputs follow the labour employed.
pub(super) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.inputs_follow_labour)
}

/// Each business row's share of its buyer's requirement of the period, by (buyer, provider, good, unit).
///
/// # Errors
/// `State` for an input of a process with no output; `Arithmetic` on overflow or a share that does not fit.
pub(super) fn of(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
) -> Result<BTreeMap<Key, u64>> {
    let requirements = requirements(catalog, prior)?;
    let mut groups = BTreeMap::<(SiteId, GoodId, UnitId), Vec<&ServiceInputPolicy>>::new();
    for row in &catalog.service_inputs {
        groups
            .entry((row.buyer_site_id, row.good_id, row.unit_id))
            .or_default()
            .push(row);
    }
    let mut shares = BTreeMap::new();
    for (key, mut rows) in groups {
        rows.sort_by_key(|row| row.provider_site_id);
        let requirement = requirements.get(&key).copied().unwrap_or(0);
        for (row, share) in rows.iter().zip(dealt(requirement, &rows)?) {
            shares.insert(
                (AccountId::Site(key.0), row.provider_site_id, key.1, key.2),
                u64::try_from(share).map_err(|_| ProductionProjectionError::Arithmetic)?,
            );
        }
    }
    Ok(shares)
}

/// The period's committed batches times each service input's units a batch, by buyer and service.
fn requirements(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
) -> Result<BTreeMap<(SiteId, GoodId, UnitId), u128>> {
    let services: BTreeSet<_> = catalog
        .commodities
        .iter()
        .filter(|row| matches!(row.kind, CommodityKind::PeriodService { .. }))
        .map(|row| (row.good_id, row.unit_id))
        .collect();
    let owners: BTreeMap<_, _> = catalog
        .process_outputs
        .iter()
        .map(|row| (row.process_id, row.site_id))
        .collect();
    let plans: BTreeMap<_, _> = prior
        .production_commitments
        .iter()
        .filter(|row| row.period == prior.period)
        .map(|row| (row.process_id, row.planned_batches))
        .collect();
    let mut requirements = BTreeMap::<_, u128>::new();
    for input in &catalog.input_coefficients {
        if !services.contains(&(input.good_id, input.unit_id)) {
            continue;
        }
        let site = *owners
            .get(&input.process_id)
            .ok_or(ProductionProjectionError::State)?;
        let batches = plans.get(&input.process_id).copied().unwrap_or(0);
        let total = requirements
            .entry((site, input.good_id, input.unit_id))
            .or_default();
        *total = u128::from(batches)
            .checked_mul(u128::from(input.quantity_per_batch))
            .and_then(|asked| total.checked_add(asked))
            .ok_or(ProductionProjectionError::Arithmetic)?;
    }
    Ok(requirements)
}

/// `requirement` over the rows by their weights: each row its floor, and the units left over one each to the
/// rows with the largest remainders, the earlier row on a tie; nothing where the weights sum to zero.
fn dealt(requirement: u128, rows: &[&ServiceInputPolicy]) -> Result<Vec<u128>> {
    let weights = rows.iter().try_fold(0_u128, |sum, row| {
        sum.checked_add(u128::from(row.quantity_per_period))
            .ok_or(ProductionProjectionError::Arithmetic)
    })?;
    if weights == 0 {
        return Ok(vec![0; rows.len()]);
    }
    let mut shares = Vec::with_capacity(rows.len());
    let mut remainders = Vec::with_capacity(rows.len());
    let mut floors = 0_u128;
    for (index, row) in rows.iter().enumerate() {
        let product = requirement
            .checked_mul(u128::from(row.quantity_per_period))
            .ok_or(ProductionProjectionError::Arithmetic)?;
        let floor = product / weights;
        floors = floors
            .checked_add(floor)
            .ok_or(ProductionProjectionError::Arithmetic)?;
        shares.push(floor);
        remainders.push((Reverse(product % weights), index));
    }
    remainders.sort_unstable();
    let left = requirement
        .checked_sub(floors)
        .and_then(|left| usize::try_from(left).ok())
        .ok_or(ProductionProjectionError::Arithmetic)?;
    for &(_, index) in remainders.iter().take(left) {
        shares[index] += 1;
    }
    Ok(shares)
}

#[cfg(test)]
mod tests {
    use super::dealt;
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{GoodId, ServiceInputPolicy, SiteId, UnitId};

    fn row(provider: u8, weight: u64) -> ServiceInputPolicy {
        ServiceInputPolicy {
            buyer_site_id: SiteId::from_bytes([1; 32]),
            provider_site_id: SiteId::from_bytes([provider; 32]),
            good_id: GoodId::from_bytes([2; 32]),
            unit_id: UnitId::from_bytes([3; 32]),
            quantity_per_period: weight,
            maximum_purchase: 1,
            cash_floor: Currency::from_micro_units(0),
        }
    }

    #[test]
    fn a_requirement_is_shared_by_weight_and_capped_by_nothing() {
        let (a, b) = (row(4, 70), row(5, 30));
        assert_eq!(dealt(1000, &[&a, &b]), Ok(vec![700, 300]));
        assert_eq!(dealt(21000, &[&a]), Ok(vec![21000]));
    }

    #[test]
    fn the_units_left_over_go_to_the_largest_remainders_then_the_earlier_row() {
        let (a, b, c) = (row(4, 1), row(5, 1), row(6, 1));
        assert_eq!(dealt(5, &[&a, &b, &c]), Ok(vec![2, 2, 1]));
        assert_eq!(dealt(7, &[&a, &b]), Ok(vec![4, 3]));
    }

    #[test]
    fn rows_of_no_weight_share_nothing() {
        let a = row(4, 0);
        assert_eq!(dealt(9, &[&a]), Ok(vec![0]));
    }
}
