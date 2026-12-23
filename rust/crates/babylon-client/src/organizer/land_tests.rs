//! The land (ADR440): the year's news of the soil, the reading of every place, and the board that opens it.
use super::super::{tests, ActionButton, OrganizerAction};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::{land, OrganizerClient, OrganizerInspector};
use babylon_persistence::runtime_session::{LandPage, LandPlace};
use bevy::prelude::*;

const LAND: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Land);

/// A place at this much of its soil, in thousandths, that lost `lost` tons, `others` of them for food sent away.
fn place(code: u64, soil: u64, lost: u64, others: u64) -> LandPlace {
    LandPlace {
        code,
        acres: 1_300_000,
        soil_ppb: soil * 1_000_000,
        ceiling_ppb: 990_000_000,
        hours_factor_ppb: 1_362_000_000 - soil * 362_000,
        bearable_tons: 6_500_000,
        tons_lost: lost,
        tons_lost_for_others: others,
        made: 5_000,
    }
}

fn page(period: u64) -> LandPage {
    LandPage {
        period,
        places: vec![
            place(26, 980, 270_000, 0),
            place(35, 750, 2_300_000, 100_000),
            place(109, 900, 40_000_000, 10_000_000),
        ],
    }
}

#[test]
fn the_soil_is_news_once_a_year() {
    for period in [0, 1, 12, 14] {
        assert_eq!(land::news(&page(period)), None, "period {period}");
    }
    assert_eq!(
        land::news(&page(26)).expect("the year's news"),
        "THE LAND, AT THE YEAR'S END. This country's fields lost 2,570,000 tons of soil in the period, and \
         1,000,000 tons can come back in that time. The same food takes 4.9% more work than on the day we began.\n\
         The food it bought abroad cost other people 10 million tons of theirs.\n\
         The most worn is New Mexico, with 75.0% of its soil left."
    );
}

#[test]
fn every_code_the_game_opens_has_a_name() {
    for code in (1..=56).filter(|code| ![3, 7, 14, 43, 52].contains(code)) {
        assert_ne!(land::place_name(code), "An unnamed place", "{code}");
    }
    assert_eq!(land::place_name(26), "Michigan");
    assert_eq!(land::place_name(56), "Wyoming");
    assert_eq!(land::place_name(72), "Puerto Rico and the Virgin Islands");
    assert_eq!(land::place_name(103), "China");
    assert_eq!(land::place_name(113), "An unnamed place");
}

/// The admitted fixture at its live period 3, with `land` on its client.
fn fixture(land: Option<LandPage>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.world_mut().resource_mut::<OrganizerClient>().land = land;
    app.update();
    app.update();
    app
}

fn offered(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .any(|(button, node)| button.0 == LAND && node.display != Display::None)
}

#[test]
fn the_board_opens_the_reading_where_farms_stand_on_land() {
    let mut app = fixture(None);
    assert!(!offered(&mut app));
    let mut app = fixture(Some(page(3)));
    assert!(offered(&mut app));
    app.world_mut().write_message(LAND);
    app.update();
    app.update();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Land
    );
    let world = app.world();
    let text = land::reading(
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
    );
    assert!(text.starts_with(land::QUESTION), "{text}");
    for line in [
        "PERIOD 3\nThis country's fields lost",
        "THE MOST WORN HERE\nNew Mexico · 75.0% of its soil left, 99.0% at most if it rested · lost 2,300,000 tons · food takes 9.1% more work\nMichigan",
        "THE LAND ABROAD\nLatin America and the Caribbean · 90.0% of its soil left, 99.0% at most if it rested · lost 40 million tons, 25.0% of it to feed this country",
    ] {
        assert!(text.contains(line), "{line} is in:\n{text}");
    }
}
