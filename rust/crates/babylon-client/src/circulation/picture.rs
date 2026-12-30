//! The country's money and work as parts and names to draw. It is arithmetic alone.

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use bevy::prelude::*;

use super::ink::{Paint, Pen, Shape};
use super::reading::{self, Reading, Standing, Stream, Streams};
use super::rivers::{self, Network, Rivers};
use crate::human_numbers;
use crate::observer_map3d::money_map::rail;
use crate::observer_theme as theme;

/// The width of the country on both sheets.
pub(super) const SPAN: f32 = 12.5;
/// How far the sheet of the money hangs over the sheet of the work: so far that what stands south
/// of the country above lies clear of the posts below.
pub(super) const APART: f32 = 6.2;
/// The width of a billion dollars in a river, and the least a river shows.
const RIVER: f32 = 0.013;
const LEAST: f32 = 0.02;
/// The radius of a pool of a billion dollars; one four times as large is twice as wide.
const POOL: f32 = 0.030;
/// How tall a post of people is, and a stock that lasts one period.
pub(super) const TALL: f32 = 0.80;
/// The most periods of stock that show.
const MOST: f32 = 2.0;
/// The radius of the post of a million people, and half the side of the block of a place that
/// sold goods for a billion dollars.
const PEOPLE: f32 = 0.072;
const GOODS: f32 = 0.026;
/// How many places have a name on the map, most cash first.
const NAMED: usize = 7;
/// The gap between a river and the line between its ends.
const BANK: f32 = 0.004;
/// Where the legends of the two sheets end, in widths of the country from its middle.
const LEGEND: f32 = -0.76;

/// What stood here a period ago, or could: clear, so the eye takes the difference.
pub(super) fn glass() -> Paint {
    Paint::Flat(theme::PAPER.with_alpha(0.20))
}

/// The colour of a stream of money. Nothing glows: light is imperial rent's alone (ADR413).
pub(super) fn colour(stream: Stream) -> Color {
    match stream {
        Stream::Trade => theme::FLOW_MONEY,
        Stream::Public => theme::CLASS_PUBLIC_REVENUE.mix(&theme::PAPER, 0.45),
        Stream::Profits => theme::CLASS_OWNERSHIP.mix(&theme::PAPER, 0.18),
        Stream::Wages => theme::CLASS_PROLETARIAT,
        Stream::Homes => theme::CLASS_LUMPEN.mix(&theme::PAPER, 0.30),
        Stream::Aid => theme::CLASS_LABOUR_ARISTOCRACY,
    }
}

/// The colour of money that stands still.
pub(super) fn still() -> Color {
    theme::FLOW_MONEY.mix(&theme::YELLOW, 0.45)
}

/// A flat river from `a` to `b`, so far to the right of the line between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Ribbon {
    pub(super) a: Vec3,
    pub(super) b: Vec3,
    pub(super) off: f32,
    pub(super) wide: f32,
    pub(super) colour: Color,
}

/// Which side of its point a name stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Lean {
    Left,
    Right,
    Under,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Size {
    Small,
    Plain,
    Large,
}

/// Words at a point of the scene.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Name {
    pub(super) at: Vec3,
    pub(super) words: String,
    pub(super) size: Size,
    pub(super) colour: Color,
    pub(super) lean: Lean,
    /// How many lines of plain words lower it stands.
    pub(super) line: f32,
    /// The place it opens when pressed.
    pub(super) opens: Option<CountyGeoid>,
}

/// Everything to draw.
#[derive(Debug, Default)]
pub(super) struct Picture {
    pub(super) ribbons: Vec<Ribbon>,
    pub(super) pen: Pen,
    pub(super) names: Vec<Name>,
    /// Where a press opens a place.
    pub(super) spots: Vec<(CountyGeoid, Vec3)>,
}

impl Picture {
    /// The lines of a legend, one under another, that ends at `at`.
    pub(super) fn legend(&mut self, at: Vec3, lean: Lean, lines: Vec<(String, Size, Color)>) {
        let mut line = -0.5 * drawn(lines.len());
        for (words, size, colour) in lines {
            self.names.push(Name {
                at,
                words,
                size,
                colour,
                lean,
                line,
                opens: None,
            });
            line += if size == Size::Large { 1.45 } else { 1.0 };
        }
    }
}

/// A small count as a number to draw with.
#[allow(
    clippy::cast_precision_loss,
    reason = "the counts drawn with are a few dozen"
)]
pub(super) const fn drawn(count: usize) -> f32 {
    count as f32
}

pub(super) fn dollars(micros: u128) -> String {
    const TENTH_OF_A_TRILLION: u128 = 100_000_000_000_000_000;
    let tenths = micros.saturating_add(TENTH_OF_A_TRILLION / 2) / TENTH_OF_A_TRILLION;
    if tenths >= 10 {
        return format!("${}.{} trillion", tenths / 10, tenths % 10);
    }
    i128::try_from(micros).map_or_else(
        |_| "more than can be told".into(),
        human_numbers::currency_at_a_glance,
    )
}

/// A number of people to three figures.
pub(super) fn people(persons: u64) -> String {
    let whole = u128::from(persons);
    match whole {
        0..100_000 => human_numbers::grouped(whole),
        100_000..1_000_000 => format!("{},000", (whole + 500) / 1_000),
        _ => {
            let tenths = (whole + 50_000) / 100_000;
            format!("{}.{} million", tenths / 10, tenths % 10)
        }
    }
}

/// How long a stock lasts, in words.
pub(super) fn lasting(standing: &Standing) -> String {
    match reading::lasts(standing.stock.closing, standing.sold) {
        Some(periods) if periods < 0.95 => format!("goods for {periods:.1} of a period"),
        Some(periods) => format!("goods for {periods:.1} periods"),
        None => "no goods sold".into(),
    }
}

/// A point of the country on a sheet that hangs `up`.
fn on(at: Vec2, up: f32) -> Vec3 {
    Vec3::new(at.x, 0.0, at.y) * SPAN + Vec3::Y * up
}

/// The whole country: rivers and pools above, stock and people below.
pub(super) fn country(
    network: &Network,
    rivers: &Rivers,
    reading: &Reading,
    name: impl Fn(CountyGeoid) -> String,
) -> Picture {
    let mut picture = Picture::default();
    let money = APART + 0.03;
    for ((from, to), streams) in rivers {
        let [a, b] = [*from, *to].map(|node| on(network.nodes[node].at, money));
        lanes(&mut picture, a, b, streams, |micros| {
            (reading::billions(micros) * RIVER).max(LEAST)
        });
    }
    let counties = reading.places.iter().filter_map(|(county, standing)| {
        let end = EconomicLocation::domestic_county(*county).ok()?;
        Some((end, standing))
    });
    let territories = reading
        .territories
        .iter()
        .map(|(end, standing)| (*end, standing));
    for (end, standing) in counties.chain(territories) {
        let Some(node) = network.node_of(end) else {
            continue;
        };
        let at = network.nodes[node].at;
        let pool = on(at, money + 0.02);
        pool_of(&mut picture.pen, pool, standing, |micros| {
            reading::billions(micros).sqrt() * POOL
        });
        let foot = on(at, 0.02);
        work_of(&mut picture.pen, foot, standing);
        if let EconomicLocation::County(county) = end {
            let county = county.geoid();
            picture.spots.extend([(county, pool), (county, foot)]);
        }
    }
    // The first names get the room.
    legends(&mut picture, reading);
    abroad(&mut picture, network, reading, money);
    apart(&mut picture, network, money);
    names(&mut picture, network, reading, money, name);
    picture
}

/// The streams of one way, side by side, to the right of the line from `a` to `b`.
fn lanes(picture: &mut Picture, a: Vec3, b: Vec3, streams: &Streams, width: impl Fn(u128) -> f32) {
    let mut off = BANK;
    for stream in Stream::ALL {
        let amount = streams.get(stream);
        if amount > 0 {
            let wide = width(amount);
            picture.ribbons.push(Ribbon {
                a,
                b,
                off,
                wide,
                colour: colour(stream),
            });
            off += wide;
        }
    }
}

/// The cash of a place as a pool, with a ring as wide as the pool was when the period opened.
pub(super) fn pool_of(pen: &mut Pen, at: Vec3, standing: &Standing, radius: impl Fn(u128) -> f32) {
    let paint = Paint::Flat(still());
    pen.flat(Shape::Disc, at, radius(standing.cash.closing), paint);
    pen.flat(
        Shape::Ring,
        at + Vec3::Y * 0.012,
        radius(standing.cash.opening),
        Paint::Flat(theme::INK),
    );
}

/// The goods and the people of a place. The block's side grows with what the place sells and its
/// height with how long the stock lasts, so its bulk is the stock itself. The red of the post is
/// who is at work, and the glass over it who looks for work, so the bulk of each is its people.
fn work_of(pen: &mut Pen, foot: Vec3, standing: &Standing) {
    let half = reading::billions(standing.sold).sqrt() * GOODS;
    let workers = standing.workers;
    let radius = (reading::ratio(u128::from(workers.all()), 1_000_000)).sqrt() * PEOPLE;
    let high = |stock| {
        reading::lasts(stock, standing.sold).map_or(0.0, |periods| periods.min(MOST) * TALL)
    };
    let (now, before) = (high(standing.stock.closing), high(standing.stock.opening));
    let shelf = foot - Vec3::X * half * 1.05;
    let side = |tall| Vec3::new(half * 2.0, tall, half * 2.0);
    if now > 0.0 {
        pen.block(shelf, side(now), Paint::Solid(theme::FLOW_COMMODITIES));
    }
    if before > now + 0.004 {
        pen.block(shelf + Vec3::Y * now, side(before - now), glass());
    }
    let post = foot + Vec3::X * radius * 1.05;
    let at_work = reading::ratio(u128::from(workers.employed), u128::from(workers.all())) * TALL;
    let top = post + Vec3::Y * at_work;
    pen.rod(post, top, radius, Paint::Solid(theme::CLASS_PROLETARIAT));
    if at_work < TALL - 0.004 && workers.all() > 0 {
        pen.rod(top, post + Vec3::Y * TALL, radius, glass());
    }
}

/// The regions abroad: where the rivers leave the country. Their own cash is not on this map.
fn abroad(picture: &mut Picture, network: &Network, reading: &Reading, money: f32) {
    for node in &network.nodes {
        let EconomicLocation::Foreign(region) = node.end else {
            continue;
        };
        let at = on(node.at, money);
        let paint = Paint::Flat(theme::PAPER);
        picture.pen.flat(Shape::Ring, at, 0.16, paint);
        if reading
            .flows
            .keys()
            .any(|(from, to)| *from == node.end || *to == node.end)
        {
            picture.names.push(Name {
                at,
                words: rail::region_name(region).into(),
                size: Size::Small,
                colour: theme::PAPER,
                // Beside the ring where the sheet below comes close, and never over its posts.
                lean: if node.at.y < -0.35 {
                    Lean::Under
                } else if node.at.x < 0.0 || node.at.y > 0.35 {
                    Lean::Left
                } else {
                    Lean::Right
                },
                line: 0.0,
                opens: None,
            });
        }
    }
}

/// The names of the parts of the country that stand beside the rest.
fn apart(picture: &mut Picture, network: &Network, money: f32) {
    // Each name says whose map it is on, since the same places stand on both.
    let mut say = |at, whose: &str| {
        for (up, what, colour) in [(money, "money", still()), (0.0, "work", theme::RED)] {
            picture.names.push(Name {
                at: on(at, up),
                words: format!("{whose} {what}"),
                size: Size::Small,
                colour,
                lean: Lean::Left,
                line: 0.0,
                opens: None,
            });
        }
    };
    for state in &rivers::APART {
        let has = |end| matches!(end, EconomicLocation::County(county) if county.geoid().as_str().starts_with(state.code));
        if network.nodes.iter().any(|node| has(node.end)) {
            say(state.west, state.whose);
        }
    }
    if network
        .nodes
        .iter()
        .any(|node| matches!(node.end, EconomicLocation::Dependency(_)))
    {
        say(rivers::TERRITORIES, "US territories\u{2019}");
    }
}

/// The names of the places with the most cash, and of Wayne.
fn names(
    picture: &mut Picture,
    network: &Network,
    reading: &Reading,
    money: f32,
    name: impl Fn(CountyGeoid) -> String,
) {
    let wayne = crate::class_graph::read::wayne();
    let mut places: Vec<(&CountyGeoid, &Standing)> = reading.places.iter().collect();
    places.sort_by_key(|(county, place)| {
        (
            **county != wayne,
            std::cmp::Reverse(place.cash.closing),
            **county,
        )
    });
    for (county, _) in places.into_iter().take(NAMED) {
        let node = EconomicLocation::domestic_county(*county)
            .ok()
            .and_then(|end| network.node_of(end));
        if let Some(node) = node {
            picture.names.push(Name {
                at: on(network.nodes[node].at, money),
                words: name(*county),
                size: Size::Small,
                colour: theme::PAPER,
                lean: Lean::Under,
                line: 0.0,
                opens: Some(*county),
            });
        }
    }
}

fn legends(picture: &mut Picture, reading: &Reading) {
    let (crossed, country) = (reading.crossed(), reading.country());
    let mut money = vec![("Money".to_owned(), Size::Large, theme::YELLOW)];
    for stream in Stream::ALL {
        let amount = crossed.get(stream);
        if amount > 0 {
            let words = format!("{} {}", dollars(amount), stream.name());
            money.push((words, Size::Plain, colour(stream)));
        }
    }
    let (into, _) = reading.companies;
    if into > 0 {
        let words = format!("{} to national firms", dollars(into));
        money.push((words, Size::Plain, theme::GRAY));
    }
    let words = format!("{} standing still", dollars(country.cash.closing));
    money.push((words, Size::Plain, still()));
    picture.legend(on(Vec2::new(LEGEND, 0.0), APART), Lean::Left, money);
    let (red, teal) = (theme::RED, theme::FLOW_COMMODITIES.mix(&theme::PAPER, 0.35));
    let work = vec![
        ("Work".to_owned(), Size::Large, red),
        (
            format!("{} at work", people(country.workers.employed)),
            Size::Plain,
            red,
        ),
        (
            format!("{} looking for work", people(country.workers.reserve)),
            Size::Plain,
            theme::PAPER,
        ),
        (lasting(&country), Size::Plain, teal),
    ];
    picture.legend(on(Vec2::new(LEGEND, 0.0), 0.0), Lean::Left, work);
}

#[cfg(test)]
mod tests {
    use super::super::reading::support::{self, BILLION};
    use super::super::reading::Workers;
    use super::*;
    use babylon_persistence::money_journal::Held;

    fn standing() -> Standing {
        Standing {
            cash: Held {
                opening: 9 * BILLION,
                closing: 4 * BILLION,
            },
            stock: Held {
                opening: 2 * BILLION,
                closing: BILLION,
            },
            sold: 2 * BILLION,
            workers: Workers {
                employed: 750_000,
                reserve: 250_000,
            },
        }
    }

    #[test]
    fn a_sum_and_a_stock_are_told_in_plain_words() {
        assert_eq!(dollars(2_569_400 * BILLION / 1_000), "$2.6 trillion");
        assert_eq!(dollars(949 * BILLION), "$949 billion");
        assert_eq!(lasting(&standing()), "goods for 0.5 of a period");
        let mut slow = standing();
        slow.sold = BILLION / 2;
        assert_eq!(lasting(&slow), "goods for 2.0 periods");
    }

    #[test]
    fn streams_lie_side_by_side_and_are_as_wide_as_their_dollars() {
        let mut streams = Streams::default();
        streams.add(Stream::Trade, 3 * BILLION);
        streams.add(Stream::Profits, 2 * BILLION);
        let mut picture = Picture::default();
        lanes(&mut picture, Vec3::ZERO, Vec3::X, &streams, |micros| {
            reading::billions(micros)
        });
        let lanes: Vec<_> = picture.ribbons.iter().map(|r| (r.off, r.wide)).collect();
        assert_eq!(lanes, [(BANK, 3.0), (BANK + 3.0, 2.0)]);
    }

    #[test]
    fn a_pool_shrinks_inside_the_ring_it_opened_with() {
        let mut pen = Pen::default();
        pool_of(&mut pen, Vec3::ZERO, &standing(), |micros| {
            reading::billions(micros).sqrt()
        });
        let wide: Vec<_> = pen.0.iter().map(|p| (p.shape, p.at.scale.x)).collect();
        assert_eq!(wide, [(Shape::Disc, 2.0), (Shape::Ring, 3.0)]);
    }

    #[test]
    fn what_was_sold_off_and_who_looks_for_work_stand_as_glass() {
        let mut pen = Pen::default();
        work_of(&mut pen, Vec3::ZERO, &standing());
        let tall: Vec<f32> = pen.0.iter().map(|part| part.at.scale.y).collect();
        let near = |a: f32, b: f32| (a - b).abs() < 1e-4;
        assert!(near(tall[0], 0.5 * TALL) && near(tall[1], 0.5 * TALL));
        assert!(near(tall[2], 0.75 * TALL) && near(tall[3], 0.25 * TALL));
        assert_eq!(pen.0[1].paint, glass());
        assert_eq!(pen.0[3].paint, glass());
    }

    #[test]
    fn a_place_with_nothing_draws_nothing_at_work() {
        let mut pen = Pen::default();
        work_of(&mut pen, Vec3::ZERO, &Standing::default());
        assert_eq!(pen.0.len(), 0);
    }

    #[test]
    fn the_legend_tells_what_moved_and_leaves_out_what_did_not() {
        let mut picture = Picture::default();
        legends(&mut picture, &support::reading());
        let words: Vec<_> = picture.names.iter().map(|n| n.words.as_str()).collect();
        assert!(words.contains(&"$8 billion in trade"));
        assert!(words.contains(&"$7 billion to national firms"));
        assert!(words.contains(&"$11 billion standing still"));
        assert!(words.contains(&"1.8 million at work"));
        assert!(!words.iter().any(|words| words.contains("wages")));
    }

    #[test]
    fn people_are_told_to_three_figures() {
        assert_eq!(people(41_234), "41,234");
        assert_eq!(people(890_499), "890,000");
        assert_eq!(people(154_960_000), "155.0 million");
    }
}
