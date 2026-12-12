//! Behavior contract for the exact split of a household group over its slices (ADR348 R2).

use babylon_practice_contract::{PoolFigures, PoolSplit, SliceSplitError};

/// The struck workplace's largest group in the shipped country: about five thousand workers of
/// 160 hours, at $25.149973 an hour, with an account of a little over three million dollars.
fn struck_group() -> PoolFigures {
    PoolFigures {
        workers: 5_005,
        households: 4_313,
        hours: 800_800,
        pay_micros: 20_140_098_378_400,
        net_pay_micros: 15_305_474_768_377,
        cash_micros: 3_141_592_653_589,
    }
}

fn summed(split: &PoolSplit) -> PoolFigures {
    let mut total = split.rest;
    for slice in &split.slices {
        total.workers += slice.workers;
        total.households += slice.households;
        total.hours += slice.hours;
        total.pay_micros += slice.pay_micros;
        total.net_pay_micros += slice.net_pay_micros;
        total.cash_micros += slice.cash_micros;
    }
    total
}

#[test]
fn the_slices_and_the_rest_sum_to_the_group_in_every_field() {
    let group = struck_group();
    for slices in [&[4_u64][..], &[4, 3, 1], &[1; 16], &[16, 9, 2, 7, 1]] {
        let split = babylon_practice_contract::split_pool(&group, slices).expect("a group splits");
        assert_eq!(summed(&split), group, "slices {slices:?}");
        assert_eq!(split.slices.len(), slices.len());
    }
}

#[test]
fn a_slice_is_its_households_and_one_worker_each_with_their_hours_exactly() {
    let split =
        babylon_practice_contract::split_pool(&struck_group(), &[4, 3]).expect("a group splits");
    assert_eq!(split.slices[0].workers, 4);
    assert_eq!(split.slices[0].households, 4);
    assert_eq!(split.slices[0].hours, 640, "4 workers of 160 hours");
    assert_eq!(split.slices[1].hours, 480);
    assert_eq!(split.rest.workers, 4_998);
    assert_eq!(split.rest.households, 4_306);
    assert_eq!(split.rest.hours, 800_800 - 1_120);
}

#[test]
fn the_remainder_of_each_floor_falls_after_it_and_last_to_the_rest() {
    let group = PoolFigures {
        workers: 3,
        households: 3,
        hours: 9,
        pay_micros: 10,
        net_pay_micros: 7,
        cash_micros: 2,
    };
    let split = babylon_practice_contract::split_pool(&group, &[1, 1]).expect("a group splits");
    // 10 * 1 / 3 rounds down to 3, 10 * 2 / 3 to 6: the second slice gets 3, the rest 4.
    assert_eq!(
        split
            .slices
            .iter()
            .map(|slice| slice.pay_micros)
            .collect::<Vec<_>>(),
        vec![3, 3]
    );
    assert_eq!(split.rest.pay_micros, 4);
    // 2 * 1 / 3 rounds down to 0, 2 * 2 / 3 to 1: the first slice gets none, the rest one.
    assert_eq!(split.slices[0].cash_micros, 0);
    assert_eq!(split.slices[1].cash_micros, 1);
    assert_eq!(split.rest.cash_micros, 1);
    assert_eq!(summed(&split), group);
}

#[test]
fn the_same_group_and_slices_always_give_the_same_parts() {
    let first = babylon_practice_contract::split_pool(&struck_group(), &[7, 2, 11])
        .expect("a group splits");
    let second = babylon_practice_contract::split_pool(&struck_group(), &[7, 2, 11])
        .expect("a group splits");
    assert_eq!(first, second);
    let reordered = babylon_practice_contract::split_pool(&struck_group(), &[2, 7, 11])
        .expect("a group splits");
    assert_eq!(
        summed(&reordered),
        struck_group(),
        "another order of the same slices sums to the same group"
    );
}

#[test]
fn slices_that_count_more_than_the_group_take_all_of_it() {
    let small = PoolFigures {
        workers: 3,
        households: 2,
        hours: 480,
        pay_micros: 999,
        net_pay_micros: 800,
        cash_micros: 50,
    };
    let split = babylon_practice_contract::split_pool(&small, &[2, 2]).expect("a group splits");
    assert_eq!(split.rest, PoolFigures::default());
    assert_eq!(summed(&split), small);
}

#[test]
fn a_group_with_no_slice_is_all_rest_and_negative_money_is_refused() {
    let split =
        babylon_practice_contract::split_pool(&struck_group(), &[]).expect("a group splits");
    assert_eq!(split.slices, Vec::<PoolFigures>::new());
    assert_eq!(split.rest, struck_group());
    let owing = PoolFigures {
        cash_micros: -1,
        ..struck_group()
    };
    assert_eq!(
        babylon_practice_contract::split_pool(&owing, &[1]),
        Err(SliceSplitError::NegativeMoney)
    );
}
