use super::{Counted, Doors, Home, Residents};
use crate::street_away;
use babylon_material_circuit::{FinalDemandPrincipalId, JailedHousehold};

const DOORS: Doors = Doors {
    taken: 100,
    taken_street: 40,
    home: 90,
    killed: 0,
    before: 1_000,
    street_hours: 6_000,
    looking_bps: 2_900,
    first_gone: 0,
    first_back: 0,
    new_record: 0,
};

fn home(name: u8, looking: u64, workforce: u64, hours: u64, away: u64) -> Home {
    Home {
        principal: FinalDemandPrincipalId::from_bytes([name; 32]),
        looking,
        workforce,
        hours,
        away,
        record: 0,
        chance: 10_000,
    }
}

/// The poor put three of every four hours into the street; the others have most of the workers.
fn county() -> [Home; 3] {
    [
        home(2, 300, 1_000, 30_000, 600),
        home(1, 100, 3_000, 10_000, 400),
        home(3, 0, 0, 0, 0),
    ]
}

#[test]
fn everyone_taken_and_everyone_home_is_one_groups() {
    let away = street_away::share(DOORS, &county());
    let sum = |field: fn(&JailedHousehold) -> u64| away.moved.iter().map(field).sum::<u64>();
    assert_eq!((sum(|row| row.taken), sum(|row| row.home)), (100, 90));
    assert_eq!(sum(|row| row.looking), 29);
    assert_eq!(away.counts.iter().sum::<u64>(), 1_000 + 100 - 90);
    assert!(away
        .moved
        .windows(2)
        .all(|pair| pair[0].principal_id < pair[1].principal_id));
    assert_eq!(
        away.moved.len(),
        2,
        "nobody moves in a group without people"
    );
}

#[test]
fn arrests_for_the_street_follow_its_hours_and_the_others_the_workers() {
    let away = street_away::share(DOORS, &county());
    // 30 of 40 for the street, and of the 60 others 970 in 3,960.
    assert_eq!(away.moved[1].taken, 30 + 15);
    assert_eq!(away.moved[0].taken, 10 + 45);
    assert_eq!(away.moved[1].home, 54);
    assert_eq!(away.hours, [4_500, 1_500, 0]);
}

#[test]
fn those_held_as_the_game_opens_are_shared_by_workers() {
    let opening = county().map(|row| Home {
        hours: 0,
        away: 0,
        ..row
    });
    let away = street_away::share(DOORS, &opening);
    // 250 and 750 away before. Nobody has been on the street yet, so its arrests go by the people without work.
    assert_eq!(away.moved[1].home, 23);
    assert_eq!(away.moved[0].home, 67);
    assert_eq!(away.counts.iter().sum::<u64>(), 1_010);
    assert_eq!(away.hours, [0, 0, 0]);
}

/// A record stays with the group, and the new ones go to the groups whose people were away (ADR495).
#[test]
fn whoever_is_new_to_a_record_is_one_groups_and_nobody_loses_one() {
    let known = county().map(|row| Home { record: 70, ..row });
    let doors = Doors {
        new_record: 10,
        ..DOORS
    };
    assert_eq!(street_away::share(doors, &known).records, [76, 74, 70]);
    assert_eq!(street_away::share(DOORS, &known).records, [70, 70, 70]);
}

#[test]
fn the_dead_do_not_come_home() {
    let away = street_away::share(
        Doors {
            killed: 10,
            ..DOORS
        },
        &county(),
    );
    assert_eq!(away.moved.iter().map(|row| row.home).sum::<u64>(), 90);
    assert_eq!(away.counts.iter().sum::<u64>(), 1_000);
}

#[test]
fn a_jail_takes_no_more_of_a_group_than_live_there() {
    let small = [home(1, 5, 10, 8_000, 0), home(2, 50, 500, 0, 1_000)];
    let away = street_away::share(DOORS, &small);
    assert_eq!(away.moved[0].taken, 10);
    assert_eq!(away.moved[1].taken, 90);
}

/// Those held as the game opened were counted where they were held: they leave that count, and nobody loses a job by it.
#[test]
fn the_openings_people_leave_the_place_they_were_counted_in() {
    let residents = |name, adults| Residents {
        principal: FinalDemandPrincipalId::from_bytes([name; 32]),
        adults,
    };
    let counted = Counted {
        county: Some(residents(1, 900)),
        state: vec![residents(8, 3_000), residents(9, 1_000)],
    };
    let doors = Doors {
        first_gone: 150,
        first_back: 80,
        ..DOORS
    };
    let shared = street_away::share(doors, &county());
    let (mut moved, mut nations) = (shared.moved, shared.doors);
    let before = moved[0];
    counted.leave(doors, &mut moved, &mut nations);
    assert_eq!((moved[0].taken, moved[0].idle), (before.taken + 150, 150));
    assert_eq!(moved[0].looking, before.looking);
    let gone: Vec<_> = moved[2..].iter().map(|row| (row.taken, row.idle)).collect();
    assert_eq!(gone, [(60, 60), (20, 20)]);
    // An account that also lives on the street is told of both at once, and keeps whom it has away.
    let told: Vec<_> = nations
        .iter()
        .filter(|row| row.principal == before.principal_id)
        .map(|row| (row.before, row.idle, row.home))
        .collect();
    assert_eq!(told, [(400, 150, before.home)]);
    assert_eq!(nations.iter().map(|row| row.idle).sum::<u64>(), 230);
}

/// The nations' shares give a group its opening count: each of its adults counts once, and nobody is rounded up.
#[test]
fn a_group_opens_with_its_nations_shares_of_a_record() {
    assert_eq!(
        street_away::records_of(8_000, &[(4_000, 2_342), (6_000, 590)]),
        Some(1_032)
    );
    assert_eq!(
        street_away::records_of(100, &[(1, 2_342), (99, 590)]),
        Some(6)
    );
    assert_eq!(street_away::records_of(100, &[]), Some(0));
    let everyone = u64::MAX;
    assert_eq!(
        street_away::records_of(everyone, &[(everyone, 2_342)]).map(u128::from),
        Some(u128::from(everyone) * 2_342 / 10_000)
    );
}
