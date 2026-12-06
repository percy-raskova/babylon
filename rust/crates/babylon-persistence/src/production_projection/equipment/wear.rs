use super::{
    AssetBook, Definitions, MaterialCircuitState, MaterialTickReceipts, ProductionProjectionError,
    Result,
};
use babylon_material_circuit::{
    technique, AccountId, EquipmentAssetId, EquipmentCohortId, EquipmentPosition,
    InstalledEquipmentCohort, MaterialCatalog,
};
use std::collections::{BTreeMap, BTreeSet};

/// Each cohort's batches of the period at the step its process stands at: the shares the engine wears them by,
/// the process rounded once (PER-388). At step 0 a cohort's share is min(units × batches a machine, service left).
fn shares(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    position: &EquipmentPosition,
    definitions: &Definitions<'_>,
) -> Result<BTreeMap<EquipmentCohortId, u64>> {
    let mut result = BTreeMap::new();
    for group in position
        .cohorts
        .chunk_by(|a, b| a.process_id == b.process_id)
    {
        let process = group[0].process_id;
        let (_, definition) = definitions.get(process)?;
        let shares = technique::rate(catalog, position, process, definition)
            .and_then(|rate| rate.shares(&technique::usable(group, prior.period)))
            .map_err(ProductionProjectionError::of_technique)?;
        result.extend(group.iter().map(|cohort| cohort.id).zip(shares));
    }
    Ok(result)
}

pub(super) fn reconcile(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    position: &EquipmentPosition,
    receipt: &MaterialTickReceipts,
    definitions: &Definitions<'_>,
    assets: &mut AssetBook,
) -> Result<BTreeMap<EquipmentCohortId, InstalledEquipmentCohort>> {
    let mut cohorts: BTreeMap<_, _> = position.cohorts.iter().map(|r| (r.id, r.clone())).collect();
    let shares = shares(catalog, prior, position, definitions)?;
    let mut seen = BTreeSet::new();
    let mut used = BTreeMap::new();
    let mut costs = BTreeMap::new();
    for r in &receipt.equipment_wear {
        r.validate().map_err(|_| ProductionProjectionError::State)?;
        let cohort = cohorts
            .get_mut(&r.cohort_id)
            .ok_or(ProductionProjectionError::State)?;
        let (binding, _) = definitions.get(cohort.process_id)?;
        let key = EquipmentAssetId::Installed(r.cohort_id);
        if r.period != prior.period
            || !seen.insert(r.cohort_id)
            || (r.process_id, r.site_id) != (cohort.process_id, binding.site_id)
            || cohort.usable_from_period > prior.period
            || r.opening_service_batches != cohort.remaining_service_batches
            || shares
                .get(&r.cohort_id)
                .is_none_or(|&share| r.used_batches > share)
            || assets.get(&key) != Some(&(r.site_id, r.opening_carrying))
        {
            return Err(ProductionProjectionError::State);
        }
        cohort.remaining_service_batches = r.remaining_service_batches;
        if r.remaining_service_batches == 0 {
            assets.remove(&key);
        } else {
            assets.insert(key, (r.site_id, r.closing_carrying));
        }
        super::add(&mut used, r.process_id, r.used_batches)?;
        super::add_cost(&mut costs, AccountId::Site(r.site_id), r.carried_to_output)?;
    }
    cohorts.retain(|_, r| r.remaining_service_batches > 0);
    let expected: BTreeMap<_, _> = receipt
        .production
        .iter()
        .filter(|r| r.produced_batches > 0)
        .map(|r| (r.process_id, r.produced_batches))
        .collect();
    if used != expected {
        return Err(ProductionProjectionError::State);
    }
    let actual: BTreeMap<_, _> = receipt
        .income
        .iter()
        .filter(|r| r.statement.equipment_wear_capitalized.micro_units() > 0)
        .map(|r| (r.account, r.statement.equipment_wear_capitalized))
        .collect();
    costs.retain(|_, v| v.micro_units() > 0);
    if costs != actual {
        return Err(ProductionProjectionError::State);
    }
    Ok(cohorts)
}
