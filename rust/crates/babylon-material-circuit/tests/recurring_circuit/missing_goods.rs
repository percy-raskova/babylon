//! What a workplace loses without a good it buys: all, half or none of its work.
use crate::support;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CircuitAccounting, HistoricalCostBook, InputStop,
    MaterialCatalog, MaterialCircuitState, MaterialCircuitTransition,
};

/// The small world whose second workplace makes 4 batches a period out of 4 units of the first one's good, with
/// what a lack of that good stops, and `stock` units of it on hand. The maker of the good works no hour.
fn world(stops: InputStop, stock: u64) -> (MaterialCatalog, MaterialCircuitState) {
    let (catalog, mut state) = support::opening();
    let mut definition = catalog.into_definition();
    for row in &mut definition.input_coefficients {
        if row.process_id == support::process(2) {
            row.stops = stops;
        }
    }
    let catalog = MaterialCatalog::try_new(definition).expect("the small world admits");
    for row in &mut state.inventory {
        if row.site_id == support::site(2) && row.good_id == support::good(1) {
            row.quantity = stock;
        }
    }
    state
        .labor
        .iter_mut()
        .filter(|row| row.site_id == support::site(1))
        .for_each(|row| row.available = 0);
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the small world pays with money")
    };
    economy
        .member_labor
        .iter_mut()
        .filter(|row| row.member_id.as_bytes() == support::site(1).as_bytes())
        .for_each(|row| row.available_hours = 0);
    let mut stocks = economy.costs.snapshot().stocks;
    for row in &mut stocks {
        if row.good_id == support::good(1) && row.owner == AccountId::Site(support::site(2)) {
            row.amount = support::money(i128::from(stock));
        }
    }
    economy.costs = HistoricalCostBook::open(&economy.book, stocks, vec![], vec![], vec![])
        .expect("the books open on the stock");
    (catalog, state)
}

/// The units of the first good the second workplace made its batches without.
fn gone_without(closed: &MaterialCircuitTransition) -> u64 {
    closed
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::WentWithout(row) => {
                assert_eq!(
                    (row.process_id, row.site_id, row.good_id, row.unit_id),
                    (
                        support::process(2),
                        support::site(2),
                        support::good(1),
                        support::units()
                    )
                );
                Some(row.units)
            }
            _ => None,
        })
        .sum()
}

fn on_hand(state: &MaterialCircuitState) -> u64 {
    state
        .inventory
        .iter()
        .find(|row| row.site_id == support::site(2) && row.good_id == support::good(1))
        .map_or(0, |row| row.quantity)
}

fn planned(state: &MaterialCircuitState) -> u64 {
    state
        .production_commitments
        .iter()
        .find(|row| row.process_id == support::process(2))
        .map_or(0, |row| row.planned_batches)
}

#[test]
fn a_part_of_the_missing_batches_is_made_by_what_the_good_stops() {
    let stops = [InputStop::All, InputStop::Half, InputStop::None];
    // 40 of a hundred covered: half of the missing 60 is lost, so 30.
    assert_eq!(stops.map(|stop| stop.batches(100, 40)), [40, 70, 100]);
    assert_eq!(stops.map(|stop| stop.batches(100, 0)), [0, 50, 100]);
    // An odd one is lost, and a stock past the need adds nothing.
    assert_eq!(stops.map(|stop| stop.batches(5, 2)), [2, 3, 5]);
    assert_eq!(stops.map(|stop| stop.batches(5, 9)), [5, 5, 5]);
}

#[test]
fn a_missing_good_costs_the_plan_all_half_or_none_of_its_batches_once() {
    let mut made = Vec::new();
    for stops in [InputStop::All, InputStop::Half, InputStop::None] {
        let (catalog, state) = world(stops, 4);
        let first = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .expect("the first period closes");
        assert_eq!((support::output(&first, 2), gone_without(&first)), (4, 0));
        assert_eq!(on_hand(&first.state), 0);
        let plan = planned(&first.state);
        let second = babylon_material_circuit::advance_material_circuit(&catalog, &first.state)
            .expect("the second period closes");
        // The plan already counts what is missing, so carrying it out takes nothing off again.
        assert_eq!(support::output(&second, 2), plan);
        assert_eq!(
            gone_without(&second),
            if stops == InputStop::All { 0 } else { plan }
        );
        assert_eq!(on_hand(&second.state), 0);
        made.push(plan);
    }
    // Its buyers ask two batches of it in the second period.
    assert_eq!(made, [0, 1, 2]);
}

#[test]
fn what_is_on_hand_is_used_first_and_the_rest_is_gone_without() {
    // The plan of the first period was made on a full stock; one unit of the four is left.
    let (catalog, state) = world(InputStop::Half, 1);
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the period closes");
    assert_eq!((support::output(&closed, 2), gone_without(&closed)), (4, 3));
    assert_eq!(on_hand(&closed.state), 0);

    let (catalog, state) = world(InputStop::All, 1);
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the period closes");
    assert_eq!((support::output(&closed, 2), gone_without(&closed)), (1, 0));
}

#[test]
fn what_a_good_stops_is_part_of_the_catalogs_identity() {
    let digest = |stops| world(stops, 4).0.catalog_digest();
    assert_eq!(
        digest(InputStop::All),
        support::opening().0.catalog_digest()
    );
    assert_ne!(digest(InputStop::Half), digest(InputStop::All));
    assert_ne!(digest(InputStop::None), digest(InputStop::Half));
}
