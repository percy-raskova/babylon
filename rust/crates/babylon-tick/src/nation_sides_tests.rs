use super::{NationPart, OrderPaid, Stand};
use crate::leaning::Part;
use crate::nation_sides;

fn part(settler: bool, own: u64, at_work: u64, looking: u64) -> NationPart {
    NationPart {
        settler,
        own,
        at_work,
        looking,
        outside: own - at_work - looking,
        on_relief: looking,
        ..NationPart::default()
    }
}

/// Each part of what the order pays goes to who drew it: pay to those at work, relief to those who look, profit to all.
#[test]
fn what_the_order_paid_is_read_by_who_drew_it() {
    let mut parts = [part(true, 200, 90, 10), part(false, 200, 60, 40)];
    let order = OrderPaid {
        work: 1_500,
        alike: 40,
        programs: 500,
        homes: 0,
    };
    assert_eq!(
        nation_sides::paid(&parts, &order),
        [900 + 20 + 100, 600 + 20 + 400]
    );
    // A home is its owner's, and where nobody owns one nobody's share is counted twice.
    parts[0].owns = 30;
    parts[1].owns = 10;
    let homes = OrderPaid {
        homes: 400,
        ..OrderPaid::default()
    };
    assert_eq!(nation_sides::paid(&parts, &homes), [300, 100]);
}

/// The settler program moves relief inside the group: whom it takes from has less by that and whom it pays has more, and
/// the whole is what the group was paid.
#[test]
fn the_settler_program_pays_one_nation_what_it_took_from_the_other() {
    let mut parts = [part(true, 200, 90, 10), part(false, 200, 60, 40)];
    let order = OrderPaid {
        programs: 500,
        ..OrderPaid::default()
    };
    assert_eq!(nation_sides::paid(&parts, &order), [100, 400]);
    parts[1].taken = 100;
    parts[0].paid = 100;
    assert_eq!(nation_sides::paid(&parts, &order), [200, 300]);
}

#[test]
fn a_group_s_people_are_dealt_by_where_its_nations_stand() {
    let parts = [part(true, 300, 90, 10), part(false, 300, 60, 40)];
    assert_eq!(
        nation_sides::deal(100, Stand::AtWork, &parts).expect("the people add up"),
        [60, 40]
    );
    assert_eq!(
        nation_sides::deal(100, Stand::Looking, &parts).expect("the people add up"),
        [20, 80]
    );
    assert_eq!(
        nation_sides::deal(4, Stand::Outside, &parts).expect("the people add up"),
        [2, 2]
    );
    assert_eq!(
        nation_sides::part_of(5, &[60, 40]).expect("the people add up"),
        [3, 2]
    );
    assert_eq!(
        nation_sides::part_of(500, &[60, 40]).expect("the people add up"),
        [60, 40]
    );
}

/// R2 of ADR367: "never fascist" is what the program pays and not what someone is.
#[test]
fn the_offer_is_made_to_the_settler_nation_and_to_the_police() {
    let settlers = part(true, 200, 80, 0);
    let others = part(false, 200, 80, 0);
    assert_eq!(nation_sides::offered(&settlers, 100, 0, 160), Part::ALL);
    assert_eq!(nation_sides::offered(&others, 100, 0, 160).of(100), 0);
    // Forty of the 160 at work are police, so twenty of these eighty are, of the hundred in the classes.
    assert_eq!(nation_sides::offered(&others, 100, 40, 160).of(100), 20);
}
