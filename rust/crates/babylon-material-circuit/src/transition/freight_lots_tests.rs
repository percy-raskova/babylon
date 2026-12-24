//! Freight lots have a bound of their own: a calm national close holds more lots than the general
//! row bound allows.

use super::state;
use crate::aid;
use crate::{
    CapacityReservations, CapacitySupply, CircuitAccounting, CommodityDefinition, CommodityKind,
    CorridorCapacity, CorridorId, FreightLotId, GoodId, InventoryRow, LogisticsNodeId,
    MaterialCatalog, MaterialCatalogDefinition, MaterialCircuitError, MaterialCircuitState,
    OrderAccessMode, OrderId, OrderRow, RouteId, RouteStage, RouteStageCapacity, RoutedFreightLot,
    SiteId, SiteLogisticsNode, SupplierRoute, SupplierTransport, UnitId, MAX_FREIGHT_LOTS,
    MAX_MATERIAL_CIRCUIT_ROWS,
};

const SUPPLIER: [u8; 32] = [1; 32];
const BUYER: [u8; 32] = [2; 32];
const GOODS: [u8; 32] = [3; 32];
const UNIT: [u8; 32] = [4; 32];
const ROUTE: [u8; 32] = [9; 32];
const CORRIDOR: [u8; 32] = [8; 32];

fn order_id(index: usize) -> OrderId {
    let mut bytes = [0; 32];
    bytes[..8].copy_from_slice(
        &u64::try_from(index)
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    OrderId::from_bytes(bytes)
}

fn catalog() -> MaterialCatalog {
    MaterialCatalog::try_new(MaterialCatalogDefinition {
        market_clearing: None,
        capacity_policy: CapacitySupply::FiniteSchedule,
        merchants: vec![],
        handling_coefficients: vec![],
        company_portfolios: None,
        company_payouts: vec![],
        maintenance_binding: None,
        commodities: vec![CommodityDefinition {
            good_id: GoodId::from_bytes(GOODS),
            unit_id: UnitId::from_bytes(UNIT),
            kind: CommodityKind::Storable { grams_per_unit: 1 },
        }],
        site_logistics_nodes: vec![
            SiteLogisticsNode {
                site_id: SiteId::from_bytes(SUPPLIER),
                node_id: LogisticsNodeId::from_bytes([6; 32]),
            },
            SiteLogisticsNode {
                site_id: SiteId::from_bytes(BUYER),
                node_id: LogisticsNodeId::from_bytes([7; 32]),
            },
        ],
        process_outputs: Vec::new(),
        input_coefficients: Vec::new(),
        storing_shares: vec![],
        labor_coefficients: Vec::new(),
        supplier_routes: vec![SupplierRoute {
            transport_kind: SupplierTransport::Staged,
            buyer_site_id: SiteId::from_bytes(BUYER),
            supplier_site_id: SiteId::from_bytes(SUPPLIER),
            good_id: GoodId::from_bytes(GOODS),
            unit_id: UnitId::from_bytes(UNIT),
            route_id: RouteId::from_bytes(ROUTE),
        }],
        route_stages: vec![RouteStage {
            route_id: RouteId::from_bytes(ROUTE),
            stage_index: 0,
            from_node_id: LogisticsNodeId::from_bytes([6; 32]),
            to_node_id: LogisticsNodeId::from_bytes([7; 32]),
            travel_periods: 1,
            loss_ppm: 0,
        }],
        aid_mandates: Vec::new(),
        household_time_policy: Vec::new(),
        service_inputs: Vec::new(),
        household_needs: Vec::new(),
    })
    .expect("the authored fixture catalog is valid")
}

/// A physical state at period 1 with `lots` freight lots, each of its own one-unit order.
fn state_with_lots(lots: usize) -> MaterialCircuitState {
    let order = |index: usize| OrderRow {
        order_id: order_id(index),
        access_mode: OrderAccessMode::CommoditySale,
        buyer_site_id: SiteId::from_bytes(BUYER),
        supplier_site_id: SiteId::from_bytes(SUPPLIER),
        good_id: GoodId::from_bytes(GOODS),
        unit_id: UnitId::from_bytes(UNIT),
        ordered: 1,
        shipped: 1,
        lost: 0,
        delivered: 0,
        realized: 0,
    };
    let lot = |index: usize| RoutedFreightLot {
        lot_id: state::freight_lot_id(order_id(index), 0),
        order_id: order_id(index),
        route_id: RouteId::from_bytes(ROUTE),
        dispatch_period: 0,
        current_stage_index: 0,
        stage_arrival_period: 1,
        source_site_id: SiteId::from_bytes(SUPPLIER),
        destination_site_id: SiteId::from_bytes(BUYER),
        good_id: GoodId::from_bytes(GOODS),
        unit_id: UnitId::from_bytes(UNIT),
        quantity: 1,
    };
    MaterialCircuitState {
        capacity_reservations: CapacityReservations::default(),
        period: 1,
        final_demand_principals: vec![],
        final_demand_orders: vec![],
        accounting: CircuitAccounting::PhysicalControl,
        maintenance_service: None,
        service_connections: vec![],
        service_orders: vec![],
        route_stage_capacities: vec![RouteStageCapacity {
            route_id: RouteId::from_bytes(ROUTE),
            stage_index: 0,
            corridor_id: CorridorId::from_bytes(CORRIDOR),
        }],
        inventory: vec![InventoryRow {
            site_id: SiteId::from_bytes(BUYER),
            good_id: GoodId::from_bytes(GOODS),
            unit_id: UnitId::from_bytes(UNIT),
            quantity: 0,
        }],
        orders: (0..lots).map(order).collect(),
        freight: (0..lots).map(lot).collect(),
        corridor_capacities: vec![CorridorCapacity {
            corridor_id: CorridorId::from_bytes(CORRIDOR),
            period: 1,
            available_grams: 4,
        }],
        capacities: Vec::new(),
        labor: Vec::new(),
        production_commitments: Vec::new(),
    }
}

#[test]
fn lots_past_the_general_bound_are_admitted_and_roundtrip() {
    let catalog = catalog();
    let state = state_with_lots(MAX_MATERIAL_CIRCUIT_ROWS + 2);
    let canonical =
        state::canonical_state(&catalog, &state).expect("the lots stay within their own bound");
    assert_eq!(canonical.freight.len(), MAX_MATERIAL_CIRCUIT_ROWS + 2);
    assert_eq!(state::validate_unique_rows(&canonical), Ok(()));
    let bytes = crate::encode_material_circuit_state(&catalog, &canonical)
        .expect("the canonical state encodes");
    let restored =
        crate::decode_material_circuit_state(&catalog, &bytes).expect("the canonical bytes decode");
    assert_eq!(restored, canonical);
    assert_eq!(
        crate::encode_material_circuit_state(&catalog, &restored).expect("the state encodes"),
        bytes
    );
}

#[test]
fn one_lot_past_their_own_bound_is_refused_at_admission_and_at_decode() {
    let catalog = catalog();
    let state = state_with_lots(MAX_FREIGHT_LOTS + 1);
    assert_eq!(
        state::check_row_limits(&catalog, &state),
        Err(MaterialCircuitError::RowLimit)
    );
    assert_eq!(
        state::canonical_state(&catalog, &state).map(|_| ()),
        Err(MaterialCircuitError::RowLimit)
    );
    let full = state_with_lots(MAX_FREIGHT_LOTS);
    assert_eq!(state::check_row_limits(&catalog, &full), Ok(()));
}

#[test]
fn two_lots_of_one_order_and_dispatch_period_are_still_a_duplicate() {
    let catalog = catalog();
    let mut state = state_with_lots(MAX_MATERIAL_CIRCUIT_ROWS + 2);
    let mut twin = state.freight[0].clone();
    twin.lot_id = FreightLotId::from_bytes([0xff; 32]);
    state.freight.push(twin);
    state.orders[0].shipped = 2;
    state.orders[0].ordered = 2;
    assert_eq!(
        state::canonical_state(&catalog, &state).map(|_| ()),
        Err(MaterialCircuitError::DuplicateRow)
    );
}

#[test]
fn the_aid_book_keeps_the_general_bound_and_shares_the_lots_bound() {
    assert_eq!(
        aid::check_freight_lots(MAX_MATERIAL_CIRCUIT_ROWS, 1_000),
        Ok(())
    );
    assert_eq!(
        aid::check_freight_lots(MAX_MATERIAL_CIRCUIT_ROWS + 1, 0),
        Err(MaterialCircuitError::RowLimit)
    );
    assert_eq!(aid::check_freight_lots(10, MAX_FREIGHT_LOTS - 10), Ok(()));
    assert_eq!(
        aid::check_freight_lots(11, MAX_FREIGHT_LOTS - 10),
        Err(MaterialCircuitError::RowLimit)
    );
}
