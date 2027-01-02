//! Leaf implementation for the parent module; public paths stay on the parent.

/// Borrowed catalog and state for one transition helper.
///
/// The immutable definitions and the mutable period state always travel
/// together; bundling them keeps helper signatures readable.
pub(crate) struct MaterialContext<'a> {
    pub(crate) catalog: &'a MaterialCatalog,
    pub(crate) state: &'a mut MaterialCircuitState,
}

use super::merchant_admission;
use super::outbound;
use crate::portfolio::CompanyInvestment;
use crate::BillReceipt;
use crate::CompanyBasisMovement;
use crate::CompanyPortfolioRegister;
use crate::CompanyPortfolioSelection;
use crate::HouseholdLifecycleReceipt;
use crate::JailReceipt;

use crate::agency_attendance::PendingAgency;
use crate::valuation::CostClose;
use crate::AgencyAttendanceInput;
use crate::AgencyObservationFundingReceipt;

use babylon_kernel::economic_location::EconomicLocation;
use std::collections::{BTreeMap, BTreeSet};
use std::thread::ScopedJoinHandle;

use crate::{
    ArrivalReceipt, CorridorId, DeliveryReceipt, FreightLossReceipt, FreightLotId, GoodId,
    InventoryRow, LaborCapacityRow, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    MaterialCircuitTransition, OrderId, RealizationReceipt, RouteId, RouteStage,
    RoutedDispatchReceipt, RoutedFreightLot, SiteId, StaffingPoolBinding, StaffingWorkRequest,
    UnitId, WentWithoutReceipt, FREIGHT_LOSS_PARTS_PER_MILLION, MAX_MATERIAL_CIRCUIT_ROWS,
    MAX_ROUTE_STAGES_PER_ROUTE,
};

use crate::adjustment::{GoodsOfferReceipt, HiringBound, RestingPriceReceipt, StopRound};
use crate::clearing::MarketTable;
use crate::custom::SharedCustom;
use crate::financial::{
    FinancialClose, FoodAidClaim, PreferenceClaim, ProgramClaims, SetAsideClaim,
};
use crate::inventory;
use crate::inventory::InventoryLedger;
use crate::orders::OrderedHours;
use crate::production;
use crate::production::ServiceStageBooks;
use crate::recurring::firms::Wanted;
use crate::recurring::prices::Quoted;
use crate::services::ServiceClose;
use crate::staffing::PlaceRules;
use crate::tiers::HouseholdLists;
use crate::AdjustmentReceipt;
use crate::AdjustmentRule;
use crate::AidFreightLot;
use crate::AidMandate;
use crate::AidOutcome;
use crate::AidReceipt;
use crate::AidResolveInput;
use crate::CircuitAccounting;
use crate::CollectionReceipt;
use crate::CollectionResolveInput;
use crate::EquipmentWearReceipt;
use crate::GrantOpening;
use crate::HouseholdConsumptionReceipt;
use crate::HouseholdContributionUse;
use crate::HouseholdDemandReceipt;
use crate::HouseholdServiceReceipt;
use crate::HouseholdTimeReceipt;
use crate::IncomeReceipt;
use crate::InstallationDecisionReceipt;
use crate::InstallationReceipt;
use crate::LaborCompensation;
use crate::LaborUseReceipt;
use crate::LogisticsNodeId;
use crate::MaintenanceReceipt;
use crate::MemberLaborCapacityRow;
use crate::MemberLaborUseReceipt;
use crate::MoneyTransferReceipt;
use crate::OrderReceipt;
use crate::OrderRow;
use crate::OrderedCloseError;
use crate::PeriodOrders;
use crate::PlaceStaffing;
use crate::PlaceStaffingError;
use crate::PriceReceipt;
use crate::ProcessGround;
use crate::ProcurementReceipt;
use crate::ProductionPlanReceipt;
use crate::ProductionReceipt;
use crate::RouteStageCapacity;
use crate::ServicePerformanceReceipt;
use crate::ServiceStage;
use crate::SharedCapacitySupply;
use crate::StaffingMemberReceipt;
use crate::StaffingPlace;
use crate::StaffingState;
use crate::StaffingWorkSource;
use crate::SupplierTransport;
use crate::WageAccrualReceipt;
use crate::WorkplaceStanding;
use crate::{ChancesByHousehold, PoolMembers};
use crate::{HomesBook, StreetBook};
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use outbound::HandOver;
use outbound::OutboundReceipts;
use outbound::OutboundSelection;

pub(crate) type SupplierKey = (SiteId, SiteId, GoodId, UnitId);

pub(crate) type SupplyPath = (RouteId, SupplierTransport);

pub(crate) type CapacityKey = (u64, CorridorId);

pub(crate) fn check_order_principal_limits(
    delivery: usize,
    retail: usize,
    service: usize,
) -> Result<(), MaterialCircuitError> {
    let lengths = [delivery, retail, service];
    if delivery > crate::MAX_DELIVERY_ORDERS
        || retail > MAX_MATERIAL_CIRCUIT_ROWS
        || service > crate::MAX_SERVICE_ORDERS
    {
        return Err(MaterialCircuitError::RowLimit);
    }
    let combined = lengths.into_iter().try_fold(0_usize, |total, count| {
        total
            .checked_add(count)
            .ok_or(MaterialCircuitError::Arithmetic)
    })?;
    if combined > crate::MAX_MATERIAL_ORDER_PRINCIPALS {
        return Err(MaterialCircuitError::RowLimit);
    }
    Ok(())
}

pub(crate) fn check_row_limits(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    check_order_principal_limits(
        state.orders.len(),
        state.final_demand_orders.len(),
        state.service_orders.len(),
    )?;
    crate::capacity::row_limits(catalog, state)?;
    if [
        (
            state.service_connections.len(),
            crate::MAX_SERVICE_CONNECTIONS,
        ),
        (
            state.route_stage_capacities.len(),
            crate::MAX_ROUTE_CAPACITY_MEMBERSHIPS,
        ),
        (state.inventory.len(), crate::MAX_INVENTORY_ROWS),
    ]
    .into_iter()
    .any(|(length, limit)| length > limit)
    {
        return Err(MaterialCircuitError::RowLimit);
    }
    if state.freight.len() > crate::MAX_FREIGHT_LOTS {
        return Err(MaterialCircuitError::RowLimit);
    }
    let lengths = [
        state.corridor_capacities.len(),
        state.capacities.len(),
        state.labor.len(),
        state.production_commitments.len(),
        state.final_demand_principals.len(),
        state.final_demand_orders.len(),
    ];
    if lengths
        .into_iter()
        .any(|length| length > MAX_MATERIAL_CIRCUIT_ROWS)
    {
        return Err(MaterialCircuitError::RowLimit);
    }
    Ok(())
}

pub(crate) fn canonicalize_rows(state: &mut MaterialCircuitState) {
    crate::services::canonicalize(state);
    crate::capacity::canonicalize_position(&mut state.capacity_reservations);
    crate::payments::canonicalize(&mut state.accounting);
    state.final_demand_principals.sort();
    state.final_demand_orders.sort_by_key(|row| row.order_id);
    state.route_stage_capacities.sort();
    state.inventory.sort();
    state.orders.sort_by_key(|row| row.order_id);
    state
        .freight
        .sort_by_key(|row| (row.stage_arrival_period, row.lot_id));
    state
        .corridor_capacities
        .sort_by_key(|row| (row.period, row.corridor_id));
    state
        .capacities
        .sort_by_key(|row| (row.period, row.site_id, row.process_id));
    state
        .labor
        .sort_by_key(|row| (row.period, row.site_id, row.unit_id));
    state
        .production_commitments
        .sort_by_key(|row| (row.period, row.site_id, row.process_id));
}

pub(crate) fn has_duplicate<T, K: PartialEq>(rows: &[T], key: impl Fn(&T) -> K) -> bool {
    rows.windows(2).any(|pair| key(&pair[0]) == key(&pair[1]))
}

pub(crate) fn validate_unique_rows(
    state: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    let dispatch_ids: BTreeSet<_> = state
        .freight
        .iter()
        .take(crate::MAX_FREIGHT_LOTS + 1)
        .map(|row| (row.order_id, row.dispatch_period))
        .collect();
    let duplicate = has_duplicate(&state.route_stage_capacities, |row| {
        (row.route_id, row.stage_index, row.corridor_id)
    }) || has_duplicate(&state.inventory, |row| {
        (row.site_id, row.good_id, row.unit_id)
    }) || has_duplicate(&state.orders, |row| row.order_id)
        || has_duplicate(&state.freight, |row| row.lot_id)
        || dispatch_ids.len() != state.freight.len()
        || has_duplicate(&state.corridor_capacities, |row| {
            (row.period, row.corridor_id)
        });
    if duplicate {
        return Err(MaterialCircuitError::DuplicateRow);
    }
    Ok(())
}

pub(crate) fn route_stages(catalog: &crate::MaterialCatalog, route: RouteId) -> &[RouteStage] {
    catalog.stages_of(route)
}

pub(crate) fn site_node(catalog: &crate::MaterialCatalog, site: SiteId) -> Option<LogisticsNodeId> {
    catalog
        .site_logistics_nodes
        .binary_search_by_key(&site, |row| row.site_id)
        .ok()
        .map(|index| catalog.site_logistics_nodes[index].node_id)
}

pub(crate) fn validate_route_stages(legs: &[RouteStage]) -> Result<(), MaterialCircuitError> {
    if legs.is_empty() || legs.len() > MAX_ROUTE_STAGES_PER_ROUTE {
        return Err(MaterialCircuitError::RouteInvariant);
    }
    for (index, leg) in legs.iter().enumerate().take(MAX_ROUTE_STAGES_PER_ROUTE + 1) {
        if usize::from(leg.stage_index) != index
            || leg.travel_periods == 0
            || leg.loss_ppm > FREIGHT_LOSS_PARTS_PER_MILLION
        {
            return Err(MaterialCircuitError::RouteInvariant);
        }
        if index > 0 && legs[index - 1].to_node_id != leg.from_node_id {
            return Err(MaterialCircuitError::RouteInvariant);
        }
    }
    Ok(())
}

pub(crate) fn stage_capacities(
    state: &MaterialCircuitState,
    route: RouteId,
    ordinal: u16,
) -> &[RouteStageCapacity] {
    let start = state
        .route_stage_capacities
        .partition_point(|row| (row.route_id, row.stage_index) < (route, ordinal));
    let end = state
        .route_stage_capacities
        .partition_point(|row| (row.route_id, row.stage_index) <= (route, ordinal));
    &state.route_stage_capacities[start..end]
}

pub(crate) fn grams_per_unit(
    catalog: &MaterialCatalog,
    good: GoodId,
    unit: UnitId,
) -> Result<u64, MaterialCircuitError> {
    catalog.grams_per_unit(good, unit)
}

pub(crate) fn validate_routes(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    let stage_ids: BTreeSet<_> = catalog
        .route_stages
        .iter()
        .map(|row| (row.route_id, row.stage_index))
        .collect();
    let mut corridors: BTreeSet<_> = state
        .route_stage_capacities
        .iter()
        .map(|row| row.corridor_id)
        .collect();
    corridors.extend(catalog.merchants.iter().map(|row| row.capacity_id));
    if state
        .route_stage_capacities
        .iter()
        .any(|row| !stage_ids.contains(&(row.route_id, row.stage_index)))
        || catalog
            .route_stages
            .iter()
            .any(|row| stage_capacities(state, row.route_id, row.stage_index).is_empty())
    {
        return Err(MaterialCircuitError::RouteInvariant);
    }
    if state
        .corridor_capacities
        .iter()
        .any(|row| !corridors.contains(&row.corridor_id))
    {
        return Err(MaterialCircuitError::CapacityInvariant);
    }
    for order in &state.orders {
        grams_per_unit(catalog, order.good_id, order.unit_id)?;
    }
    Ok(())
}

pub(crate) fn order_index(state: &MaterialCircuitState, order: OrderId) -> Option<usize> {
    state
        .orders
        .binary_search_by_key(&order, |row| row.order_id)
        .ok()
}

pub(crate) fn supplier_routes(catalog: &MaterialCatalog) -> BTreeMap<SupplierKey, SupplyPath> {
    catalog
        .supplier_routes
        .iter()
        .map(|row| {
            (
                (
                    row.buyer_site_id,
                    row.supplier_site_id,
                    row.good_id,
                    row.unit_id,
                ),
                (row.route_id, row.transport_kind),
            )
        })
        .collect()
}

/// The way from a supplier to its buyer, from the catalog's own sorted rows.
fn supply_path(catalog: &MaterialCatalog, order: &OrderRow) -> Option<SupplyPath> {
    let key = (
        order.buyer_site_id,
        order.supplier_site_id,
        order.good_id,
        order.unit_id,
    );
    catalog
        .supplier_routes
        .binary_search_by_key(&key, |row| {
            (
                row.buyer_site_id,
                row.supplier_site_id,
                row.good_id,
                row.unit_id,
            )
        })
        .ok()
        .map(|index| {
            let row = &catalog.supplier_routes[index];
            (row.route_id, row.transport_kind)
        })
}

pub(crate) fn expected_stage_arrival(
    lot: &RoutedFreightLot,
    legs: &[RouteStage],
) -> Result<u64, MaterialCircuitError> {
    legs.iter()
        .take(usize::from(lot.current_stage_index) + 1)
        .try_fold(lot.dispatch_period, |period, leg| {
            period
                .checked_add(u64::from(leg.travel_periods))
                .ok_or(MaterialCircuitError::Arithmetic)
        })
}

/// The orders and the freight under way agree with the catalog's ways and with each other. Each order's way is looked
/// up once, and its freight under way is added up beside it.
pub(crate) fn validate_orders_and_freight(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    let paths: Vec<Option<SupplyPath>> = state
        .orders
        .iter()
        .map(|order| supply_path(catalog, order))
        .collect();
    let backlog = state.derived_backlog()?;
    let mut in_transit = vec![0_u128; state.orders.len()];
    for lot in state.freight.iter().take(crate::MAX_FREIGHT_LOTS + 1) {
        let Some(index) = order_index(state, lot.order_id) else {
            return Err(MaterialCircuitError::FreightInvariant);
        };
        let order = &state.orders[index];
        let legs = route_stages(catalog, lot.route_id);
        if lot.quantity == 0
            || lot.lot_id != freight_lot_id(lot.order_id, lot.dispatch_period)
            || lot.dispatch_period >= state.period
            || lot.stage_arrival_period < state.period
            || usize::from(lot.current_stage_index) >= legs.len()
            || paths[index] != Some((lot.route_id, SupplierTransport::Staged))
            || lot.source_site_id != order.supplier_site_id
            || lot.destination_site_id != order.buyer_site_id
            || lot.good_id != order.good_id
            || lot.unit_id != order.unit_id
        {
            return Err(MaterialCircuitError::FreightInvariant);
        }
        if expected_stage_arrival(lot, legs)? != lot.stage_arrival_period {
            return Err(MaterialCircuitError::FreightInvariant);
        }
        in_transit[index] = in_transit[index]
            .checked_add(u128::from(lot.quantity))
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    for (((order, backlog), path), in_transit) in state
        .orders
        .iter()
        .zip(&backlog)
        .zip(&paths)
        .zip(&in_transit)
    {
        if order.ordered == 0 {
            return Err(MaterialCircuitError::ZeroQuantity);
        }
        let accounted = order
            .delivered
            .checked_add(order.lost)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let local = path.is_some_and(|(_, mode)| mode == SupplierTransport::Local);
        if (local
            && (order.lost != 0
                || order.shipped != order.delivered
                || order.realized != order.delivered))
            || order.realized > order.delivered
            || accounted > order.shipped
            || order.shipped > order.ordered
        {
            return Err(MaterialCircuitError::OrderInvariant);
        }
        if backlog.order_id != order.order_id || backlog.quantity != order.ordered - order.shipped {
            return Err(MaterialCircuitError::BacklogInvariant);
        }
        if *in_transit != u128::from(order.shipped - accounted) {
            return Err(MaterialCircuitError::FreightInvariant);
        }
    }
    Ok(())
}

pub(crate) fn canonical_state(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<MaterialCircuitState, MaterialCircuitError> {
    check_row_limits(catalog, state)?;
    canonical_rows(catalog, state.clone())
}

/// Put the rows of `state` in their canonical order and check them, where they are.
pub(crate) fn admit_rows(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    check_row_limits(catalog, state)?;
    canonicalize_rows(state);
    validate_rows(catalog, state)
}

/// As [`canonical_state`], for a state no one else holds.
pub(crate) fn canonical_owned(
    catalog: &MaterialCatalog,
    state: MaterialCircuitState,
) -> Result<MaterialCircuitState, MaterialCircuitError> {
    check_row_limits(catalog, &state)?;
    canonical_rows(catalog, state)
}

/// Sort the rows, then check them. The catalog was checked when it was made and never changes.
fn canonical_rows(
    catalog: &MaterialCatalog,
    mut canonical: MaterialCircuitState,
) -> Result<MaterialCircuitState, MaterialCircuitError> {
    canonicalize_rows(&mut canonical);
    validate_rows(catalog, &canonical)?;
    Ok(canonical)
}

/// Every check of sorted rows. The checks only read, so three parts of them run side by side, and the refusal is that
/// of the first part that refuses, as if they ran one after the other.
fn validate_rows(
    catalog: &MaterialCatalog,
    canonical: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    if canonical.orders.len() < SIDE_BY_SIDE_ORDERS {
        return validate_relations(catalog, canonical)
            .and_then(|()| validate_books(catalog, canonical))
            .and_then(|()| validate_means(catalog, canonical));
    }
    std::thread::scope(|scope| {
        let books = scope.spawn(|| validate_books(catalog, canonical));
        let means = scope.spawn(|| validate_means(catalog, canonical));
        validate_relations(catalog, canonical)
            .and_then(|()| finished(books))
            .and_then(|()| finished(means))
    })
}

/// A world with fewer orders is checked before a thread has started.
const SIDE_BY_SIDE_ORDERS: usize = 4_096;

fn finished(
    check: ScopedJoinHandle<'_, Result<(), MaterialCircuitError>>,
) -> Result<(), MaterialCircuitError> {
    check
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

fn validate_relations(
    catalog: &MaterialCatalog,
    canonical: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    validate_unique_rows(canonical)?;
    crate::household_time::validate(catalog, canonical)?;
    let recurring_active = matches!(&canonical.accounting,
        CircuitAccounting::Monetary(economy) if economy.recurring.is_some());
    if !recurring_active && !catalog.aid_mandates.is_empty() {
        return Err(MaterialCircuitError::AidInvariant);
    }
    if !recurring_active {
        if !catalog.household_needs.is_empty() {
            return Err(MaterialCircuitError::PurchaseInvariant);
        }
        if !catalog.service_inputs.is_empty() {
            return Err(MaterialCircuitError::ServiceInvariant);
        }
    }
    crate::services::validate(catalog, canonical)?;
    merchant_admission::validate_merchants(catalog, canonical)?;
    validate_routes(catalog, canonical)?;
    validate_orders_and_freight(catalog, canonical)
}

fn validate_books(
    catalog: &MaterialCatalog,
    canonical: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    crate::production::validate_unique_rows(canonical)?;
    crate::production::validate_processes(catalog, canonical)?;
    crate::production::validate_periods(canonical)?;
    crate::maintenance::validate(catalog, canonical)?;
    crate::payments::validate(catalog, canonical)?;
    crate::share_market::validate(
        catalog
            .market_clearing
            .as_ref()
            .and_then(|policy| policy.share_market.as_ref()),
        canonical.share_market(),
        canonical.period,
    )
}

fn validate_means(
    catalog: &MaterialCatalog,
    canonical: &MaterialCircuitState,
) -> Result<(), MaterialCircuitError> {
    crate::capacity::validate(catalog, canonical)?;
    crate::technique::validate_techniques(catalog, canonical)?;
    crate::equipment::growth::validate_sizes(catalog, canonical)?;
    crate::equipment::site::validate_rooms(catalog, canonical)?;
    crate::equipment::year::validate_years(catalog, canonical)?;
    crate::aid::validate(catalog, canonical)?;
    crate::valuation::validate(catalog, canonical)?;
    if canonical.period == 0
        || canonical
            .corridor_capacities
            .iter()
            .take(MAX_MATERIAL_CIRCUIT_ROWS + 1)
            .any(|row| row.period < canonical.period)
    {
        return Err(MaterialCircuitError::PeriodInvariant);
    }
    Ok(())
}

pub(crate) fn loss_quantity(quantity: u64, loss_ppm: u32) -> Result<u64, MaterialCircuitError> {
    let loss = u128::from(quantity)
        .checked_mul(u128::from(loss_ppm))
        .ok_or(MaterialCircuitError::Arithmetic)?
        / u128::from(FREIGHT_LOSS_PARTS_PER_MILLION);
    u64::try_from(loss).map_err(|_| MaterialCircuitError::Arithmetic)
}

pub(crate) struct FreightStep {
    stage_index: u16,
    lost: u64,
    retained: u64,
    next_leg: Option<(u16, u16)>,
}

pub(crate) fn freight_step(
    catalog: &MaterialCatalog,
    route: RouteId,
    current_stage: u16,
    quantity: u64,
) -> Result<FreightStep, MaterialCircuitError> {
    let legs = route_stages(catalog, route);
    let index = usize::from(current_stage);
    let leg = legs
        .get(index)
        .ok_or(MaterialCircuitError::FreightInvariant)?;
    let next_leg = legs
        .get(index + 1)
        .map(|s| (s.stage_index, s.travel_periods));
    let lost = loss_quantity(quantity, leg.loss_ppm)?;
    let retained = quantity
        .checked_sub(lost)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(FreightStep {
        stage_index: leg.stage_index,
        lost,
        retained,
        next_leg,
    })
}

pub(crate) fn process_due_freight(
    context: MaterialContext<'_>,
    inventory: &mut InventoryLedger,
    losses: &mut Vec<FreightLossReceipt>,
    arrivals: &mut Vec<ArrivalReceipt>,
    deliveries: &mut Vec<DeliveryReceipt>,
    realizations: &mut Vec<RealizationReceipt>,
    costs: &mut CostClose,
) -> Result<(), MaterialCircuitError> {
    let MaterialContext { catalog, state } = context;
    let opening = std::mem::take(&mut state.freight);
    let mut remaining = Vec::with_capacity(opening.len());
    for mut lot in opening.into_iter().take(crate::MAX_FREIGHT_LOTS + 1) {
        if lot.stage_arrival_period != state.period {
            remaining.push(lot);
            continue;
        }
        let FreightStep {
            stage_index,
            lost,
            retained,
            next_leg,
        } = freight_step(catalog, lot.route_id, lot.current_stage_index, lot.quantity)?;
        costs.freight(state, &lot, lost, next_leg.is_none())?;
        let order_index =
            order_index(state, lot.order_id).ok_or(MaterialCircuitError::FreightInvariant)?;
        state.orders[order_index].lost = state.orders[order_index]
            .lost
            .checked_add(lost)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if lost > 0 {
            losses.push(FreightLossReceipt {
                lot_id: lot.lot_id,
                order_id: lot.order_id,
                route_id: lot.route_id,
                stage_index,
                quantity: lost,
            });
        }
        if let Some((next_stage_index, next_travel_periods)) = next_leg.filter(|_| retained > 0) {
            lot.current_stage_index = next_stage_index;
            lot.stage_arrival_period = state
                .period
                .checked_add(u64::from(next_travel_periods))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            lot.quantity = retained;
            remaining.push(lot);
            continue;
        }
        if retained > 0 {
            inventory::credit_inventory(
                inventory,
                (lot.destination_site_id, lot.good_id, lot.unit_id),
                retained,
            )?;
            let order = &mut state.orders[order_index];
            order.delivered = order
                .delivered
                .checked_add(retained)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            order.realized = order
                .realized
                .checked_add(retained)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            arrivals.push(ArrivalReceipt {
                order_id: lot.order_id,
                quantity: retained,
            });
            deliveries.push(DeliveryReceipt {
                order_id: lot.order_id,
                quantity: retained,
            });
            realizations.push(RealizationReceipt {
                order_id: lot.order_id,
                quantity: retained,
            });
        }
    }
    state.freight = remaining;
    Ok(())
}

pub(crate) fn freight_lot_id(order: OrderId, period: u64) -> FreightLotId {
    let mut bytes = b"babylon.freight-lot.v2\0".to_vec();
    bytes.extend_from_slice(&order.as_bytes());
    bytes.extend_from_slice(&period.to_be_bytes());
    FreightLotId::from_bytes(content_digest::sha256_of(&bytes))
}

/// Detached physical close before next-opening labor and production planning.
///
/// This is not a canonical opening register: newly dispatched freight still
/// shares its closing period. Only successful final planning yields a successor.
/// Private fields prevent callers from replacing closed inventory or receipts.
#[derive(Debug)]
pub struct ClosedMaterialPeriod {
    transition: MaterialCircuitTransition,
    next_period: u64,
    /// Whether the closer admits the finished state itself.
    admitted_after: bool,
    hiring_bound: Option<HiringBound>,
    /// What the stop rule remembered before this close; `Some` only through `close_material_period_with_standing`.
    standing: Option<WorkplaceStanding>,
    /// The orders of the period; `Some` only when the close was given orders that are not empty.
    orders: Option<PeriodOrders>,
    /// The homes after their rent was paid (ADR430).
    homes: Option<HomesBook>,
    /// What the street economy moved (ADR490).
    street: Option<StreetBook>,
}

impl ClosedMaterialPeriod {
    /// The homes after their rent was paid, for the law's steps that follow the close (ADR430).
    #[must_use]
    pub const fn homes(&self) -> Option<&HomesBook> {
        self.homes.as_ref()
    }

    /// What the street economy moved, for the figures its places keep (ADR490).
    #[must_use]
    pub const fn street(&self) -> Option<&StreetBook> {
        self.street.as_ref()
    }

    /// The orders this period closed under, when it was given orders that are not empty.
    #[must_use]
    pub const fn orders(&self) -> Option<&PeriodOrders> {
        self.orders.as_ref()
    }

    /// Whole-person transitions after current work, available to the next staffing close.
    #[must_use]
    pub fn household_lifecycle(&self) -> &[HouseholdLifecycleReceipt] {
        &self.transition.household_lifecycle
    }
    /// The adults who went to jail or came home as the period ended (ADR493), by household account.
    #[must_use]
    pub fn jail(&self) -> Vec<JailReceipt> {
        crate::household_lifecycle::jail_rows(&self.transition.adjustments)
    }

    /// The interval whose arrivals, production and dispatch have completed.
    #[must_use]
    pub const fn closing_period(&self) -> u64 {
        self.transition.state.period
    }

    /// The grams that the closing period's dispatch left unused on a shared corridor; `None` where the period has
    /// no such corridor.
    #[must_use]
    pub fn unused_shared_grams(&self, corridor: CorridorId) -> Option<u64> {
        let state = &self.transition.state;
        state
            .corridor_capacities
            .iter()
            .find(|row| row.period == state.period && row.corridor_id == corridor)
            .map(|row| row.available_grams)
    }

    /// The opening interval being requested and planned.
    #[must_use]
    pub const fn next_period(&self) -> u64 {
        self.next_period
    }

    /// Exact closing stock after dispatch, without a second inventory owner.
    #[must_use]
    pub fn inventory(&self) -> &[InventoryRow] {
        &self.transition.state.inventory
    }

    /// Request production work from next-opening inputs and capacity, and merchant
    /// work from this close's recorded nonlabor-feasible handling need.
    ///
    /// Every admitted work source has one request, including zero. Its `period` is
    /// this closing interval, as required by staffing. Neither current employment
    /// nor any scheduled hours limit the recorded need.
    ///
    /// # Errors
    /// Refuses incomplete, duplicate or foreign pool bindings, row bounds and
    /// hours that cannot be represented exactly as `u64`.
    pub fn staffing_requests(
        &self,
        catalog: &MaterialCatalog,
        bindings: &[StaffingPoolBinding],
    ) -> Result<Vec<StaffingWorkRequest>, MaterialCircuitError> {
        let state = &self.transition.state;
        let owners = staffing_work_owners(bindings)?;
        let production =
            production::derive_shared_labor_requests(catalog, state, self.next_period)?;
        let mut requests = Vec::new();
        let mut nonmerchant = BTreeMap::<(SiteId, UnitId), u64>::new();
        for request in production {
            let hours = self.hiring_bound.as_ref().map_or(request.hours, |bound| {
                bound.capped_hours(request.process_id, request.hours)
            });
            let total = nonmerchant
                .entry((request.site_id, request.unit_id))
                .or_default();
            *total = total
                .checked_add(hours)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            requests.push((
                StaffingWorkSource::Production(request.process_id),
                request.site_id,
                request.unit_id,
                hours,
            ));
        }
        let maintenance_request = self
            .transition
            .maintenance
            .as_ref()
            .map(
                |receipt| -> Result<(SiteId, UnitId, u64), MaterialCircuitError> {
                    let hours = receipt
                        .requested_jobs
                        .checked_mul(receipt.binding.labor_units_per_job)
                        .ok_or(MaterialCircuitError::Arithmetic)?;
                    let key = (
                        receipt.binding.provider_site_id,
                        receipt.binding.labor_unit_id,
                    );
                    let total = nonmerchant.entry(key).or_default();
                    *total = total
                        .checked_add(hours)
                        .ok_or(MaterialCircuitError::Arithmetic)?;
                    Ok((key.0, key.1, hours))
                },
            )
            .transpose()?;
        for (source, site, unit, hours) in crate::equipment::work_requests(catalog, state)? {
            let total = nonmerchant.entry((site, unit)).or_default();
            *total = total
                .checked_add(hours)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            requests.push((source, site, unit, hours));
        }
        let mut needed = BTreeMap::<SiteId, u64>::new();
        for receipt in &self.transition.handling {
            let hours = needed.entry(receipt.site_id).or_default();
            *hours = hours
                .checked_add(receipt.needed_hours)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        for merchant in &catalog.merchants {
            let key = (merchant.site_id, merchant.labor_unit_id);
            let hours = recurring_merchant_hours(
                state,
                key,
                needed.get(&merchant.site_id).copied().unwrap_or(0),
                nonmerchant.get(&key).copied().unwrap_or(0),
            )?;
            requests.push((
                StaffingWorkSource::MerchantHandling(merchant.site_id),
                merchant.site_id,
                merchant.labor_unit_id,
                hours,
            ));
        }
        if let Some((site, unit, hours)) = maintenance_request {
            requests.push((StaffingWorkSource::Maintenance(site), site, unit, hours));
        }
        if owners.len() != requests.len() {
            return Err(MaterialCircuitError::ProcessInvariant);
        }
        requests
            .into_iter()
            .map(|(source, site, unit, hours)| {
                let binding = owners
                    .get(&source)
                    .ok_or(MaterialCircuitError::ProcessInvariant)?;
                if binding.site_id() != site || binding.unit_id() != unit {
                    return Err(MaterialCircuitError::ProcessInvariant);
                }
                Ok(StaffingWorkRequest::new(
                    self.closing_period(),
                    binding.pool_id(),
                    source,
                    site,
                    unit,
                    hours,
                ))
            })
            .collect()
    }

    /// Replace the labor schedule with one exact next-opening row per principal.
    ///
    /// Zero hours are explicit. No preseeded future row survives this staffing
    /// ownership transfer. The normal planner still bounds commitments by both
    /// shared inputs and supplied labor; requests do not become commitments.
    ///
    /// # Errors
    /// Refuses missing/foreign/duplicate principals, wrong periods, row bounds,
    /// arithmetic and any invalid final circuit. No partial successor escapes.
    pub fn finish_with_labor(
        self,
        catalog: &MaterialCatalog,
        next_labor: Vec<LaborCapacityRow>,
    ) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
        self.refuse_without_record_of_layoffs()?;
        self.finish_labor_unchecked(catalog, next_labor)
    }

    /// Replace graph-derived aggregate and member hours together before planning.
    /// # Errors
    /// Refuses missing, duplicate, foreign or inconsistent hour principals, and a state with an
    /// after-layoff program: the record of layoffs could not age (use `finish_with_staffing`).
    pub fn finish_with_workforce(
        mut self,
        catalog: &MaterialCatalog,
        next_labor: Vec<LaborCapacityRow>,
        member_labor: Vec<MemberLaborCapacityRow>,
    ) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
        self.refuse_without_record_of_layoffs()?;
        // With no after-layoff program a record is owed nothing; the staffing finish drops it, so
        // this one does too and the two finishes agree.
        if let CircuitAccounting::Monetary(economy) = &mut self.transition.state.accounting {
            economy.financial.layoffs.clear();
        }
        self.finish_workforce_unchecked(catalog, next_labor, member_labor)
    }

    /// `finish_with_workforce`, after advancing the record of layoffs from the member receipts.
    ///
    /// The receipts are those of the closing period. Every member that holds a record, and every
    /// member that can have one at a workplace that has any receipt, needs its own; receipts of
    /// members that cannot have a record are ignored. With no after-layoff program this equals
    /// `finish_with_workforce`.
    /// # Errors
    /// `PublicProgramInvariant` for a missing, repeated or inconsistent member receipt.
    pub fn finish_with_staffing(
        mut self,
        catalog: &MaterialCatalog,
        next_labor: Vec<LaborCapacityRow>,
        member_labor: Vec<MemberLaborCapacityRow>,
        members: &[StaffingMemberReceipt],
    ) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
        refuse_unless_seeking(catalog, false)?;
        let closing = self
            .next_period
            .checked_sub(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if let CircuitAccounting::Monetary(economy) = &mut self.transition.state.accounting {
            crate::financial::advance_records(economy, closing, members)?;
        }
        self.finish_workforce_unchecked(catalog, next_labor, member_labor)
    }

    /// The catalog's staffing for a world whose people look for work in their place.
    ///
    /// The engine's decision comes first, pool by pool and member by member; a workplace calls back its own
    /// people. Then each workplace that still lacks hands, the highest wage first, takes the people looking for
    /// work at the other workplaces of its place: those no record of layoffs covers first, then the covered,
    /// the newest laid off first. A move is for good.
    ///
    /// # Errors
    /// `Circuit(MarketClearingInvariant)` when the catalog does not ask for `SeekingInPlace`; a circuit
    /// refusal of the requests; `Staffing(..)` for a pool in no place or in two, members that are not the
    /// pool's people, or arithmetic.
    pub fn staff_in_places(
        &self,
        catalog: &MaterialCatalog,
        opening: &StaffingState,
        members: &[PoolMembers],
        places: &[StaffingPlace],
    ) -> Result<PlaceStaffing, PlaceStaffingError> {
        let (no_contract, alike) = (BTreeSet::new(), BTreeMap::new());
        self.staff_in_places_under_contracts(
            catalog,
            opening,
            members,
            places,
            &no_contract,
            &alike,
        )
    }

    /// `staff_in_places` where a contract covers each workplace and unit of `contracted` at this close: where the
    /// catalog has employers move pay (PF4), none of those cuts its rate (PF11, ADR323 F6). The organization's book
    /// keeps the contracts; the close knows only the workplaces they cover. The people of the households in `chances`
    /// are taken on and let go more or less often than everyone else (ADR482).
    ///
    /// # Errors
    /// As `staff_in_places`.
    pub fn staff_in_places_under_contracts(
        &self,
        catalog: &MaterialCatalog,
        opening: &StaffingState,
        members: &[PoolMembers],
        places: &[StaffingPlace],
        contracted: &BTreeSet<(SiteId, UnitId)>,
        chances: &ChancesByHousehold,
    ) -> Result<PlaceStaffing, PlaceStaffingError> {
        refuse_unless_seeking(catalog, true)?;
        let bindings: Vec<StaffingPoolBinding> = opening
            .pools()
            .iter()
            .map(|pool| pool.binding().clone())
            .collect();
        let requests = self.staffing_requests(catalog, &bindings)?;
        let no_recipients = BTreeSet::new();
        let no_holders = BTreeSet::new();
        let mut wages = BTreeMap::new();
        let (recipients, holders, window, records) = match &self.transition.state.accounting {
            CircuitAccounting::Monetary(economy) => {
                for term in &economy.employment {
                    if let LaborCompensation::Wage(rate) = term.compensation {
                        let wage = wages.entry(term.site_id).or_insert(0_i128);
                        *wage = (*wage).max(rate.micro_units());
                    }
                }
                let (recipients, window) = crate::financial::program_window(economy);
                let holders = crate::financial::record_holders(economy);
                (
                    recipients,
                    holders,
                    window,
                    economy.financial.layoffs.as_slice(),
                )
            }
            CircuitAccounting::PhysicalControl => (no_recipients, no_holders, 0, &[][..]),
        };
        let stop = self.stop_round(catalog, opening, &wages)?;
        let no_limits = BTreeMap::new();
        let rules = PlaceRules {
            recipients: &recipients,
            holders: &holders,
            window,
            records,
            wages: &wages,
            limits: stop.as_ref().map_or(&no_limits, |round| &round.limits),
            chances,
        };
        let mut staffed =
            crate::staffing::staff_places(opening, &requests, members, places, &rules)?;
        if employers_move_pay(catalog) {
            let CircuitAccounting::Monetary(economy) = &self.transition.state.accounting else {
                return Err(MaterialCircuitError::MarketClearingInvariant.into());
            };
            let withheld = crate::orders::withheld_by_site(&self.transition.orders)?;
            staffed.pay_steps = crate::adjustment::employers_decide(
                economy,
                crate::adjustment::ClosedPeriod {
                    period: self.closing_period(),
                    income: &self.transition.income,
                    public_budgets: &self.transition.public_budgets,
                    public_programs: &self.transition.public_programs,
                },
                &withheld,
                contracted,
                &staffed,
                places,
            )?;
        }
        match stop {
            Some(round) => {
                staffed.standing = round.standing;
                staffed.stops = round.receipts;
            }
            None => {
                staffed.standing = self.standing.clone().unwrap_or_default();
            }
        }
        Ok(staffed)
    }

    /// The stop rule's test of every workplace, when the catalog asks for it.
    fn stop_round(
        &self,
        catalog: &MaterialCatalog,
        opening: &StaffingState,
        wages: &BTreeMap<SiteId, i128>,
    ) -> Result<Option<StopRound>, PlaceStaffingError> {
        if !asks_for(catalog, AdjustmentRule::StopWithoutPay) {
            return Ok(None);
        }
        let (Some(standing), CircuitAccounting::Monetary(economy)) =
            (&self.standing, &self.transition.state.accounting)
        else {
            return Err(MaterialCircuitError::MarketClearingInvariant.into());
        };
        let withheld = crate::orders::withheld_by_site(&self.transition.orders)?;
        let round = crate::adjustment::test_workplaces(
            economy,
            &self.transition.member_labor_use,
            self.closing_period(),
            opening,
            wages,
            standing,
            &withheld,
        )?;
        Ok(Some(round))
    }

    /// Finish after `staff_in_places`: install the record of layoffs after the moves and the hours, and
    /// put the moves in `adjustments`.
    ///
    /// # Errors
    /// As `finish_with_staffing`; `MarketClearingInvariant` when the catalog does not ask for
    /// `SeekingInPlace`; `PublicProgramInvariant` for a record of a member that cannot have one.
    pub fn finish_with_place_staffing(
        mut self,
        catalog: &MaterialCatalog,
        staffing: &PlaceStaffing,
    ) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
        refuse_unless_seeking(catalog, true)?;
        let closing = self
            .next_period
            .checked_sub(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if let CircuitAccounting::Monetary(economy) = &mut self.transition.state.accounting {
            crate::financial::install_records(
                economy,
                closing,
                &staffing.member_receipts,
                staffing.records.as_deref().unwrap_or(&[]),
            )?;
        }
        // PF4: the employers' steps of pay, at the boundary, from the first hour of the next period.
        if !staffing.pay_steps.is_empty() {
            let CircuitAccounting::Monetary(economy) = &mut self.transition.state.accounting else {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            };
            if !employers_move_pay(catalog)
                || staffing.pay_steps.iter().any(|step| step.period != closing)
            {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            }
            crate::adjustment::apply_pay_steps(economy, &staffing.pay_steps)?;
        }
        self.transition
            .adjustments
            .extend(staffing.stops.iter().copied().map(AdjustmentReceipt::Stop));
        self.transition.adjustments.extend(
            staffing
                .moves
                .iter()
                .cloned()
                .map(AdjustmentReceipt::PlaceMove),
        );
        self.finish_workforce_unchecked(
            catalog,
            staffing.labor.clone(),
            staffing.member_labor.clone(),
        )
    }

    fn refuse_without_record_of_layoffs(&self) -> Result<(), MaterialCircuitError> {
        match &self.transition.state.accounting {
            CircuitAccounting::Monetary(economy)
                if crate::financial::holds_after_layoff_program(economy) =>
            {
                Err(MaterialCircuitError::PublicProgramInvariant)
            }
            _ => Ok(()),
        }
    }

    fn finish_workforce_unchecked(
        mut self,
        catalog: &MaterialCatalog,
        next_labor: Vec<LaborCapacityRow>,
        member_labor: Vec<MemberLaborCapacityRow>,
    ) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
        if let CircuitAccounting::Monetary(economy) = &mut self.transition.state.accounting {
            economy.member_labor = member_labor;
        }
        self.finish_labor_unchecked(catalog, next_labor)
    }

    fn finish_labor_unchecked(
        mut self,
        catalog: &MaterialCatalog,
        mut next_labor: Vec<LaborCapacityRow>,
    ) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
        validate_next_labor(catalog, self.next_period, &next_labor)?;
        // The allocator performs binary searches before final canonicalization.
        next_labor.sort_unstable_by_key(|row| (row.period, row.site_id, row.unit_id));
        self.transition.state.labor = next_labor;
        self.finish(catalog)
    }

    fn finish(
        mut self,
        catalog: &MaterialCatalog,
    ) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
        let state = &mut self.transition.state;
        production::derive_shared_production(
            catalog,
            state,
            self.next_period,
            self.hiring_bound.as_ref(),
        )?;
        crate::capacity::roll_forward(catalog, state, self.next_period)?;
        state.period = self.next_period;
        if let CircuitAccounting::Monetary(economy) = &mut state.accounting {
            economy
                .member_labor
                .retain(|row| row.period >= self.next_period);
        }
        if self.admitted_after {
            canonicalize_rows(state);
            debug_assert_eq!(
                admit_rows(catalog, state),
                Ok(()),
                "a close leaves a state that is admitted as it stands"
            );
        } else {
            admit_rows(catalog, state)?;
        }
        let mut uses = std::mem::take(&mut self.transition.aid_contributions);
        uses.extend(
            self.transition
                .collections
                .iter()
                .filter_map(CollectionReceipt::contribution_use),
        );
        uses.sort_by_key(|row| row.use_id);
        if !uses.is_empty() {
            crate::consume_household_contributions(
                catalog,
                state,
                self.next_period
                    .checked_sub(1)
                    .ok_or(MaterialCircuitError::Arithmetic)?,
                &uses,
            )?;
        }
        self.transition.aid_contributions = uses
            .into_iter()
            .filter(|row| {
                !self
                    .transition
                    .collections
                    .iter()
                    .any(|c| c.contribution_use_id == row.use_id)
            })
            .collect();
        Ok(self.transition)
    }
}

/// The catalog's staffing is by place exactly when its market policy asks for `SeekingInPlace`: the old finish
/// refuses a catalog that asks (`asks == false`), the place finish one that does not (`asks == true`).
/// Whether the catalog's market policy asks for a rule of this kind.
fn asks_for(catalog: &MaterialCatalog, rule: AdjustmentRule) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| crate::adjustment::asks(&policy.adjustments, rule))
}

/// Whether the catalog's market policy asks employers to move pay by A15 (PF4).
fn employers_move_pay(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.employers_move_pay)
}

fn refuse_unless_seeking(
    catalog: &MaterialCatalog,
    asks: bool,
) -> Result<(), MaterialCircuitError> {
    let seeking = catalog.market_clearing.as_ref().is_some_and(|policy| {
        crate::adjustment::asks(&policy.adjustments, AdjustmentRule::SeekingInPlace)
    });
    if seeking == asks {
        Ok(())
    } else {
        Err(MaterialCircuitError::MarketClearingInvariant)
    }
}

pub(crate) fn recurring_merchant_hours(
    state: &MaterialCircuitState,
    key: (SiteId, UnitId),
    physical_need: u64,
    other_work: u64,
) -> Result<u64, MaterialCircuitError> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(physical_need);
    };
    let Some(recurring) = &economy.recurring else {
        return Ok(physical_need);
    };
    let index = recurring
        .attendance
        .binary_search_by_key(&key, |row| (row.site_id, row.unit_id))
        .map_err(|_| MaterialCircuitError::PayrollInvariant)?;
    if economy
        .employment
        .binary_search_by_key(&key, |row| (row.site_id, row.unit_id))
        .is_err()
    {
        let labor = state
            .labor
            .binary_search_by_key(&(state.period, key.0, key.1), |row| {
                (row.period, row.site_id, row.unit_id)
            })
            .map_err(|_| MaterialCircuitError::PayrollInvariant)?;
        if recurring.attendance[index].planned_hours != 0 || state.labor[labor].available != 0 {
            return Err(MaterialCircuitError::PayrollInvariant);
        }
        return Ok(physical_need);
    }
    recurring.attendance[index]
        .planned_hours
        .checked_sub(other_work)
        .ok_or(MaterialCircuitError::PayrollInvariant)
}

pub(crate) fn staffing_work_owners(
    bindings: &[StaffingPoolBinding],
) -> Result<BTreeMap<StaffingWorkSource, &StaffingPoolBinding>, MaterialCircuitError> {
    if bindings.len() > MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(MaterialCircuitError::RowLimit);
    }
    let mut owners = BTreeMap::new();
    let mut pools = BTreeSet::new();
    let mut principals = BTreeSet::new();
    for binding in bindings {
        if !pools.insert(binding.pool_id())
            || !principals.insert((binding.site_id(), binding.unit_id()))
        {
            return Err(MaterialCircuitError::DuplicateRow);
        }
        for process in binding.work_sources() {
            if owners.insert(*process, binding).is_some() {
                return Err(MaterialCircuitError::DuplicateRow);
            }
            if owners.len() > crate::MAX_STAFFING_WORK_SOURCES {
                return Err(MaterialCircuitError::RowLimit);
            }
        }
    }
    Ok(owners)
}

pub(crate) fn validate_next_labor(
    catalog: &MaterialCatalog,
    next_period: u64,
    rows: &[LaborCapacityRow],
) -> Result<(), MaterialCircuitError> {
    if rows.len() > MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(MaterialCircuitError::RowLimit);
    }
    // The detached close preserves the checked, process-sorted recipe roster.
    let mut expected: BTreeSet<_> = catalog
        .process_outputs
        .iter()
        .zip(&catalog.labor_coefficients)
        .map(|(output, coefficient)| (output.site_id, coefficient.unit_id))
        .collect();
    expected.extend(
        catalog
            .merchants
            .iter()
            .map(|row| (row.site_id, row.labor_unit_id)),
    );
    if let Some(binding) = &catalog.maintenance_binding {
        expected.insert((binding.provider_site_id, binding.labor_unit_id));
    }
    let mut actual = BTreeSet::new();
    for row in rows {
        if row.period != next_period {
            return Err(MaterialCircuitError::PeriodInvariant);
        }
        if !actual.insert((row.site_id, row.unit_id)) {
            return Err(MaterialCircuitError::DuplicateRow);
        }
    }
    if actual != expected {
        return Err(MaterialCircuitError::CapacityInvariant);
    }
    Ok(())
}

/// Close one routed period atomically and return its canonical successor state.
///
/// # Errors
/// Returns the first exact schema, route, conservation, bound, or arithmetic refusal.
pub fn advance_material_circuit(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
    let closed = close_material_period(catalog, opening)?;
    closed.refuse_without_record_of_layoffs()?;
    closed.finish(catalog)
}

/// Close a control using the same authenticated aid boundary as the tick adapter.
/// # Errors
/// Refuses unsupported authority, scarcity invariants or a malformed successor.
pub fn advance_material_circuit_with_aid(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    inputs: &[AidResolveInput],
) -> Result<MaterialCircuitTransition, MaterialCircuitError> {
    let closed = close_material_period_with_aid(catalog, opening, inputs)?;
    closed.refuse_without_record_of_layoffs()?;
    closed.finish(catalog)
}

pub(crate) struct AidResolve<'a> {
    inputs: &'a [AidResolveInput],
    /// What households were served, and the homes after their rent was paid (ADR430).
    services: (&'a [HouseholdServiceReceipt], Option<&'a HomesBook>),
    receipts: &'a mut Vec<AidReceipt>,
    agency: Option<&'a PendingAgency>,
}

pub(crate) fn dispatch_and_replenish(
    context: MaterialContext<'_>,
    dispatches: &mut Vec<RoutedDispatchReceipt>,
    household_demand: &mut [HouseholdDemandReceipt],
    money_transfers: &mut Vec<MoneyTransferReceipt>,
    books: (&mut CostClose, &mut MarketTable, &[BillReceipt]),
    aid: AidResolve<'_>,
    limits: &[SharedCapacitySupply],
) -> Result<(OutboundReceipts, Vec<ProcurementReceipt>), MaterialCircuitError> {
    let MaterialContext { catalog, state } = context;
    // The bills are what the open did to them: a business whose debt was written off buys nothing on terms.
    let (costs, markets, settled) = books;
    let AidResolve {
        inputs: aid_inputs,
        services,
        receipts: aid_receipts,
        agency,
    } = aid;
    // Equipment paid at delivery (PER-379): the units a buyer's cash pays are funded before the pass, and the
    // money of those the makers did not send returns after it.
    let at_delivery = crate::equipment::delivery::asked_for(catalog);
    let mut funded = if at_delivery {
        crate::equipment::delivery::fund_sendable(state, money_transfers)?
    } else {
        Vec::new()
    };
    let mut inventory = inventory::take_inventory(state);
    let mut outbound = outbound::dispatch_orders(
        catalog,
        state,
        &mut inventory,
        dispatches,
        &OutboundSelection::All,
        costs,
    )?;
    inventory::publish_inventory(state, inventory);
    if at_delivery {
        crate::equipment::delivery::release_unsent(state, &mut funded, money_transfers)?;
    }
    outbound.delivery_payments = funded;
    // With a market policy households were handed their goods when they bought them.
    if catalog.market_clearing.is_none() {
        crate::recurring::complete_household_orders(
            catalog,
            state,
            household_demand,
            &outbound.local_fulfillments,
            money_transfers,
        )?;
    }
    crate::payments::settle_deliveries(state, money_transfers)?;
    let shut = crate::recurring::closed_ways::read(catalog, state, limits);
    let (new_orders, procurement, sizings, mut terms) = crate::recurring::firms::replenish(
        catalog,
        state,
        &outbound.local_transfers,
        money_transfers,
        (costs, markets, settled),
        &shut,
    )?;
    outbound.restock_sizings = sizings;
    let mut aid = crate::aid::prepare(
        catalog,
        state,
        aid_inputs,
        costs,
        services,
        money_transfers,
        aid_receipts,
    )?;
    // Hold a preliminarily available agency hour ahead of voluntary aid work.
    // Local aid may later improve a recipient's time; final eligibility is
    // determined from actual consumption after dispatch.
    if let Some(pending) = agency.filter(|row| row.reserved) {
        if let Some(hours) = aid
            .hours
            .get_mut(&(pending.input.principal_id, pending.input.labor_unit_id))
        {
            if *hours >= pending.input.hours {
                *hours -= pending.input.hours;
            }
        }
    }
    let mut inventory = inventory::take_inventory(state);
    if !new_orders.is_empty() || !aid.orders.is_empty() {
        let replenishment = outbound::dispatch_orders_with_aid(
            catalog,
            state,
            &mut inventory,
            dispatches,
            &OutboundSelection::NewDeliveries(&new_orders),
            costs,
            outbound::AidDispatch {
                prepared: &aid,
                receipts: aid_receipts,
            },
        )?;
        outbound.handling.extend(replenishment.handling);
        outbound
            .local_transfers
            .extend(replenishment.local_transfers);
    }
    outbound::credit_local_transfers(&mut inventory, &outbound.local_transfers)?;
    for receipt in &outbound.local_transfers {
        costs.receive_local(state, receipt)?;
    }
    inventory::publish_inventory(state, inventory);
    // With a market policy, a buyer paid the price of the market for goods the pass could not
    // carry: those are cancelled and refunded, so that only goods in transit count as arriving.
    if catalog.market_clearing.is_some() {
        crate::recurring::firms::cancel_unsent(state, &new_orders, &mut terms, money_transfers)?;
    }
    outbound.bills = terms.bills;
    crate::payments::settle_deliveries(state, money_transfers)?;
    Ok((outbound, procurement))
}

/// What the closed period did that the next plans read: its maintenance and the performance of its services.
#[derive(Clone, Copy)]
pub(crate) struct ClosedWork<'a> {
    pub(crate) orders: &'a [OrderReceipt],
    pub(crate) maintenance: Option<&'a MaintenanceReceipt>,
    pub(crate) performance: &'a [ServicePerformanceReceipt],
}

pub(crate) struct NextPlans {
    production: Vec<ProductionPlanReceipt>,
    prices: Vec<PriceReceipt>,
    /// The goods prices that rested at this close.
    rests: Vec<RestingPriceReceipt>,
    /// What the goods sellers offered and sold, when the catalog asks for the step down.
    offers: Vec<GoodsOfferReceipt>,
    bound: Option<HiringBound>,
}

pub(crate) fn next_plans(
    context: MaterialContext<'_>,
    dispatches: &[RoutedDispatchReceipt],
    outbound: &OutboundReceipts,
    closed: ClosedWork<'_>,
    next_period: u64,
    wanted: Wanted<'_>,
    costs: &CostClose,
) -> Result<NextPlans, MaterialCircuitError> {
    let ClosedWork {
        orders,
        maintenance,
        performance,
    } = closed;
    let MaterialContext { catalog, state } = context;
    let sold = (
        &outbound.local_transfers[..],
        &outbound.local_fulfillments[..],
    );
    // A catalog that asks for the step down quotes goods first, so that a seller whose price steps down
    // plans for its buyers at the new price; otherwise the quotes follow the plans, as before.
    let early = if crate::recurring::prices::asks_step_down(catalog) {
        Some(crate::recurring::prices::update_prices(
            catalog, state, wanted, costs,
        )?)
    } else {
        None
    };
    let gains = early.as_ref().map(Quoted::gains).unwrap_or_default();
    let production_plans = crate::recurring::firms::plan_production(
        catalog,
        state,
        dispatches,
        sold,
        wanted,
        &gains,
        next_period,
    )?;
    crate::recurring::firms::plan_attendance(
        MaterialContext {
            catalog,
            state: &mut *state,
        },
        wanted,
        dispatches,
        sold,
        maintenance,
        &gains,
        next_period,
    )?;
    let quoted = match early {
        Some(quoted) => quoted,
        None => crate::recurring::prices::update_prices(catalog, state, wanted, costs)?,
    };
    let asks_bound = catalog.market_clearing.as_ref().is_some_and(|policy| {
        crate::adjustment::asks(&policy.adjustments, AdjustmentRule::HiringWithinMeans)
    });
    let bound = if asks_bound {
        Some(crate::adjustment::bound_hiring(
            catalog,
            state,
            orders,
            performance,
            maintenance,
            next_period,
        )?)
    } else {
        None
    };
    Ok(NextPlans {
        production: production_plans,
        prices: quoted.prices,
        rests: quoted.rests,
        offers: quoted.offers,
        bound,
    })
}

pub(crate) struct ProductionStageReceipts {
    production: Vec<ProductionReceipt>,
    /// What the batches were made without, by workplace, process and good.
    missing: Vec<WentWithoutReceipt>,
    maintenance: Option<MaintenanceReceipt>,
    installation: Vec<InstallationReceipt>,
    installation_decisions: Vec<InstallationDecisionReceipt>,
}

pub(crate) fn execute_production_stages(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    services: &mut ServiceClose,
    movements: &mut Vec<MoneyTransferReceipt>,
    markets: &mut MarketTable,
) -> Result<ProductionStageReceipts, MaterialCircuitError> {
    let mut production = Vec::new();
    let mut missing = Vec::new();
    for stage in [
        ServiceStage::UtilityProvision,
        ServiceStage::LocalServiceProvision,
    ] {
        production.extend(production::execute_shared_production(
            catalog,
            state,
            costs,
            Some(stage),
            ServiceStageBooks {
                services: &mut *services,
                movements: &mut *movements,
                markets: &mut *markets,
                missing: &mut missing,
            },
        )?);
        services.handoff(catalog, state, stage, costs, movements)?;
    }
    production.extend(production::execute_shared_production(
        catalog,
        state,
        costs,
        None,
        ServiceStageBooks {
            services: &mut *services,
            movements: &mut *movements,
            markets: &mut *markets,
            missing: &mut missing,
        },
    )?);
    production.sort_by_key(|r| (r.site_id, r.process_id));
    services.finish(catalog, state, costs)?;
    let maintenance = crate::maintenance::execute(catalog, opening, state, &production)?;
    if let Some(receipt) = &maintenance {
        costs.maintenance(state, receipt)?;
    }
    // Machines that did not run age too (ADR371), before installation retires the cohorts that aged out.
    costs.age_idle(catalog, state)?;
    let installation = crate::equipment::install(catalog, state, costs)?;
    missing.sort_by_key(|r| (r.site_id, r.process_id, r.good_id, r.unit_id));
    Ok(ProductionStageReceipts {
        production,
        missing,
        maintenance,
        installation: installation.work,
        installation_decisions: installation.decisions,
    })
}

pub(crate) struct HouseholdCloseReceipts {
    consumption: Vec<HouseholdConsumptionReceipt>,
    labor_use: Vec<LaborUseReceipt>,
    member_labor_use: Vec<MemberLaborUseReceipt>,
    time: Vec<HouseholdTimeReceipt>,
    agency: Option<AgencyObservationFundingReceipt>,
}

pub(crate) fn close_household_reproduction(
    context: MaterialContext<'_>,
    costs: &mut CostClose,
    services: &ServiceClose,
    wage_accruals: &mut Vec<WageAccrualReceipt>,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
    pending: Option<PendingAgency>,
    (aid, homes): (&[AidReceipt], Option<&HomesBook>),
) -> Result<HouseholdCloseReceipts, MaterialCircuitError> {
    let MaterialContext { catalog, state } = context;
    let consumption = crate::recurring::consume_household_needs(catalog, state)?;
    for receipt in &consumption {
        costs.consume(receipt)?;
    }
    let (labor_use, member_labor_use) = costs.finish_attendance(state)?;
    let agency = if let Some(pending) = pending {
        let preview = crate::household_time::preview(
            catalog,
            state,
            &member_labor_use,
            &consumption,
            &services.household,
            homes,
        )?;
        let row = preview
            .iter()
            .find(|row| row.principal_id == pending.input.principal_id)
            .ok_or(MaterialCircuitError::HouseholdTimeInvariant)?;
        let eligible = row.protected_unresolved_hours == 0
            && row.unpaid_unresolved_hours == 0
            && row.contribution_available_hours >= pending.input.hours;
        if pending.reserved && eligible {
            let donor_hours = aid
                .iter()
                .filter(|r| r.donor == pending.input.principal_id)
                .try_fold(0_u64, |sum, r| {
                    sum.checked_add(r.contribution_hours)
                        .ok_or(MaterialCircuitError::Arithmetic)
                })?;
            if donor_hours
                .checked_add(pending.input.hours)
                .ok_or(MaterialCircuitError::Arithmetic)?
                > row.contribution_available_hours
            {
                return Err(MaterialCircuitError::HouseholdTimeInvariant);
            }
        }
        Some(crate::agency_attendance::settle(
            &pending,
            eligible,
            state,
            money_transfers,
            wage_accruals,
        )?)
    } else {
        None
    };
    let paid: Vec<_> = agency
        .iter()
        .filter_map(|row| row.attendance.clone())
        .collect();
    let time = crate::household_time::close(
        catalog,
        state,
        &member_labor_use,
        &paid,
        &consumption,
        &services.household,
        homes,
    )?;
    costs.payroll(
        state,
        &member_labor_use,
        wage_accruals,
        agency.as_ref(),
        money_transfers,
    )?;
    Ok(HouseholdCloseReceipts {
        consumption,
        labor_use,
        member_labor_use,
        time,
        agency,
    })
}

pub(crate) fn canonicalize_outbound_receipts(
    outbound: &mut OutboundReceipts,
    dispatches: &mut [RoutedDispatchReceipt],
) {
    outbound
        .handling
        .sort_by_key(|row| (row.site_id, row.order));
    outbound.local_transfers.sort_by_key(|row| row.order_id);
    dispatches.sort_by_key(|row| row.order_id);
}

pub(crate) struct DueFreightReceipts {
    losses: Vec<FreightLossReceipt>,
    arrivals: Vec<ArrivalReceipt>,
    deliveries: Vec<DeliveryReceipt>,
    realizations: Vec<RealizationReceipt>,
}

pub(crate) fn close_due_freight(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
) -> Result<DueFreightReceipts, MaterialCircuitError> {
    let mut inventory = inventory::take_inventory(state);
    let mut result = DueFreightReceipts {
        losses: Vec::new(),
        arrivals: Vec::new(),
        deliveries: Vec::new(),
        realizations: Vec::new(),
    };
    process_due_freight(
        MaterialContext {
            catalog,
            state: &mut *state,
        },
        &mut inventory,
        &mut result.losses,
        &mut result.arrivals,
        &mut result.deliveries,
        &mut result.realizations,
        costs,
    )?;
    inventory::publish_inventory(state, inventory);
    Ok(result)
}

/// Execute due freight, prior production commitments and dispatch exactly once.
///
/// The result borrows no mutable opening state and cannot become a world
/// register until next-opening labor and normal planning have been resolved.
///
/// # Errors
/// Returns the same schema, route, conservation, bound or arithmetic refusals
/// as the one-shot transition, leaving the opening state unchanged.
pub fn close_material_period(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
) -> Result<ClosedMaterialPeriod, MaterialCircuitError> {
    close_material_period_with_aid(catalog, opening, &[])
}

/// Resolve authenticated previous-period household gifts in the ordinary close.
/// # Errors
/// Refuses stale/changed authority or any physical, monetary or time invariant.
/// All effects remain detached until the caller publishes the complete period.
pub fn close_material_period_with_aid(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    aid_inputs: &[AidResolveInput],
) -> Result<ClosedMaterialPeriod, MaterialCircuitError> {
    close_material_period_with_support(catalog, opening, aid_inputs, &[], &[])
}

pub(crate) struct FundedProductionReceipts {
    finance: FinancialClose,
    household_demand: Vec<HouseholdDemandReceipt>,
    services: ServiceClose,
    production: ProductionStageReceipts,
    agency: Option<PendingAgency>,
    /// What households bought at the market's price and took home before production.
    household_sale: Option<HandOver>,
    markets: MarketTable,
    /// What the orders of the period did in this part of the close.
    orders: Vec<OrderReceipt>,
    /// What the open did to bills between businesses (PER-393).
    bills: Vec<BillReceipt>,
    /// The homes after their rent was paid (ADR430), and what the street economy moved (ADR490).
    places: (Option<HomesBook>, Option<StreetBook>),
}

/// What a period pays at home before anyone buys: rent, and then the street.
fn settle_places(
    (homes, street): (Option<&HomesBook>, Option<&StreetBook>),
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<(Option<HomesBook>, Option<StreetBook>), MaterialCircuitError> {
    // Rent is paid out of the period's wages and support, before a tenant buys anything (ADR430).
    let homes = crate::housing::settle(homes, state, costs, money_transfers)?;
    // Whoever still goes short after wages, support and rent turns to the street, before anyone buys (ADR490).
    let street = crate::street::settle(street, state, costs, money_transfers)?;
    Ok((homes, street))
}

/// Settle deliveries and bills before public funding and the first wage of the period.
fn open_finance(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
    inputs: &PeriodCloseInputs<'_>,
) -> Result<(Vec<BillReceipt>, FinancialClose), MaterialCircuitError> {
    crate::payments::settle_deliveries(state, money_transfers)?;
    crate::recurring::firms::retire_resolved_purchases(state)?;
    // Bills between businesses fall due at the open, before wages (PER-393).
    let bills = if state.has_bills() {
        crate::financial::credit::settle(state, costs, money_transfers)?
    } else {
        Vec::new()
    };
    let finance = FinancialClose::opening(
        catalog,
        state,
        costs,
        money_transfers,
        inputs.claims(),
        inputs.grant_opening,
    )?;
    Ok((bills, finance))
}

pub(crate) fn close_funded_production(
    context: MaterialContext<'_>,
    opening: &MaterialCircuitState,
    costs: &mut CostClose,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
    wage_accruals: &mut Vec<WageAccrualReceipt>,
    inputs: &PeriodCloseInputs<'_>,
    orders: Option<&PeriodOrders>,
) -> Result<FundedProductionReceipts, MaterialCircuitError> {
    let MaterialContext { catalog, state } = context;
    // Rates (PF1) hold from the first hour of the period: set before anything of the period reads one.
    let mut ordered = match orders {
        Some(orders) => crate::orders::set_rates(state, orders)?,
        None => Vec::new(),
    };
    let (bills, finance) = open_finance(catalog, state, costs, money_transfers, inputs)?;
    if let Some(orders) = orders {
        ordered.extend(crate::orders::pay_at_opening(
            state,
            costs,
            orders,
            money_transfers,
        )?);
    }
    // What each seller can make is read once, from its people as the period opens: attendance funded below sets
    // a labor row to the hours attended, which follow the seller's plan, and the plan follows last period's custom.
    // The same reaches serve every household's goods, services and list.
    let mut custom = SharedCustom::open(catalog, state)?;
    // Hours withheld (PF2): read from the member rows of the period before anything changes them, then kept off
    // the clock. Without orders every member offers its capacity.
    let hours = match orders {
        Some(orders) => {
            ordered.extend(crate::orders::withheld_receipts(state, orders)?);
            OrderedHours::of(orders)
        }
        None => OrderedHours::none(),
    };
    // What each struck workplace kept of its hours, read before attendance changes the member rows (PER-395).
    let kept = crate::orders::kept_hours_by_site(state, &ordered)?;
    let attendance =
        crate::payments::fund_attendance(state, money_transfers, wage_accruals, &hours)?;
    costs.admit_attendance(attendance);
    if let Some(orders) = orders {
        ordered.extend(crate::orders::take_wage_shares(
            state,
            costs,
            orders,
            &hours,
            wage_accruals,
            money_transfers,
        )?);
    }
    let agency = crate::agency_attendance::reserve(opening, state, inputs.agency, money_transfers)?;
    let places = settle_places((inputs.homes, inputs.street), state, costs, money_transfers)?;
    let mut markets = MarketTable::default();
    let mut lists = HouseholdLists::open(catalog, state, wage_accruals, &custom)?;
    let (household_demand, household_sale) = if catalog.market_clearing.is_some() {
        let sale = crate::recurring::sell_household_goods(
            catalog,
            state,
            costs,
            money_transfers,
            &mut markets,
            &mut lists,
            &mut custom,
        )?;
        (
            sale.demand,
            Some(HandOver {
                fulfillments: sale.fulfillments,
                handling: sale.handling,
            }),
        )
    } else {
        (
            crate::recurring::admit_household_orders(catalog, state, money_transfers)?,
            None,
        )
    };
    let mut services = ServiceClose::new(
        catalog,
        state,
        money_transfers,
        inputs.collections.first().map(|row| row.donor),
        lists,
        custom,
        &kept,
    )?;
    let productive = execute_production_stages(
        catalog,
        opening,
        state,
        costs,
        &mut services,
        money_transfers,
        &mut markets,
    )?;
    Ok(FundedProductionReceipts {
        finance,
        household_demand,
        services,
        production: productive,
        agency,
        household_sale,
        markets,
        orders: ordered,
        bills,
        places,
    })
}

pub(crate) struct HouseholdSupportInputs<'a> {
    collections: &'a [CollectionResolveInput],
    aid: &'a [AidReceipt],
    agency: Option<PendingAgency>,
    /// What the hours that were asked of each merchant would cost it in wages (ADR383).
    handling: &'a BTreeMap<SiteId, i128>,
    /// The places whose workplaces pay no owner elsewhere this period.
    kept_at: &'a [EconomicLocation],
    /// The places that vote their budgets, where the campaign has them.
    grant_opening: Option<&'a GrantOpening>,
    /// The homes after their rent was paid (ADR430).
    homes: Option<&'a HomesBook>,
}

pub(crate) fn close_household_finance(
    context: MaterialContext<'_>,
    costs: &mut CostClose,
    services: &ServiceClose,
    wage_accruals: &mut Vec<WageAccrualReceipt>,
    finance: &mut FinancialClose,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
    support: HouseholdSupportInputs<'_>,
) -> Result<(HouseholdCloseReceipts, Vec<CollectionReceipt>), MaterialCircuitError> {
    let MaterialContext { catalog, state } = context;
    let households = close_household_reproduction(
        MaterialContext { catalog, state },
        costs,
        services,
        wage_accruals,
        money_transfers,
        support.agency,
        (support.aid, support.homes),
    )?;
    finance.collect_taxes(state, costs, money_transfers)?;
    let want_orders = services.want_orders();
    let collections = crate::collection::close(
        catalog,
        support.collections,
        state,
        costs,
        money_transfers,
        crate::collection::CollectionEvidence {
            consumption: &households.consumption,
            services: &services.household,
            admissions: &services.collection_admissions,
            want_orders: &want_orders,
            performance: &services.performance,
            time: &households.time,
            taxes: &finance.taxes,
            contributions: &finance.contributions,
            aid: support.aid,
        },
    )?;
    // Where the market policy asks, each workplace sets its fund for equipment aside before its owners are paid.
    crate::equipment::fund::set_aside(catalog, state, costs)?;
    finance.distribute(
        catalog,
        state,
        (support.handling, support.kept_at),
        costs,
        money_transfers,
    )?;
    finance.vote_budgets(catalog, state, &costs.wear_receipts, support.grant_opening)?;
    finance.follow_receipts(catalog, state)?;
    Ok((households, collections))
}

struct SupportClose {
    state: MaterialCircuitState,
    costs: CostClose,
    aid_receipts: Vec<AidReceipt>,
    money_transfers: Vec<MoneyTransferReceipt>,
    dispatches: Vec<RoutedDispatchReceipt>,
    wage_accruals: Vec<WageAccrualReceipt>,
    funded: FundedProductionReceipts,
    outbound: OutboundReceipts,
    procurement: Vec<ProcurementReceipt>,
    households: HouseholdCloseReceipts,
    collections: Vec<CollectionReceipt>,
    due: DueFreightReceipts,
}

/// What each merchant's crews will be owed for the hours it asks of them in the next period, where the game hires
/// them.
fn handling_bills(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    wanted: Wanted<'_>,
    dispatches: &[RoutedDispatchReceipt],
    outbound: &OutboundReceipts,
) -> Result<BTreeMap<SiteId, i128>, MaterialCircuitError> {
    if !crate::recurring::crews::asked_for(catalog) {
        return Ok(BTreeMap::new());
    }
    let hours = crate::recurring::firms::merchant_hours(
        catalog,
        state,
        wanted,
        dispatches,
        (&outbound.local_transfers, &outbound.local_fulfillments),
        &BTreeMap::new(),
        state
            .period
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?,
    )?;
    crate::recurring::crews::wage_bills(state, &hours.asked)
}

/// The ground each process works next (ADR440), taken up once the period's work is done on the ground it was
/// planned on; every plan from here on reads the next one's.
fn take_up_grounds(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    grounds: Option<&[ProcessGround]>,
) -> Result<(), MaterialCircuitError> {
    if let Some(grounds) = grounds {
        let equipment = &mut state.capacity_reservations.equipment;
        equipment.grounds = grounds.to_vec();
        crate::ground::canonicalize(equipment);
        crate::ground::validate(catalog, equipment)?;
    }
    Ok(())
}

fn close_support_parts(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    inputs: &PeriodCloseInputs<'_>,
    portfolios: &mut CompanyInvestment,
    orders: Option<&PeriodOrders>,
) -> Result<SupportClose, MaterialCircuitError> {
    crate::agency_attendance::validate_input(catalog, opening, inputs.agency)?;
    let close = begin_close(catalog, opening, inputs.opening_admitted)?;
    let (mut state, mut costs) = (close.state, close.costs);
    crate::capacity::limit(&mut state, inputs.limits)?;
    portfolios.apply_funding(&mut state)?;
    let (mut aid_receipts, mut money_transfers) = (close.aid_receipts, close.money_transfers);
    let (mut dispatches, mut wage_accruals) = (Vec::new(), Vec::new());
    let mut funded = close_funded_production(
        MaterialContext {
            catalog,
            state: &mut state,
        },
        opening,
        &mut costs,
        &mut money_transfers,
        &mut wage_accruals,
        inputs,
        orders,
    )?;
    take_up_grounds(catalog, &mut state, inputs.grounds)?;
    let (mut outbound, procurement) = dispatch_and_replenish(
        MaterialContext {
            catalog,
            state: &mut state,
        },
        &mut dispatches,
        &mut funded.household_demand,
        &mut money_transfers,
        (&mut costs, &mut funded.markets, &funded.bills),
        AidResolve {
            inputs: inputs.aid,
            services: (&funded.services.household, funded.places.0.as_ref()),
            receipts: &mut aid_receipts,
            agency: funded.agency.as_ref(),
        },
        inputs.limits,
    )?;
    // The period's markets are over: what a unit really sold for is what a business reckons its next machine at.
    costs.sold_for = funded.markets.sold_for()?;
    if let Some(sale) = funded.household_sale.take() {
        let mut fulfillments = sale.fulfillments;
        fulfillments.append(&mut outbound.local_fulfillments);
        outbound.local_fulfillments = fulfillments;
        outbound.handling.extend(sale.handling);
    }
    let handling = handling_bills(
        catalog,
        &state,
        Wanted {
            demand: &funded.household_demand,
            markets: &funded.markets,
            services: &funded.services.markets,
            procurement: &procurement,
        },
        &dispatches,
        &outbound,
    )?;
    let grown =
        crate::orders::share_harvests(catalog, &mut state, orders, &funded.services.household)?;
    funded.orders.extend(grown);
    let (households, collections) = close_household_finance(
        MaterialContext {
            catalog,
            state: &mut state,
        },
        &mut costs,
        &funded.services,
        &mut wage_accruals,
        &mut funded.finance,
        &mut money_transfers,
        HouseholdSupportInputs {
            collections: inputs.collections,
            aid: &aid_receipts,
            agency: funded.agency.take(),
            handling: &handling,
            kept_at: inputs.kept_at,
            grant_opening: inputs.grant_opening,
            homes: funded.places.0.as_ref(),
        },
    )?;
    Ok(SupportClose {
        state,
        costs,
        aid_receipts,
        money_transfers,
        dispatches,
        wage_accruals,
        funded,
        outbound,
        procurement,
        households,
        collections,
        due: close.due,
    })
}

/// Close authenticated aid and voluntary collection under one detached period.
/// # Errors
/// Refuses changed authority, protected reproduction, or invalid actual evidence.
pub fn close_material_period_with_support(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    aid_inputs: &[AidResolveInput],
    collection_inputs: &[CollectionResolveInput],
    agency_inputs: &[AgencyAttendanceInput],
) -> Result<ClosedMaterialPeriod, MaterialCircuitError> {
    close_material_period_with_portfolios(
        catalog,
        opening,
        aid_inputs,
        collection_inputs,
        agency_inputs,
        None,
        &[],
    )
}

/// Close using the prior authenticated company evidence and finite-kernel outcomes.
/// # Errors
/// Refuses incomplete, duplicated, stale or ineligible company choices.
pub fn close_material_period_with_portfolios(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    aid_inputs: &[AidResolveInput],
    collection_inputs: &[CollectionResolveInput],
    agency_inputs: &[AgencyAttendanceInput],
    previous: Option<&CompanyPortfolioRegister>,
    selections: &[CompanyPortfolioSelection],
) -> Result<ClosedMaterialPeriod, MaterialCircuitError> {
    close_material_period_with_inputs(
        catalog,
        opening,
        &PeriodCloseInputs {
            aid: aid_inputs,
            collections: collection_inputs,
            agency: agency_inputs,
            previous,
            selections,
            ..PeriodCloseInputs::none()
        },
    )
}

/// `close_material_period` for a catalog whose rules remember workplaces: the stop rule's memory is given, and
/// `staff_in_places` returns it as it stands after the close. With `WorkplaceStanding::opening()` every
/// workplace is free, as at the opening.
///
/// # Errors
/// As `close_material_period`.
pub fn close_material_period_with_standing(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    standing: &WorkplaceStanding,
) -> Result<ClosedMaterialPeriod, MaterialCircuitError> {
    close_material_period_with_inputs(
        catalog,
        opening,
        &PeriodCloseInputs {
            standing: Some(standing),
            ..PeriodCloseInputs::none()
        },
    )
}

/// The close with the orders of the period (ADR323). `standing` is `Some` exactly when the catalog asks for the stop
/// rule. With `PeriodOrders::none(opening.period)` it is the matching older entry, byte for byte.
///
/// # Errors
/// `Order(..)` for an order the opening refuses (`orders::validate`), else as `close_material_period`.
pub fn close_material_period_with_orders(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    standing: Option<&WorkplaceStanding>,
    orders: &PeriodOrders,
) -> Result<ClosedMaterialPeriod, OrderedCloseError> {
    close_material_period_with_ordered_inputs(
        catalog,
        opening,
        &PeriodCloseInputs {
            standing,
            ..PeriodCloseInputs::none()
        },
        orders,
    )
}

/// What a close is given beside the catalog and the opening state, when one period has all of it: the
/// support inputs, the companies' portfolio evidence and choices, and the stop rule's memory (PER-371).
#[derive(Clone, Copy, Debug)]
pub struct PeriodCloseInputs<'a> {
    /// The authenticated household gifts of the previous period.
    pub aid: &'a [AidResolveInput],
    /// The voluntary collections of the previous period.
    pub collections: &'a [CollectionResolveInput],
    /// The agency attendance of the period.
    pub agency: &'a [AgencyAttendanceInput],
    /// The companies' evidence of the previous period; `None` at the first period.
    pub previous: Option<&'a CompanyPortfolioRegister>,
    /// Each company's choice among its portfolios.
    pub selections: &'a [CompanyPortfolioSelection],
    /// The homes of a place and their landlords as the period opens (ADR430); the close collects the rent.
    pub homes: Option<&'a HomesBook>,
    /// The street economy of a place, with what its people lack and spend (ADR490) and who goes to jail (ADR493).
    pub street: Option<&'a StreetBook>,
    /// What the stop rule remembered before this close: `Some` exactly when the catalog asks for the rule.
    pub standing: Option<&'a WorkplaceStanding>,
    /// The food aid the rule decided for the period (ADR404).
    pub food_aid: &'a [FoodAidClaim],
    /// The grant origins and resident cohorts admitted with this campaign, if its policy uses them.
    pub grant_opening: Option<&'a GrantOpening>,
    /// Whom the preference takes from and pays this period (ADR480).
    pub preference: &'a [PreferenceClaim],
    /// What a set-aside takes out of a workplace's grant this period, and whom it pays (ADR484).
    pub set_aside: Option<&'a SetAsideClaim>,
    /// The shared corridors that carry less than their installed supply this period, each with its grams.
    pub limits: &'a [SharedCapacitySupply],
    /// The ground each process works from the next period on (ADR440); `None` leaves the opening's.
    pub grounds: Option<&'a [ProcessGround]>,
    /// The places whose workplaces pay no owner elsewhere this period: the part of such an owner goes to the
    /// households that work there.
    pub kept_at: &'a [EconomicLocation],
    /// Whether the opening is a state that [`crate::admit_material_circuit_state`] or
    /// [`crate::decode_material_circuit_state`] answered under this catalog. The close takes such an opening as it
    /// stands, and admits any other first.
    pub opening_admitted: bool,
    /// Whether the closer goes on writing the state that this close leaves, and then has
    /// [`crate::admit_in_place`] check it. The close then puts its rows in order and leaves the check to that.
    pub admitted_after: bool,
}

impl PeriodCloseInputs<'_> {
    /// No support input, no company evidence or choice, and no memory: the inputs of `close_material_period`.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            aid: &[],
            collections: &[],
            agency: &[],
            previous: None,
            selections: &[],
            homes: None,
            street: None,
            standing: None,
            food_aid: &[],
            grant_opening: None,
            preference: &[],
            set_aside: None,
            limits: &[],
            grounds: None,
            kept_at: &[],
            opening_admitted: false,
            admitted_after: false,
        }
    }
}

impl<'a> PeriodCloseInputs<'a> {
    /// What the public programs are asked to pay this period.
    const fn claims(&self) -> ProgramClaims<'a> {
        ProgramClaims {
            food_aid: self.food_aid,
            preference: self.preference,
            set_aside: self.set_aside,
        }
    }
}
/// The close with support, company portfolios and the stop rule's memory together (PER-371): the one entry
/// for a world that has all three. With `standing: None` it is `close_material_period_with_portfolios`, byte
/// for byte; with no support and no company input and `Some(standing)` it is
/// `close_material_period_with_standing`.
///
/// `close_material_period_with_portfolios` refuses the stop rule only because it has no memory to give it;
/// this entry gives one, so it refuses only a catalog that asks for the rule with `standing: None`.
///
/// # Errors
/// `MarketClearingInvariant` when the catalog asks for the stop rule and no standing is given, else as
/// `close_material_period_with_portfolios`.
pub fn close_material_period_with_inputs(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    inputs: &PeriodCloseInputs<'_>,
) -> Result<ClosedMaterialPeriod, MaterialCircuitError> {
    if inputs.standing.is_none() && asks_for(catalog, AdjustmentRule::StopWithoutPay) {
        return Err(MaterialCircuitError::MarketClearingInvariant);
    }
    close_with_rules(catalog, opening, inputs, None)
}

/// `close_material_period_with_inputs` with the orders of the period (ADR323): the close a tick makes when its
/// period has orders. With `PeriodOrders::none(opening.period)` it is that entry, byte for byte.
///
/// # Errors
/// `Order(..)` for an order the opening refuses (`orders::validate`), else as `close_material_period_with_inputs`.
pub fn close_material_period_with_ordered_inputs(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    inputs: &PeriodCloseInputs<'_>,
    orders: &PeriodOrders,
) -> Result<ClosedMaterialPeriod, OrderedCloseError> {
    if inputs.standing.is_none() && asks_for(catalog, AdjustmentRule::StopWithoutPay) {
        return Err(MaterialCircuitError::MarketClearingInvariant.into());
    }
    crate::orders::validate(catalog, opening, orders)?;
    let mut closed = close_with_rules(catalog, opening, inputs, Some(orders))?;
    closed.orders = (!orders.is_empty()).then(|| orders.clone());
    Ok(closed)
}

/// The close, whatever the entry: the rules' memory, when the entry has one, rides on the closed period.
#[allow(
    clippy::too_many_lines,
    reason = "one transition record is assembled from every receipt family"
)]
fn close_with_rules(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    inputs: &PeriodCloseInputs<'_>,
    orders: Option<&PeriodOrders>,
) -> Result<ClosedMaterialPeriod, MaterialCircuitError> {
    let jailed = inputs.street.map_or(&[][..], |street| &street.jailed);
    let mut portfolios =
        CompanyInvestment::prepare(catalog, opening, inputs.previous, inputs.selections)?;
    let mut close = close_support_parts(catalog, opening, inputs, &mut portfolios, orders)?;
    let next_period = following_period(&close.state)?;
    let shut = crate::recurring::closed_ways::read(catalog, &close.state, inputs.limits);
    crate::share_market::close(catalog, &mut close.state, &close.costs, inputs.limits)?;
    let invested = crate::equipment::invest(
        catalog,
        &mut close.state,
        &close.costs,
        &mut close.money_transfers,
        &portfolios,
        &shut,
    )?;
    close.funded.services.plan(
        catalog,
        &mut close.state,
        &close.funded.markets,
        next_period,
    )?;
    let plans = next_plans(
        MaterialContext {
            catalog,
            state: &mut close.state,
        },
        &close.dispatches,
        &close.outbound,
        ClosedWork {
            orders: &close.funded.orders,
            maintenance: close.funded.production.maintenance.as_ref(),
            performance: &close.funded.services.performance,
        },
        next_period,
        Wanted {
            demand: &close.funded.household_demand,
            markets: &close.funded.markets,
            services: &close.funded.services.markets,
            procurement: &close.procurement,
        },
        &close.costs,
    )?;
    let settled = finish_close_accounting(
        catalog,
        opening,
        &mut close.state,
        close.costs,
        &mut close.aid_receipts,
        &mut close.outbound,
        &mut close.dispatches,
    )?;
    let (household_lifecycle, jail) =
        crate::household_lifecycle::close(catalog, &mut close.state, jailed)?;
    let tiers = close.funded.services.tier_receipts(close.state.period)?;
    let opened_custom = close.funded.services.custom().clone();
    let mut bound = plans.bound;
    // In the order they acted: the prices that rested (services, then goods), the goods offers, then the bound.
    let mut adjustments: Vec<AdjustmentReceipt> = close
        .funded
        .services
        .rests
        .iter()
        .chain(&plans.rests)
        .copied()
        .map(AdjustmentReceipt::RestingPrice)
        .collect();
    adjustments.extend(
        plans
            .offers
            .iter()
            .copied()
            .map(AdjustmentReceipt::GoodsOffer),
    );
    if let Some(bound) = &bound {
        adjustments.extend(
            bound
                .rows
                .iter()
                .cloned()
                .map(AdjustmentReceipt::HiringBound),
        );
    }
    // The advances makers paid back on equipment withdrawn or lost, after the rules' own rows.
    adjustments.extend(
        crate::equipment::advance::returned(opening, &close.money_transfers)?
            .into_iter()
            .map(AdjustmentReceipt::AdvanceReturn),
    );
    // What buyers funded of equipment paid at delivery, in the order of the orders.
    adjustments.extend(
        close
            .outbound
            .delivery_payments
            .iter()
            .copied()
            .map(AdjustmentReceipt::DeliveryPayment),
    );
    // What restocking decided beyond the rows' stored figures, in the order of the rows.
    adjustments.extend(
        close
            .outbound
            .restock_sizings
            .iter()
            .copied()
            .map(AdjustmentReceipt::RestockSizing),
    );
    // What the open and restocking did to bills between businesses, in that order (PER-393).
    adjustments.extend(
        close
            .funded
            .bills
            .iter()
            .chain(&close.outbound.bills)
            .copied()
            .map(AdjustmentReceipt::Bill),
    );
    // What the opening did to the public debt books, in account order (ADR362).
    adjustments.extend(
        close
            .funded
            .finance
            .debt
            .iter()
            .copied()
            .map(AdjustmentReceipt::PublicDebt),
    );
    // What each business did with its money, in the order of the equipment policies (ADR463).
    adjustments.extend(invested.uses.into_iter().map(AdjustmentReceipt::MoneyUse));
    // Who went to jail and who came home, in the order of the household accounts (ADR493).
    adjustments.extend(jail.into_iter().map(AdjustmentReceipt::Jail));
    // What workplaces made without, by workplace.
    adjustments.extend(
        close
            .funded
            .production
            .missing
            .into_iter()
            .map(AdjustmentReceipt::WentWithout),
    );
    let mut transition = MaterialCircuitTransition {
        household_lifecycle,
        resident_workforce_attrition: Vec::new(),
        agency_attendance: close.households.agency.into_iter().collect(),
        collections: close.collections,
        aid: close.aid_receipts,
        aid_contributions: settled.aid_contributions,
        household_time: close.households.time,
        installation: close.funded.production.installation,
        installation_decisions: close.funded.production.installation_decisions,
        company_basis: settled.company_basis,
        equipment_wear: settled.equipment_wear,
        investment: invested.receipts,
        public_budgets: close.funded.finance.public_budgets,
        public_programs: close.funded.finance.programs,
        preference_takings: close.funded.finance.preference,
        taxes: close.funded.finance.taxes,
        distributions: close.funded.finance.distributions,
        company_distributions: close.funded.finance.company_distributions,
        contributions: close.funded.finance.contributions,
        staffing_members: vec![],
        member_labor_use: close.households.member_labor_use,
        service_performance: close.funded.services.performance,
        household_services: close.funded.services.household,
        service_markets: close.funded.services.markets,
        service_outputs: close.funded.services.outputs,
        income: settled.income,
        state: close.state,
        household_demand: close.funded.household_demand,
        household_consumption: close.households.consumption,
        procurement: close.procurement,
        production_plans: plans.production,
        prices: plans.prices,
        money_transfers: close.money_transfers,
        wage_accruals: close.wage_accruals,
        labor_use: close.households.labor_use,
        production: close.funded.production.production,
        dispatches: close.dispatches,
        losses: close.due.losses,
        arrivals: close.due.arrivals,
        deliveries: close.due.deliveries,
        realizations: close.due.realizations,
        handling: close.outbound.handling,
        local_fulfillments: close.outbound.local_fulfillments,
        local_transfers: close.outbound.local_transfers,
        maintenance: close.funded.production.maintenance,
        market_clearings: close.funded.markets.into_receipts(),
        household_wants: tiers.0,
        household_tiers: tiers.1,
        adjustments,
        orders: close.funded.orders,
    };
    let mut kept = inputs.standing.cloned();
    if asks_for(catalog, AdjustmentRule::OwnerRestart { outlay_periods: 1 }) {
        // The restart needs the bound and the stop rule's memory: admission and the entries see to both.
        let (Some(held), Some(bound)) = (kept.as_mut(), bound.as_mut()) else {
            return Err(MaterialCircuitError::MarketClearingInvariant);
        };
        crate::adjustment::restart_stopped(
            catalog,
            &mut transition,
            held,
            bound,
            (next_period, &opened_custom),
        )?;
    }
    Ok(ClosedMaterialPeriod {
        next_period,
        admitted_after: inputs.admitted_after,
        hiring_bound: bound,
        standing: kept,
        orders: None,
        homes: close.funded.places.0,
        street: close.funded.places.1,
        transition,
    })
}

pub(crate) fn following_period(state: &MaterialCircuitState) -> Result<u64, MaterialCircuitError> {
    state
        .period
        .checked_add(1)
        .ok_or(MaterialCircuitError::Arithmetic)
}

pub(crate) struct FinalAccountingReceipts {
    company_basis: Vec<CompanyBasisMovement>,
    equipment_wear: Vec<EquipmentWearReceipt>,
    income: Vec<IncomeReceipt>,
    aid_contributions: Vec<HouseholdContributionUse>,
}

pub(crate) fn finish_close_accounting(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    state: &mut MaterialCircuitState,
    mut costs: CostClose,
    aid_receipts: &mut [AidReceipt],
    outbound: &mut OutboundReceipts,
    dispatches: &mut [RoutedDispatchReceipt],
) -> Result<FinalAccountingReceipts, MaterialCircuitError> {
    crate::recurring::firms::retire_resolved_purchases(state)?;
    canonicalize_outbound_receipts(outbound, dispatches);
    crate::payments::conserved(opening, state)?;
    let company_basis = costs.take_company_basis();
    let mut equipment_wear = std::mem::take(&mut costs.wear_receipts);
    equipment_wear.sort_by_key(|r| (r.process_id, r.cohort_id));
    aid_receipts.sort_by_key(|r| (r.commitment_id, r.outcome as u8));
    crate::aid::validate_receipts(catalog, state, aid_receipts)?;
    let income = costs.finish(catalog, state)?;
    let aid_contributions = crate::aid::contribution_uses(catalog, state, aid_receipts)?;
    Ok(FinalAccountingReceipts {
        company_basis,
        equipment_wear,
        income,
        aid_contributions,
    })
}

pub(crate) fn record_lost_aid(
    state: &MaterialCircuitState,
    mandate: &AidMandate,
    lot: &AidFreightLot,
    lost_quantity: u64,
    lost_cost: Currency,
    receipts: &mut Vec<AidReceipt>,
) {
    let mut receipt = crate::aid::receipt(
        mandate,
        lot.commitment_id,
        state.period,
        AidOutcome::Lost,
        crate::aid::AidFlow {
            quantity: lost_quantity,
            carrying: lost_cost,
            cash: Currency::from_micro_units(0),
            hours: 0,
        },
    );
    receipt.dispatch_period = lot.dispatch_period;
    receipts.push(receipt);
}

pub(crate) fn close_due_aid(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    receipts: &mut Vec<AidReceipt>,
) -> Result<(), MaterialCircuitError> {
    let opening = match &mut state.accounting {
        CircuitAccounting::PhysicalControl => return Ok(()),
        CircuitAccounting::Monetary(economy) => std::mem::take(&mut economy.aid.freight),
    };
    let mandates = &catalog.aid_mandates;
    let mut remaining = Vec::new();
    for mut lot in opening {
        if lot.stage_arrival_period != state.period {
            remaining.push(lot);
            continue;
        }
        let mandate = mandates
            .binary_search_by_key(&lot.mandate_id, |m| m.id)
            .ok()
            .map(|i| &mandates[i])
            .ok_or(MaterialCircuitError::AidAuthority)?;
        let FreightStep {
            lost,
            retained,
            next_leg: next,
            ..
        } = freight_step(catalog, lot.route_id, lot.current_stage_index, lot.quantity)?;
        let (lost_cost, retained_cost) = costs.aid_freight(&lot, lost, next.is_none())?;
        if lost > 0 {
            record_lost_aid(state, mandate, &lot, lost, lost_cost, receipts);
        }
        if let Some((stage, travel)) = next.filter(|_| retained > 0) {
            lot.current_stage_index = stage;
            lot.stage_arrival_period = state
                .period
                .checked_add(u64::from(travel))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            lot.quantity = retained;
            remaining.push(lot);
            continue;
        }
        if retained > 0 {
            let cash = Currency::from_micro_units(0);
            crate::aid::grant_household_stock(state, mandate, retained)?;
            costs.grant_aid(mandate, retained_cost)?;
            let mut receipt = crate::aid::receipt(
                mandate,
                lot.commitment_id,
                state.period,
                AidOutcome::Granted,
                crate::aid::AidFlow {
                    quantity: retained,
                    carrying: retained_cost,
                    cash,
                    hours: 0,
                },
            );
            receipt.dispatch_period = lot.dispatch_period;
            receipts.push(receipt);
        }
    }
    if let CircuitAccounting::Monetary(economy) = &mut state.accounting {
        economy.aid.freight = remaining;
    }
    Ok(())
}

pub(crate) struct CloseOpening {
    state: MaterialCircuitState,
    costs: CostClose,
    aid_receipts: Vec<AidReceipt>,
    money_transfers: Vec<MoneyTransferReceipt>,
    due: DueFreightReceipts,
}

pub(crate) fn begin_close(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    admitted: bool,
) -> Result<CloseOpening, MaterialCircuitError> {
    let mut state = if admitted {
        debug_assert_eq!(
            canonical_state(catalog, opening).as_ref(),
            Ok(opening),
            "an opening given as admitted is what its admission answers"
        );
        opening.clone()
    } else {
        canonical_state(catalog, opening)?
    };
    let mut costs = CostClose::new(&state, catalog);
    let mut aid_receipts = Vec::new();
    let money_transfers = Vec::new();
    close_due_aid(catalog, &mut state, &mut costs, &mut aid_receipts)?;
    let due = close_due_freight(catalog, &mut state, &mut costs)?;
    Ok(CloseOpening {
        state,
        costs,
        aid_receipts,
        money_transfers,
        due,
    })
}

#[cfg(test)]
mod tests {
    use super::super::outbound::ensure_resource_group_count;
    use super::check_order_principal_limits;
    use crate::{
        MaterialCircuitError, MAX_FREIGHT_RESOURCE_REQUESTS, MAX_MATERIAL_CIRCUIT_ROWS,
        MAX_SERVICE_RECEIPTS_PER_PERIOD,
    };

    #[test]
    fn a_period_may_hold_the_service_orders_of_several_sellers_a_household() {
        assert_eq!(check_order_principal_limits(0, 0, 131_073), Ok(()));
        assert_eq!(check_order_principal_limits(0, 0, 262_144), Ok(()));
        assert_eq!(
            check_order_principal_limits(0, 0, 262_145),
            Err(MaterialCircuitError::RowLimit)
        );
        assert_eq!(
            MAX_SERVICE_RECEIPTS_PER_PERIOD,
            6 * MAX_MATERIAL_CIRCUIT_ROWS
        );
    }

    #[test]
    fn resource_group_ceiling_accepts_maximum_and_refuses_plus_one() {
        assert_eq!(
            ensure_resource_group_count(MAX_FREIGHT_RESOURCE_REQUESTS),
            Ok(())
        );
        assert_eq!(
            ensure_resource_group_count(MAX_FREIGHT_RESOURCE_REQUESTS + 1),
            Err(MaterialCircuitError::RowLimit)
        );
    }
}
