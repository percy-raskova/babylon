use super::{
    AssetBook, Definitions, MaterialCircuitState, MaterialTickReceipts, ProductionProjectionError,
    Result,
};
use babylon_material_circuit::{
    technique, AccountId, EquipmentAssetId, EquipmentCohortId, EquipmentPosition,
    InstalledEquipmentCohort, MaterialCatalog,
};
use std::collections::BTreeMap;

/// Each usable cohort's age of the period at the step its process stands at (ADR371): the batches the engine ages
/// it by, run or idle (`MachineRate::age`). A cohort not usable by the period has none.
fn ages(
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
        let rate = technique::rate(catalog, position, process, definition)
            .map_err(ProductionProjectionError::of_technique)?;
        for cohort in group
            .iter()
            .filter(|c| c.usable_from_period <= prior.period)
        {
            let age = rate
                .age(cohort.units, cohort.remaining_service_batches)
                .map_err(ProductionProjectionError::of_technique)?;
            result.insert(cohort.id, age);
        }
    }
    result.retain(|_, age| *age > 0);
    Ok(result)
}

/// Every usable cohort ages once by its age; the cost of a process that produced is the site's wear carried into
/// output, and the cost of a process that produced nothing is held within the site's unused service expense.
pub(super) fn reconcile(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    position: &EquipmentPosition,
    receipt: &MaterialTickReceipts,
    definitions: &Definitions<'_>,
    assets: &mut AssetBook,
) -> Result<BTreeMap<EquipmentCohortId, InstalledEquipmentCohort>> {
    let mut cohorts: BTreeMap<_, _> = position.cohorts.iter().map(|r| (r.id, r.clone())).collect();
    let mut ages = ages(catalog, prior, position, definitions)?;
    let produced: BTreeMap<_, _> = receipt
        .production
        .iter()
        .filter(|r| r.produced_batches > 0)
        .map(|r| (r.process_id, r.produced_batches))
        .collect();
    let mut by_process = BTreeMap::new();
    let mut running = BTreeMap::new();
    let mut idle = BTreeMap::new();
    for r in &receipt.equipment_wear {
        r.validate().map_err(|_| ProductionProjectionError::State)?;
        let cohort = cohorts
            .get_mut(&r.cohort_id)
            .ok_or(ProductionProjectionError::State)?;
        let (binding, _) = definitions.get(cohort.process_id)?;
        let key = EquipmentAssetId::Installed(r.cohort_id);
        if r.period != prior.period
            || (r.process_id, r.site_id) != (cohort.process_id, binding.site_id)
            || r.opening_service_batches != cohort.remaining_service_batches
            || ages.remove(&r.cohort_id) != Some(r.aged_batches)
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
        super::add(&mut by_process, r.process_id, r.aged_batches)?;
        let book = if produced.contains_key(&r.process_id) {
            &mut running
        } else {
            &mut idle
        };
        super::add_cost(book, AccountId::Site(r.site_id), r.transferred)?;
    }
    if !ages.is_empty()
        || produced
            .iter()
            .any(|(process, made)| by_process.get(process).is_some_and(|age| age < made))
    {
        return Err(ProductionProjectionError::State);
    }
    cohorts.retain(|_, r| r.remaining_service_batches > 0);
    let actual: BTreeMap<_, _> = receipt
        .income
        .iter()
        .filter(|r| r.statement.equipment_wear_capitalized.micro_units() > 0)
        .map(|r| (r.account, r.statement.equipment_wear_capitalized))
        .collect();
    running.retain(|_, v| v.micro_units() > 0);
    let unused = |account| {
        receipt
            .income
            .iter()
            .find(|r| r.account == account)
            .map(|r| r.statement.unused_service_expense)
    };
    if running != actual
        || idle
            .iter()
            .any(|(account, cost)| unused(*account).is_none_or(|held| held < *cost))
    {
        return Err(ProductionProjectionError::State);
    }
    Ok(cohorts)
}
