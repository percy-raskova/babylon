//! The single private production reducer shared by current material transitions.

use crate::adjustment::HiringBound;
use crate::valuation::CostClose;
use crate::CompanyBasisAsset;
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

use crate::clearing::MarketTable;
use crate::inventory;
use crate::inventory::{InventoryKey, InventoryLedger};
use crate::services::ServiceClose;
use crate::transition;
use crate::transition::MaterialContext;
use crate::AccountId;
use crate::CircuitAccounting;
use crate::InputOutputCoefficient;
use crate::InputStop;
use crate::LaborCoefficient;
use crate::MaterialCatalog;
use crate::MaterialCircuitState;
use crate::MoneyTransferReceipt;
use crate::ProcessOutput;
use crate::ProductionCommitment;
use crate::ServiceStage;
use crate::WentWithoutReceipt;
use crate::{
    MaterialCircuitError, ProcessId, ProductionReceipt, SiteId, UnitId, MAX_MATERIAL_CIRCUIT_ROWS,
    MAX_PRODUCTION_RESOURCE_GROUPS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum ProductionResourceKey {
    Input(InventoryKey),
    Labor(SiteId, UnitId),
}

#[derive(Debug, Clone, Copy)]
struct ProductionResourceRequest {
    commitment_index: usize,
    quantity_per_batch: u64,
    requested: u128,
    /// The batches `requested` was reckoned for.
    batches: u64,
    /// What a shortage of this resource stops.
    stops: InputStop,
}

#[derive(Clone, Copy)]
enum ProductionResources {
    InputsOnly,
    InputsAndLabor,
}

/// What a workplace set out to make, for the inputs that stop only a part of its work.
#[derive(Clone, Copy)]
enum SetOut<'a> {
    /// A plan is being made: each process wants the batches its custom and its machines allow, whatever hands and
    /// money cut them to afterwards. A stock of zero then costs the part of that plan the input stops, once.
    Planning(&'a [ProductionCommitment]),
    /// The plan is being carried out. It already counts the stocks it was made on, and it took every service it
    /// asked for as given, so only a service that didn't come cuts it further.
    Working,
}

/// Complete process demand before labor capacity constrains next-period planning.
pub(crate) struct ProcessLaborRequest {
    pub(crate) process_id: ProcessId,
    pub(crate) site_id: SiteId,
    pub(crate) unit_id: UnitId,
    pub(crate) hours: u64,
}

pub(crate) fn process_output(
    catalog: &MaterialCatalog,
    process: ProcessId,
) -> Option<&ProcessOutput> {
    catalog
        .process_outputs
        .binary_search_by_key(&process, |row| row.process_id)
        .ok()
        .map(|index| &catalog.process_outputs[index])
}

/// The labour of a batch of a process at the step it stands at (PER-388).
fn labor_coefficient(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    process: ProcessId,
) -> Result<LaborCoefficient, MaterialCircuitError> {
    crate::technique::labour(catalog, state, process)?.ok_or(MaterialCircuitError::ProcessInvariant)
}

fn input_coefficients(catalog: &MaterialCatalog, process: ProcessId) -> &[InputOutputCoefficient] {
    let start = catalog
        .input_coefficients
        .partition_point(|row| row.process_id < process);
    let end = catalog
        .input_coefficients
        .partition_point(|row| row.process_id <= process);
    &catalog.input_coefficients[start..end]
}

pub(crate) fn validate_unique_rows(
    state: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    let duplicate = transition::has_duplicate(&state.inventory, |row| {
        (row.site_id, row.good_id, row.unit_id)
    }) || transition::has_duplicate(&state.capacities, |row| {
        (row.period, row.site_id, row.process_id)
    }) || transition::has_duplicate(&state.labor, |row| {
        (row.period, row.site_id, row.unit_id)
    }) || transition::has_duplicate(&state.production_commitments, |row| {
        (row.period, row.site_id, row.process_id)
    });
    if duplicate {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    Ok(())
}

pub(crate) fn validate_processes(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    let process_ids: BTreeSet<_> = catalog
        .process_outputs
        .iter()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
        .map(|row| row.process_id)
        .collect();
    for row in state.capacities.iter().take(MAX_MATERIAL_CIRCUIT_ROWS + 1) {
        let output = process_output(catalog, row.process_id);
        if output.is_none_or(|output| output.site_id != row.site_id) {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
    }
    for row in state
        .production_commitments
        .iter()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
    {
        let output = process_output(catalog, row.process_id);
        if output.is_none_or(|output| output.site_id != row.site_id) {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
        if !process_ids.contains(&row.process_id) {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
    }
    Ok(())
}

pub(crate) fn validate_periods(state: &MaterialCircuitState) -> Result<(), MaterialCircuitError> {
    if state.period == 0
        || state
            .production_commitments
            .iter()
            .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
            .any(|row| row.period != state.period || row.planned_batches == 0)
        || state
            .capacities
            .iter()
            .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
            .any(|row| row.period < state.period)
        || state
            .labor
            .iter()
            .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
            .any(|row| row.period < state.period)
    {
        return Err(MaterialCircuitError::PeriodInvariant);
    }
    Ok(())
}

fn process_capacity(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    process: ProcessId,
    site: SiteId,
    period: u64,
) -> Result<u64, MaterialCircuitError> {
    crate::capacity::process_available(catalog, state, process, site, period)
}

fn labor_capacity_index(
    state: &MaterialCircuitState,
    site: SiteId,
    unit: UnitId,
    period: u64,
) -> Option<usize> {
    state
        .labor
        .binary_search_by_key(&(period, site, unit), |row| {
            (row.period, row.site_id, row.unit_id)
        })
        .ok()
}

fn initial_production_allocations(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    commitments: &[ProductionCommitment],
    period: u64,
    resources: ProductionResources,
    funded: Option<&InventoryLedger>,
) -> Result<Vec<u64>, MaterialCircuitError> {
    let mut service_requests = BTreeMap::<InventoryKey, u64>::new();
    if let Some(funded) = funded {
        // A market policy admits the orders in their stage; the cap is what buyers could fund.
        service_requests.extend(funded.iter().map(|(&key, &quantity)| (key, quantity)));
    } else if period == state.period {
        for order in state
            .service_orders
            .iter()
            .filter(|r| r.performance_period == period)
        {
            let requested = service_requests
                .entry((order.provider_site_id, order.good_id, order.unit_id))
                .or_default();
            *requested = requested
                .checked_add(order.quantity)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    let mut allocations = Vec::with_capacity(commitments.len());
    for commitment in commitments.iter().take(MAX_MATERIAL_CIRCUIT_ROWS + 1) {
        let output = process_output(catalog, commitment.process_id)
            .ok_or(MaterialCircuitError::ProcessInvariant)?;
        if output.site_id != commitment.site_id || commitment.period != period {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
        let mut batches = commitment.planned_batches.min(process_capacity(
            catalog,
            state,
            commitment.process_id,
            commitment.site_id,
            period,
        )?);
        if period == state.period && crate::services::stage(catalog, output)?.is_some() {
            let funded = service_requests
                .get(&(output.site_id, output.good_id, output.unit_id))
                .copied()
                .unwrap_or(0);
            batches = batches.min(funded.div_ceil(output.quantity_per_batch));
        }
        allocations.push(
            if matches!(resources, ProductionResources::InputsAndLabor) {
                crate::maintenance::limit_batches(
                    catalog,
                    state,
                    commitment.process_id,
                    period,
                    batches,
                )?
            } else {
                batches
            },
        );
    }
    Ok(allocations)
}

fn add_production_request(
    groups: &mut BTreeMap<ProductionResourceKey, Vec<ProductionResourceRequest>>,
    key: ProductionResourceKey,
    commitment_index: usize,
    (quantity_per_batch, stops): (u64, InputStop),
    batches: u64,
) -> Result<(), MaterialCircuitError> {
    let requested = u128::from(quantity_per_batch)
        .checked_mul(u128::from(batches))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    groups
        .entry(key)
        .or_default()
        .push(ProductionResourceRequest {
            commitment_index,
            quantity_per_batch,
            requested,
            batches,
            stops,
        });
    Ok(())
}

fn production_resource_groups(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    commitments: &[ProductionCommitment],
    allocations: &[u64],
    (resources, set_out): (ProductionResources, SetOut<'_>),
) -> Result<BTreeMap<ProductionResourceKey, Vec<ProductionResourceRequest>>, MaterialCircuitError> {
    let mut groups = BTreeMap::new();
    let bounded_commitments = commitments
        .iter()
        .enumerate()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1);
    for (index, commitment) in bounded_commitments {
        let labor = labor_coefficient(catalog, state, commitment.process_id)?;
        if matches!(resources, ProductionResources::InputsAndLabor) {
            add_production_request(
                &mut groups,
                ProductionResourceKey::Labor(commitment.site_id, labor.unit_id),
                index,
                (labor.quantity_per_batch, InputStop::All),
                allocations[index],
            )?;
        }
        for input in input_coefficients(catalog, commitment.process_id) {
            let batches = match (input.stops, set_out) {
                (InputStop::All, _) => allocations[index],
                (InputStop::Half, SetOut::Planning(wanted)) => {
                    wanted[index].planned_batches.max(allocations[index])
                }
                (InputStop::Half, SetOut::Working)
                    if crate::services::is_service(catalog, input.good_id, input.unit_id) =>
                {
                    allocations[index]
                }
                (InputStop::Half, SetOut::Working) | (InputStop::None, _) => continue,
            };
            add_production_request(
                &mut groups,
                ProductionResourceKey::Input((commitment.site_id, input.good_id, input.unit_id)),
                index,
                (input.quantity_per_batch, input.stops),
                batches,
            )?;
        }
    }
    Ok(groups)
}

fn production_resource_available(
    state: &MaterialCircuitState,
    inventory: &InventoryLedger,
    key: ProductionResourceKey,
    period: u64,
) -> u64 {
    match key {
        ProductionResourceKey::Input(inventory_key) => {
            inventory.get(&inventory_key).copied().unwrap_or(0)
        }
        ProductionResourceKey::Labor(site, unit) => labor_capacity_index(state, site, unit, period)
            .map_or(0, |index| state.labor[index].available),
    }
}

fn wide_product(multiplier: u64, multiplicand: u128) -> [u64; 3] {
    let low_mask = u128::from(u64::MAX);
    let low_multiplicand =
        u64::try_from(multiplicand & low_mask).expect("masking a u128 to 64 low bits must fit u64");
    let low_product = u128::from(multiplier) * u128::from(low_multiplicand);
    let high_product = u128::from(multiplier) * (multiplicand >> 64) + (low_product >> 64);
    let high_limb =
        u64::try_from(high_product >> 64).expect("shifting a u128 right by 64 bits must fit u64");
    let middle_limb =
        u64::try_from(high_product & low_mask).expect("masking a u128 to 64 low bits must fit u64");
    let low_limb =
        u64::try_from(low_product & low_mask).expect("masking a u128 to 64 low bits must fit u64");
    [high_limb, middle_limb, low_limb]
}

pub(crate) fn proportional_floor(
    available: u64,
    requested: u128,
    total: u128,
) -> Result<u64, MaterialCircuitError> {
    if total == 0 || requested > total {
        return Err(MaterialCircuitError::Arithmetic);
    }
    let target = wide_product(available, requested);
    let mut quotient = 0_u64;
    for bit in (0_u32..64).rev() {
        let candidate = quotient | (1_u64 << bit);
        if candidate <= available && wide_product(candidate, total) <= target {
            quotient = candidate;
        }
    }
    Ok(quotient)
}

fn apply_production_resource_limits(
    state: &MaterialCircuitState,
    inventory: &InventoryLedger,
    period: u64,
    groups: &BTreeMap<ProductionResourceKey, Vec<ProductionResourceRequest>>,
    allocations: &mut [u64],
) -> Result<(), MaterialCircuitError> {
    if groups.len() > MAX_PRODUCTION_RESOURCE_GROUPS {
        return Err(MaterialCircuitError::RowLimit);
    }
    for (key, requests) in groups.iter().take(MAX_PRODUCTION_RESOURCE_GROUPS) {
        let total = requests
            .iter()
            .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
            .try_fold(0_u128, |sum, request| {
                sum.checked_add(request.requested)
                    .ok_or(MaterialCircuitError::Arithmetic)
            })?;
        let available = production_resource_available(state, inventory, *key, period);
        for request in requests.iter().take(MAX_MATERIAL_CIRCUIT_ROWS + 1) {
            let granted_units = if u128::from(available) >= total {
                request.requested
            } else {
                u128::from(proportional_floor(available, request.requested, total)?)
            };
            let granted_batches = granted_units / u128::from(request.quantity_per_batch);
            let granted_batches =
                u64::try_from(granted_batches).map_err(|_| MaterialCircuitError::Arithmetic)?;
            let granted_batches = request.stops.batches(request.batches, granted_batches);
            allocations[request.commitment_index] =
                allocations[request.commitment_index].min(granted_batches);
        }
    }
    Ok(())
}

fn allocate_production_batches(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    inventory: &InventoryLedger,
    commitments: &[ProductionCommitment],
    period: u64,
    (resources, set_out): (ProductionResources, SetOut<'_>),
    funded: Option<&InventoryLedger>,
) -> Result<Vec<u64>, MaterialCircuitError> {
    let mut allocations =
        initial_production_allocations(catalog, state, commitments, period, resources, funded)?;
    let groups = production_resource_groups(
        catalog,
        state,
        commitments,
        &allocations,
        (resources, set_out),
    )?;
    apply_production_resource_limits(state, inventory, period, &groups, &mut allocations)?;
    Ok(allocations)
}

/// What a stage of services reads and writes beyond production itself.
pub(crate) struct ServiceStageBooks<'a> {
    pub(crate) services: &'a mut ServiceClose,
    pub(crate) movements: &'a mut Vec<MoneyTransferReceipt>,
    pub(crate) markets: &'a mut MarketTable,
    /// What the batches were made without.
    pub(crate) missing: &'a mut Vec<WentWithoutReceipt>,
}

fn execute_production(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    inventory: &mut InventoryLedger,
    receipts: &mut Vec<ProductionReceipt>,
    costs: &mut CostClose,
    phase: Option<ServiceStage>,
    books: ServiceStageBooks<'_>,
) -> Result<(), MaterialCircuitError> {
    let ServiceStageBooks {
        services,
        movements,
        markets,
        missing,
    } = books;
    let mut commitments = Vec::new();
    let mut later = Vec::new();
    for row in std::mem::take(&mut state.production_commitments) {
        let output = process_output(catalog, row.process_id)
            .ok_or(MaterialCircuitError::ProcessInvariant)?;
        if crate::services::stage(catalog, output)? == phase {
            commitments.push(row);
        } else {
            later.push(row);
        }
    }
    state.production_commitments = later;
    // With a market policy the stage's orders are not admitted yet: batches are capped by what
    // buyers could fund at the posted prices, and the orders are priced once the output is known.
    let mut funded = match phase {
        Some(this) if catalog.market_clearing.is_some() => {
            Some(services.funded_at_quotes(catalog, state, this)?)
        }
        _ => None,
    };
    // A product a household's shared request reaches may be carried to (C6): its batches are its plan's, and are
    // cut to what its admitted orders need once the stage's markets are admitted.
    let open = match (phase, funded.as_mut()) {
        (Some(this), Some(funded)) => {
            let open = services.open_to_carry(catalog, this)?;
            for key in &open {
                funded.insert(*key, u64::MAX);
            }
            open
        }
        _ => BTreeSet::new(),
    };
    let mut allocations = allocate_production_batches(
        catalog,
        state,
        inventory,
        &commitments,
        state.period,
        (ProductionResources::InputsAndLabor, SetOut::Working),
        funded.as_ref(),
    )?;
    // Only a market policy admits orders in their stage; without one `allocate` shares the output.
    if let Some(stage) = phase.filter(|_| catalog.market_clearing.is_some()) {
        let potential = crate::services::potential_output(catalog, &commitments, &allocations)?;
        services.admit_stage(catalog, state, stage, &potential, costs, movements, markets)?;
        services.cut_to_admitted(
            catalog,
            state.period,
            &open,
            (&commitments, &mut allocations),
        )?;
    }
    if phase.is_some() {
        services.allocate(catalog, state, &commitments, &mut allocations)?;
    }
    let inputs = debit_production_allocations(
        catalog,
        state,
        inventory,
        &commitments,
        &allocations,
        costs,
        missing,
    )?;
    credit_production_allocations(
        MaterialContext {
            catalog,
            state: &mut *state,
        },
        inventory,
        commitments,
        &allocations,
        &inputs,
        receipts,
        costs,
    )
}

pub(crate) fn execute_shared_production(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    phase: Option<ServiceStage>,
    books: ServiceStageBooks<'_>,
) -> Result<Vec<ProductionReceipt>, MaterialCircuitError> {
    let mut inventory = inventory::take_inventory(state);
    let mut receipts = Vec::new();
    execute_production(
        catalog,
        state,
        &mut inventory,
        &mut receipts,
        costs,
        phase,
        books,
    )?;
    inventory::publish_inventory(state, inventory);
    Ok(receipts)
}

/// Takes what the batches use out of the stocks and says what they cost. What stops all of the work goes first, since
/// the batches were cut to it; what stops half or none of it takes what is left, and the rest is gone without.
fn debit_production_allocations(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    inventory: &mut InventoryLedger,
    commitments: &[ProductionCommitment],
    allocations: &[u64],
    costs: &mut CostClose,
    missing: &mut Vec<WentWithoutReceipt>,
) -> Result<Vec<Currency>, MaterialCircuitError> {
    let worked: Vec<_> = commitments
        .iter()
        .zip(allocations.iter().copied())
        .enumerate()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
        .filter(|(_, (_, batches))| *batches > 0)
        .collect();
    let mut inputs = vec![Currency::from_micro_units(0); commitments.len()];
    for stops_all in [true, false] {
        for &(index, (commitment, batches)) in &worked {
            let cost = consume_production_inputs(
                (catalog, state.period),
                inventory,
                (commitment.process_id, commitment.site_id, batches),
                stops_all,
                costs,
                missing,
            )?;
            inputs[index] = inputs[index]
                .checked_add(cost)
                .map_err(|_| MaterialCircuitError::Arithmetic)?;
        }
    }
    for (_, (commitment, batches)) in worked {
        use_labor(catalog, state, commitment, batches)?;
    }
    Ok(inputs)
}

fn credit_production_allocations(
    context: MaterialContext<'_>,
    inventory: &mut InventoryLedger,
    commitments: Vec<ProductionCommitment>,
    allocations: &[u64],
    inputs: &[Currency],
    receipts: &mut Vec<ProductionReceipt>,
    costs: &mut CostClose,
) -> Result<(), MaterialCircuitError> {
    let MaterialContext { catalog, state } = context;
    let bounded_commitments = commitments
        .into_iter()
        .enumerate()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1);
    for (index, commitment) in bounded_commitments {
        let output = process_output(catalog, commitment.process_id)
            .cloned()
            .ok_or(MaterialCircuitError::ProcessInvariant)?;
        let batches = allocations[index];
        let produced = output
            .quantity_per_batch
            .checked_mul(batches)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let labor = labor_coefficient(catalog, state, output.process_id)?;
        let wear = costs.wear(catalog, state, output.process_id, batches)?;
        let inputs = inputs[index]
            .checked_add(wear)
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        costs.output(&labor, &output, batches, inputs)?;
        inventory::credit_inventory(
            inventory,
            (output.site_id, output.good_id, output.unit_id),
            produced,
        )?;
        receipts.push(ProductionReceipt {
            process_id: commitment.process_id,
            site_id: commitment.site_id,
            planned_batches: commitment.planned_batches,
            produced_batches: batches,
        });
    }
    Ok(())
}

/// The inputs of one process's batches that stop all of its work, or those that don't.
fn consume_production_inputs(
    (catalog, period): (&MaterialCatalog, u64),
    inventory: &mut InventoryLedger,
    (process, site, batches): (ProcessId, SiteId, u64),
    stops_all: bool,
    costs: &mut CostClose,
    missing: &mut Vec<WentWithoutReceipt>,
) -> Result<Currency, MaterialCircuitError> {
    let mut input_cost = Currency::from_micro_units(0);
    for row in input_coefficients(catalog, process)
        .iter()
        .filter(|row| (row.stops == InputStop::All) == stops_all)
    {
        let (good, unit) = (row.good_id, row.unit_id);
        let needed = row
            .quantity_per_batch
            .checked_mul(batches)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let available = inventory.get(&(site, good, unit)).copied().unwrap_or(0);
        let quantity = if stops_all {
            needed
        } else {
            needed.min(available)
        };
        if quantity < needed {
            missing.push(WentWithoutReceipt {
                period,
                process_id: process,
                site_id: site,
                good_id: good,
                unit_id: unit,
                units: needed - quantity,
            });
        }
        if quantity == 0 {
            continue;
        }
        let withdrawn = costs.input(
            (AccountId::Site(site), good, unit),
            available,
            quantity,
            CompanyBasisAsset::Process(site, process),
        )?;
        input_cost = input_cost
            .checked_add(withdrawn)
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        inventory::debit_inventory(
            inventory,
            (site, good, unit),
            quantity,
            MaterialCircuitError::ProcessInvariant,
        )?;
    }
    Ok(input_cost)
}

/// Takes the hours of a process's batches off its workplace's clock.
fn use_labor(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    commitment: &ProductionCommitment,
    batches: u64,
) -> Result<(), MaterialCircuitError> {
    let labor = labor_coefficient(catalog, state, commitment.process_id)?;
    let labor_used = labor
        .quantity_per_batch
        .checked_mul(batches)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let index = labor_capacity_index(state, commitment.site_id, labor.unit_id, state.period)
        .ok_or(MaterialCircuitError::ProcessInvariant)?;
    state.labor[index].available = state.labor[index]
        .available
        .checked_sub(labor_used)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}

fn recurring_demand_cap(state: &MaterialCircuitState, process: ProcessId) -> u64 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return u64::MAX;
    };
    let Some(recurring) = &economy.recurring else {
        return u64::MAX;
    };
    recurring
        .production
        .binary_search_by_key(&process, |row| row.process_id)
        .ok()
        .map_or(0, |index| recurring.production[index].planned_batches)
}

/// Existing funded freight can inform plans but never enters current usable
/// stock. Each remaining stage's declared loss is applied to its forecast.
pub(crate) fn planning_inventory(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    next_period: u64,
) -> Result<InventoryLedger, MaterialCircuitError> {
    let mut inventory: InventoryLedger = state
        .inventory
        .iter()
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.quantity))
        .collect();
    crate::services::planning_grants(catalog, state, next_period, &mut inventory)?;
    if !matches!(&state.accounting, CircuitAccounting::Monetary(economy) if economy.recurring.is_some())
    {
        return Ok(inventory);
    }
    for lot in &state.freight {
        let mut arrival = lot.stage_arrival_period;
        let mut quantity = lot.quantity;
        let start = catalog.route_stages.partition_point(|row| {
            (row.route_id, row.stage_index) < (lot.route_id, lot.current_stage_index)
        });
        let end = catalog
            .route_stages
            .partition_point(|row| row.route_id <= lot.route_id);
        for stage in &catalog.route_stages[start..end] {
            if stage.stage_index > lot.current_stage_index {
                arrival = arrival
                    .checked_add(u64::from(stage.travel_periods))
                    .ok_or(MaterialCircuitError::Arithmetic)?;
            }
            let loss = u128::from(quantity) * u128::from(stage.loss_ppm)
                / u128::from(crate::FREIGHT_LOSS_PARTS_PER_MILLION);
            quantity -= u64::try_from(loss).map_err(|_| MaterialCircuitError::Arithmetic)?;
        }
        if arrival <= next_period {
            inventory::credit_inventory(
                &mut inventory,
                (lot.destination_site_id, lot.good_id, lot.unit_id),
                quantity,
            )?;
        }
    }
    Ok(inventory)
}

fn next_period_candidates(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    next_period: u64,
) -> Result<Vec<ProductionCommitment>, MaterialCircuitError> {
    catalog
        .process_outputs
        .iter()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
        .map(|output| {
            Ok(ProductionCommitment {
                process_id: output.process_id,
                site_id: output.site_id,
                period: next_period,
                planned_batches: process_capacity(
                    catalog,
                    state,
                    output.process_id,
                    output.site_id,
                    next_period,
                )?
                .min(recurring_demand_cap(state, output.process_id)),
            })
        })
        .collect()
}

fn derive_next_period_production(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    inventory: &InventoryLedger,
    next_period: u64,
    bound: Option<&HiringBound>,
) -> Result<(), MaterialCircuitError> {
    let wanted = next_period_candidates(catalog, state, next_period)?;
    let mut candidates = wanted.clone();
    // A crew stays on the rolls one period longer than its hours are paid. Batches nobody is paid for would still
    // ask for their services and pay for them, so a workplace that hires for less plans for less too
    // (`hiring_reads_refused_services`).
    let reads_refusals = catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.hiring_reads_refused_services);
    if let Some(bound) = bound.filter(|_| reads_refusals) {
        for row in &mut candidates {
            row.planned_batches = bound.capped_batches(row.process_id, row.planned_batches);
        }
    }
    let allocations = allocate_production_batches(
        catalog,
        state,
        inventory,
        &candidates,
        next_period,
        (
            ProductionResources::InputsAndLabor,
            SetOut::Planning(&wanted),
        ),
        None,
    )?;
    let bounded_candidates = candidates
        .into_iter()
        .enumerate()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1);
    for (index, candidate) in bounded_candidates {
        let batches = allocations[index];
        if batches > 0 {
            state.production_commitments.push(ProductionCommitment {
                process_id: candidate.process_id,
                site_id: candidate.site_id,
                period: next_period,
                planned_batches: batches,
            });
        }
    }
    Ok(())
}

/// Uses the same simultaneous shared-input allocation without a labor resource group.
/// This reads the closed inventory and returns zeros too; it does not publish plans.
pub(crate) fn derive_shared_labor_requests(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    next_period: u64,
) -> Result<Vec<ProcessLaborRequest>, MaterialCircuitError> {
    let inventory = planning_inventory(catalog, state, next_period)?;
    let candidates = next_period_candidates(catalog, state, next_period)?;
    let allocations = allocate_production_batches(
        catalog,
        state,
        &inventory,
        &candidates,
        next_period,
        (
            ProductionResources::InputsOnly,
            SetOut::Planning(&candidates),
        ),
        None,
    )?;
    candidates
        .iter()
        .zip(allocations)
        .map(|(candidate, batches)| {
            let coefficient = labor_coefficient(catalog, state, candidate.process_id)?;
            Ok(ProcessLaborRequest {
                process_id: candidate.process_id,
                site_id: candidate.site_id,
                unit_id: coefficient.unit_id,
                hours: batches
                    .checked_mul(coefficient.quantity_per_batch)
                    .ok_or(MaterialCircuitError::Arithmetic)?,
            })
        })
        .collect()
}

/// Material and nameplate demand excludes employment and enabled service.
pub(crate) fn prospective_batches(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    process: ProcessId,
    period: u64,
) -> Result<u64, MaterialCircuitError> {
    let inventory = planning_inventory(catalog, state, period)?;
    let candidates = next_period_candidates(catalog, state, period)?;
    let allocations = allocate_production_batches(
        catalog,
        state,
        &inventory,
        &candidates,
        period,
        (
            ProductionResources::InputsOnly,
            SetOut::Planning(&candidates),
        ),
        None,
    )?;
    candidates
        .iter()
        .zip(allocations)
        .find(|(candidate, _)| candidate.process_id == process)
        .map(|(_, batches)| batches)
        .ok_or(MaterialCircuitError::MaintenanceInvariant)
}

pub(crate) fn derive_shared_production(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    next_period: u64,
    bound: Option<&HiringBound>,
) -> Result<(), MaterialCircuitError> {
    let inventory = planning_inventory(catalog, state, next_period)?;
    derive_next_period_production(catalog, state, &inventory, next_period, bound)?;
    prune_consumed_capacity(state, next_period);
    Ok(())
}

fn prune_consumed_capacity(state: &mut MaterialCircuitState, next_period: u64) {
    state.capacities = std::mem::take(&mut state.capacities)
        .into_iter()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
        .filter(|row| row.period >= next_period)
        .collect();
    state.labor = std::mem::take(&mut state.labor)
        .into_iter()
        .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
        .filter(|row| row.period >= next_period)
        .collect();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::CapacityReservations;
    use crate::GoodId;

    fn numbered_identity(index: usize) -> [u8; 32] {
        let mut bytes = [0_u8; 32];
        let number = u64::try_from(index).expect("designed group bound fits u64");
        bytes[24..].copy_from_slice(&number.to_be_bytes());
        bytes
    }

    fn empty_state() -> MaterialCircuitState {
        MaterialCircuitState {
            period: 1,
            accounting: CircuitAccounting::PhysicalControl,
            service_connections: vec![],
            service_orders: vec![],
            route_stage_capacities: vec![],
            inventory: vec![],
            orders: vec![],
            freight: vec![],
            corridor_capacities: vec![],
            capacities: vec![],
            labor: vec![],
            production_commitments: vec![],
            final_demand_principals: vec![],
            final_demand_orders: vec![],
            maintenance_service: None,
            capacity_reservations: CapacityReservations::default(),
        }
    }

    #[test]
    fn resource_group_bound_covers_both_families_and_refuses_plus_one() {
        let site = SiteId::from_bytes([1; 32]);
        let unit = UnitId::from_bytes([2; 32]);
        let mut groups = BTreeMap::new();
        for index in 0..MAX_PRODUCTION_RESOURCE_GROUPS {
            groups.insert(
                ProductionResourceKey::Input((
                    site,
                    GoodId::from_bytes(numbered_identity(index)),
                    unit,
                )),
                Vec::new(),
            );
        }
        let last_key = ProductionResourceKey::Input((
            site,
            GoodId::from_bytes(numbered_identity(MAX_PRODUCTION_RESOURCE_GROUPS - 1)),
            unit,
        ));
        groups.insert(
            last_key,
            vec![ProductionResourceRequest {
                commitment_index: 0,
                quantity_per_batch: 1,
                requested: 1,
                batches: 1,
                stops: InputStop::All,
            }],
        );
        let mut allocations = [1];
        assert_eq!(
            apply_production_resource_limits(
                &empty_state(),
                &BTreeMap::new(),
                1,
                &groups,
                &mut allocations,
            ),
            Ok(())
        );
        assert_eq!(allocations, [0]);

        groups.insert(
            ProductionResourceKey::Input((
                site,
                GoodId::from_bytes(numbered_identity(MAX_PRODUCTION_RESOURCE_GROUPS)),
                unit,
            )),
            Vec::new(),
        );
        assert_eq!(
            apply_production_resource_limits(
                &empty_state(),
                &BTreeMap::new(),
                1,
                &groups,
                &mut allocations,
            ),
            Err(MaterialCircuitError::RowLimit)
        );
    }

    #[test]
    fn wide_proportional_floor_is_exact_without_overflow() {
        for available in 0_u64..=20 {
            for total in 1_u128..=20 {
                for requested in 0_u128..=total {
                    assert_eq!(
                        proportional_floor(available, requested, total),
                        Ok(
                            available * u64::try_from(requested).expect("small request fits u64")
                                / u64::try_from(total).expect("small total fits u64")
                        )
                    );
                }
            }
        }
        assert_eq!(
            proportional_floor(u64::MAX, u128::MAX - 1, u128::MAX),
            Ok(u64::MAX - 1)
        );
    }
}
