//! The organizer workspace after a finite campaign's final period (ADR341 D3, PER-403): the
//! decision deck shows the campaign's end in place of the choices, and the closing report is a
//! reading of its own that opens when the campaign completes.

use super::super::board::ComparisonCard;
use super::super::closing_report::{self, HeadLine};
use super::super::{OrganizerClient, OrganizerInspector};
use super::tests;
use super::{ActionButton, OrganizerAction, TextPart};
use crate::class_graph::read::{self as class_read, ClassGraph, ClassGraphReading};
use crate::classes::mapping::{self, fixture};
use crate::navigation::support;
use crate::observer::{Continuation, ObserverSession, SessionPhase};
use babylon_kernel::clock::CampaignDuration;
use babylon_persistence::observer_reader::ClassOrientation;
use babylon_persistence::runtime_session::{
    OrganizerAgreement, OrganizerCollectionPreview, OrganizerGiftConsent, OrganizerMeetingNotice,
    OrganizerStrikeCall, OrganizerStrikeFund, OrganizerStrikeFundClosed, OrganizerStrikeNotice,
    OrganizerStrikePay,
};
use bevy::prelude::*;

const REPORT: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::ClosingReport);

/// The admitted fixture at its live period 3, with the campaign still running.
fn running() -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.update();
    app.update();
    app
}

/// The admitted fixture after period 3, the campaign's final period.
fn complete() -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    let mut session = app.world_mut().resource_mut::<ObserverSession>();
    session.duration = Some(CampaignDuration::Finite { final_period: 3 });
    session.complete();
    app.update();
    app.update();
    app
}

fn act(app: &mut App, action: OrganizerAction) {
    app.world_mut().write_message(action);
    app.update();
    app.update();
}

fn report(app: &App) -> String {
    closing_report::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
        app.world().get_resource::<ClassGraphReading>(),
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

fn head(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut lines: Vec<_> = world
        .query::<(&HeadLine, &Text)>()
        .iter(world)
        .map(|(line, text)| (*line, text.0.clone()))
        .collect();
    lines.sort_by_key(|(line, _)| *line);
    lines.into_iter().map(|(_, text)| text).collect()
}

fn report_button_display(app: &mut App) -> Display {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .find_map(|(button, node)| (button.0 == REPORT).then_some(node.display))
        .expect("the board has the closing report's button")
}

#[test]
fn the_closing_report_opens_itself_once_and_the_board_reopens_it() {
    let mut app = complete();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::ClosingReport,
        "the reading opens when the campaign completes"
    );
    assert!(OrganizerInspector::ClosingReport.is_reading());
    assert_eq!(
        painted(&mut app, |part| matches!(part, TextPart::InspectorTitle)),
        "Closing report"
    );
    assert_eq!(
        head(&mut app),
        [
            "Campaign complete · ended after period 3",
            "Updated collective",
            "What did our work change, and what did it run into?",
        ]
    );
    let body = painted(&mut app, |part| matches!(part, TextPart::InspectorBody));
    assert_eq!(body, report(&app));

    act(&mut app, OrganizerAction::CloseInspector);
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "a closed report stays closed"
    );
    assert_eq!(report_button_display(&mut app), Display::Flex);

    act(&mut app, REPORT);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::ClosingReport
    );
}

fn keep_playing_display(app: &mut App) -> Display {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .find_map(|(button, node)| {
            (button.0 == OrganizerAction::KeepPlaying).then_some(node.display)
        })
        .expect("the board has the keep playing button")
}

/// ADR370: the verdict offers Keep playing beside the closing report, and the report says the
/// verdict stands whatever comes after it.
#[test]
fn the_verdict_offers_keep_playing_beside_the_report() {
    let mut app = complete();
    assert!(app
        .world()
        .resource::<ObserverSession>()
        .keep_playing_offered());
    let report = report(&app);
    assert!(
        report.ends_with("The verdict stands whatever comes after it. Close this report and choose Keep playing to play on past period 3, or read our practice receipts and reports, or start another campaign from Menu."),
        "{report}"
    );
    assert!(!report.contains("No later period runs"), "{report}");
    assert_eq!(
        keep_playing_display(&mut app),
        Display::None,
        "the open reading hides the board's controls"
    );
    act(&mut app, OrganizerAction::CloseInspector);
    app.update();
    assert_eq!(keep_playing_display(&mut app), Display::Flex);
    assert_eq!(report_button_display(&mut app), Display::Flex);
}

/// ADR370: once play went on past the verdict, the report stays on the board and does not open
/// by itself again; it keeps the verdict at the verdict period and says that play went on.
#[test]
fn after_keep_playing_the_report_stays_on_the_board_and_keeps_the_verdict() {
    let mut app = complete();
    act(&mut app, OrganizerAction::CloseInspector);
    app.update();
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.continuation = Continuation::KeptPlaying;
        session.phase = SessionPhase::Ready;
    }
    app.update();
    app.update();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "the report does not reopen by itself once play went on"
    );
    assert_eq!(report_button_display(&mut app), Display::Flex);
    assert_eq!(keep_playing_display(&mut app), Display::None);
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.durable_tick = 5;
        session.viewed_tick = 5;
    }
    assert!(closing_report::has_entry(
        app.world().resource::<ObserverSession>()
    ));
    let report = report(&app);
    assert!(
        report.starts_with(
            "THE VERDICT · THE LONG CONTAINMENT\nAfter 3 periods Wayne County settled into none of the four ends, and the order held.\n"
        ),
        "{report}"
    );
    assert!(
        report.contains("Where the county's persons survive at period 3 · not known here. Play went on past the verdict, and the record keeps the class reading of the last two periods only."),
        "{report}"
    );
    assert!(
        report.contains(&format!(
            "World hash at period 5 · {}",
            crate::dossier::hex_bytes([5; 32])
        )),
        "{report}"
    );
    assert!(
        report.ends_with("Play went on after the verdict, to period 5. The verdict at period 3 stays the verdict."),
        "{report}"
    );
    assert_eq!(
        closing_report::masthead(app.world().resource::<ObserverSession>()),
        "The verdict at period 3 · play went on to period 5"
    );
}

#[test]
fn a_campaign_that_still_runs_has_no_closing_report() {
    let mut app = running();
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed
    );
    assert_eq!(report_button_display(&mut app), Display::None);
    act(&mut app, REPORT);
    assert_eq!(
        support::inspector_in(app.world()),
        OrganizerInspector::Closed,
        "the board refuses the reading before the final period"
    );
    assert_eq!(
        report(&app),
        "The campaign has not ended. The closing report opens after its final period."
    );
}

/// A meeting with nothing to answer, of an organization of four members.
fn quiet_meeting() -> OrganizerMeetingNotice {
    OrganizerMeetingNotice {
        items: Vec::new(),
        struggle_hours_per_item: 2,
        hours_available: 16,
        slides: Vec::new(),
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

#[test]
fn the_report_gives_what_the_last_reading_holds() {
    let mut app = complete();
    {
        let mut client = app.world_mut().resource_mut::<OrganizerClient>();
        let view = client.view.as_mut().expect("fixture status");
        view.total_receipt_count = 12;
        view.total_observation_count = 7;
        view.agreements = vec![
            OrganizerAgreement {
                actor_id: 90,
                partner_actor_id: 92,
                valid_from_period: 1,
                valid_through_period: 3,
                source_product_id: None,
            },
            OrganizerAgreement {
                actor_id: 90,
                partner_actor_id: 93,
                valid_from_period: 1,
                valid_through_period: 2,
                source_product_id: None,
            },
        ];
        view.meeting = Some(quiet_meeting());
        view.strike = Some(OrganizerStrikeNotice {
            call: Some(OrganizerStrikeCall {
                asked_steps: 2,
                called_period: 2,
                workplace: None,
                line: None,
            }),
            pay: Some(OrganizerStrikePay {
                rate_micros_per_hour: 25_000_000,
                member_hours: 320,
            }),
            fund: Some(OrganizerStrikeFund {
                dues_share_bps: Some(200),
                flows: None,
                closed: Some(OrganizerStrikeFundClosed {
                    period: 3,
                    dues_households: 4,
                    dues_micros: 12_500_000,
                    strike_pay_households: 2,
                    strike_pay_micros: 3_100_000_000,
                }),
            }),
        });
        client.collection = Some(OrganizerCollectionPreview {
            period: 3,
            mandate_id: [8; 32],
            actor_id: 90,
            contributor_id: 95,
            contributor_label: "Fixture household".into(),
            source_hash: [9; 32],
            cash_consent: OrganizerGiftConsent::Accept,
            initial_cash_micros: 0,
            maximum_cash_micros: 0,
            protected_cash_floor_micros: 0,
            collection_hours: 0,
            organization_cash_micros: 1_250_000_000,
        });
    }
    let report = report(&app);
    for line in [
        "OUR ORGANIZATION",
        "Members · 4",
        "Agreements · 2 made · 1 in force at period 3",
        "Contacts · Fixture workplace contacts · Fixture neighborhood contacts",
        "Things we did · 12",
        "Reports · 7",
        "Organizer-hours · 16 a period",
        "THE PAY FIGHT",
        "Strike call · standing since period 2 · we asked 2 steps of pay",
        "Our members' pay at Fixture workplace · $25.00 an hour · 320 hours in the period",
        "Strike fund · $1,250",
        "Dues collected in the final period · $12.50 from 4 member households",
        "Strike pay paid in the final period · $3,100 to 2 member households",
        "Dues and strike pay over the campaign · not known. This save holds the last period's figures only.",
        "THE STATE",
        "City PD · 1 public check-in at Fixture workplace through period 3",
        "THE WORLD",
        &format!("World hash at period 3 · {}", crate::dossier::hex_bytes([5; 32])),
    ] {
        assert!(
            report.lines().any(|found| found == line),
            "missing line {line:?} in:\n{report}"
        );
    }
}

#[test]
fn a_value_the_client_does_not_hold_is_missing_with_its_reason_and_never_zero() {
    let mut app = complete();
    app.world_mut().resource_mut::<ObserverSession>().world_hash = None;
    let report = report(&app);
    for line in [
        "Members · not known. This campaign keeps no organization book, so the view carries no member count.",
        "Strike call · none to report. This campaign does not weigh a pay fight.",
        "Strike fund · not known. The balance comes with the collection terms, and this period carries none.",
        "What the fight won · not known. The view carries the call and not its result.",
        "Arrests and detentions · not known. The view carries the City PD's public check-ins only.",
        "THE COUNTY\nNot known. This campaign has no county review, so the view carries no county books.",
        "World hash · not known. This observation carries no world hash.",
    ] {
        assert!(report.contains(line), "missing {line:?} in:\n{report}");
    }
    assert!(!report.contains("Members · 0"), "{report}");
    assert!(!report.contains("Strike fund · $0"), "{report}");
    assert!(
        !report.contains("Dues collected") && !report.contains("Strike pay paid"),
        "a campaign that offers no call keeps no strike fund to report on: {report}"
    );

    // A campaign that offers a call, whose world disclosed no receipt of the final period.
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .strike = Some(OrganizerStrikeNotice {
        call: None,
        pay: None,
        fund: None,
    });
    let report = self::report(&app);
    for line in [
        "Dues collected in the final period · not known. This save doesn't hold the last period's figures.",
        "Strike pay paid in the final period · not known. This save doesn't hold the last period's figures.",
    ] {
        assert!(report.contains(line), "missing {line:?} in:\n{report}");
    }
    assert!(
        !report.contains("over the campaign"),
        "no total is named where not even the final period is known: {report}"
    );

    // Without the organization's last reading, nothing about it is stated.
    app.world_mut().resource_mut::<OrganizerClient>().view = None;
    let report = self::report(&app);
    assert!(
        report.contains(
            "OUR ORGANIZATION\nNot known. The organization's reading of the final period is not loaded."
        ),
        "{report}"
    );
    assert!(!report.contains("Things we did"), "{report}");
    assert!(!report.contains("City PD ·"), "{report}");
}

#[test]
fn a_final_period_that_took_no_dues_and_paid_no_strike_pay_says_none() {
    let mut app = complete();
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("fixture status")
        .strike = Some(OrganizerStrikeNotice {
        call: None,
        pay: None,
        fund: Some(OrganizerStrikeFund {
            dues_share_bps: None,
            flows: None,
            closed: Some(OrganizerStrikeFundClosed {
                period: 3,
                dues_households: 0,
                dues_micros: 0,
                strike_pay_households: 0,
                strike_pay_micros: 0,
            }),
        }),
    });
    let report = report(&app);
    for line in [
        "Dues collected in the final period · none. No member household's dues took money.",
        "Strike pay paid in the final period · none. No member household was paid strike pay.",
    ] {
        assert!(
            report.lines().any(|found| found == line),
            "missing line {line:?} in:\n{report}"
        );
    }
}

fn deck_reading(app: &mut App) -> String {
    let world = app.world_mut();
    world
        .query::<(&TextPart, &Text)>()
        .iter(world)
        .find_map(|(part, text)| {
            matches!(part, TextPart::ReviewAvailability).then(|| text.0.clone())
        })
        .expect("the decision deck has its reading")
}

fn card_displays(app: &mut App) -> Vec<Display> {
    let world = app.world_mut();
    world
        .query_filtered::<&Node, With<ComparisonCard>>()
        .iter(world)
        .map(|node| node.display)
        .collect()
}

#[test]
fn a_complete_campaign_shows_its_end_in_place_of_choices() {
    let (mut app, _, _) = tests::organizer_navigation();
    app.update();
    let open = card_displays(&mut app);
    assert!(!open.is_empty(), "the deck offers its choices");
    assert!(open.iter().all(|display| *display != Display::None));
    assert!(!deck_reading(&mut app).contains("CAMPAIGN COMPLETE"));
    {
        let world = app.world_mut();
        world
            .resource_mut::<OrganizerClient>()
            .view
            .as_mut()
            .expect("the fixture's organization")
            .period = 260;
        let mut session = world.resource_mut::<ObserverSession>();
        session.ready(260, None);
        session.duration = Some(CampaignDuration::Finite { final_period: 260 });
        session.world_hash = Some("cd".repeat(32));
        session.complete();
    }
    app.update();
    assert_eq!(
        app.world().resource::<ObserverSession>().phase,
        SessionPhase::Complete
    );
    let report = deck_reading(&mut app);
    assert!(
        report.starts_with("CAMPAIGN COMPLETE · ENDED AFTER PERIOD 260\n"),
        "{report}"
    );
    assert!(
        report.contains(&format!("World hash: {}", "cd".repeat(32))),
        "{report}"
    );
    assert!(
        report.contains("Fixture collective in period 260"),
        "{report}"
    );
    assert!(card_displays(&mut app)
        .iter()
        .all(|display| *display == Display::None));
}

/// The strike fund reading's tests. They sit here because the scene fixture is private to the
/// organizer's interface module, and `ui.rs` is at its size limit and takes no new line.
#[path = "strike_fund_tests.rs"]
pub(crate) mod strike_fund_tests;

/// The world abroad's tests, here for the same reason.
#[path = "abroad_tests.rs"]
mod abroad_tests;

/// The tests of the jails and prisons, here for the same reason.
#[path = "prisons_tests.rs"]
pub(super) mod prisons_tests;

/// The land's tests, here for the same reason.
#[path = "land_tests.rs"]
mod land_tests;

/// The tests of the landlords' cards, here for the same reason.
#[path = "tenant_cards_tests.rs"]
pub(crate) mod tenant_cards_tests;

/// The report with `graph` read for the final period, as the class read leaves it.
fn report_with(app: &App, graph: ClassGraph) -> String {
    let session = app.world().resource::<ObserverSession>();
    closing_report::reading(
        app.world().resource::<OrganizerClient>(),
        session,
        Some(&class_read::support::holding(session, graph)),
    )
}

#[test]
fn the_report_opens_on_the_verdict_of_the_long_containment() {
    let app = complete();
    let report = report(&app);
    assert!(
        report.starts_with(
            "THE VERDICT · THE LONG CONTAINMENT\nAfter 3 periods Wayne County settled into none of the four ends, and the order held.\n"
        ),
        "{report}"
    );
    assert!(
        report.contains("No other end can be reached in this build."),
        "{report}"
    );
    assert!(
        report.contains(&format!(
            "Where the county's persons survive · {}",
            class_read::NOT_READ
        )),
        "{report}"
    );
}

#[test]
fn the_verdict_counts_where_the_county_survives_in_the_full_view() {
    let app = complete();
    let mut graph = fixture::wayne_graph();
    for class in &mut graph.classes {
        class.orientation = ClassOrientation::default();
    }
    graph.classes[0].orientation = ClassOrientation {
        liberal: 900,
        revolutionary: 40,
        stranded: 10,
        ..ClassOrientation::default()
    };
    graph.classes[1].orientation = ClassOrientation {
        fascist: 50,
        ..ClassOrientation::default()
    };
    let report = report_with(&app, ClassGraph::Full(Box::new(graph.clone())));
    let first = mapping::class_name(graph.classes[0].relation);
    let second = mapping::class_name(graph.classes[1].relation);
    for line in [
        "Where the county's persons survive at period 3 · 900 liberal · 50 fascist · 40 revolutionary · 10 stranded",
        "The order holds 950 of the 1,000 persons the orientation read.",
        &format!("{first} · 900 liberal · 40 revolutionary · 10 stranded"),
        &format!("{second} · 50 fascist"),
    ] {
        assert!(
            report.lines().any(|found| found == line),
            "missing line {line:?} in:\n{report}"
        );
    }
}

#[test]
fn the_known_only_view_withholds_where_the_county_survives() {
    let app = complete();
    let report = report_with(&app, ClassGraph::Public(fixture::wayne_public()));
    assert!(
        report.contains("Where the county's persons survive · not known in the known-only view."),
        "{report}"
    );
    assert!(!report.contains("liberal"), "{report}");
}

/// The contradictions reading's tests, here for the same reason.
#[path = "contradictions_tests.rs"]
mod contradictions_tests;
