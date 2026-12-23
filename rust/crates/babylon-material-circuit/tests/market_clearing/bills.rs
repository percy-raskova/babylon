//! Bills between businesses (PER-393): a maker sells to a business buyer on terms out of its cash above its payroll
//! floor, and the bill falls due at the next open, before wages.

use super::restock_support::{self, Buyer, Restock, Supplier, WAGE};
use super::support;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::HistoricalCostBook;
use babylon_material_circuit::MonetaryCircuit;
use babylon_material_circuit::SiteId;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, Bill, BillEvent, CashTransferPurpose, CircuitAccounting,
    MaterialCircuitState, MaterialCircuitTransition, MoneyTransferPurpose,
};

const MILLION: i128 = 1_000_000;

fn fixture(bills: bool, buyer_cash: i128) -> Restock {
    let mut fixture = Restock::new(
        vec![Supplier {
            stock: 100,
            price: support::dollars(100),
        }],
        vec![Buyer::maker(
            support::dollars(buyer_cash),
            support::dollars(250),
            10,
        )],
    );
    fixture.bills = bills;
    fixture.supplier_cash = support::dollars(1_000);
    fixture
}

fn economy(state: &MaterialCircuitState) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the fixture is monetary")
    };
    economy
}

fn economy_mut(state: &mut MaterialCircuitState) -> &mut MonetaryCircuit {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the fixture is monetary")
    };
    economy
}

fn cash(state: &MaterialCircuitState, site: SiteId) -> i128 {
    economy(state)
        .book
        .cash(AccountId::Site(site))
        .expect("the account exists")
        .micro_units()
}

fn total(state: &MaterialCircuitState) -> Currency {
    economy(state)
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
}

fn close(fixture: &Restock, opening: &MaterialCircuitState) -> MaterialCircuitTransition {
    let (catalog, _) = fixture.build();
    babylon_material_circuit::advance_material_circuit(&catalog, opening)
        .expect("the fixture period closes")
}

fn bills(closed: &MaterialCircuitTransition) -> Vec<(BillEvent, i128)> {
    closed
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::Bill(r) => Some((r.event, r.amount.micro_units())),
            _ => None,
        })
        .collect()
}

fn moved(closed: &MaterialCircuitTransition, purpose: CashTransferPurpose) -> i128 {
    closed
        .money_transfers
        .iter()
        .filter(|row| row.purpose == MoneyTransferPurpose::Cash(purpose))
        .map(|row| row.credit.delta.micro_units())
        .sum()
}

fn admitted(closed: &MaterialCircuitTransition) -> u64 {
    closed
        .procurement
        .iter()
        .map(|row| row.admitted_quantity)
        .sum()
}

#[test]
fn off_a_buyer_short_of_cash_buys_what_its_cash_pays() {
    // $250 less ten hours' wages leaves $200: two units at $100.
    let fixture = fixture(false, 250);
    let (_, opening) = fixture.build();
    let closed = close(&fixture, &opening);
    assert_eq!(admitted(&closed), 2);
    assert_eq!(bills(&closed).len(), 0);
    assert_eq!(economy(&closed.state).financial.bills.len(), 0);
}

#[test]
fn on_its_maker_sells_it_the_rest_on_a_bill_out_of_the_maker_s_cash() {
    let fixture = fixture(true, 250);
    let (_, opening) = fixture.build();
    let closed = close(&fixture, &opening);
    // Ten units at $100: $200 of its own and $800 on terms, within the maker's $1,000.
    assert_eq!(admitted(&closed), 10);
    let drawn = 800 * MILLION;
    assert_eq!(bills(&closed), vec![(BillEvent::Drawn, drawn)]);
    assert_eq!(moved(&closed, CashTransferPurpose::TradeCredit), drawn);
    assert_eq!(
        economy(&closed.state).financial.bills,
        vec![Bill {
            creditor: restock_support::supplier_site(0),
            debtor: restock_support::buyer_site(0),
            due: Currency::from_micro_units(drawn),
            overdue: Currency::from_micro_units(0),
        }]
    );
    // The maker's cash fell by the credit; the goods are still on their way.
    assert_eq!(
        cash(&closed.state, restock_support::supplier_site(0)),
        200 * MILLION
    );
    assert_eq!(total(&opening), total(&closed.state));
}

#[test]
fn a_maker_extends_only_its_cash_above_its_payroll_floor() {
    let mut fixture = fixture(true, 250);
    fixture.supplier_cash = support::dollars(300);
    let (_, opening) = fixture.build();
    let closed = close(&fixture, &opening);
    // $200 of its own and the maker's $300: five units.
    assert_eq!(admitted(&closed), 5);
    assert_eq!(bills(&closed), vec![(BillEvent::Drawn, 300 * MILLION)]);
    assert_eq!(cash(&closed.state, restock_support::supplier_site(0)), 0);
}

#[test]
fn the_state_with_bills_round_trips_its_bytes() {
    let fixture = fixture(true, 250);
    let (catalog, opening) = fixture.build();
    let closed = close(&fixture, &opening);
    let bytes = babylon_material_circuit::encode_material_circuit_state(&catalog, &closed.state)
        .expect("it encodes");
    let version = u16::from_be_bytes(
        bytes[babylon_material_circuit::MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES.len() + 1..][..2]
            .try_into()
            .expect("two bytes"),
    );
    assert_eq!(
        version,
        babylon_material_circuit::MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION
    );
    let decoded = babylon_material_circuit::decode_material_circuit_state(&catalog, &bytes)
        .expect("it decodes");
    assert_eq!(decoded, closed.state);
}

/// The opening of a fixture with these bills, each its maker's asset and its buyer's debt in their retained
/// earnings.
fn with_bills(fixture: &Restock, mut rows: Vec<Bill>) -> MaterialCircuitState {
    let (_, mut opening) = fixture.build();
    let economy = economy_mut(&mut opening);
    let mut costs = economy.costs.snapshot();
    for bill in &rows {
        let owed = bill.due.micro_units() + bill.overdue.micro_units();
        for (site, value) in [(bill.creditor, owed), (bill.debtor, -owed)] {
            let row = costs
                .accounts
                .iter_mut()
                .find(|row| row.account == AccountId::Site(site))
                .expect("the site has a capital account");
            row.retained_earnings =
                Currency::from_micro_units(row.retained_earnings.micro_units() + value);
        }
    }
    economy.costs = HistoricalCostBook::from_snapshot(costs).expect("the book opens");
    rows.sort_by_key(|b| (b.creditor, b.debtor));
    economy.financial.bills = rows;
    opening
}

fn bill(
    creditor: babylon_material_circuit::SiteId,
    debtor: babylon_material_circuit::SiteId,
    due: i128,
) -> Bill {
    Bill {
        creditor,
        debtor,
        due: support::dollars(due),
        overdue: Currency::from_micro_units(0),
    }
}

/// The opening of a fixture whose buyer owes its maker `due` dollars.
fn owing(fixture: &Restock, due: i128) -> MaterialCircuitState {
    with_bills(
        fixture,
        vec![bill(
            restock_support::supplier_site(0),
            restock_support::buyer_site(0),
            due,
        )],
    )
}

#[test]
fn a_bill_due_is_paid_at_the_open_before_wages() {
    let fixture = fixture(true, 1_000);
    let opening = owing(&fixture, 300);
    let closed = close(&fixture, &opening);
    let events = bills(&closed);
    assert_eq!(events[0], (BillEvent::Paid, 300 * MILLION));
    assert_eq!(
        moved(&closed, CashTransferPurpose::TradeCreditPayment),
        300 * MILLION
    );
    // $1,000 less the bill less ten hours' wages leaves $650 of its own: six units, the rest on terms.
    let own = 1_000 * MILLION - 300 * MILLION - 10 * WAGE * MILLION;
    assert_eq!(admitted(&closed), 10);
    assert!(events.contains(&(BillEvent::Drawn, 1_000 * MILLION - own)));
    assert_eq!(total(&opening), total(&closed.state));
}

#[test]
fn an_unpaid_bill_becomes_overdue_and_is_written_off_a_period_later() {
    let fixture = fixture(true, 0);
    let opening = owing(&fixture, 400);
    let first = close(&fixture, &opening);
    // Nothing to pay with: the bill is overdue, and the maker extends nothing more.
    let events = bills(&first);
    assert_eq!(events, vec![(BillEvent::Overdue, 400 * MILLION)]);
    assert_eq!(
        economy(&first.state).financial.bills[0].overdue,
        support::dollars(400)
    );
    assert_eq!(moved(&first, CashTransferPurpose::TradeCredit), 0);
    // Still nothing: the maker loses it and the buyer is rid of it, in their books and without a cent moving,
    // and nobody sells to the buyer on terms in the period.
    let second = close(&fixture, &first.state);
    assert_eq!(bills(&second), vec![(BillEvent::WrittenOff, 400 * MILLION)]);
    assert_eq!(moved(&second, CashTransferPurpose::TradeCredit), 0);
    assert_eq!(economy(&second.state).financial.bills.len(), 0);
    let statement = |site| {
        let row = second
            .income
            .iter()
            .find(|row| row.account == AccountId::Site(site))
            .expect("the business has a statement");
        (
            row.statement.gift_income.micro_units(),
            row.statement.gift_expense.micro_units(),
        )
    };
    assert_eq!(
        statement(restock_support::supplier_site(0)),
        (0, 400 * MILLION)
    );
    assert_eq!(
        statement(restock_support::buyer_site(0)),
        (400 * MILLION, 0)
    );
    assert_eq!(total(&opening), total(&second.state));
    // A period later the buyer may buy on terms again.
    let third = close(&fixture, &second.state);
    assert!(bills(&third)
        .iter()
        .any(|&(event, _)| event == BillEvent::Drawn));
}

#[test]
fn a_maker_that_owes_bills_itself_sells_on_terms_only_what_is_left_after_them() {
    let mut fixture = fixture(true, 250);
    fixture.supplier_cash = support::dollars(300);
    let opening = with_bills(
        &fixture,
        vec![Bill {
            overdue: support::dollars(120),
            due: Currency::from_micro_units(0),
            ..bill(
                restock_support::buyer_site(0),
                restock_support::supplier_site(0),
                0,
            )
        }],
    );
    let closed = close(&fixture, &opening);
    // The open takes the $120 first: $370 less ten hours' wages is $320 of the buyer's own and $180 is what the
    // maker has left to lend, five units in all.
    assert_eq!(bills(&closed)[0], (BillEvent::Paid, 120 * MILLION));
    assert_eq!(admitted(&closed), 5);
    assert_eq!(total(&opening), total(&closed.state));
}

#[test]
fn bills_two_businesses_owe_each_other_cancel_first() {
    let fixture = fixture(true, 0);
    let (maker, buyer) = (
        restock_support::supplier_site(0),
        restock_support::buyer_site(0),
    );
    let opening = with_bills(
        &fixture,
        vec![bill(maker, buyer, 400), bill(buyer, maker, 150)],
    );
    let closed = close(&fixture, &opening);
    let events = bills(&closed);
    assert_eq!(
        events[..2],
        [
            (BillEvent::Cancelled, 150 * MILLION),
            (BillEvent::Cancelled, 150 * MILLION)
        ]
    );
    // The buyer has nothing: the $250 left is overdue.
    assert!(events.contains(&(BillEvent::Overdue, 250 * MILLION)));
    assert_eq!(total(&opening), total(&closed.state));
}
