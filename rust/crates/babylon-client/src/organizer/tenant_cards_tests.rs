//! The cards of the landlords (ADR430, ADR434): their order, what each says and what it offers.
use super::super::{tests, OrganizerAction};
use crate::observer::ObserverSession;
use crate::organizer::sheets::{Ink, Sheet};
use crate::organizer::tenant_cards::{self, Shown};
use crate::organizer::OrganizerClient;
use babylon_practice_contract::{OrganizerChoice, OrganizerCountyLandlord, OrganizerLandlord};

/// A landlord with 48 homes, this many of them in the committee, that gives way to this many.
pub(crate) fn figures(landlord: u64, organized: u64, needed: Option<u64>) -> OrganizerLandlord {
    OrganizerLandlord {
        landlord,
        homes: 48,
        let_homes: 45,
        behind: 3,
        filed: 2,
        ordered: 1,
        evicted: 1,
        organized,
        striking: 0,
        strike_periods: 0,
        strike_end: None,
        sitting_rent_micros: 780_000_000,
        asking_rent_micros: 772_200_000,
        mortgage_due_micros: 28_080_000_000,
        homes_to_win: needed,
        withheld_micros: 0,
        receiver: false,
        stopped: 0,
        closed_to_a_record: 0,
    }
}

/// The admitted fixture's live view with these landlords in it, and the many one more.
fn board(landlords: Vec<OrganizerLandlord>) -> Shown {
    let (mut app, _) = tests::admitted_scene_fixture();
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    let view = client.view.as_mut().expect("the live view");
    view.county_landlords = landlords
        .iter()
        .map(|row| OrganizerCountyLandlord {
            landlord: row.landlord,
            label: format!("Landlord {}", row.landlord),
            many: false,
        })
        .chain([OrganizerCountyLandlord {
            landlord: 99,
            label: "Other owners".into(),
            many: true,
        }])
        .collect();
    view.landlords = landlords;
    tenant_cards::shown_of(
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    )
    .expect("a board of landlords")
}

fn orders(card: &Sheet) -> Vec<OrganizerAction> {
    card.acts.iter().map(|(_, act)| *act).collect()
}

const fn choose(choice: OrganizerChoice) -> OrganizerAction {
    OrganizerAction::Choose(choice)
}

#[test]
fn the_landlord_nearest_to_giving_way_stands_first_and_a_strike_before_all() {
    let mut striking = figures(1, 12, None);
    striking.striking = 12;
    striking.strike_periods = 1;
    striking.withheld_micros = 9_360_000_000;
    let rows = vec![
        figures(4, 0, None),
        figures(3, 0, Some(22)),
        figures(2, 20, Some(22)),
        striking,
    ];
    let shown = board(rows.clone());
    let names: Vec<_> = shown.cards.iter().map(|card| card.name.as_str()).collect();
    assert_eq!(
        names,
        ["Landlord 1", "Landlord 2", "Landlord 3", "Landlord 4"]
    );
    assert!(
        shown.lead.starts_with("RENT STRIKE at Landlord 1"),
        "{}",
        shown.lead
    );
    assert_eq!(shown.cards[0].ink, Ink::Red);
    assert!(shown.cards[0]
        .words()
        .contains("Rent strike: 12 homes have put $9,360 aside in 1 period."));

    let shown = board(rows[..3].to_vec());
    assert!(
        shown
            .lead
            .starts_with("Go on meeting the tenants of Landlord 2"),
        "{}",
        shown.lead
    );
    assert_eq!(shown.cards[0].ink, Ink::Black);
}

#[test]
fn a_card_offers_only_what_the_tenants_there_can_do_now() {
    let mut striking = figures(1, 12, None);
    striking.striking = 12;
    // Nobody is behind on rent there, so no officers can come and there is no door to stand at.
    let quiet = OrganizerLandlord {
        behind: 0,
        filed: 0,
        ordered: 0,
        ..figures(3, 0, Some(22))
    };
    let shown = board(vec![quiet, figures(2, 22, Some(22)), striking]);
    let [strike, ready, new] = &shown.cards[..] else {
        panic!("three landlords, and none of the many")
    };
    assert_eq!(
        orders(new),
        [choose(OrganizerChoice::MeetTenants { landlord: 3 })]
    );
    assert_eq!(
        orders(ready),
        [
            choose(OrganizerChoice::MeetTenants { landlord: 2 }),
            choose(OrganizerChoice::CallRentStrike { landlord: 2 }),
            choose(OrganizerChoice::StandAtDoors { at: 2 }),
        ]
    );
    assert_eq!(
        ready.ink,
        Ink::Red,
        "its committee is as large as the count"
    );
    assert!(orders(strike).contains(&choose(OrganizerChoice::EndRentStrike { landlord: 1 })));
    assert!(!orders(strike).contains(&choose(OrganizerChoice::CallRentStrike { landlord: 1 })));
}

#[test]
fn a_card_says_what_bears_on_a_strike_and_makes_up_no_count() {
    let known = board(vec![figures(3, 0, Some(22))]).cards.remove(0);
    assert_eq!(
        known.words(),
        "Landlord 3: It has to give way if 22 homes hold back rent. No home is in the tenants' committee yet. 45 of its 48 homes are let, at $780 a period. Its mortgage takes the rent of 36 homes. 3 homes are behind on rent. It filed to evict from 2 homes. The court's officers put 1 household out."
    );
    let none = board(vec![figures(3, 0, None)]);
    assert!(!none.cards[0].words().contains("give way"));
    assert_eq!(
        none.lead,
        "As things stand, no rent strike here would make a landlord give way."
    );
}
