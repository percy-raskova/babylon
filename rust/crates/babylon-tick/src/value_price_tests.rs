use super::{LabourAndMoney, LabourGain, Melt, PayInHours, WHOLE_TRADE_BPS};
use babylon_kernel::opposition::{Pole, Reading, Sides};

const DOLLAR: i128 = 1_000_000;
const HOUR: u64 = 1_000_000;

/// A workplace of a trade that makes value in every hour.
fn maker(hours: u64, new_money: i128) -> LabourAndMoney {
    LabourAndMoney::workplace(hours, WHOLE_TRADE_BPS, new_money, 0).expect("in range")
}

/// A workplace of a trade that only takes a share: its new money and what it used up.
fn taker(new_money: i128, used_up: u64) -> LabourAndMoney {
    LabourAndMoney::workplace(50, 0, new_money, used_up).expect("in range")
}

fn home(hours: u64) -> LabourAndMoney {
    LabourAndMoney::home(hours).expect("in range")
}

/// A small world: a mine and a mill that make, a bank that takes, and two homes.
fn world() -> Vec<LabourAndMoney> {
    vec![
        maker(40, 200 * DOLLAR),
        maker(60, 900 * DOLLAR),
        taker(80 * DOLLAR, 20_000_000),
        home(70),
        home(30),
    ]
}

fn sides(members: &[LabourAndMoney], melt: &Melt) -> Vec<Sides> {
    members
        .iter()
        .map(|member| member.sides(melt).expect("the sides stay in range"))
        .collect()
}

#[test]
fn an_hour_stands_for_the_worlds_new_money_over_all_its_hours_the_unpaid_ones_too() {
    let melt = Melt::of(&world()).expect("a world that works and earns");
    assert_eq!(melt.micro_hours, 200 * HOUR);
    assert_eq!(melt.money_micros, 1_200 * DOLLAR.unsigned_abs());
}

#[test]
fn the_world_gives_exactly_what_it_gets_and_homes_give_what_workplaces_draw() {
    let members = world();
    let melt = Melt::of(&members).expect("a world that works and earns");
    let pairs = sides(&members, &melt);
    let reading = Reading::of(pairs.iter().copied())
        .expect("in range")
        .expect("somebody gives");
    assert_eq!(reading.leading(), None);
    let drawn: i128 = pairs[..3]
        .iter()
        .map(|pair| pair.b.cast_signed() - pair.a.cast_signed())
        .sum();
    // In hours: the world's money is on both sides of every pair.
    assert_eq!(
        drawn / melt.money_micros.cast_signed(),
        100 * i128::from(HOUR)
    );
    assert_eq!(
        pairs[0].leading(),
        Some(Pole::A),
        "the mine sells under its hours"
    );
    assert_eq!(
        pairs[1].leading(),
        Some(Pole::B),
        "the mill sells over them"
    );
    assert_eq!(pairs[2].a, 0, "the bank gives none");
}

#[test]
fn a_whole_country_never_reads_a_wider_gap_than_its_parts() {
    let members = world();
    let melt = Melt::of(&members).expect("a world that works and earns");
    let parts = sides(&members, &melt);
    let whole = |rows: &[usize]| {
        rows.iter().fold(Sides::default(), |sum, &row| Sides {
            a: sum.a + parts[row].a,
            b: sum.b + parts[row].b,
        })
    };
    let gap = |rows: Vec<Sides>| {
        Reading::of(rows)
            .expect("in range")
            .expect("somebody gives")
            .gap()
            .part()
    };
    assert!(gap(vec![whole(&[0, 3]), whole(&[1, 2, 4])]) <= gap(parts.clone()));
}

#[test]
fn a_loss_past_the_wages_counts_as_hours_given() {
    let melt = Melt {
        money_micros: 10,
        micro_hours: 5,
    };
    let losing = maker(3, -4);
    assert_eq!(
        losing.sides(&melt),
        Some(Sides {
            a: 30 * u128::from(HOUR) + 20,
            b: 0
        })
    );
}

#[test]
fn a_trade_that_makes_in_part_gives_that_part_of_its_hours_and_takes_what_the_rest_used_up() {
    let part = |bps| LabourAndMoney::workplace(100, bps, 1_000, 400);
    let member = |hours, money_micros| {
        Some(LabourAndMoney {
            micro_hours: hours * HOUR,
            money_micros,
        })
    };
    assert_eq!(part(10_000), member(100, 1_000));
    assert_eq!(part(0), member(0, 1_400));
    assert_eq!(part(2_500), member(25, 1_300));
    assert_eq!(part(10_001), None, "a trade has no more than all its hours");
}

#[test]
fn there_is_no_rate_without_hours_or_without_money() {
    assert_eq!(Melt::of(&[]), None);
    assert_eq!(Melt::of(&[home(5)]), None);
    assert_eq!(Melt::of(&[taker(5, 0)]), None);
    assert_eq!(Melt::of(&[maker(5, -5)]), None);
}

#[test]
fn an_hours_pay_in_one_world_is_set_against_an_hours_pay_in_the_other() {
    let first = PayInHours {
        given: 10,
        bought: 40,
    };
    let third = PayInHours {
        given: 30,
        bought: 15,
    };
    // Four hours for one against half an hour for one: eight times.
    let pair = PayInHours::differential(&first, &third).expect("in range");
    assert_eq!(pair.b, pair.a * 8);
    assert_eq!(third.an_hour_buys(), Some(500_000));
    let idle = PayInHours {
        given: 0,
        bought: 5,
    };
    assert_eq!(idle.an_hour_buys(), None);
}

/// Two countries at $10 an hour. The first gave 200 hours for $5,000 and drew $1,000 of profit from the second, which
/// gave 400 hours for $1,000; goods of 90 hours came in and goods of 30 went out.
#[test]
fn a_gain_has_three_parts_and_each_sums_to_nothing_over_the_world() {
    let first = LabourAndMoney {
        micro_hours: 200 * HOUR,
        money_micros: 5_000 * DOLLAR,
    };
    let third = LabourAndMoney {
        micro_hours: 400 * HOUR,
        money_micros: 1_000 * DOLLAR,
    };
    let melt = Melt::of(&[first, third]).expect("hours and money");
    let hour = i128::from(HOUR);
    let ours = LabourGain::of(&first, 1_000 * DOLLAR, 60 * hour, &melt).expect("in range");
    let theirs = LabourGain::of(&third, -1_000 * DOLLAR, -60 * hour, &melt).expect("in range");
    assert_eq!(
        ours,
        LabourGain {
            profit_from_abroad: 100 * hour,
            trade: 60 * hour,
            rest: 240 * hour,
        }
    );
    assert_eq!(ours.whole(), Some(400 * hour));
    assert_eq!(
        theirs,
        LabourGain {
            profit_from_abroad: -100 * hour,
            trade: -60 * hour,
            rest: -240 * hour,
        }
    );
}
