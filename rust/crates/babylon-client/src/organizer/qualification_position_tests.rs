//! Where the control protocol admits each action, position by position.
//!
//! Each table lists, by name, the positions of the tree at which one predicate is true; it is
//! false at every other position. The lists were written down from the predicates' own answers
//! before their reads moved off the seven old mode fields, and they must not change when the
//! reads move. Each list must admit at least one position and refuse at least one.

use super::{Action, Input, Pending, Situation};
use crate::navigation::Place;
use crate::navigation::{support, Launch, NavigationSnapshot, Overlay, Popover, Screen, TitleMenu};
use crate::observer::{ObserverSession, Perspective};
use crate::observer_ui::ObserverUiState;
use crate::organizer::qualification_input;
use crate::organizer::ui::{self, OrganizerAction};
use crate::organizer::{OrganizerClient, RequestKind};
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use std::time::Instant;

/// The live game and the popovers over it: the world is live. The interface tour (PER-336)
/// never gated the control protocol, so its position answers as the live game does.
const LIVE: &[&str] = &[
    "live game",
    "time popover",
    "lens popover",
    "interface tour",
];

/// A name for each position, in the order of `support::positions()`.
pub(super) fn label(position: NavigationSnapshot) -> String {
    let launching = if position.launch() == Some(Launch::Pending) {
        " (launching)"
    } else {
        ""
    };
    let name = match position.screen() {
        Screen::Warning => "warning",
        Screen::Intro => "intro",
        Screen::Title => match position.title_page() {
            Some(TitleMenu::Home) => "home",
            Some(TitleMenu::SavedGames) => "saved games",
            Some(TitleMenu::Campaigns) => "campaigns",
            Some(TitleMenu::Settings) => "settings",
            Some(TitleMenu::Comparison) => "comparison",
            None => unreachable!("the title always has a page"),
        },
        Screen::InGame => match (position.overlay(), position.popover()) {
            (Some(Overlay::PauseMenu), _) => "pause menu",
            (Some(Overlay::Settings), _) => "game settings",
            (_, Some(Popover::TimeControls)) => "time popover",
            (_, Some(Popover::LensPicker)) => "lens popover",
            (_, Some(Popover::InterfaceTour)) => "interface tour",
            _ => "live game",
        },
    };
    format!("{name}{launching}")
}

/// The fixture session of the proof: a committed status, so the period proof can be admitted.
fn proof_fixture() -> (OrganizerClient, ObserverSession) {
    use babylon_persistence::runtime_session::{OrganizerBodySource, RuntimeSessionRequest};
    let (mut client, mut session) = crate::organizer::tests::ready();
    session.key_view(Perspective::PlayerKnowledge);
    session.content_hash = Some("04".repeat(32));
    session.world_hash = Some("05".repeat(32));
    let (_, _, _, mut snapshot) = crate::organizer::tests::status_fixture();
    snapshot.body_scope.source = Some(OrganizerBodySource::Committed {
        tick_content_hash: [4; 32],
        world_hash: [5; 32],
    });
    client.queue(&mut session, RequestKind::Status, None);
    let RuntimeSessionRequest::OrganizerStatus { request_id, .. } =
        client.outbox.take().expect("actual status request")
    else {
        unreachable!("a status was queued");
    };
    client
        .status(request_id, snapshot, &mut session)
        .expect("actual admitted status");
    (client, session)
}

/// An app with the session, the client and the organizer view, placed at `position`, one frame run.
pub(super) fn app_at(
    position: NavigationSnapshot,
    client: OrganizerClient,
    session: ObserverSession,
) -> App {
    let mut app = support::navigation_app();
    app.insert_resource(session)
        .insert_resource(client)
        .init_resource::<ObserverUiState>();
    support::put_at(&mut app, position.at(Place::ORGANIZER));
    app.update();
    app
}

/// The ready session and client, placed at `position`.
pub(super) fn ready_at(position: NavigationSnapshot) -> App {
    let (client, session) = crate::organizer::tests::ready();
    app_at(position, client, session)
}

fn admitted(app: &mut App, action: Action) -> bool {
    app.world_mut()
        .run_system_once(move |s: Situation| {
            qualification_input::available(
                action,
                &s.session,
                &s.client,
                s.position.snapshot(),
                s.position.workspace(),
                true,
            )
        })
        .expect("the admission system runs")
}

fn witnessed(app: &mut App, action: Action) -> bool {
    app.world_mut()
        .run_system_once(move |s: Situation| {
            let pending = Pending {
                input: Input {
                    version: 5,
                    sequence: 1,
                    campaign_id: s.session.campaign.as_uuid().to_string(),
                    scope_epoch: s.session.runtime_scope().map(|scope| scope.epoch),
                    expected_tick: s.session.durable_tick,
                    expected_generation: s.session.generation,
                    action,
                },
                context: s.session.context(),
                scope: s.session.runtime_scope().cloned(),
                reviewed: None,
                request: None,
                choice: s.client.choice(),
                handled: false,
                foundation: None,
                content_hash: None,
                world_hash: None,
                capture_state: None,
                expected_evidence: None,
                amount_target: None,
                amount_handled: None,
                resize_armed: false,
                presentation_started: Instant::now(),
                roster_key: None,
                roster_page: s.client.roster_page,
            };
            qualification_input::presentation_applied(&pending, &s)
        })
        .expect("the witness system runs")
}

/// Asks `ask` at every position and compares the answers with the hand-written list.
fn assert_table(name: &str, true_at: &[&str], mut ask: impl FnMut(NavigationSnapshot) -> bool) {
    let positions = support::positions();
    let names: Vec<String> = positions.iter().copied().map(label).collect();
    for entry in true_at {
        assert!(
            names.iter().any(|known| known == entry),
            "{name}: the table names no position called {entry}"
        );
    }
    assert!(!true_at.is_empty(), "{name}: nothing admits");
    assert!(true_at.len() < positions.len(), "{name}: nothing refuses");
    for position in positions {
        let name_here = label(position);
        assert_eq!(
            ask(position),
            true_at.contains(&name_here.as_str()),
            "{name} at {name_here}"
        );
    }
}

fn action_table(action: Action, true_at: &[&str]) {
    assert_table(&format!("{action:?}"), true_at, |position| {
        admitted(&mut ready_at(position), action)
    });
}

/// Every position except the ones named.
fn all_but(refused: &[&str]) -> Vec<String> {
    support::positions()
        .into_iter()
        .map(label)
        .filter(|name| !refused.contains(&name.as_str()))
        .collect()
}

#[test]
fn the_play_and_view_controls_admit_only_a_live_world() {
    for action in [
        Action::ArmOnePlayAdvance,
        Action::OpenArchiveEvidence,
        Action::PreviousPeriod,
        Action::Step,
        Action::Reopen,
        Action::Play,
        Action::Speed,
        Action::ObserverCampaigns,
        Action::EconomyNetwork,
        Action::ManufacturingSector,
        Action::AllSectors,
        Action::World,
        Action::Circuit,
        Action::Flow,
        Action::SelectFirstCountyCohort,
    ] {
        if action == Action::OpenArchiveEvidence {
            assert_table("OpenArchiveEvidence", LIVE, |position| {
                let mut app = ready_at(position);
                // Only a game has the dossier's rail.
                if position.place().is_some() {
                    support::open_dossier(&mut app);
                }
                admitted(&mut app, action)
            });
        } else {
            action_table(action, LIVE);
        }
    }
}

#[test]
fn return_live_admits_a_live_world_with_a_past_period_in_view() {
    assert_table("ReturnLive", LIVE, |position| {
        let (client, mut session) = crate::organizer::tests::ready();
        session.viewed_tick = 1;
        admitted(&mut app_at(position, client, session), Action::ReturnLive)
    });
}

#[test]
fn the_warning_is_continued_only_from_the_warning() {
    action_table(Action::ContinueWarning, &["warning"]);
}

#[test]
fn the_title_is_continued_only_from_its_idle_home() {
    assert_table("ContinueTitle", &["home"], |position| {
        let (client, _) = crate::organizer::tests::ready();
        admitted(
            &mut app_at(position, client, support::continuable_session()),
            Action::ContinueTitle,
        )
    });
}

#[test]
fn quit_is_refused_only_on_the_comparison() {
    let admits = all_but(&["comparison", "comparison (launching)"]);
    let admits: Vec<&str> = admits.iter().map(String::as_str).collect();
    action_table(Action::Quit, &admits);
}

#[test]
fn the_interface_size_is_admitted_everywhere_but_the_splash_and_the_comparison() {
    let admits = all_but(&["warning", "intro", "comparison", "comparison (launching)"]);
    let admits: Vec<&str> = admits.iter().map(String::as_str).collect();
    action_table(Action::StandardInterface, &admits);
    action_table(Action::LargerInterface, &admits);
}

#[test]
fn the_period_proof_is_admitted_only_in_a_live_world() {
    assert_table("AwaitPeriodProof by available", LIVE, |position| {
        let (client, session) = proof_fixture();
        admitted(
            &mut app_at(position, client, session),
            Action::AwaitPeriodProof,
        )
    });
    assert_table("period_proof_available", LIVE, |position| {
        let (client, session) = proof_fixture();
        app_at(position, client, session)
            .world_mut()
            .run_system_once(|s: Situation| {
                qualification_input::period_proof_available(
                    &s.session,
                    &s.client,
                    s.position.snapshot(),
                    s.position.workspace(),
                )
            })
            .expect("the proof system runs")
    });
}

#[test]
fn the_organizer_is_visible_only_in_a_live_world() {
    assert_table("visible(Open)", LIVE, |position| {
        ready_at(position)
            .world_mut()
            .run_system_once(|s: Situation| {
                ui::visible(
                    OrganizerAction::Open,
                    &s.client,
                    &s.session,
                    s.position.snapshot(),
                    s.position.workspace(),
                )
            })
            .expect("the visible system runs")
    });
}

#[test]
fn the_completion_witnesses_read_the_position() {
    assert_table(
        "ObserverCampaigns witness",
        &["campaigns", "campaigns (launching)"],
        |position| witnessed(&mut ready_at(position), Action::ObserverCampaigns),
    );
    assert_table("ContinueWarning witness", &["intro"], |position| {
        witnessed(&mut ready_at(position), Action::ContinueWarning)
    });
    // `!menu_open` held at the comparison and in the live game, and nowhere else.
    assert_table(
        "ContinueTitle witness",
        &[
            "comparison",
            "comparison (launching)",
            "live game",
            "time popover",
            "lens popover",
            "interface tour",
        ],
        |position| witnessed(&mut ready_at(position), Action::ContinueTitle),
    );
}
