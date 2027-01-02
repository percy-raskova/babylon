//! Behavior contract for recruitment and leaving by PF8 (PER-401).

use std::collections::BTreeMap;

use babylon_kernel::clock::TICKS_PER_YEAR;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    BenefitKind, CausalEvent, EventActor, EventCause, EventCost, EventId, EventKind, EventLog,
    EventTarget, HouseholdStanding, MemberRole, MembershipBenefit, MembershipChange,
    MembershipDecision, MembershipError, OrganizationDues, OrganizationMember,
    OrganizationMemberId, OrganizationRoster, OrganizationRosterError,
};

const ORGANIZATION: u64 = 101;
const CAP: u64 = 16;
/// The organization's share of a member's pay net of the wage tax, in basis points (PF3).
const DUES_BPS: u16 = 200;
/// A working household's pay of a period, net of the wage tax.
const PAY: i128 = 900_000_000;
/// The dues that pay owes a period: two percent of it.
const DUES: i128 = PAY * DUES_BPS as i128 / 10_000;
const PERIOD: u64 = 40;

fn year() -> i128 {
    i128::from(TICKS_PER_YEAR)
}

fn dues() -> OrganizationDues {
    OrganizationDues::try_new(DUES_BPS).expect("two percent is a share of pay")
}

fn household(byte: u8) -> [u8; 32] {
    [byte; 32]
}

fn working(byte: u8) -> HouseholdStanding {
    HouseholdStanding {
        household: household(byte),
        hours_given_micros: 0,
        pay_per_period_micros: PAY,
        struck_work_taken: None,
    }
}

fn benefit(receipt: u8, period: u64, kind: BenefitKind, money: i128) -> MembershipBenefit {
    MembershipBenefit {
        source_receipt: [receipt; 32],
        period,
        kind,
        money_micros: money,
    }
}

fn roster() -> OrganizationRoster {
    let rows = [
        OrganizationMember::new(ORGANIZATION, household(1), 0, MemberRole::Organizer, 8),
        OrganizationMember::new(ORGANIZATION, household(2), 0, MemberRole::Supporter, 2),
    ];
    let members: BTreeMap<OrganizationMemberId, OrganizationMember> =
        rows.into_iter().map(|row| (row.id, row)).collect();
    OrganizationRoster::new(ORGANIZATION, CAP, members)
        .expect("one organizer and one supporter form a roster")
}

/// The organization's invitation act, the earlier event an outcome names as its cause.
fn invitation_act() -> CausalEvent {
    CausalEvent {
        kind: EventKind::Act,
        actor: Some(EventActor::Organization(ORGANIZATION)),
        cell: None,
        practice: None,
        target: Some(EventTarget::Actor(EventActor::Organization(ORGANIZATION))),
        site: None,
        causes: vec![EventCause::Decision([0xaa; 32])],
        draws: Vec::new(),
        writes: Vec::new(),
        cost: EventCost::default(),
        period: PERIOD - 1,
        ordinal: 0,
    }
}

fn change(byte: u8, decision: MembershipDecision, prompted_by: EventId) -> MembershipChange {
    MembershipChange {
        household: household(byte),
        slice: None,
        decision,
        decision_receipt: [byte.wrapping_add(0x40); 32],
        prompted_by,
    }
}

#[test]
fn joins_when_offered_and_received_exceed_a_year_of_dues_and_declines_at_equality() {
    let year_of_dues = DUES * year();
    let offered = [benefit(
        7,
        PERIOD,
        BenefitKind::NamedPlace,
        year_of_dues - 5,
    )];
    let received = [benefit(8, PERIOD - 1, BenefitKind::AidPaid, 6)];
    let decision =
        practice_contract::weigh_invitation(dues(), &working(5), &offered, &received, PERIOD)
            .expect("valid inputs weigh");
    assert_eq!(
        decision,
        MembershipDecision::Join,
        "offered plus received is one micro more than a year of dues, so the household joins"
    );

    let received = [benefit(8, PERIOD - 1, BenefitKind::AidPaid, 5)];
    let decision =
        practice_contract::weigh_invitation(dues(), &working(5), &offered, &received, PERIOD)
            .expect("valid inputs weigh");
    assert_eq!(
        decision,
        MembershipDecision::Decline,
        "a benefit equal to a year of dues is not more than it, so the household declines"
    );
}

#[test]
fn a_household_with_no_pay_owes_no_dues_and_any_positive_benefit_joins() {
    let unpaid = HouseholdStanding {
        pay_per_period_micros: 0,
        ..working(5)
    };
    let offered = [benefit(7, PERIOD, BenefitKind::AidPaid, 1)];
    assert_eq!(
        practice_contract::weigh_invitation(dues(), &unpaid, &offered, &[], PERIOD),
        Ok(MembershipDecision::Join),
        "no pay owes no dues, so one micro of benefit is more than a year of dues"
    );
    assert_eq!(
        practice_contract::weigh_invitation(dues(), &unpaid, &[], &[], PERIOD),
        Ok(MembershipDecision::Decline),
        "nothing is not more than nothing"
    );
    assert_eq!(
        practice_contract::weigh_staying(dues(), &unpaid, &[], &[], PERIOD),
        Ok(MembershipDecision::Stay),
        "a member with no pay owes nothing, so it has no dues to leave over"
    );
}

#[test]
fn benefits_outside_the_window_do_not_count() {
    let year_of_dues = DUES * year();
    let too_old = PERIOD - TICKS_PER_YEAR - 1;
    let not_yet = PERIOD;
    let received = [
        benefit(8, too_old, BenefitKind::ContractRise, year_of_dues),
        benefit(9, not_yet, BenefitKind::AidPaid, year_of_dues),
    ];
    let offered_late = [benefit(
        7,
        PERIOD + TICKS_PER_YEAR,
        BenefitKind::NamedPlace,
        year_of_dues,
    )];
    assert_eq!(
        practice_contract::weigh_invitation(dues(), &working(5), &offered_late, &received, PERIOD),
        Ok(MembershipDecision::Decline),
        "a receipt older than a year, one not yet past and an offer past the year count nothing"
    );
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &received, PERIOD),
        Ok(MembershipDecision::Leave),
        "outside the last year the organization has brought the member nothing"
    );

    let oldest_counted = PERIOD - TICKS_PER_YEAR;
    let received = [benefit(
        8,
        oldest_counted,
        BenefitKind::ContractRise,
        year_of_dues + 1,
    )];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &received, PERIOD),
        Ok(MembershipDecision::Stay),
        "the thirteenth period before is inside the last year"
    );
    let offered_last = [benefit(
        7,
        PERIOD + TICKS_PER_YEAR - 1,
        BenefitKind::NamedPlace,
        year_of_dues + 1,
    )];
    assert_eq!(
        practice_contract::weigh_invitation(dues(), &working(5), &offered_last, &[], PERIOD),
        Ok(MembershipDecision::Join),
        "the last period of the coming year is inside the year"
    );
}

#[test]
fn leaves_when_a_year_of_dues_is_more_than_what_was_brought() {
    let year_of_dues = DUES * year();
    let short = [benefit(
        8,
        PERIOD - 3,
        BenefitKind::AidPaid,
        year_of_dues - 1,
    )];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &short, PERIOD),
        Ok(MembershipDecision::Leave),
        "a year of dues one micro more than what was brought makes the member leave"
    );
    let even = [benefit(8, PERIOD - 3, BenefitKind::AidPaid, year_of_dues)];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &even, PERIOD),
        Ok(MembershipDecision::Stay),
        "a year of dues equal to what was brought is not more than it"
    );
}

#[test]
fn leaves_after_taking_stopped_work_whatever_it_was_brought() {
    let taker = HouseholdStanding {
        struck_work_taken: Some([0x33; 32]),
        ..working(2)
    };
    let large = [benefit(
        8,
        PERIOD - 1,
        BenefitKind::ContractRise,
        i128::from(u64::MAX),
    )];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &taker, &[], &large, PERIOD),
        Ok(MembershipDecision::Leave),
        "a member that takes work the organization's people stopped leaves it"
    );
}

#[test]
fn refuses_negative_money_overflow_and_a_receipt_counted_twice() {
    assert_eq!(
        OrganizationDues::try_new(10_001),
        Err(MembershipError::InvalidShare),
        "a share past all of pay is refused"
    );
    let negative_pay = HouseholdStanding {
        pay_per_period_micros: -1,
        ..working(5)
    };
    assert_eq!(
        practice_contract::weigh_staying(dues(), &negative_pay, &[], &[], PERIOD),
        Err(MembershipError::NegativeMoney)
    );
    let negative = [benefit(8, PERIOD - 1, BenefitKind::AidPaid, -1)];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &negative, PERIOD),
        Err(MembershipError::NegativeMoney)
    );
    let huge = [
        benefit(8, PERIOD - 1, BenefitKind::AidPaid, i128::MAX),
        benefit(9, PERIOD - 2, BenefitKind::AidPaid, 1),
    ];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &huge, PERIOD),
        Err(MembershipError::Overflow),
        "a sum of benefits past i128 is refused, not wrapped"
    );
    let all_of_pay = OrganizationDues::try_new(10_000).expect("all of pay is a share");
    let richest = HouseholdStanding {
        pay_per_period_micros: i128::MAX,
        ..working(2)
    };
    assert_eq!(
        practice_contract::weigh_staying(all_of_pay, &richest, &[], &[], PERIOD),
        Err(MembershipError::Overflow),
        "a year of dues past i128 is refused"
    );
    let twice = [
        benefit(8, PERIOD - 1, BenefitKind::AidPaid, 1),
        benefit(8, PERIOD - 2, BenefitKind::AidPaid, 1),
    ];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &twice, PERIOD),
        Err(MembershipError::DuplicateReceipt)
    );
    let offered = [benefit(8, PERIOD, BenefitKind::NamedPlace, 1)];
    let received = [benefit(8, PERIOD - 1, BenefitKind::AidPaid, 1)];
    assert_eq!(
        practice_contract::weigh_invitation(dues(), &working(5), &offered, &received, PERIOD),
        Err(MembershipError::DuplicateReceipt),
        "one receipt cannot count as an offer and as a receipt"
    );
    let zero = [MembershipBenefit {
        source_receipt: [0; 32],
        ..benefit(8, PERIOD - 1, BenefitKind::AidPaid, 1)
    }];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &zero, PERIOD),
        Err(MembershipError::ZeroReceipt)
    );
}

#[test]
fn apply_decisions_adds_joiners_removes_leavers_and_emits_validating_outcomes() {
    let act = invitation_act();
    let prompt = act.event_id();
    let before = roster();
    let changes = [
        change(5, MembershipDecision::Join, prompt),
        change(2, MembershipDecision::Leave, prompt),
        change(6, MembershipDecision::Decline, prompt),
        change(7, MembershipDecision::Join, prompt),
    ];
    let (after, events) = practice_contract::apply_decisions(&before, &changes, PERIOD, 3, 4)
        .expect("the changes apply");

    assert_eq!(before, roster(), "the input roster is unchanged");
    let joined = after
        .member(OrganizationMemberId::derive(ORGANIZATION, household(5)))
        .expect("the joiner is a member");
    assert_eq!(
        joined.role,
        MemberRole::Supporter,
        "a joiner is a supporter"
    );
    assert_eq!(joined.joined_period, PERIOD);
    assert_eq!(joined.available_hours, 3);
    assert!(
        after
            .member(OrganizationMemberId::derive(ORGANIZATION, household(2)))
            .is_none(),
        "the leaver is gone"
    );
    assert_eq!(after.len(), 3, "organizer and two joiners");

    let writes: Vec<&str> = events
        .iter()
        .map(|event| event.writes[0].as_str())
        .collect();
    assert_eq!(
        writes,
        [
            "organization_member_joined",
            "organization_member_left",
            "organization_member_joined"
        ],
        "one outcome per change in input order; a decline changes nothing"
    );
    let ordinals: Vec<u32> = events.iter().map(|event| event.ordinal).collect();
    assert_eq!(ordinals, [4, 5, 6]);
    for (event, source) in events.iter().zip([&changes[0], &changes[1], &changes[3]]) {
        assert_eq!(event.kind, EventKind::Outcome);
        assert_eq!(event.actor, None, "an outcome has no actor");
        assert_eq!(event.period, PERIOD);
        assert_eq!(
            event.causes,
            [
                EventCause::Event(prompt),
                EventCause::Decision(source.decision_receipt)
            ],
            "the outcome names the prompting event and the household's own decision"
        );
    }
    let mut log = EventLog::new();
    log.append(act).expect("the invitation act is a valid root");
    for event in &events {
        log.append(event.clone())
            .expect("each membership outcome validates in the record");
    }

    let again = practice_contract::apply_decisions(&before, &changes, PERIOD, 3, 4)
        .expect("the changes apply");
    assert_eq!(again, (after, events), "equal inputs give equal outputs");
}

#[test]
fn apply_decisions_never_removes_the_organizer_and_refuses_inconsistent_changes() {
    let prompt = invitation_act().event_id();
    let before = roster();
    let organizer_leaves = [change(1, MembershipDecision::Leave, prompt)];
    assert_eq!(
        practice_contract::apply_decisions(&before, &organizer_leaves, PERIOD, 3, 0),
        Err(MembershipError::OrganizerCannotLeave),
        "the organizer's standing time is the organization's own; PF8 does not remove it"
    );
    assert_eq!(before, roster());

    let cases = [
        (
            vec![change(2, MembershipDecision::Join, prompt)],
            MembershipError::AlreadyMember,
        ),
        (
            vec![change(9, MembershipDecision::Leave, prompt)],
            MembershipError::NotMember,
        ),
        (
            vec![
                change(5, MembershipDecision::Join, prompt),
                change(5, MembershipDecision::Decline, prompt),
            ],
            MembershipError::DuplicateHousehold,
        ),
        (
            vec![MembershipChange {
                decision_receipt: [0; 32],
                ..change(5, MembershipDecision::Join, prompt)
            }],
            MembershipError::ZeroReceipt,
        ),
    ];
    for (changes, expected) in cases {
        assert_eq!(
            practice_contract::apply_decisions(&before, &changes, PERIOD, 3, 0),
            Err(expected),
            "{expected:?} is refused"
        );
    }
    assert_eq!(
        practice_contract::apply_decisions(
            &before,
            &[change(5, MembershipDecision::Join, prompt)],
            PERIOD,
            CAP + 1,
            0
        ),
        Err(MembershipError::Roster(
            OrganizationRosterError::HoursOverCap
        )),
        "the roster's own refusals pass through"
    );
    assert_eq!(
        practice_contract::apply_decisions(
            &before,
            &[
                change(5, MembershipDecision::Join, prompt),
                change(6, MembershipDecision::Join, prompt)
            ],
            PERIOD,
            3,
            u32::MAX
        ),
        Err(MembershipError::Overflow),
        "an ordinal past u32 is refused"
    );
}

#[test]
fn a_member_stays_while_what_a_standing_call_asks_and_what_it_was_brought_outweigh_its_dues() {
    // ADR348 R10 as amended: a member weighing whether to stay counts what membership would bring it
    // within the coming year, the rise a standing call asks, beside what it was brought.
    let year_of_dues = DUES * year();
    let asked = [benefit(9, PERIOD, BenefitKind::AskedRise, year_of_dues - 5)];
    let received = [benefit(8, PERIOD - 1, BenefitKind::StrikePay, 5)];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &asked, &received, PERIOD),
        Ok(MembershipDecision::Stay),
        "the ask and the strike pay together equal a year of dues, which is not more than them"
    );
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &[], &received, PERIOD),
        Ok(MembershipDecision::Leave),
        "with no call standing, $5 of strike pay is less than a year of dues"
    );
    let past_the_year = [benefit(
        9,
        PERIOD + TICKS_PER_YEAR,
        BenefitKind::AskedRise,
        year_of_dues,
    )];
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &past_the_year, &[], PERIOD),
        Ok(MembershipDecision::Leave),
        "an ask dated past the coming year counts nothing"
    );
    assert_eq!(
        practice_contract::weigh_staying(dues(), &working(2), &asked, &asked, PERIOD),
        Err(MembershipError::DuplicateReceipt),
        "a receipt counts once across both lists"
    );
}
