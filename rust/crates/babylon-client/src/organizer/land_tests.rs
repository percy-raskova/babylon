//! The land (ADR440): the year's news of the soil, the reading of every place, and the board that opens it.
use super::super::{tests, ActionButton, OrganizerAction};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::{land, land_cards, OrganizerClient, OrganizerInspector};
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
        "THE LAND, AT THE YEAR'S END. This country's fields lost 2.6 million tons of soil in the period, and \
         1 million tons can form in that time. The same food takes 4.9% more work than on the day we began.\n\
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
    shows(app, LAND)
}

fn shows(app: &mut App, action: OrganizerAction) -> bool {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .any(|(button, node)| button.0 == action && node.display != Display::None)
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
    for action in [
        OrganizerAction::ArchiveWorkplace,
        OrganizerAction::ArchiveOrganization,
        OrganizerAction::OpenOrganizationWiki,
    ] {
        assert!(!shows(&mut app, action), "{action:?} stands under a board");
    }
    let (words, orders) = told(&app);
    assert_eq!(orders, []);
    assert!(
        words[0].starts_with("This country's fields lost "),
        "{words:#?}"
    );
    assert_eq!(
        words[1..],
        [
            "This country: The same food takes 4.9% more work than on the day we began. The food it bought abroad cost other people 10 million tons of their soil.",
            "Michigan, where we are: 98.0% of its soil is left. Its fields lost 270,000 tons in the period. The same food takes 0.7% more work.",
            "New Mexico: 75.0% of its soil is left. Its fields lost 2.3 million tons in the period. The same food takes 9.1% more work.",
            "Latin America and the Caribbean: 90.0% of its soil is left. Its fields lost 40 million tons in the period. That takes 6 years to form. 25.0% of that was lost to feed this country. The same food takes 3.6% more work.",
        ]
    );
    let text = land::reading(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    );
    assert_eq!(text, "", "the cards hold all that the reading said");
}

#[test]
fn land_that_has_not_worn_is_not_called_the_most_worn() {
    let mut whole = page(3);
    for place in &mut whole.places {
        place.soil_ppb = 1_000_000_000;
        place.hours_factor_ppb = 1_000_000_000;
        place.tons_lost = 0;
        place.tons_lost_for_others = 0;
    }
    let (words, _) = told(&fixture(Some(whole)));
    assert_eq!(
        words,
        [
            "This country's fields lost no soil in the period.",
            "This country: The same food takes the work it took on the day we began. The food it bought abroad cost other people none of their soil.",
            "Michigan, where we are: All of its soil is left. Its fields lost no soil in the period.",
        ]
    );
}

fn told(app: &App) -> (Vec<String>, Vec<OrganizerChoice>) {
    land_cards::told(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("a board of land")
}

/// The states whose wells have fallen each get a card, the emptiest first. Wells that are full get none, and nor does a
/// state whose stock nobody publishes (ADR511).
#[test]
fn the_board_lays_the_wells_that_have_fallen_the_emptiest_first() {
    let mut watered = page(3);
    for (code, left, needs) in [
        (6, 996_000_000, 2_512),
        (48, 993_000_000, 434),
        (46, 1_000_000_000, 47),
        (56, 999_990_000, 78),
    ] {
        let mut place = place(code, 1_000, 0, 0);
        place.wells_ppb = Some(left);
        place.wells_loss_bps = needs;
        watered.places.push(place);
    }
    let (words, _) = told(&fixture(Some(watered)));
    let wells: Vec<_> = words
        .iter()
        .filter(|card| card.contains("well water"))
        .collect();
    assert_eq!(
        wells,
        [
            "Texas: 99.3% of its well water is left. 4.3% of its harvest needs that water.",
            "California: 99.6% of its well water is left. 25.1% of its harvest needs that water.",
            "Wyoming: Nearly all of its well water is left. 0.8% of its harvest needs that water.",
        ]
    );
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
    let (words, orders) = told(&tended(ready, page(3)));
    assert_eq!(orders, [send(OrganizerMemberHours::CommonLand)]);
    assert_eq!(
        words[1],
        "Common land: Our members could tend it. That saves soil and feeds neighbors who go without."
    );

    let ordered = OrganizerCommonLand {
        ordered: true,
        hours: 1_240,
        ..ready
    };
    let mut harvest = page(3);
    harvest.places[0].common_food = 114;
    harvest.places[0].tons_kept = 75;
    harvest.places[0].acres_kept = 360;
    let (words, orders) = told(&tended(ordered, harvest));
    assert_eq!(orders, [send(OrganizerMemberHours::Workplaces)]);
    assert_eq!(
        words[1],
        "Common land: Our members tend it until we bring them back. They gave it 1,240 hours. What they save and grow shows within two periods. They kept 360 acres in Michigan from wearing and saved 75 tons of soil. They grew 114 units of food, for neighbors who would have gone without."
    );
}

#[test]
fn an_organization_with_nobody_to_send_is_told_so_and_a_country_without_land_offers_nothing() {
    let (words, orders) = told(&tended(
        OrganizerCommonLand {
            ordered: false,
            hours: 0,
            members: false,
        },
        page(3),
    ));
    assert_eq!(orders, []);
    assert!(
        words[1].ends_with(super::super::presentation::refusal(
            OrganizerRefusal::NoMemberToName
        )),
        "{words:#?}"
    );

    let (words, orders) = told(&fixture(Some(page(3))));
    assert_eq!(orders, []);
    assert!(!words.iter().any(|card| card.starts_with("Common land")));
}

#[test]
fn soil_that_has_worn_a_little_is_not_called_whole() {
    let mut worn = page(3);
    worn.places[0].soil_ppb = 999_990_000;
    let (words, _) = told(&fixture(Some(worn)));
    assert!(
        words[2].starts_with("Michigan, where we are: Nearly all of its soil is left."),
        "{words:#?}"
    );
}

/// A region abroad that no longer sells us its food is said to lose nothing for us, and a trace is no nought.
#[test]
fn soil_that_no_one_lost_for_us_is_told_in_words() {
    let told_of = |others| {
        let mut left = page(3);
        let abroad = left
            .places
            .iter_mut()
            .find(|place| place.abroad())
            .expect("a place abroad");
        (abroad.tons_lost, abroad.tons_lost_for_others) = (40_000_000, others);
        told(&fixture(Some(left))).0.join("\n")
    };
    assert!(told_of(0).contains("None of that was lost to feed this country."));
    assert!(told_of(1_000).contains("Almost none of that was lost to feed this country."));
    assert!(told_of(10_000_000).contains("25.0% of that was lost to feed this country."));
}
