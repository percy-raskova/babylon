//! Leaf implementation for the parent module; public paths stay on the parent.

#[cfg(test)]
use super::lifecycle;
use super::{
    diagnostics, events, freight, history, households, labor, maintenance, material_balance,
    merchants, metadata, outbound, prices, routes, sites,
};

use super::causes::ProductionWorkplaceCause;
use super::households::services::ProductionHouseholdServiceAccount;
use super::households::ProductionHouseholdAccount;
use super::material_balance::CompletedMaterialBalance;
use super::outbound::CompletedPeriod;
use super::prices::ProductionGoodsPriceAccount;
use crate::economic_catalog::{EconomicProjectionView, EconomicSourceView};
use crate::production_observation::{
    PhysicalRouteDefinition, ProductionFinalDemandAccount, ProductionFreight,
    ProductionFreightCapacityAccount, ProductionFreightOrderDefinition, ProductionLaborAccount,
    ProductionMaintenanceAccount, ProductionMerchantHandlingAccount, ProductionPhysicalEdge,
    ProductionRoadSource, ProductionRoute, ProductionSite, ProductionSnapshot,
};

use babylon_tick::material_world::{MaterialTickReceipts, MaterialWorldRegister};
use babylon_tick::value_accounts::ValueAccountsError;

#[cfg(test)]
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::michigan_economy;
#[cfg(test)]
use crate::michigan_material::MichiganDeliveryPreset;
#[cfg(test)]
use crate::michigan_material::MichiganMaterialCatalog;
use crate::ProductionValueAgainstPrice;
use babylon_material_circuit::{MaterialCatalog, MaterialCircuitError, MaterialCircuitState};
use diagnostics::Stage;
use history::OrderHistory;
use metadata::Metadata;
use std::panic;
use std::result::Result as StdResult;
use std::thread::{self, ScopedJoinHandle};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProductionProjectionError {
    Content,
    State,
    History,
    Arithmetic,
}

pub(crate) type Result<T> = StdResult<T, ProductionProjectionError>;

impl ProductionProjectionError {
    /// A refusal of the mechanization arithmetic (PER-388): an overflow is the projection's own, any other a step
    /// the states do not stand on.
    pub(crate) fn of_technique(error: MaterialCircuitError) -> Self {
        match error {
            MaterialCircuitError::Arithmetic => Self::Arithmetic,
            _ => Self::State,
        }
    }
}

/// Where the snapshot's numbers come from, for its reader.
fn provenance(view: &EconomicProjectionView<'_>) -> Vec<String> {
    vec![
        format!("Designed {} economic circuit.",view.duration),
        "Recipes, opening stock, purchase policies, workforce schedules and capacity quantities are Designed.".into(),
        "Source annual-average jobs are separate from current modeled employed and reserve persons; households and workplace members are aggregate cohorts.".into(),
        "Events disclose this selected period. Earlier committed receipts remain available through historical observations.".into(),
        "Household stock, consumption, service needs and service satisfaction are separate holdings. Delivery alone does not prove payment or consumption.".into(),
        format!("Captured source/compiler/policy authority sha256:{}",michigan_economy::digest_hex(&view.source_digest)),
    ]
}

/// What moved between the sites and the households over the period, and the terms it moved on.
struct Circulation {
    goods_price_accounts: Vec<ProductionGoodsPriceAccount>,
    material_balance: Option<CompletedMaterialBalance>,
    freight_capacity_accounts: Vec<ProductionFreightCapacityAccount>,
    freight_order_definitions: Vec<ProductionFreightOrderDefinition>,
    merchant_handling_accounts: Vec<ProductionMerchantHandlingAccount>,
    final_demand_accounts: Vec<ProductionFinalDemandAccount>,
}

/// The orders behind a projection.
#[derive(Clone, Copy)]
struct Orders<'a> {
    /// The period's own, joined, where the caller has them already.
    completed: Option<&'a CompletedPeriod>,
    /// All of them after the period. The caller may still be working them out, and whoever asks waits.
    history: &'a (dyn Fn() -> Result<&'a OrderHistory> + Sync),
}

/// The accounts that all read the period's orders, over one join of them.
fn circulation(
    metadata: &Metadata<'_>,
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    done: Option<&MaterialTickReceipts>,
    orders: Orders<'_>,
    tick: u64,
) -> Result<Circulation> {
    let own = match (orders.completed, prior.zip(done)) {
        (None, Some((prior, done))) => Some(diagnostics::timed_projection(
            Stage::LifecycleOrders,
            tick,
            || outbound::complete(catalog, prior, state, done),
        )?),
        _ => None,
    };
    let period = orders.completed.or(own.as_ref());
    let goods_price_accounts = diagnostics::timed_projection(Stage::Prices, tick, || {
        prices::project_with_labels(catalog, state, prior, done, period, |g, u| {
            metadata.labels(g, u)
        })
    })?;
    let material_balance = diagnostics::timed_projection(Stage::MaterialBalance, tick, || {
        material_balance::project_with_labels(catalog, state, prior, done, period, |g, u| {
            metadata.labels(g, u)
        })
    })?;
    let (freight_capacity_accounts, freight_order_definitions) =
        diagnostics::timed_projection(Stage::FreightCapacity, tick, || {
            freight::project_with_labels(catalog, state, prior, done, period, |id| {
                metadata.capacity_label(id)
            })
        })?;
    let order_history = (orders.history)()?;
    let (merchant_handling_accounts, final_demand_accounts) =
        diagnostics::timed_projection(Stage::Merchants, tick, || {
            merchants::project_with_labels(
                catalog,
                state,
                prior,
                done,
                order_history,
                period,
                |g, u| metadata.labels(g, u),
            )
        })?;
    Ok(Circulation {
        goods_price_accounts,
        material_balance,
        freight_capacity_accounts,
        freight_order_definitions,
        merchant_handling_accounts,
        final_demand_accounts,
    })
}

/// What the period's sites, households and roads hold and what happened to them.
struct Holdings {
    workplace_causes: Vec<ProductionWorkplaceCause>,
    maintenance_account: Option<ProductionMaintenanceAccount>,
    labor_accounts: Vec<ProductionLaborAccount>,
    household_accounts: Vec<ProductionHouseholdAccount>,
    household_service_accounts: Vec<ProductionHouseholdServiceAccount>,
    sites: Vec<ProductionSite>,
    routes: Vec<ProductionRoute>,
    physical_routes: Vec<PhysicalRouteDefinition>,
    freight: Vec<ProductionFreight>,
}

fn holdings(
    metadata: &Metadata<'_>,
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    done: Option<&MaterialTickReceipts>,
    orders: Orders<'_>,
    tick: u64,
) -> Result<Holdings> {
    let workplace_causes = match done {
        Some(receipt) => {
            // What its people at the open could make: a batch's hours at the step of the open (PER-388).
            let batches = super::causes::batches(catalog, prior.unwrap_or(state))?;
            super::causes::project(
                receipt,
                |g, u| metadata.labels(g, u),
                |process| batches.get(&process).copied(),
                |process, good, unit| {
                    let rows = &catalog.input_coefficients;
                    rows.binary_search_by_key(&(process, good, unit), |row| {
                        (row.process_id, row.good_id, row.unit_id)
                    })
                    .ok()
                    .map(|at| (rows[at].quantity_per_batch, rows[at].stops))
                },
            )
        }
        None => Vec::new(),
    };
    let maintenance_account = diagnostics::timed_projection(Stage::Maintenance, tick, || {
        maintenance::project_maintenance(metadata, catalog, state, prior, done)
    })?;
    let labor_accounts = diagnostics::timed_projection(Stage::Labor, tick, || {
        labor::project_labor_accounts(catalog, state, prior, done)
    })?;
    let household_accounts = diagnostics::timed_projection(Stage::Households, tick, || {
        households::project_with_labels(catalog, state, prior, done, |g, u| metadata.labels(g, u))
    })?;
    let household_service_accounts =
        diagnostics::timed_projection(Stage::HouseholdServices, tick, || {
            households::services::project_with_labels(catalog, state, prior, done, |g, u| {
                metadata.labels(g, u)
            })
        })?;
    let sites = diagnostics::timed_projection(Stage::Sites, tick, || {
        sites::project(metadata, catalog, state, done)
    })?;
    let freight = diagnostics::timed_projection(Stage::Freight, tick, || {
        project_freight(metadata, catalog, state)
    })?;
    let order_history = (orders.history)()?;
    let (routes, physical_routes) = diagnostics::timed_projection(Stage::Routes, tick, || {
        routes::project(metadata, catalog, state, order_history)
    })?;
    Ok(Holdings {
        workplace_causes,
        maintenance_account,
        labor_accounts,
        household_accounts,
        household_service_accounts,
        sites,
        routes,
        physical_routes,
        freight,
    })
}

fn finished<T>(work: ScopedJoinHandle<'_, T>) -> T {
    work.join()
        .unwrap_or_else(|panic| panic::resume_unwind(panic))
}

/// Quantities and completed witnesses come only from the authenticated register pair.
pub(crate) fn project_economic_current(
    view: EconomicProjectionView<'_>,
    catalog: &MaterialCatalog,
    register: &MaterialWorldRegister,
    opening: Option<&MaterialWorldRegister>,
    receipt: Option<(&MaterialTickReceipts, [u8; 32])>,
    order_history: &OrderHistory,
) -> Result<ProductionSnapshot> {
    let orders = Orders {
        completed: None,
        history: &|| Ok(order_history),
    };
    project(view, catalog, register, opening, receipt, orders)
}

/// [`project_economic_current`] for a period that is closing: its own orders are joined, and `history` answers with
/// all of them as soon as they are known.
pub(crate) fn project_closing<'a>(
    view: EconomicProjectionView<'_>,
    catalog: &MaterialCatalog,
    register: &MaterialWorldRegister,
    opening: &MaterialWorldRegister,
    receipt: (&MaterialTickReceipts, [u8; 32]),
    completed: &'a CompletedPeriod,
    history: &'a (dyn Fn() -> Result<&'a OrderHistory> + Sync),
) -> Result<ProductionSnapshot> {
    let orders = Orders {
        completed: Some(completed),
        history,
    };
    project(
        view,
        catalog,
        register,
        Some(opening),
        Some(receipt),
        orders,
    )
}

fn project(
    view: EconomicProjectionView<'_>,
    catalog: &MaterialCatalog,
    register: &MaterialWorldRegister,
    opening: Option<&MaterialWorldRegister>,
    receipt: Option<(&MaterialTickReceipts, [u8; 32])>,
    orders: Orders<'_>,
) -> Result<ProductionSnapshot> {
    let tick = register.completed_tick();
    let metadata = diagnostics::timed_projection(Stage::Metadata, tick, || Metadata::new(view))?;
    let state = register.state();
    if !view
        .duration
        .horizon(view.continued)
        .contains(register.completed_tick())
    {
        return diagnostics::projection(
            Stage::Duration,
            tick,
            Err(ProductionProjectionError::History),
        );
    }
    let prior = opening.map(MaterialWorldRegister::state);
    let done = receipt.map(|(r, _)| r);
    // What moved, what it is told as and what the sites hold: the first two take several seconds each.
    let (circulation, events, holdings) = thread::scope(|scope| {
        let circulation =
            scope.spawn(|| circulation(&metadata, catalog, state, prior, done, orders, tick));
        let events = scope.spawn(|| {
            receipt.map_or(Ok(Vec::new()), |(receipt, digest)| {
                let history = (orders.history)()?;
                diagnostics::timed_projection(Stage::Events, tick, || {
                    events::project_events(&metadata, history, receipt, digest)
                })
            })
        });
        let holdings = holdings(&metadata, catalog, state, prior, done, orders, tick);
        (finished(circulation), finished(events), holdings)
    });
    let (circulation, events, holdings) = (circulation?, events?, holdings?);
    let (physical_edges, road_source) = physical_context(&metadata);
    let value_against_price = value_against_price(&view, done)?;
    Ok(ProductionSnapshot {
        scenario_label: view.preset_id.to_owned(),
        duration: view.duration,
        content_authority_sha256: michigan_economy::digest_hex(&view.source_digest),
        physical_edges,
        road_source,
        sites: holdings.sites,
        routes: holdings.routes,
        physical_routes: holdings.physical_routes,
        freight: holdings.freight,
        freight_capacity_accounts: circulation.freight_capacity_accounts,
        freight_order_definitions: circulation.freight_order_definitions,
        events,
        merchant_handling_accounts: circulation.merchant_handling_accounts,
        final_demand_accounts: circulation.final_demand_accounts,
        household_accounts: holdings.household_accounts,
        household_service_accounts: holdings.household_service_accounts,
        goods_price_accounts: circulation.goods_price_accounts,
        maintenance_account: holdings.maintenance_account,
        labor_accounts: holdings.labor_accounts,
        material_balance: circulation.material_balance,
        staffing_accounts: vec![],
        observed_contexts: vec![],
        national_observed_contexts: vec![],
        process_attributions: vec![],
        workplace_causes: holdings.workplace_causes,
        value_against_price,
        provenance: provenance(&view),
    })
}

/// Hours given against money got over the closed period, where the scenario says how much of each trade's hours
/// makes value.
fn value_against_price(
    view: &EconomicProjectionView<'_>,
    done: Option<&MaterialTickReceipts>,
) -> Result<Option<ProductionValueAgainstPrice>> {
    let EconomicSourceView::National {
        value: Some(value), ..
    } = view.sources
    else {
        return Ok(None);
    };
    done.map(|receipts| {
        ProductionValueAgainstPrice::read(receipts, value).map_err(|error| match error {
            ValueAccountsError::Arithmetic => ProductionProjectionError::Arithmetic,
            ValueAccountsError::Statement(_) | ValueAccountsError::Unplaced(_) => {
                ProductionProjectionError::State
            }
        })
    })
    .transpose()
}

pub(crate) fn project_freight(
    metadata: &Metadata<'_>,
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<Vec<ProductionFreight>> {
    state
        .freight
        .iter()
        .map(|lot| {
            let good = metadata.good(lot.good_id, lot.unit_id)?;
            let relation = metadata
                .routes
                .get(&(
                    lot.destination_site_id,
                    lot.source_site_id,
                    lot.good_id,
                    lot.unit_id,
                ))
                .ok_or(ProductionProjectionError::Content)?;
            if relation.route_id != lot.route_id {
                return Err(ProductionProjectionError::State);
            }
            let mass = outbound::mass(catalog, lot.good_id, lot.unit_id)?;
            Ok(ProductionFreight {
                id: michigan_economy::digest_hex(&lot.lot_id.as_bytes()),
                route_id: michigan_economy::digest_hex(&lot.route_id.as_bytes()),
                source_site_id: michigan_economy::digest_hex(&lot.source_site_id.as_bytes()),
                destination_site_id: michigan_economy::digest_hex(
                    &lot.destination_site_id.as_bytes(),
                ),
                good_id: michigan_economy::digest_hex(&lot.good_id.as_bytes()),
                unit_id: michigan_economy::digest_hex(&lot.unit_id.as_bytes()),
                good: good.label.clone(),
                unit: good.unit_label.clone(),
                quantity: lot.quantity,
                dispatch_period: lot.dispatch_period,
                arrival_period: lot.stage_arrival_period,
                current_stage_index: lot.current_stage_index,
                grams_per_unit: mass,
                mass_grams: lot
                    .quantity
                    .checked_mul(mass)
                    .ok_or(ProductionProjectionError::Arithmetic)?,
            })
        })
        .collect()
}

pub(crate) fn physical_context(
    metadata: &Metadata<'_>,
) -> (Vec<ProductionPhysicalEdge>, Option<ProductionRoadSource>) {
    let Some(network) = metadata.michigan().and_then(|c| c.physical_network()) else {
        return (vec![], None);
    };
    let edges = network
        .edges
        .iter()
        .map(|e| ProductionPhysicalEdge {
            id: e.id.clone(),
            shape_e7: e.shape_e7.clone(),
            distance_mm: e.distance_mm,
        })
        .collect();
    let s = &network.source;
    (
        edges,
        Some(ProductionRoadSource {
            pbf_sha256: s.pbf_sha256.clone(),
            pbf_bytes: s.pbf_bytes,
            pbf_url: s.pbf_url.clone(),
            replication_timestamp: s.replication_timestamp.clone(),
            footprint_sha256: s.footprint_sha256.clone(),
            buffer_degrees_e7: s.buffer_degrees_e7,
            extraction_version: s.extraction_version.clone(),
            distance_version: s.distance_version.clone(),
            routing_profile_version: s.routing_profile_version.clone(),
            graph_sha256: s.graph_sha256.clone(),
        }),
    )
}

/// Test assembly captures real source content and runs the same lifecycle validator.
#[cfg(test)]
pub(crate) fn project_material_observation(
    catalog: &MichiganMaterialCatalog,
    preset: MichiganDeliveryPreset,
    register: &MaterialWorldRegister,
    opening: Option<&MaterialWorldRegister>,
    rows: &[(MaterialWorldRegister, MaterialTickReceipts, [u8; 32])],
) -> Result<ProductionSnapshot> {
    let catalog = catalog
        .with_preset(preset)
        .map_err(|_| ProductionProjectionError::Content)?;
    let source = CapturedEconomicCatalog::from_michigan(&catalog)
        .map_err(|_| ProductionProjectionError::Content)?;
    let compiled = source
        .view()
        .opening
        .compile()
        .map_err(|_| ProductionProjectionError::Content)?;
    if u64::try_from(rows.len()).ok() != Some(register.completed_tick()) {
        return Err(ProductionProjectionError::History);
    }
    let mut history = OrderHistory::from_opening(&compiled.catalog, &compiled.state)?;
    for (i, (prior, receipt, _)) in rows.iter().enumerate() {
        if usize::try_from(receipt.resolve_tick).ok() != Some(i + 1) {
            return Err(ProductionProjectionError::History);
        }
        let next = rows.get(i + 1).map_or(register, |r| &r.0);
        let period =
            lifecycle::validate_period(&compiled.catalog, prior.state(), next.state(), receipt)?;
        history.record(&compiled.catalog, prior.state(), &period)?;
    }
    let last = rows.last().map(|(_, r, d)| (r.clone(), *d));
    project_economic_current(
        source.view(),
        &compiled.catalog,
        register,
        opening,
        last.as_ref().map(|(rows, digest)| (rows, *digest)),
        &history,
    )
}
