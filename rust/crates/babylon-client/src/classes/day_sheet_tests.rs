//! A press on a name goes up, down or to a group, and the sheet follows the player's place.

use babylon_kernel::economic_location::ForeignCounterpart;
use bevy::input_focus::{FocusCause, InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use babylon_persistence::national_household_allocation::HouseholdBudgetKey as Kind;

use super::{
    AllParts, DayOverlay, Goes, Homes, HoursBar, Level, Names, Page, RowOf, Says, BEGAN_UNPAID,
};
use crate::classes::day::tests as days;
use crate::classes::topology::tests as hours;
use crate::classes::wells::tests as wells;
use crate::classes::ClassesCommand;
use crate::glance::named::support as names_there;
use crate::map::UsState;
use crate::navigation::{ClassesPlate, Perspective};
use crate::observer_ui::ObserverViewport;
use crate::selection::Selection;

/// The workspace in this view, with its plate turned to everybody's hours.
fn at_the_day(view: Perspective) -> App {
    let mut app = wells::turned_in(view);
    app.world_mut()
        .resource_mut::<Messages<ClassesCommand>>()
        .write(ClassesCommand::Show(ClassesPlate::Day));
    settle(&mut app);
    app
}

fn settle(app: &mut App) {
    for _ in 0..3 {
        app.update();
    }
}

fn press(app: &mut App, way: Goes) {
    let mut ways = app.world_mut().query::<(Entity, &Goes)>();
    let found = ways.iter(app.world()).find(|(_, goes)| **goes == way);
    let (entity, _) = found.expect("a name that goes there");
    app.world_mut().trigger(Activate { entity });
    settle(app);
}

fn ways(app: &mut App) -> Vec<Goes> {
    let mut ways = app.world_mut().query::<&Goes>();
    ways.iter(app.world()).copied().collect()
}

#[test]
fn the_sheet_goes_up_to_the_earth_and_down_to_a_county() {
    let mut app = at_the_day(Perspective::FullObserver);
    // The Earth, the country, the state and the county, and the county's three groups.
    assert_eq!(wells::count::<HoursBar>(&mut app), 7);
    press(&mut app, Goes::Level(Level::Earth));
    assert_eq!(wells::count::<HoursBar>(&mut app), 4);
    assert!(wells::texts(&mut app).contains(&"India".to_owned()));
    press(&mut app, Goes::Level(Level::Country));
    assert_eq!(wells::count::<HoursBar>(&mut app), 4);
    let illinois = UsState::of_county("17031").expect("Illinois");
    press(&mut app, Goes::Level(Level::State(illinois)));
    press(&mut app, Goes::To(hours::county("17031")));
    let selection = app.world().resource::<Selection>();
    assert!(
        selection.is_in(hours::county("17031")),
        "the player stands there now"
    );
    assert_eq!(*app.world().resource::<Level>(), Level::County);
    assert_eq!(
        wells::count::<HoursBar>(&mut app),
        4,
        "its groups are being read"
    );
}

#[test]
fn the_sheet_fills_the_place_that_the_window_leaves_the_plate() {
    let mut app = at_the_day(Perspective::PlayerKnowledge);
    let place = Rect::new(16.0, 132.0, 1350.0, 704.0);
    app.insert_resource(ObserverViewport(Some(place)));
    settle(&mut app);
    let world = app.world_mut();
    let mut sheets = world.query_filtered::<&Node, With<DayOverlay>>();
    let sheet = sheets.single(world).expect("one sheet");
    let corner = (sheet.left, sheet.top);
    assert_eq!(corner, (px(place.min.x), px(place.min.y)));
    let size = (sheet.width, sheet.height);
    assert_eq!(size, (px(place.width()), px(place.height())));
}

#[test]
fn another_county_opens_once_its_groups_are_read_and_the_homes_nobody_paid_stand_apart() {
    let mut app = at_the_day(Perspective::FullObserver);
    let over_them = |app: &mut App| {
        let texts = wells::texts(app);
        texts.iter().filter(|words| *words == BEGAN_UNPAID).count()
    };
    assert_eq!(over_them(&mut app), 0, "none of them lives here");
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(hours::county("26099")));
    settle(&mut app);
    assert_eq!(wells::count::<HoursBar>(&mut app), 4);
    let groups = vec![
        days::at_leisure(4, Kind::EarningLowerPaidHalf, 60),
        days::at_leisure(5, Kind::NoEarnerNonowner, 30),
        days::at_leisure(6, Kind::NoEarnerOwner, 10),
    ];
    app.world_mut().resource_mut::<Homes>().answer(Ok(groups));
    settle(&mut app);
    assert_eq!(wells::count::<HoursBar>(&mut app), 7);
    assert_eq!(over_them(&mut app), 1, "once over both kinds");
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(hours::county("17031")));
    settle(&mut app);
    assert_eq!(
        wells::count::<HoursBar>(&mut app),
        4,
        "no county shows another's groups"
    );
}

#[test]
fn standing_in_another_county_brings_the_sheet_back_to_it() {
    let mut app = at_the_day(Perspective::FullObserver);
    press(&mut app, Goes::Level(Level::Earth));
    app.insert_resource(AllParts(true));
    app.world_mut()
        .resource_mut::<Selection>()
        .stand_in(Some(hours::county("26099")));
    settle(&mut app);
    assert_eq!(*app.world().resource::<Level>(), Level::County);
    assert_eq!(*app.world().resource::<AllParts>(), AllParts(false));
}

fn select(app: &mut App, change: impl FnOnce(&mut Selection)) {
    change(&mut app.world_mut().resource_mut::<Selection>());
    settle(app);
}

fn level(app: &App) -> Level {
    *app.world().resource::<Level>()
}

#[test]
fn a_press_on_a_region_picks_it_and_a_region_picked_elsewhere_turns_the_sheet_to_the_earth() {
    let mut app = at_the_day(Perspective::FullObserver);
    let macomb = hours::county("26099");
    select(&mut app, |selection| selection.stand_in(Some(macomb)));
    press(&mut app, Goes::Level(Level::Earth));
    let mut names = app.world_mut().query::<&Names>();
    let india = Names::region(ForeignCounterpart::India);
    assert!(names.iter(app.world()).any(|name| *name == india));
    select(&mut app, |selection| {
        selection.pick_region(ForeignCounterpart::India);
    });
    assert_eq!(level(&app), Level::Earth, "the player looks at it still");
    assert_eq!(said(&mut app, Says::Name), "India");
    // Letting go of it stays on the Earth, and standing in a county looks at that one.
    select(&mut app, Selection::let_go);
    assert_eq!(level(&app), Level::Earth);
    select(&mut app, |selection| selection.stand_in(Some(macomb)));
    assert_eq!(level(&app), Level::County);
    select(&mut app, |selection| {
        selection.pick_region(ForeignCounterpart::China);
    });
    assert_eq!(level(&app), Level::Earth);
    assert_eq!(said(&mut app, Says::Name), "China");
}

/// The regions stand under the fold in a small window. A pick redraws the rows, and the player stays where they pressed.
#[test]
fn a_pick_leaves_the_player_at_the_row_they_pressed() {
    let mut app = at_the_day(Perspective::FullObserver);
    press(&mut app, Goes::Level(Level::Earth));
    let at = |app: &mut App| {
        let world = app.world_mut();
        let mut pages = world.query_filtered::<&ScrollPosition, With<Page>>();
        pages.single(world).expect("one page").y
    };
    let world = app.world_mut();
    let mut pages = world.query_filtered::<&mut ScrollPosition, With<Page>>();
    pages.single_mut(world).expect("one page").y = 120.0;
    select(&mut app, |selection| {
        selection.pick_region(ForeignCounterpart::India);
    });
    assert!((at(&mut app) - 120.0).abs() < 0.01, "{}", at(&mut app));
    press(&mut app, Goes::Level(Level::Country));
    assert!(at(&mut app).abs() < 0.01, "another place begins at its top");
}

/// The words of the row that speaks.
fn said(app: &mut App, line: Says) -> String {
    let mut lines = app.world_mut().query::<(&Says, &Text)>();
    let found = lines.iter(app.world()).find(|(says, _)| **says == line);
    let (_, words) = found.expect("the line");
    words.0.clone()
}

#[test]
fn one_row_speaks_at_a_time_and_the_one_under_the_pointer_comes_first() {
    let mut app = at_the_day(Perspective::FullObserver);
    press(&mut app, Goes::Level(Level::Earth));
    assert_eq!(said(&mut app, Says::Name), "Everybody on Earth");
    let texts = wells::texts(&mut app);
    let give = texts.iter().filter(|words| words.contains("They give "));
    assert_eq!(give.count(), 1, "the others have their bars alone");
    let row = |app: &mut App, at: usize| {
        let mut rows = app.world_mut().query::<(Entity, &RowOf)>();
        let found = rows.iter(app.world()).find(|(_, row)| row.0 == at);
        found.expect("a row").0
    };
    let second = row(&mut app, 1);
    app.world_mut().entity_mut(second).insert(Hovered(true));
    settle(&mut app);
    let name = said(&mut app, Says::Name);
    assert_ne!(name, "Everybody on Earth");
    assert!(said(&mut app, Says::Hours).contains("They give "));
    // The keys reach a name in a row, and the row speaks when no pointer is on another.
    app.world_mut().entity_mut(second).insert(Hovered(false));
    let third = row(&mut app, 2);
    let inside = app.world().entity(third).get::<Children>().expect("parts")[0];
    app.world_mut()
        .resource_mut::<InputFocus>()
        .set(inside, FocusCause::Navigated);
    app.insert_resource(InputFocusVisible(true));
    settle(&mut app);
    let reached = said(&mut app, Says::Name);
    assert!(reached != name && reached != "Everybody on Earth");
}

#[test]
fn the_own_view_shows_the_places_and_says_why_no_group_shows() {
    let mut app = at_the_day(Perspective::PlayerKnowledge);
    assert_eq!(wells::count::<HoursBar>(&mut app), 4);
    let texts = wells::texts(&mut app);
    assert!(
        texts
            .iter()
            .any(|words| words.starts_with("Nobody publishes")),
        "{texts:?}"
    );
}

/// The ways up and down, each followed by the names of the sheet that it opens.
#[test]
fn every_name_on_every_sheet_of_the_day_can_be_pressed() {
    for (view, groups) in [
        (Perspective::FullObserver, 3),
        (Perspective::PlayerKnowledge, 0),
    ] {
        let mut app = at_the_day(view);
        assert_eq!(names_there::press_each(&mut app).len(), groups);
        let there = [ForeignCounterpart::India, ForeignCounterpart::China].map(Names::region);
        let mut regions = 0;
        let mut gone: Vec<Goes> = Vec::new();
        while let Some(way) = ways(&mut app).into_iter().find(|way| !gone.contains(way)) {
            press(&mut app, way);
            let names = names_there::press_each(&mut app);
            regions += there.iter().filter(|region| names.contains(region)).count();
            gone.push(way);
        }
        assert_eq!((gone.len(), regions), (4, 2), "{gone:?}");
    }
}
