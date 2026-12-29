//! Member shares in the weighings and the close (ADR348 R6): a few households of a household group that are an
//! organization's members decide apart from the rest of the group, are paid strike pay alone, withhold their own
//! hours exactly and pay dues on the pay of their own hours. Every dollar is still a transfer of the circuit.

use super::support::{self, Closed, Period, Refused};
use super::weighings::{self, NATIONAL_STEPS, SHOP_A};
use babylon_circuit_worlds::{ids, Kind, Place, Workplace};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, FinalDemandPrincipalId, HouseholdDecision, MemberDues, MemberShare,
    OrderReceipt, OrderedCloseError, OrganizationAccountId, PayFightAsked, PayFightBook,
    PayFightError, PayFightReading, PayFightWeighings, PeriodOrderError, PeriodOrders,
    ShareDuesOrder, StaffingMemberId, Stoppage, StrikeCall, StrikeFund, WageShareReceipt, Weighed,
    WithheldHoursOrder, WithheldOrder, STOPPAGE_SHARE_BPS,
};
use std::collections::BTreeSet;

/// `households` of the shop's people's four households, with `hours` of their forty hours a period.
fn share(households: u64, hours: u64) -> MemberShare {
    MemberShare {
        organization: support::ORGANIZATION,
        household: SHOP_A.workers().principal(),
        site_id: SHOP_A.site_id(),
        unit_id: ids::hours_unit(),
        households,
        group_households: 4,
        hours,
        dues_hours: hours,
    }
}

/// The organization's fund at the shop, with no household a member whole: it pays the share alone.
fn share_fund() -> StrikeFund {
    StrikeFund {
        site_id: SHOP_A.site_id(),
        unit_id: ids::hours_unit(),
        organization: support::ORGANIZATION,
        members: BTreeSet::new(),
    }
}

/// The organization's dues with no household a member whole: only its share pays.
fn share_dues() -> MemberDues {
    MemberDues {
        members: BTreeSet::new(),
        ..weighings::dues(SHOP_A)
    }
}

/// What a run weighs at each close.
#[derive(Clone, Copy)]
struct Asked {
    /// The steps of the call at the shop from the close of period 3; none for no call.
    steps: Option<u16>,
    funded: bool,
    with_dues: bool,
    share: MemberShare,
}

struct Step {
    closed: Closed,
    weighed: Weighed,
}

fn weigh_after(
    book: &PayFightBook,
    closed: &Closed,
    calls: &[StrikeCall],
    asked: &Asked,
) -> Result<Weighed, PayFightError> {
    let withheld = weighings::withheld_of(closed);
    let fund_payments = weighings::fund_payments_of(closed);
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
    let funds = if asked.funded && !calls.is_empty() {
        vec![share_fund()]
    } else {
        Vec::new()
    };
    let dues = if asked.with_dues {
        vec![share_dues()]
    } else {
        Vec::new()
    };
    engine::weigh_pay_fight(
        book,
        PayFightWeighings::On,
        &reading,
        &PayFightAsked {
            calls,
            funds: &funds,
            dues: &dues,
            payments: &[],
            shares: &[asked.share],
            off_the_job: &[],
        },
    )
}

/// `periods` closes from `opening`, each closed with the orders the weighing before it wrote.
fn run(opening: Period, periods: u64, asked: Asked) -> Vec<Step> {
    let mut period = opening;
    let mut book = PayFightBook::default();
    let mut orders = PeriodOrders::none(period.state.period);
    let mut steps = Vec::new();
    for number in 1..=periods {
        let closed = support::close(&period, &orders).expect("the close takes the orders");
        let calls: Vec<StrikeCall> = asked
            .steps
            .filter(|_| number >= 3)
            .map(|steps| weighings::call(SHOP_A, steps))
            .into_iter()
            .collect();
        let weighed = weigh_after(&book, &closed, &calls, &asked).expect("the weighings");
        book = weighed.book.clone();
        period = support::next(&period, &closed);
        orders = weighings::next_orders(&weighed, &period);
        steps.push(Step { closed, weighed });
    }
    steps
}

/// The shop's people's decisions at one close: the share's, then the rest's.
fn decided(step: &Step) -> Vec<(Option<u64>, Stoppage, Currency)> {
    step.weighed
        .decisions
        .iter()
        .filter(|row| row.household == SHOP_A.workers().principal())
        .map(|row: &HouseholdDecision| (row.members, row.stoppage, row.fund_pay))
        .collect()
}

fn orders_of(step: &Step) -> PeriodOrders {
    step.weighed.orders.clone().expect("the weighing ordered")
}

fn strike_pay(step: &Step) -> Currency {
    weighings::fund_payments_of(&step.closed)
        .iter()
        .fold(support::dollars(0), |sum, row| {
            sum.checked_add(row.order.amount).expect("a small sum")
        })
}

#[test]
fn a_member_share_stops_alone_on_its_strike_pay_and_withholds_exactly_its_own_hours() {
    // A call of three steps asks $0.75 an hour. The share's ten hours give up $100 a period, which the fund pays,
    // against a year of the ask on them of $97.50: it stops. The rest's thirty hours give up $300, unpaid, against
    // $292.50: they work. The share is out from period 4 while the fund lasts, and only its hours are withheld.
    let opening = weighings::with_fund(1_000);
    let money = weighings::total_money(&opening.state);
    let steps = run(
        opening,
        9,
        Asked {
            steps: Some(NATIONAL_STEPS),
            funded: true,
            with_dues: false,
            share: share(1, 10),
        },
    );
    let dollars = support::dollars;
    assert_eq!(
        decided(&steps[2]),
        vec![
            (Some(1), Stoppage::Stops, dollars(100)),
            (None, Stoppage::Works, dollars(0)),
        ]
    );
    let out = |step: &Step| {
        let shop = share(1, 10);
        step.weighed
            .book
            .share_is_out(shop.household, shop.site_id, shop.unit_id)
    };
    assert_eq!([&steps[1], &steps[2]].map(out), [false, true]);
    let orders = orders_of(&steps[2]);
    assert_eq!(
        orders.withheld_hours,
        vec![WithheldHoursOrder {
            member_id: SHOP_A.member_id(),
            hours: 10,
        }]
    );
    assert!(
        orders.withheld.is_empty(),
        "the rest's hours are not withheld"
    );
    let out = weighings::withheld_of(&steps[3].closed);
    assert_eq!(
        out.iter()
            .map(|row| (row.member_id, row.rolls_hours, row.withheld_hours))
            .collect::<Vec<_>>(),
        vec![(SHOP_A.member_id(), 40, 10)],
        "the close withholds the ten hours ordered of the forty on the rolls"
    );
    let worked = steps[3]
        .closed
        .transition
        .member_labor_use
        .iter()
        .find(|row| row.member_id == SHOP_A.member_id())
        .expect("the shop's people worked");
    assert_eq!((worked.available_hours, worked.attended_hours), (30, 30));
    assert_eq!(
        steps.iter().map(strike_pay).collect::<Vec<_>>(),
        [0, 0, 0, 100, 100, 100, 100, 100, 100].map(dollars),
        "the fund pays the share the pay of its own hours"
    );
    for (index, step) in steps.iter().enumerate() {
        assert_eq!(
            weighings::total_money(&step.closed.transition.state),
            money,
            "period {}: no money is made or lost",
            index + 1
        );
    }
}

#[test]
fn where_the_share_and_the_rest_both_stop_all_the_groups_hours_are_withheld() {
    // Four steps ask $1.00 an hour: a year of it on the rest's thirty hours is $390, more than their $300 a period,
    // and their savings let them go without, so both stop and all the group's hours are withheld. The shop's owners
    // lose more than a year of the ask in that one period and give way, and both counts start again.
    let mut opening = weighings::with_savings(SHOP_A, 100_000);
    opening.state = support::with_organization(
        &opening.state,
        support::ORGANIZATION,
        support::dollars(1_000),
    );
    let steps = run(
        opening,
        4,
        Asked {
            steps: Some(4),
            funded: true,
            with_dues: false,
            share: share(1, 10),
        },
    );
    let dollars = support::dollars;
    assert_eq!(
        decided(&steps[2]),
        vec![
            (Some(1), Stoppage::Stops, dollars(100)),
            (None, Stoppage::Stops, dollars(0)),
        ]
    );
    let both = orders_of(&steps[2]);
    assert_eq!(
        both.withheld,
        vec![WithheldOrder {
            member_id: SHOP_A.member_id(),
            share_bps: STOPPAGE_SHARE_BPS,
        }]
    );
    assert_eq!(both.withheld_hours, Vec::<WithheldHoursOrder>::new());
    assert_eq!(
        weighings::withheld_of(&steps[3].closed)
            .iter()
            .map(|row| row.withheld_hours)
            .collect::<Vec<_>>(),
        vec![40]
    );
    assert_eq!(steps[3].weighed.gave_way.len(), 1);
    let out = &steps[2].weighed.book;
    let after = &steps[3].weighed.book;
    for book in [out, after] {
        let bytes = book.canonical_bytes().expect("the book's bytes");
        assert_eq!(
            PayFightBook::from_canonical_bytes(&bytes).as_ref(),
            Ok(book),
            "a book reads back from its bytes, with a member share's count or without"
        );
    }
    assert_ne!(
        out.canonical_bytes(),
        after.canonical_bytes(),
        "the book keeps the share's hours out until the owners give way"
    );
}

#[test]
fn a_share_that_runs_short_of_strike_pay_counts_what_its_period_out_cost_it() {
    // The fund holds $250: two periods of the share's $100, then $50 of the third, which costs the share $50. With
    // $150 against a year of the ask on its ten hours, $97.50, the share goes back.
    let steps = run(
        weighings::with_fund(250),
        7,
        Asked {
            steps: Some(NATIONAL_STEPS),
            funded: true,
            with_dues: false,
            share: share(1, 10),
        },
    );
    let dollars = support::dollars;
    assert_eq!(
        steps.iter().map(strike_pay).collect::<Vec<_>>(),
        [0, 0, 0, 100, 100, 50, 0].map(dollars)
    );
    let share_rows: Vec<_> = steps
        .iter()
        .flat_map(|step| &step.weighed.decisions)
        .filter(|row| row.members == Some(1))
        .map(|row| (row.stoppage, row.cost_within_year))
        .collect();
    assert_eq!(
        share_rows,
        vec![
            (Stoppage::Stops, dollars(0)),
            (Stoppage::Stops, dollars(0)),
            (Stoppage::Stops, dollars(0)),
            (Stoppage::Works, dollars(50)),
            (Stoppage::Works, dollars(50)),
        ]
    );
}

fn wage_shares_of(closed: &Closed) -> Vec<WageShareReceipt> {
    closed
        .transition
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::WageShare(share) => Some(*share),
            _ => None,
        })
        .collect()
}

#[test]
fn a_member_share_pays_dues_on_the_pay_of_its_own_hours_and_none_while_out() {
    // The shop's people are paid $400 for forty hours, $320 after the tax on wages. The share's ten hours are $100
    // of it, $80 after the tax; its dues are two percent of that, $1.60. The rest owes nothing.
    let opening = weighings::with_fund(1_000);
    let money = weighings::total_money(&opening.state);
    let steps = run(
        opening,
        5,
        Asked {
            steps: Some(NATIONAL_STEPS),
            funded: true,
            with_dues: true,
            share: share(1, 10),
        },
    );
    let dollars = support::dollars;
    let ordered = orders_of(&steps[0]);
    assert_eq!(
        ordered.share_dues,
        vec![ShareDuesOrder {
            payer: SHOP_A.workers().principal(),
            organization: support::ORGANIZATION,
            member_id: SHOP_A.member_id(),
            hours: 10,
            share_bps: 200,
        }]
    );
    assert!(
        ordered.wage_shares.is_empty(),
        "no household pays dues on its whole pay"
    );
    let taken = wage_shares_of(&steps[1].closed);
    assert_eq!(taken.len(), 1);
    assert_eq!(
        (taken[0].net_wages, taken[0].amount),
        (dollars(80), Currency::from_micro_units(1_600_000))
    );
    let transfer = &steps[1].closed.transition.money_transfers
        [taken[0].transfer_ordinal.expect("money moved") as usize];
    assert_eq!(transfer.credit.delta, Currency::from_micro_units(1_600_000));
    // The weighing of period 3 puts the share out: it is ordered no dues for period 4, and pays none in it.
    assert_eq!(
        orders_of(&steps[2]).share_dues,
        Vec::<ShareDuesOrder>::new()
    );
    assert_eq!(
        wage_shares_of(&steps[3].closed),
        Vec::<WageShareReceipt>::new()
    );
    for step in &steps {
        assert_eq!(weighings::total_money(&step.closed.transition.state), money);
    }
}

/// A share whose households a force holds owes dues only on the hours of those it does not hold (the Director's
/// ruling of 2026-12-16): with six of its ten hours held it owes on four, and held whole it owes nothing. Every
/// dollar is still a transfer of the circuit.
#[test]
fn a_held_part_of_a_member_share_pays_no_dues() {
    let opening = weighings::with_fund(1_000);
    let money = weighings::total_money(&opening.state);
    let asked = |dues_hours| Asked {
        steps: None,
        funded: false,
        with_dues: true,
        share: MemberShare {
            dues_hours,
            ..share(1, 10)
        },
    };
    let part = run(opening, 2, asked(4));
    assert_eq!(
        orders_of(&part[0]).share_dues,
        vec![ShareDuesOrder {
            payer: SHOP_A.workers().principal(),
            organization: support::ORGANIZATION,
            member_id: SHOP_A.member_id(),
            hours: 4,
            share_bps: 200,
        }]
    );
    // Four of the shop's hours are $40, $32 after the tax on wages; two percent of that is 64 cents.
    let taken = wage_shares_of(&part[1].closed);
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].amount, Currency::from_micro_units(640_000));
    let held = run(weighings::with_fund(1_000), 2, asked(0));
    assert!(
        held[0]
            .weighed
            .orders
            .as_ref()
            .is_none_or(|orders| orders.share_dues.is_empty()),
        "a share held whole is ordered no dues"
    );
    assert_eq!(
        wage_shares_of(&held[1].closed),
        Vec::<WageShareReceipt>::new()
    );
    for step in part.iter().chain(&held) {
        assert_eq!(weighings::total_money(&step.closed.transition.state), money);
    }
}

#[test]
fn member_shares_out_of_order_empty_whole_or_past_their_groups_hours_are_refused() {
    let period = weighings::with_fund(1_000);
    let closed = support::close(&period, &PeriodOrders::none(1)).expect("the close");
    let book = PayFightBook::default();
    let asked = |share: MemberShare| Asked {
        steps: None,
        funded: false,
        with_dues: false,
        share,
    };
    assert_eq!(
        weigh_after(&book, &closed, &[], &asked(share(0, 10))).map(|_| ()),
        Err(PayFightError::Shares),
        "a share of no household"
    );
    let whole = Asked {
        with_dues: true,
        ..asked(share(1, 10))
    };
    let withheld = weighings::withheld_of(&closed);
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
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            PayFightWeighings::On,
            &reading,
            &PayFightAsked {
                dues: &[weighings::dues(SHOP_A)],
                shares: &[whole.share],
                ..PayFightAsked::default()
            },
        )
        .map(|_| ()),
        Err(PayFightError::Shares),
        "a household that pays dues whole is not also a share"
    );
    let other = MemberShare {
        household: FinalDemandPrincipalId::from_bytes([0x01; 32]),
        ..share(1, 10)
    };
    let mut reversed = [share(1, 10), other];
    reversed.sort_by_key(|row| row.household);
    reversed.reverse();
    assert_eq!(
        engine::weigh_pay_fight(
            &book,
            PayFightWeighings::On,
            &reading,
            &PayFightAsked {
                shares: &reversed,
                ..PayFightAsked::default()
            },
        )
        .map(|_| ()),
        Err(PayFightError::Shares),
        "shares out of household order"
    );
    let calls = [weighings::call(SHOP_A, 1)];
    assert_eq!(
        weigh_after(&book, &closed, &calls, &asked(share(1, 41))).map(|_| ()),
        Err(PayFightError::Shares),
        "a share with more hours than its group has there"
    );
    let owing = MemberShare {
        dues_hours: 11,
        ..share(1, 10)
    };
    assert_eq!(
        weigh_after(&book, &closed, &[], &asked(owing)).map(|_| ()),
        Err(PayFightError::Shares),
        "a share that owes dues on more hours than it has"
    );
    let unknown = MemberShare {
        organization: OrganizationAccountId::from_bytes([0xee; 32]),
        ..share(1, 10)
    };
    assert_eq!(
        weigh_after(&book, &closed, &[], &asked(unknown)).map(|_| ()),
        Err(PayFightError::Shares),
        "a share of an organization with no account"
    );
}

/// The farm of the shop's place: the shop's people have a member there too, with no one in it at the opening.
const FARM_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};

/// Two percent dues on `hours` of the shop's people's hours through `member_id`.
fn dues_through(member_id: StaffingMemberId, hours: u64) -> ShareDuesOrder {
    ShareDuesOrder {
        payer: SHOP_A.workers().principal(),
        organization: support::ORGANIZATION,
        member_id,
        hours,
        share_bps: 200,
    }
}

/// The shop's people with a member share at the shop and one at the farm (ADR360 R5): one group, two workplaces,
/// each share owing dues on the pay of its own hours there. The orders come in order of payer, organization and
/// member; so do the receipts of the shares taken, one for each order, the pay of each share's own hours apart.
#[test]
fn a_group_with_shares_at_two_workplaces_pays_dues_on_each_in_member_order() {
    let period = weighings::with_fund(1_000);
    let money = weighings::total_money(&period.state);
    let at_shop = dues_through(SHOP_A.member_id(), 10);
    let at_farm = dues_through(FARM_A.pair_member_id(SHOP_A), 5);
    assert!(at_shop.member_id < at_farm.member_id);
    let orders = |share_dues: Vec<ShareDuesOrder>| PeriodOrders {
        share_dues,
        ..PeriodOrders::none(1)
    };
    let closed = support::close(&period, &orders(vec![at_shop, at_farm]))
        .unwrap_or_else(|refused| panic!("the close takes both shares' dues: {refused:?}"));
    let taken = wage_shares_of(&closed);
    let dollars = support::dollars;
    assert_eq!(
        taken
            .iter()
            .map(|row| (
                row.order.payer,
                row.order.organization,
                row.net_wages,
                row.amount
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                at_shop.payer,
                at_shop.organization,
                dollars(80),
                Currency::from_micro_units(1_600_000)
            ),
            // No one works the farm's member: its share's hours earned nothing, so it owes nothing.
            (at_farm.payer, at_farm.organization, dollars(0), dollars(0)),
        ]
    );
    assert_eq!(weighings::total_money(&closed.transition.state), money);
    // Out of member order, or one member twice, the orders are not canonical.
    for share_dues in [vec![at_farm, at_shop], vec![at_shop, at_shop]] {
        assert_eq!(
            support::close(&period, &orders(share_dues)).map(|_| ()),
            Err(Refused::Close(OrderedCloseError::Order(
                PeriodOrderError::NotCanonical
            )))
        );
    }
}
