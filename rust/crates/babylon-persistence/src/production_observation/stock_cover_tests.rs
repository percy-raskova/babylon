//! The reading sets a stock against one more period like the last, finds the first supply to run out and the
//! customer that runs out first, and says nothing where nothing was planned.

use super::Cover;
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_material::MichiganDeliveryPreset;
use crate::production_observation::stock_cover;
use crate::production_observation::{
    CompletedProductionMerchantHandling, ProductionHandlingCoefficient, ProductionInput,
    ProductionMerchantHandlingAccount, ProductionMerchantHandlingOrder, ProductionOutboundKind,
    ProductionProcess, ProductionSite, ProductionSiteRole, ProductionSnapshot, ProductionStock,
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
    let (input_row, cover) =
        stock_cover::first_supply_to_run_out(&snapshot.sites[0]).expect("a stored supply");
    assert_eq!(input_row.good, "power");
    assert_eq!(cover.periods(), "1.3 periods");
    let only_service = site("shop", Some(10), 0, vec![input("cleaning", 1, None, &[])]);
    assert_eq!(stock_cover::first_supply_to_run_out(&only_service), None);
}

#[test]
fn finished_goods_are_set_against_the_plan_of_the_period_that_closed() {
    let snapshot = circuit();
    let maker = &snapshot.sites[0];
    assert_eq!(
        stock_cover::finished_goods_cover(maker, &maker.processes[0]),
        Cover::new(11, 20)
    );
}

#[test]
fn customers_are_those_that_can_buy_there_read_from_the_first_to_run_out() {
    let snapshot = circuit();
    let maker = &snapshot.sites[0];
    let read = stock_cover::customers_cover(&snapshot, maker, &maker.processes[0])
        .expect("three customers");
    assert_eq!((read.customers, read.under_one_period), (3, 1));
    assert_eq!(read.middle.periods(), "1.0 period");
    assert_eq!(read.earliest.periods(), "0.5 periods");
    assert_eq!(read.first.id, "soon");
}

#[test]
fn a_workplace_that_planned_nothing_or_is_not_shown_has_no_reading() {
    let mut snapshot = circuit();
    snapshot.sites[0].processes[0].planned_batches = None;
    let maker = &snapshot.sites[0];
    assert_eq!(stock_cover::first_supply_to_run_out(maker), None);
    assert_eq!(
        stock_cover::finished_goods_cover(maker, &maker.processes[0]),
        None
    );
    assert_eq!(
        stock_cover::stock_cover_lines(&snapshot, "maker"),
        Vec::<String>::new()
    );
    snapshot.sites[0].processes[0].planned_batches = Some(0);
    assert_eq!(
        stock_cover::stock_cover_lines(&snapshot, "maker"),
        Vec::<String>::new()
    );
    let maker = &snapshot.sites[0];
    assert_eq!(stock_cover::first_supply_to_run_out(maker), None);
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
            "Its supplies last 1.3 periods. It runs out of power first.",
            "It holds 0.5 periods of finished maker-output.",
            "Among workplaces that list this supplier for maker-output, 1 of 3 has less than one period left. The middle one holds 1.0 period.",
            "The first to run out is Workplace soon, which holds 0.5 periods.",
        ]
    );
}

#[test]
fn the_first_customer_is_chosen_before_rounding_and_equal_stocks_use_the_site_id() {
    let mut snapshot = circuit();
    snapshot.sites.truncate(3);
    for (buyer, held) in snapshot.sites[1..].iter_mut().zip([20_001, 20_000]) {
        let input = &mut buyer.processes[0].inputs[0];
        input.quantity_per_batch = 2_000;
        input.on_hand = Some(held);
    }
    let first = |snapshot: &ProductionSnapshot| {
        stock_cover::stock_cover_lines(snapshot, "maker")
            .pop()
            .expect("a first customer")
    };
    assert_eq!(
        first(&snapshot),
        "The first to run out is Workplace soon, which holds 1.0 period."
    );
    snapshot.sites[1].processes[0].inputs[0].on_hand = Some(20_000);
    snapshot.sites.swap(1, 2);
    assert_eq!(
        first(&snapshot),
        "The first to run out is Workplace late, which holds 1.0 period."
    );
}

#[test]
fn two_processes_draw_on_one_customers_stock() {
    let mut snapshot = circuit();
    let processes = &mut snapshot.sites[1].processes;
    let mut second = processes[0].clone();
    second.id = "another-line".to_owned();
    second.planned_batches = Some(50);
    processes.push(second);
    let lines = stock_cover::stock_cover_lines(&snapshot, "maker");
    assert!(lines[2].contains("2 of 3 have less than one"), "{lines:?}");
    assert!(
        lines[3].contains("Workplace late, which holds 0.4 periods"),
        "{lines:?}"
    );
}

#[test]
fn a_shop_uses_the_goods_it_actually_sold_on_a_matching_supply_route() {
    let mut snapshot = circuit();
    let mut shop = site("shop", None, 0, vec![]);
    shop.roles = vec![ProductionSiteRole::Retail];
    shop.processes.clear();
    shop.inventory = vec![ProductionStock {
        good_id: "maker-output".to_owned(),
        unit_id: "unit".to_owned(),
        good: "maker-output".to_owned(),
        unit: "unit".to_owned(),
        quantity: 3,
    }];
    snapshot.sites.push(shop);
    let sale = |id: &str, unit: &str| ProductionMerchantHandlingOrder {
        order_id: id.to_owned(),
        kind: ProductionOutboundKind::LocalFinalDemand,
        good_id: "maker-output".to_owned(),
        unit_id: unit.to_owned(),
        requested: 60,
        feasible_quantity: 6,
        handled_quantity: 6,
        needed_hours: 6,
        used_hours: 6,
        remaining_unshipped: 54,
    };
    snapshot.merchant_handling_accounts = vec![ProductionMerchantHandlingAccount {
        site_id: "shop".to_owned(),
        capacity_id: "counter".to_owned(),
        labor_unit_id: "hours".to_owned(),
        coefficients: vec![ProductionHandlingCoefficient {
            good_id: "maker-output".to_owned(),
            unit_id: "unit".to_owned(),
            supplier_site_ids: vec!["another".to_owned()],
            grams_per_unit: 1,
            hours_per_unit: 1,
        }],
        completed: Some(CompletedProductionMerchantHandling {
            period: 1,
            needed_hours: 18,
            used_hours: 18,
            handled_grams: 18,
            orders: vec![sale("a", "unit"), sale("b", "unit"), sale("c", "box")],
        }),
    }];
    // An unused backup route is absent from shipment history but can still supply the shop.
    snapshot.routes.clear();
    let lines = stock_cover::stock_cover_lines(&snapshot, "maker");
    assert!(lines[2].contains("maker-output, 1 of 3 has"), "{lines:?}");
    snapshot.merchant_handling_accounts[0].coefficients[0]
        .supplier_site_ids
        .push("maker".to_owned());
    let lines = stock_cover::stock_cover_lines(&snapshot, "maker");
    assert!(lines[2].contains("maker-output, 2 of 4 have"), "{lines:?}");
    assert!(
        lines[2].contains("middle one holds 0.5 periods"),
        "{lines:?}"
    );
    assert!(
        lines[3].contains("Workplace shop, which holds 0.2 periods"),
        "{lines:?}"
    );

    snapshot
        .sites
        .last_mut()
        .expect("the shop")
        .inventory
        .clear();
    let lines = stock_cover::stock_cover_lines(&snapshot, "maker");
    assert!(
        lines[3].contains("Workplace shop, which holds 0.0 periods"),
        "{lines:?}"
    );
    snapshot.merchant_handling_accounts[0].completed = None;
    let lines = stock_cover::stock_cover_lines(&snapshot, "maker");
    assert!(lines[2].contains("maker-output, 1 of 3 has"), "{lines:?}");
}

#[test]
fn stock_ranking_stays_exact_when_one_periods_use_exceeds_the_stock_integer_range() {
    use std::cmp::Ordering;

    let held = u64::MAX;
    let use_per_period = u128::from(held) * u128::from(held);
    let less = Cover::new(held - 1, use_per_period).expect("positive use");
    let more = Cover::new(held, use_per_period).expect("positive use");
    assert_eq!(less.compare(more), Ordering::Less);
    assert_eq!(more.compare(less), Ordering::Greater);
}

#[test]
fn a_workplace_shares_its_own_inputs_and_finished_goods_across_lines() {
    let mut snapshot = circuit();
    let site = &mut snapshot.sites[0];
    let mut second = site.processes[0].clone();
    second.id = "maker-second".to_owned();
    second.inputs.truncate(1);
    second.planned_batches = Some(20);
    site.processes.push(second);
    let lines = stock_cover::stock_cover_lines(&snapshot, "maker");
    // Both lines draw 90 units of steel from the same 60 and plan 60 units of output.
    assert_eq!(
        lines[0],
        "Its supplies last 0.6 periods. It runs out of steel first."
    );
    assert_eq!(lines[1], "It holds 0.1 periods of finished maker-output.");
    assert_eq!(lines.len(), 4, "list this output and its buyers once");
    snapshot.sites[0].processes.reverse();
    assert_eq!(lines, stock_cover::stock_cover_lines(&snapshot, "maker"));
}

#[test]
fn separate_units_of_one_product_keep_separate_inventories() {
    let mut snapshot = circuit();
    let site = &mut snapshot.sites[0];
    let mut boxed = site.processes[0].clone();
    boxed.id = "maker-boxes".to_owned();
    boxed.inputs.truncate(1);
    boxed.inputs[0].unit_id = "box".to_owned();
    boxed.inputs[0].on_hand = Some(200);
    boxed.output_unit_id = "box".to_owned();
    boxed.output_good = "boxes".to_owned();
    let mut inventory = site.inventory[0].clone();
    inventory.unit_id = "box".to_owned();
    inventory.quantity = 30;
    site.inventory.push(inventory);
    site.processes.push(boxed);
    let lines = stock_cover::stock_cover_lines(&snapshot, "maker");
    assert_eq!(
        lines[0],
        "Its supplies last 1.3 periods. It runs out of power first."
    );
    assert!(
        lines
            .iter()
            .any(|line| line == "It holds 1.5 periods of finished boxes."),
        "{lines:?}"
    );
    assert!(
        lines
            .iter()
            .any(|line| line == "It holds 0.5 periods of finished maker-output."),
        "{lines:?}"
    );
    assert_eq!(
        lines.len(),
        5,
        "one shared supply reading and two different products"
    );
}

#[test]
fn a_total_beyond_the_quantity_range_is_never_shown_as_a_small_plan() {
    let mut snapshot = circuit();
    let maker = &mut snapshot.sites[0];
    let process = &mut maker.processes[0];
    process.planned_batches = Some(u64::MAX);
    process.output_per_batch = u64::MAX;
    process.inputs[0].quantity_per_batch = u64::MAX;
    let mut second = process.clone();
    second.id = "second".to_owned();
    maker.processes.push(second);
    assert!(stock_cover::first_supply_to_run_out(maker).is_none());
    assert!(stock_cover::finished_goods_cover(maker, &maker.processes[0]).is_none());
}
