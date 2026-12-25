//! The jails and prisons (ADR450 to ADR452): the news of an uprising, what the reading shows and withholds, and the
//! orders its rows draft.
use super::super::{tests, ActionButton, OrganizerAction};
use crate::navigation::{support, GodMode, Perspective};
use crate::observer::ObserverSession;
use crate::organizer::{off_the_books, presentation, prisons, OrganizerClient, OrganizerInspector};
use babylon_persistence::runtime_session::{
    PrisonOrganizing, PrisonRow, PrisonStanding, PrisonsPage,
};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerCommonLand, OrganizerMemberHours, OrganizerPrisonHours,
    OrganizerPrisonNotice, OrganizerPrisonWork, OrganizerRefusal, StreetPolicing,
};
use bevy::prelude::*;

const PRISONS: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Prisons);
const ROLL: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::PrisonRoll);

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
        taken_street: if jail { 74 } else { 0 },
        in_prison: if jail { 4_079 } else { 0 },
        home: if jail { 155 } else { 0 },
        policing: None,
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
    prisons::news(&page, Some(&notice(None))).pop()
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
    let lines = prisons::news(&page, Some(&notice(Some(ours))));
    assert_eq!(lines.len(), 4, "{lines:?}");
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

fn offered(app: &mut App, action: OrganizerAction) -> bool {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .any(|(button, node)| button.0 == action && node.display != Display::None)
}

fn open(app: &mut App, action: OrganizerAction) {
    app.world_mut().write_message(action);
    app.update();
    app.update();
}

fn reading(app: &App) -> String {
    let world = app.world();
    prisons::reading(
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
    )
}

fn roll(app: &App, view: Perspective, god_mode: GodMode) -> String {
    let world = app.world();
    prisons::roll(
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
        view,
        god_mode,
    )
}

fn work(prison: u16, to: OrganizerPrisonHours) -> OrganizerPrisonWork {
    OrganizerPrisonWork { prison, to }
}

#[test]
fn the_board_opens_the_reading_and_the_reading_opens_the_list_of_every_place() {
    let mut app = fixture(None, None);
    assert!(!offered(&mut app, PRISONS));
    let mut app = fixture(Some(two_places()), None);
    assert!(offered(&mut app, PRISONS));
    assert!(!offered(&mut app, ROLL));
    open(&mut app, PRISONS);
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Prisons
    );
    assert!(offered(&mut app, ROLL));
    open(&mut app, ROLL);
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::PrisonRoll
    );
}

#[test]
fn the_board_leads_with_one_sentence() {
    let lead = |app: &mut App| {
        let (words, _) = prisons::shown(app.world_mut(), false);
        assert_eq!(words[0], prisons::QUESTION);
        words[1].clone()
    };
    let mut app = fixture(Some(two_places()), None);
    assert_eq!(
        lead(&mut app),
        "The people held at North Prison have risen and hold it."
    );
    assert_eq!(
        reading(&app),
        "2,681 people are held in 2 places. 870 officers are at work, for 1,105 posts."
    );
    let mut quiet = two_places();
    quiet.prisons[1].standing = PrisonStanding::Quiet;
    let mut app = fixture(Some(quiet.clone()), None);
    assert_eq!(
        lead(&mut app),
        "No jail or prison is held by its people, and none of our members works with them."
    );
    let mut app = fixture(Some(quiet), Some(work(1, OrganizerPrisonHours::Families)));
    assert_eq!(
        lead(&mut app),
        "Our members work with the families of the people held at Wayne County Jail."
    );
}

#[test]
fn a_place_says_how_it_stands_and_withholds_what_only_members_there_would_know() {
    let mut app = fixture(Some(two_places()), None);
    support::view(&mut app, Perspective::PlayerKnowledge);
    app.update();
    let (words, _) = prisons::shown(app.world_mut(), true);
    for line in [
        "Held by its people since period 3. People outside gave 1,300 hours, and it takes more than 1,280 to win.",
        "1,200 held, 10.0 for each officer.",
        "120 of 180 officers' posts are filled.",
        "40 came in and 30 went home.",
        "1,481 held, 1.9 for each officer.",
        "750 of 925 officers' posts are filled.",
        "153 came in and 30 went home.",
    ] {
        assert!(words.iter().any(|words| words == line), "{line} is in {words:?}");
    }
    assert!(
        !words.iter().any(|words| words.contains("organized")),
        "{words:?}"
    );

    let mut page = two_places();
    page.prisons[0].family_hours = 14;
    let mut app = fixture(Some(page), Some(work(1, OrganizerPrisonHours::Families)));
    support::view(&mut app, Perspective::PlayerKnowledge);
    app.update();
    let (words, _) = prisons::shown(app.world_mut(), true);
    let known: Vec<_> = words
        .iter()
        .skip_while(|words| !words.contains("are organized"))
        .take(4)
        .collect();
    assert_eq!(
        known,
        [
            "640 are organized. They can rise from 321 and hold it from 600.",
            "The prisoners lead, by 33 in 100.",
            "25 families stand with them.",
            "Our members work with their families. They gave 14 hours last period.",
        ]
    );
    let told = words.iter().filter(|words| words.contains("are organized"));
    assert_eq!(told.count(), 1, "{words:?}");
}

#[test]
fn prisoners_against_guards_is_measured_over_every_place_in_the_full_view_alone() {
    let mut page = two_places();
    page.prisons[0].organizing.members = 100;
    let app = fixture(Some(page), None);
    // The jail: 320 against 100. The risen prison: 599 against 640.
    let full = roll(&app, Perspective::FullObserver, GodMode::On);
    assert!(
        full.ends_with(
            "Prisoners against guards, over every place: The guards lead, by 10 in 100. The gap is 15 in 100."
        ),
        "{full}"
    );
    for (view, god_mode) in [
        (Perspective::PlayerKnowledge, GodMode::On),
        (Perspective::FullObserver, GodMode::Off),
    ] {
        assert!(!roll(&app, view, god_mode).contains("guards"));
    }
}

#[test]
fn the_first_page_lists_our_place_then_the_uprisings_then_the_most_crowded() {
    let mut rows: Vec<_> = (1..=8)
        .map(|prison| row(prison, PrisonStanding::Quiet, 0))
        .collect();
    rows[4].standing = PrisonStanding::Risen;
    rows[6].officers = 60;
    let page = PrisonsPage {
        period: 3,
        prisons: rows,
    };
    let mut app = fixture(Some(page), Some(work(1, OrganizerPrisonHours::Study)));
    let (words, acts) = prisons::shown(app.world_mut(), false);
    let places: Vec<_> = words
        .iter()
        .filter(|words| {
            words.starts_with("Prison ") || words.ends_with("Prison") || words.ends_with("Jail")
        })
        .map(String::as_str)
        .collect();
    assert_eq!(
        places,
        ["Wayne County Jail", "Prison 5", "Prison 7", "North Prison"]
    );
    assert_eq!(acts.len(), 8);
    assert_eq!(prisons::shown(app.world_mut(), true).1.len(), 16);
}

#[test]
fn the_rows_draft_an_order_for_each_place_and_call_the_members_back() {
    let send = |prison, to| OrganizerChoice::SendToPrison {
        work: Some(work(prison, to)),
    };
    let every = [
        send(1, OrganizerPrisonHours::Study),
        send(1, OrganizerPrisonHours::Families),
        send(2, OrganizerPrisonHours::Study),
        send(2, OrganizerPrisonHours::Families),
    ];
    let mut app = fixture(Some(two_places()), None);
    for page in [false, true] {
        let (_, shown) = prisons::shown(app.world_mut(), page);
        assert_eq!(shown.len(), every.len());
        assert!(every.iter().all(|act| shown.contains(act)), "{shown:?}");
    }
    let mut app = fixture(
        Some(two_places()),
        Some(work(1, OrganizerPrisonHours::Study)),
    );
    let (_, shown) = prisons::shown(app.world_mut(), false);
    assert_eq!(
        shown[..2],
        [
            send(1, OrganizerPrisonHours::Families),
            OrganizerChoice::SendToPrison { work: None }
        ],
        "the order that stands is not offered again"
    );
    assert_eq!(shown.len(), every.len());
}

#[test]
fn the_review_of_an_order_names_the_order_it_ends() {
    let app = fixture(
        Some(two_places()),
        Some(work(1, OrganizerPrisonHours::Study)),
    );
    let client = app.world().resource::<OrganizerClient>();
    let mut view = client.view.clone().expect("the view");
    let to = |to| OrganizerChoice::SendMembers { to };
    let prison = |prison, to| OrganizerChoice::SendToPrison {
        work: Some(work(prison, to)),
    };
    let place = prisons::name(view.prison_work.as_ref(), 1);
    let ends = format!("\nThis order ends their work with the people held at {place}\n");
    for choice in [
        to(OrganizerMemberHours::CommonLand),
        to(OrganizerMemberHours::Doors),
        prison(1, OrganizerPrisonHours::Families),
        prison(2, OrganizerPrisonHours::Study),
    ] {
        let review = presentation::approach(&view, choice);
        assert!(review.contains(&ends), "{review}");
    }

    view.prison_work.as_mut().expect("the notice").work = None;
    let order = prison(2, OrganizerPrisonHours::Study);
    let says_nothing = presentation::approach(&view, order);
    assert!(!says_nothing.contains("ends"), "{says_nothing}");
    view.common_land = Some(OrganizerCommonLand {
        ordered: true,
        hours: 0,
        members: true,
    });
    let review = presentation::approach(&view, order);
    let ends = "\nThis order ends their work on common land\n";
    assert!(review.contains(ends), "{review}");
}

#[test]
fn a_place_says_why_no_order_can_be_given() {
    let mut app = fixture(Some(two_places()), None);
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    let notice = client
        .view
        .as_mut()
        .and_then(|view| view.prison_work.as_mut());
    notice.expect("the notice").has_members_to_send = false;
    app.update();
    app.update();
    let (words, acts) = prisons::shown(app.world_mut(), false);
    assert_eq!(acts, []);
    let why = presentation::refusal(OrganizerRefusal::NoMemberToName);
    assert_eq!(words.iter().filter(|words| *words == why).count(), 2);
}

/// The page on living off the books says whom the jail took and by which policy (ADR491, ADR492).
#[test]
fn the_street_page_says_whom_the_jail_took_and_by_which_policy() {
    let mut jail = row(1, PrisonStanding::Quiet, 0);
    let text = off_the_books::arrests(&jail);
    for words in [
        "TAKEN TO JAIL · 153",
        "For selling or stealing · 74",
        "The county's board can change it.",
    ] {
        assert!(text.contains(words), "{words}: {text}");
    }
    jail.policing = Some(StreetPolicing::NoJail);
    assert!(off_the_books::arrests(&jail).contains("no jail for selling or stealing"));
}
