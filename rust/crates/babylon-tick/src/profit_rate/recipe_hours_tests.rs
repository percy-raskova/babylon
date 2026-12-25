//! λ from hand-built recipes, and the opening book of the doubled world valued at its recipes.

use super::{Installed, Recipe, RecipeHours, RecipeHoursError, Upkeep};
use babylon_circuit_worlds::{doubled, ids, Good, World};
use babylon_material_circuit::{GoodId, MaterialCatalog, ProcessId, TradeTerms, UnitId};
use babylon_recorded_labor::{self as labor, Carry, MICROS_PER_HOUR};
use std::collections::BTreeSet;

fn good(byte: u8) -> (GoodId, UnitId) {
    (GoodId::from_bytes([byte; 32]), UnitId::from_bytes([9; 32]))
}

fn recipe(process: u8, output: u8, output_per_batch: u64, hours: u64) -> Recipe {
    Recipe {
        process: ProcessId::from_bytes([process; 32]),
        output: good(output),
        output_per_batch,
        weight: 1,
        hours_micro: u128::from(hours) * MICROS_PER_HOUR,
        inputs: Vec::new(),
        installed: None,
        upkeep: None,
    }
}

const POWER: u8 = 1;
const FOOD: u8 = 2;
const MACHINE: u8 = 3;
const PART: u8 = 4;

#[test]
fn a_good_takes_its_hours_and_the_hours_of_its_inputs() {
    // Power: 2 hours make 4 units, half an hour each. Food: 10 hours and 10 power make 5 units.
    let power = recipe(1, POWER, 4, 2);
    let mut food = recipe(2, FOOD, 5, 10);
    food.inputs.push((good(POWER), 10));
    let solved = RecipeHours::solve(&[power, food]).expect("the recipes make more than they use");
    assert_eq!(solved.good(good(POWER)), Some(500_000));
    assert_eq!(solved.good(good(FOOD)), Some(3_000_000));
    assert_eq!(solved.good(good(MACHINE)), None, "no process makes it");
}

#[test]
fn makers_of_one_good_are_weighted_by_their_installed_capacity() {
    let mut slow = recipe(1, POWER, 1, 4);
    slow.weight = 1;
    let mut fast = recipe(2, POWER, 1, 2);
    fast.weight = 3;
    let solved = RecipeHours::solve(&[slow, fast]).expect("solves");
    // (4 + 3 * 2) / 4 hours.
    assert_eq!(solved.good(good(POWER)), Some(2_500_000));
    let mut idle_a = recipe(1, POWER, 1, 4);
    idle_a.weight = 0;
    let mut idle_b = recipe(2, POWER, 1, 2);
    idle_b.weight = 0;
    let solved = RecipeHours::solve(&[idle_a, idle_b]).expect("solves");
    assert_eq!(
        solved.good(good(POWER)),
        Some(3_000_000),
        "with no capacity installed, a plain average"
    );
}

#[test]
fn equipment_and_maintenance_are_worn_one_service_batch_a_batch() {
    let machine = recipe(1, MACHINE, 1, 100);
    let part = recipe(2, PART, 1, 2);
    let mut power = recipe(3, POWER, 1, 1);
    power.installed = Some(Installed {
        per_unit: vec![(good(MACHINE), 1), (good(PART), 5)],
        hours_micro: 10 * MICROS_PER_HOUR,
        service_batches_per_unit: 120,
    });
    power.upkeep = Some(Upkeep {
        spare: good(PART),
        spare_units: 1,
        hours_micro: 3 * MICROS_PER_HOUR,
        batches_per_job: 10,
    });
    let process = power.process;
    let solved = RecipeHours::solve(&[machine, part, power]).expect("solves");
    // A unit of equipment: 100 + 5 * 2 = 110 hours, installed in 10 more: 120 hours over 120 batches.
    assert_eq!(solved.equipment_unit(process), 110 * MICROS_PER_HOUR);
    assert_eq!(solved.equipment_batch(process), MICROS_PER_HOUR);
    // A job: one part of 2 hours and 3 hours of work, for 10 batches.
    assert_eq!(solved.upkeep_batch(process), 500_000);
    assert_eq!(solved.good(good(POWER)), Some(2_500_000));
}

#[test]
fn recipes_that_use_more_than_they_make_refuse() {
    let mut seed = recipe(1, POWER, 1, 1);
    seed.inputs.push((good(POWER), 2));
    let refused = RecipeHours::solve(&[seed]).expect_err("diverges");
    assert!(
        matches!(
            refused,
            RecipeHoursError::Arithmetic | RecipeHoursError::NotConverged { .. }
        ),
        "{refused:?}"
    );
    let empty = recipe(1, POWER, 0, 1);
    assert_eq!(
        RecipeHours::solve(&[empty]),
        Err(RecipeHoursError::ZeroDivisor(ProcessId::from_bytes(
            [1; 32]
        )))
    );
}

#[test]
fn a_self_using_recipe_that_makes_more_than_it_uses_converges() {
    // Half a unit back in every unit: λ = 1 + λ / 2, so 2 hours, reached from below in whole micro-hours.
    let mut seed = recipe(1, POWER, 2, 2);
    seed.inputs.push((good(POWER), 1));
    let solved = RecipeHours::solve(&[seed]).expect("converges");
    let lambda = solved.good(good(POWER)).expect("made");
    assert!(
        (1_999_990..=2_000_000).contains(&lambda),
        "the floor fixed point sits just under 2 hours: {lambda}"
    );
    assert!(solved.rounds() > 1);
}

#[test]
fn the_doubled_world_opening_is_valued_at_its_recipes() {
    let figures = World::scene().opening_figures();
    let catalog = doubled::catalog(&figures).expect("the scene's catalog");
    let state = doubled::opening_state().expect("the scene's opening");
    let solved = RecipeHours::of_catalog(&catalog, &state).expect("the scene's recipes solve");
    let key = |g: Good| (g.good_id(), ids::goods_unit());
    let power = solved.good(key(Good::Power)).expect("power is made");
    let food = solved.good(key(Good::Food)).expect("food is made");
    let care = solved.good(key(Good::Care)).expect("care is made");
    assert!(power > 0);
    assert!(food > MICROS_PER_HOUR, "food takes its hours and its power");
    assert_eq!(
        care,
        MICROS_PER_HOUR + power,
        "care: one hour and one power"
    );
    let (book, unvalued) = solved
        .opening_book(&catalog, &state)
        .expect("the opening is valued");
    let recorded = labor::opening_book(&catalog, &state, Carry::Hours).expect("the ledger opens");
    assert!(
        book.keys().eq(recorded.keys()),
        "the estimate holds every position the ledger does, and no other"
    );
    for (node, position) in &book {
        assert_eq!(position.quantity, recorded[node].quantity);
        assert!(
            position.basis.unknown_opening,
            "still marked as opening stock"
        );
    }
    assert_eq!(unvalued.positions, 0, "every good of the scene is made");
}

#[test]
fn a_workplace_that_stores_half_its_hours_makes_goods_of_half_the_hours() {
    let figures = World::scene().opening_figures();
    let whole = doubled::catalog(&figures).expect("the scene's catalog");
    let state = doubled::opening_state().expect("the scene's opening");
    let key = (Good::Power.good_id(), ids::goods_unit());
    let mut definition = whole.clone().into_definition();
    let sites: BTreeSet<_> = whole
        .process_outputs
        .iter()
        .filter(|row| (row.good_id, row.unit_id) == key)
        .map(|row| row.site_id)
        .collect();
    definition.trades = vec![TradeTerms {
        making_bps: Some(5_000),
        sells_a_service: false,
        pay: vec![],
        sites: sites.into_iter().collect(),
    }];
    let half = MaterialCatalog::try_new(definition).expect("the shares are admitted");
    assert_ne!(whole.catalog_digest(), half.catalog_digest());
    let hours = |catalog, good: Good| {
        RecipeHours::of_catalog(catalog, &state)
            .expect("the recipes solve")
            .good((good.good_id(), ids::goods_unit()))
            .expect("made")
    };
    let power = hours(&whole, Good::Power);
    assert_eq!(hours(&half, Good::Power), power / 2);
    assert_eq!(
        hours(&half, Good::Care),
        MICROS_PER_HOUR + power / 2,
        "care keeps its own hour and takes less in its power"
    );
}
