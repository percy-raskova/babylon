//! The county's social graph names every home, workplace and company by its lasting id and gives each number its book.

use super::super::tests as rows;
use super::{
    ActKind, CrewSide, Figure, FigureBook, FigureUnit, KnownTies, PullSource, SocialCrew,
    SocialGraph, SocialNames, SocialPlace, SocialTie, SocialTransfer, TieEnd, TieKind,
};
use crate::observer_reader::class_graph::{StoredClassGraph, StoredHyperedge, StoredMember};
use crate::observer_reader::{ClassRelation, MovementStanding, ObserverEconomyError};
use babylon_material_circuit::{CompanyId, FinalDemandPrincipalId, SiteId};
use babylon_tick::strike_reading::StrikeEnd;
use std::collections::BTreeSet;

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

/// A group's hours struck, its periods out, its hours of help and those it worked through.
fn stood(home: &str, [hours, turns, helped, through]: [f64; 4]) -> StoredMember {
    rows::member(
        home,
        &[
            ("strike/hours", hours),
            ("strike/turns-out", turns),
            ("strike/helped", helped),
            ("strike/through", through),
        ],
    )
}

/// A strike at `at` in periods 7 and 8 that was called in `called`.
fn strike(
    name: &str,
    (at, called, end): (&str, f64, f64),
    members: &[(&str, f64, f64)],
) -> StoredHyperedge {
    let mut all = vec![rows::anchor(at)];
    all.extend(
        members
            .iter()
            .map(|(home, hours, turns)| stood(home, [*hours, *turns, 0.0, 0.0])),
    );
    StoredHyperedge {
        local_name: name.to_owned(),
        values: rows::values(&[
            ("strike/began", 7.0),
            ("strike/called", called),
            ("strike/turns", 2.0),
            ("strike/end", end),
        ]),
        members: all,
    }
}

fn read_with(stored: &StoredClassGraph, strikes: &[StoredHyperedge]) -> SocialGraph {
    read_in(8, stored, strikes)
}

fn read_in(period: u64, stored: &StoredClassGraph, strikes: &[StoredHyperedge]) -> SocialGraph {
    super::read(rows::wayne(), stored, strikes, period, &names())
        .expect("the stored rows are whole")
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
        common: None,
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
            common: None,
        }],
        "h1 has people at the depot too, but h2 has none there"
    );
}

/// The strike at the plant in periods 7 and 8 with what each group did there: struck, was out, helped, worked through.
fn at_the_plant(groups: &[(&str, [f64; 4])]) -> StoredHyperedge {
    let mut read = strike("strike-m1", ("plant", 6.0, 0.0), &[]);
    let groups = groups.iter().map(|(home, did)| stood(home, *did));
    read.members.extend(groups);
    read
}

fn pair(read: &SocialGraph, one: u8, other: u8) -> Option<(TieKind, Option<(u64, u64)>)> {
    let ends = [one, other].map(|id| TieEnd::Home(home(id)));
    let mut found = read.ties.iter().filter(|tie| {
        tie.ends == ends && !matches!(tie.kind, TieKind::Extraction | TieKind::BoughtOff)
    });
    let tie = found.next()?;
    assert_eq!(
        found.next(),
        None,
        "one tie of two groups beside each other"
    );
    let hours = |figure: Figure| {
        assert_eq!(
            (figure.unit, figure.book),
            (FigureUnit::Hours, FigureBook::Strikes)
        );
        figure.amount
    };
    let common = tie.common;
    Some((
        tie.kind,
        common.map(|common| (hours(common.together), hours(common.against))),
    ))
}

/// Two groups at one plant: what the same strike makes of their tie is a matter of who came out and who worked through it.
#[test]
fn a_tie_turns_by_the_hours_two_groups_gave_together_and_against_each_other() {
    let stored = rows::stored();
    let turned = |one, other| {
        let read = read_with(&stored, &[at_the_plant(&[("h1", one), ("h2", other)])]);
        pair(&read, 1, 2)
    };
    assert_eq!(
        turned([300.0, 2.0, 0.0, 900.0], [0.0, 0.0, 0.0, 320.0]),
        Some((TieKind::Against, Some((0, 300)))),
        "all of h2 worked through it"
    );
    assert_eq!(
        turned([300.0, 2.0, 0.0, 0.0], [100.0, 2.0, 0.0, 0.0]),
        Some((TieKind::Solidarity, Some((200, 0))))
    );
    assert_eq!(
        turned([300.0, 2.0, 0.0, 100.0], [100.0, 2.0, 0.0, 300.0]),
        Some((TieKind::Against, Some((150, 250)))),
        "a quarter of h2 came out for h1's 300 hours, and three quarters of h1 for its 100"
    );
    assert_eq!(
        turned([0.0, 0.0, 0.0, 900.0], [0.0, 0.0, 0.0, 320.0]),
        Some((TieKind::SideBySide, None)),
        "neither gave it an hour"
    );
}

#[test]
fn a_tie_goes_back_a_year_after_the_last_period_of_the_act() {
    let act = [at_the_plant(&[
        ("h1", [300.0, 2.0, 0.0, 0.0]),
        ("h2", [100.0, 2.0, 0.0, 0.0]),
    ])];
    let kind = |period| pair(&read_in(period, &rows::stored(), &act), 1, 2);
    assert_eq!(kind(20), Some((TieKind::Solidarity, Some((200, 0)))));
    assert_eq!(kind(21), Some((TieKind::SideBySide, None)));
}

/// h3 has nobody at the plant. Its members came from elsewhere to help, so an act ties two groups that work nowhere
/// together. It owns part of the company too, and that has to stop before the tie can be solidarity.
#[test]
fn help_ties_a_group_from_elsewhere_and_never_an_owner_in_solidarity() {
    let act = [at_the_plant(&[
        ("h1", [300.0, 2.0, 0.0, 0.0]),
        ("h3", [0.0, 0.0, 6.0, 0.0]),
    ])];
    let mut stored = rows::stored();
    assert_eq!(pair(&read_with(&stored, &[]), 1, 3), None);
    let read = read_with(&stored, &act);
    assert_eq!(
        pair(&read, 1, 3),
        Some((TieKind::SideBySide, Some((12, 0))))
    );
    let draws = |tie: &SocialTie| tie.ends.contains(&TieEnd::Home(home(3)));
    assert!(of_kind(&read, TieKind::Extraction).iter().any(draws));
    stored.owners.clear();
    let read = read_with(&stored, &act);
    assert_eq!(
        pair(&read, 1, 3),
        Some((TieKind::Solidarity, Some((12, 0))))
    );
    let tie = &of_kind(&read, TieKind::Solidarity)[0];
    assert_eq!(tie.people, [Some(workers(8)), Some(workers(0))]);
    assert_eq!(tie.through, [crew(1, 1, 8, 1)]);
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
            common: None,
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

/// The strike called in period 6 stands at the plant and won at the depot: one act of three groups at two workplaces. What
/// began in the same period with nobody's call is another act at each place.
#[test]
fn a_strike_that_spread_is_one_act_of_everyone_in_it() {
    let read = read_with(
        &rows::stored(),
        &[
            strike(
                "strike-m9",
                ("plant", 6.0, 0.0),
                &[("h2", 20.0, 1.0), ("h1", 300.0, 2.0)],
            ),
            strike(
                "strike-m4",
                ("depot", 6.0, 1.0),
                &[("x9", 8.0, 1.0), ("h1", 40.0, 1.0)],
            ),
            strike("strike-m5", ("plant", 7.0, 3.0), &[("h2", 5.0, 1.0)]),
            strike("strike-m6", ("depot", 7.0, 3.0), &[("h1", 5.0, 1.0)]),
        ],
    );
    let [act, one, other] = &read.acts[..] else {
        panic!("one strike and two walkouts: {:?}", read.acts);
    };
    assert_eq!((act.kind, act.called), (ActKind::Strike, 6));
    assert!(
        act.stands(),
        "it won at one workplace and stands at the other"
    );
    let mut at: Vec<_> = act
        .places
        .iter()
        .map(|here| (here.place, here.id.as_str(), here.end, here.periods.amount))
        .collect();
    at.sort_by_key(|row| row.1);
    let (plant, depot) = (names().places["plant"], names().places["depot"]);
    assert_eq!(
        at,
        [
            (depot, "strike-m4", StrikeEnd::Won, 2),
            (plant, "strike-m9", StrikeEnd::Standing, 2),
        ]
    );
    let mut gave: Vec<_> = act
        .parts
        .iter()
        .map(|part| {
            (
                part.home,
                part.place,
                part.hours.amount,
                part.periods.amount,
            )
        })
        .collect();
    gave.sort_by_key(|row| row.2);
    assert_eq!(
        gave,
        [
            (home(9), depot, 8, 1),
            (home(2), plant, 20, 1),
            (home(1), depot, 40, 1),
            (home(1), plant, 300, 2),
        ],
        "people from another county are in it as the others are"
    );
    assert_eq!((one.places.len(), other.places.len()), (1, 1));
    assert!(!one.stands() && !other.stands());
}

#[test]
#[should_panic(expected = "the stored rows are whole")]
fn a_strike_is_never_called_after_people_came_out() {
    read_with(
        &rows::stored(),
        &[strike(
            "strike-m9",
            ("plant", 8.0, 0.0),
            &[("h2", 20.0, 1.0)],
        )],
    );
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
            &[strike(
                "strike-m1",
                ("plant", 6.0, 0.0),
                &[("h1", 1.0, 1.0)],
            )],
            8,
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
    let unknown_end = strike("strike-m1", ("plant", 6.0, 4.0), &[("h1", 1.0, 1.0)]);
    assert_eq!(
        super::read(rows::wayne(), &rows::stored(), &[unknown_end], 8, &names()),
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
        super::read(rows::wayne(), &rows::stored(), &[nowhere], 8, &names()),
        refused
    );
}

/// The reading of someone who knows the workplaces `inside`, and no other.
fn known_at(inside: &[u8], strikes: &[StoredHyperedge]) -> KnownTies {
    let inside: BTreeSet<SiteId> = inside.iter().map(|id| place(*id).site).collect();
    super::known(
        rows::wayne(),
        &rows::stored(),
        strikes,
        8,
        (&names(), &inside),
    )
    .expect("the stored rows are whole")
}

/// Knowing every workplace gives the whole reading, but for what the owners drew, which only their books say.
#[test]
fn whoever_knows_every_workplace_finds_every_tie() {
    let strikes = [
        at_the_plant(&[
            ("h1", [900.0, 2.0, 0.0, 100.0]),
            ("h2", [50.0, 2.0, 0.0, 0.0]),
        ]),
        strike("strike-o1", ("office", 7.0, 0.0), &[("h3", 40.0, 2.0)]),
    ];
    let all = read_with(&rows::stored(), &strikes);
    let known = known_at(&[1, 2, 3, 4, 5], &strikes);
    // A group's people with a job are its people in all those crews.
    for group in &all.groups {
        let theirs = known.crews.iter().filter(|crew| crew.home == group.home);
        let at_work: u64 = theirs.map(|crew| crew.workers.amount).sum();
        assert!(at_work > 0, "{} has somebody at work", group.name);
        assert_eq!(group.workers, workers(at_work), "{}", group.name);
    }
    let mut ties = all.ties;
    assert!(ties.iter().any(|tie| tie.drawn.is_some()));
    for tie in &mut ties {
        tie.drawn = None;
    }
    assert_eq!((known.ties, known.acts), (ties, all.acts));
}

#[test]
fn whoever_knows_one_workplace_finds_what_runs_through_it_and_nothing_else() {
    let strikes = [
        at_the_plant(&[
            ("h1", [900.0, 2.0, 0.0, 0.0]),
            ("h2", [50.0, 2.0, 0.0, 0.0]),
        ]),
        strike("strike-o1", ("office", 7.0, 0.0), &[("h3", 40.0, 2.0)]),
    ];
    let depot = known_at(&[2], &strikes);
    assert_eq!(depot.crews, [crew(2, 1, 2, 0)]);
    assert_eq!(depot.acts, [], "nobody struck there");
    let ends: Vec<_> = depot.ties.iter().map(|tie| (tie.kind, tie.ends)).collect();
    let owner_and_worker = [3, 1].map(|id| TieEnd::Home(home(id)));
    assert_eq!(ends, [(TieKind::Extraction, owner_and_worker)]);
    assert_eq!(depot.ties[0].people, [None, Some(workers(2))]);
    assert_eq!(known_at(&[], &strikes), KnownTies::default());
    let plant = known_at(&[1], &strikes);
    let struck: Vec<_> = plant.acts[0].parts.iter().map(|part| part.home).collect();
    assert_eq!((plant.acts.len(), struck), (1, vec![home(1), home(2)]));
    let solidarity = [1, 2].map(|id| TieEnd::Home(home(id)));
    assert!(plant
        .ties
        .iter()
        .any(|tie| (tie.kind, tie.ends) == (TieKind::Solidarity, solidarity)));
}
