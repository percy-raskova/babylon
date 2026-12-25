//! The reading sets a stock against one more period like the last, finds the first supply to run out and the
//! customer that runs out first, and says nothing where nothing was planned.

use crate::michigan_content::MichiganContentPreset;
use crate::michigan_material::MichiganDeliveryPreset;
use crate::production_observation::stock_cover;
use crate::production_observation::{
    ProductionInput, ProductionProcess, ProductionSite, ProductionSnapshot, ProductionStock,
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

fn input(good: &str, per_batch: u64, on_hand: Option<u64>, suppliers: &[&str]) -> ProductionInput {
    ProductionInput {
        good_id: good.to_owned(),
        unit_id: "unit".to_owned(),
        good: good.to_owned(),
        unit: "unit".to_owned(),
        quantity_per_batch: per_batch,
        on_hand,
        supplier_site_ids: suppliers.iter().map(|id| (*id).to_owned()).collect(),
    }
}

fn site(id: &str, planned: Option<u64>, held: u64, inputs: Vec<ProductionInput>) -> ProductionSite {
    let output = format!("{id}-output");
    ProductionSite {
        id: id.to_owned(),
        location: "county:26163".parse().expect("a county"),
        name: format!("Workplace {id}"),
        industry_code: None,
        observed_employment: None,
        roles: Vec::new(),
        sector_code: None,
        function: "manufacturing".to_owned(),
        processes: vec![ProductionProcess {
            id: format!("{id}-process"),
            name: id.to_owned(),
            output_good_id: output.clone(),
            output_unit_id: "unit".to_owned(),
            output_good: output.clone(),
            output_unit: "unit".to_owned(),
            output_per_batch: 2,
            available_batches: 10,
            planned_batches: planned,
            produced_batches: planned,
            inputs,
            labor: Vec::new(),
        }],
        inventory: vec![ProductionStock {
            good_id: output.clone(),
            unit_id: "unit".to_owned(),
            good: output,
            unit: "unit".to_owned(),
            quantity: held,
        }],
    }
}

/// A maker, three customers that hold a half, one and two and a half periods of its output, and one
/// workplace that cannot buy from it.
fn circuit() -> ProductionSnapshot {
    let buys = |id: &str, on_hand: u64, supplier: &str| {
        site(
            id,
            Some(10),
            0,
            vec![input("maker-output", 4, Some(on_hand), &[supplier])],
        )
    };
    let mut snapshot = opening();
    snapshot.sites = vec![
        site(
            "maker",
            Some(10),
            11,
            vec![
                input("steel", 3, Some(60), &[]),
                input("power", 5, Some(65), &[]),
                input("cleaning", 1, None, &[]),
            ],
        ),
        buys("late", 100, "maker"),
        buys("soon", 20, "maker"),
        buys("middle", 40, "maker"),
        buys("stranger", 1, "another"),
    ];
    snapshot
}

#[test]
fn the_first_supply_to_run_out_is_the_one_that_lasts_least_and_a_service_is_no_stock() {
    let snapshot = circuit();
    let first = stock_cover::first_supply_to_run_out(&snapshot.sites[0].processes[0])
        .expect("a stored supply");
    assert_eq!(
        (first.input.good.as_str(), first.turns_bps),
        ("power", 13_000)
    );
    let only_service = site("shop", Some(10), 0, vec![input("cleaning", 1, None, &[])]);
    assert_eq!(
        stock_cover::first_supply_to_run_out(&only_service.processes[0]),
        None
    );
}

#[test]
fn finished_goods_are_set_against_the_plan_of_the_period_that_closed() {
    let snapshot = circuit();
    let maker = &snapshot.sites[0];
    assert_eq!(
        stock_cover::finished_goods_cover(maker, &maker.processes[0]),
        Some(5_500)
    );
}

#[test]
fn customers_are_those_that_can_buy_there_read_from_the_first_to_run_out() {
    let snapshot = circuit();
    let maker = &snapshot.sites[0];
    let read = stock_cover::customers_cover(&snapshot, maker, &maker.processes[0])
        .expect("three customers");
    assert_eq!((read.customers, read.under_one_period), (3, 1));
    assert_eq!((read.middle_bps, read.first_bps), (10_000, 5_000));
    assert_eq!(read.first.id, "soon");
}

#[test]
fn a_workplace_that_planned_nothing_or_is_not_shown_has_no_reading() {
    let mut snapshot = circuit();
    snapshot.sites[0].processes[0].planned_batches = None;
    let maker = &snapshot.sites[0];
    assert_eq!(
        stock_cover::first_supply_to_run_out(&maker.processes[0]),
        None
    );
    assert_eq!(
        stock_cover::finished_goods_cover(maker, &maker.processes[0]),
        None
    );
    snapshot.sites[0].processes[0].planned_batches = Some(0);
    let maker = &snapshot.sites[0];
    assert_eq!(
        stock_cover::first_supply_to_run_out(&maker.processes[0]),
        None
    );
    assert_eq!(
        stock_cover::stock_cover_lines(&snapshot, "nowhere"),
        Vec::<String>::new()
    );
}

#[test]
fn the_words_never_read_a_stock_as_lasting_longer_than_it_does() {
    let lines = stock_cover::stock_cover_lines(&circuit(), "maker");
    assert_eq!(
        lines,
        [
            "Its supplies last 1.3 periods; power runs out first.",
            "It holds 0.5 periods of finished maker-output.",
            "Workplaces that can buy its maker-output: 3. The middle one holds 1.0 periods of maker-output; 1 hold less than one.",
            "The first to run out is Workplace soon, which holds 0.5 periods.",
        ]
    );
}
