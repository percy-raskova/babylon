use super::close;
use super::price::{self, Sale, Takings};
use super::{
    PlantHeldAbroad, PlantsAbroad, ShareLine, ShareLineId, ShareMarket, ShareMarketTerms,
    ShareMoveCause, INDEX_AT_OPENING,
};
use crate::{CompanyId, CorridorId, MaterialCircuitError, SiteId};
use babylon_kernel::currency::Currency;

const COMPANY: ShareLineId = ShareLineId::Company(CompanyId::from_bytes([1; 32]));
const REGION: ShareLineId = ShareLineId::PlantsAbroad(CorridorId::from_bytes([2; 32]));

fn dollars(amount: i128) -> Currency {
    Currency::from_micro_units(amount * 1_000_000)
}

/// Shares open at twenty years of profit, so what buyers ask is a round five per cent.
fn terms(trust_in_rise_ppm: u32) -> ShareMarketTerms {
    ShareMarketTerms {
        loan_rate_ppm: 40_000,
        opening_years: 20,
        trust_in_rise_ppm,
        most_over_profit_ppm: 2_000_000,
        least_of_books_ppm: 100_000,
        opens_at: 1,
        index_members: 2,
        plants_abroad: vec![],
    }
}

fn takings(sales: i128, costs: i128, books: i128) -> Takings {
    Takings {
        sales: dollars(sales),
        costs: dollars(costs),
        other: dollars(0),
        books: dollars(books),
    }
}

/// The line after each of `periods` in turn, the market open from the first.
fn play(terms: &ShareMarketTerms, id: ShareLineId, periods: &[Takings]) -> Vec<ShareLine> {
    let mut lines: Vec<ShareLine> = Vec::new();
    for (at, takings) in (1_u64..).zip(periods) {
        let line = price::after(terms, (id, lines.last()), takings, (at, Sale::Open(at)))
            .expect("the figures fit");
        lines.push(line);
    }
    lines
}

#[test]
fn a_steady_company_costs_its_profit_of_twenty_years() {
    // $1,000 a period is $13,000 a year, and twenty years of it are $260,000.
    let lines = play(
        &terms(1_000_000),
        COMPANY,
        &[takings(5_000, 4_000, 90_000); 30],
    );
    for line in &lines {
        assert_eq!(line.pace.profit(), Ok(dollars(13_000)));
        assert_eq!(line.price, dollars(260_000));
        assert_eq!(line.remembered, dollars(260_000));
    }
}

#[test]
fn a_company_that_loses_money_costs_a_tenth_of_its_books() {
    let lines = play(
        &terms(1_000_000),
        COMPANY,
        &[takings(3_000, 4_000, 90_000); 5],
    );
    assert_eq!(lines[0].pace.profit(), Ok(dollars(-13_000)));
    assert_eq!(lines[4].price, dollars(9_000));
}

#[test]
fn a_company_that_owes_more_than_it_owns_and_loses_money_costs_nothing() {
    let lines = play(&terms(1_000_000), COMPANY, &[takings(3_000, 4_000, -5); 3]);
    assert_eq!(lines[2].price, dollars(0));
}

#[test]
fn each_period_counts_one_part_in_thirteen_once_a_year_is_known() {
    let mut periods = vec![takings(5_000, 4_000, 90_000); 13];
    periods.push(takings(5_000, 2_700, 90_000));
    let lines = play(&terms(0), COMPANY, &periods);
    // $1,300 more in one period raises the yearly pace by $1,300 and the price by twenty times that.
    assert_eq!(lines[13].pace.profit(), Ok(dollars(14_300)));
    assert_eq!(lines[13].price, dollars(286_000));
}

/// A first price once stood on the losses of a game's first two turns: the company cost next to nothing, and thirty
/// times that at its first profit.
#[test]
fn a_loss_before_the_record_begins_is_no_part_of_a_first_price() {
    let terms = ShareMarketTerms {
        opens_at: 5,
        ..terms(1_000_000)
    };
    let (loss, year) = (takings(1_000, 4_000, 90_000), takings(5_000, 4_000, 90_000));
    let mut line: Option<ShareLine> = None;
    for (period, takings) in (1_u64..).zip([loss, loss, year, year, year]) {
        let sale = if period < terms.opens_at {
            Sale::NotOpen
        } else {
            Sale::Open(1)
        };
        let counted = close::recorded(&terms, period);
        line = Some(
            price::after(&terms, (COMPANY, line.as_ref()), &takings, (counted, sale))
                .expect("the figures fit"),
        );
    }
    let line = line.expect("five closes");
    assert_eq!(line.pace.profit(), Ok(dollars(13_000)));
    assert_eq!(line.price, dollars(260_000));
    // A market that opens at its third close or sooner counts from the first.
    for opens_at in 1..=3 {
        let early = ShareMarketTerms {
            opens_at,
            ..terms.clone()
        };
        assert_eq!(close::recorded(&early, 1), 1);
        assert_eq!(close::recorded(&early, 4), 4);
    }
}

/// A company whose profit doubles for good after two steady years.
fn doubled(trust: u32) -> Vec<Currency> {
    let mut periods = vec![takings(5_000, 4_000, 90_000); 26];
    periods.extend([takings(6_000, 4_000, 90_000); 78]);
    play(&terms(trust), COMPANY, &periods)
        .iter()
        .map(|line| line.price)
        .collect()
}

#[test]
fn without_trust_in_a_rise_a_price_never_passes_what_profit_bears() {
    let prices = doubled(0);
    assert!(prices.windows(2).all(|w| w[0] <= w[1]));
    assert!(*prices.last().expect("prices") <= dollars(520_000));
}

#[test]
fn with_trust_a_rise_runs_past_what_profit_bears_and_breaks_by_itself() {
    let prices = doubled(1_000_000);
    let bears = dollars(520_000);
    let top = prices.iter().copied().max().expect("prices");
    let at = prices
        .iter()
        .position(|&price| price == top)
        .expect("the top");
    assert!(top > bears, "the rise overshoots");
    let low = prices[at..].iter().copied().min().expect("what follows");
    assert!(low < bears, "the break falls under what profit bears");
    let last = prices.last().expect("prices").micro_units();
    let gap = (last - bears.micro_units()).abs() * 100 / bears.micro_units();
    assert!(
        gap < 5,
        "with nothing new the price settles, {gap} per cent off"
    );
}

/// A company that lost money for two years and then earns well: its price leaps, its year's average stays far behind,
/// and hope alone would make many times of it what its profit bears.
#[test]
fn hope_never_makes_more_than_twice_or_less_than_half_of_what_profit_bears() {
    let mut periods = vec![takings(3_000, 4_000, 90_000); 26];
    periods.extend([takings(6_000, 4_000, 90_000); 13]);
    periods.extend([takings(3_000, 4_000, 90_000); 26]);
    let parts = |most: u32| {
        let mut terms = terms(1_000_000);
        terms.most_over_profit_ppm = most;
        play(&terms, COMPANY, &periods)
            .iter()
            .map(|line| {
                let bears = price::plain(&terms, &line.pace, line.books).expect("the figures fit");
                line.price.micro_units() * 100 / bears.micro_units()
            })
            .collect::<Vec<_>>()
    };
    let (free, held) = (parts(100_000_000), parts(2_000_000));
    assert!(
        free.iter().max() > Some(&300),
        "without a limit it runs away: {free:?}"
    );
    assert!(free.iter().min() < Some(&50), "{free:?}");
    assert_eq!(held.iter().max(), Some(&200));
    assert_eq!(held.iter().min(), Some(&50));
}

#[test]
fn before_the_market_opens_a_line_has_a_record_and_no_price() {
    let line = price::after(
        &terms(1_000_000),
        (COMPANY, None),
        &takings(5_000, 4_000, 90_000),
        (1, Sale::NotOpen),
    )
    .expect("the figures fit");
    assert_eq!(line.pace.profit(), Ok(dollars(13_000)));
    assert_eq!((line.price, line.remembered), (dollars(0), dollars(0)));
}

#[test]
fn a_region_that_breaks_away_costs_nothing_that_period_and_its_price_again_when_it_is_back() {
    let terms = terms(1_000_000);
    let year = takings(5_000, 4_000, 90_000);
    let steady = play(&terms, REGION, &[year; 13]).pop().expect("a line");
    let step = |before: &ShareLine, sale| {
        price::after(&terms, (REGION, Some(before)), &year, (14, sale)).expect("the figures fit")
    };
    let gone = step(&steady, Sale::CutOff);
    assert_eq!(gone.price, dollars(0));
    let moved = price::moved_by(&terms, &steady, &gone).expect("a move");
    assert_eq!(moved.cause, Some(ShareMoveCause::BrokeAway));
    assert_eq!(moved.change_ppm, Some(-1_000_000));
    let back = step(&gone, Sale::Open(15));
    assert_eq!(back.price, dollars(260_000));
    let moved = price::moved_by(&terms, &gone, &back).expect("a move");
    assert_eq!(moved.cause, Some(ShareMoveCause::CameBack));
    assert_eq!(moved.change_ppm, None);
}

#[test]
fn a_move_names_what_moved_the_price_most() {
    let mut periods = vec![takings(5_000, 4_000, 90_000); 13];
    let cases = [
        (takings(3_000, 3_500, 90_000), ShareMoveCause::SoldLess),
        (takings(5_100, 5_500, 90_000), ShareMoveCause::CostsUp),
        (takings(7_000, 4_100, 90_000), ShareMoveCause::SoldMore),
        (takings(5_000, 3_100, 90_000), ShareMoveCause::CostsDown),
    ];
    for (last, cause) in cases {
        periods.truncate(13);
        periods.push(last);
        let terms = terms(1_000_000);
        let lines = play(&terms, COMPANY, &periods);
        let moved = price::moved_by(&terms, &lines[12], &lines[13]).expect("a move");
        assert_eq!(moved.cause, Some(cause));
        // The period after brings nothing new but the last year's move, which buyers count on.
        periods.push(takings(5_000, 4_000, 90_000));
        let lines = play(&terms, COMPANY, &periods);
        let after = price::moved_by(&terms, &lines[13], &lines[14]).expect("a move");
        assert!(matches!(
            after.cause,
            Some(ShareMoveCause::PriceRising | ShareMoveCause::PriceFalling)
        ));
    }
    let still = play(&terms(1_000_000), COMPANY, &periods[..2]);
    let moved = price::moved_by(&terms(1_000_000), &still[0], &still[1]).expect("a move");
    assert_eq!(moved.cause, None);
}

fn line(tag: u8, price: i128) -> ShareLine {
    let mut line = play(&terms(0), COMPANY, &[takings(5_000, 4_000, 90_000)])
        .pop()
        .expect("a line");
    line.id = ShareLineId::Company(CompanyId::from_bytes([tag; 32]));
    line.price = dollars(price);
    line
}

#[test]
fn the_index_opens_at_ten_thousand_and_follows_the_dearest_of_the_close_before() {
    let terms = terms(0);
    let opening = vec![line(1, 100), line(2, 300), line(3, 200)];
    let index = price::index_after(&terms, None, &opening).expect("the figures fit");
    assert_eq!(index, INDEX_AT_OPENING);
    let before = ShareMarket {
        index,
        lines: opening,
    };
    // The third company is not in an index of two, so its tenfold rise doesn't count this close.
    let now = vec![line(1, 1_000), line(2, 450), line(3, 300)];
    let index = price::index_after(&terms, Some(&before), &now).expect("the figures fit");
    assert_eq!(index, INDEX_AT_OPENING * 3 / 2);
    // From this close on it's the dearest of the three, and its fall does.
    let before = ShareMarket { index, lines: now };
    let next = vec![line(1, 275), line(2, 450), line(3, 9_000)];
    let index = price::index_after(&terms, Some(&before), &next).expect("the figures fit");
    assert_eq!(index, INDEX_AT_OPENING * 3 / 4);
}

/// The index is the sum of its companies: what each gave it over a close sums to the whole move, and the index stands
/// to the one before as what all their shares cost now stands to what they cost then, to the last millionth of a
/// point. A company it does not count gives it nothing.
#[test]
fn the_index_moves_by_the_sum_of_what_each_of_its_companies_gave_it() {
    let terms = ShareMarketTerms {
        index_members: 3,
        ..terms(0)
    };
    let mut index = INDEX_AT_OPENING;
    let mut lines: Vec<_> = (1_u8..=5)
        .map(|tag| line(tag, 7 + 13 * i128::from(tag)))
        .collect();
    for close in 1_i128..=40 {
        let before = ShareMarket {
            index,
            lines: lines.clone(),
        };
        for (at, line) in (1_i128..).zip(&mut lines) {
            // Each company rises and falls at a pace of its own.
            let price = line.price.micro_units() * (90 + (close * at * 7) % 23) / 100 + at;
            line.price = Currency::from_micro_units(price);
        }
        let members = price::index_members(&terms, Some(&before)).expect("the figures fit");
        let points = price::index_points(&terms, Some(&before), &lines).expect("the figures fit");
        index = price::index_after(&terms, Some(&before), &lines).expect("the figures fit");
        let given: i64 = points.iter().map(|(_, part)| part).sum();
        assert_eq!(
            i128::from(index) - i128::from(before.index),
            i128::from(given)
        );
        assert_eq!(points.len(), 3);
        let of = |lines: &[ShareLine]| -> i128 {
            lines
                .iter()
                .filter(|line| members.iter().any(|member| member.id == line.id))
                .map(|line| line.price.micro_units())
                .sum()
        };
        let (was, is) = (of(&before.lines), of(&lines));
        assert_eq!(
            i128::from(index),
            i128::from(before.index) * is / was,
            "close {close}"
        );
    }
    assert_eq!(price::index_points(&terms, None, &lines), Ok(Vec::new()));
}

/// What moved a price sums to its change, to the last millionth of a dollar, whatever moved it.
#[test]
fn the_parts_of_a_move_sum_to_the_change_of_the_price() {
    let terms = terms(1_000_000);
    let periods: Vec<_> = (1_i128..=60)
        .map(|at| Takings {
            other: Currency::from_micro_units(at * at * 77_777_777 - 90_000_000_001),
            ..takings(
                5_000 + (at * 331) % 700,
                4_000 + (at * 997) % 1_900,
                90_000 - at * 701,
            )
        })
        .collect();
    let lines = play(&terms, COMPANY, &periods);
    let mut stood_on_books = 0;
    for pair in lines.windows(2) {
        let moved = price::moved_by(&terms, &pair[0], &pair[1]).expect("a move");
        let sum: i128 = moved
            .parts
            .all()
            .iter()
            .map(|part| part.micro_units())
            .sum();
        assert_eq!(sum, moved.change.micro_units());
        stood_on_books += usize::from(moved.parts.sold_off.micro_units().abs() > 1_000);
    }
    assert!(
        stood_on_books > 0,
        "a price that stands on what the plants would fetch is among them"
    );
}

#[test]
fn a_region_that_breaks_away_takes_its_whole_price_and_brings_it_back() {
    let terms = terms(1_000_000);
    let steady = takings(5_000, 4_000, 90_000);
    let before = play(&terms, REGION, &[steady; 3]).pop().expect("a line");
    let gone = price::after(&terms, (REGION, Some(&before)), &steady, (4, Sale::CutOff))
        .expect("the figures fit");
    let back = price::after(&terms, (REGION, Some(&gone)), &steady, (5, Sale::Open(5)))
        .expect("the figures fit");
    for (from, to) in [(&before, &gone), (&gone, &back)] {
        let moved = price::moved_by(&terms, from, to).expect("a move");
        assert_eq!(moved.parts.region, moved.change);
        let sum: i128 = moved
            .parts
            .all()
            .iter()
            .map(|part| part.micro_units())
            .sum();
        assert_eq!(sum, moved.change.micro_units());
    }
}

#[test]
fn terms_the_rule_cannot_read_are_refused() {
    let sound = terms(1_000_000);
    assert_eq!(super::validate_terms(&sound), Ok(()));
    let plant = |site: u8, shares, of| PlantHeldAbroad {
        site: SiteId::from_bytes([site; 32]),
        shares,
        of,
    };
    let region = |lane: u8, plants| PlantsAbroad {
        lane: CorridorId::from_bytes([lane; 32]),
        plants,
    };
    let held = |plants_abroad| ShareMarketTerms {
        plants_abroad,
        ..terms(0)
    };
    assert_eq!(
        super::validate_terms(&held(vec![region(
            1,
            vec![plant(1, 2, 10), plant(2, 10, 10)]
        )])),
        Ok(())
    );
    let refused = [
        ShareMarketTerms {
            opening_years: 0,
            ..sound.clone()
        },
        // A loan that earns what a share does leaves nothing for the risk.
        ShareMarketTerms {
            loan_rate_ppm: 50_000,
            ..sound.clone()
        },
        ShareMarketTerms {
            trust_in_rise_ppm: 1_000_001,
            ..sound.clone()
        },
        // A limit under what profit bears would leave no price at all.
        ShareMarketTerms {
            most_over_profit_ppm: 999_999,
            ..sound.clone()
        },
        ShareMarketTerms {
            index_members: 0,
            ..sound
        },
        held(vec![region(1, vec![])]),
        held(vec![region(1, vec![plant(1, 11, 10)])]),
        held(vec![region(1, vec![plant(2, 1, 10), plant(1, 1, 10)])]),
        held(vec![
            region(2, vec![plant(1, 1, 10)]),
            region(1, vec![plant(1, 1, 10)]),
        ]),
    ];
    for terms in refused {
        assert_eq!(
            super::validate_terms(&terms),
            Err(MaterialCircuitError::ShareMarketInvariant),
            "{terms:?}"
        );
    }
}

#[test]
fn a_market_no_close_could_leave_is_refused() {
    let mut terms = terms(0);
    terms.opens_at = 3;
    let mut lines = vec![line(1, 0), line(2, 0)];
    for line in &mut lines {
        line.remembered = dollars(0);
    }
    let market = |index, lines: &[ShareLine]| ShareMarket {
        index,
        lines: lines.to_vec(),
    };
    let check =
        |market: Option<&ShareMarket>, period| super::validate(Some(&terms), market, period);
    let refused = Err(MaterialCircuitError::ShareMarketInvariant);
    assert_eq!(check(None, 1), Ok(()));
    assert_eq!(check(None, 2), refused);
    let waiting = market(0, &lines);
    assert_eq!(check(Some(&waiting), 2), Ok(()));
    assert_eq!(check(Some(&waiting), 3), Ok(()));
    assert_eq!(check(Some(&waiting), 4), refused, "open, and no index");
    let open = market(INDEX_AT_OPENING, &[line(1, 5), line(2, 7)]);
    assert_eq!(check(Some(&open), 4), Ok(()));
    assert_eq!(check(Some(&open), 3), refused, "a price before the opening");
    let doubled = market(INDEX_AT_OPENING, &[line(1, 5), line(1, 7)]);
    assert_eq!(check(Some(&doubled), 4), refused);
    assert_eq!(super::validate(None, Some(&open), 4), refused);
    assert_eq!(super::validate(None, None, 4), Ok(()));
}
