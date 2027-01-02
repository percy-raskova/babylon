use super::{Jailing, NationJail};
use crate::nation_jail;
use crate::nation_work::{NationChances, NationWorkers, Work, Workers};
use crate::street_away::{self, Doors, Home};
use babylon_material_circuit::{FinalDemandPrincipalId, ORDINARY_CHANCE};
use std::collections::BTreeMap;

/// Of a hundred people in Wayne's jail 76 are Black and of a hundred residents 38, so one Black resident is held for
/// every 5.1667 times that one of anyone else is.
const BY_THE_RECORD: [u64; 2] = [ORDINARY_CHANCE, 51_667];
const ALIKE: [u64; 2] = [ORDINARY_CHANCE; 2];

fn principal(name: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([name; 32])
}

fn doors(taken: u64) -> Doors {
    Doors {
        taken,
        ..Doors::default()
    }
}

fn row(before: u64, home: u64, killed: u64) -> Jailing {
    Jailing {
        principal: principal(1),
        before,
        at_work: 0,
        looking: 0,
        idle: 0,
        home,
        killed,
    }
}

/// The design of 2026-12-24: "of the people Wayne's jail holds, 76% are Black, against 38% of the county. Arrests
/// follow that record until someone changes the policy".
#[test]
fn a_county_as_the_record_counted_it_fills_its_jail_as_the_record_says() {
    let county = [6_200, 3_800];
    assert_eq!(
        nation_jail::take(100, &county, &BY_THE_RECORD).expect("the people add up"),
        [24, 76]
    );
    assert_eq!(
        nation_jail::take(100, &county, &ALIKE).expect("the people add up"),
        [62, 38],
        "policy off"
    );
    // A force that can pay for half the hours arrests half as many of each.
    assert_eq!(
        nation_jail::take(50, &county, &BY_THE_RECORD).expect("the people add up"),
        [12, 38]
    );
}

/// The groups' arrests follow the same record: of two groups with as many workers, the one whose people the police
/// arrest three times as often loses three times as many, and where all are arrested alike nothing changes.
#[test]
fn a_group_is_arrested_by_who_its_people_are() {
    let groups = |chance: u64| {
        [(1, 10_000), (2, chance)].map(|(name, chance)| Home {
            principal: principal(name),
            looking: 100,
            workforce: 1_000,
            hours: 0,
            away: 0,
            record: 0,
            chance,
        })
    };
    let taken = |chance| {
        let away = street_away::share(doors(100), &groups(chance));
        away.moved.iter().map(|row| row.taken).collect::<Vec<_>>()
    };
    assert_eq!(taken(30_000), [25, 75]);
    assert_eq!(taken(10_000), [50, 50]);
}

/// What the nations are told is what the households are told: the same people, at work or looking.
#[test]
fn the_nations_and_the_households_lose_the_same_people() {
    let homes = [(1, 600), (2, 400)].map(|(name, workforce)| Home {
        principal: principal(name),
        looking: 50,
        workforce,
        hours: 10,
        away: 30,
        record: 0,
        chance: 20_000,
    });
    let doors = Doors {
        taken: 41,
        taken_street: 9,
        home: 20,
        killed: 3,
        before: 60,
        looking_bps: 2_900,
        ..Doors::default()
    };
    let away = street_away::share(doors, &homes);
    for (moved, told) in away.moved.iter().zip(&away.doors) {
        assert_eq!(moved.principal_id, told.principal);
        assert_eq!(moved.taken, told.at_work + told.looking);
        assert_eq!((moved.looking, moved.home), (told.looking, told.home));
    }
    let closing: Vec<u64> = away
        .doors
        .iter()
        .map(|row| row.before + row.at_work + row.looking - row.home - row.killed)
        .collect();
    assert_eq!(closing, away.counts);
}

/// Whoever comes home is of the nation that was away, and until anybody is counted there, those held as the game opened
/// are of the nations the record says.
#[test]
fn whoever_comes_home_was_away() {
    let own = [6_200, 3_800];
    let (left, home) = nation_jail::return_home(&row(100, 50, 0), &own, &[0, 0], &BY_THE_RECORD)
        .expect("the people add up");
    assert_eq!((left, home), (vec![12, 38], vec![12, 38]));
    let (left, home) = nation_jail::return_home(&row(100, 10, 10), &own, &[90, 10], &BY_THE_RECORD)
        .expect("the people add up");
    assert_eq!((left, home), (vec![72, 8], vec![9, 1]));
}

#[test]
fn a_nation_has_who_is_left_and_who_came_back() {
    let jail = NationJail {
        away: 9,
        arrested: 5,
        idle: 2,
        home: 3,
    };
    assert_eq!(jail.left_of(100), 96);
}

/// The book of work loses the people who were arrested, and gains whoever is home, each of their own nation. With
/// everyone arrested alike a nation loses by its people.
#[test]
fn the_book_of_work_follows_the_arrests_by_nation() {
    let workers = |at_work, looking: &[u64]| Workers {
        at_work,
        looking: looking.to_vec(),
    };
    let work = |arrested: [u64; 2]| {
        let nations = arrested.map(|arrested| NationChances {
            arrested,
            ..NationChances::default()
        });
        let rows: Vec<NationWorkers> = vec![
            [workers(4_800, &[80, 20]), workers(1_400, &[])],
            [workers(3_000, &[60]), workers(800, &[40])],
        ];
        Work::new(
            nations.to_vec(),
            BTreeMap::from([(principal(1), vec![6_300, 3_900])]),
            BTreeMap::from([(principal(1), rows)]),
        )
    };
    let sums = |work: &Work| {
        work.book()[&principal(1)]
            .iter()
            .map(|pair| {
                let at_work: u64 = pair.iter().map(|cell| cell.at_work).sum();
                (at_work, pair.iter().map(Workers::all_looking).sum::<u64>())
            })
            .collect::<Vec<_>>()
    };
    let mut by_record = work(BY_THE_RECORD);
    let taken = by_record
        .jail(principal(1), [100, 0], vec![2, 10])
        .expect("the people add up");
    assert_eq!(taken, [24, 76]);
    assert_eq!(sums(&by_record), [(6_176, 102), (3_724, 110)]);
    let mut alike = work(ALIKE);
    let taken = alike
        .jail(principal(1), [100, 20], vec![0, 0])
        .expect("the people add up");
    assert_eq!(taken, [62 + 10, 38 + 10]);
    // An account the book does not hold is the caller's to deal.
    assert_eq!(
        alike
            .jail(principal(2), [5, 5], vec![0, 0])
            .expect("the people add up"),
        [0, 0]
    );
}
