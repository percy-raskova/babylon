//! The meeting reading: its agenda rows, the answers in the draft and the order a command carries.
use super::super::{meeting, OrganizerClient, OrganizerInspector};
use super::{tests, OrganizerAction};
use crate::navigation::{support, GodMode};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{
    AgendaItemId, LiberalActKind, MeetingChoice, OrganizationMemberId, OrganizerChoice,
    OrganizerMeetingNotice, OrganizerMeetingNoticeItem,
};
use babylon_practice_contract::OrganizerMemberSlides;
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
        "Meeting in period 4 · notice at period 3",
        "Members · 4",
        "Organizer's standing hours · 16 a period",
        "Struggle over one item · 2 organizer-hours",
        "Split pressure is named on a member at 3 slides",
        "Member b2b2b2b2 · 2 of 3 slides",
        "Agenda · 3 to answer",
        "struggle over 0 · let 3 slide · 0 of 16 standing organizer-hours",
    ] {
        assert!(reading.contains(words), "{words:?} is missing: {reading}");
    }
    let item = notice().items[1];
    assert_eq!(
        meeting::row_words(&item, 3),
        "Member b2b2b2b2 · Loose talk · evidence from period 3"
    );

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

/// The Events reading's tests. They sit here because the scene fixture is private to the
/// organizer's interface module, and `ui.rs` is at its size limit and takes no new line.
#[path = "events_tests.rs"]
mod events_tests;
