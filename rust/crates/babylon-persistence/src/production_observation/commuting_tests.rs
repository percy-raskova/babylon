//! The reading counts who works where from the snapshot's own rows, and pays each hour once.
use super::Commuters;
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_material::MichiganDeliveryPreset;
use crate::production_observation::commuting;
use crate::production_observation::{
    ProductionLaborCompensation, ProductionSite, ProductionSnapshot, ProductionStaffingAccount,
    ProductionStaffingMemberAccount, ProductionStaffingSubject,
};
use babylon_kernel::geography::CountyGeoid;

fn county(geoid: &str) -> CountyGeoid {
    CountyGeoid::try_from(geoid).expect("a county")
}

fn subject(name: &str) -> ProductionStaffingSubject {
    ProductionStaffingSubject {
        scenario: "test".to_owned(),
        local_name: name.to_owned(),
    }
}

/// People who live in `home`, `employed` of them at a wage of `dollars` an hour and 160 hours a period.
fn member(home: &str, employed: u64, dollars: i128) -> ProductionStaffingMemberAccount {
    ProductionStaffingMemberAccount {
        member_id: format!("member-{home}-{employed}"),
        household_id: format!("household-{home}"),
        residence: home.parse().expect("a location"),
        subject: subject(home),
        labor_force: employed + 7,
        employed,
        reserve: 7,
        next_opening_hours: employed * 160,
        compensation: Some(ProductionLaborCompensation::Wage {
            hourly_micro_units: dollars * 1_000_000,
        }),
        completed: None,
    }
}

/// A snapshot with these workplaces, each by its county and its people.
fn snapshot(places: &[(&str, Vec<ProductionStaffingMemberAccount>)]) -> ProductionSnapshot {
    let preset = MichiganDeliveryPreset::Standard;
    let foundation = MichiganContentPreset::new_campaign(preset)
        .create_foundation(&crate::test_support::catalog())
        .expect("the authored catalog builds the foundation");
    let mut snapshot = crate::production_projection::project_material_observation(
        &crate::test_support::catalog(),
        preset,
        foundation.initial_register(),
        None,
        &[],
    )
    .expect("the fixture projection accepts the authored input");
    snapshot.sites = places
        .iter()
        .enumerate()
        .map(|(at, (location, _))| ProductionSite {
            id: format!("site-{at}"),
            location: location.parse().expect("a location"),
            name: format!("Workplace {at}"),
            industry_code: None,
            observed_employment: None,
            roles: Vec::new(),
            sector_code: None,
            function: "food".to_owned(),
            processes: Vec::new(),
            inventory: Vec::new(),
        })
        .collect();
    snapshot.staffing_accounts = places
        .iter()
        .enumerate()
        .map(|(at, (_, members))| {
            let employed = members.iter().map(|row| row.employed).sum();
            ProductionStaffingAccount {
                pool_id: format!("pool-{at}"),
                site_id: format!("site-{at}"),
                unit_id: "hours".to_owned(),
                subject: subject("pool"),
                hours_per_person: 160,
                labor_force: members.iter().map(|row| row.labor_force).sum(),
                employed,
                reserve: members.iter().map(|row| row.reserve).sum(),
                previous_unretained_hours: 0,
                members: members.clone(),
                next_opening_period: 4,
                next_opening_hours: employed * 160,
                completed: None,
            }
        })
        .collect();
    snapshot
}

fn wayne() -> ProductionSnapshot {
    snapshot(&[
        (
            "county:26163",
            vec![
                member("county:26163", 100, 20),
                member("county:26125", 40, 50),
                member("county:39095", 10, 30),
                // A row with nobody at work is no commute.
                member("county:26081", 0, 30),
            ],
        ),
        (
            "county:26125",
            vec![
                member("county:26163", 30, 25),
                member("county:26125", 500, 40),
            ],
        ),
        ("foreign:canada", vec![member("foreign:canada", 9, 9)]),
    ])
}

#[test]
fn those_who_come_in_and_those_who_go_out_are_counted_with_their_pay() {
    let found =
        commuting::county_commuting(&wayne(), county("26163")).expect("Wayne has workplaces");
    let people = |persons: u64, dollars: i128| Commuters {
        persons,
        hours: persons * 160,
        pay_micros: dollars * 1_000_000,
    };
    assert_eq!(found.stay, people(100, 100 * 160 * 20));
    assert_eq!(found.come_in, people(50, 40 * 160 * 50 + 10 * 160 * 30));
    assert_eq!(found.go_out, people(30, 30 * 160 * 25));
    assert_eq!(found.from, [(county("26125"), 40), (county("39095"), 10)]);
    assert_eq!(found.to, [(county("26125"), 30)]);
    assert_eq!(found.come_in.pay_a_person(), Some(7_360_000_000));
}

#[test]
fn a_county_that_keeps_no_books_has_no_reading() {
    assert_eq!(commuting::county_commuting(&wayne(), county("26081")), None);
    assert_eq!(Commuters::default().pay_a_person(), None);
}
