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
    ProductionServiceFall, ProductionStopCause, ProductionTechniqueStage, ProductionTechniqueStep,
    ProductionWorkplaceCause,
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
            previous_unretained_hours: 0,
            current_unretained_hours: 0,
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

#[test]
fn the_country_reading_names_who_let_people_go_and_why() {
    assert_eq!(
        super::work_change_lines(&country(), WorkChangeScope::Country),
        vec![
            "1,800 at work at the open, 1,360 at the close (-24.4%); hired 10, let go 450.",
            "Where work fell most: Manufacturing, 1,000 at work at the open, 600 at the close (-40.0%); Food, 500 at work at the open, 450 at the close (-10.0%).",
            "The rules: 1 workplaces could not pay all their people and 1 are held back; 0 quiet workplaces were tested for a restart: 0 restarted, 0 failed (0 for want of inputs), 0 passed with no owner's money; bounds on hiring cut 0 hours by capacity, 500 by inputs, 0 by money and 0 by another rule; 1 workplaces plan to make less than they made, or nothing while they employ people; 0 service workplaces let people go or plan nothing while they employ people; 1 could not get an input in full.",
            "The workplaces that let the most go:",
            "  Wayne: mill (Manufacturing, county 26163): 1,000 at work at the open, 600 at the close (-40.0%); could not pay all its people; is held back from hiring until it pays everyone; may employ at most 600; short of steel: had 10 of 40 tonnes wanted.",
            "  Wayne: farm (Food, county 26163): 500 at work at the open, 450 at the close (-10.0%); plans 6 batches after making 9: sold 30, holds 70 against a buffer of 40.",
            "Households went short of: bread, had 1,550 of 1,800 baskets wanted (1 household groups short).",
            "Workplaces went short of inputs: steel, had 10 of 40 tonnes wanted (1 orders short).",
        ]
    );
}

#[test]
fn a_county_reading_keeps_to_its_own_workplaces_and_households() {
    let lines = super::work_change_lines(&country(), WorkChangeScope::County("26125"));
    assert_eq!(
        lines,
        vec![
            "300 at work at the open, 310 at the close (+3.3%); hired 10, let go 0.",
            "No kind of work fell.",
            "The rules: 0 workplaces could not pay all their people and 0 are held back; 0 quiet workplaces were tested for a restart: 0 restarted, 0 failed (0 for want of inputs), 0 passed with no owner's money; bounds on hiring cut 0 hours by capacity, 500 by inputs, 0 by money and 0 by another rule; 0 workplaces plan to make less than they made, or nothing while they employ people; 0 service workplaces let people go or plan nothing while they employ people; 0 could not get an input in full.",
            "Households went short of: nothing.",
            "Workplaces went short of inputs: nothing.",
        ]
    );
}

#[test]
fn a_workplace_reading_has_its_own_people_and_causes_and_no_households() {
    let lines = super::work_change_lines(&country(), WorkChangeScope::Workplace("bb"));
    assert_eq!(
        lines[3..],
        [
            "The workplaces that let the most go:",
            "  Wayne: farm (Food, county 26163): 500 at work at the open, 450 at the close (-10.0%); plans 6 batches after making 9: sold 30, holds 70 against a buffer of 40.",
            "Workplaces went short of inputs: nothing.",
        ]
    );
}

#[test]
fn a_service_that_let_people_go_says_what_its_people_could_make_and_its_buyers_asked() {
    let mut snapshot = country();
    snapshot
        .sites
        .push(site("ee", "26163", "Wayne: diner", "leisure_hospitality"));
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
    let lines = super::work_change_lines(&snapshot, WorkChangeScope::Workplace("ee"));
    assert_eq!(
        lines[2],
        "The rules: 0 workplaces could not pay all their people and 0 are held back; 0 quiet workplaces were tested for a restart: 0 restarted, 0 failed (0 for want of inputs), 0 passed with no owner's money; bounds on hiring cut 0 hours by capacity, 0 by inputs, 0 by money and 0 by another rule; 0 workplaces plan to make less than they made, or nothing while they employ people; 1 service workplaces let people go or plan nothing while they employ people; 0 could not get an input in full."
    );
    assert_eq!(
        lines[4],
        "  Wayne: diner (Leisure and hospitality, county 26163): 400 at work at the open, 100 at the close (-75.0%); its people at the open could make 4,000; made 900 plates of meals, its buyers asked 1,000, and it plans 1,000 for the next period."
    );
}

#[test]
fn a_view_with_no_committed_staffing_says_so() {
    assert_eq!(
        super::work_change_lines(&opening(), WorkChangeScope::Country),
        vec!["No committed staffing in this view: the foundation, or a period that published none here."]
    );
}

#[test]
fn a_workplace_that_puts_in_machines_says_what_a_batch_takes_and_the_country_counts_it() {
    let step = |stage, hours_before, hours_after| ProductionTechniqueStep {
        process_id: "process".to_owned(),
        stage,
        hours_before,
        hours_after,
    };
    let mut snapshot = country();
    snapshot.workplace_causes[0] = ProductionWorkplaceCause {
        site_id: "aa".to_owned(),
        techniques: vec![
            step(ProductionTechniqueStage::PaidFor, 1_090, 981),
            step(ProductionTechniqueStage::InUse, 1_212, 1_090),
        ],
        ..ProductionWorkplaceCause::default()
    };
    snapshot.workplace_causes[1] = ProductionWorkplaceCause {
        site_id: "bb".to_owned(),
        techniques: vec![step(ProductionTechniqueStage::CameIn, 100, 90)],
        ..ProductionWorkplaceCause::default()
    };
    let lines = super::work_change_lines(&snapshot, WorkChangeScope::Country);
    assert_eq!(
        lines[3..6],
        [
            "Machines in place of workers: 1 workplaces chose machines that need fewer hours, 1 got theirs, and 1 that already use them let people go.",
            "The workplaces that let the most go:",
            "  Wayne: mill (Manufacturing, county 26163): 1,000 at work at the open, 600 at the close (-40.0%); chose machines that make a batch in 981 hours in place of 1,090, and waits for them; its machines make a batch in 1,090 hours that took 1,212 at the start.",
        ]
    );
    assert!(lines[6]
        .ends_with("its new machines are in, and make a batch in 90 hours in place of 100."));
}
