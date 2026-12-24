//! The world abroad (ADR392): what each region sends the country, which regions have broken away, and what the
//! loss does at home.
//!
//! The reading and the period's news read one page of the organizer's snapshot, `AbroadPage`: customs' count of
//! what each region sent, and the counties' people at work, what a person paid for needed goods, how many went without and the classes'
//! imperial rent, as the period closed and as each region's last open period closed. Where households stand is no
//! public statistic, so the reading counts it from the class hypergraph, in the full view alone.
//!
//! The news says each thing in a sentence. The board leads with one, and `abroad_cards` lays a card for each region
//! that can break away; the figures and the rules are told by the boxes over them (ADR410 L8, L10).
use super::rule_boxes::Rules;
use super::ui::OrganizerAction;
use super::{closing_report, strike_fund, OrganizerClient, OrganizerInspector};
use crate::class_graph::read::{ClassGraph, ClassGraphReading};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_map3d::money_map;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_persistence::runtime_session::{
    AbroadPage, BreakCause, HomeMeasures, RegionAbroad, RegionHolder, RegionLoss, RegionStanding,
};
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "The world abroad";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "What does this country still take from abroad, and what happens here when a region breaks away?";

const GRAMS_PER_TONNE: u64 = 1_000_000;

/// The page the client holds, where it is `period`'s.
pub(super) fn page_at(client: &OrganizerClient, period: u64) -> Option<&AbroadPage> {
    client.abroad.as_ref().filter(|page| page.period == period)
}

/// Whether the board offers the reading: a page of the live view.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    strike_fund::live_view(client, session).is_some()
        && page_at(client, session.viewed_tick).is_some()
}

/// Whether the board's control for the reading is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::Abroad))
        .then(|| open.lists_boards() && has_entry(client, session))
}

/// A region in a sentence.
fn name(row: &RegionAbroad) -> String {
    match row.region {
        EconomicLocation::Foreign(ForeignCounterpart::EuropeanUnion) => "the European Union".into(),
        EconomicLocation::Foreign(ForeignCounterpart::RemainingEurope) => {
            "the rest of Europe".into()
        }
        EconomicLocation::Foreign(ForeignCounterpart::RemainingAsiaPacific) => {
            "the rest of Asia and the Pacific".into()
        }
        EconomicLocation::Foreign(region) => money_map::region_name(region).to_owned(),
        other => other.to_string(),
    }
}

/// A region at the head of a card or a sentence.
fn title(row: &RegionAbroad) -> String {
    let name = name(row);
    match name.strip_prefix("the ") {
        Some(rest) => format!("The {rest}"),
        None => name,
    }
}

fn tonnes(grams: u64) -> String {
    format!(
        "{} tonnes",
        human_numbers::grouped((grams / GRAMS_PER_TONNE).into())
    )
}

/// Of every 100 hours, how many a part is.
fn in_a_hundred(part: u64, whole: u64) -> u128 {
    (u128::from(part) * 100)
        .checked_div(u128::from(whole))
        .unwrap_or(0)
}

/// Of every 100 hours worked in the region, those that its wages did not bring back.
fn hours_for_others(standing: RegionStanding) -> u128 {
    100_u128.saturating_sub(in_a_hundred(standing.hours_back, standing.hours_given))
}

/// Why the region broke away, for its news. Empty where nothing in it did: a card or a mod shut it.
const fn why(loss: RegionLoss) -> &'static str {
    match loss.cause {
        None => "",
        Some(BreakCause::Movement) => {
            " Its working people hold it now: their movement outgrew the police its rulers pay for."
        }
        Some(BreakCause::RevolutionsAbroad) => {
            " Its working people hold it now, with the help of people whom earlier revolutions sent."
        }
        Some(BreakCause::Instability) => {
            " Its working people hold it now: its rulers' taxes no longer paid for enough police."
        }
    }
}

/// The regions with a limit, each with it, the earliest first.
fn losses(page: &AbroadPage) -> Vec<(&RegionAbroad, RegionLoss)> {
    let mut losses: Vec<_> = page
        .regions
        .iter()
        .filter_map(|row| row.loss.map(|loss| (row, loss)))
        .collect();
    losses.sort_by_key(|(_, loss)| loss.since);
    losses
}

/// One figure as it stood and as it stands.
fn moved(before: String, now: String) -> String {
    if before == now {
        format!("{now}, as before")
    } else {
        format!("{now}, from {before}")
    }
}

/// Life at home now against life at home before the first region broke away.
fn home_lines(before: HomeMeasures, now: HomeMeasures) -> [String; 4] {
    let people = |home: HomeMeasures| human_numbers::grouped(home.at_work.into());
    let paid = |home: HomeMeasures| human_numbers::money(home.needs_paid_micros.into());
    let without = |home: HomeMeasures| human_numbers::grouped(home.went_without.into());
    let rent =
        |home: HomeMeasures| human_numbers::micro_hours_to_hour(home.rent_micro_hours.into());
    [
        format!(
            "People at work in the counties · {}",
            moved(people(before), people(now))
        ),
        format!(
            "What a person paid for the needed goods they got · {}",
            moved(paid(before), paid(now))
        ),
        format!(
            "People who went without a good they need · {}",
            moved(without(before), without(now))
        ),
        format!(
            "Imperial rent, in hours of labour abroad · {}",
            moved(rent(before), rent(now))
        ),
    ]
}

/// The names in a sentence: "India", "India and Mexico", "China, India and Mexico".
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

/// Which region is away, or how many of those that can break away are.
fn away(page: &AbroadPage) -> String {
    match losses(page).as_slice() {
        [] => String::new(),
        [(row, loss)] => format!("{} broke away in period {}.", title(row), loss.since),
        [.., (row, _)] => format!(
            "{} of the {} regions that can break away have done it, {} last.",
            losses(page).len(),
            page.regions.iter().filter(|row| fights(row)).count(),
            name(row)
        ),
    }
}

/// How many people fewer have work at home than before the first region broke away, or nothing where no fewer do.
/// It says when, and never that the break did all of it.
fn work_since(page: &AbroadPage, first: RegionLoss) -> String {
    match first.home.at_work.checked_sub(page.home.at_work) {
        None | Some(0) => String::new(),
        Some(fewer) => format!(
            " Since the {}, {} fewer people in this country have work.",
            if losses(page).len() == 1 {
                "break"
            } else {
                "first break"
            },
            human_numbers::grouped(fewer.into())
        ),
    }
}

/// The period's news from abroad: each region that broke away in the period, or those that stay away, and how work
/// at home has gone since. The board holds the other figures. None while every region is open.
pub(super) fn news(page: &AbroadPage) -> Option<String> {
    let losses = losses(page);
    let (_, first) = losses.first()?;
    let mut news = String::new();
    let mut fresh = losses
        .iter()
        .filter(|(_, loss)| loss.since == page.period)
        .peekable();
    if fresh.peek().is_none() {
        news.push_str(&away(page));
    }
    for (at, (row, loss)) in fresh.enumerate() {
        if at > 0 {
            news.push('\n');
        }
        let region = name(row).to_uppercase();
        let _ = if row.shipped_grams == 0 {
            write!(
                news,
                "{region} HAS BROKEN AWAY and sends us nothing now.{}",
                why(*loss)
            )
        } else {
            write!(
                news,
                "{region} IS BREAKING AWAY and sends us less.{}",
                why(*loss)
            )
        };
    }
    news.push_str(&work_since(page, *first));
    Some(news)
}

/// The figures behind a region's card: what it sent, how its people lived and, in the full view of a region that
/// rulers on a cut hold, what its movement fields against the police and what it needs to win.
fn figures(row: &RegionAbroad, period: u64, full: bool) -> Vec<String> {
    let standing = row.standing;
    let mut lines = vec![if row.shipped_grams == 0 {
        format!("It sent us nothing in period {period}.")
    } else {
        format!(
            "It sent us {} in period {period}.",
            tonnes(row.shipped_grams)
        )
    }];
    if let Some(loss) = row.loss {
        lines.push(format!(
            "It sent us {} in the period before it broke away.",
            tonnes(loss.open_grams)
        ));
    }
    if standing.hours_given == 0 {
        return lines;
    }
    // The last count of a region that broke away is from under its old rulers, so it isn't told as today's.
    if row.loss.is_none() {
        lines.push(format!(
            "Of every 100 hours people there worked, {} went to others.",
            hours_for_others(standing)
        ));
    }
    lines.push(match in_a_hundred(standing.needs_unmet_bps, 10_000) {
        0 if standing.needs_unmet_bps == 0 => {
            "Its people got all the goods they needed.".to_owned()
        }
        0 => "Its people went without less than $1 of every $100 of goods they needed.".to_owned(),
        short => {
            format!("Of every $100 of goods they needed, they went without ${short}.")
        }
    });
    lines.push(hunger(standing));
    if full && standing.holder == RegionHolder::RulersOnACut {
        lines.push(format!(
            "For every 100 hours of police, its movement has {}. It wins past {}.",
            in_a_hundred(standing.movement_hours, standing.police_hours),
            in_a_hundred(standing.hours_back, standing.hours_given).min(100)
        ));
        if standing.aid_hours > 0 {
            lines.push(format!(
                "Of every 100 hours the movement has, {} come from revolutions abroad.",
                in_a_hundred(standing.aid_hours, standing.movement_hours)
            ));
        }
    }
    lines
}

/// Who died of hunger in a region (ADR393), and why nobody did where nobody did.
fn hunger(standing: RegionStanding) -> String {
    let meals = 100 - in_a_hundred(standing.food_short_bps, 10_000).min(100);
    let worst = format!("Its worst-off households had {meals} of every 100 meals they needed");
    match (standing.starved, standing.food_short_bps) {
        (0, 0) => "They had all the food they needed, so nobody died of hunger.".to_owned(),
        (0, short) if short <= BARE_BPS => {
            format!("{worst}. Nobody died of hunger, because people can live on half.")
        }
        (0, _) => {
            format!(
                "{worst}. Nobody has died of hunger yet: it takes two periods on less than half."
            )
        }
        (1, _) => format!("1 person there died of hunger. {worst}."),
        (dead, _) => format!(
            "{} people there died of hunger. {worst}.",
            human_numbers::grouped(u128::from(dead))
        ),
    }
}

/// The part of its food, in basis points, that a household can go without and bury nobody: its people share down to
/// half (ADR393).
const BARE_BPS: u64 = 5_000;

/// Of every 100 hours a movement needs to take its region, those it has: its region changes hands past 100.
/// `None` where nobody pays police there, or where no hour of the region's work comes back to it.
fn strength(standing: RegionStanding) -> Option<u128> {
    let back = standing.hours_back.min(standing.hours_given);
    (u128::from(standing.movement_hours) * u128::from(standing.hours_given) * 100)
        .checked_div(u128::from(standing.police_hours) * u128::from(back))
}

/// How a region stands, for the look of its card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hold {
    /// Rulers on a cut hold it.
    Held,
    /// Its working people hold it.
    Free,
    /// Its goods are shut out, though nobody there changed who holds it.
    Shut,
}

/// What one card of the board says, and what the box over it tells.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RegionCard {
    pub(super) region: EconomicLocation,
    pub(super) name: String,
    pub(super) hold: Hold,
    pub(super) lines: [String; 2],
    pub(super) figures: Vec<String>,
}

/// The board above its reading: one sentence, a card for each region that can break away or has, and the rest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Shown {
    pub(super) lead: String,
    pub(super) cards: Vec<RegionCard>,
    pub(super) others: String,
}

/// The regions that can break away or have.
fn fights(row: &RegionAbroad) -> bool {
    row.loss.is_some() || row.standing.holder != RegionHolder::OwnOwners
}

pub(super) fn card(row: &RegionAbroad, period: u64, full: bool) -> RegionCard {
    let standing = row.standing;
    let sent = if row.shipped_grams == 0 {
        "It sends us nothing.".to_owned()
    } else {
        format!("It sent us {}.", tonnes(row.shipped_grams))
    };
    let second = match (row.loss, strength(standing)) {
        (Some(loss), _) => format!("It broke away in period {}.", loss.since),
        (None, Some(has)) if full => {
            format!("Its movement has {has} of every 100 hours it needs to win.")
        }
        _ if standing.hours_given > 0 => format!(
            "{} of every 100 hours worked there go to others.",
            hours_for_others(standing)
        ),
        _ => "How people there lived is not known yet.".to_owned(),
    };
    RegionCard {
        region: row.region,
        name: title(row),
        hold: match (row.loss, standing.holder) {
            (None, _) => Hold::Held,
            (Some(_), RegionHolder::WorkingPeople) => Hold::Free,
            (Some(_), _) => Hold::Shut,
        },
        lines: [sent, second],
        figures: figures(row, period, full),
    }
}

fn lead(page: &AbroadPage, full: bool) -> String {
    let losses = losses(page);
    let Some((_, first)) = losses.first() else {
        let nearest = page
            .regions
            .iter()
            .filter(|row| full && fights(row))
            .filter_map(|row| Some((strength(row.standing)?, row)))
            .max_by_key(|(has, _)| *has);
        return nearest.map_or_else(
            || "No region has broken away yet, so their goods still come here.".into(),
            |(_, row)| {
                format!(
                    "No region has broken away yet. The movement in {} is the closest to winning.",
                    name(row)
                )
            },
        );
    };
    format!("{}{}", away(page), work_since(page, *first))
}

/// What the board shows above its reading, where it has a page to read.
pub(super) fn shown(
    client: &OrganizerClient,
    session: &ObserverSession,
    classes: Option<&ClassGraphReading>,
) -> Option<Shown> {
    strike_fund::live_view(client, session)?;
    let page = page_at(client, session.viewed_tick)?;
    let full = matches!(
        classes.and_then(|reading| reading.graph_at(page.period)),
        Some(ClassGraph::Full(_))
    );
    let (fighting, others): (Vec<_>, Vec<_>) = page.regions.iter().partition(|row| fights(row));
    let others: Vec<_> = others.into_iter().map(name).collect();
    Some(Shown {
        lead: lead(page, full),
        cards: fighting
            .into_iter()
            .map(|row| card(row, page.period, full))
            .collect(),
        others: if others.is_empty() {
            String::new()
        } else {
            format!(
                "Held by their own owners, so none of them breaks away: {}.",
                listed(&others)
            )
        },
    })
}

/// The rules of the board, each told by the box over its name.
pub(super) const RULES: &Rules = &[
    (
        "What imperial rent is",
        &["It's the labour from abroad that wages here command past the hours worked here."],
    ),
    (
        "How a region breaks away",
        &[
            "A region breaks away once its people live better with their own movement than by going along.",
            "Two parts settle it: the movement's hours against the hours of the police, and the hours that wages bring back against the hours worked. Once the first part is the larger, the region changes hands.",
            "A movement that wins sends its people to the ones still fighting.",
        ],
    ),
    (
        "What it does here",
        &[
            "The region's goods stop, shops and workplaces run short, and the order has less to pay people here with.",
            "A household that loses that pay does not turn to us by itself. It turns to fascism or is left stranded, unless a movement has shown that it keeps people alive.",
        ],
    ),
];

/// The body of the reading. `classes` is the class hypergraph the reading asked for when it opened.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    classes: Option<&ClassGraphReading>,
) -> String {
    if strike_fund::live_view(client, session).is_none() {
        return "The world abroad is read at the live period. Return Live to read it.".into();
    }
    let Some(page) = page_at(client, session.viewed_tick) else {
        return "This campaign's world counts no goods from abroad by region.".into();
    };
    let graph = classes.and_then(|reading| reading.graph_at(page.period));
    let mut text = String::new();
    if let Some((_, first)) = losses(page).first() {
        let _ = writeln!(
            text,
            "AT HOME, SINCE THE FIRST BROKE AWAY\nPeriod {} against period {}, the last before the break. Other things moved in that time too.",
            page.period,
            first.since.saturating_sub(1)
        );
        for line in home_lines(first.home, page.home) {
            let _ = writeln!(text, "{line}");
        }
    } else {
        text.push_str("AT HOME\n");
        for line in home_lines(page.home, page.home) {
            let _ = writeln!(text, "{}", line.trim_end_matches(", as before"));
        }
    }
    text.push_str("\nWHERE HOUSEHOLDS TURN\n");
    match graph {
        Some(ClassGraph::Full(graph)) => {
            closing_report::append_corners(&mut text, page.period, graph);
        }
        Some(ClassGraph::Public(_)) => text.push_str(
            "Not known in the known-only view. Where a household stands is no public statistic; the full view counts it.\n",
        ),
        None => {
            let _ = writeln!(
                text,
                "{}",
                classes
                    .and_then(ClassGraphReading::words)
                    .unwrap_or_else(|| "Not read yet.".into())
            );
        }
    }
    text
}
