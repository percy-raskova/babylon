//! Actual utility performance changes provisioning burden through service use.

use babylon_material_circuit::AccountId;
use babylon_material_circuit::AttendancePlan;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::HouseholdCohort;
use babylon_material_circuit::HouseholdKind;
use babylon_material_circuit::HouseholdNeed;
use babylon_material_circuit::HouseholdNeedBasis;
use babylon_material_circuit::HouseholdPurchasePolicy;
use babylon_material_circuit::HouseholdTimeAccounting;
use babylon_material_circuit::HouseholdTimeBasis;
use babylon_material_circuit::HouseholdTimeBook;
use babylon_material_circuit::HouseholdTimeCommitment;
use babylon_material_circuit::HouseholdTimePolicy;
use babylon_material_circuit::HouseholdUnmetTimeBurden;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialPurchase;
use babylon_material_circuit::OrderId;
use babylon_material_circuit::PricePolicy;
use babylon_material_circuit::ProductionDemandPolicy;
use babylon_material_circuit::RecurringEconomy;
use babylon_material_circuit::SellerOffer;
use babylon_material_circuit::ServiceConnection;
use babylon_material_circuit::ServiceOrder;
use babylon_material_circuit::{MaterialCircuitState, MaterialCircuitTransition};

#[allow(
    clippy::too_many_lines,
    reason = "a conformance scenario builds its whole fixture and asserts the full trajectory in one test"
)]
fn time_service_opening(input: u64) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = crate::opening();
    state.inventory[0].quantity = input;
    state.service_connections.push(ServiceConnection {
        provider_site_id: crate::site(2),
        buyer: AccountId::Household(crate::household()),
        good_id: crate::good(2),
        unit_id: crate::unit(2),
    });
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    let household_needs = vec![HouseholdNeed {
        principal_id: crate::household(),
        good_id: crate::good(2),
        unit_id: crate::unit(2),
        basis: HouseholdNeedBasis::Households,
        units_per_basis: 1,
    }];
    let recurring = RecurringEconomy {
        households: vec![HouseholdCohort {
            principal_id: crate::household(),
            kind: HouseholdKind::Ordinary,
            households: 1,
            persons: 4,
        }],
        household_stocks: vec![],
        household_purchases: vec![HouseholdPurchasePolicy {
            principal_id: crate::household(),
            retailer_site_id: crate::site(2),
            good_id: crate::good(2),
            unit_id: crate::unit(2),
            target_closing_stock: 0,
            maximum_purchase: 1,
            enabled: true,
        }],
        offers: (1..=3)
            .map(|n| SellerOffer {
                site_id: crate::site(n),
                good_id: crate::good(n),
                unit_id: crate::unit(n),
                unit_price: crate::money(if n == 2 { 3 } else { 2 }),
                pricing: PricePolicy::Fixed,
            })
            .collect(),
        replenishment: vec![],
        production: (1..=3)
            .map(|n| ProductionDemandPolicy {
                process_id: crate::process(n),
                site_id: crate::site(n),
                output_buffer: 0,
                planned_batches: if n == 1 { 2 } else { 1 },
            })
            .collect(),
        attendance: (1..=3)
            .map(|n| AttendancePlan {
                site_id: crate::site(n),
                unit_id: crate::unit(9),
                period: 1,
                planned_hours: if n == 1 { 2 } else { 1 },
            })
            .collect(),
        last_household_admission_period: 0,
        last_household_consumption_period: 0,
    };
    let needs = household_needs.clone();
    economy.recurring = Some(Box::new(recurring));
    let time_policy = HouseholdTimePolicy {
        principal_id: crate::household(),
        labor_unit_id: crate::unit(9),
        eligible_persons: 4,
        hours_per_eligible_person: 8,
        protected: HouseholdTimeCommitment {
            basis: HouseholdTimeBasis::Households,
            hours_per_basis: 2,
        },
        routine_provisioning: HouseholdTimeCommitment {
            basis: HouseholdTimeBasis::Households,
            hours_per_basis: 3,
        },
        unmet_burdens: vec![HouseholdUnmetTimeBurden {
            good_id: crate::good(2),
            unit_id: crate::unit(2),
            hours_per_unmet_unit: 5,
        }],
        hours_without_a_home: 0,
    };
    economy.household_time = HouseholdTimeAccounting::Modeled(HouseholdTimeBook::default());
    let mut catalog = catalog.into_definition();
    catalog.household_time_policy = vec![time_policy];
    catalog.household_needs = needs;
    catalog.service_inputs.clear();

    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    let state = babylon_material_circuit::admit_material_purchase(
        &catalog,
        &state,
        MaterialPurchase::Service(ServiceOrder {
            order_id: OrderId::from_bytes([1; 32]),
            performance_period: 1,
            provider_site_id: crate::site(1),
            buyer: AccountId::Site(crate::site(2)),
            good_id: crate::good(1),
            unit_id: crate::unit(1),
            quantity: 1,
        }),
        crate::money(2),
    )
    .expect("the fixture admits the authored purchase")
    .0;
    (catalog, state)
}

#[test]
fn household_service_performance_relaxes_only_its_actual_unmet_time_burden() {
    let (catalog, opening) = time_service_opening(1);
    let supplied = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period");
    let (catalog, opening) = time_service_opening(0);
    let interrupted = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period");
    assert_eq!(supplied.household_services[0].satisfied_quantity, 1);
    assert_eq!(interrupted.household_services[0].unmet_quantity, 1);
    assert_eq!(supplied.household_time[0].attended_hours, 4);
    assert_eq!(interrupted.household_time[0].attended_hours, 4);
    assert_eq!(supplied.household_time[0].unpaid_requested_hours, 3);
    assert_eq!(interrupted.household_time[0].unpaid_requested_hours, 8);
    assert_eq!(supplied.household_time[0].contribution_available_hours, 23);
    assert_eq!(
        interrupted.household_time[0].contribution_available_hours,
        18
    );
}

/// A completed local service can meet a household-period housing requirement
/// while the gross and residual household-hour partitions stay identical.
#[test]
fn housing_service_improvement_without_a_captured_housing_burden_adds_no_hours() {
    let close = |input| {
        let (catalog, opening) = time_service_opening(input);
        let mut definition = catalog.into_definition();
        assert!(definition
            .commodities
            .iter()
            .any(|c| c.good_id == crate::good(2)
                && matches!(
                    c.kind,
                    babylon_material_circuit::CommodityKind::PeriodService {
                        stage: babylon_material_circuit::ServiceStage::LocalServiceProvision
                    }
                )));
        definition.household_time_policy[0].unmet_burdens.clear();
        let catalog =
            MaterialCatalog::try_new(definition).expect("no hourly charge for unmet housing");
        babylon_material_circuit::advance_material_circuit(&catalog, &opening)
            .expect("ordinary service settlement and household clock")
    };
    let interrupted = close(0);
    let supplied = close(1);
    assert_eq!(
        (
            interrupted.household_services[0].satisfied_quantity,
            supplied.household_services[0].satisfied_quantity
        ),
        (0, 1)
    );
    assert_eq!(
        (
            interrupted.household_services[0].unmet_quantity,
            supplied.household_services[0].unmet_quantity
        ),
        (1, 0)
    );
    assert_eq!(supplied.household_time, interrupted.household_time);
}

#[test]
fn national_service_purchase_envelope_uses_the_next_resident_count() {
    use babylon_material_circuit::{HouseholdLifecycleBook, HouseholdLifecycleRates, ResidentAges};
    let (catalog, mut state) = time_service_opening(1);
    let mut definition = catalog.into_definition();
    definition.household_needs[0].basis = HouseholdNeedBasis::Persons;
    let catalog = MaterialCatalog::try_new(definition).expect("admitted material policy");
    let home = state.final_demand_principals[0].location;
    let CircuitAccounting::Monetary(e) = &mut state.accounting else {
        panic!("monetary")
    };
    let recurring = e.recurring.as_mut().expect("recurring household economy");
    recurring.household_purchases[0].maximum_purchase = 4;
    let HouseholdTimeAccounting::Modeled(time) = &mut e.household_time else {
        panic!("time")
    };
    let mut life = HouseholdLifecycleBook::new(
        HouseholdLifecycleRates {
            births_per_million_working_age_per_period: 1_000_000,
            deaths_per_million_per_period: [0; 4],
        },
        vec![(
            crate::household(),
            ResidentAges {
                age_18_64: 4,
                ..ResidentAges::default()
            },
        )],
    )
    .expect("valid captured age exposure");
    life.purchase_buffer_periods = Some(1);
    time.lifecycle = Some(
        life.with_workforce([(crate::household(), home, 3)])
            .expect("three of its four people work"),
    );
    let saved = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("a book that names its workforce saves");
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &saved),
        Ok(state.clone())
    );
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("valid recurring economic close");
    let next = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("valid recurring economic close");
    let requests = |close: &MaterialCircuitTransition| {
        close
            .service_performance
            .iter()
            .filter(|r| {
                r.buyer == AccountId::Household(crate::household()) && r.good_id == crate::good(2)
            })
            .map(|r| r.requested_quantity)
            .sum::<u64>()
    };
    assert_eq!(requests(&first), 4);
    assert_eq!(requests(&next), 8);
    let delivered = &next.household_services[0];
    assert_eq!(delivered.required_quantity, 8);
    assert_eq!(delivered.satisfied_quantity + delivered.unmet_quantity, 8);
}

/// ADR475: a principal with births of its own has them, a save keeps them, and the book's common rate still
/// holds for everyone else.
#[test]
fn a_region_has_its_own_births_and_a_save_keeps_them() {
    use babylon_material_circuit::{HouseholdLifecycleBook, HouseholdLifecycleRates, ResidentAges};
    let (catalog, mut state) = time_service_opening(1);
    let rates = |births| HouseholdLifecycleRates {
        births_per_million_working_age_per_period: births,
        deaths_per_million_per_period: [0; 4],
    };
    let ages = ResidentAges {
        age_18_64: 4,
        ..ResidentAges::default()
    };
    let mut life = HouseholdLifecycleBook::new(rates(0), vec![(crate::household(), ages)])
        .expect("valid captured age exposure");
    assert_eq!(life.rates_of(crate::household()), rates(0));
    life.purchase_buffer_periods = Some(1);
    life.own_rates.insert(crate::household(), rates(500_000));
    assert_eq!(life.rates_of(crate::household()), rates(500_000));
    let CircuitAccounting::Monetary(e) = &mut state.accounting else {
        panic!("monetary")
    };
    let HouseholdTimeAccounting::Modeled(time) = &mut e.household_time else {
        panic!("time")
    };
    time.lifecycle = Some(life);
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("a state with a region's own births");
    let restored = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("the same state");
    assert_eq!(restored, state);
    let next = babylon_material_circuit::advance_material_circuit(&catalog, &restored)
        .expect("valid recurring economic close");
    assert_eq!(next.household_lifecycle[0].births, 2);

    let CircuitAccounting::Monetary(e) = &mut state.accounting else {
        panic!("monetary")
    };
    let HouseholdTimeAccounting::Modeled(time) = &mut e.household_time else {
        panic!("time")
    };
    let nobody = FinalDemandPrincipalId::from_bytes([250; 32]);
    let life = time.lifecycle.as_mut().expect("the book above");
    life.own_rates.insert(nobody, rates(1));
    assert!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &state).is_err(),
        "births of people the book does not hold"
    );
}
