//! The world abroad (ADR392): what each region sends the country, which regions have broken away, and what the
//! loss does at home.
//!
//! The reading and the period's news read one page of the organizer's snapshot, `AbroadPage`: customs' count of
//! what each region sent, and the counties' people at work, the cost of a person's needed goods and the classes'
//! imperial rent, as the period closed and as each region's last open period closed. Where households stand is no
//! public statistic, so the reading counts it from the class hypergraph, in the full view alone.
use super::ui::OrganizerAction;
use super::{closing_report, strike_fund, OrganizerClient, OrganizerInspector};
use crate::class_graph::read::{ClassGraph, ClassGraphReading};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::observer_map3d::money_map::region_name;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_persistence::runtime_session::{AbroadPage, HomeMeasures, RegionAbroad, RegionLoss};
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
        EconomicLocation::Foreign(region) => region_name(region).to_owned(),
        other => other.to_string(),
    }
}

fn tonnes(grams: u64) -> String {
    format!(
        "{} tonnes",
        human_numbers::grouped((grams / GRAMS_PER_TONNE).into())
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
fn home_lines(before: HomeMeasures, now: HomeMeasures) -> [String; 3] {
    let people = |home: HomeMeasures| human_numbers::grouped(home.at_work.into());
    let price = |home: HomeMeasures| {
        if home.needs_price_micros == 0 {
            "not known".to_owned()
        } else {
            human_numbers::currency_to_cent(home.needs_price_micros.into())
        }
    };
    let rent =
        |home: HomeMeasures| human_numbers::micro_hours_to_hour(home.rent_micro_hours.into());
    [
        format!(
            "People at work in the counties · {}",
            moved(people(before), people(now))
        ),
        format!(
            "What a person's needed goods cost a period · {}",
            moved(price(before), price(now))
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
                "{} HAS BROKEN AWAY. It sent this country {} last period and nothing in this one.",
                region.to_uppercase(),
                tonnes(loss.open_grams)
            )
        } else {
            writeln!(
                news,
                "{} IS BREAKING AWAY. It sent this country {} in this period, from {} in the last.",
                region.to_uppercase(),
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
    text.push('\n');
    match losses(page).first() {
        Some((_, first)) => {
            let _ = writeln!(
                text,
                "AT HOME, SINCE THE FIRST BROKE AWAY\nEach figure is period {}'s, against period {}'s, the last before the break. Other things moved in that time too.",
                page.period,
                first.since.saturating_sub(1)
            );
            for line in home_lines(first.home, page.home) {
                let _ = writeln!(text, "{line}");
            }
        }
        None => {
            text.push_str("AT HOME\nNo region has broken away.\n");
            for line in home_lines(page.home, page.home) {
                let _ = writeln!(text, "{}", line.trim_end_matches(", as before"));
            }
        }
    }
    text.push_str("\nWHERE HOUSEHOLDS TURN\n");
    match classes.and_then(|reading| reading.graph_at(page.period)) {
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
    text.push_str("\nImperial rent is the labour from abroad that wages here command past the hours worked here. When a region breaks away its goods stop, shops and workplaces run short, and the order has less to pay people here with. A household that loses that pay does not turn to us by itself. It turns to fascism or is left stranded, unless a movement has shown that it keeps people alive.");
    text
}
