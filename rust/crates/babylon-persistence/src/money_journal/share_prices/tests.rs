//! What a strike is blamed for, and the words the record keeps.
use super::records::{self, Crews};
use super::ShareReason;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{CompanyId, ShareLine, ShareLineId, YearlyPace};

fn selling(sales: i128) -> ShareLine {
    let nothing = Currency::from_micro_units(0);
    ShareLine {
        id: ShareLineId::Company(CompanyId::from_bytes([1; 32])),
        books: nothing,
        pace: YearlyPace {
            sales: Currency::from_micro_units(sales),
            costs: nothing,
            other: nothing,
        },
        price: nothing,
        remembered: nothing,
    }
}

fn crews(withheld: u64) -> Crews {
    Crews {
        hours: 1_000,
        withheld,
        walkouts: u64::from(withheld > 0),
        at: (withheld > 0).then(|| "county:26163".to_owned()),
    }
}

/// A line that sold 13,000 a year loses 200 of that pace in one period. With thirteen periods counted, crews that
/// withhold a fifth of their hours account for exactly 200, a tenth for half of it, and a twentieth for a quarter.
#[test]
fn a_strike_is_named_when_the_hours_withheld_are_the_larger_part_of_the_sales_lost() {
    let (before, now) = (selling(13_000), selling(12_800));
    assert!(records::struck(&before, &now, &crews(200), 20));
    assert!(records::struck(&before, &now, &crews(100), 20));
    assert!(!records::struck(&before, &now, &crews(50), 20));
    assert!(!records::struck(&before, &now, &crews(0), 20));
}

/// In the first year fewer periods are counted, so the same hours weigh more in the average.
#[test]
fn a_strike_weighs_as_much_as_its_period_does_in_the_average() {
    let (before, now) = (selling(13_000), selling(12_800));
    assert!(records::struck(&before, &now, &crews(50), 4));
}

#[test]
fn a_strike_at_a_line_that_sold_no_less_is_not_named() {
    let line = selling(13_000);
    assert!(!records::struck(&line, &line, &crews(500), 20));
    assert!(!records::struck(&line, &selling(13_500), &crews(500), 20));
}

#[test]
fn each_reason_has_a_word_of_its_own_that_the_save_admits() {
    let schema = include_str!("../../../migrations/current_schema.sql");
    let at = schema
        .find("moved_by text CHECK")
        .expect("the check stands");
    let check = &schema[at..at + schema[at..].find("),").expect("the check ends")];
    assert_eq!(check.matches('\'').count(), 2 * ShareReason::ALL.len());
    for reason in ShareReason::ALL {
        assert_eq!(ShareReason::parse(reason.as_str()), Some(reason));
        assert!(check.contains(&format!("'{}'", reason.as_str())));
    }
}
