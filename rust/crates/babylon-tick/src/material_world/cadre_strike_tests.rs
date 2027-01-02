//! The same treasury pays cadre before the crew that stops work. One micro-unit
//! below two full payments, only one person can live off the organization.
use std::collections::BTreeSet;

use super::organization_workplace::{self, Reading};
use super::organize_at_tests::{self, DonorsSlice, FULL_TIME};
use super::pay_fight::{self, PayFightAsks, PayFightReceipts};
use super::pay_fight_tests;
use super::tests::agency_control;
use super::{MaterialTickReceipts, PayFightRegister};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, PublicBudget, PublicSpendingRule, SiteId, WithheldReceipt,
};
use babylon_practice_contract::{
    MemberRole, OrganizationMember, OrganizationMemberId, OrganizationOffTheJobFacts,
    OrganizationRoster, OrganizerStrikeCall,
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
            calls: &state.standing_calls().collect::<Vec<_>>(),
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
    // The crew walked out. The two off the job have no hours there to withhold (ADR509).
    let crew: Vec<_> = reading
        .opening
        .organization
        .as_ref()
        .expect("the book")
        .roster
        .members()
        .filter(|member| member.slice.is_some() && !ids.contains(&member.id))
        .map(|member| member.id)
        .collect();
    assert_eq!(meeting.walked_out, crew);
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

/// The meeting's reading of a close in which the donors withheld `hours`, after weighings that had no word from the
/// share of them that belongs to the organization (ADR509).
fn who_walked_out(whole: bool, hours: u64) -> Vec<OrganizationMemberId> {
    let (config, mut state) = organize_at_tests::organized(DonorsSlice::Member);
    let organization = config.controlled_actor_id;
    let donors = agency_control::donor().as_bytes();
    if whole {
        let book = state.organization.as_mut().expect("the book");
        let organizer = book.roster.organizer().clone();
        let group = OrganizationMember::new(organization, donors, 1, MemberRole::Supporter, 1);
        book.roster = OrganizationRoster::new(
            organization,
            8,
            [organizer, group]
                .into_iter()
                .map(|member| (member.id, member))
                .collect(),
        )
        .expect("the organizer and the donors whole");
    }
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 8,
        called_period: 1,
        workplace: Some(pay_fight_tests::terms()),
        line: None,
    });
    let (_, transition, mut receipts) = organize_at_tests::first_close_with_cash(0);
    let asks = PayFightAsks::of(&config, &state);
    let (next, _) = pay_fight::weigh(
        &PayFightRegister::opening(),
        1,
        &transition.state,
        &receipts,
        &asks,
    )
    .expect("the weighings");
    let member = receipts.workers[0].member_id;
    receipts.withheld = vec![WithheldReceipt {
        period: 2,
        member_id: member,
        site_id: SiteId::from_bytes(pay_fight_tests::terms().site_id),
        payee: agency_control::donor(),
        rolls_hours: 640,
        withheld_hours: hours,
    }];
    let facts = organization_workplace::facts(&Reading {
        state: &transition.state,
        period: 2,
        config: &config,
        opening: &state,
        calls: &state.standing_calls().collect::<Vec<_>>(),
        receipts: &receipts,
        book: next.book(),
        organized_at: None,
    })
    .expect("the meeting's facts");
    facts.workplace().walked_out.to_vec()
}

#[test]
fn a_member_who_works_through_the_strike_beside_people_who_walked_out_is_not_seen() {
    let (config, _) = organize_at_tests::organized(DonorsSlice::Member);
    let group = OrganizationMemberId::derive(
        config.controlled_actor_id,
        agency_control::donor().as_bytes(),
    );
    assert_eq!(who_walked_out(false, 320), [], "only the rest went out");
    assert_eq!(who_walked_out(true, 640), [group]);
    assert_eq!(who_walked_out(true, 0), [], "nobody went out");
}
