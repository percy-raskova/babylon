//! A press on a name goes up, down or to a group, and the sheet follows the player's place.

use bevy::prelude::*;
use bevy::ui_widgets::Activate;

use babylon_persistence::national_household_allocation::HouseholdBudgetKey as Kind;

use super::{AllParts, DayOverlay, Goes, Homes, HoursBar, Level, BEGAN_UNPAID};
use crate::classes::day::tests as days;
use crate::classes::topology::tests as hours;
use crate::classes::wells::tests as wells;
use crate::classes::ClassesCommand;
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
