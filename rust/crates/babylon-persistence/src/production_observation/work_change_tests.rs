//! The reading names who let people go and why, and who went short of what, for the country, a county and a
//! workplace, from the snapshot alone.

use super::WorkChangeScope;
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_material::MichiganDeliveryPreset;
use crate::production_observation::{
    CompletedProductionStaffing, ProductionSite, ProductionSnapshot, ProductionStaffingAccount,
    ProductionStaffingSubject,
};
use crate::{
    CompletedHouseholdBalance, ProductionHiringCut, ProductionHiringLimit,
    ProductionHouseholdAccount, ProductionHouseholdKind, ProductionInputShort, ProductionPlanFall,
    ProductionRestartCause, ProductionRestartOutcome, ProductionServiceFall, ProductionStopCause,
    ProductionWentWithout, ProductionWorkplaceCause,
};

fn opening() -> ProductionSnapshot {
    let preset = MichiganDeliveryPreset::Standard;
    let foundation = MichiganContentPreset::new_campaign(preset)
        .create_foundation(&crate::test_support::catalog())
        .expect("the authored catalog builds the foundation");
    crate::production_projection::project_material_observation(
        &crate::test_support::catalog(),
        preset,
        foundation.initial_register(),
        None,
        &[],
    )
    .expect("the fixture projection accepts the authored input")
}

fn site(id: &str, county: &str, name: &str, function: &str) -> ProductionSite {
    ProductionSite {
        id: id.to_owned(),
        location: format!("county:{county}").parse().expect("a county"),
        name: name.to_owned(),
        industry_code: None,
        observed_employment: None,
        roles: Vec::new(),
        sector_code: None,
        function: function.to_owned(),
        processes: Vec::new(),
        inventory: Vec::new(),
    }
}

fn pool(site: &str, open: u64, close: u64) -> ProductionStaffingAccount {
    ProductionStaffingAccount {
        pool_id: format!("pool-{site}"),
        site_id: site.to_owned(),
        unit_id: "hours".to_owned(),
        subject: ProductionStaffingSubject {
            scenario: "test".to_owned(),
            local_name: site.to_owned(),
        },
        hours_per_person: 160,
        labor_force: open,
        employed: close,
        reserve: open - close.min(open),
        previous_unretained_hours: 0,
        members: Vec::new(),
        next_opening_period: 4,
        next_opening_hours: close * 160,
        completed: Some(CompletedProductionStaffing {
            period: 3,
            opening_employed: open,
            opening_reserve: 0,
            employed_removed: 0,
            reserve_removed: 0,
            reserve_returned: 0,
            previous_unretained_hours: 0,
            current_unretained_hours: close * 160,
            retained_hours: close * 160,
            target_employed: close,
            hires: close.saturating_sub(open),
            separations: open.saturating_sub(close),
            arrived: 0,
            left: 0,
        }),
    }
}

fn household(county: &str, good: &str, required: u64, unmet: u64) -> ProductionHouseholdAccount {
    ProductionHouseholdAccount {
        kind: ProductionHouseholdKind::Ordinary,
        demand_principal_id: format!("household-{county}-{good}"),
        location: format!("county:{county}").parse().expect("a county"),
        good_id: good.to_owned(),
        unit_id: "unit".to_owned(),
        good: good.to_owned(),
        unit: "baskets".to_owned(),
        household_count: 10,
        person_count: 25,
        retailer_site_id: "shop".to_owned(),
        stock_on_hand: 0,
        required_per_period: required,
        completed: Some(CompletedHouseholdBalance {
            population_basis: None,
            period: 3,
            opening_stock: 0,
            received: required - unmet,
            support_granted: 0,
            support_dispatched: 0,
            required,
            consumed: required - unmet,
            unmet,
            closing_stock: 0,
            desired: required,
            requested: required,
            admitted: required - unmet,
            fulfilled: required - unmet,
            expired: 0,
        }),
    }
}

/// Two counties: a mill in Wayne that could not pay and is held back, a farm in Wayne whose plan fell, and a
/// clinic in Oakland whose hiring its inputs cut; Wayne's households went short of bread.
fn country() -> ProductionSnapshot {
    let mut snapshot = opening();
    snapshot.sites = vec![
        site("aa", "26163", "Wayne: mill", "manufacturing"),
        site("bb", "26163", "Wayne: farm", "food"),
        site("cc", "26125", "Oakland: clinic", "household_services"),
    ];
    snapshot.staffing_accounts = vec![
        pool("aa", 1_000, 600),
        pool("bb", 500, 450),
        pool("cc", 300, 310),
    ];
    snapshot.household_accounts = vec![
        household("26163", "bread", 1_000, 250),
        household("26125", "bread", 800, 0),
    ];
    snapshot.workplace_causes = vec![
        ProductionWorkplaceCause {
            site_id: "aa".to_owned(),
            stop: Some(ProductionStopCause {
                could_not_pay: true,
                held: true,
                limit: Some(600),
            }),
            inputs_short: vec![ProductionInputShort {
                good_id: "steel".to_owned(),
                unit_id: "t".to_owned(),
                good: "steel".to_owned(),
                unit: "tonnes".to_owned(),
                supplier_site_id: "dd".to_owned(),
                on_hand: 0,
                wanted: 40,
                had: 10,
            }],
            ..ProductionWorkplaceCause::default()
        },
        ProductionWorkplaceCause {
            site_id: "bb".to_owned(),
            plans_fell: vec![ProductionPlanFall {
                process_id: "grain".to_owned(),
                produced_batches: 9,
                planned_batches: 6,
                sold: 30,
                unshipped: 0,
                closing_stock: 70,
                buffer: 40,
            }],
            ..ProductionWorkplaceCause::default()
        },
        ProductionWorkplaceCause {
            site_id: "cc".to_owned(),
            hiring_cuts: vec![ProductionHiringCut {
                unit_id: "hours".to_owned(),
                asked_hours: 2_000,
                bound_hours: 1_500,
                limit: ProductionHiringLimit::Inputs,
            }],
            ..ProductionWorkplaceCause::default()
        },
    ];
    snapshot
}

/// The reading as it reads, line by line.
fn work_change_lines(production: &ProductionSnapshot, scope: WorkChangeScope<'_>) -> Vec<String> {
    super::work_change_lines(production, scope)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// A line about a workplace carries whose it is, so that a page can lead there.
#[test]
fn a_line_about_a_workplace_says_whose_it_is() {
    let named: Vec<_> = super::work_change_lines(&country(), WorkChangeScope::Country)
        .into_iter()
        .filter_map(|line| line.workplace)
        .map(|workplace| (workplace.id, workplace.name))
        .collect();
    assert_eq!(
        named,
        [
            ("aa".to_owned(), "Wayne: mill (Manufacturing)".to_owned()),
            ("bb".to_owned(), "Wayne: farm (Food)".to_owned()),
        ]
    );
}

#[test]
fn the_country_reading_names_who_let_people_go_and_why() {
    assert_eq!(
        work_change_lines(&country(), WorkChangeScope::Country),
        vec![
            "1,800 at work at the open, 1,360 at the close (-24.4%): 10 hired where they were looking for work, 450 let go.",
            "Where work fell most: Manufacturing, 1,000 at work at the open, 600 at the close (-40.0%); Food, 500 at work at the open, 450 at the close (-10.0%).",
            "1 workplace couldn't pay everyone, and 1 can't hire before paying everyone.",
            "Hours cut from next turn's hiring plans: 500 for want of inputs or stock.",
            "1 workplace planned to make less, or nothing, with people on hand.",
            "1 workplace had at least one order for supplies cut.",
            "Workplaces with the largest drops in employment:",
            "  Wayne: mill (Manufacturing): 1,000 at work at the open, 600 at the close (-40.0%). It asked for 0 hours of work last turn and 96,000 this turn. It keeps people for the higher of the two, 96,000 hours at 160 a person: 600 people, before any changed workplaces. Could not pay all its people. Hiring blocked until it pays everyone. May employ at most 600. steel: 10 approved of the 40 it asked a supplier for.",
            "  Wayne: farm (Food): 500 at work at the open, 450 at the close (-10.0%). It asked for 0 hours of work last turn and 72,000 this turn. It keeps people for the higher of the two, 72,000 hours at 160 a person: 450 people, before any changed workplaces. Plans 6 batches after making 9. Sold 30, holds 70 against a buffer of 40.",
            "What households went short of. bread: had 1,550 of 1,800 wanted (1 household group short).",
            "Orders for supplies that were cut. steel: approved 10 of 40 wanted (1 order short).",
        ]
    );
}

/// A clinic short of supplies says how much of its work went undone; an office that works on says that.
#[test]
fn a_workplace_reading_says_what_it_worked_without() {
    let without = |good: &str, had, left_out| ProductionWentWithout {
        process_id: "care".to_owned(),
        good_id: good.to_owned(),
        unit_id: "bundles".to_owned(),
        good: good.to_owned(),
        unit: "bundles".to_owned(),
        needed: 140_000,
        had,
        made: 70_000,
        left_out,
    };
    let mut snapshot = country();
    let clinic = snapshot
        .workplace_causes
        .iter_mut()
        .find(|cause| cause.site_id == "cc")
        .expect("the clinic's causes");
    clinic.went_without = vec![
        without("Meals out", 0, 0),
        without("Consumer goods", 80_000, 30_000),
    ];
    let lines = work_change_lines(&snapshot, WorkChangeScope::Workplace("cc"));
    assert!(
        lines[1].contains("Meals out: it had 0 of the 140,000 its work needed, and went on without the rest. Consumer goods: it had 80,000 of the 140,000 its work needed, and left 30% of its work undone for want of the rest."),
        "{lines:#?}"
    );
    let country = work_change_lines(&snapshot, WorkChangeScope::Country);
    assert!(
        country.contains(&"1 workplace worked without some of the goods it needs.".to_owned()),
        "{country:#?}"
    );
}

#[test]
fn a_county_reading_keeps_to_its_own_workplaces_and_households() {
    let lines = work_change_lines(&country(), WorkChangeScope::County("26125"));
    assert_eq!(
        lines,
        vec![
            "300 at work at the open, 310 at the close (+3.3%): 10 hired where they were looking for work.",
            "No kind of work fell.",
            "Hours cut from next turn's hiring plans: 500 for want of inputs or stock.",
            "No recorded household shortages.",
            "No recorded cuts to orders for supplies.",
        ]
    );
}

/// People who find work at another workplace of their county come in beside the hires there, and those who died go
/// out beside those let go: the opening line tells every flow, and they add up.
#[test]
fn the_flows_of_the_opening_line_add_up() {
    let mut snapshot = country();
    let account = snapshot
        .staffing_accounts
        .iter_mut()
        .find(|account| account.site_id == "cc")
        .expect("the clinic's people");
    account.employed = 328;
    let done = account.completed.as_mut().expect("a closed period");
    (done.arrived, done.employed_removed, done.hires) = (20, 2, 10);
    assert_eq!(
        work_change_lines(&snapshot, WorkChangeScope::County("26125"))[0],
        "300 at work at the open, 328 at the close (+9.3%): 10 hired where they were looking for work, 20 hired from those looking at other workplaces, 2 died, retired or were taken to jail."
    );
}

#[test]
fn a_workplace_reading_has_its_own_people_and_causes_and_no_households() {
    let lines = work_change_lines(&country(), WorkChangeScope::Workplace("bb"));
    assert_eq!(
        lines,
        [
            "500 at work at the open, 450 at the close (-10.0%): 50 let go.",
            "  Wayne: farm (Food): 500 at work at the open, 450 at the close (-10.0%). It asked for 0 hours of work last turn and 72,000 this turn. It keeps people for the higher of the two, 72,000 hours at 160 a person: 450 people, before any changed workplaces. Plans 6 batches after making 9. Sold 30, holds 70 against a buffer of 40.",
            "No recorded cuts to orders for supplies.",
        ]
    );
}

#[test]
fn a_service_that_let_people_go_says_what_its_people_could_make_and_its_buyers_asked() {
    let mut snapshot = country();
    snapshot.sites.push(site(
        "ee",
        "26163",
        "Wayne County: Leisure and hospitality (private)",
        "leisure_hospitality",
    ));
    snapshot.staffing_accounts.push(pool("ee", 400, 100));
    snapshot.workplace_causes.push(ProductionWorkplaceCause {
        site_id: "ee".to_owned(),
        services_fell: vec![ProductionServiceFall {
            process_id: "meals".to_owned(),
            good: "meals".to_owned(),
            unit: "plates".to_owned(),
            could: Some(4_000),
            made: 900,
            planned: 1_000,
            asked: 1_000,
        }],
        ..ProductionWorkplaceCause::default()
    });
    let lines = work_change_lines(&snapshot, WorkChangeScope::Workplace("ee"));
    assert!(
        work_change_lines(&snapshot, WorkChangeScope::County("26163")).contains(
            &"1 workplace gave services with fewer people, or planned none with people on hand."
                .to_owned()
        )
    );
    assert_eq!(
        lines[1],
        "  Wayne County: Leisure and hospitality (private): 400 at work at the open, 100 at the close (-75.0%). It asked for 0 hours of work last turn and 16,000 this turn. It keeps people for the higher of the two, 16,000 hours at 160 a person: 100 people, before any changed workplaces. meals: buyers asked for 1,000, 3,000 less than its people at the open could supply (4,000). It made 900, and next turn's plan is 1,000."
    );
}

#[test]
fn idle_workplaces_distinguish_failed_restarts_from_requests_for_wages() {
    let mut snapshot = country();
    snapshot.staffing_accounts = vec![pool("aa", 0, 0), pool("bb", 22, 22), pool("cc", 0, 0)];
    let cause = |site: &str, outcome, paid| ProductionWorkplaceCause {
        site_id: site.into(),
        restart: Some(ProductionRestartCause {
            outcome,
            inputs_short: outcome == ProductionRestartOutcome::Failed,
            turned: 350,
            owner_money_micro_units: paid,
        }),
        ..ProductionWorkplaceCause::default()
    };
    snapshot.workplace_causes = vec![
        cause("aa", ProductionRestartOutcome::Failed, 0),
        cause("bb", ProductionRestartOutcome::WithoutCash, 25_000_000),
        cause("cc", ProductionRestartOutcome::WithoutCash, 0),
    ];
    let country = work_change_lines(&snapshot, WorkChangeScope::Country).join(" ");
    assert!(
        country
            .contains("Of 1 workplace that stood idle and got a test for a restart, 0 restarted, 1 failed the test (1 for want of inputs) and 0 passed it but got no money from the owner."),
        "{country}"
    );
    assert!(
        country.contains("2 workplaces asked the owner for money to pay wages, and 1 got some."),
        "{country}"
    );
    let workplace = |id| work_change_lines(&snapshot, WorkChangeScope::Workplace(id)).join(" ");
    let mill = workplace("aa");
    assert!(
        mill.contains("Wayne: mill (Manufacturing)")
            && mill.contains("nobody at work at the open or the close")
            && mill.contains("It failed its restart for want of a batch's inputs."),
        "{mill}"
    );
    assert!(!mill.contains("largest drops"), "{mill}");
    let farm = workplace("bb");
    assert!(
        farm.contains("Wayne: farm (Food)")
            && farm.contains("asked its owner for wages and received funds."),
        "{farm}"
    );
    assert!(!farm.contains("restart"), "{farm}");
    let clinic = workplace("cc");
    assert!(
        clinic.contains("Oakland: clinic")
            && clinic.contains("asked its owner for wages and received nothing."),
        "{clinic}"
    );
}

#[test]
fn a_view_with_no_committed_staffing_says_so() {
    assert_eq!(
        work_change_lines(&opening(), WorkChangeScope::Country),
        vec!["No committed staffing in this view: the foundation, or a period that published none here."]
    );
}

#[test]
fn next_turn_can_lose_hours_even_when_no_goods_order_was_cut() {
    let mut snapshot = country();
    snapshot.staffing_accounts[2] = pool("cc", 300, 290);
    let lines = work_change_lines(&snapshot, WorkChangeScope::Workplace("cc"));
    assert!(lines[1].contains(
        "Next turn's hiring plan is held by available inputs or stock to 1,500 of 2,000 hours"
    ));
    assert_eq!(lines[2], "No recorded cuts to orders for supplies.");
}

#[test]
fn missing_evidence_does_not_rule_out_a_cause() {
    let mut snapshot = country();
    snapshot.workplace_causes.clear();
    let lines = work_change_lines(&snapshot, WorkChangeScope::Workplace("aa"));
    assert!(lines[1].contains("No further cause was recorded"));
}

#[test]
fn staffing_keeps_each_pools_higher_request_before_transfers() {
    let mut snapshot = country();
    let first = snapshot.staffing_accounts[0]
        .completed
        .as_mut()
        .expect("closed");
    first.previous_unretained_hours = 96_000;
    first.current_unretained_hours = 80_000;
    let mut other = pool("aa", 12, 10);
    other
        .completed
        .as_mut()
        .expect("closed")
        .previous_unretained_hours = 320;
    snapshot.staffing_accounts.push(other);
    let lines = work_change_lines(&snapshot, WorkChangeScope::Workplace("aa"));
    assert!(lines[1].contains("It asked for 96,320 hours of work last turn and 81,600 this turn."));
    assert!(lines[1].contains("Each of its 2 crews keeps people for its own higher request, 97,600 hours in all: 610 people, before any changed workplaces."));
}
