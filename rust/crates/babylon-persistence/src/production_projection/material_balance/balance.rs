//! Leaf implementation for the parent module; public paths stay on the parent.

#[cfg(test)]
use crate::michigan_material::MichiganMaterialCatalog;

use std::collections::{BTreeMap, BTreeSet};

use babylon_material_circuit::{
    GoodId, MaterialCatalog, MaterialCircuitState, OrderId, OrderRow, ProcessId, SiteId, UnitId,
};

use babylon_tick::material_world::MaterialTickReceipts;

use serde::{Deserialize, Serialize};

use super::super::outbound::CompletedPeriod;
use super::super::ProductionProjectionError;

use super::super::lifecycle::PeriodOrders;
use crate::michigan_economy;

/// One complete committed period's local inventory accounts. Absent at foundation.
/// The enclosing authorized observation binds campaign, perspective and evidence.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedMaterialBalance {
    pub period: u64,
    pub rows: Vec<ProductionMaterialBalanceRow>,
}

/// Exact local stock account for one site/good/unit, never a sum across units.
/// Arrivals already exclude in-transit loss. Delivery and realization are not
/// additional stock credits. All quantities are Derived from committed evidence.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionMaterialBalanceRow {
    pub site_id: String,
    pub good_id: String,
    pub unit_id: String,
    pub good: String,
    pub unit: String,
    pub opening: u64,
    pub arrivals: u64,
    pub local_received: u64,
    pub local_transferred: u64,
    pub final_demand_fulfilled: u64,
    pub produced: u64,
    pub consumed: u64,
    /// Spare parts used by maintenance, separate from productive recipe inputs.
    pub maintenance_consumed: u64,
    /// Equipment and complementary materials transferred into installation work in progress.
    pub installation_consumed: u64,
    pub dispatched: u64,
    pub closing: u64,
}

pub(in crate::production_projection) type Principal = (SiteId, GoodId, UnitId);

pub(in crate::production_projection) type Ledger = BTreeMap<Principal, Amounts>;

pub(in crate::production_projection) type Processes = BTreeMap<ProcessId, Process>;

pub(in crate::production_projection) type Orders = BTreeMap<OrderId, OrderPrincipal>;

pub(in crate::production_projection) type Movements = BTreeMap<OrderId, Movement>;

#[derive(Default)]
pub(in crate::production_projection) struct Amounts {
    opening: u64,
    arrivals: u64,
    local_received: u64,
    local_transferred: u64,
    final_demand_fulfilled: u64,
    produced: u64,
    consumed: u64,
    maintenance_consumed: u64,
    installation_consumed: u64,
    dispatched: u64,
    closing: u64,
}

#[derive(PartialEq, Eq)]
pub(in crate::production_projection) struct Process {
    output: Principal,
    output_per_batch: u64,
    inputs: BTreeMap<(GoodId, UnitId), u64>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::production_projection) struct OrderPrincipal {
    supplier: SiteId,
    buyer: SiteId,
    good: GoodId,
    unit: UnitId,
}

#[derive(Default)]
pub(in crate::production_projection) struct Movement {
    dispatched: u64,
    local_transferred: u64,
    arrived: u64,
    lost: u64,
    delivered: u64,
    realized: u64,
}

/// Inputs have already passed the enclosing material identity verification.
/// A missing completed family is legitimate only at the true foundation.
#[cfg(test)]
pub(in crate::production_projection) fn project_material_balance(
    catalog: &MichiganMaterialCatalog,
    material_catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    receipt: Option<&MaterialTickReceipts>,
) -> Result<Option<CompletedMaterialBalance>, ProductionProjectionError> {
    project_with_labels(
        material_catalog,
        current,
        prior,
        receipt,
        None,
        |good, unit| {
            catalog
                .goods()
                .iter()
                .find(|row| row.id() == good && row.unit_id() == unit)
                .map(|row| (row.label.clone(), row.unit_key.clone()))
        },
    )
}

pub(in crate::production_projection) fn project_with_labels(
    catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    receipt: Option<&MaterialTickReceipts>,
    period: Option<&CompletedPeriod>,
    labels: impl Fn(GoodId, UnitId) -> Option<(String, String)>,
) -> Result<Option<CompletedMaterialBalance>, ProductionProjectionError> {
    let maintenance = super::super::maintenance::completed(catalog, current, prior, receipt)?;
    let (prior, receipt) = match (prior, receipt) {
        (None, None) if current.period == 1 => return Ok(None),
        (Some(prior), Some(receipt))
            if prior.period > 0
                && prior.period.checked_add(1) == Some(current.period)
                && receipt.resolve_tick == prior.period =>
        {
            (prior, receipt)
        }
        _ => return Err(ProductionProjectionError::History),
    };
    let mut own = None;
    let joined =
        &super::super::outbound::completed(period, &mut own, catalog, prior, current, receipt)?
            .orders;
    super::super::services::validate(catalog, prior, current, receipt)?;
    let equipment = super::super::equipment::validate(catalog, prior, current, receipt)?;
    let processes = process_map(catalog)?;
    let orders = order_map(joined.deliveries.values().map(|(before, _)| before))?;
    let mut ledger = inventory_ledger(prior, current)?;
    add_production(catalog, prior, receipt, &processes, &mut ledger)?;
    add_transport(
        catalog,
        prior,
        current,
        receipt,
        &orders,
        joined,
        &mut ledger,
    )?;
    add_final_demand(prior, receipt, &mut ledger)?;
    if let Some(done) = maintenance {
        let binding = &done.binding;
        add(
            &mut ledger
                .entry((
                    binding.provider_site_id,
                    binding.spare_good_id,
                    binding.spare_unit_id,
                ))
                .or_default()
                .maintenance_consumed,
            done.consumed_spare_parts,
        )?;
    }
    for (key, quantity) in equipment.materials {
        add(
            &mut ledger.entry(key).or_default().installation_consumed,
            quantity,
        )?;
    }
    let rows = ledger
        .into_iter()
        .map(|(key, amounts)| finish_row(key, &amounts, &labels))
        .collect::<Result<_, _>>()?;
    Ok(Some(CompletedMaterialBalance {
        period: receipt.resolve_tick,
        rows,
    }))
}

pub(in crate::production_projection) fn process_map(
    catalog: &MaterialCatalog,
) -> Result<Processes, ProductionProjectionError> {
    let mut processes = Processes::new();
    for row in &catalog.process_outputs {
        if row.quantity_per_batch == 0
            || processes
                .insert(
                    row.process_id,
                    Process {
                        output: (row.site_id, row.good_id, row.unit_id),
                        output_per_batch: row.quantity_per_batch,
                        inputs: BTreeMap::new(),
                    },
                )
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    for row in &catalog.input_coefficients {
        let process = processes
            .get_mut(&row.process_id)
            .ok_or(ProductionProjectionError::State)?;
        if row.quantity_per_batch == 0
            || process
                .inputs
                .insert((row.good_id, row.unit_id), row.quantity_per_batch)
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(processes)
}

pub(in crate::production_projection) fn order_map<'a>(
    rows: impl Iterator<Item = &'a OrderRow>,
) -> Result<Orders, ProductionProjectionError> {
    let mut orders = Orders::new();
    for row in rows {
        if row.shipped > row.ordered
            || row.realized > row.delivered
            || row
                .lost
                .checked_add(row.delivered)
                .is_none_or(|n| n > row.shipped)
            || orders
                .insert(
                    row.order_id,
                    OrderPrincipal {
                        supplier: row.supplier_site_id,
                        buyer: row.buyer_site_id,
                        good: row.good_id,
                        unit: row.unit_id,
                    },
                )
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(orders)
}

pub(in crate::production_projection) fn inventory_ledger(
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
) -> Result<Ledger, ProductionProjectionError> {
    let mut ledger = Ledger::new();
    for (state, opening) in [(prior, true), (current, false)] {
        let mut seen = BTreeSet::new();
        for row in &state.inventory {
            let key = (row.site_id, row.good_id, row.unit_id);
            if !seen.insert(key) {
                return Err(ProductionProjectionError::State);
            }
            let amounts = ledger.entry(key).or_default();
            if opening {
                amounts.opening = row.quantity;
            } else {
                amounts.closing = row.quantity;
            }
        }
    }
    Ok(ledger)
}

pub(in crate::production_projection) fn add_production(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    processes: &Processes,
    ledger: &mut Ledger,
) -> Result<(), ProductionProjectionError> {
    let mut plans = BTreeMap::new();
    for row in &prior.production_commitments {
        let process = processes
            .get(&row.process_id)
            .ok_or(ProductionProjectionError::State)?;
        if row.period != prior.period
            || row.site_id != process.output.0
            || plans.insert(row.process_id, row.planned_batches).is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    let services = super::super::services::service_kinds(catalog);
    // Declared but idle durable principals have honest zero-flow rows.
    for process in processes.values() {
        if !services.contains(&(process.output.1, process.output.2)) {
            ledger.entry(process.output).or_default();
        }
        for &(good, unit) in process.inputs.keys() {
            if !services.contains(&(good, unit)) {
                ledger.entry((process.output.0, good, unit)).or_default();
            }
        }
    }
    let mut without = babylon_material_circuit::gone_without(&receipt.adjustments)
        .ok_or(ProductionProjectionError::State)?;
    for row in &receipt.production {
        let process = processes
            .get(&row.process_id)
            .ok_or(ProductionProjectionError::State)?;
        if plans.remove(&row.process_id) != Some(row.planned_batches)
            || row.site_id != process.output.0
            || row.produced_batches > row.planned_batches
        {
            return Err(ProductionProjectionError::State);
        }
        let output = multiply(process.output_per_batch, row.produced_batches)?;
        if !services.contains(&(process.output.1, process.output.2)) {
            add(
                &mut ledger.entry(process.output).or_default().produced,
                output,
            )?;
        }
        for (&(good, unit), &coefficient) in &process.inputs {
            let input = multiply(coefficient, row.produced_batches)?
                .checked_sub(
                    without
                        .remove(&(row.process_id, row.site_id, good, unit))
                        .unwrap_or(0),
                )
                .ok_or(ProductionProjectionError::State)?;
            // What was used of a service is held to its performance (`services::validate`).
            if services.contains(&(good, unit)) {
                continue;
            }
            add(
                &mut ledger
                    .entry((row.site_id, good, unit))
                    .or_default()
                    .consumed,
                input,
            )?;
        }
    }
    if !plans.is_empty() || !without.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

pub(in crate::production_projection) fn add_transport(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    orders: &Orders,
    joined: &PeriodOrders,
    ledger: &mut Ledger,
) -> Result<(), ProductionProjectionError> {
    let mut movements = Movements::new();
    for order in orders.values() {
        ledger
            .entry((order.supplier, order.good, order.unit))
            .or_default();
        ledger
            .entry((order.buyer, order.good, order.unit))
            .or_default();
    }
    add_dispatches(current, receipt, orders, &mut movements, ledger)?;
    add_losses(catalog, prior, receipt, orders, &mut movements)?;
    add_local_transfers(receipt, orders, &mut movements, ledger)?;
    for row in &receipt.arrivals {
        let principal = orders
            .get(&row.order_id)
            .ok_or(ProductionProjectionError::State)?;
        if row.quantity == 0 {
            return Err(ProductionProjectionError::State);
        }
        add(
            &mut ledger
                .entry((principal.buyer, principal.good, principal.unit))
                .or_default()
                .arrivals,
            row.quantity,
        )?;
        add(
            &mut movements.entry(row.order_id).or_default().arrived,
            row.quantity,
        )?;
    }
    for row in &receipt.deliveries {
        if row.quantity == 0 || !orders.contains_key(&row.order_id) {
            return Err(ProductionProjectionError::State);
        }
        add(
            &mut movements.entry(row.order_id).or_default().delivered,
            row.quantity,
        )?;
    }
    for row in &receipt.realizations {
        if row.quantity == 0 || !orders.contains_key(&row.order_id) {
            return Err(ProductionProjectionError::State);
        }
        add(
            &mut movements.entry(row.order_id).or_default().realized,
            row.quantity,
        )?;
    }
    for (before, row) in joined.deliveries.values() {
        check_movement(
            before,
            row,
            &joined.shrunk,
            &movements.remove(&row.order_id).unwrap_or_default(),
        )?;
    }
    if !movements.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

pub(in crate::production_projection) fn add_dispatches(
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    orders: &Orders,
    movements: &mut Movements,
    ledger: &mut Ledger,
) -> Result<(), ProductionProjectionError> {
    let lots: BTreeMap<_, _> = current
        .freight
        .iter()
        .map(|lot| (lot.lot_id, lot))
        .collect();
    if lots.len() != current.freight.len() {
        return Err(ProductionProjectionError::State);
    }
    let mut seen = BTreeSet::new();
    for row in &receipt.dispatches {
        let principal = orders
            .get(&row.order_id)
            .ok_or(ProductionProjectionError::State)?;
        let lot = lots
            .get(&row.lot_id)
            .ok_or(ProductionProjectionError::State)?;
        if row.quantity == 0
            || !seen.insert(row.lot_id)
            || row.final_arrival_period <= receipt.resolve_tick
            || lot.order_id != row.order_id
            || lot.route_id != row.route_id
            || lot.quantity != row.quantity
            || lot.dispatch_period != receipt.resolve_tick
            || lot.current_stage_index != 0
            || lot.stage_arrival_period <= receipt.resolve_tick
            || (
                lot.source_site_id,
                lot.destination_site_id,
                lot.good_id,
                lot.unit_id,
            ) != (
                principal.supplier,
                principal.buyer,
                principal.good,
                principal.unit,
            )
        {
            return Err(ProductionProjectionError::State);
        }
        add(
            &mut ledger
                .entry((principal.supplier, principal.good, principal.unit))
                .or_default()
                .dispatched,
            row.quantity,
        )?;
        add(
            &mut movements.entry(row.order_id).or_default().dispatched,
            row.quantity,
        )?;
    }
    Ok(())
}

pub(in crate::production_projection) fn add_losses(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    orders: &Orders,
    movements: &mut Movements,
) -> Result<(), ProductionProjectionError> {
    let lots: BTreeMap<_, _> = prior.freight.iter().map(|lot| (lot.lot_id, lot)).collect();
    let legs: BTreeMap<_, _> = catalog
        .route_stages
        .iter()
        .map(|leg| ((leg.route_id, leg.stage_index), leg))
        .collect();
    if lots.len() != prior.freight.len() || legs.len() != catalog.route_stages.len() {
        return Err(ProductionProjectionError::State);
    }
    let mut seen = BTreeSet::new();
    for row in &receipt.losses {
        let lot = lots
            .get(&row.lot_id)
            .ok_or(ProductionProjectionError::State)?;
        let leg = legs
            .get(&(lot.route_id, lot.current_stage_index))
            .ok_or(ProductionProjectionError::State)?;
        if row.quantity == 0
            || row.quantity > lot.quantity
            || !seen.insert(row.lot_id)
            || !orders.contains_key(&row.order_id)
            || lot.order_id != row.order_id
            || lot.stage_arrival_period != receipt.resolve_tick
            || leg.route_id != row.route_id
            || leg.stage_index != row.stage_index
        {
            return Err(ProductionProjectionError::State);
        }
        // Loss is a transit sink, not another debit of already-dispatched stock.
        add(
            &mut movements.entry(row.order_id).or_default().lost,
            row.quantity,
        )?;
    }
    Ok(())
}

/// A local internal handoff is one debit and one credit of the same native good.
/// The caller has authenticated receipt identity and order deltas through the
/// common outbound facts; no freight lot, arrival or new allocator is involved.
pub(in crate::production_projection) fn add_local_transfers(
    receipt: &MaterialTickReceipts,
    orders: &Orders,
    movements: &mut Movements,
    ledger: &mut Ledger,
) -> Result<(), ProductionProjectionError> {
    for row in &receipt.local_transfers {
        let principal = orders
            .get(&row.order_id)
            .ok_or(ProductionProjectionError::State)?;
        add(
            &mut ledger
                .entry((principal.supplier, principal.good, principal.unit))
                .or_default()
                .local_transferred,
            row.quantity,
        )?;
        add(
            &mut ledger
                .entry((principal.buyer, principal.good, principal.unit))
                .or_default()
                .local_received,
            row.quantity,
        )?;
        add(
            &mut movements.entry(row.order_id).or_default().local_transferred,
            row.quantity,
        )?;
    }
    Ok(())
}

/// Retail fulfillment leaves the site account. Resident receipt and consumption
/// reconcile separately in the household account.
pub(in crate::production_projection) fn add_final_demand(
    prior: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    ledger: &mut Ledger,
) -> Result<(), ProductionProjectionError> {
    for order in &prior.final_demand_orders {
        ledger
            .entry((order.retailer_site_id, order.good_id, order.unit_id))
            .or_default();
    }
    for row in &receipt.local_fulfillments {
        add(
            &mut ledger
                .entry((row.retailer_site_id, row.good_id, row.unit_id))
                .or_default()
                .final_demand_fulfilled,
            row.quantity,
        )?;
    }
    Ok(())
}

/// Whether an order moved as the period's receipts say: it closes ordering what it opened ordering less what the
/// period's rules took off it after it moved (`shrunk`), and its shipped, delivered, lost and realized units grew
/// by its movement.
pub(in crate::production_projection) fn check_movement(
    prior: &OrderRow,
    current: &OrderRow,
    shrunk: &BTreeMap<OrderId, u64>,
    movement: &Movement,
) -> Result<(), ProductionProjectionError> {
    let shipped = movement
        .dispatched
        .checked_add(movement.local_transferred)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    let delivered = movement
        .arrived
        .checked_add(movement.local_transferred)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    let realized = movement
        .realized
        .checked_add(movement.local_transferred)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    if super::super::outbound::ordered_at_close(prior, shrunk) != Some(current.ordered)
        || prior.access_mode != current.access_mode
        || current.shipped.checked_sub(prior.shipped) != Some(shipped)
        || current.delivered.checked_sub(prior.delivered) != Some(delivered)
        || current.lost.checked_sub(prior.lost) != Some(movement.lost)
        || current.realized.checked_sub(prior.realized) != Some(realized)
        || movement.delivered != movement.arrived
        || movement.realized != movement.arrived
    {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

pub(in crate::production_projection) fn multiply(
    left: u64,
    right: u64,
) -> Result<u64, ProductionProjectionError> {
    left.checked_mul(right)
        .ok_or(ProductionProjectionError::Arithmetic)
}

pub(in crate::production_projection) fn add(
    total: &mut u64,
    value: u64,
) -> Result<(), ProductionProjectionError> {
    *total = total
        .checked_add(value)
        .ok_or(ProductionProjectionError::Arithmetic)?;
    Ok(())
}

pub(in crate::production_projection) fn finish_row(
    key: Principal,
    amounts: &Amounts,
    labels: &impl Fn(GoodId, UnitId) -> Option<(String, String)>,
) -> Result<ProductionMaterialBalanceRow, ProductionProjectionError> {
    let total = |values: &[u64]| {
        values
            .iter()
            .try_fold(0_u128, |sum, value| sum.checked_add(u128::from(*value)))
            .ok_or(ProductionProjectionError::Arithmetic)
    };
    if total(&[
        amounts.opening,
        amounts.arrivals,
        amounts.local_received,
        amounts.produced,
    ])? != total(&[
        amounts.consumed,
        amounts.maintenance_consumed,
        amounts.installation_consumed,
        amounts.dispatched,
        amounts.local_transferred,
        amounts.final_demand_fulfilled,
        amounts.closing,
    ])? {
        return Err(ProductionProjectionError::State);
    }
    let (good, unit) = labels(key.1, key.2).ok_or(ProductionProjectionError::Content)?;
    Ok(ProductionMaterialBalanceRow {
        site_id: michigan_economy::digest_hex(&key.0.as_bytes()),
        good_id: michigan_economy::digest_hex(&key.1.as_bytes()),
        unit_id: michigan_economy::digest_hex(&key.2.as_bytes()),
        good,
        unit,
        opening: amounts.opening,
        arrivals: amounts.arrivals,
        local_received: amounts.local_received,
        local_transferred: amounts.local_transferred,
        final_demand_fulfilled: amounts.final_demand_fulfilled,
        produced: amounts.produced,
        consumed: amounts.consumed,
        maintenance_consumed: amounts.maintenance_consumed,
        installation_consumed: amounts.installation_consumed,
        dispatched: amounts.dispatched,
        closing: amounts.closing,
    })
}
