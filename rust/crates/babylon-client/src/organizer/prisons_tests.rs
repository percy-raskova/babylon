//! The jails and prisons (ADR450 to ADR452): the news of an uprising, what the reading shows and withholds, and the
//! orders its rows draft.
use super::super::{tests, ActionButton, OrganizerAction};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::{prisons, OrganizerClient, OrganizerInspector};
use babylon_persistence::runtime_session::{
    PrisonOrganizing, PrisonRow, PrisonStanding, PrisonsPage,
};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerPrisonHours, OrganizerPrisonNotice, OrganizerPrisonWork,
};
use bevy::prelude::*;

const PRISONS: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Prisons);

/// The county's jail as it opens, and a state prison with a third of its posts empty.
fn row(prison: u16, standing: PrisonStanding, since: u64) -> PrisonRow {
    let jail = prison == 1;
    PrisonRow {
        prison,
        jail,
        held: if jail { 1_481 } else { 1_200 },
        held_at_opening: 1_200,
        posts: if jail { 925 } else { 180 },
        officers: if jail { 750 } else { 120 },
        taken: if jail { 153 } else { 0 },
        arrived: if jail { 0 } else { 40 },
        released: 30,
        freed: 300,
        standing,
        since,
        rose_with: 640,
        outside_hours: 1_300,
        force_hours: if standing == PrisonStanding::Quiet {
            0
        } else {
            1_280
        },
        dead: 14,
        study_hours: 0,
        family_hours: 0,
        organizing: PrisonOrganizing {
            members: 640,
            families: 25,
            rises_from: 321,
            holds_from: 600,
        },
    }
}

fn notice(work: Option<OrganizerPrisonWork>) -> OrganizerPrisonNotice {
    OrganizerPrisonNotice {
        names: vec!["Wayne County Jail".into(), "North Prison".into()],
        work,
        has_members_to_send: true,
    }
}

/// Every place of the game at `period`, for a picture of the board: one has risen, one is settled and one retaken.
pub(in super::super) fn every_place(
    period: u64,
    work: OrganizerPrisonWork,
) -> (PrisonsPage, OrganizerPrisonNotice) {
    let names = include_str!("../../../../../content/scenarios/national-rebuilt/prisons.toml")
        .lines()
        .filter_map(|line| {
            Some(
                line.strip_prefix("name = \"")?
                    .strip_suffix('"')?
                    .to_owned(),
            )
        })
        .collect::<Vec<_>>();
    let prisons = (1_u16..)
        .zip(&names)
        .map(|(prison, _)| {
            let standing = match prison {
                9 => PrisonStanding::Risen,
                14 => PrisonStanding::Settled,
                21 => PrisonStanding::Retaken,
                _ => PrisonStanding::Quiet,
            };
            let mut row = row(prison, standing, period);
            row.officers = row.officers.saturating_sub(u64::from(prison) * 2);
            row.family_hours = if prison == work.prison { 54 } else { 0 };
            row
        })
        .collect();
    let notice = OrganizerPrisonNotice {
        names,
        work: Some(work),
        has_members_to_send: true,
    };
    (PrisonsPage { period, prisons }, notice)
}

fn news(period: u64, row: PrisonRow) -> Option<String> {
    let page = PrisonsPage {
        period,
        prisons: vec![row],
    };
    prisons::news(&page, Some(&notice(None)))
}

#[test]
fn quiet_prisons_are_no_news() {
    assert_eq!(news(3, row(2, PrisonStanding::Quiet, 0)), None);
    assert_eq!(news(9, row(2, PrisonStanding::Settled, 4)), None);
    assert_eq!(news(9, row(2, PrisonStanding::Retaken, 4)), None);
}

#[test]
fn the_news_says_where_people_rose_and_whether_they_can_hold_it() {
    assert_eq!(
        news(7, row(2, PrisonStanding::Risen, 7)).expect("news"),
        "The people held at North Prison have risen, and enough of them are organized to hold it."
    );
    let mut few = row(2, PrisonStanding::Risen, 7);
    few.organizing.members = 400;
    assert_eq!(
        news(7, few).expect("news"),
        "The people held at North Prison have risen, and too few of them are organized to hold it."
    );
    assert_eq!(
        news(8, row(2, PrisonStanding::Risen, 7)).expect("news"),
        "The people held at North Prison still hold it, and it takes more hours from people outside to win."
    );
}

#[test]
fn the_news_says_how_an_uprising_ended() {
    assert_eq!(
        news(8, row(2, PrisonStanding::Settled, 8)).expect("news"),
        "The State has settled with the people held at North Prison, and 300 people went home."
    );
    assert_eq!(
        news(8, row(2, PrisonStanding::Retaken, 8)).expect("news"),
        "The State has taken North Prison back by force and killed 14 people."
    );
}

#[test]
fn the_news_tells_three_uprisings_and_counts_the_rest() {
    let mut rows = vec![
        row(1, PrisonStanding::Risen, 8),
        row(2, PrisonStanding::Risen, 8),
        row(3, PrisonStanding::Retaken, 8),
        row(4, PrisonStanding::Risen, 7),
        row(5, PrisonStanding::Settled, 8),
        row(6, PrisonStanding::Quiet, 0),
    ];
    for (row, rose) in rows.iter_mut().zip([900, 10, 20, 800, 700, 0]) {
        row.rose_with = rose;
    }
    let page = PrisonsPage {
        period: 8,
        prisons: rows,
    };
    let ours = OrganizerPrisonWork {
        prison: 2,
        to: OrganizerPrisonHours::Study,
    };
    let news = prisons::news(&page, Some(&notice(Some(ours)))).expect("news");
    let lines: Vec<_> = news.lines().collect();
    assert_eq!(lines.len(), 4, "{news}");
    assert!(lines[0].starts_with("The people held at North Prison have risen"));
    assert!(lines[1].contains("Wayne County Jail"));
    assert!(lines[2].contains("Prison 4 still hold it"));
    assert_eq!(
        lines[3],
        "Elsewhere, 1 settled, 1 taken back by force with 14 people killed."
    );
}

/// The admitted fixture at its live period 3, with a page and the view's order on its client.
fn fixture(page: Option<PrisonsPage>, work: Option<OrganizerPrisonWork>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    if page.is_some() {
        client.view.as_mut().expect("the view").prison_work = Some(notice(work));
    }
    client.prisons = page;
    app.update();
    app.update();
    app
}

fn two_places() -> PrisonsPage {
    PrisonsPage {
        period: 3,
        prisons: vec![
            row(1, PrisonStanding::Quiet, 0),
            row(2, PrisonStanding::Risen, 3),
        ],
    }
}

fn offered(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .any(|(button, node)| button.0 == PRISONS && node.display != Display::None)
}

fn reading(app: &App, view: Perspective, god_mode: GodMode) -> String {
    let world = app.world();
    prisons::reading(
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
        view,
        god_mode,
    )
}

#[test]
fn the_board_opens_the_reading_where_the_world_holds_a_prison() {
    let mut app = fixture(None, None);
    assert!(!offered(&mut app));
    let mut app = fixture(Some(two_places()), None);
    assert!(offered(&mut app));
    app.world_mut().write_message(PRISONS);
    app.update();
    app.update();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Prisons
    );
    let text = reading(&app, Perspective::PlayerKnowledge, GodMode::Off);
    assert!(text.starts_with(prisons::QUESTION), "{text}");
    for line in [
        "HELD IN PERIOD 3\n2,681 people in 2 places · 870 officers at work for 1,105 posts",
        "They go to their workplaces or to doors, not to a prison.",
        "North Prison · 1,200 held, 10.0 for each officer · 120 of 180 posts filled · 40 came, 30 \
         went home\n   Held by its people since period 3; 640 rose\n   Hours given by people outside · 1,300, \
         against 1,280 of force to end it\nWayne County Jail · 1,481 held",
        "153 taken in",
        "How many are organized inside is known only where our own members work.",
    ] {
        assert!(text.contains(line), "{line} is in:\n{text}");
    }
    assert!(!text.contains("Organized inside"), "{text}");
}

#[test]
fn the_organized_are_counted_where_our_members_work_and_in_the_full_view() {
    let mut page = two_places();
    page.prisons[0].family_hours = 14;
    let app = fixture(
        Some(page),
        Some(OrganizerPrisonWork {
            prison: 1,
            to: OrganizerPrisonHours::Families,
        }),
    );
    let known = reading(&app, Perspective::PlayerKnowledge, GodMode::Off);
    assert!(
        known.contains("They go to the families of the people held at Wayne County Jail until we change the order."),
        "{known}"
    );
    assert_eq!(known.matches("Organized inside").count(), 1, "{known}");
    assert!(
        known.contains("Organized inside · 640; they rise from 321; half, to hold it, is 600\n   Families organized with them · 25\n   Our members' hours there last period · 14"),
        "{known}"
    );
    let full = reading(&app, Perspective::FullObserver, GodMode::On);
    assert_eq!(full.matches("Organized inside").count(), 2, "{full}");
}

#[test]
fn the_rows_draft_an_order_for_each_place_and_call_the_members_back() {
    let send = |prison, to| OrganizerChoice::SendToPrison {
        work: Some(OrganizerPrisonWork { prison, to }),
    };
    let every = [
        send(1, OrganizerPrisonHours::Study),
        send(1, OrganizerPrisonHours::Families),
        send(2, OrganizerPrisonHours::Study),
        send(2, OrganizerPrisonHours::Families),
    ];
    let mut app = fixture(Some(two_places()), None);
    let shown = prisons::shown_acts(app.world_mut());
    assert_eq!(shown.len(), every.len());
    assert!(every.iter().all(|act| shown.contains(act)), "{shown:?}");
    let mut app = fixture(
        Some(two_places()),
        Some(OrganizerPrisonWork {
            prison: 1,
            to: OrganizerPrisonHours::Study,
        }),
    );
    let shown = prisons::shown_acts(app.world_mut());
    assert!(shown.contains(&OrganizerChoice::SendToPrison { work: None }));
    assert_eq!(shown.len(), every.len() + 1);
}
