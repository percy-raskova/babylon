//! The wiki page view: one Archive page with its typed cards on screen.
//!
//! One page read binds the exact committed observation the session shows:
//! the retained Archive dossier for the subject through the fog-safe
//! reader, the workplace's economy site resolved from snapshot rows the
//! reader already returned, and every registry card rendered against that
//! request. A page of a live kind (ADR354) has no retained dossier: it skips
//! the Archive read, carries what the organizer view holds of its subject,
//! and states a title, a question and a status of its own. A class page
//! carries the county's class hypergraph from the client's one reading of
//! it, and waits for that reading before its cards compose. The page states
//! which view it is showing, keeps back and forward history, and links
//! subjects with the fog-safe placeholder for unknown pages. Nothing on the
//! page invents a value: each card carries its own rows, its own missing
//! reason, or its own named refusal.
//!
//! The page paints what a reader needs once. Cards that share one missing
//! reason or one refusal state it once, with the count of the cards it stands
//! for. One line under the cards cites the view, the campaign and the period,
//! because every card of a page reads the page's one request. In the
//! known-only view a card that the template keeps for the full view is left
//! to the template's own text, which states that limit. The card's outcome
//! stays in the read either way.
//!
//! A page whose read is under way shows its own text at once: the template
//! needs only the title, the view and the period, so the text before the
//! first card is painted with the line that says the page is being read
//! under it.

use babylon_interface::kit::card_table;
use babylon_material_circuit::{CompanyId, SiteId};
use babylon_persistence::archive_revision::{
    ArchiveDossierBounds, ArchiveDossierLink, ArchiveDossierRead, ArchiveDossierState,
    ArchiveLinkedPageState, ArchiveReadScope,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
use babylon_persistence::{
    ArchivePageRef, ArchiveSubjectKind, OrganizerStoppageEvidence, SemanticArchiveReader,
};

use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::*;
use bevy::tasks::{self, AsyncComputeTaskPool, Task};
use bevy::text::LineBreak;

use crate::class_graph::read::ClassGraphReading;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::dispatch::{self, Dispatch};
#[cfg(feature = "local-narration")]
use crate::dispatch::{Reprint, Source};
use crate::dossier;
use crate::glance::named::{self, Names};
use crate::navigation::{Navigation, NavigationSnapshot, Place, PopoverKind};
use crate::observer::{ObservationContext, ObserverSession, Perspective};
use crate::observer_focus::{
    ObserverFocusSystems, ObserverFocusTarget, ObserverKeyboardActivate, ObserverKeyboardClaim,
};
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::{ObserverFontRole, ObserverFrame, ObserverUiState};
use crate::organizer::{wiki_facts, OrganizerClient, OurCounty};
use crate::palette;
use crate::production::ProductionCommand;
use crate::turn_on_screen::TurnOnScreen;
use crate::ui::dossier_card;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{
    self, CardKindId, CardOutcome, CardRequest, CardSpec, ClassReading, OrganizerKnowledge,
};
use crate::wiki::cards::{access, organization_report};
use crate::wiki::names::Known;
use crate::wiki::nav::{WikiNavigation, WikiPageRequested, WikiPageTarget};
use crate::wiki::template::{self, PageBlock};
use crate::wiki::workplace::{self, WorkplaceSiteBinding};

use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// The one surface this view renders (ADR352).
const WIKI_SURFACE: SurfaceId = SurfaceId::ArchiveWiki;

/// The honest line when a page has neither baseline text nor a card.
const NO_CARDS_YET: &str = "This page has no text and no card yet.";

/// The honest question line while the read of a retained page is in flight.
const ARCHIVE_BEING_READ: &str = "The committed Archive page for this subject is being read.";

/// The honest line of the cards zone while the page's read is in flight.
const READ_IN_FLIGHT: &str = "Reading the committed observation…";

/// What opens the one line that cites the read of every card on the page.
const CITED: &str = "Every card on this page reads: ";

/// The same line on a page with a card that reads a published count and not the period; that card names its
/// own source and year.
const CITED_OTHERS: &str = "Every other card on this page reads: ";

/// The decision question of a page of this kind when the Archive holds no page of its subject:
/// always so for a live kind (ADR354), and for a retained kind when the Archive answers that
/// it has none.
#[must_use]
const fn page_question(kind: ArchiveSubjectKind) -> &'static str {
    match kind {
        ArchiveSubjectKind::Agency => {
            "What has this agency done to us, and what should we expect of it next?"
        }
        ArchiveSubjectKind::Class => {
            "Where does this class stand here, and whom does it share household groups with?"
        }
        ArchiveSubjectKind::County => {
            "Whom does this county serve, and who gained and lost work in it?"
        }
        ArchiveSubjectKind::Organization => {
            "What has this organization done, and what can it do next?"
        }
        ArchiveSubjectKind::Place => {
            "What do the households of this place live by, and who decides what they are allowed?"
        }
        ArchiveSubjectKind::Stoppage => "Can this stoppage hold out until the employer gives way?",
        ArchiveSubjectKind::Workplace => {
            "How long can this business hold out against its workers, and who keeps what their hours make?"
        }
    }
}

/// The title of a page: the retained page's own, else the label its opener carried, else a
/// title a live identity spells itself, else the fog chip.
#[must_use]
fn page_title(target: &WikiPageTarget, retained: Option<&str>) -> String {
    let subject = target.subject();
    retained
        .or(target.label())
        .map(str::to_owned)
        .or_else(|| live_title(subject))
        .unwrap_or_else(|| babylon_persistence::fog_chip(subject.kind().as_str(), subject.id()))
}

/// The title a live identity spells with no label: only public structure, as a fog chip.
fn live_title(subject: &ArchivePageRef) -> Option<String> {
    if let Some((_, called_period)) = subject.stoppage_parts() {
        return Some(format!("Stoppage called in period {called_period}"));
    }
    let (county, relation) = subject.class_parts()?;
    Some(format!(
        "{} of county {county}",
        crate::classes::mapping::class_name(relation)
    ))
}

/// One complete page read at an exact committed observation.
///
/// No `Debug` or `PartialEq`: the carried `CardSpec` is a bare fn-pointer
/// table, so equality and printing are never claimed for a read.
#[derive(Clone)]
pub struct WikiPageRead {
    /// The exact request every card rendered against.
    pub request: CardRequest,
    /// The retained Archive dossier for the subject, with its own state;
    /// `None` for a live kind, which the Archive never stores (ADR354).
    pub archive: Option<ArchiveDossierRead>,
    /// Every card for the page kind, in registry order, with its outcome.
    pub cards: Vec<(&'static CardSpec, CardOutcome)>,
}

impl WikiPageRead {
    /// A completed drain can supersede a pending read, including one that was still
    /// in flight when the progress message arrived. Never poll a late grant each frame.
    fn archive_refresh_due(&self, verified: u64, retried_at: Option<u64>) -> bool {
        verified >= self.request.tick
            && retried_at != Some(verified)
            && self.archive.as_ref().is_some_and(|archive| {
                archive.processed_tick < verified
                    && matches!(archive.state, ArchiveDossierState::Pending { .. })
            })
    }
}

/// Why one page read failed; database errors never become content absence.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WikiFetchError {
    /// The fog-safe Archive reader is not configured.
    ReaderAbsent(String),
    /// The Archive read itself refused.
    ReadFailed(String),
}

impl std::fmt::Display for WikiFetchError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::ReaderAbsent(detail) => {
                write!(formatter, "Archive reader not configured ({detail})")
            }
            Self::ReadFailed(detail) => {
                write!(formatter, "Archive fetch failed — {detail}")
            }
        }
    }
}

/// One read task for the currently open page.
#[derive(Resource, Debug, Default)]
pub enum WikiFetchState {
    /// No page read is pending.
    #[default]
    Idle,
    /// Reading the current page at its committed observation.
    InFlight {
        target: WikiPageTarget,
        request: CardRequest,
        task: Task<Result<WikiPageRead, WikiFetchError>>,
    },
    /// The read refused at this request; the reason shows on the page
    /// until the player opens a different observation.
    Failed {
        request: CardRequest,
        error: WikiFetchError,
    },
}

/// The installed page. Consumers must admit the captured request before
/// reading, exactly like the dossier card's installed observation.
#[derive(Resource, Default)]
pub struct InstalledWikiPage(pub Option<WikiPageRead>);

/// One wiki control: a subject link, history steps, or closing the view.
#[derive(Message, Clone, Debug, PartialEq, Eq)]
enum WikiControl {
    /// Open one linked subject page.
    Link(WikiPageTarget),
    /// Step one page back.
    Back,
    /// Step one page forward.
    Forward,
    /// Close the page view.
    Close,
}

/// Which zone of the page one entity renders; one marker per zone.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum WikiZone {
    /// The subject title line.
    Title,
    /// The page's decision question, or its honest fallback.
    Question,
    /// The dual-tick honesty header and the named view line.
    Status,
    /// The ordered cards.
    Cards,
    /// The subject-link chips.
    Places,
    /// Back, forward and close.
    Actions,
}

/// The page panel root marker.
#[derive(Component, Debug)]
pub struct WikiPageRoot;

/// The part of the panel that scrolls. The controls stand over it, so Close stays in view on a long page.
#[derive(Component, Debug)]
struct WikiPageBody;

/// The places-panel container; the repaint shows it only when the page has
/// subject links.
#[derive(Component, Debug)]
struct WikiPlacesPanel;

/// A clickable history control on the page: back, forward, or close.
#[derive(Component, Clone, Debug)]
struct WikiControlNode {
    control: WikiControl,
}

/// One subject-link chip: the page target its activation opens.
#[derive(Component, Clone, Debug)]
struct WikiLinkNode {
    target: WikiPageTarget,
}

/// Derive the exact committed card request for one page from the session.
///
/// `None` refuses a campaign mismatch or a noncanonical committed
/// observation, exactly like the dossier card's scope admission. The
/// workplace's economy site binds here, once, from the snapshot rows the
/// reader already returned.
#[must_use]
pub fn page_request(
    target: &WikiPageTarget,
    campaign: CampaignId,
    session: &ObserverSession,
    snapshot: &ObserverEconomySnapshot,
) -> Option<CardRequest> {
    if campaign != session.campaign {
        return None;
    }
    Some(CardRequest {
        campaign,
        subject: target.subject().clone(),
        tick: snapshot.resolve_tick,
        foundation: crate::cli::identity_bytes(&snapshot.foundation_digest)?,
        tick_hash: snapshot
            .tick_content_hash
            .as_deref()
            .and_then(crate::cli::identity_bytes),
        visibility: snapshot.visibility,
        workplace_site: bound_workplace_site(target, snapshot),
        // The owning company is resolved off-thread by `fetch_page`, never
        // on the frame thread; unbound stays `None`.
        workplace_company: None,
        // The reading identity adds what the organizer view holds of a live
        // subject; a request built without that view asks nothing of it.
        known: OrganizerKnowledge::NotAsked,
        // The reading identity adds the class hypergraph the client holds for
        // a class page in the full view.
        class_reading: ClassReading::NotAsked,
    })
}

/// Bind the page's workplace subject to its economy site from the snapshot
/// rows the reader already returned; other subject kinds stay unbound, and
/// an unbindable workplace stays honestly unbound rather than guessed.
fn bound_workplace_site(
    target: &WikiPageTarget,
    snapshot: &ObserverEconomySnapshot,
) -> Option<SiteId> {
    if target.subject().kind() != ArchiveSubjectKind::Workplace {
        return None;
    }
    let workplace_id = target.subject().id().parse::<u64>().ok()?;
    let production = snapshot.production.as_ref()?;
    let staffing = production.staffing_accounts.iter().map(|account| {
        (
            account.site_id.as_str(),
            account.subject.scenario.as_str(),
            account.subject.local_name.as_str(),
        )
    });
    let cohorts = production.process_attributions.iter().map(|attribution| {
        (
            attribution.site_id.as_str(),
            attribution.cohort_subject.scenario.as_str(),
            attribution.cohort_subject.local_name.as_str(),
        )
    });
    match workplace::bind_workplace_site(workplace_id, staffing.chain(cohorts)) {
        WorkplaceSiteBinding::Bound(site) => Some(site),
        WorkplaceSiteBinding::Unbound | WorkplaceSiteBinding::Ambiguous => None,
    }
}

/// Read one whole page at the request's committed observation.
fn fetch_page(request: CardRequest) -> Result<WikiPageRead, WikiFetchError> {
    // The Archive stores no page of a live kind, so a live page reads none.
    let archive = if request.subject.kind().retained() {
        let scope = committed_scope(&request)?;
        Some(archive_page_read(&scope, &request)?)
    } else {
        None
    };
    // The owning-company binding runs beside the archive read, off-thread;
    // a refused or absent binding stays unbound and no card guesses one.
    let company = access::owning_company_read(&request);
    Ok(composed_page(request, archive, company))
}

/// Compose the page's cards with the owning company bound. The page keeps the request it was
/// asked, without the company: the driver compares it with the request the session asks now, and
/// a page that answered another request would be read again after every install.
fn composed_page(
    request: CardRequest,
    archive: Option<ArchiveDossierRead>,
    company: Option<CompanyId>,
) -> WikiPageRead {
    let bound = CardRequest {
        workplace_company: company,
        ..request.clone()
    };
    let cards = card::cards_for(bound.subject.kind())
        .map(|spec| {
            let outcome = match archive.as_ref() {
                Some(read) if spec.kind == organization_report::KIND => {
                    organization_report::from_page(&bound, read)
                }
                _ => (spec.render)(&bound),
            };
            (spec, outcome)
        })
        .collect();
    WikiPageRead {
        request,
        archive,
        cards,
    }
}

/// The exact committed Archive scope for one request.
fn committed_scope(request: &CardRequest) -> Result<ArchiveReadScope, WikiFetchError> {
    let hash_hex = request.tick_hash.map(crate::dossier::hex_bytes);
    dossier::observation_scope(request.campaign, request.tick, hash_hex.as_deref())
        .map_err(WikiFetchError::ReadFailed)
}

/// The retained Archive dossier for the subject through the fog-safe reader.
fn archive_page_read(
    scope: &ArchiveReadScope,
    request: &CardRequest,
) -> Result<ArchiveDossierRead, WikiFetchError> {
    let reader = SemanticArchiveReader::from_env()
        .map_err(|error| WikiFetchError::ReaderAbsent(error.to_string()))?;
    reader
        .dossier_as_of(scope, &request.subject, &ArchiveDossierBounds::default())
        .map_err(|error| WikiFetchError::ReadFailed(error.to_string()))
}

/// The session and frame the page read binds to.
#[derive(SystemParam)]
struct WikiReadIdentity<'w> {
    campaign: Res<'w, crate::ui::dossier_card::DossierCampaignId>,
    session: Option<Res<'w, ObserverSession>>,
    frame: Option<Res<'w, ObserverFrame>>,
    organizer: Option<Res<'w, OrganizerClient>>,
    class_graphs: Option<Res<'w, ClassGraphReading>>,
}

impl WikiReadIdentity<'_> {
    /// The exact request of the page of `target`. `None` while the session shows no committed
    /// observation, and while the client's one read of a class page's class hypergraph is in
    /// flight: the page waits for that reading, so no card reads the graph for itself.
    fn page_request(&self, target: &WikiPageTarget) -> Option<CardRequest> {
        let mut request = self.asked(target)?;
        request.class_reading = access::class_reading(&request, self.class_graphs.as_deref())?;
        Some(request)
    }

    /// The committed observation the session shows now.
    fn committed_snapshot(&self) -> Option<&ObserverEconomySnapshot> {
        self.frame.as_ref()?.for_session(self.session.as_ref()?)
    }

    /// What the view on screen knows of the workplaces that a page names.
    fn known(&self) -> Known<'_> {
        let session = self.session.as_deref();
        Known {
            snapshot: self.committed_snapshot(),
            ours: self
                .organizer
                .as_deref()
                .zip(session)
                .and_then(|(client, session)| OurCounty::of(client, session)),
        }
    }

    /// The request of the page of `target` before the class reading joins it.
    fn asked(&self, target: &WikiPageTarget) -> Option<CardRequest> {
        let session = self.session.as_ref()?;
        let snapshot = self.committed_snapshot()?;
        let mut request = page_request(target, self.campaign.0, session, snapshot)?;
        if let Some(organizer) = self.organizer.as_ref() {
            request.known = wiki_facts::known(organizer, session, &request.subject, request.tick);
        }
        Some(request)
    }

    /// How the panel shows the page of `target` while it has no read: whether a read is
    /// under way, and the view and the period its own text is written for.
    fn unread(&self, target: &WikiPageTarget, fetch: &WikiFetchState) -> UnreadPage {
        let asked = self.asked(target);
        // A page that waits for the client's read of its class hypergraph is being read,
        // though its own fetch has not started.
        let awaits_class_reading = asked.as_ref().is_some_and(|request| {
            access::class_reading(request, self.class_graphs.as_deref()).is_none()
        });
        if !awaits_class_reading && !matches!(fetch, WikiFetchState::InFlight { .. }) {
            return UnreadPage::Idle;
        }
        UnreadPage::BeingRead(asked.map(|request| ObservationShown {
            visibility: request.visibility,
            period: request.tick,
        }))
    }

    /// The session still shows the observation the captured read bound, under
    /// the same view.
    fn observation_still_open(&self, request: &CardRequest) -> bool {
        self.view_still_open(request)
            && self.committed_snapshot().is_some_and(|snapshot| {
                snapshot.resolve_tick == request.tick
                    && crate::cli::identity_bytes(&snapshot.foundation_digest)
                        == Some(request.foundation)
                    && snapshot
                        .tick_content_hash
                        .as_deref()
                        .and_then(crate::cli::identity_bytes)
                        == request.tick_hash
            })
    }

    /// The session still shows the campaign and the view the captured read
    /// bound. A read under one view never shows under the other (UI-09).
    fn view_still_open(&self, request: &CardRequest) -> bool {
        self.session.as_ref().is_some_and(|session| {
            session.campaign == request.campaign
                && session.context().perspective == perspective_of(request.visibility)
        })
    }
}

/// The view and the committed period the session shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ObservationShown {
    visibility: ObserverVisibility,
    period: u64,
}

/// How the panel shows a page that has no read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum UnreadPage {
    /// No read is under way: the status line says what the page waits for or why its read
    /// failed, and the cards zone says nothing.
    Idle,
    /// A read is under way. The page's own text is written for the observation the session
    /// shows; with no such observation, the cards zone says only that the page is being read.
    BeingRead(Option<ObservationShown>),
}

/// A new authority or observation must retire the previous reader's displayed copy.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ArticleReader {
    actor: u64,
    authority: [u8; 16],
    generation: u64,
}

/// What the panel paints from.
#[derive(Clone, Copy)]
struct PaintedFrom<'a> {
    navigation: &'a WikiNavigation,
    fetch: &'a WikiFetchState,
    installed: &'a InstalledWikiPage,
    dispatch: Option<&'a Dispatch>,
    events: [&'a [OrganizerStoppageEvidence]; 2],
    unread: UnreadPage,
    /// What the names on the page may pick.
    known: Known<'a>,
}

/// The player's view that a read capability serves.
const fn perspective_of(visibility: ObserverVisibility) -> Perspective {
    match visibility {
        ObserverVisibility::FullObserver => Perspective::FullObserver,
        ObserverVisibility::KnownPreview => Perspective::PlayerKnowledge,
    }
}

/// Retire the whole page before fetching another observation. A loading or
/// failed read must never expose a later turn's title, reports or links.
fn drop_page_of_another_view(identity: WikiReadIdentity, mut installed: ResMut<InstalledWikiPage>) {
    let stale = installed
        .0
        .as_ref()
        .is_some_and(|read| !identity.observation_still_open(&read.request));
    if stale {
        installed.0 = None;
    }
}

/// Back and Forward retain subject identities. A name supplied by a link and
/// a failed read both belong to the observation in which they were obtained.
/// Check after controls, since Back can immediately reveal an installed page.
fn retire_wiki_disclosures(
    identity: WikiReadIdentity,
    mut navigation: ResMut<WikiNavigation>,
    mut fetch: ResMut<WikiFetchState>,
    mut previous: Local<Option<TurnOnScreen>>,
) {
    let turn = identity
        .session
        .as_deref()
        .zip(identity.frame.as_deref())
        .and_then(|(session, frame)| TurnOnScreen::of(session, frame));
    if navigation.current().is_some()
        && ((previous.is_some() && *previous != turn)
            || (turn.is_none() && navigation.is_changed()))
    {
        navigation.forget_labels();
    }
    *previous = turn;
    if let WikiFetchState::Failed { request, .. } = &*fetch {
        let current = navigation
            .current()
            .and_then(|page| identity.page_request(page));
        if current.as_ref() != Some(request) {
            *fetch = WikiFetchState::Idle;
        }
    }
}

/// Drive one page read per open target at the session's committed
/// observation; a stale completion is refused by the collector. A page the
/// panel cannot show is never read in the first place.
fn drive_wiki_page(
    identity: WikiReadIdentity,
    navigation: Res<WikiNavigation>,
    mut fetch: ResMut<WikiFetchState>,
    installed: Res<InstalledWikiPage>,
    observation: Option<Res<ObservationCache>>,
    position: Navigation,
    mut retried_at: Local<Option<u64>>,
) {
    if !page_conditions_open(position.snapshot()) {
        return;
    }
    let Some(target) = navigation.current().cloned() else {
        return;
    };
    let Some(request) = identity.page_request(&target) else {
        return;
    };
    match &*fetch {
        WikiFetchState::InFlight { .. } => return,
        WikiFetchState::Failed {
            request: failed, ..
        } if *failed == request => return,
        WikiFetchState::Idle | WikiFetchState::Failed { .. } => {}
    }
    if let Some(read) = installed.0.as_ref().filter(|read| read.request == request) {
        let Some(session) = &identity.session else {
            return;
        };
        if !read.archive_refresh_due(session.archive_verified_tick, *retried_at) {
            return;
        }
        *retried_at = Some(session.archive_verified_tick);
    } else {
        *retried_at = None;
    }
    let read_request = request.clone();
    // The page starts from what the client already read of this period: reading the country again takes most of a
    // minute. Each card still checks that what it is handed is of the period the page asks for.
    let (reader, cursor) = observation
        .as_ref()
        .filter(|_| request.visibility == ObserverVisibility::FullObserver)
        .and_then(|observation| observation.full_evidence(request.campaign))
        .unzip();
    let saved = observation.and_then(|observation| observation.saved_readings(request.campaign));
    let snapshot = identity.committed_snapshot().cloned();
    let task = AsyncComputeTaskPool::get().spawn(async move {
        let held = access::PageReads {
            reader,
            cursor,
            saved,
            snapshot,
        };
        access::over_one_reading(held, || fetch_page(read_request))
    });
    *fetch = WikiFetchState::InFlight {
        target,
        request,
        task,
    };
}

/// Close the page only when the Archive surface itself closes, so a stale
/// page never reappears over another subject's dossier when the shell
/// returns. The menu, splash, and comparison overlays merely hide the panel;
/// they keep the page and its history to re-show afterwards.
fn close_hidden_wiki_page(mut navigation: ResMut<WikiNavigation>, position: Navigation) {
    // Outside a game no rail exists: the page is hidden there, not closed.
    if navigation.current().is_none() || position.place().is_none_or(Place::shows_dossier) {
        return;
    }
    navigation.close();
}

/// Who goes to the map from the bar or by its key wants to see the map, so the page over it closes.
fn close_page_on_the_way_to_the_map(
    mut asked: MessageReader<ProductionCommand>,
    mut navigation: ResMut<WikiNavigation>,
) {
    let to_the_map = asked
        .read()
        .any(|command| matches!(command, ProductionCommand::Map));
    if to_the_map && navigation.current().is_some() {
        navigation.close();
    }
}

/// Collect the completed page read, refusing a stale completion: the page
/// must still be open, and the session must still show the observation the
/// read captured.
fn collect_wiki_page(
    identity: WikiReadIdentity,
    navigation: Res<WikiNavigation>,
    mut fetch: ResMut<WikiFetchState>,
    mut installed: ResMut<InstalledWikiPage>,
) {
    // A poll is no change. The panel repaints when the fetch state changes,
    // and a repaint despawns every chip and control, so a poll that marked
    // the state changed would replace them each frame and no press could meet
    // its release on one entity. Only a finished read writes the state.
    let done = match fetch.bypass_change_detection() {
        WikiFetchState::InFlight { task, .. } => {
            tasks::block_on(bevy::tasks::futures_lite::future::poll_once(task))
        }
        WikiFetchState::Idle | WikiFetchState::Failed { .. } => return,
    };
    let Some(done) = done else {
        return;
    };
    let WikiFetchState::InFlight {
        target, request, ..
    } = std::mem::take(&mut *fetch)
    else {
        return;
    };
    let still_open =
        navigation.current() == Some(&target) && identity.observation_still_open(&request);
    if !still_open {
        // A stale completion never installs; the driver re-serves the page
        // the player still has open.
        return;
    }
    match done {
        Ok(read) => *installed = InstalledWikiPage(Some(read)),
        Err(error) => *fetch = WikiFetchState::Failed { request, error },
    }
}

/// Apply admitted page controls to the navigation.
fn apply_wiki_controls(
    mut requests: MessageReader<WikiControl>,
    mut requested: MessageReader<WikiPageRequested>,
    mut navigation: ResMut<WikiNavigation>,
) {
    for control in requests.read() {
        match control {
            WikiControl::Link(target) => navigation.open(target.clone()),
            WikiControl::Back => {
                navigation.go_back();
            }
            WikiControl::Forward => {
                navigation.go_forward();
            }
            WikiControl::Close => navigation.close(),
        }
    }
    for open in requested.read() {
        navigation.open(open.target.clone());
    }
}

/// Escape closes the page that is open, before any other owner of the key reads it: the game's menu is one more
/// press away.
fn escape_closes_the_page(
    keys: Res<ButtonInput<KeyCode>>,
    navigation: Res<WikiNavigation>,
    position: Navigation,
    mut claimed: ResMut<ObserverKeyboardClaim>,
    mut controls: MessageWriter<WikiControl>,
) {
    if keys.just_pressed(KeyCode::Escape)
        && !claimed.claimed(KeyCode::Escape)
        && position.popover().and_then(PopoverKind::of).is_none()
        && !position.touring()
        && page_visible(&navigation, position.snapshot())
    {
        claimed.claim(KeyCode::Escape);
        controls.write(WikiControl::Close);
    }
}

/// Repaint the page panel from the installed read and navigation.
#[allow(clippy::too_many_arguments, reason = "system parameters")]
fn repaint_wiki_page(
    mut commands: Commands,
    identity: WikiReadIdentity,
    navigation: Res<WikiNavigation>,
    fetch: Res<WikiFetchState>,
    installed: Res<InstalledWikiPage>,
    dispatch: Option<Res<Dispatch>>,
    ui: Option<Res<ObserverUiState>>,
    position: Navigation,
    zones: Query<(Entity, &WikiZone)>,
    mut panels: Query<&mut Node, With<WikiPlacesPanel>>,
    mut roots: Query<&mut Visibility, With<WikiPageRoot>>,
    mut bodies: Query<&mut ScrollPosition, With<WikiPageBody>>,
    mut shown: Local<Option<WikiPageTarget>>,
    mut painted_reader: Local<Option<ArticleReader>>,
    #[cfg(feature = "local-narration")] mut reprint: Local<Reprint>,
) {
    let visible = page_visible(&navigation, position.snapshot());
    let (Ok(mut root), Ok(mut scroll)) = (roots.single_mut(), bodies.single_mut()) else {
        return;
    };
    start_new_page_at_top(&mut shown, navigation.current(), &mut scroll);
    if !visible {
        root.set_if_neq(Visibility::Hidden);
        return;
    }
    let became_visible = *root != Visibility::Visible;
    root.set_if_neq(Visibility::Visible);
    let reader = installed.0.as_ref().and_then(|page| {
        if page.request.subject.kind() != ArchiveSubjectKind::Organization
            || page.request != identity.page_request(navigation.current()?)?
        {
            return None;
        }
        let session = identity.session.as_ref()?;
        let view = identity.organizer.as_ref()?.story_view(session)?;
        Some(ArticleReader {
            actor: view.actor_id,
            authority: view.authority_id,
            generation: session.context().generation,
        })
    });
    #[cfg(feature = "local-narration")]
    let arrived = reprint.collect();
    #[cfg(not(feature = "local-narration"))]
    let arrived = false;
    // Rebuilding a zone despawns and respawns its nodes, so an unchanged
    // frame must not paint at all.
    if !(became_visible
        || *painted_reader != reader
        || arrived
        || navigation.is_changed()
        || fetch.is_changed()
        || installed.is_changed()
        || dispatch.as_ref().is_some_and(DetectChanges::is_changed)
        || ui.as_ref().is_some_and(DetectChanges::is_changed)
        || position.is_changed())
    {
        return;
    }
    let Some(target) = navigation.current() else {
        return;
    };
    let focus_context = identity.session.as_ref().map(|session| session.context());
    let Some(zones) = wiki_zones(&zones) else {
        return;
    };
    let events = reader.and_then(|who| stoppages(installed.0.as_ref()?, who.actor));
    let report = dispatch.as_deref();
    #[cfg(feature = "local-narration")]
    let report = {
        let source = reader.and_then(|who| {
            let session = identity.session.as_deref()?;
            if session.viewed_tick >= session.durable_tick || !dispatch::enabled() {
                return None;
            }
            let latest = most_recent_reports(events.as_deref()?);
            let [original] = latest else {
                return None;
            };
            Source::from_archive(
                TurnOnScreen::of(session, identity.frame.as_deref()?)?,
                &installed.0.as_ref()?.request,
                who.actor,
                who.authority,
                original,
            )
        });
        reprint.select(source).or(report)
    };
    let sections = strike_sections(events.unwrap_or_default());
    let page = PaintedFrom {
        navigation: &navigation,
        fetch: &fetch,
        installed: &installed,
        dispatch: report,
        events: sections.each_ref().map(Vec::as_slice),
        unread: identity.unread(target, &fetch),
        known: identity.known(),
    };
    paint_wiki_zones(&mut commands, &zones, &mut panels, &page, focus_context);
    *painted_reader = reader;
}

/// A newly opened page starts at the top: a page a link opens, a page Back or Forward steps
/// to, and a page opened again after it was closed. A repaint of the page already shown, and a
/// page that a menu only covered, keep the reader's place.
fn start_new_page_at_top(
    shown: &mut Option<WikiPageTarget>,
    current: Option<&WikiPageTarget>,
    scroll: &mut Mut<ScrollPosition>,
) {
    if shown.as_ref() == current {
        return;
    }
    *shown = current.cloned();
    // A write marks the component changed, so the top is written only when the page is not there.
    if scroll.0 != Vec2::ZERO {
        scroll.0 = Vec2::ZERO;
    }
}

/// The six zones the painted panel carries, once every one exists.
struct WikiZones {
    title: Entity,
    question: Entity,
    status: Entity,
    cards: Entity,
    places: Entity,
    actions: Entity,
}

/// Resolve each zone entity, refusing a panel that is missing any of them.
fn wiki_zones(zones: &Query<(Entity, &WikiZone)>) -> Option<WikiZones> {
    let mut title = None;
    let mut question = None;
    let mut status = None;
    let mut cards = None;
    let mut places = None;
    let mut actions = None;
    for (entity, zone) in zones {
        match zone {
            WikiZone::Title => title = Some(entity),
            WikiZone::Question => question = Some(entity),
            WikiZone::Status => status = Some(entity),
            WikiZone::Cards => cards = Some(entity),
            WikiZone::Places => places = Some(entity),
            WikiZone::Actions => actions = Some(entity),
        }
    }
    Some(WikiZones {
        title: title?,
        question: question?,
        status: status?,
        cards: cards?,
        places: places?,
        actions: actions?,
    })
}

/// Fill every zone from the installed read and the still-open page.
fn paint_wiki_zones(
    commands: &mut Commands,
    zones: &WikiZones,
    panels: &mut Query<&mut Node, With<WikiPlacesPanel>>,
    page: &PaintedFrom,
    focus_context: Option<ObservationContext>,
) {
    let PaintedFrom {
        navigation,
        fetch,
        installed,
        dispatch,
        events,
        unread,
        known,
    } = *page;
    let Some(target) = navigation.current() else {
        return;
    };
    // Only the read that answers the still-open page may paint.
    let read = installed
        .0
        .as_ref()
        .filter(|read| read.request.subject == *target.subject());
    let retained = read
        .and_then(|read| read.archive.as_ref())
        .and_then(dossier::retained_page);

    let title_text = page_title(target, retained.map(|page| page.title.as_str()));
    let title = set_line(
        commands,
        zones.title,
        title_text.clone(),
        palette::BONE,
        24.0,
        ObserverFontRole::Display,
    );
    if let Some(names) = read.and_then(|read| known.subject(&read.request)) {
        commands.entity(title).insert(named::on_dark(names));
    }

    // The question line: the retained page's own question, else the honest line while that
    // page is still being read, else the question of the page's kind. The page says that it
    // is being read only while a read is under way.
    let being_read = match (read, unread) {
        (None, UnreadPage::BeingRead(shown)) => Some(shown),
        (Some(_), _) | (None, UnreadPage::Idle) => None,
    };
    let kind = target.subject().kind();
    let question_text = match retained {
        Some(page) => page.question.as_str(),
        None if being_read.is_some() && kind.retained() => ARCHIVE_BEING_READ,
        None => page_question(kind),
    }
    .to_owned();
    set_line(
        commands,
        zones.question,
        question_text,
        palette::GOLD,
        13.0,
        ObserverFontRole::Body,
    );

    let status_segments = wiki_status_segments(read, fetch);
    set_segments(commands, zones.status, &status_segments);

    // With no read and none under way, the status line says what the page waits for or why
    // its read failed, and the cards zone says nothing.
    let card_rows = match (read, being_read) {
        (Some(page), _) => {
            let mut history = Vec::new();
            for acts in events {
                if let Some(rows) = stoppage_history(&page.request, acts, dispatch) {
                    history.extend(rows);
                }
            }
            history.extend(wiki_card_rows(read, &title_text));
            history
        }
        (None, Some(shown)) => unread_page_rows(target, &title_text, shown),
        (None, None) => Vec::new(),
    };
    set_segment_rows(commands, zones.cards, &card_rows, known);

    let links = current_page_links(navigation, installed);
    paint_wiki_places(commands, zones.places, links, focus_context.clone());
    for mut panel in panels.iter_mut() {
        panel.display = if links.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
    }

    paint_wiki_controls(commands, zones.actions, navigation, focus_context);
}

fn stoppages(read: &WikiPageRead, actor: u64) -> Option<Vec<OrganizerStoppageEvidence>> {
    let request = &read.request;
    if request.subject.kind() != ArchiveSubjectKind::Organization
        || request.visibility != ObserverVisibility::KnownPreview
    {
        return None;
    }
    let scope = committed_scope(request).ok()?;
    let archive = read.archive.as_ref()?;
    if archive.subject != request.subject {
        return None;
    }
    archive.organizer_stoppages(&scope, actor)
}

/// Each subject keeps its own overview, dates and citations. Never pair acts across subjects.
fn strike_sections(events: Vec<OrganizerStoppageEvidence>) -> [Vec<OrganizerStoppageEvidence>; 2] {
    let (rent, work) = events.into_iter().partition(|event| event.action.is_rent());
    [work, rent]
}

/// Grant keys make the timeline stable but cannot order two acts in one period.
fn most_recent_reports(events: &[OrganizerStoppageEvidence]) -> &[OrganizerStoppageEvidence] {
    let Some(last) = events.last() else {
        return &[];
    };
    let start = events.partition_point(|event| event.observed_period < last.observed_period);
    &events[start..]
}

fn record_summary(events: &[OrganizerStoppageEvidence], rent: bool) -> String {
    use babylon_persistence::OrganizerStoppage::{Called, RentCalled};

    let calls = events
        .iter()
        .filter(|event| matches!(event.action, Called | RentCalled))
        .count();
    let other = events.len() - calls;
    let call = if calls == 1 { "call" } else { "calls" };
    if rent {
        return format!(
            "Calls for a rent strike · {calls}\nDecisions to end a rent strike · {other}"
        );
    }
    let term = if other == 1 {
        "withdrawal"
    } else {
        "withdrawals"
    };
    format!("The reports on this page record {calls} {call} and {other} {term}.")
}

/// A bounded, dated account of the organization's own calls. Never join a withdrawal
/// to a particular call without evidence of that link, or infer current participation.
pub(crate) fn stoppage_history(
    request: &CardRequest,
    events: &[OrganizerStoppageEvidence],
    report: Option<&Dispatch>,
) -> Option<Vec<Vec<DossierSegment>>> {
    let last = events.last()?;
    let lead = match most_recent_reports(events) {
        [one] => report
            .and_then(|story| story.for_article(request, &one.grant_key))
            .unwrap_or_else(|| dispatch::account(one.action).to_owned()),
        group => format!(
            "Organizers reported {} actions this period. Their order is unknown.",
            group.len()
        ),
    };
    let rent = last.action.is_rent();
    let (title, limit, history) = if rent {
        (
            "Rent strikes",
            "These acts do not tell us who withheld rent or what the landlord did.",
            "History of reported rent strikes",
        )
    } else {
        (
            "Stoppage calls",
            "The call record alone does not tell us who stopped work.",
            "History of reported calls",
        )
    };
    let mut rows = vec![
        line(
            format!("{title} · Period {}", last.observed_period),
            DossierTone::Gold,
        ),
        line(lead, DossierTone::Bone),
        line(limit, DossierTone::BoneDim),
        line(history, DossierTone::Gold),
        line(record_summary(events, rent), DossierTone::Bone),
        line("Original reports and sources", DossierTone::Gold),
    ];
    for event in events {
        rows.push(line(
            format!(
                "Period {} · {}",
                event.observed_period,
                dispatch::account(event.action)
            ),
            DossierTone::Bone,
        ));
        rows.push(line(
            format!(
                "Learned in period {} · Archive revision {} · {} · {}",
                event.acquired_period,
                event.published_period,
                event.citation.source_id(),
                event.citation.locator()
            ),
            DossierTone::Dim,
        ));
    }
    Some(rows)
}

/// The status zone: the named view with dual-tick honesty, or the read's
/// own failure or waiting state.
fn wiki_status_segments(
    read: Option<&WikiPageRead>,
    fetch: &WikiFetchState,
) -> Vec<DossierSegment> {
    if let WikiFetchState::Failed { error, .. } = fetch {
        return vec![DossierSegment {
            text: error.to_string(),
            tone: DossierTone::Crimson,
        }];
    }
    let Some(read) = read else {
        return vec![DossierSegment {
            text: "Waiting for the committed observation.".into(),
            tone: DossierTone::BoneDim,
        }];
    };
    let view = match read.request.visibility {
        ObserverVisibility::FullObserver => "full observer view",
        ObserverVisibility::KnownPreview => "known-only view",
    };
    let mut segments = vec![DossierSegment {
        text: format!("{view} · committed period {}", read.request.tick),
        tone: DossierTone::BoneDim,
    }];
    // A page of a live kind reads no Archive, so its status is its view and its period.
    let Some(archive) = &read.archive else {
        return segments;
    };
    match &archive.state {
        ArchiveDossierState::Ready {
            verified_through_tick,
            ..
        } => segments.push(DossierSegment {
            text: format!(
                " · Archive verified through {verified_through_tick} of durable {}",
                archive.durable_tick
            ),
            tone: DossierTone::Gold,
        }),
        ArchiveDossierState::Pending { .. } => segments.push(DossierSegment {
            text: " · Archive processing is pending".into(),
            tone: DossierTone::Crimson,
        }),
        // An Archive with no page of the subject is an ordinary answer, not a fault: the
        // page still has its own text and its cards.
        ArchiveDossierState::Unavailable(reason) => segments.push(DossierSegment {
            text: format!(" · {}", dossier::unavailable_label(*reason)),
            tone: DossierTone::BoneDim,
        }),
    }
    segments
}

/// One row of one segment.
fn line(text: impl Into<String>, tone: DossierTone) -> Vec<DossierSegment> {
    vec![DossierSegment {
        text: text.into(),
        tone,
    }]
}

/// The cards zone of a page whose read is under way: the page's own text up to its first
/// card, and under it the line that says the page is being read.
///
/// A template renders from the title, the view and the period alone, so this text needs no
/// card fact and shows at once. Text after the first card leads to a card that is not read
/// yet, so it waits for the read. With no observation to write the text for, and where the
/// template fails, the line stands alone: the read's own paint names a template's fault.
fn unread_page_rows(
    target: &WikiPageTarget,
    title: &str,
    shown: Option<ObservationShown>,
) -> Vec<Vec<DossierSegment>> {
    let subject = target.subject();
    let blocks = shown
        .and_then(|shown| {
            let page = template::PageContext {
                title: title.to_owned(),
                visibility: shown.visibility,
                period: shown.period,
                subject_id: subject.id().to_owned(),
            };
            template::render(subject.kind(), &page).ok()
        })
        .unwrap_or_default();
    let mut rows: Vec<Vec<DossierSegment>> = blocks
        .into_iter()
        .map_while(|block| match block {
            PageBlock::Text(text) => Some(line(text, DossierTone::Bone)),
            PageBlock::Card(_) | PageBlock::FullViewCard(_) => None,
        })
        .collect();
    rows.push(line(READ_IN_FLIGHT, DossierTone::BoneDim));
    rows
}

/// One part of a page as the panel paints it, in page order.
enum PagePart<'a> {
    /// A paragraph of baseline text.
    Text(String),
    /// A card with the outcome its read produced.
    Card(&'a CardSpec, &'a CardOutcome),
}

/// The cards zone: the page kind's baseline text with each card's rows in its
/// place (PER-413), and one line that cites the read of every card. A kind the
/// registry serves no card names the gap after its text instead of rendering
/// an empty zone. A template that fails names the failure and the cards follow
/// in registry order, so a template fault never hides a card.
fn wiki_card_rows(read: Option<&WikiPageRead>, title: &str) -> Vec<Vec<DossierSegment>> {
    let Some(read) = read else {
        return vec![line(READ_IN_FLIGHT, DossierTone::BoneDim)];
    };
    let page = template::PageContext {
        title: title.to_owned(),
        visibility: read.request.visibility,
        period: read.request.tick,
        subject_id: read.request.subject.id().to_owned(),
    };
    let mut card_rows: Vec<Vec<DossierSegment>> = Vec::new();
    let blocks = template::render(read.request.subject.kind(), &page).unwrap_or_else(|error| {
        card_rows.push(line(error.to_string(), DossierTone::Crimson));
        read.cards
            .iter()
            .map(|(spec, _)| PageBlock::Card(spec.kind.as_str()))
            .collect()
    });
    let parts = page_parts(read, blocks);
    let mut stated: Vec<&CardOutcome> = Vec::new();
    for part in &parts {
        match part {
            PagePart::Text(text) => card_rows.push(line(text.as_str(), DossierTone::Bone)),
            PagePart::Card(spec, outcome) => {
                card_part_rows(&mut card_rows, &mut stated, &parts, spec, outcome);
            }
        }
    }
    // Every card of a page reads the page's one request, so one line cites them all, but for a card
    // that reads a published count. A page that read no other card cites none.
    let kinds = parts.iter().filter_map(|part| match part {
        PagePart::Card(spec, _) => Some(spec.kind),
        PagePart::Text(_) => None,
    });
    if let Some(cited) = cited_by(kinds) {
        card_rows.push(line(
            format!("{cited}{}", card::citation(&read.request)),
            DossierTone::BoneDim,
        ));
    }
    // A page with baseline text is not empty; only a page with nothing at
    // all names the gap.
    if card_rows.is_empty() {
        card_rows.push(line(NO_CARDS_YET, DossierTone::BoneDim));
    }
    card_rows
}

/// What opens the line that cites the page's read, for the cards it shows: none where no card reads the period.
fn cited_by(kinds: impl Iterator<Item = CardKindId>) -> Option<&'static str> {
    let published = [
        super::cards::county_land::KIND,
        super::cards::county_industries::KIND,
    ];
    let (dated, reading): (Vec<_>, Vec<_>) = kinds.partition(|kind| published.contains(kind));
    match (dated.is_empty(), reading.is_empty()) {
        (_, true) => None,
        (true, false) => Some(CITED),
        (false, false) => Some(CITED_OTHERS),
    }
}

/// The parts the panel paints, from the template's blocks and the read's outcomes.
fn page_parts(read: &WikiPageRead, blocks: Vec<PageBlock>) -> Vec<PagePart<'_>> {
    let card_of = |name: &str| {
        read.cards
            .iter()
            .find(|(spec, _)| spec.kind.as_str() == name)
            .map(|(spec, outcome)| (*spec, outcome))
    };
    blocks
        .into_iter()
        .filter_map(|block| match block {
            PageBlock::Text(text) => Some(PagePart::Text(text)),
            PageBlock::Card(name) => {
                card_of(name).map(|(spec, outcome)| PagePart::Card(spec, outcome))
            }
            PageBlock::FullViewCard(name) => card_of(name)
                .filter(|(_, outcome)| !left_to_the_text(read.request.visibility, outcome))
                .map(|(spec, outcome)| PagePart::Card(spec, outcome)),
        })
        .collect()
}

/// Whether the known-only page leaves out a card that its template keeps for the full view.
///
/// The template's own text states that limit once, so the card's heading and its refusal
/// would only repeat it. The page's view and the card's outcome decide this, and nothing of
/// the full view is read. A card that holds rows is always painted.
#[must_use]
const fn left_to_the_text(visibility: ObserverVisibility, outcome: &CardOutcome) -> bool {
    matches!(visibility, ObserverVisibility::KnownPreview)
        && !matches!(outcome, CardOutcome::Rows(_))
}

/// One card's rows: its question and its outcome. A missing reason or a refusal that an
/// earlier card on the page already stated is not repeated: the first card that states it
/// also says how many other cards it stands for, so no absence is hidden.
fn card_part_rows<'a>(
    card_rows: &mut Vec<Vec<DossierSegment>>,
    stated: &mut Vec<&'a CardOutcome>,
    parts: &[PagePart<'a>],
    spec: &CardSpec,
    outcome: &'a CardOutcome,
) {
    let (why, tone) = match outcome {
        CardOutcome::Rows(rows) => {
            card_rows.push(line(spec.question, DossierTone::Gold));
            card_rows.extend(rows.iter().cloned());
            return;
        }
        CardOutcome::Missing(why) => (why, DossierTone::BoneDim),
        CardOutcome::Refused(why) => (why, DossierTone::Crimson),
    };
    if stated.contains(&outcome) {
        return;
    }
    stated.push(outcome);
    card_rows.push(line(spec.question, DossierTone::Gold));
    card_rows.push(line(why.as_str(), tone));
    let others = parts
        .iter()
        .filter(|part| matches!(part, PagePart::Card(_, other) if *other == outcome))
        .count()
        - 1;
    if others > 0 {
        let cards = if others == 1 { "card" } else { "cards" };
        card_rows.push(line(
            format!("The same holds for {others} other {cards} on this page."),
            DossierTone::BoneDim,
        ));
    }
}

/// The page's subject links, when the installed read is the still-open page.
#[must_use]
fn current_page_links<'a>(
    navigation: &WikiNavigation,
    installed: &'a InstalledWikiPage,
) -> &'a [ArchiveDossierLink] {
    let Some(target) = navigation.current() else {
        return &[];
    };
    installed
        .0
        .as_ref()
        .filter(|read| read.request.subject == *target.subject())
        .and_then(|read| read.archive.as_ref())
        .and_then(dossier::retained_page)
        .map_or(&[], |page| page.links.as_slice())
}

/// A retained link the page may open; an unknown link stays visible but inert.
#[must_use]
const fn link_navigable(state: ArchiveLinkedPageState) -> bool {
    matches!(
        state,
        ArchiveLinkedPageState::KnownReady | ArchiveLinkedPageState::KnownPending
    )
}

/// The page target of one retained link, or `None` when its identity cannot
/// be constructed; rendering never panics over a link.
#[must_use]
fn chip_target(link: &ArchiveDossierLink) -> Option<WikiPageTarget> {
    WikiPageTarget::new(
        link.target.kind(),
        link.target.id().to_owned(),
        link.retained_label.clone(),
    )
}

/// The places zone: one fog-safe chip per retained link.
fn paint_wiki_places(
    commands: &mut Commands,
    places: Entity,
    links: &[ArchiveDossierLink],
    focus_context: Option<ObservationContext>,
) {
    commands.entity(places).despawn_related::<Children>();
    for link in links {
        let Some(target) = chip_target(link) else {
            continue;
        };
        let chip_text = link.retained_label.clone().unwrap_or_else(|| {
            babylon_persistence::fog_chip(link.target.kind().as_str(), link.target.id())
        });
        commands.entity(places).with_child((
            Text::new(chip_text),
            TextColor(palette::BONE),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            Node {
                padding: UiRect::horizontal(px(8)),
                border: UiRect::all(px(1)),
                ..default()
            },
            BorderColor::all(palette::GOLD.with_alpha(0.5)),
            ObserverFontRole::Body,
            DeclaredSurface::new(WIKI_SURFACE),
            WikiLinkNode { target },
            ObserverFocusTarget::action(focus_context.clone()),
        ));
    }
}

/// The actions zone: history controls, dimmed when unreachable.
fn paint_wiki_controls(
    commands: &mut Commands,
    actions: Entity,
    navigation: &WikiNavigation,
    focus_context: Option<ObservationContext>,
) {
    let controls = [
        ("Back", navigation.can_go_back(), WikiControl::Back),
        ("Forward", navigation.can_go_forward(), WikiControl::Forward),
        ("Close", true, WikiControl::Close),
    ];
    commands.entity(actions).despawn_related::<Children>();
    for (label, enabled, control) in controls {
        commands.entity(actions).with_child((
            Text::new(label),
            TextColor(if enabled {
                palette::BONE
            } else {
                palette::BONE.with_alpha(0.4)
            }),
            TextFont {
                font_size: FontSize::Px(12.0),
                ..default()
            },
            Node {
                padding: UiRect::axes(px(14), px(5)),
                border: UiRect::all(px(2)),
                ..default()
            },
            BorderColor::all(palette::GOLD.with_alpha(0.5)),
            ObserverFontRole::Display,
            DeclaredSurface::new(WIKI_SURFACE),
            WikiControlNode { control },
            ObserverFocusTarget::action(focus_context.clone()),
        ));
    }
}

// ---- Panel chrome ----

fn wiki_gold_rule() -> impl Bundle {
    (
        Node {
            width: percent(100),
            height: px(1),
            ..default()
        },
        BackgroundColor(palette::GOLD.with_alpha(0.25)),
    )
}

fn wiki_section_header(text: &str) -> impl Bundle {
    (
        Text::new(text),
        TextColor(palette::GOLD),
        TextFont {
            font_size: FontSize::Px(11.0),
            ..default()
        },
        ObserverFontRole::Body,
        DeclaredSurface::new(WIKI_SURFACE),
    )
}

/// Rebuild one zone entity's content from toned segments.
fn set_segments(commands: &mut Commands, zone: Entity, segments: &[DossierSegment]) {
    commands.entity(zone).despawn_related::<Children>();
    for segment in segments {
        commands.entity(zone).with_child((
            TextSpan::new(segment.text.clone()),
            TextColor(dossier_card::tone_color(segment.tone)),
            TextFont {
                font_size: FontSize::Px(14.0),
                ..default()
            },
            ObserverFontRole::Body,
            DeclaredSurface::new(WIKI_SURFACE),
        ));
    }
}

/// Rebuild one zone entity as a single styled line, and return the line.
fn set_line(
    commands: &mut Commands,
    zone: Entity,
    text: String,
    color: Color,
    font_size: f32,
    font_role: ObserverFontRole,
) -> Entity {
    commands.entity(zone).despawn_related::<Children>();
    commands
        .spawn((
            TextSpan::new(text),
            TextColor(color),
            TextFont {
                font_size: FontSize::Px(font_size),
                ..default()
            },
            font_role,
            DeclaredSurface::new(WIKI_SURFACE),
            ChildOf(zone),
        ))
        .id()
}

/// The face of the cards zone: the body face, Source Sans 3.
///
/// The zone holds prose, names and figures together: the page's baseline text, a county's
/// Wikipedia text and its credit, and card rows that name companies and places. The exact
/// face, Bevy's Fira Mono subset, holds U+0020 to U+007E only and draws an empty box for an
/// en dash, a curly quotation mark, an accented letter or an arrow. The body face holds every
/// character of every page text. A test in this file reads the shipped faces and fails when a
/// page text holds a character that the face of its zone lacks.
const CARDS_FACE: ObserverFontRole = ObserverFontRole::Body;

/// Rebuild one zone entity's children as one multi-segment row per entry.
///
/// A name that the view on screen knows picks what it names. Any other name is plain words.
fn set_segment_rows(
    commands: &mut Commands,
    zone: Entity,
    rows: &[Vec<DossierSegment>],
    known: Known,
) {
    commands.entity(zone).despawn_related::<Children>().insert((
        Node {
            width: percent(100),
            min_width: px(0),
            max_width: percent(100),
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            row_gap: px(12),
            ..default()
        },
        TextLayout::linebreak(LineBreak::WordOrCharacter),
    ));
    for row in rows {
        commands.entity(zone).with_children(|parent| {
            parent
                .spawn((
                    Text::new(""),
                    TextFont {
                        font_size: FontSize::Px(14.0),
                        ..default()
                    },
                    TextLayout::linebreak(LineBreak::WordOrCharacter),
                    Node {
                        width: percent(100),
                        min_width: px(0),
                        max_width: percent(100),
                        flex_shrink: 0.0,
                        ..default()
                    },
                    CARDS_FACE,
                    DeclaredSurface::new(WIKI_SURFACE),
                ))
                .with_children(|text| {
                    for segment in row {
                        let mut words = text.spawn((
                            TextSpan::new(segment.text.clone()),
                            TextColor(dossier_card::tone_color(segment.tone)),
                            TextFont {
                                font_size: FontSize::Px(if segment.tone == DossierTone::Dim {
                                    11.0
                                } else {
                                    14.0
                                }),
                                ..default()
                            },
                            CARDS_FACE,
                            DeclaredSurface::new(WIKI_SURFACE),
                        ));
                        if let Some(names) = names_of(segment, known) {
                            words.insert(named::on_dark(names));
                        }
                    }
                });
        });
    }
}

fn names_of(segment: &DossierSegment, known: Known) -> Option<Names> {
    match segment.tone {
        DossierTone::Name(named) => known.names(named),
        _ => None,
    }
}

/// The control one admitted row stands for. A row that is not currently
/// eligible emits nothing, exactly as its own keyboard activation refuses.
#[must_use]
fn admitted_control(
    entity: Entity,
    controls: &Query<(&WikiControlNode, &ObserverFocusTarget)>,
    links: &Query<(&WikiLinkNode, &ObserverFocusTarget)>,
) -> Option<WikiControl> {
    if let Ok((node, target)) = controls.get(entity) {
        return target.available.then(|| node.control.clone());
    }
    let (node, target) = links.get(entity).ok()?;
    target
        .available
        .then(|| WikiControl::Link(node.target.clone()))
}

/// Focused activation of one page control emits its message.
fn wiki_control_activate(
    event: On<ObserverKeyboardActivate>,
    controls: Query<(&WikiControlNode, &ObserverFocusTarget)>,
    links: Query<(&WikiLinkNode, &ObserverFocusTarget)>,
    mut writer: MessageWriter<WikiControl>,
) {
    if let Some(control) = admitted_control(event.entity, &controls, &links) {
        writer.write(control);
    }
}

/// A pointer click on one page control emits the same message as its
/// keyboard activation.
fn wiki_control_click(
    click: On<PointerClick>,
    controls: Query<(&WikiControlNode, &ObserverFocusTarget)>,
    links: Query<(&WikiLinkNode, &ObserverFocusTarget)>,
    mut writer: MessageWriter<WikiControl>,
) {
    if let Some(control) = admitted_control(click.entity, &controls, &links) {
        writer.write(control);
    }
}

/// Whether one history control can act on the current navigation.
#[must_use]
fn control_reachable(control: &WikiControl, navigation: &WikiNavigation) -> bool {
    match control {
        WikiControl::Back => navigation.can_go_back(),
        WikiControl::Forward => navigation.can_go_forward(),
        WikiControl::Close => true,
        // A subject link is its own chip node and never a history control.
        WikiControl::Link(_) => false,
    }
}

type WikiFocusOwners = Or<(With<WikiControlNode>, With<WikiLinkNode>)>;

/// Admit the panel's rows exactly while the page is showing: a history step
/// needs its history, close is always there, and a subject chip needs a link
/// the installed page publishes as navigable. An unknown chip stays visible
/// but never becomes focusable.
fn wiki_focus_eligibility(
    navigation: Res<WikiNavigation>,
    fetch: Res<WikiFetchState>,
    installed: Res<InstalledWikiPage>,
    ui: Option<Res<ObserverUiState>>,
    position: Navigation,
    mut targets: Query<
        (
            &mut ObserverFocusTarget,
            Option<&WikiControlNode>,
            Option<&WikiLinkNode>,
        ),
        WikiFocusOwners,
    >,
) {
    if !(navigation.is_changed()
        || fetch.is_changed()
        || installed.is_changed()
        || ui.as_ref().is_some_and(DetectChanges::is_changed)
        || position.is_changed()
        || targets.iter_mut().any(|(target, _, _)| target.is_changed()))
    {
        return;
    }
    let visible = page_visible(&navigation, position.snapshot());
    let links = current_page_links(&navigation, &installed);
    for (mut target, control, link) in &mut targets {
        let mut next = target.clone();
        next.available = visible
            && match (control, link) {
                (Some(control), _) => control_reachable(&control.control, &navigation),
                (None, Some(link)) => links.iter().any(|candidate| {
                    link_navigable(candidate.target_state)
                        && candidate.target == *link.target.subject()
                }),
                (None, None) => false,
            };
        target.set_if_neq(next);
    }
}

/// `Startup`: spawn the centered wiki panel with every zone present but
/// empty; the repaint fills zones from resources.
fn spawn_wiki_page(mut commands: Commands) {
    let zone = |kind: WikiZone| (kind, DeclaredSurface::new(WIKI_SURFACE));
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(25),
                right: percent(25),
                top: px(24),
                bottom: px(24),
                flex_direction: FlexDirection::Column,
                row_gap: px(12),
                padding: UiRect::all(px(24)),
                ..default()
            },
            // Opaque: the page covers the map and the dossier, and their text
            // must not show through its own.
            crate::ui::plate(),
            ZIndex(25),
            Visibility::Hidden,
            DeclaredSurface::new(WIKI_SURFACE),
            WikiPageRoot,
            TabGroup::new(21),
        ))
        .with_children(|panel| {
            panel.spawn((
                Node {
                    flex_direction: FlexDirection::Row,
                    column_gap: px(8.0),
                    flex_shrink: 0.0,
                    ..default()
                },
                zone(WikiZone::Actions),
            ));
            panel.spawn(wiki_gold_rule());
            panel
                .spawn((
                    card_table::scrolling(card_table::filling(card_table::file(12.0))),
                    DeclaredSurface::new(WIKI_SURFACE),
                    WikiPageBody,
                ))
                .with_children(spawn_page_body);
        });
}

/// The zones of the page itself, which scroll under its controls.
fn spawn_page_body(page: &mut ChildSpawnerCommands) {
    let zone = |kind: WikiZone| (kind, DeclaredSurface::new(WIKI_SURFACE));
    page.spawn((
        Text::new(""),
        TextColor(palette::BONE),
        TextFont {
            font_size: FontSize::Px(24.0),
            ..default()
        },
        ObserverFontRole::Display,
        zone(WikiZone::Title),
        ObserverFocusTarget::reading(None),
    ));
    page.spawn((
        Text::new(""),
        TextColor(palette::GOLD),
        TextFont {
            font_size: FontSize::Px(13.0),
            ..default()
        },
        ObserverFontRole::Body,
        zone(WikiZone::Question),
    ));
    page.spawn((
        Text::new(""),
        TextFont::default(),
        ObserverFontRole::Body,
        zone(WikiZone::Status),
    ));
    page.spawn(wiki_gold_rule());
    page.spawn(wiki_section_header("C A R D S"));
    page.spawn((
        Text::new(""),
        TextFont::default(),
        CARDS_FACE,
        zone(WikiZone::Cards),
    ));
    page.spawn((
        Node {
            display: Display::None,
            flex_direction: FlexDirection::Column,
            row_gap: px(12.0),
            flex_shrink: 0.0,
            ..default()
        },
        DeclaredSurface::new(WIKI_SURFACE),
        WikiPlacesPanel,
    ))
    .with_children(|places| {
        places.spawn(wiki_gold_rule());
        places.spawn(wiki_section_header("S U B J E C T S"));
        places.spawn((
            Node {
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                column_gap: px(6.0),
                row_gap: px(6.0),
                ..default()
            },
            zone(WikiZone::Places),
        ));
    });
}

/// The shown page panel, as the world behind it meets it.
///
/// The page lies over the map. The map's navigator reads the wheel and the mouse buttons
/// directly, so it asks this before it takes a gesture: the wheel that scrolls a page, and a
/// drag that starts on one, must not reach the map behind it.
#[derive(SystemParam)]
pub(crate) struct WikiPageCover<'w, 's> {
    panels: Query<
        'w,
        's,
        (
            &'static Visibility,
            &'static ComputedNode,
            &'static UiGlobalTransform,
        ),
        With<WikiPageRoot>,
    >,
}

impl WikiPageCover<'_, '_> {
    /// Whether the shown page covers this point of the window, in physical pixels.
    #[must_use]
    pub(crate) fn contains(&self, point: Vec2) -> bool {
        self.panels.iter().any(|(visibility, node, transform)| {
            // The panel has no parent, so its own visibility is the whole answer.
            *visibility == Visibility::Visible
                && node.size().min_element() > 0.0
                && node.contains_point(*transform, point)
        })
    }
}

/// Whether the shell's page conditions allow the panel to show at all.
#[must_use]
fn page_conditions_open(position: NavigationSnapshot) -> bool {
    position.world_live() && position.shows_dossier()
}

/// The page panel's visibility policy.
fn page_visible(navigation: &WikiNavigation, position: NavigationSnapshot) -> bool {
    navigation.current().is_some() && page_conditions_open(position)
}

/// Wires the wiki page view into an `App`.
pub struct WikiPlugin;

impl Plugin for WikiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WikiNavigation>()
            .init_resource::<InstalledWikiPage>()
            .init_resource::<WikiFetchState>()
            .init_resource::<Dispatch>()
            .init_resource::<ObserverKeyboardClaim>()
            .add_message::<WikiControl>()
            .add_message::<ProductionCommand>()
            .add_systems(Startup, spawn_wiki_page)
            .add_systems(
                Update,
                (
                    close_hidden_wiki_page,
                    close_page_on_the_way_to_the_map,
                    drop_page_of_another_view,
                    drive_wiki_page,
                    collect_wiki_page,
                    apply_wiki_controls,
                    retire_wiki_disclosures,
                    dispatch::refresh,
                    repaint_wiki_page,
                )
                    .chain()
                    .after(ObserverSet::Install)
                    .before(ObserverSet::Paint),
            )
            .add_systems(
                Update,
                escape_closes_the_page
                    .run_if(resource_exists::<ButtonInput<KeyCode>>)
                    .in_set(ObserverSet::Input)
                    .before(crate::observer_ui::keyboard),
            )
            .add_systems(
                PreUpdate,
                wiki_focus_eligibility.in_set(ObserverFocusSystems::Eligibility),
            )
            .add_observer(wiki_control_activate)
            .add_observer(wiki_control_click);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::atlas::CountyAtlas;
    use crate::glance::named::support as names_there;
    use crate::navigation::{support, MapRail, NavigationSnapshot};
    use crate::organizer::tests as organizer_fixtures;
    use crate::test_support::{EnvVarGuard, HeadlessVisibilityPlugin};
    use crate::ui::dossier_card::DossierCampaignId;
    use crate::ui::dossier_compose::Named;
    use crate::wiki::cards::business_identity::tests as mill;
    use crate::wiki::cards::fixtures;
    use babylon_persistence::archive_revision::{
        ArchiveChangePage, ArchiveDossierPage, ArchiveDossierState, ArchiveDossierUnavailable,
        ArchiveLinkedPageState as LinkedState,
    };
    use babylon_persistence::observer_reader::ClassRelation;
    use babylon_persistence::{ArchiveCitation, ArchivePageRef, ArchiveSubjectKind};
    use bevy::camera::{NormalizedRenderTarget, RenderTarget};
    use bevy::input::InputPlugin;
    use bevy::picking::backend::{HitData, PointerHits};
    use bevy::picking::pointer::{
        Location, PointerAction, PointerButton, PointerId, PointerInput, PointerLocation,
    };
    use bevy::picking::{InteractionPlugin, PickingPlugin};
    use bevy::tasks::TaskPool;
    use bevy::window::{PrimaryWindow, WindowRef};
    use std::collections::BTreeMap;
    use std::time::Duration;
    use ttf_parser::Face;
    use uuid::Uuid;

    const VIEW_LINE: &str = "full observer view · committed period 3";
    const MISSING_TEXT: &str =
        "No economy site is published for this workplace in this view at the committed period.";
    const REFUSED_TEXT: &str = "the committed observer refused this read";

    fn target(id: &str) -> WikiPageTarget {
        WikiPageTarget::new(
            ArchiveSubjectKind::Workplace,
            id,
            Some("Wayne metal-parts workplace".into()),
        )
        .expect("the authored fixture satisfies the constructor invariants")
    }

    fn session() -> ObserverSession {
        let campaign = CampaignId::from_uuid(Uuid::nil());
        let mut session = ObserverSession::new(campaign);
        session.ready(3, Some("cd".repeat(32)));
        session
    }

    fn frame() -> ObserverFrame {
        ObserverFrame(
            Some(ObserverEconomySnapshot {
                campaign_id: campaign_id().as_uuid().to_string(),
                resolve_tick: 3,
                foundation_digest: "ab".repeat(32),
                nominal_world_hash: None,
                tick_content_hash: Some("cd".repeat(32)),
                envelope_digest: None,
                visibility: ObserverVisibility::FullObserver,
                counties: Vec::new(),
                production: None,
            }),
            None,
        )
    }

    fn campaign_id() -> CampaignId {
        CampaignId::from_uuid(Uuid::nil())
    }

    fn expected_request(subject: &ArchivePageRef) -> CardRequest {
        CardRequest {
            campaign: campaign_id(),
            subject: subject.clone(),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: None,
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn archive_read(subject: ArchivePageRef) -> ArchiveDossierRead {
        let scope = ArchiveReadScope::committed(campaign_id(), 3, [0xcd; 32])
            .expect("the fixture observation carries the committed value");
        ArchiveDossierRead {
            scope,
            subject: subject.clone(),
            durable_tick: 3,
            processed_tick: 3,
            state: ArchiveDossierState::Ready {
                page: archive_page(),
                verified_through_tick: 3,
            },
        }
    }

    fn archive_page() -> ArchiveDossierPage {
        ArchiveDossierPage {
            revision_id: [1; 32],
            effective_tick: 2,
            content_source: ArchiveReadScope::committed(campaign_id(), 2, [0xaa; 32])
                .expect("the fixture observation carries the committed value"),
            title: "Wayne metal-parts workplace".into(),
            question:
                "What have we learned or performed, and which commitment should we review next?"
                    .into(),
            signals: Vec::new(),
            markdown: "Exact retained narrative".into(),
            content_sha256: [2; 32],
            citations: vec![ArchiveCitation::try_new(
                "observed-source".into(),
                "exact/locator".into(),
            )
            .expect("the authored fixture satisfies the constructor invariants")],
            atoms: Vec::new(),
            links: vec![
                ArchiveDossierLink {
                    target: ArchivePageRef::try_new(ArchiveSubjectKind::Place, "2622000".into())
                        .expect("the authored fixture satisfies the constructor invariants"),
                    retained_label: Some("Retained Detroit".into()),
                    target_state: LinkedState::KnownReady,
                },
                ArchiveDossierLink {
                    target: ArchivePageRef::try_new(ArchiveSubjectKind::Place, "2674900".into())
                        .expect("the authored fixture satisfies the constructor invariants"),
                    retained_label: None,
                    target_state: LinkedState::Unknown,
                },
            ],
            changes: ArchiveChangePage {
                coverage_from_tick: 2,
                changes: Vec::new(),
                next_cursor: None,
            },
        }
    }

    fn installed_read(subject: ArchivePageRef) -> WikiPageRead {
        let request = CardRequest {
            workplace_site: Some(SiteId::from_bytes([4; 32])),
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
            ..expected_request(&subject)
        };
        let outcomes = [
            CardOutcome::Rows(vec![vec![DossierSegment {
                text: "Spendable cash  $1.00 → $2.00".into(),
                tone: DossierTone::Bone,
            }]]),
            CardOutcome::Missing(MISSING_TEXT.into()),
            CardOutcome::Refused(REFUSED_TEXT.into()),
        ];
        let cards: Vec<_> = card::cards_for(ArchiveSubjectKind::Workplace)
            .zip(outcomes)
            .collect();
        WikiPageRead {
            request,
            archive: Some(archive_read(subject)),
            cards,
        }
    }

    #[test]
    fn a_published_count_is_not_cited_as_the_period_s() {
        use crate::wiki::cards::county_industries::KIND;
        use crate::wiki::cards::county_land;
        let other = CardKindId::new("county-work");
        assert_eq!(cited_by([other].into_iter()), Some(CITED));
        assert_eq!(cited_by([other, KIND].into_iter()), Some(CITED_OTHERS));
        assert_eq!(cited_by([county_land::KIND, KIND].into_iter()), None);
        assert_eq!(cited_by(std::iter::empty()), None);
    }

    #[test]
    fn a_page_with_baseline_text_and_no_card_shows_only_its_text() {
        let subject = ArchivePageRef::try_new(ArchiveSubjectKind::Place, "2622000".into())
            .expect("the authored fixture satisfies the constructor invariants");
        let read = WikiPageRead {
            request: expected_request(&subject),
            archive: Some(archive_read(subject)),
            cards: Vec::new(),
        };
        let rows = wiki_card_rows(Some(&read), "Detroit");
        let shown: Vec<String> = rows
            .iter()
            .map(|row| row.iter().map(|segment| segment.text.as_str()).collect())
            .collect();
        assert_eq!(
            shown.len(),
            1,
            "the place page is its baseline text: {shown:?}"
        );
        assert!(shown[0].starts_with("Detroit is a place"), "{shown:?}");
        assert!(
            shown.iter().all(|line| !line.contains("wiki cards")),
            "no developer wording follows the text: {shown:?}"
        );
    }

    #[test]
    fn the_page_request_binds_the_exact_committed_observation() {
        let target = target("7");
        let session = session();
        let frame = frame();
        let snapshot = frame
            .0
            .as_ref()
            .expect("the fixture frame carries a snapshot");
        let request = page_request(&target, campaign_id(), &session, snapshot)
            .expect("the fixture observation admits the request");
        assert_eq!(request, expected_request(target.subject()));
    }

    #[test]
    fn the_page_request_refuses_a_campaign_mismatch() {
        let target = target("7");
        let session = session();
        let frame = frame();
        let snapshot = frame
            .0
            .as_ref()
            .expect("the fixture frame carries a snapshot");
        let other = CampaignId::from_uuid(Uuid::new_v4());
        assert!(page_request(&target, other, &session, snapshot).is_none());
    }

    #[test]
    fn the_history_dates_both_reports_without_inventing_an_order_or_settlement() {
        use babylon_persistence::OrganizerStoppage;

        let target = page_of(ArchiveSubjectKind::Organization, "90", "Our organization");
        let request = CardRequest {
            visibility: ObserverVisibility::KnownPreview,
            ..expected_request(target.subject())
        };
        let entry = |action, period, id: &str| OrganizerStoppageEvidence {
            action,
            observed_period: period,
            acquired_period: period,
            published_period: 3,
            grant_key: format!("practice-{}", id.repeat(32)),
            citation: ArchiveCitation::try_new(
                "committed-organizer-report-v1".into(),
                format!(
                    "source-actor/90/observed-period/{period}/acquired-period/{period}/receipt/{}",
                    id.repeat(32)
                ),
            )
            .expect("receipt citation"),
        };
        let call = entry(OrganizerStoppage::Called, 2, "ab");
        let withdrawn = entry(OrganizerStoppage::Withdrawn, 3, "cd");
        let reports = |items: &[OrganizerStoppageEvidence]| {
            stoppage_history(&request, items, None)
                .expect("a dated article")
                .into_iter()
                .flatten()
                .map(|segment| segment.text)
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert!(stoppage_history(&request, &[], None).is_none());
        let article = reports(&[call, withdrawn.clone()]);
        assert!(article.starts_with("Stoppage calls · Period 3\nOrganizers withdrew"));
        assert!(article.contains("1 call and 1 withdrawal"));
        assert!(article.contains("Period 2 · Organizers issued a stoppage call."));
        assert!(article.contains("Period 3 · Organizers withdrew the stoppage call."));
        assert!(article.contains(&"ab".repeat(32)));
        assert!(article.contains(&"cd".repeat(32)));
        assert!(!article.contains("settlement"));
        let together = reports(&[entry(OrganizerStoppage::Called, 3, "ab"), withdrawn]);
        assert!(together.contains("Their order is unknown."));
        assert!(!together.contains("Latest"));

        let [work, rent] = strike_sections(vec![
            entry(OrganizerStoppage::Called, 2, "11"),
            entry(OrganizerStoppage::RentCalled, 2, "22"),
            entry(OrganizerStoppage::RentEnded, 3, "33"),
        ]);
        let work = reports(&work);
        let rent = reports(&rent);
        assert!(work.starts_with("Stoppage calls · Period 2"));
        assert!(!work.contains("rent strike"));
        assert!(rent.starts_with("Rent strikes · Period 3\nOrganizers ended a rent strike."));
        assert!(rent.contains("Period 2 · Organizers called a rent strike."));
        assert!(rent.contains("Calls for a rent strike · 1"));
        assert!(rent.contains("Decisions to end a rent strike · 1"));
        assert!(rent.contains(&"22".repeat(32)));
        assert!(rent.contains(&"33".repeat(32)));
        assert!(!rent.contains(&"11".repeat(32)));
        assert!(!rent.contains("withdrawal"));
        assert!(!rent.contains("stopped work"));
    }

    #[test]
    fn a_rewind_retires_opening_labels_on_the_page_and_both_history_stacks() {
        let mut app = plugin_app(current_read(), WikiFetchState::Idle);
        {
            let mut pages = app.world_mut().resource_mut::<WikiNavigation>();
            pages.open(target("8"));
            pages.open(target("9"));
            assert!(pages.go_back());
            assert!(pages.current().and_then(WikiPageTarget::label).is_some());
        }
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .viewed_tick = 2;
        app.update();
        for id in ["8", "7", "8", "9"] {
            let mut pages = app.world_mut().resource_mut::<WikiNavigation>();
            let old = pages.current().expect("one page").subject().id();
            if old != id {
                if id == "7" {
                    assert!(pages.go_back());
                } else {
                    assert!(pages.go_forward());
                }
            }
            app.update();
            let open = app
                .world()
                .resource::<WikiNavigation>()
                .current()
                .expect("still open");
            assert_eq!(open.subject().id(), id);
            assert_eq!(open.label(), None);
            for zone in [WikiZone::Title, WikiZone::Cards] {
                assert!(!zone_text(&mut app, zone).contains("Wayne metal-parts workplace"));
            }
        }
    }

    #[test]
    fn a_failed_read_leaves_when_back_returns_to_the_installed_page() {
        let mut app = plugin_app(current_read(), WikiFetchState::Idle);
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("8"));
        app.insert_resource(WikiFetchState::Failed {
            request: expected_request(&subject("8")),
            error: WikiFetchError::ReadFailed("second page refused".into()),
        });
        app.update();
        assert!(zone_text(&mut app, WikiZone::Status).contains("second page refused"));
        app.world_mut().write_message(WikiControl::Back);
        app.update();
        let status = zone_text(&mut app, WikiZone::Status);
        assert!(status.contains(VIEW_LINE), "{status}");
        assert!(!status.contains("second page refused"));
    }

    #[test]
    fn a_later_organization_report_leaves_before_an_earlier_read_can_fail() {
        let target = page_of(ArchiveSubjectKind::Organization, "90", "Our organization");
        let request = expected_request(target.subject());
        let read = composed_page(
            request.clone(),
            Some(archive_read(request.subject.clone())),
            None,
        );
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .insert_resource(InstalledWikiPage(Some(read)))
            .add_systems(Update, drop_page_of_another_view);
        app.update();
        assert!(app.world().resource::<InstalledWikiPage>().0.is_some());
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .viewed_tick = 2;
        app.update();
        assert!(app.world().resource::<InstalledWikiPage>().0.is_none());
    }

    #[test]
    fn the_report_card_uses_the_same_verified_read_as_the_article() {
        let target = page_of(ArchiveSubjectKind::Organization, "90", "Our organization");
        let request = expected_request(target.subject());
        let mut archive = archive_read(request.subject.clone());
        let expected = organization_report::compose(&archive.state);
        let read = composed_page(request.clone(), Some(archive.clone()), None);
        assert_eq!(card_outcome(&read, "organization-report"), &expected);
        archive.scope =
            ArchiveReadScope::committed(campaign_id(), 3, [0xba; 32]).expect("different history");
        let other = composed_page(request, Some(archive), None);
        assert!(matches!(
            card_outcome(&other, "organization-report"),
            CardOutcome::Refused(_)
        ));
    }

    #[test]
    fn a_pending_organization_page_refreshes_once_when_its_close_is_verified() {
        use babylon_persistence::archive_revision::ArchiveDossierPending;

        let target = page_of(ArchiveSubjectKind::Organization, "90", "Our organization");
        let mut read = WikiPageRead {
            request: CardRequest {
                visibility: ObserverVisibility::KnownPreview,
                ..expected_request(target.subject())
            },
            archive: Some(archive_read(target.subject().clone())),
            cards: Vec::new(),
        };
        assert!(!read.archive_refresh_due(4, None), "a ready page stays put");
        let archive = read.archive.as_mut().expect("retained subject");
        archive.processed_tick = 1;
        archive.state = ArchiveDossierState::Pending {
            page: None,
            reason: ArchiveDossierPending::ReceiptProcessing,
        };
        assert!(
            !read.archive_refresh_due(2, None),
            "still short of period 3"
        );
        assert!(read.archive_refresh_due(3, None));
        assert!(!read.archive_refresh_due(3, Some(3)), "no repeated reads");

        let archive = read.archive.as_mut().expect("retained subject");
        archive.processed_tick = 3;
        archive.state = ArchiveDossierState::Pending {
            page: Some(archive_page()),
            reason: ArchiveDossierPending::KnowledgeRefresh,
        };
        assert!(!read.archive_refresh_due(3, None), "still the same pin");
        assert!(read.archive_refresh_due(4, Some(3)), "now historical");
    }

    #[test]
    fn driving_an_open_page_spawns_one_read_at_the_committed_observation() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .init_resource::<WikiNavigation>()
            .init_resource::<WikiFetchState>()
            .init_resource::<InstalledWikiPage>()
            .add_systems(Update, drive_wiki_page);
        support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
        );
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        app.update();

        match app.world().resource::<WikiFetchState>() {
            WikiFetchState::InFlight {
                target, request, ..
            } => {
                assert_eq!(target.subject().id(), "7");
                assert_eq!(request, &expected_request(target.subject()));
            }
            other => panic!("expected one in-flight page read, got {other:?}"),
        }
    }

    #[test]
    fn a_full_view_page_leaves_when_the_player_turns_to_the_known_view() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .insert_resource(InstalledWikiPage(Some(installed_read(
                target("7").subject().clone(),
            ))))
            .add_systems(Update, drop_page_of_another_view);
        app.update();
        let installed = app.world().resource::<InstalledWikiPage>();
        assert!(installed.0.is_some(), "the same view keeps its page");

        app.world_mut()
            .resource_mut::<ObserverSession>()
            .set_perspective(Perspective::PlayerKnowledge);
        app.update();
        let installed = app.world().resource::<InstalledWikiPage>();
        assert!(installed.0.is_none(), "the full-view page left");
    }

    #[test]
    fn a_full_view_read_in_flight_never_installs_in_the_known_view() {
        let read = installed_read(target("7").subject().clone());
        let pool = AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let task = pool.spawn(async move { Ok(read) });
        let mut session = session();
        session.set_perspective(Perspective::PlayerKnowledge);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(session)
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .init_resource::<InstalledWikiPage>()
            .init_resource::<WikiNavigation>()
            .insert_resource(WikiFetchState::InFlight {
                target: target("7"),
                request: expected_request(target("7").subject()),
                task,
            })
            .add_systems(Update, collect_wiki_page);
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        for _ in 0..1000 {
            app.update();
            if matches!(
                app.world().resource::<WikiFetchState>(),
                WikiFetchState::Idle
            ) {
                break;
            }
            std::thread::yield_now();
        }
        assert!(
            matches!(
                app.world().resource::<WikiFetchState>(),
                WikiFetchState::Idle
            ),
            "the read completed and was dropped"
        );
        assert!(app.world().resource::<InstalledWikiPage>().0.is_none());
    }

    #[test]
    fn a_completed_read_installs_for_the_still_open_page() {
        let read = installed_read(
            ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".into())
                .expect("the authored fixture satisfies the constructor invariants"),
        );
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let task = AsyncComputeTaskPool::get().spawn(async move { Ok(read) });
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .init_resource::<InstalledWikiPage>()
            .init_resource::<WikiNavigation>()
            .insert_resource(WikiFetchState::InFlight {
                target: target("7"),
                request: expected_request(target("7").subject()),
                task,
            })
            .add_systems(Update, collect_wiki_page);
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        for _ in 0..16 {
            app.update();
            if app.world().resource::<InstalledWikiPage>().0.is_some() {
                break;
            }
        }

        let installed = app.world().resource::<InstalledWikiPage>();
        assert!(
            installed.0.is_some(),
            "the completed read for the open page installs"
        );
        assert!(matches!(
            app.world().resource::<WikiFetchState>(),
            WikiFetchState::Idle
        ));
    }

    #[test]
    fn a_completed_read_for_a_page_no_longer_open_installs_nothing() {
        let read = installed_read(
            ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".into())
                .expect("the authored fixture satisfies the constructor invariants"),
        );
        AsyncComputeTaskPool::get_or_init(TaskPool::new);
        let task = AsyncComputeTaskPool::get().spawn(async move { Ok(read) });
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .init_resource::<InstalledWikiPage>()
            .init_resource::<WikiNavigation>()
            .insert_resource(WikiFetchState::InFlight {
                target: target("7"),
                request: expected_request(target("7").subject()),
                task,
            })
            .add_systems(Update, collect_wiki_page);
        let mut navigation = app.world_mut().resource_mut::<WikiNavigation>();
        navigation.open(target("7"));
        navigation.open(target("9"));
        for _ in 0..16 {
            app.update();
        }

        let installed = app.world().resource::<InstalledWikiPage>();
        assert!(
            installed.0.is_none(),
            "a stale completion for a page no longer open installs nothing"
        );
        assert!(matches!(
            app.world().resource::<WikiFetchState>(),
            WikiFetchState::Idle
        ));
    }

    #[test]
    fn applied_controls_step_history_and_close_the_view() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .init_resource::<WikiNavigation>()
            .add_message::<WikiControl>()
            .add_message::<WikiPageRequested>()
            .add_systems(Update, apply_wiki_controls);
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("9"));
        app.world_mut().write_message(WikiControl::Back);
        app.update();
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            Some(&target("7"))
        );
        app.world_mut().write_message(WikiControl::Forward);
        app.update();
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            Some(&target("9"))
        );
        app.world_mut().write_message(WikiControl::Close);
        app.update();
        assert_eq!(app.world().resource::<WikiNavigation>().current(), None);
    }

    #[test]
    fn the_panel_paints_the_page_the_cards_and_the_named_view() {
        let subject = ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".into())
            .expect("the authored fixture satisfies the constructor invariants");
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .insert_resource(InstalledWikiPage(Some(installed_read(subject))))
            .init_resource::<WikiFetchState>()
            .init_resource::<WikiNavigation>()
            .add_message::<WikiControl>()
            .add_message::<WikiPageRequested>()
            .add_systems(Startup, spawn_wiki_page)
            .add_systems(Update, repaint_wiki_page);
        support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
        );
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        app.update();
        app.update();

        let spans: String = app
            .world_mut()
            .query::<&TextSpan>()
            .iter(app.world())
            .map(|span| span.0.as_str())
            .collect();
        let root_texts: String = app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .map(|text| text.0.as_str())
            .collect();
        let text = format!("{spans}{root_texts}");
        assert!(text.contains("Wayne metal-parts workplace"), "title shows");
        assert!(text.contains(VIEW_LINE), "the named view line shows");
        assert!(
            text.contains("What does this business own and owe at the committed period?"),
            "the balance card's question shows"
        );
        assert!(
            text.contains("Spendable cash  $1.00 → $2.00"),
            "the card's rows show"
        );
        assert!(text.contains(MISSING_TEXT), "a missing read says why");
        assert!(text.contains(REFUSED_TEXT), "a refusal names itself");
        assert!(
            text.contains(&card::citation(&expected_request(target("7").subject()))),
            "the page cites the committed period its cards read"
        );
        assert!(text.contains("Retained Detroit"), "known links show");
        assert!(
            text.contains(&babylon_persistence::fog_chip("place", "2674900")),
            "unknown links stay fog-safe"
        );
        assert!(text.contains("Back"), "history controls show");

        let mut zone_kinds: Vec<WikiZone> = app
            .world_mut()
            .query::<&WikiZone>()
            .iter(app.world())
            .copied()
            .collect();
        zone_kinds.sort();
        assert_eq!(
            zone_kinds,
            vec![
                WikiZone::Title,
                WikiZone::Question,
                WikiZone::Status,
                WikiZone::Cards,
                WikiZone::Places,
                WikiZone::Actions,
            ],
            "every declared zone exists exactly once"
        );
    }

    /// The title picks the workplace that the page is of, and a card's names pick what they name. A workplace that the
    /// view doesn't know stays plain words.
    #[test]
    fn the_names_on_a_page_pick_what_they_name() {
        let mut read = installed_read(subject("7"));
        let named = |text: &str, named| access::name(text.to_owned(), named);
        let oakland = "26125".try_into().expect("a county");
        read.cards[0].1 = CardOutcome::Rows(vec![vec![
            named("Oakland County", Named::County(oakland)),
            named("A mill", Named::Workplace(SiteId::from_bytes([4; 32]))),
            named("Somewhere", Named::Workplace(SiteId::from_bytes([9; 32]))),
            named("A company", Named::Company(CompanyId::from_bytes([5; 32]))),
        ]]);
        let mut app = panel_app(ObserverUiState::default(), open_navigation(), Some(read));
        app.insert_resource(ObserverFrame(Some(mill::snapshot()), None));
        for _ in 0..3 {
            app.update();
        }
        let title = zone_entity(&mut app, WikiZone::Title);
        let title = first_child(&app, title);
        let mill = Names::workplace([4; 32], "26163".try_into().expect("a county"));
        assert_eq!(app.world().get::<Names>(title), Some(&mill));
        let mut spans = app.world_mut().query::<(&TextSpan, Option<&Names>)>();
        let mut picks = |app: &mut App, words: &str| {
            let mut found = spans.iter(app.world());
            let (_, pick) = found.find(|(span, _)| span.0 == words).expect("the words");
            pick.cloned()
        };
        assert_eq!(
            picks(&mut app, "Oakland County"),
            Some(Names::county(oakland))
        );
        assert_eq!(picks(&mut app, "A mill"), Some(mill));
        assert_eq!(picks(&mut app, "Somewhere"), None);
        assert_eq!(names_there::press_each(&mut app).len(), 3);
    }

    #[test]
    fn an_unavailable_read_names_the_reason_the_state_carries() {
        let reason = ArchiveDossierUnavailable::SubjectNotDisclosed;
        let mut read = installed_read(subject("7"));
        read.archive
            .as_mut()
            .expect("the fixture read carries a retained dossier")
            .state = ArchiveDossierState::Unavailable(reason);
        let segments = wiki_status_segments(Some(&read), &WikiFetchState::Idle);
        let text: String = segments
            .iter()
            .map(|segment| segment.text.as_str())
            .collect();
        assert!(text.contains(dossier::unavailable_label(reason)));
        assert!(
            !text.contains("SubjectNotDisclosed"),
            "the status line never prints the raw reason: {text}"
        );
    }

    fn subject(id: &str) -> ArchivePageRef {
        ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, id.into())
            .expect("the authored fixture satisfies the constructor invariants")
    }

    fn open_navigation() -> WikiNavigation {
        let mut navigation = WikiNavigation::default();
        navigation.open(target("7"));
        navigation
    }

    /// The panel with its real paint and admission systems, ready to update.
    fn panel_app(
        ui: ObserverUiState,
        navigation: WikiNavigation,
        installed: Option<WikiPageRead>,
    ) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .insert_resource(ui)
            .insert_resource(navigation)
            .insert_resource(InstalledWikiPage(installed))
            .init_resource::<WikiFetchState>()
            .add_message::<WikiControl>()
            .add_message::<WikiPageRequested>()
            .add_systems(Startup, spawn_wiki_page)
            .add_systems(
                Update,
                (
                    close_hidden_wiki_page,
                    repaint_wiki_page,
                    wiki_focus_eligibility,
                    apply_wiki_controls,
                )
                    .chain(),
            )
            .add_observer(wiki_control_click);
        // The page shows with the Archive dossier.
        support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
        );
        app
    }

    fn painted_panel() -> App {
        let mut app = panel_app(
            ObserverUiState::default(),
            open_navigation(),
            Some(installed_read(subject("7"))),
        );
        for _ in 0..3 {
            app.update();
        }
        app
    }

    fn control_entity(app: &mut App, wanted: &WikiControl) -> Entity {
        let mut query = app.world_mut().query::<(Entity, &WikiControlNode)>();
        query
            .iter(app.world())
            .find_map(|(entity, node)| (&node.control == wanted).then_some(entity))
            .expect("the painted panel carries this control")
    }

    fn link_entity(app: &mut App, id: &str) -> Entity {
        let mut query = app.world_mut().query::<(Entity, &WikiLinkNode)>();
        query
            .iter(app.world())
            .find_map(|(entity, node)| (node.target.subject().id() == id).then_some(entity))
            .expect("the painted panel carries this subject chip")
    }

    fn zone_entity(app: &mut App, wanted: WikiZone) -> Entity {
        let mut query = app.world_mut().query::<(Entity, &WikiZone)>();
        query
            .iter(app.world())
            .find_map(|(entity, zone)| (*zone == wanted).then_some(entity))
            .expect("the painted panel carries this zone")
    }

    fn first_child(app: &App, parent: Entity) -> Entity {
        app.world()
            .get::<Children>(parent)
            .and_then(|children| children.iter().next())
            .expect("the zone is painted with a line")
    }

    fn available(app: &App, entity: Entity) -> bool {
        app.world()
            .get::<ObserverFocusTarget>(entity)
            .expect("the painted row carries a focus target")
            .available
    }

    fn click(entity: Entity) -> PointerClick {
        PointerClick {
            entity,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None {
                        width: 0,
                        height: 0,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 1.0, None, None),
            duration: Duration::ZERO,
            count: 1,
        }
    }

    /// The page under the plugin's own schedule: every system the game runs, in its order.
    fn plugin_app(installed: WikiPageRead, fetch: WikiFetchState) -> App {
        let mut app = unpainted_plugin_app(installed, fetch);
        for _ in 0..3 {
            app.update();
        }
        app
    }

    /// [`plugin_app`] before its first frame, so a test can add Bevy's own plugins to it.
    fn unpainted_plugin_app(installed: WikiPageRead, fetch: WikiFetchState) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .insert_resource(ObserverUiState::default())
            .add_message::<WikiPageRequested>()
            .add_plugins(WikiPlugin)
            .insert_resource(open_navigation())
            .insert_resource(InstalledWikiPage(Some(installed)))
            .insert_resource(fetch);
        support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
        );
        app
    }

    /// The read the session's own request asks for, so the driver starts no other.
    fn current_read() -> WikiPageRead {
        let subject = subject("7");
        WikiPageRead {
            request: expected_request(&subject),
            ..installed_read(subject)
        }
    }

    /// The Close control and the Detroit chip keep their entities over `frames` updates. A
    /// press and its release make a click only on one entity, so a control that is spawned
    /// anew each frame never answers the mouse and never keeps the keyboard.
    fn assert_controls_stay(app: &mut App, frames: usize) {
        let close = control_entity(app, &WikiControl::Close);
        let chip = link_entity(app, "2622000");
        for frame in 0..frames {
            app.update();
            assert_eq!(
                control_entity(app, &WikiControl::Close),
                close,
                "Close was spawned anew in frame {frame}"
            );
            assert_eq!(
                link_entity(app, "2622000"),
                chip,
                "the subject chip was spawned anew in frame {frame}"
            );
        }
    }

    #[test]
    fn an_idle_page_keeps_its_chip_and_controls_from_frame_to_frame() {
        let mut app = plugin_app(current_read(), WikiFetchState::Idle);
        assert!(matches!(
            *app.world().resource::<WikiFetchState>(),
            WikiFetchState::Idle
        ));
        assert_controls_stay(&mut app, 4);
    }

    #[test]
    fn a_read_in_flight_keeps_the_painted_chip_and_controls_from_frame_to_frame() {
        let request = expected_request(&subject("7"));
        let pending = AsyncComputeTaskPool::get_or_init(TaskPool::default)
            .spawn(std::future::pending::<Result<WikiPageRead, WikiFetchError>>());
        let mut app = plugin_app(
            current_read(),
            WikiFetchState::InFlight {
                target: target("7"),
                request,
                task: pending,
            },
        );
        assert_controls_stay(&mut app, 4);
        assert!(
            matches!(
                *app.world().resource::<WikiFetchState>(),
                WikiFetchState::InFlight { .. }
            ),
            "the read is still in flight"
        );
    }

    /// One frame of the mouse over the Close control: the picking backend's hit on the
    /// control that is on screen in this frame, and the button's action if any. The game's
    /// UI backend reports the entity under the pointer; this headless one does the same.
    fn pointer_frame(app: &mut App, location: &Location, action: Option<PointerAction>) {
        let close = control_entity(app, &WikiControl::Close);
        let camera = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(PointerHits::new(
            PointerId::Mouse,
            vec![(close, HitData::new(camera, 0.0, None, None))],
            1.0,
        ));
        if let Some(action) = action {
            app.world_mut().write_message(PointerInput::new(
                PointerId::Mouse,
                location.clone(),
                action,
            ));
        }
        app.update();
    }

    #[test]
    fn a_mouse_press_and_release_on_close_closes_the_page() {
        let mut app = unpainted_plugin_app(current_read(), WikiFetchState::Idle);
        // Bevy's own pointer reception, hover and click pipeline. Only the hit is supplied.
        app.add_plugins((InputPlugin, PickingPlugin, InteractionPlugin));
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        let location = Location {
            target: RenderTarget::Window(WindowRef::Entity(window))
                .normalize(Some(window))
                .expect("the fixture window normalizes"),
            position: Vec2::new(20.0, 20.0),
        };
        app.world_mut()
            .spawn((PointerId::Mouse, PointerLocation::new(location.clone())));
        for _ in 0..3 {
            app.update();
        }
        assert!(
            app.world().resource::<WikiNavigation>().current().is_some(),
            "the page is open before the click"
        );

        pointer_frame(&mut app, &location, None);
        pointer_frame(
            &mut app,
            &location,
            Some(PointerAction::Press(PointerButton::Primary)),
        );
        pointer_frame(&mut app, &location, None);
        // The release frame's own hit is written by hand: after the click the page is
        // closed, and its controls may be gone.
        let close = control_entity(&mut app, &WikiControl::Close);
        let camera = app.world_mut().spawn_empty().id();
        app.world_mut().write_message(PointerHits::new(
            PointerId::Mouse,
            vec![(close, HitData::new(camera, 0.0, None, None))],
            1.0,
        ));
        app.world_mut().write_message(PointerInput::new(
            PointerId::Mouse,
            location,
            PointerAction::Release(PointerButton::Primary),
        ));
        app.update();
        app.update();
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            None,
            "a press and its release on Close, frames apart, close the page"
        );
    }

    use babylon_interface::theme::ThemedCutFrame;

    #[test]
    fn the_page_panel_is_opaque() {
        let mut app = painted_panel();
        let mut roots = app
            .world_mut()
            .query_filtered::<&ThemedCutFrame, With<WikiPageRoot>>();
        let frame = roots.single(app.world()).expect("one page panel");
        assert_eq!(
            frame.0,
            crate::ui::solid_plate(),
            "text behind the page must not show through it"
        );
    }

    #[test]
    fn the_panel_admits_its_rows_only_while_it_shows_the_page() {
        let mut app = painted_panel();
        let close = control_entity(&mut app, &WikiControl::Close);
        let back = control_entity(&mut app, &WikiControl::Back);
        let known = link_entity(&mut app, "2622000");
        let unknown = link_entity(&mut app, "2674900");
        assert!(
            available(&app, close),
            "close is admitted while the page shows"
        );
        assert!(!available(&app, back), "back has no history to step to");
        assert!(available(&app, known), "a navigable link is admitted");
        assert!(
            !available(&app, unknown),
            "an unknown link stays visible but is never admitted"
        );
        assert!(
            app.world().get::<Text>(unknown).is_some(),
            "the unknown chip stays on screen"
        );

        support::close_dossier(&mut app);
        app.update();
        assert!(!available(&app, close), "a closed panel admits nothing");
        assert!(!available(&app, known));
        assert!(!available(&app, unknown));
    }

    #[test]
    fn a_pointer_click_emits_the_row_control_and_refuses_an_unknown_chip() {
        let mut app = painted_panel();
        let close = control_entity(&mut app, &WikiControl::Close);
        app.world_mut().trigger(click(close));
        assert_eq!(
            app.world_mut()
                .resource_mut::<Messages<WikiControl>>()
                .drain()
                .collect::<Vec<_>>(),
            [WikiControl::Close]
        );

        let unknown = link_entity(&mut app, "2674900");
        app.world_mut().trigger(click(unknown));
        assert!(
            app.world().resource::<Messages<WikiControl>>().is_empty(),
            "an unknown chip is not clickable"
        );

        let known = link_entity(&mut app, "2622000");
        app.world_mut().trigger(click(known));
        assert!(matches!(
            app.world_mut()
                .resource_mut::<Messages<WikiControl>>()
                .drain()
                .next(),
            Some(WikiControl::Link(target)) if target.subject().id() == "2622000"
        ));
    }

    #[test]
    fn a_no_change_frame_keeps_the_painted_nodes() {
        let mut app = painted_panel();
        let title = zone_entity(&mut app, WikiZone::Title);
        let painted = first_child(&app, title);
        let text = app
            .world()
            .get::<TextSpan>(painted)
            .expect("the title line carries its span")
            .0
            .clone();

        app.update();
        app.update();
        assert_eq!(
            first_child(&app, title),
            painted,
            "an unchanged frame does not rebuild the painted zone"
        );
        assert_eq!(
            app.world()
                .get::<TextSpan>(painted)
                .expect("the title line keeps its span")
                .0,
            text
        );

        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("9"));
        app.update();
        assert_ne!(
            first_child(&app, title),
            painted,
            "a changed page repaints the zone"
        );
    }

    #[test]
    fn a_move_between_live_positions_repaints_the_zone() {
        let mut app = painted_panel();
        let title = zone_entity(&mut app, WikiZone::Title);
        let painted = first_child(&app, title);
        support::put_at_keeping_place(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
        );
        app.update();
        assert_ne!(
            first_child(&app, title),
            painted,
            "a move of the position repaints a panel that stays shown"
        );
    }

    #[test]
    fn leaving_the_archive_closes_an_open_page_so_it_never_reappears() {
        let mut app = panel_app(ObserverUiState::default(), open_navigation(), None);
        app.update();
        assert!(
            app.world().resource::<WikiNavigation>().current().is_some(),
            "the page stays open while the Archive shows"
        );

        support::close_dossier(&mut app);
        app.update();
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            None,
            "a page the panel cannot show is closed, not kept for later"
        );
    }

    /// The map is what the player asked for, and it is under the page.
    #[test]
    fn going_to_the_map_closes_the_page_over_it() {
        let mut app = App::new();
        app.insert_resource(open_navigation())
            .add_message::<ProductionCommand>()
            .add_systems(Update, close_page_on_the_way_to_the_map);
        let open = |app: &App| app.world().resource::<WikiNavigation>().current().is_some();
        app.world_mut().write_message(ProductionCommand::Details);
        app.update();
        assert!(open(&app));
        app.world_mut().write_message(ProductionCommand::Map);
        app.update();
        assert!(!open(&app));
    }

    #[test]
    fn opening_the_menu_hides_the_archive_page_without_closing_it() {
        let mut navigation = open_navigation();
        navigation.open(target("9"));
        let mut app = panel_app(ObserverUiState::default(), navigation, None);
        app.update();

        support::put_at_keeping_place(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        let mut navigation = app.world_mut().resource_mut::<WikiNavigation>();
        assert_eq!(
            navigation.current(),
            Some(&target("9")),
            "a menu visit hides the panel and keeps the page shown"
        );
        assert!(
            navigation.go_back(),
            "the menu visit keeps the back history reachable"
        );
        assert_eq!(navigation.current(), Some(&target("7")));
    }

    #[test]
    fn a_page_the_panel_cannot_show_never_starts_a_read() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session())
            .insert_resource(frame())
            .insert_resource(DossierCampaignId(campaign_id()))
            .init_resource::<ObserverUiState>()
            .init_resource::<WikiFetchState>()
            .init_resource::<WikiNavigation>()
            .init_resource::<InstalledWikiPage>()
            .add_systems(Update, drive_wiki_page);
        support::place_at(&mut app, NavigationSnapshot::in_game());
        app.world_mut()
            .resource_mut::<WikiNavigation>()
            .open(target("7"));
        app.update();
        assert!(
            matches!(
                app.world().resource::<WikiFetchState>(),
                WikiFetchState::Idle
            ),
            "a hidden panel starts no page read"
        );
    }

    #[test]
    fn the_panel_shows_and_admits_its_rows_only_where_the_world_is_live() {
        for position in support::positions() {
            let mut app = painted_panel();
            let root = {
                let world = app.world_mut();
                world
                    .query_filtered::<Entity, With<WikiPageRoot>>()
                    .single(world)
                    .expect("the fixture holds one page panel")
            };
            support::put_at_keeping_place(&mut app, position);
            app.update();
            app.update();
            // A repaint rebuilds the rows, so the rows are found again.
            let close = control_entity(&mut app, &WikiControl::Close);
            let known = link_entity(&mut app, "2622000");
            let live = position.world_live();
            assert_eq!(
                *app.world()
                    .get::<Visibility>(root)
                    .expect("the panel carries a visibility")
                    == Visibility::Visible,
                live,
                "the panel at {position:?}"
            );
            assert_eq!(available(&app, close), live, "close at {position:?}");
            assert_eq!(available(&app, known), live, "a link at {position:?}");
            assert!(
                app.world().resource::<WikiNavigation>().current().is_some(),
                "a covered panel keeps its page at {position:?}"
            );
        }
    }

    #[test]
    fn a_page_read_starts_only_where_the_world_is_live() {
        for position in support::positions() {
            let mut app = App::new();
            app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
                .insert_resource(session())
                .insert_resource(frame())
                .insert_resource(DossierCampaignId(campaign_id()))
                .init_resource::<WikiNavigation>()
                .init_resource::<WikiFetchState>()
                .init_resource::<InstalledWikiPage>()
                .add_systems(Update, drive_wiki_page);
            support::place_at(&mut app, position.at(Place::Map(MapRail::Dossier)));
            app.world_mut()
                .resource_mut::<WikiNavigation>()
                .open(target("7"));
            app.update();
            assert_eq!(
                matches!(
                    app.world().resource::<WikiFetchState>(),
                    WikiFetchState::InFlight { .. }
                ),
                position.world_live(),
                "the page read at {position:?}"
            );
        }
    }

    // ---- Pages of the live kinds (ADR354) ----

    /// Every word a zone shows, in order.
    fn zone_text(app: &mut App, zone: WikiZone) -> String {
        let root = zone_entity(app, zone);
        let mut shown = String::new();
        let mut pending = vec![root];
        while let Some(entity) = pending.pop() {
            if let Some(span) = app.world().get::<TextSpan>(entity) {
                shown.push_str(&span.0);
                shown.push('\n');
            }
            if let Some(children) = app.world().get::<Children>(entity) {
                pending.extend(children.iter().rev());
            }
        }
        shown
    }

    #[test]
    fn a_live_page_reads_no_archive_and_a_retained_page_needs_its_reader() {
        let reader = EnvVarGuard::lock("BABYLON_READER_DSN");
        reader.remove();
        assert!(
            matches!(
                fetch_page(expected_request(&subject("7"))),
                Err(WikiFetchError::ReaderAbsent(_))
            ),
            "a retained page reads the Archive"
        );
        let read = fetch_page(fixtures::agency_request(fixtures::known_agency()))
            .expect("a live page reads no Archive, so it needs no Archive reader");
        assert!(read.archive.is_none());
        let kinds: Vec<&str> = read
            .cards
            .iter()
            .map(|(spec, _)| spec.kind.as_str())
            .collect();
        assert_eq!(kinds, ["agency-record", "agency-acts"]);
    }

    #[test]
    fn a_business_page_whose_owner_binds_still_answers_the_request_it_was_asked() {
        let observer = EnvVarGuard::lock("BABYLON_OBSERVER_DSN");
        observer.remove();
        let asked = expected_request(&subject("7"));
        let read = composed_page(asked.clone(), None, Some(CompanyId::from_bytes([6; 32])));
        assert_eq!(
            read.request, asked,
            "the driver compares the two, so a changed request is read again for ever"
        );
        assert!(
            !matches!(
                card_outcome(&read, "business-accounts"),
                CardOutcome::Missing(why) if why.starts_with("No owning company")
            ),
            "the books card was given the owner"
        );
    }

    #[test]
    fn a_known_only_agency_page_shows_our_record_and_nothing_of_the_agencys_file() {
        let read = fetch_page(fixtures::agency_request(fixtures::known_agency()))
            .expect("a known-only live page reads no database");
        let shown = fixtures::text(&wiki_card_rows(Some(&read), "City PD"));
        assert!(
            shown.starts_with("City PD is an agency of the settler state"),
            "{shown}"
        );
        assert!(shown.contains(fixtures::USED_METHOD), "{shown}");
        assert!(
            shown.contains("Dale Brook | taken in period 3"),
            "our own detained member is ours to know:\n{shown}"
        );
        assert!(
            shown.contains("No organization reads them in play; the full view does."),
            "the page's own text names the limit of the known-only view:\n{shown}"
        );
        assert!(
            read.cards.iter().any(|(spec, outcome)| {
                spec.kind.as_str() == "agency-acts"
                    && matches!(outcome, CardOutcome::Refused(why) if why.starts_with("KNOWN ONLY | "))
            }),
            "the full-view card names its refusal in its own data"
        );
        // What the full fixture of this period holds, and play must never show: a case of
        // City PD's file, a member its file knows, and a method it holds and has not used.
        for hidden in fixtures::HIDDEN_FROM_PLAY {
            assert!(!shown.contains(hidden), "{hidden} shows in play:\n{shown}");
        }
        for hidden in ["case-opened", "city-pd/detained", fixtures::FILE_BODY_MARK] {
            assert!(!shown.contains(hidden), "{hidden} shows in play:\n{shown}");
        }
        assert!(
            shown.contains("known-only view | committed"),
            "the page cites the view its cards read:\n{shown}"
        );
    }

    #[test]
    fn an_agency_the_organization_has_not_met_shows_only_its_baseline_text_and_its_gap() {
        let read = fetch_page(fixtures::agency_request(OrganizerKnowledge::SubjectNotHeld))
            .expect("a known-only live page reads no database");
        let shown = fixtures::text(&wiki_card_rows(Some(&read), "State agency"));
        assert!(shown.contains("records no visit of this agency"), "{shown}");
        assert!(!shown.contains(fixtures::USED_METHOD), "{shown}");
        assert!(!shown.contains("Methods used on us"), "{shown}");
    }

    #[test]
    fn a_known_only_stoppage_page_refuses_the_record_and_a_class_page_is_missing() {
        let stoppage = fetch_page(fixtures::stoppage_request(
            OrganizerKnowledge::SubjectNotHeld,
        ))
        .expect("a known-only live page reads no database");
        let outcomes: Vec<&CardOutcome> =
            stoppage.cards.iter().map(|(_, outcome)| outcome).collect();
        assert!(
            matches!(outcomes[0], CardOutcome::Missing(_)),
            "{outcomes:?}"
        );
        assert!(
            matches!(outcomes[1], CardOutcome::Refused(why) if why.contains("full view")),
            "{outcomes:?}"
        );

        let class = fetch_page(fixtures::class_request())
            .expect("a known-only live page reads no database");
        assert_eq!(class.cards.len(), 2);
        for (spec, outcome) in &class.cards {
            assert!(
                matches!(outcome, CardOutcome::Missing(why) if why.contains("Nothing grants")),
                "{} is {outcome:?}",
                spec.kind.as_str()
            );
        }
        let shown = fixtures::text(&wiki_card_rows(
            Some(&class),
            "Labor aristocracy of Wayne County",
        ));
        assert!(
            shown.contains("bribe out of imperial super-profits"),
            "{shown}"
        );
    }

    #[test]
    fn a_live_page_states_a_title_a_question_and_a_status_of_its_own() {
        let agency = WikiPageTarget::new(ArchiveSubjectKind::Agency, "94", Some("City PD".into()))
            .expect("the authored fixture satisfies the constructor invariants");
        let read = fetch_page(fixtures::agency_request(fixtures::known_agency()))
            .expect("a known-only live page reads no database");
        let mut navigation = WikiNavigation::default();
        navigation.open(target("7"));
        navigation.open(agency);
        let mut app = panel_app(ObserverUiState::default(), navigation, Some(read));
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(zone_text(&mut app, WikiZone::Title), "City PD\n");
        assert_eq!(
            zone_text(&mut app, WikiZone::Question),
            "What has this agency done to us, and what should we expect of it next?\n"
        );
        let status = zone_text(&mut app, WikiZone::Status);
        assert!(
            status.contains("known-only view · committed period 3"),
            "{status}"
        );
        assert!(
            !status.contains("Archive"),
            "a live page reads no Archive and says nothing of one: {status}"
        );
        let cards = zone_text(&mut app, WikiZone::Cards);
        assert!(
            cards.contains("What has this agency done to us?"),
            "{cards}"
        );
        assert!(cards.contains(fixtures::USED_METHOD), "{cards}");

        // Back and Close work as on any page.
        let back = control_entity(&mut app, &WikiControl::Back);
        assert!(available(&app, back), "the page before is reachable");
        app.world_mut().trigger(click(back));
        app.update();
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            Some(&target("7"))
        );
        let close = control_entity(&mut app, &WikiControl::Close);
        app.world_mut().trigger(click(close));
        app.update();
        assert_eq!(app.world().resource::<WikiNavigation>().current(), None);
    }

    #[test]
    fn a_live_page_with_no_label_titles_itself_from_its_identity_alone() {
        let stoppage = WikiPageTarget::new(ArchiveSubjectKind::Stoppage, "90-3", None)
            .expect("the authored fixture satisfies the constructor invariants");
        assert_eq!(page_title(&stoppage, None), "Stoppage called in period 3");
        let class = WikiPageTarget::new(ArchiveSubjectKind::Class, "26163-lumpen", None)
            .expect("the authored fixture satisfies the constructor invariants");
        assert_eq!(page_title(&class, None), "Lumpen of county 26163");
        let agency = WikiPageTarget::new(ArchiveSubjectKind::Agency, "94", None)
            .expect("the authored fixture satisfies the constructor invariants");
        assert_eq!(
            page_title(&agency, None),
            babylon_persistence::fog_chip("agency", "94")
        );
        assert_eq!(page_title(&target("7"), Some("Retained")), "Retained");
    }

    #[test]
    fn the_city_pd_page_opens_in_play_with_what_the_organizers_view_holds() {
        let (mut client, mut session) = organizer_fixtures::ready();
        session.set_perspective(Perspective::PlayerKnowledge);
        client.city_pd_encounters = vec![organizer_fixtures::encounter_fixture()];
        let campaign = session.campaign;
        let frame = ObserverFrame(
            Some(ObserverEconomySnapshot {
                campaign_id: campaign.as_uuid().to_string(),
                resolve_tick: session.viewed_tick,
                foundation_digest: "ab".repeat(32),
                nominal_world_hash: None,
                tick_content_hash: session.content_hash.clone(),
                envelope_digest: None,
                visibility: ObserverVisibility::KnownPreview,
                counties: Vec::new(),
                production: None,
            }),
            None,
        );
        // The visit on record is by actor 94: its page is the agency's.
        let page =
            WikiPageTarget::new(ArchiveSubjectKind::Agency, "94", Some("City PD".to_owned()))
                .expect("a well-formed agency identity");
        let mut navigation = WikiNavigation::default();
        navigation.open(page.clone());

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, HeadlessVisibilityPlugin))
            .insert_resource(session)
            .insert_resource(frame)
            .insert_resource(DossierCampaignId(campaign))
            .insert_resource(ObserverUiState::default())
            .insert_resource(client)
            .add_message::<WikiPageRequested>()
            .add_plugins(WikiPlugin)
            .insert_resource(navigation);
        support::place_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::Map(MapRail::Dossier)),
        );
        for _ in 0..1000 {
            app.update();
            if app.world().resource::<InstalledWikiPage>().0.is_some() {
                break;
            }
            std::thread::yield_now();
        }
        let installed = app
            .world()
            .resource::<InstalledWikiPage>()
            .0
            .as_ref()
            .expect("the live page installs with no database");
        assert_eq!(installed.request.subject, *page.subject());
        assert_eq!(
            installed.request.visibility,
            ObserverVisibility::KnownPreview
        );
        assert!(
            matches!(&installed.request.known, OrganizerKnowledge::Agency(facts) if facts.visits.len() == 1),
            "the request carries the organization's own record: {:?}",
            installed.request.known
        );
        assert!(installed.archive.is_none());
        app.update();
        app.update();
        assert_eq!(zone_text(&mut app, WikiZone::Title), "City PD\n");
        let cards = zone_text(&mut app, WikiZone::Cards);
        assert!(cards.contains("Visits on record"), "{cards}");
        // Each span of a row is on its own line here, and the name of our workplace is one.
        assert!(
            cards.contains("Period 2\n | \nFixture workplace"),
            "{cards}"
        );
        // A live page has no subject chip, so Close alone must stay from frame to frame.
        let close = control_entity(&mut app, &WikiControl::Close);
        for frame in 0..3 {
            app.update();
            assert_eq!(
                control_entity(&mut app, &WikiControl::Close),
                close,
                "Close was spawned anew in frame {frame}"
            );
        }
    }

    // ---- The play check of 2026-12-16: faults 10 to 14 ----

    const BEING_READ: &str = "The committed Archive page for this subject is being read.";
    const NO_PRODUCTION_TEXT: &str = "The committed period publishes no production in this view.";

    fn page_of(kind: ArchiveSubjectKind, id: &str, label: &str) -> WikiPageTarget {
        WikiPageTarget::new(kind, id, Some(label.to_owned()))
            .expect("the authored fixture satisfies the constructor invariants")
    }

    /// A read of `subject` at the fixture observation whose Archive holds no page of it.
    fn read_without_archive_page(
        subject: &ArchivePageRef,
        reason: ArchiveDossierUnavailable,
        cards: Vec<(&'static CardSpec, CardOutcome)>,
    ) -> WikiPageRead {
        let mut archive = archive_read(subject.clone());
        archive.state = ArchiveDossierState::Unavailable(reason);
        WikiPageRead {
            request: expected_request(subject),
            archive: Some(archive),
            cards,
        }
    }

    /// Every card of `kind` with the outcome `outcome_of` gives its kind name.
    fn cards_with(
        kind: ArchiveSubjectKind,
        outcome_of: impl Fn(&str) -> CardOutcome,
    ) -> Vec<(&'static CardSpec, CardOutcome)> {
        card::cards_for(kind)
            .map(|spec| (spec, outcome_of(spec.kind.as_str())))
            .collect()
    }

    /// The panel after its paint, showing `page` with `installed` and the fetch state `fetch`.
    fn painted_page(
        page: WikiPageTarget,
        installed: Option<WikiPageRead>,
        fetch: WikiFetchState,
    ) -> App {
        let mut navigation = WikiNavigation::default();
        navigation.open(page);
        let mut app = panel_app(ObserverUiState::default(), navigation, installed);
        app.insert_resource(fetch);
        for _ in 0..3 {
            app.update();
        }
        app
    }

    fn read_in_flight() -> WikiFetchState {
        WikiFetchState::InFlight {
            target: target("7"),
            request: expected_request(&subject("7")),
            task: AsyncComputeTaskPool::get_or_init(TaskPool::default)
                .spawn(std::future::pending::<Result<WikiPageRead, WikiFetchError>>()),
        }
    }

    fn count_of(lines: &[String], wanted: &str) -> usize {
        lines.iter().filter(|line| line.contains(wanted)).count()
    }

    // Fault 10: the question line.

    #[test]
    fn a_page_the_archive_holds_no_page_of_asks_the_question_of_its_kind() {
        let mut asked: Vec<String> = Vec::new();
        for (kind, id) in [
            (ArchiveSubjectKind::County, "26163"),
            (ArchiveSubjectKind::Organization, "90"),
            (ArchiveSubjectKind::Place, "2622000"),
            (ArchiveSubjectKind::Workplace, "7"),
        ] {
            let page = page_of(kind, id, "The subject");
            let read = read_without_archive_page(
                page.subject(),
                ArchiveDossierUnavailable::FoundationHasNoPage,
                Vec::new(),
            );
            let mut app = painted_page(page, Some(read), WikiFetchState::Idle);
            let question = zone_text(&mut app, WikiZone::Question);
            assert!(
                !question.contains(BEING_READ),
                "{kind:?} says a read is in flight when the answer is no page: {question}"
            );
            assert!(
                question.trim_end().ends_with('?'),
                "{kind:?} asks no question: {question}"
            );
            assert!(
                !asked.contains(&question),
                "{kind:?} repeats the question of another kind: {question}"
            );
            asked.push(question);
        }
    }

    #[test]
    fn the_page_says_it_is_being_read_only_while_a_read_is_in_flight() {
        let mut app = painted_page(target("7"), None, read_in_flight());
        assert_eq!(
            zone_text(&mut app, WikiZone::Question),
            format!("{BEING_READ}\n"),
            "a read in flight is named"
        );

        let failed = WikiFetchState::Failed {
            request: expected_request(&subject("7")),
            error: WikiFetchError::ReadFailed("the reader refused".into()),
        };
        for (state, fetch) in [("idle", WikiFetchState::Idle), ("failed", failed)] {
            let mut app = painted_page(target("7"), None, fetch);
            let question = zone_text(&mut app, WikiZone::Question);
            assert!(
                !question.contains(BEING_READ),
                "no read is in flight while the fetch is {state}: {question}"
            );
            assert!(question.trim_end().ends_with('?'), "{state}: {question}");
            let cards = zone_text(&mut app, WikiZone::Cards);
            assert!(
                !cards.contains("Reading the committed observation"),
                "the cards zone names a read while the fetch is {state}: {cards}"
            );
        }
    }

    #[test]
    fn an_archive_with_no_page_of_the_subject_is_not_painted_as_a_fault() {
        for reason in [
            ArchiveDossierUnavailable::FoundationHasNoPage,
            ArchiveDossierUnavailable::SubjectNotDisclosed,
            ArchiveDossierUnavailable::PageNotMaterialized,
        ] {
            let read = read_without_archive_page(&subject("7"), reason, Vec::new());
            let segments = wiki_status_segments(Some(&read), &WikiFetchState::Idle);
            let stated = segments
                .iter()
                .find(|segment| segment.text.contains(dossier::unavailable_label(reason)))
                .unwrap_or_else(|| panic!("{reason:?} is still stated: {segments:?}"));
            assert_ne!(
                stated.tone,
                DossierTone::Crimson,
                "{reason:?} is an ordinary absence on a page with its own text"
            );
        }
        // A read that failed is a fault, and stays one.
        let failed = WikiFetchState::Failed {
            request: expected_request(&subject("7")),
            error: WikiFetchError::ReadFailed("the reader refused".into()),
        };
        let segments = wiki_status_segments(None, &failed);
        assert!(segments
            .iter()
            .all(|segment| segment.tone == DossierTone::Crimson));
    }

    // Fault 11: one absence once, and the provenance once.

    #[test]
    fn a_page_with_nothing_published_states_the_absence_once_and_its_provenance_once() {
        let read = read_without_archive_page(
            &subject("7"),
            ArchiveDossierUnavailable::FoundationHasNoPage,
            cards_with(ArchiveSubjectKind::Workplace, |kind| {
                CardOutcome::Missing(if kind == "business-work-change" {
                    NO_PRODUCTION_TEXT.to_owned()
                } else {
                    MISSING_TEXT.to_owned()
                })
            }),
        );
        assert_eq!(read.cards.len(), 15);
        let lines = fixtures::lines(&wiki_card_rows(Some(&read), "Wayne metal-parts workplace"));
        let shown = lines.join("\n");
        assert_eq!(
            count_of(&lines, MISSING_TEXT),
            1,
            "fourteen cards share one absence, and it is said once:\n{shown}"
        );
        assert_eq!(
            count_of(&lines, "The same holds for 13 other cards on this page."),
            1,
            "the page says how many cards the one line stands for:\n{shown}"
        );
        assert_eq!(
            count_of(&lines, NO_PRODUCTION_TEXT),
            1,
            "an absence of its own is never folded into another:\n{shown}"
        );
        assert_eq!(
            count_of(
                &lines,
                "Why did work at this workplace change at the committed period?"
            ),
            1,
            "the card with its own absence keeps its question:\n{shown}"
        );
        let citation = card::citation(&read.request);
        assert_eq!(
            count_of(&lines, &citation),
            1,
            "the view, the campaign and the period are cited once for the page:\n{shown}"
        );
        assert!(
            lines.last().is_some_and(|line| line.contains(&citation)),
            "the citation closes the page:\n{shown}"
        );
        for paragraph in [
            "Wayne metal-parts workplace is a business",
            "What the business owns and owes decides",
            "Where it works, what it keeps on hand and whom it employs.",
            "Where its money goes and what it buys.",
        ] {
            assert_eq!(
                count_of(&lines, paragraph),
                1,
                "the baseline text stays whole: {paragraph}\n{shown}"
            );
        }
    }

    #[test]
    fn cards_with_rows_keep_them_and_each_differing_outcome_is_stated() {
        let read = installed_read(subject("7"));
        let lines = fixtures::lines(&wiki_card_rows(Some(&read), "Wayne metal-parts workplace"));
        let shown = lines.join("\n");
        for wanted in [
            "Who is this business at the committed period?",
            "Spendable cash  $1.00 \u{2192} $2.00",
            "What does this business own and owe at the committed period?",
            MISSING_TEXT,
            "What did this business earn and spend in the committed period?",
            REFUSED_TEXT,
        ] {
            assert_eq!(count_of(&lines, wanted), 1, "{wanted}\n{shown}");
        }
        assert_eq!(
            count_of(&lines, "The same holds for"),
            0,
            "no card shares another's outcome here:\n{shown}"
        );
        assert_eq!(
            count_of(&lines, &card::citation(&read.request)),
            1,
            "three cards, one citation:\n{shown}"
        );
    }

    #[test]
    fn a_page_with_no_card_cites_no_read() {
        let place = fixtures::subject(ArchiveSubjectKind::Place, "2622000");
        let read = read_without_archive_page(
            &place,
            ArchiveDossierUnavailable::FoundationHasNoPage,
            Vec::new(),
        );
        let lines = fixtures::lines(&wiki_card_rows(Some(&read), "Detroit"));
        assert_eq!(
            count_of(&lines, "campaign"),
            0,
            "a page that read no card cites none: {lines:?}"
        );
    }

    // Fault 11, the coordinator's additions: a full-view card in the known-only view.

    /// The outcome the installed read holds for the card of this kind name.
    fn card_outcome<'a>(read: &'a WikiPageRead, kind: &str) -> &'a CardOutcome {
        read.cards
            .iter()
            .find_map(|(spec, outcome)| (spec.kind.as_str() == kind).then_some(outcome))
            .unwrap_or_else(|| panic!("the page serves the card {kind}"))
    }

    #[test]
    fn a_known_only_agency_page_leaves_out_the_card_its_text_already_speaks_for() {
        let read = fetch_page(fixtures::agency_request(fixtures::known_agency()))
            .expect("a known-only live page reads no database");
        let lines = fixtures::lines(&wiki_card_rows(Some(&read), "City PD"));
        let shown = lines.join("\n");
        assert_eq!(
            count_of(&lines, "What did this agency decide this period?"),
            0,
            "the full-view card's heading is not painted in play:\n{shown}"
        );
        assert_eq!(
            count_of(&lines, "KNOWN ONLY"),
            0,
            "the full-view card's refusal is not painted in play:\n{shown}"
        );
        assert_eq!(
            count_of(
                &lines,
                "No organization reads them in play; the full view does."
            ),
            1,
            "the page's own text states the limit once:\n{shown}"
        );
        assert_eq!(
            count_of(&lines, "What has this agency done to us?"),
            1,
            "the card play can read is painted:\n{shown}"
        );
        assert_eq!(
            count_of(&lines, &card::citation(&read.request)),
            1,
            "one citation, for the card that was read:\n{shown}"
        );
        // The card's own data still names its refusal.
        assert!(
            matches!(
                card_outcome(&read, "agency-acts"),
                CardOutcome::Refused(why) if why.contains("full view")
            ),
            "the card keeps its refusal: {:?}",
            card_outcome(&read, "agency-acts")
        );
    }

    #[test]
    fn a_known_only_stoppage_page_and_class_page_leave_out_their_full_view_cards() {
        let stoppage = fetch_page(fixtures::stoppage_request(
            OrganizerKnowledge::SubjectNotHeld,
        ))
        .expect("a known-only live page reads no database");
        let lines = fixtures::lines(&wiki_card_rows(Some(&stoppage), "The stoppage"));
        let shown = lines.join("\n");
        assert_eq!(
            count_of(&lines, "Who stopped, and did the employer give way?"),
            0,
            "{shown}"
        );
        assert_eq!(count_of(&lines, "KNOWN ONLY"), 0, "{shown}");
        assert_eq!(
            count_of(&lines, "the full view"),
            1,
            "the page's own text states the limit once:\n{shown}"
        );
        assert_eq!(
            count_of(&lines, "What did we ask, where, and can we hold out?"),
            1,
            "the card play can read keeps its place:\n{shown}"
        );
        assert!(matches!(
            card_outcome(&stoppage, "stoppage-record"),
            CardOutcome::Refused(why) if why.contains("full view")
        ));

        let class = fetch_page(fixtures::class_request())
            .expect("a known-only live page reads no database");
        let lines = fixtures::lines(&wiki_card_rows(
            Some(&class),
            "Labor aristocracy of Wayne County",
        ));
        let shown = lines.join("\n");
        let questions = card::cards_for(ArchiveSubjectKind::Class).map(|spec| spec.question);
        for heading in questions.chain(["Nothing grants the organization a reading of a class yet"])
        {
            assert_eq!(count_of(&lines, heading), 0, "{heading}\n{shown}");
        }
        assert_eq!(
            count_of(&lines, "the full view"),
            1,
            "the page's own text states the limit once:\n{shown}"
        );
        assert_eq!(
            count_of(&lines, "campaign"),
            0,
            "no card was read, so none is cited:\n{shown}"
        );
        for kind in ["class-standing", "class-ties"] {
            assert!(
                matches!(card_outcome(&class, kind), CardOutcome::Missing(why) if why.contains("Nothing grants")),
                "{kind} keeps its own line in its data"
            );
        }
    }

    /// One row of one word.
    fn one_row(text: &str) -> CardOutcome {
        CardOutcome::Rows(vec![vec![DossierSegment {
            text: text.to_owned(),
            tone: DossierTone::Bone,
        }]])
    }

    #[test]
    fn a_full_view_card_is_painted_in_the_full_view_and_wherever_it_holds_rows() {
        for visibility in [
            ObserverVisibility::FullObserver,
            ObserverVisibility::KnownPreview,
        ] {
            let request = CardRequest {
                visibility,
                ..fixtures::agency_request(fixtures::known_agency())
            };
            let read = WikiPageRead {
                request,
                archive: None,
                cards: cards_with(ArchiveSubjectKind::Agency, |kind| {
                    one_row(&format!("rows of {kind}"))
                }),
            };
            let lines = fixtures::lines(&wiki_card_rows(Some(&read), "City PD"));
            let shown = lines.join("\n");
            for wanted in [
                "What did this agency decide this period?",
                "rows of agency-acts",
                "rows of agency-record",
            ] {
                assert_eq!(
                    count_of(&lines, wanted),
                    1,
                    "{visibility:?}: {wanted}\n{shown}"
                );
            }
        }
    }

    #[test]
    fn a_live_page_states_its_view_and_period_and_no_word_of_the_archive() {
        let read = fetch_page(fixtures::agency_request(fixtures::known_agency()))
            .expect("a known-only live page reads no database");
        let status: String = wiki_status_segments(Some(&read), &WikiFetchState::Idle)
            .iter()
            .map(|segment| segment.text.as_str())
            .collect();
        assert_eq!(status, "known-only view \u{b7} committed period 3");
    }

    #[test]
    fn the_class_page_asks_of_household_groups() {
        let question = page_question(ArchiveSubjectKind::Class);
        assert!(
            !question
                .replace("household group", "")
                .contains("household"),
            "the reader counts household groups: {question}"
        );
    }

    // Fault 12: every character a page paints is in the face that paints it.

    /// Whether the face that paints `role` holds `character`.
    ///
    /// The exact role is Bevy's bundled Fira Mono subset. Its character map was read on
    /// 2026-12-16: U+0020 to U+007E and nothing else. Each other role is a shipped file, as
    /// `visual_assets::fonts` embeds it, and its character map is read here.
    fn face_holds(role: ObserverFontRole, character: char) -> bool {
        let file: &[u8] = match role {
            ObserverFontRole::Exact => return (' '..='~').contains(&character),
            ObserverFontRole::Body => include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/fonts/SourceSans3[wght].ttf"
            )),
            ObserverFontRole::Display => include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/fonts/BarlowCondensed-SemiBold.ttf"
            )),
            ObserverFontRole::Script => include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../../assets/fonts/PinyonScript-Regular.ttf"
            )),
        };
        Face::parse(file, 0)
            .expect("the shipped face parses")
            .glyph_index(character)
            .is_some()
    }

    /// Each character of `texts` that the face of `role` lacks, with the text it was first met
    /// in. Empty when the face holds every character.
    fn unheld<'a>(role: ObserverFontRole, texts: impl Iterator<Item = &'a str>) -> Vec<String> {
        let mut met: BTreeMap<char, &'a str> = BTreeMap::new();
        for text in texts {
            for character in text.chars() {
                met.entry(character).or_insert(text);
            }
        }
        met.into_iter()
            .filter(|(character, _)| !face_holds(role, *character))
            .map(|(character, text)| {
                format!(
                    "U+{:04X} {character:?}, first in {:?}",
                    u32::from(character),
                    text.chars().take(70).collect::<String>()
                )
            })
            .collect()
    }

    fn same_role(left: ObserverFontRole, right: ObserverFontRole) -> bool {
        std::mem::discriminant(&left) == std::mem::discriminant(&right)
    }

    const ROLES: [(&str, ObserverFontRole); 4] = [
        ("body", ObserverFontRole::Body),
        ("display", ObserverFontRole::Display),
        ("script", ObserverFontRole::Script),
        ("exact", ObserverFontRole::Exact),
    ];

    /// Every text the app has painted in the face of `role`.
    fn painted_in(app: &mut App, role: ObserverFontRole) -> Vec<String> {
        let world = app.world_mut();
        let mut texts: Vec<String> = world
            .query::<(&ObserverFontRole, &Text)>()
            .iter(world)
            .filter(|(painted, _)| same_role(**painted, role))
            .map(|(_, text)| text.0.clone())
            .collect();
        texts.extend(
            world
                .query::<(&ObserverFontRole, &TextSpan)>()
                .iter(world)
                .filter(|(painted, _)| same_role(**painted, role))
                .map(|(_, span)| span.0.clone()),
        );
        texts
    }

    /// The one role every text under `zone` is painted in.
    fn role_of_zone(app: &mut App, zone: WikiZone) -> ObserverFontRole {
        let root = zone_entity(app, zone);
        let mut roles: Vec<ObserverFontRole> = Vec::new();
        let mut pending = vec![root];
        while let Some(entity) = pending.pop() {
            let holds_text = app.world().get::<TextSpan>(entity).is_some()
                || app.world().get::<Text>(entity).is_some();
            if let (true, Some(role)) = (holds_text, app.world().get::<ObserverFontRole>(entity)) {
                roles.push(*role);
            }
            if let Some(children) = app.world().get::<Children>(entity) {
                pending.extend(children.iter());
            }
        }
        let first = *roles.first().expect("the zone is painted with text");
        assert!(
            roles.iter().all(|role| same_role(*role, first)),
            "{zone:?} is painted in more than one face"
        );
        first
    }

    #[test]
    fn every_character_a_painted_page_shows_is_in_the_face_that_paints_it() {
        // The county page of the play check, with its Wikipedia text and credit, and the
        // business page, whose rows hold an arrow.
        let county = page_of(ArchiveSubjectKind::County, "26163", "Wayne County, MI");
        let county_read = read_without_archive_page(
            county.subject(),
            ArchiveDossierUnavailable::FoundationHasNoPage,
            cards_with(ArchiveSubjectKind::County, |_| {
                CardOutcome::Missing(NO_PRODUCTION_TEXT.to_owned())
            }),
        );
        let pages = [
            painted_page(county, Some(county_read), WikiFetchState::Idle),
            painted_page(
                target("7"),
                Some(installed_read(subject("7"))),
                WikiFetchState::Idle,
            ),
            painted_page(target("7"), None, read_in_flight()),
        ];
        for mut app in pages {
            let title = zone_text(&mut app, WikiZone::Title);
            let mut painted = 0;
            for (name, role) in ROLES {
                let texts = painted_in(&mut app, role);
                painted += texts.len();
                let missing = unheld(role, texts.iter().map(String::as_str));
                assert!(
                    missing.is_empty(),
                    "the {name} face lacks characters the page {title:?} paints in it: {missing:#?}"
                );
            }
            assert!(painted > 5, "the page {title:?} is painted");
        }
    }

    /// The baseline text of one page, as its template renders it.
    fn baseline_texts(
        kind: ArchiveSubjectKind,
        title: &str,
        subject_id: &str,
        visibility: ObserverVisibility,
    ) -> Vec<String> {
        let page = template::PageContext {
            title: title.to_owned(),
            visibility,
            period: 1_234_567_890,
            subject_id: subject_id.to_owned(),
        };
        template::render(kind, &page)
            .unwrap_or_else(|error| panic!("{kind:?} {subject_id}: {error}"))
            .into_iter()
            .filter_map(|block| {
                if let PageBlock::Text(text) = block {
                    Some(text)
                } else {
                    None
                }
            })
            .collect()
    }

    /// The name of every county on the map, and the baseline text of every county's page.
    fn county_titles_and_texts() -> (Vec<String>, Vec<String>) {
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("the shipped atlas parses");
        assert_eq!(atlas.len(), 3222);
        let mut titles: Vec<String> = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        for index in 0..atlas.len() {
            let county = atlas.county(index).expect("an index below the length");
            titles.push(county.name.to_owned());
            let page = baseline_texts(
                ArchiveSubjectKind::County,
                county.name,
                county.fips,
                ObserverVisibility::KnownPreview,
            );
            assert!(
                page.iter()
                    .any(|text| text.starts_with("Adapted from the Wikipedia article")),
                "county {} carries its Wikipedia text and credit",
                county.fips
            );
            texts.extend(page);
        }
        (titles, texts)
    }

    /// The baseline text of a page of every kind in both views, and of every class.
    fn kind_texts() -> Vec<String> {
        let classes: Vec<String> = ClassRelation::ALL
            .iter()
            .map(|relation| format!("26163-{}", relation.tag()))
            .collect();
        let mut texts: Vec<String> = Vec::new();
        for visibility in [
            ObserverVisibility::FullObserver,
            ObserverVisibility::KnownPreview,
        ] {
            for kind in ArchiveSubjectKind::ALL {
                let ids: Vec<&str> = match kind {
                    ArchiveSubjectKind::Class => classes.iter().map(String::as_str).collect(),
                    ArchiveSubjectKind::County => vec!["26163"],
                    ArchiveSubjectKind::Place => vec!["2622000"],
                    ArchiveSubjectKind::Stoppage => vec!["90-3"],
                    ArchiveSubjectKind::Agency
                    | ArchiveSubjectKind::Organization
                    | ArchiveSubjectKind::Workplace => vec!["7"],
                };
                for id in ids {
                    texts.extend(baseline_texts(kind, "The subject", id, visibility));
                }
            }
        }
        texts
    }

    #[test]
    fn every_page_text_of_every_county_and_kind_is_in_the_face_of_its_zone() {
        let mut app = painted_panel();
        let cards_role = role_of_zone(&mut app, WikiZone::Cards);
        let title_role = role_of_zone(&mut app, WikiZone::Title);

        let (titles, mut texts) = county_titles_and_texts();
        texts.extend(kind_texts());
        texts.extend(
            crate::wiki::registry::WIKI_CARDS
                .iter()
                .map(|spec| spec.question.to_owned()),
        );
        // What the page itself writes into the zone around the cards.
        let read = read_without_archive_page(
            &subject("7"),
            ArchiveDossierUnavailable::FoundationHasNoPage,
            cards_with(ArchiveSubjectKind::Workplace, |_| {
                CardOutcome::Missing(MISSING_TEXT.to_owned())
            }),
        );
        texts.extend(fixtures::lines(&wiki_card_rows(Some(&read), "The subject")));
        texts.extend(fixtures::lines(&wiki_card_rows(None, "The subject")));

        let missing = unheld(cards_role, texts.iter().map(String::as_str));
        assert!(
            missing.is_empty(),
            "the face of the cards zone lacks {} characters of the page texts: {missing:#?}",
            missing.len()
        );
        let missing = unheld(title_role, titles.iter().map(String::as_str));
        assert!(
            missing.is_empty(),
            "the face of the title lacks characters of the county names: {missing:#?}"
        );
    }

    #[test]
    fn escape_closes_the_open_page_and_is_claimed_from_the_game_menu() {
        let mut app = plugin_app(current_read(), WikiFetchState::Idle);
        let press = |app: &mut App| {
            let mut keys = ButtonInput::<KeyCode>::default();
            keys.press(KeyCode::Escape);
            app.insert_resource(keys)
                .insert_resource(ObserverKeyboardClaim::default());
            app.update();
            app.world()
                .resource::<ObserverKeyboardClaim>()
                .claimed(KeyCode::Escape)
        };
        assert!(press(&mut app), "the page takes the key");
        assert_eq!(app.world().resource::<WikiNavigation>().current(), None);
        assert!(!press(&mut app), "with no page open the menu gets it");
    }

    #[test]
    fn close_stands_over_the_part_that_scrolls() {
        let mut app = plugin_app(current_read(), WikiFetchState::Idle);
        let close = control_entity(&mut app, &WikiControl::Close);
        let world = app.world_mut();
        let body = world
            .query_filtered::<Entity, With<WikiPageBody>>()
            .single(world)
            .expect("one page body");
        let mut above = Vec::new();
        let mut at = close;
        while let Some(parent) = world.get::<ChildOf>(at) {
            at = parent.parent();
            above.push(at);
        }
        assert!(!above.contains(&body), "Close would scroll away");
        assert!(world.get::<WikiPageRoot>(at).is_some());
    }

    // Fault 14: a newly opened page starts at the top.

    fn page_scroll(app: &mut App) -> f32 {
        let world = app.world_mut();
        world
            .query_filtered::<&ScrollPosition, With<WikiPageBody>>()
            .single(world)
            .expect("one page panel")
            .y
    }

    fn scroll_page_to(app: &mut App, y: f32) {
        let world = app.world_mut();
        world
            .query_filtered::<&mut ScrollPosition, With<WikiPageBody>>()
            .single_mut(world)
            .expect("one page panel")
            .y = y;
    }

    fn frames(app: &mut App) {
        for _ in 0..3 {
            app.update();
        }
    }

    #[test]
    fn a_newly_opened_page_starts_at_the_top_and_a_repaint_keeps_the_readers_place() {
        let mut app = painted_panel();
        scroll_page_to(&mut app, 300.0);

        // A repaint of the page already shown: its read is installed anew.
        let title = zone_entity(&mut app, WikiZone::Title);
        let painted = first_child(&app, title);
        app.world_mut()
            .resource_mut::<InstalledWikiPage>()
            .set_changed();
        frames(&mut app);
        assert_ne!(first_child(&app, title), painted, "the page was repainted");
        assert_eq!(
            page_scroll(&mut app).to_bits(),
            300.0_f32.to_bits(),
            "a repaint of the same page does not move the reader"
        );

        // A link opens another page.
        app.world_mut()
            .write_message(WikiControl::Link(target("9")));
        frames(&mut app);
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            Some(&target("9"))
        );
        assert_eq!(
            page_scroll(&mut app).to_bits(),
            0.0_f32.to_bits(),
            "a newly opened page starts at the top"
        );

        // Back shows a page anew, so it starts at the top as well.
        scroll_page_to(&mut app, 120.0);
        app.world_mut().write_message(WikiControl::Back);
        frames(&mut app);
        assert_eq!(
            app.world().resource::<WikiNavigation>().current(),
            Some(&target("7"))
        );
        assert_eq!(page_scroll(&mut app).to_bits(), 0.0_f32.to_bits());

        // A menu over the page hides it and keeps the reader's place.
        scroll_page_to(&mut app, 80.0);
        support::put_at_keeping_place(&mut app, NavigationSnapshot::pause_menu());
        frames(&mut app);
        support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
        frames(&mut app);
        assert_eq!(
            page_scroll(&mut app).to_bits(),
            80.0_f32.to_bits(),
            "a page that was only covered keeps the reader's place"
        );

        // A page closed and opened again is a newly opened page.
        app.world_mut().write_message(WikiControl::Close);
        frames(&mut app);
        assert_eq!(app.world().resource::<WikiNavigation>().current(), None);
        app.world_mut()
            .write_message(WikiControl::Link(target("7")));
        frames(&mut app);
        assert_eq!(page_scroll(&mut app).to_bits(), 0.0_f32.to_bits());
    }

    // ---- The play check of 2026-12-16, third run: fault 17 ----

    const READING_LINE: &str = "Reading the committed observation";

    /// A read of `page` that never ends.
    fn in_flight_for(page: &WikiPageTarget) -> WikiFetchState {
        WikiFetchState::InFlight {
            target: page.clone(),
            request: expected_request(page.subject()),
            task: AsyncComputeTaskPool::get_or_init(TaskPool::default)
                .spawn(std::future::pending::<Result<WikiPageRead, WikiFetchError>>()),
        }
    }

    #[test]
    fn a_page_being_read_shows_its_opening_text_and_then_the_reading_line() {
        for (kind, id, opening, after_a_card) in [
            (
                ArchiveSubjectKind::County,
                "26163",
                "The subject is a county: the local arm of the settler state.",
                Some("The county moves with the country around it."),
            ),
            (
                ArchiveSubjectKind::Workplace,
                "7",
                "The subject is a business: a place where people sell their hours",
                Some("What the business owns and owes"),
            ),
            (
                ArchiveSubjectKind::Organization,
                "90",
                "The subject is an organization.",
                None,
            ),
        ] {
            let page = page_of(kind, id, "The subject");
            let mut app = painted_page(page.clone(), None, in_flight_for(&page));
            let cards = zone_text(&mut app, WikiZone::Cards);
            assert!(
                cards.starts_with(opening),
                "{kind:?} opens with its own text while it is read: {cards}"
            );
            assert!(
                cards
                    .trim_end()
                    .ends_with("Reading the committed observation…"),
                "{kind:?} ends with the reading line: {cards}"
            );
            assert_eq!(cards.matches(READING_LINE).count(), 1, "{kind:?}: {cards}");
            if let Some(later) = after_a_card {
                assert!(
                    !cards.contains(later),
                    "{kind:?} shows text that leads to a card not read yet: {cards}"
                );
            }
        }
        // The county's page carries its background and the credit before its first card.
        let county = page_of(ArchiveSubjectKind::County, "26163", "Wayne County");
        let mut app = painted_page(county.clone(), None, in_flight_for(&county));
        let cards = zone_text(&mut app, WikiZone::Cards);
        assert!(
            cards.contains("Adapted from the Wikipedia article"),
            "{cards}"
        );
    }
}
