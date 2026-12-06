//! Inputs follow the labour employed (PER-379, part 4): under the flag of the market policy a maker's restocking
//! rows are sized at each restocking to the labour its standing plan asks: the batches of the plan, as many as
//! its cash pays for in wages and inputs. A world that does not ask restocks to the figures the opening wrote.

use super::restock_support::{Buyer, Restock, Supplier};
use super::support;
use babylon_material_circuit::{AdjustmentReceipt, MaterialCircuitTransition};

/// A maker whose rows were written for forty batches a period (a batch takes one hour at $5 and one unit of the
/// input at $100) and whose standing plan is of `plan` batches, with `cash` dollars, at suppliers with the caps
/// given.
fn written_for_forty(
    plan: u64,
    cash: i128,
    caps: &[u64],
    follow_labour: bool,
) -> MaterialCircuitTransition {
    let mut buyer = Buyer::maker(support::dollars(cash), support::dollars(250), 80);
    buyer.plan = plan;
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

/// The sizing rows of the close: the target and the most a purchase buys as the pass read them, and the ask
/// moved to the row, with whether the row names the receipt at the same place.
fn sizings(closed: &MaterialCircuitTransition) -> Vec<(u64, u64, u64)> {
    let rows: Vec<_> = closed
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::RestockSizing(sizing) => Some(*sizing),
            _ => None,
        })
        .collect();
    for sizing in &rows {
        assert!(closed
            .procurement
            .iter()
            .any(|row| row.order_id == sizing.order_id && row.period == sizing.period));
    }
    rows.iter()
        .map(|row| (row.target_stock, row.maximum_purchase, row.moved_ask))
        .collect()
}

#[test]
fn without_the_flag_the_rows_are_the_openings() {
    let closed = written_for_forty(10, 1_000_000, &[40], false);
    assert_eq!(rows(&closed), [(80, 40)]);
    assert_eq!(sizings(&closed), []);
}

#[test]
fn a_row_sized_to_other_figures_than_the_stored_ones_says_so() {
    // Ten batches are a quarter of the opening's forty: the pass read a target of 20 and at most 10.
    let closed = written_for_forty(10, 1_000_000, &[40], true);
    assert_eq!(sizings(&closed), [(20, 10, 0)]);
    // A plan of the opening's forty batches sizes the row to its stored figures: nothing is said.
    let closed = written_for_forty(40, 1_000_000, &[40], true);
    assert_eq!(rows(&closed), [(80, 40)]);
    assert_eq!(sizings(&closed), []);
}

#[test]
fn a_plan_under_the_opening_asks_for_less() {
    // Ten batches are a quarter of the opening's forty, so a target of 20 and at most 10.
    assert_eq!(
        rows(&written_for_forty(10, 1_000_000, &[40], true)),
        [(20, 10)]
    );
}

#[test]
fn a_plan_over_the_opening_asks_for_more() {
    // A hundred batches are two and a half times the opening's forty: a target of 200 and at most 100.
    assert_eq!(
        rows(&written_for_forty(100, 1_000_000, &[40], true)),
        [(200, 100)]
    );
}

#[test]
fn the_plan_is_followed_as_far_as_the_cash_pays_wages_and_inputs() {
    // A batch costs $105. The period's ten hours have taken $50 of $2,150 when the business restocks, and
    // $2,100 pay for twenty of the plan's hundred: a target of 40.
    let closed = written_for_forty(100, 2_150, &[40], true);
    assert_eq!(closed.procurement[0].target_stock, 40);
}

#[test]
fn a_workplace_with_no_plan_asks_for_one_batch() {
    // The buffer of two periods of one batch: a target of 2 and at most 1.
    assert_eq!(
        rows(&written_for_forty(0, 1_000_000, &[40], true)),
        [(2, 1)]
    );
}

#[test]
fn the_makers_keep_their_shares() {
    // Caps of 30 and 10 are the opening's forty; twenty batches halve each.
    let closed = written_for_forty(20, 1_000_000, &[30, 10], true);
    assert_eq!(
        closed
            .procurement
            .iter()
            .map(|row| row.target_stock)
            .collect::<Vec<_>>(),
        [40, 40]
    );
}
