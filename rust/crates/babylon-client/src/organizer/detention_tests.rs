//! The City PD detention notice (PER-403): a new detention of a member pauses play and opens
//! the reading, which says who was taken, for how long, and whose contacts went cold.
use super::super::{tests, ActionButton, OrganizerAction, TextPart};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::tests as client_tests;
use crate::organizer::{
    detention, meeting, meeting_cards, meeting_news, OrganizerClient, OrganizerInspector,
};
use babylon_persistence::runtime_session::{
    HeldMemberAnswer, MeetingDone, OrganizationMemberId, OrganizerMeetingNotice,
    RuntimeSessionRequest,
};
use babylon_practice_contract::{
    DetentionAnswer, OrganizerColdContactsNotice, OrganizerDetentionNotice,
};
use bevy::prelude::*;

const NOTICE: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Detention);

fn member(byte: u8) -> OrganizationMemberId {
    OrganizationMemberId::from_bytes([byte; 32])
}

/// A member taken in `from_period` for three periods, before the meeting has answered.
fn taken(byte: u8, from_period: u64) -> OrganizerDetentionNotice {
    OrganizerDetentionNotice {
        member: member(byte),
        from_period,
        periods: 3,
        release_period: from_period + 3,
        held: true,
        meeting_period: from_period + 1,
        support_micros: 40_000_000,
        answer: None,
        force: None,
        no_support: None,
    }
}

fn cold(byte: u8, from_period: u64) -> OrganizerColdContactsNotice {
    OrganizerColdContactsNotice {
        member: member(byte),
        household: [0x05; 32],
        from_period,
        thaw_period: from_period + 3,
    }
}

fn notice(
    detentions: Vec<OrganizerDetentionNotice>,
    cold: Vec<OrganizerColdContactsNotice>,
) -> OrganizerMeetingNotice {
    OrganizerMeetingNotice {
        items: Vec::new(),
        struggle_hours_per_item: 2,
        hours_available: 16,
        slides: Vec::new(),
        split_threshold: 3,
        member_count: 4,
        detentions,
        cold,
        slices: Vec::new(),
        left: Vec::new(),
        cadre: Vec::new(),
        learners: Vec::new(),
        can_learn: Vec::new(),
        full_time: Vec::new(),
        can_go_full_time: Vec::new(),
    }
}

/// The admitted fixture at its live period 3, with `meeting` on its view.
fn fixture(meeting: Option<OrganizerMeetingNotice>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .meeting = meeting;
    app.update();
    app.update();
    app.update();
    app
}

fn act(app: &mut App, action: OrganizerAction) {
    app.world_mut().write_message(action);
    app.update();
    app.update();
}

fn reading(app: &App) -> String {
    detention::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
}

fn painted(app: &mut App, part: fn(&TextPart) -> bool) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(found, text)| part(found).then(|| text.0.clone()))
        .expect("the workspace has the text part")
}

fn button_display(app: &mut App) -> Display {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .find_map(|(button, node)| (button.0 == NOTICE).then_some(node.display))
        .expect("the board has the detention notice's button")
}

fn assert_lines(text: &str, lines: &[&str]) {
    for line in lines {
        assert!(
            text.lines().any(|found| found == *line),
            "{line:?} is missing: {text}"
        );
    }
}

#[test]
fn only_a_detention_that_begins_in_the_live_period_and_was_not_seen_pauses_play() {
    for case in ["new", "seen", "old", "none", "with a check-in"] {
        let (mut client, mut session, request, mut snapshot) = client_tests::status_fixture();
        let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
            panic!("status");
        };
        snapshot.city_pd_encounters.clear();
        let from_period = if case == "old" { 2 } else { 3 };
        snapshot.view.meeting = (case != "none").then(|| {
            notice(
                vec![taken(0xa1, from_period)],
                vec![cold(0xa1, from_period)],
            )
        });
        if case == "seen" {
            client.view.as_mut().expect("fixture view").meeting = snapshot.view.meeting.clone();
        }
        if case == "with a check-in" {
            let mut encounter = client_tests::encounter_fixture();
            encounter.resolve_period = 3;
            snapshot.city_pd_encounters.push(encounter);
        }
        session.playing = true;
        client
            .status(request_id, snapshot, &mut session)
            .expect("admitted status");
        let pauses = matches!(case, "new" | "with a check-in");
        assert_eq!(session.playing, !pauses, "{case}");
        if pauses {
            assert_eq!(
                client.message,
                "Play paused: City PD detained one of our members in period 3. Read the City PD detention notice.",
                "{case}: the detention is the notice the pause names"
            );
        }
    }
}

#[test]
fn the_pause_line_counts_the_members_taken_in_the_period() {
    let line = |rows| {
        let app = fixture(Some(notice(rows, Vec::new())));
        let client = app.world().resource::<OrganizerClient>();
        detention::pause_message(client.view.as_ref(), 3)
    };
    assert!(
        line(vec![taken(0xa1, 3), taken(0xa2, 3), taken(0xa3, 2)])
            .contains("City PD detained 2 of our members in period 3."),
        "one taken a period before is not news"
    );
    assert!(line(vec![taken(0xa1, 3), taken(0xa3, 2)])
        .contains("City PD detained one of our members in period 3."));
}

#[test]
fn a_new_detention_opens_the_reading_once_and_the_board_reopens_it() {
    let mut app = fixture(Some(notice(vec![taken(0xa1, 3)], vec![cold(0xa1, 3)])));
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Detention,
        "the reading opens when a member is taken"
    );
    assert!(OrganizerInspector::Detention.is_reading());
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "City PD detention"
    );
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(body, reading(&app));
    assert!(
        body.starts_with("What did we lose, for how long?\n"),
        "the reading opens with its question: {body}"
    );

    act(&mut app, OrganizerAction::CloseInspector);
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "a closed notice stays closed"
    );
    assert_eq!(button_display(&mut app), Display::Flex);
    act(&mut app, NOTICE);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Detention
    );
}

#[test]
fn the_reading_says_who_was_taken_for_how_long_and_whose_contacts_went_cold() {
    let supported = OrganizerDetentionNotice {
        release_period: 4,
        meeting_period: 3,
        answer: Some(DetentionAnswer::PaySupport),
        ..taken(0xb2, 2)
    };
    let app = fixture(Some(notice(
        vec![taken(0xa1, 3), supported],
        vec![cold(0xa1, 3), cold(0xb2, 2)],
    )));
    let body = reading(&app);
    assert_lines(
        &body,
        &[
            "City PD detention · read at period 3",
            "TAKEN · 2 members",
            "Leslie Anvil · taken in period 3 · held for 3 more periods, counting this one · free again in period 6",
            "The meeting of period 4 answers it: pay support of $40.00 to free them one period sooner, or absorb the loss.",
            "Rowan Kiln · taken in period 2 · held for 1 more period, counting this one · free again in period 4",
            "The meeting of period 3 paid support of $40.00, which freed them one period sooner.",
            "A member City PD holds gives the organization no hours.",
            "CONTACTS GONE COLD · 2 members",
            "Leslie Anvil · one household · quiet since period 3 · open again in period 6",
            "Rowan Kiln · one household · quiet since period 2 · open again in period 5",
            "While a member's contacts are quiet, we get no hours through that household for a visit or another practice, even if the member is free sooner.",
        ],
    );
    let lower = body.to_lowercase();
    assert!(
        !lower.contains("watch") && !lower.contains("decoy"),
        "the notice gives no sign of who City PD watches: {body}"
    );

    // Support for a member with no hours to give costs nothing, and a price of $0.00 would not say why.
    let idle = OrganizerDetentionNotice {
        support_micros: 0,
        ..taken(0xa1, 3)
    };
    let body = reading(&fixture(Some(notice(vec![idle], vec![]))));
    assert_lines(
        &body,
        &["The meeting of period 4 answers it: support costs nothing, because they had no hours to give us, and it frees them one period sooner."],
    );
    assert!(!body.contains("$0.00"), "{body}");

    // A member free again whose contacts are still quiet, and an absorbed detention.
    let absorbed = OrganizerDetentionNotice {
        answer: Some(DetentionAnswer::Absorb),
        meeting_period: 3,
        ..taken(0xc3, 2)
    };
    let app = fixture(Some(notice(vec![absorbed], vec![cold(0xd4, 1)])));
    assert_lines(
        &reading(&app),
        &[
            "TAKEN · 1 member",
            "The meeting of period 3 absorbed the loss and paid nothing.",
            "CONTACTS GONE COLD · 1 member",
            "Hollis Lake · one household · quiet since period 1 · open again in period 4",
        ],
    );
}

#[test]
fn a_detention_of_an_earlier_period_does_not_open_itself_and_the_board_still_offers_it() {
    let mut app = fixture(Some(notice(vec![taken(0xa1, 2)], vec![cold(0xa1, 2)])));
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed
    );
    assert_eq!(button_display(&mut app), Display::Flex);
}

#[test]
fn with_no_member_taken_and_no_contact_cold_there_is_no_notice() {
    for meeting in [None, Some(notice(Vec::new(), Vec::new()))] {
        let mut app = fixture(meeting);
        assert_eq!(button_display(&mut app), Display::None);
        act(&mut app, NOTICE);
        assert_eq!(
            support::inspector_in(app.world()),
            OrganizerInspector::Closed
        );
    }
    let app = fixture(Some(notice(Vec::new(), Vec::new())));
    assert_eq!(
        reading(&app),
        "City PD holds none of our members, and no member's contacts are quiet."
    );
    let app = fixture(None);
    assert_eq!(
        reading(&app),
        "This campaign keeps no organization book, so the view carries no detention of a member."
    );
}

#[test]
fn a_historical_view_does_not_read_the_notice() {
    let mut app = fixture(Some(notice(vec![taken(0xa1, 3)], vec![cold(0xa1, 3)])));
    act(&mut app, OrganizerAction::CloseInspector);
    tests::inspect_period(&mut app, 2);
    app.update();
    let client = app.world().resource::<OrganizerClient>();
    let session = app.world().resource::<ObserverSession>();
    assert!(!detention::has_entry(client, session));
    assert!(reading(&app).starts_with("The detention notice belongs to the live period."));
}

/// The turn of a win opened on the police's notice, which stood over the win.
#[test]
fn the_end_of_a_strike_is_read_before_a_detention_of_the_same_period() {
    let (mut app, _) = tests::admitted_scene_fixture();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.meeting = Some(notice(vec![taken(0xa1, 3)], vec![cold(0xa1, 3)]));
        view.won_contracts = vec![babylon_practice_contract::OrganizationContract::won(
            [11; 32], [12; 32], 4, 1_250_000,
        )
        .expect("a term")];
    }
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::StrikeOver,
        "the win comes first"
    );
    act(&mut app, OrganizerAction::CloseInspector);
    for _ in 0..3 {
        app.update();
    }
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Detention,
        "and the detention after it"
    );
}

#[test]
fn the_status_of_a_win_pauses_play_and_leads_the_message_line() {
    let (mut client, mut session, request, mut snapshot) = client_tests::status_fixture();
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } = request else {
        panic!("status request")
    };
    snapshot.view.won_contracts = vec![babylon_practice_contract::OrganizationContract::won(
        [21; 32],
        [12; 32],
        snapshot.view.period + 1,
        1_250_000,
    )
    .expect("a term")];
    // The period before is what we knew until now.
    client.view.as_mut().expect("fixture view").period -= 1;
    session.playing = true;
    client
        .status(request_id, snapshot, &mut session)
        .expect("the status installs");
    assert!(!session.playing, "the win pauses play");
    assert!(
        client
            .message
            .starts_with("Play paused: We won the strike at "),
        "{}",
        client.message
    );
}

/// The words of the card of the one member the meeting takes up, with how many answers it offers.
fn card(app: &App) -> (String, usize) {
    meeting_cards::taken_cards(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .into_iter()
    .next()
    .expect("a member the meeting takes up")
}

#[test]
fn support_that_changes_nothing_or_that_we_cannot_pay_is_not_offered() {
    let (words, answers) = card(&fixture(Some(notice(vec![taken(0xa1, 3)], vec![]))));
    assert!(words.contains("Support costs $40.00"), "{words}");
    assert_eq!(answers, 2);

    // Free by the meeting anyway: support was ordered, nothing was paid and nothing was said.
    let free = OrganizerDetentionNotice {
        periods: 1,
        release_period: 4,
        ..taken(0xa1, 3)
    };
    let app = fixture(Some(notice(vec![free], vec![])));
    let (words, answers) = card(&app);
    assert!(
        words.contains("They're free again by our next meeting, so there's nothing to pay for."),
        "{words}"
    );
    assert_eq!(answers, 0);
    assert!(!reading(&app).contains("pay support of"));

    let mut app = fixture(Some(notice(vec![taken(0xa1, 3)], vec![])));
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .strike = Some(babylon_practice_contract::OrganizerStrikeNotice {
        call: None,
        pay: None,
        fund: Some(babylon_practice_contract::OrganizerStrikeFund {
            flows: Some(babylon_practice_contract::OrganizerStrikeFundFlows {
                period: 4,
                cash_micros: 10_000_000,
                dues_households: 0,
                strike_pay_households: 0,
                strike_pay_micros: 0,
            }),
            ..Default::default()
        }),
    });
    let (words, answers) = card(&app);
    assert!(
        words.contains("We can't pay it: we're $30.00 short."),
        "{words}"
    );
    assert_eq!(answers, 0);
    assert!(!meeting::support_enabled(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        member(0xa1),
        DetentionAnswer::PaySupport,
    ));
}

/// Support ordered and not paid went by in silence.
#[test]
fn the_news_says_what_became_of_the_support_we_ordered() {
    use babylon_practice_contract::OrganizerDetentionAnswerBasis as Basis;
    let app = fixture(None);
    let view = app
        .world()
        .resource::<OrganizerClient>()
        .view
        .clone()
        .expect("fixture status");
    let told = |basis| {
        meeting_news::news(
            &MeetingDone {
                period: 3,
                asked_at_home: 0,
                asked_for_care: 0,
                invited: Vec::new(),
                declined: 0,
                held: vec![HeldMemberAnswer {
                    member: member(0xa1),
                    basis,
                    support_micros: 40_000_000,
                    release_period: 6,
                }],
            },
            &view,
        )
        .join(" ")
    };
    assert_eq!(
        told(Basis::Ordered),
        "We paid $40.00 of support for Leslie Anvil, who is free one period sooner."
    );
    assert_eq!(
        told(Basis::FundsShort),
        "We didn't pay support for Leslie Anvil. It cost $40.00, and we didn't have it."
    );
    assert_eq!(
        told(Basis::NotHeld),
        "We paid no support for Leslie Anvil, who was free by the meeting."
    );
    assert_eq!(told(Basis::NotOrdered), "");
}
