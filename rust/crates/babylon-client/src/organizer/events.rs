//! The reading of the viewed period's events (ADR340), and the read that fills it.
//!
//! The reading answers one question: what happened this period, who did it, and after what?
//! [`super::event_page`] writes its words.
//!
//! The committed events are a full-view read: the reader refuses the known-only capability,
//! and the events design enforces fog where the organization's view is made, not in the
//! client. So the reading shows events only while the session is keyed to the full view, and
//! in the known-only view it names the refusal (UI-09). God mode decides what a full-view
//! page shows of a decision: its stored body, or only its kind.

use std::collections::BTreeSet;

use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::ObserverEconomyReader;
use babylon_persistence::{CampaignNames, CausalEventError};
use babylon_practice_contract::{CausalEvent, EventCause, EventDecision};
use bevy::prelude::*;
use bevy::tasks::{self, AsyncComputeTaskPool, Task, TaskPool};

use super::event_page::{self, PeriodRecord};
use super::{OrganizerClient, OrganizerInspector};
use crate::navigation::{GodMode, Navigation, Perspective, WorldLive};
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_io::ObserverSet;

/// The title of the reading.
pub(super) const TITLE: &str = "Events of the period";

/// One committed period's events and the decision bodies read for their causes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadPeriod {
    pub(crate) period: u64,
    pub(crate) events: Vec<CausalEvent>,
    pub(crate) decisions: Vec<EventDecision>,
    /// The campaign's name for each id the events carry.
    pub(crate) names: CampaignNames,
}

type Answer = Result<ReadPeriod, String>;

/// The read of one observation's events: what was asked, the read in flight and its answer.
#[derive(Default)]
pub(crate) struct EventsRead {
    asked: Option<ObservationContext>,
    pending: Option<Task<Answer>>,
    answer: Option<Answer>,
}

impl EventsRead {
    /// The answer for `context`, or `None` while none has arrived for it.
    fn answer_for(&self, context: &ObservationContext) -> Option<&Answer> {
        self.answer
            .as_ref()
            .filter(|_| self.asked.as_ref() == Some(context))
    }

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

/// The reading of the events of the viewed period.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    god_mode: GodMode,
) -> String {
    let context = session.context();
    if context.perspective != Perspective::FullObserver {
        return known_only_words(god_mode).into();
    }
    if context.tick == 0 {
        return "No period has closed yet, so the record holds no event.".into();
    }
    match client.events.answer_for(&context) {
        Some(Ok(read)) => event_page::page(
            &PeriodRecord {
                period: read.period,
                events: &read.events,
                decisions: &read.decisions,
                names: &read.names,
            },
            None,
            god_mode,
        ),
        Some(Err(refusal)) => format!(
            "The events of period {} were not read: {refusal}",
            context.tick
        ),
        None => format!("Reading the committed events of period {}…", context.tick),
    }
}

/// The named refusal of the known-only view. No event of the full view shows under it.
const fn known_only_words(god_mode: GodMode) -> &'static str {
    match god_mode {
        GodMode::On => "KNOWN ONLY · The record of events is a full-view reading, and this page shows what the organization knows. God mode opens the full view: switch the view to read the period's events.",
        GodMode::Off => "KNOWN ONLY · The record of events is a full-view reading, and this page shows what the organization knows. The events that reach the organization are not yet made into a known-only reading.",
    }
}

/// Starts the read of the viewed period when the reading opens on another observation, and
/// takes its answer. It runs only while the world is live, as rule UI-03 asks of a system that
/// keeps no change tick.
fn follow(
    session: Res<ObserverSession>,
    position: Navigation,
    mut client: ResMut<OrganizerClient>,
) {
    if position.inspector() != OrganizerInspector::Events {
        return;
    }
    let context = session.context();
    if context.perspective != Perspective::FullObserver || context.tick == 0 {
        return;
    }
    if client.events.asked.as_ref() != Some(&context) {
        let (campaign, period) = (context.campaign, context.tick);
        client.events = EventsRead {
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
        .events
        .pending
        .as_mut()
        .and_then(|task| tasks::block_on(tasks::futures_lite::future::poll_once(task)));
    if let Some(answer) = answer {
        client.events.pending = None;
        client.events.answer = Some(answer);
    }
}

/// One committed period's events and the body of each decision their causes name, through the
/// full observer's reader.
fn read(campaign: CampaignId, period: u64) -> Answer {
    let reader = ObserverEconomyReader::from_observer_env().map_err(|error| error.to_string())?;
    let committed = reader
        .committed_period_events(campaign, period)
        .map_err(|error| error.to_string())?;
    let digests: BTreeSet<[u8; 32]> = committed
        .events
        .iter()
        .flat_map(|event| &event.causes)
        .filter_map(|cause| match cause {
            EventCause::Decision(digest) => Some(*digest),
            EventCause::Event(_) => None,
        })
        .collect();
    let mut decisions = Vec::with_capacity(digests.len());
    for digest in digests {
        match reader.committed_event_decision(campaign, digest) {
            Ok(stored) => decisions.push(stored.decision),
            // The page names a body that no period stored as not read.
            Err(CausalEventError::DecisionAbsent) => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    let names = reader
        .campaign_names(campaign)
        .map_err(|error| error.to_string())?;
    Ok(ReadPeriod {
        period: committed.period,
        events: committed.events,
        decisions,
        names,
    })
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
