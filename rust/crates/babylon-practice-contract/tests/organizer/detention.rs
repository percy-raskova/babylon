//! Behavior contract for a City PD detention in the organization's period (ADR344 R1 and R2):
//! a held member gives no hours and is assigned none, the detention comes to the next meeting,
//! and the meeting pays support or absorbs the loss.

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    ColdContacts, Detention, DetentionAnswer, DetentionSupportBar, DoctrineBook, DoctrineLines,
    ForceKind, OrganizationDetentions, OrganizationHouseholdFacts, OrganizationMemberId,
    OrganizationWorkplace, OrganizerChoice, OrganizerColdContactsNotice, OrganizerCommitment,
    OrganizerConfig, OrganizerDetentionAnswerBasis, OrganizerDetentionNotice,
    OrganizerDoctrineTerms, OrganizerError, OrganizerMaterialSupport, OrganizerMeetingOrder,
    OrganizerOutcome, OrganizerPeriodJournal, OrganizerRefusal, OrganizerState,
    OrganizerStateNodeUse, OrganizerView, ResolvedOrganizerPeriod, TreeKind, TreeNodeId,
    COLD_CONTACT_PERIODS, DETAIN_KNOWN_ORGANIZERS, FEDERAL_CHARGES, FROM_THE_MASSES_TO_THE_MASSES,
    FUSION_CENTER, SERVE_THE_PEOPLE, SOCIAL_INVESTIGATION,
};

use super::aid;
use super::organization;
use super::support;

/// The price of support for each hour a period the detained member can give.
const SUPPORT_HOURLY: i128 = 5_000_000;
/// The supporter's hours a period, as the aid fixture's household 202 offers them.
const SUPPORT: i128 = SUPPORT_HOURLY * 8;

/// The supporter of household 202, held from period 2 for `periods` periods.
fn held(periods: u64) -> Detention {
    Detention {
        participant_id: organization::member_id(202).to_bytes(),
        organization_id: organization::ORGANIZATION,
        from_period: 2,
        periods,
        supported_at: None,
        force: None,
    }
}

const fn detentions(in_force: &[Detention], funds: i128) -> OrganizationDetentions<'_> {
    OrganizationDetentions {
        in_force,
        taken_in_fights: &[],
        support_hourly_micros: SUPPORT_HOURLY,
        state_support_hourly_micros: None,
        support_funds_micros: funds,
    }
}

/// Period 2 of the supporter's campaign, in which City PD begins `detention`.
fn detained(
    config: &OrganizerConfig,
    detention: Detention,
) -> (
    OrganizerState,
    OrganizerPeriodJournal,
    ResolvedOrganizerPeriod,
) {
    let (state, mut journal) = organization::with_supporter(config);
    let second = organization::period_with(
        config,
        &state,
        &mut journal,
        None,
        &organization::resources(config, 2),
        &[organization::facts(202, 0, 0)],
        &detentions(&[detention], 0),
    );
    (second.state.clone(), journal, second)
}

fn support_order(config: &OrganizerConfig, state: &OrganizerState) -> OrganizerCommitment {
    let mut command = support::command(config, state, OrganizerChoice::Hold);
    command.meeting = OrganizerMeetingOrder {
        support: [organization::member_id(202)].into(),
        ..OrganizerMeetingOrder::default()
    };
    practice_contract::admit_organizer(config, state, &command)
        .expect("an order naming a detained member is admitted")
}

#[test]
fn a_held_member_is_assigned_no_hours_and_the_detention_comes_to_the_next_meeting() {
    let config = organization::config();
    let (state, _, second) = detained(&config, held(2));
    let receipt = second.journal.meeting.as_ref().expect("the period met");
    assert!(
        receipt.assigned_work.is_empty(),
        "the held member's assignment lapses"
    );
    assert!(
        receipt.acts.is_empty(),
        "a lapsed assignment is no skipped work, though the household had no free hours"
    );
    assert!(receipt.detentions.is_empty(), "nothing was due yet");
    let book = state.organization.as_ref().expect("the book");
    assert_eq!(book.agenda.len(), 0);
    assert_eq!(book.detentions.len(), 1);
    assert_eq!(book.detentions[0].detention, held(2));
    assert_eq!(book.detentions[0].meeting_period, 3);
    assert_eq!(book.detentions[0].support_micros, SUPPORT);
}

#[test]
fn a_meeting_that_pays_support_frees_the_member_and_assigns_them_again() {
    let config = organization::config();
    let (state, mut journal, _) = detained(&config, held(2));
    let order = support_order(&config, &state);
    let third = organization::period_with(
        &config,
        &state,
        &mut journal,
        Some(&order),
        &organization::resources(&config, 3),
        &[organization::facts(202, 0, organization::ASSIGNED_HOURS)],
        &detentions(&[held(2)], SUPPORT),
    );
    let receipt = third.journal.meeting.as_ref().expect("the period met");
    assert_eq!(receipt.detentions.len(), 1);
    assert_eq!(receipt.detentions[0].answer, DetentionAnswer::PaySupport);
    assert_eq!(
        receipt.detentions[0].basis,
        OrganizerDetentionAnswerBasis::Ordered
    );
    assert_eq!(receipt.detentions[0].item.detention, held(2));
    assert_eq!(
        receipt.assigned_work.len(),
        1,
        "support frees a two-period detention at the meeting, so the member is assigned"
    );
    assert_eq!(
        receipt.assigned_work[0].delivered_hours,
        organization::ASSIGNED_HOURS
    );
    let book = third.state.organization.as_ref().expect("the book");
    assert!(book.detentions.is_empty(), "the detention was answered");
}

#[test]
fn a_detention_no_order_names_or_no_money_covers_is_absorbed_and_still_holds() {
    let config = organization::config();
    let (state, journal, _) = detained(&config, held(2));
    let order = support_order(&config, &state);
    for (accepted, funds, basis) in [
        (None, SUPPORT, OrganizerDetentionAnswerBasis::NotOrdered),
        (
            Some(&order),
            SUPPORT - 1,
            OrganizerDetentionAnswerBasis::FundsShort,
        ),
    ] {
        let third = organization::period_with(
            &config,
            &state,
            &mut journal.clone(),
            accepted,
            &organization::resources(&config, 3),
            &[organization::facts(202, 0, 0)],
            &detentions(&[held(2)], funds),
        );
        let receipt = third.journal.meeting.as_ref().expect("the period met");
        assert_eq!(receipt.detentions[0].answer, DetentionAnswer::Absorb);
        assert_eq!(receipt.detentions[0].basis, basis);
        assert!(
            receipt.assigned_work.is_empty() && receipt.acts.is_empty(),
            "the member is still held, so the assignment lapses again"
        );
    }
}

#[test]
fn a_federal_detention_comes_to_the_meeting_with_no_support_and_is_absorbed() {
    let config = organization::config();
    let federal = Detention {
        force: Some(ForceKind::Federal),
        ..held(4)
    };
    let (state, mut journal, _) = detained(&config, federal);
    let book = state.organization.as_ref().expect("the book");
    assert_eq!(
        book.detentions[0].support_micros, 0,
        "no support is priced for a federal detention"
    );
    let order = support_order(&config, &state);
    let third = organization::period_with(
        &config,
        &state,
        &mut journal,
        Some(&order),
        &organization::resources(&config, 3),
        &[organization::facts(202, 0, 0)],
        &detentions(&[federal], SUPPORT),
    );
    let receipt = third.journal.meeting.as_ref().expect("the period met");
    assert_eq!(receipt.detentions[0].answer, DetentionAnswer::Absorb);
    assert_eq!(
        receipt.detentions[0].basis,
        OrganizerDetentionAnswerBasis::NoSupport,
        "an order naming the member cannot buy a federal release"
    );
    assert!(
        receipt.assigned_work.is_empty(),
        "the member is still held, so the assignment lapses again"
    );
}

#[test]
fn support_for_a_member_already_free_at_the_meeting_is_absorbed() {
    let config = organization::config();
    let (state, mut journal, _) = detained(&config, held(1));
    let order = support_order(&config, &state);
    let third = organization::period_with(
        &config,
        &state,
        &mut journal,
        Some(&order),
        &organization::resources(&config, 3),
        &[organization::facts(202, 0, organization::ASSIGNED_HOURS)],
        &detentions(&[], SUPPORT),
    );
    let receipt = third.journal.meeting.as_ref().expect("the period met");
    assert_eq!(receipt.detentions[0].answer, DetentionAnswer::Absorb);
    assert_eq!(
        receipt.detentions[0].basis,
        OrganizerDetentionAnswerBasis::NotHeld
    );
    assert_eq!(receipt.assigned_work.len(), 1, "the member is free again");
}

#[test]
fn an_order_cannot_pay_support_for_a_member_no_detention_names() {
    let config = organization::config();
    let (state, _) = organization::with_supporter(&config);
    let mut command = support::command(&config, &state, OrganizerChoice::Hold);
    command.meeting = OrganizerMeetingOrder {
        support: [organization::member_id(202)].into(),
        ..OrganizerMeetingOrder::default()
    };
    assert_eq!(
        practice_contract::admit_organizer(&config, &state, &command).err(),
        Some(OrganizerError::Refused(OrganizerRefusal::InvalidCommand))
    );
}

#[test]
fn the_organizer_is_never_among_the_detained() {
    let config = organization::config();
    let (state, journal) = organization::with_supporter(&config);
    let organizer = state
        .organization
        .as_ref()
        .expect("the book")
        .roster
        .organizer()
        .id
        .to_bytes();
    let practice = practice_contract::resolve_organizer_period_with_time(
        &config,
        &state,
        &support::facts(2, 160),
        None,
        &organization::resources(&config, 2),
        OrganizerMaterialSupport {
            aid: &[],
            collection: None,
            funds_micros: 0,
        },
    )
    .expect("the practice of the period resolves");
    let refused = practice_contract::resolve_organization_period(
        &config,
        &state,
        &journal,
        None,
        practice,
        &organization::resources(&config, 2),
        &[],
        &OrganizationWorkplace::none(),
        &detentions(
            &[Detention {
                participant_id: organizer,
                ..held(1)
            }],
            0,
        ),
        &[],
    );
    assert_eq!(refused.err(), Some(OrganizerError::InvalidState));
}

#[test]
fn a_book_and_an_order_with_no_detention_keep_the_bytes_they_had() {
    let config = organization::config();
    let (state, _) = organization::with_supporter(&config);
    let book = serde_json::to_string(&state).expect("the state serializes");
    assert!(
        !book.contains("detentions"),
        "a book with no detention does not name the list"
    );
    let mut command = support::command(&config, &state, OrganizerChoice::Hold);
    let plain = serde_json::to_string(&command).expect("the command serializes");
    command.meeting = OrganizerMeetingOrder::default();
    assert_eq!(
        serde_json::to_string(&command).expect("the command serializes"),
        plain
    );
    assert!(!plain.contains("support") && !plain.contains("meeting"));

    let (detained, _, second) = detained(&config, held(2));
    let named = serde_json::to_string(&detained).expect("the state serializes");
    assert!(named.contains("detentions"));
    let read: OrganizerState = serde_json::from_str(&named).expect("the state reads back");
    assert_eq!(read, detained);
    let receipt = serde_json::to_string(&second.journal).expect("the entries serialize");
    assert!(
        !receipt.contains("detentions"),
        "a meeting that answered no detention does not name the list"
    );
}

#[test]
fn a_detained_members_ties_stay_cold_in_the_book_for_three_periods_from_the_start() {
    let config = organization::config();
    // The detention holds one period only; the ties stay cold for periods 2, 3 and 4.
    let (state, mut journal, _) = detained(&config, held(1));
    let row = ColdContacts {
        member: organization::member_id(202),
        household: organization::household(202),
        from_period: 2,
    };
    assert_eq!(
        (2..=6)
            .filter(|period| row.quiet(*period))
            .collect::<Vec<_>>(),
        vec![2, 3, 4]
    );
    let book = state.organization.as_ref().expect("the book");
    assert_eq!(book.cold, vec![row], "the ties are cold in period 3");
    let third = organization::period_with(
        &config,
        &state,
        &mut journal,
        None,
        &organization::resources(&config, 3),
        &[organization::facts(202, 0, organization::ASSIGNED_HOURS)],
        &detentions(&[], 0),
    );
    let receipt = third.journal.meeting.as_ref().expect("the period met");
    assert_eq!(
        receipt.assigned_work.len(),
        1,
        "the member is free, so assigned work comes back though the ties are cold"
    );
    let book = third.state.organization.as_ref().expect("the book");
    assert_eq!(book.cold, vec![row], "the ties are still cold in period 4");
    let fourth = organization::period_with(
        &config,
        &third.state,
        &mut journal,
        None,
        &organization::resources(&config, 4),
        &[organization::facts(202, 0, organization::ASSIGNED_HOURS)],
        &detentions(&[], 0),
    );
    let book = fourth.state.organization.as_ref().expect("the book");
    assert!(book.cold.is_empty(), "the ties are open again in period 5");
    let plain = serde_json::to_string(&fourth.state).expect("the state serializes");
    assert!(
        !plain.contains("cold"),
        "a book with no cold tie does not name the list"
    );
}

fn view(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
) -> OrganizerView {
    practice_contract::organizer_view(config, state, journal, config.controlled_actor_id)
        .expect("the organizer reads the campaign")
}

/// The detention of [`held`] as the organizer sees it before the meeting of period 3.
fn noticed(periods: u64) -> OrganizerDetentionNotice {
    OrganizerDetentionNotice {
        member: organization::member_id(202),
        from_period: 2,
        periods,
        release_period: 2 + periods,
        held: true,
        meeting_period: 3,
        support_micros: SUPPORT,
        answer: None,
        force: None,
        no_support: None,
    }
}

fn detain_used() -> Vec<OrganizerStateNodeUse> {
    vec![OrganizerStateNodeUse {
        node: TreeNodeId::new(DETAIN_KNOWN_ORGANIZERS).expect("an authored slug"),
        first_period: 2,
    }]
}

#[test]
fn the_view_shows_a_detention_its_support_price_and_the_cold_ties_until_the_member_is_free() {
    let config = organization::config();
    let (state, mut journal, _) = detained(&config, held(3));
    let shown = view(&config, &state, &journal);
    let notice = shown.meeting.as_ref().expect("the campaign keeps a book");
    assert_eq!(
        notice.detentions,
        vec![noticed(3)],
        "the next meeting may pay support for the member at the price the book wrote"
    );
    assert_eq!(
        notice.cold,
        vec![OrganizerColdContactsNotice {
            member: organization::member_id(202),
            household: organization::household(202),
            from_period: 2,
            thaw_period: 2 + COLD_CONTACT_PERIODS,
        }]
    );
    assert_eq!(shown.state_nodes_used, detain_used());

    // Nobody orders support: the meetings of periods 3 and 4 leave the member held.
    let mut state = state;
    for period in [3, 4] {
        state = organization::period_with(
            &config,
            &state,
            &mut journal,
            None,
            &organization::resources(&config, period),
            &[organization::facts(202, 0, 0)],
            &detentions(&[held(3)], SUPPORT),
        )
        .state;
        let shown = view(&config, &state, &journal);
        assert_eq!(
            shown.meeting.expect("the book").detentions,
            vec![OrganizerDetentionNotice {
                answer: Some(DetentionAnswer::Absorb),
                ..noticed(3)
            }],
            "the member is still held in period {period}, and the meeting has answered"
        );
    }
    let free = organization::period_with(
        &config,
        &state,
        &mut journal,
        None,
        &organization::resources(&config, 5),
        &[organization::facts(202, 0, organization::ASSIGNED_HOURS)],
        &detentions(&[], SUPPORT),
    );
    let shown = view(&config, &free.state, &journal);
    let notice = shown.meeting.as_ref().expect("the book");
    assert!(
        notice.detentions.is_empty(),
        "the member is free in period 5"
    );
    assert!(notice.cold.is_empty(), "the ties are open again");
    assert_eq!(
        shown.state_nodes_used,
        detain_used(),
        "City PD has detained a member of ours: the organization keeps knowing the act"
    );
}

#[test]
fn the_view_shows_paid_support_and_the_period_it_frees_the_member() {
    let config = organization::config();
    let (state, mut journal, _) = detained(&config, held(3));
    let order = support_order(&config, &state);
    let third = organization::period_with(
        &config,
        &state,
        &mut journal,
        Some(&order),
        &organization::resources(&config, 3),
        &[organization::facts(202, 0, 0)],
        &detentions(&[held(3)], SUPPORT),
    );
    assert_eq!(
        view(&config, &third.state, &journal)
            .meeting
            .expect("the book")
            .detentions,
        vec![OrganizerDetentionNotice {
            release_period: 4,
            answer: Some(DetentionAnswer::PaySupport),
            ..noticed(3)
        }],
        "support frees the member one period early"
    );
}

#[test]
fn a_view_of_a_campaign_with_no_detention_keeps_the_bytes_it_had() {
    let config = organization::config();
    let (state, journal) = organization::with_supporter(&config);
    let shown = view(&config, &state, &journal);
    assert_eq!(shown.state_nodes_used, vec![]);
    let bytes = serde_json::to_string(&shown).expect("the view serializes");
    for name in ["detentions", "cold", "state_nodes_used"] {
        assert!(!bytes.contains(name), "the view does not name {name}");
    }
}

/// Serve the people's money price, in micros: 200 dollars.
const SERVE_THE_PEOPLE_PRICE: i128 = 200_000_000;

#[test]
fn a_declaration_pays_before_the_meetings_support_so_the_same_money_is_not_spent_twice() {
    let mut config = organization::config();
    config.collection = aid::captured_collection().collection;
    config.doctrine = Some(OrganizerDoctrineTerms {
        lines: DoctrineLines::Whole,
    });
    practice_contract::validate_organizer_config(&config)
        .expect("the campaign keeps an account and plays the tree");
    let (mut state, journal, _) = detained(&config, held(2));
    // The mass line, held from the first two periods: the nodes serve the people requires.
    state.doctrine = Some(
        serde_json::from_value::<DoctrineBook>(serde_json::json!({
            "adoptions": [
                {"node": SOCIAL_INVESTIGATION, "adopted_period": 1},
                {"node": FROM_THE_MASSES_TO_THE_MASSES, "adopted_period": 2},
            ]
        }))
        .expect("the book decodes"),
    );
    let mut command = support::command(
        &config,
        &state,
        OrganizerChoice::DeclareDoctrine {
            node: TreeNodeId::new(SERVE_THE_PEOPLE)
                .expect("an authored slug")
                .identity(TreeKind::Doctrine),
        },
    );
    command.meeting = OrganizerMeetingOrder {
        support: [organization::member_id(202)].into(),
        ..OrganizerMeetingOrder::default()
    };
    let order = practice_contract::admit_organizer(&config, &state, &command)
        .expect("the declaration and the support order are admitted together");
    let resources = organization::resources(&config, 3);
    for (funds, basis) in [
        (
            SERVE_THE_PEOPLE_PRICE + SUPPORT,
            OrganizerDetentionAnswerBasis::Ordered,
        ),
        (
            SERVE_THE_PEOPLE_PRICE + SUPPORT - 1,
            OrganizerDetentionAnswerBasis::FundsShort,
        ),
    ] {
        let practice = practice_contract::resolve_organizer_period_with_time(
            &config,
            &state,
            &support::facts(state.period + 1, 160),
            Some(&order),
            &resources,
            OrganizerMaterialSupport {
                aid: &[],
                collection: None,
                funds_micros: funds,
            },
        )
        .expect("the practice of the period resolves");
        assert_eq!(
            practice.journal.receipts[0].outcome,
            OrganizerOutcome::DoctrineDeclared
        );
        let third = practice_contract::resolve_organization_period(
            &config,
            &state,
            &journal,
            Some(&order),
            practice,
            &resources,
            &[organization::facts(202, 0, 0)],
            &OrganizationWorkplace::none(),
            &detentions(&[held(2)], funds),
            &[],
        )
        .expect("the organization's period resolves");
        assert_eq!(
            third
                .journal
                .doctrine_payment
                .as_ref()
                .map(|payment| payment.amount_micros),
            Some(SERVE_THE_PEOPLE_PRICE)
        );
        let receipt = third.journal.meeting.as_ref().expect("the period met");
        assert_eq!(
            receipt.detentions[0].basis, basis,
            "support pays from what the declaration left of {funds}"
        );
    }
}

/// The price of support in the state force's own terms: not City PD's, so that a price shows
/// whose terms it was worked out from.
const STATE_SUPPORT_HOURLY: i128 = 7_000_000;
/// A supporter's eight hours a period at the state force's price.
const STATE_SUPPORT: i128 = STATE_SUPPORT_HOURLY * 8;

/// A campaign that carries a state force with support terms of its own.
const fn detentions_by_forces(in_force: &[Detention], funds: i128) -> OrganizationDetentions<'_> {
    OrganizationDetentions {
        in_force,
        taken_in_fights: &[],
        support_hourly_micros: SUPPORT_HOURLY,
        state_support_hourly_micros: Some(STATE_SUPPORT_HOURLY),
        support_funds_micros: funds,
    }
}

/// The supporter of household `contributor`, held by `force` from period 2 for `periods`
/// periods.
fn held_by(contributor: u8, force: ForceKind, periods: u64) -> Detention {
    Detention {
        participant_id: organization::member_id(contributor).to_bytes(),
        force: match force {
            ForceKind::CityPd => None,
            force => Some(force),
        },
        ..held(periods)
    }
}

/// The supporters 202, 203 and 204 in member order, the order a meeting answers in.
fn three_supporters() -> [u8; 3] {
    let mut supporters = [202, 203, 204];
    supporters.sort_by_key(|contributor| organization::member_id(*contributor));
    supporters
}

/// The first three members in member order held from period 2: the first by the federal
/// force for four periods, the second by the state force and the third by City PD for two.
fn held_by_three_forces() -> [Detention; 3] {
    let [first, second, third] = three_supporters();
    [
        held_by(first, ForceKind::Federal, 4),
        held_by(second, ForceKind::StatePolice, 2),
        held_by(third, ForceKind::CityPd, 2),
    ]
}

/// No household of the three supporters has pay or a free hour.
fn idle_supporters() -> [OrganizationHouseholdFacts; 3] {
    [202, 203, 204].map(|contributor| organization::facts(contributor, 0, 0))
}

/// Period 2 of a campaign with three supporters, in which each detention of `began` begins.
fn detained_by_forces(
    config: &OrganizerConfig,
    began: &[Detention],
) -> (OrganizerState, OrganizerPeriodJournal) {
    let (state, mut journal) = organization::with_members(config, &[202, 203, 204]);
    let second = organization::period_with(
        config,
        &state,
        &mut journal,
        None,
        &organization::resources(config, 2),
        &idle_supporters(),
        &detentions_by_forces(began, 0),
    );
    (second.state, journal)
}

/// An order to hold the standing work and pay support for each of `members`.
fn support_order_for(
    config: &OrganizerConfig,
    state: &OrganizerState,
    members: &[Detention],
) -> OrganizerCommitment {
    let mut command = support::command(config, state, OrganizerChoice::Hold);
    command.meeting = OrganizerMeetingOrder {
        support: members
            .iter()
            .map(|held| OrganizationMemberId::from_bytes(held.participant_id))
            .collect(),
        ..OrganizerMeetingOrder::default()
    };
    practice_contract::admit_organizer(config, state, &command)
        .expect("an order naming detained members is admitted")
}

#[test]
fn each_detention_is_priced_from_the_terms_of_the_force_that_holds_the_member() {
    let config = organization::config();
    let (state, _) = detained_by_forces(&config, &held_by_three_forces());
    let book = state.organization.as_ref().expect("the book");
    assert_eq!(
        book.detentions
            .iter()
            .map(|item| (item.detention.force_kind(), item.support_micros))
            .collect::<Vec<_>>(),
        vec![
            (ForceKind::Federal, 0),
            (ForceKind::StatePolice, STATE_SUPPORT),
            (ForceKind::CityPd, SUPPORT),
        ],
        "federal law gives no bail, the state force's price is its own, and City PD's is City PD's"
    );
}

#[test]
fn a_state_detention_in_a_campaign_with_no_state_terms_refuses_the_period() {
    let config = organization::config();
    let (state, journal) = organization::with_members(&config, &[202, 203, 204]);
    let resources = organization::resources(&config, 2);
    let began = [held_by(202, ForceKind::StatePolice, 2)];
    let resolve = |detentions: &OrganizationDetentions<'_>| {
        let practice = practice_contract::resolve_organizer_period_with_time(
            &config,
            &state,
            &support::facts(state.period + 1, 160),
            None,
            &resources,
            OrganizerMaterialSupport {
                aid: &[],
                collection: None,
                funds_micros: 0,
            },
        )
        .expect("the practice of the period resolves");
        practice_contract::resolve_organization_period(
            &config,
            &state,
            &journal,
            None,
            practice,
            &resources,
            &idle_supporters(),
            &OrganizationWorkplace::none(),
            detentions,
            &[],
        )
    };
    assert_eq!(
        resolve(&detentions(&began, 0)).err(),
        Some(OrganizerError::InvalidState),
        "City PD's price is never read for a detention the state force made"
    );
    assert!(resolve(&detentions_by_forces(&began, 0)).is_ok());
}

#[test]
fn a_meeting_pays_support_for_a_state_detention_at_the_state_forces_price() {
    let config = organization::config();
    let state_held = held_by(202, ForceKind::StatePolice, 3);
    let (state, mut journal) = detained_by_forces(&config, &[state_held]);
    let order = support_order_for(&config, &state, &[state_held]);
    for (funds, answer, basis) in [
        (
            STATE_SUPPORT - 1,
            DetentionAnswer::Absorb,
            OrganizerDetentionAnswerBasis::FundsShort,
        ),
        (
            STATE_SUPPORT,
            DetentionAnswer::PaySupport,
            OrganizerDetentionAnswerBasis::Ordered,
        ),
    ] {
        let third = organization::period_with(
            &config,
            &state,
            &mut journal.clone(),
            Some(&order),
            &organization::resources(&config, 3),
            &idle_supporters(),
            &detentions_by_forces(&[state_held], funds),
        );
        let receipt = third.journal.meeting.as_ref().expect("the period met");
        assert_eq!(
            (receipt.detentions[0].answer, receipt.detentions[0].basis),
            (answer, basis),
            "with {funds} in the account"
        );
        assert_eq!(receipt.detentions[0].item.support_micros, STATE_SUPPORT);
    }
    let third = organization::period_with(
        &config,
        &state,
        &mut journal,
        Some(&order),
        &organization::resources(&config, 3),
        &idle_supporters(),
        &detentions_by_forces(&[state_held], STATE_SUPPORT),
    );
    let [notice] = view(&config, &third.state, &journal)
        .meeting
        .expect("the book")
        .detentions[..]
    else {
        panic!("one detention is shown");
    };
    assert_eq!(
        (notice.release_period, notice.answer),
        (4, Some(DetentionAnswer::PaySupport)),
        "support frees a member the state force holds one period early, as it does City PD's"
    );
}

/// A campaign that keeps an account and plays the doctrine tree, at period 2 with the three
/// forces' detentions begun, and an order that declares serve-the-people and pays support for
/// each detained member.
fn declaring_and_supporting(
    began: &[Detention],
) -> (
    OrganizerConfig,
    OrganizerState,
    OrganizerPeriodJournal,
    OrganizerCommitment,
) {
    let mut config = organization::config();
    config.collection = aid::captured_collection().collection;
    config.doctrine = Some(OrganizerDoctrineTerms {
        lines: DoctrineLines::Whole,
    });
    practice_contract::validate_organizer_config(&config)
        .expect("the campaign keeps an account and plays the tree");
    let (mut state, journal) = detained_by_forces(&config, began);
    state.doctrine = Some(
        serde_json::from_value::<DoctrineBook>(serde_json::json!({
            "adoptions": [
                {"node": SOCIAL_INVESTIGATION, "adopted_period": 1},
                {"node": FROM_THE_MASSES_TO_THE_MASSES, "adopted_period": 2},
            ]
        }))
        .expect("the book decodes"),
    );
    let mut command = support::command(
        &config,
        &state,
        OrganizerChoice::DeclareDoctrine {
            node: TreeNodeId::new(SERVE_THE_PEOPLE)
                .expect("an authored slug")
                .identity(TreeKind::Doctrine),
        },
    );
    command.meeting = OrganizerMeetingOrder {
        support: began
            .iter()
            .map(|held| OrganizationMemberId::from_bytes(held.participant_id))
            .collect(),
        ..OrganizerMeetingOrder::default()
    };
    let order = practice_contract::admit_organizer(&config, &state, &command)
        .expect("the declaration and the support order are admitted together");
    (config, state, journal, order)
}

#[test]
fn a_federal_detention_takes_no_money_from_the_declaration_or_the_other_supports() {
    let began = held_by_three_forces();
    let (config, state, journal, order) = declaring_and_supporting(&began);
    let resources = organization::resources(&config, 3);
    // The claims in order: the declaration, then each support in member order. The federal
    // detention comes first in member order and claims nothing.
    let ordered = OrganizerDetentionAnswerBasis::Ordered;
    let short = OrganizerDetentionAnswerBasis::FundsShort;
    for (funds, state_basis, city_basis, bail) in [
        (
            SERVE_THE_PEOPLE_PRICE + STATE_SUPPORT + SUPPORT,
            ordered,
            ordered,
            STATE_SUPPORT + SUPPORT,
        ),
        (
            SERVE_THE_PEOPLE_PRICE + STATE_SUPPORT + SUPPORT - 1,
            ordered,
            short,
            STATE_SUPPORT,
        ),
        (
            SERVE_THE_PEOPLE_PRICE + STATE_SUPPORT - 1,
            short,
            ordered,
            SUPPORT,
        ),
        (SERVE_THE_PEOPLE_PRICE + SUPPORT - 1, short, short, 0),
    ] {
        let practice = practice_contract::resolve_organizer_period_with_time(
            &config,
            &state,
            &support::facts(state.period + 1, 160),
            Some(&order),
            &resources,
            OrganizerMaterialSupport {
                aid: &[],
                collection: None,
                funds_micros: funds,
            },
        )
        .expect("the practice of the period resolves");
        let third = practice_contract::resolve_organization_period(
            &config,
            &state,
            &journal,
            Some(&order),
            practice,
            &resources,
            &idle_supporters(),
            &OrganizationWorkplace::none(),
            &detentions_by_forces(&began, funds),
            &[],
        )
        .expect("the organization's period resolves");
        assert_eq!(
            third
                .journal
                .doctrine_payment
                .as_ref()
                .map(|payment| payment.amount_micros),
            Some(SERVE_THE_PEOPLE_PRICE),
            "the declaration is paid first"
        );
        let receipt = third.journal.meeting.as_ref().expect("the period met");
        assert_eq!(
            receipt
                .detentions
                .iter()
                .map(|row| (row.item.detention.force_kind(), row.answer, row.basis))
                .collect::<Vec<_>>(),
            vec![
                (
                    ForceKind::Federal,
                    DetentionAnswer::Absorb,
                    OrganizerDetentionAnswerBasis::NoSupport
                ),
                (ForceKind::StatePolice, answer_of(state_basis), state_basis),
                (ForceKind::CityPd, answer_of(city_basis), city_basis),
            ],
            "with {funds} in the account"
        );
        let paid: i128 = receipt
            .detentions
            .iter()
            .filter(|row| row.answer == DetentionAnswer::PaySupport)
            .map(|row| row.item.support_micros)
            .sum();
        assert_eq!(paid, bail, "the bail the meeting owes the county");
        assert!(
            SERVE_THE_PEOPLE_PRICE + paid <= funds,
            "the declaration and the bail together stay inside the account"
        );
    }
}

/// The answer a meeting gives on `basis`.
fn answer_of(basis: OrganizerDetentionAnswerBasis) -> DetentionAnswer {
    if basis == OrganizerDetentionAnswerBasis::Ordered {
        DetentionAnswer::PaySupport
    } else {
        DetentionAnswer::Absorb
    }
}

fn node_used(slug: &str, first_period: u64) -> OrganizerStateNodeUse {
    OrganizerStateNodeUse {
        node: TreeNodeId::new(slug).expect("an authored slug"),
        first_period,
    }
}

#[test]
fn the_view_names_the_force_and_the_node_of_each_detention_and_gives_the_federal_notice() {
    let config = organization::config();
    let began = held_by_three_forces();
    let (state, mut journal) = detained_by_forces(&config, &began);
    let shown = view(&config, &state, &journal);
    let notices = shown.meeting.as_ref().expect("the book").detentions.clone();
    assert_eq!(
        notices
            .iter()
            .map(|notice| (
                notice.force,
                notice.node(),
                notice.support_micros,
                notice.no_support
            ))
            .collect::<Vec<_>>(),
        vec![
            (
                Some(ForceKind::Federal),
                FEDERAL_CHARGES,
                0,
                Some(DetentionSupportBar::FederalDetention)
            ),
            (
                Some(ForceKind::StatePolice),
                FUSION_CENTER,
                STATE_SUPPORT,
                None
            ),
            (None, DETAIN_KNOWN_ORGANIZERS, SUPPORT, None),
        ]
    );
    assert_eq!(notices[2].force_kind(), ForceKind::CityPd);
    let used = vec![
        node_used(DETAIN_KNOWN_ORGANIZERS, 2),
        node_used(FUSION_CENTER, 2),
        node_used(FEDERAL_CHARGES, 2),
    ];
    assert_eq!(
        shown.state_nodes_used, used,
        "each force's detention is the act its own node opens, in the tree's order"
    );

    // The meeting answers: the organization's record keeps naming each node.
    let third = organization::period_with(
        &config,
        &state,
        &mut journal,
        None,
        &organization::resources(&config, 3),
        &idle_supporters(),
        &detentions_by_forces(&began, 0),
    );
    let shown = view(&config, &third.state, &journal);
    assert_eq!(shown.state_nodes_used, used);
    let federal = shown.meeting.as_ref().expect("the book").detentions[0];
    assert_eq!(
        (federal.answer, federal.no_support, federal.held),
        (
            Some(DetentionAnswer::Absorb),
            Some(DetentionSupportBar::FederalDetention),
            true
        ),
        "the federal notice stands while the member is held"
    );
}

#[test]
fn a_detention_by_one_force_names_that_forces_node_alone() {
    let config = organization::config();
    for (force, slug) in [
        (ForceKind::CityPd, DETAIN_KNOWN_ORGANIZERS),
        (ForceKind::StatePolice, FUSION_CENTER),
        (ForceKind::Federal, FEDERAL_CHARGES),
    ] {
        let (state, journal) = detained_by_forces(&config, &[held_by(202, force, 2)]);
        assert_eq!(
            view(&config, &state, &journal).state_nodes_used,
            vec![node_used(slug, 2)],
            "{force:?}"
        );
    }
}

#[test]
fn a_notice_of_a_city_pd_detention_keeps_the_bytes_it_had() {
    let config = organization::config();
    let (state, journal, _) = detained(&config, held(3));
    let shown = view(&config, &state, &journal);
    let bytes = serde_json::to_string(&shown).expect("the view serializes");
    for name in ["force", "no_support"] {
        assert!(
            !bytes.contains(name),
            "a City PD notice does not name {name}"
        );
    }
    let (state, journal) = detained_by_forces(&config, &held_by_three_forces());
    let shown = view(&config, &state, &journal);
    let bytes = serde_json::to_string(&shown).expect("the view serializes");
    assert!(bytes.contains(r#""force":"federal""#), "{bytes}");
    assert!(
        bytes.contains(r#""no_support":"federal_detention""#),
        "{bytes}"
    );
    assert_eq!(
        serde_json::from_str::<OrganizerView>(&bytes).expect("the view reads back"),
        shown
    );
}

#[test]
fn a_book_or_a_receipt_that_prices_support_for_a_federal_detention_is_refused() {
    let config = organization::config();
    let federal = held_by(202, ForceKind::Federal, 4);
    let (state, mut journal) = detained_by_forces(&config, &[federal]);
    let mut priced = state.clone();
    priced.organization.as_mut().expect("the book").detentions[0].support_micros = 1;
    assert_eq!(
        practice_contract::validate_organizer_pair(&config, &priced),
        Err(OrganizerError::InvalidState),
        "the book offers no support for a federal detention"
    );
    practice_contract::validate_organizer_pair(&config, &state).expect("the book as resolved");

    let third = organization::period_with(
        &config,
        &state,
        &mut journal,
        None,
        &organization::resources(&config, 3),
        &idle_supporters(),
        &detentions_by_forces(&[federal], 0),
    );
    let mut entries = third.journal.clone();
    practice_contract::validate_organizer_period_entries(&config, &entries)
        .expect("the receipt as resolved");
    entries.meeting.as_mut().expect("the period met").detentions[0]
        .item
        .support_micros = 1;
    assert_eq!(
        practice_contract::validate_organizer_period_entries(&config, &entries),
        Err(OrganizerError::InvalidState),
        "a receipt cannot carry a price of support for a federal detention"
    );
}
