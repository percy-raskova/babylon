//! Which page of the county's government a reading shows, and the read that fills the full view
//! (ADR364; elections and government design G.3).
//!
//! The known-only page comes on the organizer's snapshot: what the organization knows, public
//! records whole and a count's rows only where it knows the position. God mode's full page is the
//! full observer's read of the committed frame, `ObserverEconomyReader::county_government`: every
//! count whole, before it is news, with every household row, and the county's ledger. A reading
//! shows the full page only while the session is keyed to the full view, which god mode opens
//! (UI-09). The two pages never mix on one reading.

use babylon_persistence::identity::CampaignId;
use babylon_persistence::national_economy::government::CountyGovernmentPage;
use babylon_persistence::observer_reader::ObserverEconomyReader;
use bevy::prelude::*;
use bevy::tasks::{self, AsyncComputeTaskPool, Task, TaskPool};

use super::{OrganizerClient, OrganizerInspector};
use crate::navigation::{GodMode, Navigation, Perspective, WorldLive};
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_io::ObserverSet;

/// Which page a reading shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shown {
    /// What the organization knows.
    Known,
    /// God mode's full view.
    Full,
}

impl Shown {
    /// The page's badge.
    pub(super) const fn badge(self) -> &'static str {
        match self {
            Self::Known => "KNOWN ONLY · public records whole; a count's rows only where we contacted the position or reached or investigated its workplace; the county's ledger only with a seat",
            Self::Full => "FULL VIEW · god mode: every count whole before it is news, with every household row, and the county's ledger",
        }
    }
}

type Answer = Result<Option<CountyGovernmentPage>, String>;

/// The full view's read of one observation: what was asked, the read in flight and its answer.
#[derive(Default)]
pub(crate) struct GovernmentRead {
    asked: Option<ObservationContext>,
    pending: Option<Task<Answer>>,
    answer: Option<Answer>,
}

impl GovernmentRead {
    /// Holds `answer` as the read of `context`, as a finished read does.
    #[cfg(test)]
    pub(crate) fn answered(context: ObservationContext, answer: Answer) -> Self {
        Self {
            asked: Some(context),
            pending: None,
            answer: Some(answer),
        }
    }
}

/// The page a reading shows, and which it is; or the words that say why none shows.
pub(super) fn page<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> Result<(&'a CountyGovernmentPage, Shown), String> {
    if client.campaign != Some(*session.campaign.as_uuid()) {
        return Err("No county government is available.".into());
    }
    let context = session.context();
    if god_mode == GodMode::On
        && view_shown == Perspective::FullObserver
        && context.perspective == Perspective::FullObserver
    {
        return match client
            .government_read
            .answer
            .as_ref()
            .filter(|_| client.government_read.asked.as_ref() == Some(&context))
        {
            Some(Ok(Some(page))) => Ok((page, Shown::Full)),
            Some(Ok(None)) => Err("This game holds no county government.".into()),
            Some(Err(refusal)) => Err(format!(
                "The county's government at period {} was not read: {refusal}",
                context.tick
            )),
            None => Err(format!(
                "Reading the county's government at period {}…",
                context.tick
            )),
        };
    }
    match client.government.as_ref() {
        None => Err("This campaign's game holds no county government, or the organizer's view does not carry it.".into()),
        Some(page) if page.period != session.viewed_tick => Err(format!(
            "The county's government is read at period {}; this page shows period {}.",
            page.period, session.viewed_tick
        )),
        Some(page) => Ok((page, Shown::Known)),
    }
}

/// Whether a reading of the government is open.
const fn reads_government(open: OrganizerInspector) -> bool {
    matches!(
        open,
        OrganizerInspector::Campaign
            | OrganizerInspector::Government
            | OrganizerInspector::Election
    )
}

/// Starts the full read of the viewed period when a reading of the government opens on another
/// observation in god mode's full view, and takes its answer. It runs only while the world is live, as
/// rule UI-03 asks of a system that keeps no change tick.
fn follow(
    session: Res<ObserverSession>,
    god_mode: Option<Res<GodMode>>,
    position: Navigation,
    mut client: ResMut<OrganizerClient>,
) {
    if !reads_government(position.inspector()) {
        return;
    }
    let context = session.context();
    if context.perspective != Perspective::FullObserver
        || god_mode.as_deref().copied() != Some(GodMode::On)
    {
        return;
    }
    if client.government_read.asked.as_ref() != Some(&context) {
        let (campaign, period) = (context.campaign, context.tick);
        client.government_read = GovernmentRead {
            asked: Some(context),
            pending: Some(
                AsyncComputeTaskPool::get_or_init(TaskPool::default)
                    .spawn(async move { read(campaign, period) }),
            ),
            answer: None,
        };
    }
    let answer = client
        .bypass_change_detection()
        .government_read
        .pending
        .as_mut()
        .and_then(|task| tasks::block_on(tasks::futures_lite::future::poll_once(task)));
    if let Some(answer) = answer {
        client.government_read.pending = None;
        client.government_read.answer = Some(answer);
    }
}

/// The full page of the county's government at a committed period, through the full observer's
/// reader.
fn read(campaign: CampaignId, period: u64) -> Answer {
    let reader = ObserverEconomyReader::from_observer_env().map_err(|error| error.to_string())?;
    reader
        .county_government(campaign, period)
        .map_err(|error| error.to_string())
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        follow
            .after(ObserverSet::Install)
            .before(ObserverSet::Paint)
            .run_if(in_state(WorldLive)),
    );
}
