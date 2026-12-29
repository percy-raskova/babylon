//! Someone taken off the job and fed by an organization (ADR505): their hours are gone from the workplace and unpaid,
//! their keep comes from the organization's account before any strike pay, and no count of a strike reads them.

use super::support::{self, Closed, Period, Refused, ORGANIZATION};
use babylon_circuit_worlds::{Household, Kind, Place, Workplace};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, AccountId, CashTransferPurpose, CircuitAccounting, FinalDemandPrincipalId,
    FundPaymentOrder, MemberLaborUseReceipt, MoneyTransferPurpose, OffTheJobOrder,
    OffTheJobReceipt, OrderReceipt, OrderedCloseError, PeriodOrderError, PeriodOrders,
    StaffingMemberId, WithheldOrder,
};

const FARM_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};

/// The hours of the one who is fed.
const HOURS: u64 = 8;

fn workers() -> FinalDemandPrincipalId {
    Household::Workers(FARM_A).principal()
}

/// Period 1 of the fund world, with the organization holding `cash`.
fn funded(cash: Currency) -> Period {
    let mut period = support::opening(&support::fund_world());
    period.state = support::with_organization(&period.state, ORGANIZATION, cash);
    period
}

fn fed(keep: Currency) -> OffTheJobOrder {
    OffTheJobOrder {
        organization: ORGANIZATION,
        person: [1; 32],
        member_id: FARM_A.member_id(),
        hours: HOURS,
        keep,
    }
}

fn feeding(rows: Vec<OffTheJobOrder>) -> PeriodOrders {
    PeriodOrders {
        off_the_job: rows,
        ..PeriodOrders::none(1)
    }
}

fn member_use(closed: &Closed, member: StaffingMemberId) -> &MemberLaborUseReceipt {
    closed
        .transition
        .member_labor_use
        .iter()
        .find(|row| row.member_id == member)
        .expect("the member's use of the period")
}

fn refused(period: &Period, orders: &PeriodOrders) -> Option<PeriodOrderError> {
    match support::close(period, orders) {
        Err(Refused::Close(OrderedCloseError::Order(error))) => Some(error),
        _ => None,
    }
}

fn on_the_rolls(period: &Period) -> u64 {
    let CircuitAccounting::Monetary(economy) = &period.state.accounting else {
        panic!("the world holds money");
    };
    economy
        .member_labor
        .iter()
        .find(|row| row.member_id == FARM_A.member_id() && row.period == 1)
        .expect("a labor row")
        .available_hours
}

#[test]
fn their_hours_leave_the_workplace_and_their_keep_comes_from_the_organization() {
    let keep = support::dollars(500);
    let period = funded(support::dollars(800));
    let rolls = on_the_rolls(&period);
    assert!(rolls > HOURS);
    let closed = support::close(&period, &feeding(vec![fed(keep)])).expect("the close");
    assert_eq!(
        member_use(&closed, FARM_A.member_id()).available_hours,
        rolls - HOURS
    );
    let [OrderReceipt::OffTheJob(receipt)] = closed.transition.orders.as_slice() else {
        panic!("one receipt: {:?}", closed.transition.orders);
    };
    assert_eq!(
        *receipt,
        OffTheJobReceipt {
            period: 1,
            order: fed(keep),
            site_id: FARM_A.site_id(),
            household: workers(),
            hours: HOURS,
            transfer_ordinal: receipt.transfer_ordinal,
        }
    );
    assert_eq!(
        engine::off_the_job_of(&closed.transition.orders),
        vec![*receipt]
    );
    let paid = &closed.transition.money_transfers
        [usize::try_from(receipt.transfer_ordinal.expect("a keep")).expect("small")];
    assert_eq!(
        (paid.purpose, paid.credit.delta),
        (
            MoneyTransferPurpose::Cash(CashTransferPurpose::MutualAid),
            keep
        )
    );
    assert_eq!(
        support::cash(
            &closed.transition.state,
            AccountId::Organization(ORGANIZATION)
        ),
        support::dollars(300)
    );
    // Those hours earn no wage: the keep is in its place.
    let plain = support::close(&period, &PeriodOrders::none(1)).expect("the close");
    let accrued = |closed: &Closed| {
        member_use(closed, FARM_A.member_id())
            .accrued_wages
            .micro_units()
    };
    assert!(accrued(&closed) <= accrued(&plain));
}

#[test]
fn nobody_takes_more_hours_off_the_job_than_their_group_has_there() {
    let period = funded(support::dollars(800));
    let rolls = on_the_rolls(&period);
    let order = OffTheJobOrder {
        hours: rolls + 1,
        ..fed(support::dollars(500))
    };
    let closed = support::close(&period, &feeding(vec![order])).expect("the close");
    let receipts = engine::off_the_job_of(&closed.transition.orders);
    assert_eq!(receipts.len(), 1);
    assert_eq!(receipts[0].hours, rolls);
    assert_eq!(
        member_use(&closed, FARM_A.member_id()).available_hours,
        0,
        "none of their hours are left"
    );
}

/// A workplace on strike with somebody off the job: the strike is counted on the hours of those on it, and the hours of
/// the one who is fed are in no count of it.
#[test]
fn a_strike_beside_them_counts_only_those_on_the_job() {
    let period = funded(support::dollars(800));
    let rolls = on_the_rolls(&period);
    let orders = PeriodOrders {
        withheld: vec![WithheldOrder {
            member_id: FARM_A.member_id(),
            share_bps: 10_000,
        }],
        ..feeding(vec![fed(support::dollars(500))])
    };
    let closed = support::close(&period, &orders).expect("the close");
    let struck: Vec<(u64, u64)> = closed
        .transition
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::Withheld(row) => Some((row.rolls_hours, row.withheld_hours)),
            _ => None,
        })
        .collect();
    assert_eq!(struck, [(rolls - HOURS, rolls - HOURS)]);
    assert_eq!(
        member_use(&closed, FARM_A.member_id()).available_hours,
        0,
        "nobody of theirs is at work"
    );
}

#[test]
fn an_order_to_feed_somebody_is_checked_like_any_other() {
    let period = funded(support::dollars(800));
    let no_hours = OffTheJobOrder {
        hours: 0,
        ..fed(support::dollars(1))
    };
    assert_eq!(
        refused(&period, &feeding(vec![no_hours])),
        Some(PeriodOrderError::NoHours {
            member_id: FARM_A.member_id()
        })
    );
    assert_eq!(
        refused(&period, &feeding(vec![fed(support::dollars(-1))])),
        Some(PeriodOrderError::PaymentNotPositive)
    );
    let unknown = StaffingMemberId::from_bytes([99; 32]);
    let nobody = OffTheJobOrder {
        member_id: unknown,
        ..fed(support::dollars(1))
    };
    assert_eq!(
        refused(&period, &feeding(vec![nobody])),
        Some(PeriodOrderError::UnknownMember(unknown))
    );
    let twice = fed(support::dollars(1));
    assert_eq!(
        refused(&period, &feeding(vec![twice, twice])),
        Some(PeriodOrderError::NotCanonical)
    );
    // The keep and the strike pay come out of one account.
    let both = PeriodOrders {
        fund_payments: vec![FundPaymentOrder {
            organization: ORGANIZATION,
            household: workers(),
            amount: support::dollars(301),
        }],
        ..feeding(vec![fed(support::dollars(500))])
    };
    assert_eq!(
        refused(&period, &both),
        Some(PeriodOrderError::FundShort {
            organization: ORGANIZATION,
            cash: support::dollars(800),
            ordered: support::dollars(801),
        })
    );
}

#[test]
fn the_digest_names_who_is_fed_and_is_the_old_one_where_nobody_is() {
    let digest = |orders: &PeriodOrders| engine::period_orders_digest(orders).expect("a digest");
    let fed_one = digest(&feeding(vec![fed(support::dollars(5))]));
    assert_ne!(fed_one, digest(&PeriodOrders::none(1)));
    assert_ne!(fed_one, digest(&feeding(vec![fed(support::dollars(6))])));
    let longer = OffTheJobOrder {
        hours: HOURS + 1,
        ..fed(support::dollars(5))
    };
    assert_ne!(fed_one, digest(&feeding(vec![longer])));
}

/// Somebody looking for work is off the job and paid nothing by anyone.
#[test]
fn somebody_with_no_keep_is_off_the_job_and_no_money_moves() {
    let period = funded(support::dollars(800));
    let rolls = on_the_rolls(&period);
    let closed =
        support::close(&period, &feeding(vec![fed(support::dollars(0))])).expect("the close");
    assert_eq!(
        member_use(&closed, FARM_A.member_id()).available_hours,
        rolls - HOURS
    );
    let [receipt] = engine::off_the_job_of(&closed.transition.orders)[..] else {
        panic!("one receipt");
    };
    assert_eq!((receipt.hours, receipt.transfer_ordinal), (HOURS, None));
    assert_eq!(
        support::cash(
            &closed.transition.state,
            AccountId::Organization(ORGANIZATION)
        ),
        support::dollars(800)
    );
}

/// Two people of one group at one workplace are two orders, each with its own hours and keep.
#[test]
fn two_people_of_one_group_are_off_the_job_side_by_side() {
    let period = funded(support::dollars(800));
    let rolls = on_the_rolls(&period);
    let first = fed(support::dollars(50));
    let second = OffTheJobOrder {
        person: [2; 32],
        ..fed(support::dollars(0))
    };
    let closed = support::close(&period, &feeding(vec![first, second])).expect("the close");
    assert_eq!(
        member_use(&closed, FARM_A.member_id()).available_hours,
        rolls - 2 * HOURS
    );
    let rows = engine::off_the_job_of(&closed.transition.orders);
    assert_eq!(
        rows.iter()
            .map(|row| (row.order.person, row.transfer_ordinal.is_some()))
            .collect::<Vec<_>>(),
        vec![([1; 32], true), ([2; 32], false)]
    );
}
