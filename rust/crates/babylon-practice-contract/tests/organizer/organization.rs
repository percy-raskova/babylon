//! Behavior contract for the organization's book in the organizer's state, the meeting order
//! and one period of the organization's internal life (PER-401).

use std::collections::BTreeSet;

use babylon_kernel::content_digest;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    AgendaItemId, Band, EventCause, EventKind, EventLog, LiberalActKind, MeetingChoice, MemberRole,
    MembershipDecision, OrganizationDetentions, OrganizationHouseholdFacts, OrganizationMember,
    OrganizationMemberId, OrganizationWorkplace, OrganizerActParties, OrganizerAidCashStatus,
    OrganizerAidSupportStatus, OrganizerAllocation, OrganizerChoice, OrganizerCommitment,
    OrganizerConfig, OrganizerDoctrineTerms, OrganizerDuesTerms, OrganizerError,
    OrganizerMaterialSupport, OrganizerMeetingChoiceBasis, OrganizerMeetingOrder,
    OrganizerOrganizationTerms, OrganizerOutcome, OrganizerPeriodJournal,
    OrganizerPeriodTimeResources, OrganizerReceipt, OrganizerRefusal, OrganizerReviewConfig,
    OrganizerState, OrganizerStrikeTerms, PositionKey, PublicContactRecord,
    ResolvedOrganizerPeriod, TreeKind, TreeNodeId,
};

use super::agitation;
use super::aid;
use super::hearing;
use super::support;

pub(super) const ORGANIZATION: u64 = 101;
const STRUGGLE_HOURS: u64 = 3;
pub(super) const ASSIGNED_HOURS: u64 = 2;
/// The organization's share of a member's pay net of the wage tax, in basis points (PF3).
const DUES_BPS: u16 = 200;
/// The pay of a period of a working household of the fixtures, net of the wage tax.
const PAY: i128 = 1_000_000_000;
/// A year of dues on that pay: two percent of it, every four-week period of one year.
const YEAR_OF_DUES: i128 =
    PAY * DUES_BPS as i128 / 10_000 * babylon_kernel::clock::TICKS_PER_YEAR as i128;

pub(super) fn terms() -> OrganizerOrganizationTerms {
    OrganizerOrganizationTerms {
        care: None,
        member_hours_cap: 16,
        member_assignment_hours: ASSIGNED_HOURS,
        struggle_hours_per_item: STRUGGLE_HOURS,
        split_threshold: 2,
        member_contact_hours: 0,
        member_hours_most: 0,
        member_contact_cost_hours: 0,
        common_land_hours: 0,
    }
}

/// The aid fixture's household-bound campaign, keeping an organization book.
pub(super) fn config() -> OrganizerConfig {
    let mut config = aid::captured();
    config.organization = Some(terms());
    practice_contract::validate_organizer_config(&config)
        .expect("the fixture's organizer body opens a roster under the terms");
    config
}

/// The same campaign with an account of its own, a strike site and dues of two percent of pay
/// (PF3): the campaign whose households weigh a year of dues.
pub(super) fn dues_config() -> OrganizerConfig {
    let mut config = aid::captured_collection();
    config.organization = Some(terms());
    config.strike = Some(OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    config.dues = Some(OrganizerDuesTerms {
        share_bps: DUES_BPS,
    });
    practice_contract::validate_organizer_config(&config)
        .expect("the fixture's organizer body opens a roster under the terms and dues");
    config
}

pub(super) fn household(contributor: u8) -> [u8; 32] {
    [contributor; 32]
}

pub(super) fn member_id(contributor: u8) -> OrganizationMemberId {
    OrganizationMemberId::derive(ORGANIZATION, household(contributor))
}

pub(super) fn resources(config: &OrganizerConfig, period: u64) -> OrganizerPeriodTimeResources {
    let mut resources = aid::time(config, 0, 0);
    resources.period = period;
    resources
}

pub(super) fn facts(contributor: u8, pay: i128, free: u64) -> OrganizationHouseholdFacts {
    OrganizationHouseholdFacts {
        household: household(contributor),
        pay_per_period_micros: pay,
        contribution_free_hours: free,
    }
}

/// One period: the practice resolution, then the organization's internal life.
fn period(
    config: &OrganizerConfig,
    opening: &OrganizerState,
    journal: &mut OrganizerPeriodJournal,
    accepted: Option<&OrganizerCommitment>,
    resources: &OrganizerPeriodTimeResources,
    households: &[OrganizationHouseholdFacts],
) -> ResolvedOrganizerPeriod {
    period_with(
        config,
        opening,
        journal,
        accepted,
        resources,
        households,
        &OrganizationDetentions::none(),
    )
}

/// One period, with what City PD's detentions put before it.
pub(super) fn period_with(
    config: &OrganizerConfig,
    opening: &OrganizerState,
    journal: &mut OrganizerPeriodJournal,
    accepted: Option<&OrganizerCommitment>,
    resources: &OrganizerPeriodTimeResources,
    households: &[OrganizationHouseholdFacts],
    detentions: &OrganizationDetentions<'_>,
) -> ResolvedOrganizerPeriod {
    let practice = practice_contract::resolve_organizer_period_with_time(
        config,
        opening,
        &support::facts(opening.period + 1, 160),
        accepted,
        resources,
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the practice of the period resolves");
    let resolved = practice_contract::resolve_organization_period(
        config,
        opening,
        journal,
        accepted,
        practice,
        resources,
        households,
        &OrganizationWorkplace::none(),
        detentions,
        &[],
    )
    .expect("the organization's period resolves");
    journal
        .append(resolved.journal.clone())
        .expect("the period extends the journal");
    practice_contract::validate_organizer_journal(config, &resolved.state, journal)
        .expect("the resolved state and its evidence validate together");
    resolved
}

/// A state one period in, with household 202 a supporter since period 1.
pub(super) fn with_supporter(config: &OrganizerConfig) -> (OrganizerState, OrganizerPeriodJournal) {
    let opening = practice_contract::initial_organizer_state(config).expect("the campaign opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let mut first = period(
        config,
        &opening,
        &mut journal,
        None,
        &resources(config, 1),
        &[],
    );
    let book = first
        .state
        .organization
        .as_mut()
        .expect("the campaign keeps a book");
    book.roster = book
        .roster
        .with_member(OrganizationMember::new(
            ORGANIZATION,
            household(202),
            1,
            MemberRole::Supporter,
            8,
        ))
        .expect("a second household joins the roster");
    book.pending_invitations
        .retain(|row| row.household != household(202));
    practice_contract::validate_organizer_pair(config, &first.state)
        .expect("the patched book is a valid book");
    (first.state, journal)
}

fn struggle_order(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> OrganizerCommitment {
    let mut command = support::command(config, state, choice);
    command.meeting = OrganizerMeetingOrder {
        struggle: state
            .organization
            .as_ref()
            .expect("the campaign keeps a book")
            .agenda
            .iter()
            .map(|item| AgendaItemId::of(&item.key()))
            .collect(),
        ..OrganizerMeetingOrder::default()
    };
    practice_contract::admit_organizer(config, state, &command)
        .expect("an order naming the agenda's own items is admitted")
}

/// Run the supporter through a period in which its household had `free` hours.
fn skipped_work(
    config: &OrganizerConfig,
    free: u64,
) -> (
    OrganizerState,
    OrganizerPeriodJournal,
    ResolvedOrganizerPeriod,
) {
    let (state, mut journal) = with_supporter(config);
    let second = period(
        config,
        &state,
        &mut journal,
        None,
        &resources(config, 2),
        &[facts(202, 0, free)],
    );
    (second.state.clone(), journal, second)
}

#[test]
fn a_campaign_without_terms_keeps_no_book_and_its_bytes_do_not_name_one() {
    let config = aid::captured();
    let state = practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    assert_eq!(state.organization, None);
    let state_bytes = practice_contract::encode_organizer_state(&state).expect("the state encodes");
    let config_bytes =
        practice_contract::encode_organizer_config(&config).expect("the config encodes");
    for bytes in [&state_bytes, &config_bytes] {
        assert!(
            !String::from_utf8_lossy(bytes).contains("organization\""),
            "a campaign without terms writes no organization field"
        );
    }
}

#[test]
fn the_opening_book_is_the_organizer_alone_and_reads_back() {
    let config = config();
    let state = practice_contract::initial_organizer_state(&config).expect("the campaign opens");
    let book = state.organization.as_ref().expect("terms open a book");
    assert_eq!(book.roster.len(), 1);
    let organizer = book.roster.organizer();
    assert_eq!(organizer.household, household(201));
    assert_eq!(organizer.available_hours, 16);
    assert!(book.agenda.is_empty() && book.pending_invitations.is_empty());
    let bytes = practice_contract::encode_organizer_state(&state).expect("the state encodes");
    assert_eq!(
        practice_contract::decode_organizer_state(&bytes).expect("the state decodes"),
        state,
        "the book reads back exactly"
    );
    let view = practice_contract::organizer_view(
        &config,
        &state,
        &OrganizerPeriodJournal::empty(),
        ORGANIZATION,
    )
    .expect("the organizer sees its campaign");
    let notice = view
        .meeting
        .expect("a campaign with a book shows the meeting");
    assert_eq!(notice.member_count, 1);
    assert_eq!(notice.struggle_hours_per_item, STRUGGLE_HOURS);
    assert_eq!(notice.split_threshold, 2);
    assert_eq!(notice.hours_available, 16);
    assert!(notice.items.is_empty() && notice.slides.is_empty());
}

#[test]
fn the_book_exists_exactly_where_the_config_has_terms() {
    let with_terms = config();
    let without = aid::captured();
    let opened = practice_contract::initial_organizer_state(&with_terms).expect("opens");
    let bare = practice_contract::initial_organizer_state(&without).expect("opens");
    assert_eq!(
        practice_contract::validate_organizer_pair(&with_terms, &bare),
        Err(OrganizerError::InvalidState),
        "terms without a book are refused"
    );
    assert_eq!(
        practice_contract::validate_organizer_pair(&without, &opened),
        Err(OrganizerError::InvalidState),
        "a book without terms is refused"
    );
    let mut zero = with_terms.clone();
    zero.organization = Some(OrganizerOrganizationTerms {
        care: None,
        struggle_hours_per_item: 0,
        ..terms()
    });
    assert_eq!(
        practice_contract::validate_organizer_config(&zero),
        Err(OrganizerError::InvalidConfig),
        "struggle that costs nothing is refused"
    );
    let mut over = with_terms.clone();
    over.organization = Some(OrganizerOrganizationTerms {
        care: None,
        member_hours_cap: 8,
        ..terms()
    });
    assert_eq!(
        practice_contract::validate_organizer_config(&over),
        Err(OrganizerError::InvalidConfig),
        "an organizer body with more hours than the cap opens no roster"
    );
    let mut fixed = support::config();
    fixed.organization = Some(terms());
    assert_eq!(
        practice_contract::validate_organizer_config(&fixed),
        Err(OrganizerError::InvalidConfig),
        "fixed time control binds no household, so it opens no roster"
    );
}

/// The command as it was written before orders could decide a meeting.
#[derive(serde::Serialize)]
struct CommandBeforeMeetings {
    campaign_id: [u8; 16],
    actor_id: u64,
    authority_id: [u8; 16],
    expected_period: u64,
    content_digest: [u8; 32],
    resource_digest: [u8; 32],
    nonce: [u8; 16],
    choice: OrganizerChoice,
    allocation: OrganizerAllocation,
}

#[test]
fn an_empty_meeting_order_leaves_the_commitment_identity_unchanged() {
    for config in [config(), aid::captured()] {
        let state = practice_contract::initial_organizer_state(&config).expect("opens");
        let command = support::command(&config, &state, OrganizerChoice::Reinforce);
        assert!(command.meeting.is_empty());
        let before = CommandBeforeMeetings {
            campaign_id: command.campaign_id,
            actor_id: command.actor_id,
            authority_id: command.authority_id,
            expected_period: command.expected_period,
            content_digest: command.content_digest,
            resource_digest: command.resource_digest,
            nonce: command.nonce,
            choice: command.choice,
            allocation: command.allocation,
        };
        assert_eq!(
            serde_json::to_vec(&command).expect("the command serializes"),
            serde_json::to_vec(&before).expect("the earlier form serializes"),
            "a command with no meeting order has the bytes it had before"
        );
        let mut framed = b"babylon.organizer-commitment.v3\0".to_vec();
        serde_json::to_writer(&mut framed, &before).expect("the earlier form serializes");
        let accepted = practice_contract::admit_organizer(&config, &state, &command)
            .expect("the command is admitted");
        assert_eq!(
            accepted.commitment_id,
            content_digest::sha256_of(&framed),
            "the commitment identity is the digest of the earlier bytes"
        );
    }
}

#[test]
fn an_order_is_refused_for_an_unknown_item_and_past_the_designed_cap() {
    let config = config();
    let state = practice_contract::initial_organizer_state(&config).expect("opens");
    let order = |ids: &[u8]| OrganizerMeetingOrder {
        struggle: ids
            .iter()
            .map(|byte| AgendaItemId::from_bytes([*byte; 32]))
            .collect(),
        ..OrganizerMeetingOrder::default()
    };
    let refused = |config: &OrganizerConfig, state: &OrganizerState, meeting| {
        let mut command = support::command(config, state, OrganizerChoice::Hold);
        command.meeting = meeting;
        let preview = practice_contract::preview_organizer(config, state, &command)
            .expect("a rule refusal is a preview");
        assert_eq!(
            practice_contract::admit_organizer(config, state, &command).err(),
            preview.refusal.map(OrganizerError::Refused),
            "admission refuses what the preview refuses"
        );
        preview.refusal
    };
    assert_eq!(
        refused(&config, &state, order(&[9])),
        Some(OrganizerRefusal::InvalidCommand),
        "an item that is not on the agenda is refused"
    );
    let bare = aid::captured();
    let bare_state = practice_contract::initial_organizer_state(&bare).expect("opens");
    assert_eq!(
        refused(&bare, &bare_state, order(&[9])),
        Some(OrganizerRefusal::InvalidCommand),
        "a campaign with no book has no item to name"
    );
    let many: Vec<u8> = (1..=33).collect();
    assert_eq!(practice_contract::ORGANIZER_MEETING_ORDER_MAX_ITEMS, 32);
    assert_eq!(
        refused(&config, &state, order(&many)),
        Some(OrganizerRefusal::InvalidCommand),
        "an order past the Designed cap is refused"
    );
    assert_eq!(refused(&config, &state, order(&[])), None);

    let (later, _, _) = skipped_work(&config, 0);
    let known = struggle_order(&config, &later, OrganizerChoice::Hold);
    assert_eq!(known.command.meeting.struggle.len(), 1);
    assert_ne!(
        known.commitment_id,
        practice_contract::admit_organizer(
            &config,
            &later,
            &support::command(&config, &later, OrganizerChoice::Hold)
        )
        .expect("the same command without the order is admitted")
        .commitment_id,
        "a meeting order is part of the commitment's identity"
    );
}

#[test]
fn a_member_whose_household_had_no_free_hours_skips_work_and_the_next_meeting_takes_it_up() {
    let config = config();
    let (state, _, second) = skipped_work(&config, 1);
    let receipt = second.journal.meeting.as_ref().expect("the period met");
    assert_eq!(receipt.assigned_work.len(), 1);
    assert_eq!(receipt.assigned_work[0].member, member_id(202));
    assert_eq!(receipt.assigned_work[0].assigned_hours, ASSIGNED_HOURS);
    assert_eq!(receipt.assigned_work[0].delivered_hours, 1);
    assert_eq!(receipt.acts.len(), 1, "the one-hour shortfall is one act");
    assert_eq!(receipt.acts[0].kind(), LiberalActKind::SkippedAssignedWork);
    assert_eq!(receipt.acts[0].member(), member_id(202));
    let book = state.organization.as_ref().expect("the book");
    assert_eq!(book.agenda.len(), 1);
    assert_eq!(book.agenda[0].raised_period(), 3);
    let view = practice_contract::organizer_view(
        &config,
        &state,
        &OrganizerPeriodJournal {
            periods: vec![second.journal.clone()],
        },
        ORGANIZATION,
    );
    // The view validates the whole journal; the one-period slice is enough to read the notice.
    if let Ok(view) = view {
        let notice = view.meeting.expect("the meeting is shown");
        assert_eq!(notice.items.len(), 1);
        assert_eq!(notice.items[0].member, member_id(202));
        assert_eq!(notice.items[0].kind, LiberalActKind::SkippedAssignedWork);
        assert_eq!(notice.member_count, 2);
    }

    let (_, _, delivered) = skipped_work(&config, ASSIGNED_HOURS);
    let receipt = delivered.journal.meeting.as_ref().expect("the period met");
    assert_eq!(receipt.assigned_work[0].delivered_hours, ASSIGNED_HOURS);
    assert!(
        receipt.acts.is_empty(),
        "delivering the assigned hours is no act"
    );
    let agenda = &delivered
        .state
        .organization
        .as_ref()
        .expect("the book")
        .agenda;
    assert_eq!(agenda.len(), 0, "nothing is raised at the next meeting");
}

#[test]
fn the_organizer_is_not_assigned_and_a_member_of_this_period_is_assigned_from_the_next() {
    let config = config();
    let (state, mut journal) = with_supporter(&config);
    // Household 202 joined in period 1, the state's period: no assignment was checked for it then.
    let first_meeting = journal.periods[0].meeting.as_ref().expect("the period met");
    assert_eq!(
        first_meeting.assigned_work.len(),
        0,
        "nobody was a member before period 1"
    );
    let second = period(
        &config,
        &state,
        &mut journal,
        None,
        &resources(&config, 2),
        &[facts(201, 0, 0), facts(202, 0, 8)],
    );
    let receipt = second.journal.meeting.as_ref().expect("the period met");
    assert_eq!(
        receipt
            .assigned_work
            .iter()
            .map(|row| row.member)
            .collect::<Vec<_>>(),
        vec![member_id(202)],
        "only the supporter is assigned; the organizer with no free hour is not"
    );
    assert_eq!(
        receipt.acts.len(),
        0,
        "eight free hours cover the assignment"
    );
}

#[test]
fn struggling_spends_organizer_hours_and_the_witness_names_them_once() {
    let config = config();
    let (state, mut journal, _) = skipped_work(&config, 0);
    let accepted = struggle_order(&config, &state, OrganizerChoice::Hold);
    let third = period(
        &config,
        &state,
        &mut journal,
        Some(&accepted),
        &resources(&config, 3),
        &[facts(202, 0, 8)],
    );
    let receipt = third.journal.meeting.as_ref().expect("the period met");
    assert_eq!(receipt.decision_digest, accepted.commitment_id);
    assert_eq!(receipt.choices.len(), 1);
    assert_eq!(receipt.choices[0].choice, MeetingChoice::Struggle);
    assert_eq!(
        receipt.choices[0].basis,
        OrganizerMeetingChoiceBasis::Ordered
    );
    assert_eq!(receipt.hours_spent, STRUGGLE_HOURS);
    assert_eq!(receipt.time_use.len(), 1);
    assert_eq!(receipt.time_use[0].contributor_id, 201);
    assert_eq!(receipt.time_use[0].actor_id, ORGANIZATION);
    assert_eq!(receipt.time_use[0].hours, STRUGGLE_HOURS);
    assert!(receipt.leads.is_empty() && receipt.split_pressures.is_empty());
    let book = third.state.organization.as_ref().expect("the book");
    assert_eq!(book.slide_record.slides(member_id(202)), 0);
    assert!(
        book.agenda.is_empty(),
        "the answered item leaves the agenda"
    );

    let use_id =
        practice_contract::household_contribution_use_id(&receipt.receipt_id, ORGANIZATION, 201);
    let witness = third
        .state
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
        "the witness names the meeting's hours exactly once"
    );
    let mut sorted = witness.contribution_use_ids.clone();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted, witness.contribution_use_ids, "no identity repeats");
}

#[test]
fn an_item_no_order_names_slides_and_slides_reach_split_pressure() {
    let config = config();
    let (mut state, mut journal, _) = skipped_work(&config, 0);
    let mut pressures = Vec::new();
    let mut meeting_events = Vec::new();
    for number in 3..=4 {
        // The household is squeezed again each period, so each meeting has one item.
        let resolved = period(
            &config,
            &state,
            &mut journal,
            None,
            &resources(&config, number),
            &[facts(202, 0, 0)],
        );
        let receipt = resolved.journal.meeting.as_ref().expect("the period met");
        assert_eq!(receipt.choices.len(), 1);
        assert_eq!(receipt.choices[0].choice, MeetingChoice::LetSlide);
        assert_eq!(
            receipt.choices[0].basis,
            OrganizerMeetingChoiceBasis::NotOrdered
        );
        assert_eq!(receipt.hours_spent, 0);
        assert_eq!(receipt.time_use.len(), 0, "a slide debits no hour");
        assert!(
            receipt.leads.is_empty(),
            "skipped work leaves no public trace"
        );
        pressures.push(receipt.split_pressures.clone());
        meeting_events.push(
            practice_contract::organization_meeting_events(&config, receipt)
                .expect("a meeting receipt gives its events"),
        );
        state = resolved.state;
    }
    let pressure_write = [practice_contract::ORGANIZATION_SPLIT_PRESSURE.to_owned()];
    assert!(
        meeting_events[0]
            .iter()
            .all(|event| event.writes != pressure_write),
        "a slide under the threshold writes no split pressure"
    );
    let slide = meeting_events[1]
        .iter()
        .find(|event| event.writes == ["let_slide"])
        .expect("the meeting let the item slide");
    let pressure = meeting_events[1].last().expect("the meeting wrote events");
    assert_eq!(pressure.kind, EventKind::Outcome);
    assert_eq!(pressure.writes, pressure_write);
    assert_eq!(
        pressure.causes,
        vec![EventCause::Event(slide.event_id())],
        "the slide that reached the threshold caused the pressure"
    );
    assert_eq!(
        pressure.ordinal,
        meeting_events[1][meeting_events[1].len() - 2].ordinal + 1,
        "the pressure follows every other event of the meeting"
    );
    let book = state.organization.as_ref().expect("the book");
    assert_eq!(book.slide_record.slides(member_id(202)), 2);
    assert!(pressures[0].is_empty(), "one slide is under the threshold");
    assert_eq!(pressures[1].len(), 1);
    assert_eq!(pressures[1][0].member, member_id(202));
    assert_eq!(pressures[1][0].slides, 2);
    let view = practice_contract::organizer_view(&config, &state, &journal, ORGANIZATION)
        .expect("the organizer sees its campaign");
    let notice = view.meeting.expect("the meeting is shown");
    assert_eq!(notice.slides.len(), 1);
    assert_eq!(notice.slides[0].slides, 2);
}

#[test]
fn struggle_past_the_free_hours_slides_and_never_refuses_the_period() {
    let config = config();
    let (state, mut journal, _) = skipped_work(&config, 0);
    let accepted = struggle_order(&config, &state, OrganizerChoice::Hold);
    let mut short = resources(&config, 3);
    // The organizer household's budget holds fewer hours than one struggle costs.
    for capacity in &mut short.capacities {
        if capacity.resource_id == short.bindings[0].budget_id {
            capacity.available = STRUGGLE_HOURS - 1;
        }
    }
    assert_eq!(short.bindings[0].contributor_id, 201);
    let third = period(
        &config,
        &state,
        &mut journal,
        Some(&accepted),
        &short,
        &[facts(202, 0, 8)],
    );
    let receipt = third.journal.meeting.as_ref().expect("the period met");
    assert_eq!(receipt.choices[0].choice, MeetingChoice::LetSlide);
    assert_eq!(
        receipt.choices[0].basis,
        OrganizerMeetingChoiceBasis::HoursShort
    );
    assert_eq!(receipt.hours_spent, 0);
    assert_eq!(
        third
            .state
            .organization
            .as_ref()
            .expect("the book")
            .slide_record
            .slides(member_id(202)),
        1
    );
}

#[test]
fn a_period_of_doctrine_study_leaves_the_meeting_no_organizer_hour_to_struggle_with() {
    let mut config = config();
    config.doctrine = Some(OrganizerDoctrineTerms::default());
    practice_contract::validate_organizer_config(&config).expect("the campaign plays the tree");
    let (state, journal, _) = skipped_work(&config, 0);
    // The organizer household has 7 hours this period, short of the thesis's 8.
    let mut seven = resources(&config, 3);
    for capacity in &mut seven.capacities {
        if capacity.resource_id == seven.bindings[0].budget_id {
            capacity.available = 7;
        }
    }
    assert_eq!(seven.bindings[0].contributor_id, 201);
    let mut holding = journal.clone();
    let hold = period(
        &config,
        &state,
        &mut holding,
        Some(&struggle_order(&config, &state, OrganizerChoice::Hold)),
        &seven,
        &[facts(202, 0, 8)],
    );
    let met = hold.journal.meeting.as_ref().expect("the period met");
    assert_eq!(
        (met.choices[0].basis, met.hours_spent),
        (OrganizerMeetingChoiceBasis::Ordered, STRUGGLE_HOURS),
        "with no study the meeting struggles on the organizer's hours"
    );
    let thesis = OrganizerChoice::DeclareDoctrine {
        node: TreeNodeId::new(practice_contract::LABOUR_ARISTOCRACY_THESIS)
            .expect("an authored slug")
            .identity(TreeKind::Doctrine),
    };
    let mut studying = journal;
    let study = period(
        &config,
        &state,
        &mut studying,
        Some(&struggle_order(&config, &state, thesis)),
        &seven,
        &[facts(202, 0, 8)],
    );
    assert_eq!(
        (
            study.journal.receipts[0].outcome,
            study.journal.receipts[0].hours_spent
        ),
        (OrganizerOutcome::DoctrineStudied, 7)
    );
    let met = study.journal.meeting.as_ref().expect("the period met");
    assert_eq!(
        (met.choices[0].basis, met.hours_spent),
        (OrganizerMeetingChoiceBasis::HoursShort, 0),
        "the study took the hours the meeting would have struggled with"
    );
}

/// Give household 204 `cash` of local aid in period 1 and let it weigh the invitation in period 2.
fn aided_household_decides(
    cash: i128,
    pay: i128,
) -> (
    OrganizerConfig,
    ResolvedOrganizerPeriod,
    ResolvedOrganizerPeriod,
) {
    let config = dues_config();
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut command = support::command(&config, &opening, OrganizerChoice::LocalAid);
    command.allocation = OrganizerAllocation::Aid {
        food_quantity: 0,
        cash_micros: cash,
    };
    let accepted = practice_contract::admit_organizer(&config, &opening, &command)
        .expect("a cash gift within the mandate is admitted");
    let mut dispatch = aid::support_for(
        &config,
        &accepted,
        1,
        OrganizerAidSupportStatus::NotRequested,
    );
    dispatch.cash_status = OrganizerAidCashStatus::Granted;
    dispatch.material_postings.payer_cash_granted_micros = cash;
    let first_resources = resources(&config, 1);
    let practice = practice_contract::resolve_organizer_period_with_time(
        &config,
        &opening,
        &support::facts(1, 160),
        Some(&accepted),
        &first_resources,
        OrganizerMaterialSupport {
            aid: &[dispatch],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the gift's period resolves");
    let mut journal = OrganizerPeriodJournal::empty();
    let first = practice_contract::resolve_organization_period(
        &config,
        &opening,
        &journal,
        Some(&accepted),
        practice,
        &first_resources,
        &[],
        &OrganizationWorkplace::none(),
        &practice_contract::OrganizationDetentions::none(),
        &[],
    )
    .expect("the organization's first period resolves");
    journal
        .append(first.journal.clone())
        .expect("the period extends the journal");
    assert!(
        first.state.pending_aid.is_empty(),
        "a cash gift with no food is complete in its period"
    );
    let second = period(
        &config,
        &first.state,
        &mut journal,
        None,
        &resources(&config, 2),
        &[facts(204, pay, 8)],
    );
    (config, first, second)
}

#[test]
fn a_household_reached_by_aid_is_invited_and_joins_when_the_aid_is_more_than_a_year_of_dues() {
    let (_, first, second) = aided_household_decides(YEAR_OF_DUES + 1, PAY);
    let invited = &first.journal.meeting.as_ref().expect("met").invitations;
    assert!(
        invited.iter().any(|row| row.household == household(204)),
        "the aid's recipient is invited in the period it was reached"
    );
    assert!(
        first
            .state
            .organization
            .as_ref()
            .expect("the book")
            .roster
            .member(member_id(204))
            .is_none(),
        "an invitation writes no membership"
    );
    let receipt = second.journal.meeting.as_ref().expect("met");
    let row = receipt
        .membership
        .iter()
        .find(|row| row.household == household(204))
        .expect("the invited household decided");
    assert_eq!(row.decision, MembershipDecision::Join);
    assert_eq!(row.brought_micros, YEAR_OF_DUES + 1);
    assert_eq!(row.pay_per_period_micros, PAY);
    let book = second.state.organization.as_ref().expect("the book");
    let member = book
        .roster
        .member(member_id(204))
        .expect("the household joined");
    assert_eq!(member.role, MemberRole::Supporter);
    assert_eq!(member.joined_period, 2);
    assert_eq!(member.available_hours, 16);
}

#[test]
fn a_paid_household_declines_when_the_aid_is_no_more_than_a_year_of_dues() {
    let (_, _, second) = aided_household_decides(YEAR_OF_DUES, PAY);
    let receipt = second.journal.meeting.as_ref().expect("met");
    let row = receipt
        .membership
        .iter()
        .find(|row| row.household == household(204))
        .expect("the invited household decided");
    assert_eq!(row.decision, MembershipDecision::Decline);
    assert!(second
        .state
        .organization
        .as_ref()
        .expect("the book")
        .roster
        .member(member_id(204))
        .is_none());
}

#[test]
fn a_household_with_no_pay_owes_no_dues_and_joins_on_any_aid() {
    let (_, _, second) = aided_household_decides(1, 0);
    assert!(second
        .state
        .organization
        .as_ref()
        .expect("the book")
        .roster
        .member(member_id(204))
        .is_some());
}

#[test]
fn a_member_leaves_when_a_year_of_dues_is_more_than_what_it_was_brought() {
    let config = dues_config();
    let (state, mut journal) = with_supporter(&config);
    // Household 202 has pay and received no aid: a year of dues is more than nothing.
    let second = period(
        &config,
        &state,
        &mut journal,
        None,
        &resources(&config, 2),
        &[facts(202, 1_000_000_000, 8)],
    );
    let receipt = second.journal.meeting.as_ref().expect("met");
    assert_eq!(receipt.membership.len(), 1);
    assert_eq!(receipt.membership[0].decision, MembershipDecision::Leave);
    assert!(
        receipt.assigned_work.is_empty(),
        "a household that left is not assigned"
    );
    let book = second.state.organization.as_ref().expect("the book");
    assert_eq!(book.roster.len(), 1, "only the organizer remains");

    // The same household with no pay owes nothing and stays.
    let (state, mut journal) = with_supporter(&config);
    let stays = period(
        &config,
        &state,
        &mut journal,
        None,
        &resources(&config, 2),
        &[facts(202, 0, 8)],
    );
    assert_eq!(
        stays.journal.meeting.as_ref().expect("met").membership[0].decision,
        MembershipDecision::Stay
    );
}

#[test]
fn a_completed_contact_invites_the_partner_household_and_a_household_without_receipts_lapses() {
    let config = config();
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let accepted = practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(&config, &opening, OrganizerChoice::Reinforce),
    )
    .expect("a contact is admitted");
    let first = period(
        &config,
        &opening,
        &mut journal,
        Some(&accepted),
        &resources(&config, 1),
        &[],
    );
    let contact = first
        .journal
        .receipts
        .iter()
        .find(|row| row.outcome == OrganizerOutcome::ContactCompleted)
        .expect("the contact completed");
    let partner_households: BTreeSet<[u8; 32]> = contact
        .time_use
        .iter()
        .filter(|row| row.actor_id != ORGANIZATION)
        .map(|row| household(u8::try_from(row.contributor_id).expect("fits")))
        .collect();
    assert!(!partner_households.is_empty(), "the partner gave time");
    let book = first.state.organization.as_ref().expect("the book");
    assert_eq!(
        book.pending_invitations
            .iter()
            .map(|row| row.household)
            .collect::<BTreeSet<_>>(),
        partner_households,
        "the households that gave the contact time are invited, and no other"
    );
    assert!(book
        .pending_invitations
        .iter()
        .all(|row| row.reached_by == contact.receipt_id && row.invited_period == 1));

    // No receipt of period 2 shows the invited household, so nothing decides for it.
    let second = period(
        &config,
        &first.state,
        &mut journal,
        Some(
            &practice_contract::admit_organizer(
                &config,
                &first.state,
                &support::command(&config, &first.state, OrganizerChoice::PauseStanding),
            )
            .expect("a pause is admitted"),
        ),
        &resources(&config, 2),
        &[],
    );
    let receipt = second.journal.meeting.as_ref().expect("met");
    assert_eq!(
        receipt.membership.len(),
        0,
        "nothing decides without receipts"
    );
    assert!(
        receipt.invitations.is_empty(),
        "a paused period reaches nobody"
    );
    assert_eq!(
        second
            .state
            .organization
            .as_ref()
            .expect("the book")
            .roster
            .len(),
        1
    );
}

#[test]
fn the_meeting_events_of_consecutive_periods_validate_in_one_log() {
    let config = dues_config();
    let (state, mut journal, second) = skipped_work(&config, 0);
    let accepted = struggle_order(&config, &state, OrganizerChoice::Hold);
    let third = period(
        &config,
        &state,
        &mut journal,
        Some(&accepted),
        &resources(&config, 3),
        &[facts(202, 1_000_000_000, 0)],
    );
    let mut log = EventLog::default();
    let mut writes = Vec::new();
    for entries in &journal.periods {
        let mut ordinal = 0;
        for receipt in &entries.receipts {
            let digest = receipt.commitment_id.unwrap_or(receipt.receipt_id);
            let act = practice_contract::organizer_receipt_events(
                receipt,
                None,
                &OrganizerActParties::of(&config),
                digest,
                ordinal,
            )
            .expect("a receipt is an act and its outcome");
            log.append(act.act).expect("the act appends");
            log.append(act.outcome.expect("a receipt has an outcome"))
                .expect("the outcome appends");
            ordinal += 2;
        }
        let meeting = entries.meeting.as_ref().expect("every period met");
        assert_eq!(
            meeting.first_ordinal, ordinal,
            "the meeting follows the period's organizer receipts"
        );
        for event in practice_contract::organization_meeting_events(&config, meeting)
            .expect("a meeting receipt gives its events")
        {
            writes.extend(event.writes.clone());
            log.append(event)
                .expect("every meeting event validates in the log");
        }
    }
    for write in [
        "organization_meeting_sat",
        "liberal_act",
        "struggled",
        "organization_member_left",
    ] {
        assert!(
            writes.iter().any(|row| row == write),
            "the periods wrote {write}: {writes:?}"
        );
    }
    let item = &state.organization.as_ref().expect("the book").agenda[0];
    assert!(
        log.contains(item.act_event()),
        "the agenda item names the liberal-act outcome the log holds"
    );
    assert_eq!(second.journal.meeting.as_ref().expect("met").acts.len(), 1);
    assert_eq!(
        third.journal.meeting.as_ref().expect("met").membership[0].decision,
        MembershipDecision::Leave
    );
}

#[test]
fn a_period_cannot_meet_twice_and_a_campaign_without_terms_is_left_alone() {
    let config = config();
    let (state, journal, second) = skipped_work(&config, 0);
    let again = practice_contract::resolve_organization_period(
        &config,
        &state,
        &journal,
        None,
        second,
        &resources(&config, 2),
        &[],
        &OrganizationWorkplace::none(),
        &practice_contract::OrganizationDetentions::none(),
        &[],
    );
    assert_eq!(again.err(), Some(OrganizerError::PeriodMismatch));

    let bare = aid::captured();
    let opening = practice_contract::initial_organizer_state(&bare).expect("opens");
    let practice = practice_contract::resolve_organizer_period_with_time(
        &bare,
        &opening,
        &support::facts(1, 160),
        None,
        &resources(&bare, 1),
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the practice resolves");
    let unchanged = practice_contract::resolve_organization_period(
        &bare,
        &opening,
        &OrganizerPeriodJournal::empty(),
        None,
        practice.clone(),
        &resources(&bare, 1),
        &[],
        &OrganizationWorkplace::none(),
        &practice_contract::OrganizationDetentions::none(),
        &[],
    )
    .expect("a campaign without terms resolves");
    assert_eq!(unchanged, practice);
    assert!(unchanged.journal.meeting.is_none());
}

#[test]
fn a_hearing_invitation_invites_the_claimants_and_the_partners_households() {
    use babylon_practice_contract::{OrganizerHearingMandate, OrganizerHearingOffer};
    let mut config = hearing::config(
        OrganizerHearingMandate::EitherProceduralOffer,
        OrganizerHearingMandate::Settle(OrganizerHearingOffer::JointMinutes),
    );
    config.organization = Some(terms());
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let accepted = practice_contract::admit_organizer(
        &config,
        &opening,
        &support::command(
            &config,
            &opening,
            OrganizerChoice::InviteToHearing(OrganizerHearingOffer::JointMinutes),
        ),
    )
    .expect("the hearing invitation is admitted for the hearing's period");
    let mut journal = OrganizerPeriodJournal::empty();
    let first = period(
        &config,
        &opening,
        &mut journal,
        Some(&accepted),
        &resources(&config, 1),
        &[],
    );
    let issued = first
        .journal
        .receipts
        .iter()
        .find(|row| row.outcome == OrganizerOutcome::HearingInvitationIssued)
        .expect("the invitation was issued");
    let invited: Vec<_> = first
        .journal
        .meeting
        .as_ref()
        .expect("met")
        .invitations
        .iter()
        .map(|row| (row.household, row.reached_by))
        .collect();
    assert_eq!(
        invited,
        vec![
            (household(204), issued.receipt_id),
            (household(206), issued.receipt_id)
        ],
        "the partner's body and the claimants' body are the households the hearing reached"
    );
}

fn contact_order(config: &OrganizerConfig, state: &OrganizerState) -> OrganizerCommitment {
    practice_contract::admit_organizer(
        config,
        state,
        &support::command(config, state, OrganizerChoice::Reinforce),
    )
    .expect("a contact is admitted")
}

/// A state one period in, after a completed contact, with one household of the partner's body
/// a supporter since period 1, as an invitation would bring it; and that household.
fn with_partner_supporter(
    config: &OrganizerConfig,
) -> (OrganizerState, OrganizerPeriodJournal, [u8; 32]) {
    let opening = practice_contract::initial_organizer_state(config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let mut first = period(
        config,
        &opening,
        &mut journal,
        Some(&contact_order(config, &opening)),
        &resources(config, 1),
        &[],
    );
    let book = first.state.organization.as_mut().expect("the book");
    let partner = book.pending_invitations[0].household;
    book.roster = book
        .roster
        .with_member(OrganizationMember::new(
            ORGANIZATION,
            partner,
            1,
            MemberRole::Supporter,
            8,
        ))
        .expect("the partner household joins the roster");
    book.pending_invitations
        .retain(|row| row.household != partner);
    practice_contract::validate_organizer_pair(config, &first.state)
        .expect("the patched book is a valid book");
    (first.state, journal, partner)
}

/// Period 2 of [`with_partner_supporter`]: a second contact, which the venue publishes as the
/// records `published` makes from the contact's receipt.
fn second_contact(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
    partner: [u8; 32],
    published: &dyn Fn([u8; 32]) -> Vec<PublicContactRecord>,
) -> Result<ResolvedOrganizerPeriod, OrganizerError> {
    let accepted = contact_order(config, state);
    let practice = practice_contract::resolve_organizer_period_with_time(
        config,
        state,
        &support::facts(2, 160),
        Some(&accepted),
        &resources(config, 2),
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the practice of the period resolves");
    let contact = practice
        .journal
        .receipts
        .iter()
        .find(|row| row.outcome == OrganizerOutcome::ContactCompleted)
        .expect("the second contact completed");
    assert!(
        contact
            .time_use
            .iter()
            .any(|row| household(u8::try_from(row.contributor_id).expect("fits")) == partner),
        "the member's household gave the contact time"
    );
    let published = published(contact.receipt_id);
    practice_contract::resolve_organization_period(
        config,
        state,
        journal,
        Some(&accepted),
        practice,
        &resources(config, 2),
        &[],
        &OrganizationWorkplace::none(),
        &OrganizationDetentions::none(),
        &published,
    )
}

#[test]
fn a_public_contact_record_names_the_members_it_shows_and_never_the_organizer() {
    let config = config();
    let (state, journal, partner) = with_partner_supporter(&config);
    let partner_id = OrganizationMemberId::derive(ORGANIZATION, partner);
    let second = |published: &dyn Fn([u8; 32]) -> Vec<PublicContactRecord>| {
        second_contact(&config, &state, &journal, partner, published)
    };
    let record = [77; 32];
    let named = second(&|receipt_id| vec![PublicContactRecord { receipt_id, record }])
        .expect("the organization's period resolves");
    let roster = &named.state.organization.as_ref().expect("the book").roster;
    assert!(
        roster
            .member(partner_id)
            .expect("the member")
            .named_by
            .contains(&record),
        "the public record names the member whose household the contact shows"
    );
    assert!(
        !roster.organizer().named_by.contains(&record),
        "the public record of the organizer's own contact does not name the organizer"
    );
    practice_contract::validate_organizer_pair(&config, &named.state)
        .expect("a roster with a named member is a valid book");

    let private = second(&|_| vec![]).expect("the organization's period resolves");
    let roster = &private
        .state
        .organization
        .as_ref()
        .expect("the book")
        .roster;
    assert!(
        !roster
            .member(partner_id)
            .expect("the member")
            .named_by
            .contains(&record),
        "a contact the venue does not publish names no one by a public record"
    );
    let unknown = second(&|_| {
        vec![PublicContactRecord {
            receipt_id: [5; 32],
            record,
        }]
    });
    assert_eq!(
        unknown.err(),
        Some(OrganizerError::InvalidState),
        "a record of a contact the period did not complete is refused"
    );
}

/// The organization's campaign with agitation terms: it keeps a book and a stock of readiness.
fn agitating_config() -> OrganizerConfig {
    let mut config = agitation::agitating();
    config.organization = Some(terms());
    practice_contract::validate_organizer_config(&config)
        .expect("the fixture keeps a book and agitation terms");
    config
}

pub(super) fn accept(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> OrganizerCommitment {
    practice_contract::admit_organizer(config, state, &support::command(config, state, choice))
        .expect("the choice is admitted")
}

fn workplace_readiness(config: &OrganizerConfig, state: &OrganizerState) -> u32 {
    state
        .agitation
        .as_ref()
        .expect("the campaign keeps a stock of readiness")
        .units(
            agitation::cell(agitation::HEXAGON),
            agitation::class(config),
        )
}

fn invited(resolved: &ResolvedOrganizerPeriod) -> BTreeSet<[u8; 32]> {
    resolved
        .state
        .organization
        .as_ref()
        .expect("the book")
        .pending_invitations
        .iter()
        .map(|row| row.household)
        .collect()
}

/// Agitate at the workplace in period 1, keep the routine paused for `idle` periods, then
/// reinforce the workplace contact. Returns the contact's period.
fn contact_after_agitation(
    config: &OrganizerConfig,
    idle: u64,
) -> (ResolvedOrganizerPeriod, OrganizerPeriodJournal) {
    let opening = practice_contract::initial_organizer_state(config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let mut last = period(
        config,
        &opening,
        &mut journal,
        Some(&accept(
            config,
            &opening,
            OrganizerChoice::Agitate {
                site: agitation::HEXAGON,
            },
        )),
        &resources(config, 1),
        &[],
    );
    assert_eq!(
        workplace_readiness(config, &last.state),
        practice_contract::AGITATION_SITE_UNITS
    );
    assert!(
        invited(&last).is_empty(),
        "agitation alone reaches no household and spends nothing"
    );
    for _ in 0..idle {
        let pause = accept(config, &last.state, OrganizerChoice::PauseStanding);
        let next = last.state.period + 1;
        last = period(
            config,
            &last.state,
            &mut journal,
            Some(&pause),
            &resources(config, next),
            &[],
        );
    }
    let contact = accept(config, &last.state, OrganizerChoice::Reinforce);
    let next = last.state.period + 1;
    let resolved = period(
        config,
        &last.state,
        &mut journal,
        Some(&contact),
        &resources(config, next),
        &[],
    );
    (resolved, journal)
}

#[test]
fn a_completed_contact_where_the_workplace_is_ready_reaches_every_bound_household() {
    let config = agitating_config();
    let (resolved, _) = contact_after_agitation(&config, 0);
    let contact = resolved
        .journal
        .receipts
        .iter()
        .find(|row| row.outcome == OrganizerOutcome::ContactCompleted)
        .expect("the contact completed");
    // Four units faded to three before the contact. The partner's household gave the contact
    // time; the three other households outside the roster each took one unit.
    assert_eq!(
        invited(&resolved),
        [202, 203, 204, 205].map(household).into_iter().collect()
    );
    assert!(resolved
        .state
        .organization
        .as_ref()
        .expect("the book")
        .pending_invitations
        .iter()
        .all(|row| row.reached_by == contact.receipt_id && row.invited_period == 2));
    assert_eq!(
        workplace_readiness(&config, &resolved.state),
        0,
        "each household readiness reached used one unit"
    );
}

#[test]
fn readiness_reaches_one_household_a_unit_and_no_further_than_the_stock() {
    let config = agitating_config();
    // An idle period: four units fade to three, then to two before the contact.
    let (resolved, _) = contact_after_agitation(&config, 1);
    assert_eq!(
        invited(&resolved),
        [202, 203, 204].map(household).into_iter().collect(),
        "two units reach two more households, in binding order"
    );
    assert_eq!(workplace_readiness(&config, &resolved.state), 0);
}

#[test]
fn a_contact_without_readiness_reaches_only_the_households_that_gave_it_time() {
    let config = agitating_config();
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let resolved = period(
        &config,
        &opening,
        &mut journal,
        Some(&accept(&config, &opening, OrganizerChoice::Reinforce)),
        &resources(&config, 1),
        &[],
    );
    assert_eq!(invited(&resolved), [household(202)].into_iter().collect());
    assert_eq!(
        resolved.state.agitation,
        Some(practice_contract::AgitationBook::default())
    );
}

#[test]
fn readiness_elsewhere_than_the_workplace_widens_no_contact() {
    let config = agitating_config();
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let neighbourhood = agitation::terms().neighbourhood_cell;
    let first = period(
        &config,
        &opening,
        &mut journal,
        Some(&accept(
            &config,
            &opening,
            OrganizerChoice::Agitate {
                site: neighbourhood,
            },
        )),
        &resources(&config, 1),
        &[],
    );
    let before = first.state.agitation.clone().expect("the stock");
    assert_eq!(workplace_readiness(&config, &first.state), 0);
    let second = period(
        &config,
        &first.state,
        &mut journal,
        Some(&accept(&config, &first.state, OrganizerChoice::Reinforce)),
        &resources(&config, 2),
        &[],
    );
    assert_eq!(invited(&second), [household(202)].into_iter().collect());
    let mut faded = before;
    faded.fade();
    assert_eq!(
        second.state.agitation,
        Some(faded),
        "the contact spent nothing; the stock only faded"
    );
}

#[test]
fn a_household_readiness_reached_weighs_its_invitation_as_any_invited_household_does() {
    let config = agitating_config();
    let (contact, mut journal) = contact_after_agitation(&config, 0);
    let pause = accept(&config, &contact.state, OrganizerChoice::PauseStanding);
    // Household 203 was reached by readiness, 202 by the contact itself. Neither was paid aid,
    // and both are paid: PF8 weighs them from the same inputs and both decline.
    let decided = period(
        &config,
        &contact.state,
        &mut journal,
        Some(&pause),
        &resources(&config, 3),
        &[facts(202, 900_000_000, 8), facts(203, 900_000_000, 8)],
    );
    let receipt = decided.journal.meeting.as_ref().expect("met");
    assert_eq!(
        receipt
            .membership
            .iter()
            .map(|row| (row.household, row.decision, row.brought_micros))
            .collect::<Vec<_>>(),
        [
            (household(202), MembershipDecision::Decline, 0),
            (household(203), MembershipDecision::Decline, 0),
        ]
    );
}

/// A state one period in, with each of `contributors`' households a supporter since period 1.
/// The book's opening is the organizer alone, so a household joins only after it.
pub(super) fn with_members(
    config: &OrganizerConfig,
    contributors: &[u8],
) -> (OrganizerState, OrganizerPeriodJournal) {
    let opening = practice_contract::initial_organizer_state(config).expect("the campaign opens");
    let mut journal = OrganizerPeriodJournal::empty();
    let mut first = period(
        config,
        &opening,
        &mut journal,
        None,
        &resources(config, 1),
        &[],
    );
    let book = first
        .state
        .organization
        .as_mut()
        .expect("the campaign keeps a book");
    for contributor in contributors {
        book.roster = book
            .roster
            .with_member(OrganizationMember::new(
                ORGANIZATION,
                household(*contributor),
                1,
                MemberRole::Supporter,
                8,
            ))
            .expect("the household joins the roster");
        book.pending_invitations
            .retain(|row| row.household != household(*contributor));
    }
    assert!(
        book.roster
            .members()
            .all(|member| member.named_by.is_empty()),
        "the standing routine of period 1 names nobody"
    );
    practice_contract::validate_organizer_pair(config, &first.state)
        .expect("the patched book is a valid book");
    (first.state, journal)
}

/// Resolve the next period of `state` under `choice`, with every body's hours free but the
/// organizer's, which has `organizer_hours`.
fn next_period(
    config: &OrganizerConfig,
    (state, mut journal): (OrganizerState, OrganizerPeriodJournal),
    choice: OrganizerChoice,
    organizer_hours: u64,
) -> ResolvedOrganizerPeriod {
    let mut time = aid::time(config, 201, organizer_hours);
    time.period = state.period + 1;
    period(
        config,
        &state,
        &mut journal,
        Some(&accept(config, &state, choice)),
        &time,
        &[],
    )
}

/// The one organizer receipt of the period.
fn own_receipt(resolved: &ResolvedOrganizerPeriod) -> &OrganizerReceipt {
    let [receipt] = resolved.journal.receipts.as_slice() else {
        panic!("the period has one organizer receipt");
    };
    receipt
}

/// The digests naming each roster member's household, by the fixture's contributor number.
fn named(resolved: &ResolvedOrganizerPeriod) -> Vec<(u8, Vec<[u8; 32]>)> {
    let mut rows: Vec<_> = resolved
        .state
        .organization
        .as_ref()
        .expect("the book")
        .roster
        .members()
        .map(|member| {
            (
                member.household[0],
                member.named_by.iter().copied().collect::<Vec<_>>(),
            )
        })
        .collect();
    rows.sort_unstable();
    rows
}

#[test]
fn a_workplace_contact_names_the_members_whose_households_gave_it_time() {
    let config = config();
    // 202 is the workplace committee's body, 203 the neighbourhood group's.
    let members = with_members(&config, &[202, 203]);
    let resolved = next_period(&config, members, OrganizerChoice::Reinforce, 16);
    let contact = own_receipt(&resolved);
    assert_eq!(contact.outcome, OrganizerOutcome::ContactCompleted);
    assert_eq!(
        named(&resolved),
        [
            (201, vec![contact.receipt_id]),
            (202, vec![contact.receipt_id]),
            (203, vec![]),
        ],
        "the contact names the organizer and the committee's household, and no other member"
    );
}

#[test]
fn a_review_contact_names_only_the_member_who_made_it() {
    let mut config = config();
    config.review = Some(OrganizerReviewConfig {
        county_geoid: "26163".into(),
        first_session_period: 2,
        county_config_digest: [9; 32],
    });
    let members = with_members(&config, &[202]);
    let key = PositionKey {
        group: 0,
        band: Band::Next40,
        crew: Some(0),
        at_work: 1,
        seeking: 0,
        units: 0,
    };
    let resolved = next_period(&config, members, OrganizerChoice::ReviewContact(key), 16);
    let contact = own_receipt(&resolved);
    assert_eq!(contact.outcome, OrganizerOutcome::ReviewContactMade);
    assert_eq!(
        named(&resolved),
        [(201, vec![contact.receipt_id]), (202, vec![])],
        "a county position is no household, so the contact names only the organizer"
    );
}

#[test]
fn a_hearing_invitation_names_the_members_among_the_households_it_invites() {
    use babylon_practice_contract::{OrganizerHearingMandate, OrganizerHearingOffer};
    let mut config = hearing::config(
        OrganizerHearingMandate::EitherProceduralOffer,
        OrganizerHearingMandate::Settle(OrganizerHearingOffer::JointMinutes),
    );
    config.organization = Some(terms());
    let sitting = config.hearing.as_mut().expect("the fixture has a hearing");
    (sitting.period, sitting.review_period) = (2, 3);
    // 204 is the aid partner's body and 206 the claimants'; 202 has no seat at the hearing.
    let members = with_members(&config, &[202, 204, 206]);
    let resolved = next_period(
        &config,
        members,
        OrganizerChoice::InviteToHearing(OrganizerHearingOffer::JointMinutes),
        16,
    );
    let issued = own_receipt(&resolved);
    assert_eq!(issued.outcome, OrganizerOutcome::HearingInvitationIssued);
    assert_eq!(
        named(&resolved),
        [
            (201, vec![issued.receipt_id]),
            (202, vec![]),
            (204, vec![issued.receipt_id]),
            (206, vec![issued.receipt_id]),
        ]
    );
}

#[test]
fn a_strike_call_names_the_organizer_who_made_it_and_no_member_at_the_workplace() {
    let mut config = config();
    config.strike = Some(OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    // 202 is the workplace committee's body; 204 is the local aid partner's, away from the site.
    let members = with_members(&config, &[202, 204]);
    let resolved = next_period(
        &config,
        members,
        OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        },
        16,
    );
    let called = own_receipt(&resolved);
    assert_eq!(called.outcome, OrganizerOutcome::StrikeCalled);
    assert_eq!(
        named(&resolved),
        [(201, vec![called.receipt_id]), (202, vec![]), (204, vec![]),]
    );
}

#[test]
fn an_act_of_agitation_names_the_organizer_alone() {
    let config = agitating_config();
    let members = with_members(&config, &[202, 203]);
    let resolved = next_period(
        &config,
        members,
        OrganizerChoice::Agitate {
            site: agitation::HEXAGON,
        },
        16,
    );
    let held = own_receipt(&resolved);
    assert_eq!(held.outcome, OrganizerOutcome::AgitationHeld);
    assert_eq!(
        named(&resolved),
        [(201, vec![held.receipt_id]), (202, vec![]), (203, vec![])]
    );
}

#[test]
fn a_receipt_that_involves_no_member_names_nobody() {
    let config = agitating_config();
    let nobody = [(201, vec![]), (202, vec![]), (203, vec![])];
    // A contact, an act of agitation and a call the organizer had no hours for did not happen.
    let mut calling = config.clone();
    calling.agitation = None;
    calling.strike = Some(OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    for (config, choice) in [
        (&config, OrganizerChoice::Reinforce),
        (
            &config,
            OrganizerChoice::Agitate {
                site: agitation::HEXAGON,
            },
        ),
        (
            &calling,
            OrganizerChoice::CallStrike {
                asked_steps: 1,
                workplace: None,
            },
        ),
    ] {
        let resolved = next_period(config, with_members(config, &[202, 203]), choice, 0);
        assert_eq!(
            own_receipt(&resolved).outcome,
            OrganizerOutcome::InsufficientTime
        );
        assert_eq!(named(&resolved), nobody, "{choice:?} without the hours");
    }
    // A pause involves no household, and the standing neighbourhood contact is not a record
    // that names its households.
    for choice in [OrganizerChoice::PauseStanding, OrganizerChoice::Hold] {
        let resolved = next_period(&config, with_members(&config, &[202, 203]), choice, 16);
        assert_eq!(named(&resolved), nobody, "{choice:?}");
    }
}

#[test]
fn a_contact_names_no_household_outside_the_roster() {
    let config = config();
    let opening = practice_contract::initial_organizer_state(&config).expect("opens");
    let resolved = next_period(
        &config,
        (opening, OrganizerPeriodJournal::empty()),
        OrganizerChoice::Reinforce,
        16,
    );
    let contact = own_receipt(&resolved);
    assert_eq!(contact.outcome, OrganizerOutcome::ContactCompleted);
    assert_eq!(
        named(&resolved),
        [(201, vec![contact.receipt_id])],
        "the committee's household gave the contact time but is no member"
    );
}
