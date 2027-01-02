//! The weighings between periods (ADR323, PF5 and PF7) on a small world's closes: off, they leave every byte of
//! the closes as it was; on, the people of a workplace where a call stands stop, and the employer gives way when
//! the stoppage has cost it a year of what is asked.

use super::support::{self, Closed, Period};
use babylon_circuit_worlds::{ids, Kind, Place, Workplace};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, CircuitAccounting, Employer, FundPaymentReceipt, HistoricalCostBook,
    MaterialCircuitState, MemberDues, MonetaryBook, MoneyLocation, OrderReceipt,
    OrganizationAccountId, OrganizationPaymentOrder, PayFightAsked, PayFightBook, PayFightError,
    PayFightReading, PayFightWeighings, PeriodOrders, Stoppage, StrikeCall, StrikeFund, UnitId,
    WageShareOrder, Weighed, WithheldOrder, WithheldReceipt, MEMBER_DUES_BPS,
};
use std::collections::BTreeSet;

const FARM_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};
pub(super) const SHOP_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Shop,
};
const CLINIC_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Clinic,
};

pub(super) fn withheld_of(closed: &Closed) -> Vec<WithheldReceipt> {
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

pub(super) fn fund_payments_of(closed: &Closed) -> Vec<FundPaymentReceipt> {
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

/// The weighings of a close with no dues; each of `funds` pays where its call is among `calls`.
fn weigh(
    book: &PayFightBook,
    switch: PayFightWeighings,
    closed: &Closed,
    calls: &[StrikeCall],
    funds: &[StrikeFund],
) -> Weighed {
    weigh_with_dues(book, switch, closed, calls, funds, &[])
}

/// The weighings of a close; each of `funds` pays where its call is among `calls`, and each of `dues` is taken.
fn weigh_with_dues(
    book: &PayFightBook,
    switch: PayFightWeighings,
    closed: &Closed,
    calls: &[StrikeCall],
    funds: &[StrikeFund],
    dues: &[MemberDues],
) -> Weighed {
    let withheld = withheld_of(closed);
    let fund_payments = fund_payments_of(closed);
    let reading = PayFightReading {
        period: closed.transition.state.period - 1,
        state: &closed.transition.state,
        income: &closed.transition.income,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &withheld,
        fund_payments: &fund_payments,
        wear: &closed.wear,
        sold_from_stock: &closed.sold_from_stock,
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
    engine::weigh_pay_fight(
        book,
        switch,
        &reading,
        &PayFightAsked {
            calls,
            funds: &standing,
            dues,
            ..PayFightAsked::default()
        },
    )
    .expect("the weighings")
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
pub(super) fn with_fund(dollars: i128) -> Period {
    let mut period = support::opening(&support::fund_world());
    period.state = support::with_organization(
        &period.state,
        support::ORGANIZATION,
        support::dollars(dollars),
    );
    period
}

pub(super) fn call(workplace: Workplace, steps: u16) -> StrikeCall {
    StrikeCall {
        site_id: workplace.site_id(),
        unit_id: ids::hours_unit(),
        asked_steps: steps,
    }
}

/// The opening with `dollars` more in the cash of the farm's workers.
pub(super) fn with_savings(workplace: Workplace, dollars: i128) -> Period {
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
pub(super) fn next_orders(weighed: &Weighed, next: &Period) -> PeriodOrders {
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
    // The shop makes about $3,100 a period once its people spend their savings there, and pays them $400. In the
    // first period out ten hours hired from elsewhere sell what it holds, dear; from the second it has nothing to
    // sell, and a period out costs its owners more than a period of a $10 rise on its 40 hours, so they give way
    // within a year.
    let steps = run(
        with_savings(SHOP_A, 40_000),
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
            .employer_count(SHOP_A.site_id(), gave as u64)
            .expect("a count");
        assert!(
            count <= gave_way.year_of_ask,
            "a period earlier the count had not passed it"
        );
        assert_eq!(
            before
                .weighed
                .refused
                .iter()
                .map(|row| (row.site_id, row.employer, row.count, row.year_of_ask))
                .collect::<Vec<_>>(),
            vec![(
                SHOP_A.site_id(),
                gave_way.employer,
                count,
                gave_way.year_of_ask
            )],
            "so the same owners refused then, and the refusal says what they weighed"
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
    assert!(steps[gave].weighed.refused.is_empty(), "nobody refuses it");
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
fn owners_who_lose_less_than_a_year_of_the_ask_never_give_way_and_the_people_go_back() {
    // The farm's own profit over the twelve periods before the call averages $70. A stoppage stops that profit, but
    // for the part on the three quarters of a period's food that the first period out still sells from stock, and
    // costs the owners the services they bought and could not use: $520, $520 and $560 in the first three periods
    // out, and little after the fourth. That is under a year of the ask ($5,200), so they never give way; the
    // farm's people stay out until what it has cost them passes a year of the ask. What that food sold for, dear as
    // it was, is no part of the count.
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
    assert_eq!(
        steps[14].weighed.book.employer_count(FARM_A.site_id(), 15),
        Ok(Currency::from_micro_units(1_757_717_076)),
        "three periods out cost the owners the services they could not use and the profit on what they did not make"
    );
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
pub(super) fn total_money(state: &MaterialCircuitState) -> Currency {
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
pub(super) const NATIONAL_STEPS: u16 = 3;

#[test]
fn strike_pay_keeps_the_members_out_until_the_fund_runs_out_and_every_dollar_is_a_payment() {
    // The shop makes $120 a period at work and nothing struck: a struck period costs its owners that profit at
    // most, three of them $360, under a year of the ask ($390), so they hold and the stoppage lasts as long as the
    // fund does. The fund holds $1,000 and the shop's people give up $400 a period: two periods in full, and $200
    // of the third, which costs them the other $200.
    let calls = |number: u64, _: &[Step]| {
        if number >= 3 {
            vec![call(SHOP_A, NATIONAL_STEPS)]
        } else {
            Vec::new()
        }
    };
    let alone = run(with_fund(1_000), PayFightWeighings::On, 9, calls);
    assert!(
        alone.iter().all(
            |step| !struck(step, SHOP_A) && own_decision(step, SHOP_A) != Some(Stoppage::Stops)
        ),
        "with no strike pay nobody stops for an ask of this size"
    );
    let opening = with_fund(1_000);
    let money = total_money(&opening.state);
    let fund_account = AccountId::Organization(support::ORGANIZATION);
    let steps = run_funded(opening, PayFightWeighings::On, 9, calls, &[fund(SHOP_A)]);
    assert!(steps.iter().all(|step| step.weighed.gave_way.is_empty()));
    let out: Vec<usize> = (0..steps.len())
        .filter(|index| struck(&steps[*index], SHOP_A))
        .collect();
    assert_eq!(
        out,
        vec![3, 4, 5],
        "called at the close of period 3, the shop's people are out in periods 4, 5 and 6"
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
                (support::ORGANIZATION, SHOP_A.workers().principal()),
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
        .filter(|row| row.household == SHOP_A.workers().principal())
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

/// A doctrine declaration's price (PER-409), the organization's payment to a business's own account.
const PURCHASE_DOLLARS: i128 = 200;

/// Nine closes from `opening` with the call at the shop from the close of period 3 and the shop's fund behind
/// it, as in `strike_pay_keeps_the_members_out_until_the_fund_runs_out_and_every_dollar_is_a_payment`; the
/// weighing of period 3 also writes `payment` among the next period's orders.
fn run_paying(opening: Period, payment: OrganizationPaymentOrder) -> Vec<Step> {
    let mut period = opening;
    let mut book = PayFightBook::default();
    let mut orders = PeriodOrders::none(period.state.period);
    let mut steps: Vec<Step> = Vec::new();
    for number in 1..=9_u64 {
        let closed = support::close(&period, &orders).expect("the close takes the orders");
        let withheld = withheld_of(&closed);
        let fund_payments = fund_payments_of(&closed);
        let reading = PayFightReading {
            period: closed.transition.state.period - 1,
            state: &closed.transition.state,
            income: &closed.transition.income,
            member_labor_use: &closed.transition.member_labor_use,
            withheld: &withheld,
            fund_payments: &fund_payments,
            wear: &closed.wear,
            sold_from_stock: &closed.sold_from_stock,
        };
        let (calls, funds) = if number >= 3 {
            (vec![call(SHOP_A, NATIONAL_STEPS)], vec![fund(SHOP_A)])
        } else {
            (Vec::new(), Vec::new())
        };
        let payments = if number == 3 {
            vec![payment]
        } else {
            Vec::new()
        };
        let weighed = engine::weigh_pay_fight(
            &book,
            PayFightWeighings::On,
            &reading,
            &PayFightAsked {
                calls: &calls,
                funds: &funds,
                dues: &[],
                payments: &payments,
                ..PayFightAsked::default()
            },
        )
        .expect("the weighings");
        book = weighed.book.clone();
        period = support::next(&period, &closed);
        orders = next_orders(&weighed, &period);
        steps.push(Step { closed, weighed });
    }
    steps
}

#[test]
fn a_payment_the_weighing_writes_is_reserved_so_strike_pay_has_only_the_rest() {
    // Without the purchase the fund of $1,000 pays $400, $400, then $200. The close of period 3, the one that
    // puts the call, also orders a $200 purchase from the clinic: the weighing takes it off the fund before
    // strike pay, the opening of period 4 pays it first, and the fund pays $400, $400 and nothing.
    let payee = AccountId::Site(CLINIC_A.site_id());
    let purchase = OrganizationPaymentOrder {
        organization: support::ORGANIZATION,
        payee,
        amount: support::dollars(PURCHASE_DOLLARS),
    };
    let opening = with_fund(1_000);
    let money = total_money(&opening.state);
    let steps = run_paying(opening, purchase);
    assert_eq!(
        steps[2]
            .weighed
            .orders
            .as_ref()
            .map(|next| next.organization_payments.clone()),
        Some(vec![purchase]),
        "the purchase is among the next period's orders"
    );
    assert_eq!(
        steps.iter().map(strike_pay).collect::<Vec<_>>(),
        [0, 0, 0, 400, 400, 0, 0, 0, 0].map(support::dollars),
        "the fund pays strike pay only from what the purchase left"
    );
    let opening_four = &steps[3].closed.transition;
    let paid: Vec<_> = opening_four
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::OrganizationPayment(paid) => Some(*paid),
            _ => None,
        })
        .collect();
    assert_eq!(
        paid.len(),
        1,
        "the purchase is paid once, at the opening of period 4"
    );
    assert_eq!(paid[0].order, purchase);
    let transfer = &opening_four.money_transfers[paid[0].transfer_ordinal as usize];
    assert_eq!(
        (
            &transfer.debit.location,
            &transfer.credit.location,
            transfer.credit.delta
        ),
        (
            &MoneyLocation::Cash(AccountId::Organization(support::ORGANIZATION)),
            &MoneyLocation::Cash(payee),
            support::dollars(PURCHASE_DOLLARS)
        )
    );
    assert!(
        fund_payments_of(&steps[3].closed)
            .iter()
            .all(|fund| paid[0].transfer_ordinal < fund.transfer_ordinal),
        "the purchase before strike pay"
    );
    for (index, step) in steps.iter().enumerate() {
        assert_eq!(
            total_money(&step.closed.transition.state),
            money,
            "period {}: the purchase and strike pay move money and make none",
            index + 1
        );
    }
    assert_eq!(
        support::cash(
            &steps[8].closed.transition.state,
            AccountId::Organization(support::ORGANIZATION)
        ),
        support::dollars(0),
        "the purchase and strike pay spend exactly the fund"
    );
}

#[test]
fn payments_past_the_organization_cash_refuse_the_weighing() {
    let period = with_fund(150);
    let closed = support::close(&period, &PeriodOrders::none(period.state.period))
        .expect("the opening closes");
    let reading = PayFightReading {
        period: closed.transition.state.period - 1,
        state: &closed.transition.state,
        income: &closed.transition.income,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &[],
        fund_payments: &[],
        wear: &closed.wear,
        sold_from_stock: &closed.sold_from_stock,
    };
    let held = support::cash(
        &closed.transition.state,
        AccountId::Organization(support::ORGANIZATION),
    );
    let purchase = |amount: Currency| OrganizationPaymentOrder {
        organization: support::ORGANIZATION,
        payee: AccountId::Site(CLINIC_A.site_id()),
        amount,
    };
    let weigh = |amount| {
        engine::weigh_pay_fight(
            &PayFightBook::default(),
            PayFightWeighings::On,
            &reading,
            &PayFightAsked {
                calls: &[],
                funds: &[],
                dues: &[],
                payments: &[purchase(amount)],
                ..PayFightAsked::default()
            },
        )
    };
    assert!(
        weigh(held).is_ok(),
        "all the organization holds can be paid"
    );
    assert_eq!(
        weigh(Currency::from_micro_units(held.micro_units() + 1)).map(|_| ()),
        Err(PayFightError::Funds),
        "one micro past it refuses the weighing"
    );
}

#[test]
fn a_funded_stoppage_wins_a_rise_that_nobody_would_stop_for_unpaid() {
    // The clinic makes $320 a period at work. Struck, it sells nothing and the $480 of services it bought go unused:
    // one struck period costs its owners $800, more than a year of $0.75 on its 40 hours ($390), and they give way.
    // Its people have no savings, so only the fund puts them out.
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
        gave, 3,
        "the people are out in period 4 and the owners give way at its close"
    );
    let gave_way = steps[gave].weighed.gave_way[0];
    assert_eq!(
        (gave_way.count, gave_way.year_of_ask, gave_way.rate),
        (
            support::dollars(800),
            support::dollars(390),
            Currency::from_micro_units(10_750_000)
        ),
        "the profit the period stopped and the loss it made, against a year of three steps of $0.25 on $10"
    );
    assert_eq!(
        steps.iter().map(strike_pay).collect::<Vec<_>>(),
        [0, 0, 0, 400, 0, 0, 0, 0].map(support::dollars),
        "the fund pays the period out and nothing once the call is won"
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
        support::dollars(600),
        "the fight cost the fund one period of its members' pay"
    );
    assert!(
        steps
            .iter()
            .all(|step| total_money(&step.closed.transition.state) == money),
        "the money of the world is the same at every close"
    );
}

/// The dues of the tests' one organization from the people of `workplace`, at the designed share.
pub(super) fn dues(workplace: Workplace) -> MemberDues {
    MemberDues {
        organization: support::ORGANIZATION,
        members: BTreeSet::from([workplace.workers().principal()]),
        share_bps: MEMBER_DUES_BPS,
    }
}

#[test]
fn members_pay_dues_from_their_pay_and_the_fund_they_fill_pays_their_strike_pay() {
    // The shop's people are paid $400 a period, $320 after the tax on wages. Dues are two percent of that, $6.40,
    // from the period after the first weighing. The organization opens with nothing, so by the close of period 6
    // the fund holds five periods of dues, $32. A call of three steps then puts the members out for what the fund
    // can pay.
    let opening = with_fund(0);
    let money = total_money(&opening.state);
    let fund_account = AccountId::Organization(support::ORGANIZATION);
    let member = SHOP_A.workers().principal();
    let mut period = opening;
    let mut book = PayFightBook::default();
    let mut orders = PeriodOrders::none(period.state.period);
    let mut funds = Vec::new();
    let mut paid = Vec::new();
    for number in 1..=9_u64 {
        let closed = support::close(&period, &orders).expect("the close takes the orders");
        let calls = if number >= 6 {
            vec![call(SHOP_A, NATIONAL_STEPS)]
        } else {
            Vec::new()
        };
        let weighed = weigh_with_dues(
            &book,
            PayFightWeighings::On,
            &closed,
            &calls,
            &[fund(SHOP_A)],
            &[dues(SHOP_A)],
        );
        assert_eq!(
            weighed.orders.as_ref().map(|next| next.wage_shares.clone()),
            Some(vec![WageShareOrder {
                payer: member,
                organization: support::ORGANIZATION,
                share_bps: MEMBER_DUES_BPS,
            }]),
            "period {number}: the weighings order the member's dues of the next period"
        );
        assert_eq!(
            total_money(&closed.transition.state),
            money,
            "period {number}: dues move money and make none"
        );
        funds.push(support::cash(&closed.transition.state, fund_account));
        paid.push(
            closed
                .transition
                .orders
                .iter()
                .filter_map(|row| match row {
                    OrderReceipt::WageShare(share) => Some((share.net_wages, share.amount)),
                    _ => None,
                })
                .collect::<Vec<_>>(),
        );
        book = weighed.book.clone();
        period = support::next(&period, &closed);
        orders = next_orders(&weighed, &period);
    }
    let due = (support::dollars(320), Currency::from_micro_units(6_400_000));
    assert_eq!(
        paid[..6],
        [
            vec![],
            vec![due],
            vec![due],
            vec![due],
            vec![due],
            vec![due]
        ],
        "no dues in the first period, which no weighing came before; then $6.40 of each $320"
    );
    assert_eq!(
        funds[..6],
        [0, 6_400_000, 12_800_000, 19_200_000, 25_600_000, 32_000_000]
            .map(Currency::from_micro_units),
        "the fund grows by the dues"
    );
    assert_eq!(
        paid[6],
        vec![(support::dollars(0), support::dollars(0))],
        "out in period 7, the member has no pay and owes nothing"
    );
    assert_eq!(
        funds[6],
        support::dollars(0),
        "and the fund pays it the $32 the dues came to"
    );
}

#[test]
fn dues_out_of_order_with_no_share_or_with_no_account_are_refused() {
    let period = with_fund(1_000);
    let closed = support::close(&period, &PeriodOrders::none(period.state.period))
        .expect("the opening closes");
    let reading = PayFightReading {
        period: closed.transition.state.period - 1,
        state: &closed.transition.state,
        income: &closed.transition.income,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &[],
        fund_payments: &[],
        wear: &closed.wear,
        sold_from_stock: &closed.sold_from_stock,
    };
    let book = PayFightBook::default();
    let weigh = |rows: &[MemberDues]| {
        engine::weigh_pay_fight(
            &book,
            PayFightWeighings::On,
            &reading,
            &PayFightAsked {
                calls: &[],
                funds: &[],
                dues: rows,
                ..PayFightAsked::default()
            },
        )
        .map(|weighed| weighed.orders.map(|orders| orders.wage_shares.len()))
    };
    assert_eq!(weigh(&[dues(SHOP_A)]), Ok(Some(1)));
    assert_eq!(
        weigh(&[dues(SHOP_A), dues(FARM_A)]),
        Err(PayFightError::Dues),
        "one organization twice"
    );
    for share_bps in [0, 10_001] {
        assert_eq!(
            weigh(&[MemberDues {
                share_bps,
                ..dues(SHOP_A)
            }]),
            Err(PayFightError::Dues),
            "a share of {share_bps} basis points"
        );
    }
    assert_eq!(
        weigh(&[MemberDues {
            organization: OrganizationAccountId::from_bytes([0xEE; 32]),
            ..dues(SHOP_A)
        }]),
        Err(PayFightError::Dues),
        "an organization with no account"
    );
    assert_eq!(
        weigh(&[MemberDues {
            members: BTreeSet::from([engine::FinalDemandPrincipalId::from_bytes([0xEE; 32])]),
            ..dues(SHOP_A)
        }]),
        Ok(None),
        "a member the state does not hold is ordered nothing"
    );
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            PayFightWeighings::Off,
            &reading,
            &PayFightAsked {
                calls: &[],
                funds: &[],
                dues: &[dues(SHOP_A)],
                ..PayFightAsked::default()
            }
        )
        .map(|weighed| weighed.orders),
        Ok(None),
        "off, no dues are ordered"
    );
}

#[test]
fn a_fund_with_no_call_or_no_account_is_refused() {
    let period = with_fund(1_000);
    let closed = support::close(&period, &PeriodOrders::none(1)).expect("the close");
    let reading = PayFightReading {
        period: 1,
        state: &closed.transition.state,
        income: &closed.transition.income,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &[],
        fund_payments: &[],
        wear: &closed.wear,
        sold_from_stock: &closed.sold_from_stock,
    };
    let book = PayFightBook::default();
    let on = PayFightWeighings::On;
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            on,
            &reading,
            &PayFightAsked {
                calls: &[call(SHOP_A, 1)],
                funds: &[fund(FARM_A)],
                dues: &[],
                ..PayFightAsked::default()
            }
        ),
        Err(PayFightError::Funds),
        "a fund pays only where its call stands"
    );
    let unknown = StrikeFund {
        organization: OrganizationAccountId::from_bytes([41; 32]),
        ..fund(SHOP_A)
    };
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            on,
            &reading,
            &PayFightAsked {
                calls: &[call(SHOP_A, 1)],
                funds: &[unknown],
                dues: &[],
                ..PayFightAsked::default()
            }
        ),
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
        income: &closed.transition.income,
        member_labor_use: &closed.transition.member_labor_use,
        withheld: &withheld,
        fund_payments: &[],
        wear: &closed.wear,
        sold_from_stock: &closed.sold_from_stock,
    };
    let book = PayFightBook::default();
    let on = PayFightWeighings::On;
    let (farm, shop) = (call(FARM_A, 1), call(SHOP_A, 1));
    let mut calls = vec![farm, shop];
    calls.sort();
    calls.reverse();
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            on,
            &reading,
            &PayFightAsked {
                calls: &calls,
                funds: &[],
                dues: &[],
                ..PayFightAsked::default()
            }
        ),
        Err(PayFightError::Calls)
    );
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            on,
            &reading,
            &PayFightAsked {
                calls: &[call(FARM_A, 0)],
                funds: &[],
                dues: &[],
                ..PayFightAsked::default()
            }
        ),
        Err(PayFightError::Calls)
    );
    let unknown = StrikeCall {
        unit_id: UnitId::from_bytes([200; 32]),
        ..farm
    };
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            on,
            &reading,
            &PayFightAsked {
                calls: &[unknown],
                funds: &[],
                dues: &[],
                ..PayFightAsked::default()
            }
        ),
        Err(PayFightError::NoWage {
            site_id: FARM_A.site_id()
        })
    );
    let stale = PayFightReading {
        period: 2,
        ..reading
    };
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            on,
            &stale,
            &PayFightAsked {
                calls: &[farm],
                funds: &[],
                dues: &[],
                ..PayFightAsked::default()
            }
        ),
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

/// The hours `workplace`'s waged people worked in a closed period.
fn hours_worked(closed: &Closed, workplace: Workplace) -> u64 {
    closed
        .transition
        .member_labor_use
        .iter()
        .filter(|row| {
            row.site_id == workplace.site_id()
                && matches!(row.compensation, engine::LaborCompensation::Wage(_))
        })
        .map(|row| row.attended_hours)
        .sum()
}

#[test]
fn a_call_put_after_a_part_stoppage_asks_on_the_hours_worked_before_it() {
    // PF7: what is asked is "the rise, on the hours the workplace worked in the period before the stoppage". The
    // first period closes with nobody out. In the second, half the shop's hours are withheld, and a call is put
    // at its close: its ask is on the first period's hours, not on the struck period's few.
    let opening = support::opening(&support::fund_world());
    let first = support::close(&opening, &PeriodOrders::none(opening.state.period))
        .expect("the first close");
    let weighed = weigh(
        &PayFightBook::default(),
        PayFightWeighings::On,
        &first,
        &[],
        &[],
    );
    let before = hours_worked(&first, SHOP_A);
    let second = support::next(&opening, &first);
    let orders = PeriodOrders {
        withheld: vec![WithheldOrder {
            member_id: SHOP_A.member_id(),
            share_bps: 5_000,
        }],
        ..PeriodOrders::none(second.state.period)
    };
    let struck = support::close(&second, &orders).expect("the close takes the order");
    assert!(
        withheld_of(&struck)
            .iter()
            .any(|row| row.site_id == SHOP_A.site_id() && row.withheld_hours > 0),
        "half the shop's hours are out"
    );
    let few = hours_worked(&struck, SHOP_A);
    assert!(
        few < before,
        "the struck period worked fewer hours: {few} against {before}"
    );
    let called = weigh(
        &weighed.book,
        PayFightWeighings::On,
        &struck,
        &[call(SHOP_A, 4)],
        &[],
    );
    let ask = called.book.asks()[&(SHOP_A.site_id(), ids::hours_unit())];
    assert_eq!(
        ask.hours_before, before,
        "the ask is on the mean hours of the periods with nothing withheld: here the first alone"
    );
    // The book keeps the bytes of the hours it asks on, and reads them back.
    let bytes = called.book.canonical_bytes().expect("the book's bytes");
    assert_eq!(PayFightBook::from_canonical_bytes(&bytes), Ok(called.book));
}

/// `closed` with `workplace`'s waged people idle: an unstruck close in which they worked no hours, as a workplace
/// that plans no production does.
fn idle(mut closed: Closed, workplace: Workplace) -> Closed {
    for row in &mut closed.transition.member_labor_use {
        if row.site_id == workplace.site_id() {
            row.attended_hours = 0;
        }
    }
    closed
}

#[test]
fn a_call_put_after_an_idle_close_asks_on_the_mean_of_the_year_not_on_nothing() {
    // The Director's ruling of 2026-12-14 (ADR349 R11): the ask is priced on the mean waged hours over the last
    // thirteen unstruck periods, the periods L reads, rounded up. As first built it read the last unstruck period
    // alone, so a close in which the shop worked no hours made a year of any ask nothing, and the employer gave way
    // at the first struck close that cost it anything.
    let opening = support::opening(&support::fund_world());
    let first = support::close(&opening, &PeriodOrders::none(opening.state.period))
        .expect("the first close");
    let worked = hours_worked(&first, SHOP_A);
    assert!(worked > 0);
    let book = weigh(
        &PayFightBook::default(),
        PayFightWeighings::On,
        &first,
        &[],
        &[],
    )
    .book;
    let second = support::next(&opening, &first);
    let idle_close = idle(
        support::close(&second, &PeriodOrders::none(second.state.period)).expect("the close"),
        SHOP_A,
    );
    assert_eq!(
        hours_worked(&idle_close, SHOP_A),
        0,
        "the shop worked nothing"
    );
    assert!(
        withheld_of(&idle_close).is_empty(),
        "and nothing was withheld"
    );
    let called = weigh(
        &book,
        PayFightWeighings::On,
        &idle_close,
        &[call(SHOP_A, 4)],
        &[],
    );
    let ask = called.book.asks()[&(SHOP_A.site_id(), ids::hours_unit())];
    assert_eq!(
        ask.hours_before,
        worked.div_ceil(2),
        "the mean of {worked} hours and none, rounded up"
    );
    let rise = ask.asked_rate.checked_sub(ask.rate_before).expect("a rise");
    assert!(
        engine::year_of_ask(rise, ask.hours_before).expect("a year")
            > Currency::from_micro_units(0)
    );
    // The book keeps one row of hours for each unstruck period and reads them back.
    let bytes = called.book.canonical_bytes().expect("the book's bytes");
    assert_eq!(PayFightBook::from_canonical_bytes(&bytes), Ok(called.book));
}

#[test]
fn a_call_where_no_unstruck_period_is_kept_is_not_priced_until_one_is() {
    // Half the shop's hours are withheld in the very first period, so the book holds no unstruck period of the
    // shop: a call put at that close has no hours to price its ask on (ADR349 R11). It fixes no ask, and nobody is
    // asked to stop. At the next close, an unstruck one, the call standing is priced on that period's hours.
    let opening = support::opening(&support::fund_world());
    let orders = PeriodOrders {
        withheld: vec![WithheldOrder {
            member_id: SHOP_A.member_id(),
            share_bps: 5_000,
        }],
        ..PeriodOrders::none(opening.state.period)
    };
    let struck = support::close(&opening, &orders).expect("the close takes the order");
    let shop = (SHOP_A.site_id(), ids::hours_unit());
    let refused = weigh(
        &PayFightBook::default(),
        PayFightWeighings::On,
        &struck,
        &[call(SHOP_A, 4)],
        &[],
    );
    assert_eq!(refused.book.hours_before(shop.0, shop.1), Ok(None));
    assert!(refused.book.asks().is_empty(), "the call is not priced");
    assert!(refused.orders.is_none(), "and nothing is ordered");
    let next = support::next(&opening, &struck);
    let unstruck =
        support::close(&next, &PeriodOrders::none(next.state.period)).expect("the close");
    let priced = weigh(
        &refused.book,
        PayFightWeighings::On,
        &unstruck,
        &[call(SHOP_A, 4)],
        &[],
    );
    assert_eq!(
        priced.book.asks()[&shop].hours_before,
        hours_worked(&unstruck, SHOP_A)
    );
}
