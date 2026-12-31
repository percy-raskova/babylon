//! What a reading of the share market says in words, with arithmetic alone.

use std::cmp::{Ordering, Reverse};

use babylon_interface::theme::ColorToken;
use babylon_persistence::money_journal::{
    ShareLineKind, ShareMarketReading, ShareQuote, ShareReason, Walkout,
};

use super::hour::HourGets;
use crate::atlas::CountyAtlas;
use crate::human_numbers;
use crate::observer_map3d::money_map::rail;

/// Why nothing has a price before the market opens.
pub(super) const NO_PRICE_YET: &str =
    "No shares have a price yet. Prices start in period 5, once buyers have seen a few periods of sales and costs.";

/// Money at a glance, in as few letters as a table has room for: "$24.8tn", "$643bn", "$3.2m".
pub(crate) fn dollars(micros: i128) -> String {
    const MILLION: u128 = 1_000_000 * 1_000_000;
    let amount = micros.unsigned_abs();
    let sign = if micros < 0 { "-" } else { "" };
    // A sum that would round to a thousand of a unit is told as one of the next.
    let (unit, word) = match amount {
        0..999_500_000_000 => return human_numbers::currency_at_a_glance(micros),
        999_500_000_000..999_500_000_000_000 => (MILLION, "m"),
        999_500_000_000_000..999_500_000_000_000_000 => (1_000 * MILLION, "bn"),
        _ => (1_000_000 * MILLION, "tn"),
    };
    let tenths = (10 * (amount / unit)) + (10 * (amount % unit) + unit / 2) / unit;
    if tenths < 1_000 && !tenths.is_multiple_of(10) {
        format!("{sign}${}.{}{word}", tenths / 10, tenths % 10)
    } else {
        format!(
            "{sign}${}{word}",
            human_numbers::grouped((amount + unit / 2) / unit)
        )
    }
}

/// An index in whole points.
pub(crate) fn points(micropoints: u64) -> String {
    human_numbers::grouped((u128::from(micropoints) + 500_000) / 1_000_000)
}

/// A yearly rate from parts per million: "4.21%".
pub(super) fn rate(ppm: u32) -> String {
    let hundredths = (ppm + 50) / 100;
    format!("{}.{:02}%", hundredths / 100, hundredths % 100)
}

/// How much a figure moved over a close, in thousandths; `None` where there is nothing to compare.
fn move_permille(before: i128, now: i128) -> Option<i128> {
    if before <= 0 {
        return None;
    }
    let by = 1_000 * (now - before);
    Some((2 * by + before * by.signum()) / (2 * before))
}

/// A move as it is written: which way, by how much, and in which ink. A fall is the only one in red.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Moved {
    pub(crate) words: String,
    pub(crate) ink: ColorToken,
}

pub(super) fn moved(before: Option<i128>, now: i128) -> Moved {
    let Some(permille) = before.and_then(|before| move_permille(before, now)) else {
        return Moved {
            words: String::new(),
            ink: ColorToken::InkMuted,
        };
    };
    let size = permille.unsigned_abs();
    let amount = format!("{}.{}%", human_numbers::grouped(size / 10), size % 10);
    let (words, ink) = match permille.signum() {
        1 => (format!("▲ {amount}"), ColorToken::Ink),
        -1 => (format!("▼ {amount}"), ColorToken::CrimsonInk),
        _ => (amount, ColorToken::InkMuted),
    };
    Moved { words, ink }
}

impl Moved {
    pub(crate) fn of(line: &ShareQuote) -> Self {
        moved(line.price_before, line.price)
    }

    /// The index over its last close.
    pub(crate) fn of_index(reading: &ShareMarketReading) -> Self {
        let [.., before, now] = reading.history.as_slice() else {
            return moved(None, 0);
        };
        moved(Some(i128::from(before.index)), i128::from(now.index))
    }
}

/// The name of a line: the company's as the save has it, or the region that its plants stand in.
pub(crate) fn name(line: &ShareQuote) -> String {
    match line.kind {
        ShareLineKind::Company(_) => line.name.clone(),
        ShareLineKind::PlantsAbroad(region) => {
            format!("US-owned plants, {}", rail::region_in_words(region))
        }
    }
}

/// The trade of a company, which its name opens with. The US-owned plants of a region are in many trades.
pub(super) fn trade(line: &ShareQuote) -> Option<&str> {
    match line.kind {
        ShareLineKind::Company(_) => line.name.split(" · ").next(),
        ShareLineKind::PlantsAbroad(_) => None,
    }
}

/// The name of a company on the strip, where a trade that takes in two goes by the first of them.
pub(crate) fn short_name(line: &ShareQuote) -> String {
    let name = name(line);
    let Some((trade, place)) = name.split_once(" · ") else {
        return name;
    };
    let first = trade.split(['/', ',']).next().unwrap_or(trade);
    let first = first.split(" and ").next().unwrap_or(first);
    format!("{first} · {place}")
}

/// What moved a price, in the two words the strip has room for. The page says it in [`why`].
pub(super) const fn why_short(reason: Option<ShareReason>) -> &'static str {
    match reason {
        Some(ShareReason::OtherGains) => "other gains",
        Some(ShareReason::OtherLosses) => "other losses",
        Some(ShareReason::PriceRising) => "hope rose",
        Some(ShareReason::PriceFalling) => "hope fell",
        told => why(told),
    }
}

/// What moved a price, in a few words.
pub(super) const fn why(reason: Option<ShareReason>) -> &'static str {
    match reason {
        None => "",
        Some(ShareReason::Strike) => "crews are out",
        Some(ShareReason::SoldMore) => "sold more",
        Some(ShareReason::SoldLess) => "sold less",
        Some(ShareReason::CostsDown) => "costs fell",
        Some(ShareReason::CostsUp) => "costs rose",
        Some(ShareReason::OtherGains) => "taxes and bad bills fell",
        Some(ShareReason::OtherLosses) => "taxes and bad bills rose",
        Some(ShareReason::PriceRising) => "buyers expect more",
        Some(ShareReason::PriceFalling) => "buyers expect less",
        Some(ShareReason::BrokeAway) => "broke away",
        Some(ShareReason::CameBack) => "can be sold again",
    }
}

/// What a year at the present pace leaves of what the line sold.
pub(super) const fn yearly_profit(line: &ShareQuote) -> i128 {
    line.yearly_sales - line.yearly_costs + line.yearly_other
}

/// The profit in an hour of the line's crews, worked or withheld, in millionths of a dollar; `None` where nobody works.
/// It is what an hour that they keep for themselves takes from its owners.
pub(super) fn profit_an_hour(line: &ShareQuote) -> Option<i128> {
    let hours = i128::from(line.crew_hours);
    (hours > 0).then(|| line.profit / hours)
}

/// What an hour of work makes the owners over some companies: all of their profit over all of the hours, so a large
/// company weighs as much as its crews do.
pub(super) fn profit_an_hour_of<'a>(lines: impl Iterator<Item = &'a ShareQuote>) -> Option<i128> {
    let (mut profit, mut hours) = (0_i128, 0_i128);
    for line in lines {
        profit += line.profit;
        hours += i128::from(line.crew_hours);
    }
    (hours > 0).then(|| profit / hours)
}

/// What a year's profit is of the price, in tenths of a percent; `None` where there is no price or no profit.
pub(super) fn yields(profit: i128, price: i128) -> Option<String> {
    let permille = (profit > 0 && price > 0).then(|| (1_000 * profit + price / 2) / price)?;
    Some(format!("{}.{}%", permille / 10, permille % 10))
}

/// The lines the strip names, `room` of them: a line whose crews are out first, then the ones that moved most, out of
/// the companies the index counts.
pub(super) fn movers(reading: &ShareMarketReading, room: usize) -> Vec<&ShareQuote> {
    let mut lines: Vec<(&ShareQuote, i128)> = reading
        .lines
        .iter()
        .filter(|line| matches!(line.kind, ShareLineKind::Company(_)))
        .take(reading.index_members)
        .filter_map(|line| Some((line, move_permille(line.price_before?, line.price)?)))
        .filter(|(_, permille)| *permille != 0)
        .collect();
    lines.sort_by_key(|(line, permille)| {
        (
            line.reason != Some(ShareReason::Strike),
            Reverse(permille.unsigned_abs()),
        )
    });
    lines.into_iter().take(room).map(|(line, _)| line).collect()
}

/// How the page's table is sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Order {
    #[default]
    Dearest,
    MovedMost,
    /// By the profit in an hour of the crews' work: where a strike costs the owners most for each hour of it.
    MostAnHour,
    /// By the dollars that an hour of its work gets: where prices bring the most of other people's work.
    GetsMost,
}

impl Order {
    /// Every line in this order.
    pub(super) fn sort<'a>(
        self,
        reading: &'a ShareMarketReading,
        gets: &HourGets,
    ) -> Vec<&'a ShareQuote> {
        let mut lines: Vec<&ShareQuote> = reading.lines.iter().collect();
        match self {
            Self::Dearest => {}
            Self::MovedMost => lines.sort_by_key(|line| {
                let by = line
                    .price_before
                    .and_then(|before| move_permille(before, line.price));
                Reverse(by.map(i128::unsigned_abs))
            }),
            Self::MostAnHour => lines.sort_by_key(|line| Reverse(profit_an_hour(line))),
            Self::GetsMost => lines.sort_by_key(|line| Reverse(gets.at(line.kind))),
        }
        lines
    }
}

fn walked_out(walkout: &Walkout, atlas: Option<&CountyAtlas>) -> String {
    let hours = |hours: u64| human_numbers::grouped(hours.into());
    let place = atlas.map(|atlas| rail::location(Some(&walkout.place.to_string()), atlas));
    let crews = match (place, walkout.workplaces) {
        (Some(place), 0 | 1) => format!("Crews in {place}"),
        (Some(place), 2) => format!("Crews in {place} and at 1 more workplace"),
        (Some(place), more) => format!(
            "Crews in {place} and at {} more workplaces",
            human_numbers::grouped(u128::from(more) - 1)
        ),
        (None, 0 | 1) => "Crews at 1 workplace".to_owned(),
        (None, all) => format!(
            "Crews at {} workplaces",
            human_numbers::grouped(u128::from(all))
        ),
    };
    format!(
        "{crews} withheld {} of its {} hours of work.",
        hours(walkout.hours),
        hours(walkout.of)
    )
}

/// What moved a line's price this period, in one or two sentences, and a walkout by its place and its hours.
pub(super) fn story(line: &ShareQuote, atlas: Option<&CountyAtlas>) -> String {
    let Moved { words, .. } = Moved::of(line);
    let amount = words.trim_start_matches(['▲', '▼', ' ']);
    let went = match line.price_before.map(|before| line.price.cmp(&before)) {
        None => return "Its first price has been set. The next close can move it.".to_owned(),
        Some(Ordering::Equal) => "Its price stood still".to_owned(),
        Some(Ordering::Greater) => format!("It rose {amount}"),
        Some(Ordering::Less) => format!("It fell {amount}"),
    };
    let out = line
        .walkout
        .as_ref()
        .map(|walkout| walked_out(walkout, atlas));
    let because = match line.reason {
        None => "",
        Some(ShareReason::Strike) => {
            let out = out.unwrap_or_default();
            return format!(
                "{went}. {out} That is the larger part of what it did not sell, and buyers now count on less profit."
            );
        }
        Some(ShareReason::SoldMore) => ", mostly because it sold more",
        Some(ShareReason::SoldLess) => ", mostly because it sold less",
        Some(ShareReason::CostsDown) => ", mostly because its costs fell",
        Some(ShareReason::CostsUp) => ", mostly because its costs rose",
        Some(ShareReason::OtherGains) => {
            ", mostly because it lost less to taxes and to bills nobody paid"
        }
        Some(ShareReason::OtherLosses) => {
            ", mostly because it lost more to taxes and to bills nobody paid"
        }
        Some(ShareReason::PriceRising) => ", mostly because buyers count on the past year's rise",
        Some(ShareReason::PriceFalling) => {
            ", mostly because buyers no longer count on as much of a rise"
        }
        Some(ShareReason::BrokeAway) => {
            " to nothing: the region broke away, and nobody pays for a plant there"
        }
        Some(ShareReason::CameBack) => ": plants in the region can be sold again",
    };
    match out {
        Some(out) => format!("{went}{because}. {out}"),
        None => format!("{went}{because}."),
    }
}

/// What the line owns less what it owes, against what its shares cost.
pub(super) fn against_the_books(line: &ShareQuote) -> String {
    let (books, price) = (line.books, line.price);
    if price <= 0 {
        return format!("On its books it owns {} more than it owes.", dollars(books));
    }
    if books <= 0 {
        return format!(
            "On its books it owes {} more than it owns. Buyers pay for the profit alone.",
            dollars(-books)
        );
    }
    let tenths = (10 * price + books / 2) / books;
    format!(
        "{} on its books, less what it owes. The shares cost {}.{} times that.",
        dollars(books),
        tenths / 10,
        tenths % 10
    )
}

/// What the line took in and paid out this period, and what a year at its pace leaves.
pub(super) fn turn(line: &ShareQuote) -> String {
    let year = match yields(yearly_profit(line), line.price) {
        Some(share) => format!(
            "At the pace of the past year it makes {} a year, {share} of what its shares cost.",
            dollars(yearly_profit(line))
        ),
        None => format!(
            "At the pace of the past year it loses {} a year.",
            dollars(-yearly_profit(line))
        ),
    };
    match &line.turn {
        Some(turn) => format!(
            "This period it sold {}, made a profit of {} and paid its owners {}. {year}",
            dollars(turn.sales),
            dollars(turn.profit),
            dollars(turn.paid_out)
        ),
        None => year,
    }
}

/// Test support: a small share market.
#[cfg(test)]
pub(crate) mod support {
    use babylon_kernel::economic_location::ForeignCounterpart;
    use babylon_persistence::money_journal::{CompanyTurn, ShareIndex, ShareMoved};

    use super::*;

    pub(in super::super) const BILLION: i128 = 1_000_000_000 * 1_000_000;

    pub(in super::super) fn quote(id: u8, name: &str, before: i128, price: i128) -> ShareQuote {
        ShareQuote {
            kind: ShareLineKind::Company([id; 32]),
            name: name.to_owned(),
            books: 40 * BILLION,
            yearly_sales: 90 * BILLION,
            yearly_costs: 84 * BILLION,
            yearly_other: 0,
            price: price * BILLION,
            price_before: Some(before * BILLION),
            profit: BILLION / 2,
            crew_hours: 100_000_000,
            moved: ShareMoved {
                sales: (price - before) * BILLION,
                ..ShareMoved::default()
            },
            points: Some(0),
            reason: (before != price).then_some(if price > before {
                ShareReason::SoldMore
            } else {
                ShareReason::SoldLess
            }),
            walkout: None,
            turn: Some(CompanyTurn {
                sales: 7 * BILLION,
                profit: BILLION / 2,
                inside: 0,
                own: 0,
                paid_out: BILLION / 5,
            }),
        }
    }

    /// Fourteen companies and a region: Bread falls most, and Coal's crews are out.
    pub(crate) fn market() -> ShareMarketReading {
        let mut coal = quote(2, "Coal · National 1", 200, 190);
        coal.reason = Some(ShareReason::Strike);
        coal.walkout = Some(Walkout {
            hours: 61_000,
            of: 410_000,
            workplaces: 3,
            place: "county:26163".parse().expect("a place"),
        });
        coal.crew_hours = 410_000;
        let mut abroad = quote(99, "canada", 90, 91);
        abroad.kind = ShareLineKind::PlantsAbroad(ForeignCounterpart::Canada);
        abroad.turn = None;
        let mut lines = vec![
            quote(1, "Bread · National 1", 400, 300),
            coal,
            quote(3, "Linen · National 1", 150, 150),
            abroad,
        ];
        lines.extend((4..=14).map(|id| {
            quote(
                id,
                &format!("Trade {id}"),
                i128::from(80 - id),
                i128::from(82 - id),
            )
        }));
        ShareMarketReading {
            loan_rate_ppm: 42_100,
            index_members: 100,
            history: vec![
                ShareIndex {
                    period: 3,
                    index: 10_000_000_000,
                },
                ShareIndex {
                    period: 4,
                    index: 9_660_200_000,
                },
            ],
            lines,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::support::{self, BILLION};
    use super::*;

    #[test]
    fn the_first_prices_come_in_the_turn_that_the_words_name() {
        let game = include_str!("../../../../../content/scenarios/national-rebuilt/game.toml");
        let opens = game
            .lines()
            .find_map(|line| line.strip_prefix("opens_at = "))
            .expect("the turn the market opens");
        assert!(NO_PRICE_YET.contains(&format!("start in period {opens},")));
    }

    #[test]
    fn money_is_short_and_keeps_three_figures() {
        assert_eq!(dollars(24_843_597 * BILLION / 1_000), "$24.8tn");
        assert_eq!(dollars(643 * BILLION), "$643bn");
        assert_eq!(dollars(12 * BILLION + BILLION / 2), "$12.5bn");
        assert_eq!(dollars(5 * BILLION), "$5bn");
        assert_eq!(dollars(-3 * BILLION), "-$3bn");
        assert_eq!(dollars(999_600_000 * 1_000_000), "$1bn");
        assert_eq!(dollars(3_210_000 * 1_000_000), "$3.2m");
        assert_eq!(dollars(4_200 * 1_000_000), "$4,200");
        assert_eq!(points(9_660_200_000), "9,660");
        assert_eq!(rate(42_100), "4.21%");
    }

    #[test]
    fn on_the_strip_a_trade_goes_by_its_first_name() {
        let short = |name: &str| short_name(&support::quote(1, name, 1, 1));
        assert_eq!(
            short("Distribution/transport · Pacific"),
            "Distribution · Pacific"
        );
        assert_eq!(
            short("Leisure and hospitality · National 1"),
            "Leisure · National 1"
        );
        assert_eq!(
            short("Food · East North Central"),
            "Food · East North Central"
        );
        assert_eq!(short("Trade 13"), "Trade 13");
    }

    #[test]
    fn only_a_fall_is_red_and_a_price_that_stood_still_has_no_arrow() {
        let fell = moved(Some(400), 300);
        assert_eq!(
            (fell.words.as_str(), fell.ink),
            ("▼ 25.0%", ColorToken::CrimsonInk)
        );
        let rose = moved(Some(1_000), 1_014);
        assert_eq!((rose.words.as_str(), rose.ink), ("▲ 1.4%", ColorToken::Ink));
        assert_eq!(moved(Some(100_000), 100_004).words, "0.0%");
        assert_eq!(moved(None, 7).words, "");
        assert_eq!(Moved::of_index(&support::market()).words, "▼ 3.4%");
    }

    #[test]
    fn the_strip_names_a_strike_first_and_then_the_largest_moves() {
        let market = support::market();
        let names = |lines: Vec<&ShareQuote>| {
            lines
                .iter()
                .map(|line| line.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(movers(&market, 3)),
            ["Coal · National 1", "Bread · National 1", "Trade 13"]
        );
        // A company the index does not count, a region and a price that stood still are not on it.
        assert!(!names(movers(&market, 99)).contains(&"Linen · National 1".to_owned()));
        assert!(!names(movers(&market, 99)).contains(&"canada".to_owned()));
        let few = ShareMarketReading {
            index_members: 1,
            ..market
        };
        assert_eq!(names(movers(&few, 3)), ["Bread · National 1"]);
    }

    #[test]
    fn the_table_sorts_by_price_or_by_the_size_of_the_move() {
        let market = support::market();
        assert_eq!(
            Order::Dearest.sort(&market, &HourGets::NONE)[1].name,
            "Coal · National 1"
        );
        // Coal has the fewest hours for the same profit.
        let an_hour = Order::MostAnHour.sort(&market, &HourGets::NONE);
        assert_eq!(an_hour[0].name, "Coal · National 1");
        assert_eq!(profit_an_hour(an_hour[1]), Some(5_000_000));
        let mut nobody = an_hour[1].clone();
        nobody.crew_hours = 0;
        assert_eq!(profit_an_hour(&nobody), None);
        let moved = Order::MovedMost.sort(&market, &HourGets::NONE);
        assert_eq!(moved[0].name, "Bread · National 1");
        assert_eq!(
            moved.last().map(|line| line.name.as_str()),
            Some("Linen · National 1")
        );
        assert_eq!(moved.len(), market.lines.len());
    }

    #[test]
    fn a_strike_is_told_by_its_hours() {
        let market = support::market();
        assert_eq!(
            story(&market.lines[1], None),
            "It fell 5.0%. Crews at 3 workplaces withheld 61,000 of its 410,000 hours of work. That is the larger \
             part of what it did not sell, and buyers now count on less profit."
        );
        assert_eq!(why(market.lines[1].reason), "crews are out");
    }

    #[test]
    fn every_reason_has_words_for_the_strip_and_for_the_page() {
        for reason in ShareReason::ALL {
            let mut line = support::quote(1, "Bread", 100, 90);
            line.reason = Some(reason);
            assert_ne!(why(line.reason), "");
            let told = story(&line, None);
            assert!(
                told.starts_with("It fell 10.0%") && told.ends_with('.'),
                "{told}"
            );
        }
        assert_eq!(
            story(&support::quote(1, "Bread", 100, 100), None),
            "Its price stood still."
        );
        let mut first = support::quote(1, "Bread", 100, 100);
        first.price_before = None;
        assert!(story(&first, None).starts_with("Its first price"));
    }

    #[test]
    fn the_books_and_the_year_are_told_with_their_own_figures() {
        let line = support::quote(1, "Bread", 100, 120);
        assert_eq!(
            against_the_books(&line),
            "$40bn on its books, less what it owes. The shares cost 3.0 times that."
        );
        assert_eq!(
            turn(&line),
            "This period it sold $7bn, made a profit of $500m and paid its owners $200m. At the pace of the past year \
             it makes $6bn a year, 5.0% of what its shares cost."
        );
        let mut poor = support::quote(1, "Bread", 100, 120);
        poor.books = -BILLION;
        poor.yearly_costs = 100 * BILLION;
        assert!(against_the_books(&poor).starts_with("On its books it owes $1bn more"));
        assert!(turn(&poor).ends_with("it loses $10bn a year."));
        assert_eq!(yields(-1, 5), None);
    }
}
