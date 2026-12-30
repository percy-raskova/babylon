use babylon_material_circuit::CapacityReservations;
use babylon_material_circuit::CapacitySupply;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::FreightLotId;
use babylon_material_circuit::MaterialCatalogDefinition;
use babylon_material_circuit::{
    CapacityRow, CommodityDefinition, CorridorCapacity, CorridorId, GoodId, InputOutputCoefficient,
    InventoryRow, LaborCapacityRow, LaborCoefficient, LogisticsNodeId, MaterialCatalog,
    MaterialCircuitState, OrderAccessMode, OrderId, OrderRow, ProcessId, ProcessOutput, RouteId,
    RouteStage, RouteStageCapacity, SiteId, SiteLogisticsNode, SupplierRoute, SupplierTransport,
    UnitId, MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES, MAX_ROUTE_STAGES_PER_ROUTE,
};

fn site(byte: u8) -> SiteId {
    SiteId::from_bytes([byte; 32])
}

fn good(byte: u8) -> GoodId {
    GoodId::from_bytes([byte; 32])
}

fn unit(byte: u8) -> UnitId {
    UnitId::from_bytes([byte; 32])
}

fn order(byte: u8) -> OrderId {
    OrderId::from_bytes([byte; 32])
}

fn node(byte: u8) -> LogisticsNodeId {
    LogisticsNodeId::from_bytes([byte; 32])
}

fn corridor(byte: u8) -> CorridorId {
    CorridorId::from_bytes([byte; 32])
}

fn route(byte: u8) -> RouteId {
    RouteId::from_bytes([byte; 32])
}

fn process(byte: u8) -> ProcessId {
    ProcessId::from_bytes([byte; 32])
}

const SUPPLIER: u8 = 1;
const BUYER: u8 = 2;
const GOODS: u8 = 3;
const GOODS_UNIT: u8 = 4;
const ORDER: u8 = 5;
const SUPPLIER_NODE: u8 = 6;
const BUYER_NODE: u8 = 7;
const CORRIDOR: u8 = 8;
const ROUTE: u8 = 9;

fn base_state() -> (MaterialCatalog, MaterialCircuitState) {
    {
        let state = MaterialCircuitState {
            capacity_reservations: CapacityReservations::default(),
            period: 1,
            final_demand_principals: vec![],
            final_demand_orders: vec![],
            accounting: CircuitAccounting::PhysicalControl,
            maintenance_service: None,
            service_connections: vec![],
            service_orders: vec![],
            route_stage_capacities: vec![RouteStageCapacity {
                route_id: route(ROUTE),
                stage_index: 0,
                corridor_id: corridor(CORRIDOR),
            }],
            inventory: vec![
                InventoryRow {
                    site_id: site(SUPPLIER),
                    good_id: good(GOODS),
                    unit_id: unit(GOODS_UNIT),
                    quantity: 10,
                },
                InventoryRow {
                    site_id: site(BUYER),
                    good_id: good(GOODS),
                    unit_id: unit(GOODS_UNIT),
                    quantity: 0,
                },
            ],
            orders: vec![OrderRow {
                order_id: order(ORDER),
                access_mode: OrderAccessMode::CommoditySale,
                buyer_site_id: site(BUYER),
                supplier_site_id: site(SUPPLIER),
                good_id: good(GOODS),
                unit_id: unit(GOODS_UNIT),
                ordered: 6,
                shipped: 0,
                lost: 0,
                delivered: 0,
                realized: 0,
            }],
            freight: Vec::new(),
            corridor_capacities: vec![CorridorCapacity {
                corridor_id: corridor(CORRIDOR),
                period: 1,
                available_grams: 4,
            }],
            capacities: Vec::new(),
            labor: Vec::new(),
            production_commitments: Vec::new(),
        };
        (base_catalog(), state)
    }
}

fn base_catalog() -> MaterialCatalog {
    MaterialCatalog::try_new(MaterialCatalogDefinition {
        market_clearing: None,
        capacity_policy: CapacitySupply::FiniteSchedule,
        merchants: vec![],
        handling_coefficients: vec![],
        company_portfolios: None,
        company_payouts: vec![],
        maintenance_binding: None,
        commodities: vec![CommodityDefinition {
            good_id: good(GOODS),
            unit_id: unit(GOODS_UNIT),
            kind: babylon_material_circuit::CommodityKind::Storable { grams_per_unit: 1 },
        }],
        site_logistics_nodes: vec![
            SiteLogisticsNode {
                site_id: site(SUPPLIER),
                node_id: node(SUPPLIER_NODE),
            },
            SiteLogisticsNode {
                site_id: site(BUYER),
                node_id: node(BUYER_NODE),
            },
        ],
        process_outputs: Vec::new(),
        input_coefficients: Vec::new(),
        trades: vec![],
        labor_coefficients: Vec::new(),
        supplier_routes: vec![SupplierRoute {
            transport_kind: SupplierTransport::Staged,
            buyer_site_id: site(BUYER),
            supplier_site_id: site(SUPPLIER),
            good_id: good(GOODS),
            unit_id: unit(GOODS_UNIT),
            route_id: route(ROUTE),
        }],
        route_stages: vec![RouteStage {
            route_id: route(ROUTE),
            stage_index: 0,
            from_node_id: node(SUPPLIER_NODE),
            to_node_id: node(BUYER_NODE),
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

fn inventory_quantity(state: &MaterialCircuitState, site_id: SiteId) -> u64 {
    state
        .inventory
        .iter()
        .find(|row| row.site_id == site_id && row.good_id == good(GOODS))
        .map_or(0, |row| row.quantity)
}

#[test]
fn shared_access_point_preserves_distinct_buyers_and_one_freight_budget() {
    let (catalog, mut state) = two_route_state();
    let mut catalog = catalog.into_definition();
    catalog.site_logistics_nodes[2].node_id = node(BUYER_NODE);
    catalog.supplier_routes[1].route_id = route(ROUTE);
    catalog.route_stages.truncate(1);
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    state.route_stage_capacities.truncate(1);
    state.corridor_capacities.truncate(1);
    state.corridor_capacities[0].available_grams = 10;
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("distinct buyers may share their captured logistics access point");
    let opening = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("the canonical material bytes decode");
    let dispatched = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period");
    assert_eq!(dispatched.state.freight.len(), 2);
    assert_eq!(
        dispatched
            .dispatches
            .iter()
            .map(|r| r.quantity)
            .sum::<u64>(),
        10
    );
    assert_eq!(inventory_quantity(&dispatched.state, site(SUPPLIER)), 2);
    assert_eq!(inventory_quantity(&dispatched.state, site(BUYER)), 0);
    assert_eq!(inventory_quantity(&dispatched.state, site(12)), 0);
    let arrived = babylon_material_circuit::advance_material_circuit(&catalog, &dispatched.state)
        .expect("the authored material state advances one period");
    assert_eq!(arrived.state.freight.len(), 0);
    assert_eq!(inventory_quantity(&arrived.state, site(SUPPLIER)), 2);
    assert_eq!(inventory_quantity(&arrived.state, site(BUYER)), 6);
    assert_eq!(inventory_quantity(&arrived.state, site(12)), 4);
    assert_eq!(opening.inventory, state.inventory);

    let mut duplicate_site = catalog.clone().into_definition();
    duplicate_site
        .site_logistics_nodes
        .push(duplicate_site.site_logistics_nodes[0].clone());
    assert_eq!(
        MaterialCatalog::try_new(duplicate_site),
        Err(babylon_material_circuit::MaterialCircuitError::DuplicateRow)
    );
    let mut wrong_endpoint = catalog.clone().into_definition();
    wrong_endpoint.site_logistics_nodes[2].node_id = node(99);
    assert_eq!(
        MaterialCatalog::try_new(wrong_endpoint),
        Err(babylon_material_circuit::MaterialCircuitError::RouteInvariant)
    );
}

fn two_leg_state(second_leg_capacity: u64) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = base_state();
    let mut catalog = catalog.into_definition();
    let middle = node(10);
    catalog.route_stages = vec![
        RouteStage {
            to_node_id: middle,
            loss_ppm: 250_000,
            ..catalog.route_stages[0].clone()
        },
        RouteStage {
            route_id: route(ROUTE),
            stage_index: 1,
            from_node_id: middle,
            to_node_id: node(BUYER_NODE),
            travel_periods: 1,
            loss_ppm: 0,
        },
    ];
    state.route_stage_capacities.push(RouteStageCapacity {
        route_id: route(ROUTE),
        stage_index: 1,
        corridor_id: corridor(11),
    });
    state.corridor_capacities = vec![
        CorridorCapacity {
            available_grams: 4,
            ..state.corridor_capacities[0].clone()
        },
        CorridorCapacity {
            corridor_id: corridor(11),
            period: 2,
            available_grams: second_leg_capacity,
        },
    ];
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    (catalog, state)
}

fn two_route_state() -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = base_state();
    let mut catalog = catalog.into_definition();
    let second_buyer = site(12);
    let second_node = node(13);
    let second_order = order(14);
    let second_route = route(15);
    state.inventory[0].quantity = 12;
    catalog.site_logistics_nodes.push(SiteLogisticsNode {
        site_id: second_buyer,
        node_id: second_node,
    });
    catalog.supplier_routes.push(SupplierRoute {
        transport_kind: SupplierTransport::Staged,
        buyer_site_id: second_buyer,
        supplier_site_id: site(SUPPLIER),
        good_id: good(GOODS),
        unit_id: unit(GOODS_UNIT),
        route_id: second_route,
    });
    state.route_stage_capacities.push(RouteStageCapacity {
        route_id: second_route,
        stage_index: 0,
        corridor_id: corridor(16),
    });
    catalog.route_stages.push(RouteStage {
        route_id: second_route,
        stage_index: 0,
        from_node_id: node(SUPPLIER_NODE),
        to_node_id: second_node,
        travel_periods: 1,
        loss_ppm: 0,
    });
    state.inventory.push(InventoryRow {
        site_id: second_buyer,
        good_id: good(GOODS),
        unit_id: unit(GOODS_UNIT),
        quantity: 0,
    });
    state.orders.push(OrderRow {
        order_id: second_order,
        access_mode: OrderAccessMode::CommoditySale,
        buyer_site_id: second_buyer,
        supplier_site_id: site(SUPPLIER),
        good_id: good(GOODS),
        unit_id: unit(GOODS_UNIT),
        ordered: 4,
        shipped: 0,
        lost: 0,
        delivered: 0,
        realized: 0,
    });
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: corridor(16),
        period: 1,
        available_grams: 4,
    });
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    (catalog, state)
}

fn route_depth_state(leg_count: usize) -> (MaterialCatalogDefinition, MaterialCircuitState) {
    let (catalog, mut state) = base_state();
    let mut catalog = catalog.into_definition();
    catalog.route_stages = (0..leg_count)
        .map(|index| RouteStage {
            route_id: route(ROUTE),
            stage_index: u16::try_from(index).expect("test route index must fit"),
            from_node_id: if index == 0 {
                node(SUPPLIER_NODE)
            } else {
                node(19 + u8::try_from(index).expect("test node must fit"))
            },
            to_node_id: if index + 1 == leg_count {
                node(BUYER_NODE)
            } else {
                node(20 + u8::try_from(index).expect("test node must fit"))
            },
            travel_periods: 1,
            loss_ppm: 0,
        })
        .collect();
    state.route_stage_capacities = (0..leg_count)
        .map(|index| RouteStageCapacity {
            route_id: route(ROUTE),
            stage_index: u16::try_from(index).expect("the fixture value fits the target range"),
            corridor_id: corridor(
                60 + u8::try_from(index).expect("the fixture value fits the target range"),
            ),
        })
        .collect();
    state.corridor_capacities = state
        .route_stage_capacities
        .iter()
        .map(|membership| CorridorCapacity {
            corridor_id: membership.corridor_id,
            period: 1 + u64::from(membership.stage_index),
            available_grams: 4,
        })
        .collect();
    (catalog, state)
}

fn shipped_for(state: &MaterialCircuitState, order_id: OrderId) -> u64 {
    state
        .orders
        .iter()
        .find(|row| row.order_id == order_id)
        .map_or(0, |row| row.shipped)
}

#[test]
fn corridor_capacity_bounds_routed_dispatch() {
    let (catalog, opening) = base_state();
    let outcome = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("period one must close");

    assert_eq!(outcome.state.period, 2);
    assert_eq!(outcome.state.orders[0].shipped, 4);
    assert_eq!(outcome.state.orders[0].delivered, 0);
    assert_eq!(outcome.state.orders[0].realized, 0);
    assert_eq!(
        outcome.state.derived_backlog().expect("derived backlog")[0].quantity,
        2
    );
    assert_eq!(inventory_quantity(&outcome.state, site(SUPPLIER)), 6);
    assert_eq!(inventory_quantity(&outcome.state, site(BUYER)), 0);
    assert_eq!(outcome.dispatches.len(), 1);
    assert_eq!(outcome.dispatches[0].quantity, 4);
    assert_eq!(outcome.state.freight.len(), 1);
    assert_eq!(outcome.state.freight[0].quantity, 4);
    assert_eq!(outcome.state.freight[0].current_stage_index, 0);
    assert_eq!(outcome.state.freight[0].stage_arrival_period, 2);
}

#[test]
fn final_route_arrival_credits_inventory_before_realization() {
    let (catalog, opening) = base_state();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("period one must close");
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("period two must close");

    assert_eq!(second.state.freight.len(), 0);
    assert_eq!(inventory_quantity(&second.state, site(BUYER)), 4);
    assert_eq!(second.state.orders[0].delivered, 4);
    assert_eq!(second.state.orders[0].realized, 4);
    assert_eq!(second.arrivals.len(), 1);
    assert_eq!(second.deliveries.len(), 1);
    assert_eq!(second.realizations.len(), 1);
}

#[test]
fn missing_supplier_route_remains_backlog() {
    let (catalog, state) = base_state();
    let mut catalog = catalog.into_definition();
    catalog.supplier_routes.clear();
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");

    let outcome = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("a missing routed supplier relation is a material shortage");

    assert_eq!(outcome.dispatches.len(), 0);
    assert_eq!(outcome.state.freight.len(), 0);
    assert_eq!(outcome.state.orders[0].shipped, 0);
    assert_eq!(
        outcome.state.derived_backlog().expect("derived backlog")[0].quantity,
        6
    );
    assert_eq!(inventory_quantity(&outcome.state, site(SUPPLIER)), 10);
}

#[test]
fn capacity_for_an_unknown_corridor_refuses() {
    let (catalog, mut state) = base_state();
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: corridor(99),
        period: 1,
        available_grams: 1,
    });

    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        Err(babylon_material_circuit::MaterialCircuitError::CapacityInvariant)
    );
}

#[test]
fn freight_lot_identity_must_bind_order_and_dispatch_period() {
    let (catalog, opening) = base_state();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("period one must close");
    let mut state = first.state;
    state.freight[0].lot_id = FreightLotId::from_bytes([77; 32]);

    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        Err(babylon_material_circuit::MaterialCircuitError::FreightInvariant)
    );
}

#[test]
fn freight_leg_arrival_must_match_the_reserved_route_schedule() {
    let (catalog, opening) = base_state();
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("period one must close");
    let mut state = first.state;
    state.freight[0].stage_arrival_period = 3;

    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        Err(babylon_material_circuit::MaterialCircuitError::FreightInvariant)
    );
}

#[test]
fn future_leg_capacity_limits_origin_dispatch() {
    let (catalog, opening) = two_leg_state(2);
    let outcome = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("two-leg route must close");

    assert_eq!(outcome.state.orders[0].shipped, 2);
    assert_eq!(
        outcome.state.derived_backlog().expect("derived backlog")[0].quantity,
        4
    );
    assert_eq!(outcome.state.freight[0].quantity, 2);
    assert_eq!(outcome.dispatches[0].final_arrival_period, 3);
    assert_eq!(inventory_quantity(&outcome.state, site(SUPPLIER)), 8);
    assert_eq!(outcome.state.corridor_capacities[0].period, 2);
    assert_eq!(outcome.state.corridor_capacities[0].available_grams, 0);
}

#[test]
fn completed_leg_loss_remains_attributed_before_final_delivery() {
    let (catalog, opening) = two_leg_state(4);
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("period one must close");
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("period two must close");

    assert_eq!(second.losses.len(), 1);
    assert_eq!(second.losses[0].quantity, 1);
    assert_eq!(second.state.orders[0].lost, 1);
    assert_eq!(second.state.orders[0].delivered, 0);
    assert_eq!(second.state.freight[0].quantity, 3);
    assert_eq!(second.state.freight[0].current_stage_index, 1);
    assert_eq!(second.state.freight[0].stage_arrival_period, 3);

    let third = babylon_material_circuit::advance_material_circuit(&catalog, &second.state)
        .expect("period three must close");
    assert_eq!(third.state.freight.len(), 0);
    assert_eq!(third.state.orders[0].shipped, 4);
    assert_eq!(third.state.orders[0].lost, 1);
    assert_eq!(third.state.orders[0].delivered, 3);
    assert_eq!(third.state.orders[0].realized, 3);
    assert_eq!(inventory_quantity(&third.state, site(BUYER)), 3);
}

#[test]
fn final_arrival_can_form_and_execute_following_period_production() {
    let (catalog, mut state) = base_state();
    let mut catalog = catalog.into_definition();
    catalog.commodities.push(CommodityDefinition {
        good_id: good(19),
        unit_id: unit(GOODS_UNIT),
        kind: babylon_material_circuit::CommodityKind::Storable { grams_per_unit: 1 },
    });
    catalog.process_outputs.push(ProcessOutput {
        process_id: process(18),
        site_id: site(BUYER),
        good_id: good(19),
        unit_id: unit(GOODS_UNIT),
        quantity_per_batch: 5,
    });
    catalog.input_coefficients.push(InputOutputCoefficient {
        process_id: process(18),
        good_id: good(GOODS),
        unit_id: unit(GOODS_UNIT),
        quantity_per_batch: 2,
        stops: babylon_material_circuit::InputStop::All,
    });
    catalog.labor_coefficients.push(LaborCoefficient {
        process_id: process(18),
        unit_id: unit(20),
        quantity_per_batch: 1,
    });
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    state.capacities.push(CapacityRow {
        process_id: process(18),
        site_id: site(BUYER),
        period: 3,
        available_batches: 2,
    });
    state.labor.push(LaborCapacityRow {
        site_id: site(BUYER),
        unit_id: unit(20),
        period: 3,
        available: 2,
    });

    let dispatch = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("dispatch period must close");
    assert_eq!(dispatch.state.production_commitments.len(), 0);
    let arrival = babylon_material_circuit::advance_material_circuit(&catalog, &dispatch.state)
        .expect("arrival period must close");
    assert_eq!(arrival.state.production_commitments.len(), 1);
    assert_eq!(arrival.state.production_commitments[0].planned_batches, 2);
    let production = babylon_material_circuit::advance_material_circuit(&catalog, &arrival.state)
        .expect("production period must close");

    assert_eq!(production.production.len(), 1);
    assert_eq!(production.production[0].produced_batches, 2);
    assert_eq!(inventory_quantity(&production.state, site(BUYER)), 0);
    assert_eq!(
        production
            .state
            .inventory
            .iter()
            .find(|row| row.site_id == site(BUYER) && row.good_id == good(19))
            .expect("produced output inventory must exist")
            .quantity,
        10
    );
}

#[test]
fn route_depth_accepts_the_designed_maximum_and_refuses_plus_one() {
    let (catalog, opening) = route_depth_state(MAX_ROUTE_STAGES_PER_ROUTE);
    let catalog = MaterialCatalog::try_new(catalog).expect("the authored fixture catalog is valid");
    assert!(babylon_material_circuit::advance_material_circuit(&catalog, &opening).is_ok());
    let (too_deep, _) = route_depth_state(MAX_ROUTE_STAGES_PER_ROUTE + 1);
    assert_eq!(
        MaterialCatalog::try_new(too_deep),
        Err(babylon_material_circuit::MaterialCircuitError::RouteInvariant)
    );
}

#[test]
fn arrival_overflow_refuses_atomically_without_mutating_the_opening_state() {
    let (catalog, base) = base_state();
    let dispatch = babylon_material_circuit::advance_material_circuit(&catalog, &base)
        .expect("dispatch period must close");
    let mut opening = dispatch.state;
    let buyer_inventory = opening
        .inventory
        .iter_mut()
        .find(|row| row.site_id == site(BUYER))
        .expect("buyer inventory must exist");
    buyer_inventory.quantity = u64::MAX;
    let opening_digest =
        babylon_material_circuit::material_circuit_state_digest(&catalog, &opening)
            .expect("opening must hash");

    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &opening),
        Err(babylon_material_circuit::MaterialCircuitError::Arithmetic)
    );
    assert_eq!(
        babylon_material_circuit::material_circuit_state_digest(&catalog, &opening)
            .expect("opening must remain valid"),
        opening_digest
    );
}

#[test]
fn current_decoder_refuses_domain_version_truncation_and_trailing_bytes() {
    let (catalog, state) = base_state();
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("base state must encode");
    let mut wrong_domain = bytes.clone();
    wrong_domain[0] ^= 1;
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &wrong_domain),
        Err(babylon_material_circuit::MaterialCircuitError::WireDomain)
    );

    let version_index = MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
    let mut wrong_version = bytes.clone();
    wrong_version[version_index + 1] = 3;
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &wrong_version),
        Err(babylon_material_circuit::MaterialCircuitError::WireVersion)
    );
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(
            &catalog,
            &bytes[..bytes.len() - 1]
        ),
        Err(babylon_material_circuit::MaterialCircuitError::WireTruncated)
    );
    let mut trailing = bytes;
    trailing.push(0);
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &trailing),
        Err(babylon_material_circuit::MaterialCircuitError::WireTrailing)
    );
}

#[test]
fn severed_corridor_changes_only_its_routed_inventory_and_realization() {
    let (catalog, full_opening) = two_route_state();
    let full = babylon_material_circuit::advance_material_circuit(&catalog, &full_opening)
        .expect("both routes must close");
    let (severed_catalog, mut severed_state) = two_route_state();
    let catalog = severed_catalog;
    severed_state
        .corridor_capacities
        .retain(|row| row.corridor_id != corridor(CORRIDOR));
    let severed = babylon_material_circuit::advance_material_circuit(&catalog, &severed_state)
        .expect("severed route must close");

    assert_eq!(shipped_for(&full.state, order(ORDER)), 4);
    assert_eq!(shipped_for(&severed.state, order(ORDER)), 0);
    assert_eq!(shipped_for(&full.state, order(14)), 4);
    assert_eq!(shipped_for(&severed.state, order(14)), 4);

    let full_arrival = babylon_material_circuit::advance_material_circuit(&catalog, &full.state)
        .expect("full arrival must close");
    let severed_arrival =
        babylon_material_circuit::advance_material_circuit(&catalog, &severed.state)
            .expect("severed arrival must close");
    assert_eq!(shipped_for(&full_arrival.state, order(ORDER)), 4);
    assert_eq!(
        full_arrival
            .state
            .orders
            .iter()
            .find(|row| row.order_id == order(ORDER))
            .expect("the fixture holds the searched element")
            .realized,
        4
    );
    assert_eq!(
        severed_arrival
            .state
            .orders
            .iter()
            .find(|row| row.order_id == order(ORDER))
            .expect("the fixture holds the searched element")
            .realized,
        0
    );
    assert_eq!(
        full_arrival
            .state
            .orders
            .iter()
            .find(|row| row.order_id == order(14))
            .expect("the fixture holds the searched element")
            .realized,
        4
    );
    assert_eq!(
        severed_arrival
            .state
            .orders
            .iter()
            .find(|row| row.order_id == order(14))
            .expect("the fixture holds the searched element")
            .realized,
        4
    );
}

#[test]
fn proportional_base_and_shared_corridor_residual_conserve_permutations() {
    for available in 0_u64..=10 {
        for corridor_available in 0_u64..=10 {
            for first_requested in 1_u64..=5 {
                for second_requested in 1_u64..=5 {
                    let (catalog, mut state) = base_state();
                    state.inventory[0].quantity = available;
                    state.corridor_capacities[0].available_grams = corridor_available;
                    state.orders[0].ordered = first_requested;
                    state.orders.push(OrderRow {
                        order_id: order(17),
                        ordered: second_requested,
                        ..state.orders[0].clone()
                    });
                    let mut reversed = state.clone();
                    reversed.orders.reverse();

                    let outcome =
                        babylon_material_circuit::advance_material_circuit(&catalog, &state)
                            .expect("allocation must close");
                    let twin =
                        babylon_material_circuit::advance_material_circuit(&catalog, &reversed)
                            .expect("permuted allocation must close");
                    let effective = available.min(corridor_available);
                    let total_requested = first_requested + second_requested;
                    let expected_first = if effective >= total_requested {
                        first_requested
                    } else {
                        effective * first_requested / total_requested
                    };
                    let expected_second = if effective >= total_requested {
                        second_requested
                    } else {
                        effective * second_requested / total_requested
                    };

                    let actual_first = shipped_for(&outcome.state, order(ORDER));
                    let actual_second = shipped_for(&outcome.state, order(17));
                    assert!(actual_first >= expected_first && actual_first <= first_requested);
                    assert!(actual_second >= expected_second && actual_second <= second_requested);
                    assert_eq!(actual_first + actual_second, effective.min(total_requested));
                    assert_eq!(
                        inventory_quantity(&outcome.state, site(SUPPLIER))
                            + actual_first
                            + actual_second,
                        available
                    );
                    assert_eq!(
                        babylon_material_circuit::material_circuit_state_digest(
                            &catalog,
                            &outcome.state
                        ),
                        babylon_material_circuit::material_circuit_state_digest(
                            &catalog,
                            &twin.state
                        )
                    );
                }
            }
        }
    }
}

#[test]
fn decoded_circuit_owner_preserves_canonical_bytes_and_complete_continuation() {
    let (catalog, opening) = base_state();
    let dispatched = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the routed fixture advances with in-transit freight");
    let bytes =
        babylon_material_circuit::encode_material_circuit_state(&catalog, &dispatched.state)
            .expect("the dispatched state has canonical bytes");
    let ordinary = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("the public decoder admits the dispatched state");
    let decoded =
        babylon_material_circuit::decode_material_circuit_state_for_encoding(&catalog, &bytes)
            .expect("the encoding owner admits the same complete state");
    assert_eq!(decoded.state(), &ordinary);
    let expected = babylon_material_circuit::advance_material_circuit(&catalog, &ordinary)
        .expect("the public decoded state completes freight arrival");
    let (state, encoded) = decoded
        .into_state_and_canonical_bytes()
        .expect("the admitted owner serializes under its captured catalog digest");
    assert_eq!(state, ordinary);
    assert_eq!(encoded, bytes);
    let actual = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the owner preserves complete continuation inputs");
    assert_eq!(actual, expected);
}

#[test]
fn decoded_circuit_owner_retains_exact_wire_catalog_order_and_state_refusals() {
    use babylon_material_circuit::MaterialCircuitError;

    let (catalog, state) = base_state();
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("the fixture has canonical bytes");
    let refuse = |payload: &[u8], expected| {
        assert_eq!(
            babylon_material_circuit::decode_material_circuit_state(&catalog, payload).err(),
            Some(expected),
            "the public decoder establishes the existing refusal"
        );
        assert_eq!(
            babylon_material_circuit::decode_material_circuit_state_for_encoding(&catalog, payload)
                .err(),
            Some(expected),
            "the encoding owner preserves the exact refusal"
        );
    };
    let mut wrong_domain = bytes.clone();
    wrong_domain[0] ^= 1;
    refuse(&wrong_domain, MaterialCircuitError::WireDomain);
    let version = MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
    let mut wrong_version = bytes.clone();
    wrong_version[version + 1] = 0;
    refuse(&wrong_version, MaterialCircuitError::WireVersion);
    refuse(
        &bytes[..bytes.len() - 1],
        MaterialCircuitError::WireTruncated,
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    refuse(&trailing, MaterialCircuitError::WireTrailing);
    let period = version + 2 + 32;
    let mut zero_period = bytes.clone();
    zero_period[period..period + 8].copy_from_slice(&0_u64.to_be_bytes());
    refuse(&zero_period, MaterialCircuitError::PeriodInvariant);

    // Two empty service families and one route-stage row precede inventory.
    let inventory = period + 8 + 4 + 4 + 4 + 32 + 2 + 32 + 4;
    let row_length = 32 + 32 + 32 + 8;
    let mut noncanonical = bytes.clone();
    let rows = &bytes[inventory..inventory + 2 * row_length];
    noncanonical[inventory..inventory + row_length].copy_from_slice(&rows[row_length..]);
    noncanonical[inventory + row_length..inventory + 2 * row_length]
        .copy_from_slice(&rows[..row_length]);
    refuse(&noncanonical, MaterialCircuitError::WireNoncanonical);

    let mut foreign_definition = catalog.clone().into_definition();
    foreign_definition.route_stages[0].travel_periods = 2;
    let foreign = MaterialCatalog::try_new(foreign_definition)
        .expect("the distinct travel schedule is a valid foreign catalog");
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state_for_encoding(&foreign, &bytes)
            .err(),
        Some(MaterialCircuitError::WireDomain),
        "an encoding owner cannot admit bytes authenticated by another catalog"
    );
}
