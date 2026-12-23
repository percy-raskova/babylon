//! The closing report of a campaign that has run its final period (ADR341 D3, PER-403).
//!
//! The report is a reading of its own. It opens once when the campaign reaches its verdict, and
//! the board reopens it. Beside it the board offers Keep playing (ADR370): play runs on past the
//! verdict period, the verdict stays the verdict, and the report stays on the board without
//! opening by itself again. It reads only what the workspace already holds: the session and the last
//! committed organizer snapshot. A value the client does not hold is stated as not known, with
//! the reason, and is never shown as zero (UI-07).
use super::ui::{self, DetailControls, OrganizerAction};
use super::{strike_fund, OrganizerClient, OrganizerInspector};
use crate::class_graph::read::{ClassGraph, ClassGraphReading, NOT_READ};
use crate::classes::{mapping, profit};
use crate::human_numbers;
use crate::navigation::{Navigation, Workspace};
use crate::observer::{ObserverSession, SessionPhase};
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use babylon_kernel::clock::CampaignDuration;
use babylon_persistence::observer_reader::{ClassOrientation, CountyClassGraph};
use babylon_persistence::runtime_session::{
    CountyReviewProjection, OrganizerStrikeFundClosed, OrganizerStrikeNotice, OrganizerView,
};
use bevy::prelude::*;
use std::fmt::Write as _;
use uuid::Uuid;

/// The title of the reading, and the label of the board's control that reopens it.
pub(super) const TITLE: &str = "Closing report";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str = "What did our work change, and what did it run into?";

/// The label of the board's control that records the choice to play on past the verdict.
pub(super) const KEEP_PLAYING: &str = "Keep playing";

/// The period of the campaign's verdict: its final period, when it has one.
fn verdict_period(session: &ObserverSession) -> Option<u64> {
    session.duration.and_then(CampaignDuration::final_period)
}

/// Whether the campaign has reached its verdict: complete at its final period, or played on
/// past it.
fn verdict_reached(session: &ObserverSession) -> bool {
    session.phase == SessionPhase::Complete
        || (session.continued()
            && verdict_period(session).is_some_and(|last| session.durable_tick >= last))
}

/// Whether the campaign has a closing report: an organizer campaign that reached its verdict.
/// The report stays on the board after play runs on past the verdict.
pub(super) fn has_entry(session: &ObserverSession) -> bool {
    session.organizer_enabled && verdict_reached(session)
}

/// Whether the report opens by itself: at the verdict, before the player chose to play on.
fn opens_by_itself(session: &ObserverSession) -> bool {
    has_entry(session) && !session.continued() && session.phase == SessionPhase::Complete
}

/// Whether the board's control for the report, or for keeping playing past the verdict, is
/// shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    match action {
        OrganizerAction::Inspect(OrganizerInspector::ClosingReport) => {
            Some(!open.is_reading() && has_entry(session))
        }
        OrganizerAction::KeepPlaying => Some(!open.is_reading() && session.keep_playing_offered()),
        _ => None,
    }
}

/// The masthead: that the campaign is complete, and the period it ended after; or, once play
/// went on, the verdict period and the period play reached.
pub(super) fn masthead(session: &ObserverSession) -> String {
    match verdict_period(session) {
        Some(last) if session.continued() => format!(
            "The verdict at period {last} · play went on to period {}",
            session.durable_tick
        ),
        Some(last) => format!("Campaign complete · ended after period {last}"),
        None => "Campaign complete".to_owned(),
    }
}

/// The organization's reading of the final period, when the client holds it for this campaign.
/// Once play went on past the verdict, the client holds a later period's reading, not this one.
fn final_view<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<&'a OrganizerView> {
    let last = verdict_period(session).unwrap_or(session.durable_tick);
    client
        .view
        .as_ref()
        .filter(|view| client.campaign == Some(*session.campaign.as_uuid()) && view.period == last)
}

/// The report's title: the organization's name.
pub(super) fn organization(client: &OrganizerClient, session: &ObserverSession) -> String {
    final_view(client, session).map_or_else(
        || "Our organization".to_owned(),
        |view| view.organization_label.clone(),
    )
}

fn counted(count: usize, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(count as u128),
        if count == 1 { one } else { many }
    )
}

/// The body of the reading: the verdict first, then what the organization did and met.
///
/// `classes` is the class hypergraph the report asked for when it opened; the verdict counts
/// where the county's persons survive from it.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    classes: Option<&ClassGraphReading>,
) -> String {
    if !verdict_reached(session) {
        return "The campaign has not ended. The closing report opens after its final period."
            .into();
    }
    let mut text = String::new();
    append_verdict(&mut text, session, classes);
    match final_view(client, session) {
        Some(view) => {
            append_organization(&mut text, view);
            append_pay_fight(&mut text, client, view);
            append_state(&mut text, client, view);
            append_county(&mut text, client.county_review.as_ref());
        }
        None => {
            for section in [
                "OUR ORGANIZATION",
                "THE PAY FIGHT",
                "THE STATE",
                "THE COUNTY",
            ] {
                let _ = write!(
                    text,
                    "{section}\nNot known. The organization's reading of the final period is not loaded.\n\n"
                );
            }
        }
    }
    append_world(&mut text, session);
    text
}

/// The verdict at the final period (ADR176 (1); the Director's ruling of 2026-12-18, "verdit at
/// 260"): the end Wayne County settled into.
///
/// Four ends are designed (porch-02 §15): the false summit in Washington, the red-settler
/// state, the warlord archipelago and liberation. Each rests on a system the game does not run
/// yet: elections, the seizure of power and decolonization. Until one
/// does, no campaign can settle into them, and the no-pattern end, THE LONG CONTAINMENT, is the
/// verdict of every campaign. The page says so, rather than scoring a basin the world never
/// reached. Where the county's persons survive at the final period is its record: the class
/// orientation's corners, which the full view reads and the known-only view withholds.
fn append_verdict(
    text: &mut String,
    session: &ObserverSession,
    classes: Option<&ClassGraphReading>,
) {
    let last = verdict_period(session).unwrap_or(session.durable_tick);
    let _ = write!(
        text,
        "THE VERDICT · THE LONG CONTAINMENT\nAfter {last} periods Wayne County settled into none of the four ends, and the order held.\nNo other end can be reached in this build. The false summit in Washington, the red-settler state, the warlord archipelago and liberation wait on elections, the seizure of power and decolonization, which the game does not run yet. Imperial rent can already fall: The world abroad says which regions broke away.\n"
    );
    match classes.and_then(|reading| reading.graph_at(last)) {
        Some(ClassGraph::Full(graph)) => append_corners(text, last, graph),
        Some(ClassGraph::Public(_)) => text.push_str(
            "Where the county's persons survive · not known in the known-only view. Where a household survives is no public statistic; the full view counts it.\n",
        ),
        None if session.durable_tick > last => {
            let _ = writeln!(
                text,
                "Where the county's persons survive at period {last} · not known here. Play went on past the verdict, and the record keeps the class reading of the last two periods only."
            );
        }
        None => {
            let words = classes
                .and_then(ClassGraphReading::words)
                .unwrap_or_else(|| NOT_READ.into());
            let _ = writeln!(text, "Where the county's persons survive · {words}");
        }
    }
    text.push('\n');
    if let Some(capital) = classes
        .and_then(|reading| reading.graph_at(last))
        .and_then(ClassGraph::capital)
    {
        text.push_str("THE RATE OF PROFIT\n");
        for line in profit::lines(capital) {
            let _ = writeln!(text, "{line}");
        }
        text.push('\n');
    }
}

/// The county's persons by corner at `period`, then each class that has persons on a corner.
pub(super) fn append_corners(text: &mut String, period: u64, graph: &CountyClassGraph) {
    let county = graph
        .classes
        .iter()
        .fold(ClassOrientation::default(), |sum, class| {
            let corners = class.orientation;
            ClassOrientation {
                unread: sum.unread.saturating_add(corners.unread),
                liberal: sum.liberal.saturating_add(corners.liberal),
                revolutionary: sum.revolutionary.saturating_add(corners.revolutionary),
                fascist: sum.fascist.saturating_add(corners.fascist),
                stranded: sum.stranded.saturating_add(corners.stranded),
            }
        });
    let Some(line) = mapping::orientation_line(&county) else {
        let _ = writeln!(
            text,
            "Where the county's persons survive · not read. The orientation read no household at period {period}."
        );
        return;
    };
    let read = county
        .order_holds()
        .saturating_add(county.revolutionary)
        .saturating_add(county.stranded);
    let _ = writeln!(
        text,
        "Where the county's persons survive at period {period} · {line}\nThe order holds {} of the {} persons the orientation read.",
        human_numbers::grouped(county.order_holds().into()),
        human_numbers::grouped(read.into())
    );
    for class in &graph.classes {
        if let Some(line) = mapping::orientation_line(&class.orientation) {
            let _ = writeln!(text, "{} · {line}", mapping::class_name(class.relation));
        }
    }
}

fn append_organization(text: &mut String, view: &OrganizerView) {
    text.push_str("OUR ORGANIZATION\n");
    match &view.meeting {
        Some(notice) => {
            let _ = writeln!(text, "Members · {}", super::membership::members(notice));
        }
        None => text.push_str(
            "Members · not known. This campaign keeps no organization book, so the view carries no member count.\n",
        ),
    }
    let in_force = view
        .agreements
        .iter()
        .filter(|agreement| {
            agreement.valid_from_period <= view.period
                && view.period <= agreement.valid_through_period
        })
        .count();
    let _ = write!(
        text,
        "Agreements · {} made · {in_force} in force at period {}\nContacts · {} · {}\nPractice receipts · {}\nReports · {}\nOrganizer-hours · {} a period\n",
        human_numbers::grouped(view.agreements.len() as u128),
        view.period,
        view.workplace_partner_label,
        view.neighborhood_partner_label,
        human_numbers::grouped(u128::from(view.total_receipt_count)),
        human_numbers::grouped(u128::from(view.total_observation_count)),
        human_numbers::grouped(u128::from(view.available_hours)),
    );
}

fn append_call(text: &mut String, view: &OrganizerView, notice: OrganizerStrikeNotice) {
    match notice.call {
        Some(call) => {
            let _ = writeln!(
                text,
                "Strike call · standing since period {} · we asked {} of pay",
                call.called_period,
                counted(usize::from(call.asked_steps), "step", "steps")
            );
        }
        None => {
            let _ = writeln!(
                text,
                "Strike call · none stands at {} at period {}.",
                view.workplace_label, view.period
            );
        }
    }
    match notice.pay {
        Some(pay) => {
            let _ = writeln!(
                text,
                "Our members' pay at {} · {} an hour · {} hours in the period",
                view.workplace_label,
                human_numbers::currency(i128::from(pay.rate_micros_per_hour)),
                human_numbers::grouped(u128::from(pay.member_hours))
            );
        }
        None => text.push_str(
            "Our members' pay · not known. The world did not disclose the rate for this period.\n",
        ),
    }
}

fn append_pay_fight(text: &mut String, client: &OrganizerClient, view: &OrganizerView) {
    text.push_str("\nTHE PAY FIGHT\n");
    match view.strike {
        Some(notice) => append_call(text, view, notice),
        None => text
            .push_str("Strike call · none to report. This campaign does not weigh a pay fight.\n"),
    }
    match client
        .collection
        .as_ref()
        .filter(|terms| terms.period == view.period && terms.actor_id == view.actor_id)
    {
        Some(terms) => {
            let _ = writeln!(
                text,
                "Strike fund · {}",
                human_numbers::currency_to_cent(terms.organization_cash_micros)
            );
        }
        None => text.push_str(
            "Strike fund · not known. The balance comes with the collection terms, and this period carries none.\n",
        ),
    }
    if let Some(notice) = view.strike {
        append_fund_receipts(
            text,
            notice
                .fund
                .and_then(|fund| fund.closed)
                .filter(|closed| closed.period == view.period),
        );
    }
    text.push_str(
        "What the fight won · not known. The view carries the call and not its result.\n",
    );
}

/// What the strike fund of a campaign that offers a call took in dues and paid in strike pay
/// in the final period, from that period's receipts. The view carries no earlier period's
/// receipts, so the campaign's totals are not known.
fn append_fund_receipts(text: &mut String, closed: Option<OrganizerStrikeFundClosed>) {
    const UNKNOWN: &str =
        "not known. The world did not disclose the receipts of the period that closed.";
    match closed {
        Some(closed) if closed.dues_households == 0 => text.push_str(
            "Dues collected in the final period · none. No member household's dues took money.\n",
        ),
        Some(closed) => {
            let _ = writeln!(
                text,
                "Dues collected in the final period · {} from {}",
                human_numbers::currency_to_cent(closed.dues_micros),
                strike_fund::households(closed.dues_households)
            );
        }
        None => {
            let _ = writeln!(text, "Dues collected in the final period · {UNKNOWN}");
        }
    }
    match closed {
        Some(closed) if closed.strike_pay_households == 0 => text.push_str(
            "Strike pay paid in the final period · none. No member household was paid strike pay.\n",
        ),
        Some(closed) => {
            let _ = writeln!(
                text,
                "Strike pay paid in the final period · {} to {}",
                human_numbers::currency_to_cent(closed.strike_pay_micros),
                strike_fund::households(closed.strike_pay_households)
            );
        }
        None => {
            let _ = writeln!(text, "Strike pay paid in the final period · {UNKNOWN}");
        }
    }
    if closed.is_some() {
        text.push_str(
            "Dues and strike pay over the campaign · not known. The view carries the receipts of the final period only.\n",
        );
    }
}

fn append_state(text: &mut String, client: &OrganizerClient, view: &OrganizerView) {
    let _ = write!(
        text,
        "\nTHE STATE\nCity PD · {} at {} through period {}\nA check-in is the venue's public log. It does not say that our organizers were there.\nArrests and detentions · not known. The view carries the City PD's public check-ins only.\n",
        counted(
            client.city_pd_encounters.len(),
            "public check-in",
            "public check-ins"
        ),
        view.workplace_label,
        view.period
    );
}

fn append_county(text: &mut String, county: Option<&CountyReviewProjection>) {
    text.push_str("\nTHE COUNTY\n");
    let Some(county) = county else {
        text.push_str(
            "Not known. This campaign has no county review, so the view carries no county books.\n",
        );
        return;
    };
    let _ = writeln!(
        text,
        "{} · roster of period {}\nCounty cash · {}",
        county.administration_label,
        county.roster_period,
        human_numbers::currency_to_cent(county.cash_micros)
    );
    match county.session_period {
        Some(held) => {
            let _ = writeln!(text, "Last session · period {held}");
        }
        None => {
            let _ = writeln!(
                text,
                "Last session · none held. The county's first session is in period {}.",
                county.first_session_period
            );
        }
    }
    match county.relief_micros {
        Some(relief) => {
            let _ = writeln!(
                text,
                "Money for relief at the last session · {}",
                human_numbers::currency_to_cent(relief)
            );
        }
        None => text
            .push_str("Money for relief · not known. The view carries no session figure for it.\n"),
    }
    if let Some(debt) = &county.debt {
        let _ = writeln!(text, "{}", super::county_debt_ledger::lines(debt));
    }
    match (
        county.household_units_listed,
        county.household_units_payable,
    ) {
        (Some(listed), Some(payable)) => {
            let _ = writeln!(
                text,
                "Household units at the last session · {} listed · {} the county could pay",
                human_numbers::grouped(u128::from(listed)),
                human_numbers::grouped(u128::from(payable))
            );
        }
        _ => text.push_str(
            "Household units · not known. The view carries no session figure for them.\n",
        ),
    }
    let _ = writeln!(
        text,
        "Positions we reached · {} of {} on the roster",
        human_numbers::grouped(
            county
                .positions
                .iter()
                .filter(|position| position.contacted)
                .count() as u128
        ),
        human_numbers::grouped(county.positions.len() as u128)
    );
}

fn append_world(text: &mut String, session: &ObserverSession) {
    text.push_str(
        "\nTHE WORLD\nThe world is saved. Each completed period was saved as it closed.\n",
    );
    match session.world_hash.as_deref() {
        Some(hash) => {
            let _ = writeln!(
                text,
                "World hash at period {} · {hash}",
                session.durable_tick
            );
        }
        None => {
            text.push_str("World hash · not known. This observation carries no world hash.\n");
        }
    }
    let last = verdict_period(session).unwrap_or(session.durable_tick);
    if session.continued() {
        let _ = write!(
            text,
            "\nPlay went on after the verdict, to period {}. The verdict at period {last} stays the verdict.",
            session.durable_tick
        );
    } else if session.keep_playing_offered() {
        let _ = write!(
            text,
            "\nThe verdict stands whatever comes after it. Close this report and choose {KEEP_PLAYING} to play on past period {last}, or read our practice receipts and reports, or start another campaign from Menu."
        );
    } else {
        text.push_str(
            "\nNo later period runs. Read our practice receipts and reports, or start another campaign from Menu.",
        );
    }
}

/// One line of the report's head, in the order the page shows them.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum HeadLine {
    /// That the campaign is complete, and the period it ended after.
    Masthead,
    /// The organization's name.
    Title,
    /// The decision question.
    Question,
}

/// The report's head: masthead, title and decision question, above the body.
pub(super) fn spawn_head(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ui::column(),
        DetailControls(OrganizerInspector::ClosingReport),
    ))
    .with_children(|head| {
        head.spawn((ui::text("", 15.0, theme::YELLOW), HeadLine::Masthead));
        head.spawn((ui::text("", 34.0, theme::PAPER), HeadLine::Title))
            .insert(ObserverFontRole::Display);
        head.spawn((ui::text(QUESTION, 19.0, theme::PAPER), HeadLine::Question));
    });
}

/// Writes the head's lines from the session and the last reading.
pub(super) fn paint_head(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut lines: Query<(&HeadLine, &mut Text)>,
) {
    if !client.is_changed() && !session.is_changed() {
        return;
    }
    for (line, mut text) in &mut lines {
        let value = match line {
            HeadLine::Masthead => masthead(&session),
            HeadLine::Title => organization(&client, &session),
            HeadLine::Question => QUESTION.into(),
        };
        if text.0 != value {
            text.0 = value;
        }
    }
}

/// Opens the report once for a campaign that has completed, through the board's own action.
///
/// The campaign it opened for is remembered when the reading shows, so a report the player
/// closes stays closed. A campaign that is not complete clears the memory.
pub(super) fn open_when_complete(
    session: Res<ObserverSession>,
    position: Navigation,
    mut opened_for: Local<Option<Uuid>>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    if !has_entry(&session) {
        *opened_for = None;
        return;
    }
    if !opens_by_itself(&session) {
        return;
    }
    let campaign = *session.campaign.as_uuid();
    if *opened_for == Some(campaign) {
        return;
    }
    if position.inspector() == OrganizerInspector::ClosingReport {
        *opened_for = Some(campaign);
    } else if position.world_live()
        && !position.touring()
        && position.workspace() == Some(Workspace::Organizer)
        && position.inspector() == OrganizerInspector::Closed
    {
        actions.write(OrganizerAction::Inspect(OrganizerInspector::ClosingReport));
    }
}
