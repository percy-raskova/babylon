//! One place on its two sheets: who pays it, what it holds, whom it pays, its goods and its people.

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use bevy::prelude::*;

use super::ink::{Paint, Pen};
use super::picture::{self, Lean, Name, Picture, Ribbon, Size};
use super::reading::{self, Far, Reading, Standing, Stream};
use crate::human_numbers;
use crate::observer_theme as theme;

/// The width of the place on both sheets, and how far the sheet of the money hangs over the other.
pub(super) const SPAN: f32 = 7.0;
pub(super) const APART: f32 = 3.6;
/// How far out the rivers begin and end.
const REACH: f32 = 5.0;
/// The width of all that comes in or goes out, when it fills its scale, and the pool's radius then.
const WIDEST: f32 = 1.7;
const POOL: f32 = 1.15;
/// The gap between two rivers at their far ends.
const GAP: f32 = 0.95;
/// A crate is a tenth of what the place sells in a period; so many show at most.
const CRATES: u8 = 20;
const CRATE: f32 = 0.40;
/// How many figures stand for everyone who works here or looks for work.
const FIGURES: u8 = 20;

/// The next power of two over an amount. A scale that only steps keeps a river's width a matter
/// of its dollars from one period to the next.
fn step(amount: u128) -> u128 {
    amount.max(1).checked_next_power_of_two().unwrap_or(amount)
}

/// One place. `name` tells the far end of a payment.
pub(super) fn place(
    county: CountyGeoid,
    reading: &Reading,
    name: impl Fn(EconomicLocation) -> String,
) -> Picture {
    let mut picture = Picture::default();
    let standing = reading.places.get(&county).copied().unwrap_or_default();
    let (into, out) = reading.both_ways(county);
    let sum = |far: &Far| {
        far.values()
            .fold(0_u128, |sum, streams| sum.saturating_add(streams.all()))
    };
    let full = step(sum(&into).max(sum(&out)));
    let up = APART + 0.04;
    side(&mut picture, &into, full, up, Way::In, &name);
    side(&mut picture, &out, full, up, Way::Out, &name);
    let most = step(standing.cash.opening.max(standing.cash.closing));
    picture::pool_of(
        &mut picture.pen,
        Vec3::Y * (up + 0.02),
        &standing,
        |micros| reading::ratio(micros, most).sqrt() * POOL,
    );
    let mut say = |at: Vec3, words: String, size, colour, lean, line| {
        picture.names.push(Name {
            at,
            words,
            size,
            colour,
            lean,
            line,
            opens: None,
        });
    };
    let under = Vec3::new(0.0, up, POOL + 0.1);
    let words = format!(
        "{} in hand",
        human_numbers::payments_at_a_glance(standing.cash.closing)
    );
    say(
        under,
        words,
        Size::Plain,
        picture::still(),
        Lean::Under,
        0.0,
    );
    let words = format!(
        "The ring is what it opened with: {}",
        human_numbers::payments_at_a_glance(standing.cash.opening)
    );
    say(under, words, Size::Small, theme::PAPER, Lean::Under, 1.0);
    // They stand in no one place, so no river goes there. Their money is in the sum that the bar at the foot tells.
    let firms = reading.companies.iter();
    let firms = firms
        .filter(|(end, _)| matches!(end, EconomicLocation::County(at) if at.geoid() == county));
    for (_, (took_in, paid_out)) in firms {
        let words = format!(
            "With companies in many places: {} in, {} out",
            human_numbers::payments_at_a_glance(*paid_out),
            human_numbers::payments_at_a_glance(*took_in)
        );
        say(under, words, Size::Small, theme::PAPER, Lean::Under, 2.0);
    }
    let left = Vec3::new(-2.6, 0.2, 0.5);
    let teal = theme::FLOW_COMMODITIES.mix(&theme::PAPER, 0.35);
    say(
        left,
        "Goods in stock".into(),
        Size::Plain,
        teal,
        Lean::Left,
        -0.5,
    );
    say(
        left,
        picture::lasting(&standing),
        Size::Small,
        teal,
        Lean::Left,
        0.5,
    );
    let right = Vec3::new(3.1, 0.2, 0.5);
    let workers = standing.workers;
    let words = format!("{} at work", picture::people(workers.employed));
    say(right, words, Size::Plain, theme::RED, Lean::Right, -0.5);
    let words = format!("{} looking for work", picture::people(workers.reserve));
    say(right, words, Size::Small, theme::PAPER, Lean::Right, 0.5);
    crates(&mut picture.pen, &standing);
    figures(&mut picture.pen, &standing);
    picture
}

/// Which way money crosses the edge of the place.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Way {
    In,
    Out,
}

/// What came in on the left, or went out on the right: a river for each use, to or from the pool.
fn side(
    picture: &mut Picture,
    far: &Far,
    full: u128,
    up: f32,
    way: Way,
    name: &impl Fn(EconomicLocation) -> String,
) {
    let sum = |stream| {
        far.values().fold(0_u128, |sum, streams| {
            sum.saturating_add(streams.get(stream))
        })
    };
    let shown: Vec<(Stream, u128)> = Stream::ALL
        .map(|stream| (stream, sum(stream)))
        .into_iter()
        .filter(|(_, amount)| *amount > 0)
        .collect();
    let width = |amount| (reading::ratio(amount, full) * WIDEST).max(0.012);
    let all: f32 = shown.iter().map(|(_, amount)| width(*amount)).sum();
    let away = if way == Way::In { -1.0 } else { 1.0 };
    let mut there = -0.5 * (all + GAP * picture::drawn(shown.len().saturating_sub(1)));
    let mut here = -0.5 * all;
    for (stream, amount) in shown {
        let wide = width(amount);
        let half = wide * 0.5;
        let outer = Vec3::new(REACH * away, up, there + half);
        let inner = Vec3::new(0.3 * away, up, here + half);
        let (a, b) = if way == Way::In {
            (outer, inner)
        } else {
            (inner, outer)
        };
        picture.ribbons.push(Ribbon {
            a,
            b,
            off: -half,
            wide,
            colour: picture::colour(stream),
        });
        let mostly = far
            .iter()
            .max_by_key(|(_, streams)| streams.get(stream))
            .map(|(end, _)| name(*end));
        let from = if way == Way::In { "from" } else { "to" };
        let lean = if way == Way::In {
            Lean::Left
        } else {
            Lean::Right
        };
        let mut say = |words, size, colour, line| {
            picture.names.push(Name {
                at: outer,
                words,
                size,
                colour,
                lean,
                line,
                opens: None,
            });
        };
        let words = format!(
            "{} {}",
            human_numbers::payments_at_a_glance(amount),
            stream.name()
        );
        say(words, Size::Plain, picture::colour(stream), -0.4);
        if let Some(mostly) = mostly {
            say(
                format!("most {from} {mostly}"),
                Size::Small,
                theme::PAPER,
                0.5,
            );
        }
        there += wide + GAP;
        here += wide;
    }
}

/// The stock in crates of a tenth of a period's sales, with the empty places of those it opened with.
fn crates(pen: &mut Pen, standing: &Standing) {
    let count = |stock| reading::lasts(stock, standing.sold).unwrap_or(0.0) * 10.0;
    let (now, before) = (count(standing.stock.closing), count(standing.stock.opening));
    for index in 0..CRATES {
        let (col, row, high) = (index % 5, (index / 5) % 2, index / 10);
        let foot = Vec3::new(
            f32::from(col).mul_add(0.46, -2.35),
            f32::from(high).mul_add(0.43, 0.05),
            f32::from(row).mul_add(-0.46, 0.45),
        );
        let full = (now - f32::from(index)).clamp(0.0, 1.0);
        let was = (before - f32::from(index)).clamp(0.0, 1.0);
        let size = |part: f32| Vec3::new(CRATE, CRATE * part, CRATE);
        if full > 0.01 {
            pen.block(foot, size(full), Paint::Solid(theme::FLOW_COMMODITIES));
        }
        if was > full + 0.01 {
            pen.block(
                foot + Vec3::Y * CRATE * full,
                size(was - full),
                picture::glass(),
            );
        }
    }
}

/// Everyone who works in the place or looks for work there, as twenty figures: glass has no work.
fn figures(pen: &mut Pen, standing: &Standing) {
    let workers = standing.workers;
    if workers.all() == 0 {
        return;
    }
    let share = reading::ratio(u128::from(workers.employed), u128::from(workers.all()));
    for index in 0..FIGURES {
        let (col, row) = (index % 7, index / 7);
        let foot = Vec3::new(
            f32::from(col).mul_add(0.36, 0.35) + f32::from(row % 2) * 0.18,
            0.04,
            f32::from(row).mul_add(-0.62, 0.55),
        );
        let paint = if f32::from(index) + 0.5 < share * f32::from(FIGURES) {
            Paint::Solid(theme::CLASS_PROLETARIAT)
        } else {
            picture::glass()
        };
        pen.rod(foot, foot + Vec3::Y * 0.42, 0.085, paint);
        pen.ball(foot + Vec3::Y * 0.55, 0.115, paint);
    }
}

#[cfg(test)]
mod tests {
    use super::super::ink::Shape;
    use super::super::reading::support::{self, BILLION};
    use super::*;

    fn wayne() -> Picture {
        place(support::county("26163"), &support::reading(), |end| {
            end.to_string()
        })
    }

    #[test]
    fn each_use_has_its_river_and_tells_where_most_of_it_goes() {
        let picture = wayne();
        // Goods and public money each way.
        assert_eq!(picture.ribbons.len(), 4);
        let words: Vec<_> = picture.names.iter().map(|n| n.words.as_str()).collect();
        assert!(words.contains(&"$5 billion in trade"));
        assert!(words.contains(&"most from foreign:canada"));
        assert!(words.contains(&"most to county:17031"));
    }

    #[test]
    fn what_companies_in_many_places_took_and_paid_is_told_under_the_pool() {
        let told = |county: &str| {
            let reading = support::reading();
            let picture = place(support::county(county), &reading, |end| end.to_string());
            let mut names = picture.names.into_iter().map(|name| name.words);
            names.find(|words| words.starts_with("With companies in many places"))
        };
        let words = "With companies in many places: $0 in, $7 billion out";
        assert_eq!(told("17031").as_deref(), Some(words));
        assert_eq!(told("26163"), None);
    }

    #[test]
    fn rivers_of_one_place_share_a_scale() {
        let picture = wayne();
        let wide = |index: usize| picture.ribbons[index].wide;
        // Five billion in for goods, two in public money.
        assert!((wide(0) / wide(1) - 2.5).abs() < 1e-3);
    }

    #[test]
    fn a_half_turn_of_goods_is_five_crates_and_one_worker_in_ten_is_glass() {
        let picture = wayne();
        let parts = |shape, paint| {
            picture
                .pen
                .0
                .iter()
                .filter(|part| part.shape == shape && part.paint == paint)
                .count()
        };
        assert_eq!(
            parts(Shape::Block, Paint::Solid(theme::FLOW_COMMODITIES)),
            5
        );
        assert_eq!(
            parts(Shape::Ball, Paint::Solid(theme::CLASS_PROLETARIAT)),
            18
        );
        assert_eq!(parts(Shape::Ball, picture::glass()), 2);
    }

    #[test]
    fn a_scale_steps_and_never_cuts_an_amount() {
        for amount in [0, 1, 3 * BILLION, u128::MAX] {
            assert!(step(amount) >= amount);
        }
    }
}
