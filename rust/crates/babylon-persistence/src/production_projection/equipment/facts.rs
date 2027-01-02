//! Leaf implementation for the parent module; public paths stay on the parent.

use super::{decisions, installation, wear};

use super::super::ProductionProjectionError;

use babylon_kernel::currency::Currency;

use babylon_material_circuit::{
    technique, CapacitySupply, CircuitAccounting, EquipmentAssetId, EquipmentBinding,
    EquipmentCohortId, EquipmentDefinition, EquipmentDefinitionId, EquipmentPosition, GoodId,
    InstalledEquipmentCohort, MaterialCatalog, MaterialCircuitState, ProcessId,
    ProductiveEquipment, RollingProcessSupply, SiteId, UnitId,
};

use babylon_tick::material_world::MaterialTickReceipts;

use std::collections::BTreeMap;
use std::result::Result as StdResult;

pub(in crate::production_projection) type Result<T> = StdResult<T, ProductionProjectionError>;

pub(in crate::production_projection) type AssetBook =
    BTreeMap<EquipmentAssetId, (SiteId, Currency)>;

pub(in crate::production_projection) type MaterialKey = (SiteId, GoodId, UnitId);

pub(in crate::production_projection) type LaborKey = (SiteId, UnitId);

#[derive(Default)]
pub(in crate::production_projection) struct EquipmentFacts {
    pub materials: BTreeMap<MaterialKey, u64>,
    /// Hours awaiting work, then actual hours used; never a fresh labor allocation.
    pub labor: BTreeMap<LaborKey, (u64, u64)>,
}

pub(in crate::production_projection) fn get(
    catalog: &MaterialCatalog,
) -> Option<&ProductiveEquipment> {
    match &catalog.capacity_policy {
        CapacitySupply::Rolling(s) => match &s.processes {
            RollingProcessSupply::Equipment(e) => Some(e),
            RollingProcessSupply::CapturedNameplate(_) => None,
        },
        CapacitySupply::FiniteSchedule => None,
    }
}

pub(in crate::production_projection) struct Definitions<'a> {
    processes: BTreeMap<ProcessId, (&'a EquipmentBinding, &'a EquipmentDefinition)>,
    pub(in crate::production_projection) materials:
        BTreeMap<EquipmentDefinitionId, Vec<(GoodId, UnitId, u64)>>,
}

impl<'a> Definitions<'a> {
    pub(in crate::production_projection) fn new(e: &'a ProductiveEquipment) -> Result<Self> {
        let definitions: BTreeMap<_, _> = e.definitions.iter().map(|r| (r.id, r)).collect();
        let mut processes = BTreeMap::new();
        let mut materials = BTreeMap::new();
        for d in &e.definitions {
            materials.insert(d.id, vec![(d.equipment_good_id, d.equipment_unit_id, 1)]);
        }
        for r in &e.installation_inputs {
            materials
                .get_mut(&r.definition_id)
                .ok_or(ProductionProjectionError::State)?
                .push((r.good_id, r.unit_id, r.quantity_per_equipment_unit));
        }
        for b in &e.bindings {
            let d = *definitions
                .get(&b.definition_id)
                .ok_or(ProductionProjectionError::State)?;
            if processes.insert(b.process_id, (b, d)).is_some() {
                return Err(ProductionProjectionError::State);
            }
        }
        if definitions.len() != e.definitions.len() {
            return Err(ProductionProjectionError::State);
        }
        Ok(Self {
            processes,
            materials,
        })
    }
    pub(in crate::production_projection) fn get(
        &self,
        process: ProcessId,
    ) -> Result<(&EquipmentBinding, &EquipmentDefinition)> {
        self.processes
            .get(&process)
            .copied()
            .ok_or(ProductionProjectionError::State)
    }
}

pub(in crate::production_projection) fn validate(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<EquipmentFacts> {
    let Some(equipment) = get(catalog) else {
        if receipt.installation.is_empty()
            && receipt.equipment_wear.is_empty()
            && receipt.investment.is_empty()
            && receipt.installation_decisions.is_empty()
        {
            return Ok(EquipmentFacts::default());
        }
        return Err(ProductionProjectionError::State);
    };
    if prior.period.checked_add(1) != Some(current.period) || receipt.resolve_tick != prior.period {
        return Err(ProductionProjectionError::State);
    }
    let position = &prior.capacity_reservations.equipment;
    let closing = &current.capacity_reservations.equipment;
    let definitions = Definitions::new(equipment)?;
    let mut assets = asset_book(prior)?;
    let mut cohorts =
        wear::reconcile(catalog, prior, position, receipt, &definitions, &mut assets)?;
    let rooms = decisions::validate(
        catalog,
        prior,
        position,
        equipment,
        receipt,
        &definitions,
        &cohorts,
    )?;
    let (pending, facts) = installation::reconcile(
        catalog,
        prior,
        equipment,
        receipt,
        &definitions,
        &mut assets,
        &mut cohorts,
    )?;
    remeasure(catalog, position, closing, &mut cohorts)?;
    let closing_cohorts: BTreeMap<_, _> =
        closing.cohorts.iter().map(|r| (r.id, r.clone())).collect();
    let closing_pending: BTreeMap<_, _> =
        closing.pending.iter().map(|r| (r.id, r.clone())).collect();
    if closing_cohorts.len() != closing.cohorts.len()
        || closing_pending.len() != closing.pending.len()
        || cohorts != closing_cohorts
        || !closing
            .rooms
            .iter()
            .map(|r| (r.process_id, r.units))
            .eq(rooms)
        || pending != closing_pending
        || assets != asset_book(current)?
    {
        return Err(ProductionProjectionError::State);
    }
    validate_capacity(catalog, current)?;
    Ok(facts)
}

/// Where a process's step took effect at the close, each of its tracked cohorts' service is rescaled from the
/// factor it stood at to the factor stored for the step, keeping at least one batch, as the engine rescales it
/// (PER-388).
fn remeasure(
    catalog: &MaterialCatalog,
    prior: &EquipmentPosition,
    closing: &EquipmentPosition,
    cohorts: &mut BTreeMap<EquipmentCohortId, InstalledEquipmentCohort>,
) -> Result<()> {
    for row in &closing.techniques {
        let from = technique::standing(prior, row.process_id);
        if from.step == row.step {
            continue;
        }
        technique::range_of(catalog, row.process_id).ok_or(ProductionProjectionError::State)?;
        for cohort in cohorts
            .values_mut()
            .filter(|cohort| cohort.process_id == row.process_id)
        {
            cohort.remaining_service_batches = technique::rescale(
                cohort.remaining_service_batches,
                from.machine_factor_ppb,
                row.machine_factor_ppb,
            )
            .map_err(ProductionProjectionError::of_technique)?
            .max(1);
        }
    }
    Ok(())
}

pub(in crate::production_projection) fn asset_book(
    state: &MaterialCircuitState,
) -> Result<AssetBook> {
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Err(ProductionProjectionError::State);
    };
    let mut values = BTreeMap::new();
    for r in e.costs.snapshot().equipment {
        if r.amount.micro_units() < 0 || values.insert(r.asset, (r.owner, r.amount)).is_some() {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(values)
}

pub(in crate::production_projection) fn add<K: Ord>(
    values: &mut BTreeMap<K, u64>,
    key: K,
    quantity: u64,
) -> Result<()> {
    let total = values.entry(key).or_default();
    *total = total
        .checked_add(quantity)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    Ok(())
}

pub(in crate::production_projection) fn add_cost<K: Ord>(
    values: &mut BTreeMap<K, Currency>,
    key: K,
    amount: Currency,
) -> Result<()> {
    let total = values.entry(key).or_insert(Currency::from_micro_units(0));
    *total = total
        .checked_add(amount)
        .map_err(|_| ProductionProjectionError::Arithmetic)?;
    Ok(())
}

pub(in crate::production_projection) fn validate_capacity(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<()> {
    let CapacitySupply::Rolling(_) = &catalog.capacity_policy else {
        return Err(ProductionProjectionError::State);
    };
    // Each process's batches at the step it stands at (PER-388).
    let expected: BTreeMap<_, _> = technique::process_capacities(
        catalog,
        &state.capacity_reservations.equipment,
        state.period,
    )
    .map_err(|_| ProductionProjectionError::State)?
    .into_iter()
    .map(|r| ((r.site_id, r.process_id), r.batches_per_period))
    .collect();
    let actual: BTreeMap<_, _> = state
        .capacities
        .iter()
        .map(|r| ((r.site_id, r.process_id), r.available_batches))
        .collect();
    if actual.len() != state.capacities.len()
        || expected != actual
        || state.capacities.iter().any(|r| r.period != state.period)
    {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}
