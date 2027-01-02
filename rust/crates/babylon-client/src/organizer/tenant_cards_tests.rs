//! The cards of the landlords (ADR430, ADR434): their order, what each says and what it offers.
use super::super::{tests, OrganizerAction};
use super::strike_fund_tests::strike_sites_tests;
use crate::observer::ObserverSession;
use crate::organizer::sheets::{Ink, Sheet};
use crate::organizer::tenant_cards::{self, Shown};
use crate::organizer::{tenants, OrganizerClient};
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

/// The admitted fixture's live view with these landlords in it. The one numbered 99 stands for many.
fn board(landlords: Vec<OrganizerLandlord>) -> Shown {
    let named: Vec<_> = landlords.iter().map(|row| row.landlord).collect();
    board_of(&named, landlords)
}

/// The board of the landlords with these numbers, where only `landlords` have figures.
fn board_of(named: &[u64], landlords: Vec<OrganizerLandlord>) -> Shown {
    board_after(named, landlords, None)
}

/// The same board after this order of ours in the period that closed.
fn board_after(
    named: &[u64],
    landlords: Vec<OrganizerLandlord>,
    order: Option<OrganizerChoice>,
) -> Shown {
    let (mut app, _) = tests::admitted_scene_fixture();
    let mut client = app.world_mut().resource_mut::<OrganizerClient>();
    let view = client.view.as_mut().expect("the live view");
    let county = |landlord| OrganizerCountyLandlord {
        landlord,
        label: match landlord {
            99 => "Other owners".into(),
            one => format!("Landlord {one}"),
        },
        many: landlord == 99,
    };
    view.county_landlords = named
        .iter()
        .copied()
        .filter(|landlord| *landlord != 99)
        .chain([99])
        .map(county)
        .collect();
    view.landlords = landlords;
    if let Some(order) = order {
        view.receipts = vec![strike_sites_tests::tenant_receipt(view, order)];
    }
    let (client, session) = (
        app.world().resource::<OrganizerClient>(),
        app.world().resource::<ObserverSession>(),
    );
    assert_eq!(
        tenants::reading(client, session),
        "",
        "the cards hold all that the reading said"
    );
    tenant_cards::shown_of(client, session).expect("a board of landlords")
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

/// A strike that was just called shows in no figure until the next collection. The board says it all the same, and the
/// card doesn't offer to call it twice. The call was the last period's order, so this period's may still go to the
/// tenants, and to their doors where the court has ordered someone out.
#[test]
fn a_strike_just_called_is_said_and_not_offered_again() {
    let after_the_call = |called: OrganizerLandlord| {
        let shown = board_after(
            &[2],
            vec![called],
            Some(OrganizerChoice::CallRentStrike { landlord: 2 }),
        );
        orders(&shown.cards[0])
    };
    let (meet, doors) = (
        choose(OrganizerChoice::MeetTenants { landlord: 2 }),
        choose(OrganizerChoice::StandAtDoors { at: 2 }),
    );
    assert_eq!(after_the_call(figures(2, 22, Some(22))), [meet, doors]);
    let nobody_behind = OrganizerLandlord {
        behind: 0,
        filed: 0,
        ordered: 0,
        ..figures(2, 22, Some(22))
    };
    assert_eq!(after_the_call(nobody_behind), [meet]);

    let shown = board_after(
        &[2, 3],
        vec![figures(3, 0, Some(22)), figures(2, 22, Some(22))],
        Some(OrganizerChoice::CallRentStrike { landlord: 2 }),
    );
    assert_eq!(
        shown.lead,
        "We called a rent strike at Landlord 2. Its homes put their rent aside from this period on."
    );
    let [called, other] = &shown.cards[..] else {
        panic!("two landlords")
    };
    assert!(called
        .words()
        .contains("A rent strike is called. Its homes put their rent aside from this period on."));
    assert_eq!(orders(called), [meet, doors], "and no second call");
    assert!(!other.words().contains("A rent strike is called."));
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

/// The landlords nobody can organize against one by one stand below as cards too, after the county as a whole. All we
/// can do at their homes is stand at the doors.
#[test]
fn the_rest_of_the_county_stands_on_cards_that_offer_their_doors_alone() {
    let mut many = figures(99, 0, Some(9_000));
    (many.homes, many.let_homes) = (53_000, 52_204);
    (many.behind, many.filed, many.evicted) = (263, 20, 184);
    let shown = board(vec![figures(3, 0, Some(22)), many]);
    assert_eq!(
        shown.cards.len(),
        1,
        "it gets no card among those we can meet"
    );
    let words: Vec<_> = shown.rest.iter().map(Sheet::words).collect();
    assert_eq!(
        words,
        [
            "The whole county: 52,249 homes are let. 266 homes are behind on rent. Landlords filed to evict from 22 homes in period 3. The court's officers put 185 households out.",
            "Other owners: 52,204 of their 53,000 homes are let, at $780 a period. 263 homes are behind on rent. They filed to evict from 20 homes. The court's officers put 184 households out.",
        ]
    );
    let acts: Vec<_> = shown.rest.iter().map(orders).collect();
    assert_eq!(
        acts,
        [
            vec![],
            vec![choose(OrganizerChoice::StandAtDoors { at: 99 })]
        ]
    );
    assert!(
        board_of(&[3], vec![]).rest.is_empty(),
        "nothing is known before the first close"
    );
}
