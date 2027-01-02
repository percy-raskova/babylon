//! Where to organize (ADR360): each workplace of the organization's county besides its own where it
//! may organize, and what the organization knows of each.
//!
//! The reading answers its own question. Where to strike weighs a call where our members work; this
//! page says where to win members first. It reads only the committed organizer view of the live
//! period. The workplaces are the campaign's, captured when it opened (R2). The forecast of a call
//! at a workplace is the world's (ADR349 R5). The known view shows it at a workplace the
//! organization has investigated or where it already has members (R7); god mode's full view shows
//! it at every one. A figure the view does not carry is stated as not known, with what is missing,
//! and is never shown as zero (UI-07). The cards of `organize_cards` lead the reading and hold the acts.
use super::pay_cuts;
use super::strike_cards::{self, Chance};
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{OrganizerView, PeopleThere};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerCountyWorkplace, OrganizerInquiry, OrganizerRefusal,
    OrganizerStrikeForecast, OrganizerStrikeTerms,
};
use std::cmp::Ordering;
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Where to organize";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "Where do we organize next, and what do we know of each workplace?";

/// What an act at a county workplace does, as the reading states it under the list (R3, R4, R7).
const ACTS: &str = "Investigate · the organizer alone, on the hours of a question, learns what a call there would cost the employer and the strikers. This reading shows it from then on.\nOrganize here · a contact, on the hours of a contact, invites the households paid there that are ready to act with us, as readiness stands at our workplace. Those that join are our members there, and a call may then be put there.";

/// Whether the board offers the reading: the live view lists workplaces of the county where we
/// may organize.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    super::strike_fund::live_view(client, session)
        .is_some_and(|view| !view.county_workplaces.is_empty())
}

/// Whether the view lists `workplace` as one of the county's where we may organize.
pub(super) fn listed(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    view.county_workplaces
        .iter()
        .any(|row| row.workplace == workplace)
}

/// Why the view refuses an act at a county workplace before review, as the contract refuses it
/// (R2): no such act where the campaign captured no county, and none at a workplace it did not
/// capture. `None` for every other practice.
pub(super) fn refusal(view: &OrganizerView, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
    let workplace = babylon_practice_contract::county_act_workplace(choice)?;
    if view.county_workplaces.is_empty() {
        return Some(OrganizerRefusal::OrganizeAtUnavailable);
    }
    (!listed(view, workplace)).then_some(OrganizerRefusal::NotACountyWorkplace)
}

/// Whether one of the reading's controls is shown now, or `None` for any other control: the
/// board's control that opens it, and, while it is open, the acts at the workplaces it lists.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::OrganizeSites) => {
            Some(open.lists_boards() && has_entry(client, session))
        }
        OrganizerAction::Choose(
            OrganizerChoice::OrganizeAt { workplace }
            | OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace)),
        ) if open == OrganizerInspector::OrganizeSites => Some(
            super::strike_fund::live_view(client, session)
                .is_some_and(|view| listed(view, workplace)),
        ),
        _ => None,
    }
}

/// The words for a workplace of the county: our own by its label, another by its label as the economy's source writes
/// it, or by its site where the view lists it without one.
pub(super) fn workplace_name(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> String {
    if super::membership::lives_there(workplace) {
        return super::membership::AT_HOME.into();
    }
    let mut listed = view.county_workplaces.iter();
    if let Some(row) = listed.find(|row| row.workplace == workplace) {
        row.label.clone()
    } else if pay_cuts::is_own(view, workplace) {
        view.workplace_label.clone()
    } else {
        format!(
            "A workplace of the county (site {})",
            super::strike_sites::site_words(workplace)
        )
    }
}

/// How much a reading shows (R7): what the organization knows, or in god mode's full view the
/// forecast at every workplace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown {
    /// What the organization knows.
    Known,
    /// God mode's full view.
    Full,
}

/// The last period the organization investigated `workplace`, if it has.
pub(super) fn investigated(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> Option<u64> {
    view.investigated_workplaces
        .iter()
        .find(|row| row.workplace == workplace)
        .map(|row| row.period)
}

/// Whether `choice` is an investigation that the period just closed carried out.
pub(super) fn just_investigated(view: &OrganizerView, choice: OrganizerChoice) -> bool {
    matches!(
        choice,
        OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace))
            if investigated(view, workplace) == Some(view.period)
    )
}

/// The households of our member shares at `workplace`, as the meeting notice lists them, or
/// `None` where it lists none there.
pub(super) fn members_at(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> Option<u128> {
    let mut slices =
        view.meeting.as_ref()?.slices.iter().filter(|slice| {
            slice.site_id == workplace.site_id && slice.unit_id == workplace.unit_id
        });
    // A sum of at most the notice's rows of `u64` cannot leave `u128`; one that did would be no count.
    let households = slices.try_fold(0_u128, |sum, slice| {
        sum.checked_add(u128::from(slice.households))
    })?;
    (households > 0).then_some(households)
}

/// Whether we have members at `workplace` or have investigated it.
pub(super) fn known_to_us(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    investigated(view, workplace).is_some() || members_at(view, workplace).is_some()
}

/// The county's workplaces as the reading lists them: those we know, then those that cut pay at the close, then
/// every other by what its employer takes for each dollar of wages, the most first (ADR406 R5). That order is what
/// any reader of its published books could tell; what a call there would do stays unknown until we investigate.
fn known_first(view: &OrganizerView) -> Vec<&OrganizerCountyWorkplace> {
    let rank = |row: &OrganizerCountyWorkplace| {
        if known_to_us(view, row.workplace) {
            0
        } else if super::pay_cuts::board_line(view, Some(row.workplace)).is_some() {
            1
        } else {
            2
        }
    };
    let mut rows = super::pay_cuts::cuts_first(view);
    rows.sort_by(|a, b| {
        rank(a).cmp(&rank(b)).then_with(|| {
            if rank(a) < 2 {
                Ordering::Equal
            } else {
                takes_the_most(view, a.workplace, b.workplace)
            }
        })
    });
    rows
}

/// Orders two workplaces by what the employer takes for each dollar of wages, the most first; one whose books show
/// no wages comes last.
fn takes_the_most(
    view: &OrganizerView,
    a: OrganizerStrikeTerms,
    b: OrganizerStrikeTerms,
) -> Ordering {
    let books = |workplace| {
        forecast_at(view, workplace)
            .filter(|row| row.strikers_pay_micros > 0)
            .map(|row| (row.lost_usual_profit_micros, row.strikers_pay_micros))
    };
    match (books(a), books(b)) {
        (Some((profit, pay)), Some((other_profit, other_pay))) => other_profit
            .saturating_mul(pay)
            .cmp(&profit.saturating_mul(other_pay)),
        (one, other) => other.is_some().cmp(&one.is_some()),
    }
}

/// The workplace of the county to investigate next: of those we haven't, the one whose employer takes the most for
/// each dollar of wages. A cut in pay is a reason to talk to people there, and it says nothing of what a call would
/// do to the employer, so it does not move a workplace up here as it does in the list.
pub(super) fn first_to_investigate(view: &OrganizerView) -> Option<String> {
    known_first(view)
        .into_iter()
        .filter(|row| investigated(view, row.workplace).is_none())
        .min_by(|a, b| takes_the_most(view, a.workplace, b.workplace))
        .map(|row| workplace_name(view, row.workplace))
}

/// The forecast of a call at `workplace` the view carries: as a place we may call, or as another
/// workplace of the county.
fn forecast_at(
    view: &OrganizerView,
    workplace: OrganizerStrikeTerms,
) -> Option<&OrganizerStrikeForecast> {
    view.strike_forecast
        .iter()
        .chain(&view.county_forecast)
        .find(|row| row.workplace == workplace)
}

/// A workplace of the county that we have investigated and where a call is sure to win: the one it wins the
/// most at.
pub(super) fn known_win(view: &OrganizerView) -> Option<String> {
    view.county_forecast
        .iter()
        .filter(|row| investigated(view, row.workplace).is_some())
        .filter(|row| super::strike_sites::contract_at(view, row.workplace).is_none())
        .filter_map(|row| Some((super::strike_sites::most_won(row)?.0, row.workplace)))
        .max_by_key(|(steps, _)| *steps)
        .map(|(_, workplace)| workplace_name(view, workplace))
}

/// Whether the known view may show what a call at `workplace` would do (ADR360 R7).
fn forecast_is_known(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    investigated(view, workplace).is_some() || view.other_strike_workplaces.contains(&workplace)
}

/// What `workplace` pays an hour, where we know it: by the forecast there, or by a cut in the papers.
pub(super) fn pays(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> Option<i128> {
    let known = super::pay_cuts::is_own(view, workplace) || forecast_is_known(view, workplace);
    forecast_at(view, workplace)
        .filter(|_| known)
        .map(|row| row.rate_micros_per_hour)
        .or_else(|| super::pay_cuts::cut_to(view, workplace))
}

/// How many of our member households work at a place, in one sentence.
pub(super) fn with_us(households: u128) -> String {
    if households == 1 {
        "1 household there is with us.".into()
    } else {
        format!(
            "{} households there are with us.",
            human_numbers::grouped(households)
        )
    }
}

/// The people at `workplace`, where a period has closed.
fn people_at(people: &[PeopleThere], workplace: OrganizerStrikeTerms) -> Option<PeopleThere> {
    people
        .iter()
        .find(|row| row.workplace == workplace)
        .copied()
}

/// A workplace can have nobody on the payroll or a full crew with nobody missed (ADR425 C10).
pub(super) fn left_out(there: &PeopleThere) -> String {
    let count = human_numbers::grouped;
    match (there.at_work, there.left_out) {
        (0, _) => "Nobody was employed here at the last close.".into(),
        (1, 0) => {
            "1 person works here, and nobody on a wage is left out of the benefits of imperialism."
                .into()
        }
        (1, _) => "The 1 person who works here is left out of the benefits of imperialism.".into(),
        (workers, 0) => format!(
            "{} people work here, and nobody on a wage is left out of the benefits of imperialism.",
            count(workers.into())
        ),
        (workers, missed) => format!(
            "{} of the {} people there {} left out of the benefits of imperialism.",
            count(missed.into()),
            count(workers.into()),
            if missed == 1 { "is" } else { "are" }
        ),
    }
}

/// Meetings cover the last year. The people won are those who still qualify at the close. They "come over", as the
/// board's rules say, because the households that joined us are counted apart.
pub(super) fn met(there: &PeopleThere) -> Option<String> {
    let count = human_numbers::grouped;
    let mut lines = Vec::new();
    if there.met > 0 {
        let people = if there.met == 1 { "person" } else { "people" };
        lines.push(format!(
            "We met {} {people} there in the last year.",
            count(there.met.into())
        ));
    }
    if there.came_over > 0 || (there.met > 0 && there.left_out > 0) {
        lines.push(match there.came_over {
            0 => "None of the people left out has come over yet.".into(),
            1 => "1 of the people left out has come over.".into(),
            many => format!(
                "{} of the people left out have come over.",
                count(many.into())
            ),
        });
    }
    (!lines.is_empty()).then(|| lines.join(" "))
}

/// Our workplace is a reading only. The cards below it offer acts at other workplaces (ADR360 R2).
pub(super) fn our_crew(view: &OrganizerView, people: &[PeopleThere]) -> Option<String> {
    let there = people
        .iter()
        .find(|row| super::pay_cuts::is_own(view, row.workplace))?;
    let mut line = format!(
        "Our workplace · {} · {}",
        view.workplace_label,
        left_out(there)
    );
    if let Some(meetings) = met(there) {
        let _ = write!(line, " {meetings}");
    }
    Some(line)
}

/// Name one largest group among the measured workplaces, including our own.
pub(super) fn most_left_out(view: &OrganizerView, people: &[PeopleThere]) -> Option<String> {
    let row = people
        .iter()
        .filter(|row| row.left_out > 0)
        .max_by_key(|row| row.left_out)?;
    let place = (!super::pay_cuts::is_own(view, row.workplace)).then_some(row.workplace);
    Some(format!(
        "Largest group left out of the benefits of imperialism · {} at {}.",
        human_numbers::grouped(row.left_out.into()),
        super::strike_sites::workplace_name(view, place)
    ))
}

/// What we know of a workplace of the county, for its card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) workplace: OrganizerStrikeTerms,
    pub(super) name: String,
    pub(super) members: Option<u128>,
    /// The people there and who is left out of the benefits of imperialism, where a period has closed.
    pub(super) people: Option<PeopleThere>,
    /// Whether we may know the forecast there; `known` is absent then only where the world disclosed none.
    pub(super) disclosed: bool,
    /// What a strike there would do, where we know it.
    pub(super) known: Option<(Chance, String)>,
    /// Why no call wins there now, where we know it.
    pub(super) why_not: Option<String>,
}

/// The county's workplaces in the reading's order, each with what we know of it.
pub(super) fn places(view: &OrganizerView, people: &[PeopleThere]) -> Vec<Place> {
    known_first(view)
        .into_iter()
        .map(|row| {
            let disclosed = forecast_is_known(view, row.workplace);
            let known = forecast_at(view, row.workplace).filter(|_| disclosed);
            let verdict = known.and_then(|row| strike_cards::verdict_at(view, row));
            Place {
                workplace: row.workplace,
                name: row.label.clone(),
                members: members_at(view, row.workplace),
                people: people_at(people, row.workplace),
                disclosed,
                why_not: known
                    .filter(|_| matches!(verdict, Some((Chance::Loses, _))))
                    .and_then(strike_cards::why_not),
                known: verdict,
            }
        })
        .collect()
}

/// What the organization knows of a call at one workplace: the forecast where the reading may
/// show it, or why it is not known.
fn append_forecast(
    text: &mut String,
    view: &OrganizerView,
    workplace: OrganizerStrikeTerms,
    shown: Shown,
) {
    if shown == Shown::Known && !forecast_is_known(view, workplace) {
        text.push_str(
            "\nThe forecast of a call there · not known. Investigate the workplace to learn it.",
        );
        return;
    }
    let Some(row) = forecast_at(view, workplace) else {
        let _ = write!(text, "\n{}", super::strike_sites::no_forecast(view));
        return;
    };
    let _ = write!(text, "\n{}", super::strike_sites::figures(row));
    for ask in &row.asks {
        let _ = write!(
            text,
            "\n{} · {}",
            super::strike_sites::ask_words(ask.asked_steps),
            super::part_walkout::outcome(ask)
        );
    }
}

/// One workplace: its name, our members there, whether we investigated it, and what we know of a
/// call there.
fn append_workplace(
    text: &mut String,
    view: &OrganizerView,
    people: &[PeopleThere],
    workplace: OrganizerStrikeTerms,
    shown: Shown,
) {
    let members = members_at(view, workplace).map_or_else(
        || "none yet".into(),
        |households| {
            format!(
                "{} {}",
                human_numbers::grouped(households),
                if households == 1 {
                    "household"
                } else {
                    "households"
                }
            )
        },
    );
    let investigation = investigated(view, workplace)
        .map_or_else(|| "not yet".into(), |period| format!("in period {period}"));
    let _ = write!(
        text,
        "\n\n{}\nOur members there · {members}\nInvestigated · {investigation}",
        workplace_name(view, workplace)
    );
    if let Some(there) = people_at(people, workplace) {
        let _ = write!(text, "\n{}", left_out(&there));
        if let Some(met) = met(&there) {
            let _ = write!(text, "\n{met}");
        }
    }
    let demand = super::strike_sites::contract_at(view, workplace)
        .and_then(|contract| super::strike_sites::bargaining_line(view, contract))
        .unwrap_or_else(|| super::organizing_demand::line(view, workplace));
    let _ = write!(text, "\n{demand}");
    if let Some(line) = super::pay_cuts::board_line(view, Some(workplace)) {
        let _ = write!(text, "\n{line}");
    }
    if let Some(line) = super::militia::line(view, workplace) {
        let _ = write!(text, "\n{line}");
    }
    append_forecast(text, view, workplace, shown);
}

/// The body of the reading.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    let Some(view) = client
        .view
        .as_ref()
        .filter(|_| client.campaign == Some(*session.campaign.as_uuid()))
    else {
        return "No workplace of the county is available.".into();
    };
    if view.county_workplaces.is_empty() {
        return "This campaign keeps no workplaces of the county besides our own, so there is nowhere else to organize.".into();
    }
    let Some(view) = super::strike_fund::live_view(client, session) else {
        return "Where to organize is read at the live period. Return Live to read it.".into();
    };
    let shown = if god_mode == GodMode::On && view_shown == Perspective::FullObserver {
        Shown::Full
    } else {
        Shown::Known
    };
    let known = |workplace| {
        known_to_us(view, workplace)
            || super::organizing_demand::card_line(view, workplace).is_some()
            || super::pay_cuts::board_line(view, Some(workplace)).is_some()
    };
    let rows: Vec<_> = known_first(view)
        .into_iter()
        .filter(|row| shown == Shown::Full || known(row.workplace))
        .collect();
    let our_crew = our_crew(view, &client.people_there);
    let mut text = if shown == Shown::Full {
        format!(
            "FULL VIEW · period {} · the forecast is shown at every workplace, investigated or not.",
            view.period
        )
    } else if rows.is_empty() {
        let hint = "A place's figures stand here once we've looked into it or have members there.";
        return our_crew.map_or_else(|| hint.into(), |crew| format!("{crew}\n\n{hint}"));
    } else {
        format!("WHAT WE KNOW · period {}", view.period)
    };
    if let Some(crew) = our_crew {
        let _ = write!(text, "\n\n{crew}");
    }
    for row in rows {
        append_workplace(&mut text, view, &client.people_there, row.workplace, shown);
    }
    if shown == Shown::Full {
        let _ = write!(text, "\n\n{ACTS}\n{}", super::organizing_demand::MEMBERS);
    }
    text.push_str("\n\nThe forecast is a reading: it changes nothing the world keeps.");
    text
}
