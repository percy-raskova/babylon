//! Homes by nation: the counts of a group's nations come to the group's own, whatever is dealt.
use super::{NationHomes, NationShare};
use crate::class_orientation::HomeStanding;
use crate::nation_homes;

/// Half of the persons are of the labour force, and `looking` of those have no work.
fn share(persons: u64, looking: u64) -> NationShare {
    NationShare {
        persons,
        at_work: persons / 2 - looking,
        looking,
    }
}

fn sums(nations: &[NationHomes]) -> [u64; 4] {
    nations.iter().fold([0; 4], |mut all, nation| {
        for (sum, count) in all.iter_mut().zip(nation.counts()) {
            *sum += count;
        }
        all
    })
}

#[test]
fn a_deal_comes_to_the_whole_and_a_full_row_passes_its_part_on() {
    assert_eq!(
        nation_homes::deal(10, &[(1, 100), (1, 100), (1, 100)]),
        [4, 3, 3]
    );
    assert_eq!(
        nation_homes::deal(10, &[(8, 3), (1, 100), (1, 100)]),
        [3, 4, 3]
    );
    assert_eq!(
        nation_homes::deal(5, &[(0, 4), (1, 2)]),
        [3, 2],
        "the rest needs room, not a weight"
    );
    assert_eq!(
        nation_homes::deal(9, &[(1, 2), (1, 2)]),
        [2, 2],
        "never more than the room"
    );
    assert_eq!(nation_homes::deal(0, &[(1, 2)]), [0]);
    assert_eq!(nation_homes::deal(3, &[]), [0; 0]);
    for total in 0..60 {
        let rows = [(77, 21), (47, 30), (0, 9)];
        let parts = nation_homes::deal(total, &rows);
        assert_eq!(parts.iter().sum::<u64>(), total);
        assert!(parts.iter().zip(rows).all(|(part, row)| *part <= row.1));
    }
}

#[test]
fn owning_opens_by_the_census_s_count_and_nobody_is_left_out() {
    let home = HomeStanding {
        households: 1_000,
        owned: 600,
        without: 40,
        ..HomeStanding::default()
    };
    let nations = nation_homes::open(&home, &[share(2_000, 0), share(1_500, 0)], &[7_700, 4_700]);
    assert_eq!(sums(&nations), [600, 360, 40, 0]);
    let [settler, black] = nations[..] else {
        panic!("two nations")
    };
    assert_eq!((settler.households(), black.households()), (571, 429));
    assert!(settler.owns * 429 > black.owns * 571);
    assert!(settler.without < black.without, "who rents can be put out");
}

/// The same tenants and the same rents: only who is out of work differs, and that is who loses the home.
#[test]
fn those_put_out_are_the_nation_s_out_of_work_and_not_its_share_of_the_people() {
    let opening = HomeStanding {
        households: 1_000,
        owned: 500,
        ..HomeStanding::default()
    };
    let shares = [share(1_000, 50), share(1_000, 150)];
    let mut nations = nation_homes::open(&opening, &shares, &[5_000, 5_000]);
    let closed = HomeStanding {
        households: 1_000,
        owned: 480,
        without: 60,
        tenants_put_out: 80,
        owners_put_out: 20,
        ..HomeStanding::default()
    };
    nation_homes::close(&closed, &shares, &mut nations);
    assert_eq!(sums(&nations), [480, 460, 60, 100]);
    assert_eq!((nations[0].put_out, nations[1].put_out), (25, 75));
    assert_eq!((nations[0].without, nations[1].without), (15, 45));
    assert_eq!((nations[0].owns, nations[1].owns), (245, 235));
    // A quiet period changes nobody's home.
    let quiet = HomeStanding {
        tenants_put_out: 0,
        owners_put_out: 0,
        ..closed
    };
    let before = nations.clone();
    nation_homes::close(&quiet, &shares, &mut nations);
    assert_eq!(sums(&nations), [480, 460, 60, 0]);
    assert!(nations
        .iter()
        .zip(&before)
        .all(|(now, then)| now.owns == then.owns && now.without == then.without));
}

#[test]
fn where_nobody_is_out_of_work_those_put_out_are_dealt_by_who_lives_there() {
    let shares = [share(10, 0), share(30, 0)];
    let home = HomeStanding {
        households: 40,
        ..HomeStanding::default()
    };
    let mut nations = nation_homes::open(&home, &shares, &[0, 0]);
    let closed = HomeStanding {
        households: 40,
        without: 4,
        tenants_put_out: 4,
        ..HomeStanding::default()
    };
    nation_homes::close(&closed, &shares, &mut nations);
    assert_eq!((nations[0].put_out, nations[1].put_out), (1, 3));
}
