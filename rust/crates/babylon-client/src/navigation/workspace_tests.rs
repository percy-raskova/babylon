//! The workspace and its rails: the `Show` row, what a re-entry forgets, and the change signal.

use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use bevy::state::state::StateTransition;

use super::intent::Navigate;
use super::place::Place;
use super::reducer::NavigationSet;
use super::snapshot::NavigationSnapshot as At;
use super::state::{
    CirculationRail, ClassesPlate, ClassesRail, Launch, MapRail, MarketPlate, MarketRail,
    OrganizerInspector, ProductionRail, TitleMenu, Workspace,
};
use super::support;
use super::view::Navigation;
use crate::observer::ObserverSession;

fn organizer_session() -> ObserverSession {
    let mut session = support::continuable_session();
    session.organizer_enabled = true;
    session
}

#[test]
fn show_moves_from_each_place_to_each_place_in_one_frame() {
    for from in support::places() {
        for to in support::places() {
            let mut app = support::navigation_app();
            support::put_at(&mut app, At::in_game_at(from));
            assert_eq!(
                support::navigate(&mut app, Navigate::Show(to)),
                At::in_game_at(to),
                "Show({to:?}) from {from:?}"
            );
            assert_eq!(support::refusals(&app), 0, "Show({to:?}) from {from:?}");
        }
    }
}

#[test]
fn show_under_the_pause_menu_keeps_the_menu() {
    let mut app = support::navigation_app();
    support::put_at(&mut app, At::pause_menu());
    assert_eq!(
        support::navigate(&mut app, Navigate::Show(Place::ORGANIZER)),
        At::pause_menu().at(Place::ORGANIZER)
    );
}

#[test]
fn show_is_refused_outside_a_game() {
    for from in [
        At::warning(),
        At::intro(),
        At::title_home(),
        At::launching(),
        At::title(TitleMenu::Comparison, Launch::Idle),
    ] {
        let mut app = support::navigation_app();
        support::put_at(&mut app, from);
        assert_eq!(
            support::navigate(&mut app, Navigate::Show(Place::PRODUCTION)),
            from
        );
        assert_eq!(support::refusals(&app), 1, "at {from:?}");
    }
}

#[test]
fn a_place_holds_one_rail_and_the_position_answers_only_for_its_workspace() {
    let map = At::in_game_at(Place::Map(MapRail::History));
    assert_eq!(map.workspace(), Some(Workspace::Map));
    assert_eq!(map.map_rail(), Some(MapRail::History));
    assert_eq!(map.production_rail(), None);
    assert_eq!(map.organizer_inspector(), None);
    let production = At::in_game_at(Place::Production(ProductionRail::Readings));
    assert_eq!(production.workspace(), Some(Workspace::Production));
    assert_eq!(production.map_rail(), None);
    assert_eq!(production.production_rail(), Some(ProductionRail::Readings));
    let organizer = At::in_game_at(Place::Organizer(OrganizerInspector::Notes));
    assert_eq!(
        organizer.organizer_inspector(),
        Some(OrganizerInspector::Notes)
    );
    assert_eq!(At::title_home().place(), None);
    assert_eq!(At::title_home().workspace(), None);
}

#[test]
fn the_classes_workspace_is_a_place_with_a_rail_that_holds_only_history() {
    assert_eq!(Place::CLASSES, Place::Classes(ClassesRail::Closed));
    assert_eq!(Place::CLASSES.workspace(), Workspace::Classes);
    assert_eq!(Place::entering(Workspace::Classes), Place::CLASSES);
    let classes = At::in_game_at(Place::Classes(ClassesRail::History));
    assert_eq!(classes.workspace(), Some(Workspace::Classes));
    assert_eq!(classes.classes_rail(), Some(ClassesRail::History));
    assert_eq!(classes.map_rail(), None);
    assert_eq!(classes.production_rail(), None);
    assert_eq!(classes.organizer_inspector(), None);
    assert_eq!(At::in_game().classes_rail(), None);
    // The dossier and the readings belong to other workspaces.
    assert!(!Place::CLASSES.shows_dossier());
    assert!(!Place::CLASSES.shows_readings());
    // An organizer campaign and an observer campaign both open elsewhere.
    assert_ne!(Workspace::opening(true), Workspace::Classes);
    assert_ne!(Workspace::opening(false), Workspace::Classes);
}

#[test]
fn the_circulation_is_a_place_with_a_rail_that_holds_only_history() {
    assert_eq!(Place::entering(Workspace::Circulation), Place::CIRCULATION);
    let circulation = At::in_game_at(Place::Circulation(CirculationRail::History));
    assert_eq!(circulation.workspace(), Some(Workspace::Circulation));
    assert_eq!(circulation.classes_rail(), None);
    assert_eq!(circulation.map_rail(), None);
    assert!(!Place::CIRCULATION.shows_dossier() && !Place::CIRCULATION.shows_readings());
}

#[test]
fn the_market_is_a_place_with_a_rail_that_holds_only_history() {
    assert_eq!(Place::entering(Workspace::Market), Place::MARKET);
    let market = At::in_game_at(Place::Market(MarketRail::History));
    assert_eq!(market.workspace(), Some(Workspace::Market));
    assert_eq!(market.circulation_rail(), None);
    assert_eq!(market.map_rail(), None);
    assert!(!Place::MARKET.shows_dossier() && !Place::MARKET.shows_readings());
}

#[test]
fn a_place_shows_one_rail_and_history_belongs_to_each_workspace() {
    for place in support::places() {
        let shown = [
            place.shows_history(),
            place.shows_dossier(),
            place.shows_readings(),
        ];
        assert!(
            shown.iter().filter(|shows| **shows).count() <= 1,
            "{place:?} shows one rail"
        );
        let history = place.with_history();
        assert!(history.shows_history(), "{place:?}");
        assert_eq!(history.workspace(), place.workspace(), "{place:?}");
        assert_eq!(
            history.without_history(),
            Place::entering(place.workspace()),
            "closing History at {place:?} closes the rail"
        );
        // Closing a rail that does not show keeps the place.
        if !place.shows_history() {
            assert_eq!(place.without_history(), place);
        }
        if !place.shows_dossier() {
            assert_eq!(place.without_dossier(), place);
        }
        if !place.shows_readings() {
            assert_eq!(place.without_readings(), place);
        }
    }
    assert_eq!(Place::Map(MapRail::Dossier).without_dossier(), Place::MAP);
    assert_eq!(
        Place::Production(ProductionRail::Readings).without_readings(),
        Place::PRODUCTION
    );
}

#[test]
fn a_rail_is_forgotten_when_its_workspace_is_left() {
    for (open, elsewhere, closed) in [
        (Place::Map(MapRail::History), Place::PRODUCTION, Place::MAP),
        (
            Place::Production(ProductionRail::Readings),
            Place::MAP,
            Place::PRODUCTION,
        ),
        (
            Place::Organizer(OrganizerInspector::Review),
            Place::MAP,
            Place::ORGANIZER,
        ),
    ] {
        let mut app = support::navigation_app();
        support::put_at(&mut app, At::in_game_at(open));
        support::navigate(&mut app, Navigate::Show(elsewhere));
        assert_eq!(
            support::navigate(&mut app, Navigate::Show(closed)),
            At::in_game_at(closed)
        );
        // Entering by the workspace alone, as a move with no rail does, gives the default too.
        support::put_at(&mut app, At::in_game_at(open));
        support::put_at(&mut app, At::in_game_at(elsewhere));
        let world = app.world_mut();
        world
            .resource_mut::<NextState<Workspace>>()
            .set(closed.workspace());
        world.run_schedule(StateTransition);
        assert_eq!(support::position(&app), At::in_game_at(closed));
    }
}

#[test]
fn the_plate_turns_over_and_back_and_is_forgotten_when_its_workspace_is_left() {
    let plate = |app: &App| {
        app.world()
            .get_resource::<State<ClassesPlate>>()
            .map(|plate| *plate.get())
    };
    let mut app = support::navigation_app();
    support::put_at(&mut app, At::in_game());
    assert_eq!(plate(&app), None, "no other workspace has the plate");
    let classes = At::in_game_at(Place::Classes(ClassesRail::History));
    support::put_at(&mut app, classes);
    assert_eq!(
        plate(&app),
        Some(ClassesPlate::Standing),
        "the workspace opens on the topology"
    );
    for side in [
        ClassesPlate::Day,
        ClassesPlate::Ties,
        ClassesPlate::Economy,
        ClassesPlate::Standing,
        ClassesPlate::Day,
    ] {
        assert_eq!(
            support::navigate(&mut app, Navigate::TurnPlate),
            classes,
            "turning the plate keeps the place and its rail"
        );
        assert_eq!(plate(&app), Some(side));
    }
    assert_eq!(support::refusals(&app), 0);
    support::navigate(&mut app, Navigate::Show(Place::MAP));
    support::navigate(&mut app, Navigate::Show(Place::CLASSES));
    assert_eq!(plate(&app), Some(ClassesPlate::Standing));
    assert_eq!(
        support::navigate(&mut app, Navigate::ShowPlate(ClassesPlate::Ties)),
        At::in_game_at(Place::CLASSES)
    );
    assert_eq!(plate(&app), Some(ClassesPlate::Ties));
    support::navigate(&mut app, Navigate::Show(Place::MAP));
    assert_eq!(
        support::navigate(&mut app, Navigate::ShowPlate(ClassesPlate::Ties)),
        At::in_game_at(Place::CLASSES)
    );
    assert_eq!(
        plate(&app),
        Some(ClassesPlate::Ties),
        "the map opens a county's ties at once"
    );
}

#[test]
fn a_company_is_opened_from_any_place_and_the_markets_page_forgets_it_when_it_is_left() {
    let page = |app: &App| {
        app.world()
            .get_resource::<State<MarketPlate>>()
            .map(|plate| *plate.get())
    };
    let mut app = support::navigation_app();
    support::put_at(&mut app, At::in_game());
    assert_eq!(page(&app), None, "no other workspace has the page");
    let market = At::in_game_at(Place::MARKET);
    assert_eq!(support::navigate(&mut app, Navigate::ShowCompany), market);
    assert_eq!(page(&app), Some(MarketPlate::Company));
    assert_eq!(
        support::navigate(&mut app, Navigate::ShowEveryCompany),
        market
    );
    assert_eq!(page(&app), Some(MarketPlate::Everybody));
    let dated = At::in_game_at(Place::Market(MarketRail::History));
    support::put_at(&mut app, dated);
    assert_eq!(
        support::navigate(&mut app, Navigate::ShowCompany),
        dated,
        "turning the page keeps the rail"
    );
    support::navigate(&mut app, Navigate::Show(Place::MAP));
    support::navigate(&mut app, Navigate::Show(Place::MARKET));
    assert_eq!(page(&app), Some(MarketPlate::Everybody));
}

#[test]
fn a_visit_to_the_title_forgets_the_workspace_and_its_rail() {
    let mut app = support::navigation_app();
    app.insert_resource(support::continuable_session());
    support::put_at(
        &mut app,
        At::pause_menu().at(Place::Production(ProductionRail::History)),
    );
    assert_eq!(
        support::navigate(&mut app, Navigate::MainMenu),
        At::title_home()
    );
    assert_eq!(
        support::navigate(&mut app, Navigate::ContinueGame),
        At::in_game()
    );
}

#[test]
fn entering_the_game_opens_the_workspace_of_the_campaign() {
    let rows = [
        (At::launching(), Navigate::LaunchReady),
        (At::title_home(), Navigate::ContinueGame),
        (
            At::title(TitleMenu::Comparison, Launch::Idle),
            Navigate::ComparisonInvalidated,
        ),
    ];
    for (from, intent) in rows {
        let mut observer = support::navigation_app();
        observer.insert_resource(support::continuable_session());
        support::put_at(&mut observer, from);
        assert_eq!(
            support::navigate(&mut observer, intent),
            At::in_game(),
            "{intent:?} in an observer campaign"
        );

        let mut organizer = support::navigation_app();
        organizer.insert_resource(organizer_session());
        support::put_at(&mut organizer, from);
        assert_eq!(
            support::navigate(&mut organizer, intent),
            At::in_game_at(Place::ORGANIZER),
            "{intent:?} in an organizer campaign"
        );
    }
}

#[test]
fn the_view_and_the_snapshot_agree_at_each_place() {
    for place in support::places() {
        let mut app = support::navigation_app();
        support::put_at(&mut app, At::in_game_at(place));
        let seen = app
            .world_mut()
            .run_system_once(|at: Navigation| {
                (
                    at.place(),
                    at.workspace(),
                    at.map_rail(),
                    at.production_rail(),
                    at.organizer_inspector(),
                    at.classes_rail(),
                    at.snapshot(),
                )
            })
            .expect("the view reads the tree");
        let expected = At::in_game_at(place);
        assert_eq!(
            seen,
            (
                Some(place),
                expected.workspace(),
                expected.map_rail(),
                expected.production_rail(),
                expected.organizer_inspector(),
                expected.classes_rail(),
                expected,
            )
        );
    }
}

#[derive(Resource, Default)]
struct Seen(Vec<bool>);

fn record(at: Navigation, mut seen: ResMut<Seen>) {
    seen.0.push(at.is_changed());
}

#[test]
fn the_change_signal_follows_a_move_of_the_workspace_and_of_each_rail() {
    let moves = [
        (Place::MAP, Place::PRODUCTION),
        (Place::MAP, Place::Map(MapRail::Dossier)),
        (
            Place::PRODUCTION,
            Place::Production(ProductionRail::Readings),
        ),
        (
            Place::ORGANIZER,
            Place::Organizer(OrganizerInspector::Hearing),
        ),
    ];
    for (from, to) in moves {
        let mut app = support::navigation_app();
        app.init_resource::<Seen>()
            .add_systems(Update, record.after(NavigationSet::AfterInstall));
        support::put_at(&mut app, At::in_game_at(from));
        app.update();
        app.update();
        app.world_mut().resource_mut::<Seen>().0.clear();
        support::navigate(&mut app, Navigate::Show(to));
        // The same place again moves nothing.
        support::navigate(&mut app, Navigate::Show(to));
        app.update();
        assert_eq!(
            app.world().resource::<Seen>().0,
            vec![true, false, false],
            "{from:?} to {to:?}"
        );
    }
}

#[test]
fn a_refused_show_raises_no_change_signal() {
    let mut app = support::navigation_app();
    app.init_resource::<Seen>()
        .add_systems(Update, record.after(NavigationSet::AfterInstall));
    support::put_at(&mut app, At::title_home());
    app.update();
    app.world_mut().resource_mut::<Seen>().0.clear();
    support::navigate(&mut app, Navigate::Show(Place::MAP));
    assert_eq!(app.world().resource::<Seen>().0, vec![false]);
    assert_eq!(support::refusals(&app), 1);
}

#[test]
fn show_opens_the_meeting_as_a_reading_and_closes_it() {
    let meeting = Place::Organizer(OrganizerInspector::Meeting);
    let mut app = support::navigation_app();
    support::put_at(&mut app, At::in_game_at(Place::ORGANIZER));
    let opened = support::navigate(&mut app, Navigate::Show(meeting));
    assert_eq!(opened, At::in_game_at(meeting));
    assert_eq!(opened.inspector(), OrganizerInspector::Meeting);
    assert!(
        opened.inspector().is_reading(),
        "the meeting is a reading over the board, as the hearing is"
    );
    assert!(!opened.shows_history());
    assert_eq!(
        support::navigate(&mut app, Navigate::Show(Place::ORGANIZER)),
        At::in_game_at(Place::ORGANIZER)
    );
    assert_eq!(support::refusals(&app), 0);

    // Outside a game the workspace does not exist, so the table refuses the move.
    let mut app = support::navigation_app();
    support::put_at(&mut app, At::title_home());
    assert_eq!(
        support::navigate(&mut app, Navigate::Show(meeting)),
        At::title_home()
    );
    assert_eq!(support::refusals(&app), 1);
}

#[test]
fn show_opens_the_strike_fund_the_detention_notice_and_the_trees_as_readings_and_closes_them() {
    for reading in [
        OrganizerInspector::StrikeFund,
        OrganizerInspector::StrikeOver,
        OrganizerInspector::CountyVote,
        OrganizerInspector::Detention,
        OrganizerInspector::Doctrine,
    ] {
        let place = Place::Organizer(reading);
        let mut app = support::navigation_app();
        support::put_at(&mut app, At::in_game_at(Place::ORGANIZER));
        let opened = support::navigate(&mut app, Navigate::Show(place));
        assert_eq!(opened, At::in_game_at(place));
        assert!(
            opened.inspector().is_reading(),
            "{reading:?} is a reading over the board"
        );
        assert!(!opened.shows_history());
        assert_eq!(
            support::navigate(&mut app, Navigate::Show(Place::ORGANIZER)),
            At::in_game_at(Place::ORGANIZER)
        );
        assert_eq!(support::refusals(&app), 0);
    }
}

#[test]
fn show_opens_the_closing_report_as_a_reading_and_closes_it() {
    let report = Place::Organizer(OrganizerInspector::ClosingReport);
    let mut app = support::navigation_app();
    support::put_at(&mut app, At::in_game_at(Place::ORGANIZER));
    let opened = support::navigate(&mut app, Navigate::Show(report));
    assert_eq!(opened, At::in_game_at(report));
    assert!(
        opened.inspector().is_reading(),
        "the closing report is a reading over the board"
    );
    assert!(!opened.shows_history());
    assert_eq!(
        support::navigate(&mut app, Navigate::Show(Place::ORGANIZER)),
        At::in_game_at(Place::ORGANIZER)
    );
    assert_eq!(support::refusals(&app), 0);

    // Outside a game the workspace does not exist, so the table refuses the move.
    let mut app = support::navigation_app();
    support::put_at(&mut app, At::title_home());
    assert_eq!(
        support::navigate(&mut app, Navigate::Show(report)),
        At::title_home()
    );
    assert_eq!(support::refusals(&app), 1);
}
