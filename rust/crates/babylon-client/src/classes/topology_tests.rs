//! An hour has one giver and goes to one thing, so everything on the plate is a sum of its lines, and the own view is
//! the same picture of fewer of them.

use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
use babylon_persistence::observer_reader::{
    ActKind, ActPart, ActPlace, CommonHours, CountyTopology, Day, Everybody, Figure, FigureBook,
    FigureUnit, GroupDay, KnownGroup, KnownTies, KnownTopology, MovementStanding, PlaceDay, Shift,
    SocialAct, SocialCrew, SocialGraph, SocialPlace, SocialTie, TieEnd, TieKind, Workplace,
};
use babylon_persistence::runtime_session::StrikeEnd;
use bevy::prelude::Vec2;

use super::{Board, Focus, Hub, Spot, Strength, Topology};
use crate::class_graph::read;
use crate::classes::standing::tests as plates;
use crate::classes::standing::Standing;
use crate::organizer::OnTheRoll;

pub(crate) const LOWER: u8 = 1;
pub(crate) const BETTER: u8 = 2;
pub(crate) const UNREAD: u8 = 3;
pub(crate) const FOOD: u8 = 11;
pub(crate) const POWER: u8 = 12;
pub(crate) const MILL: u8 = 13;

pub(crate) fn home(id: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([id; 32])
}

pub(crate) fn site(id: u8) -> SiteId {
    SiteId::from_bytes([id; 32])
}

fn shift(from: u8, to: u8, hours: u64) -> Shift {
    Shift {
        home: home(from),
        site: site(to),
        hours,
    }
}

fn place(id: u8) -> SocialPlace {
    SocialPlace {
        site: site(id),
        company: None,
        county: (id != MILL).then(read::wayne),
    }
}

pub(crate) fn figure(amount: u64, unit: FigureUnit) -> Figure {
    Figure {
        amount,
        unit,
        book: FigureBook::Strikes,
    }
}

fn crew(at: u8, of: u8, people: u64) -> SocialCrew {
    SocialCrew {
        place: place(at),
        home: home(of),
        workers: figure(people, FigureUnit::Workers),
        missed: figure(0, FigureUnit::Workers),
    }
}

/// The strike at the food plant in periods 4 and 5: the lower-paid struck, and the better-paid mostly worked through it.
fn strike_at_the_food_plant() -> SocialAct {
    let hours = |amount| figure(amount, FigureUnit::Hours);
    let part = |of, struck, through| ActPart {
        home: home(of),
        place: place(FOOD),
        hours: hours(struck),
        periods: figure(2, FigureUnit::Periods),
        helped: hours(0),
        through: hours(through),
    };
    SocialAct {
        kind: ActKind::Strike,
        called: 4,
        places: vec![ActPlace {
            id: "strike-1".to_owned(),
            place: place(FOOD),
            began: 4,
            periods: figure(2, FigureUnit::Periods),
            end: StrikeEnd::Standing,
        }],
        parts: vec![part(LOWER, 120, 0), part(BETTER, 20, 60)],
    }
}

fn tie(
    kind: TieKind,
    ends: [u8; 2],
    through: Vec<SocialCrew>,
    common: Option<(u64, u64)>,
) -> SocialTie {
    let people = |end: u8| {
        let theirs = through.iter().filter(|crew| crew.home == home(end));
        let count = theirs.map(|crew| crew.workers.amount).sum();
        Some(figure(count, FigureUnit::Workers))
    };
    SocialTie {
        kind,
        ends: ends.map(|end| TieEnd::Home(home(end))),
        people: ends.map(people),
        drawn: (kind == TieKind::Extraction).then(|| figure(7_000_000_000, FigureUnit::MicroMoney)),
        common: common.map(|(together, against)| CommonHours {
            together: figure(together, FigureUnit::Hours),
            against: figure(against, FigureUnit::Hours),
        }),
        through,
    }
}

fn ties() -> Vec<SocialTie> {
    let at_food = vec![crew(FOOD, LOWER, 6), crew(FOOD, BETTER, 2)];
    vec![
        tie(
            TieKind::Against,
            [LOWER, BETTER],
            at_food.clone(),
            Some((40, 100)),
        ),
        tie(TieKind::Extraction, [BETTER, LOWER], at_food, None),
    ]
}

fn shifts() -> Vec<Shift> {
    vec![
        shift(LOWER, FOOD, 550),
        shift(LOWER, POWER, 100),
        shift(LOWER, MILL, 300),
        shift(BETTER, FOOD, 80),
        shift(BETTER, POWER, 300),
    ]
}

fn struck() -> Vec<Shift> {
    vec![shift(LOWER, FOOD, 50), shift(BETTER, FOOD, 20)]
}

fn here() -> Day {
    Day {
        adults: 100,
        had: 3_000,
        at_work: 1_330,
        at_home: 900,
        kept: 100,
        given: 5,
        free: 665,
        on_duty: 0,
        wages: 9_000,
    }
}

/// Everybody's hours in a world of three counties and two countries. Every place's hours but the ones that aren't
/// counted add up to the hours that its people had.
fn everybody() -> Everybody {
    let day = |adults, [at_work, at_home, kept, free]: [u64; 4], wages| Day {
        adults,
        had: at_work + at_home + kept + free,
        at_work,
        at_home,
        kept,
        free,
        wages,
        ..Day::default()
    };
    let abroad = EconomicLocation::Foreign;
    Everybody::of(
        BTreeMap::from([
            (read::wayne(), here()),
            (county("26099"), day(50, [500, 450, 200, 350], 5_000)),
            (
                county("17031"),
                day(200, [2_000, 1_800, 800, 1_400], 20_000),
            ),
        ]),
        BTreeMap::from([
            (
                abroad(ForeignCounterpart::India),
                day(1_000, [8_400, 8_400, 4_000, 9_200], 4_000),
            ),
            (
                abroad(ForeignCounterpart::China),
                day(800, [6_700, 6_100, 3_200, 8_000], 10_000),
            ),
        ]),
        BTreeSet::new(),
    )
}

pub(crate) fn county(code: &str) -> CountyGeoid {
    code.parse().expect("a county")
}

/// The hours of the county of [`plates::county`]: a strike at its food plant, its power works, which the government
/// runs, and a mill in another county that some of its people work at.
pub(crate) fn whole() -> CountyTopology {
    let group = |id: u8, name: &str, adults, [at_work, at_home, given]: [u64; 3], wages| GroupDay {
        principal: home(id),
        name: name.to_owned(),
        budget: match id {
            LOWER => Some(HouseholdBudgetKey::EarningLowerPaidHalf),
            BETTER => Some(HouseholdBudgetKey::EarningBetterPaidForty),
            _ => None,
        },
        day: Day {
            adults,
            had: 30 * adults,
            at_work,
            at_home,
            kept: adults,
            given,
            free: 30 * adults - at_work - at_home - adults - given,
            on_duty: 0,
            wages,
        },
    };
    let elsewhere = county("26099");
    let workplace = |id, label: &str, county| Workplace {
        site: site(id),
        label: label.to_owned(),
        location: EconomicLocation::domestic_county(county).expect("a county"),
    };
    CountyTopology {
        social: SocialGraph {
            county: read::wayne(),
            groups: Vec::new(),
            ties: ties(),
            acts: vec![strike_at_the_food_plant()],
            pulls: Vec::new(),
            transfer: Vec::new(),
            movement: None,
        },
        day: PlaceDay {
            groups: vec![
                group(LOWER, "lower", 60, [950, 600, 5], 4_000),
                group(BETTER, "better", 38, [380, 300, 0], 5_000),
                group(UNREAD, "unread", 2, [0, 0, 0], 0),
            ],
            shifts: shifts(),
            struck: struck(),
            workplaces: vec![
                workplace(
                    FOOD,
                    "Wayne County, Michigan: Food (private)",
                    read::wayne(),
                ),
                workplace(
                    POWER,
                    "Wayne County, Michigan: Utilities (local government)",
                    read::wayne(),
                ),
                workplace(MILL, "Macomb County, Michigan: Metals (private)", elsewhere),
            ],
            here: here(),
            everybody: everybody(),
        },
        came_over: None,
    }
}

/// The same period as an organization reads it that knows the food plant alone.
pub(crate) fn known() -> KnownTopology {
    let at_food = |shifts: Vec<Shift>| {
        let known = shifts.into_iter().filter(|shift| shift.site == site(FOOD));
        known.collect()
    };
    let group = |id, name: &str, budget, given| KnownGroup {
        home: home(id),
        name: name.to_owned(),
        budget: Some(budget),
        given,
    };
    KnownTopology {
        groups: vec![
            group(LOWER, "lower", HouseholdBudgetKey::EarningLowerPaidHalf, 5),
            group(
                BETTER,
                "better",
                HouseholdBudgetKey::EarningBetterPaidForty,
                0,
            ),
        ],
        ties: KnownTies {
            crews: vec![crew(FOOD, LOWER, 6), crew(FOOD, BETTER, 2)],
            ties: ties(),
            acts: vec![strike_at_the_food_plant()],
        },
        shifts: at_food(shifts()),
        struck: at_food(struck()),
        here: here(),
        everybody: everybody(),
    }
}

/// The workplaces that the organization has heard of: its own is the food plant, where three households are with it.
pub(crate) fn roll() -> Vec<OnTheRoll> {
    let on = |id: u8, name: &str, with_us, everybody_at| OnTheRoll {
        site: [id; 32],
        name: format!("Wayne County, Michigan: {name}"),
        inside: with_us > 0,
        with_us,
        everybody_at,
    };
    vec![
        on(FOOD, "Food (private)", 3, Some(4)),
        on(POWER, "Utilities (local government)", 0, None),
    ]
}

pub(crate) fn full_board() -> Board {
    Board::full(&whole(), &Standing::of(&plates::county()), read::wayne())
}

pub(crate) fn known_board() -> Board {
    Board::known(&known(), &roll())
}

fn hub(board: &Board, spot: Spot) -> usize {
    let found = board.hubs.iter().position(|hub| hub.spot == spot);
    found.unwrap_or_else(|| panic!("{spot:?} is on the plate"))
}

/// Every line of a board, by who gave it, to what and how much.
fn given(board: &Board) -> Vec<(FinalDemandPrincipalId, Spot, u64)> {
    let mut lines: Vec<_> = board
        .lines
        .iter()
        .map(|line| {
            let (group, hub) = (&board.groups[line.group], &board.hubs[line.hub]);
            (group.home, hub.spot, line.hours)
        })
        .collect();
    lines.sort_unstable();
    lines
}

#[test]
fn a_thing_is_the_sum_of_its_lines_and_every_hour_at_work_is_on_one() {
    let board = full_board();
    for (index, hub) in board.hubs.iter().enumerate() {
        let sum: u64 = board.crew(index).iter().map(|line| line.hours).sum();
        assert_eq!(hub.hours, Some(sum), "{}", hub.name);
    }
    let at = |spot| board.hubs[hub(&board, spot)].hours.unwrap_or(0);
    let at_work =
        at(Spot::Workplace(site(FOOD))) + at(Spot::Workplace(site(POWER))) + at(Spot::Elsewhere);
    assert_eq!(at_work, board.totals.at_work);
    assert_eq!(at(Spot::Ours), board.totals.given);
    assert_eq!(at(Spot::Strike(site(FOOD))), board.totals.held_back);
    let plant = &board.hubs[hub(&board, Spot::Workplace(site(FOOD)))];
    assert_eq!((plant.hours, plant.held_back), (Some(630), 70));
    assert_eq!(plant.name, "Food (private)");
}

/// The own view is the whole one cut down to what the organization knows: each line of it is there with as many hours,
/// and what it doesn't know has no number.
#[test]
fn the_own_view_is_the_same_picture_of_fewer_lines() {
    let (all, own) = (given(&full_board()), given(&known_board()));
    assert!(own.iter().all(|line| all.contains(line)), "{own:?}");
    let left_out: Vec<_> = all
        .iter()
        .filter(|line| !own.contains(line))
        .map(|(_, spot, _)| *spot)
        .collect();
    let power = Spot::Workplace(site(POWER));
    assert_eq!(left_out, [power, Spot::Elsewhere, power]);
    let board = known_board();
    let outline = &board.hubs[hub(&board, power)];
    assert_eq!((outline.hours, outline.held_back), (None, 0));
    assert!(board.groups.iter().all(|group| group.at_home.is_none()));
    assert_eq!(board.groups[0].name, "The lower-paid half");
    assert_eq!(
        board.totals.at_work, 1_330,
        "a survey tells the county's own sum"
    );
}

/// The organization knows the largest crew it has of each kind first. A second group of that kind says that it's another.
#[test]
fn the_own_view_tells_equal_names_apart_and_keeps_the_strike_clear_of_the_groups() {
    let mut read = known();
    for id in [31, 32] {
        read.groups.push(KnownGroup {
            home: home(id),
            name: format!("lower-{id}"),
            budget: Some(HouseholdBudgetKey::EarningLowerPaidHalf),
            given: 1,
        });
    }
    let board = Board::known(&read, &roll());
    let names: Vec<_> = board
        .groups
        .iter()
        .map(|group| group.name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "The lower-paid half",
            "The better-paid 40%",
            "Others from the lower-paid half",
            "Others from the lower-paid half, 2",
        ]
    );
    let strike = &board.hubs[hub(&board, Spot::Strike(site(FOOD)))];
    let ours = &board.hubs[hub(&board, Spot::Ours)];
    for group in &board.groups {
        let (at, radius) = group.ball.expect("every known group has a ball");
        for thing in [strike, ours] {
            let apart = Vec2::new(at.x, at.z).distance(Vec2::new(thing.at.x, thing.at.z));
            assert!(apart > radius * 2.0 + thing.radius, "{}", group.name);
        }
    }
}

#[test]
fn a_group_that_nobody_read_keeps_its_place_in_the_sums_and_has_no_ball() {
    let board = full_board();
    let unread = board
        .group(home(UNREAD))
        .expect("it is one of the county's");
    assert_eq!(board.groups[unread].ball, None);
    assert_eq!(board.hours_of(unread), Vec::<&super::Line>::new());
}

#[test]
fn a_campaign_without_an_organization_shows_none() {
    let mut read = whole();
    read.day.here.given = 0;
    for group in &mut read.day.groups {
        group.day.given = 0;
    }
    let ours_in = |standing: &Standing| {
        let board = Board::full(&read, standing, read::wayne());
        board.hubs.iter().any(|hub| hub.spot == Spot::Ours)
    };
    let mut standing = Standing::of(&plates::county());
    assert!(ours_in(&standing), "ours stands there with no hours yet");
    standing.movement = Some(MovementStanding::NoOrganization);
    assert!(!ours_in(&standing));
}

#[test]
fn a_strike_that_spread_is_one_thing_that_every_crew_gives_to() {
    let mut read = whole();
    read.day.struck.push(shift(BETTER, POWER, 30));
    read.social.acts[0].places.push(ActPlace {
        id: "strike-2".to_owned(),
        place: place(POWER),
        began: 5,
        periods: figure(1, FigureUnit::Periods),
        end: StrikeEnd::Standing,
    });
    let board = Board::full(&read, &Standing::of(&plates::county()), read::wayne());
    let strikes: Vec<_> = board
        .hubs
        .iter()
        .filter(|hub| matches!(hub.spot, Spot::Strike(_)))
        .collect();
    assert_eq!(strikes.len(), 1);
    assert_eq!(
        (strikes[0].name.as_str(), strikes[0].hours),
        ("On strike at 2 workplaces", Some(100))
    );
    let hubs = board.hubs_at(site(POWER));
    assert_eq!(hubs.len(), 2, "the works and the strike that came to it");
}

#[test]
fn no_two_workplaces_of_the_county_cover_each_other() {
    let mut read = whole();
    for id in 20..50_u8 {
        read.day
            .shifts
            .push(shift(LOWER, id, u64::from(id) * u64::from(id) * 3));
        read.day.workplaces.push(Workplace {
            site: site(id),
            label: format!("Wayne County, Michigan: Trade {id}"),
            location: read.day.workplaces[0].location,
        });
    }
    let board = Board::full(&read, &Standing::of(&plates::county()), read::wayne());
    let places: Vec<_> = board
        .hubs
        .iter()
        .filter(|hub| matches!(hub.spot, Spot::Workplace(_) | Spot::Elsewhere))
        .collect();
    assert_eq!(places.len(), 33);
    for (index, one) in places.iter().enumerate() {
        for other in &places[index + 1..] {
            let apart = one.at.distance(other.at);
            assert!(
                apart > one.radius + other.radius,
                "{} {}",
                one.name,
                other.name
            );
        }
    }
    let middle = |height: f32| {
        let row = places.iter().filter(|hub| (hub.at.y - height).abs() < 0.01);
        row.min_by(|a, b| {
            let off = |hub: &Hub| {
                Vec2::new(hub.at.x, hub.at.z)
                    .normalize()
                    .distance(Vec2::from_angle(super::FRONT + super::PI))
            };
            off(a).total_cmp(&off(b))
        })
        .map(|hub| hub.hours)
    };
    let most = places.iter().map(|hub| hub.hours).max();
    assert_eq!(
        middle(super::ROWS[0].0),
        most,
        "the largest stands in the middle at the back"
    );
}

#[test]
fn a_look_at_a_group_lights_what_it_gave_and_dims_the_rest() {
    let board = full_board();
    let better = board.group(home(BETTER)).expect("the better-paid");
    let focus = Focus {
        groups: vec![better],
        looking: true,
        ..Focus::default()
    };
    for line in &board.lines {
        let expected = if line.group == better {
            Strength::Strong
        } else {
            Strength::Faint
        };
        assert_eq!(focus.line(line), expected);
    }
    let strength = |spot| focus.hub(&board, hub(&board, spot));
    assert_eq!(strength(Spot::Workplace(site(POWER))), Strength::Strong);
    assert_eq!(
        strength(Spot::Elsewhere),
        Strength::Faint,
        "it has nobody there"
    );
    assert_eq!(Focus::default().line(&board.lines[0]), Strength::Plain);
    let nowhere = Focus {
        looking: true,
        ..Focus::default()
    };
    assert!(board
        .lines
        .iter()
        .all(|line| nowhere.line(line) == Strength::Faint));
}

#[test]
fn a_tie_is_seen_from_both_of_its_ends() {
    let topology = Topology::Full(Box::new(whole()));
    let seen = |of: u8| -> Vec<_> {
        let ties = topology.ties_of(home(of));
        ties.iter()
            .map(|seen| (seen.tie.kind, seen.other, seen.draws))
            .collect()
    };
    let (lower, better) = (seen(LOWER), seen(BETTER));
    assert_eq!(
        lower,
        [
            (TieKind::Against, home(BETTER), true),
            (TieKind::Extraction, home(BETTER), false)
        ]
    );
    assert_eq!(
        better,
        [
            (TieKind::Against, home(LOWER), false),
            (TieKind::Extraction, home(LOWER), true)
        ]
    );
    assert_eq!(topology.between([home(LOWER), home(BETTER)]).len(), 2);
    assert_eq!(topology.between([home(LOWER), home(UNREAD)]).len(), 0);
    assert!(topology.ties_of(home(UNREAD)).is_empty());
}
