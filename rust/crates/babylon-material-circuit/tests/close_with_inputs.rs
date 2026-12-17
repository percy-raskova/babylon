//! The close that takes support, company portfolios and the stop rule's memory together (PER-371).
//!
//! The fixture is the doubled world at the restart's figures: with the first five adjustment rules its
//! catalog asks for the stop rule, with none it asks for no rule.

use babylon_circuit_worlds::doubled::{self, Figures};
use babylon_circuit_worlds::{ShockBook, World};
use babylon_material_circuit::{
    self as engine, AdjustmentRule, ClosedMaterialPeriod, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, PeriodCloseInputs, WorkplaceStanding,
};

/// The doubled world's catalog and opening under `rules`.
fn opened(rules: &[AdjustmentRule]) -> (World, MaterialCatalog, MaterialCircuitState) {
    let mut world = World::scene();
    world.rules = rules.to_vec();
    let figures: Figures = ShockBook::default().figures(1);
    let catalog = doubled::catalog_of(&world, &figures, &world.rules).expect("the catalog");
    let state = doubled::opening_state_of(&world).expect("the opening");
    (world, catalog, state)
}

fn stop_rules() -> Vec<AdjustmentRule> {
    let rules = World::switches_at(World::scene().scale)[..5].to_vec();
    assert!(rules.contains(&AdjustmentRule::StopWithoutPay));
    rules
}

#[test]
fn the_entry_refuses_the_stop_rule_only_when_it_is_given_no_memory() {
    let (_world, catalog, state) = opened(&stop_rules());
    let refused = Some(MaterialCircuitError::MarketClearingInvariant);
    assert_eq!(
        engine::close_material_period_with_portfolios(&catalog, &state, &[], &[], &[], None, &[])
            .err(),
        refused,
        "the portfolio entry has no memory to give and still refuses"
    );
    assert_eq!(
        engine::close_material_period_with_inputs(&catalog, &state, &PeriodCloseInputs::none())
            .err(),
        refused
    );
    let standing = WorkplaceStanding::opening();
    let inputs = PeriodCloseInputs {
        standing: Some(&standing),
        ..PeriodCloseInputs::none()
    };
    assert!(engine::close_material_period_with_inputs(&catalog, &state, &inputs).is_ok());
}

#[test]
fn the_entry_with_a_memory_and_no_other_input_is_the_standing_entry() {
    let (world, catalog, state) = opened(&stop_rules());
    let standing = WorkplaceStanding::opening();
    let inputs = PeriodCloseInputs {
        standing: Some(&standing),
        ..PeriodCloseInputs::none()
    };
    let new = engine::close_material_period_with_inputs(&catalog, &state, &inputs)
        .expect("the entry closes");
    let old = engine::close_material_period_with_standing(&catalog, &state, &standing)
        .expect("the standing entry closes");
    assert_eq!(format!("{new:?}"), format!("{old:?}"));
    let staffing = doubled::staffing_of(&world).expect("staffing").1;
    let pools = doubled::pool_members_of(&world).expect("members");
    let finish = |closed: ClosedMaterialPeriod| {
        let placed = closed
            .staff_in_places(&catalog, &staffing, &pools, &doubled::places())
            .expect("staffing in places");
        let transition = closed
            .finish_with_place_staffing(&catalog, &placed)
            .expect("the finish");
        (placed, transition)
    };
    let (new_placed, new_transition) = finish(new);
    let (old_placed, old_transition) = finish(old);
    assert_eq!(new_placed, old_placed);
    assert_eq!(new_transition, old_transition);
    assert_eq!(
        new_placed.record_receipts().len(),
        new_placed.member_receipts.len(),
        "one receipt of the record for each member"
    );
}

#[test]
fn the_entry_with_no_input_is_the_plain_close() {
    let (_world, catalog, state) = opened(&[]);
    let new =
        engine::close_material_period_with_inputs(&catalog, &state, &PeriodCloseInputs::none())
            .expect("the entry closes");
    let old = engine::close_material_period(&catalog, &state).expect("the plain close");
    assert_eq!(format!("{new:?}"), format!("{old:?}"));
    let portfolios =
        engine::close_material_period_with_portfolios(&catalog, &state, &[], &[], &[], None, &[])
            .expect("the portfolio entry closes");
    assert_eq!(format!("{new:?}"), format!("{portfolios:?}"));
}
