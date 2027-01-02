//! Independent finite-hour witnesses through the real recurring material close.
use babylon_material_circuit::AccountId;
use babylon_material_circuit::CircuitAccounting;
use babylon_material_circuit::FundedShift;
use babylon_material_circuit::HistoricalCostBook;
use babylon_material_circuit::HomeOwners;
use babylon_material_circuit::HomesBook;
use babylon_material_circuit::HomesGroup;
use babylon_material_circuit::HomesTerms;
use babylon_material_circuit::HomesWaiting;
use babylon_material_circuit::HouseholdContributionUse;
use babylon_material_circuit::HouseholdNeedBasis;
use babylon_material_circuit::HouseholdTimeAccounting;
use babylon_material_circuit::HouseholdTimeBasis;
use babylon_material_circuit::HouseholdTimeBook;
use babylon_material_circuit::HouseholdTimeCommitment;
use babylon_material_circuit::HouseholdTimePolicy;
use babylon_material_circuit::HouseholdTimeReceipt;
use babylon_material_circuit::HouseholdUnmetTimeBurden;
use babylon_material_circuit::LaborCompensation;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialCircuitError;
use babylon_material_circuit::MaterialCircuitState;
use babylon_material_circuit::MaterialCircuitTransition;
use babylon_material_circuit::MonetaryBook;
use babylon_material_circuit::MoneyTransferPurpose;
use babylon_material_circuit::PeriodCloseInputs;
use babylon_material_circuit::ShiftId;

fn time_opening(food: u64) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = crate::opening();
    let mut catalog = catalog.into_definition();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the worked control must have monetary accounts");
    };
    let recurring = economy
        .recurring
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    recurring.household_stocks[0].quantity = food;
    recurring.household_purchases[0].enabled = false;
    let policy = HouseholdTimePolicy {
        principal_id: crate::household(),
        labor_unit_id: crate::hours(),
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
            unit_id: crate::units(),
            hours_per_unmet_unit: 5,
        }],
        hours_without_a_home: 0,
    };
    catalog.household_time_policy = vec![policy.clone()];
    economy.household_time = HouseholdTimeAccounting::Modeled(HouseholdTimeBook::default());
    let catalog = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    (catalog, state)
}

#[test]
fn actual_attendance_and_consumption_close_one_finite_household_time_account() {
    let (catalog, opening) = time_opening(4);
    let transition = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period");
    assert_eq!(transition.household_time.len(), 1);
    let row = &transition.household_time[0];
    assert_eq!(row.principal_id, crate::household());
    assert_eq!(row.labor_unit_id, crate::hours());
    assert_eq!(row.period, 1);
    assert_eq!(row.endowment_hours, 32);
    assert_eq!(row.attended_hours, 16);
    assert_eq!(row.protected_hours, 4);
    assert_eq!(row.unpaid_requested_hours, 6);
    assert_eq!(row.unpaid_allocated_hours, 6);
    assert_eq!(row.unpaid_unresolved_hours, 0);
    assert_eq!(row.contribution_available_hours, 6);
    assert_eq!(
        row.endowment_hours,
        row.attended_hours
            + row.protected_hours
            + row.unpaid_allocated_hours
            + row.contribution_available_hours
    );
}

#[test]
fn paid_idle_and_unmet_food_do_not_become_voluntary_time() {
    let (catalog, opening) = time_opening(2);
    let transition = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period");
    assert_eq!(transition.household_consumption[0].unmet_quantity, 2);
    assert!(transition.member_labor_use.iter().any(|r| r.idle_hours > 0));
    let row = &transition.household_time[0];
    assert_eq!(row.attended_hours, 16);
    assert_eq!(row.unpaid_requested_hours, 16);
    assert_eq!(row.unpaid_allocated_hours, 12);
    assert_eq!(row.unpaid_unresolved_hours, 4);
    assert_eq!(row.contribution_available_hours, 0);
}

/// ADR461: the hours a survey finds an adult works unpaid at home lengthen the day by as many hours, and the hours
/// the day already kept for housework stay kept, so no household has an hour more or less to give.
#[test]
fn surveyed_unpaid_hours_leave_every_household_the_time_it_had_to_give() {
    for food in 1..=4 {
        for day in [6, 8, 12] {
            let close = |surveyed: Option<u64>| {
                let (catalog, state) = time_opening(food);
                let mut catalog = catalog.into_definition();
                let policy = &mut catalog.household_time_policy[0];
                // One of the four is a child: the survey counts the hours of the other three.
                policy.eligible_persons = 3;
                policy.hours_per_eligible_person = day;
                if let Some(hours) = surveyed {
                    policy.hours_per_eligible_person += hours;
                    policy.protected.hours_per_basis += policy.routine_provisioning.hours_per_basis;
                    policy.routine_provisioning = HouseholdTimeCommitment {
                        basis: HouseholdTimeBasis::EligiblePersons,
                        hours_per_basis: hours,
                    };
                }
                let catalog = MaterialCatalog::try_new(catalog).expect("the catalog stays valid");
                babylon_material_circuit::advance_material_circuit(&catalog, &state)
                    .expect("the period closes")
                    .household_time
                    .remove(0)
            };
            let before = close(None);
            let after = close(Some(7));
            assert_eq!(
                after.contribution_available_hours, before.contribution_available_hours,
                "food {food}, day {day}"
            );
            let met = |row: &HouseholdTimeReceipt| {
                row.protected_unresolved_hours == 0 && row.unpaid_unresolved_hours == 0
            };
            assert_eq!(met(&after), met(&before), "food {food}, day {day}");
            assert_eq!(after.attended_hours, before.attended_hours);
            assert_eq!(after.endowment_hours, before.endowment_hours + 3 * 7);
        }
    }
}

#[test]
fn shared_household_aliases_cannot_duplicate_contribution_time() {
    let (catalog, opening) = time_opening(4);
    let mut state = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period")
        .state;
    let before = state.clone();
    let uses = [
        HouseholdContributionUse {
            use_id: [1; 32],
            principal_id: crate::household(),
            actor_id: 11,
            contributor_id: 21,
            hours: 4,
        },
        HouseholdContributionUse {
            use_id: [2; 32],
            principal_id: crate::household(),
            actor_id: 12,
            contributor_id: 22,
            hours: 3,
        },
    ];
    assert_eq!(
        babylon_material_circuit::consume_household_contributions(&catalog, &mut state, 1, &uses),
        Err(MaterialCircuitError::HouseholdTimeInvariant)
    );
    assert_eq!(state, before);
    let one = &uses[..1];
    let receipt =
        babylon_material_circuit::consume_household_contributions(&catalog, &mut state, 1, one)
            .expect("the fixture consumes the authored contributions");
    let unchanged = state.clone();
    assert_eq!(
        babylon_material_circuit::consume_household_contributions(&catalog, &mut state, 1, one)
            .expect("the fixture consumes the authored contributions"),
        receipt
    );
    assert_eq!(state, unchanged);
    let mut conflicting = uses[0].clone();
    conflicting.hours = 3;
    assert_eq!(
        babylon_material_circuit::consume_household_contributions(
            &catalog,
            &mut state,
            1,
            &[conflicting]
        ),
        Err(MaterialCircuitError::HouseholdTimeInvariant)
    );
    assert_eq!(state, unchanged);
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("the canonical material state encodes");
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
            .expect("the canonical material bytes decode"),
        state
    );
}

#[test]
fn time_endowments_refuse_population_overrun_unaccounted_attendance_and_wrong_units() {
    for invalid in [0, 5] {
        let (catalog, state) = time_opening(4);
        let mut definition = catalog.into_definition();
        definition.household_time_policy[0].eligible_persons = invalid;
        let catalog = MaterialCatalog::try_new(definition).expect("valid definition");
        assert_eq!(
            babylon_material_circuit::advance_material_circuit(&catalog, &state),
            Err(MaterialCircuitError::HouseholdTimeInvariant)
        );
    }
    let (catalog, state) = time_opening(4);
    let mut definition = catalog.into_definition();
    definition.household_time_policy[0].labor_unit_id = crate::units();
    let catalog = MaterialCatalog::try_new(definition).expect("valid definition");
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&catalog, &state),
        Err(MaterialCircuitError::HouseholdTimeInvariant)
    );
}

#[test]
fn missing_wage_funding_preserves_needs_and_finite_household_obligations() {
    let (catalog, mut state) = time_opening(2);
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    // Capture a different closed monetary opening, rather than erase earned wages.
    let snapshot = economy.book.snapshot();
    economy.book = MonetaryBook::open(
        snapshot
            .accounts
            .into_iter()
            .map(|mut r| {
                r.cash = crate::money(0);
                r
            })
            .collect(),
    )
    .expect("the fixture opens the authored source");
    let costs = economy.costs.snapshot();
    economy.costs =
        HistoricalCostBook::open(&economy.book, costs.stocks, costs.freight, vec![], vec![])
            .expect("the fixture opens the authored source");
    let transition = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(transition.household_consumption[0].required_quantity, 4);
    assert_eq!(transition.household_consumption[0].unmet_quantity, 2);
    let row = &transition.household_time[0];
    assert_eq!(row.endowment_hours, 32);
    assert_eq!(row.attended_hours, 0);
    assert_eq!(row.protected_hours, 4);
    assert_eq!(row.unpaid_requested_hours, 16);
    assert_eq!(row.unpaid_allocated_hours, 16);
    assert_eq!(row.contribution_available_hours, 12);
}

#[test]
fn payment_of_an_earlier_wage_claim_does_not_charge_attendance_twice() {
    let (catalog, opening) = time_opening(4);
    let mut state = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period")
        .state;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    let shift = ShiftId::from_bytes([97; 32]);
    economy
        .book
        .reserve_shift(
            FundedShift::new(
                shift,
                AccountId::Site(crate::site(3)),
                AccountId::Household(crate::household()),
                1,
                2,
                crate::money(1),
            )
            .expect("the constructor accepts the authored fixture arguments"),
        )
        .expect("the fixture shift reservation fits");
    economy
        .book
        .accrue_shift(shift)
        .expect("the fixture accrues the authored shift");
    let costs = economy.costs.snapshot();
    // The controlled continuation captures its existing claim and liability unchanged.
    economy.costs =
        HistoricalCostBook::open(&economy.book, costs.stocks, costs.freight, vec![], vec![])
            .expect("the fixture opens the authored source");
    let transition = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(
        transition
            .money_transfers
            .iter()
            .filter(|r| r.purpose == MoneyTransferPurpose::WagePayment(shift))
            .count(),
        1
    );
    assert_eq!(
        transition.household_time[0].attended_hours,
        transition
            .member_labor_use
            .iter()
            .map(|r| r.attended_hours)
            .sum::<u64>()
    );
    assert!(transition.household_time.iter().all(|r| r.period == 2));
}

#[test]
fn nonwage_attendance_and_idle_use_the_same_finite_household_time() {
    for compensation in [
        LaborCompensation::WorkingOwner,
        LaborCompensation::UnpaidFamily,
    ] {
        let (catalog, mut state) = time_opening(4);
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            unreachable!()
        };
        for term in &mut economy.employment {
            term.compensation = compensation;
        }
        let transition = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .expect("the authored material state advances one period");
        assert_eq!(transition.wage_accruals.len(), 0);
        assert!(transition.member_labor_use.iter().any(|r| r.idle_hours > 0));
        assert!(transition
            .member_labor_use
            .iter()
            .all(|r| r.accrued_wages == crate::money(0)));
        assert_eq!(transition.household_time.len(), 1);
        assert_eq!(transition.household_time[0].attended_hours, 16);
        assert_eq!(transition.household_time[0].contribution_available_hours, 6);
    }
}

#[test]
fn zero_eligible_persons_can_retain_needs_without_invented_time() {
    let (catalog, mut state) = time_opening(2);
    for labor in &mut state.labor {
        labor.available = 0;
    }
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    for labor in &mut economy.member_labor {
        labor.available_hours = 0;
    }
    for attendance in &mut economy
        .recurring
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .attendance
    {
        attendance.planned_hours = 0;
    }
    let snapshot = economy.book.snapshot();
    economy.book = MonetaryBook::open(
        snapshot
            .accounts
            .into_iter()
            .map(|mut r| {
                r.cash = crate::money(0);
                r
            })
            .collect(),
    )
    .expect("the fixture opens the authored source");
    let costs = economy.costs.snapshot();
    economy.costs =
        HistoricalCostBook::open(&economy.book, costs.stocks, costs.freight, vec![], vec![])
            .expect("the fixture opens the authored source");
    let mut definition = catalog.into_definition();
    definition.household_time_policy[0].eligible_persons = 0;
    let catalog = MaterialCatalog::try_new(definition).expect("valid definition");
    let transition = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(transition.household_consumption[0].required_quantity, 4);
    assert_eq!(transition.household_consumption[0].unmet_quantity, 2);
    let row = &transition.household_time[0];
    assert_eq!(row.endowment_hours, 0);
    assert_eq!(row.attended_hours, 0);
    assert_eq!(row.protected_hours, 0);
    assert_eq!(row.protected_unresolved_hours, 4);
    assert_eq!(row.unpaid_allocated_hours, 0);
    assert_eq!(row.unpaid_unresolved_hours, 16);
    assert_eq!(row.contribution_available_hours, 0);
}

#[test]
fn a_household_without_a_home_loses_hours_to_it() {
    let (catalog, opening) = time_opening(4);
    let mut catalog = catalog.into_definition();
    catalog.household_time_policy[0].hours_without_a_home = 5;
    let same = MaterialCatalog::try_new(catalog).expect("the fixture catalog stays valid");
    let homes = |unhoused: u64| {
        let mut waiting = HomesWaiting::default();
        waiting.since[0] = unhoused;
        HomesBook {
            terms: HomesTerms::default(),
            groups: vec![HomesGroup {
                principal: crate::household(),
                households: 2,
                owned: 2 - unhoused,
                unhoused,
                waiting,
                out_of_work: (0, 1),
                wages: 0,
                money: 0,
            }],
            landlords: Vec::new(),
            owners: HomeOwners::default(),
            door: None,
            taking_in: 0,
        }
    };
    let next = babylon_material_circuit::advance_material_circuit(&same, &opening)
        .expect("the authored material state advances one period");
    let (mut labor, period) = (next.state.labor, next.state.period);
    labor.retain(|row| row.period == period);
    let CircuitAccounting::Monetary(economy) = next.state.accounting else {
        unreachable!()
    };
    let mut members = economy.member_labor;
    members.retain(|row| row.period == period);
    let close = |unhoused: u64| {
        let homes = homes(unhoused);
        let inputs = PeriodCloseInputs {
            homes: Some(&homes),
            ..PeriodCloseInputs::none()
        };
        babylon_material_circuit::close_material_period_with_inputs(&same, &opening, &inputs)
            .expect("the authored period closes")
            .finish_with_workforce(&same, labor.clone(), members.clone())
            .expect("the authored material state advances one period")
    };
    let row = |unhoused: u64| close(unhoused).household_time[0].clone();
    assert_eq!(row(0).unpaid_requested_hours, 6);
    let lost = row(1);
    assert_eq!(lost.unpaid_requested_hours, 11);
    assert_eq!(lost.contribution_available_hours, 1);
    // At most routine 6, food 4 * 5 and both homes 2 * 5 can be claimed: 36 hours.
    let mut state = close(2).state;
    for (claimed, sound) in [(36, true), (37, false)] {
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            unreachable!()
        };
        let HouseholdTimeAccounting::Modeled(book) = &mut economy.household_time else {
            unreachable!()
        };
        let row = &mut book.receipts[0];
        row.unpaid_requested_hours = claimed;
        row.unpaid_unresolved_hours = claimed - row.unpaid_allocated_hours;
        let encoded = babylon_material_circuit::encode_material_circuit_state(&same, &state);
        assert_eq!(encoded.is_ok(), sound, "{claimed}");
    }
}

#[test]
fn persisted_unpaid_claim_cannot_exceed_all_captured_material_needs() {
    let (catalog, opening) = time_opening(4);
    let mut state = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period")
        .state;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    let HouseholdTimeAccounting::Modeled(book) = &mut economy.household_time else {
        unreachable!()
    };
    let row = &mut book.receipts[0];
    // The local equation balances, but routine6 + maximum food4*5 is only26.
    row.unpaid_requested_hours = 27;
    row.unpaid_unresolved_hours = 15;
    assert_eq!(
        babylon_material_circuit::encode_material_circuit_state(&catalog, &state),
        Err(MaterialCircuitError::HouseholdTimeInvariant)
    );
}

#[test]
fn nonworker_household_requires_an_admitted_hour_unit() {
    let (catalog, mut state) = time_opening(2);
    for row in &mut state.labor {
        row.available = 0;
    }
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        unreachable!()
    };
    economy.employment.clear();
    economy.member_labor.clear();
    for row in &mut economy
        .recurring
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .attendance
    {
        row.planned_hours = 0;
    }
    let mut definition = catalog.clone().into_definition();
    definition.household_time_policy[0].labor_unit_id = crate::units();
    let invalid_catalog = MaterialCatalog::try_new(definition).expect("valid definition");
    assert_eq!(
        babylon_material_circuit::advance_material_circuit(&invalid_catalog, &state),
        Err(MaterialCircuitError::HouseholdTimeInvariant)
    );
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period");
    assert_eq!(closed.household_time[0].attended_hours, 0);
    assert_eq!(closed.household_time[0].contribution_available_hours, 12);
}

#[test]
fn a_prior_period_contribution_cannot_be_replayed_after_rollover() {
    let (catalog, opening) = time_opening(4);
    let mut state = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the authored material state advances one period")
        .state;
    let usage = HouseholdContributionUse {
        use_id: [9; 32],
        principal_id: crate::household(),
        actor_id: 11,
        contributor_id: 21,
        hours: 4,
    };
    babylon_material_circuit::consume_household_contributions(
        &catalog,
        &mut state,
        1,
        std::slice::from_ref(&usage),
    )
    .expect("the fixture consumes the authored contributions");
    state = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the authored material state advances one period")
        .state;
    let before = state.clone();
    assert_eq!(
        babylon_material_circuit::consume_household_contributions(
            &catalog,
            &mut state,
            1,
            &[usage]
        ),
        Err(MaterialCircuitError::HouseholdTimeInvariant)
    );
    assert_eq!(state, before);
}

#[test]
fn authored_time_policy_is_canonical_and_refuses_invalid_definitions() {
    let (catalog, _) = time_opening(4);
    let mut definition = catalog.clone().into_definition();
    let second = HouseholdUnmetTimeBurden {
        good_id: crate::good(1),
        unit_id: crate::units(),
        hours_per_unmet_unit: 2,
    };
    definition.household_time_policy[0]
        .unmet_burdens
        .push(second);
    let admitted = MaterialCatalog::try_new(definition.clone()).expect("valid authored policies");
    definition.household_time_policy[0].unmet_burdens.reverse();
    assert_eq!(
        admitted,
        MaterialCatalog::try_new(definition.clone()).expect("same policy")
    );
    definition.household_time_policy[0].unmet_burdens[0].hours_per_unmet_unit = 0;
    assert_eq!(
        MaterialCatalog::try_new(definition),
        Err(MaterialCircuitError::HouseholdTimeInvariant)
    );
    let mut overflow = catalog.into_definition();
    overflow.household_time_policy[0].eligible_persons = u64::MAX;
    assert_eq!(
        MaterialCatalog::try_new(overflow),
        Err(MaterialCircuitError::Arithmetic)
    );
}

#[test]
fn unmodeled_and_physical_accounts_refuse_authored_time_policies() {
    let (catalog, mut monetary) = time_opening(4);
    let CircuitAccounting::Monetary(economy) = &mut monetary.accounting else {
        unreachable!()
    };
    economy.household_time = HouseholdTimeAccounting::NotModeled;
    let mut physical = monetary.clone();
    physical.accounting = CircuitAccounting::PhysicalControl;
    let errors: Vec<_> = [&monetary, &physical]
        .into_iter()
        .map(|state| babylon_material_circuit::encode_material_circuit_state(&catalog, state).err())
        .collect();
    assert_eq!(
        errors,
        vec![Some(MaterialCircuitError::HouseholdTimeInvariant); 2]
    );
    for state in [&monetary, &physical] {
        assert_eq!(
            babylon_material_circuit::advance_material_circuit(&catalog, state).err(),
            Some(MaterialCircuitError::HouseholdTimeInvariant)
        );
        assert_eq!(
            babylon_material_circuit::close_material_period(&catalog, state).err(),
            Some(MaterialCircuitError::HouseholdTimeInvariant)
        );
    }
    let mut definition = catalog.into_definition();
    definition.household_time_policy.clear();
    let empty = MaterialCatalog::try_new(definition).expect("empty time definition is valid");
    assert!(babylon_material_circuit::encode_material_circuit_state(&empty, &monetary).is_ok());
    let mut physical_definition = empty.into_definition();
    physical_definition.household_needs.clear();
    let physical_catalog =
        MaterialCatalog::try_new(physical_definition).expect("empty policies are valid");
    assert!(
        babylon_material_circuit::encode_material_circuit_state(&physical_catalog, &physical)
            .is_ok()
    );
}

#[test]
fn inactive_recurring_modes_refuse_authored_needs() {
    let (catalog, mut missing) = crate::opening();
    let CircuitAccounting::Monetary(economy) = &mut missing.accounting else {
        unreachable!()
    };
    economy.recurring = None;
    let mut physical = missing.clone();
    physical.accounting = CircuitAccounting::PhysicalControl;
    for state in [&missing, &physical] {
        assert_eq!(
            babylon_material_circuit::encode_material_circuit_state(&catalog, state).err(),
            Some(MaterialCircuitError::PurchaseInvariant)
        );
        assert_eq!(
            babylon_material_circuit::close_material_period(&catalog, state).err(),
            Some(MaterialCircuitError::PurchaseInvariant)
        );
    }
}

#[test]
fn lifecycle_changes_only_next_opening_needs_and_restarts_without_a_new_job() {
    use babylon_material_circuit::{HouseholdLifecycleBook, HouseholdLifecycleRates, ResidentAges};
    let (catalog, mut opening) = time_opening(4);
    let CircuitAccounting::Monetary(e) = &mut opening.accounting else {
        panic!("monetary")
    };
    let recurring = e.recurring.as_mut().expect("recurring household economy");
    let purchase = &mut recurring.household_purchases[0];
    purchase.enabled = true;
    purchase.maximum_purchase = 4;
    purchase.target_closing_stock = 4;
    let c = &recurring.households[0];
    let HouseholdTimeAccounting::Modeled(time) = &mut e.household_time else {
        panic!("time")
    };
    time.lifecycle = Some(
        HouseholdLifecycleBook::new(
            HouseholdLifecycleRates {
                births_per_million_working_age_per_period: 1_000_000,
                deaths_per_million_per_period: [0; 4],
            },
            vec![(
                c.principal_id,
                ResidentAges {
                    under_16: c.persons - 4,
                    age_18_64: 4,
                    ..ResidentAges::default()
                },
            )],
        )
        .expect("valid captured age exposure"),
    );
    time.lifecycle
        .as_mut()
        .expect("modeled household lifecycle")
        .purchase_buffer_periods = Some(1);
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("valid recurring economic close");
    let row = &first.household_lifecycle[0];
    assert_eq!(row.births, 4);
    assert_eq!(
        row.opening.persons().expect("resident count fits") + 4,
        row.closing.persons().expect("resident count fits")
    );
    assert_eq!(first.household_time[0].endowment_hours, 32);
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &first.state)
        .expect("canonical state encodes");
    let restored = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("canonical state restores");
    assert_eq!(restored, first.state);
    let next = babylon_material_circuit::advance_material_circuit(&catalog, &restored)
        .expect("valid recurring economic close");
    assert_eq!(next.household_lifecycle[0].opening, row.closing);
    assert_eq!(next.household_time[0].endowment_hours, 32);
    let demand1 = &first.household_consumption[0];
    let demand2 = &next.household_consumption[0];
    assert_eq!(
        demand1.required_quantity,
        row.opening.persons().expect("resident count fits")
    );
    assert_eq!(
        demand2.required_quantity,
        row.closing.persons().expect("resident count fits")
    );
    let first_order = &first.household_demand[0];
    let second_order = &next.household_demand[0];
    assert_eq!(first_order.requested_quantity, 4);
    assert_eq!(second_order.requested_quantity, 8);
    assert!(second_order.admitted_quantity <= second_order.requested_quantity);
    assert!(second_order.fulfilled_quantity <= second_order.admitted_quantity);
}

/// The book's cash and reserves in micro-units.
fn book_total(state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        panic!("monetary")
    };
    e.book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units()
}

#[test]
fn a_benefit_per_person_follows_births() {
    use babylon_material_circuit::{
        CashAccount, HouseholdLifecycleBook, HouseholdLifecycleRates, InstitutionLocation,
        PublicAccountId, PublicBudget, PublicProgram, PublicProgramKey, PublicProgramTerms,
        PublicSpendingRule, ResidentAges,
    };
    let (catalog, mut opening) = time_opening(4);
    let CircuitAccounting::Monetary(e) = &mut opening.accounting else {
        panic!("monetary")
    };
    // A fund with cash, a place and a budget in proportion, paying $10 for each resident person.
    let fund = PublicAccountId::from_bytes([77; 32]);
    let mut accounts = e.book.snapshot().accounts;
    accounts.push(CashAccount {
        id: AccountId::Public(fund),
        cash: crate::money(1_000_000_000),
    });
    e.book = MonetaryBook::open(accounts).expect("the fixture opens the authored source");
    let costs = e.costs.snapshot();
    e.costs = HistoricalCostBook::open(&e.book, costs.stocks, costs.freight, vec![], vec![])
        .expect("the fixture opens the authored source");
    let location = "county:26163"
        .parse()
        .expect("the authored literal parses as a county");
    e.financial.locations.push(InstitutionLocation {
        account: AccountId::Public(fund),
        location,
    });
    e.financial.public_budgets.push(PublicBudget {
        public_account: fund,
        period_cap: crate::money(0),
        cash_floor: crate::money(0),
        rule: PublicSpendingRule::CashInProportion,
    });
    e.financial.programs.push(PublicProgram {
        key: PublicProgramKey::new("per_person").expect("a well-formed key"),
        payer: fund,
        rank: 0,
        terms: PublicProgramTerms::PerPerson {
            amount_per_person: crate::money(10_000_000),
        },
        recipients: vec![crate::household()],
        own_amounts: vec![],
    });
    let recurring = e.recurring.as_mut().expect("recurring household economy");
    let purchase = &mut recurring.household_purchases[0];
    purchase.enabled = true;
    purchase.maximum_purchase = 4;
    purchase.target_closing_stock = 4;
    let c = &recurring.households[0];
    let HouseholdTimeAccounting::Modeled(time) = &mut e.household_time else {
        panic!("time")
    };
    time.lifecycle = Some(
        HouseholdLifecycleBook::new(
            HouseholdLifecycleRates {
                births_per_million_working_age_per_period: 1_000_000,
                deaths_per_million_per_period: [0; 4],
            },
            vec![(
                c.principal_id,
                ResidentAges {
                    under_16: c.persons - 4,
                    age_18_64: 4,
                    ..ResidentAges::default()
                },
            )],
        )
        .expect("valid captured age exposure"),
    );
    time.lifecycle
        .as_mut()
        .expect("modeled household lifecycle")
        .purchase_buffer_periods = Some(1);
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("valid recurring economic close");
    let next = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("valid recurring economic close");
    assert_eq!(first.household_lifecycle[0].births, 4);
    assert_eq!(
        book_total(&first.state),
        book_total(&opening),
        "money is conserved"
    );
    assert_eq!(
        book_total(&next.state),
        book_total(&first.state),
        "money is conserved"
    );
    let due = |t: &MaterialCircuitTransition| t.public_programs[0].due.micro_units();
    assert_eq!(due(&next) - due(&first), 40_000_000, "four births at $10");
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &first.state)
        .expect("canonical state encodes");
    let at = babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1;
    assert_eq!(u16::from_be_bytes([bytes[at], bytes[at + 1]]), 26);
}

#[test]
fn surviving_opening_children_keep_their_dated_birthdays_across_canonical_restart() {
    use babylon_material_circuit::{HouseholdLifecycleBook, HouseholdLifecycleRates, ResidentAges};
    let (catalog, mut opening) = time_opening(4);
    let CircuitAccounting::Monetary(economy) = &mut opening.accounting else {
        panic!("the worked control has monetary accounts");
    };
    let recurring = economy
        .recurring
        .as_mut()
        .expect("recurring household economy");
    let cohort = &mut recurring.households[0];
    cohort.persons = 212;
    let HouseholdTimeAccounting::Modeled(time) = &mut economy.household_time else {
        panic!("the worked control models time");
    };
    time.lifecycle = Some(
        HouseholdLifecycleBook::new(
            HouseholdLifecycleRates {
                births_per_million_working_age_per_period: 0,
                deaths_per_million_per_period: [250_000, 0, 0, 0],
            },
            vec![(
                cohort.principal_id,
                ResidentAges {
                    under_16: 208,
                    age_18_64: 4,
                    ..ResidentAges::default()
                },
            )],
        )
        .expect("age exposure matches 212 residents and four eligible residents"),
    );
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("close one period of opening-child mortality and aging");
    let row = &first.household_lifecycle[0];
    assert_eq!(
        (row.deaths.under_16, row.reached_16, row.closing.under_16),
        (52, 1, 155)
    );
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &first.state)
        .expect("the surviving first birthday has a canonical position");
    let restored = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("restore the dated age-16 entrant and the original child exposure");
    assert_eq!(restored, first.state);
    let mut world = restored;
    for period in 2..=27 {
        let next = babylon_material_circuit::advance_material_circuit(&catalog, &world)
            .expect("survivors cross their next fixed birthdays without a new opening");
        let result = &next.household_lifecycle[0];
        assert_eq!(result.reached_18, u64::from(period == 27));
        assert_eq!(result.births, 0);
        world = next.state;
    }
}

/// `time_opening(4)` under a market policy whose order of paying is its one stored need, with a
/// comfort want of the same product, two units a person. Each seller of the product posts its price
/// through bounds that both equal it, as a product that clears by price has no fixed-price seller.
fn want_opening() -> (MaterialCatalog, MaterialCircuitState) {
    use babylon_material_circuit::{HouseholdWant, MarketClearingPolicy, PricePolicy, WantTier};
    let (catalog, mut state) = time_opening(4);
    let mut definition = catalog.into_definition();
    definition.market_clearing = Some(MarketClearingPolicy {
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
        restock_soonest_maker_first: false,
        public_budgets_spend_idle_cash: false,
        restart_reads_every_supplier: false,
        restart_counts_orders_and_idle_machines: false,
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
        hiring_reads_refused_services: false,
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
        households_budget_each_want: false,
        households_limit_each_unit: false,
        hands_go_where_they_pay: false,
        equipment_soonest_maker_first: false,
        growth_out_of_surplus: None,
        public_debt: None,
        share_market: None,
        household_shares: Vec::new(),
        seller_reaches: Vec::new(),
        adjustments: Vec::new(),
        paying_order: vec![(crate::good(2), crate::units())],
        household_wants: vec![HouseholdWant {
            principal_id: crate::household(),
            tier: WantTier::Comfort,
            good_id: crate::good(2),
            unit_id: crate::units(),
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 2,
            scale_bps: babylon_material_circuit::WANT_SCALE_ONE_BPS,
        }],
    });
    let recurring = crate::recurring_mut(&mut state);
    for offer in &mut recurring.offers {
        if offer.good_id == crate::good(2) {
            offer.pricing = PricePolicy::Responsive {
                minimum: offer.unit_price,
                maximum: offer.unit_price,
                step: crate::money(1),
                target_stock: 4,
            };
        }
    }
    (
        MaterialCatalog::try_new(definition).expect("a catalog with one want is valid"),
        state,
    )
}

/// The want's quantity for the household's cohort, as the closed state holds it.
fn closed_want_quantity(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> u64 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("monetary")
    };
    let recurring = economy.recurring.as_ref().expect("recurring economy");
    let want = &catalog
        .market_clearing
        .as_ref()
        .expect("a market policy")
        .wants_of(crate::household())[0];
    want.quantity(&recurring.households[0])
        .expect("the want's quantity for the cohort")
}

#[test]
fn wants_follow_births_and_deaths() {
    use babylon_material_circuit::{HouseholdLifecycleBook, HouseholdLifecycleRates, ResidentAges};
    for (births, deaths, expected_change) in [(250_000, [0; 4], 2_i64), (0, [0, 0, 250_000, 0], -2)]
    {
        let (catalog, mut opening) = want_opening();
        let before = closed_want_quantity(&catalog, &opening);
        assert_eq!(before, 8);
        let CircuitAccounting::Monetary(e) = &mut opening.accounting else {
            panic!("monetary")
        };
        let HouseholdTimeAccounting::Modeled(time) = &mut e.household_time else {
            panic!("time")
        };
        time.lifecycle = Some(
            HouseholdLifecycleBook::new(
                HouseholdLifecycleRates {
                    births_per_million_working_age_per_period: births,
                    deaths_per_million_per_period: deaths,
                },
                vec![(
                    crate::household(),
                    ResidentAges {
                        age_18_64: 4,
                        ..ResidentAges::default()
                    },
                )],
            )
            .expect("valid captured age exposure"),
        );
        let closed = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
            .expect("valid recurring economic close");
        let after = closed_want_quantity(&catalog, &closed.state);
        assert_eq!(
            i64::try_from(after).expect("small") - i64::try_from(before).expect("small"),
            expected_change
        );
    }
}

#[test]
fn the_next_periods_wants_follow_a_birth() {
    use babylon_material_circuit::{HouseholdLifecycleBook, HouseholdLifecycleRates, ResidentAges};
    let (catalog, mut opening) = want_opening();
    let CircuitAccounting::Monetary(e) = &mut opening.accounting else {
        panic!("monetary")
    };
    // The worked control's purchase rows are disabled, and a disabled row wants nothing.
    for row in &mut e
        .recurring
        .as_mut()
        .expect("recurring household economy")
        .household_purchases
    {
        row.enabled = true;
    }
    let HouseholdTimeAccounting::Modeled(time) = &mut e.household_time else {
        panic!("time")
    };
    time.lifecycle = Some(
        HouseholdLifecycleBook::new(
            HouseholdLifecycleRates {
                births_per_million_working_age_per_period: 250_000,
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
        .expect("valid captured age exposure"),
    );
    let first = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("valid recurring economic close");
    let next = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
        .expect("the next period closes");
    assert_eq!(first.household_wants.len(), 1);
    assert_eq!(next.household_wants.len(), 1);
    assert_eq!(first.household_wants[0].wanted_quantity, 8);
    assert_eq!(
        next.household_wants[0].wanted_quantity,
        first.household_wants[0].wanted_quantity + 2
    );
}

#[test]
fn an_unreached_want_leaves_household_time_as_it_was() {
    let (catalog, opening) = want_opening();
    let wanting = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
        .expect("the want's period closes");
    let mut definition = catalog.into_definition();
    definition
        .market_clearing
        .as_mut()
        .expect("a market policy")
        .household_wants
        .clear();
    let plain_catalog = MaterialCatalog::try_new(definition).expect("a catalog without wants");
    let plain = babylon_material_circuit::advance_material_circuit(&plain_catalog, &opening)
        .expect("the period without the want closes");
    assert_eq!(wanting.household_wants.len(), 1);
    assert_eq!(
        wanting.household_wants[0].bought_quantity, 0,
        "the household's money does not reach its want"
    );
    assert_eq!(wanting.household_time, plain.household_time);
}
