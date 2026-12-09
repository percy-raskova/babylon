//! The weighings between periods (ADR323, PF5 and PF7) on a small world's closes: off, they leave every byte of
//! the closes as it was; on, the people of a workplace where a call stands stop, and the employer gives way when
//! the stoppage has cost it a year of what is asked.

use super::support::{self, Closed, Period};
use babylon_circuit_worlds::{ids, Kind, Place, Workplace};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, CircuitAccounting, Employer, HistoricalCostBook, MonetaryBook,
    OrderReceipt, PayFightBook, PayFightError, PayFightReading, PayFightWeighings, PeriodOrders,
    Stoppage, StrikeCall, UnitId, Weighed, WithheldReceipt,
};

const FARM_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};
const SHOP_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Shop,
};

fn withheld_of(closed: &Closed) -> Vec<WithheldReceipt> {
    closed
        .transition
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::Withheld(withheld) => Some(*withheld),
            _ => None,
        })
        .collect()
}

/// The weighings of a close.
fn weigh(
    book: &PayFightBook,
    switch: PayFightWeighings,
    closed: &Closed,
    calls: &[StrikeCall],
) -> Weighed {
    let withheld = withheld_of(closed);
    let reading = PayFightReading {
        period: closed.transition.state.period - 1,
        state: &closed.transition.state,
        distributions: &closed.transition.distributions,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &withheld,
    };
    engine::weigh_pay_fight(book, switch, &reading, calls).expect("the weighings")
}

fn call(workplace: Workplace, steps: u16) -> StrikeCall {
    StrikeCall {
        site_id: workplace.site_id(),
        unit_id: ids::hours_unit(),
        asked_steps: steps,
    }
}

/// The opening with `dollars` more in the cash of the farm's workers.
fn with_savings(workplace: Workplace, dollars: i128) -> Period {
    let mut period = support::opening(&support::fund_world());
    let CircuitAccounting::Monetary(economy) = &mut period.state.accounting else {
        panic!("the world holds money");
    };
    let mut snapshot = economy.book.snapshot();
    let account = AccountId::Household(workplace.workers().principal());
    let row = snapshot
        .accounts
        .iter_mut()
        .find(|row| row.id == account)
        .expect("the farm's workers have an account");
    row.cash = row
        .cash
        .checked_add(support::dollars(dollars))
        .expect("a small sum");
    economy.book = MonetaryBook::open(snapshot.accounts).expect("the book opens");
    let costs = economy.costs.snapshot();
    economy.costs = HistoricalCostBook::open(
        &economy.book,
        costs.stocks,
        costs.freight,
        costs.equity,
        costs.equipment,
    )
    .expect("the cost book opens again");
    period
}

/// The orders of the next period from a weighing, or none.
fn next_orders(weighed: &Weighed, next: &Period) -> PeriodOrders {
    weighed
        .orders
        .clone()
        .unwrap_or_else(|| PeriodOrders::none(next.state.period))
}

/// One period of a run: what closed and what was weighed after it.
struct Step {
    closed: Closed,
    weighed: Weighed,
}

/// `periods` closes from `opening`, each weighed by `switch` with the calls `calls(period)` returns, each period
/// closed with the orders the weighing before it wrote.
fn run(
    opening: Period,
    switch: PayFightWeighings,
    periods: u64,
    calls: impl Fn(u64, &[Step]) -> Vec<StrikeCall>,
) -> Vec<Step> {
    let mut period = opening;
    let mut book = PayFightBook::default();
    let mut orders = PeriodOrders::none(period.state.period);
    let mut steps: Vec<Step> = Vec::new();
    for number in 1..=periods {
        let closed = support::close(&period, &orders).expect("the close takes the orders");
        let weighed = weigh(&book, switch, &closed, &calls(number, &steps));
        book = weighed.book.clone();
        period = support::next(&period, &closed);
        orders = next_orders(&weighed, &period);
        steps.push(Step { closed, weighed });
    }
    steps
}

fn shop_rate(step: &Step) -> Currency {
    let CircuitAccounting::Monetary(economy) = &step.closed.transition.state.accounting else {
        panic!("the world holds money");
    };
    economy
        .employment
        .iter()
        .find(|terms| terms.member_id == SHOP_A.member_id())
        .expect("the shop's own people")
        .compensation
        .wage_rate()
}

fn struck(step: &Step, workplace: Workplace) -> bool {
    withheld_of(&step.closed)
        .iter()
        .any(|row| row.site_id == workplace.site_id() && row.withheld_hours > 0)
}

fn own_decision(step: &Step, workplace: Workplace) -> Option<Stoppage> {
    step.weighed
        .decisions
        .iter()
        .find(|row| row.household == workplace.workers().principal())
        .map(|row| row.stoppage)
}

#[test]
fn with_the_switch_off_every_close_keeps_its_bytes() {
    let catalog = with_savings(SHOP_A, 100_000).catalog;
    let calls = |number: u64, _: &[Step]| {
        if number >= 3 {
            vec![call(SHOP_A, 40)]
        } else {
            Vec::new()
        }
    };
    let weighed = run(
        with_savings(SHOP_A, 100_000),
        PayFightWeighings::Off,
        8,
        calls,
    );
    // The close as it was before the weighings: no orders, ever.
    let mut period = with_savings(SHOP_A, 100_000);
    let mut plain = Vec::new();
    for _ in 0..8 {
        let closed = support::close(&period, &PeriodOrders::none(period.state.period))
            .expect("the close without orders");
        period = support::next(&period, &closed);
        plain.push(closed);
    }
    for (number, (with, without)) in weighed.iter().zip(&plain).enumerate() {
        assert_eq!(
            with.weighed.book,
            PayFightBook::default(),
            "off, the weighings keep nothing"
        );
        assert_eq!(
            with.weighed.orders, None,
            "off, the weighings order nothing"
        );
        assert!(with.weighed.decisions.is_empty() && with.weighed.gave_way.is_empty());
        assert_eq!(
            engine::encode_material_circuit_state(&catalog, &with.closed.transition.state),
            engine::encode_material_circuit_state(&catalog, &without.transition.state),
            "period {}: the state after the close is the same, byte for byte",
            number + 1
        );
        assert_eq!(
            with.closed.transition,
            without.transition,
            "period {}: every receipt of the close is the same",
            number + 1
        );
    }
}

#[test]
fn the_people_stop_and_the_employer_gives_way_once_the_stoppage_costs_it_a_year_of_the_ask() {
    // The shop pays its owners about $3,100 a period and its own people $400: a period out costs the owners more
    // than a period of a $10 rise on its 40 hours, so they give way within a year. Its people have savings.
    let steps = run(
        with_savings(SHOP_A, 100_000),
        PayFightWeighings::On,
        18,
        |number, before: &[Step]| {
            let won = before.iter().any(|step| !step.weighed.gave_way.is_empty());
            if number >= 12 && !won {
                vec![call(SHOP_A, 40)]
            } else {
                Vec::new()
            }
        },
    );
    assert_eq!(
        own_decision(&steps[11], SHOP_A),
        Some(Stoppage::Stops),
        "at the close of period 12 the shop's people decide to stop"
    );
    assert!(!struck(&steps[11], SHOP_A) && struck(&steps[12], SHOP_A));
    let gave = steps
        .iter()
        .position(|step| !step.weighed.gave_way.is_empty())
        .expect("the owners give way within the run");
    let gave_way = steps[gave].weighed.gave_way[0];
    assert_eq!(
        (gave_way.site_id, gave_way.employer),
        (SHOP_A.site_id(), Employer::Owners(SHOP_A.site_id()))
    );
    assert!(
        gave_way.count > gave_way.year_of_ask,
        "they give way once the count passes a year of the ask: {gave_way:?}"
    );
    assert_eq!(
        gave_way.rate,
        support::dollars(20),
        "$10 and 40 steps of $0.25"
    );
    let before = &steps[gave - 1];
    if struck(before, SHOP_A) {
        let count = before
            .weighed
            .book
            .employer_count(
                Employer::Owners(SHOP_A.site_id()),
                SHOP_A.site_id(),
                gave as u64,
            )
            .expect("a count");
        assert!(
            count <= gave_way.year_of_ask,
            "a period earlier the count had not passed it"
        );
    }
    assert!(
        steps[gave]
            .weighed
            .orders
            .as_ref()
            .is_some_and(|orders| orders.withheld.is_empty() && orders.rates.len() == 1),
        "the next period has the rate and no stoppage at the shop"
    );
    assert!(steps[gave].weighed.book.asks().is_empty(), "the ask is won");
    let after = &steps[gave + 1];
    assert!(!struck(after, SHOP_A), "the people are back");
    assert_eq!(shop_rate(after), support::dollars(20));
    assert!(after.closed.transition.orders.iter().any(|row| matches!(
        row,
        OrderReceipt::Rate(rate) if rate.site_id == SHOP_A.site_id()
            && rate.new_rate == support::dollars(20)
    )));
}

#[test]
fn owners_paid_nothing_never_give_way_and_the_people_go_back_when_it_is_no_longer_worth_it() {
    // The farm's owners are paid nothing once its people have savings to spend at the shop: a stoppage costs them
    // nothing, so they never give way; its people stay out until what it has cost them passes a year of the ask.
    let steps = run(
        with_savings(FARM_A, 100_000),
        PayFightWeighings::On,
        26,
        |number, _| {
            if number >= 12 {
                vec![call(FARM_A, 40)]
            } else {
                Vec::new()
            }
        },
    );
    assert!(steps.iter().all(|step| step.weighed.gave_way.is_empty()));
    let decisions: Vec<Option<Stoppage>> = steps
        .iter()
        .map(|step| own_decision(step, FARM_A))
        .collect();
    let first = decisions
        .iter()
        .position(|row| *row == Some(Stoppage::Stops))
        .expect("the farm's people stop");
    let back = decisions[first..]
        .iter()
        .position(|row| *row == Some(Stoppage::Works))
        .map(|offset| first + offset)
        .expect("and go back");
    let last = steps[back]
        .weighed
        .decisions
        .iter()
        .find(|row| row.household == FARM_A.workers().principal())
        .expect("their decision");
    let pay = support::dollars(400);
    assert!(
        last.cost_within_year
            .checked_add(pay)
            .is_ok_and(|cost| cost >= last.year_of_ask),
        "they go back when another period out would pass a year of the ask: {last:?}"
    );
}

#[test]
fn calls_out_of_order_or_asking_nothing_and_a_stale_state_are_refused() {
    let period = support::opening(&support::fund_world());
    let closed = support::close(&period, &PeriodOrders::none(1)).expect("the close");
    let withheld = withheld_of(&closed);
    let reading = PayFightReading {
        period: 1,
        state: &closed.transition.state,
        distributions: &closed.transition.distributions,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &withheld,
    };
    let book = PayFightBook::default();
    let on = PayFightWeighings::On;
    let (farm, shop) = (call(FARM_A, 1), call(SHOP_A, 1));
    let mut calls = vec![farm, shop];
    calls.sort();
    calls.reverse();
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &reading, &calls),
        Err(PayFightError::Calls)
    );
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &reading, &[call(FARM_A, 0)]),
        Err(PayFightError::Calls)
    );
    let unknown = StrikeCall {
        unit_id: UnitId::from_bytes([200; 32]),
        ..farm
    };
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &reading, &[unknown]),
        Err(PayFightError::NoWage {
            site_id: FARM_A.site_id()
        })
    );
    let stale = PayFightReading {
        period: 2,
        ..reading
    };
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &stale, &[farm]),
        Err(PayFightError::Period),
        "the state read is the one after the period closed"
    );
}

#[test]
fn the_book_reads_back_from_its_bytes_at_every_close_of_a_fight() {
    // A fight that runs to a win: the book holds employers' periods, their counts, the ask and the households'
    // costs along the way. Each close's book is kept between periods as its bytes and read back the same.
    let steps = run(
        with_savings(SHOP_A, 100_000),
        PayFightWeighings::On,
        18,
        |number, before: &[Step]| {
            let won = before.iter().any(|step| !step.weighed.gave_way.is_empty());
            if number >= 12 && !won {
                vec![call(SHOP_A, 40)]
            } else {
                Vec::new()
            }
        },
    );
    assert!(steps
        .iter()
        .any(|step| !step.weighed.book.asks().is_empty()));
    for (number, step) in steps.iter().enumerate() {
        let bytes = step
            .weighed
            .book
            .canonical_bytes()
            .expect("the book's bytes");
        let read = PayFightBook::from_canonical_bytes(&bytes).expect("the book reads back");
        assert_eq!(read, step.weighed.book, "period {}", number + 1);
        assert_eq!(read.canonical_bytes().expect("again"), bytes);
    }
    let empty = PayFightBook::default()
        .canonical_bytes()
        .expect("an empty book");
    assert_eq!(
        PayFightBook::from_canonical_bytes(&empty),
        Ok(PayFightBook::default())
    );
    let bytes = steps[13].weighed.book.canonical_bytes().expect("bytes");
    let mut trailing = bytes.clone();
    trailing.push(0);
    let mut foreign = bytes.clone();
    foreign[0] ^= 1;
    for refused in [
        &bytes[..bytes.len() - 1],
        &trailing[..],
        &foreign[..],
        &[][..],
    ] {
        assert_eq!(
            PayFightBook::from_canonical_bytes(refused),
            Err(PayFightError::Wire)
        );
    }
}
