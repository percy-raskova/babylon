//! The world abroad (ADR392): the news of a region that breaks away, the reading of every region, and the board
//! that opens it.
use super::super::{tests, ActionButton, OrganizerAction};
use crate::navigation::support;
use crate::observer::ObserverSession;
use crate::organizer::abroad::Hold;
use crate::organizer::{abroad, OrganizerClient, OrganizerInspector};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_persistence::runtime_session::{
    AbroadPage, BreakCause, HomeMeasures, RegionAbroad, RegionHolder, RegionLoss, RegionStanding,
};
use bevy::prelude::*;

const ABROAD: OrganizerAction = OrganizerAction::Inspect(OrganizerInspector::Abroad);

const BEFORE: HomeMeasures = HomeMeasures {
    at_work: 160_000_000,
    needs_paid_micros: 212_100_000,
    went_without: 9_400_000,
    rent_micro_hours: 780_000_000_000_000,
};
const NOW: HomeMeasures = HomeMeasures {
    at_work: 151_250_000,
    needs_paid_micros: 260_550_000,
    went_without: 31_000_000,
    rent_micro_hours: 420_000_000_000_000,
};

fn region(region: ForeignCounterpart, tonnes: u64, loss: Option<(u64, u64)>) -> RegionAbroad {
    RegionAbroad {
        region: EconomicLocation::Foreign(region),
        shipped_grams: tonnes * 1_000_000,
        loss: loss.map(|(since, tonnes)| RegionLoss {
            since,
            open_grams: tonnes * 1_000_000,
            home: BEFORE,
            cause: None,
        }),
        standing: RegionStanding {
            holder: RegionHolder::RulersOnACut,
            hours_given: 1_000_000,
            hours_back: 530_000,
            needs_unmet_bps: 2_340,
            food_short_bps: 2_730,
            starved: 0,
            movement_hours: 40_000,
            aid_hours: 10_000,
            police_hours: 200_000,
        },
    }
}

/// The region held by its own owners.
fn owned(mut row: RegionAbroad) -> RegionAbroad {
    row.standing.holder = RegionHolder::OwnOwners;
    row
}

/// The region broken away by its own movement, or by what else tipped it.
fn broken(mut row: RegionAbroad, cause: BreakCause) -> RegionAbroad {
    row.standing.holder = RegionHolder::WorkingPeople;
    row.loss = row.loss.map(|loss| RegionLoss {
        cause: Some(cause),
        ..loss
    });
    row
}

fn page(period: u64, regions: Vec<RegionAbroad>) -> AbroadPage {
    AbroadPage {
        period,
        home: NOW,
        regions,
    }
}

#[test]
fn no_region_away_is_no_news() {
    let page = page(3, vec![region(ForeignCounterpart::Canada, 250_000, None)]);
    assert_eq!(abroad::news(&page), None);
}

#[test]
fn the_period_a_region_breaks_away_names_it_and_what_changed_at_home() {
    let page = page(
        14,
        vec![
            region(ForeignCounterpart::Canada, 250_000, None),
            region(ForeignCounterpart::Mexico, 115_000, Some((14, 230_000))),
            region(ForeignCounterpart::SubSaharanAfrica, 0, Some((14, 280_000))),
        ],
    );
    assert_eq!(
        abroad::news(&page).expect("news"),
        "MEXICO IS BREAKING AWAY and sends us less.\n\
         SUB-SAHARAN AFRICA HAS BROKEN AWAY and sends us nothing now. Since the first break, 8,750,000 fewer people \
         in this country have work."
    );
}

#[test]
fn the_news_says_why_a_region_broke_away() {
    for (cause, words) in [
        (
            BreakCause::Movement,
            "their movement outgrew the police its rulers pay for.",
        ),
        (
            BreakCause::RevolutionsAbroad,
            "with the help of people whom earlier revolutions sent.",
        ),
        (
            BreakCause::Instability,
            "its rulers' taxes no longer paid for enough police.",
        ),
    ] {
        let page = page(
            14,
            vec![broken(
                region(ForeignCounterpart::India, 0, Some((14, 280_000))),
                cause,
            )],
        );
        let news = abroad::news(&page).expect("news");
        assert!(
            news.starts_with(
                "INDIA HAS BROKEN AWAY and sends us nothing now. Its working people hold it now"
            ) && news.contains(words),
            "{news}"
        );
    }
}

#[test]
fn later_periods_say_in_a_sentence_who_is_away_and_how_work_has_gone() {
    let africa = region(ForeignCounterpart::SubSaharanAfrica, 0, Some((14, 280_000)));
    assert_eq!(
        abroad::news(&page(20, vec![africa])).expect("news"),
        "Sub-Saharan Africa broke away in period 14. Since the break, 8,750,000 fewer people in this country have work."
    );
    let asia = region(
        ForeignCounterpart::RemainingAsiaPacific,
        0,
        Some((17, 240_000)),
    );
    let mexico = region(ForeignCounterpart::Mexico, 230_000, None);
    let news = abroad::news(&page(20, vec![mexico, africa, asia])).expect("news");
    assert!(
        news.starts_with(
            "2 of the 3 regions that can break away have done it, the rest of Asia and the Pacific last. Since the first break,"
        ),
        "{news}"
    );
}

#[test]
fn no_loss_of_work_is_claimed_where_no_fewer_people_have_it() {
    let mut page = page(
        20,
        vec![region(ForeignCounterpart::India, 0, Some((14, 280_000)))],
    );
    page.home.at_work = BEFORE.at_work;
    assert_eq!(
        abroad::news(&page).as_deref(),
        Some("India broke away in period 14.")
    );
}

/// The admitted fixture at its live period 3, with `abroad` on its client.
fn fixture(abroad: Option<AbroadPage>) -> App {
    let (mut app, _) = tests::admitted_scene_fixture();
    app.world_mut().resource_mut::<OrganizerClient>().abroad = abroad;
    app.update();
    app.update();
    app
}

fn offered(app: &mut App) -> bool {
    let world = app.world_mut();
    world
        .query::<(&ActionButton, &Node)>()
        .iter(world)
        .any(|(button, node)| button.0 == ABROAD && node.display != Display::None)
}

#[test]
fn the_board_opens_the_reading_where_the_world_counts_the_regions() {
    let mut app = fixture(None);
    assert!(!offered(&mut app));
    let mut app = fixture(Some(page(
        3,
        vec![
            owned(region(ForeignCounterpart::Canada, 250_000, None)),
            region(ForeignCounterpart::Mexico, 230_000, None),
            region(ForeignCounterpart::India, 0, Some((3, 260_000))),
        ],
    )));
    assert!(offered(&mut app));
    app.world_mut().write_message(ABROAD);
    app.update();
    app.update();
    assert_eq!(
        support::position(&app).inspector(),
        OrganizerInspector::Abroad
    );
    let world = app.world();
    let (client, session) = (
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
    );
    let text = abroad::reading(client, session, None);
    for line in [
        "AT HOME, SINCE THE FIRST BROKE AWAY",
        "People at work in the counties · 151,250,000, from 160,000,000",
        "WHERE HOUSEHOLDS TURN",
    ] {
        assert!(text.contains(line), "{line} is in:\n{text}");
    }
    let shown = abroad::shown(client, session, None).expect("a live page");
    assert!(shown.lead.starts_with("India broke away in period 3."));
    let held = &shown.cards[0];
    assert_eq!(held.name, "Mexico");
    assert_eq!(held.hold, Hold::Held);
    assert_eq!(
        held.lines,
        [
            "It sent us 230,000 tonnes.",
            "47 of every 100 hours worked there go to others."
        ],
        "a movement's strength is told in the full view alone"
    );
    assert_eq!(shown.cards[1].hold, Hold::Shut, "no movement of its own");
    assert_eq!(
        shown.others,
        "Held by their own owners, so none of them breaks away: Canada."
    );
    for told in shown.cards.iter().flat_map(|card| &card.figures) {
        assert!(!told.contains("police"), "{told}");
    }
}

#[test]
fn needs_that_were_met_are_told_as_met() {
    let mut row = region(ForeignCounterpart::Mexico, 230_000, None);
    row.standing.needs_unmet_bps = 0;
    let met = abroad::card(&row, 3, false).figures;
    assert_eq!(met[2], "Its people got all the goods they needed.");
    row.standing.needs_unmet_bps = 40;
    let nearly = abroad::card(&row, 3, false).figures;
    assert_eq!(
        nearly[2],
        "Its people went without less than $1 of every $100 of goods they needed."
    );
}

#[test]
fn a_region_tells_who_died_of_hunger() {
    let mut row = region(ForeignCounterpart::India, 230_000, None);
    let mut told = |short, starved| {
        row.standing.food_short_bps = short;
        row.standing.starved = starved;
        abroad::card(&row, 3, false).figures.swap_remove(3)
    };
    for (short, starved, says) in [
        (0, 0, "There was food enough for everyone, and nobody died of hunger."),
        (
            5_000,
            0,
            "Its worst-off households had 50 of every 100 meals they needed. Nobody died of hunger: a body lasts for weeks on too little, and the poorest go first.",
        ),
        (
            0,
            18_500,
            "18,500 people there died of hunger, though there was food enough for everyone. The poorest get too little of it.",
        ),
        (
            9_000,
            1,
            "1 person there died of hunger. Its worst-off households had 10 of every 100 meals they needed, and the poorest of them had the least.",
        ),
    ] {
        assert_eq!(told(short, starved), says);
    }
}

#[test]
fn the_full_view_tells_how_near_a_movement_is_to_winning() {
    let row = region(ForeignCounterpart::Mexico, 230_000, None);
    let full = abroad::card(&row, 3, true);
    assert_eq!(
        full.lines[1],
        "Its movement has 37 of every 100 hours it needs to win."
    );
    assert_eq!(
        full.figures,
        [
            "It sent us 230,000 tonnes in period 3.",
            "Of every 100 hours people there worked, 47 went to others.",
            "Of every $100 of goods they needed, they went without $23.",
            "Its worst-off households had 73 of every 100 meals they needed. Nobody died of hunger: a body lasts for weeks on too little, and the poorest go first.",
            "For every 100 hours of police, its movement has 20. It wins past 53.",
            "Of every 100 hours the movement has, 25 come from revolutions abroad.",
        ]
    );
    let free = abroad::card(
        &broken(
            region(ForeignCounterpart::Mexico, 0, Some((14, 230_000))),
            BreakCause::Movement,
        ),
        14,
        true,
    );
    assert_eq!(free.hold, Hold::Free);
    assert_eq!(free.lines[1], "It broke away in period 14.");
    assert!(
        !free.figures.iter().any(|told| told.contains("others")),
        "the hours taken under its old rulers aren't told as today's: {:?}",
        free.figures
    );
}
