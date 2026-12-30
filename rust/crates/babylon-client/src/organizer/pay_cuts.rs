//! The news of pay cuts (ADR323, PF4 and PF15; the events design, E4 and E5): who cut pay at the close, whose pay
//! it is and how far it has fallen since the campaign opened, and the board to answer it from.
//!
//! A close can cut pay at most workplaces of the county, period after period, so the news is ordered by reach and
//! by what is new, as E5 orders it. A cut where our members work is told whole, each time. The county's other cuts
//! are two sentences (ADR410 L11): how many workplaces cut and whom it hit, and the one that weighs most, the
//! first cuts by the people and the others by how far pay has fallen. Where to organize states the cut at every
//! workplace. The rest of the country is one line. Every figure is the committed view's: the client divides two of
//! its rates for a share, adds up the people, and computes nothing else.
use super::strike_sites;
use super::workspace::DispatchDestination;
use super::OrganizerInspector;
use crate::human_numbers;
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{OrganizerCountyWorkplace, OrganizerPayCut, OrganizerStrikeTerms};
use std::cmp::Reverse;
use std::fmt::Write as _;

/// The news of the close's pay cuts, and the boards that answer it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct PayCutNews {
    /// The cuts where our members work, for the head of the period's news.
    pub(super) ours: Vec<String>,
    /// The county's other cuts and the country's, for after our own work.
    pub(super) others: Vec<String>,
    /// The readings the news leads to, each with the words of its link.
    pub(super) boards: Vec<(&'static str, DispatchDestination)>,
}

/// Whether the organization has members at `workplace`: its own, or one where it may call besides.
fn ours(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    view.other_strike_workplaces.contains(&workplace) || is_own(view, workplace)
}

/// Whether `workplace` is the organization's own: the view's lists name every other.
pub(super) fn is_own(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    !view.other_strike_workplaces.contains(&workplace)
        && !view
            .county_workplaces
            .iter()
            .any(|row| row.workplace == workplace)
}

/// The place a call or a label names: `None` for our own workplace.
fn named(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> Option<OrganizerStrikeTerms> {
    (!is_own(view, workplace)).then_some(workplace)
}

/// A workplace's name in a line that says already which county it is in.
fn short_name(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> String {
    let name = strike_sites::workplace_name(view, named(view, workplace));
    name.split_once(": ")
        .map_or(name.clone(), |(_, trade)| trade.to_owned())
}

fn people(count: u64) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 { "person" } else { "people" }
    )
}

fn workplaces(count: u128) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(count),
        if count == 1 {
            "workplace"
        } else {
            "workplaces"
        }
    )
}

/// How far `new` is under `old`, in tenths of a percent to the nearest: `None` where it is not under it.
fn tenths_under(old: i128, new: i128) -> Option<i128> {
    if old <= 0 || new >= old {
        return None;
    }
    let halves = old.checked_sub(new)?.checked_mul(2_000)?.checked_div(old)?;
    Some((halves + 1) / 2)
}

fn share(tenths: i128) -> String {
    if tenths % 10 == 0 {
        format!("{}%", tenths / 10)
    } else {
        format!("{}.{}%", tenths / 10, tenths % 10)
    }
}

/// How far pay at a workplace is under what it was when the campaign opened.
fn since_opening(cut: &OrganizerPayCut) -> Option<i128> {
    tenths_under(
        cut.opening_rate_micros_per_hour,
        cut.new_rate_micros_per_hour,
    )
}

/// Whether the close's cut is the workplace's first: until it, the workplace paid what it opened with.
fn first(cut: &OrganizerPayCut) -> bool {
    cut.old_rate_micros_per_hour == cut.opening_rate_micros_per_hour
}

/// The rates of a cut and its size.
fn rates(cut: &OrganizerPayCut) -> String {
    let fall = tenths_under(cut.old_rate_micros_per_hour, cut.new_rate_micros_per_hour)
        .map_or_else(String::new, |tenths| {
            format!(", a cut of {}", share(tenths))
        });
    format!(
        "from {} to {} an hour{fall}",
        human_numbers::money(cut.old_rate_micros_per_hour),
        human_numbers::money(cut.new_rate_micros_per_hour),
    )
}

/// The line of a cut where our members work: the rates, the people, the fall since the campaign opened, and what a
/// call there would win now, where the world forecasts one.
fn our_line(view: &OrganizerView, cut: &OrganizerPayCut) -> String {
    let place = named(view, cut.workplace);
    let mut line = format!(
        "PAY CUT WHERE OUR MEMBERS WORK. {} cut the pay of {} {}.",
        strike_sites::workplace_name(view, place),
        people(cut.workers),
        rates(cut),
    );
    if let Some(fall) = since_opening(cut).filter(|_| !first(cut)) {
        let _ = write!(
            line,
            " Pay there is {} under what it was when the campaign opened.",
            share(fall)
        );
    }
    if let Some(row) = strike_sites::forecast_at(view, place) {
        let _ = match strike_sites::most_won(row) {
            Some((steps, _)) => write!(
                line,
                " A call there now would win up to {}.",
                super::presentation::asked_percent(steps)
            ),
            None => write!(line, " No call there is sure to win now."),
        };
    }
    line
}

fn total(rows: &[&OrganizerPayCut]) -> String {
    // A sum of the view's counts of people cannot leave `u128`.
    let sum: u128 = rows.iter().map(|cut| u128::from(cut.workers)).sum();
    format!("{} people", human_numbers::grouped(sum))
}

/// What a workplace that cut pay before pays now: the rate and the fall since the campaign opened.
fn down_to(cut: &OrganizerPayCut) -> String {
    let fall = since_opening(cut).map_or_else(String::new, |tenths| {
        format!(", {} less than when the campaign opened", share(tenths))
    });
    format!(
        "down to {} an hour{fall}",
        human_numbers::money(cut.new_rate_micros_per_hour),
    )
}

/// One sentence on how many workplaces of the county did `what` and whom it hit, and one on the first of `rows`,
/// which `lead` introduces and `words` tells. The board holds the figures of every other.
fn county_line(
    view: &OrganizerView,
    rows: &[&OrganizerPayCut],
    [what, lead]: [&str; 2],
    words: impl Fn(&OrganizerPayCut) -> String,
) -> Option<String> {
    let told = *rows.first()?;
    let (place, hit) = (short_name(view, told.workplace), people(told.workers));
    let words = words(told);
    Some(if rows.len() == 1 {
        format!("{place} {what}: {hit} there {words}.")
    } else {
        format!(
            "{} in the county {what}, for {}. {lead} {place}: {hit} there {words}.",
            workplaces(rows.len() as u128),
            total(rows)
        )
    })
}

/// The county's cuts where we have no members: the first cuts by their rates, those of the most people first; then
/// the workplaces that cut again, those whose pay has fallen furthest first.
fn county_lines(view: &OrganizerView, cuts: &[&OrganizerPayCut]) -> Vec<String> {
    let (mut firsts, mut again): (Vec<&OrganizerPayCut>, Vec<&OrganizerPayCut>) =
        cuts.iter().copied().partition(|cut| first(cut));
    firsts.sort_by_key(|cut| (Reverse(cut.workers), cut.workplace.site_id));
    again.sort_by_key(|cut| {
        (
            Reverse(since_opening(cut)),
            Reverse(cut.workers),
            cut.workplace.site_id,
        )
    });
    [
        county_line(
            view,
            &firsts,
            ["cut pay for the first time", "The biggest is"],
            |cut| {
                let went = if cut.workers == 1 { "goes" } else { "go" };
                format!("{went} {}", rates(cut))
            },
        ),
        county_line(
            view,
            &again,
            ["cut pay again", "Pay has fallen furthest at"],
            |cut| {
                let are = if cut.workers == 1 { "is" } else { "are" };
                format!("{are} {}", down_to(cut))
            },
        ),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// The news of the pay cuts at the close the view is of.
pub(super) fn news(view: &OrganizerView) -> PayCutNews {
    let Some(cuts) = view.pay_cuts.as_ref() else {
        return PayCutNews::default();
    };
    let (members, others): (Vec<&OrganizerPayCut>, Vec<&OrganizerPayCut>) = cuts
        .county
        .iter()
        .partition(|cut| ours(view, cut.workplace));
    let mut news = PayCutNews {
        ours: members.iter().map(|cut| our_line(view, cut)).collect(),
        others: county_lines(view, &others),
        boards: Vec::new(),
    };
    if cuts.elsewhere_workplaces > 0 {
        news.others.push(format!(
            "In the rest of the country, {} cut the pay of {}.",
            workplaces(u128::from(cuts.elsewhere_workplaces)),
            people(cuts.elsewhere_workers)
        ));
    }
    if !members.is_empty() && view.strike.is_some() {
        news.boards.push((
            strike_sites::TITLE,
            DispatchDestination::Inspector(OrganizerInspector::StrikeSites),
        ));
    }
    if !others.is_empty() && !view.county_workplaces.is_empty() {
        news.boards.push((
            super::organize_sites::TITLE,
            DispatchDestination::Inspector(OrganizerInspector::OrganizeSites),
        ));
    }
    news
}

/// The county's workplaces in the order Where to organize lists them: those that cut pay at the close first, those
/// of the most people before the rest, then every other as the campaign lists it.
pub(super) fn cuts_first(view: &OrganizerView) -> Vec<&OrganizerCountyWorkplace> {
    let hit = |workplace: OrganizerStrikeTerms| {
        view.pay_cuts
            .iter()
            .flat_map(|cuts| &cuts.county)
            .find(|cut| cut.workplace == workplace)
            .map(|cut| cut.workers)
    };
    let mut rows: Vec<&OrganizerCountyWorkplace> = view.county_workplaces.iter().collect();
    rows.sort_by_key(|row| Reverse(hit(row.workplace)));
    rows
}

/// What `workplace` pays an hour since its employer cut pay at the close, which everybody knows.
pub(super) fn cut_to(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> Option<i128> {
    let cuts = &view.pay_cuts.as_ref()?.county;
    let cut = cuts.iter().find(|cut| cut.workplace == workplace)?;
    Some(cut.new_rate_micros_per_hour)
}

/// The cut at `workplace` in one sentence, for its card.
pub(super) fn card_line(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> Option<String> {
    let cut = view
        .pay_cuts
        .as_ref()?
        .county
        .iter()
        .find(|cut| named(view, cut.workplace) == Some(workplace))?;
    Some(format!(
        "It cut pay to {} an hour, for {}.",
        human_numbers::money(cut.new_rate_micros_per_hour),
        people(cut.workers)
    ))
}

/// The line a board states under `workplace` where its employer cut pay at the close.
pub(super) fn board_line(
    view: &OrganizerView,
    workplace: Option<OrganizerStrikeTerms>,
) -> Option<String> {
    let cut = view
        .pay_cuts
        .as_ref()?
        .county
        .iter()
        .find(|cut| named(view, cut.workplace) == workplace)?;
    let mut line = format!(
        "Pay there · cut at the close {}, for {}",
        rates(cut),
        people(cut.workers)
    );
    if let Some(fall) = since_opening(cut).filter(|_| !first(cut)) {
        let _ = write!(
            line,
            "; {} under what it was when the campaign opened",
            share(fall)
        );
    }
    Some(line)
}
