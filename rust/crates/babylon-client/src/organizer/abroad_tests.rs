//! The world abroad (ADR392): the news of a region that breaks away, the reading of every region, and the board
//! that opens it.
use super::super::{tests, ActionButton, OrganizerAction};
use crate::navigation::support;
use crate::observer::ObserverSession;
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
            movement_hours: 40_000,
            aid_hours: 10_000,
            police_hours: 200_000,
        },
    }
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
        "MEXICO IS BREAKING AWAY. It sent this country 115,000 tonnes in this period, from 230,000 tonnes in the last.\n\
         SUB-SAHARAN AFRICA HAS BROKEN AWAY. It sent this country 280,000 tonnes last period and nothing in this one.\n\
         2 of 3 regions abroad have broken away. At home, since period 13:\n\
         People at work in the counties · 151,250,000, from 160,000,000\n\
         What a person paid for the needed goods they got · $260.55, from $212.10\n\
         People who went without a good they need · 31,000,000, from 9,400,000\n\
         Imperial rent, in hours of labour abroad · 420,000,000, from 780,000,000"
    );
}

#[test]
fn the_news_says_why_a_region_broke_away() {
    for (cause, words) in [
        (
            BreakCause::Movement,
            "Their movement grew until the police their rulers pay could not hold it down.",
        ),
        (
            BreakCause::RevolutionsAbroad,
            "The revolutions before it carried them: without the people those sent, the police would have held.",
        ),
        (
            BreakCause::Instability,
            "Their rulers' taxes no longer paid for the police of the period before, and those would have held.",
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
            news.starts_with(&format!(
                "INDIA HAS BROKEN AWAY. Its working people hold it now. Of every 100 hours they worked, 47 went to \
                 others. {words} It sent this country 280,000 tonnes last period and nothing in this one.\n"
            )),
            "{news}"
        );
    }
}

#[test]
fn later_periods_keep_the_change_at_home_in_the_news_without_the_headline() {
    let page = page(
        20,
        vec![region(
            ForeignCounterpart::SubSaharanAfrica,
            0,
            Some((14, 280_000)),
        )],
    );
    let news = abroad::news(&page).expect("news");
    assert!(
        news.starts_with("1 of 1 regions abroad has broken away. At home, since period 13:"),
        "{news}"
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
            region(ForeignCounterpart::Canada, 250_000, None),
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
    let text = abroad::reading(
        world.resource::<OrganizerClient>(),
        world.resource::<ObserverSession>(),
        None,
    );
    assert!(text.starts_with(abroad::QUESTION), "{text}");
    for line in [
        "GOODS SENT TO THIS COUNTRY IN PERIOD 3",
        "Canada · 250,000 tonnes",
        "India · nothing · broke away in period 3, sent 260,000 tonnes before",
        "HOW PEOPLE THERE LIVED\nCanada · of every 100 hours they worked, 47 went to others · of every $100 of goods they needed, they went without $23\n",
        "HELD BY RULERS ON A CUT OF WHAT LEAVES\nCanada\nIndia\n",
        "People at work in the counties · 151,250,000, from 160,000,000",
        "WHERE HOUSEHOLDS TURN",
    ] {
        assert!(text.contains(line), "{line} is in:\n{text}");
    }
}
