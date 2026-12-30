use babylon_material_circuit::CapacityReservations;
use babylon_material_circuit::CapacitySupply;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::SupplierTransport;
use babylon_material_circuit::{
    material_circuit_state_digest, CommodityDefinition, CommodityKind, CorridorCapacity,
    CorridorId, GoodId, InventoryRow, LogisticsNodeId, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, OrderAccessMode, OrderId, OrderRow, RouteId, RouteStage,
    RouteStageCapacity, SiteId, SiteLogisticsNode, SupplierRoute, UnitId,
};

#[allow(
    clippy::too_many_lines,
    reason = "a conformance scenario builds its whole fixture and asserts the full trajectory in one test"
)]
fn competition() -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = {
        let state = MaterialCircuitState {
            capacity_reservations: CapacityReservations::default(),
            final_demand_principals: vec![],
            final_demand_orders: vec![],
            accounting: CircuitAccounting::PhysicalControl,
            maintenance_service: None,
            period: 1,
            service_connections: vec![],
            service_orders: vec![],
            route_stage_capacities: Vec::new(),
            inventory: Vec::new(),
            orders: Vec::new(),
            freight: Vec::new(),
            corridor_capacities: Vec::new(),
            capacities: Vec::new(),
            labor: Vec::new(),
            production_commitments: Vec::new(),
        };
        (
            MaterialCatalog::try_new(babylon_material_circuit::MaterialCatalogDefinition {
                market_clearing: None,
                capacity_policy: CapacitySupply::FiniteSchedule,
                merchants: vec![],
                handling_coefficients: vec![],
                company_portfolios: None,
                company_payouts: vec![],
                maintenance_binding: None,
                site_logistics_nodes: Vec::new(),
                process_outputs: Vec::new(),
                input_coefficients: Vec::new(),
                trades: vec![],
                labor_coefficients: Vec::new(),
                supplier_routes: Vec::new(),
                commodities: Vec::new(),
                route_stages: Vec::new(),
                aid_mandates: Vec::new(),
                household_time_policy: Vec::new(),
                service_inputs: Vec::new(),
                household_needs: Vec::new(),
            })
            .expect("the authored fixture catalog is valid"),
            state,
        )
    };
    let mut catalog = catalog.into_definition();
    for (identity, quantity) in [(1_u8, 10), (2_u8, 100)] {
        let source = SiteId::from_bytes([identity; 32]);
        let buyer = SiteId::from_bytes([identity + 10; 32]);
        let source_node = LogisticsNodeId::from_bytes([identity; 32]);
        let buyer_node = LogisticsNodeId::from_bytes([identity + 10; 32]);
        let good = GoodId::from_bytes([identity; 32]);
        let unit = UnitId::from_bytes([identity; 32]);
        let route = RouteId::from_bytes([identity; 32]);
        let order = OrderId::from_bytes([identity; 32]);
        catalog.site_logistics_nodes.extend([
            SiteLogisticsNode {
                site_id: source,
                node_id: source_node,
            },
            SiteLogisticsNode {
                site_id: buyer,
                node_id: buyer_node,
            },
        ]);
        catalog.supplier_routes.push(SupplierRoute {
            transport_kind: SupplierTransport::Staged,
            buyer_site_id: buyer,
            supplier_site_id: source,
            good_id: good,
            unit_id: unit,
            route_id: route,
        });
        catalog.route_stages.push(RouteStage {
            route_id: route,
            stage_index: 0,
            from_node_id: source_node,
            to_node_id: buyer_node,
            travel_periods: 1,
            loss_ppm: 0,
        });
        state.inventory.push(InventoryRow {
            site_id: source,
            good_id: good,
            unit_id: unit,
            quantity,
        });
        state.orders.push(OrderRow {
            order_id: order,
            access_mode: OrderAccessMode::CommoditySale,
            buyer_site_id: buyer,
            supplier_site_id: source,
            good_id: good,
            unit_id: unit,
            ordered: quantity,
            shipped: 0,
            lost: 0,
            delivered: 0,
            realized: 0,
        });
        state.route_stage_capacities.push(RouteStageCapacity {
            route_id: route,
            stage_index: 0,
            corridor_id: CorridorId::from_bytes([90; 32]),
        });
        catalog.commodities.push(CommodityDefinition {
            good_id: good,
            unit_id: unit,
            kind: babylon_material_circuit::CommodityKind::Storable {
                grams_per_unit: if identity == 1 { 10 } else { 1 },
            },
        });
    }
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: CorridorId::from_bytes([90; 32]),
        period: 1,
        available_grams: 60,
    });
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    (catalog, state)
}

#[test]
fn native_panel_and_mass_orders_compete_for_one_sixty_gram_budget() {
    // Ten 10-gram panels and one hundred 1-gram units each request 100 grams.
    let (catalog, opening) = competition();
    let result = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period");
    let quantities: Vec<_> = result.dispatches.iter().map(|row| row.quantity).collect();
    assert_eq!(quantities, [3, 30]);
}

fn dispatched(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> Vec<u64> {
    babylon_material_circuit::advance_material_circuit(catalog, state)
        .expect("the authored material state advances one period")
        .dispatches
        .iter()
        .map(|row| row.quantity)
        .collect()
}

#[test]
fn simultaneous_bottleneck_residual_serves_other_feasible_requests() {
    let (catalog, mut state) = competition();
    state.route_stage_capacities.push(RouteStageCapacity {
        route_id: RouteId::from_bytes([1; 32]),
        stage_index: 0,
        corridor_id: CorridorId::from_bytes([91; 32]),
    });
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: CorridorId::from_bytes([91; 32]),
        period: 1,
        available_grams: 25,
    });
    let result = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    let quantities: Vec<_> = result.dispatches.iter().map(|row| row.quantity).collect();
    assert_eq!(quantities, [2, 40]);
    assert_eq!(60 - quantities[0] * 10 - quantities[1], 0);
    assert_eq!(25 - quantities[0] * 10, 5);
    assert_eq!(
        result
            .state
            .inventory
            .iter()
            .map(|row| row.quantity)
            .collect::<Vec<_>>(),
        [8, 60]
    );
    assert_eq!(
        result
            .state
            .orders
            .iter()
            .map(|row| row.shipped)
            .collect::<Vec<_>>(),
        quantities
    );
    assert_eq!(result.state.freight.len(), 2);
}

#[test]
fn reducing_competing_order_preserves_base_and_fills_feasible_residual() {
    let (catalog, mut state) = competition();
    state.orders[1].ordered = 40;
    assert_eq!(dispatched(&catalog, &state), [4, 20]);
    assert_eq!(60 - 4 * 10 - 20, 0);
    let (catalog, mut state) = competition();
    state.corridor_capacities[0].available_grams = 61;
    assert_eq!(dispatched(&catalog, &state), [3, 31]);
}

#[test]
fn native_inventory_shortage_releases_capacity_for_other_funded_requests() {
    let (catalog, mut state) = competition();
    state.inventory[0].quantity = 1;
    assert_eq!(dispatched(&catalog, &state), [1, 50]);
}

#[test]
fn many_capacity_memberships_share_one_stage_and_one_arrival() {
    let (catalog, mut state) = competition();
    for key in 100..200 {
        let corridor_id = CorridorId::from_bytes([key; 32]);
        state.corridor_capacities.push(CorridorCapacity {
            corridor_id,
            period: 1,
            available_grams: 60,
        });
        for key in [1, 2] {
            state.route_stage_capacities.push(RouteStageCapacity {
                route_id: RouteId::from_bytes([key; 32]),
                stage_index: 0,
                corridor_id,
            });
        }
    }
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(catalog.route_stages.len(), 2);
    assert_eq!(first.dispatches.len(), 2);
    assert!(first
        .dispatches
        .iter()
        .all(|row| row.final_arrival_period == 2));
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("the authored material state advances one period");
    assert_eq!(
        second
            .arrivals
            .iter()
            .map(|row| row.quantity)
            .collect::<Vec<_>>(),
        [3, 30]
    );
    assert_eq!(second.arrivals.len(), second.deliveries.len());
    assert_eq!(second.arrivals.len(), second.realizations.len());
    assert_eq!(second.state.freight.len(), 0);
}

#[test]
fn future_stage_capacity_is_reserved_once_and_current_stage_loss_is_attributed() {
    let (catalog, mut state) = competition();
    let mut catalog = catalog.into_definition();
    let intermediate = LogisticsNodeId::from_bytes([70; 32]);
    let destination = catalog.route_stages[0].to_node_id;
    catalog.route_stages[0].to_node_id = intermediate;
    catalog.route_stages[0].loss_ppm = 500_000;
    catalog.route_stages.push(RouteStage {
        route_id: RouteId::from_bytes([1; 32]),
        stage_index: 1,
        from_node_id: intermediate,
        to_node_id: destination,
        travel_periods: 1,
        loss_ppm: 0,
    });
    state.route_stage_capacities.push(RouteStageCapacity {
        route_id: RouteId::from_bytes([1; 32]),
        stage_index: 1,
        corridor_id: CorridorId::from_bytes([90; 32]),
    });
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: CorridorId::from_bytes([90; 32]),
        period: 2,
        available_grams: 60,
    });
    let catalog = MaterialCatalog::try_new(catalog).expect("the changed fixture catalog is valid");
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(first.state.corridor_capacities[0].available_grams, 30);
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("the authored material state advances one period");
    assert_eq!(second.losses.len(), 1);
    assert_eq!(second.losses[0].route_id, RouteId::from_bytes([1; 32]));
    assert_eq!(second.losses[0].stage_index, 0);
    assert_eq!(second.losses[0].quantity, 1);
    assert_eq!(second.arrivals.len(), 1);
    let third = babylon_material_circuit::advance_material_circuit(&catalog, &second.state)
        .expect("the authored material state advances one period");
    assert!(third
        .arrivals
        .iter()
        .any(|row| row.order_id == OrderId::from_bytes([1; 32]) && row.quantity == 2));
}

#[test]
fn duplicate_or_missing_mass_and_stage_capacity_identity_is_refused() {
    let (catalog, original) = competition();
    let mut changed = original.clone();
    changed
        .route_stage_capacities
        .push(changed.route_stage_capacities[0].clone());
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &changed),
        Err(MaterialCircuitError::DuplicateRow)
    );
    changed = original.clone();
    changed
        .corridor_capacities
        .push(changed.corridor_capacities[0].clone());
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &changed),
        Err(MaterialCircuitError::DuplicateRow)
    );
    let mut zero_mass = catalog.clone().into_definition();
    zero_mass.commodities[0].kind = CommodityKind::Storable { grams_per_unit: 0 };
    assert_eq!(
        MaterialCatalog::try_new(zero_mass),
        Err(MaterialCircuitError::MassInvariant)
    );
    let mut missing_mass = catalog.clone().into_definition();
    missing_mass.commodities.remove(0);
    assert_eq!(
        MaterialCatalog::try_new(missing_mass),
        Err(MaterialCircuitError::MassInvariant)
    );
    changed = original.clone();
    changed.route_stage_capacities.remove(0);
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &changed),
        Err(MaterialCircuitError::RouteInvariant)
    );
    changed = original;
    changed.corridor_capacities.clear();
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &changed)
            .expect("the authored material state advances one period")
            .dispatches
            .len(),
        0
    );
}

#[test]
fn row_permutations_and_wire_roundtrip_preserve_complete_continuation() {
    let (catalog, state) = competition();
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("the canonical material state encodes");
    let restored = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("the canonical material bytes decode");
    let mut reversed = state.clone();
    reversed.route_stage_capacities.reverse();
    reversed.inventory.reverse();
    reversed.orders.reverse();
    reversed.corridor_capacities.reverse();
    let mut reversed_catalog = catalog.clone().into_definition();
    reversed_catalog.site_logistics_nodes.reverse();
    reversed_catalog.supplier_routes.reverse();
    reversed_catalog.route_stages.reverse();
    reversed_catalog.commodities.reverse();
    let reversed_catalog =
        MaterialCatalog::try_new(reversed_catalog).expect("the permuted catalog is valid");
    assert_eq!(reversed_catalog.catalog_digest(), catalog.catalog_digest());
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&reversed_catalog, &reversed)
            .expect("the canonical material state encodes"),
        bytes
    );
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        babylon_material_circuit::advance_material_circuit(&catalog, &reversed)
    );
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        babylon_material_circuit::advance_material_circuit(&catalog, &restored)
    );
    let contract = include_bytes!("../../../../contracts/material_circuit_v4.yaml");
    assert_eq!(
        babylon_kernel::content_digest::sha256_of(contract),
        babylon_material_circuit::MATERIAL_CIRCUIT_SOURCE_SHA256
    );
    assert_eq!(
        material_circuit_state_digest(&catalog, &state).expect("the material state has a digest"),
        babylon_kernel::content_digest::sha256_of(&bytes)
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &trailing),
        Err(MaterialCircuitError::WireTrailing)
    );
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(
            &catalog,
            &bytes[..bytes.len() - 1]
        ),
        Err(MaterialCircuitError::WireTruncated)
    );
}

#[test]
fn overflowing_mass_request_sum_and_period_refuse_without_mutating_opening() {
    let (catalog, mut state) = competition();
    for order in &mut state.orders {
        order.ordered = u64::MAX;
    }
    for inventory in &mut state.inventory {
        inventory.quantity = u64::MAX;
    }
    let mut catalog = catalog.into_definition();
    for coefficient in &mut catalog.commodities {
        coefficient.kind = CommodityKind::Storable {
            grams_per_unit: u64::MAX,
        };
    }
    let catalog = MaterialCatalog::try_new(catalog).expect("valid definitions");
    let before = state.clone();
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        Err(MaterialCircuitError::Arithmetic)
    );
    assert_eq!(state, before);
    let (catalog, mut state) = competition();
    state.period = u64::MAX;
    state.corridor_capacities[0].period = u64::MAX;
    let before = state.clone();
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        Err(MaterialCircuitError::Arithmetic)
    );
    assert_eq!(state, before);
}

#[test]
fn successor_refusal_registry_includes_accounting_and_rejects_unknown_codes() {
    for value in 1_u16..=26 {
        assert_eq!(
            u16::from(
                MaterialCircuitError::try_from(value)
                    .expect("the fixture value fits the target range")
            ),
            value
        );
    }
    assert!(MaterialCircuitError::try_from(0).is_err());
    assert_eq!(
        MaterialCircuitError::try_from(22),
        Ok(MaterialCircuitError::MaintenanceInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(23),
        Ok(MaterialCircuitError::MonetaryInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(24),
        Ok(MaterialCircuitError::PayrollInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(25),
        Ok(MaterialCircuitError::PurchaseInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(26),
        Ok(MaterialCircuitError::ValuationInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(27),
        Ok(MaterialCircuitError::ServiceInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(28),
        Ok(MaterialCircuitError::FinancialInvariant)
    );
    assert!(MaterialCircuitError::try_from(29).is_err());
    assert_eq!(
        MaterialCircuitError::try_from(30),
        Ok(MaterialCircuitError::EquipmentInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(31),
        Ok(MaterialCircuitError::HouseholdTimeInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(32),
        Ok(MaterialCircuitError::AidInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(33),
        Ok(MaterialCircuitError::AidAuthority)
    );
    assert_eq!(
        MaterialCircuitError::try_from(34),
        Ok(MaterialCircuitError::CollectionInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(35),
        Ok(MaterialCircuitError::CompanyPortfolioEvidence)
    );
    assert_eq!(
        MaterialCircuitError::try_from(36),
        Ok(MaterialCircuitError::CompanyPortfolioSelection)
    );
    assert_eq!(
        MaterialCircuitError::try_from(37),
        Ok(MaterialCircuitError::HouseholdLifecycleInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(38),
        Ok(MaterialCircuitError::MarketClearingInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(39),
        Ok(MaterialCircuitError::PublicProgramInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(40),
        Ok(MaterialCircuitError::HousingInvariant)
    );
}

#[test]
fn the_street_and_the_share_market_have_the_last_two_refusals() {
    assert_eq!(
        MaterialCircuitError::try_from(41),
        Ok(MaterialCircuitError::StreetInvariant)
    );
    assert_eq!(
        MaterialCircuitError::try_from(42),
        Ok(MaterialCircuitError::ShareMarketInvariant)
    );
    assert!(MaterialCircuitError::try_from(43).is_err());
}
