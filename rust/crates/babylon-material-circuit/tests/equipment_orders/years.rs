//! One more machine is reckoned over a year (D261230-a-machine-is-reckoned-over-a-year): a business buys it only where it
//! would have had work in enough of the last thirteen turns to earn the least return.

use super::support::{self, Rules, World};
use babylon_material_circuit::{
    AdjustmentReceipt, GrowthTerms, MaterialCircuitState, MaterialCircuitTransition, YearOfPlans,
};

/// The batches of a plan that runs both machines of the buyer, and of one that runs three.
const FULL: u64 = 4;
const BUSY: u64 = 6;

/// Two machines, and a plan for this turn that runs three. A big thing where `site_turns` is a number.
fn busy(site_turns: Option<u16>, price: i128, least: u32) -> World {
    let mut world = World::new(1_000);
    world.installed = 2;
    world.replacement_target = 2;
    world.maximum_purchase = 5;
    world.plan = BUSY;
    world.output_price = Some(price);
    world.grant = 100;
    world.site_turns = site_turns;
    world.payout = Some(support::Payout {
        cap: 10_000,
        floor: 0,
    });
    world.rules = Rules {
        without_ceiling: true,
        fund: true,
        saves: true,
        ahead: true,
        growth: Some(GrowthTerms {
            least_yearly_return_bps: least,
            most_let_go_bps: 25,
            most_added_bps: 0,
            usual_use_bps: 8_000,
        }),
        ..Rules::default()
    };
    world
}

/// The state of a world whose last thirteen turns had `turns` busy ones and else ran two machines.
fn after_a_year(world: &World, turns: usize) -> MaterialCircuitState {
    let mut state = world.state();
    let mut batches = [FULL; 13];
    batches[13 - turns..].fill(BUSY);
    // The turn that closes now is the newest of them.
    batches.rotate_right(1);
    state.capacity_reservations.equipment.years = vec![YearOfPlans {
        process_id: support::process(),
        batches,
    }];
    state
}

fn close(world: &World, state: MaterialCircuitState) -> MaterialCircuitTransition {
    babylon_material_circuit::advance_material_circuit(
        &world.catalog(),
        &support::staffed(state, 100),
    )
    .expect("the close")
}

/// The machines it asks for beyond those it replaces.
fn added(closed: &MaterialCircuitTransition) -> u64 {
    closed.investment[0].expansion_requested_units
}

/// The fewest busy turns of the last thirteen after which it buys the third machine.
fn busy_turns_it_takes(site_turns: Option<u16>, price: i128, least: u32) -> Option<usize> {
    let world = busy(site_turns, price, least);
    let bought: Vec<bool> = (1..=13)
        .map(|turns| added(&close(&world, after_a_year(&world, turns))) > 0)
        .collect();
    let first = bought.iter().position(|bought| *bought)?;
    assert!(
        bought[first..].iter().all(|bought| *bought),
        "more work never makes it buy less"
    );
    Some(first + 1)
}

/// What the machine earns a year with work in every turn, in basis points.
fn earns(price: i128) -> u32 {
    let world = busy(None, price, 1);
    let yearly = close(&world, world.state())
        .adjustments
        .iter()
        .find_map(|row| match row {
            AdjustmentReceipt::MoneyUse(row) => Some(row.machine_yearly_bps),
            _ => None,
        })
        .expect("the rule judged it");
    u32::try_from(yearly).expect("it earns")
}

#[test]
fn a_machine_for_the_busiest_turn_is_bought_only_where_it_earns_enough_over_the_year() {
    let earns = earns(3);
    // Before, one busy turn was enough.
    let world = busy(None, 3, earns / 2);
    assert_eq!(added(&close(&world, world.state())), 1);
    // A machine that must earn all it can needs work in every turn, and one that must earn half in more than half: it
    // wears in the others.
    assert_eq!(busy_turns_it_takes(Some(0), 3, earns), Some(13));
    let half = busy_turns_it_takes(Some(0), 3, earns / 2).expect("a year of work is enough");
    assert!((7..13).contains(&half), "{half}");
    assert_eq!(busy_turns_it_takes(Some(0), 3, earns + 1), None);
}

#[test]
fn a_dearer_product_makes_a_busy_turn_worth_a_machine() {
    let least = earns(3) / 2;
    let turns = |price| busy_turns_it_takes(Some(0), price, least).expect("it pays");
    assert!(turns(4) < turns(3));
    assert!(turns(12) < turns(4));
}

#[test]
fn a_machine_that_waits_for_a_site_needs_more_work() {
    let least = earns(3) / 2;
    let turns = |site| busy_turns_it_takes(Some(site), 3, least);
    assert!(turns(30) > turns(0));
    // With as many turns on the site as it lasts, and more, half of what it earns is not left.
    assert_eq!(turns(160), None);
}

#[test]
fn the_turns_before_the_game_count_as_the_opening_plan() {
    let least = earns(3) / 2;
    let world = busy(Some(0), 3, least);
    let closed = close(&world, world.state());
    assert_eq!(
        added(&closed),
        1,
        "the opening plan ran three machines all year"
    );
    assert_eq!(
        closed.state.capacity_reservations.equipment.years,
        [YearOfPlans {
            process_id: support::process(),
            batches: [BUSY; 13]
        }]
    );
}

#[test]
fn what_wears_out_is_replaced_whatever_the_year_was() {
    let least = earns(3) / 2;
    let mut world = busy(Some(0), 3, least);
    world.installed = 1;
    world.plan = FULL;
    let mut state = after_a_year(&world, 1);
    // A year in which one machine was enough.
    state.capacity_reservations.equipment.years[0].batches = [2; 13];
    let closed = close(&world, state);
    assert_eq!(
        (
            closed.investment[0].replacement_requested_units,
            added(&closed)
        ),
        (1, 0)
    );
}

#[test]
fn the_years_are_kept_with_the_state_and_come_back() {
    let world = busy(Some(4), 3, 500);
    let catalog = world.catalog();
    let state = close(&world, after_a_year(&world, 2)).state;
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &state)
        .expect("it writes");
    assert_eq!(
        babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
            .expect("it reads"),
        state
    );
    assert_eq!(bytes[bytes.len() - 8..], BUSY.to_be_bytes());
    assert!(babylon_material_circuit::decode_material_circuit_state(
        &catalog,
        &bytes[..bytes.len() - 1]
    )
    .is_err());
    // A year of a process whose machines are not reckoned so, or one written twice, is refused.
    let mut other = state.clone();
    other.capacity_reservations.equipment.rooms.clear();
    other.capacity_reservations.equipment.pending.clear();
    assert!(babylon_material_circuit::encode_material_circuit_state(
        &busy(None, 3, 500).catalog(),
        &other
    )
    .is_err());
    let mut twice = state;
    let years = &mut twice.capacity_reservations.equipment.years;
    years.push(years[0]);
    assert!(babylon_material_circuit::encode_material_circuit_state(&catalog, &twice).is_err());
}
