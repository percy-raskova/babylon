//! Inputs follow the labour employed (PER-379, part 4): under the flag of the market policy a maker's restocking
//! rows are sized at each restocking to the hours its people attended. A world that does not ask restocks to the
//! figures the opening wrote.

use super::restock_support::{Buyer, Restock, Supplier};
use super::support;
use babylon_material_circuit::MaterialCircuitTransition;

/// A maker whose rows were written for forty batches a period (a batch takes one hour and one unit of the
/// input) and whose people attend `hours`, at suppliers with the caps given.
fn written_for_forty(hours: u64, caps: &[u64], follow_labour: bool) -> MaterialCircuitTransition {
    let mut buyer = Buyer::maker(support::dollars(1_000_000), support::dollars(250), 80);
    buyer.hours = hours;
    let suppliers = caps
        .iter()
        .map(|_| Supplier {
            stock: 1_000,
            price: support::dollars(100),
        })
        .collect();
    let mut fixture = Restock::new(suppliers, vec![buyer]);
    fixture.caps = caps.to_vec();
    fixture.follow_labour = follow_labour;
    let (catalog, state) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes")
}

/// The target and the units wanted of each row, in the order of the suppliers.
fn rows(closed: &MaterialCircuitTransition) -> Vec<(u64, u64)> {
    closed
        .procurement
        .iter()
        .map(|row| (row.target_stock, row.desired_quantity))
        .collect()
}

#[test]
fn without_the_flag_the_rows_are_the_openings() {
    assert_eq!(rows(&written_for_forty(10, &[40], false)), [(80, 40)]);
}

#[test]
fn fewer_hours_than_the_opening_ask_for_less() {
    // Ten hours are ten batches: a quarter of the opening's forty, so a target of 20 and at most 10.
    assert_eq!(rows(&written_for_forty(10, &[40], true)), [(20, 10)]);
}

#[test]
fn more_hours_than_the_opening_ask_for_more() {
    // A hundred hours are two and a half times the opening's forty: a target of 200 and at most 100.
    assert_eq!(rows(&written_for_forty(100, &[40], true)), [(200, 100)]);
}

#[test]
fn a_workplace_with_nobody_asks_for_one_batch() {
    // The buffer of two periods of one batch: a target of 2 and at most 1.
    assert_eq!(rows(&written_for_forty(0, &[40], true)), [(2, 1)]);
}

#[test]
fn the_makers_keep_their_shares() {
    // Caps of 30 and 10 are the opening's forty; twenty hours halve each.
    let closed = written_for_forty(20, &[30, 10], true);
    assert_eq!(
        closed
            .procurement
            .iter()
            .map(|row| row.target_stock)
            .collect::<Vec<_>>(),
        [40, 40]
    );
}
