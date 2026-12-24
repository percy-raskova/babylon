//! The world abroad (ADR392): what each region sends the country, which regions have broken away, and what the
//! loss does at home.
//!
//! The reading and the period's news read one page of the organizer's snapshot, `AbroadPage`: customs' count of
//! what each region sent, and the counties' people at work, what a person paid for needed goods, how many went without and the classes'
//! imperial rent, as the period closed and as each region's last open period closed. Where households stand is no
//! public statistic, so the reading counts it from the class hypergraph, in the full view alone.
use super::ui::OrganizerAction;
use super::{closing_report, strike_fund, OrganizerClient, OrganizerInspector};
use crate::class_graph::read::{ClassGraph, ClassGraphReading};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_map3d::money_map;
use babylon_kernel::economic_location::EconomicLocation;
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

fn name(row: &RegionAbroad) -> String {
    match row.region {
        EconomicLocation::Foreign(region) => money_map::region_name(region).to_owned(),
        other => other.to_string(),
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
fn why(row: &RegionAbroad, loss: RegionLoss) -> String {
    let Some(cause) = loss.cause else {
        return String::new();
    };
    let tipped = match cause {
        BreakCause::Movement => {
            "Their movement grew until the police their rulers pay could not hold it down."
        }
        BreakCause::RevolutionsAbroad => {
            "The revolutions before it carried them: without the people those sent, the police would have held."
        }
        BreakCause::Instability => {
            "Their rulers' taxes no longer paid for the police of the period before, and those would have held."
        }
    };
    format!(
        " Its working people hold it now. Of every 100 hours they worked, {} went to others. {tipped}",
        hours_for_others(row.standing)
    )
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
    let paid = |home: HomeMeasures| human_numbers::currency_to_cent(home.needs_paid_micros.into());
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

/// The period's news from abroad: each region that broke away in the period, and while any is away, what has
/// changed at home since the first. None while every region is open.
pub(super) fn news(page: &AbroadPage) -> Option<String> {
    let losses = losses(page);
    let (_, first) = losses.first()?;
    let mut news = String::new();
    for (row, loss) in losses.iter().filter(|(_, loss)| loss.since == page.period) {
        let region = name(row);
        let _ = if row.shipped_grams == 0 {
            writeln!(
                news,
                "{} HAS BROKEN AWAY.{} It sent this country {} last period and nothing in this one.",
                region.to_uppercase(),
                why(row, *loss),
                tonnes(loss.open_grams)
            )
        } else {
            writeln!(
                news,
                "{} IS BREAKING AWAY.{} It sent this country {} in this period, from {} in the last.",
                region.to_uppercase(),
                why(row, *loss),
                tonnes(row.shipped_grams),
                tonnes(loss.open_grams)
            )
        };
    }
    let count = losses.len();
    let _ = write!(
        news,
        "{count} of {} regions abroad {} broken away. At home, since period {}:",
        page.regions.len(),
        if count == 1 { "has" } else { "have" },
        first.since.saturating_sub(1)
    );
    for line in home_lines(first.home, page.home) {
        let _ = write!(news, "\n{line}");
    }
    Some(news)
}

fn region_line(row: &RegionAbroad) -> String {
    let sent = if row.shipped_grams == 0 {
        "nothing".to_owned()
    } else {
        tonnes(row.shipped_grams)
    };
    match row.loss {
        Some(loss) => format!(
            "{} · {sent} · broke away in period {}, sent {} before",
            name(row),
            loss.since,
            tonnes(loss.open_grams)
        ),
        None => format!("{} · {sent}", name(row)),
    }
}

/// How a region's people lived in the period: the hours they worked for others and what they needed and did not get.
fn life_line(row: &RegionAbroad) -> Option<String> {
    let standing = row.standing;
    (standing.hours_given > 0).then(|| {
        format!(
            "{} · of every 100 hours they worked, {} went to others · of every $100 of goods they needed, they went without ${}",
            name(row),
            hours_for_others(standing),
            in_a_hundred(standing.needs_unmet_bps, 10_000)
        )
    })
}

/// Where a region that rulers on a cut hold stands: in the full view, what its movement fields against its police
/// and what it needs to break away.
fn standing_line(row: &RegionAbroad, full: bool) -> Option<String> {
    let standing = row.standing;
    if standing.holder != RegionHolder::RulersOnACut || standing.hours_given == 0 {
        return None;
    }
    let mut line = name(row);
    if full {
        let _ = write!(
            line,
            " · for every 100 hours of police its movement fields {}, and breaks away past {}",
            in_a_hundred(standing.movement_hours, standing.police_hours),
            in_a_hundred(standing.hours_back, standing.hours_given).min(100)
        );
        if standing.aid_hours > 0 {
            let _ = write!(
                line,
                " · {} of its hours in 100 come from revolutions abroad",
                in_a_hundred(standing.aid_hours, standing.movement_hours)
            );
        }
    }
    Some(line)
}

/// The two sections on the regions' people: how they lived, and which of them rulers on a cut hold.
fn append_people(text: &mut String, page: &AbroadPage, full: bool) {
    let section = |text: &mut String, title: &str, lines: Vec<String>| {
        if !lines.is_empty() {
            let _ = writeln!(text, "\n{title}\n{}", lines.join("\n"));
        }
    };
    let lives = page.regions.iter().filter_map(life_line).collect();
    section(text, "HOW PEOPLE THERE LIVED", lives);
    let held = page
        .regions
        .iter()
        .filter_map(|row| standing_line(row, full))
        .collect();
    section(text, "HELD BY RULERS ON A CUT OF WHAT LEAVES", held);
}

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
    let mut text = format!(
        "{QUESTION}\n\nGOODS SENT TO THIS COUNTRY IN PERIOD {}\n",
        page.period
    );
    for row in &page.regions {
        let _ = writeln!(text, "{}", region_line(row));
    }
    let graph = classes.and_then(|reading| reading.graph_at(page.period));
    let full = matches!(graph, Some(ClassGraph::Full(_)));
    append_people(&mut text, page, full);
    text.push('\n');
    if let Some((_, first)) = losses(page).first() {
        let _ = writeln!(
                text,
                "AT HOME, SINCE THE FIRST BROKE AWAY\nEach figure is period {}'s, against period {}'s, the last before the break. Other things moved in that time too.",
                page.period,
                first.since.saturating_sub(1)
            );
        for line in home_lines(first.home, page.home) {
            let _ = writeln!(text, "{line}");
        }
    } else {
        text.push_str("AT HOME\nNo region has broken away.\n");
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
    text.push_str("\nImperial rent is the labour from abroad that wages here command past the hours worked here. A region breaks away once its people live better with their own movement than by going along. Two parts settle it: the movement's hours against the hours of the police, and the hours that wages bring back against the hours worked. Once the first part is the larger, the region changes hands. A movement that wins sends its people to the ones still fighting. When a region breaks away its goods stop, shops and workplaces run short, and the order has less to pay people here with. A household that loses that pay does not turn to us by itself. It turns to fascism or is left stranded, unless a movement has shown that it keeps people alive.");
    text
}
