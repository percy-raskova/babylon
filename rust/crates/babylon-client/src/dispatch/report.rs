//! A short dispatch sourced only from an organizer receipt already in view.
//! The client owns the copy. Neither the runtime nor a saved game sees it.

use babylon_persistence::observer_reader::ObserverVisibility;
use babylon_persistence::{ArchiveSubjectKind, OrganizerStoppage};
use babylon_practice_contract::{OrganizerChoice, OrganizerOutcome, OrganizerView};
use bevy::prelude::*;

use crate::navigation::Perspective;
use crate::observer::ObserverSession;
use crate::observer_ui::ObserverFrame;
use crate::organizer::OrganizerClient;
use crate::turn_on_screen::TurnOnScreen;

#[cfg(feature = "local-narration")]
use super::wire::{DispatchCopy, Writer};
#[cfg(feature = "local-narration")]
use crate::errand::Errand;
#[cfg(feature = "local-narration")]
use crate::local_narrator::Failure;
use crate::wiki::card::CardRequest;

pub(crate) const fn account(act: OrganizerStoppage) -> &'static str {
    match act {
        OrganizerStoppage::Called => "Organizers issued a stoppage call.",
        OrganizerStoppage::Withdrawn => "Organizers withdrew the stoppage call.",
        OrganizerStoppage::RentCalled => "Organizers called a rent strike.",
        OrganizerStoppage::RentEnded => "Organizers ended a rent strike.",
    }
}

const fn headline(act: OrganizerStoppage) -> &'static str {
    match act {
        OrganizerStoppage::Called => "A call to stop work",
        OrganizerStoppage::Withdrawn => "Stoppage call withdrawn",
        OrganizerStoppage::RentCalled => "Rent strike called",
        OrganizerStoppage::RentEnded => "Rent strike ended",
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Source {
    pub(super) turn: TurnOnScreen,
    pub(super) actor: u64,
    pub(super) authority: [u8; 16],
    pub(super) receipt: [u8; 32],
    pub(super) act: OrganizerStoppage,
}

impl Source {
    fn matches_article(&self, request: &CardRequest, grant: &str) -> Option<()> {
        let turn = &self.turn;
        if request.visibility != ObserverVisibility::KnownPreview
            || request.campaign != turn.context.campaign
            || request.tick != turn.context.tick
            || request.subject.kind() != ArchiveSubjectKind::Organization
            || request.subject.id() != self.actor.to_string()
            || crate::cli::identity_bytes(&turn.foundation) != Some(request.foundation)
            || turn
                .tick_hash
                .as_deref()
                .and_then(crate::cli::identity_bytes)
                != request.tick_hash
            || request.tick_hash.is_none()
            || grant.strip_prefix("practice-")? != crate::dossier::hex_bytes(self.receipt)
        {
            return None;
        }
        Some(())
    }

    /// Only the grant on the original closed turn can name its saved edition.
    #[cfg(feature = "local-narration")]
    pub(crate) fn from_archive(
        turn: TurnOnScreen,
        request: &CardRequest,
        actor: u64,
        authority: [u8; 16],
        event: &babylon_persistence::OrganizerStoppageEvidence,
    ) -> Option<Self> {
        if turn.context.perspective != Perspective::PlayerKnowledge
            || event.observed_period != request.tick
            || event.acquired_period != request.tick
            || event.published_period != request.tick
        {
            return None;
        }
        let source = Self {
            turn,
            actor,
            authority,
            receipt: crate::cli::identity_bytes(event.grant_key.strip_prefix("practice-")?)?,
            act: event.action,
        };
        source.matches_article(request, &event.grant_key)?;
        Some(source)
    }
}

/// No report of a turnout, settlement, cause or result follows from these acts.
fn latest(view: &OrganizerView, turn: TurnOnScreen) -> Option<Source> {
    if turn.context.perspective != Perspective::PlayerKnowledge
        || turn.context.tick != view.period
        || turn.closed().is_none()
    {
        return None;
    }
    let (receipt, act) = view.receipts.iter().rev().find_map(|receipt| {
        if receipt.period != view.period || receipt.actor_id != view.actor_id {
            return None;
        }
        let act = match (receipt.choice, receipt.outcome) {
            (OrganizerChoice::CallStrike { .. }, OrganizerOutcome::StrikeCalled) => {
                OrganizerStoppage::Called
            }
            (OrganizerChoice::WithdrawStrike, OrganizerOutcome::StrikeWithdrawn) => {
                OrganizerStoppage::Withdrawn
            }
            (OrganizerChoice::CallRentStrike { .. }, OrganizerOutcome::RentStrikeCalled) => {
                OrganizerStoppage::RentCalled
            }
            (OrganizerChoice::EndRentStrike { .. }, OrganizerOutcome::RentStrikeEnded) => {
                OrganizerStoppage::RentEnded
            }
            _ => return None,
        };
        Some((receipt.receipt_id, act))
    })?;
    Some(Source {
        turn,
        actor: view.actor_id,
        authority: view.authority_id,
        receipt,
        act,
    })
}

fn current(
    session: &ObserverSession,
    frame: &ObserverFrame,
    client: &OrganizerClient,
) -> Option<Source> {
    if session.viewed_tick != session.durable_tick
        || frame.for_session(session)?.visibility != ObserverVisibility::KnownPreview
    {
        return None;
    }
    latest(
        client.story_view(session)?,
        TurnOnScreen::of(session, frame)?,
    )
}

#[derive(Default, Resource, PartialEq, Eq)]
pub(crate) struct Dispatch {
    source: Option<Source>,
    #[cfg(feature = "local-narration")]
    copy: Option<DispatchCopy>,
    #[cfg(feature = "local-narration")]
    failure: Option<Failure>,
}

impl Dispatch {
    pub(crate) fn brief(
        &self,
        session: &ObserverSession,
        client: &OrganizerClient,
    ) -> Option<(String, &'static str)> {
        let source = self.source.as_ref()?;
        if !session.accepts(&source.turn.context)
            || latest(client.story_view(session)?, source.turn.clone()).as_ref() != Some(source)
        {
            return None;
        }
        let label = if source.act.is_rent() {
            "Rent strike receipt and history"
        } else {
            "Stoppage receipt and history"
        };
        Some((self.story()?, label))
    }

    pub(crate) fn for_inspector(
        &self,
        session: &ObserverSession,
        client: &OrganizerClient,
    ) -> Option<String> {
        let source = self.source.as_ref()?;
        let receipt = crate::dossier::hex_bytes(source.receipt);
        Some(format!(
            "{}\nPeriod {} · Organizer receipt {}\n\n",
            self.brief(session, client)?.0,
            source.turn.context.tick,
            receipt
        ))
    }

    pub(crate) fn for_article(&self, request: &CardRequest, grant: &str) -> Option<String> {
        let source = self.source.as_ref()?;
        source.matches_article(request, grant)?;
        self.story()
    }

    fn story(&self) -> Option<String> {
        let act = self.source.as_ref()?.act;
        #[cfg(feature = "local-narration")]
        if let Some(copy) = &self.copy {
            return Some(format!(
                "{}\n{}\n{}",
                copy.title, copy.narration, copy.flavor
            ));
        }
        Some(format!("{}\n{}", headline(act), account(act)))
    }
}

/// The wiki may reopen an edition, but never submits prompts or changes the live report.
#[cfg(feature = "local-narration")]
#[derive(Default)]
pub(crate) struct Reprint {
    read: Errand<Source, Option<DispatchCopy>>,
    report: Dispatch,
}

#[cfg(feature = "local-narration")]
impl Reprint {
    pub(crate) fn collect(&mut self) -> bool {
        let Some((source, copy)) = self.read.back() else {
            return false;
        };
        self.accept(&source, copy)
    }

    fn accept(&mut self, source: &Source, copy: Option<DispatchCopy>) -> bool {
        if self.report.source.as_ref() != Some(source) {
            return false;
        }
        self.report.copy = copy;
        self.report.copy.is_some()
    }

    pub(crate) fn select(&mut self, source: Option<Source>) -> Option<&Dispatch> {
        if self.report.source != source {
            *self = Self::default();
            if let Some(key) = &source {
                self.read.send(key, super::wire::read_issue);
            }
            self.report.source = source;
        }
        self.report.copy.as_ref().map(|_| &self.report)
    }
}

#[cfg(feature = "local-narration")]
pub(crate) fn enabled() -> bool {
    std::env::var("BABYLON_LOCAL_NARRATION").as_deref() == Ok("1")
        && std::env::var("BABYLON_NO_MODELS").as_deref() != Ok("1")
}

#[cfg(feature = "local-narration")]
pub(crate) fn narration_status(report: Option<&Dispatch>) -> Option<String> {
    if report.is_none() || !enabled() {
        return Some("Local narration off. Change downloads in Babylon Setup.".into());
    }
    if let Some(failure) = report.and_then(|report| report.failure) {
        return Some(format!("Narration off for this report. {failure}"));
    }
    if report.is_some_and(|report| report.copy.is_some()) {
        return Some("This report uses a verified local dispatch.".into());
    }
    None
}

/// Refresh after the observation has installed. A late reply can never fill a new receipt.
pub(crate) fn refresh(
    session: Option<Res<ObserverSession>>,
    frame: Option<Res<ObserverFrame>>,
    client: Option<Res<OrganizerClient>>,
    mut report: ResMut<Dispatch>,
    #[cfg(feature = "local-narration")] mut writer: Local<Writer>,
) {
    let source = session
        .as_deref()
        .zip(frame.as_deref())
        .zip(client.as_deref())
        .and_then(|((session, frame), client)| current(session, frame, client));
    if report.source != source {
        report.source = source;
        #[cfg(feature = "local-narration")]
        {
            report.copy = None;
        }
    }
    #[cfg(feature = "local-narration")]
    {
        if let Some(copy) = writer.update(report.source.as_ref()) {
            report.copy = Some(copy);
        }
        if report.failure != writer.failure {
            report.failure = writer.failure;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_practice_contract::{OrganizerPartnerResponse, OrganizerReceipt};

    #[cfg(feature = "local-narration")]
    #[test]
    fn a_reprint_needs_the_original_period_and_rejects_late_copy() {
        use crate::wiki::card::{ClassReading, OrganizerKnowledge};
        use babylon_persistence::{ArchiveCitation, ArchivePageRef, OrganizerStoppageEvidence};

        let mut turn = TurnOnScreen::at(3);
        turn.context.perspective = Perspective::PlayerKnowledge;
        turn.foundation = "ab".repeat(32);
        turn.tick_hash = Some("cd".repeat(32));
        let mut page = CardRequest {
            campaign: turn.context.campaign,
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Organization, "43".into())
                .expect("organization"),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::KnownPreview,
            workplace_site: None,
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        };
        let id = "ac".repeat(32);
        let mut event = OrganizerStoppageEvidence {
            observed_period: 3,
            acquired_period: 3,
            published_period: 3,
            grant_key: format!("practice-{id}"),
            action: OrganizerStoppage::Called,
            citation: ArchiveCitation::try_new(
                "committed-organizer-report-v1".into(),
                format!("source-actor/43/observed-period/3/acquired-period/3/receipt/{id}"),
            )
            .expect("receipt citation"),
        };
        let source = Source::from_archive(turn.clone(), &page, 43, [8; 16], &event)
            .expect("the grant on its own close");
        let copy = DispatchCopy {
            title: "Stoppage Call Issued".into(),
            narration: "Organizers issued a stoppage call.".into(),
            flavor: "Did anyone stop work?".into(),
        };
        let mut reader = Reprint {
            report: Dispatch {
                source: Some(source.clone()),
                ..Dispatch::default()
            },
            ..Reprint::default()
        };
        // A completed miss consumes its lookup. Repainting never retries it.
        assert!(!reader.accept(&source, None));
        assert!(reader.select(Some(source.clone())).is_none());
        assert!(!reader.read.is_out());
        let mut stale = source.clone();
        stale.turn.context.generation += 1;
        assert!(!reader.accept(&stale, Some(copy.clone())));
        stale = source.clone();
        stale.authority[0] ^= 1;
        assert!(!reader.accept(&stale, Some(copy.clone())));
        assert!(reader.accept(&source, Some(copy)));
        let text = reader
            .select(Some(source))
            .and_then(|story| story.for_article(&page, &event.grant_key))
            .expect("the saved edition");
        assert!(text.ends_with("Did anyone stop work?"));
        assert!(reader.select(None).is_none());
        assert!(!reader.read.is_out());

        assert!(Source::from_archive(turn.clone(), &page, 44, [8; 16], &event).is_none());
        page.visibility = ObserverVisibility::FullObserver;
        assert!(Source::from_archive(turn.clone(), &page, 43, [8; 16], &event).is_none());
        page.visibility = ObserverVisibility::KnownPreview;
        event.observed_period = 2;
        assert!(Source::from_archive(turn.clone(), &page, 43, [8; 16], &event).is_none());
        event.observed_period = 3;
        event.grant_key = "practice-short".into();
        assert!(Source::from_archive(turn, &page, 43, [8; 16], &event).is_none());
    }

    #[test]
    fn only_an_authenticated_matching_action_at_this_close_can_run() {
        let (mut client, _) = crate::organizer::tests::ready();
        let view = client.view.as_mut().expect("the player has a view");
        let mut turn = TurnOnScreen::at(view.period);
        view.receipts.push(OrganizerReceipt {
            receipt_id: [97; 32],
            actor_id: view.actor_id,
            period: view.period,
            choice: OrganizerChoice::WithdrawStrike,
            outcome: OrganizerOutcome::StrikeWithdrawn,
            hours_spent: 0,
            standing_work: false,
            commitment_id: None,
            partner_actor_id: None,
            partner_response: OrganizerPartnerResponse::NotRequested,
            observation_ids: Vec::new(),
            contact_product_id: None,
            time_use: Vec::new(),
        });
        assert!(latest(view, turn.clone()).is_none());
        turn.context.perspective = Perspective::PlayerKnowledge;
        assert_eq!(
            latest(view, turn.clone()).expect("withdrawal").receipt,
            [97; 32]
        );
        view.receipts[0].period -= 1;
        assert!(latest(view, turn.clone()).is_none());
        view.receipts[0].period = view.period;
        view.receipts[0].actor_id += 1;
        assert!(latest(view, turn.clone()).is_none());
        view.receipts[0].actor_id = view.actor_id;
        view.receipts[0].outcome = OrganizerOutcome::InsufficientTime;
        assert!(latest(view, turn.clone()).is_none());
        view.receipts[0].choice = OrganizerChoice::CallRentStrike { landlord: 17 };
        assert!(latest(view, turn.clone()).is_none(), "insufficient time");
        view.receipts[0].outcome = OrganizerOutcome::RentStrikeCalled;
        let call = latest(view, turn.clone()).expect("called");
        assert_eq!(call.act, OrganizerStoppage::RentCalled);
        assert_eq!(account(call.act), "Organizers called a rent strike.");
        view.receipts[0].choice = OrganizerChoice::EndRentStrike { landlord: 21 };
        assert!(latest(view, turn.clone()).is_none(), "different act");
        view.receipts[0].outcome = OrganizerOutcome::RentStrikeEnded;
        assert_eq!(
            latest(view, turn).expect("ended").act,
            OrganizerStoppage::RentEnded
        );
    }
}
