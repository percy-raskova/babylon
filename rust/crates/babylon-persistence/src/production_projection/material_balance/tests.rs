use babylon_material_circuit::MaterialCatalogDefinition;
use babylon_material_circuit::{
    CapacityRow, CommodityDefinition, CommodityKind, CorridorCapacity, CorridorId,
    InputOutputCoefficient, InventoryRow, LaborCapacityRow, LaborCoefficient, LogisticsNodeId,
    OrderAccessMode, ProcessOutput, ProductionCommitment, RouteId, RouteStage, RouteStageCapacity,
    SiteLogisticsNode, SupplierRoute, SupplierTransport,
};
use babylon_tick::material_world::MaterialWorldRegister;

use super::super::ProductionProjectionError;
use super::balance;
use super::balance::{CompletedMaterialBalance, ProductionMaterialBalanceRow};
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_material::MichiganDeliveryPreset;
use crate::recorded_labor::{
    LaborNode, RecordedLaborError, RecordedLaborLedger, RecordedLaborPeriod,
};
use babylon_material_circuit::{
    AdjustmentReceipt, GoodId, MaterialCatalog, MaterialCircuitState, OrderId, OrderRow, ProcessId,
    SiteId, UnitId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::BTreeSet;

use super::super::history::OrderHistory;
use super::super::lifecycle::PeriodOrders;
use super::super::outbound::OutboundFact;
use crate::michigan_economy;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_material_circuit::AidBook;
use babylon_material_circuit::CapacityReservations;
use babylon_material_circuit::CapacitySupply;
use babylon_material_circuit::FinancialInstitutions;
use babylon_material_circuit::HouseholdTimeAccounting;
use babylon_material_circuit::InstallationDecisionReceipt;
use babylon_material_circuit::LaborCompensation;
use babylon_material_circuit::MachineSize;
use babylon_material_circuit::StaffingMemberId;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;

type Parts = (MaterialCatalogDefinition, MaterialCircuitState);
type Pair = (
    MaterialCircuitState,
    MaterialCircuitState,
    MaterialTickReceipts,
    MaterialCatalog,
);

fn empty_state() -> Parts {
    (
        MaterialCatalogDefinition {
            market_clearing: None,
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: vec![],
            process_outputs: vec![],
            input_coefficients: vec![],
            trades: vec![],
            labor_coefficients: vec![],
            commodities: vec![],
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![],
            handling_coefficients: vec![],
            company_portfolios: None,
            company_payouts: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs: vec![],
            household_needs: vec![],
        },
        MaterialCircuitState {
            accounting: babylon_material_circuit::CircuitAccounting::PhysicalControl,
            maintenance_service: None,
            capacity_reservations: CapacityReservations::default(),
            period: 1,
            route_stage_capacities: vec![],
            service_connections: vec![],
            service_orders: vec![],
            final_demand_principals: vec![],
            final_demand_orders: vec![],
            inventory: vec![],
            orders: vec![],
            freight: vec![],
            corridor_capacities: vec![],
            capacities: vec![],
            labor: vec![],
            production_commitments: vec![],
        },
    )
}

trait AdmitParts {
    fn admit(self) -> (MaterialCatalog, MaterialCircuitState);
}
impl AdmitParts for Parts {
    fn admit(self) -> (MaterialCatalog, MaterialCircuitState) {
        (
            MaterialCatalog::try_new(self.0).expect("the fixture catalog canonicalizes"),
            self.1,
        )
    }
}
impl AdmitParts for (MaterialCatalog, MaterialCircuitState) {
    fn admit(self) -> (MaterialCatalog, MaterialCircuitState) {
        self
    }
}
fn pair(parts: impl AdmitParts) -> Pair {
    let (catalog, state) = parts.admit();
    let opening = MaterialWorldRegister::try_new(&catalog, state.period - 1, state)
        .expect("the authored fixture satisfies the constructor invariants");
    let next = opening
        .prepare_next(&catalog)
        .expect("the fixture prepares the authored state");
    (
        opening.state().clone(),
        next.register().state().clone(),
        material_world::decode_material_receipts(next.receipt_bytes())
            .expect("the canonical bytes decode into the declared type"),
        catalog,
    )
}

fn project(pair: &Pair) -> Result<Option<CompletedMaterialBalance>, ProductionProjectionError> {
    balance::project_with_labels(
        &pair.3,
        &pair.1,
        Some(&pair.0),
        Some(&pair.2),
        None,
        |good, unit| {
            Some((
                michigan_economy::digest_hex(&good.as_bytes()),
                michigan_economy::digest_hex(&unit.as_bytes()),
            ))
        },
    )
}

fn validate(pair: &Pair) -> Result<PeriodOrders, ProductionProjectionError> {
    super::super::lifecycle::validate_period(&pair.3, &pair.0, &pair.1, &pair.2)
}

fn facts(pair: &Pair) -> Result<Vec<OutboundFact>, ProductionProjectionError> {
    super::super::outbound::complete(&pair.3, &pair.0, &pair.1, &pair.2).map(|period| period.facts)
}

fn record(history: &mut OrderHistory, pair: &Pair, orders: &PeriodOrders) {
    history
        .record(&pair.3, &pair.0, orders)
        .expect("the fixture call `record` succeeds for the authored inputs");
}

/// Advance one more period from an already projected pair, reusing its catalog.
fn then(evidence: &Pair) -> Pair {
    pair((evidence.3.clone(), evidence.1.clone()))
}

fn complete(pair: &Pair) -> CompletedMaterialBalance {
    project(pair)
        .expect("the fixture projection accepts the authored state")
        .expect("the nested fixture result is present")
}

fn conserved(balance: &CompletedMaterialBalance) {
    for row in &balance.rows {
        assert_eq!(
            u128::from(row.opening)
                + u128::from(row.arrivals)
                + u128::from(row.local_received)
                + u128::from(row.produced),
            u128::from(row.consumed)
                + u128::from(row.maintenance_consumed)
                + u128::from(row.installation_consumed)
                + u128::from(row.dispatched)
                + u128::from(row.local_transferred)
                + u128::from(row.final_demand_fulfilled)
                + u128::from(row.closing),
            "{row:?}",
        );
    }
}

fn stock(site: u8, good: u8, unit: u8, quantity: u64) -> InventoryRow {
    InventoryRow {
        site_id: SiteId::from_bytes([site; 32]),
        good_id: GoodId::from_bytes([good; 32]),
        unit_id: UnitId::from_bytes([unit; 32]),
        quantity,
    }
}

fn production_state(specs: &[(u8, u64, u64, u64)], opening: u64) -> Parts {
    let (mut catalog, mut state) = empty_state();
    let inventory = stock(1, 2, 3, opening);
    catalog.commodities.push(CommodityDefinition {
        good_id: inventory.good_id,
        unit_id: inventory.unit_id,
        kind: CommodityKind::Storable { grams_per_unit: 1 },
    });
    let mut labor = 0_u64;
    for &(id, input, output, batches) in specs {
        let process_id = ProcessId::from_bytes([id; 32]);
        catalog.process_outputs.push(ProcessOutput {
            process_id,
            site_id: inventory.site_id,
            good_id: inventory.good_id,
            unit_id: inventory.unit_id,
            quantity_per_batch: output,
        });
        catalog.input_coefficients.push(InputOutputCoefficient {
            process_id,
            good_id: inventory.good_id,
            unit_id: inventory.unit_id,
            quantity_per_batch: input,
            stops: babylon_material_circuit::InputStop::All,
        });
        catalog.labor_coefficients.push(LaborCoefficient {
            process_id,
            unit_id: UnitId::from_bytes([4; 32]),
            quantity_per_batch: 1,
        });
        state.capacities.push(CapacityRow {
            process_id,
            site_id: inventory.site_id,
            period: 1,
            available_batches: batches,
        });
        state.production_commitments.push(ProductionCommitment {
            process_id,
            site_id: inventory.site_id,
            period: 1,
            planned_batches: batches,
        });
        labor = labor
            .checked_add(batches)
            .expect("the fixture arithmetic stays in range");
    }
    state.labor.push(LaborCapacityRow {
        site_id: inventory.site_id,
        unit_id: UnitId::from_bytes([4; 32]),
        period: 1,
        available: labor,
    });
    state.inventory.push(inventory);
    (catalog, state)
}

#[test]
fn shared_process_principal_records_production_and_consumption_separately_once() {
    let pair = pair(production_state(&[(10, 2, 3, 2), (11, 1, 2, 3)], 10));
    let balance = complete(&pair);
    assert_eq!(balance.period, 1);
    assert_eq!(balance.rows.len(), 1);
    let row = &balance.rows[0];
    assert_eq!(
        (row.opening, row.produced, row.consumed, row.closing),
        (10, 12, 7, 15)
    );
    assert_eq!((row.arrivals, row.dispatched), (0, 0));
    conserved(&balance);
    // Definitions are catalog-canonical and cannot vary between periods; only
    // state-owned row order may differ.
    let mut reversed = pair.clone();
    for state in [&mut reversed.0, &mut reversed.1] {
        state.production_commitments.reverse();
        state.inventory.reverse();
    }
    reversed.2.production.reverse();
    assert_eq!(complete(&reversed), balance);
}

#[test]
fn foundation_is_absent_but_committed_quiet_and_empty_accounts_are_present() {
    let (mut catalog, mut state) = empty_state();
    state.inventory.push(stock(1, 2, 3, 9));
    catalog.commodities.push(CommodityDefinition {
        good_id: GoodId::from_bytes([2; 32]),
        unit_id: UnitId::from_bytes([3; 32]),
        kind: CommodityKind::Storable { grams_per_unit: 1 },
    });
    let catalog = MaterialCatalog::try_new(catalog).expect("valid definitions");
    assert_eq!(
        balance::project_with_labels(&catalog, &state, None, None, None, |_, _| None),
        Ok(None)
    );
    let balance = complete(&pair((catalog, state)));
    let row = &balance.rows[0];
    assert_eq!((row.opening, row.closing), (9, 9));
    assert_eq!(
        (row.arrivals, row.produced, row.consumed, row.dispatched),
        (0, 0, 0, 0)
    );
    assert_eq!(complete(&pair(empty_state())).rows.len(), 0);
}

#[test]
fn exact_units_and_sites_never_merge_even_when_labels_match() {
    let (mut catalog, mut state) = empty_state();
    state.inventory = vec![stock(1, 2, 3, 7), stock(1, 2, 4, 9), stock(5, 2, 3, 11)];
    catalog.commodities = [3, 4]
        .into_iter()
        .map(|unit| CommodityDefinition {
            good_id: GoodId::from_bytes([2; 32]),
            unit_id: UnitId::from_bytes([unit; 32]),
            kind: CommodityKind::Storable { grams_per_unit: 1 },
        })
        .collect();
    let (prior, current, receipt, catalog) = pair((catalog, state));
    let balance = balance::project_with_labels(
        &catalog,
        &current,
        Some(&prior),
        Some(&receipt),
        None,
        |_, _| Some(("material".to_owned(), "unit".to_owned())),
    )
    .expect("the fixture projection accepts the authored input")
    .expect("the nested fixture result is present");
    assert_eq!(balance.rows.len(), 3);
    let keys: BTreeSet<_> = balance
        .rows
        .iter()
        .map(|row| (&row.site_id, &row.good_id, &row.unit_id))
        .collect();
    assert_eq!(keys.len(), 3);
    assert_eq!(balance.rows.iter().map(|row| row.opening).sum::<u64>(), 27);
    conserved(&balance);
}

fn freight_state(loss_ppm: u32) -> Parts {
    let (mut catalog, mut state) = empty_state();
    let inventory = stock(1, 2, 3, 100);
    let buyer = SiteId::from_bytes([4; 32]);
    let source = LogisticsNodeId::from_bytes([5; 32]);
    let destination = LogisticsNodeId::from_bytes([6; 32]);
    let route = RouteId::from_bytes([7; 32]);
    let corridor = CorridorId::from_bytes([8; 32]);
    let order = OrderId::from_bytes([9; 32]);
    catalog.site_logistics_nodes = vec![
        SiteLogisticsNode {
            site_id: inventory.site_id,
            node_id: source,
        },
        SiteLogisticsNode {
            site_id: buyer,
            node_id: destination,
        },
    ];
    catalog.supplier_routes.push(SupplierRoute {
        transport_kind: SupplierTransport::Staged,
        buyer_site_id: buyer,
        supplier_site_id: inventory.site_id,
        good_id: inventory.good_id,
        unit_id: inventory.unit_id,
        route_id: route,
    });
    state.route_stage_capacities.push(RouteStageCapacity {
        route_id: route,
        stage_index: 0,
        corridor_id: corridor,
    });
    catalog.route_stages.push(RouteStage {
        route_id: route,
        stage_index: 0,
        from_node_id: source,
        to_node_id: destination,
        travel_periods: 1,
        loss_ppm,
    });
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: corridor,
        period: 1,
        available_grams: 100,
    });
    state.orders.push(OrderRow {
        order_id: order,
        access_mode: OrderAccessMode::CommoditySale,
        buyer_site_id: buyer,
        supplier_site_id: inventory.site_id,
        good_id: inventory.good_id,
        unit_id: inventory.unit_id,
        ordered: 100,
        shipped: 0,
        lost: 0,
        delivered: 0,
        realized: 0,
    });
    catalog.commodities.push(CommodityDefinition {
        good_id: inventory.good_id,
        unit_id: inventory.unit_id,
        kind: babylon_material_circuit::CommodityKind::Storable { grams_per_unit: 1 },
    });
    state.inventory.push(inventory);
    (catalog, state)
}

fn site_row(balance: &CompletedMaterialBalance, site: u8) -> &ProductionMaterialBalanceRow {
    let id = michigan_economy::digest_hex(&[site; 32]);
    balance
        .rows
        .iter()
        .find(|row| row.site_id == id)
        .expect("the fixture holds the searched element")
}

#[test]
fn dispatch_and_partial_or_total_loss_do_not_charge_local_stock_twice() {
    for (loss, arrived) in [(0, 100), (250_000, 75), (1_000_000, 0)] {
        let dispatched = pair(freight_state(loss));
        let first = complete(&dispatched);
        assert_eq!(site_row(&first, 1).dispatched, 100);
        assert_eq!(site_row(&first, 1).closing, 0);
        let arrived_pair = then(&dispatched);
        let second = complete(&arrived_pair);
        let supplier = site_row(&second, 1);
        assert_eq!(
            (supplier.opening, supplier.dispatched, supplier.closing),
            (0, 0, 0)
        );
        let buyer = site_row(&second, 4);
        assert_eq!(
            (buyer.opening, buyer.arrivals, buyer.closing),
            (0, arrived, arrived)
        );
        assert_eq!(
            arrived_pair
                .2
                .losses
                .iter()
                .map(|row| row.quantity)
                .sum::<u64>(),
            100 - arrived
        );
        conserved(&first);
        conserved(&second);
    }
}

fn two_leg_work_state() -> Parts {
    let (mut catalog, mut state) = freight_state(250_000);
    let destination = catalog.route_stages[0].to_node_id;
    let intermediate = LogisticsNodeId::from_bytes([10; 32]);
    catalog.route_stages[0].to_node_id = intermediate;
    state.route_stage_capacities.push(RouteStageCapacity {
        route_id: catalog.route_stages[0].route_id,
        stage_index: 1,
        corridor_id: CorridorId::from_bytes([11; 32]),
    });
    catalog.route_stages.push(RouteStage {
        route_id: catalog.route_stages[0].route_id,
        stage_index: 1,
        from_node_id: intermediate,
        to_node_id: destination,
        travel_periods: 1,
        loss_ppm: 0,
    });
    // The actual V3 dispatcher reserves the full dispatched quantity on every
    // leg, without anticipating the loss that will later occur in transit.
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: state.route_stage_capacities[1].corridor_id,
        period: 2,
        available_grams: 100,
    });
    add_receiving_work(&mut catalog, &mut state);
    add_receiving_dispatch(&mut catalog, &mut state);
    (catalog, state)
}

fn add_receiving_work(catalog: &mut MaterialCatalogDefinition, state: &mut MaterialCircuitState) {
    let buyer = state.orders[0].buyer_site_id;
    let (work_catalog, mut work) = production_state(&[(17, 1, 2, 1)], 5);
    let mut work_catalog = work_catalog;
    work_catalog.process_outputs[0].site_id = buyer;
    work.inventory[0].site_id = buyer;
    work.capacities[0].site_id = buyer;
    work.labor[0].site_id = buyer;
    work.production_commitments[0].site_id = buyer;
    for period in [2, 3] {
        work.capacities.push(CapacityRow {
            period,
            ..work.capacities[0].clone()
        });
        work.labor.push(LaborCapacityRow {
            period,
            ..work.labor[0].clone()
        });
    }
    catalog.process_outputs.extend(work_catalog.process_outputs);
    catalog
        .input_coefficients
        .extend(work_catalog.input_coefficients);
    catalog
        .labor_coefficients
        .extend(work_catalog.labor_coefficients);
    state.inventory.extend(work.inventory);
    state.capacities.extend(work.capacities);
    state.labor.extend(work.labor);
    state
        .production_commitments
        .extend(work.production_commitments);
}

fn add_receiving_dispatch(
    catalog: &mut MaterialCatalogDefinition,
    state: &mut MaterialCircuitState,
) {
    let supplier = state.orders[0].buyer_site_id;
    let buyer = SiteId::from_bytes([15; 32]);
    let destination = LogisticsNodeId::from_bytes([14; 32]);
    let route = RouteId::from_bytes([12; 32]);
    let corridor = CorridorId::from_bytes([13; 32]);
    let order = OrderId::from_bytes([16; 32]);
    catalog.site_logistics_nodes.push(SiteLogisticsNode {
        site_id: buyer,
        node_id: destination,
    });
    state.route_stage_capacities.push(RouteStageCapacity {
        route_id: route,
        stage_index: 0,
        corridor_id: corridor,
    });
    catalog.route_stages.push(RouteStage {
        route_id: route,
        stage_index: 0,
        from_node_id: catalog.route_stages[1].to_node_id,
        to_node_id: destination,
        travel_periods: 1,
        loss_ppm: 0,
    });
    catalog.supplier_routes.push(SupplierRoute {
        transport_kind: SupplierTransport::Staged,
        supplier_site_id: supplier,
        buyer_site_id: buyer,
        route_id: route,
        ..catalog.supplier_routes[0].clone()
    });
    state.orders.push(OrderRow {
        order_id: order,
        supplier_site_id: supplier,
        buyer_site_id: buyer,
        ordered: 4,
        ..state.orders[0].clone()
    });
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: corridor,
        period: 3,
        available_grams: 4,
    });
}

fn assert_intermediate_transit_loss(intermediate: &Pair) {
    assert_eq!(intermediate.2.losses.len(), 1);
    assert_eq!(intermediate.2.losses[0].quantity, 25);
    assert_eq!(intermediate.2.arrivals.len(), 0);
    assert_eq!(intermediate.2.deliveries.len(), 0);
    assert_eq!(intermediate.2.realizations.len(), 0);
    assert_eq!(intermediate.1.freight.len(), 1);
    assert_eq!(intermediate.1.freight[0].current_stage_index, 1);
    assert_eq!(intermediate.1.freight[0].quantity, 75);
    let intermediate_balance = complete(intermediate);
    let supplier = site_row(&intermediate_balance, 1);
    assert_eq!(
        (supplier.opening, supplier.dispatched, supplier.closing),
        (0, 0, 0)
    );
    assert_eq!(site_row(&intermediate_balance, 4).arrivals, 0);
    conserved(&intermediate_balance);
}

#[test]
fn intermediate_loss_then_final_arrival_preserves_same_principal_work_and_dispatch() {
    let dispatched = pair(two_leg_work_state());
    assert_eq!(dispatched.2.dispatches.len(), 1);
    assert_eq!(dispatched.2.dispatches[0].quantity, 100);
    assert_eq!(dispatched.2.dispatches[0].final_arrival_period, 3);
    conserved(&complete(&dispatched));

    let intermediate = then(&dispatched);
    assert_intermediate_transit_loss(&intermediate);

    let arrival = then(&intermediate);
    assert_eq!(arrival.2.losses.len(), 0);
    assert_eq!(arrival.2.arrivals.len(), 1);
    assert_eq!(arrival.2.arrivals[0].quantity, 75);
    assert_eq!(arrival.2.production.len(), 1);
    assert_eq!(arrival.2.production[0].produced_batches, 1);
    assert_eq!(arrival.2.dispatches.len(), 1);
    assert_eq!(arrival.2.dispatches[0].quantity, 4);
    let balance = complete(&arrival);
    let receiver = site_row(&balance, 4);
    assert_eq!(
        (
            receiver.opening,
            receiver.arrivals,
            receiver.produced,
            receiver.consumed,
            receiver.dispatched,
            receiver.closing
        ),
        (7, 75, 2, 1, 4, 79),
    );
    assert_eq!(
        receiver.unit_id,
        michigan_economy::digest_hex(&UnitId::from_bytes([3; 32]).as_bytes())
    );
    assert_eq!(arrival.1.freight.len(), 1);
    assert_eq!(
        arrival.1.freight[0].source_site_id,
        SiteId::from_bytes([4; 32])
    );
    assert_eq!(arrival.1.freight[0].quantity, 4);
    conserved(&balance);
}

#[test]
fn arrival_family_retains_multiplicity_without_counting_delivery_or_realization_again() {
    let mut received = then(&pair(freight_state(0)));
    let baseline = complete(&received);
    let mut extra = received.2.arrivals[0].clone();
    extra.quantity = 40;
    received.2.arrivals[0].quantity = 60;
    received.2.arrivals.push(extra);
    // Arrival rows do not carry lot IDs. Their per-order quantity is additive;
    // receipt-family identity is verified before this accounting boundary.
    assert_eq!(complete(&received), baseline);
    let buyer = site_row(&baseline, 4);
    assert_eq!((buyer.arrivals, buyer.closing), (100, 100));
}

fn michigan_period(preset: MichiganDeliveryPreset, period: u64) -> Pair {
    let mut session = MichiganContentPreset::new_campaign(preset)
        .create_foundation(&crate::test_support::catalog())
        .expect("the authored catalog builds the foundation")
        .into_session()
        .expect("the fixture opens a session");
    for tick in 1..=period {
        let actions = OrderedPracticeActionBatch::empty(
            session.graph_session().session_identity().clone(),
            tick,
        )
        .expect("the empty authored batch constructs");
        let next = session
            .prepare_advance(&actions)
            .expect("the session prepares the authored advance");
        if tick == period {
            return (
                session.material().state().clone(),
                next.material().register().state().clone(),
                material_world::decode_material_receipts(next.material().receipt_bytes())
                    .expect("the canonical bytes decode into the declared type"),
                session.catalog().clone(),
            );
        }
        session
            .commit_prepared_and_publish(&mut CollectingSink::default(), next, |_, _| {
                Ok::<_, ()>(ReplayCommitDisposition::Committed)
            })
            .expect("the prepared period commits");
    }
    panic!("fixture requires a completed period");
}

#[test]
fn delivery_twins_explain_downstream_input_use_and_preserve_unrelated_food() {
    let standard = michigan_period(MichiganDeliveryPreset::Standard, 3);
    let delayed = michigan_period(MichiganDeliveryPreset::Delayed, 3);
    let a = balance::project_material_balance(
        &crate::test_support::catalog(),
        &standard.3,
        &standard.1,
        Some(&standard.0),
        Some(&standard.2),
    )
    .expect("the fixture projection accepts the authored input")
    .expect("the nested fixture result is present");
    let b = balance::project_material_balance(
        &crate::test_support::catalog(),
        &delayed.3,
        &delayed.1,
        Some(&delayed.0),
        Some(&delayed.2),
    )
    .expect("the fixture projection accepts the authored input")
    .expect("the nested fixture result is present");
    let catalog = crate::test_support::catalog();
    let macomb = michigan_economy::digest_hex(
        &catalog
            .site("macomb-fabricated-metal")
            .expect("the fixture catalog holds the addressed site")
            .id()
            .as_bytes(),
    );
    assert!(a
        .rows
        .iter()
        .any(|row| row.site_id == macomb && row.consumed > 0));
    assert!(b
        .rows
        .iter()
        .filter(|row| row.site_id == macomb)
        .all(|row| row.consumed == 0));
    for site in catalog.sites().iter().filter(|site| site.naics == "311") {
        let id = michigan_economy::digest_hex(&site.id().as_bytes());
        assert_eq!(
            a.rows
                .iter()
                .filter(|row| row.site_id == id)
                .collect::<Vec<_>>(),
            b.rows
                .iter()
                .filter(|row| row.site_id == id)
                .collect::<Vec<_>>(),
        );
    }
    conserved(&a);
    conserved(&b);
    // Reading a later pair does not alter a historical account or its inputs.
    let original = standard.clone();
    let later = michigan_period(MichiganDeliveryPreset::Standard, 4);
    conserved(&complete(&later));
    assert_eq!(standard, original);
    assert_eq!(
        balance::project_material_balance(
            &crate::test_support::catalog(),
            &standard.3,
            &standard.1,
            Some(&standard.0),
            Some(&standard.2)
        )
        .expect("the fixture projection accepts the authored input"),
        Some(a)
    );
}

#[test]
fn widened_equality_accepts_valid_turnover_larger_than_u64() {
    let actual = pair(production_state(&[(10, 1, 1, u64::MAX)], u64::MAX));
    let balance = complete(&actual);
    let row = &balance.rows[0];
    assert_eq!(
        (row.opening, row.produced, row.consumed, row.closing),
        (u64::MAX, u64::MAX, u64::MAX, u64::MAX)
    );
    assert!(row.opening.checked_add(row.produced).is_none());
    conserved(&balance);
}

fn refuses_unchanged(pair: &Pair, error: ProductionProjectionError) {
    let before = pair.clone();
    assert_eq!(project(pair), Err(error));
    assert_eq!(
        pair, &before,
        "projection refusal never mutates committed inputs"
    );
}

#[test]
fn products_and_shared_component_sums_refuse_overflow() {
    let mut multiplication = pair(production_state(&[(10, 1, 1, 2)], 10));
    let mut definition = multiplication.3.clone().into_definition();
    definition.process_outputs[0].quantity_per_batch = u64::MAX;
    multiplication.3 = MaterialCatalog::try_new(definition).expect("valid definitions");
    refuses_unchanged(&multiplication, ProductionProjectionError::Arithmetic);
    let mut addition = pair(production_state(&[(10, 1, 1, 1), (11, 1, 1, 1)], 10));
    let mut definition = addition.3.clone().into_definition();
    for output in &mut definition.process_outputs {
        output.quantity_per_batch = u64::MAX / 2 + 1;
    }
    addition.3 = MaterialCatalog::try_new(definition).expect("valid definitions");
    refuses_unchanged(&addition, ProductionProjectionError::Arithmetic);
    let mut arrivals = then(&pair(freight_state(0)));
    arrivals.2.arrivals[0].quantity = u64::MAX;
    arrivals.2.arrivals.push(arrivals.2.arrivals[0].clone());
    refuses_unchanged(&arrivals, ProductionProjectionError::Arithmetic);
}

#[test]
fn incomplete_or_nonadjacent_history_is_never_a_zero_account() {
    let actual = pair(production_state(&[(10, 1, 1, 2)], 10));
    for (prior, receipt) in [
        (None, None),
        (Some(&actual.0), None),
        (None, Some(&actual.2)),
    ] {
        assert_eq!(
            balance::project_with_labels(&actual.3, &actual.1, prior, receipt, None, |_, _| None),
            Err(ProductionProjectionError::History)
        );
    }
    let mut wrong = actual.clone();
    wrong.2.resolve_tick += 1;
    refuses_unchanged(&wrong, ProductionProjectionError::History);
    let mut wrong = actual;
    wrong.1.period += 1;
    refuses_unchanged(&wrong, ProductionProjectionError::History);
}

#[test]
fn production_family_and_recipe_or_inventory_mismatches_refuse() {
    let actual = pair(production_state(&[(10, 1, 1, 2)], 10));
    for case in 0..9 {
        let mut changed = actual.clone();
        match case {
            0 => changed.2.production.clear(),
            1 => changed.2.production.push(changed.2.production[0].clone()),
            2 => changed.2.production[0].site_id = SiteId::from_bytes([99; 32]),
            3 => changed.2.production[0].process_id = ProcessId::from_bytes([99; 32]),
            4 => changed.2.production[0].planned_batches += 1,
            5 => {
                let mut d = changed.3.clone().into_definition();
                d.process_outputs[0].quantity_per_batch += 1;
                changed.3 = MaterialCatalog::try_new(d).expect("valid definitions");
            }
            6 => {
                let mut d = changed.3.clone().into_definition();
                d.input_coefficients[0].quantity_per_batch += 1;
                changed.3 = MaterialCatalog::try_new(d).expect("valid definitions");
            }
            7 => changed.1.inventory[0].quantity += 1,
            _ => changed.0.inventory.push(changed.0.inventory[0].clone()),
        }
        refuses_unchanged(&changed, ProductionProjectionError::State);
    }
}

#[test]
fn every_transport_family_must_match_exact_order_and_lot_evidence() {
    let dispatch = pair(freight_state(250_000));
    for case in 0..5 {
        let mut changed = dispatch.clone();
        match case {
            0 => changed.2.dispatches.clear(),
            1 => changed.2.dispatches.push(changed.2.dispatches[0].clone()),
            2 => changed.2.dispatches[0].route_id = RouteId::from_bytes([99; 32]),
            3 => changed.2.dispatches[0].quantity -= 1,
            _ => changed.1.orders[0].unit_id = UnitId::from_bytes([99; 32]),
        }
        refuses_unchanged(&changed, ProductionProjectionError::State);
    }
    check_arrival_refusals(&then(&dispatch));
}

fn check_arrival_refusals(arrival: &Pair) {
    for case in 0..9 {
        let mut changed = arrival.clone();
        match case {
            0 => changed.2.arrivals.clear(),
            1 => changed.2.deliveries.clear(),
            2 => changed.2.realizations.clear(),
            3 => changed.2.losses.clear(),
            4 => changed.2.losses[0].route_id = RouteId::from_bytes([99; 32]),
            5 => changed.2.losses.push(changed.2.losses[0].clone()),
            6 => changed.2.arrivals[0].order_id = OrderId::from_bytes([99; 32]),
            7 => changed.2.deliveries[0].quantity += 1,
            _ => changed.2.arrivals[0].quantity = 0,
        }
        refuses_unchanged(&changed, ProductionProjectionError::State);
    }
}

#[test]
fn unknown_unit_metadata_refuses_instead_of_inventing_a_label() {
    let (mut catalog, mut state) = empty_state();
    state.inventory.push(stock(1, 2, 3, 9));
    catalog.commodities.push(CommodityDefinition {
        good_id: GoodId::from_bytes([2; 32]),
        unit_id: UnitId::from_bytes([3; 32]),
        kind: CommodityKind::Storable { grams_per_unit: 1 },
    });
    let (prior, current, receipt, catalog) = pair((catalog, state));
    assert_eq!(
        balance::project_with_labels(
            &catalog,
            &current,
            Some(&prior),
            Some(&receipt),
            None,
            |_, _| { None }
        ),
        Err(ProductionProjectionError::Content)
    );
    assert_eq!(
        balance::project_material_balance(
            &crate::test_support::catalog(),
            &catalog,
            &current,
            Some(&prior),
            Some(&receipt)
        ),
        Err(ProductionProjectionError::Content)
    );
}

fn retail_state() -> Parts {
    use babylon_material_circuit::{
        CommodityDefinition, CorridorCapacity, FinalDemandOrder, FinalDemandPrincipal,
        FinalDemandPrincipalId, MerchantHandling, MerchantHandlingCoefficient, MerchantRole,
    };
    let (_, mut state) = empty_state();
    let source = crate::test_support::catalog();
    let mut catalog = MaterialCatalogDefinition {
        market_clearing: None,
        capacity_policy: CapacitySupply::FiniteSchedule,
        site_logistics_nodes: vec![],
        process_outputs: vec![],
        input_coefficients: vec![],
        trades: vec![],
        labor_coefficients: vec![],
        commodities: vec![],
        supplier_routes: vec![],
        route_stages: vec![],
        merchants: vec![],
        handling_coefficients: vec![],
        company_portfolios: None,
        company_payouts: vec![],
        maintenance_binding: None,
        aid_mandates: vec![],
        household_time_policy: vec![],
        service_inputs: vec![],
        household_needs: vec![],
    };
    let good = source
        .good("meal")
        .expect("the fixture catalog holds the addressed good");
    let inventory = InventoryRow {
        good_id: good.id(),
        unit_id: good.unit_id(),
        ..stock(1, 2, 3, 10)
    };
    let labor_unit_id = UnitId::from_bytes([4; 32]);
    let capacity_id = source.corridors()[0].id();
    let demand_principal_id = FinalDemandPrincipalId::from_bytes([6; 32]);
    catalog.site_logistics_nodes.push(SiteLogisticsNode {
        site_id: inventory.site_id,
        node_id: LogisticsNodeId::from_bytes([7; 32]),
    });
    catalog.commodities.push(CommodityDefinition {
        good_id: inventory.good_id,
        unit_id: inventory.unit_id,
        kind: babylon_material_circuit::CommodityKind::Storable { grams_per_unit: 10 },
    });
    catalog.merchants.push(MerchantHandling {
        site_id: inventory.site_id,
        location: "county:26163"
            .parse()
            .expect("the authored literal parses as the declared type"),
        role: MerchantRole::Retail,
        capacity_id,
        labor_unit_id,
    });
    catalog
        .handling_coefficients
        .push(MerchantHandlingCoefficient {
            site_id: inventory.site_id,
            good_id: inventory.good_id,
            unit_id: inventory.unit_id,
            hours_per_unit: 2,
            units: 1,
        });
    state.final_demand_principals.push(FinalDemandPrincipal {
        id: demand_principal_id,
        location: "county:26163"
            .parse()
            .expect("the authored literal parses as the declared type"),
    });
    state.final_demand_orders.push(FinalDemandOrder {
        order_id: OrderId::from_bytes([8; 32]),
        retailer_site_id: inventory.site_id,
        demand_principal_id,
        good_id: inventory.good_id,
        unit_id: inventory.unit_id,
        ordered: 10,
        fulfilled: 0,
    });
    state.labor.push(LaborCapacityRow {
        site_id: inventory.site_id,
        unit_id: labor_unit_id,
        period: 1,
        available: 6,
    });
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: capacity_id,
        period: 1,
        available_grams: 100,
    });
    state.inventory.push(inventory);
    (catalog, state)
}

#[test]
fn retail_final_handoff_has_a_distinct_committed_stock_sink() {
    let committed = pair(retail_state());
    assert_eq!(committed.2.local_fulfillments[0].quantity, 3);
    assert_eq!(committed.2.dispatches.len(), 0);
    assert_eq!(committed.2.arrivals.len(), 0);
    let balance = complete(&committed);
    let retailer = site_row(&balance, 1);
    assert_eq!(
        (
            retailer.opening,
            retailer.final_demand_fulfilled,
            retailer.closing
        ),
        (10, 3, 7)
    );
    assert_eq!(
        (
            retailer.arrivals,
            retailer.dispatched,
            retailer.local_received,
            retailer.local_transferred
        ),
        (0, 0, 0, 0)
    );
}

#[test]
fn local_internal_transfer_moves_same_native_stock_without_physical_arrival() {
    let (mut catalog, mut state) = freight_state(0);
    catalog.supplier_routes[0].transport_kind = SupplierTransport::Local;
    catalog.route_stages.clear();
    state.route_stage_capacities.clear();
    state.corridor_capacities.clear();
    let committed = pair((catalog, state));
    assert_eq!(committed.2.local_transfers[0].quantity, 100);
    assert_eq!(committed.2.dispatches.len(), 0);
    assert_eq!(committed.2.arrivals.len(), 0);
    assert_eq!(committed.1.freight.len(), 0);
    let balance = complete(&committed);
    assert_eq!(
        (
            site_row(&balance, 1).local_transferred,
            site_row(&balance, 1).closing
        ),
        (100, 0)
    );
    assert_eq!(
        (
            site_row(&balance, 4).local_received,
            site_row(&balance, 4).closing
        ),
        (100, 100)
    );
    conserved(&balance);
    for mutate in [
        |pair: &mut Pair| {
            pair.2.local_transfers.clear();
        },
        |pair: &mut Pair| {
            pair.2.local_transfers[0].quantity -= 1;
        },
        |pair: &mut Pair| {
            pair.2.local_transfers[0].buyer_site_id = SiteId::from_bytes([99; 32]);
        },
        |pair: &mut Pair| {
            pair.2
                .local_transfers
                .push(pair.2.local_transfers[0].clone());
        },
        |pair: &mut Pair| {
            pair.1.orders[0].delivered -= 1;
        },
    ] {
        let mut changed = committed.clone();
        mutate(&mut changed);
        refuses_unchanged(&changed, ProductionProjectionError::State);
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "`finite_fulfillment_and_quiet_successor_reconcile_handling_work_stock_and_mass` keeps one authored boundary's fixture and assertions together"
)]
fn finite_fulfillment_and_quiet_successor_reconcile_handling_work_stock_and_mass() {
    let catalog = crate::test_support::catalog();
    let (material, mut state) = retail_state();
    let material = MaterialCatalog::try_new(material).expect("valid definitions");
    state.final_demand_orders[0].ordered = 3;
    let foundation = super::super::merchants::project_merchants(
        &catalog,
        &material,
        &state,
        None,
        None,
        &OrderHistory::final_from_state(&state),
    )
    .expect("the fixture projection accepts the authored input");
    assert!(foundation.0[0].completed.is_none());
    assert!(foundation.1[0].completed.is_none());
    let completed = pair((material, state));
    let balances = complete(&completed);
    conserved(&balances);
    let (handling, demand) = super::super::merchants::project_merchants(
        &catalog,
        &completed.3,
        &completed.1,
        Some(&completed.0),
        Some(&completed.2),
        &OrderHistory::final_from_state(&completed.1),
    )
    .expect("the fixture projection accepts the authored input");
    let work = handling[0]
        .completed
        .as_ref()
        .expect("the fixture set the optional field before this read");
    assert_eq!(
        (work.needed_hours, work.used_hours, work.handled_grams),
        (6, 6, 30)
    );
    assert_eq!(
        (
            demand[0].ordered,
            demand[0].fulfilled,
            demand[0].outstanding,
            demand[0].retail_stock_on_hand
        ),
        (3, 3, 0, 7)
    );
    let labor = super::super::labor::project_labor_accounts(
        &completed.3,
        &completed.1,
        Some(&completed.0),
        Some(&completed.2),
    )
    .expect("the fixture projection accepts the authored input");
    let time = labor[0]
        .completed
        .as_ref()
        .expect("the fixture set the optional field before this read");
    assert_eq!(
        (
            time.planned,
            time.handling_needed,
            time.handling_used,
            time.used,
            time.unused
        ),
        (0, 6, 6, 6, 0)
    );
    let (capacity, definitions) = super::super::freight::project_freight_capacity_accounts(
        &catalog,
        &completed.3,
        &completed.1,
        Some(&completed.0),
        Some(&completed.2),
    )
    .expect("the fixture projection accepts the authored input");
    let reservation = &capacity[0]
        .completed
        .as_ref()
        .expect("the fixture set the optional field before this read")
        .reservations[0];
    assert_eq!(
        (
            reservation.opening_available_grams,
            reservation.newly_reserved_grams,
            reservation.remaining_available_grams
        ),
        (100, 30, 70)
    );
    assert!(definitions
        .iter()
        .find(|d| d.id == reservation.orders[0])
        .expect("the fixture holds the searched element")
        .order
        .route_id
        .is_none());
    let quiet = then(&completed);
    let (handling, demand) = super::super::merchants::project_merchants(
        &catalog,
        &quiet.3,
        &quiet.1,
        Some(&quiet.0),
        Some(&quiet.2),
        &OrderHistory::final_from_state(&quiet.1),
    )
    .expect("the fixture projection accepts the authored input");
    assert_eq!(
        handling[0]
            .completed
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .used_hours,
        0
    );
    assert_eq!(
        demand[0]
            .completed
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .newly_fulfilled,
        0
    );
    assert_eq!(demand[0].retail_stock_on_hand, 7);
    assert_eq!(site_row(&complete(&quiet), 1).final_demand_fulfilled, 0);
    conserved(&complete(&quiet));
}

#[test]
fn completed_local_fulfillment_and_handling_require_exact_receipt_identity() {
    let catalog = crate::test_support::catalog();
    let committed = pair(retail_state());
    for mutate in [
        |pair: &mut Pair| {
            pair.2.local_fulfillments.clear();
        },
        |pair: &mut Pair| {
            pair.2.local_fulfillments[0].quantity -= 1;
        },
        |pair: &mut Pair| {
            pair.2.local_fulfillments[0].unit_id = UnitId::from_bytes([99; 32]);
        },
        |pair: &mut Pair| {
            pair.2
                .local_fulfillments
                .push(pair.2.local_fulfillments[0].clone());
        },
        |pair: &mut Pair| {
            pair.1.final_demand_orders[0].fulfilled += 1;
        },
    ] {
        let mut changed = committed.clone();
        mutate(&mut changed);
        refuses_unchanged(&changed, ProductionProjectionError::State);
    }
    for mutate in [
        |pair: &mut Pair| {
            pair.2.handling.clear();
        },
        |pair: &mut Pair| {
            pair.2.handling[0].needed_hours += 1;
        },
        |pair: &mut Pair| {
            pair.2.handling[0].used_hours += 1;
        },
        |pair: &mut Pair| {
            pair.2.handling[0].handled_quantity += 1;
        },
        |pair: &mut Pair| {
            pair.2.handling[0].site_id = SiteId::from_bytes([99; 32]);
        },
        |pair: &mut Pair| {
            pair.2.handling.push(pair.2.handling[0].clone());
        },
    ] {
        let mut changed = committed.clone();
        mutate(&mut changed);
        assert!(matches!(
            super::super::merchants::project_merchants(
                &catalog,
                &changed.3,
                &changed.1,
                Some(&changed.0),
                Some(&changed.2),
                &OrderHistory::final_from_state(&changed.1),
            ),
            Err(ProductionProjectionError::State)
        ));
    }
}

fn maintenance_opening() -> Parts {
    let (mut catalog, mut state) = production_state(&[(4, 1, 2, 2)], 10);
    catalog.input_coefficients[0].good_id = GoodId::from_bytes([21; 32]);
    state.inventory[0].good_id = GoodId::from_bytes([21; 32]);
    catalog.commodities.push(CommodityDefinition {
        good_id: GoodId::from_bytes([21; 32]),
        unit_id: UnitId::from_bytes([3; 32]),
        kind: CommodityKind::Storable { grams_per_unit: 1 },
    });
    let provider = SiteId::from_bytes([20; 32]);
    let binding = babylon_material_circuit::MaintenanceBinding {
        provider_site_id: provider,
        consumer_process_id: ProcessId::from_bytes([4; 32]),
        spare_good_id: GoodId::from_bytes([2; 32]),
        spare_unit_id: UnitId::from_bytes([3; 32]),
        labor_unit_id: UnitId::from_bytes([4; 32]),
        spare_units_per_job: 1,
        labor_units_per_job: 2,
        enabled_batches_per_job: 1,
        maximum_jobs_per_period: 2,
    };
    catalog.site_logistics_nodes.push(SiteLogisticsNode {
        site_id: provider,
        node_id: LogisticsNodeId::from_bytes([3; 32]),
    });
    state.inventory.push(stock(20, 2, 3, 3));
    state.labor.push(LaborCapacityRow {
        site_id: provider,
        unit_id: binding.labor_unit_id,
        period: 1,
        available: 6,
    });
    state.maintenance_service = Some(babylon_material_circuit::MaintenanceService {
        period: 1,
        available_batches: 2,
    });
    catalog.maintenance_binding = Some(binding);
    let mut future = state.capacities.clone();
    for capacity in &mut future {
        capacity.period = 2;
    }
    state.capacities.extend(future);
    (catalog, state)
}

#[test]
fn maintenance_spare_parts_close_as_their_own_exact_stock_debit() {
    let (catalog, state) = maintenance_opening();
    let provider = SiteId::from_bytes([20; 32]);
    let pair = pair((catalog, state));
    let balance = complete(&pair);
    let row = balance
        .rows
        .iter()
        .find(|row| row.site_id == michigan_economy::digest_hex(&provider.as_bytes()))
        .expect("the fixture holds the searched element");
    let encoded = serde_json::to_value(row).expect("the value serializes to JSON");
    assert_eq!(encoded["maintenance_consumed"], 2);
    assert_eq!((row.opening, row.consumed, row.closing), (3, 0, 1));
    let mut damaged = pair.clone();
    damaged
        .2
        .maintenance
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .consumed_spare_parts += 1;
    assert!(project(&damaged).is_err());
}

#[test]
fn recurring_eight_period_control_preserves_balances_after_order_retirement() {
    use babylon_material_circuit::CircuitAccounting;
    let (mut catalog, mut state) = super::super::recurring_fixture::materials();
    for period in 1..=8 {
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            panic!("monetary")
        };
        economy
            .recurring
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .household_purchases[0]
            .enabled = ![3, 4].contains(&period);
        let pair = pair((catalog, state));
        let balance = complete(&pair);
        conserved(&balance);
        assert_eq!(balance.period, period);
        assert_eq!(pair.1.final_demand_orders.len(), 0);
        state = pair.1;
        catalog = pair.3;
    }
}

#[test]
fn recurring_principals_refuse_missing_duplicate_or_unfunded_admission_claims() {
    let valid = pair(super::super::recurring_fixture::materials());
    for change in [
        |pair: &mut Pair| {
            pair.2.household_demand.clear();
        },
        |pair: &mut Pair| {
            pair.2
                .household_demand
                .push(pair.2.household_demand[0].clone());
        },
        |pair: &mut Pair| {
            pair.2.household_demand[0].order_id = OrderId::from_bytes([99; 32]);
        },
        |pair: &mut Pair| {
            pair.2.household_demand[0].expired_quantity += 1;
        },
        |pair: &mut Pair| {
            pair.2.procurement.clear();
        },
        |pair: &mut Pair| {
            pair.2.procurement[0].supplier_site_id = SiteId::from_bytes([99; 32]);
        },
        |pair: &mut Pair| {
            pair.2.money_transfers.retain(|row| {
                !matches!(
                    row.purpose,
                    babylon_material_circuit::MoneyTransferPurpose::PurchaseReservation(_)
                )
            });
        },
        |pair: &mut Pair| {
            pair.1.orders.remove(0);
        },
    ] {
        let mut damaged = valid.clone();
        change(&mut damaged);
        assert!(project(&damaged).is_err());
    }
}

#[test]
fn retired_monetary_arrivals_require_delivery_and_realization_receipts() {
    let first = pair(super::super::recurring_fixture::materials());
    let valid = then(&first);
    complete(&valid);
    let mut damaged = valid.clone();
    assert_ne!(damaged.2.realizations.len(), 0);
    damaged.2.realizations.clear();
    assert!(validate(&damaged).is_err());
    damaged = valid.clone();
    damaged.2.deliveries.clear();
    assert!(project(&damaged).is_err());
    let mut fake_cash = valid.clone();
    let babylon_material_circuit::CircuitAccounting::Monetary(economy) =
        &mut fake_cash.1.accounting
    else {
        panic!("monetary")
    };
    let mut snapshot = economy.book.snapshot();
    snapshot.accounts[0].cash = babylon_kernel::currency::Currency::from_micro_units(
        snapshot.accounts[0].cash.micro_units() + 1,
    );
    economy.book = babylon_material_circuit::MonetaryBook::from_snapshot(snapshot)
        .expect("the snapshot admits the derived value");
    assert!(validate(&fake_cash).is_err());
}

#[test]
fn household_stock_conservation_distinguishes_delivery_consumption_and_expiry() {
    let valid = pair(super::super::recurring_fixture::materials());
    let project_household = |pair: &Pair| {
        super::super::households::project_with_labels(
            &pair.3,
            &pair.1,
            Some(&pair.0),
            Some(&pair.2),
            |good, unit| {
                Some((
                    michigan_economy::digest_hex(&good.as_bytes()),
                    michigan_economy::digest_hex(&unit.as_bytes()),
                ))
            },
        )
    };
    let rows =
        project_household(&valid).expect("the fixture projection accepts the authored input");
    assert_eq!((rows[0].household_count, rows[0].person_count), (2, 4));
    let done = rows[0]
        .completed
        .as_ref()
        .expect("the fixture set the optional field before this read");
    assert_eq!(
        (
            done.opening_stock,
            done.received,
            done.consumed,
            done.closing_stock
        ),
        (8, 4, 4, 8)
    );
    let (catalog, mut scarce) = super::super::recurring_fixture::materials();
    scarce
        .inventory
        .iter_mut()
        .find(|row| {
            row.site_id == SiteId::from_bytes([3; 32]) && row.good_id == GoodId::from_bytes([2; 32])
        })
        .expect("the fixture holds the searched element")
        .quantity = 2;
    let scarce = pair((catalog, scarce));
    complete(&scarce);
    let rows =
        project_household(&scarce).expect("the fixture projection accepts the authored input");
    let partial = rows[0]
        .completed
        .as_ref()
        .expect("the fixture set the optional field before this read");
    assert_eq!(
        (
            partial.admitted,
            partial.fulfilled,
            partial.expired,
            partial.received,
            partial.consumed,
            partial.closing_stock
        ),
        (4, 2, 2, 2, 4, 6)
    );
    let mut damaged = valid.clone();
    damaged.2.household_consumption[0].consumed_quantity -= 1;
    assert!(project_household(&damaged).is_err());
    assert!(validate(&damaged).is_err());
    damaged = valid.clone();
    damaged.2.household_consumption.clear();
    assert!(project_household(&damaged).is_err());
    assert!(validate(&damaged).is_err());
    damaged = valid.clone();
    damaged
        .2
        .household_consumption
        .push(damaged.2.household_consumption[0].clone());
    assert!(project_household(&damaged).is_err());
    assert!(validate(&damaged).is_err());
}

#[test]
fn underfunded_maintenance_uses_paid_hours_instead_of_all_available_people_time() {
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        AccountId, CashAccount, CircuitAccounting, EmploymentTerms, FinalDemandPrincipal,
        FinalDemandPrincipalId, MonetaryBook, MonetaryCircuit,
    };
    let (mut catalog, mut state) = maintenance_opening();
    catalog.site_logistics_nodes.push(SiteLogisticsNode {
        site_id: SiteId::from_bytes([1; 32]),
        node_id: LogisticsNodeId::from_bytes([1; 32]),
    });
    let payee = FinalDemandPrincipalId::from_bytes([50; 32]);
    state.final_demand_principals.push(FinalDemandPrincipal {
        id: payee,
        location: "county:26163"
            .parse()
            .expect("the authored literal parses as the declared type"),
    });
    let mut accounts: Vec<_> = catalog
        .site_logistics_nodes
        .iter()
        .map(|row| CashAccount {
            id: AccountId::Site(row.site_id),
            cash: Currency::from_micro_units(0),
        })
        .collect();
    accounts.push(CashAccount {
        id: AccountId::Household(payee),
        cash: Currency::from_micro_units(0),
    });
    let keys: BTreeSet<_> = state
        .labor
        .iter()
        .map(|row| (row.site_id, row.unit_id))
        .collect();
    let employment = keys
        .into_iter()
        .map(|(site_id, unit_id)| EmploymentTerms {
            member_id: StaffingMemberId::from_bytes((site_id).as_bytes()),
            site_id,
            unit_id,
            payee,
            compensation: LaborCompensation::Wage(Currency::from_micro_units(1)),
        })
        .collect();
    state.accounting = CircuitAccounting::Monetary(Box::new({
        let book = MonetaryBook::open(accounts).expect("the fixture opens the authored source");
        MonetaryCircuit {
            aid: AidBook::default(),
            household_time: HouseholdTimeAccounting::NotModeled,
            financial: FinancialInstitutions::empty(),
            member_labor: state
                .labor
                .iter()
                .map(|row| babylon_material_circuit::MemberLaborCapacityRow {
                    member_id: StaffingMemberId::from_bytes(row.site_id.as_bytes()),
                    period: row.period,
                    available_hours: row.available,
                })
                .collect(),
            costs: babylon_material_circuit::HistoricalCostBook::open(
                &book,
                state
                    .inventory
                    .iter()
                    .map(|row| babylon_material_circuit::StockCarryingValue {
                        owner: AccountId::Site(row.site_id),
                        good_id: row.good_id,
                        unit_id: row.unit_id,
                        amount: Currency::from_micro_units(0),
                    })
                    .collect(),
                vec![],
                vec![],
                vec![],
            )
            .expect("the fixture opens the authored source"),
            book,
            recurring: None,
            employment,
        }
    }));
    let valid = pair((catalog, state));
    assert_eq!(
        valid
            .2
            .maintenance
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .available_labor_hours,
        0
    );
    complete(&valid);
    let mut damaged = valid.clone();
    damaged.2.labor_use.clear();
    assert!(project(&damaged).is_err());
}

#[test]
fn recurring_cumulative_totals_do_not_require_lifetime_order_rows() {
    use babylon_material_circuit::CircuitAccounting;
    let (mut catalog, mut state) = super::super::recurring_fixture::materials();
    let mut history = OrderHistory::default();
    let mut last = Vec::new();
    for period in 1..=8 {
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            panic!("monetary")
        };
        economy
            .recurring
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .household_purchases[0]
            .enabled = ![3, 4].contains(&period);
        let valid = pair((catalog, state));
        let orders = validate(&valid).expect("the authored fixture satisfies the rule");
        record(&mut history, &valid, &orders);
        let facts = facts(&valid)
            .expect("the fixture call `completed_facts` succeeds for the authored inputs");
        last = super::super::merchants::project_final_with_labels(
            &valid.3,
            &valid.1,
            Some((&valid.0, &facts)),
            &history,
            |good, unit| {
                Some((
                    michigan_economy::digest_hex(&good.as_bytes()),
                    michigan_economy::digest_hex(&unit.as_bytes()),
                ))
            },
        )
        .expect("the fixture projection accepts the authored input");
        assert_eq!(last.len(), 1);
        assert!(history.final_orders.len() <= 1);
        assert!(history.retired_final.len() <= 1);
        assert!(history.retired_deliveries.len() <= 2);
        assert!(history.deliveries.len() <= 4);
        assert!(last[0].orders.len() <= 1);
        state = valid.1;
        catalog = valid.3;
    }
    assert_eq!(
        (
            last[0].total_order_count,
            last[0].ordered,
            last[0].fulfilled,
            last[0].expired,
            last[0].outstanding
        ),
        (6, 24, 20, 4, 0)
    );
    assert_eq!(last[0].orders.len(), 1);
}

#[test]
fn actual_service_stages_project_only_durable_inventory_and_refuse_missing_performance() {
    let (catalog, state) = super::super::services_fixture::materials();
    let funded = super::super::services_fixture::funded(&catalog, state);
    let mut evidence = pair((catalog, funded));
    let balance = complete(&evidence);
    conserved(&balance);
    assert_eq!(balance.rows.len(), 2);
    assert_eq!(balance.rows.iter().map(|r| r.consumed).sum::<u64>(), 2);
    assert_eq!(balance.rows.iter().map(|r| r.produced).sum::<u64>(), 1);
    assert!(balance.rows.iter().all(|r| r.good_id
        != michigan_economy::digest_hex(&GoodId::from_bytes([1; 32]).as_bytes())
        && r.good_id != michigan_economy::digest_hex(&GoodId::from_bytes([2; 32]).as_bytes())));
    evidence.2.service_performance.pop();
    assert!(project(&evidence).is_err());
}

/// What the labor records make of the pair's period. Where they admit it, the hours they leave read back as they were.
fn labor(pair: &Pair) -> Result<RecordedLaborPeriod, RecordedLaborError> {
    let register = |state: &MaterialCircuitState| {
        MaterialWorldRegister::try_new(&pair.3, state.period - 1, state.clone())
            .expect("the authored fixture satisfies the constructor invariants")
    };
    let (opening, closing) = (register(&pair.0), register(&pair.1));
    let mut ledger = RecordedLaborLedger::from_foundation(&pair.3, [7; 32], &opening)?;
    let period = ledger.advance(&pair.3, &opening, &closing, &pair.2)?;
    let stored = ledger.checkpoint()?;
    let restored = RecordedLaborLedger::restore_checkpoint(
        &pair.3,
        [7; 32],
        &closing,
        &stored.bytes,
        stored.sha256,
    )?;
    assert_eq!(restored.checkpoint()?, stored);
    Ok(period)
}

#[test]
fn work_done_without_a_good_and_a_service_is_in_the_view_and_the_labor_records() {
    let (catalog, state) = super::super::services_fixture::lacking();
    let opening = super::super::services_fixture::funded(&catalog, state);
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the period closes");
    // A world without a market has no table for these rows in its stored receipts, so they are handed over as they are.
    let receipts = MaterialTickReceipts {
        production: closed.production,
        adjustments: closed.adjustments,
        service_outputs: closed.service_outputs,
        service_performance: closed.service_performance,
        labor_use: closed.labor_use,
        member_labor_use: closed.member_labor_use,
        money_transfers: closed.money_transfers,
        ..crate::test_support::material_receipts(opening.period)
    };
    let evidence = (opening, closed.state, receipts, catalog);
    let id = |byte| [byte; 32];
    let lacked: Vec<_> = evidence
        .2
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::WentWithout(row) => Some((row.process_id, row.good_id, row.units)),
            _ => None,
        })
        .collect();
    // One unit of fuel of the two that two batches take, and the service of the one batch that needs it.
    assert_eq!(
        lacked,
        [
            (ProcessId::from_bytes(id(1)), GoodId::from_bytes(id(4)), 1),
            (ProcessId::from_bytes(id(3)), GoodId::from_bytes(id(2)), 1),
        ]
    );
    let made = |process| {
        evidence
            .2
            .production
            .iter()
            .find(|row| row.process_id == ProcessId::from_bytes(id(process)))
            .map_or(0, |row| row.produced_batches)
    };
    assert_eq!([made(1), made(2), made(3)], [2, 0, 1]);
    validate(&evidence).expect("the period's reader admits work done without a good");
    let balance = complete(&evidence);
    conserved(&balance);
    // The one unit of fuel there was is used; nothing is used that wasn't there.
    assert_eq!(balance.rows.iter().map(|row| row.consumed).sum::<u64>(), 1);
    let records = labor(&evidence).expect("the labor records admit work done without a good");
    let used = |site, good| {
        let stock = LaborNode::site(
            SiteId::from_bytes(id(site)),
            GoodId::from_bytes(id(good)),
            UnitId::from_bytes(id(good)),
        );
        records
            .edges
            .iter()
            .filter(|edge| edge.source == stock)
            .map(|edge| edge.quantity)
            .sum::<u64>()
    };
    assert_eq!([used(1, 4), used(3, 2)], [1, 0]);
    assert_eq!(
        records.opening_recorded_micro_hours + records.direct_micro_hours,
        records.closing_recorded_micro_hours + records.released_micro_hours
    );

    // A lack left out, one too many or one too few is refused by both, so the rows say exactly what happened.
    let changed = |change: &dyn Fn(&mut Vec<AdjustmentReceipt>, usize)| {
        for (at, _) in evidence
            .2
            .adjustments
            .iter()
            .enumerate()
            .filter(|(_, row)| matches!(row, AdjustmentReceipt::WentWithout(_)))
        {
            let mut told = evidence.clone();
            change(&mut told.2.adjustments, at);
            assert!(project(&told).is_err(), "the view admits row {at} changed");
            assert!(
                labor(&told).is_err(),
                "the labor records admit row {at} changed"
            );
        }
    };
    changed(&|rows, at| {
        rows.remove(at);
    });
    changed(&|rows, at| {
        if let AdjustmentReceipt::WentWithout(row) = &mut rows[at] {
            row.units += 1;
        }
    });
    changed(&|rows, at| {
        let twice = rows[at].clone();
        rows.push(twice);
    });
}

#[test]
fn actual_recurring_services_authenticate_paid_household_satisfaction_without_pantry() {
    let (catalog, state) =
        super::super::services_fixture::recurring(super::super::services_fixture::materials());
    let evidence = pair((catalog, state));
    assert_eq!(evidence.2.household_services[0].satisfied_quantity, 1);
    assert_eq!(evidence.2.household_consumption.len(), 0);
    let services = super::super::households::services::project_with_labels(
        &evidence.3,
        &evidence.1,
        Some(&evidence.0),
        Some(&evidence.2),
        |_, _| Some(("Care".into(), "service-period".into())),
    )
    .expect("the fixture projection accepts the authored input");
    assert_eq!(services.len(), 1);
    assert_eq!(
        services[0]
            .completed
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .satisfied,
        1
    );
    assert_eq!(services[0].required_per_period, 1);
    validate(&evidence).expect("the authored fixture satisfies the rule");
    conserved(&complete(&evidence));
}

#[test]
fn actual_installation_and_wear_project_materials_work_and_next_period_capacity() {
    use super::super::{equipment_fixture as f, labor};
    let (mut catalog, mut state) = f::opening();
    for period in 1..=5 {
        let evidence = pair((catalog, state));
        assert_eq!(evidence.0.period, period);
        conserved(&complete(&evidence));
        labor::project_labor_accounts(
            &evidence.3,
            &evidence.1,
            Some(&evidence.0),
            Some(&evidence.2),
        )
        .expect("the fixture projection accepts the authored input");
        if period == 2 {
            assert_eq!(f::equipment_cost(&evidence.1).micro_units(), 30);
            let mut missing = evidence.clone();
            missing.2.installation.clear();
            assert!(project(&missing).is_err());
        }
        if period == 3 {
            assert_eq!(f::position(&evidence.1).cohorts[0].usable_from_period, 4);
        }
        if period == 5 {
            assert_eq!(f::equipment_cost(&evidence.1).micro_units(), 0);
            assert_eq!(f::stock_cost(&evidence.1, f::good(4)).micro_units(), 44);
            assert_eq!(evidence.2.installation_decisions[0].installed_units, 0);
            let mut pre_wear_position = evidence.clone();
            pre_wear_position.2.installation_decisions[0].installed_units = 1;
            pre_wear_position.2.installation_decisions[0].requested_units = 0;
            assert!(pre_wear_position.2.installation_decisions[0]
                .validate()
                .is_ok());
            assert!(project(&pre_wear_position).is_err());
            let mut missing = evidence.clone();
            missing.2.equipment_wear.clear();
            assert!(project(&missing).is_err());
        }
        state = evidence.1;
        catalog = evidence.3;
    }
}

#[test]
fn actual_investment_order_admission_joins_captured_policy_and_real_cash_reservation() {
    let (mut catalog, mut state) = super::super::equipment_fixture::opening();
    super::super::equipment_fixture::configure_investment(&mut catalog, &mut state, 100, 0);
    let mut evidence = pair((catalog, state));
    assert_eq!(evidence.2.investment[0].admitted_units, 1);
    let orders = validate(&evidence).expect("the authored fixture satisfies the rule");
    let mut history = OrderHistory::default();
    record(&mut history, &evidence, &orders);
    assert_eq!(history.deliveries.len(), 1);
    assert!(facts(&evidence).expect("the fixture call `completed_facts` succeeds for the authored inputs").is_empty(),
        "investment admission occurs after the final outbound pass; it is not this close's freight pressure");
    conserved(&complete(&evidence));
    evidence.2.investment[0].order_id = OrderId::from_bytes([255; 32]);
    assert!(validate(&evidence).is_err());
}

#[test]
fn actual_prebooked_service_preserves_accepted_quote_and_authenticates_separate_topup() {
    use babylon_material_circuit::{AccountId, MaterialPurchase, ServiceOrder};
    let (catalog, state) =
        super::super::services_fixture::recurring(super::super::services_fixture::materials());
    let buyer = AccountId::Site(SiteId::from_bytes([2; 32]));
    let provider = SiteId::from_bytes([1; 32]);
    let good = GoodId::from_bytes([1; 32]);
    let unit = UnitId::from_bytes([1; 32]);
    let id = babylon_material_circuit::recurring_service_order_id(1, buyer, provider, good, unit);
    let (state, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &state,
        MaterialPurchase::Service(ServiceOrder {
            order_id: id,
            performance_period: 1,
            provider_site_id: provider,
            buyer,
            good_id: good,
            unit_id: unit,
            quantity: 1,
        }),
        babylon_kernel::currency::Currency::from_micro_units(1),
    )
    .expect("the fixture admits the authored purchase");
    let mut evidence = pair((catalog, state));
    let rows: Vec<_> = evidence
        .2
        .service_performance
        .iter()
        .filter(|r| r.buyer == buyer && r.good_id == good)
        .collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows.iter().map(|r| r.admitted_quantity).sum::<u64>(), 2);
    assert_eq!(
        rows.iter()
            .find(|r| r.order_id == id)
            .expect("the fixture holds the searched element")
            .unit_price
            .micro_units(),
        1
    );
    validate(&evidence).expect("the authored fixture satisfies the rule");
    conserved(&complete(&evidence));
    evidence
        .2
        .service_performance
        .iter_mut()
        .find(|r| r.order_id == id)
        .expect("the fixture holds the searched element")
        .unit_price = babylon_kernel::currency::Currency::from_micro_units(2);
    assert!(validate(&evidence).is_err());
}

#[test]
fn actual_captured_pending_installation_keeps_its_admitted_identity() {
    use babylon_material_circuit::{
        CircuitAccounting, EquipmentAssetId, HistoricalCostBook, InstallationId,
    };
    // A real close produces the pending installation; the captured identity is
    // then carried into the next admitted register exactly once.
    // The authored opening already holds the equipment unit the installation
    // policy starts on the first tick; no purchase configuration is needed.
    let (catalog, state) = super::super::equipment_fixture::opening();
    let started = pair((catalog, state));
    let (catalog, mut state) = (started.3, started.1);
    let original = state.capacity_reservations.equipment.pending[0].id;
    let captured = InstallationId::from_bytes([203; 32]);
    state.capacity_reservations.equipment.pending[0].id = captured;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("monetary")
    };
    let mut costs = economy.costs.snapshot();
    costs
        .equipment
        .iter_mut()
        .find(|r| r.asset == EquipmentAssetId::Installation(original))
        .expect("the fixture holds the searched element")
        .asset = EquipmentAssetId::Installation(captured);
    economy.costs =
        HistoricalCostBook::from_snapshot(costs).expect("the snapshot admits the derived value");
    let evidence = pair((catalog, state));
    assert_eq!(evidence.2.installation[0].id, captured);
    assert!(!evidence.2.installation[0].started);
    conserved(&complete(&evidence));
}

#[test]
fn actual_unfunded_household_service_need_remains_visible_without_work_or_purchases() {
    use babylon_material_circuit::CircuitAccounting;
    let (catalog, mut state) =
        super::super::services_fixture::recurring(super::super::services_fixture::materials());
    for row in &mut state.labor {
        row.available = 0;
    }
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("monetary")
    };
    for row in &mut economy.member_labor {
        row.available_hours = 0;
    }
    for row in &mut economy
        .recurring
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .attendance
    {
        row.planned_hours = 0;
    }
    let evidence = pair((catalog, state));
    let rows = super::super::households::services::project_with_labels(
        &evidence.3,
        &evidence.1,
        Some(&evidence.0),
        Some(&evidence.2),
        |_, _| Some(("Care".into(), "service-period".into())),
    )
    .expect("the fixture projection accepts the authored input");
    assert_eq!(rows.len(), 1);
    let done = rows[0]
        .completed
        .as_ref()
        .expect("the fixture set the optional field before this read");
    assert_eq!(
        (done.required, done.admitted, done.satisfied, done.unmet),
        (1, 0, 0, 1)
    );
    conserved(&complete(&evidence));
}

#[test]
fn installation_decision_must_join_current_plan_and_post_wear_position() {
    let evidence = pair(super::super::equipment_fixture::opening());
    assert_ne!(evidence.2.installation_decisions.len(), 0);
    assert!(project(&evidence).is_ok());
    let mut missing = evidence.clone();
    missing.2.installation_decisions.clear();
    assert!(project(&missing).is_err());
    let mut duplicate = evidence.clone();
    duplicate
        .2
        .installation_decisions
        .push(duplicate.2.installation_decisions[0].clone());
    assert!(project(&duplicate).is_err());
    for mutate in [
        |r: &mut InstallationDecisionReceipt| {
            r.captured_plan_batches += 1;
        },
        |r: &mut InstallationDecisionReceipt| {
            r.target_units += 1;
            r.requested_units += 1;
        },
    ] {
        let mut changed = evidence.clone();
        mutate(&mut changed.2.installation_decisions[0]);
        assert!(changed.2.installation_decisions[0].validate().is_ok());
        assert!(project(&changed).is_err());
    }
}

/// Growth out of surplus (ADR463): a business that meant at the last close to have more machines than its plan runs
/// asks for that many, and for no more and no fewer.
#[test]
fn installation_decision_aims_at_the_size_the_business_meant_to_have() {
    let evidence = pair(super::super::equipment_fixture::opening());
    let decision = evidence.2.installation_decisions[0].clone();
    let asks = |size: u64, target: u64| {
        let mut changed = evidence.clone();
        changed
            .0
            .capacity_reservations
            .equipment
            .sizes
            .push(MachineSize {
                process_id: decision.process_id,
                units: size,
            });
        let held = decision.installed_units + decision.pending_units;
        let row = &mut changed.2.installation_decisions[0];
        row.target_units = target;
        row.requested_units = target.saturating_sub(held);
        assert!(row.validate().is_ok());
        project(&changed).is_ok()
    };
    let plan = decision.target_units;
    assert!(asks(plan + 1, plan + 1));
    assert!(!asks(plan + 1, plan));
    assert!(!asks(plan + 1, plan + 2));
    assert!(asks(plan - 1, plan));
}

#[test]
fn installation_decision_joins_captured_pending_before_completion() {
    let evidence = then(&pair(super::super::equipment_fixture::opening()));
    assert_eq!(evidence.2.installation_decisions[0].pending_units, 1);
    assert!(project(&evidence).is_ok());
    for mutate in [
        |r: &mut InstallationDecisionReceipt| {
            r.pending_units += 1;
        },
        |r: &mut InstallationDecisionReceipt| {
            r.installed_units += 1;
        },
    ] {
        let mut changed = evidence.clone();
        mutate(&mut changed.2.installation_decisions[0]);
        assert!(changed.2.installation_decisions[0].validate().is_ok());
        assert!(project(&changed).is_err());
    }
}
