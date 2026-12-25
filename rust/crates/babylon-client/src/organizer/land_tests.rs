//! The land (ADR440): the year's news of the soil, the reading of every place, and the board that opens it.
use super::super::{tests, ActionButton, OrganizerAction};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::{land, OrganizerClient, OrganizerInspector};
use babylon_persistence::runtime_session::{LandPage, LandPlace};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerCommonLand, OrganizerMemberHours, OrganizerRefusal,
};
use bevy::prelude::*;

const LAND: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Land);

/// A place at this much of its soil, in thousandths, that lost `lost` tons, `others` of them for food sent away.
fn place(code: u64, soil: u64, lost: u64, others: u64) -> LandPlace {
    LandPlace {
        code,
        acres: 1_300_000,
        soil_ppb: soil * 1_000_000,
        hours_factor_ppb: 1_362_000_000 - soil * 362_000,
        formed_tons: 6_500_000,
        tons_lost: lost,
        tons_lost_for_others: others,
        made: 5_000,
        common_food: 0,
        wells_ppb: None,
        wells_loss_bps: 0,
        tons_kept: 0,
        acres_kept: 0,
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
         1,000,000 tons can form in that time. The same food takes 4.9% more work than on the day we began.\n\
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
        "THE MOST WORN HERE\nNew Mexico · 75.0% of its soil left · lost 2,300,000 tons · food takes 9.1% more work\nMichigan",
        "THE LAND ABROAD\nLatin America and the Caribbean · 90.0% of its soil left · lost 40 million tons, which takes 6 years to form, 25.0% of it to feed this country",
    ] {
        assert!(text.contains(line), "{line} is in:\n{text}");
    }
}

/// The states with a published stock of well water are listed, the emptiest first, and nothing is said of the rest but
/// that nobody publishes it (ADR511).
#[test]
fn the_board_lists_the_wells_that_somebody_measured() {
    let mut watered = page(3);
    for (code, left, needs) in [(6, 996, 2_512), (48, 993, 434)] {
        let mut place = place(code, 990, 1_000, 0);
        place.wells_ppb = Some(left * 1_000_000);
        place.wells_loss_bps = needs;
        watered.places.push(place);
    }
    let text = read(&fixture(Some(watered)));
    assert!(
        text.contains(
            "\nTHE WELLS\nTexas · 99.3% of its well water left · 4.3% of its harvest needs that water\nCalifornia · \
             99.6% of its well water left · 25.1% of its harvest needs that water\nEach is a whole state's average"
        ),
        "{text}"
    );
    assert!(!read(&fixture(Some(page(3)))).contains("THE WELLS"));
}

/// The fixture on its land board, with what the organization knows of its common land.
fn tended(common_land: OrganizerCommonLand, page: LandPage) -> App {
    let mut app = fixture(Some(page));
    app.world_mut()
        .resource_mut::<OrganizerClient>()
        .view
        .as_mut()
        .expect("the live view")
        .common_land = Some(common_land);
    app.world_mut().write_message(LAND);
    app.update();
    app.update();
    app
}

fn read(app: &App) -> String {
    land::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
}

/// The labels and acts that the board shows, in order.
fn shown(app: &App) -> Vec<(String, Option<OrganizerChoice>)> {
    land::controls(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .into_iter()
    .map(|control| (control.label, control.choice))
    .collect()
}

const fn send(to: OrganizerMemberHours) -> OrganizerChoice {
    OrganizerChoice::SendMembers { to }
}

#[test]
fn the_board_sends_members_to_common_land_and_brings_them_back() {
    let ready = OrganizerCommonLand {
        ordered: false,
        hours: 0,
        members: true,
    };
    let app = tended(ready, page(3));
    assert_eq!(
        shown(&app),
        [(
            "Send the members to tend common land · a standing order, no hours".to_owned(),
            Some(send(OrganizerMemberHours::CommonLand))
        )]
    );
    assert!(read(&app).contains("COMMON LAND\nOur members could tend common land."));

    let ordered = OrganizerCommonLand {
        ordered: true,
        hours: 1_240,
        ..ready
    };
    let mut harvest = page(3);
    harvest.places[0].common_food = 114;
    harvest.places[0].tons_kept = 75;
    harvest.places[0].acres_kept = 360;
    let app = tended(ordered, harvest);
    assert_eq!(
        shown(&app),
        [(
            "Bring the members back to their workplaces · a standing order, no hours".to_owned(),
            Some(send(OrganizerMemberHours::Workplaces))
        )]
    );
    let text = read(&app);
    for line in [
        "COMMON LAND\nOur members tend common land. That order stands until we bring them back.\nThey gave it 1,240 hours in the period.",
        "In the period their work kept 360 acres in Michigan from wearing and saved 75 tons of soil, where its fields lost 270,000 tons. It grew 114 units of food, which went first to neighbors who would have gone without.",
    ] {
        assert!(text.contains(line), "{line} is in:\n{text}");
    }
}

#[test]
fn an_organization_with_nobody_to_send_is_told_so_and_a_country_without_land_offers_nothing() {
    let app = tended(
        OrganizerCommonLand {
            ordered: false,
            hours: 0,
            members: false,
        },
        page(3),
    );
    let [(label, _)] = &shown(&app)[..] else {
        panic!("one control");
    };
    assert!(label.ends_with(&format!(
        "REFUSED: {}",
        super::super::presentation::refusal(OrganizerRefusal::NoMemberToName)
    )));
    assert!(read(&app).contains("We have nobody to send yet."));

    let bare = fixture(Some(page(3)));
    assert_eq!(shown(&bare), []);
    assert!(!read(&bare).contains("COMMON LAND"));
}
