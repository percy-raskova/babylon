//! Organizing at a workplace of the county on the tick (ADR360) on the hand-built paid world
//! `agency_control`, whose employer pays the donors' four households a wage of $24 an hour: a
//! slice of the donors that joined at the employer makes it a place the organization may call; a
//! call there pays the slice strike pay out of the organization's account, and while it works the
//! slice pays dues on the pay of its own hours there, to the micro-unit and with no money made or
//! lost; the meeting reads the groups of the workplace the period's contact was made at, and each
//! slice's figures at its own workplace.

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CircuitAccounting, LaborCapacityRow, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, MemberLaborCapacityRow, MemberShare, OrderReceipt,
    OrganizationAccountId, PayFightBook, PeriodOrders, ShareDuesOrder, StaffingMemberId,
    StrikeCall, MEMBER_DUES_BPS,
};
use babylon_practice_contract::{
    EventId, MemberRole, MemberSlice, OrganizationBook, OrganizationInvitation, OrganizationMember,
    OrganizationMemberId, OrganizationPoolFacts, OrganizationRoster, OrganizerConfig,
    OrganizerCountyWorkplace, OrganizerDuesTerms, OrganizerState, OrganizerStrikeCall,
    OrganizerStrikeTerms, SlideRecord,
};

use super::organization_workplace::{self, Reading};
use super::pay_fight::{self, GroupWorkers, PayFightAsks, PayFightReceipts, SharePay};
use super::pay_fight_tests;
use super::tests::agency_control;
use super::PayFightRegister;

/// The organization's own workplace: the retailer, where nobody is paid a wage.
fn retailer() -> OrganizerStrikeTerms {
    OrganizerStrikeTerms {
        site_id: agency_control::site(agency_control::RETAILER).as_bytes(),
        unit_id: agency_control::unit(90).as_bytes(),
    }
}

/// The organization's account in the paid world.
fn organization() -> OrganizationAccountId {
    OrganizationAccountId::from_bytes([96; 32])
}

/// `households` of the donors' four at the employer, invited in period 1.
fn donors_slice(households: u64) -> MemberSlice {
    MemberSlice {
        site_id: pay_fight_tests::terms().site_id,
        unit_id: pay_fight_tests::terms().unit_id,
        households,
        invited_period: 1,
    }
}

/// How the book holds the donors' slice at the employer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DonorsSlice {
    /// A member slice of one of the donors' households.
    Member,
    /// An invitation to a slice of two.
    Invited,
}

/// The funded organizer at the retailer, taking dues of two percent, which captured the employer
/// as a workplace of its county, with a book whose roster holds the organizer and, as `slice`
/// says, a member slice of one of the donors' households at the employer or an invitation to a
/// slice of two.
fn organized(slice: DonorsSlice) -> (OrganizerConfig, OrganizerState) {
    let (mut config, mut state) = pay_fight_tests::funded_organizer();
    config.strike = Some(retailer());
    config.dues = Some(OrganizerDuesTerms {
        share_bps: MEMBER_DUES_BPS,
    });
    config.county_workplaces = vec![OrganizerCountyWorkplace {
        workplace: pay_fight_tests::terms(),
        label: "Fixture county: the employer".to_owned(),
    }];
    let actor = config.controlled_actor_id;
    let mut members = vec![OrganizationMember::new(
        actor,
        [21; 32],
        0,
        MemberRole::Organizer,
        4,
    )];
    let mut pending_invitations = Vec::new();
    if slice == DonorsSlice::Member {
        members.push(OrganizationMember::slice_of(
            actor,
            agency_control::donor().as_bytes(),
            donors_slice(1),
            2,
        ));
    } else {
        pending_invitations.push(OrganizationInvitation {
            household: agency_control::donor().as_bytes(),
            invited_period: 1,
            reached_by: [0x71; 32],
            invitation_event: EventId([0x72; 32]),
            slice: Some(donors_slice(2)),
        });
    }
    state.organization = Some(OrganizationBook {
        roster: OrganizationRoster::new(
            actor,
            8,
            members
                .into_iter()
                .map(|member| (member.id, member))
                .collect(),
        )
        .expect("the roster"),
        slide_record: SlideRecord::new(),
        agenda: vec![],
        pending_invitations,
        detentions: vec![],
        cold: vec![],
        brought: vec![],
        contracts: vec![],
        whole_member_workplaces: vec![],
        investigated_workplaces: vec![],
    });
    (config, state)
}

/// The paid world's first close, with what its receipts show of the donors as the next period
/// opens: four workers at the employer, 160 hours each (the hand-built world staffs nobody).
fn first_close() -> (MaterialCatalog, MaterialCircuitTransition, PayFightReceipts) {
    let (catalog, world) = agency_control::opening_with_cash(20_000_000_000, 0);
    let transition = babylon_material_circuit::advance_material_circuit(&catalog, &world)
        .expect("the first close");
    let mut receipts = PayFightReceipts::of(&transition, &[]).expect("the close's receipts");
    receipts.workers = vec![GroupWorkers {
        household: agency_control::donor(),
        site_id: agency_control::site(agency_control::EMPLOYER),
        unit_id: agency_control::unit(90),
        workers: 4,
        hours_per_worker: 160,
    }];
    (catalog, transition, receipts)
}

/// The orders the weighings write for the next period from the organizer's own record.
fn weighed_orders(
    config: &OrganizerConfig,
    state: &OrganizerState,
    transition: &MaterialCircuitTransition,
    receipts: &PayFightReceipts,
) -> PeriodOrders {
    let shares = pay_fight::member_shares(config, state, &transition.state, &receipts.workers)
        .expect("the member shares");
    let asks = PayFightAsks {
        shares,
        ..PayFightAsks::of(config, state)
    };
    let (next, _) = pay_fight::weigh(
        &PayFightRegister::opening(),
        1,
        &transition.state,
        receipts,
        &asks,
    )
    .expect("the weighings");
    next.orders()
        .cloned()
        .unwrap_or_else(|| PeriodOrders::none(2))
}

/// The period the orders are given in, closed and finished with the fixture's hours.
fn close_with(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    orders: &PeriodOrders,
) -> MaterialCircuitTransition {
    let closed =
        babylon_material_circuit::close_material_period_with_orders(catalog, opening, None, orders)
            .expect("the period of the orders closes");
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        panic!("the paid world keeps money");
    };
    let next_labor = opening
        .labor
        .iter()
        .filter(|row| row.period == opening.period)
        .map(|row| LaborCapacityRow {
            period: closed.next_period(),
            ..*row
        })
        .collect();
    let member_labor = economy
        .member_labor
        .iter()
        .filter(|row| row.period == opening.period)
        .map(|row| MemberLaborCapacityRow {
            period: closed.next_period(),
            ..*row
        })
        .collect();
    closed
        .finish_with_workforce(catalog, next_labor, member_labor)
        .expect("the period finishes")
}

fn total(state: &MaterialCircuitState) -> Currency {
    match &state.accounting {
        CircuitAccounting::Monetary(economy) => economy
            .book
            .total_cash_and_reserves()
            .expect("the book totals"),
        CircuitAccounting::PhysicalControl => panic!("the paid world keeps money"),
    }
}

/// The slice's 160 hours at $24, which the fund pays it for a period out.
fn slice_strike_pay() -> Currency {
    agency_control::money(160 * 24_000_000)
}

/// ADR360 R6, ADR349: the slice that joined at the employer makes it a place the organization may
/// call; a call there is the weighings' call there, its fund pays the slice the pay of its own
/// hours out of the organization's account, and the period of the orders pays it to the micro-unit
/// and makes and loses no money.
#[test]
fn a_slice_joined_at_a_county_workplace_makes_it_a_call_site_whose_fund_pays_it_exactly() {
    let (config, mut state) = organized(DonorsSlice::Member);
    assert_eq!(
        babylon_practice_contract::strike_workplaces(&config, &state),
        vec![retailer(), pay_fight_tests::terms()],
        "the organization's own workplace, then the one where its slice works"
    );
    state.strike_call = Some(OrganizerStrikeCall {
        asked_steps: 8,
        called_period: 0,
        workplace: Some(pay_fight_tests::terms()),
    });
    let (catalog, transition, receipts) = first_close();
    assert_eq!(
        pay_fight::member_shares(&config, &state, &transition.state, &receipts.workers),
        Ok(vec![MemberShare {
            organization: organization(),
            household: agency_control::donor(),
            site_id: agency_control::site(agency_control::EMPLOYER),
            unit_id: agency_control::unit(90),
            households: 1,
            group_households: 4,
            hours: 160,
        }]),
        "the slice is a share of one of the donors' four households, one worker's hours"
    );
    assert_eq!(
        PayFightAsks::of(&config, &state).calls,
        vec![StrikeCall {
            site_id: agency_control::site(agency_control::EMPLOYER),
            unit_id: agency_control::unit(90),
            asked_steps: 8,
        }]
    );
    let orders = weighed_orders(&config, &state, &transition, &receipts);
    assert_eq!(
        orders
            .fund_payments
            .iter()
            .map(|row| (row.organization, row.household, row.amount))
            .collect::<Vec<_>>(),
        vec![(organization(), agency_control::donor(), slice_strike_pay())],
        "the fund pays the slice alone the pay of its own hours"
    );
    assert!(
        orders.share_dues.is_empty(),
        "a share that stops has no pay and owes nothing"
    );
    let closed = close_with(&catalog, &transition.state, &orders);
    assert_eq!(
        total(&closed.state),
        total(&transition.state),
        "money is conserved"
    );
    assert_eq!(
        agency_control::cash(&closed.state, agency_control::organization()),
        agency_control::cash(&transition.state, agency_control::organization())
            - slice_strike_pay().micro_units(),
        "the organization's account pays the strike pay and nothing else"
    );
}

/// ADR348 R6, ADR360 R5: with no call standing the slice works at the employer and pays dues on
/// the pay of its own hours there, through the donors' member at the employer; the meeting reads
/// that pay, as the close took dues on it, as the slice's pay. The hand-built world pays its wages
/// in its first period, so the dues the weighings order are taken in a close of that period.
#[test]
fn a_working_slice_at_a_county_workplace_pays_dues_there_and_the_meeting_reads_that_pay() {
    let (config, state) = organized(DonorsSlice::Member);
    let (catalog, transition, receipts) = first_close();
    let weighed = weighed_orders(&config, &state, &transition, &receipts);
    let orders = PeriodOrders {
        share_dues: weighed.share_dues.clone(),
        ..PeriodOrders::none(1)
    };
    let (_, opening) = agency_control::opening_with_cash(20_000_000_000, 0);
    let member =
        StaffingMemberId::from_bytes(agency_control::site(agency_control::EMPLOYER).as_bytes());
    assert_eq!(
        weighed.share_dues,
        vec![ShareDuesOrder {
            payer: agency_control::donor(),
            organization: organization(),
            member_id: member,
            hours: 160,
            share_bps: MEMBER_DUES_BPS,
        }]
    );
    assert!(
        weighed.wage_shares.is_empty(),
        "the donors pay no dues whole"
    );
    let closed = close_with(&catalog, &opening, &orders);
    let taken: Vec<_> = closed
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::WageShare(share) => Some(*share),
            _ => None,
        })
        .collect();
    let [dues] = taken.as_slice() else {
        panic!("one share of wages: {taken:?}");
    };
    assert!(dues.amount.micro_units() > 0, "the slice paid dues");
    assert_eq!(
        dues.amount.micro_units(),
        dues.net_wages.micro_units() * i128::from(MEMBER_DUES_BPS) / 10_000,
        "two percent of the pay of its own hours, rounded down"
    );
    assert_eq!(total(&closed.state), total(&opening), "money is conserved");
    assert_eq!(
        agency_control::cash(&closed.state, agency_control::organization()),
        agency_control::cash(&opening, agency_control::organization()) + dues.amount.micro_units(),
        "the organization's account takes the dues and nothing else"
    );
    let read = PayFightReceipts::of(&closed, &orders.share_dues).expect("the shares' receipts");
    assert_eq!(
        read.share_pay,
        vec![SharePay {
            household: agency_control::donor(),
            organization: organization(),
            site_id: agency_control::site(agency_control::EMPLOYER),
            unit_id: agency_control::unit(90),
            net_wages: dues.net_wages,
        }],
        "the receipt is the share's at the workplace its order named"
    );
    let facts = organization_workplace::facts(&Reading {
        state: &closed.state,
        period: 1,
        config: &config,
        opening: &state,
        call: None,
        receipts: &read,
        book: &PayFightBook::default(),
        organized_at: None,
    })
    .expect("the meeting's facts");
    let workplace = facts.workplace();
    assert_eq!(
        workplace
            .slices
            .iter()
            .map(|row| (row.member, row.pay_per_period_micros))
            .collect::<Vec<_>>(),
        vec![(
            OrganizationMemberId::derive_slice(
                config.controlled_actor_id,
                agency_control::donor().as_bytes(),
                &donors_slice(1),
            ),
            dues.net_wages.micro_units(),
        )]
    );
    // Receipts that do not answer the orders one for one are refused.
    let mut twice = orders.share_dues.clone();
    twice.push(twice[0]);
    assert!(PayFightReceipts::of(&closed, &twice).is_err());
}

/// ADR360 R3: the meeting reads the groups paid a wage at the workplace the period's contact was
/// made at: at the retailer nobody is paid a wage, at the employer the donors are.
#[test]
fn the_meeting_reads_the_groups_of_the_workplace_the_contact_was_made_at() {
    let (config, state) = organized(DonorsSlice::Member);
    let (_, transition, receipts) = first_close();
    let pools = |organized_at: Option<OrganizerStrikeTerms>| {
        organization_workplace::facts(&Reading {
            state: &transition.state,
            period: 1,
            config: &config,
            opening: &state,
            call: None,
            receipts: &receipts,
            book: &PayFightBook::default(),
            organized_at,
        })
        .expect("the meeting's facts")
        .workplace()
        .pools
        .to_vec()
    };
    assert!(
        pools(None).is_empty(),
        "nobody is paid a wage at the retailer"
    );
    assert_eq!(
        pools(Some(pay_fight_tests::terms())),
        vec![OrganizationPoolFacts {
            household: agency_control::donor().as_bytes(),
            site_id: pay_fight_tests::terms().site_id,
            unit_id: pay_fight_tests::terms().unit_id,
            workers: 4,
            hours_per_worker: 160,
        }]
    );
}

/// ADR348 R10 at a county workplace: an invited slice at the employer is offered strike pay, and
/// counts the rise asked, only while a call stands at the employer; a call at the organization's
/// own workplace asks nothing there.
#[test]
fn an_invited_slice_at_a_county_workplace_weighs_a_call_only_where_it_stands() {
    let (config, state) = organized(DonorsSlice::Invited);
    let (_, transition, receipts) = first_close();
    let invited = |workplace: Option<OrganizerStrikeTerms>| {
        let call = OrganizerStrikeCall {
            asked_steps: 8,
            called_period: 1,
            workplace,
        };
        let facts = organization_workplace::facts(&Reading {
            state: &transition.state,
            period: 1,
            config: &config,
            opening: &state,
            call: Some(call),
            receipts: &receipts,
            book: &PayFightBook::default(),
            organized_at: None,
        })
        .expect("the meeting's facts");
        let workplace = facts.workplace();
        let [row] = workplace.slices else {
            panic!("one invited slice: {:?}", workplace.slices);
        };
        (
            row.offered.map(|benefit| benefit.money_micros),
            row.asked_rise_micros_per_hour,
        )
    };
    let (offered, asked) = invited(Some(pay_fight_tests::terms()));
    assert_eq!(
        offered,
        Some(2 * slice_strike_pay().micro_units()),
        "the fund would pay the two households' 320 hours at $24"
    );
    assert!(
        asked.is_some_and(|rise| rise > 0),
        "the call asks a rise there"
    );
    assert_eq!(
        invited(None),
        (None, None),
        "a call at the retailer asks nothing at the employer"
    );
}
