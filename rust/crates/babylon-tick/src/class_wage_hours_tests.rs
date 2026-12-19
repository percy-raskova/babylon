//! The split of what reached a household by the money that paid for it.

use super::{HouseholdWageHours, Orders, WageHours, WageHoursError};
use crate::material_world::tests::agency_control;
use crate::material_world::{ClassHoursRegister, WageSlice};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, AgencyAttendanceInput, AgencyAttendanceOutcome, AgencyObservationFundingReceipt,
    FinalDemandPrincipalId, GoodId, LocalRetailFulfillmentReceipt, MaterialCatalog,
    MaterialCircuitState, MaterialCircuitTransition, OrderId, OrganizationAccountId,
    OutboundOrderId, ShiftId, SiteId, UnitId,
};
use babylon_recorded_labor::{
    Claim, ClaimError, Handed, LaborBasis, LaborNode, LaborReceiptFamily, Mix, Paid, ReceiptRef,
    MICROS_PER_HOUR,
};

fn home() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([4; 32])
}

fn order() -> OrderId {
    OrderId::from_bytes([5; 32])
}

fn fulfillment() -> LocalRetailFulfillmentReceipt {
    LocalRetailFulfillmentReceipt {
        order_id: order(),
        retailer_site_id: SiteId::from_bytes([1; 32]),
        demand_principal_id: home(),
        good_id: GoodId::from_bytes([2; 32]),
        unit_id: UnitId::from_bytes([3; 32]),
        quantity: 10,
    }
}

/// One hand-over of ten units into the home's stock carrying `carried`: hours or opening units.
fn handed(family: LaborReceiptFamily, carried: u128) -> Handed {
    let row = fulfillment();
    Handed {
        receipt: ReceiptRef::new(family, 0),
        from: LaborNode::site(row.retailer_site_id, row.good_id, row.unit_id),
        to: LaborNode::household(home(), row.good_id, row.unit_id),
        quantity: 10,
        basis: LaborBasis {
            recorded_micro_hours: carried,
            unknown_opening: true,
        },
    }
}

/// The order paid three parts by wages, one by profit and one by money held at the opening.
fn paid() -> Paid {
    let mut mix = Mix::of(Claim::Work, 300);
    mix.add(Mix::of(Claim::Owning, 100)).expect("adds");
    mix.add(Mix::of(Claim::NotRecorded, 100)).expect("adds");
    Paid::from([(OutboundOrderId::LocalFinalDemand(order()), mix)])
}

fn read(hours: &[Handed], units: &[Handed]) -> Result<WageHours, WageHoursError> {
    let fulfillments = [fulfillment()];
    let orders = Orders {
        fulfillments: &fulfillments,
        services: &[],
    };
    let mut read = super::by_household(orders, &paid(), hours, units)?;
    Ok(read.remove(&home()).unwrap_or_default())
}

#[test]
fn what_reached_a_household_is_split_by_the_money_that_paid_for_it() {
    let family = LaborReceiptFamily::LocalFulfillments;
    assert_eq!(
        read(&[handed(family, 5_000_000)], &[handed(family, 2_000_000)]),
        Ok(WageHours {
            commanded: 3_000_000,
            unknown: 1_000_000,
            // Three fifths by wages and one fifth by money of no recorded kind.
            unmeasured_units: 1_600_000,
            visited: 0,
        }),
        "the hours through wages, the hours of unknown kind, and the opening units either paid for"
    );
}

#[test]
fn a_move_into_no_household_brings_no_one_hours() {
    let family = LaborReceiptFamily::LocalFulfillments;
    let mut to_site = handed(family, 5_000_000);
    to_site.to = to_site.from;
    assert_eq!(read(&[to_site], &[to_site]), Ok(WageHours::default()));
}

#[test]
fn the_two_runs_must_hand_over_the_same_moves() {
    let family = LaborReceiptFamily::LocalFulfillments;
    let mut other = handed(family, 0);
    other.quantity = 9;
    assert_eq!(
        read(&[handed(family, 1)], &[other]),
        Err(WageHoursError::RunsDiffer)
    );
    assert_eq!(
        read(&[handed(family, 1)], &[]),
        Err(WageHoursError::RunsDiffer)
    );
}

#[test]
fn a_move_to_a_household_by_no_order_or_no_payment_refuses() {
    let transfer = handed(LaborReceiptFamily::LocalTransfers, 1);
    assert_eq!(
        read(&[transfer], &[transfer]),
        Err(WageHoursError::Unordered)
    );
    let fulfillments = [LocalRetailFulfillmentReceipt {
        order_id: OrderId::from_bytes([6; 32]),
        ..fulfillment()
    }];
    let orders = Orders {
        fulfillments: &fulfillments,
        services: &[],
    };
    let moved = handed(LaborReceiptFamily::LocalFulfillments, 1);
    assert_eq!(
        super::by_household(orders, &paid(), &[moved], &[moved]),
        Err(WageHoursError::Claim(ClaimError::Unpaid)),
        "hours with no money that paid for them refuse"
    );
}

/// The fixture's close of one period in which the agency asks its household for one hour.
fn a_period_with_a_visit(
    agency_cash: i128,
) -> (
    MaterialCatalog,
    MaterialCircuitState,
    MaterialCircuitTransition,
) {
    let (catalog, opening) = agency_control::opening_with_agency(agency_cash);
    let AccountId::Organization(agency) = agency_control::organization() else {
        unreachable!("the fixture agency is an organization")
    };
    let principal_id = agency_control::recipient();
    let residence = opening
        .final_demand_principals
        .iter()
        .find(|row| row.id == principal_id)
        .expect("the fixture contains the household")
        .location;
    let intent_id = [71; 32];
    let input = AgencyAttendanceInput {
        intent_id,
        shift_id: babylon_material_circuit::agency_shift_id(opening.period, intent_id),
        agency,
        principal_id,
        residence,
        labor_unit_id: agency_control::unit(90),
        due_period: opening.period,
        hours: 1,
        hourly_rate: agency_control::money(100_000),
    };
    let transition = babylon_material_circuit::close_material_period_with_support(
        &catalog,
        &opening,
        &[],
        &[],
        &[input],
    )
    .expect("the agency close starts")
    .finish_with_workforce(
        &catalog,
        agency_control::labor(2),
        agency_control::members(2),
    )
    .expect("the agency close finishes");
    (catalog, opening, transition)
}

/// The period read by the ledger opened at its opening: each household's hours.
fn carried(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    transition: &MaterialCircuitTransition,
) -> Result<HouseholdWageHours, WageHoursError> {
    let ledger = ClassHoursRegister::open(catalog, opening).expect("the fixture's ledger opens");
    super::read_carried(catalog, &ledger, opening, transition).map(|(read, _)| read.households)
}

#[test]
fn a_period_with_a_paid_visit_reads_and_the_visited_household_gave_its_hours() {
    let (catalog, opening, transition) = a_period_with_a_visit(500_000);
    assert_eq!(
        transition.agency_attendance[0].outcome,
        AgencyAttendanceOutcome::Paid
    );
    let read = carried(&catalog, &opening, &transition)
        .expect("a period with an agency's paid visit is read");
    assert_eq!(
        read[&agency_control::recipient()].visited,
        MICROS_PER_HOUR,
        "the one hour the household gave on the visit"
    );

    // The same period with the visit's row taken away: the fold never followed the visit, so
    // nothing else of any household's reading moves.
    let mut without = transition.clone();
    without.agency_attendance.clear();
    let mut expected =
        carried(&catalog, &opening, &without).expect("the period without the row is read");
    expected
        .entry(agency_control::recipient())
        .or_default()
        .visited = MICROS_PER_HOUR;
    assert_eq!(read, expected);
    assert_eq!(
        carried(&catalog, &opening, &transition),
        Ok(read),
        "the reading is the same each time"
    );
}

#[test]
fn a_visit_no_one_attended_gives_no_household_hours() {
    let (catalog, opening, transition) = a_period_with_a_visit(0);
    assert_eq!(
        transition.agency_attendance[0].outcome,
        AgencyAttendanceOutcome::NoFunds
    );
    let read =
        carried(&catalog, &opening, &transition).expect("a period with an unfunded visit is read");
    assert!(read.values().all(|row| row.visited == 0));
}

fn visit(home: FinalDemandPrincipalId, attended_hours: u64) -> AgencyObservationFundingReceipt {
    let zero = Currency::from_micro_units(0);
    AgencyObservationFundingReceipt {
        input: AgencyAttendanceInput {
            intent_id: [1; 32],
            shift_id: ShiftId::from_bytes([1; 32]),
            agency: OrganizationAccountId::from_bytes([1; 32]),
            principal_id: home,
            residence: "county:26163"
                .parse::<EconomicLocation>()
                .expect("a county"),
            labor_unit_id: UnitId::from_bytes([3; 32]),
            due_period: 1,
            hours: 5,
            hourly_rate: zero,
        },
        outcome: AgencyAttendanceOutcome::Paid,
        requested: zero,
        reserved: zero,
        paid: zero,
        cancelled: zero,
        shortfall: zero,
        attended_hours,
        shortfall_hours: 5 - attended_hours,
        attendance: None,
    }
}

#[test]
fn visits_add_only_their_attended_hours_and_only_to_the_visited() {
    let other = FinalDemandPrincipalId::from_bytes([9; 32]);
    let unvisited = FinalDemandPrincipalId::from_bytes([8; 32]);
    let before = WageHours {
        commanded: 3,
        unknown: 5,
        unmeasured_units: 7,
        visited: 0,
    };
    let opening = HouseholdWageHours::from([(home(), before), (unvisited, before)]);
    let mut forward = opening.clone();
    super::add_visits(
        &mut forward,
        &[visit(home(), 2), visit(other, 3), visit(home(), 1)],
    )
    .expect("the visits add");
    assert_eq!(
        forward[&home()],
        WageHours {
            visited: 3 * MICROS_PER_HOUR,
            ..before
        },
        "the attended hours, not the hours asked for, beside amounts that do not move"
    );
    assert_eq!(
        forward[&other],
        WageHours {
            visited: 3 * MICROS_PER_HOUR,
            ..WageHours::default()
        },
        "a visited household that nothing reached still gave its hours"
    );
    assert_eq!(forward[&unvisited], before);
    assert_eq!(forward.len(), 3);

    let mut backward = opening.clone();
    super::add_visits(
        &mut backward,
        &[visit(home(), 1), visit(other, 3), visit(home(), 2)],
    )
    .expect("the visits add");
    assert_eq!(forward, backward, "the order of the visits changes nothing");

    let mut unattended = opening.clone();
    super::add_visits(&mut unattended, &[visit(other, 0)]).expect("the visit adds");
    assert_eq!(
        unattended, opening,
        "a visit no one attended adds no household"
    );
}

#[test]
fn visited_hours_that_leave_their_range_refuse() {
    let mut full = HouseholdWageHours::from([(
        home(),
        WageHours {
            visited: u128::MAX,
            ..WageHours::default()
        },
    )]);
    assert_eq!(
        super::add_visits(&mut full, &[visit(home(), 1)]),
        Err(WageHoursError::Claim(ClaimError::Arithmetic))
    );
}

#[test]
fn the_ledger_carries_its_book_purses_and_windows_into_the_next_period() {
    let (catalog, opening, transition) = a_period_with_a_visit(500_000);
    let ledger = ClassHoursRegister::open(&catalog, &opening).expect("the fixture's ledger opens");
    let (read, next) =
        super::read_carried(&catalog, &ledger, &opening, &transition).expect("the period is read");
    assert_eq!(
        next.book().keys().collect::<Vec<_>>(),
        babylon_recorded_labor::positions_of(&catalog, &transition.state)
            .expect("positions")
            .keys()
            .collect::<Vec<_>>(),
        "the closing book holds the closing state's positions"
    );
    next.purses()
        .check(&transition.state)
        .expect("the purses follow the households' money to the close");
    let paid: u128 = transition
        .wage_accruals
        .iter()
        .filter(|row| row.payee == AccountId::Household(agency_control::recipient()))
        .map(|row| u128::try_from(row.amount.micro_units()).expect("a wage"))
        .sum();
    assert!(paid > 0, "the agency paid its visit a wage");
    assert_eq!(
        read.windows
            .get(&agency_control::recipient())
            .map(|w| w.wages),
        Some(paid),
        "an agency's wage is among the window's wages"
    );
    for (principal, totals) in &read.windows {
        let window = &next.windows()[principal];
        assert_eq!(window.totals(), Ok(*totals));
        assert_eq!(
            window.slices().len(),
            1,
            "one period read, one slice in each window"
        );
    }
    assert_eq!(read.windows.len(), next.windows().len());
    assert_eq!(
        super::read_carried(&catalog, &ledger, &opening, &transition),
        Ok((read, next)),
        "the reading is the same each time and leaves the ledger as it opened"
    );
}

#[test]
fn a_households_slice_is_its_hours_back_through_wages_and_every_wage_paid_it() {
    let households = HouseholdWageHours::from([
        (
            home(),
            WageHours {
                commanded: 9,
                unknown: 4,
                ..WageHours::default()
            },
        ),
        (
            FinalDemandPrincipalId::from_bytes([8; 32]),
            WageHours {
                unknown: 4,
                ..WageHours::default()
            },
        ),
    ]);
    let wage = |employer, amount| babylon_material_circuit::WageAccrualReceipt {
        shift: ShiftId::from_bytes([1; 32]),
        employer,
        payee: AccountId::Household(home()),
        period: 1,
        obligated_hours: 1,
        amount: Currency::from_micro_units(amount),
    };
    let rows = [
        wage(AccountId::Site(SiteId::from_bytes([1; 32])), 30),
        wage(agency_control::organization(), 12),
        babylon_material_circuit::WageAccrualReceipt {
            payee: AccountId::Site(SiteId::from_bytes([2; 32])),
            ..wage(AccountId::Site(SiteId::from_bytes([1; 32])), 500)
        },
    ];
    assert_eq!(
        super::period_slices(&households, &rows),
        Ok(std::collections::BTreeMap::from([(
            home(),
            WageSlice {
                back_work: 9,
                wages: 42
            }
        )])),
        "a workplace's and an agency's wages alike, and nothing for hours of no recorded kind"
    );
    assert_eq!(
        super::period_slices(&households, &[wage(agency_control::organization(), -1)]),
        Err(WageHoursError::NegativeWage)
    );
}
