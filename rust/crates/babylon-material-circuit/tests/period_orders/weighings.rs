//! The weighings between periods (ADR323, PF5 and PF7) on a small world's closes: off, they leave every byte of
//! the closes as it was; on, the people of a workplace where a call stands stop, and the employer gives way when
//! the stoppage has cost it a year of what is asked.

use super::support::{self, Closed, Period};
use babylon_circuit_worlds::{ids, Kind, Place, Workplace};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, CircuitAccounting, Employer, FundPaymentReceipt, HistoricalCostBook,
    MaterialCircuitState, MonetaryBook, MoneyLocation, OrderReceipt, OrganizationAccountId,
    PayFightBook, PayFightError, PayFightReading, PayFightWeighings, PeriodOrders, Stoppage,
    StrikeCall, StrikeFund, UnitId, Weighed, WithheldReceipt,
};
use std::collections::BTreeSet;

const FARM_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};
const SHOP_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Shop,
};
const CLINIC_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Clinic,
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

fn fund_payments_of(closed: &Closed) -> Vec<FundPaymentReceipt> {
    closed
        .transition
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::FundPayment(payment) => Some(*payment),
            _ => None,
        })
        .collect()
}

/// The weighings of a close; each of `funds` pays where its call is among `calls`.
fn weigh(
    book: &PayFightBook,
    switch: PayFightWeighings,
    closed: &Closed,
    calls: &[StrikeCall],
    funds: &[StrikeFund],
) -> Weighed {
    let withheld = withheld_of(closed);
    let fund_payments = fund_payments_of(closed);
    let reading = PayFightReading {
        period: closed.transition.state.period - 1,
        state: &closed.transition.state,
        distributions: &closed.transition.distributions,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &withheld,
        fund_payments: &fund_payments,
    };
    let standing: Vec<StrikeFund> = funds
        .iter()
        .filter(|fund| {
            calls
                .iter()
                .any(|call| (call.site_id, call.unit_id) == (fund.site_id, fund.unit_id))
        })
        .cloned()
        .collect();
    engine::weigh_pay_fight(book, switch, &reading, calls, &standing).expect("the weighings")
}

/// The fund of the tests' one organization for a call at `workplace`, whose own people are its members.
fn fund(workplace: Workplace) -> StrikeFund {
    StrikeFund {
        site_id: workplace.site_id(),
        unit_id: ids::hours_unit(),
        organization: support::ORGANIZATION,
        members: BTreeSet::from([workplace.workers().principal()]),
    }
}

/// The opening with the tests' organization holding `dollars`.
fn with_fund(dollars: i128) -> Period {
    let mut period = support::opening(&support::fund_world());
    period.state = support::with_organization(
        &period.state,
        support::ORGANIZATION,
        support::dollars(dollars),
    );
    period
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

/// `run_funded` with no fund.
fn run(
    opening: Period,
    switch: PayFightWeighings,
    periods: u64,
    calls: impl Fn(u64, &[Step]) -> Vec<StrikeCall>,
) -> Vec<Step> {
    run_funded(opening, switch, periods, calls, &[])
}

/// `periods` closes from `opening`, each weighed by `switch` with the calls `calls(period)` returns and the funds
/// of `funds` whose calls stand, each period closed with the orders the weighing before it wrote.
fn run_funded(
    opening: Period,
    switch: PayFightWeighings,
    periods: u64,
    calls: impl Fn(u64, &[Step]) -> Vec<StrikeCall>,
    funds: &[StrikeFund],
) -> Vec<Step> {
    let mut period = opening;
    let mut book = PayFightBook::default();
    let mut orders = PeriodOrders::none(period.state.period);
    let mut steps: Vec<Step> = Vec::new();
    for number in 1..=periods {
        let closed = support::close(&period, &orders).expect("the close takes the orders");
        let weighed = weigh(&book, switch, &closed, &calls(number, &steps), funds);
        book = weighed.book.clone();
        period = support::next(&period, &closed);
        orders = next_orders(&weighed, &period);
        steps.push(Step { closed, weighed });
    }
    steps
}

fn shop_rate(step: &Step) -> Currency {
    rate_at(step, SHOP_A)
}

/// The rate `workplace` pays its own people after a period.
fn rate_at(step: &Step, workplace: Workplace) -> Currency {
    let CircuitAccounting::Monetary(economy) = &step.closed.transition.state.accounting else {
        panic!("the world holds money");
    };
    economy
        .employment
        .iter()
        .find(|terms| terms.member_id == workplace.member_id())
        .expect("the workplace's own people")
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
    let weighed = run_funded(
        with_savings(SHOP_A, 100_000),
        PayFightWeighings::Off,
        8,
        calls,
        &[fund(SHOP_A)],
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

/// The cash and reserves of every account of a state.
fn total_money(state: &MaterialCircuitState) -> Currency {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world holds money");
    };
    economy
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
}

fn strike_pay(step: &Step) -> Currency {
    fund_payments_of(&step.closed)
        .iter()
        .fold(support::dollars(0), |sum, row| {
            sum.checked_add(row.order.amount).expect("a small sum")
        })
}

/// A call of three steps at the national figures asks $0.75 on a $10 rate: a year of it on a household's 40 hours
/// is $390, less than the $400 one period out costs it, so PF5's third condition never holds without a fund.
const NATIONAL_STEPS: u16 = 3;

#[test]
fn strike_pay_keeps_the_members_out_until_the_fund_runs_out_and_every_dollar_is_a_payment() {
    // The farm pays its owners $96 a period: three struck periods cost them $288, under a year of the ask ($390),
    // so they hold and the stoppage lasts as long as the fund does. The fund holds $1,000 and the farm's people
    // give up $400 a period: two periods in full, and $200 of the third, which costs them the other $200.
    let calls = |number: u64, _: &[Step]| {
        if number >= 3 {
            vec![call(FARM_A, NATIONAL_STEPS)]
        } else {
            Vec::new()
        }
    };
    let alone = run(with_fund(1_000), PayFightWeighings::On, 9, calls);
    assert!(
        alone.iter().all(
            |step| !struck(step, FARM_A) && own_decision(step, FARM_A) != Some(Stoppage::Stops)
        ),
        "with no strike pay nobody stops for an ask of this size"
    );
    let opening = with_fund(1_000);
    let money = total_money(&opening.state);
    let fund_account = AccountId::Organization(support::ORGANIZATION);
    let steps = run_funded(opening, PayFightWeighings::On, 9, calls, &[fund(FARM_A)]);
    assert!(steps.iter().all(|step| step.weighed.gave_way.is_empty()));
    let out: Vec<usize> = (0..steps.len())
        .filter(|index| struck(&steps[*index], FARM_A))
        .collect();
    assert_eq!(
        out,
        vec![3, 4, 5],
        "called at the close of period 3, the farm's people are out in periods 4, 5 and 6"
    );
    assert_eq!(
        steps.iter().map(strike_pay).collect::<Vec<_>>(),
        [0, 0, 0, 400, 400, 200, 0, 0, 0].map(support::dollars),
        "the fund pays the pay given up while it lasts, and the rest of it in the last period"
    );
    for (index, step) in steps.iter().enumerate() {
        assert_eq!(
            total_money(&step.closed.transition.state),
            money,
            "period {}: strike pay moves money and makes none",
            index + 1
        );
        for payment in fund_payments_of(&step.closed) {
            assert_eq!(
                (payment.order.organization, payment.order.household),
                (support::ORGANIZATION, FARM_A.workers().principal()),
                "only the fund pays, and only its members who are out"
            );
            let transfer =
                &step.closed.transition.money_transfers[payment.transfer_ordinal as usize];
            assert_eq!(
                (&transfer.debit.location, transfer.credit.delta),
                (&MoneyLocation::Cash(fund_account), payment.order.amount),
                "each payment is a transfer of the circuit with its receipt"
            );
        }
    }
    assert_eq!(
        support::cash(&steps[8].closed.transition.state, fund_account),
        support::dollars(0),
        "the fund is spent"
    );
    let decided: Vec<(Stoppage, Currency)> = steps
        .iter()
        .flat_map(|step| &step.weighed.decisions)
        .filter(|row| row.household == FARM_A.workers().principal())
        .map(|row| (row.stoppage, row.fund_pay))
        .collect();
    assert_eq!(
        decided[..4],
        [
            (Stoppage::Stops, support::dollars(400)),
            (Stoppage::Stops, support::dollars(400)),
            (Stoppage::Stops, support::dollars(200)),
            (Stoppage::Works, support::dollars(0)),
        ],
        "each decision records what the fund pays; with the fund spent the people go back"
    );
}

#[test]
fn a_funded_stoppage_wins_a_rise_that_nobody_would_stop_for_unpaid() {
    // The clinic pays its owners $256 a period: two struck periods cost them $512, more than a year of $0.75 on
    // its 40 hours ($390), and they give way. Its people have no savings, so only the fund puts them out.
    let calls = |number: u64, before: &[Step]| {
        let won = before.iter().any(|step| !step.weighed.gave_way.is_empty());
        if number >= 3 && !won {
            vec![call(CLINIC_A, NATIONAL_STEPS)]
        } else {
            Vec::new()
        }
    };
    let alone = run(with_fund(1_000), PayFightWeighings::On, 8, calls);
    assert!(
        alone
            .iter()
            .all(|step| step.weighed.gave_way.is_empty() && !struck(step, CLINIC_A)),
        "without strike pay the call moves nobody and wins nothing"
    );
    let opening = with_fund(1_000);
    let money = total_money(&opening.state);
    let steps = run_funded(opening, PayFightWeighings::On, 8, calls, &[fund(CLINIC_A)]);
    let gave = steps
        .iter()
        .position(|step| !step.weighed.gave_way.is_empty())
        .expect("the owners give way");
    assert_eq!(
        gave, 4,
        "the people are out in periods 4 and 5 and the owners give way at the close of period 5"
    );
    let gave_way = steps[gave].weighed.gave_way[0];
    assert_eq!(
        (gave_way.count, gave_way.year_of_ask, gave_way.rate),
        (
            support::dollars(512),
            support::dollars(390),
            Currency::from_micro_units(10_750_000)
        ),
        "two periods of what the clinic paid them, against a year of three steps of $0.25 on $10"
    );
    assert_eq!(
        steps.iter().map(strike_pay).collect::<Vec<_>>(),
        [0, 0, 0, 400, 400, 0, 0, 0].map(support::dollars),
        "the fund pays the two periods out and nothing once the call is won"
    );
    let after = &steps[gave + 1];
    assert!(!struck(after, CLINIC_A), "the people are back");
    assert_eq!(
        rate_at(after, CLINIC_A),
        Currency::from_micro_units(10_750_000)
    );
    assert_eq!(
        support::cash(
            &steps[7].closed.transition.state,
            AccountId::Organization(support::ORGANIZATION)
        ),
        support::dollars(200),
        "the fight cost the fund two periods of its members' pay"
    );
    assert!(
        steps
            .iter()
            .all(|step| total_money(&step.closed.transition.state) == money),
        "the money of the world is the same at every close"
    );
}

#[test]
fn a_fund_with_no_call_or_no_account_is_refused() {
    let period = with_fund(1_000);
    let closed = support::close(&period, &PeriodOrders::none(1)).expect("the close");
    let reading = PayFightReading {
        period: 1,
        state: &closed.transition.state,
        distributions: &closed.transition.distributions,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &[],
        fund_payments: &[],
    };
    let book = PayFightBook::default();
    let on = PayFightWeighings::On;
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &reading, &[call(SHOP_A, 1)], &[fund(FARM_A)]),
        Err(PayFightError::Funds),
        "a fund pays only where its call stands"
    );
    let unknown = StrikeFund {
        organization: OrganizationAccountId::from_bytes([41; 32]),
        ..fund(SHOP_A)
    };
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &reading, &[call(SHOP_A, 1)], &[unknown]),
        Err(PayFightError::Funds),
        "an organization with no account in the book has no fund"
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
        fund_payments: &[],
    };
    let book = PayFightBook::default();
    let on = PayFightWeighings::On;
    let (farm, shop) = (call(FARM_A, 1), call(SHOP_A, 1));
    let mut calls = vec![farm, shop];
    calls.sort();
    calls.reverse();
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &reading, &calls, &[]),
        Err(PayFightError::Calls)
    );
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &reading, &[call(FARM_A, 0)], &[]),
        Err(PayFightError::Calls)
    );
    let unknown = StrikeCall {
        unit_id: UnitId::from_bytes([200; 32]),
        ..farm
    };
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &reading, &[unknown], &[]),
        Err(PayFightError::NoWage {
            site_id: FARM_A.site_id()
        })
    );
    let stale = PayFightReading {
        period: 2,
        ..reading
    };
    assert_eq!(
        engine::weigh_pay_fight(&book, on, &stale, &[farm], &[]),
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
