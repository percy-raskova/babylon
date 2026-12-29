//! The Election notice (ADR364; elections and government design G.3, L.3): it opens once when a
//! count is news, the primary's or the general's, and pauses play as a detention notice does.
//!
//! It answers what the count said, and why: each seat's count by row, who voted to keep what they
//! have, who switched, who stayed home and whom no slate reached; after a primary, each line's
//! nominee. It has no action. The known-only notice opens the rows the organization knows; god
//! mode's full view opens every row.
use super::government_read;
use super::government_words::{self as words, Names};
use super::strike_over::Opened as StrikeOverOpened;
use super::ui::OrganizerAction;
use super::{OrganizerClient, OrganizerInspector};
use crate::navigation::{GodMode, Navigation, Perspective, Workspace};
use crate::observer::ObserverSession;
use babylon_persistence::national_economy::government::CountyGovernmentPage;
use bevy::prelude::*;
use std::fmt::Write as _;
use uuid::Uuid;

/// The title of the notice, and the label of the board's control that reopens it.
pub(super) const TITLE: &str = "Election notice";

/// The decision question the notice answers (UI-10).
pub(super) const QUESTION: &str = "What did the count say, and why?";

/// The counts of `page` that are news by its period: the primary from its news, the general count
/// from its news to its seating. Each is `(the election's year, the period it is news)`.
fn news(page: &CountyGovernmentPage) -> Vec<(u16, u64)> {
    let primary = page
        .primary
        .as_ref()
        .filter(|primary| page.period >= primary.news_period)
        .map(|primary| (primary.election_year, primary.news_period));
    let general = page
        .general
        .as_ref()
        .filter(|general| page.period >= general.news_period)
        .map(|general| (general.election_year, general.news_period));
    primary.into_iter().chain(general).collect()
}

/// Whether the board offers the notice: a count of the viewed page is news.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    client.campaign == Some(*session.campaign.as_uuid())
        && client
            .government
            .as_ref()
            .filter(|page| page.period == session.viewed_tick)
            .is_some_and(|page| !news(page).is_empty())
}

/// Whether the board's control for the notice is shown now, or `None` for any other control.
pub(super) fn control_visible(
    action: OrganizerAction,
    client: &OrganizerClient,
    session: &ObserverSession,
    open: OrganizerInspector,
) -> Option<bool> {
    (action == OrganizerAction::Inspect(OrganizerInspector::Election))
        .then(|| open.lists_boards() && has_entry(client, session))
}

/// Whether `next`, the page of the live period `period`, holds a count that is news in that period
/// and that `previous`, the page the organizer last read, did not hold as news.
pub(super) fn is_new(
    previous: Option<&CountyGovernmentPage>,
    next: Option<&CountyGovernmentPage>,
    period: u64,
) -> bool {
    let Some(next) = next.filter(|page| page.period == period) else {
        return false;
    };
    let seen = previous.map_or_else(Vec::new, news);
    news(next)
        .into_iter()
        .any(|count| count.1 == period && !seen.contains(&count))
}

/// What the message line says when a count's news pauses play.
pub(super) fn pause_message(period: u64) -> String {
    format!("Play paused: the county's count is news in period {period}. Read the election notice.")
}

/// How our own races came out in the counts that are news, and what each win brings.
fn results(page: &CountyGovernmentPage, names: Names<'_>) -> String {
    let ballot = "We stand for it in the general election.";
    let counted = page
        .primary
        .iter()
        .filter(|primary| page.period >= primary.news_period);
    let primary = counted.flat_map(|primary| {
        primary
            .contests
            .iter()
            .filter_map(|contest| words::our_result(contest, ballot, names))
            .chain(words::unopposed_result(primary, ballot, names))
    });
    let general = page
        .general
        .iter()
        .filter(|general| page.period >= general.news_period)
        .flat_map(|general| {
            let seated = format!("We take it in period {}.", general.seated_period);
            general
                .contests
                .iter()
                .filter_map(move |contest| words::our_result(contest, &seated, names))
        });
    let lines: Vec<String> = primary.chain(general).collect();
    if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n\n", lines.join("\n"))
    }
}

/// The body of the notice.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    let (page, shown) = match government_read::page(client, session, view_shown, god_mode) {
        Ok(found) => found,
        Err(words) => return words,
    };
    if news(page).is_empty() {
        return format!(
            "No count is news in period {}. The notice opens when the primary's or the general's count is news.",
            page.period
        );
    }
    let ours = client.view_in(session).map(|view| view.actor_id);
    let names = Names::of(page, ours, client.county_review.as_ref());
    let results = results(page, names);
    let mut text = format!(
        "{QUESTION}\n\n{results}{TITLE} · read at period {} · {}\nEach row counts the district's households in one position: who kept what they have, who switched to the slate that reached them, who had no hour left, who stayed home, and whom no slate reached.",
        page.period,
        shown.badge()
    );
    let primary = page
        .primary
        .as_ref()
        .filter(|primary| page.period >= primary.news_period);
    if let Some(primary) = primary {
        let _ = write!(
            text,
            "\n\nTHE PRIMARY OF {} · counted in period {} · news in period {}",
            primary.election_year, primary.counted_period, primary.news_period
        );
        if primary.contests.is_empty() {
            text.push_str("\nNo primary had two slates, so none was counted.");
        }
        for contest in &primary.contests {
            words::contest(&mut text, contest, names);
        }
        words::primary_nominees(&mut text, primary, names);
    }
    let general = page
        .general
        .as_ref()
        .filter(|general| page.period >= general.news_period);
    if let Some(general) = general {
        let _ = write!(
            text,
            "\n\nTHE GENERAL ELECTION OF {} · counted in period {} · the winners take their seats in period {}",
            general.election_year, general.counted_period, general.seated_period
        );
        for contest in &general.contests {
            words::contest(&mut text, contest, names);
        }
    }
    text.push_str("\n\nThe count has no dice: each figure is what the households' own books decided. The notice has no action.");
    text
}

/// Opens the notice once for a live period in which a count is news, through the board's own
/// action.
///
/// The campaign and period it opened for are remembered when the notice shows, so a notice the
/// player closes stays closed.
pub(super) fn open_when_news(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    position: Navigation,
    strike: Res<StrikeOverOpened>,
    mut opened_for: Local<Option<(Uuid, u64)>>,
    mut actions: MessageWriter<OrganizerAction>,
) {
    // The end of a strike is read before any other news of the same turn.
    if strike.is_due(&client, &session) {
        return;
    }
    let period = session.durable_tick;
    if session.viewed_tick != period || client.campaign != Some(*session.campaign.as_uuid()) {
        return;
    }
    let Some(page) = client
        .government
        .as_ref()
        .filter(|page| page.period == period)
    else {
        return;
    };
    if !news(page).iter().any(|count| count.1 == period) {
        return;
    }
    let key = (*session.campaign.as_uuid(), period);
    if *opened_for == Some(key) {
        return;
    }
    if position.inspector() == OrganizerInspector::Election {
        *opened_for = Some(key);
    } else if position.world_live()
        && !position.touring()
        && position.workspace() == Some(Workspace::Organizer)
        && position.inspector() == OrganizerInspector::Closed
    {
        actions.write(OrganizerAction::Inspect(OrganizerInspector::Election));
    }
}
