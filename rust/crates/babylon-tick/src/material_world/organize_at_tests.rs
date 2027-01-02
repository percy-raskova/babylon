//! Organizing at a workplace of the county on the tick (ADR360) on the hand-built paid world
//! `agency_control`, whose employer pays the donors' four households a wage of $24 an hour: a
//! slice of the donors that joined at the employer makes it a place the organization may call; a
//! call there pays the slice strike pay out of the organization's account, and while it works the
//! slice pays dues on the pay of its own hours there, to the micro-unit and with no money made or
//! lost; the meeting reads the groups of the workplace the period's contact was made at, and each
//! slice's figures at its own workplace.

use std::collections::BTreeSet;

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, LaborCapacityRow, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, MemberLaborCapacityRow, MemberShare, OffTheJobReceipt, OrderReceipt,
    OrganizationAccountId, OrganizationPaymentOrder, PayFightBook, PeriodOrders, PublicAccountId,
    PublicBudget, PublicSpendingRule, ShareDuesOrder, StaffingMemberId, StrikeCall,
    MEMBER_DUES_BPS,
};
use babylon_practice_contract::{
    EventId, MemberRole, MemberSlice, OffTheJob, OrganizationBook, OrganizationInvitation,
    OrganizationMember, OrganizationMemberId, OrganizationOffTheJobFacts, OrganizationPoolFacts,
    OrganizationRoster, OrganizerAssignedWorkRow, OrganizerConfig, OrganizerCountyWorkplace,
    OrganizerDuesTerms, OrganizerMeetingReceipt, OrganizerPeriodJournal,
    OrganizerPeriodJournalEntries, OrganizerState, OrganizerStrikeCall, OrganizerStrikeTerms,
    SliceApart, SlideRecord, StateForces,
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
        apart: None,
    }
}

/// How the book holds the donors' slice at the employer.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum DonorsSlice {
    /// A member slice of one of the donors' households.
    Member,
    /// An invitation to a slice of two.
    Invited,
}

/// The funded organizer at the retailer, taking dues of two percent, which captured the employer
/// as a workplace of its county, with a book whose roster holds the organizer and, as `slice`
/// says, a member slice of one of the donors' households at the employer or an invitation to a
/// slice of two.
pub(super) fn organized(slice: DonorsSlice) -> (OrganizerConfig, OrganizerState) {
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
            care: None,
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
        organizing_demands: vec![],
    });
    (config, state)
}

/// The paid world's first close, with what its receipts show of the donors as the next period
/// opens: four workers at the employer, 160 hours each (the hand-built world staffs nobody).
fn first_close() -> (MaterialCatalog, MaterialCircuitTransition, PayFightReceipts) {
    first_close_with_cash(20_000_000_000)
}

pub(super) fn first_close_with_cash(
    cash: i128,
) -> (MaterialCatalog, MaterialCircuitTransition, PayFightReceipts) {
    let (catalog, world) = agency_control::opening_with_cash(cash, 0);
    let transition = babylon_material_circuit::advance_material_circuit(&catalog, &world)
        .expect("the first close");
    let mut receipts =
        PayFightReceipts::of(&catalog, &transition, &[]).expect("the close's receipts");
    receipts.workers = vec![GroupWorkers {
        member_id: StaffingMemberId::from_bytes(
            agency_control::site(agency_control::EMPLOYER).as_bytes(),
        ),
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
    let shares = pay_fight::member_shares(
        config,
        state,
        &transition.state,
        &receipts.workers,
        &BTreeSet::new(),
    )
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
pub(super) fn close_with(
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

pub(super) fn total(state: &MaterialCircuitState) -> Currency {
    match &state.accounting {
        CircuitAccounting::Monetary(economy) => economy
            .book
            .total_cash_and_reserves()
            .expect("the book totals"),
        CircuitAccounting::PhysicalControl => panic!("the paid world keeps money"),
    }
}

/// The slice's 160 hours at $24, which the fund pays it for a period out.
pub(super) fn slice_strike_pay() -> Currency {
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
        line: None,
    });
    let (catalog, transition, receipts) = first_close();
    assert_eq!(
        pay_fight::member_shares(
            &config,
            &state,
            &transition.state,
            &receipts.workers,
            &BTreeSet::new()
        ),
        Ok(vec![MemberShare {
            organization: organization(),
            household: agency_control::donor(),
            site_id: agency_control::site(agency_control::EMPLOYER),
            unit_id: agency_control::unit(90),
            households: 1,
            group_households: 4,
            hours: 160,
            dues_hours: 160,
        }]),
        "the slice is a share of one of the donors' four households, one worker's hours"
    );
    // While a force holds the slice in the next period it pays no dues there; its hours stay on the share
    // (the Director's ruling of 2026-12-16).
    let slice = state
        .organization
        .as_ref()
        .and_then(|book| book.roster.members().find(|member| member.slice.is_some()))
        .expect("the slice is on the roster")
        .id
        .to_bytes();
    let held = pay_fight::member_shares(
        &config,
        &state,
        &transition.state,
        &receipts.workers,
        &BTreeSet::from([slice]),
    )
    .expect("the member shares");
    assert_eq!(
        held.iter()
            .map(|share| (share.hours, share.dues_hours))
            .collect::<Vec<_>>(),
        vec![(160, 0)]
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
    let read =
        PayFightReceipts::of(&catalog, &closed, &orders.share_dues).expect("the shares' receipts");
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
        calls: &[],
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
    assert!(PayFightReceipts::of(&catalog, &closed, &twice).is_err());
}

/// The organizer, a slice of one of the donors' households at the employer (invited in period 1),
/// and a slice of three more (invited in period 2), with the slice of one's member identity and
/// the slice of three's.
fn with_two_donor_slices(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
) -> ([u8; 32], [u8; 32]) {
    let actor = config.controlled_actor_id;
    let mut three = donors_slice(3);
    three.invited_period = 2;
    let three = OrganizationMember::slice_of(actor, agency_control::donor().as_bytes(), three, 3);
    let book = state.organization.as_mut().expect("the book");
    let one = book
        .roster
        .members()
        .find(|member| member.slice.is_some())
        .expect("the slice of one")
        .id;
    let mut members: Vec<_> = book.roster.members().cloned().collect();
    members.push(three.clone());
    book.roster = OrganizationRoster::new(
        actor,
        8,
        members
            .into_iter()
            .map(|member| (member.id, member))
            .collect(),
    )
    .expect("the roster");
    (one.to_bytes(), three.id.to_bytes())
}

/// The net wages and the dues the period of the hand-built world's first wages takes on `share`'s
/// dues order, checking that the organization's account takes the dues and no money is made or
/// lost.
fn dues_taken(
    config: &OrganizerConfig,
    state: &OrganizerState,
    catalog: &MaterialCatalog,
    (transition, receipts): (&MaterialCircuitTransition, &PayFightReceipts),
    share: MemberShare,
) -> (i128, i128) {
    let asks = PayFightAsks {
        shares: vec![share],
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
    let orders = PeriodOrders {
        share_dues: next
            .orders()
            .map(|orders| orders.share_dues.clone())
            .unwrap_or_default(),
        ..PeriodOrders::none(1)
    };
    let (_, opening) = agency_control::opening_with_cash(20_000_000_000, 0);
    let closed = close_with(catalog, &opening, &orders);
    assert_eq!(total(&closed.state), total(&opening), "money is conserved");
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
    assert_eq!(
        agency_control::cash(&closed.state, agency_control::organization()),
        agency_control::cash(&opening, agency_control::organization()) + dues.amount.micro_units(),
        "the organization's account takes the dues and nothing else"
    );
    (dues.net_wages.micro_units(), dues.amount.micro_units())
}

/// The Director's ruling of 2026-12-16: a held household pays no dues, even where the group employs
/// fewer at the workplace than the share's households. Two slices of the donors, one household and
/// three, make a share of all four, and the employer employs two of them: the share's hours are
/// two workers' 320. Holding the slice of one takes one worker's 160 hours off the dues, and the
/// close takes exactly two percent of those hours' pay less, to the micro-unit, with no money made
/// or lost.
#[test]
fn a_held_slice_lowers_dues_when_the_workplace_employs_fewer_than_the_shares_households() {
    let (config, mut state) = organized(DonorsSlice::Member);
    let (one, three) = with_two_donor_slices(&config, &mut state);
    let (catalog, transition, mut receipts) = first_close();
    receipts.workers[0].workers = 2;
    let share_of = |held: &[[u8; 32]]| {
        let held: BTreeSet<_> = held.iter().copied().collect();
        let shares =
            pay_fight::member_shares(&config, &state, &transition.state, &receipts.workers, &held)
                .expect("the member shares");
        let [share] = shares.as_slice() else {
            panic!("one share: {shares:?}");
        };
        *share
    };
    let free = share_of(&[]);
    assert_eq!(
        (free.households, free.hours, free.dues_hours),
        (4, 320, 320)
    );
    let held_one = share_of(&[one]);
    assert_eq!(
        (held_one.hours, held_one.dues_hours),
        (320, 320 - 160),
        "one held household lowers dues by one worker's hours"
    );
    // Holding three of the four, more than the two employed, leaves no hours that owe: the held
    // households are among those at work.
    assert_eq!(share_of(&[three]).dues_hours, 0);
    let (free_pay, free_dues) =
        dues_taken(&config, &state, &catalog, (&transition, &receipts), free);
    let (held_pay, held_dues) = dues_taken(
        &config,
        &state,
        &catalog,
        (&transition, &receipts),
        held_one,
    );
    // The pay of one worker's 160 hours, after the tax on wages, is the pay the hold took off.
    let pay_off = free_pay - held_pay;
    assert_eq!(pay_off * 2, free_pay, "160 of 320 hours");
    let rate = i128::from(MEMBER_DUES_BPS);
    assert_eq!(free_dues, free_pay * rate / 10_000);
    assert_eq!(held_dues, held_pay * rate / 10_000);
    assert_eq!(
        free_dues - held_dues,
        pay_off * rate / 10_000,
        "the hold lowers dues by exactly the held hours' pay at the dues rate"
    );
}

/// ADR360 R3, ADR363 R2: the meeting reads the groups paid a wage at the workplace the period's
/// contact was made at and at each workplace where a slice works or is invited, in workplace
/// order: a member slice weighs the rise of a call, a demand or a contract on its own hours there,
/// and its contacts reach its fellow workers there, whatever the period's act was. With no slice
/// anywhere the retailer's groups alone are read, and nobody is paid a wage there.
#[test]
fn the_meeting_reads_the_groups_of_each_workplace_where_a_slice_works() {
    let (_, transition, receipts) = first_close();
    let pools = |slice: Option<DonorsSlice>, organized_at: Option<OrganizerStrikeTerms>| {
        let (config, mut state) = organized(slice.unwrap_or(DonorsSlice::Member));
        if slice.is_none() {
            let book = state.organization.as_mut().expect("the book");
            let organizer = book.roster.organizer().clone();
            book.roster = OrganizationRoster::new(
                config.controlled_actor_id,
                8,
                [(organizer.id, organizer)].into_iter().collect(),
            )
            .expect("the organizer alone");
        }
        organization_workplace::facts(&Reading {
            state: &transition.state,
            period: 1,
            config: &config,
            opening: &state,
            calls: &[],
            receipts: &receipts,
            book: &PayFightBook::default(),
            organized_at,
        })
        .expect("the meeting's facts")
        .workplace()
        .pools
        .to_vec()
    };
    let donors = vec![OrganizationPoolFacts {
        household: agency_control::donor().as_bytes(),
        site_id: pay_fight_tests::terms().site_id,
        unit_id: pay_fight_tests::terms().unit_id,
        workers: 4,
        hours_per_worker: 160,
    }];
    assert!(
        pools(None, None).is_empty(),
        "nobody is paid a wage at the retailer"
    );
    assert_eq!(pools(None, Some(pay_fight_tests::terms())), donors);
    assert_eq!(
        pools(Some(DonorsSlice::Member), None),
        donors,
        "a member slice's workplace is read though the period's act was not there"
    );
    assert_eq!(
        pools(Some(DonorsSlice::Invited), None),
        donors,
        "and an invited slice's"
    );
}

/// ADR363 R1 and R2: each slice is shown one step of pay an hour on its rate at its workplace,
/// which an organizing demand standing there asks ($24 an hour, 250 basis points: 60 cents), and
/// a member slice its households' part of the hours its group has free for contribution: one of
/// the donors' four households has a quarter of the 400 hours their time receipt left free less
/// the 40 already given, 90.
#[test]
fn a_slice_is_shown_the_step_a_demand_asks_and_the_hours_its_households_have_free() {
    use babylon_material_circuit::{
        HouseholdContributionReceipt, HouseholdContributionUse, HouseholdTimeAccounting,
        HouseholdTimeBook, HouseholdTimeReceipt,
    };
    let (_, transition, receipts) = first_close();
    let mut closed = transition.state.clone();
    let CircuitAccounting::Monetary(economy) = &mut closed.accounting else {
        panic!("the paid world keeps money");
    };
    economy.household_time = HouseholdTimeAccounting::Modeled(HouseholdTimeBook {
        lifecycle: None,
        receipts: vec![HouseholdTimeReceipt {
            principal_id: agency_control::donor(),
            period: 1,
            labor_unit_id: agency_control::unit(90),
            endowment_hours: 1_040,
            attended_hours: 640,
            protected_hours: 0,
            protected_unresolved_hours: 0,
            unpaid_requested_hours: 0,
            unpaid_allocated_hours: 0,
            unpaid_unresolved_hours: 0,
            contribution_available_hours: 400,
        }],
        contributions: vec![HouseholdContributionReceipt {
            period: 1,
            contribution: HouseholdContributionUse {
                use_id: [0x51; 32],
                principal_id: agency_control::donor(),
                actor_id: 7,
                contributor_id: 7,
                hours: 40,
            },
        }],
    });
    for (slice, free) in [(DonorsSlice::Member, 90), (DonorsSlice::Invited, 0)] {
        let (config, state) = organized(slice);
        let facts = organization_workplace::facts(&Reading {
            state: &closed,
            period: 1,
            config: &config,
            opening: &state,
            calls: &[],
            receipts: &receipts,
            book: &PayFightBook::default(),
            organized_at: None,
        })
        .expect("the meeting's facts");
        let workplace = facts.workplace();
        let [row] = workplace.slices else {
            panic!("one slice: {:?}", workplace.slices);
        };
        assert_eq!(row.demand_step_micros_per_hour, Some(600_000));
        assert_eq!(row.asked_rise_micros_per_hour, None, "no call stands");
        assert_eq!(
            row.contact_free_hours, free,
            "an invited slice is not yet a member and gives none"
        );
    }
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
            line: None,
        };
        let facts = organization_workplace::facts(&Reading {
            state: &transition.state,
            period: 1,
            config: &config,
            opening: &state,
            calls: &[call],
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

/// The donors' four households at the employer as a crew of two and two cadre who came out of it, `off` of them off the
/// job from period 2 (ADR505), with the two cadre's identities in roster order.
pub(super) fn with_cadre_off_the_job(
    state: &mut OrganizerState,
    actor: u64,
    off: [Option<OffTheJob>; 2],
) -> [OrganizationMemberId; 2] {
    let household = agency_control::donor().as_bytes();
    let crew = OrganizationMember::slice_of(actor, household, donors_slice(2), 2);
    let book = state.organization.as_mut().expect("the book");
    let mut cadre = [3, 4].map(|period| {
        let mut slice = donors_slice(1);
        slice.apart = Some(SliceApart {
            from: crew.id,
            period,
        });
        let mut member = OrganizationMember::slice_of(actor, household, slice, 2);
        member.role = MemberRole::Cadre;
        member
    });
    cadre.sort_by_key(|member| member.id);
    for (member, now) in cadre.iter_mut().zip(off) {
        member.off_the_job = now;
    }
    let ids = cadre.each_ref().map(|member| member.id);
    let organizer = book.roster.organizer().clone();
    book.roster = OrganizationRoster::new(
        actor,
        8,
        cadre
            .into_iter()
            .chain([organizer, crew])
            .map(|member| (member.id, member))
            .collect(),
    )
    .expect("the roster");
    ids
}

pub(super) const FULL_TIME: Option<OffTheJob> = Some(OffTheJob::FullTime { since: 2 });

/// ADR505: a cadre off the job is out of the crew's hours, its strike pay and its dues, and is paid what the job's
/// hours earn, after the organization's other payments and in roster order, while its cash covers it. One it can't
/// cover, and one who looks for work, is off the job and paid nothing.
#[test]
fn full_time_cadre_are_paid_what_their_hours_earned_while_the_money_lasts() {
    let (_, transition, receipts) = first_close();
    let keep = slice_strike_pay();
    let cash = agency_control::cash(&transition.state, agency_control::organization());
    let keeps = |off, spent: i128| {
        let (config, mut state) = organized(DonorsSlice::Member);
        let ids = with_cadre_off_the_job(&mut state, config.controlled_actor_id, off);
        let payments: Vec<_> = (spent > 0)
            .then(|| OrganizationPaymentOrder {
                organization: organization(),
                payee: AccountId::Site(agency_control::site(agency_control::EMPLOYER)),
                amount: Currency::from_micro_units(spent),
            })
            .into_iter()
            .collect();
        let orders = pay_fight::off_the_job_orders(
            &config,
            &state,
            &transition.state,
            &receipts.workers,
            &payments,
        )
        .expect("the orders");
        orders
            .iter()
            .map(|order| {
                assert_eq!((order.organization, order.hours), (organization(), 160));
                let who = ids
                    .iter()
                    .position(|id| id.to_bytes() == order.person)
                    .expect("one of the two");
                (who, order.keep)
            })
            .collect::<Vec<_>>()
    };
    let nothing = Currency::from_micro_units(0);
    let two = 2 * keep.micro_units();
    assert!(cash > two, "the fixture's account covers both");
    assert_eq!(keeps([None, None], 0), []);
    assert_eq!(keeps([FULL_TIME, FULL_TIME], 0), [(0, keep), (1, keep)]);
    assert_eq!(
        keeps([FULL_TIME, FULL_TIME], cash - two),
        [(0, keep), (1, keep)],
        "to the last micro-unit"
    );
    assert_eq!(
        keeps([FULL_TIME, FULL_TIME], cash - two + 1),
        [(0, keep), (1, nothing)],
        "the first is paid and the second looks for work"
    );
    assert_eq!(
        keeps([Some(OffTheJob::Looking { since: 2 }), FULL_TIME], 0),
        [(0, nothing), (1, keep)]
    );
    let (config, mut state) = organized(DonorsSlice::Member);
    with_cadre_off_the_job(&mut state, config.controlled_actor_id, [FULL_TIME, None]);
    let shares = pay_fight::member_shares(
        &config,
        &state,
        &transition.state,
        &receipts.workers,
        &BTreeSet::new(),
    )
    .expect("the member shares");
    let [share] = shares.as_slice() else {
        panic!("one share: {shares:?}");
    };
    assert_eq!(
        (share.households, share.hours, share.dues_hours),
        (3, 480, 480),
        "the crew of two and the cadre still at work"
    );
}

/// ADR505, one period through: the organization's account pays the keep and nothing else, no money is made or lost, the
/// workplace gets 160 hours less, the period's record carries it, and the meeting is shown the hours and the keep.
#[test]
fn a_period_of_full_time_work_is_paid_recorded_and_shown_to_the_meeting() {
    let (config, mut state) = organized(DonorsSlice::Member);
    let [fed, looks] = with_cadre_off_the_job(
        &mut state,
        config.controlled_actor_id,
        [FULL_TIME, Some(OffTheJob::Looking { since: 2 })],
    );
    let (catalog, transition, receipts) = first_close();
    let off_the_job =
        pay_fight::off_the_job_orders(&config, &state, &transition.state, &receipts.workers, &[])
            .expect("the orders");
    let (_, opening) = agency_control::opening_with_cash(20_000_000_000, 0);
    let without = close_with(&catalog, &opening, &PeriodOrders::none(1));
    let closed = close_with(
        &catalog,
        &opening,
        &PeriodOrders {
            off_the_job,
            ..PeriodOrders::none(1)
        },
    );
    assert_eq!(total(&closed.state), total(&opening), "money is conserved");
    assert_eq!(
        agency_control::cash(&closed.state, agency_control::organization()),
        agency_control::cash(&opening, agency_control::organization())
            - slice_strike_pay().micro_units()
    );
    let offered = |transition: &MaterialCircuitTransition| {
        transition
            .member_labor_use
            .iter()
            .filter(|row| row.payee == agency_control::donor())
            .map(|row| row.available_hours)
            .sum::<u64>()
    };
    assert_eq!(offered(&without) - offered(&closed), 320);
    let rows = babylon_material_circuit::off_the_job_of(&closed.orders);
    // Only a world with public budgets writes the record that carries orders.
    let mut recorded = closed.clone();
    let CircuitAccounting::Monetary(economy) = &mut recorded.state.accounting else {
        panic!("the paid world keeps money");
    };
    economy.financial.public_budgets.push(PublicBudget {
        public_account: PublicAccountId::from_bytes([240; 32]),
        period_cap: Currency::from_micro_units(0),
        cash_floor: Currency::from_micro_units(0),
        rule: PublicSpendingRule::CashInProportion,
    });
    let bytes = super::encode_material_receipts(&catalog, 1, &recorded).expect("encodes");
    let decoded = super::decode_material_receipts(&bytes).expect("decodes");
    assert_eq!(decoded.off_the_job, rows);
    // A keep its transfer does not show, and hours at another workplace or beside the order's, are refused.
    let refused = |change: fn(&mut OffTheJobReceipt)| {
        let mut forged = recorded.clone();
        let row = forged
            .orders
            .iter_mut()
            .find_map(|row| match row {
                OrderReceipt::OffTheJob(row) if row.transfer_ordinal.is_some() => Some(row),
                _ => None,
            })
            .expect("the keep");
        change(row);
        assert!(super::encode_material_receipts(&catalog, 1, &forged).is_err());
    };
    refused(|row| row.order.keep = Currency::from_micro_units(1));
    refused(|row| row.transfer_ordinal = Some(1));
    refused(|row| row.site_id = agency_control::site(agency_control::RETAILER));
    refused(|row| row.hours += 1);
    let read = PayFightReceipts::of(&catalog, &closed, &[]).expect("the close's receipts");
    let facts = organization_workplace::facts(&Reading {
        state: &closed.state,
        period: 1,
        config: &config,
        opening: &state,
        calls: &[],
        receipts: &read,
        book: &PayFightBook::default(),
        organized_at: None,
    })
    .expect("the meeting's facts");
    let shown = |id| {
        facts
            .workplace()
            .slices
            .iter()
            .find(|row| row.member == id)
            .and_then(|row| row.off_the_job)
    };
    assert_eq!(
        shown(fed),
        Some(OrganizationOffTheJobFacts {
            hours: 160,
            keep_micros: slice_strike_pay().micro_units()
        })
    );
    assert_eq!(
        shown(looks),
        Some(OrganizationOffTheJobFacts {
            hours: 160,
            keep_micros: 0
        })
    );
}

fn meeting_record(period: u64) -> OrganizerMeetingReceipt {
    OrganizerMeetingReceipt {
        members_give: Vec::new(),
        hours_left_over: 0,
        receipt_id: [1; 32],
        period,
        decision_digest: [2; 32],
        first_ordinal: 0,
        choices: vec![],
        hours_spent: 0,
        time_use: vec![],
        leads: vec![],
        split_pressures: vec![],
        membership: vec![],
        invitations: vec![],
        assigned_work: vec![],
        acts: vec![],
        detentions: vec![],
        member_contacts: vec![],
        learners: vec![],
        full_time: vec![],
    }
}

/// Only one cadre still worked at the employer during the meeting. The following
/// period's roster has already taken that cadre off the job.
#[test]
fn local_hours_follow_the_job_during_the_meeting_and_preserve_public_reach() {
    use crate::class_orientation::Movement;
    use babylon_practice_contract::{
        OrganizerFullTimeRow, OrganizerFullTimeTurn, OrganizerMemberContactHours,
        OrganizerMemberContacts,
    };

    let (config, mut state) = organized(DonorsSlice::Member);
    let [worker, paid] = with_cadre_off_the_job(
        &mut state,
        config.controlled_actor_id,
        [Some(OffTheJob::FullTime { since: 6 }), FULL_TIME],
    );
    state.period = 5;
    let crew = state
        .organization
        .as_ref()
        .expect("the book")
        .roster
        .members()
        .find(|member| member.role == MemberRole::Supporter)
        .expect("the crew");
    let workplace = config.county_workplaces[0].workplace;
    let site = agency_control::site(agency_control::EMPLOYER);
    let mut last = OrganizerPeriodJournalEntries::new(5);
    let mut meeting = meeting_record(last.period);
    meeting.assigned_work = [worker, paid]
        .into_iter()
        .map(|member| OrganizerAssignedWorkRow {
            member,
            assigned_hours: 2,
            delivered_hours: 2,
        })
        .collect();
    meeting.member_contacts = vec![OrganizerMemberContacts {
        workplace,
        receipt_id: [3; 32],
        hours: [(crew.id, 4), (paid, 158)]
            .into_iter()
            .map(|(member, hours)| OrganizerMemberContactHours {
                member,
                household: crew.household,
                hours,
            })
            .collect(),
        households_reached: 81,
        at_doors: false,
        at_prison: None,
        on_common_land: false,
        standing: false,
        giving_care: false,
    }];
    meeting.full_time = vec![OrganizerFullTimeRow {
        member: paid,
        turn: OrganizerFullTimeTurn::Worked,
        hours: 160,
        keep_micros: slice_strike_pay().micro_units(),
    }];
    last.meeting = Some(meeting);
    let journal = OrganizerPeriodJournal {
        periods: vec![last],
    };
    let movement = Movement::read(&state, Some(&journal), None, &StateForces::default(), &[])
        .expect("an organization");
    assert_eq!(movement.reached_at(site), 81);
    assert_eq!(movement.organization_hours, 166);
    assert_eq!(
        movement.workplaces[&site].given, 6,
        "four crew hours and two internal hours"
    );
}

#[test]
fn losing_a_learner_after_delivery_keeps_the_work_with_the_original_crew() {
    use crate::class_orientation::Movement;
    use babylon_practice_contract::{
        MembershipDecision, OrganizerLearnerRow, OrganizerLearnerTurn, OrganizerMembershipRow,
    };

    let (config, mut state) = organized(DonorsSlice::Member);
    with_cadre_off_the_job(&mut state, config.controlled_actor_id, [None, None]);
    let book = state.organization.as_mut().expect("the book");
    let crew = book
        .roster
        .members()
        .find(|member| member.role == MemberRole::Supporter)
        .expect("the crew");
    let (trained, learner) = book.roster.with_learner(crew.id, 5).expect("one learns");
    assert_ne!(learner, crew.id);
    let mut began = meeting_record(5);
    began.membership.push(OrganizerMembershipRow {
        would_bring_micros: 0,
        hour_micros: 0,
        hours_given: 0,
        let_down: 0,
        household: crew.household,
        slice: crew.slice,
        decision: MembershipDecision::Stay,
        decision_receipt: [3; 32],
        prompted_by: EventId([4; 32]),
        pay_per_period_micros: 0,
        brought_micros: 0,
    });
    began.learners.push(OrganizerLearnerRow {
        member: learner,
        came_out_of: Some(crew.id),
        turn: OrganizerLearnerTurn::Worked,
        struggled: false,
        turns: 1,
        struggle: None,
        became_cadre: false,
    });
    let mut delivered = meeting_record(6);
    delivered.assigned_work.push(OrganizerAssignedWorkRow {
        member: learner,
        assigned_hours: 2,
        delivered_hours: 2,
    });
    let journal = OrganizerPeriodJournal {
        periods: [began, delivered]
            .into_iter()
            .map(|meeting| {
                let mut entry = OrganizerPeriodJournalEntries::new(meeting.period);
                entry.meeting = Some(meeting);
                entry
            })
            .collect(),
    };
    book.roster = trained
        .without_member(learner)
        .expect("the loss after delivery");
    state.period = 6;
    let movement = Movement::read(&state, Some(&journal), None, &StateForces::default(), &[])
        .expect("the organization");
    let site = agency_control::site(agency_control::EMPLOYER);
    assert_eq!(movement.organization_hours, 2);
    assert_eq!(movement.workplaces[&site].given, 2);
}
