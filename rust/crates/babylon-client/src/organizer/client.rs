//! Leaf implementation for the parent module; public paths stay on the parent.

use super::amount_editor::AmountEdits;
use super::contact::ContactTable;
use super::county::Standing;
use super::developments::Developments;
use super::events::EventsRead;
use super::government_read::GovernmentRead;
use super::scene::{OrganizerScene, OrganizerSceneMode, OrganizerSubject};
use super::{county, draft, evidence, presentation, ui};
use babylon_persistence::national_economy::government::CountyGovernmentPage;
use babylon_persistence::runtime_session::OrganizerAllocation;
use babylon_persistence::ArchiveEvidenceClass;

use babylon_persistence::runtime_session::{
    AbroadPage, CityPdEncounter, CompanyThere, ContradictionsPage, CountyReviewProjection,
    HoldingPage, LandPage, MeetingDone, NationsPage, OrganizationLocal, OrganizerAidPending,
    OrganizerAidResolution, OrganizerBodyDisclosure, OrganizerBodyScope, OrganizerBodySource,
    OrganizerChoice, OrganizerCollectionPreview, OrganizerCollectionResolution, OrganizerCommand,
    OrganizerCommitment, OrganizerEngagementOffer, OrganizerFight, OrganizerKnownAidPartner,
    OrganizerMaterialAidPreview, OrganizerPreview, OrganizerRefusal, OrganizerSnapshot,
    OrganizerView, PaidStriker, PeopleThere, PrisonsPage, RuntimeSessionRequest,
    RuntimeSessionScope, StruckWorkplace, WorkplaceWalkout, CITY_PD_ENCOUNTER_SCHEMA_VERSION,
    RUNTIME_SESSION_PROTOCOL_VERSION,
};

use bevy::prelude::*;

use crate::observer::{ObservationContext, ObserverSession, Perspective, SessionPhase};

use crate::observer_io::{ObserverSet, RuntimePipe, RuntimeSendError};

use super::draft::OrganizerDraft;
use crate::observer_io::qualification::NativeAudit;
use babylon_persistence::runtime_session::OrganizerAidKind;
use babylon_persistence::runtime_session::OrganizerGiftConsent;
use babylon_persistence::runtime_session::OrganizerObservation;
use evidence::EvidenceInspection;
use std::collections::BTreeSet;
use uuid::Uuid;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RequestKind {
    Status,
    Preview,
    Submit,
    /// Withdraw the accepted ruling whose command the request carries.
    Withdraw,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StatusDisposition {
    Installed,
    Superseded,
}

pub(crate) struct PendingRequest {
    pub(super) id: u64,
    pub(super) kind: RequestKind,
    pub(super) command: Option<OrganizerCommand>,
    status_context: Option<StatusContext>,
}

struct StatusContext {
    observation: ObservationContext,
    durable_tick: u64,
    scope: RuntimeSessionScope,
    content_hash: Option<String>,
    world_hash: Option<String>,
    foundation_digest: Option<String>,
}

impl StatusContext {
    fn matches_session(&self, session: &ObserverSession) -> bool {
        self.observation == session.context()
            && self.durable_tick == session.durable_tick
            && session.runtime_scope() == Some(&self.scope)
            && self.content_hash == session.content_hash
            && self.world_hash == session.world_hash
            && self.foundation_digest == session.foundation_digest
    }
}

pub(super) struct StatusRefusal {
    context: StatusContext,
    message: String,
}

// The local runtime authenticates the register. This checks only the received
// disclosure's internal joins and bounds against the requested view.
fn encounters_match(snapshot: &OrganizerSnapshot, campaign: [u8; 16]) -> bool {
    let mut receipt_ids = BTreeSet::new();
    !snapshot.city_pd_encounters.windows(2).any(|pair| {
        (pair[0].resolve_period, pair[0].receipt_id) >= (pair[1].resolve_period, pair[1].receipt_id)
    }) && !snapshot.city_pd_encounters.iter().any(|row| {
        row.schema_version != CITY_PD_ENCOUNTER_SCHEMA_VERSION
            || row.campaign_id != campaign
            || row.campaign_id == [0; 16]
            || row.controlled_actor_id != snapshot.view.actor_id
            || row.controlled_actor_id == 0
            || row.authority_id != snapshot.view.authority_id
            || row.authority_id == [0; 16]
            || row.content_digest != snapshot.view.content_digest
            || row.content_digest == [0; 32]
            || row.resource_digest != snapshot.view.resource_digest
            || row.resource_digest == [0; 32]
            || row.subject_id != snapshot.view.workplace_id
            || row.subject_id == 0
            || row.resolve_period == 0
            || row.resolve_period > snapshot.view.period
            || row.visitor_actor_id == 0
            || [
                row.receipt_id,
                row.venue_source_id,
                row.visit_core_id,
                row.access_evidence_id,
            ]
            .contains(&[0; 32])
            || !receipt_ids.insert(row.receipt_id)
    })
}

fn pending_matches(snapshot: &OrganizerSnapshot, session: &ObserverSession) -> bool {
    !snapshot.pending.as_ref().is_some_and(|pending| {
        pending.command.campaign_id != *session.campaign.as_uuid().as_bytes()
            || pending.command.actor_id != snapshot.view.actor_id
            || pending.command.authority_id != snapshot.view.authority_id
            || pending.command.content_digest != snapshot.view.content_digest
            || pending.command.resource_digest != snapshot.view.resource_digest
            || pending.command.expected_period != snapshot.view.period
            || snapshot.view.period.checked_add(1) != Some(pending.resolves_period)
            || !snapshot
                .duration
                .horizon(snapshot.continued)
                .contains(pending.resolves_period)
    })
}

fn body_matches(snapshot: &OrganizerSnapshot, session: &ObserverSession) -> bool {
    let scope = &snapshot.body_scope;
    if scope.campaign_id != *session.campaign.canonical_bytes()
        || scope.actor_id != snapshot.view.actor_id
        || scope.period != snapshot.view.period
        || scope.content_digest != snapshot.view.content_digest
    {
        return false;
    }
    let source_valid = match &scope.source {
        None => matches!(snapshot.body, OrganizerBodyDisclosure::Unavailable),
        Some(OrganizerBodySource::Foundation { foundation_digest }) => {
            scope.period == 0
                && *foundation_digest != [0; 32]
                && session.foundation_digest.as_deref()
                    == Some(crate::dossier::hex_bytes(*foundation_digest).as_str())
        }
        Some(OrganizerBodySource::Committed {
            tick_content_hash,
            world_hash,
        }) => {
            scope.period > 0
                && *tick_content_hash != [0; 32]
                && *world_hash != [0; 32]
                && session.content_hash.as_deref()
                    == Some(crate::dossier::hex_bytes(*tick_content_hash).as_str())
                && session.world_hash.as_deref()
                    == Some(crate::dossier::hex_bytes(*world_hash).as_str())
        }
    };
    if !source_valid {
        return false;
    }
    match &snapshot.body {
        OrganizerBodyDisclosure::Unavailable | OrganizerBodyDisclosure::KnownAbsent => true,
        OrganizerBodyDisclosure::Partial(part) => {
            part.scenario == "economy/national-world"
                && part.evidence_class == ArchiveEvidenceClass::Designed
                && part.local_name == format!("organizer-participant-body-{}", scope.actor_id)
                && part.contributors.windows(2).all(|pair| pair[0] < pair[1])
                && part.contributors.iter().all(|id| {
                    snapshot
                        .view
                        .positions
                        .iter()
                        .any(|position| position.contributor_id == *id)
                })
        }
    }
}

pub(super) fn hearing_update(
    previous: Option<&OrganizerView>,
    view: &OrganizerView,
) -> Option<&'static str> {
    if let Some(review) = super::hearing::committed_review(view, view.period) {
        if review.period == view.period
            && previous.is_none_or(|last| last.hearing_review.as_ref() != Some(review))
        {
            return Some("The county review is in. Read it on Wayne hearing.");
        }
    }
    if let Some(receipt) = &view.hearing_receipt {
        if receipt.period == view.period
            && previous.is_none_or(|last| last.hearing_receipt.as_ref() != Some(receipt))
        {
            return Some("The minutes of the Wayne hearing are in. Read them on Wayne hearing.");
        }
    }
    let hearing = super::hearing::invitation(view)?;
    if previous.and_then(super::hearing::invitation) == Some(hearing) {
        return None;
    }
    Some("A hearing is coming in Wayne County, and we can still send an invitation. Read the notice first.")
}

/// The clause a change in how the county's money stands against the roll adds to the notice.
fn standing_clause(before: Standing, after: Standing) -> Option<&'static str> {
    match (before, after) {
        (Standing::EveryUnit, Standing::EveryUnit) => None,
        (_, Standing::EveryUnit) => Some("the county can pay every unit again"),
        (Standing::EveryUnit, Standing::SomeUnits) => Some("the county could not pay every unit"),
        (Standing::EveryUnit | Standing::SomeUnits, Standing::NoUnit) => {
            Some("the county paid no household unit")
        }
        _ => None,
    }
}

/// The notice for a county session record that has just arrived, when the player has a reason to
/// read it: it is the county's first session, it carries the player's contact, or it changes
/// whether the county could pay every unit on the roll. Any other session installs silently.
/// Only a change seen by a client that already held a projection is news.
pub(super) fn county_update(
    previous: Option<&CountyReviewProjection>,
    county: Option<&CountyReviewProjection>,
) -> Option<String> {
    let county = county?;
    let held = county.session_period?;
    let last = previous?;
    if last.session_period == Some(held) {
        return None;
    }
    let mut clauses = Vec::new();
    if county.contact.is_some() {
        clauses.push("your contact was heard");
    }
    if let (Some(before), Some(after)) = (county::standing(last), county::standing(county)) {
        clauses.extend(standing_clause(before, after));
    }
    let first = held == county.first_session_period;
    if clauses.is_empty() {
        return first.then(|| "The county's session record arrived.".to_owned());
    }
    Some(format!(
        "The county's session record arrived: {}.",
        clauses.join(", and ")
    ))
}

/// Cached lawful projection and local presentation. No authoritative state is owned here.
#[derive(Resource, Default)]
pub(crate) struct OrganizerClient {
    pub(super) developments: Developments,
    pub(super) amounts: AmountEdits,
    pub view: Option<OrganizerView>,
    pub(super) body: Option<OrganizerBodyDisclosure>,
    pub(super) body_scope: Option<OrganizerBodyScope>,
    pub(super) body_context: Option<ObservationContext>,
    pub(super) body_durable_tick: Option<u64>,
    pub(super) body_runtime_scope: Option<RuntimeSessionScope>,
    pub(super) body_content_hash: Option<String>,
    pub(super) body_world_hash: Option<String>,
    pub(super) body_foundation_digest: Option<String>,
    pub commitment: Option<OrganizerCommitment>,
    pub preview: Option<OrganizerPreview>,
    pub aid: Vec<OrganizerMaterialAidPreview>,
    pub pending_aid: Vec<OrganizerAidPending>,
    pub aid_resolutions: Vec<OrganizerAidResolution>,
    /// How the fights our receipts name ended.
    pub(super) fights: Vec<OrganizerFight>,
    pub collection: Option<OrganizerCollectionPreview>,
    pub collection_resolutions: Vec<OrganizerCollectionResolution>,
    /// The county as the player sees it this period, absent for a campaign with no county review.
    pub(super) county_review: Option<CountyReviewProjection>,
    /// The roster's page, reset when the roster's period changes.
    pub(super) roster_page: usize,
    /// The engagement the live period deals (Contact), absent where none is dealt.
    pub(super) engagement: Option<OrganizerEngagementOffer>,
    /// The card table the player is loading or playing for that engagement.
    pub(super) contact: ContactTable,
    pub city_pd_encounters: Vec<CityPdEncounter>,
    pub scene_mode: OrganizerSceneMode,
    pub selected_subject: Option<OrganizerSubject>,
    pub message: String,
    pub(super) draft: Option<OrganizerDraft>,
    pub(super) campaign: Option<Uuid>,
    pub(super) reviewed_command: Option<OrganizerCommand>,
    pub(super) review_context: Option<ObservationContext>,
    pub(super) pending: Option<PendingRequest>,
    pub(super) outbox: Option<RuntimeSessionRequest>,
    pub(super) status_due: bool,
    pub(super) status_refusal: Option<StatusRefusal>,
    pub(super) draft_dirty: bool,
    pub(super) draft_changed_at: f64,
    pub(super) draft_writable: bool,
    pub(super) draft_save_error: Option<String>,
    pub(super) return_focus: Option<Entity>,
    pub(super) evidence: EvidenceInspection,
    /// The read of the viewed period's events, for the Events reading.
    pub(super) events: EventsRead,
    /// The county's government as the organization knows it at the viewed period (ADR364),
    /// absent for a game that holds none.
    pub(super) government: Option<CountyGovernmentPage>,
    /// What the country gets from each region abroad at the viewed period (ADR392), absent for a world whose
    /// graph holds no region.
    pub(super) abroad: Option<AbroadPage>,
    /// The jails and prisons at the viewed period (ADR450), absent for a world that holds none.
    pub(super) prisons: Option<PrisonsPage>,
    /// The farmland at the viewed period (ADR440), absent for a world whose farms stand on none.
    pub(super) land: Option<LandPage>,
    /// Who holds the organization's county at the viewed period, by three counts (ADR521).
    pub(super) holding: Option<HoldingPage>,
    /// The organization's own contradictions as the game measured them at the viewed period (ADR422).
    pub(super) contradictions: Option<ContradictionsPage>,
    /// The locals the organization held as the viewed period closed (ADR423).
    pub(super) locals: Vec<OrganizationLocal>,
    /// The partners in one coalition with the organization, as the viewed period closed (ADR423).
    pub(super) allies: Vec<u64>,
    /// The people at each workplace of the county at the viewed period, and whom the transfer misses there (ADR425).
    pub(super) people_there: Vec<PeopleThere>,
    /// Whose the workplaces are that we know from the inside (ADR570 S8).
    pub(super) companies_there: Vec<CompanyThere>,
    /// The last walkout at each workplace where we can call a stoppage.
    pub(super) walkouts: Vec<WorkplaceWalkout>,
    /// What our standing strike asks for in a year against what stoppages have cost, at each workplace it stands at, as the
    /// rule weighs them.
    pub(super) standing_asks: Vec<StruckWorkplace>,
    /// What our meeting of the viewed period did: whom it invited, and what became of the support we ordered.
    pub(super) meeting_done: Option<MeetingDone>,
    /// The members our strike fund paid within the year.
    pub(super) paid_strikers: Vec<PaidStriker>,
    /// The county's nations and the settler program at the viewed period (ADR480), absent for a world that counts
    /// none.
    pub(super) nations: Option<NationsPage>,
    /// God mode's full read of the county's government, for the readings of the government.
    pub(super) government_read: GovernmentRead,
}

impl OrganizerClient {
    /// Known recipients in the authenticated organizer projection for this period.
    pub(super) fn known_aid_partners(
        &self,
        session: &ObserverSession,
    ) -> &[OrganizerKnownAidPartner] {
        self.view
            .as_ref()
            .filter(|view| {
                self.body_for(session).is_some_and(|(_, scope)| {
                    scope.period == session.viewed_tick && view.period == scope.period
                })
            })
            .map_or(&[], |view| view.aid_partners.as_slice())
    }

    pub(super) fn selected_aid_partner(
        &self,
        session: &ObserverSession,
    ) -> Option<&OrganizerKnownAidPartner> {
        let OrganizerSubject::AidPartner(actor) = self.selected_subject? else {
            return None;
        };
        self.known_aid_partners(session)
            .iter()
            .find(|partner| partner.actor_id == actor)
    }
    /// The committed organizer view of the session's campaign, at whatever period it is of.
    pub(crate) fn view_in(&self, session: &ObserverSession) -> Option<&OrganizerView> {
        self.view
            .as_ref()
            .filter(|_| self.campaign == Some(*session.campaign.as_uuid()))
    }

    /// A story needs this exact view, even while the board may retain the previous one.
    /// On a historical page only the actor identifies the reader. The Archive supplies the acts.
    pub(crate) fn story_view(&self, session: &ObserverSession) -> Option<&OrganizerView> {
        let read = self.body_context.as_ref()?;
        if !session.organizer_enabled
            || !matches!(session.phase, SessionPhase::Ready | SessionPhase::Complete)
            || read.perspective != Perspective::PlayerKnowledge
            || !session.accepts(read)
        {
            return None;
        }
        let view = self.view_in(session)?;
        let (_, scope) = self.body_for(session)?;
        (scope.actor_id == view.actor_id
            && scope.campaign_id == *session.campaign.canonical_bytes()
            && scope.period == session.viewed_tick
            && view.period == session.durable_tick
            && scope.content_digest == view.content_digest)
            .then_some(view)
    }

    /// Derive a scene only from the authenticated view for this period.
    pub(crate) fn scene_for(&self, session: &ObserverSession) -> Option<OrganizerScene> {
        let view = self.view.as_ref()?;
        let (body, scope) = self.body_for(session)?;
        if view.period != session.viewed_tick || scope.period != view.period {
            return None;
        }
        Some(OrganizerScene::from_disclosure(view, body))
    }

    /// Whether the body was read for what the session shows. A turn that is closing answers no question, so a change of
    /// view leaves the player with what was read before it: it is of the same period.
    fn body_is_of(&self, session: &ObserverSession) -> bool {
        let shown = session.context();
        self.body_context.as_ref().is_some_and(|read| {
            *read == shown
                || session.advance_pending()
                    && read.campaign == shown.campaign
                    && read.tick == shown.tick
        })
    }

    /// Return only disclosure admitted for the currently viewed context.
    pub(crate) fn body_for(
        &self,
        session: &ObserverSession,
    ) -> Option<(&OrganizerBodyDisclosure, &OrganizerBodyScope)> {
        if !self.body_is_of(session)
            || self.body_durable_tick != Some(session.durable_tick)
            || self.body_runtime_scope.as_ref() != session.runtime_scope()
            || self.body_content_hash != session.content_hash
            || self.body_world_hash != session.world_hash
            || self.body_foundation_digest != session.foundation_digest
        {
            return None;
        }
        Some((self.body.as_ref()?, self.body_scope.as_ref()?))
    }

    /// Show a paused message only under the same exact live admission as resources.
    pub(crate) fn paused_message_for(&self, session: &ObserverSession) -> Option<&str> {
        if session.playing
            || !session.organizer_enabled
            || !matches!(session.phase, SessionPhase::Ready | SessionPhase::Complete)
            || self.message.is_empty()
        {
            return None;
        }
        super::workspace::resources(self, session)?;
        Some(&self.message)
    }

    pub(super) fn status_refusal(&self, session: &ObserverSession) -> Option<&str> {
        let refusal = self.status_refusal.as_ref()?;
        refusal
            .context
            .matches_session(session)
            .then_some(refusal.message.as_str())
    }

    pub(crate) fn reset(&mut self) {
        self.save_draft();
        *self = Self::default();
    }

    pub(crate) fn admitted(&mut self, campaign: Uuid) {
        self.reset();
        self.campaign = Some(campaign);
        self.status_due = true;
        self.message = "Reading where we stand…".into();
    }

    pub(crate) fn committed(&mut self) {
        self.clear_review();
        self.status_due = true;
        self.message = "The period has closed. Reading what happened…".into();
    }

    pub(crate) fn require_status(&mut self, session: &mut ObserverSession) {
        self.status_due = true;
        session.set_organizer_control_pending(true);
    }

    pub(super) fn clear_review(&mut self) {
        self.preview = None;
        self.reviewed_command = None;
        self.review_context = None;
    }

    fn invalidate_review(&mut self, session: &ObserverSession) {
        if self
            .review_context
            .as_ref()
            .is_some_and(|context| *context != session.context())
        {
            self.clear_review();
            self.message =
                "Inspection changed. Return Live and review the selected approach again.".into();
        }
    }

    /// A plan to take up a line that we hold by now is over, and so are a plan to call where our strike stands and
    /// an investigation that the period since `last` carried out, so the routine is the plan again.
    fn drop_a_plan_that_is_over(&mut self, last: Option<u64>) {
        let choice = self.choice();
        let over = self.view.as_ref().is_some_and(|view| {
            super::doctrine::refusal(view, choice) == Some(OrganizerRefusal::DoctrineAlreadyHeld)
                || matches!(choice, OrganizerChoice::CallStrike { workplace, .. }
                    if super::strike_sites::call_stands_at(view, workplace))
                || last.is_some_and(|last| last < view.period)
                    && (super::organize_sites::just_investigated(view, choice)
                        || super::tenants::just_ordered(view, choice))
        });
        if let Some(draft) = self.draft.as_mut().filter(|_| over) {
            draft.choice = OrganizerChoice::Hold;
            self.draft_dirty = true;
        }
    }

    pub(super) fn save_draft(&mut self) {
        if !self.draft_dirty || !self.draft_writable {
            return;
        }
        if let (Some(campaign), Some(draft)) = (self.campaign, &self.draft) {
            let result = draft::save(campaign, draft);
            self.draft_saved(result);
        }
    }

    pub(super) fn draft_saved(&mut self, result: Result<(), String>) {
        if let Err(error) = result {
            self.draft_save_error = Some(error.clone());
            self.message = error;
        } else {
            self.draft_dirty = false;
            if self
                .draft_save_error
                .take()
                .is_some_and(|error| self.message == error)
            {
                self.message.clear();
            }
        }
    }

    pub(super) fn dirty(&mut self, now: f64) {
        self.draft_dirty = true;
        self.draft_changed_at = now;
    }

    pub(super) fn choice(&self) -> OrganizerChoice {
        self.draft
            .as_ref()
            .map_or(OrganizerChoice::Hold, |draft| draft.choice)
    }

    /// Our plan for the next period: the order that is set, or the draft where none is. A reopened game holds a set
    /// order and no draft of it.
    pub(super) fn plan(&self) -> OrganizerChoice {
        self.commitment
            .as_ref()
            .map_or_else(|| self.choice(), |order| order.command.choice)
    }

    pub(super) fn available(&self, session: &ObserverSession) -> bool {
        session.organizer_enabled
            && session.phase == SessionPhase::Ready
            && session.viewed_tick == session.durable_tick
            && !session.quit_requested
            && !session.lifecycle_pending()
            && !session.advance_pending()
            && !session.organizer_control_pending()
            && self.pending.is_none()
            && self.commitment.is_none()
            && self
                .view
                .as_ref()
                .is_some_and(|view| view.period == session.durable_tick)
    }

    pub(super) fn aid_preview(
        &self,
        choice: OrganizerChoice,
    ) -> Option<&OrganizerMaterialAidPreview> {
        let kind = match choice {
            OrganizerChoice::LocalAid => OrganizerAidKind::Local,
            OrganizerChoice::RemoteAid => OrganizerAidKind::Remote,
            _ => return None,
        };
        let view = self.view.as_ref()?;
        self.aid
            .iter()
            .find(|row| row.kind == kind && row.period == view.period)
    }

    pub(super) fn collection_preview(&self) -> Option<&OrganizerCollectionPreview> {
        let view = self.view.as_ref()?;
        self.collection.as_ref().filter(|terms| {
            terms.period == view.period
                && terms.actor_id == view.actor_id
                && terms.contributor_id > 0
                && !terms.contributor_label.is_empty()
                && terms.source_hash != [0; 32]
        })
    }

    /// Whether a contact made now would land in a period the county holds a session.
    fn contact_window_open(&self) -> bool {
        self.county_review
            .as_ref()
            .zip(self.view.as_ref())
            .is_some_and(|(county, view)| {
                view.period
                    .checked_add(1)
                    .is_some_and(|resolves| resolves >= county.first_session_period)
            })
    }

    pub(super) fn choice_available(&self, choice: OrganizerChoice) -> bool {
        if matches!(choice, OrganizerChoice::InviteToHearing(_)) {
            return self
                .view
                .as_ref()
                .and_then(super::hearing::invitation)
                .is_some();
        }
        if matches!(choice, OrganizerChoice::ReviewContact(_)) {
            return self.contact_window_open();
        }
        if matches!(
            choice,
            OrganizerChoice::CallStrike { .. } | OrganizerChoice::WithdrawStrike
        ) {
            return self
                .view
                .as_ref()
                .is_some_and(|view| super::workspace::strike_refusal(view, choice).is_none());
        }
        if choice == OrganizerChoice::Collect {
            return self
                .collection_preview()
                .is_some_and(|terms| terms.cash_consent == OrganizerGiftConsent::Accept);
        }
        if !matches!(
            choice,
            OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
        ) {
            return true;
        }
        let Some(preview) = self.aid_preview(choice) else {
            return false;
        };
        self.view.as_ref().is_some_and(|view| {
            view.aid_options.iter().any(|option| {
                option.kind == preview.kind && option.receiving_consent == preview.receiving_consent
            })
        }) && (preview.receiving_consent == OrganizerGiftConsent::Accept
            || preview.cash_receiving_consent == OrganizerGiftConsent::Accept)
            && !self.pending_aid.iter().any(|row| row.kind == preview.kind)
    }

    pub(super) fn make_command(
        &self,
        session: &ObserverSession,
        choice: OrganizerChoice,
    ) -> Option<OrganizerCommand> {
        let view = self.view.as_ref()?;
        if matches!(choice, OrganizerChoice::ReviewContact(_)) && !self.contact_window_open() {
            return None;
        }
        let allocation = if choice == OrganizerChoice::Collect {
            let allocation = self.draft.as_ref()?.collection_allocation;
            if !matches!(allocation, OrganizerAllocation::Collection { .. }) {
                return None;
            }
            allocation
        } else if matches!(
            choice,
            OrganizerChoice::LocalAid | OrganizerChoice::RemoteAid
        ) {
            let allocation = self.draft.as_ref()?.aid_allocation;
            let OrganizerAllocation::Aid {
                food_quantity,
                cash_micros,
            } = allocation
            else {
                return None;
            };
            let offer = self.aid_preview(choice)?;
            if (food_quantity > 0 && offer.food.is_none())
                || (cash_micros > 0 && !offer.funding.available())
            {
                return None;
            }
            allocation
        } else {
            OrganizerAllocation::None
        };
        Some(OrganizerCommand {
            meeting: super::meeting::order(self, view),
            allocation,
            campaign_id: *session.campaign.as_uuid().as_bytes(),
            actor_id: view.actor_id,
            authority_id: view.authority_id,
            expected_period: view.period,
            content_digest: view.content_digest,
            resource_digest: view.resource_digest,
            nonce: *Uuid::new_v4().as_bytes(),
            choice,
        })
    }

    pub(super) fn queue(
        &mut self,
        session: &mut ObserverSession,
        kind: RequestKind,
        command: Option<OrganizerCommand>,
    ) {
        if self.pending.is_some() {
            return;
        }
        let Some(scope) = session.runtime_scope().cloned() else {
            return;
        };
        let Some(request_id) = session.next_control_request() else {
            return;
        };
        if kind == RequestKind::Status {
            self.status_refusal = None;
        }
        let status_context = (kind == RequestKind::Status).then(|| StatusContext {
            observation: session.context(),
            durable_tick: session.durable_tick,
            scope: scope.clone(),
            content_hash: session.content_hash.clone(),
            world_hash: session.world_hash.clone(),
            foundation_digest: session.foundation_digest.clone(),
        });
        if kind == RequestKind::Preview {
            self.clear_review();
            self.review_context = Some(session.context());
        }
        let request = match kind {
            RequestKind::Status => RuntimeSessionRequest::OrganizerStatus {
                protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
                request_id,
                scope,
            },
            RequestKind::Preview => RuntimeSessionRequest::PreviewOrganizer {
                protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
                request_id,
                scope,
                command: command
                    .clone()
                    .expect("preview requires a reviewed command"),
            },
            RequestKind::Withdraw => {
                let Some(ruling) = self
                    .commitment
                    .as_ref()
                    .filter(|ruling| command.as_ref() == Some(&ruling.command))
                else {
                    return;
                };
                RuntimeSessionRequest::WithdrawOrganizer {
                    protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
                    request_id,
                    scope,
                    commitment_id: ruling.commitment_id,
                }
            }
            RequestKind::Submit => {
                let command = command
                    .clone()
                    .expect("submission requires a reviewed command");
                if matches!(
                    command.choice,
                    OrganizerChoice::PauseStanding | OrganizerChoice::ResumeStanding
                ) {
                    RuntimeSessionRequest::ConfigureOrganizerStanding {
                        protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
                        request_id,
                        scope,
                        command,
                    }
                } else {
                    RuntimeSessionRequest::SubmitOrganizer {
                        protocol_version: RUNTIME_SESSION_PROTOCOL_VERSION,
                        request_id,
                        scope,
                        command,
                    }
                }
            }
        };
        self.pending = Some(PendingRequest {
            id: request_id,
            kind,
            command,
            status_context,
        });
        self.outbox = Some(request);
        session.set_organizer_control_pending(true);
        if kind != RequestKind::Status {
            session.pause_playback();
        }
    }

    fn take_response(
        &mut self,
        request_id: u64,
        kind: RequestKind,
    ) -> Result<PendingRequest, String> {
        if !self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == request_id && pending.kind == kind)
        {
            return Err(
                "Organizer response did not match its pending request; reopen to reconcile.".into(),
            );
        }
        self.pending
            .take()
            .ok_or_else(|| "Organizer request disappeared.".into())
    }

    /// Rejects a status snapshot that does not match its request, campaign or period.
    fn validate_status(
        &self,
        context: &StatusContext,
        snapshot: &OrganizerSnapshot,
        session: &ObserverSession,
    ) -> Result<(), String> {
        if context.observation.campaign != session.campaign
            || context.durable_tick != session.durable_tick
            || session.runtime_scope() != Some(&context.scope)
            || context.content_hash != session.content_hash
            || context.world_hash != session.world_hash
            || context.foundation_digest != session.foundation_digest
            || snapshot.view.period != context.durable_tick
            || !snapshot
                .duration
                .horizon(snapshot.continued)
                .contains(snapshot.view.period)
            || snapshot.continued != session.continued()
            || self.campaign != Some(*session.campaign.as_uuid())
        {
            return Err(
                "Organizer situation did not match this campaign's committed period.".into(),
            );
        }
        if self.view.as_ref().is_some_and(|previous| {
            previous.period == snapshot.view.period
                && (previous.actor_id != snapshot.view.actor_id
                    || previous.authority_id != snapshot.view.authority_id
                    || previous.aid_partners != snapshot.view.aid_partners
                    || previous.hearing != snapshot.view.hearing
                    || previous.hearing_receipt != snapshot.view.hearing_receipt
                    || previous.hearing_review != snapshot.view.hearing_review
                    || previous.workplace_id != snapshot.view.workplace_id
                    || previous.content_digest != snapshot.view.content_digest
                    || previous.resource_digest != snapshot.view.resource_digest)
        }) {
            return Err(
                "Organizer situation changed its identity within the committed period.".into(),
            );
        }
        if !pending_matches(snapshot, session) {
            return Err("Pending organizer ruling does not match the opened campaign's authority and period.".into());
        }
        if !encounters_match(snapshot, *session.campaign.as_uuid().as_bytes()) {
            return Err(
                "Organizer encounter disclosure does not match the opened situation.".into(),
            );
        }
        if !body_matches(snapshot, session) {
            return Err("Organizer body disclosure does not match the committed situation.".into());
        }
        Ok(())
    }

    fn apply_campaign_duration(session: &mut ObserverSession, snapshot: &OrganizerSnapshot) {
        session.duration = Some(snapshot.duration);
        if session.phase == SessionPhase::Ready
            && snapshot
                .duration
                .horizon(snapshot.continued)
                .complete(session.viewed_tick)
        {
            session.complete();
        }
    }

    pub(crate) fn status(
        &mut self,
        request_id: u64,
        snapshot: OrganizerSnapshot,
        session: &mut ObserverSession,
    ) -> Result<StatusDisposition, String> {
        use std::fmt::Write as _;

        let pending = self.take_response(request_id, RequestKind::Status)?;
        let context = pending
            .status_context
            .ok_or("Organizer status has no requested context.")?;
        self.validate_status(&context, &snapshot, session)?;
        // History and perspective can change while a valid status is in flight.
        // Reconcile from the new context instead of treating that local change
        // as a transport failure. Invalid child data was rejected above.
        if context.observation != session.context() {
            self.clear_review();
            self.status_due = true;
            self.outbox = None;
            session.set_organizer_control_pending(false);
            return Ok(StatusDisposition::Superseded);
        }
        if self.draft.is_none() {
            self.initialize_draft(*session.campaign.as_uuid(), &snapshot);
        }
        self.clear_review();
        Self::apply_campaign_duration(session, &snapshot);
        let new_city_pd_notice = self.new_city_pd_notice(&snapshot, &context);
        let new_detention = context.observation.tick == context.durable_tick
            && super::detention::is_new(self.view.as_ref(), &snapshot.view, context.durable_tick);
        let count_news = context.observation.tick == context.durable_tick
            && super::election_notice::is_new(
                self.government.as_ref(),
                snapshot.government.as_ref(),
                context.durable_tick,
            );
        let strike_end = self.strike_end(&snapshot, &context);
        let hearing_notice = (context.observation.tick == context.durable_tick)
            .then(|| self.period_notice(&snapshot))
            .flatten();
        let development = (context.observation.tick == context.durable_tick)
            .then(|| self.install_developments(&snapshot))
            .flatten();
        self.install_county(snapshot.county_review);
        self.government = snapshot.government;
        self.abroad = snapshot.abroad;
        self.prisons = snapshot.prisons;
        self.land = snapshot.land;
        self.holding = snapshot.holding;
        self.contradictions =
            super::contradictions::held(snapshot.contradictions, context.observation.perspective);
        self.locals = snapshot.locals;
        self.allies = snapshot.allies;
        self.people_there = snapshot.people_there;
        self.companies_there = snapshot.companies_there;
        self.walkouts = snapshot.walkouts;
        self.standing_asks = snapshot.standing_asks;
        self.meeting_done = snapshot.meeting_done;
        self.paid_strikers = snapshot.paid_strikers;
        self.nations = snapshot.nations;
        if context.observation.tick == context.durable_tick {
            self.engagement = snapshot.engagement;
            self.contact.follow(self.engagement.as_mut());
        }
        self.collection = snapshot.collection;
        self.city_pd_encounters = snapshot.city_pd_encounters;
        self.collection_resolutions = snapshot.collection_resolutions;
        self.aid = snapshot.aid;
        self.pending_aid = snapshot.pending_aid;
        self.aid_resolutions = snapshot.aid_resolutions;
        self.fights = snapshot.fights;
        self.install_body(context, snapshot.body, snapshot.body_scope);
        let last = self.view.replace(snapshot.view).map(|view| view.period);
        self.commitment = snapshot.pending;
        self.drop_a_plan_that_is_over(last);
        self.status_due = false;
        session.set_organizer_control_pending(false);
        // The fixed footer renders acknowledgement. Keep the message line for
        // new developments, pending operations and actionable failures.
        if new_detention || new_city_pd_notice {
            self.pause_for_city_pd_notice(session);
            if new_detention {
                // A detention of a member is the notice the organizer must read first.
                self.message = self.detained(session.durable_tick);
            }
            if let Some(hearing_notice) = hearing_notice {
                let _ = write!(self.message, " · {hearing_notice}");
            } else if development.is_some() {
                let _ = write!(
                    self.message,
                    " · The news of period {} is in.",
                    session.durable_tick
                );
            }
        } else if count_news {
            // A count that is news is the notice the organizer reads next (design G.3).
            session.pause_playback();
            self.message = super::election_notice::pause_message(self.government.as_ref());
        } else if let Some(hearing_notice) = hearing_notice {
            session.pause_playback();
            self.message = hearing_notice;
        } else if development.is_some() {
            session.pause_playback();
            self.message = format!("The news of period {} is in.", session.durable_tick);
        } else if self.draft_writable {
            self.message.clear();
        }
        self.lead_with_strike(strike_end, new_detention, session);
        Ok(StatusDisposition::Installed)
    }

    /// How a strike ended or the commission voted on our bill, where the snapshot is the first of the live period in which we learn it.
    fn strike_end(&self, snapshot: &OrganizerSnapshot, context: &StatusContext) -> Option<String> {
        let last = self.view.as_ref().map(|view| view.period);
        (context.observation.tick == context.durable_tick && last != Some(snapshot.view.period))
            .then(|| {
                super::strike_over::pause_message(&snapshot.view, &snapshot.walkouts)
                    .or_else(|| super::county_vote::pause_message(snapshot.government.as_ref()))
                    .or_else(|| super::tenants::pause_message(&snapshot.view))
            })
            .flatten()
    }

    /// The message line of a new detention in `period`.
    fn detained(&self, period: u64) -> String {
        super::detention::pause_message(self.view.as_ref(), period)
    }

    /// The end of a strike pauses play and leads the message line, with a detention of the same turn after it.
    fn lead_with_strike(
        &mut self,
        strike_end: Option<String>,
        new_detention: bool,
        session: &mut ObserverSession,
    ) {
        use std::fmt::Write as _;

        let Some(words) = strike_end else {
            return;
        };
        session.pause_playback();
        self.message = words;
        if new_detention {
            let taken = super::detention::taken_in(self.view.as_ref(), session.durable_tick);
            let _ = write!(
                self.message,
                " City PD detained {taken} in the same period."
            );
        }
    }

    /// What a new snapshot announces: the hearing's records first, then the county's session.
    fn period_notice(&self, snapshot: &OrganizerSnapshot) -> Option<String> {
        hearing_update(self.view.as_ref(), &snapshot.view)
            .map(str::to_owned)
            .or_else(|| county_update(self.county_review.as_ref(), snapshot.county_review.as_ref()))
    }

    fn install_developments(&mut self, snapshot: &OrganizerSnapshot) -> Option<String> {
        self.developments.install(
            &snapshot.view,
            &snapshot.collection_resolutions,
            &snapshot.aid_resolutions,
        )
    }

    fn install_county(&mut self, county: Option<CountyReviewProjection>) {
        super::county::keep_page(self, county.as_ref());
        self.county_review = county;
    }

    fn install_body(
        &mut self,
        context: StatusContext,
        body: OrganizerBodyDisclosure,
        scope: OrganizerBodyScope,
    ) {
        if context.observation.tick == context.durable_tick {
            self.body = Some(body);
            self.body_scope = Some(scope);
        } else {
            self.body = Some(OrganizerBodyDisclosure::Unavailable);
            self.body_scope = Some(OrganizerBodyScope {
                period: context.observation.tick,
                source: None,
                ..scope
            });
        }
        self.body_context = Some(context.observation);
        self.body_durable_tick = Some(context.durable_tick);
        self.body_runtime_scope = Some(context.scope);
        self.body_content_hash = context.content_hash;
        self.body_world_hash = context.world_hash;
        self.body_foundation_digest = context.foundation_digest;
    }

    fn initialize_draft(&mut self, campaign: Uuid, snapshot: &OrganizerSnapshot) {
        let captured = OrganizerDraft::captured(snapshot);
        match draft::load(
            campaign,
            snapshot.view.workplace_id,
            captured.collection_allocation,
            captured.aid_allocation,
        ) {
            Ok(value) => {
                self.draft = Some(value);
                self.draft_writable = true;
            }
            Err(error) => {
                self.message = error;
                self.draft = Some(captured);
                self.draft_writable = false;
            }
        }
    }

    // Call only after status scope, actor, period and context admission.
    // The retained rows supply notice identity without another event ledger.
    fn new_city_pd_notice(&self, snapshot: &OrganizerSnapshot, context: &StatusContext) -> bool {
        context.observation.tick == context.durable_tick
            && snapshot.city_pd_encounters.iter().any(|notice| {
                notice.resolve_period == context.durable_tick
                    && !self
                        .city_pd_encounters
                        .iter()
                        .any(|previous| previous.receipt_id == notice.receipt_id)
            })
    }

    fn pause_for_city_pd_notice(&mut self, session: &mut ObserverSession) {
        session.pause_playback();
        self.message = format!(
            "Play stopped: City PD was seen in period {}. The news below says where.",
            session.durable_tick
        );
    }

    pub(crate) fn previewed(
        &mut self,
        request_id: u64,
        preview: OrganizerPreview,
        session: &mut ObserverSession,
    ) -> Result<(), String> {
        let pending = self.take_response(request_id, RequestKind::Preview)?;
        let command = pending.command.ok_or("Organizer preview had no command.")?;
        if preview.choice != command.choice
            || preview.allocation != command.allocation
            || preview.current_period != command.expected_period
            || preview.resolves_period
                != command
                    .expected_period
                    .checked_add(1)
                    .ok_or("Organizer period overflow")?
        {
            return Err("Organizer preview did not match the requested ruling.".into());
        }
        self.invalidate_review(session);
        if self.review_context.is_none() {
            session.set_organizer_control_pending(false);
            return Ok(());
        }
        self.reviewed_command = Some(command);
        self.message.clear();
        self.preview = Some(preview);
        session.set_organizer_control_pending(false);
        Ok(())
    }

    pub(crate) fn accepted(
        &mut self,
        request_id: u64,
        commitment: OrganizerCommitment,
        session: &mut ObserverSession,
    ) -> Result<(), String> {
        let pending = self.take_response(request_id, RequestKind::Submit)?;
        if pending.command.as_ref() != Some(&commitment.command)
            || commitment.command.expected_period.checked_add(1) != Some(commitment.resolves_period)
        {
            return Err("Accepted organizer ruling differs from the reviewed command.".into());
        }
        self.commitment = Some(commitment);
        self.clear_review();
        self.message.clear();
        session.set_organizer_control_pending(false);
        Ok(())
    }

    /// Install the runtime's withdrawal of the accepted ruling: the next period has none, and
    /// the player may review and confirm another.
    pub(crate) fn withdrawn(
        &mut self,
        request_id: u64,
        commitment: &OrganizerCommitment,
        session: &mut ObserverSession,
    ) -> Result<(), String> {
        let pending = self.take_response(request_id, RequestKind::Withdraw)?;
        if pending.command.as_ref() != Some(&commitment.command)
            || self.commitment.as_ref() != Some(commitment)
        {
            return Err("Withdrawn organizer ruling differs from the accepted one.".into());
        }
        self.commitment = None;
        self.clear_review();
        self.message = super::withdraw::withdrawn_message(commitment);
        session.set_organizer_control_pending(false);
        Ok(())
    }

    pub(crate) fn refused(
        &mut self,
        request_id: Option<u64>,
        message: String,
        session: &mut ObserverSession,
    ) -> bool {
        if self
            .pending
            .as_ref()
            .is_none_or(|pending| Some(pending.id) != request_id)
        {
            return false;
        }
        let status_context = self
            .pending
            .take()
            .and_then(|pending| pending.status_context);
        self.status_due = status_context
            .as_ref()
            .is_some_and(|context| !context.matches_session(session));
        if self.status_due {
            self.status_refusal = None;
        } else {
            if let Some(context) = status_context {
                self.status_refusal = Some(StatusRefusal {
                    context,
                    message: message.clone(),
                });
            }
            self.message = message;
        }
        self.outbox = None;
        self.clear_review();
        session.set_organizer_control_pending(false);
        session.pause_playback();
        true
    }
}

pub(crate) fn transport(
    mut organizer: ResMut<OrganizerClient>,
    mut session: ResMut<ObserverSession>,
    pipe: Option<Res<RuntimePipe>>,
    time: Res<Time>,
    mut qualification: Option<ResMut<NativeAudit>>,
) {
    if organizer
        .review_context
        .as_ref()
        .is_some_and(|context| *context != session.context())
    {
        organizer.invalidate_review(&session);
    }
    if session.quit_requested || session.lifecycle_pending() {
        organizer.save_draft();
    }
    if organizer.draft_dirty && time.elapsed_secs_f64() - organizer.draft_changed_at >= 0.5 {
        organizer.save_draft();
    }
    if !session.organizer_enabled || session.quit_requested || session.runtime_disconnected() {
        return;
    }
    // A settled disclosure belongs to its exact observation context. Navigation
    // must request a new status; an identical terminal refusal remains final.
    if organizer.body_context.is_some()
        && organizer.body_for(&session).is_none()
        && organizer.status_refusal(&session).is_none()
        && !matches!(session.phase, SessionPhase::Failed | SessionPhase::Closed)
    {
        organizer.status_due = true;
    }
    if organizer.status_due
        && organizer.pending.is_none()
        && !session.advance_pending()
        && !session.lifecycle_pending()
    {
        organizer.queue(&mut session, RequestKind::Status, None);
    }
    if let (Some(pipe), Some(request)) = (pipe, organizer.outbox.clone()) {
        if let Err(error) = qualification
            .as_deref_mut()
            .map(|audit| audit.stage(&session, &request, organizer.preview.as_ref()))
            .transpose()
        {
            session.fail(error);
            return;
        }
        match pipe.send_request(request) {
            Ok(()) => organizer.outbox = None,
            Err(RuntimeSendError::Full) => {}
            Err(RuntimeSendError::Disconnected) => session.disconnect(
                "Organizer connection lost; reopen to reconcile the accepted ruling.".into(),
            ),
        }
    }
}

pub struct OrganizerPlugin;

impl Plugin for OrganizerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<OrganizerClient>().add_systems(
            Update,
            transport
                .after(ObserverSet::Receive)
                .before(ObserverSet::Install),
        );
        ui::install(app);
        super::events::install(app);
        super::interface_tour::install(app);
        super::tooltip::install(app);
        super::strike_cards::install_tips(app);
        super::organize_cards::install_tips(app);
        super::meeting_cards::install_tips(app);
        super::campaign_cards::install_tips(app);
        super::fund_cards::install_tips(app);
        super::ending::install_tips(app);
        super::empire::install_tips(app);
        super::abroad_cards::install_tips(app);
        super::contact_tips::install(app);
        super::doctrine_tips::install(app);
        super::prisons::install_tips(app);
        super::tenant_cards::install_tips(app);
        super::land_cards::install_tips(app);
        super::government_cards::install_tips(app);
    }
}

/// Shared history uses the same earned report wording and provenance as Circuit.
pub(crate) fn report_reading(
    view: &OrganizerView,
    observation: &OrganizerObservation,
    period: u64,
) -> String {
    presentation::observation(view, observation, period)
}

/// Who holds the organization's county at the viewed period, where the client's page is of it (ADR521).
pub(crate) fn holding_page<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<&'a HoldingPage> {
    client
        .holding
        .as_ref()
        .filter(|page| page.period == session.viewed_tick)
        .filter(|_| client.campaign == Some(*session.campaign.as_uuid()))
}
