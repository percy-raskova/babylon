//! Restocking that moves to a buyer's other makers (PER-370): what a short maker did not sell of a buyer's
//! dealt order is bought of the buyer's other makers that have units left, at their posted price.

use super::restock_support::{self, Buyer, Restock, Supplier};
use super::support;
use babylon_material_circuit::{
    AdjustmentReceipt, AttendancePlan, CircuitAccounting, LaborCapacityRow, MaterialCatalog,
    MaterialCircuitState, MaterialCircuitTransition, MoneyTransferPurpose, OrderId,
    OutboundOrderId, PeriodCloseInputs, SharedCapacitySupply,
};
use std::collections::{BTreeMap, BTreeSet};

/// The posted price of every maker, in dollars.
const PRICE: i128 = 100;
/// The price a short maker's market rises to, in dollars: what the buyer's own product pays for a unit.
const SHORT_PRICE: i128 = 250;

fn supplier(stock: u64) -> Supplier {
    Supplier {
        stock,
        price: support::dollars(PRICE),
    }
}

/// A buyer with this cash, in dollars, and this gap.
fn buyer(cash: i128, wanted: u64) -> Buyer {
    let mut buyer = Buyer::maker(support::dollars(cash), support::dollars(250), wanted);
    buyer.hours = 0;
    buyer
}

/// Two makers with caps of 60 and 40 in every buyer's rows, and these stocks.
fn fixture(moves: bool, stocks: [u64; 2], buyers: Vec<Buyer>) -> Restock {
    let mut fixture = Restock::new(stocks.iter().map(|&s| supplier(s)).collect(), buyers);
    fixture.by_shares = true;
    fixture.moves = moves;
    fixture.caps = vec![60, 40];
    fixture
}

fn close(fixture: &Restock) -> (MaterialCircuitState, MaterialCircuitTransition) {
    let (catalog, state) = fixture.build();
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes");
    (state, closed)
}

/// What each row asked and was admitted, in the order of the receipts.
fn rows(closed: &MaterialCircuitTransition) -> Vec<(u64, u64)> {
    closed
        .procurement
        .iter()
        .map(|row| (row.desired_quantity, row.admitted_quantity))
        .collect()
}

/// The sizing rows of the close: the order, the target as the pass read it and the ask moved to the row.
fn moved_asks(closed: &MaterialCircuitTransition) -> Vec<(OrderId, u64, u64)> {
    closed
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::RestockSizing(sizing) => {
                Some((sizing.order_id, sizing.target_stock, sizing.moved_ask))
            }
            _ => None,
        })
        .collect()
}

/// The money reserved for restocking orders, in dollars.
fn reserved(closed: &MaterialCircuitTransition) -> i128 {
    closed
        .money_transfers
        .iter()
        .filter(|row| {
            matches!(
                row.purpose,
                MoneyTransferPurpose::PurchaseReservation(OutboundOrderId::Delivery(_))
            )
        })
        .map(|row| row.credit.delta.micro_units())
        .sum::<i128>()
        / support::dollars(1).micro_units()
}

fn total(state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the fixture is monetary")
    };
    economy
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units()
}

#[test]
fn what_a_short_maker_did_not_sell_is_bought_of_the_other() {
    // A gap of 100 is dealt 60 and 40. The first maker holds 10: the 50 it did not sell move to the second,
    // past the second row's cap of 40, in the buyer's one order with it.
    let on = fixture(true, [10, 1000], vec![buyer(1_000_000, 100)]);
    let (opening, closed) = close(&on);
    assert_eq!(rows(&closed), vec![(60, 10), (90, 90)]);
    assert_eq!(reserved(&closed), 10 * SHORT_PRICE + 90 * PRICE);
    assert_eq!(closed.procurement.len(), 2, "no row is added");
    assert_eq!(total(&opening), total(&closed.state));
    // Without the switch the second maker sells its row's cap and no more.
    let (_, off) = close(&fixture(false, [10, 1000], vec![buyer(1_000_000, 100)]));
    assert_eq!(rows(&off), vec![(60, 10), (40, 40)]);
    // The second row says what it asked beyond its own part, and no other row says anything.
    let second = &closed.procurement[1];
    assert_eq!(
        moved_asks(&closed),
        vec![(second.order_id, second.target_stock, 50)]
    );
    assert_eq!(moved_asks(&off), vec![]);
}

#[test]
fn a_maker_that_sold_the_buyer_nothing_before_takes_what_moves() {
    // A gap of 60 against caps of 60 and 0: the second row is dealt nothing and bids for nothing. The first
    // maker holds 10, and the 50 left move to the second in a new order with it.
    let mut on = fixture(true, [10, 1000], vec![buyer(1_000_000, 60)]);
    on.caps = vec![60, 0];
    let (_, closed) = close(&on);
    // A row with a cap of 0 has no weight: nothing is asked of it.
    assert_eq!(rows(&closed), vec![(60, 10), (0, 0)]);
    let mut on = fixture(true, [0, 1000], vec![buyer(1_000_000, 100)]);
    on.caps = vec![60, 40];
    let (_, closed) = close(&on);
    assert_eq!(rows(&closed), vec![(60, 0), (100, 100)]);
}

#[test]
fn nothing_moves_where_every_maker_is_short() {
    let (_, on) = close(&fixture(true, [10, 20], vec![buyer(1_000_000, 100)]));
    let (_, off) = close(&fixture(false, [10, 20], vec![buyer(1_000_000, 100)]));
    assert_eq!(rows(&on), vec![(60, 10), (40, 20)]);
    assert_eq!(moved_asks(&on), vec![]);
    assert_eq!(on.procurement, off.procurement);
    assert_eq!(on.money_transfers, off.money_transfers);
    assert_eq!(on.state, off.state);
}

#[test]
fn a_maker_asked_for_more_than_it_has_left_divides_it_by_the_asks() {
    // The first maker holds nothing. The second holds 90: it sells each buyer its row's cap of 40 (the
    // second buyer's part of 20 with 20 of what the first maker did not sell it) and has 10 left, asked for
    // 60 and 10. It sells 8 and 1 more, rounded down, and neither buyer comes first.
    let buyers = vec![buyer(1_000_000, 100), buyer(1_000_000, 50)];
    let (_, closed) = close(&fixture(true, [0, 90], buyers.clone()));
    let mut second: Vec<(u64, u64)> = closed
        .procurement
        .iter()
        .filter(|row| row.supplier_site_id == restock_support::supplier_site(1))
        .map(|row| (row.desired_quantity, row.admitted_quantity))
        .collect();
    second.sort_unstable();
    assert_eq!(second, vec![(50, 41), (100, 48)]);
    // The buyers the other way round are sold the same.
    let turned: Vec<Buyer> = buyers.into_iter().rev().collect();
    let (_, closed) = close(&fixture(true, [0, 90], turned));
    let mut again: Vec<(u64, u64)> = closed
        .procurement
        .iter()
        .filter(|row| row.supplier_site_id == restock_support::supplier_site(1))
        .map(|row| (row.desired_quantity, row.admitted_quantity))
        .collect();
    again.sort_unstable();
    assert_eq!(again, second);
}

#[test]
fn what_moves_is_no_more_than_the_buyer_s_money_pays() {
    // The parts sold cost 10 units at the short market's price and 40 at the posted one; the buyer's cash
    // pays 15 units more of the 50 left, and the row's receipt says it asked what its money paid.
    let cash = 10 * SHORT_PRICE + 55 * PRICE;
    let (opening, closed) = close(&fixture(true, [10, 1000], vec![buyer(cash, 100)]));
    assert_eq!(rows(&closed), vec![(60, 10), (55, 55)]);
    assert_eq!(reserved(&closed), cash);
    assert_eq!(total(&opening), total(&closed.state));
}

#[test]
fn with_the_switch_and_nothing_unmet_the_close_is_the_one_without_it() {
    let (_, on) = close(&fixture(true, [1000, 1000], vec![buyer(1_000_000, 100)]));
    let (_, off) = close(&fixture(false, [1000, 1000], vec![buyer(1_000_000, 100)]));
    assert_eq!(rows(&on), vec![(60, 60), (40, 40)]);
    assert_eq!(on.procurement, off.procurement);
    assert_eq!(on.money_transfers, off.money_transfers);
    assert_eq!(on.state, off.state);
}

#[test]
fn a_row_asks_no_more_than_its_own_target_leaves_it() {
    // The opening adds the targets of two processes that buy a good of one maker, so the rows of a buyer's good
    // may hold different targets. Here the first row's is 100 and the second's 50: a gap of 100 is dealt 60 and
    // 40, the first maker holds nothing, and of the 60 it did not sell the second row takes the 10 it has room for.
    let (catalog, mut state) = fixture(true, [0, 1000], vec![buyer(1_000_000, 100)]).build();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the fixture is monetary")
    };
    let recurring = economy.recurring.as_mut().expect("a recurring economy");
    recurring.replenishment[1].target_stock = 50;
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes");
    assert_eq!(rows(&closed), vec![(60, 0), (50, 50)]);
}

#[test]
fn a_target_that_the_buyer_s_money_keeps_an_ask_under_changes_nothing() {
    // Three makers with caps of 60, 20 and 20, and the first holds nothing. The 60 it did not sell are asked of
    // the others, 30 each, and the buyer's money pays 10 of each. The second row's target has room for 10: its
    // ask fits only once it is cut to the money, so the close is the one without that target.
    let mut fixture = Restock::new(
        [0, 1000, 1000].iter().map(|&s| supplier(s)).collect(),
        vec![buyer(60 * PRICE, 100)],
    );
    fixture.by_shares = true;
    fixture.moves = true;
    fixture.caps = vec![60, 20, 20];
    let (catalog, mut state) = fixture.build();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the fixture is monetary")
    };
    let recurring = economy.recurring.as_mut().expect("a recurring economy");
    recurring.replenishment[1].target_stock = 30;
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes");
    assert_eq!(rows(&closed), vec![(60, 0), (30, 30), (30, 30)]);
}

/// Makers with these stocks, caps and periods of travel, the soonest asked first, and one buyer with a gap of 100.
fn by_periods(makers: &[(u64, u64, u16)], cash: i128) -> Restock {
    let mut fixture = Restock::new(
        makers.iter().map(|&(stock, ..)| supplier(stock)).collect(),
        vec![buyer(cash, 100)],
    );
    fixture.by_shares = true;
    fixture.moves = true;
    fixture.soonest = true;
    fixture.caps = makers.iter().map(|&(_, cap, _)| cap).collect();
    fixture.periods = makers.iter().map(|&(.., periods)| periods).collect();
    fixture
}

#[test]
fn what_a_short_maker_did_not_sell_is_asked_of_the_soonest_maker_first() {
    // The first maker is dealt the whole gap, but for a unit, and holds nothing. The second is two periods away and
    // the third one: the third takes all that moves, and the second is asked nothing more.
    let makers = [(0, 98, 1), (1000, 1, 2), (1000, 1, 1)];
    let (opening, closed) = close(&by_periods(&makers, 1_000_000));
    assert_eq!(rows(&closed), vec![(98, 0), (1, 1), (99, 99)]);
    assert_eq!(total(&opening), total(&closed.state));
    // Without the switch both makers with units left are asked at once.
    let mut at_once = by_periods(&makers, 1_000_000);
    at_once.soonest = false;
    let (_, closed) = close(&at_once);
    assert_eq!(rows(&closed), vec![(98, 0), (50, 50), (50, 50)]);
}

#[test]
fn only_what_the_soonest_makers_did_not_send_is_asked_farther_away() {
    // Of the 98 that the first maker did not sell, the near one has 39 past its own part, and the far one is asked
    // for the 59 left.
    let makers = [(0, 98, 1), (1000, 1, 2), (40, 1, 1)];
    let (_, closed) = close(&by_periods(&makers, 1_000_000));
    assert_eq!(rows(&closed), vec![(98, 0), (60, 60), (99, 40)]);
    // A near maker that sold all it had to the buyer's own part holds nothing back.
    let makers = [(0, 98, 1), (1000, 1, 2), (1, 1, 1)];
    let (_, closed) = close(&by_periods(&makers, 1_000_000));
    assert_eq!(rows(&closed), vec![(98, 0), (99, 99), (1, 1)]);
}

#[test]
fn a_row_that_purchases_nothing_holds_back_no_maker_farther_away() {
    // The third row's way is shut, so it purchases nothing, though its maker is the nearest and holds units.
    let makers = [(0, 99, 1), (1000, 1, 2), (1000, 0, 1)];
    let (_, closed) = close(&by_periods(&makers, 1_000_000));
    assert_eq!(rows(&closed), vec![(99, 0), (100, 100), (0, 0)]);
}

#[test]
fn a_near_maker_s_full_row_passes_the_rest_to_a_farther_one() {
    // The third row's own target is 11, one unit is on its way from the second maker, so it buys 10 in all; the rest
    // of what moves goes to the second.
    let makers = [(0, 98, 1), (1000, 1, 2), (1000, 1, 1)];
    let (catalog, mut state) = by_periods(&makers, 1_000_000).build();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the fixture is monetary")
    };
    let recurring = economy.recurring.as_mut().expect("a recurring economy");
    recurring.replenishment[2].target_stock = 11;
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes");
    assert_eq!(rows(&closed), vec![(98, 0), (90, 90), (10, 10)]);
}

#[test]
fn a_maker_that_no_row_names_is_asked_over_the_buyer_s_way_to_it() {
    // The buyer has a row for the first maker alone, which holds 10, and ways to three more: the second and the
    // third at one period, the fourth at two. The second holds 20 and the third 30: each is asked an equal part of
    // the 90 that moves, and the fourth for the 40 they do not have.
    let makers = [(10, 100, 1), (20, 0, 1), (30, 0, 1), (1000, 0, 2)];
    let mut fixture = by_periods(&makers, 1_000_000);
    fixture.beside = vec![1, 2, 3];
    let (opening, closed) = close(&fixture);
    assert_eq!(rows(&closed), vec![(100, 10), (45, 20), (45, 30), (40, 40)]);
    assert_eq!(total(&opening), total(&closed.state));
    // Nobody's row held a market of the three, and each sold at the price it posts.
    assert!(closed.procurement[1..]
        .iter()
        .all(|row| row.unit_price == support::dollars(PRICE)));
    let target = closed.procurement[0].target_stock;
    let expected: Vec<_> = closed.procurement[1..]
        .iter()
        .map(|row| (row.order_id, target, row.desired_quantity))
        .collect();
    assert_eq!(moved_asks(&closed), expected);
    // A maker with a way and no row gets no receipt in a close that does not ask it.
    let mut enough = by_periods(&[(1000, 100, 1), (1000, 0, 1)], 1_000_000);
    enough.beside = vec![1];
    let (_, closed) = close(&enough);
    assert_eq!(rows(&closed), vec![(100, 100)]);
    // Without the switch the ways beside the rows are not read.
    fixture.soonest = false;
    let (_, closed) = close(&fixture);
    assert_eq!(rows(&closed), vec![(100, 10)]);
}

/// `by_periods` with a second buyer in the first one's place that wants nothing. The first buyer has a supply way to
/// the first maker and to those whose cap is 0, and the second to the others, so a route of the catalog runs from each
/// maker's place to both.
/// Restocking reaches between the places where `reaches` says so.
fn past_the_ways(
    makers: &[(u64, u64, u16)],
    cash: i128,
    reaches: bool,
) -> (MaterialCatalog, MaterialCircuitState) {
    let mut fixture = by_periods(makers, cash);
    fixture.buyers.push(buyer(1_000, 0));
    let (catalog, mut state) = fixture.build();
    let (first, second) = (
        restock_support::buyer_site(0),
        restock_support::buyer_site(1),
    );
    let mut definition = catalog.into_definition();
    let firsts: BTreeSet<_> = (0..makers.len())
        .filter(|&maker| maker == 0 || makers[maker].1 == 0)
        .map(restock_support::supplier_site)
        .collect();
    let own = |buyer, maker| (buyer == first) == firsts.contains(&maker);
    definition
        .supplier_routes
        .retain(|way| own(way.buyer_site_id, way.supplier_site_id));
    let nodes: BTreeMap<_, _> = definition
        .site_logistics_nodes
        .iter()
        .map(|row| (row.site_id, row.node_id))
        .collect();
    for row in &mut definition.site_logistics_nodes {
        if row.site_id == second {
            row.node_id = nodes[&first];
        }
    }
    for stage in &mut definition.route_stages {
        stage.to_node_id = nodes[&first];
    }
    if reaches {
        let places: BTreeSet<_> = definition
            .site_logistics_nodes
            .iter()
            .map(|row| row.node_id)
            .collect();
        definition
            .market_clearing
            .as_mut()
            .expect("the fixture clears its markets")
            .restock_reaches_between = places.into_iter().collect();
    }
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the fixture is monetary")
    };
    economy
        .recurring
        .as_mut()
        .expect("a recurring economy")
        .replenishment
        .retain(|row| own(row.buyer_site_id, row.supplier_site_id));
    let catalog = MaterialCatalog::try_new(definition).expect("the fixture catalog is valid");
    (catalog, state)
}

/// What the first buyer asked of each maker and was admitted, in the makers' order.
fn first_buyer_s(closed: &MaterialCircuitTransition) -> Vec<(u64, u64)> {
    closed
        .procurement
        .iter()
        .filter(|row| row.buyer_site_id == restock_support::buyer_site(0))
        .map(|row| (row.desired_quantity, row.admitted_quantity))
        .collect()
}

#[test]
fn a_buyer_whose_makers_have_sold_out_asks_the_others_a_route_reaches() {
    // Its own maker holds 10 of the 100. Of the makers past its ways the second and the third are one period away and
    // the fourth two. The third has the most left of the near ones and is asked for the 90, then the second for the 60
    // it did not have, then the fourth for the last 40.
    let makers = [(10, 100, 1), (20, 1, 1), (30, 1, 1), (1000, 1, 2)];
    let (catalog, state) = past_the_ways(&makers, 1_000_000, true);
    let advance = babylon_material_circuit::advance_material_circuit;
    let closed = advance(&catalog, &state).expect("the fixture period closes");
    assert_eq!(
        first_buyer_s(&closed),
        vec![(100, 10), (60, 20), (90, 30), (40, 40)]
    );
    assert_eq!(total(&state), total(&closed.state));
    // The orders are sent over the routes and arrive: the near ones first, then the far one.
    let near = advance(&catalog, &closed.state).expect("the second period closes");
    let far = advance(&catalog, &near.state).expect("the third period closes");
    let held = |state: &MaterialCircuitState| {
        state
            .inventory
            .iter()
            .filter(|row| row.site_id == restock_support::buyer_site(0))
            .map(|row| row.quantity)
            .sum::<u64>()
    };
    assert_eq!((held(&near.state), held(&far.state)), (60, 100));
    // Without the places the buyer has its own maker's 10 units and no more.
    let (catalog, state) = past_the_ways(&makers, 1_000_000, false);
    let closed = advance(&catalog, &state).expect("the fixture period closes");
    assert_eq!(first_buyer_s(&closed), vec![(100, 10)]);
}

#[test]
fn a_buyer_goes_past_its_ways_only_once_its_own_makers_have_nothing_left() {
    // Its maker has all it wants.
    let makers = [(1000, 100, 1), (1000, 1, 1)];
    let (catalog, state) = past_the_ways(&makers, 1_000_000, true);
    let advance = babylon_material_circuit::advance_material_circuit;
    let closed = advance(&catalog, &state).expect("the fixture period closes");
    assert_eq!(first_buyer_s(&closed), vec![(100, 100)]);
    // Its maker's short market takes $2,500 of its $3,000 for 10 units, and the rest pays for 5 past it.
    let makers = [(10, 100, 1), (1000, 1, 1)];
    let (catalog, state) = past_the_ways(&makers, 10 * SHORT_PRICE + 5 * PRICE, true);
    let closed = advance(&catalog, &state).expect("the fixture period closes");
    let admitted: Vec<_> = first_buyer_s(&closed).iter().map(|row| row.1).collect();
    assert_eq!(admitted, vec![10, 5]);
}

#[test]
fn a_maker_behind_a_row_that_purchases_nothing_keeps_no_buyer_from_going_past() {
    // The second maker is the buyer's own and holds 1000, but the row to it purchases nothing, as the rows to a region
    // that has left do. The first has 10 of the 100, and the third, past the buyer's ways, is asked for the rest.
    let makers = [(10, 100, 1), (1000, 0, 1), (1000, 1, 2)];
    let (catalog, state) = past_the_ways(&makers, 1_000_000, true);
    let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
        .expect("the fixture period closes");
    assert_eq!(first_buyer_s(&closed), vec![(100, 10), (0, 0), (90, 90)]);
}

#[test]
fn no_buyer_goes_past_its_ways_over_a_route_held_shut() {
    // The second maker's route passes a corridor held at nothing, so the third, a period farther, is asked.
    let makers = [(10, 100, 1), (1000, 1, 1), (1000, 1, 2)];
    let (catalog, mut state) = past_the_ways(&makers, 1_000_000, true);
    // A close with inputs is handed the next period's hours, so nobody at work is written down.
    let buyers = [
        restock_support::buyer_site(0),
        restock_support::buyer_site(1),
    ];
    let hours = |period| {
        buyers.map(|site_id| LaborCapacityRow {
            site_id,
            unit_id: support::hours(),
            period,
            available: 0,
        })
    };
    state.labor = hours(1).to_vec();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the fixture is monetary")
    };
    let recurring = economy.recurring.as_mut().expect("a recurring economy");
    recurring.attendance = buyers
        .map(|site_id| AttendancePlan {
            site_id,
            unit_id: support::hours(),
            period: 1,
            planned_hours: 0,
        })
        .to_vec();
    let way = catalog
        .supplier_routes
        .iter()
        .find(|way| way.supplier_site_id == restock_support::supplier_site(1))
        .expect("the second maker's way");
    let corridor = state
        .route_stage_capacities
        .iter()
        .find(|row| row.route_id == way.route_id)
        .expect("its corridor")
        .corridor_id;
    let limits = [SharedCapacitySupply {
        corridor_id: corridor,
        grams_per_period: 0,
    }];
    let inputs = PeriodCloseInputs {
        limits: &limits,
        ..PeriodCloseInputs::none()
    };
    let closed =
        babylon_material_circuit::close_material_period_with_inputs(&catalog, &state, &inputs)
            .and_then(|closed| closed.finish_with_labor(&catalog, hours(2).to_vec()))
            .expect("the fixture period closes");
    assert_eq!(first_buyer_s(&closed), vec![(100, 10), (90, 90)]);
    assert!(closed
        .procurement
        .iter()
        .all(|row| row.buyer_site_id != restock_support::buyer_site(0)
            || row.supplier_site_id != restock_support::supplier_site(1)));
}
