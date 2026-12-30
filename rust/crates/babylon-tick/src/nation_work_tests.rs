use super::{self as nation_work, Flow, NationChances, NationWorkers, Work, WorkError, Workers};
use crate::material_world::YEAR_PERIODS;
use babylon_material_circuit::{
    FinalDemandPrincipalId, HouseholdChances, PoolMembers, StaffingMemberBinding, StaffingMemberId,
    StaffingMemberState, StaffingPoolId,
};
use std::collections::BTreeMap;

const SETTLER: NationChances = NationChances {
    called: 10_000,
    called_with_record: 5_400,
    let_go: 10_000,
    looking_at_first: 0,
    record_at_first: 0,
    arrested: 10_000,
};
const BLACK: NationChances = NationChances {
    called: 7_400,
    let_go: 18_000,
    ..SETTLER
};

fn group(byte: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([byte; 32])
}

fn workers(at_work: u64, looking: &[u64]) -> Workers {
    Workers {
        at_work,
        looking: looking.to_vec(),
    }
}

/// One pool that holds each group's people, at work and looking.
fn pool(groups: &[(u8, u64, u64)]) -> Vec<PoolMembers> {
    let members = groups.iter().map(|&(byte, at_work, looking)| {
        let binding = StaffingMemberBinding::from_living_force(
            StaffingMemberId::from_bytes([byte; 32]),
            group(byte),
            "county:26163".parse().expect("a county"),
            at_work + looking,
        );
        StaffingMemberState::try_new(binding, at_work, looking).expect("a member")
    });
    vec![PoolMembers {
        pool_id: StaffingPoolId::from_bytes([9; 32]),
        members: members.collect(),
    }]
}

fn book(rows: Vec<NationWorkers>) -> Work {
    let persons = BTreeMap::from([(group(1), vec![1; rows.len()])]);
    Work::new(
        vec![SETTLER, BLACK],
        persons,
        BTreeMap::from([(group(1), rows)]),
    )
}

/// The Director's "Count both": of a hundred of each who look, a Black worker counts for 74, a Settler with a record
/// for 54 and a Black worker with one for 40 (39.96) where a Settler without counts for 100.
#[test]
fn who_is_taken_on_goes_by_nation_and_record() {
    let mut rows = vec![
        [workers(0, &[100]), workers(0, &[100])],
        [workers(0, &[100]), workers(0, &[100])],
    ];
    let flow = Flow {
        looking: 400,
        taken_on: 134,
        ..Flow::default()
    };
    nation_work::follow_group(&[SETTLER, BLACK], &mut rows, flow, &[]).expect("the group follows");
    let hired: Vec<u64> = rows.iter().flatten().map(|cell| cell.at_work).collect();
    assert_eq!(hired, [50, 27, 37, 20]);
    // Whoever was not taken on has looked at one more close.
    assert_eq!(rows[1][1], workers(20, &[0, 80]));
}

#[test]
fn who_is_let_go_goes_by_nation_and_not_by_record() {
    let mut rows = vec![
        [workers(1_000, &[]), workers(1_000, &[])],
        [workers(1_000, &[]), workers(1_000, &[])],
    ];
    let flow = Flow {
        at_work: 4_000,
        let_go: 56,
        ..Flow::default()
    };
    nation_work::follow_group(&[SETTLER, BLACK], &mut rows, flow, &[]).expect("the group follows");
    let gone: Vec<&[u64]> = rows.iter().flatten().map(|cell| &*cell.looking).collect();
    assert_eq!(gone, [[10], [10], [18], [18]]);
}

/// Someone let go and placed again at the same close never looked at one, and a year is as far back as the book goes.
#[test]
fn a_year_of_looking_is_counted_close_by_close() {
    let mut rows = vec![[workers(10, &[]), workers(0, &[])]];
    let close = |rows: &mut Vec<NationWorkers>, let_go, taken_on| {
        let cell = &rows[0][0];
        let flow = Flow {
            at_work: cell.at_work,
            looking: cell.all_looking(),
            let_go,
            taken_on,
        };
        nation_work::follow_group(&[SETTLER], rows, flow, &[]).expect("the group follows");
    };
    close(&mut rows, 4, 4);
    assert_eq!(rows[0][0], workers(10, &[]));
    close(&mut rows, 4, 0);
    for closes in 2..YEAR_PERIODS {
        close(&mut rows, 0, 0);
        assert_eq!(rows[0][0].shut_out(), 0, "after {closes} closes");
    }
    close(&mut rows, 1, 0);
    assert_eq!(rows[0][0].shut_out(), 4);
    close(&mut rows, 0, 0);
    assert_eq!(
        (rows[0][0].shut_out(), rows[0][0].looking.len()),
        (4, YEAR_PERIODS)
    );
    assert!(rows[0][0].is_canonical());
    // Of one nation everybody who looks has the same chance, however long they have.
    let wrong = Flow {
        at_work: 6,
        ..Flow::default()
    };
    assert_eq!(
        nation_work::follow_group(&[SETTLER], &mut rows, wrong, &[]),
        Err(WorkError::People)
    );
}

#[test]
fn the_staffing_gets_each_groups_average() {
    let work = book(vec![
        [workers(300, &[50, 50]), workers(0, &[])],
        [workers(100, &[50]), workers(0, &[50])],
    ]);
    let chances = work.chances()[&group(1)];
    let expected = HouseholdChances {
        // (100 at 10,000, 50 at 7,400 and 50 at 3,996) over 200.
        taken_on: 7_849,
        // 300 let go at 10,000 and called at 10,000, 100 let go at 18,000 and called at 7,400.
        taken_on_again: 9_025,
        let_go: 12_000,
    };
    assert_eq!(chances, expected);
    let alike = Work::new(
        vec![NationChances::default(); 2],
        BTreeMap::new(),
        work.book().clone(),
    );
    assert!(alike.chances().is_empty(), "nobody stands apart");
}

/// People die, leave and come of age between two closes. Each part of a group keeps its share.
#[test]
fn the_book_follows_the_people_in_the_pools() {
    let mut work = book(vec![
        [workers(300, &[40, 20]), workers(0, &[])],
        [workers(100, &[0, 20]), workers(0, &[])],
    ]);
    work.meet(&pool(&[(1, 200, 40), (2, 7, 7)]))
        .expect("the book meets the pools");
    let rows = &work.book()[&group(1)];
    assert_eq!(rows[0][0], workers(150, &[20, 10]));
    assert_eq!(rows[1][0], workers(50, &[0, 10]));
    assert_eq!(work.book().len(), 1, "nobody whose nations are not counted");
    work.meet(&pool(&[(1, 200, 0)])).expect("nobody looks");
    work.meet(&pool(&[(1, 196, 4)]))
        .expect("four look for the first time");
    assert_eq!(work.book()[&group(1)][0][0].looking, [3]);
}

/// The opening fits the counts of the groups and of the nations at once: a poor group holds more of the people who look
/// and more of the nation that is out of work more, and neither is counted twice.
#[test]
fn the_opening_keeps_the_groups_counts_and_the_nations_shares() {
    let nations = [
        NationChances {
            looking_at_first: 500,
            record_at_first: 590,
            ..SETTLER
        },
        NationChances {
            looking_at_first: 1_500,
            record_at_first: 2_342,
            ..BLACK
        },
    ];
    let persons = BTreeMap::from([(group(1), vec![30, 70]), (group(2), vec![70, 30])]);
    let now = BTreeMap::from([(group(1), [80_000, 20_000]), (group(2), [100_000, 0])]);
    let book = nation_work::opened(&nations, &persons, &now).expect("the book opens");
    let sum = |household: u8, nation: usize| {
        let [clean, record] = &book[&group(household)][nation];
        (
            clean.at_work + record.at_work + clean.all_looking() + record.all_looking(),
            clean.all_looking() + record.all_looking(),
        )
    };
    assert_eq!([sum(1, 0).0, sum(1, 1).0], [30_000, 70_000]);
    assert_eq!(sum(1, 0).1 + sum(1, 1).1, 20_000);
    assert_eq!(
        [sum(2, 0).1, sum(2, 1).1],
        [0, 0],
        "nobody of the group looks"
    );
    // 100,000 of each: five and fifteen in a hundred, so a quarter and three quarters of all who look.
    let (settlers, black) = (sum(1, 0).1, sum(1, 1).1);
    assert!(settlers.abs_diff(5_000) < 20 && black.abs_diff(15_000) < 20);
    let record = &book[&group(1)][1][1];
    assert_eq!(record.at_work + record.all_looking(), 16_393);
}

/// Whoever comes home from prison with a first record (ADR495) looks for work with one from then on, and employers go by
/// it: the group's people stay as many, and its average falls.
#[test]
fn a_first_record_moves_someone_who_looks_and_nobody_else() {
    let mut work = book(vec![
        [workers(300, &[60, 40]), workers(10, &[5])],
        [workers(100, &[100]), workers(20, &[])],
    ]);
    let before = work.chances()[&group(1)].taken_on;
    work.come_home(BTreeMap::from([(group(1), 20), (group(7), 3)]));
    let standing = pool(&[(1, 430, 205)]);
    work.meet(&standing).expect("the book follows");
    let expected: Vec<NationWorkers> = vec![
        [workers(300, &[50, 40]), workers(10, &[15])],
        [workers(100, &[90]), workers(20, &[10])],
    ];
    assert_eq!(work.book()[&group(1)], expected);
    assert!(work.chances()[&group(1)].taken_on < before);
    // The next period brings nobody new, and nobody is given a record twice.
    work.come_home(BTreeMap::new());
    work.meet(&standing).expect("the book follows");
    assert_eq!(work.book()[&group(1)], expected);
    // More come home than look without a record: everyone who looks has one, and those at work keep theirs.
    work.come_home(BTreeMap::from([(group(1), 1_000)]));
    work.meet(&standing).expect("the book follows");
    let looking = |at: usize| {
        work.book()[&group(1)]
            .iter()
            .map(|row| row[at].all_looking())
            .sum::<u64>()
    };
    assert_eq!((looking(0), looking(1)), (0, 205));
}

/// ADR476: who comes of age has no record, is of each nation as the group's people are, and has looked at no close
/// before this one.
#[test]
fn those_who_come_of_age_look_for_the_first_time() {
    let mut work = book(vec![
        [workers(50, &[0, 0, 10]), workers(5, &[])],
        [workers(50, &[0, 0, 10]), workers(5, &[])],
    ]);
    work.persons.insert(group(1), vec![3, 1]);
    work.young = BTreeMap::from([(group(1), 8)]);
    work.meet(&pool(&[(1, 110, 28)])).expect("the book follows");
    assert_eq!(work.book()[&group(1)][0][0], workers(50, &[6, 0, 10]));
    assert_eq!(work.book()[&group(1)][1][0], workers(50, &[2, 0, 10]));
    let flow = Flow {
        at_work: 110,
        looking: 28,
        ..Flow::default()
    };
    let young = work.dealt[&group(1)].clone();
    let rows = work.book.get_mut(&group(1)).expect("the group");
    nation_work::follow_group(&[SETTLER, BLACK], rows, flow, &young).expect("the group follows");
    assert_eq!(rows[0][0], workers(50, &[6, 0, 0, 10]));
    assert_eq!(rows[1][0], workers(50, &[2, 0, 0, 10]));
    assert_eq!(
        (&rows[0][1], &rows[1][1]),
        (&workers(5, &[]), &workers(5, &[]))
    );
}
