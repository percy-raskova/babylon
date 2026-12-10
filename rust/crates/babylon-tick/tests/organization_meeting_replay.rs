//! The organization's internal life on the material tick (PER-401): a household reached by aid
//! joins, a squeezed member skips assigned work, the meeting struggles or lets it slide, and the
//! register reads the book back.

#[allow(dead_code, reason = "reuse the existing typed material fixture")]
#[path = "../../babylon-persistence/src/michigan_dynamic_hex_foundation.rs"]
mod michigan_dynamic_hex_foundation;
#[allow(dead_code, reason = "reuse the existing typed material fixture")]
#[path = "support/organizer_aid_fixture.rs"]
mod organizer_aid_fixture;

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_material_circuit::{CircuitAccounting, HouseholdTimeAccounting};
use babylon_practice_contract::{
    AgendaItemId, LiberalActKind, MeetingChoice, MemberRole, MembershipDecision, OrganizationBook,
    OrganizationMemberId, OrganizerChoice, OrganizerCommitment, OrganizerMeetingChoiceBasis,
    OrganizerMeetingOrder, OrganizerMeetingReceipt, OrganizerOrganizationTerms,
};
use babylon_tick::material_world::MaterialWorldRegister;

use crate::organizer_aid_fixture::Session;

const ORGANIZATION: u64 = 101;
/// Designed for the fixture: the assignment asks for every hour a member may give, so a household
/// with any other claim on its time cannot deliver it.
const ASSIGNED_HOURS: u64 = 16;
const STRUGGLE_HOURS: u64 = 2;

fn terms() -> OrganizerOrganizationTerms {
    OrganizerOrganizationTerms {
        member_hours_cap: 16,
        member_assignment_hours: ASSIGNED_HOURS,
        struggle_hours_per_item: STRUGGLE_HOURS,
        split_threshold: 1,
        dues_per_period_micros: 5_000_000,
    }
}

fn session() -> Session {
    let mut config = organizer_aid_fixture::config();
    config.organization = Some(terms());
    organizer_aid_fixture::authored_session(
        michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
            .expect("the Michigan hex foundation builds"),
        config,
        false,
        false,
    )
}

fn advance(session: &mut Session, accepted: Option<&OrganizerCommitment>) {
    let candidate = organizer_aid_fixture::prepare(session, accepted);
    organizer_aid_fixture::commit(session, &mut CollectingSink::default(), candidate);
}

fn book(session: &Session) -> &OrganizationBook {
    session
        .material()
        .organizer_state()
        .expect("the register carries organizer state")
        .organization
        .as_ref()
        .expect("a campaign with terms keeps a book")
}

fn meeting(session: &Session) -> &OrganizerMeetingReceipt {
    session
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the register carries the period's evidence")
        .meeting
        .as_ref()
        .expect("a campaign with terms meets every period")
}

fn recipient_member() -> OrganizationMemberId {
    OrganizationMemberId::derive(ORGANIZATION, organizer_aid_fixture::recipient().as_bytes())
}

/// An order of `choice` that names every item of the next meeting for struggle.
fn struggle_order(session: &Session, choice: OrganizerChoice) -> OrganizerCommitment {
    let mut command = organizer_aid_fixture::commitment(session, choice).command;
    command.meeting = OrganizerMeetingOrder {
        struggle: book(session)
            .agenda
            .iter()
            .map(|item| AgendaItemId::of(&item.key()))
            .collect(),
        ..OrganizerMeetingOrder::default()
    };
    babylon_practice_contract::admit_organizer(
        session
            .material()
            .organizer_config()
            .expect("the register carries organizer config"),
        session
            .material()
            .organizer_state()
            .expect("the register carries organizer state"),
        &command,
    )
    .expect("an order naming the agenda's own items is admitted")
}

fn organizer_contributed_hours(session: &Session) -> u64 {
    let CircuitAccounting::Monetary(economy) = &session.material().state().accounting else {
        unreachable!("the fixture keeps money accounts")
    };
    let HouseholdTimeAccounting::Modeled(time) = &economy.household_time else {
        unreachable!("the fixture models household time")
    };
    time.contributions
        .iter()
        .filter(|row| row.contribution.principal_id == organizer_aid_fixture::household())
        .map(|row| row.contribution.hours)
        .sum()
}

/// Periods 1 and 2: local aid reaches the recipient household, which is invited and joins.
fn joined_session() -> Session {
    let mut session = session();
    assert_eq!(book(&session).roster.len(), 1, "the opening roster");
    let aid = organizer_aid_fixture::commitment(&session, OrganizerChoice::LocalAid);
    advance(&mut session, Some(&aid));
    advance(&mut session, None);
    session
}

#[test]
fn a_household_that_received_the_organizations_aid_is_invited_and_joins() {
    let mut session = session();
    let aid = organizer_aid_fixture::commitment(&session, OrganizerChoice::LocalAid);
    advance(&mut session, Some(&aid));
    let recipient = organizer_aid_fixture::recipient().as_bytes();
    let first = meeting(&session);
    assert_eq!(first.decision_digest, aid.commitment_id);
    assert_eq!(
        first
            .invitations
            .iter()
            .map(|row| row.household)
            .collect::<Vec<_>>(),
        vec![recipient],
        "the aid's recipient is invited in the period the aid reached it"
    );
    assert_eq!(first.membership.len(), 0, "nobody was invited before");
    assert_eq!(
        book(&session).roster.len(),
        1,
        "an invitation is no membership"
    );
    assert_eq!(book(&session).pending_invitations.len(), 1);

    advance(&mut session, None);
    let second = meeting(&session);
    let row = second
        .membership
        .iter()
        .find(|row| row.household == recipient)
        .expect("the invited household decided from the closed receipts");
    assert_eq!(row.decision, MembershipDecision::Join);
    assert_eq!(
        row.brought_micros, 6,
        "the aid's cash receipt is what the organization brought the household"
    );
    let year_of_dues = if row.pay_per_period_micros > 0 {
        5_000_000 * i128::from(babylon_kernel::clock::TICKS_PER_YEAR)
    } else {
        0
    };
    assert!(
        row.brought_micros > year_of_dues,
        "PF8: the household joins because the aid is more than a year of its dues ({year_of_dues})"
    );
    let member = book(&session)
        .roster
        .member(recipient_member())
        .expect("the household joined");
    assert_eq!(member.role, MemberRole::Supporter);
    assert_eq!(member.joined_period, 2);
    assert_eq!(book(&session).roster.len(), 2);
}

#[test]
fn a_squeezed_member_skips_work_and_the_meeting_struggles_or_lets_it_slide() {
    let mut session = joined_session();
    a_squeezed_member_skips_assigned_work(&mut session);
    the_ordered_meeting_struggles_in_household_hours(&mut session);
    the_unordered_meeting_lets_the_item_slide(&mut session);
}

/// Period 3: the new member is assigned every hour it may give and cannot deliver them.
fn a_squeezed_member_skips_assigned_work(session: &mut Session) {
    advance(session, None);
    let third = meeting(session);
    assert_eq!(third.assigned_work.len(), 1);
    assert_eq!(third.assigned_work[0].member, recipient_member());
    assert_eq!(third.assigned_work[0].assigned_hours, ASSIGNED_HOURS);
    assert!(
        third.assigned_work[0].delivered_hours < ASSIGNED_HOURS,
        "the household's time receipt left fewer free hours than it was assigned"
    );
    assert_eq!(third.acts.len(), 1);
    assert_eq!(third.acts[0].kind(), LiberalActKind::SkippedAssignedWork);
    assert_eq!(
        book(session).agenda.len(),
        1,
        "the act is raised next period"
    );
    assert_eq!(book(session).agenda[0].raised_period(), 4);
}

/// Period 4: the order struggles over the item, and the struggle is paid in household hours.
fn the_ordered_meeting_struggles_in_household_hours(session: &mut Session) {
    let order = struggle_order(session, OrganizerChoice::PauseStanding);
    advance(session, Some(&order));
    let fourth = meeting(session);
    assert_eq!(fourth.choices.len(), 1);
    assert_eq!(fourth.choices[0].choice, MeetingChoice::Struggle);
    assert_eq!(
        fourth.choices[0].basis,
        OrganizerMeetingChoiceBasis::Ordered
    );
    assert_eq!(fourth.hours_spent, STRUGGLE_HOURS);
    assert_eq!(fourth.time_use.len(), 1);
    assert_eq!(
        organizer_contributed_hours(session),
        STRUGGLE_HOURS,
        "the paused organizer's only contribution of the period is the struggle"
    );
    let use_id = babylon_practice_contract::household_contribution_use_id(
        &fourth.receipt_id,
        ORGANIZATION,
        fourth.time_use[0].contributor_id,
    );
    let witness = session
        .material()
        .organizer_state()
        .expect("the register carries organizer state")
        .last_period_time_witness
        .as_ref()
        .expect("a household-bound period leaves a witness");
    assert_eq!(
        witness
            .contribution_use_ids
            .iter()
            .filter(|id| **id == use_id)
            .count(),
        1,
        "the struggle's hours are witnessed exactly once"
    );
    assert_eq!(book(session).slide_record.slides(recipient_member()), 0);
    assert_eq!(fourth.split_pressures.len(), 0);
    assert_eq!(
        book(session).agenda.len(),
        1,
        "the member skipped again in period 4, so the next meeting has an item"
    );
}

/// Period 5: no order names the item, so it slides, and one slide is the fixture's threshold.
fn the_unordered_meeting_lets_the_item_slide(session: &mut Session) {
    let pause = organizer_aid_fixture::commitment(session, OrganizerChoice::Hold);
    advance(session, Some(&pause));
    let fifth = meeting(session);
    assert_eq!(fifth.choices[0].choice, MeetingChoice::LetSlide);
    assert_eq!(
        fifth.choices[0].basis,
        OrganizerMeetingChoiceBasis::NotOrdered
    );
    assert_eq!(fifth.hours_spent, 0);
    assert_eq!(fifth.leads.len(), 0, "skipped work leaves no public trace");
    assert_eq!(fifth.split_pressures.len(), 1);
    assert_eq!(fifth.split_pressures[0].member, recipient_member());
    assert_eq!(book(session).slide_record.slides(recipient_member()), 1);
    assert_eq!(organizer_contributed_hours(session), 0);
}

#[test]
fn the_register_reads_the_book_back_and_a_replay_writes_the_same_bytes() {
    let mut session = joined_session();
    advance(&mut session, None);
    let canonical = session.material().canonical_bytes().to_vec();
    let reopened = MaterialWorldRegister::decode_external(session.catalog(), canonical.clone())
        .expect("the committed register decodes");
    assert_eq!(reopened, *session.material());
    let state = reopened
        .organizer_state()
        .expect("the register carries organizer state");
    assert_eq!(state.organization.as_ref(), Some(book(&session)));
    assert_eq!(book(&session).roster.len(), 2);
    assert_eq!(book(&session).agenda.len(), 1);

    let mut replay = joined_session();
    advance(&mut replay, None);
    assert_eq!(
        replay.material().canonical_bytes(),
        canonical.as_slice(),
        "equal inputs write equal register bytes"
    );
    assert_eq!(replay.material().digest(), session.material().digest());
}

#[test]
fn a_campaign_without_terms_meets_never_and_keeps_no_book() {
    let mut session = organizer_aid_fixture::authored_session(
        michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
            .expect("the Michigan hex foundation builds"),
        organizer_aid_fixture::config(),
        false,
        false,
    );
    let aid = organizer_aid_fixture::commitment(&session, OrganizerChoice::LocalAid);
    advance(&mut session, Some(&aid));
    advance(&mut session, None);
    let state = session
        .material()
        .organizer_state()
        .expect("the register carries organizer state");
    assert_eq!(state.organization, None);
    let journal = session
        .material()
        .organizer_journal()
        .expect("the register carries the journal");
    assert!(journal
        .periods
        .iter()
        .all(|entries| entries.meeting.is_none()));
}
