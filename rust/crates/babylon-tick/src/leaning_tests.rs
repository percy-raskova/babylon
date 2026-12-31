use super::{Leaning, Meeting, Part, Showing};
use crate::material_world::{
    GroupMemory, WorkplaceMemory, PERSON, REMEMBERED_PERIODS, YEAR_PERIODS,
};
use babylon_material_circuit::FinalDemandPrincipalId;
use std::collections::BTreeMap;

fn part(part: u128, whole: u128) -> Part {
    Part { part, whole }
}

/// A thousand people, six hundred of whom going along pays 100 each and holds steady.
fn steady() -> Showing {
    Showing {
        people: 1_000,
        holding: 600,
        paid_each: 100,
        met: Part::NONE,
        without: 0,
        won: 0,
        joined_at_home: 0,
        provided_for: 0,
        kept: 0,
        kept_each: 0,
        proven: false,
        offered: Part::ALL,
        bid: false,
        outbid: 0,
    }
}

/// The memory of a group paid 100 each for two years, and then `now` for a year but one period.
fn fallen_to(now: u64) -> GroupMemory {
    let mut paid = vec![100; 14];
    paid.extend([now; 12]);
    GroupMemory {
        paid,
        ..GroupMemory::default()
    }
}

fn all(showing: &Showing, memory: &mut GroupMemory) -> Leaning {
    let leaning = super::lean(showing, memory);
    let (some, none) = (leaning.holding, leaning.nothing_to_lose);
    assert_eq!(some.people() + none.people(), showing.people);
    Leaning {
        liberal: some.liberal + none.liberal,
        revolutionary: some.revolutionary + none.revolutionary,
        fascist: some.fascist + none.fascist,
        stranded: some.stranded + none.stranded,
    }
}

#[test]
fn a_fall_is_read_only_over_a_whole_year() {
    assert_eq!(super::fall(&[]), Part::NONE);
    assert_eq!(super::fall(&[100, 1, 1]), Part::NONE);
    assert_eq!(super::fall(&[100; 13]).of(1_000), 0);
    let mut year_later = vec![100; 13];
    year_later.extend([90; 13]);
    assert_eq!(super::fall(&year_later).of(1_000), 100, "a tenth is gone");
}

#[test]
fn one_bad_period_threatens_a_thirteenth_of_what_it_takes_away() {
    let mut paid = vec![100; 13];
    paid.push(0);
    assert_eq!(super::fall(&paid).of(1_300), 100);
}

#[test]
fn people_go_along_while_it_pays_what_it_did() {
    let mut memory = GroupMemory::default();
    for _ in 0..40 {
        assert_eq!(all(&steady(), &mut memory).liberal, 1_000);
    }
    assert_eq!(memory.paid.len(), REMEMBERED_PERIODS);
}

#[test]
fn those_who_lost_ground_take_the_offer_where_nobody_met_them() {
    let showing = Showing {
        paid_each: 80,
        ..steady()
    };
    let leaning = all(&showing, &mut fallen_to(80));
    assert_eq!(leaning.fascist, 120, "a fifth of the six hundred it pays");
    assert_eq!(leaning.liberal, 880);
}

#[test]
fn ties_made_before_the_fall_turn_that_part_of_it_the_other_way() {
    let mut showing = Showing {
        paid_each: 80,
        met: part(1, 4),
        proven: true,
        ..steady()
    };
    let leaning = all(&showing, &mut fallen_to(80));
    assert_eq!((leaning.revolutionary, leaning.fascist), (30, 90));
    showing.proven = false;
    let leaning = all(&showing, &mut fallen_to(80));
    assert_eq!(
        (leaning.stranded, leaning.fascist),
        (30, 90),
        "without proof they have no way out, but they do not look up"
    );
}

#[test]
fn ties_made_afterwards_do_not_turn_those_who_took_the_offer() {
    let mut memory = fallen_to(80);
    let mut showing = Showing {
        paid_each: 80,
        ..steady()
    };
    assert_eq!(all(&showing, &mut memory).fascist, 120);
    showing.met = part(1, 1);
    showing.proven = true;
    let after = all(&showing, &mut memory);
    assert_eq!(after.revolutionary, 0);
    assert_eq!(after.fascist, 112, "the best year grows dimmer");
}

#[test]
fn those_whom_no_offer_is_made_to_are_stranded() {
    let showing = Showing {
        paid_each: 80,
        offered: Part::NONE,
        ..steady()
    };
    let leaning = all(&showing, &mut fallen_to(80));
    assert_eq!((leaning.fascist, leaning.stranded), (0, 120));
}

#[test]
fn an_offer_made_to_some_strands_the_rest() {
    let showing = Showing {
        paid_each: 80,
        offered: part(3, 4),
        ..steady()
    };
    let leaning = all(&showing, &mut fallen_to(80));
    assert_eq!((leaning.fascist, leaning.stranded), (90, 30));
}

#[test]
fn ground_won_back_brings_both_sides_back_alike() {
    let mut memory = GroupMemory {
        paid: vec![100; 26],
        looking_down: 30,
        turned: 90,
        kept: Vec::new(),
    };
    let leaning = all(&steady(), &mut memory);
    assert_eq!(leaning.liberal, 1_000);
    assert_eq!((memory.looking_down, memory.turned), (0, 0));
    let mut memory = GroupMemory {
        looking_down: 60,
        turned: 180,
        ..fallen_to(80)
    };
    let showing = Showing {
        paid_each: 80,
        ..steady()
    };
    assert_eq!(all(&showing, &mut memory).fascist, 90);
    assert_eq!(memory.looking_down, 30);
}

#[test]
fn after_two_years_the_lower_place_is_what_they_know() {
    let mut memory = GroupMemory::default();
    for _ in 0..26 {
        let _ = all(&steady(), &mut memory);
    }
    let lower = Showing {
        paid_each: 50,
        ..steady()
    };
    let mut most = 0;
    for _ in 0..13 {
        most = most.max(all(&lower, &mut memory).fascist);
    }
    assert_eq!(most, 300);
    for _ in 0..13 {
        let _ = all(&lower, &mut memory);
    }
    assert_eq!(all(&lower, &mut memory).fascist, 0);
}

#[test]
fn going_without_strands_those_with_nothing_first_and_whoever_the_movement_keeps_last() {
    let mut showing = Showing {
        without: 500,
        won: 40,
        proven: true,
        ..steady()
    };
    let leaning = super::lean(&showing, &mut GroupMemory::default());
    assert_eq!(leaning.nothing_to_lose.revolutionary, 40);
    assert_eq!(leaning.nothing_to_lose.stranded, 360);
    assert_eq!(leaning.holding.stranded, 140);
    showing.without = 5_000;
    let leaning = all(&showing, &mut GroupMemory::default());
    assert_eq!((leaning.stranded, leaning.revolutionary), (960, 40));
}

/// Homes where nobody is paid join where they live, and those of them with nothing to lose come over like people met at
/// work (ADR190).
#[test]
fn those_who_joined_where_they_live_come_over_beside_those_met_at_work() {
    let showing = |won, joined_at_home, kept| Showing {
        won,
        joined_at_home,
        kept,
        proven: true,
        ..steady()
    };
    let over = |showing: &Showing| {
        let leaning = super::lean(showing, &mut GroupMemory::default());
        leaning.nothing_to_lose.revolutionary
    };
    assert_eq!(over(&showing(40, 60, 0)), 100);
    // The program carried 100 of the group's people, 40 of them with nothing to lose: they may be among those who joined.
    assert_eq!(over(&showing(0, 60, 100)), 60);
    // No more than the 400 who have nothing to lose.
    assert_eq!(over(&showing(300, 600, 0)), 400);
}

#[test]
fn an_offer_that_does_not_feed_those_who_took_it_strands_them_last() {
    let mut showing = Showing {
        paid_each: 80,
        without: 900,
        ..steady()
    };
    let leaning = all(&showing, &mut fallen_to(80));
    assert_eq!(
        (leaning.liberal, leaning.fascist, leaning.stranded),
        (0, 100, 900),
        "the 880 who only went along come first, then twenty of the 120"
    );
    showing.without = 1_000;
    let leaning = all(&showing, &mut fallen_to(80));
    assert_eq!((leaning.fascist, leaning.stranded), (0, 1_000));
}

#[test]
fn taking_people_out_keeps_every_count() {
    let mut leaning = Leaning {
        liberal: 7,
        revolutionary: 5,
        fascist: 1,
        stranded: 0,
    };
    let mut taken = [0; 4];
    for people in [3, 3, 3, 4] {
        let part = leaning.take(people);
        assert_eq!(part.people(), people);
        for (sum, count) in taken.iter_mut().zip(part.counts()) {
            *sum += count;
        }
    }
    assert_eq!(taken, [7, 5, 1, 0]);
    assert_eq!(leaning, Leaning::default());
}

fn group(byte: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([byte; 32])
}

#[test]
fn meeting_wins_the_part_of_those_met_whom_the_transfer_misses_once_the_movement_has_proven_itself()
{
    let left_out = BTreeMap::from([(group(1), 300), (group(2), 50)]);
    let mut memory = WorkplaceMemory::default();
    let mut meeting = Meeting {
        reached: 10,
        workers: 1_000,
        proven: false,
    };
    super::meet(&mut memory, &meeting, &left_out);
    assert_eq!(memory.met, vec![10]);
    assert!(memory.won.is_empty(), "nobody comes over to the unproven");
    meeting.proven = true;
    super::meet(&mut memory, &meeting, &left_out);
    assert_eq!(memory.won[&group(1)], 3 * PERSON);
    assert_eq!(memory.won[&group(2)], PERSON / 2);
    assert_eq!(memory.met_in_a_year(), 20);
}

#[test]
fn those_met_before_are_not_met_for_the_first_time_again() {
    let mut memory = WorkplaceMemory::default();
    let meeting = Meeting {
        reached: 100,
        workers: 100,
        proven: false,
    };
    super::meet(&mut memory, &meeting, &BTreeMap::new());
    super::meet(&mut memory, &meeting, &BTreeMap::new());
    assert_eq!(memory.met, vec![100, 0]);
}

#[test]
fn a_year_later_nobody_remembers_a_meeting() {
    let mut memory = WorkplaceMemory::default();
    let mut meeting = Meeting {
        reached: 10,
        workers: 1_000,
        proven: true,
    };
    let left_out = BTreeMap::from([(group(1), 300)]);
    super::meet(&mut memory, &meeting, &left_out);
    meeting.reached = 0;
    for _ in 0..13 {
        super::meet(&mut memory, &meeting, &left_out);
    }
    assert_eq!(memory.met, [0_u64; 0]);
    assert_eq!(
        memory.won[&group(1)],
        3 * PERSON,
        "those who came over stay"
    );
    super::meet(&mut memory, &meeting, &BTreeMap::from([(group(1), 2)]));
    assert_eq!(
        memory.won[&group(1)],
        2 * PERSON,
        "a better wage gives the third something to lose"
    );
    super::meet(&mut memory, &meeting, &BTreeMap::new());
    assert!(memory.is_empty());
}

#[test]
fn a_program_proves_the_movement_to_the_people_it_carried_and_for_a_year() {
    let mut memory = GroupMemory::default();
    let carried = |kept| Showing { kept, ..steady() };
    // Of 1,000 people 400 have nothing to lose, so they are 40 of each 100 it carried.
    for (kept, over) in [(100, 40), (50, 40), (200, 80)] {
        let leaning = super::lean(&carried(kept), &mut memory);
        assert_eq!(
            leaning.nothing_to_lose.revolutionary, over,
            "the most in one turn, never the sum"
        );
        assert_eq!(
            leaning.holding.revolutionary, 0,
            "it was worth less than going along"
        );
    }
    for _ in 1..YEAR_PERIODS {
        let leaning = super::lean(&steady(), &mut memory);
        assert_eq!(leaning.nothing_to_lose.revolutionary, 80);
    }
    let leaning = super::lean(&steady(), &mut memory);
    assert_eq!(
        leaning.nothing_to_lose.revolutionary, 0,
        "a year after the program closed"
    );
    assert_eq!(memory.kept, [] as [u64; 0]);
}

#[test]
fn those_with_something_to_lose_come_over_only_for_care_worth_as_much() {
    let showing = Showing {
        kept: 100,
        kept_each: 100,
        ..steady()
    };
    let leaning = super::lean(&showing, &mut GroupMemory::default());
    assert_eq!(leaning.holding.revolutionary, 60);
    assert_eq!(leaning.nothing_to_lose.revolutionary, 40);
}
