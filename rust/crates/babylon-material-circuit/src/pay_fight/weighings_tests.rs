//! The weighings of PF5 and PF7 on hand-built accounts (ADR323).

use super::weighings;
use super::{GoesWithout, HouseholdWeighing, PayFightError, StockCover, Stoppage};
use babylon_kernel::currency::Currency;

fn dollars(amount: i128) -> Currency {
    Currency::from_micro_units(amount * 1_000_000)
}

/// A household that has money, works 80 hours at $20 an hour, is asked $2 an hour more, and has lost nothing: a
/// period out costs it $1,600 of pay, and a year of the ask on its hours is $2 × 80 × 13 = $2,080.
fn weighing() -> HouseholdWeighing {
    HouseholdWeighing {
        rise: dollars(2),
        cash: dollars(100),
        fund_pay: dollars(0),
        goes_without: GoesWithout::No,
        hours: 80,
        rate: dollars(20),
        cost_within_year: dollars(0),
    }
}

#[test]
fn a_struck_period_costs_the_mean_profit_of_the_unstruck_periods_less_the_struck_period_s() {
    let unstruck = [dollars(100), dollars(200), dollars(300)];
    assert_eq!(
        weighings::struck_period_cost(&unstruck, dollars(50)),
        Ok(dollars(150)),
        "the mean of the periods there are is $200, and the struck period made $50"
    );
    assert_eq!(
        weighings::struck_period_cost(&unstruck, dollars(500)),
        Ok(dollars(0)),
        "a struck period that made more than the mean costs nothing, never less"
    );
    assert_eq!(
        weighings::struck_period_cost(&[], dollars(0)),
        Ok(dollars(0)),
        "a workplace with no unstruck period has nothing to lose"
    );
}

#[test]
fn a_struck_period_s_loss_adds_to_the_profit_it_stops() {
    assert_eq!(
        weighings::struck_period_cost(&[dollars(200); 3], dollars(-50)),
        Ok(dollars(250)),
        "the workplace made $200 a period and lost $50 struck: the stoppage cost $250"
    );
    assert_eq!(
        weighings::struck_period_cost(&[dollars(-300); 3], dollars(-100)),
        Ok(dollars(0)),
        "a workplace that loses less struck than it lost at work is cost nothing"
    );
    assert_eq!(
        weighings::struck_period_cost(&[dollars(-100); 3], dollars(-300)),
        Ok(dollars(200)),
        "one that loses more struck is cost the difference"
    );
}

#[test]
fn the_mean_reads_only_the_last_thirteen_unstruck_periods() {
    let mut unstruck = vec![dollars(1_000)];
    unstruck.extend([dollars(13); 13]);
    assert_eq!(
        weighings::struck_period_cost(&unstruck, dollars(0)),
        Ok(dollars(13)),
        "the fourteenth period back is past the year and does not count"
    );
}

#[test]
fn an_employer_gives_way_exactly_when_its_cost_passes_a_year_of_the_ask() {
    // A rise of $1 an hour on 100 hours a period: $1,300 a year.
    let year = weighings::year_of_ask(dollars(1), 100).expect("a year of the ask");
    assert_eq!(year, dollars(1_300));
    assert!(
        !weighings::employer_gives_way(dollars(1_300), year),
        "a cost equal to a year of the ask does not pass it"
    );
    assert!(
        weighings::employer_gives_way(
            dollars(1_300)
                .checked_add(Currency::from_micro_units(1))
                .expect("a small sum"),
            year
        ),
        "one micro-unit more passes it"
    );
}

#[test]
fn an_employer_that_loses_less_a_period_than_a_period_of_the_ask_never_gives_way() {
    // A period of the ask is $100; each struck period costs the employer $99. Over a year (thirteen periods, the
    // count's window) it loses $1,287, under the year's $1,300, and the count never grows past the window.
    let year = weighings::year_of_ask(dollars(1), 100).expect("a year of the ask");
    let per_period = weighings::struck_period_cost(&[dollars(199); 13], dollars(100))
        .expect("a struck period's cost");
    assert_eq!(per_period, dollars(99));
    let mut count = Currency::from_micro_units(0);
    for _ in 0..13 {
        count = count.checked_add(per_period).expect("a year of costs");
        assert!(
            !weighings::employer_gives_way(count, year),
            "{count:?} under {year:?}"
        );
    }
}

#[test]
fn a_household_stops_while_all_three_conditions_hold() {
    assert_eq!(weighings::household_stops(&weighing()), Ok(Stoppage::Stops));
}

#[test]
fn a_household_does_not_stop_without_an_ask() {
    let nothing = HouseholdWeighing {
        rise: dollars(0),
        ..weighing()
    };
    assert_eq!(
        weighings::household_stops(&nothing),
        Ok(Stoppage::Works),
        "with nothing asked there is nothing to stop for"
    );
}

#[test]
fn a_household_goes_back_when_it_cannot_go_without() {
    let broke = HouseholdWeighing {
        cash: dollars(0),
        ..weighing()
    };
    assert_eq!(
        weighings::household_stops(&broke),
        Ok(Stoppage::Works),
        "no money of its own and no fund"
    );
    let paid = HouseholdWeighing {
        fund_pay: dollars(1),
        ..broke
    };
    assert_eq!(
        weighings::household_stops(&paid),
        Ok(Stoppage::Stops),
        "a fund pays it"
    );
    let without = HouseholdWeighing {
        goes_without: GoesWithout::Yes,
        ..broke
    };
    assert_eq!(
        weighings::household_stops(&without),
        Ok(Stoppage::Stops),
        "it goes without already at full work"
    );
}

#[test]
fn a_household_goes_back_when_the_fight_is_no_longer_worth_it() {
    let one_period_out = HouseholdWeighing {
        cost_within_year: dollars(1_600),
        ..weighing()
    };
    assert_eq!(
        weighings::household_stops(&one_period_out),
        Ok(Stoppage::Works),
        "a second period out would cost it $3,200 within the year, over the year's $2,080"
    );
    let small_ask = HouseholdWeighing {
        rise: dollars(1),
        ..weighing()
    };
    assert_eq!(
        weighings::household_stops(&small_ask),
        Ok(Stoppage::Works),
        "one period's pay, $1,600, is more than a year of $1 an hour, $1,040"
    );
    let with_strike_pay = HouseholdWeighing {
        fund_pay: dollars(1_200),
        ..one_period_out
    };
    assert_eq!(
        weighings::household_stops(&with_strike_pay),
        Ok(Stoppage::Stops),
        "strike pay lengthens the fight: $1,600 + $400 is under $2,080"
    );
}

#[test]
fn an_ask_of_national_size_holds_a_household_only_while_a_fund_pays_it() {
    // Three steps of 250 basis points of a $20 wage ask $1.50 an hour: a year of it on 80 hours is $1,560, less
    // than the $1,600 one period out costs. Unpaid, the third condition never holds.
    let rise = Currency::from_micro_units(
        3 * weighings::national_pay_step(dollars(20))
            .expect("a step")
            .micro_units(),
    );
    let unpaid = HouseholdWeighing { rise, ..weighing() };
    assert_eq!(weighings::household_stops(&unpaid), Ok(Stoppage::Works));
    // A fund that pays the pay given up makes each period cost nothing: the household stays out period after
    // period, with nothing of its own, for as long as the fund pays.
    let paid = HouseholdWeighing {
        cash: dollars(0),
        fund_pay: dollars(1_600),
        ..unpaid
    };
    assert_eq!(weighings::household_stops(&paid), Ok(Stoppage::Stops));
    // The fund's last money pays part of a period, and the household bears the rest of it once.
    let last = HouseholdWeighing {
        fund_pay: dollars(800),
        ..paid
    };
    assert_eq!(
        weighings::household_stops(&last),
        Ok(Stoppage::Stops),
        "$800 of its own is under $1,560"
    );
    let spent = HouseholdWeighing {
        fund_pay: dollars(0),
        cost_within_year: dollars(800),
        ..paid
    };
    assert_eq!(
        weighings::household_stops(&spent),
        Ok(Stoppage::Works),
        "with the fund spent it goes back"
    );
}

#[test]
fn the_cost_of_a_period_is_never_below_nothing() {
    let overpaid = HouseholdWeighing {
        fund_pay: dollars(5_000),
        cost_within_year: dollars(2_079),
        ..weighing()
    };
    assert_eq!(
        weighings::household_stops(&overpaid),
        Ok(Stoppage::Stops),
        "a fund that pays more than its pay makes the period cost nothing, not a gain"
    );
}

#[test]
fn a_weighing_that_overflows_is_refused() {
    let huge = HouseholdWeighing {
        rise: Currency::from_micro_units(i128::MAX),
        ..weighing()
    };
    assert_eq!(
        weighings::household_stops(&huge),
        Err(PayFightError::Arithmetic)
    );
}

#[test]
fn a_national_pay_step_is_250_basis_points_of_the_wage_rounded_down() {
    assert_eq!(
        weighings::national_pay_step(dollars(10)),
        Ok(Currency::from_micro_units(250_000))
    );
    assert_eq!(
        weighings::national_pay_step(dollars(11)),
        Ok(Currency::from_micro_units(275_000))
    );
    assert_eq!(
        weighings::national_pay_step(Currency::from_micro_units(39)),
        Ok(Currency::from_micro_units(0))
    );
}

#[test]
fn the_hours_an_ask_is_priced_on_are_the_mean_rounded_up_and_none_without_any() {
    assert_eq!(weighings::mean_hours(&[]), Ok(None), "no unstruck period");
    assert_eq!(
        weighings::mean_hours(&[0, 0, 0]),
        Ok(None),
        "no hour worked"
    );
    assert_eq!(
        weighings::mean_hours(&[10, 0, 0]),
        Ok(Some(4)),
        "10 / 3 rounded up"
    );
    assert_eq!(weighings::mean_hours(&[1, 0, 0, 0]), Ok(Some(1)));
    assert_eq!(weighings::mean_hours(&[13; 13]), Ok(Some(13)));
    assert_eq!(
        weighings::mean_hours(&[u64::MAX, u64::MAX]),
        Ok(Some(u64::MAX)),
        "the sum is exact past u64"
    );
}

/// ADR363 R3 (the Director's ruling of 2026-12-15): an owner who works in the business cannot be struck, so where
/// part of a workplace's hours are its owners' and their families', a stoppage of its waged people costs the
/// employer the waged part of what PF7 reads, by hours on the rolls, rounded down.
#[test]
fn a_stoppage_costs_the_waged_part_of_the_hours_where_the_owner_works_too() {
    // Wayne's household enterprise in ADR349's reading: 34,880 waged hours of 9,374,880, a cost of $308.1 million.
    assert_eq!(
        weighings::waged_part_of_cost(dollars(308_100_000), 34_880, 9_374_880),
        Ok(Currency::from_micro_units(1_146_310_992_780))
    );
    assert_eq!(
        weighings::waged_part_of_cost(dollars(300), 10, 40),
        Ok(dollars(75))
    );
    assert_eq!(
        weighings::waged_part_of_cost(dollars(100), 1, 3),
        Ok(Currency::from_micro_units(33_333_333)),
        "rounded down"
    );
}

#[test]
fn a_stoppage_where_every_hour_is_waged_costs_what_pf7_reads() {
    assert_eq!(
        weighings::waged_part_of_cost(dollars(300), 40, 40),
        Ok(dollars(300))
    );
    assert_eq!(
        weighings::waged_part_of_cost(dollars(300), 0, 0),
        Ok(dollars(300)),
        "no hours on the rolls: nothing to part the cost by"
    );
    assert_eq!(
        weighings::waged_part_of_cost(dollars(300), 0, 40),
        Ok(dollars(0)),
        "no waged hour there: nothing a stoppage of waged people costs"
    );
    assert_eq!(
        weighings::waged_part_of_cost(Currency::from_micro_units(i128::MAX), 2, 3),
        Err(PayFightError::Arithmetic)
    );
}

/// The Director's card of 2026-12-15 18:27Z, "Count the actual profit drop", with ADR363 R3.3 settled on
/// 2026-12-17: the struck close counts the actual fall of the period's profit, once, so the forecast's L is the
/// part of the usual profit the waged hours make, which is the fall it expects while the owners keep working.
#[test]
fn the_forecast_reads_a_full_stoppage_as_the_struck_close_will_count_it() {
    // Wayne's household enterprise in ADR349's reading: 34,880 waged hours of 9,374,880 and a mean profit of
    // $308.1 million. The helpers' hours make $1,146,310.99 of it, and that is what their stoppage stops.
    let unstruck = [dollars(308_100_000); 4];
    let l = weighings::full_stoppage_cost(&unstruck, dollars(0), 34_880, 9_374_880);
    assert_eq!(l, Ok(Currency::from_micro_units(1_146_310_992_780)));
    // The same figures at the struck close: the profit the forecast expects, counted as PF7 counts it.
    let stopped = weighings::waged_part_of_cost(dollars(308_100_000), 34_880, 9_374_880)
        .expect("the waged part");
    let profit = dollars(308_100_000)
        .checked_sub(stopped)
        .expect("a small sum");
    assert_eq!(weighings::struck_period_cost(&unstruck, profit), l);
    assert_eq!(
        weighings::full_stoppage_cost(&[dollars(100)], dollars(0), 1, 3),
        Ok(Currency::from_micro_units(33_333_333)),
        "a third of $100, rounded down, applied once"
    );
}

#[test]
fn the_forecast_reads_a_full_stoppage_as_no_profit_where_every_hour_is_waged() {
    let unstruck = [dollars(200), dollars(400)];
    assert_eq!(
        weighings::full_stoppage_cost(&unstruck, dollars(0), 40, 40),
        Ok(dollars(300)),
        "L is the mean of the unstruck periods' profit"
    );
    assert_eq!(
        weighings::full_stoppage_cost(&unstruck, dollars(0), 0, 0),
        Ok(dollars(300)),
        "no hours on the rolls: nothing to part the cost by"
    );
    assert_eq!(
        weighings::full_stoppage_cost(&unstruck, dollars(0), 0, 40),
        Ok(dollars(0)),
        "no waged hour there: a stoppage of waged people stops nothing"
    );
    assert_eq!(
        weighings::full_stoppage_cost(&[dollars(-200), dollars(-400)], dollars(0), 10, 40),
        Ok(dollars(0)),
        "a workplace that makes a loss has no profit to stop"
    );
    assert_eq!(
        weighings::full_stoppage_cost(&[], dollars(0), 10, 40),
        Ok(dollars(0))
    );
    assert_eq!(
        weighings::full_stoppage_cost(&[Currency::from_micro_units(i128::MAX)], dollars(0), 2, 3),
        Err(PayFightError::Arithmetic)
    );
}

/// The forecast's two readings of a struck period are profits the struck close's own count turns into costs: a full
/// stoppage's profit costs L, and the usual profit, which premise 3's second way sets for a period with only some
/// hours withheld, costs nothing (ADR349 R5, R9).
#[test]
fn the_forecast_s_profits_cost_what_the_struck_close_counts() {
    for (unstruck, waged, all) in [
        (vec![dollars(308_100_000); 4], 34_880, 9_374_880),
        (vec![dollars(200), dollars(400)], 40, 40),
        (vec![dollars(200), dollars(400)], 0, 40),
        (vec![dollars(-200), dollars(-400)], 10, 40),
        (vec![], 10, 40),
    ] {
        let stopped =
            weighings::full_stoppage_profit(&unstruck, dollars(0), waged, all).expect("a profit");
        assert_eq!(
            weighings::struck_period_cost(&unstruck, stopped),
            weighings::full_stoppage_cost(&unstruck, dollars(0), waged, all),
            "{unstruck:?}, {waged} of {all} hours waged"
        );
        let usual = weighings::usual_profit(&unstruck).expect("a profit");
        assert_eq!(
            weighings::struck_period_cost(&unstruck, usual),
            Ok(dollars(0)),
            "{unstruck:?}: the usual profit costs nothing"
        );
    }
    assert_eq!(
        weighings::full_stoppage_profit(&[dollars(300)], dollars(0), 10, 40),
        Ok(dollars(225)),
        "the owners' three quarters of the hours keep making their part"
    );
    assert_eq!(
        weighings::usual_profit(&[dollars(1), dollars(100), dollars(200)]),
        Ok(Currency::from_micro_units(100_333_333))
    );
}

/// A stopped workplace's machines age like running ones (ADR371) and carry nothing out in a product, so the struck
/// close books their wear as a cost, and the forecast counts it (ADR406).
#[test]
fn the_forecast_counts_the_wear_of_machines_a_stoppage_leaves_idle() {
    let unstruck = [dollars(200), dollars(400)];
    assert_eq!(
        weighings::full_stoppage_profit(&unstruck, dollars(120), 40, 40),
        Ok(dollars(-120)),
        "nobody at work: the machines' wear is all the period books"
    );
    assert_eq!(
        weighings::full_stoppage_cost(&unstruck, dollars(120), 40, 40),
        Ok(dollars(420))
    );
    assert_eq!(
        weighings::full_stoppage_cost(&unstruck, dollars(120), 10, 40),
        Ok(dollars(105)),
        "a quarter of the hours made a quarter of the profit and the wear"
    );
    // A workplace that loses $300 a period over a wear of $400 covers $100 of it by its sales.
    assert_eq!(
        weighings::full_stoppage_cost(&[dollars(-300)], dollars(400), 40, 40),
        Ok(dollars(100))
    );
    assert_eq!(
        weighings::full_stoppage_cost(&[dollars(-300)], dollars(200), 40, 40),
        Ok(dollars(0)),
        "one that loses more than its wear saves money by a stoppage"
    );
}

#[test]
fn a_maker_keeps_the_profit_on_what_it_sells_from_stock() {
    assert_eq!(
        StockCover::of(150, 100),
        StockCover(15_000),
        "a period and a half"
    );
    assert_eq!(
        StockCover::of(5, 0),
        StockCover(0),
        "nothing sold, nothing lost"
    );
    assert_eq!(weighings::waged_product(40, 40), Ok(10_000));
    assert_eq!(weighings::waged_product(10, 40), Ok(2_500));
    // Idle machines wear $120 whether or not the goods sold were made before the stoppage.
    let stopped = dollars(-120);
    let kept = |covered| weighings::profit_from_stock(stopped, dollars(300), covered);
    assert_eq!(kept(10_000), Ok(dollars(180)));
    assert_eq!(kept(5_000), Ok(dollars(30)));
    assert_eq!(kept(0), Ok(stopped));
    assert_eq!(
        weighings::profit_from_stock(stopped, dollars(-50), 10_000),
        Ok(stopped),
        "goods sold at a loss keep no profit"
    );
}
