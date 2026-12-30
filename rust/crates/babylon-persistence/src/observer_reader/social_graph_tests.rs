//! The county's social graph names every home, workplace and company by its lasting id and gives each number its book.

use super::super::tests as rows;
use super::{
    ActKind, ActPart, CrewSide, Figure, FigureBook, FigureUnit, PullSource, SocialCrew,
    SocialGraph, SocialNames, SocialPlace, SocialTie, SocialTransfer, TieEnd, TieKind,
};
use crate::observer_reader::class_graph::{StoredClassGraph, StoredHyperedge};
use crate::observer_reader::{ClassRelation, MovementStanding, ObserverEconomyError};
use babylon_material_circuit::{CompanyId, FinalDemandPrincipalId, SiteId};
use babylon_tick::strike_reading::StrikeEnd;

const MILLION: u64 = 1_000_000;

fn home(id: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([id; 32])
}

fn company(id: u8) -> CompanyId {
    CompanyId::from_bytes([id; 32])
}

/// The plant and the depot belong to `c05`, which `h3` owns part of, and the ghost to nobody.
fn place(id: u8) -> SocialPlace {
    SocialPlace {
        site: SiteId::from_bytes([id; 32]),
        company: (id != 4).then(|| company(5)),
        county: Some(rows::wayne()),
    }
}

fn names() -> SocialNames {
    let named = |names: &[(&str, u8)]| -> Vec<(String, u8)> {
        names
            .iter()
            .map(|(name, id)| ((*name).to_owned(), *id))
            .collect()
    };
    SocialNames {
        homes: named(&[("h1", 1), ("h2", 2), ("h3", 3), ("x9", 9)])
            .into_iter()
            .map(|(name, id)| (name, home(id)))
            .collect(),
        places: named(&[
            ("plant", 1),
            ("depot", 2),
            ("office", 3),
            ("ghost", 4),
            ("idle", 5),
        ])
        .into_iter()
        .map(|(name, id)| (name, place(id)))
        .collect(),
        companies: (0..10)
            .map(|id| (format!("c{id:02}"), company(id)))
            .collect(),
    }
}

fn strike(name: &str, end: f64, members: &[(&str, f64, f64)]) -> StoredHyperedge {
    let mut all = vec![rows::anchor("plant")];
    all.extend(members.iter().map(|(home, hours, turns)| {
        rows::member(
            home,
            &[("strike/hours", *hours), ("strike/turns-out", *turns)],
        )
    }));
    StoredHyperedge {
        local_name: name.to_owned(),
        values: rows::values(&[
            ("strike/began", 7.0),
            ("strike/turns", 2.0),
            ("strike/end", end),
        ]),
        members: all,
    }
}

fn read_with(stored: &StoredClassGraph, strikes: &[StoredHyperedge]) -> SocialGraph {
    super::read(rows::wayne(), stored, strikes, &names()).expect("the stored rows are whole")
}

fn workers(amount: u64) -> Figure {
    Figure {
        amount,
        unit: FigureUnit::Workers,
        book: FigureBook::Workforce,
    }
}

fn crew(at: u8, of: u8, at_work: u64, missed: u64) -> SocialCrew {
    SocialCrew {
        place: place(at),
        home: home(of),
        workers: workers(at_work),
        missed: workers(missed),
    }
}

fn of_kind(read: &SocialGraph, kind: TieKind) -> Vec<SocialTie> {
    read.ties
        .iter()
        .filter(|tie| tie.kind == kind)
        .cloned()
        .collect()
}

#[test]
fn an_owner_is_tied_to_each_group_that_works_for_the_company_and_the_tie_says_where() {
    let drawn = Some(Figure {
        amount: 6 * MILLION,
        unit: FigureUnit::MicroMoney,
        book: FigureBook::Owners,
    });
    let tie = |worker, people, through| SocialTie {
        kind: TieKind::Extraction,
        ends: [TieEnd::Home(home(3)), TieEnd::Home(home(worker))],
        people: [None, Some(workers(people))],
        drawn,
        through,
    };
    assert_eq!(
        of_kind(&read_with(&rows::stored(), &[]), TieKind::Extraction),
        [
            tie(1, 10, vec![crew(1, 1, 8, 1), crew(2, 1, 2, 0)]),
            tie(2, 2, vec![crew(1, 2, 2, 0)]),
        ],
        "h3 works at the office too, and nobody lives off themselves; what it draws is the whole of it, not a part"
    );
}

#[test]
fn two_groups_stand_side_by_side_where_both_have_people() {
    assert_eq!(
        of_kind(&read_with(&rows::stored(), &[]), TieKind::SideBySide),
        [SocialTie {
            kind: TieKind::SideBySide,
            ends: [TieEnd::Home(home(1)), TieEnd::Home(home(2))],
            people: [Some(workers(8)), Some(workers(2))],
            drawn: None,
            through: vec![crew(1, 1, 8, 1), crew(1, 2, 2, 0)],
        }],
        "h1 has people at the depot too, but h2 has none there"
    );
}

/// The line runs through a workplace and not between two groups: one group has people on both sides of it.
#[test]
fn a_workplace_is_split_where_it_has_people_on_both_sides_of_the_line() {
    let mut stored = rows::stored();
    let end = |side| TieEnd::Crew {
        site: place(1).site,
        side,
    };
    assert_eq!(
        of_kind(&read_with(&stored, &[]), TieKind::BoughtOff),
        [SocialTie {
            kind: TieKind::BoughtOff,
            ends: [end(CrewSide::Gains), end(CrewSide::Missed)],
            people: [Some(workers(9)), Some(workers(1))],
            drawn: None,
            through: vec![crew(1, 1, 8, 1), crew(1, 2, 2, 0)],
        }],
        "nobody at the depot, the office or the ghost is left out"
    );
    stored.workforces = vec![rows::workforce(
        "plant",
        vec![rows::worker("h1", [8.0, 8.0, 320.0, 4_000_000.0])],
    )];
    assert_eq!(
        of_kind(&read_with(&stored, &[]), TieKind::BoughtOff),
        [],
        "with everyone left out there is nobody to be split from"
    );
}

#[test]
fn a_strike_is_one_act_of_everyone_in_it_with_the_hours_each_gave() {
    let read = read_with(
        &rows::stored(),
        &[
            strike("strike-m9", 0.0, &[("h2", 20.0, 1.0), ("h1", 300.0, 2.0)]),
            strike("strike-m4", 1.0, &[("x9", 8.0, 1.0), ("h1", 40.0, 1.0)]),
        ],
    );
    let part = |id, hours, periods| ActPart {
        home: home(id),
        hours: Figure {
            amount: hours,
            unit: FigureUnit::Hours,
            book: FigureBook::Strikes,
        },
        periods: Figure {
            amount: periods,
            unit: FigureUnit::Periods,
            book: FigureBook::Strikes,
        },
    };
    let [won, standing] = &read.acts[..] else {
        panic!("two strikes: {:?}", read.acts);
    };
    assert_eq!(
        (won.id.as_str(), standing.id.as_str()),
        ("strike-m4", "strike-m9")
    );
    assert_eq!(
        won.kind,
        ActKind::Strike {
            end: StrikeEnd::Won
        }
    );
    assert_eq!(
        won.parts,
        [part(1, 40, 1), part(9, 8, 1)],
        "people from another county are in it as the others are"
    );
    assert_eq!(
        standing.kind,
        ActKind::Strike {
            end: StrikeEnd::Standing
        }
    );
    assert_eq!(standing.parts, [part(1, 300, 2), part(2, 20, 1)]);
    assert_eq!((standing.began, standing.periods.amount), (7, 2));
    assert_eq!(standing.places, [place(1)]);
}

#[test]
fn every_group_and_pull_has_its_book_and_nothing_pulls_with_nothing() {
    let mut stored = rows::stored();
    rows::lean(&mut stored, |home, persons| match home {
        "h1" => [persons, 0.0, 0.0, 0.0],
        _ => [0.0, persons, 0.0, 0.0],
    });
    let read = read_with(&stored, &[]);
    let shape: Vec<_> = read
        .groups
        .iter()
        .map(|group| {
            (
                group.home,
                group.name.as_str(),
                group.hours.amount,
                group.standing.map(|figure| figure.amount),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (home(1), "h1", 400, [10, 0, 0, 0]),
            (home(2), "h2", 100, [0, 5, 0, 0]),
            (home(3), "h3", 80, [0, 2, 0, 0]),
        ]
    );
    assert_eq!(read.groups[1].classes[0].0, ClassRelation::Proletariat);
    assert_eq!(
        read.pulls.len(),
        10,
        "h3 draws from ten companies, and no other pull is anything"
    );
    assert!(read.pulls.iter().all(|pull| pull.to == home(3)
        && matches!(pull.from, PullSource::Company(_))
        && pull.figure.book == FigureBook::Owners));
}

/// Φ is what the pay buys of the world's labour less the hours given, and it can be below nothing. What the order pays a
/// group beyond its labour is a pull, and is never read as Φ.
#[test]
fn the_transfer_is_hours_commanded_less_hours_given() {
    let mut stored = rows::stored();
    assert_eq!(read_with(&stored, &[]).transfer, []);
    stored.given = rows::rents([9.0, 40.0, 0.0, 0.0, 0.0, 0.0]);
    let figure = |amount: u64| Figure {
        amount: amount * MILLION,
        unit: FigureUnit::MicroHours,
        book: FigureBook::Classes,
    };
    let transfer = read_with(&stored, &[]).transfer;
    assert_eq!(
        transfer,
        [
            SocialTransfer {
                class: ClassRelation::Proletariat,
                commanded: figure(3),
                given: figure(9),
            },
            SocialTransfer {
                class: ClassRelation::LabourAristocracy,
                commanded: figure(90),
                given: figure(40),
            },
        ]
    );
    assert_eq!(
        [transfer[0].phi_micro_hours(), transfer[1].phi_micro_hours()],
        [-6_000_000, 50_000_000]
    );
}

#[test]
fn the_movement_and_the_forces_are_the_same_for_the_whole_county() {
    let mut stored = rows::stored();
    assert_eq!(read_with(&stored, &[]).movement, None);
    stored.bodies = rows::weighed_bodies();
    let movement = read_with(&stored, &[]).movement.expect("a weighed period");
    assert_eq!(movement.standing, MovementStanding::Proven);
    assert_eq!((movement.given.amount, movement.against.amount), (30, 40));
}

#[test]
fn a_name_the_campaign_never_opened_with_refuses_the_reading() {
    let read_without = |forget: fn(&mut SocialNames)| {
        let mut names = names();
        forget(&mut names);
        super::read(
            rows::wayne(),
            &rows::stored(),
            &[strike("strike-m1", 0.0, &[("h1", 1.0, 1.0)])],
            &names,
        )
    };
    assert!(read_without(|_| ()).is_ok());
    let refused = Err(ObserverEconomyError::InvalidProjection);
    assert_eq!(
        read_without(|names| names.homes.retain(|name, _| name != "h2")),
        refused
    );
    assert_eq!(
        read_without(|names| names.places.retain(|name, _| name != "depot")),
        refused
    );
    assert_eq!(
        read_without(|names| names.companies.retain(|name, _| name != "c03")),
        refused
    );
    let unknown_end = strike("strike-m1", 4.0, &[("h1", 1.0, 1.0)]);
    assert_eq!(
        super::read(rows::wayne(), &rows::stored(), &[unknown_end], &names()),
        refused
    );
    let nowhere = StoredHyperedge {
        local_name: "strike-m1".to_owned(),
        values: rows::values(&[
            ("strike/began", 1.0),
            ("strike/turns", 1.0),
            ("strike/end", 0.0),
        ]),
        members: vec![rows::member(
            "h1",
            &[("strike/hours", 1.0), ("strike/turns-out", 1.0)],
        )],
    };
    assert_eq!(
        super::read(rows::wayne(), &rows::stored(), &[nowhere], &names()),
        refused
    );
}
