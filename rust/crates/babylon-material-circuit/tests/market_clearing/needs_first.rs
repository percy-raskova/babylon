//! What a buyer needs for its next period comes before anyone's shelves (ADR392 B16).

use super::restock_support::{self, Buyer, Restock, Supplier};
use super::support;
use babylon_material_circuit::{MaterialCircuitTransition, SiteId};

/// The posted price of every maker, in dollars.
const PRICE: i128 = 100;

/// Makers with these stocks, each selling a buyer 20 units a period at most, and two buyers that aim for `wanted`
/// units and hold `held`, with the same money.
fn fixture(stocks: &[u64], wanted: u64, held: [u64; 2]) -> Restock {
    let buyer = || {
        let mut buyer = Buyer::maker(support::dollars(1_000_000), support::dollars(250), wanted);
        buyer.hours = 0;
        buyer
    };
    let supplier = |&stock: &u64| Supplier {
        stock,
        price: support::dollars(PRICE),
    };
    let mut fixture = Restock::new(
        stocks.iter().map(supplier).collect(),
        vec![buyer(), buyer()],
    );
    fixture.by_shares = true;
    fixture.moves = true;
    fixture.caps = vec![20; stocks.len()];
    fixture.held = held.to_vec();
    fixture
}

/// Close the period with the switch at `needs_first`.
fn close(mut fixture: Restock, needs_first: bool) -> MaterialCircuitTransition {
    fixture.needs_first = needs_first;
    let (catalog, state) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes")
}

/// What a buyer bought in all.
fn bought(closed: &MaterialCircuitTransition, buyer: SiteId) -> u64 {
    closed
        .procurement
        .iter()
        .filter(|row| row.buyer_site_id == buyer)
        .map(|row| row.admitted_quantity)
        .sum()
}

#[test]
fn a_buyer_with_nothing_is_served_before_the_shelves_of_one_with_stock() {
    // One maker with 20 units. The first buyer holds two periods' worth and wants 15 more for its shelves; the
    // second holds nothing and needs 20 to work.
    let fixture = fixture(&[20], 60, [45, 0]);
    let (stocked, empty) = (
        restock_support::buyer_site(0),
        restock_support::buyer_site(1),
    );
    let by_money = close(fixture.clone(), false);
    assert!(bought(&by_money, stocked) > 0, "the shelves took a part");
    assert!(bought(&by_money, empty) < 20);
    let closed = close(fixture, true);
    assert_eq!((bought(&closed, stocked), bought(&closed, empty)), (0, 20));
    // Its need alone met no rival, so it paid the posted price.
    let paid = closed
        .procurement
        .iter()
        .find(|row| row.buyer_site_id == empty)
        .expect("it bought");
    assert_eq!(paid.unit_price, support::dollars(PRICE));
}

#[test]
fn a_maker_holds_back_what_another_makers_buyers_need() {
    // The first maker has nothing. The second has 40: enough for the empty buyer's own 20 and for the 20 it was
    // to have from the first, and none over for the other's shelves.
    let fixture = fixture(&[0, 40], 80, [45, 0]);
    let (stocked, empty) = (
        restock_support::buyer_site(0),
        restock_support::buyer_site(1),
    );
    let by_money = close(fixture.clone(), false);
    assert!(bought(&by_money, stocked) > 0);
    assert!(bought(&by_money, empty) < 40);
    let closed = close(fixture, true);
    assert_eq!((bought(&closed, stocked), bought(&closed, empty)), (0, 40));
}

#[test]
fn shelves_are_filled_from_what_is_left() {
    // With 35 units there is enough for both: the switch changes nobody's quantity and nobody's price.
    let fixture = fixture(&[35], 60, [45, 0]);
    let (off, on) = (close(fixture.clone(), false), close(fixture, true));
    assert_eq!(off.procurement, on.procurement);
    assert_eq!(bought(&on, restock_support::buyer_site(0)), 15);
}
