use crate::custom::SharedCustom;
use crate::orders::OrderedHours;
use crate::tiers::HouseholdLists;
use crate::AccountId;
use crate::AidBook;
use crate::AttendancePlan;
use crate::CapacityReservations;
use crate::CapacitySupply;
use crate::CashAccount;
use crate::CircuitAccounting;
use crate::CommodityDefinition;
use crate::CorridorId;
use crate::EmploymentTerms;
use crate::FinalDemandOrder;
use crate::FinalDemandPrincipal;
use crate::FinalDemandPrincipalId;
use crate::FinancialInstitutions;
use crate::GoodId;
use crate::HistoricalCostBook;
use crate::HouseholdCohort;
use crate::HouseholdKind;
use crate::HouseholdNeed;
use crate::HouseholdNeedBasis;
use crate::HouseholdPurchasePolicy;
use crate::HouseholdStock;
use crate::HouseholdTimeAccounting;
use crate::InventoryRow;
use crate::LaborCapacityRow;
use crate::LaborCompensation;
use crate::LocalRetailFulfillmentReceipt;
use crate::LogisticsNodeId;
use crate::MaterialCatalog;
use crate::MaterialCatalogDefinition;
use crate::MaterialCircuitError;
use crate::MaterialCircuitState;
use crate::MaterialCircuitTransition;
use crate::MerchantHandling;
use crate::MerchantHandlingCoefficient;
use crate::MerchantRole;
use crate::MonetaryBook;
use crate::MonetaryCircuit;
use crate::MoneyLocation;
use crate::MoneyTransferPurpose;
use crate::OrderId;
use crate::OutboundOrderId;
use crate::PricePolicy;
use crate::ProcessId;
use crate::PublicAccountId;
use crate::PurchaseEscrow;
use crate::RecurringEconomy;
use crate::SellerOffer;
use crate::ServiceStage;
use crate::SiteId;
use crate::SiteLogisticsNode;
use crate::StaffingMemberId;
use crate::StockCarryingValue;
use crate::TaxBasis;
use crate::UnitId;
use crate::WantTier;
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

pub(crate) fn cash(n: i128) -> Currency {
    Currency::from_micro_units(n)
}
pub(crate) fn h() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([1; 32])
}
pub(crate) fn s() -> SiteId {
    SiteId::from_bytes([2; 32])
}
pub(crate) fn g() -> GoodId {
    GoodId::from_bytes([3; 32])
}
pub(crate) fn u() -> UnitId {
    UnitId::from_bytes([4; 32])
}
fn hours() -> UnitId {
    UnitId::from_bytes([5; 32])
}

fn recurring(stock: u64) -> RecurringEconomy {
    RecurringEconomy {
        households: vec![HouseholdCohort {
            kind: crate::HouseholdKind::Ordinary,
            principal_id: h(),
            households: 1,
            persons: 4,
        }],
        household_stocks: vec![HouseholdStock {
            principal_id: h(),
            good_id: g(),
            unit_id: u(),
            quantity: stock,
        }],
        household_purchases: vec![HouseholdPurchasePolicy {
            principal_id: h(),
            retailer_site_id: s(),
            good_id: g(),
            unit_id: u(),
            target_closing_stock: 0,
            maximum_purchase: 4,
            enabled: true,
        }],
        offers: vec![SellerOffer {
            site_id: s(),
            good_id: g(),
            unit_id: u(),
            unit_price: cash(4),
            pricing: PricePolicy::Fixed,
        }],
        replenishment: vec![],
        production: vec![],
        attendance: vec![AttendancePlan {
            site_id: s(),
            unit_id: hours(),
            period: 1,
            planned_hours: 4,
        }],
        last_household_admission_period: 0,
        last_household_consumption_period: 0,
    }
}

fn opening_economy(household_cash: i128, stock: u64) -> MonetaryCircuit {
    let book = MonetaryBook::open(vec![
        CashAccount {
            id: AccountId::Site(s()),
            cash: cash(16),
        },
        CashAccount {
            id: AccountId::Household(h()),
            cash: cash(household_cash),
        },
    ])
    .expect("the fixture opens the authored source");
    MonetaryCircuit {
        aid: AidBook::default(),

        household_time: HouseholdTimeAccounting::NotModeled,
        financial: FinancialInstitutions::empty(),
        member_labor: vec![crate::MemberLaborCapacityRow {
            member_id: crate::StaffingMemberId::from_bytes(s().as_bytes()),
            period: 1,
            available_hours: 4,
        }],
        costs: HistoricalCostBook::open(
            &book,
            [AccountId::Site(s()), AccountId::Household(h())]
                .into_iter()
                .map(|owner| StockCarryingValue {
                    owner,
                    good_id: g(),
                    unit_id: u(),
                    amount: cash(0),
                })
                .collect(),
            vec![],
            vec![],
            vec![],
        )
        .expect("the fixture opens the authored source"),
        book,
        employment: vec![EmploymentTerms {
            member_id: crate::StaffingMemberId::from_bytes((s()).as_bytes()),
            site_id: s(),
            unit_id: hours(),
            payee: h(),
            compensation: LaborCompensation::Wage(cash(4)),
        }],
        recurring: Some(Box::new(recurring(stock))),
    }
}

fn opening(household_cash: i128, stock: u64) -> (MaterialCatalog, MaterialCircuitState) {
    let state = MaterialCircuitState {
        period: 1,
        accounting: CircuitAccounting::Monetary(Box::new(opening_economy(household_cash, stock))),
        service_connections: vec![],
        service_orders: vec![],
        route_stage_capacities: vec![],
        inventory: vec![InventoryRow {
            site_id: s(),
            good_id: g(),
            unit_id: u(),
            quantity: 8,
        }],
        orders: vec![],
        freight: vec![],
        corridor_capacities: vec![],
        capacities: vec![],
        labor: vec![LaborCapacityRow {
            site_id: s(),
            unit_id: hours(),
            period: 1,
            available: 4,
        }],
        production_commitments: vec![],
        final_demand_principals: vec![FinalDemandPrincipal {
            id: h(),
            location: "county:26163"
                .parse()
                .expect("the authored literal parses as the declared type"),
        }],
        final_demand_orders: vec![],
        maintenance_service: None,
        capacity_reservations: CapacityReservations::default(),
    };
    fixture(
        MaterialCatalogDefinition {
            market_clearing: None,
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: vec![SiteLogisticsNode {
                site_id: s(),
                node_id: LogisticsNodeId::from_bytes([2; 32]),
            }],
            process_outputs: vec![],
            input_coefficients: vec![],
            labor_coefficients: vec![],
            commodities: vec![CommodityDefinition {
                good_id: g(),
                unit_id: u(),
                kind: crate::CommodityKind::Storable { grams_per_unit: 1 },
            }],
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![MerchantHandling {
                site_id: s(),
                location: "county:26163"
                    .parse()
                    .expect("the authored literal parses as the declared type"),
                role: MerchantRole::Retail,
                capacity_id: CorridorId::from_bytes([6; 32]),
                labor_unit_id: hours(),
            }],
            handling_coefficients: vec![MerchantHandlingCoefficient {
                site_id: s(),
                good_id: g(),
                unit_id: u(),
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
        },
        state,
    )
}

pub(crate) fn economy(state: &mut MaterialCircuitState) -> &mut MonetaryCircuit {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("monetary fixture");
    };
    economy
}
pub(crate) fn household_rows(state: &mut MaterialCircuitState) -> &mut RecurringEconomy {
    economy(state)
        .recurring
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
}
fn handoff(
    state: &mut MaterialCircuitState,
    id: OrderId,
    quantity: u64,
) -> LocalRetailFulfillmentReceipt {
    let row = state
        .final_demand_orders
        .iter_mut()
        .find(|r| r.order_id == id)
        .expect("the fixture holds the searched element");
    row.fulfilled += quantity;
    state.inventory[0].quantity -= quantity;
    LocalRetailFulfillmentReceipt {
        order_id: id,
        retailer_site_id: row.retailer_site_id,
        demand_principal_id: row.demand_principal_id,
        good_id: row.good_id,
        unit_id: row.unit_id,
        quantity,
    }
}

fn fixture(
    mut catalog: MaterialCatalogDefinition,
    state: MaterialCircuitState,
) -> (MaterialCatalog, MaterialCircuitState) {
    if let crate::CircuitAccounting::Monetary(economy) = &state.accounting {
        if economy.recurring.is_some() {
            catalog.service_inputs.clear();
            catalog.household_needs = vec![HouseholdNeed {
                principal_id: h(),
                good_id: g(),
                unit_id: u(),
                basis: HouseholdNeedBasis::Persons,
                units_per_basis: 1,
            }];
        }
    }

    let catalog = MaterialCatalog::try_new(catalog).expect("the authored fixture catalog is valid");
    (catalog, state)
}

#[test]
fn only_paid_current_cash_admits_household_orders() {
    let (catalog, mut unpaid) = opening(0, 0);
    let mut transfers = vec![];
    let requests = crate::admit_household_orders(&catalog, &mut unpaid, &mut transfers)
        .expect("the fixture admits the household orders");
    assert_eq!(
        (
            requests[0].required_quantity,
            requests[0].requested_quantity,
            requests[0].admitted_quantity
        ),
        (4, 4, 0)
    );
    assert!(unpaid.final_demand_orders.is_empty() && transfers.is_empty());
    let (catalog, mut paid) = opening(0, 0);
    crate::payments::fund_attendance(
        &mut paid,
        &mut transfers,
        &mut vec![],
        &OrderedHours::none(),
    )
    .expect("the fixture funds the authored attendance");
    let requests = crate::admit_household_orders(&catalog, &mut paid, &mut transfers)
        .expect("the fixture admits the household orders");
    assert_eq!(requests[0].admitted_quantity, 4);
    assert_eq!(
        economy(&mut paid)
            .book
            .cash(AccountId::Household(h()))
            .expect("the fixture book holds the payer account"),
        cash(0)
    );
    assert_eq!(
        economy(&mut paid)
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        cash(16)
    );
    assert_eq!(
        economy(&mut paid)
            .book
            .purchase(OutboundOrderId::LocalFinalDemand(requests[0].order_id))
            .expect("the fixture purchase is present")
            .reserved_amount()
            .expect("the fixture reservation exists"),
        cash(16)
    );
}

#[test]
fn fulfillment_credits_stock_expiry_refunds_and_consumption_preserves_need() {
    let (catalog, mut state) = opening(16, 0);
    let mut transfers = vec![];
    let mut demands = crate::admit_household_orders(&catalog, &mut state, &mut transfers)
        .expect("the fixture admits the household orders");
    let receipt = handoff(&mut state, demands[0].order_id, 2);
    crate::complete_household_orders(
        &catalog,
        &mut state,
        &mut demands,
        &[receipt],
        &mut transfers,
    )
    .expect("the fixture completes the authored orders");
    assert_eq!(
        (demands[0].fulfilled_quantity, demands[0].expired_quantity),
        (2, 2)
    );
    assert_eq!(household_rows(&mut state).household_stocks[0].quantity, 2);
    assert_eq!(state.final_demand_orders.len(), 0);
    assert_eq!(economy(&mut state).book.snapshot().purchases.len(), 0);
    assert_eq!(
        economy(&mut state)
            .book
            .cash(AccountId::Household(h()))
            .expect("the fixture book holds the payer account"),
        cash(8)
    );
    assert_eq!(
        economy(&mut state)
            .book
            .total_cash_and_reserves()
            .expect("the fixture book totals without overflow"),
        cash(32)
    );
    let consumed = crate::consume_household_needs(&catalog, &mut state)
        .expect("the fixture households consume their authored needs");
    assert_eq!(
        (
            consumed[0].required_quantity,
            consumed[0].available_quantity,
            consumed[0].consumed_quantity,
            consumed[0].unmet_quantity,
            consumed[0].closing_quantity
        ),
        (4, 2, 2, 2, 0)
    );
    assert_eq!(catalog.household_needs[0].units_per_basis, 1);
    let closed = state.clone();
    assert_eq!(
        crate::consume_household_needs(&catalog, &mut state),
        Err(MaterialCircuitError::PeriodInvariant)
    );
    assert_eq!(state, closed);
}

#[test]
fn withdrawn_orders_do_not_erase_unemployed_residents_needs() {
    let (catalog, mut state) = opening(0, 2);
    state.labor[0].available = 0;
    economy(&mut state).member_labor[0].available_hours = 0;
    household_rows(&mut state).household_purchases[0].enabled = false;
    let demands = crate::admit_household_orders(&catalog, &mut state, &mut vec![])
        .expect("the fixture admits the household orders");
    assert_eq!(
        (
            demands[0].required_quantity,
            demands[0].desired_quantity,
            demands[0].requested_quantity,
            demands[0].admitted_quantity
        ),
        (4, 2, 0, 0)
    );
    let consumed = crate::consume_household_needs(&catalog, &mut state)
        .expect("the fixture households consume their authored needs");
    assert_eq!(
        (consumed[0].consumed_quantity, consumed[0].unmet_quantity),
        (2, 2)
    );
    assert_eq!(household_rows(&mut state).households[0].persons, 4);
}

#[test]
fn regenerated_orders_have_new_ids_and_same_period_retry_is_refused() {
    let (catalog, mut state) = opening(16, 0);
    let mut transfers = vec![];
    let mut first = crate::admit_household_orders(&catalog, &mut state, &mut transfers)
        .expect("the fixture admits the household orders");
    let admitted = state.clone();
    assert_eq!(
        crate::admit_household_orders(&catalog, &mut state, &mut transfers),
        Err(MaterialCircuitError::PeriodInvariant)
    );
    assert_eq!(state, admitted);
    crate::complete_household_orders(&catalog, &mut state, &mut first, &[], &mut transfers)
        .expect("the fixture completes the authored orders");
    crate::consume_household_needs(&catalog, &mut state)
        .expect("the fixture households consume their authored needs");
    state.period = 2;
    household_rows(&mut state).attendance[0].period = 2;
    let second = crate::admit_household_orders(&catalog, &mut state, &mut transfers)
        .expect("the fixture admits the household orders");
    assert_ne!(first[0].order_id, second[0].order_id);
    assert_eq!(second[0].admitted_quantity, 4);
}

#[test]
fn malformed_or_repeated_handoffs_cannot_credit_stock_or_move_money() {
    let (catalog, mut state) = opening(16, 0);
    let mut transfers = vec![];
    let mut demands = crate::admit_household_orders(&catalog, &mut state, &mut transfers)
        .expect("the fixture admits the household orders");
    let receipt = handoff(&mut state, demands[0].order_id, 2);
    let before = (state.clone(), demands.clone(), transfers.clone());
    let mut wrong = receipt.clone();
    wrong.quantity = 3;
    assert!(crate::complete_household_orders(
        &catalog,
        &mut state,
        &mut demands,
        &[wrong],
        &mut transfers
    )
    .is_err());
    assert_eq!((state.clone(), demands.clone(), transfers.clone()), before);
    assert!(crate::complete_household_orders(
        &catalog,
        &mut state,
        &mut demands,
        &[receipt.clone(), receipt.clone()],
        &mut transfers
    )
    .is_err());
    assert_eq!((state.clone(), demands.clone(), transfers.clone()), before);
    crate::complete_household_orders(
        &catalog,
        &mut state,
        &mut demands,
        std::slice::from_ref(&receipt),
        &mut transfers,
    )
    .expect("the fixture completes the authored orders");
    let after = (state.clone(), demands.clone(), transfers.clone());
    assert!(crate::complete_household_orders(
        &catalog,
        &mut state,
        &mut demands,
        &[receipt],
        &mut transfers
    )
    .is_err());
    assert_eq!((state, demands, transfers), after);
}

#[test]
fn finite_preexisting_household_order_is_credited_but_not_expired() {
    let (catalog, mut state) = opening(16, 0);
    let id = OrderId::from_bytes([90; 32]);
    economy(&mut state)
        .book
        .reserve_purchase(
            PurchaseEscrow::new(
                OutboundOrderId::LocalFinalDemand(id),
                AccountId::Household(h()),
                AccountId::Site(s()),
                2,
                cash(4),
            )
            .expect("the constructor accepts the authored fixture arguments"),
        )
        .expect("the fixture reserve admits the purchase");
    state.final_demand_orders.push(FinalDemandOrder {
        order_id: id,
        retailer_site_id: s(),
        demand_principal_id: h(),
        good_id: g(),
        unit_id: u(),
        ordered: 2,
        fulfilled: 0,
    });
    let mut transfers = vec![];
    let mut demands = crate::admit_household_orders(&catalog, &mut state, &mut transfers)
        .expect("the fixture admits the household orders");
    assert_eq!(demands[0].admitted_quantity, 2);
    let old = handoff(&mut state, id, 1);
    let new = handoff(&mut state, demands[0].order_id, 1);
    crate::complete_household_orders(
        &catalog,
        &mut state,
        &mut demands,
        &[old, new],
        &mut transfers,
    )
    .expect("the fixture completes the authored orders");
    assert_eq!(household_rows(&mut state).household_stocks[0].quantity, 2);
    assert_eq!(state.final_demand_orders.len(), 1);
    assert_eq!(state.final_demand_orders[0].order_id, id);
    assert_eq!(
        economy(&mut state)
            .book
            .purchase(OutboundOrderId::LocalFinalDemand(id))
            .expect("the fixture purchase is present")
            .reserved_amount()
            .expect("the fixture reservation exists"),
        cash(4)
    );
}

#[test]
fn missing_or_overflowing_needs_and_invalid_prices_are_refused() {
    let (catalog, mut state) = opening(16, 0);
    super::validate(&catalog, &state).expect("the authored fixture passes validation");
    let mut catalog = catalog.into_definition();
    catalog.household_needs[0].units_per_basis = u64::MAX;
    let catalog = MaterialCatalog::try_new(catalog).expect("valid fixture definitions");
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::Arithmetic)
    );
    let before = state.clone();
    assert_eq!(
        crate::admit_household_orders(&catalog, &mut state, &mut vec![]),
        Err(MaterialCircuitError::Arithmetic)
    );
    assert_eq!(state, before);
    let (catalog, mut state) = opening(16, 0);
    household_rows(&mut state).offers[0].unit_price = cash(0);
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::PurchaseInvariant)
    );
    let (catalog, mut state) = opening(16, 0);
    household_rows(&mut state).household_stocks.clear();
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::FinalDemandInvariant)
    );
}

#[test]
fn one_household_budget_is_shared_in_canonical_need_order() {
    let (catalog, mut state) = opening(4, 0);
    let mut catalog = catalog.into_definition();
    let other = GoodId::from_bytes([33; 32]);
    catalog.commodities.push(CommodityDefinition {
        good_id: other,
        unit_id: u(),
        kind: crate::CommodityKind::Storable { grams_per_unit: 1 },
    });
    catalog
        .handling_coefficients
        .push(MerchantHandlingCoefficient {
            site_id: s(),
            good_id: other,
            unit_id: u(),
            hours_per_unit: 1,
            units: 1,
        });
    let rows = household_rows(&mut state);
    rows.household_stocks.push(HouseholdStock {
        principal_id: h(),
        good_id: other,
        unit_id: u(),
        quantity: 0,
    });
    catalog.household_needs.push(HouseholdNeed {
        principal_id: h(),
        good_id: other,
        unit_id: u(),
        basis: HouseholdNeedBasis::Persons,
        units_per_basis: 1,
    });
    rows.household_purchases.insert(
        0,
        HouseholdPurchasePolicy {
            principal_id: h(),
            retailer_site_id: s(),
            good_id: other,
            unit_id: u(),
            target_closing_stock: 0,
            maximum_purchase: 4,
            enabled: true,
        },
    );
    rows.offers.push(SellerOffer {
        site_id: s(),
        good_id: other,
        unit_id: u(),
        unit_price: cash(4),
        pricing: PricePolicy::Fixed,
    });
    let catalog = MaterialCatalog::try_new(catalog).expect("valid definitions");
    let mut reordered = state.clone();
    crate::canonicalize(household_rows(&mut reordered));
    let first = crate::admit_household_orders(&catalog, &mut state, &mut vec![])
        .expect("the fixture admits the household orders");
    let second = crate::admit_household_orders(&catalog, &mut reordered, &mut vec![])
        .expect("the fixture admits the household orders");
    assert_eq!(first, second);
    assert_eq!(
        first
            .iter()
            .map(|r| (r.good_id, r.admitted_quantity))
            .collect::<Vec<_>>(),
        vec![(g(), 1), (other, 0)]
    );
    assert_eq!(
        economy(&mut state)
            .book
            .cash(AccountId::Household(h()))
            .expect("the fixture book holds the payer account"),
        cash(0)
    );
}

#[test]
fn consumption_cannot_skip_an_unresolved_generated_order() {
    let (catalog, mut state) = opening(16, 0);
    crate::admit_household_orders(&catalog, &mut state, &mut vec![])
        .expect("the fixture admits the household orders");
    let before = state.clone();
    assert_eq!(
        crate::consume_household_needs(&catalog, &mut state),
        Err(MaterialCircuitError::PurchaseInvariant)
    );
    assert_eq!(state, before);
}

/// The fixture with a market policy, and one comfort want of a second good that is no need: its
/// commodity, its handling, its offer and its purchase row, but no need and no stock row.
fn opening_with_a_want() -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = opening(16, 0);
    let mut catalog = catalog.into_definition();
    let other = GoodId::from_bytes([33; 32]);
    catalog.commodities.push(CommodityDefinition {
        good_id: other,
        unit_id: u(),
        kind: crate::CommodityKind::Storable { grams_per_unit: 1 },
    });
    catalog
        .handling_coefficients
        .push(MerchantHandlingCoefficient {
            site_id: s(),
            good_id: other,
            unit_id: u(),
            hours_per_unit: 1,
            units: 1,
        });
    catalog.market_clearing = Some(crate::MarketClearingPolicy {
        plans_from_spare_money: false,
        service_inputs_from_the_market: false,
        equipment_from_free_cash: false,
        equipment_from_any_maker: false,
        inputs_follow_labour: false,
        equipment_paid_at_delivery: false,
        equipment_without_opening_ceiling: false,
        equipment_from_realized_surplus: false,
        public_budgets_follow_receipts: false,
        equipment_advance_at_order: false,
        households_budget_each_need: false,
        equipment_fund_before_payout: false,
        restock_moves_to_other_makers: false,
        public_budgets_spend_idle_cash: false,
        restart_reads_every_supplier: false,
        restart_prices_unoffered_input_free: false,
        owners_put_in_wages: false,
        equipment_on_order_at_opening: false,
        merchants_plan_room: false,
        merchants_plan_held_back: false,
        equipment_ordered_ahead: false,
        mechanize_on_reinvest: false,
        mechanization: Vec::new(),
        mechanization_industries: Vec::new(),
        services_follow_hours_worked: false,
        services_serve_workplaces_first: false,
        bills_between_businesses: false,
        limits_share_the_margin: false,
        restock_by_shares: false,
        employers_move_pay: false,
        makers_close_the_gap_in_parts: false,
        owners_restart_in_part: false,
        public_grants_cover_shortfalls: false,
        payouts_without_period_cap: false,
        equipment_fund_counts_savings: false,
        public_debt: None,
        household_shares: Vec::new(),
        seller_reaches: Vec::new(),
        adjustments: Vec::new(),
        paying_order: vec![(g(), u()), (other, u())],
        household_wants: vec![crate::HouseholdWant {
            principal_id: h(),
            tier: crate::WantTier::Comfort,
            good_id: other,
            unit_id: u(),
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 1,
            scale_bps: crate::WANT_SCALE_ONE_BPS,
        }],
    });
    let rows = household_rows(&mut state);
    for key in [g(), other] {
        rows.offers.retain(|offer| offer.good_id != key);
        rows.offers.push(SellerOffer {
            site_id: s(),
            good_id: key,
            unit_id: u(),
            unit_price: cash(4),
            pricing: PricePolicy::Responsive {
                minimum: cash(4),
                maximum: cash(4),
                step: cash(1),
                target_stock: 0,
            },
        });
    }
    rows.offers
        .sort_by_key(|r| (r.site_id, r.good_id, r.unit_id));
    rows.household_purchases.push(HouseholdPurchasePolicy {
        principal_id: h(),
        retailer_site_id: s(),
        good_id: other,
        unit_id: u(),
        target_closing_stock: 0,
        maximum_purchase: 4,
        enabled: true,
    });
    rows.household_purchases
        .sort_by_key(|r| (r.principal_id, r.good_id, r.unit_id));
    (
        MaterialCatalog::try_new(catalog).expect("valid fixture definitions"),
        state,
    )
}

#[test]
fn a_purchase_row_for_a_want_alone_is_admitted() {
    let (catalog, state) = opening_with_a_want();
    super::validate(&catalog, &state).expect("a want-only purchase row passes validation");
}

#[test]
fn a_want_without_a_purchase_row_is_refused() {
    let (catalog, mut state) = opening_with_a_want();
    household_rows(&mut state)
        .household_purchases
        .retain(|row| row.good_id == g());
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::FinalDemandInvariant)
    );
}

#[test]
fn a_purchase_row_for_a_want_alone_with_a_stock_target_is_refused() {
    let (catalog, mut state) = opening_with_a_want();
    for row in &mut household_rows(&mut state).household_purchases {
        if row.good_id != g() {
            row.target_closing_stock = 1;
        }
    }
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::FinalDemandInvariant)
    );
}

pub(crate) fn second_seller() -> SiteId {
    SiteId::from_bytes([9; 32])
}

/// The fixture where the household's good clears by price and has two sellers: the first and a second retail
/// merchant of the same place, each with its offer, handling and purchase row, and the weights 6 and 4.
fn opening_with_two_rows() -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = opening(16, 0);
    let mut catalog = catalog.into_definition();
    let second = second_seller();
    catalog.site_logistics_nodes.push(SiteLogisticsNode {
        site_id: second,
        node_id: LogisticsNodeId::from_bytes([9; 32]),
    });
    let mut merchant = catalog.merchants[0].clone();
    merchant.site_id = second;
    catalog.merchants.push(merchant);
    catalog
        .handling_coefficients
        .push(MerchantHandlingCoefficient {
            site_id: second,
            good_id: g(),
            unit_id: u(),
            hours_per_unit: 1,
            units: 1,
        });
    catalog.market_clearing = Some(crate::MarketClearingPolicy {
        plans_from_spare_money: false,
        service_inputs_from_the_market: false,
        equipment_from_free_cash: false,
        equipment_from_any_maker: false,
        inputs_follow_labour: false,
        equipment_paid_at_delivery: false,
        equipment_without_opening_ceiling: false,
        equipment_from_realized_surplus: false,
        public_budgets_follow_receipts: false,
        equipment_advance_at_order: false,
        households_budget_each_need: false,
        equipment_fund_before_payout: false,
        restock_moves_to_other_makers: false,
        public_budgets_spend_idle_cash: false,
        restart_reads_every_supplier: false,
        restart_prices_unoffered_input_free: false,
        owners_put_in_wages: false,
        equipment_on_order_at_opening: false,
        merchants_plan_room: false,
        merchants_plan_held_back: false,
        equipment_ordered_ahead: false,
        mechanize_on_reinvest: false,
        mechanization: Vec::new(),
        mechanization_industries: Vec::new(),
        services_follow_hours_worked: false,
        services_serve_workplaces_first: false,
        bills_between_businesses: false,
        limits_share_the_margin: false,
        restock_by_shares: false,
        employers_move_pay: false,
        makers_close_the_gap_in_parts: false,
        owners_restart_in_part: false,
        public_grants_cover_shortfalls: false,
        payouts_without_period_cap: false,
        equipment_fund_counts_savings: false,
        public_debt: None,
        adjustments: Vec::new(),
        household_shares: [(s(), 6), (second, 4)]
            .into_iter()
            .map(|(seller_site_id, weight)| crate::HouseholdPurchaseShare {
                principal_id: h(),
                seller_site_id,
                good_id: g(),
                unit_id: u(),
                weight,
            })
            .collect(),
        seller_reaches: [(s(), 100), (second, 50)]
            .into_iter()
            .map(|(site_id, opening_reach)| crate::SellerOpeningReach {
                site_id,
                good_id: g(),
                unit_id: u(),
                opening_reach,
            })
            .collect(),
        paying_order: vec![(g(), u())],
        household_wants: vec![],
    });
    let rows = household_rows(&mut state);
    rows.offers.clear();
    for site in [s(), second] {
        rows.offers.push(SellerOffer {
            site_id: site,
            good_id: g(),
            unit_id: u(),
            unit_price: cash(4),
            pricing: PricePolicy::Responsive {
                minimum: cash(4),
                maximum: cash(4),
                step: cash(1),
                target_stock: 0,
            },
        });
    }
    let mut row = rows.household_purchases[0].clone();
    row.retailer_site_id = second;
    rows.household_purchases.push(row);
    crate::canonicalize(rows);
    (
        MaterialCatalog::try_new(catalog).expect("valid fixture definitions"),
        state,
    )
}

fn with_policy_tables(catalog: MaterialCatalog, keep: bool) -> MaterialCatalog {
    let mut definition = catalog.into_definition();
    if !keep {
        let policy = definition.market_clearing.as_mut().expect("a policy");
        policy.household_shares.clear();
        policy.seller_reaches.clear();
    }
    MaterialCatalog::try_new(definition).expect("valid definitions")
}

#[test]
fn two_rows_of_a_key_with_shares_are_admitted_in_seller_order() {
    let (catalog, state) = opening_with_two_rows();
    super::validate(&catalog, &state).expect("two rows with their shares pass validation");
    let sellers: Vec<_> = household_rows(&mut state.clone())
        .household_purchases
        .iter()
        .map(|row| row.retailer_site_id)
        .collect();
    assert_eq!(sellers, vec![s(), second_seller()]);
    let (_, mut shuffled) = opening_with_two_rows();
    household_rows(&mut shuffled).household_purchases.reverse();
    crate::canonicalize(household_rows(&mut shuffled));
    assert_eq!(shuffled, state, "the sort key ends with the seller");
}

#[test]
fn a_second_row_without_shares_is_refused() {
    let (catalog, state) = opening_with_two_rows();
    let catalog = with_policy_tables(catalog, false);
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::FinalDemandInvariant)
    );
}

#[test]
fn the_same_seller_twice_is_a_duplicate_row() {
    let (catalog, mut state) = opening_with_two_rows();
    let rows = household_rows(&mut state);
    rows.household_purchases[1].retailer_site_id = s();
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::DuplicateRow)
    );
}

#[test]
fn a_share_for_a_single_row_is_refused() {
    let (catalog, mut state) = opening_with_two_rows();
    household_rows(&mut state).household_purchases.truncate(1);
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::FinalDemandInvariant)
    );
}

#[test]
fn a_share_for_no_row_of_the_key_is_refused() {
    let (catalog, mut state) = opening_with_two_rows();
    let rows = household_rows(&mut state);
    rows.household_purchases[1].retailer_site_id = SiteId::from_bytes([10; 32]);
    assert_eq!(
        super::validate(&catalog, &state),
        Err(MaterialCircuitError::FinalDemandInvariant)
    );
}

#[test]
fn rows_of_one_key_with_different_caps_are_refused() {
    for edit in [
        (|row: &mut HouseholdPurchasePolicy| row.maximum_purchase = 3)
            as fn(&mut HouseholdPurchasePolicy),
        |row| row.target_closing_stock = 1,
        |row| row.enabled = false,
    ] {
        let (catalog, mut state) = opening_with_two_rows();
        edit(&mut household_rows(&mut state).household_purchases[1]);
        assert_eq!(
            super::validate(&catalog, &state),
            Err(MaterialCircuitError::FinalDemandInvariant)
        );
    }
}

/// The fixture with a want, paid a wage of $4.000012 at its opening (4 hours at $1.000003), taxed at
/// two wage rates (20 and 5 percent) by two public accounts. The amounts are odd so that every
/// rate rounds.
fn taxed_with_a_want() -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = opening_with_a_want();
    let publics = [
        PublicAccountId::from_bytes([40; 32]),
        PublicAccountId::from_bytes([41; 32]),
    ];
    let location = "county:26163"
        .parse()
        .expect("the authored literal parses as the declared type");
    let e = economy(&mut state);
    e.employment[0].compensation = LaborCompensation::Wage(cash(1_000_003));
    let mut accounts = vec![
        CashAccount {
            id: AccountId::Site(s()),
            cash: cash(10_000_000),
        },
        CashAccount {
            id: AccountId::Household(h()),
            cash: cash(16),
        },
    ];
    for public in publics {
        accounts.push(CashAccount {
            id: AccountId::Public(public),
            cash: cash(0),
        });
    }
    e.book = MonetaryBook::open(accounts).expect("the fixture opens the authored source");
    e.costs = HistoricalCostBook::open(
        &e.book,
        [AccountId::Site(s()), AccountId::Household(h())]
            .into_iter()
            .map(|owner| StockCarryingValue {
                owner,
                good_id: g(),
                unit_id: u(),
                amount: cash(0),
            })
            .collect(),
        vec![],
        vec![],
        vec![],
    )
    .expect("the fixture opens the authored source");
    for (public, rate_bps) in publics.into_iter().zip([2_000, 500]) {
        e.financial.locations.push(crate::InstitutionLocation {
            account: AccountId::Public(public),
            location,
        });
        e.financial.taxes.push(crate::TaxPolicy {
            payer: AccountId::Household(h()),
            public_recipient: public,
            basis: TaxBasis::WageIncome,
            rate_bps,
            cash_floor: cash(0),
        });
    }
    (catalog, state)
}

#[test]
fn the_tax_held_back_is_what_the_close_assesses_to_the_millionth() {
    let (catalog, state) = taxed_with_a_want();
    let closed = crate::advance_material_circuit(&catalog, &state)
        .expect("the taxed fixture's period closes");
    let paid: i128 = closed
        .wage_accruals
        .iter()
        .map(|accrual| accrual.amount.micro_units())
        .sum();
    assert_eq!(paid, 4_000_012, "the wage was booked at the opening");
    let opened = HouseholdLists::open(
        &catalog,
        &state,
        &closed.wage_accruals,
        &SharedCustom::default(),
    )
    .expect("the taxed fixture's lists open");
    for principal in [h(), FinalDemandPrincipalId::from_bytes([77; 32])] {
        let assessed: i128 = closed
            .taxes
            .iter()
            .filter(|row| {
                row.payer == AccountId::Household(principal) && row.basis == TaxBasis::WageIncome
            })
            .map(|row| row.assessed.micro_units())
            .sum();
        assert_eq!(
            opened.tax_ahead(principal).micro_units(),
            assessed,
            "the account {principal:?}"
        );
    }
    // Each row is rounded alone: the two rates give two assessments that are not zero.
    assert!(closed
        .taxes
        .iter()
        .filter(|row| row.payer == AccountId::Household(h()))
        .all(|row| row.assessed.micro_units() > 0));
    assert!(opened.tax_ahead(h()).micro_units() > 0);
}

/// The fixture with a market policy that asks for the resting price, or not, and `hours` made available by the
/// workplace's one member in period 1.
fn resting_fixture(asks: bool, hours: u64) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = opening_with_a_want();
    let mut definition = catalog.into_definition();
    if asks {
        definition
            .market_clearing
            .as_mut()
            .expect("the fixture has a policy")
            .adjustments = vec![crate::AdjustmentRule::RestingPrice];
    }
    economy(&mut state).member_labor[0].available_hours = hours;
    fixture(definition, state)
}

#[test]
fn a_workplace_with_hands_does_not_rest() {
    let (catalog, state) = resting_fixture(true, 8);
    assert!(!crate::adjustment::rests(&catalog, &state, s(), 0));
}

#[test]
fn a_workplace_with_goods_on_offer_does_not_rest() {
    let (catalog, state) = resting_fixture(true, 0);
    assert!(!crate::adjustment::rests(&catalog, &state, s(), 3));
}

#[test]
fn an_idle_workplace_rests() {
    let (catalog, state) = resting_fixture(true, 0);
    assert!(crate::adjustment::rests(&catalog, &state, s(), 0));
    let (catalog, state) = resting_fixture(false, 0);
    assert!(
        !crate::adjustment::rests(&catalog, &state, s(), 0),
        "a catalog that does not ask never rests"
    );
}

#[test]
fn only_the_closing_period_s_hours_count() {
    let (catalog, mut state) = resting_fixture(true, 0);
    economy(&mut state)
        .member_labor
        .push(crate::MemberLaborCapacityRow {
            member_id: StaffingMemberId::from_bytes(s().as_bytes()),
            period: 2,
            available_hours: 8,
        });
    assert!(crate::adjustment::rests(&catalog, &state, s(), 0));
    let other = SiteId::from_bytes([42; 32]);
    assert!(
        crate::adjustment::rests(&catalog, &state, other, 0),
        "a site with no employment terms has no hands"
    );
}

#[test]
fn only_a_catalog_that_asks_quotes_goods_before_the_plans() {
    use crate::AdjustmentRule;
    let ask = |rules: Vec<AdjustmentRule>| {
        let (catalog, state) = opening_with_a_want();
        let mut definition = catalog.into_definition();
        definition
            .market_clearing
            .as_mut()
            .expect("the fixture has a policy")
            .adjustments = rules;
        fixture(definition, state).0
    };
    assert!(!crate::recurring::prices::asks_step_down(&ask(vec![])));
    assert!(!crate::recurring::prices::asks_step_down(&ask(vec![
        AdjustmentRule::RestingPrice
    ])));
    assert!(crate::recurring::prices::asks_step_down(&ask(vec![
        AdjustmentRule::GoodsStepDown
    ])));
}

#[test]
fn a_scaled_want_is_floored_on_its_whole_quantity() {
    let want = |units_per_basis: u64, scale_bps: u32| crate::HouseholdWant {
        principal_id: h(),
        tier: WantTier::Luxury,
        good_id: g(),
        unit_id: u(),
        basis: HouseholdNeedBasis::Persons,
        units_per_basis,
        scale_bps,
    };
    let cohort = |persons: u64| crate::HouseholdCohort {
        kind: HouseholdKind::Ordinary,
        principal_id: h(),
        households: persons,
        persons,
    };
    assert_eq!(want(2, 10_000).quantity(&cohort(5)), Ok(10));
    assert_eq!(want(2, 12_500).quantity(&cohort(5)), Ok(12));
    assert_eq!(want(2, 20_000).quantity(&cohort(5)), Ok(20));
    assert_eq!(want(1, 15_000).quantity(&cohort(3)), Ok(4));
    assert_eq!(want(1, 9_000).quantity(&cohort(10)), Ok(9));
    assert_eq!(
        want(u64::MAX, 20_000).quantity(&cohort(1)),
        Err(MaterialCircuitError::Arithmetic)
    );
    assert_eq!(
        want(u64::MAX, 10_000).quantity(&cohort(2)),
        Err(MaterialCircuitError::Arithmetic)
    );
}

/// The two-shop fixture with the household's cohort at `persons`, a stock target of `target` and a cap that
/// does not bind on both rows, and the shops' hours: the first at its opening reach, the second at `hours`.
fn two_shops(
    persons: u64,
    target: u64,
    second_hours: u64,
) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = opening_with_two_rows();
    let staffed = [(s(), 100), (second_seller(), second_hours)];
    state.labor = staffed
        .iter()
        .map(|&(site_id, available)| LaborCapacityRow {
            site_id,
            unit_id: hours(),
            period: 1,
            available,
        })
        .collect();
    let member = |site: SiteId| StaffingMemberId::from_bytes(site.as_bytes());
    economy(&mut state).employment = staffed
        .iter()
        .map(|&(site_id, _)| EmploymentTerms {
            member_id: member(site_id),
            site_id,
            unit_id: hours(),
            payee: h(),
            compensation: LaborCompensation::Wage(cash(4)),
        })
        .collect();
    economy(&mut state).member_labor = staffed
        .iter()
        .map(
            |&(site_id, available_hours)| crate::MemberLaborCapacityRow {
                member_id: member(site_id),
                period: 1,
                available_hours,
            },
        )
        .collect();
    household_rows(&mut state).attendance = staffed
        .iter()
        .map(|&(site_id, planned_hours)| AttendancePlan {
            site_id,
            unit_id: hours(),
            period: 1,
            planned_hours,
        })
        .collect();
    let rows = household_rows(&mut state);
    rows.households[0].persons = persons;
    for row in &mut rows.household_purchases {
        row.target_closing_stock = target;
        row.maximum_purchase = 100;
    }
    (catalog, state)
}

fn intents_of(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Vec<(SiteId, OrderId, u64)> {
    let custom = SharedCustom::open(catalog, state).expect("the weights read");
    let rows = state.recurring_economy().expect("a monetary fixture");
    super::households::household_intents(catalog, state, rows, &custom)
        .expect("the intents are made")
        .iter()
        .map(|i| (i.retailer_site_id, i.order_id, i.requested_quantity))
        .collect()
}

#[test]
fn a_goods_need_is_asked_of_each_shop_by_its_part() {
    let key = (h(), g(), u());
    // A need of 10 with a target of 2 and nothing in stock asks 12: 72 / 10 = 7 r 2 and 48 / 10 = 4 r 8, the
    // floors make 11 and the one left goes to the larger remainder.
    let (catalog, state) = two_shops(10, 2, 50);
    let intents = intents_of(&catalog, &state);
    let asked: Vec<_> = intents
        .iter()
        .map(|&(site, _, quantity)| (site, quantity))
        .collect();
    assert_eq!(asked, vec![(s(), 7), (second_seller(), 5)]);
    assert_eq!(
        intents.iter().map(|i| i.1).collect::<Vec<_>>(),
        vec![
            super::households::recurring_household_seller_order_id(1, key, s()),
            super::households::recurring_household_seller_order_id(1, key, second_seller()),
        ]
    );
    // The second shop's hours at half its opening reach make the weights 6 and 2: a need of 10 asks 8 and 2.
    let (catalog, state) = two_shops(10, 0, 25);
    let asked: Vec<_> = intents_of(&catalog, &state).iter().map(|i| i.2).collect();
    assert_eq!(asked, vec![8, 2]);
    // A shop shut asks nothing and the other the whole need.
    let (catalog, state) = two_shops(10, 0, 0);
    let asked: Vec<_> = intents_of(&catalog, &state).iter().map(|i| i.2).collect();
    assert_eq!(asked, vec![10, 0]);
}

/// The two-shop fixture with its good a service of two clinics of the household's place, and a comfort of half
/// the need: each clinic makes one unit of the service for ten hours, at ten batches or a hundred hours at
/// most, and the second clinic's hours are `second_hours`.
pub(crate) fn two_clinics(second_hours: u64) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = two_shops(10, 0, second_hours);
    let mut definition = catalog.into_definition();
    definition.commodities[0].kind = crate::CommodityKind::PeriodService {
        stage: ServiceStage::LocalServiceProvision,
    };
    definition.merchants.clear();
    definition.handling_coefficients.clear();
    let sites = [s(), second_seller()];
    let process = |site: SiteId| ProcessId::from_bytes(site.as_bytes());
    definition.process_outputs = sites
        .iter()
        .map(|&site| crate::ProcessOutput {
            process_id: process(site),
            site_id: site,
            good_id: g(),
            unit_id: u(),
            quantity_per_batch: 1,
        })
        .collect();
    definition.labor_coefficients = sites
        .iter()
        .map(|&site| crate::LaborCoefficient {
            process_id: process(site),
            unit_id: hours(),
            quantity_per_batch: 10,
        })
        .collect();
    let policy = definition.market_clearing.as_mut().expect("a policy");
    for reach in &mut policy.seller_reaches {
        reach.opening_reach = 10;
    }
    policy.household_wants = vec![crate::HouseholdWant {
        principal_id: h(),
        tier: WantTier::Comfort,
        good_id: g(),
        unit_id: u(),
        basis: HouseholdNeedBasis::Persons,
        units_per_basis: 1,
        scale_bps: 5_000,
    }];
    household_rows(&mut state).production = sites
        .iter()
        .map(|&site_id| crate::ProductionDemandPolicy {
            process_id: process(site_id),
            site_id,
            output_buffer: 0,
            planned_batches: 1,
        })
        .collect();
    household_rows(&mut state)
        .production
        .sort_by_key(|row| row.process_id);
    state.service_connections = sites
        .iter()
        .map(|&provider_site_id| crate::ServiceConnection {
            provider_site_id,
            buyer: AccountId::Household(h()),
            good_id: g(),
            unit_id: u(),
        })
        .collect();
    state.service_connections.sort();
    state.inventory.clear();
    household_rows(&mut state).household_stocks.clear();
    state.capacities = sites
        .iter()
        .map(|&site| crate::CapacityRow {
            process_id: process(site),
            site_id: site,
            period: 1,
            available_batches: 10,
        })
        .collect();
    (
        MaterialCatalog::try_new(definition).expect("valid fixture definitions"),
        state,
    )
}

#[test]
fn a_service_need_and_want_are_asked_of_each_clinic_by_its_part() {
    let asked = |second_hours: u64| {
        let (catalog, state) = two_clinics(second_hours);
        let custom = SharedCustom::open(&catalog, &state).expect("the weights read");
        crate::services::requests(&catalog, &state, &custom)
            .expect("the requests are made")
            .iter()
            .map(|r| (r.provider, r.tier, r.requested))
            .collect::<Vec<_>>()
    };
    let comfort = Some(WantTier::Comfort);
    let second = second_seller();
    // The care need of 10 asks 6 and 4; the comfort of 5 asks 3 and 2 (5 x 6 / 10 and 5 x 4 / 10).
    assert_eq!(
        asked(100),
        vec![
            (s(), None, 6),
            (s(), comfort, 3),
            (second, None, 4),
            (second, comfort, 2),
        ]
    );
    // The second clinic's reach at half: the need asks 8 and 2 (weights 6 and 2).
    let halved = asked(50);
    assert_eq!(
        halved
            .iter()
            .filter(|r| r.1.is_none())
            .map(|r| r.2)
            .collect::<Vec<_>>(),
        vec![8, 2]
    );
}

#[test]
fn the_list_holds_one_item_a_seller() {
    let (catalog, state) = two_clinics(100);
    let custom = SharedCustom::open(&catalog, &state).expect("the weights read");
    let lists = HouseholdLists::open(&catalog, &state, &[], &custom).expect("the lists open");
    let items: Vec<_> = lists
        .account_items(h())
        .iter()
        .map(|i| (i.tier, i.seller, i.wanted))
        .collect();
    let second = second_seller();
    assert_eq!(
        items,
        vec![(1, s(), 6), (1, second, 4), (2, s(), 3), (2, second, 2)]
    );
    let mut lists = lists;
    // Each seller's market reads its own item: the need rung and the comfort rung of that seller.
    let rungs = lists
        .rungs(h(), g(), u(), second, 4)
        .expect("the second clinic's rungs");
    assert_eq!(
        rungs.iter().map(|r| r.rung.wanted).collect::<Vec<_>>(),
        vec![4, 2]
    );
    let bought: Vec<_> = rungs.iter().map(|r| (r.order_id, r.rung.wanted)).collect();
    lists
        .settle(h(), g(), u(), second, &bought, cash(4))
        .expect("the second clinic's items settle");
    // The first clinic's items are still to buy: a market settles only its own seller's items.
    let first = lists
        .rungs(h(), g(), u(), s(), 6)
        .expect("the first clinic's rungs");
    lists
        .settle(
            h(),
            g(),
            u(),
            s(),
            &first.iter().map(|r| (r.order_id, 0)).collect::<Vec<_>>(),
            cash(4),
        )
        .expect("the first clinic's items settle on their own");
}

/// The two-shop fixture as a whole period can run it: the second shop holds stock and an account, and the
/// household has cash for its whole need at the posted price.
fn two_shops_to_play(second_hours: u64) -> (MaterialCatalog, MaterialCircuitState) {
    two_shops_to_play_at(second_hours, (4, 16, 4))
}

/// The same with the household's persons, its cash and the shops' posted price (micros) as given.
fn two_shops_to_play_at(
    second_hours: u64,
    (persons, household_cash, price): (u64, i128, i128),
) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = two_shops(persons, 0, second_hours);
    for offer in &mut household_rows(&mut state).offers {
        offer.unit_price = cash(price);
        offer.pricing = PricePolicy::Responsive {
            minimum: cash(price),
            maximum: cash(price),
            step: cash(1),
            target_stock: 0,
        };
    }
    let second = second_seller();
    // Each shop has its own handling room.
    let mut definition = catalog.into_definition();
    definition.merchants[1].capacity_id = CorridorId::from_bytes([7; 32]);
    state.corridor_capacities = definition
        .merchants
        .iter()
        .map(|merchant| crate::CorridorCapacity {
            corridor_id: merchant.capacity_id,
            period: 1,
            available_grams: 1_000,
        })
        .collect();
    state.corridor_capacities.sort();
    let catalog = MaterialCatalog::try_new(definition).expect("valid fixture definitions");
    state.inventory.push(InventoryRow {
        site_id: second,
        good_id: g(),
        unit_id: u(),
        quantity: 8,
    });
    state
        .inventory
        .sort_by_key(|row| (row.site_id, row.good_id, row.unit_id));
    open_two_books(&mut state, household_cash);
    (catalog, state)
}

/// The money of the two-seller fixtures: each seller $0.1 and the household `household_cash` micros, with no
/// stock carried at cost.
pub(crate) fn open_two_books(state: &mut MaterialCircuitState, household_cash: i128) {
    let second = second_seller();
    let e = economy(state);
    e.book = MonetaryBook::open(
        [
            (AccountId::Site(s()), 100_000),
            (AccountId::Site(second), 100_000),
            (AccountId::Household(h()), household_cash),
        ]
        .into_iter()
        .map(|(id, amount)| CashAccount {
            id,
            cash: cash(amount),
        })
        .collect(),
    )
    .expect("the fixture opens the authored source");
    e.costs = HistoricalCostBook::open(
        &e.book,
        [
            AccountId::Site(s()),
            AccountId::Site(second),
            AccountId::Household(h()),
        ]
        .into_iter()
        .map(|owner| StockCarryingValue {
            owner,
            good_id: g(),
            unit_id: u(),
            amount: cash(0),
        })
        .collect(),
        vec![],
        vec![],
        vec![],
    )
    .expect("the fixture opens the authored source");
}

#[test]
fn a_period_plays_a_household_buying_from_two_shops() {
    let (catalog, state) = two_shops_to_play(50);
    let closed =
        crate::advance_material_circuit(&catalog, &state).expect("the two-shop period closes");
    let key = (h(), g(), u());
    let rows: Vec<_> = closed
        .household_demand
        .iter()
        .map(|r| {
            (
                r.retailer_site_id,
                r.order_id,
                r.required_quantity,
                r.requested_quantity,
            )
        })
        .collect();
    // A need of 4 over the weights 6 and 4: 24 / 10 = 2 r 4 and 16 / 10 = 1 r 6, the one left to the second.
    assert_eq!(
        rows,
        vec![
            (
                s(),
                super::households::recurring_household_seller_order_id(1, key, s()),
                4,
                2
            ),
            (
                second_seller(),
                super::households::recurring_household_seller_order_id(1, key, second_seller()),
                4,
                2
            ),
        ]
    );
    let bought: u64 = closed
        .household_demand
        .iter()
        .map(|r| r.fulfilled_quantity)
        .sum();
    assert_eq!(bought, 4, "the need is met at the two shops");
}

/// A played period of the two-shop fixture: what each shop was asked, by its site, with the household's
/// persons at `persons` and the attendance plan of `planned` (site, hours) rows set as given.
fn asked_in_a_played_period(
    persons: u64,
    second_hours: u64,
    planned: &[(SiteId, u64)],
) -> Vec<(SiteId, u64)> {
    let (catalog, mut state) = two_shops_to_play(second_hours);
    household_rows(&mut state).households[0].persons = persons;
    for &(site, hours_planned) in planned {
        for plan in &mut household_rows(&mut state).attendance {
            if plan.site_id == site {
                plan.planned_hours = hours_planned;
            }
        }
    }
    let closed =
        crate::advance_material_circuit(&catalog, &state).expect("the two-shop period closes");
    closed
        .household_demand
        .iter()
        .map(|r| (r.retailer_site_id, r.requested_quantity))
        .collect()
}

#[test]
fn a_low_attendance_plan_keeps_the_weight() {
    // A need of 10 over the opening weights 6 and 4 asks 6 and 4.
    let full = asked_in_a_played_period(10, 50, &[]);
    assert_eq!(full, vec![(s(), 6), (second_seller(), 4)]);
    // The first shop's plan is half its people's hours. Its reach reads its people, so the ask is as before
    // (weights read off the plan would be 3 and 4, and ask 4 and 6).
    let planned = asked_in_a_played_period(10, 50, &[(s(), 50)]);
    assert_eq!(planned, full);
}

#[test]
fn nobody_at_work_weighs_nothing() {
    // The second shop's members offer no hours: its weight is 0 and the first is asked the whole need.
    let asked = asked_in_a_played_period(10, 0, &[]);
    assert_eq!(asked, vec![(s(), 10), (second_seller(), 0)]);
}

/// The money one shop was paid in a played period: its demand receipts' quantities at the market's price.
fn paid_to(closed: &MaterialCircuitTransition, shop: SiteId) -> (u64, i128, i128) {
    let rows: Vec<_> = closed
        .household_demand
        .iter()
        .filter(|r| r.retailer_site_id == shop)
        .collect();
    let quantity: u64 = rows.iter().map(|r| r.fulfilled_quantity).sum();
    let price = rows.first().map_or(0, |r| r.unit_price.micro_units());
    (quantity, price, price * i128::from(quantity))
}

#[test]
fn a_short_shop_takes_only_its_share_of_the_purse() {
    // Cash $1,000, a need of 10 over the weights 6 and 4 at a posted $10: the parts are 6 and 4, costing $60
    // and $40, so the shops see $600 and $400 of the purse. The first shop holds 3 units.
    let dollars = 1_000_000_i128;
    // The household is paid 600 micros of wages as the period opens (150 hours at 4 micros): it starts 600 short
    // of $1,000, so that its purse at the first market is exactly $1,000.
    let (catalog, mut state) = two_shops_to_play_at(50, (10, 1_000 * dollars - 600, 10 * dollars));
    for row in &mut state.inventory {
        if row.site_id == s() {
            row.quantity = 3;
        }
        if row.site_id == second_seller() {
            row.quantity = 100;
        }
    }
    let closed = crate::advance_material_circuit(&catalog, &state).expect("the period closes");
    let asked: Vec<_> = closed
        .household_demand
        .iter()
        .map(|r| (r.retailer_site_id, r.requested_quantity))
        .collect();
    // The second shop's figure holds the 3 units that the first could not serve (below).
    assert_eq!(asked, vec![(s(), 6), (second_seller(), 7)]);
    // The lowest price above $10 at which floor(600 / p) <= 3 is $150.000001: 3 units, $450.000003. Under
    // the whole purse it would be $250.000001 and $750.000003.
    assert_eq!(
        paid_to(&closed, s()),
        (3, 150 * dollars + 1, 450 * dollars + 3)
    );
    // The second shop (posted $10, hours for 50, its own ask 4) has room 46 and takes the 3 the first could not
    // serve, with the $149.999997 the first did not spend: the household bids 7 with $549.999997 and buys 7 for
    // $70, and its need of 10 is met.
    assert_eq!(
        paid_to(&closed, second_seller()),
        (7, 10 * dollars, 70 * dollars)
    );
    let bought: u64 = closed
        .household_demand
        .iter()
        .map(|r| r.fulfilled_quantity)
        .sum();
    assert_eq!(bought, 10);
}

/// The two-shop world of the short shop with the weights, the stock and the hours of its two shops as given by
/// role: the heavy shop (weight 6, 3 units in stock) and the light one (weight 4, 100 units), each with hours for
/// 50 units and a reach of 50. `heavy` is the site that plays the heavy role.
fn short_heavy_shop_world(
    heavy: SiteId,
) -> (MaterialCatalog, MaterialCircuitState, SiteId, SiteId) {
    short_heavy_shop_world_with(heavy, 50)
}

/// The same with the light shop's hours (and its reach) at `light_hours`.
fn short_heavy_shop_world_with(
    heavy: SiteId,
    light_hours: u64,
) -> (MaterialCatalog, MaterialCircuitState, SiteId, SiteId) {
    let dollars = 1_000_000_i128;
    let light = if heavy == s() { second_seller() } else { s() };
    // The hours of the two shops at 4 micros are paid at the opening: the household starts that much short of
    // $1,000, so that its purse at the first market is exactly $1,000.
    let paid = 4 * i128::from(50 + light_hours);
    let (catalog, mut state) = two_shops_to_play_at(50, (10, 1_000 * dollars - paid, 10 * dollars));
    let hours_of = |site: SiteId| if site == light { light_hours } else { 50 };
    for row in &mut state.labor {
        row.available = hours_of(row.site_id);
    }
    let rows = household_rows(&mut state);
    for plan in &mut rows.attendance {
        plan.planned_hours = hours_of(plan.site_id);
    }
    for row in &mut economy(&mut state).member_labor {
        let site = if row.member_id == crate::StaffingMemberId::from_bytes(light.as_bytes()) {
            light
        } else {
            heavy
        };
        row.available_hours = hours_of(site);
    }
    for row in &mut state.inventory {
        row.quantity = if row.site_id == heavy { 3 } else { 100 };
    }
    let mut definition = catalog.into_definition();
    let policy = definition.market_clearing.as_mut().expect("a policy");
    for reach in &mut policy.seller_reaches {
        reach.opening_reach = if reach.site_id == light {
            light_hours
        } else {
            50
        };
    }
    for share in &mut policy.household_shares {
        share.weight = if share.seller_site_id == heavy { 6 } else { 4 };
    }
    (
        MaterialCatalog::try_new(definition).expect("valid fixture definitions"),
        state,
        heavy,
        light,
    )
}

/// One order id as the role of the shop it names, so that two worlds with the shops' ids swapped compare.
fn order_text(roles: &BTreeMap<crate::OrderId, String>, order: crate::OutboundOrderId) -> String {
    let (kind, id) = match order {
        crate::OutboundOrderId::Delivery(id) => ("delivery", id),
        crate::OutboundOrderId::LocalFinalDemand(id) => ("local", id),
        crate::OutboundOrderId::Service(id) => ("service", id),
    };
    format!(
        "{kind}:{}",
        roles.get(&id).cloned().unwrap_or_else(|| format!("{id:?}"))
    )
}

/// A cash account as text, a shop by its role.
fn account_text(heavy: SiteId, light: SiteId, account: AccountId) -> String {
    match account {
        AccountId::Site(site) if site == heavy => "heavy".to_owned(),
        AccountId::Site(site) if site == light => "light".to_owned(),
        other => format!("{other:?}"),
    }
}

/// Everything a period's goods market wrote about the two shops, by role and sorted: the money transfers of the
/// households' orders, the demand receipts (fulfillments) and the handling rows.
fn rows_by_role(
    closed: &MaterialCircuitTransition,
    heavy: SiteId,
    light: SiteId,
) -> (Vec<String>, Vec<String>, Vec<String>) {
    let role = |site: SiteId| account_text(heavy, light, AccountId::Site(site));
    let roles: BTreeMap<crate::OrderId, String> = closed
        .household_demand
        .iter()
        .map(|r| (r.order_id, role(r.retailer_site_id)))
        .collect();
    let location = |at: MoneyLocation| match at {
        MoneyLocation::Cash(account) => format!("cash:{}", account_text(heavy, light, account)),
        MoneyLocation::PurchaseReserve(order) => format!("reserve:{}", order_text(&roles, order)),
        MoneyLocation::PayrollReserve(_) => "payroll".to_owned(),
    };
    let mut transfers: Vec<String> = closed
        .money_transfers
        .iter()
        .filter_map(|t| {
            let purpose = match t.purpose {
                MoneyTransferPurpose::PurchaseReservation(o) => {
                    format!("reservation:{}", order_text(&roles, o))
                }
                MoneyTransferPurpose::DeliverySettlement(o) => {
                    format!("settlement:{}", order_text(&roles, o))
                }
                MoneyTransferPurpose::PurchaseRefund(o) => {
                    format!("refund:{}", order_text(&roles, o))
                }
                _ => return None,
            };
            Some(format!(
                "{purpose} {} {} {} {}",
                location(t.debit.location),
                t.debit.delta.micro_units(),
                location(t.credit.location),
                t.credit.delta.micro_units()
            ))
        })
        .collect();
    let mut demand: Vec<String> = closed
        .household_demand
        .iter()
        .map(|r| {
            format!(
                "{} {} {} {} {} {} {}",
                role(r.retailer_site_id),
                r.required_quantity,
                r.requested_quantity,
                r.admitted_quantity,
                r.fulfilled_quantity,
                r.expired_quantity,
                r.unit_price.micro_units()
            )
        })
        .collect();
    let mut handling: Vec<String> = closed
        .handling
        .iter()
        .map(|h| {
            format!(
                "{} {} {} {} {} {}",
                role(h.site_id),
                order_text(&roles, h.order),
                h.feasible_quantity,
                h.handled_quantity,
                h.needed_hours,
                h.used_hours
            )
        })
        .collect();
    transfers.sort();
    demand.sort();
    handling.sort();
    (transfers, demand, handling)
}

#[test]
fn the_order_of_ids_does_not_decide() {
    // The same world with the two shops' ids swapped, the short shop having the lower id and then the higher:
    // each role is served the same units at the same prices, and every sorted transfer, fulfillment and
    // handling row is the same by role.
    let played = |heavy: SiteId| {
        let (catalog, state, heavy, light) = short_heavy_shop_world(heavy);
        let closed = crate::advance_material_circuit(&catalog, &state).expect("the period closes");
        (
            paid_to(&closed, heavy),
            paid_to(&closed, light),
            rows_by_role(&closed, heavy, light),
        )
    };
    let low = played(s());
    let high = played(second_seller());
    assert_eq!(low.0, high.0);
    assert_eq!(low.1, high.1);
    assert_eq!(low.2, high.2);
    let dollars = 1_000_000_i128;
    assert_eq!(low.0 .0, 3, "the short shop sells what it holds");
    assert_eq!(low.1, (7, 10 * dollars, 70 * dollars));
    assert!(!low.2 .0.is_empty() && !low.2 .1.is_empty() && !low.2 .2.is_empty());
}

#[test]
fn a_clinics_purse_is_its_share_of_what_the_household_asks_of_it() {
    // The need of 10 and the comfort of 5 ask 6 + 3 and 4 + 2 units of the clinics: 36 and 24 micros at the
    // posted 4, so a household with 100 micros sees 60 at the first clinic and 40 at the second, on its need
    // and its comfort alike, and its reserves are cut the same way.
    let (catalog, state) = two_clinics(100);
    let mut custom = SharedCustom::open(&catalog, &state).expect("the weights read");
    let requests =
        crate::services::requests(&catalog, &state, &custom).expect("the requests are made");
    crate::services::register_asks(&state, &requests, &mut custom).expect("the asks are posted");
    let key = (h(), g(), u());
    for (provider, seen) in [(s(), 60), (second_seller(), 40)] {
        assert_eq!(custom.purse(&key, provider, cash(100)), Ok(cash(seen)));
    }
    assert_eq!(custom.reserve_part(&key, s(), cash(50)), Ok(cash(30)));
    assert_eq!(
        custom.reserve_part(&key, second_seller(), cash(50)),
        Ok(cash(20))
    );
}

/// The two-clinic fixture as a period can play it: the clinics' posted prices fixed at 4 micros, the books of the
/// two sellers and the household open, and the first clinic's plan of `first` batches, the second's of `second`.
pub(crate) fn two_clinics_to_play(
    household_cash: i128,
    (first, second): (u64, u64),
) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = two_clinics(100);
    open_two_books(&mut state, household_cash);
    let e = economy(&mut state);
    e.costs = HistoricalCostBook::open(&e.book, vec![], vec![], vec![], vec![])
        .expect("the fixture opens the authored source");
    for offer in &mut household_rows(&mut state).offers {
        offer.pricing = PricePolicy::ServiceResponsive {
            minimum: cash(4),
            maximum: cash(4),
            step: cash(1),
        };
    }
    state.production_commitments = [(s(), first), (second_seller(), second)]
        .into_iter()
        .map(|(site_id, planned_batches)| crate::ProductionCommitment {
            process_id: ProcessId::from_bytes(site_id.as_bytes()),
            site_id,
            period: 1,
            planned_batches,
        })
        .collect();
    state.production_commitments.sort_by_key(|c| c.process_id);
    (catalog, state)
}

#[test]
fn carries_take_only_the_room_left() {
    // The light shop has hours for 6 units and its own ask is 4: it has room for 2 of the 3 units that the short
    // heavy shop could not serve. It is asked 6, which it can supply, so it is not short and sells at its posted
    // price; the household's last unit is unmet, since both its sellers are full.
    let dollars = 1_000_000_i128;
    let (catalog, state, heavy, light) = short_heavy_shop_world_with(s(), 6);
    let closed = crate::advance_material_circuit(&catalog, &state).expect("the period closes");
    assert_eq!(
        paid_to(&closed, heavy),
        (3, 150 * dollars + 1, 450 * dollars + 3)
    );
    assert_eq!(paid_to(&closed, light), (6, 10 * dollars, 60 * dollars));
    let light_market = closed
        .market_clearings
        .iter()
        .any(|receipt| receipt.site_id == light);
    assert!(!light_market, "the light shop's market was not short");
}

#[test]
fn what_the_last_row_could_not_serve_is_offered_nowhere() {
    // The light shop has room for 2 of the 3 units that the short heavy shop could not serve: the household's
    // tenth unit is unmet. It is offered at no third seller (there is none), the receipts show the need met by
    // 9 of 10, and the money of the unmet unit is back in the household's cash, nothing held in a reserve.
    let dollars = 1_000_000_i128;
    let (catalog, mut state, heavy, light) = short_heavy_shop_world_with(s(), 6);
    let principal = household_rows(&mut state).households[0].principal_id;
    let before = economy(&mut state)
        .book
        .cash(AccountId::Household(principal))
        .expect("the household holds cash")
        .micro_units();
    let mut closed = crate::advance_material_circuit(&catalog, &state).expect("the period closes");
    let mut rows: Vec<_> = closed
        .household_demand
        .iter()
        .map(|r| {
            (
                r.retailer_site_id,
                r.requested_quantity,
                r.fulfilled_quantity,
            )
        })
        .collect();
    rows.sort();
    let mut expected = vec![(heavy, 6, 3), (light, 6, 6)];
    expected.sort();
    assert_eq!(rows, expected);
    let fulfilled: u64 = closed
        .household_demand
        .iter()
        .map(|r| r.fulfilled_quantity)
        .sum();
    assert_eq!(fulfilled, 9, "the need of 10 is unmet by one unit");
    assert!(closed
        .household_demand
        .iter()
        .all(|r| r.required_quantity == 10));
    let book = &economy(&mut closed.state).book;
    assert!(
        book.snapshot().purchases.is_empty(),
        "no reserve is left holding the unmet unit's money"
    );
    let after = book
        .cash(AccountId::Household(principal))
        .expect("the household holds cash")
        .micro_units();
    // Wages of 4 micros an hour for the 56 hours its members worked; it paid $450.000003 and $60.
    let spent = 450 * dollars + 3 + 60 * dollars;
    assert_eq!(before - after, spent - 4 * 56);
}
