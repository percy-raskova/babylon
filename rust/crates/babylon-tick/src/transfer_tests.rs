use super::{TransferReading, TransferReceipts};
use crate::value_accounts::tests::{self as accounts, HOUR};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, HouseholdLifecycleReceipt, LaborCompensation, ResidentAges, StaffingMemberBinding,
    StaffingMemberId, StaffingMemberReceipt, StaffingPoolId, TradeTerms, UnitId,
};
use std::collections::BTreeSet;

const OFFICE: u8 = 1;
const FIELD: u8 = 2;

/// An office that pays 60 an hour and a field that pays 10, each for 50 hours on the clock, 40 of them worked, with ten
/// at home. The two pay 3,500 for the 120 hours given, so the line is 3,500 / 120 x 60 / 50: 35 an hour. `pay` is how
/// the office spreads its wages.
fn world(pay: &[u32], broken_away: &[u8]) -> TransferReading {
    let keys = [OFFICE, FIELD];
    let mut wages = keys.map(accounts::wage);
    wages[0].amount = accounts::money(3_000);
    let trades = [TradeTerms {
        making_bps: Some(TradeTerms::WHOLE_BPS),
        sells_a_service: false,
        pay: pay.to_vec(),
        sites: keys.map(accounts::site).to_vec(),
    }];
    let apart: BTreeSet<_> = broken_away
        .iter()
        .flat_map(|key| {
            [
                AccountId::Site(accounts::site(*key)),
                AccountId::Household(accounts::home(*key)),
            ]
        })
        .collect();
    super::read(
        &TransferReceipts {
            labor_use: &keys.map(accounts::day),
            wages: &wages,
            household_time: &keys.map(|key| accounts::unpaid(key, 10)),
            staffing: &[],
            households: &[],
            broken_away: &apart,
        },
        &trades,
    )
    .expect("the period reads")
}

#[test]
fn pay_that_commands_more_than_all_the_hours_given_is_above_the_line() {
    let reading = world(&[], &[]);
    let office = reading.households[&accounts::home(OFFICE)];
    assert_eq!((office.clock, office.clock_over), (50, 50));
    assert_eq!(office.gain, 3_000 - 35 * 50);
    let hours = u128::from(HOUR);
    assert_eq!(office.given, 60 * hours, "the ten hours at home count");
    assert_eq!(
        office.returned, office.given,
        "nobody counts for more than they gave"
    );
    assert_eq!(
        office.beyond,
        3_000 * 120 * hours / 3_500 - 60 * hours,
        "what its pay commands past its own hours is kept apart"
    );
    let field = reading.households[&accounts::home(FIELD)];
    assert_eq!((field.clock_over, field.gain), (0, 0));
    assert_eq!(field.given, 60 * hours);
    assert_eq!(field.returned, 500 * 120 * hours / 3_500);
    assert_eq!(field.beyond, 0);
}

#[test]
fn what_some_get_beyond_their_hours_the_others_lack() {
    let reading = world(&[1, 3], &[]);
    let (given, commanded) = reading
        .work
        .values()
        .flat_map(|work| [work.under, work.over])
        .fold((0, 0), |(given, commanded), part| {
            (given + part.given, commanded + part.commanded)
        });
    // Each part is rounded down to a whole micro-hour.
    assert!(given - commanded < 4, "{given} {commanded}");
}

#[test]
fn an_average_above_the_line_hides_nobody_below_it() {
    let reading = world(&[1, 3], &[]);
    let work = reading.work[&(accounts::site(OFFICE), accounts::home(OFFICE))];
    assert_eq!(work.living_off_it(10), 5);
    assert_eq!((work.under.hours, work.under.wages), (25, 750));
    assert_eq!((work.over.hours, work.over.wages), (25, 2_250));
    let office = reading.households[&accounts::home(OFFICE)];
    assert_eq!(office.gain, 2_250 - 35 * 25);
    assert!(office.returned < office.given);
    let hours = u128::from(HOUR);
    assert_eq!(
        office.beyond,
        2_250 * 120 * hours / 3_500 - 30 * hours,
        "those below the line take nothing off those above it"
    );
}

#[test]
fn a_region_that_broke_away_takes_its_labour_out_of_what_pay_commands() {
    let reading = world(&[], &[FIELD]);
    // 3,000 for the office's own 60 hours: the line rises to 50 x 60 / 50 = 60, and its pay of 60 is not above it.
    let office = reading.households[&accounts::home(OFFICE)];
    assert_eq!((office.clock_over, office.gain, office.beyond), (0, 0, 0));
    let field = reading.households[&accounts::home(FIELD)];
    assert_eq!(field.clock_over, 0);
    assert_eq!(
        field.returned, field.given,
        "nobody lives off them any more"
    );
    assert_eq!(field.beyond, 0, "and they live off nobody");
    // The field alone gave 60 hours for 500, a line of 10 an hour. The office is paid 60, and still buys none of them.
    let office = world(&[], &[OFFICE]).households[&accounts::home(OFFICE)];
    assert_eq!((office.clock, office.clock_over, office.gain), (50, 0, 0));
}

#[test]
fn a_small_workplace_reads_the_nearest_whole_person() {
    let reading = world(&[1, 1, 1, 1, 12], &[]);
    let work = reading.work[&(accounts::site(OFFICE), accounts::home(OFFICE))];
    assert_eq!(work.living_off_it(0), 0);
    assert_eq!(work.living_off_it(2), 0);
    assert_eq!(work.living_off_it(3), 1);
    assert_eq!(work.living_off_it(5), 1);
}

#[test]
fn people_who_work_for_themselves_are_not_set_against_the_line() {
    // The field's people work for themselves, so no wage of theirs is there to read. Their hours stay in the average:
    // 3,000 for the 120 hours given puts the line at 3,000 / 120 x 60 / 50, 30 an hour.
    let mut field = accounts::day(FIELD);
    field.compensation = LaborCompensation::WorkingOwner;
    let mut wage = accounts::wage(OFFICE);
    wage.amount = accounts::money(3_000);
    let keys = [OFFICE, FIELD];
    let reading = super::read(
        &TransferReceipts {
            labor_use: &[accounts::day(OFFICE), field],
            wages: &[wage],
            household_time: &keys.map(|key| accounts::unpaid(key, 10)),
            staffing: &[],
            households: &[],
            broken_away: &BTreeSet::new(),
        },
        &[],
    )
    .expect("the period reads");
    assert_eq!(
        reading.households[&accounts::home(OFFICE)].gain,
        3_000 - 30 * 50
    );
    assert!(!reading.households.contains_key(&accounts::home(FIELD)));
    let work = reading.work[&(accounts::site(FIELD), accounts::home(FIELD))];
    assert_eq!((work.under.hours, work.over.hours), (0, 0));
    assert_eq!(
        reading.for_themselves[&accounts::home(FIELD)],
        60 * u128::from(HOUR),
        "the ten hours at home count"
    );
}

/// The field's group: `at_work` people at work in `households` households.
fn group(at_work: u64, households: u64) -> (StaffingMemberReceipt, HouseholdLifecycleReceipt) {
    let place: EconomicLocation = "county:26163".parse().expect("a county");
    let home = accounts::home(FIELD);
    let member = StaffingMemberBinding::try_new(
        StaffingMemberId::from_bytes([FIELD; 32]),
        home,
        place,
        at_work,
    )
    .expect("a member");
    let staffing = StaffingMemberReceipt {
        period: 1,
        pool_id: StaffingPoolId::from_bytes([FIELD; 32]),
        site_id: accounts::site(FIELD),
        unit_id: UnitId::from_bytes([9; 32]),
        member,
        hours_per_person: 25,
        opening_employed: at_work,
        opening_reserve: 0,
        hires: 0,
        separations: 0,
        closing_employed: at_work,
        closing_reserve: 0,
        next_opening_hours: at_work * 25,
    };
    let ages = ResidentAges {
        age_18_64: 9,
        ..ResidentAges::default()
    };
    let homes = HouseholdLifecycleReceipt {
        principal_id: home,
        period: 1,
        opening: ages,
        closing: ages,
        births: 0,
        deaths: ResidentAges::default(),
        reached_16: 0,
        reached_18: 0,
        reached_65: 0,
        from_jail: 0,
        workforce_left: 0,
        workforce_joined: 0,
        opening_households: households,
        closing_households: households,
    };
    (staffing, homes)
}

#[test]
fn a_home_where_nobody_is_at_work_is_nobody_elses_to_carry() {
    let keys = [OFFICE, FIELD];
    let given = |at_work, households| {
        let (staffing, homes) = group(at_work, households);
        let reading = super::read(
            &TransferReceipts {
                labor_use: &keys.map(accounts::day),
                wages: &keys.map(accounts::wage),
                household_time: &keys.map(|key| accounts::unpaid(key, 10)),
                staffing: &[staffing],
                households: &[homes],
                broken_away: &BTreeSet::new(),
            },
            &[],
        )
        .expect("the period reads");
        reading.households[&accounts::home(FIELD)].given / u128::from(HOUR)
    };
    assert_eq!(given(2, 2), 60, "somebody is at work in every home");
    assert_eq!(given(3, 2), 60, "no more homes than there are");
    assert_eq!(
        given(2, 4),
        55,
        "two of the four homes, with half of the ten hours"
    );
}
