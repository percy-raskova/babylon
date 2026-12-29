//! The meeting reading: its agenda rows, the answers in the draft and the order a command carries.
use super::super::{cadre, meeting, meeting_cards, OrganizerClient, OrganizerInspector};
use super::{tests, OrganizerAction};
use crate::navigation::{support, GodMode};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{
    AgendaItemId, LiberalActKind, MeetingChoice, OrganizationLocal, OrganizationMemberId,
    OrganizerChoice, OrganizerMeetingNotice, OrganizerMeetingNoticeItem,
};
use babylon_practice_contract::{
    DetentionAnswer, DetentionSupportBar, OffTheJob, OrganizerCadreJob, OrganizerCadreNotice,
    OrganizerColdContactsNotice, OrganizerCountyWorkplace, OrganizerDetentionNotice,
    OrganizerFullTimeNotice, OrganizerFullTimeRow, OrganizerFullTimeTurn, OrganizerLearnerNotice,
    OrganizerLearnerTurn, OrganizerMemberSlides, OrganizerStrikeTerms, OrganizerView,
};
use bevy::prelude::App;
use std::collections::BTreeSet;

const SKIPPED: AgendaItemId = AgendaItemId::from_bytes([41; 32]);
const TALK: AgendaItemId = AgendaItemId::from_bytes([42; 32]);
const ACTED: AgendaItemId = AgendaItemId::from_bytes([43; 32]);
/// An item of an earlier meeting: no agenda of the fixture names it.
const STALE: AgendaItemId = AgendaItemId::from_bytes([99; 32]);

fn member(byte: u8) -> OrganizationMemberId {
    OrganizationMemberId::from_bytes([byte; 32])
}

fn notice() -> OrganizerMeetingNotice {
    OrganizerMeetingNotice {
        items: vec![
            OrganizerMeetingNoticeItem {
                id: SKIPPED,
                member: member(0xa1),
                kind: LiberalActKind::SkippedAssignedWork,
            },
            OrganizerMeetingNoticeItem {
                id: TALK,
                member: member(0xb2),
                kind: LiberalActKind::LooseTalk,
            },
            OrganizerMeetingNoticeItem {
                id: ACTED,
                member: member(0xb2),
                kind: LiberalActKind::ActedWithoutDecision,
            },
        ],
        struggle_hours_per_item: 2,
        hours_available: 16,
        slides: vec![OrganizerMemberSlides {
            member: member(0xb2),
            slides: 2,
        }],
        split_threshold: 3,
        member_count: 4,
        detentions: Vec::new(),
        cold: Vec::new(),
        slices: Vec::new(),
        left: Vec::new(),
        cadre: Vec::new(),
        learners: Vec::new(),
        can_learn: Vec::new(),
        full_time: Vec::new(),
        can_go_full_time: Vec::new(),
    }
}

/// The admitted fixture at its live period 3, with the notice on its view.
fn meeting_fixture() -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .meeting = Some(notice());
    app.update();
    app.update();
    app
}

fn act(app: &mut App, action: OrganizerAction) {
    app.world_mut().write_message(action);
    app.update();
}

fn struggled(app: &App) -> BTreeSet<AgendaItemId> {
    app.world()
        .resource::<OrganizerClient>()
        .draft
        .as_ref()
        .expect("fixture draft")
        .meeting_struggle
        .clone()
}

fn order(app: &App) -> BTreeSet<AgendaItemId> {
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    client
        .make_command(session, OrganizerChoice::Hold)
        .expect("the live fixture makes a command")
        .meeting
        .struggle
}

/// The words of the cards on the live period's board.
fn board(app: &App) -> String {
    meeting_cards::shown(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("the live period has a notice")
    .words()
}

#[test]
fn the_board_opens_the_meeting_and_each_agenda_item_has_its_two_answers() {
    let mut app = meeting_fixture();
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Meeting
    );
    let mut shown = meeting::shown_answers(app.world_mut());
    shown.sort();
    let mut expected: Vec<_> = [SKIPPED, TALK, ACTED]
        .into_iter()
        .flat_map(|item| {
            [
                (item, MeetingChoice::Struggle),
                (item, MeetingChoice::LetSlide),
            ]
        })
        .collect();
    expected.sort();
    assert_eq!(shown, expected, "one row of two controls for each item");

    let reading = tests::painted_text(&mut app, true);
    for words in [
        "Locals · none yet",
        "Agenda · 3 to answer",
        "struggle over 0 · let 3 slide · 0 of 16 standing organizer-hours",
    ] {
        assert!(reading.contains(words), "{words:?} is missing: {reading}");
    }
    let cards = board(&app);
    for words in [
        "3 things need your answer before the meeting of period 4.",
        "With us: 4 whole household groups. We have no cadre yet. There is room for 1 more to learn. To struggle over one act takes 2 of our organizer's 16 hours a period.",
        "Loose talk: Rowan Kiln The evidence is from period 3.",
        "Rowan Kiln: A whole household group. 2 of 3 slides.",
    ] {
        assert!(cards.contains(words), "{words:?} is missing: {cards}");
    }

    // A notice that names other items rebuilds the rows.
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .meeting
        .as_mut()
        .expect("fixture notice")
        .items
        .truncate(1);
    app.update();
    app.update();
    assert_eq!(meeting::shown_answers(app.world_mut()).len(), 2);
}

#[test]
fn the_draft_records_each_answer_and_the_command_orders_exactly_the_struggled_items() {
    let mut app = meeting_fixture();
    assert!(
        order(&app).is_empty(),
        "an unanswered item slides, so the command names none"
    );
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    act(
        &mut app,
        OrganizerAction::MeetingAnswer(TALK, MeetingChoice::Struggle),
    );
    act(
        &mut app,
        OrganizerAction::MeetingAnswer(SKIPPED, MeetingChoice::Struggle),
    );
    assert_eq!(struggled(&app), BTreeSet::from([SKIPPED, TALK]));
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Meeting,
        "an answer keeps the reading open"
    );
    assert_eq!(
        order(&app),
        BTreeSet::from([SKIPPED, TALK]),
        "ACTED was not answered, so it is not ordered"
    );
    assert!(tests::painted_text(&mut app, true)
        .contains("struggle over 2 · let 1 slide · 4 of 16 standing organizer-hours"));

    // Let slide takes the item out of the order again.
    act(
        &mut app,
        OrganizerAction::MeetingAnswer(SKIPPED, MeetingChoice::LetSlide),
    );
    assert_eq!(order(&app), BTreeSet::from([TALK]));
    {
        let client = app.world().resource::<OrganizerClient>();
        assert_eq!(meeting::answer(client, TALK), MeetingChoice::Struggle);
        assert_eq!(meeting::answer(client, SKIPPED), MeetingChoice::LetSlide);
        assert_eq!(meeting::answer(client, ACTED), MeetingChoice::LetSlide);
    }

    // An item no agenda names is not answered, and one left in the draft is not ordered.
    act(
        &mut app,
        OrganizerAction::MeetingAnswer(STALE, MeetingChoice::Struggle),
    );
    assert_eq!(struggled(&app), BTreeSet::from([TALK]));
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .draft
        .as_mut()
        .expect("fixture draft")
        .meeting_struggle
        .insert(STALE);
    assert_eq!(order(&app), BTreeSet::from([TALK]));
}

#[test]
fn a_historical_view_shows_no_agenda_and_takes_no_answer() {
    let mut app = meeting_fixture();
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    act(
        &mut app,
        OrganizerAction::MeetingAnswer(TALK, MeetingChoice::Struggle),
    );
    tests::inspect_period(&mut app, 2);
    app.update();
    {
        let client = app.world().resource::<OrganizerClient>();
        let session = app.world().resource::<ObserverSession>();
        assert!(!meeting::has_entry(client, session));
        assert!(!meeting::answer_enabled(
            client,
            session,
            ACTED,
            MeetingChoice::Struggle
        ));
        assert!(
            !super::enabled(OrganizerAction::Review, client, session)
                && !super::enabled(OrganizerAction::Confirm, client, session),
            "a historical view reviews and confirms nothing"
        );
        let reading = meeting::reading(client, session, GodMode::On);
        assert!(reading.starts_with("The meeting notice belongs to the live period."));
        assert!(!reading.contains("Agenda"));
    }
    act(
        &mut app,
        OrganizerAction::MeetingAnswer(ACTED, MeetingChoice::Struggle),
    );
    act(
        &mut app,
        OrganizerAction::MeetingAnswer(TALK, MeetingChoice::LetSlide),
    );
    assert_eq!(
        struggled(&app),
        BTreeSet::from([TALK]),
        "the answers given at the live period stand unchanged"
    );
}

#[test]
fn the_rules_and_consequences_show_only_in_god_mode() {
    use bevy::prelude::DetectChangesMut as _;
    let mut app = meeting_fixture();
    let rules = [
        LiberalActKind::SkippedAssignedWork.rule_text(),
        LiberalActKind::LooseTalk.rule_text(),
        LiberalActKind::ActedWithoutDecision.rule_text(),
        MeetingChoice::Struggle.consequence_text(),
        MeetingChoice::LetSlide.consequence_text(),
    ];
    {
        let client = app.world().resource::<OrganizerClient>();
        let session = app.world().resource::<ObserverSession>();
        let shown = meeting::reading(client, session, GodMode::On);
        let play = meeting::reading(client, session, GodMode::Off);
        for rule in rules {
            assert!(shown.contains(rule), "god mode shows: {rule}");
            assert!(!play.contains(rule), "play hides: {rule}");
        }
        assert!(!play.contains("GOD MODE"));
        assert!(play.contains("Agenda · 3 to answer"));
    }

    // The painted reading follows the resource: on by default, and off when it is off.
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    assert!(tests::painted_text(&mut app, true).contains(rules[1]));
    app.insert_resource(GodMode::Off);
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .set_changed();
    app.update();
    let painted = tests::painted_text(&mut app, true);
    assert!(!painted.contains("GOD MODE") && !painted.contains(rules[1]));
}

#[test]
fn a_campaign_without_a_book_offers_no_meeting() {
    let (mut app, _) = tests::admitted_scene_fixture();
    {
        let client = app.world().resource::<OrganizerClient>();
        let session = app.world().resource::<ObserverSession>();
        assert!(!meeting::has_entry(client, session));
        assert!(!super::enabled(
            OrganizerAction::Inspect(OrganizerInspector::Meeting),
            client,
            session
        ));
    }
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed
    );
    assert_eq!(
        meeting::shown_answers(app.world_mut()),
        Vec::new(),
        "no notice, so no agenda row"
    );
}

fn held(byte: u8) -> OrganizerDetentionNotice {
    OrganizerDetentionNotice {
        member: member(byte),
        from_period: 2,
        periods: 3,
        release_period: 5,
        held: true,
        meeting_period: 4,
        support_micros: 40_000_000,
        answer: None,
        force: None,
        no_support: None,
    }
}

/// The meeting fixture with two detentions to answer, one a meeting has answered, and one
/// member's cold contacts. The detentions began before the live period, so no notice opens.
fn detention_fixture() -> App {
    let mut app = meeting_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let notice = client
            .view
            .as_mut()
            .expect("fixture status")
            .meeting
            .as_mut()
            .expect("fixture notice");
        notice.detentions = vec![
            held(0xa1),
            OrganizerDetentionNotice {
                support_micros: 25_500_000,
                ..held(0xb2)
            },
            OrganizerDetentionNotice {
                from_period: 1,
                release_period: 4,
                meeting_period: 3,
                answer: Some(DetentionAnswer::Absorb),
                ..held(0xc3)
            },
        ];
        notice.cold = vec![OrganizerColdContactsNotice {
            member: member(0xa1),
            household: [0x05; 32],
            from_period: 2,
            thaw_period: 5,
        }];
    }
    app.update();
    app.update();
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    app
}

fn supported(app: &App) -> BTreeSet<OrganizationMemberId> {
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    client
        .make_command(session, OrganizerChoice::Hold)
        .expect("the live fixture makes a command")
        .meeting
        .support
}

#[test]
fn the_meeting_shows_each_detention_with_its_price_and_the_cold_contacts() {
    let mut app = detention_fixture();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Meeting
    );
    let mut shown = meeting::shown_support(app.world_mut());
    shown.sort_by_key(|(member, answer)| (*member, *answer == DetentionAnswer::Absorb));
    assert_eq!(
        shown,
        [
            (member(0xa1), DetentionAnswer::PaySupport),
            (member(0xa1), DetentionAnswer::Absorb),
            (member(0xb2), DetentionAnswer::PaySupport),
            (member(0xb2), DetentionAnswer::Absorb),
        ],
        "two controls for each detention the meeting has yet to answer, and none for one it answered"
    );
    let cards = board(&app);
    for words in [
        "5 things need your answer before the meeting of period 4.",
        "Leslie Anvil: Taken in period 2, and free again in period 5. Support costs $40.00 and frees them one period sooner.",
        "Leslie Anvil: A whole household group. Held now.",
    ] {
        assert!(cards.contains(words), "{words:?} is missing: {cards}");
    }
    let reading = tests::painted_text(&mut app, true);
    for words in [
        "Detentions · 2 to answer",
        "Your answers · pay support for 0 · absorb 2",
        "A detention you do not answer is absorbed.",
        "Avery Arrow · taken in period 1 · held for 1 more period, counting this one · free again in period 4\nThe meeting of period 3 absorbed the loss and paid nothing.",
        "Contacts gone cold\nLeslie Anvil · one household · quiet since period 2 · open again in period 5",
    ] {
        assert!(reading.contains(words), "{words:?} is missing: {reading}");
    }

    // A meeting with no member taken and no contact cold says nothing of either.
    let mut app = meeting_fixture();
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    let reading = tests::painted_text(&mut app, true);
    assert!(
        !reading.contains("Detentions") && !reading.contains("Contacts gone cold"),
        "{reading}"
    );
    assert_eq!(meeting::shown_support(app.world_mut()), Vec::new());
}

/// A federal detention can only be absorbed (ADR347 C.7), so its card offers no support, and an answer to it is
/// refused.
#[test]
fn a_member_in_federal_custody_has_a_card_that_offers_no_support() {
    let mut app = detention_fixture();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .meeting
        .as_mut()
        .expect("fixture notice")
        .detentions[1]
        .no_support = Some(DetentionSupportBar::FederalDetention);
    app.update();
    app.update();
    let cards = board(&app);
    assert!(
        cards.contains("4 things need your answer")
            && cards.contains("A federal court holds them, and no money can free them sooner."),
        "{cards}"
    );
    assert_eq!(
        meeting::shown_support(app.world_mut())
            .iter()
            .filter(|(taken, _)| *taken == member(0xb2))
            .count(),
        0
    );
    act(
        &mut app,
        OrganizerAction::DetentionAnswer(member(0xb2), DetentionAnswer::PaySupport),
    );
    assert!(supported(&app).is_empty());
}

#[test]
fn the_draft_records_pay_support_and_the_command_orders_exactly_those_members() {
    let mut app = detention_fixture();
    assert!(
        supported(&app).is_empty(),
        "an unanswered detention is absorbed, so the command names no member"
    );
    act(
        &mut app,
        OrganizerAction::DetentionAnswer(member(0xb2), DetentionAnswer::PaySupport),
    );
    assert_eq!(supported(&app), BTreeSet::from([member(0xb2)]));
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Meeting,
        "an answer keeps the reading open"
    );
    {
        let client = app.world().resource::<OrganizerClient>();
        assert_eq!(
            meeting::support_answer(client, member(0xb2)),
            DetentionAnswer::PaySupport
        );
        assert_eq!(
            meeting::support_answer(client, member(0xa1)),
            DetentionAnswer::Absorb
        );
    }
    let reading = tests::painted_text(&mut app, true);
    assert!(
        reading.contains("Your answers · pay support for 1 · absorb 1 · $25.50 of support ordered"),
        "{reading}"
    );
    assert_eq!(
        order(&app),
        BTreeSet::new(),
        "support orders no struggle over an agenda item"
    );

    act(
        &mut app,
        OrganizerAction::DetentionAnswer(member(0xa1), DetentionAnswer::PaySupport),
    );
    assert_eq!(
        supported(&app),
        BTreeSet::from([member(0xa1), member(0xb2)])
    );
    assert!(tests::painted_text(&mut app, true)
        .contains("pay support for 2 · absorb 0 · $65.50 of support ordered"));

    // Absorb takes the member out of the order again.
    act(
        &mut app,
        OrganizerAction::DetentionAnswer(member(0xb2), DetentionAnswer::Absorb),
    );
    assert_eq!(supported(&app), BTreeSet::from([member(0xa1)]));

    // A detention a meeting has answered, and a member City PD does not hold, take no answer,
    // and one left in the draft is not ordered.
    for stale in [member(0xc3), member(0xee)] {
        act(
            &mut app,
            OrganizerAction::DetentionAnswer(stale, DetentionAnswer::PaySupport),
        );
        assert_eq!(supported(&app), BTreeSet::from([member(0xa1)]));
        app.world_mut()
            .resource_mut::<OrganizerClient>()
            .draft
            .as_mut()
            .expect("fixture draft")
            .meeting_support
            .insert(stale);
        assert_eq!(supported(&app), BTreeSet::from([member(0xa1)]));
    }
}

#[test]
fn a_historical_view_takes_no_answer_to_a_detention() {
    let mut app = detention_fixture();
    act(
        &mut app,
        OrganizerAction::DetentionAnswer(member(0xa1), DetentionAnswer::PaySupport),
    );
    tests::inspect_period(&mut app, 2);
    app.update();
    {
        let client = app.world().resource::<OrganizerClient>();
        let session = app.world().resource::<ObserverSession>();
        assert!(!meeting::support_enabled(
            client,
            session,
            member(0xb2),
            DetentionAnswer::PaySupport
        ));
    }
    act(
        &mut app,
        OrganizerAction::DetentionAnswer(member(0xb2), DetentionAnswer::PaySupport),
    );
    act(
        &mut app,
        OrganizerAction::DetentionAnswer(member(0xa1), DetentionAnswer::Absorb),
    );
    assert_eq!(
        app.world()
            .resource::<OrganizerClient>()
            .draft
            .as_ref()
            .expect("fixture draft")
            .meeting_support,
        BTreeSet::from([member(0xa1)]),
        "the answers given at the live period stand unchanged"
    );
}

/// The Events reading's tests. They sit here because the scene fixture is private to the
/// organizer's interface module, and `ui.rs` is at its size limit and takes no new line.
#[path = "events_tests.rs"]
mod events_tests;

/// The City PD detention notice's tests, here for the same reason.
#[path = "detention_tests.rs"]
mod detention_tests;

#[test]
fn the_reading_lists_each_local_by_its_workplace_with_its_members() {
    let mut app = meeting_fixture();
    let place = |byte| OrganizerStrikeTerms {
        site_id: [byte; 32],
        unit_id: [22; 32],
    };
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.county_workplaces = [
            (place(21), "Wayne County Mills"),
            (place(23), "River Foods"),
        ]
        .map(|(workplace, label)| OrganizerCountyWorkplace {
            workplace,
            label: label.into(),
        })
        .to_vec();
        client.locals = [(place(23), 3), (place(21), 1_250)]
            .map(|(workplace, members)| OrganizationLocal { workplace, members })
            .to_vec();
    }
    let text = meeting::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        GodMode::Off,
    );
    let lines = "Locals · 2\n- River Foods · 3 members\n- Wayne County Mills · 1,250 members\n";
    assert!(text.starts_with(lines), "{text}");
}

fn trained(app: &App) -> Option<OrganizationMemberId> {
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    client
        .make_command(session, OrganizerChoice::Hold)
        .expect("the live fixture makes a command")
        .meeting
        .train
}

/// The meeting names one member to learn: pressing another moves the name, and pressing the same one takes it back.
#[test]
fn one_member_is_named_to_learn_and_the_name_can_be_taken_back() {
    let mut app = meeting_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let notice = client
            .view
            .as_mut()
            .and_then(|view| view.meeting.as_mut())
            .expect("fixture notice");
        notice.can_learn = vec![member(0xa1), member(0xb2)];
    }
    app.update();
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    assert_eq!(trained(&app), None);
    act(&mut app, OrganizerAction::Train(member(0xa1)));
    assert_eq!(trained(&app), Some(member(0xa1)));
    act(&mut app, OrganizerAction::Train(member(0xb2)));
    assert_eq!(trained(&app), Some(member(0xb2)), "one name a period");
    act(&mut app, OrganizerAction::Train(member(0xb2)));
    assert_eq!(trained(&app), None);
    act(&mut app, OrganizerAction::Train(member(0xc3)));
    assert_eq!(trained(&app), None, "only who the meeting may name");
}

/// The board says who is cadre, and of each learner what is still missing.
#[test]
fn the_board_says_why_a_learner_is_not_cadre_yet() {
    let mut app = meeting_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let notice = client
            .view
            .as_mut()
            .and_then(|view| view.meeting.as_mut())
            .expect("fixture notice");
        notice.cadre = vec![OrganizerCadreNotice {
            member: member(0xa1),
            since: Some(3),
        }];
        notice.learners = vec![OrganizerLearnerNotice {
            member: member(0xb2),
            began: 1,
            turns: 2,
            struggle: None,
            last_turn: Some(OrganizerLearnerTurn::Held),
        }];
    }
    app.update();
    {
        let client = app.world().resource::<OrganizerClient>();
        let notice = client.view.as_ref().and_then(|view| view.meeting.as_ref());
        let news = |period| cadre::news(notice.expect("fixture notice"), period);
        let became = format!(
            "1 MEMBER BECAME CADRE. {} can go",
            member(0xa1).party_name()
        );
        let told = news(3).expect("news of the period they became cadre in");
        assert!(told.starts_with(&became), "{told}");
        assert_eq!(news(4), None, "told once");
    }
    let cards = board(&app);
    for words in [
        "We have 1 cadre. There is room for 1 more to learn.",
        "Cadre since period 3.",
        "2 of 13 periods of work done.",
        "Needs 11 periods more, and one strike or street fight.",
        "Held last period, so the year waited.",
    ] {
        assert!(cards.contains(words), "{words:?} is missing: {cards}");
    }
}

fn edit_view(app: &mut App, change: impl FnOnce(&mut OrganizerView)) {
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    change(client.view.as_mut().expect("a view"));
}

/// A cadre is taken off the job and sent back from their own card, which says what it gives us and what it costs; the
/// change stands in the draft's order.
#[test]
fn a_cadre_is_taken_off_the_job_and_sent_back_from_their_card() {
    let mut app = meeting_fixture();
    let (on, off) = (member(0xa1), member(0xb2));
    edit_view(&mut app, |view| {
        view.cadre_jobs = [on, off]
            .map(|member| OrganizerCadreJob {
                member,
                hours: 160,
                earns_micros: 3_165_000_000,
            })
            .to_vec();
        let notice = view.meeting.as_mut().expect("fixture notice");
        notice.cadre = [on, off]
            .map(|member| OrganizerCadreNotice {
                member,
                since: Some(3),
            })
            .to_vec();
        notice.can_go_full_time = vec![on];
        notice.full_time = vec![OrganizerFullTimeNotice {
            member: off,
            now: Some(OffTheJob::FullTime { since: 2 }),
            last: None,
        }];
    });
    app.update();
    act(
        &mut app,
        OrganizerAction::Inspect(OrganizerInspector::Meeting),
    );
    let cards = board(&app);
    for words in [
        "Full time they'd give us 160 hours a period, not 2, for $3,165.",
        "Works for us full time since period 2.",
        "We pay them $3,165 a period.",
    ] {
        assert!(cards.contains(words), "{words:?} is missing: {cards}");
    }
    let client = app.world().resource::<OrganizerClient>();
    let notice = client.view.as_ref().and_then(|view| view.meeting.as_ref());
    assert_eq!(
        [on, off, member(0xc3)]
            .map(|member| cadre::job_control(notice.expect("fixture notice"), member)),
        [Some("Take off the job"), Some("Send back to work"), None]
    );
    let order = |app: &App| {
        let client = app.world().resource::<OrganizerClient>();
        meeting::order(client, client.view.as_ref().expect("a view"))
    };
    let bill = |app: &App| {
        let text = meeting::reading(
            app.world().resource::<OrganizerClient>(),
            app.world().resource::<ObserverSession>(),
            GodMode::Off,
        );
        let line = text
            .lines()
            .find(|line| line.contains(" full time will cost us "));
        line.map(str::to_owned)
    };
    let costs = |app: &App, words: &str| {
        let line = bill(app).expect("somebody works for us full time");
        assert!(line.starts_with(words), "{line}");
    };
    costs(&app, "1 cadre full time will cost us $3,165 a period.");
    act(&mut app, OrganizerAction::Job(on));
    assert_eq!(order(&app).full_time, BTreeSet::from([on]));
    costs(&app, "2 cadre full time will cost us $6,330 a period.");
    act(&mut app, OrganizerAction::Job(off));
    assert_eq!(order(&app).back_to_work, BTreeSet::from([off]));
    costs(&app, "1 cadre full time will cost us $3,165 a period.");
    act(&mut app, OrganizerAction::Job(on));
    assert_eq!(bill(&app), None, "the only one goes back to work");
    act(&mut app, OrganizerAction::Job(off));
    act(&mut app, OrganizerAction::Job(member(0xc3)));
    assert!(order(&app).is_empty(), "both taken back, and nobody else's");
}

/// The bulletin says how a cadre's full-time work began and ended, and when the money ran out.
#[test]
fn the_bulletin_says_how_a_cadre_off_the_job_fared() {
    let mut app = meeting_fixture();
    let on = member(0xa1);
    let notice = |now, turn: Option<OrganizerFullTimeTurn>| OrganizerFullTimeNotice {
        member: on,
        now,
        last: turn.map(|turn| OrganizerFullTimeRow {
            member: on,
            turn,
            hours: 160,
            keep_micros: 0,
        }),
    };
    let news = |app: &mut App, row| {
        edit_view(app, |view| {
            view.meeting.as_mut().expect("fixture notice").full_time = vec![row];
        });
        let client = app.world().resource::<OrganizerClient>();
        let view = client.view.as_ref().expect("a view");
        cadre::job_news(view.meeting.as_ref().expect("fixture notice"))
    };
    let ran_out = news(
        &mut app,
        notice(None, Some(OrganizerFullTimeTurn::MoneyRanOut)),
    )
    .expect("news");
    assert!(ran_out.starts_with("WE COULDN'T PAY"), "{ran_out}");
    assert!(ran_out.contains("They are still cadre."), "{ran_out}");
    let name = on.party_name();
    for (now, turn, words) in [
        (
            None,
            Some(OrganizerFullTimeTurn::NoPlace),
            format!("{} LOST THEIR PLACE.", name.to_uppercase()),
        ),
        (
            None,
            Some(OrganizerFullTimeTurn::LookedForWork),
            format!("{name} found work and is back on the job."),
        ),
        (
            Some(OffTheJob::FullTime { since: 4 }),
            None,
            format!("{name} is off the job and works for us full time now."),
        ),
    ] {
        let told = news(&mut app, notice(now, turn)).expect("news");
        assert!(told.starts_with(&words), "{words} opens: {told}");
    }
    let worked = notice(
        Some(OffTheJob::FullTime { since: 2 }),
        Some(OrganizerFullTimeTurn::Worked),
    );
    assert_eq!(
        news(&mut app, worked),
        None,
        "a period like the last is no news"
    );
}
