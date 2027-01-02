use babylon_kernel::currency::Currency;
use babylon_material_circuit::AccountId;
use babylon_material_circuit::AidBook;
use babylon_material_circuit::CapacityReservations;
use babylon_material_circuit::CapacitySupply;
use babylon_material_circuit::CashAccount;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::CommodityDefinition;
use babylon_material_circuit::CorridorCapacity;
use babylon_material_circuit::CorridorId;
use babylon_material_circuit::EmploymentTerms;
use babylon_material_circuit::FinalDemandOrder;
use babylon_material_circuit::FinalDemandPrincipal;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::FinancialInstitutions;
use babylon_material_circuit::FundedShift;
use babylon_material_circuit::GoodId;
use babylon_material_circuit::HistoricalCostBook;
use babylon_material_circuit::HouseholdTimeAccounting;
use babylon_material_circuit::InventoryRow;
use babylon_material_circuit::LaborCapacityRow;
use babylon_material_circuit::LaborCompensation;
use babylon_material_circuit::LogisticsNodeId;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialCircuitError;
use babylon_material_circuit::MaterialCircuitState;
use babylon_material_circuit::MaterialPurchase;
use babylon_material_circuit::MemberLaborCapacityRow;
use babylon_material_circuit::MerchantHandling;
use babylon_material_circuit::MerchantHandlingCoefficient;
use babylon_material_circuit::MerchantRole;
use babylon_material_circuit::MonetaryBook;
use babylon_material_circuit::MonetaryCircuit;
use babylon_material_circuit::MoneyTransferPurpose;
use babylon_material_circuit::OrderAccessMode;
use babylon_material_circuit::OrderId;
use babylon_material_circuit::OrderRow;
use babylon_material_circuit::OutboundOrderId;
use babylon_material_circuit::RouteId;
use babylon_material_circuit::RouteStage;
use babylon_material_circuit::RouteStageCapacity;
use babylon_material_circuit::ShiftId;
use babylon_material_circuit::SiteId;
use babylon_material_circuit::SiteLogisticsNode;
use babylon_material_circuit::StaffingMemberId;
use babylon_material_circuit::StockCarryingValue;
use babylon_material_circuit::SupplierRoute;
use babylon_material_circuit::SupplierTransport;
use babylon_material_circuit::UnitId;
use babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS;

fn money(value: i128) -> Currency {
    Currency::from_micro_units(value)
}

fn source() -> SiteId {
    SiteId::from_bytes([1; 32])
}
fn store() -> SiteId {
    SiteId::from_bytes([2; 32])
}
fn household() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([3; 32])
}
fn good() -> GoodId {
    GoodId::from_bytes([4; 32])
}
fn unit() -> UnitId {
    UnitId::from_bytes([5; 32])
}
fn hours() -> UnitId {
    UnitId::from_bytes([6; 32])
}

#[allow(
    clippy::too_many_lines,
    reason = "a conformance scenario builds its whole fixture and asserts the full trajectory in one test"
)]
fn opening() -> (MaterialCatalog, MaterialCircuitState) {
    let route = RouteId::from_bytes([7; 32]);
    let corridor = CorridorId::from_bytes([8; 32]);
    let handling = CorridorId::from_bytes([9; 32]);
    {
        let state = MaterialCircuitState {
            capacity_reservations: CapacityReservations::default(),
            period: 1,
            accounting: CircuitAccounting::Monetary(Box::new({
                let book = MonetaryBook::open(vec![
                    CashAccount {
                        id: AccountId::Site(source()),
                        cash: money(0),
                    },
                    CashAccount {
                        id: AccountId::Site(store()),
                        cash: money(8),
                    },
                    CashAccount {
                        id: AccountId::Household(household()),
                        cash: money(16),
                    },
                ])
                .expect("the fixture opens the authored source");
                MonetaryCircuit {
                    aid: AidBook::default(),

                    household_time: HouseholdTimeAccounting::NotModeled,
                    financial: FinancialInstitutions::empty(),
                    costs: HistoricalCostBook::open(
                        &book,
                        [source(), store()]
                            .into_iter()
                            .map(|owner| StockCarryingValue {
                                owner: AccountId::Site(owner),
                                good_id: good(),
                                unit_id: unit(),
                                amount: money(0),
                            })
                            .collect(),
                        vec![],
                        vec![],
                        vec![],
                    )
                    .expect("the fixture opens the authored source"),
                    book,
                    recurring: None,
                    member_labor: vec![MemberLaborCapacityRow {
                        member_id: StaffingMemberId::from_bytes(store().as_bytes()),
                        period: 1,
                        available_hours: 4,
                    }],
                    employment: vec![EmploymentTerms {
                        member_id: StaffingMemberId::from_bytes(store().as_bytes()),
                        site_id: store(),
                        unit_id: hours(),
                        payee: household(),
                        compensation: LaborCompensation::Wage(money(1)),
                    }],
                }
            })),
            service_connections: vec![],
            service_orders: vec![],
            route_stage_capacities: vec![RouteStageCapacity {
                route_id: route,
                stage_index: 0,
                corridor_id: corridor,
            }],
            inventory: vec![
                InventoryRow {
                    site_id: source(),
                    good_id: good(),
                    unit_id: unit(),
                    quantity: 4,
                },
                InventoryRow {
                    site_id: store(),
                    good_id: good(),
                    unit_id: unit(),
                    quantity: 4,
                },
            ],
            orders: vec![],
            freight: vec![],
            corridor_capacities: vec![
                CorridorCapacity {
                    corridor_id: corridor,
                    period: 1,
                    available_grams: 4,
                },
                CorridorCapacity {
                    corridor_id: handling,
                    period: 1,
                    available_grams: 4,
                },
            ],
            capacities: vec![],
            labor: vec![LaborCapacityRow {
                site_id: store(),
                unit_id: hours(),
                period: 1,
                available: 4,
            }],
            production_commitments: vec![],
            final_demand_principals: vec![FinalDemandPrincipal {
                id: household(),
                location: "county:26163"
                    .parse()
                    .expect("the authored literal parses as the declared type"),
            }],
            final_demand_orders: vec![],
            maintenance_service: None,
        };
        (
            MaterialCatalog::try_new(babylon_material_circuit::MaterialCatalogDefinition {
                market_clearing: None,
                capacity_policy: CapacitySupply::FiniteSchedule,
                site_logistics_nodes: vec![
                    SiteLogisticsNode {
                        site_id: source(),
                        node_id: LogisticsNodeId::from_bytes([1; 32]),
                    },
                    SiteLogisticsNode {
                        site_id: store(),
                        node_id: LogisticsNodeId::from_bytes([2; 32]),
                    },
                ],
                process_outputs: vec![],
                input_coefficients: vec![],
                trades: vec![],
                labor_coefficients: vec![],
                commodities: vec![CommodityDefinition {
                    good_id: good(),
                    unit_id: unit(),
                    kind: babylon_material_circuit::CommodityKind::Storable { grams_per_unit: 1 },
                }],
                supplier_routes: vec![SupplierRoute {
                    buyer_site_id: store(),
                    supplier_site_id: source(),
                    good_id: good(),
                    unit_id: unit(),
                    route_id: route,
                    transport_kind: SupplierTransport::Staged,
                }],
                route_stages: vec![RouteStage {
                    route_id: route,
                    stage_index: 0,
                    from_node_id: LogisticsNodeId::from_bytes([1; 32]),
                    to_node_id: LogisticsNodeId::from_bytes([2; 32]),
                    travel_periods: 1,
                    loss_ppm: 0,
                }],
                merchants: vec![MerchantHandling {
                    site_id: store(),
                    location: "county:26163"
                        .parse()
                        .expect("the authored literal parses as the declared type"),
                    role: MerchantRole::Retail,
                    capacity_id: handling,
                    labor_unit_id: hours(),
                }],
                handling_coefficients: vec![MerchantHandlingCoefficient {
                    site_id: store(),
                    good_id: good(),
                    unit_id: unit(),
                    hours_per_unit: 1,
                    units: 1,
                }],
                company_portfolios: None,
                company_payouts: vec![],
                maintenance_binding: None,
                aid_mandates: Vec::new(),
                household_time_policy: Vec::new(),
                service_inputs: Vec::new(),
                household_needs: Vec::new(),
            })
            .expect("the authored fixture catalog is valid"),
            state,
        )
    }
}

fn delivery() -> OrderRow {
    OrderRow {
        order_id: OrderId::from_bytes([10; 32]),
        access_mode: OrderAccessMode::CommoditySale,
        buyer_site_id: store(),
        supplier_site_id: source(),
        good_id: good(),
        unit_id: unit(),
        ordered: 4,
        shipped: 0,
        lost: 0,
        delivered: 0,
        realized: 0,
    }
}

fn retail() -> FinalDemandOrder {
    FinalDemandOrder {
        order_id: OrderId::from_bytes([11; 32]),
        retailer_site_id: store(),
        demand_principal_id: household(),
        good_id: good(),
        unit_id: unit(),
        ordered: 2,
        fulfilled: 0,
    }
}

fn book(state: &MaterialCircuitState) -> &MonetaryBook {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("monetary control")
    };
    &economy.book
}

#[test]
fn dispatch_keeps_escrow_and_restart_settles_only_actual_arrival() {
    let (catalog, opening) = opening();
    let (state, reservation) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &opening,
        MaterialPurchase::Delivery(delivery()),
        money(1),
    )
    .expect("the fixture admits the authored purchase");
    assert_eq!(reservation.debit.delta, money(-4));
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(closed.dispatches[0].quantity, 4);
    assert_eq!(
        book(&closed.state)
            .cash(AccountId::Site(source()))
            .expect("the fixture book holds the payer account"),
        money(0)
    );
    assert_eq!(
        book(&closed.state)
            .purchase(OutboundOrderId::Delivery(delivery().order_id))
            .expect("the fixture purchase is present")
            .reserved_amount()
            .expect("the fixture reservation exists"),
        money(4)
    );
    assert_eq!(closed.labor_use[0].funded_hours, 4);
    assert_eq!(closed.labor_use[0].used_hours, 0);
    assert_eq!(closed.labor_use[0].paid_idle_hours, 4);
    let restored = babylon_material_circuit::decode_material_circuit_state(
        &catalog,
        &babylon_material_circuit::encode_material_circuit_state(&catalog, &closed.state)
            .expect("the canonical material state encodes"),
    )
    .expect("the canonical material bytes decode");
    let arrived = babylon_material_circuit::advance_material_circuit(&catalog, &restored)
        .expect("the authored material state advances one period");
    assert_eq!(
        arrived,
        babylon_material_circuit::advance_material_circuit(&catalog, &closed.state)
            .expect("the authored material state advances one period")
    );
    assert_eq!(arrived.arrivals[0].quantity, 4);
    assert_eq!(
        book(&arrived.state)
            .cash(AccountId::Site(source()))
            .expect("the fixture book holds the payer account"),
        money(4)
    );
    assert_eq!(
        book(&arrived.state)
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        money(24)
    );
}

#[test]
fn actual_local_handoff_pays_seller_and_reports_paid_idle_separately() {
    let (catalog, opening) = opening();
    let (state, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &opening,
        MaterialPurchase::LocalFinalDemand(retail()),
        money(4),
    )
    .expect("the fixture admits the authored purchase");
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    let buyer = closed
        .income
        .iter()
        .find(|row| row.account == AccountId::Household(household()))
        .expect("the fixture holds the searched element");
    assert_eq!(buyer.statement.final_demand_outlay, money(8));
    assert_eq!(buyer.statement.consumption_expense, money(0));
    assert_eq!(buyer.net_income, money(-4));
    let retailer = closed
        .income
        .iter()
        .find(|row| row.account == AccountId::Site(store()))
        .expect("the fixture holds the searched element");
    assert_eq!(retailer.statement.sales, money(8));
    assert_eq!(retailer.statement.handling_expense, money(2));
    assert_eq!(retailer.statement.idle_labor_expense, money(2));
    assert_eq!(retailer.net_income, money(4));
    assert_eq!(closed.local_fulfillments[0].quantity, 2);
    assert_eq!(closed.wage_accruals[0].obligated_hours, 4);
    assert_eq!(closed.wage_accruals[0].amount, money(4));
    assert_eq!(closed.labor_use[0].used_hours, 2);
    assert_eq!(closed.labor_use[0].paid_idle_hours, 2);
    assert_eq!(
        book(&closed.state)
            .cash(AccountId::Site(store()))
            .expect("the fixture book holds the payer account"),
        money(12)
    );
    assert_eq!(
        book(&closed.state)
            .cash(AccountId::Household(household()))
            .expect("the fixture book holds the payer account"),
        money(12)
    );
    assert_eq!(
        book(&closed.state)
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        money(24)
    );
}

#[test]
fn missing_or_wrong_beneficiary_escrow_refuses_the_whole_material_close() {
    let (catalog, mut unfunded) = opening();
    unfunded.orders.push(delivery());
    let unchanged = unfunded.clone();
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &unfunded),
        Err(MaterialCircuitError::PurchaseInvariant)
    );
    assert_eq!(unfunded, unchanged);
    let (catalog, fresh) = opening();
    let (mut wrong, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &fresh,
        MaterialPurchase::Delivery(delivery()),
        money(1),
    )
    .expect("the fixture admits the authored purchase");
    let CircuitAccounting::Monetary(economy) = &mut wrong.accounting else {
        unreachable!()
    };
    let mut snapshot = economy.book.snapshot();
    snapshot.purchases[0].seller = AccountId::Household(household());
    economy.book =
        MonetaryBook::from_snapshot(snapshot).expect("the snapshot admits the derived value");
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &wrong),
        Err(MaterialCircuitError::PurchaseInvariant)
    );
}

#[test]
fn purchase_admission_cannot_spend_the_same_cash_twice_or_leave_an_order_behind() {
    let (catalog, state) = opening();
    let unchanged = state.clone();
    assert_eq!(
        babylon_material_circuit::admit_material_purchase(
            &catalog,
            &state,
            MaterialPurchase::Delivery(delivery()),
            money(3)
        ),
        Err(MaterialCircuitError::MonetaryInvariant)
    );
    assert_eq!(state, unchanged);
    let (funded, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &state,
        MaterialPurchase::Delivery(delivery()),
        money(2),
    )
    .expect("the fixture admits the authored purchase");
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &funded)
        .expect("the authored material state advances one period");
    assert_eq!(closed.wage_accruals.len(), 0);
    assert_eq!(closed.labor_use[0].funded_hours, 0);
    assert_eq!(closed.labor_use[0].unfunded_hours, 4);
    assert_eq!(
        book(&closed.state)
            .cash(AccountId::Household(household()))
            .expect("the fixture book holds the payer account"),
        money(16)
    );
}

#[test]
fn freight_loss_refunds_buyer_and_never_becomes_seller_income() {
    let (catalog, state) = opening();
    let mut catalog = catalog.into_definition();
    catalog.route_stages[0].loss_ppm = 500_000;
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    let (state, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &state,
        MaterialPurchase::Delivery(delivery()),
        money(1),
    )
    .expect("the fixture admits the authored purchase");
    let dispatched = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    let arrived = babylon_material_circuit::advance_material_circuit(&catalog, &dispatched.state)
        .expect("the authored material state advances one period");
    assert_eq!(arrived.losses[0].quantity, 2);
    assert_eq!(arrived.arrivals[0].quantity, 2);
    assert_eq!(
        book(&arrived.state)
            .cash(AccountId::Site(source()))
            .expect("the fixture book holds the payer account"),
        money(2)
    );
    assert_eq!(
        book(&arrived.state)
            .cash(AccountId::Site(store()))
            .expect("the fixture book holds the payer account"),
        money(2)
    );
    assert_eq!(
        book(&arrived.state)
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        money(24)
    );
}

#[test]
fn previously_earned_wages_survive_restart_and_payment_does_not_accrue_them_again() {
    let (catalog, mut state) = opening();
    state.period = 2;
    for row in &mut state.labor {
        row.period = 2;
    }
    for row in &mut state.corridor_capacities {
        row.period = 2;
    }
    let previous_shift = ShiftId::from_bytes([12; 32]);
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    economy.member_labor[0].period = 2;
    economy
        .book
        .reserve_shift(
            FundedShift::new(
                previous_shift,
                AccountId::Site(store()),
                AccountId::Household(household()),
                1,
                3,
                money(1),
            )
            .expect("the constructor accepts the authored fixture arguments"),
        )
        .expect("the fixture shift reservation fits");
    economy
        .book
        .accrue_shift(previous_shift)
        .expect("the fixture accrues the authored shift");
    let captured = economy.costs.snapshot();
    // Capture this continuation's existing wage claim and liability once.
    economy.costs = HistoricalCostBook::open(
        &economy.book,
        captured.stocks,
        captured.freight,
        vec![],
        vec![],
    )
    .expect("the fixture opens the authored source");
    assert_eq!(
        economy
            .book
            .shift(previous_shift)
            .expect("the fixture call `shift` succeeds for the authored inputs")
            .outstanding_wages()
            .expect("the fixture payroll carries its authored wages"),
        money(3)
    );
    let restored = babylon_material_circuit::decode_material_circuit_state(
        &catalog,
        &babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
            .expect("the canonical material state encodes"),
    )
    .expect("the canonical material bytes decode");
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &restored)
        .expect("the authored material state advances one period");
    assert_eq!(closed.wage_accruals.len(), 1);
    assert_eq!(closed.wage_accruals[0].period, 2);
    assert_eq!(closed.wage_accruals[0].amount, money(4));
    assert_eq!(
        closed
            .money_transfers
            .iter()
            .filter(|row| row.purpose == MoneyTransferPurpose::WagePayment(previous_shift))
            .count(),
        1
    );
    assert_eq!(
        book(&closed.state)
            .cash(AccountId::Household(household()))
            .expect("the fixture book holds the payer account"),
        money(23)
    );
    assert_eq!(book(&closed.state).snapshot().shifts.len(), 0);
    assert_eq!(
        book(&closed.state)
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        money(24)
    );
}

#[test]
fn goods_and_a_funded_buyer_do_not_substitute_for_employer_working_cash() {
    let (catalog, opening) = opening();
    let (state, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &opening,
        MaterialPurchase::Delivery(delivery()),
        money(2),
    )
    .expect("the fixture admits the authored purchase");
    let (state, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &state,
        MaterialPurchase::LocalFinalDemand(retail()),
        money(4),
    )
    .expect("the fixture admits the authored purchase");
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(closed.local_fulfillments.len(), 0);
    assert_eq!(closed.state.final_demand_orders[0].fulfilled, 0);
    assert_eq!(closed.labor_use[0].unfunded_hours, 4);
    assert_eq!(
        closed
            .state
            .inventory
            .iter()
            .find(|row| row.site_id == store())
            .expect("the fixture holds the searched element")
            .quantity,
        4
    );
    assert_eq!(
        book(&closed.state)
            .purchase(OutboundOrderId::LocalFinalDemand(retail().order_id))
            .expect("the fixture purchase is present")
            .reserved_amount()
            .expect("the fixture reservation exists"),
        money(8)
    );
    assert_eq!(
        book(&closed.state)
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        money(24)
    );
}

#[test]
fn a_failure_after_attendance_cannot_publish_wages_or_cash() {
    let (catalog, mut state) = opening();
    state.period = u64::MAX;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    economy.member_labor[0].period = u64::MAX;
    for row in &mut state.labor {
        row.period = u64::MAX;
    }
    for row in &mut state.corridor_capacities {
        row.period = u64::MAX;
    }
    let before = state.clone();
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        Err(MaterialCircuitError::Arithmetic)
    );
    assert_eq!(state, before);
    assert_eq!(
        book(&state)
            .cash(AccountId::Household(household()))
            .expect("the fixture book holds the payer account"),
        money(16)
    );
}

#[test]
fn paid_delivery_cannot_reopen_as_an_unrealized_physical_quantity() {
    let (catalog, opening) = opening();
    let (state, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &opening,
        MaterialPurchase::Delivery(delivery()),
        money(1),
    )
    .expect("the fixture admits the authored purchase");
    let dispatched = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    let mut arrived =
        babylon_material_circuit::advance_material_circuit(&catalog, &dispatched.state)
            .expect("the authored material state advances one period")
            .state;
    assert_eq!(arrived.orders[0].realized, 4);
    arrived.orders[0].realized = 0;
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &arrived),
        Err(MaterialCircuitError::PurchaseInvariant)
    );
}

#[test]
fn historical_cost_partial_dispatch_and_loss_leave_exact_remainders_without_cash_creation() {
    let (catalog, mut state) = opening();
    let mut catalog = catalog.into_definition();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("paid control");
    };
    economy.costs = HistoricalCostBook::open(
        &economy.book,
        [(source(), 7), (store(), 0)]
            .into_iter()
            .map(|(site, amount)| StockCarryingValue {
                owner: AccountId::Site(site),
                good_id: good(),
                unit_id: unit(),
                amount: money(amount),
            })
            .collect(),
        vec![],
        vec![],
        vec![],
    )
    .expect("the fixture opens the authored source");
    state.corridor_capacities[0].available_grams = 3;
    catalog.route_stages[0].loss_ppm = 333_334;
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    let (state, _) = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &state,
        MaterialPurchase::Delivery(delivery()),
        money(2),
    )
    .expect("the fixture admits the authored purchase");
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    let CircuitAccounting::Monetary(book) = &first.state.accounting else {
        panic!("paid control");
    };
    let costs = book.costs.snapshot();
    assert_eq!(costs.freight[0].amount, money(5));
    assert_eq!(
        costs
            .stocks
            .iter()
            .find(|r| r.owner == AccountId::Site(source()))
            .expect("the fixture holds the searched element")
            .amount,
        money(2)
    );
    let second = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("the authored material state advances one period");
    let row = second
        .income
        .iter()
        .find(|r| r.account == AccountId::Site(source()))
        .expect("the fixture holds the searched element");
    assert_eq!(row.statement.sales, money(4));
    assert_eq!(row.statement.cost_of_goods_sold, money(4));
    assert_eq!(row.statement.freight_loss_expense, money(1));
    assert_eq!(row.net_income, money(-1));
    let CircuitAccounting::Monetary(book) = &second.state.accounting else {
        panic!("paid control");
    };
    assert_eq!(
        book.book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        money(24)
    );
    assert_eq!(book.costs.snapshot().freight.len(), 0);
}

#[path = "support/resident_attendance.rs"]
mod resident_attendance;

/// A shift is reserved, worked, paid and gone before the next one is written, so the book never holds more than one of
/// them, however many people work. What bounds a turn is the staffing rows' own limit, on the wages' receipts.
#[test]
fn more_rows_than_an_ordinary_family_holds_are_all_paid_in_one_period() {
    let rows = MAX_MATERIAL_CIRCUIT_ROWS + 1;
    let wages = i128::try_from(rows).expect("the wages fit");
    let (catalog, mut state) = opening();
    state.labor[0].available = u64::try_from(rows).expect("an hour a row");
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    let mut snapshot = economy.book.snapshot();
    for account in &mut snapshot.accounts {
        if account.id == AccountId::Site(store()) {
            account.cash = money(wages);
        }
    }
    economy.book = MonetaryBook::from_snapshot(snapshot).expect("the store can pay everybody");
    let stocks = [source(), store()].map(|owner| StockCarryingValue {
        owner: AccountId::Site(owner),
        good_id: good(),
        unit_id: unit(),
        amount: money(0),
    });
    economy.costs =
        HistoricalCostBook::open(&economy.book, stocks.to_vec(), vec![], vec![], vec![])
            .expect("the costs open on the store's cash");
    let ids: Vec<_> = (0..u64::try_from(rows).expect("a count"))
        .map(|index| {
            let mut bytes = [0; 32];
            bytes[..8].copy_from_slice(&index.to_be_bytes());
            StaffingMemberId::from_bytes(bytes)
        })
        .collect();
    economy.member_labor = ids
        .iter()
        .map(|id| MemberLaborCapacityRow {
            member_id: *id,
            period: 1,
            available_hours: 1,
        })
        .collect();
    let terms = economy.employment[0].clone();
    economy.employment = ids
        .iter()
        .map(|id| EmploymentTerms {
            member_id: *id,
            ..terms.clone()
        })
        .collect();
    let close = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("everybody is paid");
    assert_eq!(close.wage_accruals.len(), rows);
    assert_eq!(book(&close.state).snapshot().shifts, []);
    let paid = book(&close.state)
        .cash(AccountId::Household(household()))
        .expect("the household has an account");
    assert_eq!(paid, money(16 + wages));
}
