//! The same treasury pays cadre before the crew that stops work. One micro-unit
//! below two full payments, only one person can live off the organization.
use std::collections::BTreeSet;

use super::organization_workplace::{self, Reading};
use super::organize_at_tests::{self, DonorsSlice, FULL_TIME};
use super::pay_fight::{self, PayFightAsks, PayFightReceipts};
use super::pay_fight_tests;
use super::tests::agency_control;
use super::{MaterialTickReceipts, MaterialWorldError, PayFightRegister, StrikeForecastReceipts};
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, CircuitAccounting, ForecastReading, PlaceMoveReceipt,
    PublicBudget, PublicSpendingRule, StaffingMemberBinding, StaffingMemberId,
    StaffingMemberReceipt, StaffingPoolId, StockCover,
};
use babylon_practice_contract::{
    OrganizationMemberId, OrganizationOffTheJobFacts, OrganizerStrikeCall,
};

/// The paid world's second close, with four donor households working 160 hours
/// each and an eight-step call at their employer. The roster takes two off the job.
fn close(cash: i128) -> MaterialTickReceipts {
    let (config, mut state) = organize_at_tests::organized(DonorsSlice::Member);
    let ids = organize_at_tests::with_cadre_off_the_job(
        &mut state,
        config.controlled_actor_id,
        [FULL_TIME, FULL_TIME],
    );
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 8,
        called_period: 1,
        workplace: Some(pay_fight_tests::terms()),
        line: None,
    });
    let (catalog, transition, receipts) = organize_at_tests::first_close_with_cash(cash);
    let mut opening = transition.state;
    // Turn on the receipt family that records orders, without adding public spending.
    let CircuitAccounting::Monetary(economy) = &mut opening.accounting else {
        panic!("the paid world keeps money");
    };
    let AccountId::Public(public_account) = agency_control::public() else {
        panic!("the world's public account");
    };
    economy.financial.public_budgets.push(PublicBudget {
        public_account,
        period_cap: agency_control::money(0),
        cash_floor: agency_control::money(0),
        rule: PublicSpendingRule::CashInProportion,
    });
    let shares = pay_fight::member_shares(
        &config,
        &state,
        &opening,
        &receipts.workers,
        &BTreeSet::new(),
    )
    .expect("the shares");
    assert_eq!(shares.len(), 1);
    assert_eq!((shares[0].households, shares[0].hours), (2, 320));
    let off_the_job =
        pay_fight::off_the_job_orders(&config, &state, &opening, &receipts.workers, &[])
            .expect("the orders");
    let asks = PayFightAsks {
        shares,
        off_the_job,
        ..PayFightAsks::of(&config, &state)
    };
    let (next, _) = pay_fight::weigh(&PayFightRegister::opening(), 1, &opening, &receipts, &asks)
        .expect("the weighings");
    let saved = pay_fight::encode(&next, 1).expect("save the orders");
    let resumed = pay_fight::decode(&saved, 1).expect("restore the orders");
    let orders = resumed.orders().expect("orders");
    let closed = organize_at_tests::close_with(&catalog, &opening, orders);
    assert_eq!(
        closed,
        organize_at_tests::close_with(&catalog, &opening, next.orders().expect("live orders"))
    );
    assert_eq!(
        organize_at_tests::total(&closed.state),
        organize_at_tests::total(&opening)
    );
    assert_eq!(
        agency_control::cash(&opening, agency_control::organization()),
        cash
    );
    assert_eq!(
        agency_control::cash(&closed.state, agency_control::organization()),
        0
    );

    let bytes = super::encode_material_receipts(&catalog, 2, &closed).expect("record the period");
    let recorded = super::decode_material_receipts(&bytes).expect("read the period");
    let read =
        PayFightReceipts::of(&catalog, &closed, &orders.share_dues).expect("the paid receipts");
    assert_eq!(recorded.off_the_job, read.off_the_job);
    assert_eq!(recorded.fund_payments, read.fund_payments);
    check_meeting(
        &recorded,
        ids,
        &Reading {
            state: &closed.state,
            period: 2,
            config: &config,
            opening: &state,
            call: state.strike_call,
            receipts: &read,
            book: resumed.book(),
            organized_at: None,
        },
    );
    recorded
}

fn check_meeting(
    recorded: &MaterialTickReceipts,
    ids: [OrganizationMemberId; 2],
    reading: &Reading<'_>,
) {
    let facts = organization_workplace::facts(reading).expect("the meeting's facts");
    let meeting = facts.workplace();
    assert_eq!(recorded.off_the_job.len(), 2);
    for (id, row) in ids.into_iter().zip(&recorded.off_the_job) {
        assert_eq!(row.order.person, id.to_bytes());
        assert_eq!(row.hours, 160);
        let member = meeting
            .slices
            .iter()
            .find(|fact| fact.member == id)
            .expect("a cadre");
        assert_eq!(member.pay_per_period_micros, 0);
        assert_eq!(
            member.off_the_job,
            Some(OrganizationOffTheJobFacts {
                hours: 160,
                keep_micros: row.order.keep.micro_units()
            })
        );
    }
    let benefits = meeting
        .strike_pay
        .iter()
        .map(|row| {
            assert!(!ids.contains(&row.member));
            row.benefit.money_micros
        })
        .collect::<Vec<_>>();
    assert_eq!(
        benefits,
        recorded
            .fund_payments
            .iter()
            .map(|row| row.order.amount.micro_units())
            .collect::<Vec<_>>()
    );
}

/// The actual second period with one paid and one unfunded cadre.
pub(crate) fn one_paid() -> MaterialTickReceipts {
    let keep = organize_at_tests::slice_strike_pay().micro_units();
    let saved = close(2 * keep - 1);
    let [paid, unpaid] = saved.off_the_job.as_slice() else {
        panic!("two away from the job");
    };
    assert_eq!(paid.order.keep.micro_units(), keep);
    assert!(paid.transfer_ordinal.is_some());
    assert_eq!(unpaid.order.keep.micro_units(), 0);
    assert!(unpaid.transfer_ordinal.is_none());
    let [fund] = saved.fund_payments.as_slice() else {
        panic!("the crew got the balance");
    };
    assert_eq!(fund.order.amount.micro_units(), keep - 1);
    assert_eq!(fund.order.household, agency_control::donor());
    let [out] = saved.withheld.as_slice() else {
        panic!("one crew stopped");
    };
    assert_eq!(
        (out.period, out.rolls_hours, out.withheld_hours),
        (2, 320, 320)
    );
    assert_eq!(out.payee, agency_control::donor());
    let labor = saved
        .member_labor_use
        .iter()
        .find(|row| row.member_id == out.member_id)
        .expect("the crew's labor receipt");
    assert_eq!(
        (
            labor.available_hours,
            labor.attended_hours,
            labor.accrued_wages.micro_units()
        ),
        (0, 0, 0)
    );
    assert_eq!(saved.wage_shares, []);
    saved
}

#[test]
fn when_the_fund_exactly_covers_both_cadre_nothing_is_left_for_strike_pay() {
    let keep = organize_at_tests::slice_strike_pay().micro_units();
    let saved = close(2 * keep);
    assert!(saved
        .off_the_job
        .iter()
        .all(|row| row.order.keep.micro_units() == keep && row.transfer_ordinal.is_some()));
    assert_eq!(saved.fund_payments, []);
    assert_eq!(saved.withheld[0].withheld_hours, 320);
}

/// A worker group at the employer and its reserve at a second workplace.
/// These are the decisions before any move, as the staffing receipts record them.
fn crew(site: u8, employed: u64, looking: u64) -> StaffingMemberReceipt {
    let row = StaffingMemberReceipt {
        period: 1,
        pool_id: StaffingPoolId::from_bytes([site; 32]),
        site_id: agency_control::site(site),
        unit_id: agency_control::unit(90),
        member: StaffingMemberBinding::from_living_force(
            StaffingMemberId::from_bytes([site; 32]),
            agency_control::donor(),
            "county:26163".parse().expect("a county"),
            employed + looking,
        ),
        hours_per_person: 160,
        opening_employed: employed,
        opening_reserve: looking,
        hires: 0,
        separations: 0,
        closing_employed: employed,
        closing_reserve: looking,
        next_opening_hours: employed * 160,
    };
    row.validate().expect("the staffing decision balances");
    row
}

fn transfer(
    from: &StaffingMemberReceipt,
    host: &StaffingMemberReceipt,
    persons: u64,
) -> AdjustmentReceipt {
    AdjustmentReceipt::PlaceMove(PlaceMoveReceipt {
        period: 1,
        host_pool: host.pool_id,
        host_member: host.member.member_id(),
        from_pool: from.pool_id,
        from_member: from.member.member_id(),
        household_id: agency_control::donor(),
        persons,
        covered_age: None,
    })
}

#[test]
fn transfers_supply_the_same_crew_to_the_strike_forecast_and_the_next_orders() {
    let (catalog, mut transition, _) = organize_at_tests::first_close_with_cash(20_000_000_000);
    // The hand-built world does not staff its sites. Supply the same two
    // staffing decisions to the transition and the forecast's typed input.
    let bytes = super::encode_material_receipts(&catalog, 1, &transition).expect("the first close");
    let mut read = super::decode_material_receipts(&bytes).expect("the period");
    let (config, mut state) = organize_at_tests::organized(DonorsSlice::Member);
    let ids = organize_at_tests::with_cadre_off_the_job(
        &mut state,
        config.controlled_actor_id,
        [FULL_TIME, None],
    );
    for arrivals in [0, 1, 4] {
        let host = crew(agency_control::EMPLOYER, 4 - arrivals, 0);
        let from = crew(agency_control::RETAILER, 1, arrivals);
        transition.adjustments.clear();
        if arrivals > 0 {
            transition
                .adjustments
                .push(transfer(&from, &host, arrivals));
        }
        transition.staffing_members = vec![host, from];
        read.staffing_members
            .clone_from(&transition.staffing_members);
        read.adjustments.clone_from(&transition.adjustments);
        let forecast = StrikeForecastReceipts::of(&read);
        let crews = forecast.workers().expect("the forecast has crews");
        let weighed = PayFightReceipts::of(&catalog, &transition, &[]).expect("the pay fight");
        assert_eq!(crews, weighed.workers.as_slice());
        assert_eq!((crews[0].workers, crews[1].workers), (4, 1));
        assert_eq!(read.staffing_members[0].closing_employed, 4 - arrivals);
        let CircuitAccounting::Monetary(economy) = &transition.state.accounting else {
            panic!("the paid world");
        };
        let capacity = economy
            .member_labor
            .iter()
            .find(|row| {
                row.period == transition.state.period && row.member_id == crews[0].member_id
            })
            .expect("the employer's next period");
        assert_eq!(
            crews[0].workers * crews[0].hours_per_worker,
            capacity.available_hours
        );
        let orders = pay_fight::off_the_job_orders(
            &config,
            &state,
            &transition.state,
            &weighed.workers,
            &[],
        )
        .expect("one paid cadre");
        assert_eq!(orders.len(), 1);
        assert_eq!(orders[0].person, ids[0].to_bytes());
        assert_eq!(orders[0].keep, organize_at_tests::slice_strike_pay());
        let shares =
            pay_fight::member_shares(&config, &state, &transition.state, crews, &BTreeSet::new())
                .expect("the crew on the job");
        assert_eq!(shares.len(), 1);
        assert_eq!(
            (orders[0].hours, shares[0].hours, shares[0].dues_hours),
            (160, 480, 480)
        );
        // Price an actual call after the first close has established its pay history.
        let asks = PayFightAsks {
            shares,
            off_the_job: orders,
            ..PayFightAsks::of(&config, &state)
        };
        let (next, _) = pay_fight::weigh(
            &PayFightRegister::opening(),
            1,
            &transition.state,
            &weighed,
            &asks,
        )
        .expect("the period's weighings");
        let fund = pay_fight::fund_at(&config, &state, pay_fight_tests::terms());
        let reading = ForecastReading {
            book: next.book(),
            state: &transition.state,
            site_id: crews[0].site_id,
            unit_id: crews[0].unit_id,
            wear: agency_control::money(0),
            stock: StockCover::default(),
            fund: fund.as_ref(),
            shares: &asks.shares,
            off_the_job: &asks.off_the_job,
        };
        let call = babylon_material_circuit::forecast_strike(&reading, 8..=8)
            .expect("an eight-step call")
            .expect("the workplace pays wages");
        let [crew] = call.asks[0].deciders.as_slice() else {
            panic!("the remaining three households decide together");
        };
        assert_eq!((call.hours, crew.hours, crew.members), (480, 480, Some(3)));
    }
}

#[test]
fn a_move_beyond_the_reserve_refuses_both_crew_readings() {
    let (catalog, mut transition, _) = organize_at_tests::first_close_with_cash(20_000_000_000);
    let bytes = super::encode_material_receipts(&catalog, 1, &transition).expect("the first close");
    let mut read = super::decode_material_receipts(&bytes).expect("the period");
    let host = crew(agency_control::EMPLOYER, 0, 0);
    let from = crew(agency_control::RETAILER, 1, 3);
    transition.adjustments.push(transfer(&from, &host, 4));
    transition.staffing_members = vec![host, from];
    read.staffing_members
        .clone_from(&transition.staffing_members);
    read.adjustments.clone_from(&transition.adjustments);
    assert_eq!(
        PayFightReceipts::of(&catalog, &transition, &[]),
        Err(MaterialWorldError::Wire)
    );
    assert_eq!(
        StrikeForecastReceipts::of(&read).workers(),
        Err(MaterialWorldError::Wire)
    );
}
