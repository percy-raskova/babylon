//! The read of a county's class hypergraph for the viewed period (ADR342).
//!
//! The read follows the one loader pattern of rule UI-07. Its key is one committed
//! observation: the session's context, the county, the foundation and the tick identity. Its
//! result is the graph the reader returned, or the named refusal. It never holds an invented
//! value, a default or a zero. No status type exists: the task in flight and the result say
//! where the read stands.
//!
//! The client shows the class values in three places: the Classes workspace, which draws Wayne
//! County, the closing report of a completed campaign, whose verdict counts where the county's
//! persons survive, and the wiki page of a class (ADR354), which takes its county's graph from
//! this reading. One read serves them all, and it serves every card of a page.
//!
//! The view decides which reading is asked for (UI-09). The full view reads the whole county
//! graph, with each named owner. The known-only view reads the county's public statistics
//! (the call of 2026-12-17: county aggregates are census and tax-return figures): the class
//! totals, the workforce groups by function and every owner as one node, with no company
//! named and no figure of one household, one workplace or one company. A full reading that
//! answers a known-only key is refused and never held. The wiki page of a class is a page of
//! the full view alone.
//!
//! The bar at the foot of every workspace shows Wayne's Φ, so the client asks wherever the player
//! stands in a game. The first read of a session admits the campaign's founding, so it runs while
//! the player reads the period's news, and the hypergraph stands ready when it opens. The reading
//! turns from the class values when the place or the view changes. The graph of the observation the reading turned
//! from stays in memory, so the same committed observation is not read from the database
//! twice: the page a class tooltip opens, and the way back to the workspace, show it at once.
//! Nothing of it stays when its view ends.

use std::collections::BTreeSet;

use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::SiteId;
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{
    ClassNode, ClassRelation, CountyClassGraph, FrameEvidence, ObserverEconomyError,
    ObserverEconomyReader, ObserverMaterialCursor, PublicClassGraph, SavedReadings,
};
use bevy::prelude::*;

use crate::classes::topology::Topology;
use crate::cli;
use crate::errand::Errand;
use crate::navigation::{Navigation, Perspective, WorldLive};
use crate::observer::ObserverSession;
use crate::observer_io::{self, ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;
use crate::organizer::{OrganizerClient, OurCounty};
use crate::turn_on_screen::TurnOnScreen;
use crate::wiki::nav::WikiNavigation;

/// The FIPS code of Wayne County, Michigan: the one county the workspace shows.
pub(crate) const WAYNE_FIPS: [u8; 5] = *b"26163";

/// What the workspace says while no observation is asked for.
pub(crate) const NOT_READ: &str = "The picture of Wayne County isn't drawn yet.";

/// The county the workspace shows.
pub(crate) fn wayne() -> CountyGeoid {
    CountyGeoid::try_from(WAYNE_FIPS).expect("the authored FIPS code is five ASCII digits")
}

/// One committed observation of one county's class hypergraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClassGraphKey {
    pub(crate) turn: TurnOnScreen,
    pub(crate) county: CountyGeoid,
    /// The workplaces that the organization knows from the inside, in its own view. The full view needs no leave.
    pub(crate) inside: BTreeSet<SiteId>,
}

impl ClassGraphKey {
    /// Whether `other` names the same committed observation in the same view. The generation
    /// of the session's reads is left out: one committed period under one tick identity holds
    /// one graph, however often the session asked for it.
    fn same_observation(&self, other: &Self) -> bool {
        self.county == other.county && self.inside == other.inside && self.turn.is(&other.turn)
    }
}

/// The committed observation of one county that a wiki page asks the reading about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PageObservation {
    pub(crate) campaign: CampaignId,
    /// The committed period.
    pub(crate) tick: u64,
    pub(crate) county: CountyGeoid,
    /// The foundation digest the page's request binds.
    pub(crate) foundation: [u8; 32],
    /// The tick identity the page's request binds.
    pub(crate) tick_hash: [u8; 32],
}

/// What one read of the kept graph brings back: the class hypergraph, and who gave hours to what (ADR573). The kept
/// graph is large, so it is loaded once for both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CountyRead {
    pub(crate) graph: ClassGraph,
    /// `None` only where a test reads the classes alone.
    pub(crate) topology: Option<Topology>,
}

impl From<ClassGraph> for CountyRead {
    fn from(graph: ClassGraph) -> Self {
        Self {
            graph,
            topology: None,
        }
    }
}

/// The graph of an observation the reading turned from.
#[derive(Debug)]
struct HeldGraph {
    key: ClassGraphKey,
    read: CountyRead,
}

/// One county's class hypergraph as one view reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClassGraph {
    /// The full view's reading: every sum and each named owner. Boxed, as it is the larger.
    Full(Box<CountyClassGraph>),
    /// The known-only view's reading: the county's public statistics.
    Public(PublicClassGraph),
}

impl ClassGraph {
    /// The class nodes of the reading, in class order: all six in the full view, those the
    /// public reading does not withhold in the known-only view.
    pub(crate) fn classes(&self) -> &[ClassNode] {
        match self {
            Self::Full(graph) => &graph.classes,
            Self::Public(graph) => &graph.classes,
        }
    }

    /// The sums of the two classes that work for a wage; `None` where the reading withholds or lacks a part of them.
    pub(crate) fn wage_workers(&self) -> Option<WageWorkers> {
        if let Self::Public(public) = self {
            if !public.withheld_classes.is_empty() {
                return None;
            }
        }
        let mut sum = WageWorkers::default();
        for relation in SELL_THEIR_HOURS {
            let class = self
                .classes()
                .iter()
                .find(|class| class.relation == relation)?;
            sum = WageWorkers {
                given: sum.given.checked_add(class.hours_given_micros?)?,
                worth: sum.worth.checked_add(class.hours_commanded_micros)?,
                rent: sum.rent.checked_add(class.imperial_rent_micros?)?,
            };
        }
        (sum.given > 0).then_some(sum)
    }

    /// The view that may hold this reading.
    pub(crate) const fn perspective(&self) -> Perspective {
        match self {
            Self::Full(_) => Perspective::FullObserver,
            Self::Public(_) => Perspective::PlayerKnowledge,
        }
    }
}

/// The classes of the people who work for a wage.
pub(crate) const SELL_THEIR_HOURS: [ClassRelation; 2] =
    [ClassRelation::Proletariat, ClassRelation::LabourAristocracy];

/// The county's work for a wage and its imperial rent, in millionths of an hour.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct WageWorkers {
    /// The hours they gave.
    pub(crate) given: u64,
    /// The hours that their pay is worth at the world's average pay.
    pub(crate) worth: u64,
    /// The hours their pay is worth past those they gave.
    pub(crate) rent: u64,
}

/// Why a read returned no graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ClassGraphRefusal {
    /// The viewed period is the founding, and a class reading is stored when a period closes.
    NoPeriodClosed,
    /// The campaign's opening seeded no class hypergraph, so no period stores one.
    NotCaptured,
    /// The viewed period is older than the last two, and the class reading is kept for those
    /// alone.
    NotKept,
    /// The committed period is no longer the one the frame was installed from.
    SourceChanged,
    /// The reader refused for another reason, which the words name.
    Unavailable(ObserverEconomyError),
}

impl From<ObserverEconomyError> for ClassGraphRefusal {
    fn from(error: ObserverEconomyError) -> Self {
        match error {
            ObserverEconomyError::ClassHypergraphNotCaptured => Self::NotCaptured,
            ObserverEconomyError::ClassHypergraphPeriodNotKept => Self::NotKept,
            ObserverEconomyError::SourceChanged => Self::SourceChanged,
            other => Self::Unavailable(other),
        }
    }
}

impl ClassGraphRefusal {
    /// The words the workspace shows in place of the graph.
    pub(crate) fn words(self) -> String {
        match self {
            Self::NoPeriodClosed => {
                "This picture is drawn when the first period closes. Advance one period to see who works for whom.".into()
            }
            Self::NotCaptured => "This game was started before the picture of its classes was kept, so there is none to draw.".into(),
            Self::NotKept => "Only the last two periods are kept here, and this one is older.".into(),
            Self::SourceChanged => "The period moved on while this was being drawn.".into(),
            Self::Unavailable(error) => {
                format!("The picture of Wayne County couldn't be drawn ({error}).")
            }
        }
    }
}

/// The class hypergraph of the observation the client shows, as the last read left it.
#[derive(Resource, Default, Debug)]
pub(crate) struct ClassGraphReading {
    key: Option<ClassGraphKey>,
    result: Option<Result<CountyRead, ClassGraphRefusal>>,
    /// The graph of the last observation the reading turned from, for a later ask of the
    /// same observation. It is in no result while it waits here.
    held: Option<HeldGraph>,
}

impl ClassGraphReading {
    /// A reading of `key` as its read left it, for a test that needs no application.
    #[cfg(test)]
    pub(crate) fn of<R: Into<CountyRead>>(
        key: ClassGraphKey,
        result: Result<R, ClassGraphRefusal>,
    ) -> Self {
        Self {
            key: Some(key),
            result: Some(result.map(R::into)),
            held: None,
        }
    }

    /// The observation asked for; `None` where no class value shows, while the view is
    /// changing and while no frame of the viewed period is installed.
    pub(crate) fn key(&self) -> Option<&ClassGraphKey> {
        self.key.as_ref()
    }

    /// The result for the observation asked for; `None` while its read is in flight.
    #[cfg(test)]
    pub(crate) fn result(&self) -> Option<Result<&ClassGraph, ClassGraphRefusal>> {
        let result = self.result.as_ref()?.as_ref();
        Some(result.map(|read| &read.graph).map_err(|refusal| *refusal))
    }

    /// The graph of the observation asked for, when its read returned one.
    pub(crate) fn graph(&self) -> Option<&ClassGraph> {
        Some(&self.result.as_ref()?.as_ref().ok()?.graph)
    }

    /// Who gave hours to what in that observation.
    pub(crate) fn topology(&self) -> Option<&Topology> {
        self.result.as_ref()?.as_ref().ok()?.topology.as_ref()
    }

    /// The result of the read of `page` in the full view; `None` while that read is in flight
    /// and while the reading is of another observation.
    pub(crate) fn result_of(
        &self,
        page: &PageObservation,
    ) -> Option<Result<&CountyClassGraph, ClassGraphRefusal>> {
        let key = self.key.as_ref()?;
        let asked = key.turn.context.campaign == page.campaign
            && key.turn.context.perspective == Perspective::FullObserver
            && key.turn.context.tick == page.tick
            && key.county == page.county
            && cli::identity_bytes(&key.turn.foundation) == Some(page.foundation)
            && key.turn.tick_hash.as_deref().and_then(cli::identity_bytes) == Some(page.tick_hash);
        if !asked {
            return None;
        }
        match self.result.as_ref()?.as_ref().map(|read| &read.graph) {
            Ok(ClassGraph::Full(graph)) => Some(Ok(graph)),
            // `take` holds no public reading under a full-view key.
            Ok(ClassGraph::Public(_)) => None,
            Err(refusal) => Some(Err(*refusal)),
        }
    }

    /// The graph read for `period`, when the read of that period returned one.
    pub(crate) fn graph_at(&self, period: u64) -> Option<&ClassGraph> {
        self.key
            .as_ref()
            .filter(|key| key.turn.context.tick == period)
            .and(self.graph())
    }

    /// Why no graph shows; `None` while one does and while its read is under way.
    pub(crate) fn refusal(&self) -> Option<ClassGraphRefusal> {
        self.result.as_ref()?.as_ref().err().copied()
    }

    /// The words the workspace shows in place of the graph; `None` while a graph shows.
    pub(crate) fn words(&self) -> Option<String> {
        let Some(key) = &self.key else {
            return Some(NOT_READ.into());
        };
        match &self.result {
            Some(Ok(_)) => None,
            Some(Err(refusal)) => Some(refusal.words()),
            None => Some(format!(
                "Drawing Wayne County as period {} closed…",
                key.turn.context.tick
            )),
        }
    }

    /// Turns to `wanted`. A result stays only while its own observation is asked for. The
    /// graph of the observation left is kept aside, and comes back as the result when the
    /// same observation is asked for again, so that observation is read once.
    fn turn_to(&mut self, wanted: Option<ClassGraphKey>) {
        if self.key == wanted {
            return;
        }
        let left = match (self.key.take(), self.result.take()) {
            (Some(key), Some(Ok(read))) => Some(HeldGraph { key, read }),
            _ => None,
        };
        let held = self.held.take();
        // The founding stores no class reading, so no read is asked of the database.
        let founding = wanted
            .as_ref()
            .is_some_and(|key| key.turn.context.tick == 0);
        (self.result, self.held) = match (held, &wanted) {
            (held, _) if founding => (Some(Err(ClassGraphRefusal::NoPeriodClosed)), left.or(held)),
            (Some(held), Some(key)) if held.key.same_observation(key) => {
                (Some(Ok(held.read)), left)
            }
            (held, _) => (None, left.or(held)),
        };
        self.key = wanted;
    }

    /// Whether the reading keeps a graph aside that is not of `view`.
    fn holds_another_view(&self, view: Option<Perspective>) -> bool {
        self.held
            .as_ref()
            .is_some_and(|held| Some(held.key.turn.context.perspective) != view)
    }

    /// Forgets the graph kept aside, so nothing of a view stays when that view ends.
    fn forget_held(&mut self) {
        self.held = None;
    }

    /// Takes the answer of the read of `key`, and drops the answer of any other observation.
    ///
    /// A reading of another view than the key's is refused (`Authority`) and not held, so
    /// no full-view value reaches a known-only page.
    fn take(&mut self, key: &ClassGraphKey, answer: Answer) {
        if self.key.as_ref() != Some(key) {
            return;
        }
        let answer = answer.and_then(|read| {
            if read.graph.perspective() == key.turn.context.perspective {
                Ok(read)
            } else {
                Err(ObserverEconomyError::Authority)
            }
        });
        self.result = Some(answer.map_err(ClassGraphRefusal::from));
    }
}

pub(crate) type Answer = Result<CountyRead, ObserverEconomyError>;

/// The read itself, as a value, so that a test answers without a database.
pub(crate) type Source = fn(Access, &ClassGraphKey) -> Answer;

/// What a read reaches its period through.
#[derive(Default)]
pub(crate) struct Access {
    reader: Option<ObserverEconomyReader>,
    /// What the full view on screen already holds.
    held: Option<Held>,
    /// Whether what is saved of the period is still being written.
    coming: bool,
}

/// What a full view holds of its period: what was saved of it, or the books themselves.
pub(crate) enum Held {
    Saved(SavedReadings),
    Books(Box<ObserverMaterialCursor>),
}

impl Held {
    /// What the full view of `campaign` on screen holds. A reader checks the period it is of.
    pub(crate) fn of(cache: &ObservationCache, campaign: CampaignId) -> Option<Self> {
        let books = || Some(Self::Books(Box::new(cache.full_evidence(campaign)?.1)));
        let saved = cache.saved_readings(campaign).map(Self::Saved);
        saved.or_else(books)
    }

    pub(crate) const fn evidence(&self) -> FrameEvidence<'_> {
        match self {
            Self::Saved(saved) => FrameEvidence::Saved(saved),
            Self::Books(books) => FrameEvidence::Cursor(books),
        }
    }
}

/// The one read in flight and the function that answers it.
#[derive(Resource)]
struct Worker {
    source: Source,
    errand: Errand<ClassGraphKey, Answer>,
    /// The reader of the last read. Its clones share one admission of the campaign's founding, which takes the
    /// longest part of the first read, so the reads of later periods and of the other view find it done.
    kept_reader: Option<ObserverEconomyReader>,
}

impl Default for Worker {
    fn default() -> Self {
        Self {
            source: read,
            errand: Errand::default(),
            kept_reader: None,
        }
    }
}

impl Worker {
    /// The reader of the next read: the session's, else the last one's, else the one that `connect` makes.
    /// The session makes a new reader with each full view. It takes over the founding that the last one admitted, so a
    /// change of view reads no founding again and the client holds one.
    fn reader(
        &mut self,
        shared: Option<ObserverEconomyReader>,
        connect: impl FnOnce() -> Option<ObserverEconomyReader>,
    ) -> Option<ObserverEconomyReader> {
        if let Some(session) = shared {
            if let Some(last) = self.kept_reader.take() {
                session.share_founding_of(&last);
            }
            self.kept_reader = Some(session);
        }
        if self.kept_reader.is_none() {
            self.kept_reader = connect();
        }
        self.kept_reader.clone()
    }
}

/// One county's graph through the observer's reader, bound to the frame's identity, in the
/// reading of the key's view.
///
/// `reader` is the session's admitted reader when the cache holds one. The reader checks its
/// role, the campaign, the foundation and the tick identity again. The known-only view takes
/// the public sums, and the hours and the ties of the workplaces that the organization knows from
/// the inside: the reader cuts them out before it returns, so the client never holds a figure of
/// any other workplace there.
fn read(access: Access, key: &ClassGraphKey) -> Answer {
    let (foundation, hash) = key
        .turn
        .closed()
        .ok_or(ObserverEconomyError::SourceChanged)?;
    let reader = match access.reader {
        Some(reader) => reader,
        None => ObserverEconomyReader::from_observer_env()?,
    };
    let (campaign, tick) = (key.turn.context.campaign, key.turn.context.tick);
    // The hours come from what was saved as the period closed. The books of the whole world take a minute more.
    let held = access.held.or_else(|| {
        let saved = observer_io::saved_readings(&reader, (campaign, tick), access.coming);
        saved.map(Held::Saved)
    });
    let evidence = held.as_ref().map(Held::evidence);
    match key.turn.context.perspective {
        Perspective::FullObserver => reader
            .county_topology_for_frame(campaign, tick, key.county, (foundation, hash), evidence)
            .map(|(graph, topology)| CountyRead {
                graph: ClassGraph::Full(Box::new(graph)),
                topology: Some(Topology::Full(Box::new(topology))),
            }),
        Perspective::PlayerKnowledge => reader
            .county_known_topology_for_frame(
                campaign,
                tick,
                key.county,
                (foundation, hash),
                (&key.inside, evidence),
            )
            .map(|(graph, topology)| CountyRead {
                graph: ClassGraph::Public(graph),
                topology: Some(Topology::Known(Box::new(topology))),
            }),
    }
}

/// The county whose class values the client shows: in the full view, the county of the class page
/// that the wiki shows, else Wayne, whose Φ stands in the bar at the foot of every workspace. The
/// wiki page is a panel of the map's dossier rail, so it never shows with a page that draws Wayne.
/// `None` outside a game.
fn county_shown(position: &Navigation, wiki: Option<&WikiNavigation>) -> Option<CountyGeoid> {
    position.workspace()?;
    let shows = position.perspective() == Perspective::FullObserver && position.shows_dossier();
    let page = wiki
        .filter(|_| shows)
        .and_then(WikiNavigation::current)
        .and_then(|page| page.subject().class_parts())
        .and_then(|(county, _)| CountyGeoid::try_from(county).ok());
    Some(page.unwrap_or_else(wayne))
}

/// The observation of that county on screen; `None` while the view shown and the view of the
/// session's reads differ.
fn wanted(
    session: &ObserverSession,
    frame: &ObserverFrame,
    position: &Navigation,
    (wiki, organizer): (Option<&WikiNavigation>, Option<&OrganizerClient>),
) -> Option<ClassGraphKey> {
    if position.perspective() != session.context().perspective {
        return None;
    }
    let ours = organizer
        .filter(|_| position.perspective() == Perspective::PlayerKnowledge)
        .and_then(|client| OurCounty::of(client, session));
    Some(ClassGraphKey {
        county: county_shown(position, wiki)?,
        turn: TurnOnScreen::of(session, frame)?,
        inside: ours
            .into_iter()
            .flat_map(OurCounty::inside)
            .map(SiteId::from_bytes)
            .collect(),
    })
}

/// Keeps the reading on the observation the client shows. It runs only while the world is
/// live, as rule UI-03 asks of a system that keeps no change tick.
fn follow(
    session: Option<Res<ObserverSession>>,
    frame: Option<Res<ObserverFrame>>,
    cache: Option<Res<ObservationCache>>,
    (wiki, organizer): (Option<Res<WikiNavigation>>, Option<Res<OrganizerClient>>),
    position: Navigation,
    mut reading: ResMut<ClassGraphReading>,
    mut worker: ResMut<Worker>,
) {
    let wanted = session
        .as_deref()
        .zip(frame.as_deref())
        .and_then(|(session, frame)| {
            let asked = (wiki.as_deref(), organizer.as_deref());
            wanted(session, frame, &position, asked)
        });
    if reading.key != wanted {
        reading.turn_to(wanted);
    }
    let view = session
        .as_deref()
        .map(|session| session.context().perspective)
        .filter(|view| *view == position.perspective());
    if reading.holds_another_view(view) {
        reading.forget_held();
    }
    if let Some((asked, answer)) = worker.errand.back() {
        reading.take(&asked, answer);
    }
    if worker.errand.is_out() {
        return;
    }
    if let (Some(key), None) = (&reading.key, &reading.result) {
        let shared = cache.as_deref().and_then(ObservationCache::full_reader);
        // Without a reader, `read` answers with the refusal of the connection it tries.
        let reader = worker.reader(shared, || ObserverEconomyReader::from_observer_env().ok());
        let (campaign, tick) = (key.turn.context.campaign, key.turn.context.tick);
        let access = Access {
            reader,
            held: cache.as_deref().and_then(|cache| Held::of(cache, campaign)),
            coming: session
                .as_deref()
                .is_some_and(|session| observer_io::view_is_coming(tick, session.durable_tick)),
        };
        let source = worker.source;
        worker.errand.send(key, move |key| source(access, key));
    }
}

/// Registers the reading and the system that fills it.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<ClassGraphReading>()
        .init_resource::<Worker>()
        .add_systems(
            Update,
            follow
                .after(ObserverSet::Install)
                .before(ObserverSet::Paint)
                .run_if(in_state(WorldLive)),
        );
}

/// Test support: a committed view to read, and a read that answers without a database.
#[cfg(test)]
pub(crate) mod support {
    use std::collections::BTreeSet;
    use std::thread;
    use std::time::Duration;

    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
    use bevy::prelude::*;
    use uuid::Uuid;

    use super::{ClassGraphReading, Source, Worker};
    use crate::navigation::Perspective;
    use crate::observer::ObserverSession;
    use crate::observer_ui::ObserverFrame;

    pub(crate) const FOUNDATION: &str = "foundation";

    pub(crate) fn hash(period: u64) -> Option<String> {
        (period > 0).then(|| format!("hash-{period}"))
    }

    /// A reading that holds `graph` for the session's observation, as a settled read leaves it.
    pub(crate) fn holding(
        session: &ObserverSession,
        graph: super::ClassGraph,
    ) -> ClassGraphReading {
        ClassGraphReading {
            key: Some(super::ClassGraphKey {
                turn: super::TurnOnScreen {
                    context: session.context(),
                    foundation: FOUNDATION.into(),
                    tick_hash: hash(session.viewed_tick),
                },
                county: super::wayne(),
                inside: BTreeSet::new(),
            }),
            result: Some(Ok(graph.into())),
            held: None,
        }
    }

    /// Makes `source` the read of the workspace.
    pub(crate) fn read_with(app: &mut App, source: Source) {
        app.world_mut().resource_mut::<Worker>().source = source;
    }

    /// Installs the session and the frame of `period` in the session's view, as a committed
    /// view does: the full observer's frame in the full view, the known preview's in the
    /// known-only view.
    pub(crate) fn observe(app: &mut App, period: u64) {
        let world = app.world_mut();
        let campaign = CampaignId::from_uuid(Uuid::from_u128(7));
        let mut session = world
            .remove_resource::<ObserverSession>()
            .unwrap_or_else(|| ObserverSession::new(campaign));
        session.ready(period, hash(period));
        session.foundation_digest = Some(FOUNDATION.into());
        let visibility = match session.context().perspective {
            Perspective::FullObserver => ObserverVisibility::FullObserver,
            Perspective::PlayerKnowledge => ObserverVisibility::KnownPreview,
        };
        world.insert_resource(ObserverFrame(
            Some(ObserverEconomySnapshot {
                campaign_id: campaign.as_uuid().to_string(),
                resolve_tick: period,
                foundation_digest: FOUNDATION.into(),
                nominal_world_hash: None,
                tick_content_hash: hash(period),
                envelope_digest: None,
                visibility,
                counties: Vec::new(),
                production: None,
            }),
            None,
        ));
        world.insert_resource(session);
    }

    /// Runs frames until the reading holds a result.
    pub(crate) fn settle(app: &mut App) {
        for _ in 0..2000 {
            app.update();
            let reading = app.world().resource::<ClassGraphReading>();
            if reading.result().is_some() {
                return;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!(
            "the read did not answer: {:?}",
            app.world().resource::<ClassGraphReading>()
        );
    }
}

#[cfg(test)]
mod tests {
    use babylon_persistence::observer_reader::{
        ClassNode, ClassOrientation, ClassRelation, CountyClassGraph, ObserverEconomyError,
        ObserverEconomyReader, ObserverVisibility, PublicClassGraph,
    };
    use bevy::prelude::*;

    use std::collections::BTreeSet;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use babylon_kernel::geography::CountyGeoid;

    use super::support::{self as reading, FOUNDATION};
    use super::{
        read, wayne, Access, Answer, ClassGraph, ClassGraphKey, ClassGraphReading,
        ClassGraphRefusal, Source, Worker, NOT_READ,
    };
    use crate::classes;
    use crate::classes::scene::ClassSceneModel;
    use crate::navigation::{
        support, ClassesRail, MapRail, NavigationSnapshot as At, OrganizerInspector, Perspective,
        Place,
    };
    use crate::observer::ObserverSession;
    use crate::wiki::nav::{WikiNavigation, WikiPageTarget};
    use babylon_persistence::ArchiveSubjectKind;

    /// A graph a test can tell from another by the period it was asked for.
    fn graph(period: u64) -> CountyClassGraph {
        CountyClassGraph {
            county: wayne(),
            households: period,
            classes: ClassRelation::ALL.map(|relation| ClassNode {
                relation,
                households: period,
                persons: period,
                hours: 0,
                income_micros: 0,
                hours_commanded_micros: 0,
                hours_given_micros: None,
                imperial_rent_micros: None,
                survival: None,
                banded: None,
                orientation: ClassOrientation::default(),
            }),
            workforces: Vec::new(),
            owners: Vec::new(),
            other_owners: None,
            links: Vec::new(),
            groups: Vec::new(),
            ties: Vec::new(),
        }
    }

    /// The public reading a test can tell from another by the period it was asked for.
    fn public(period: u64) -> PublicClassGraph {
        let full = graph(period);
        PublicClassGraph {
            county: full.county,
            households: full.households,
            classes: full.classes.to_vec(),
            withheld_classes: Vec::new(),
            workforces: Vec::new(),
            withheld_groups: 0,
            owners: None,
            withheld_owners: 0,
            links: Vec::new(),
        }
    }

    /// The reading of the key's view, as the reader answers it.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the function stands in for the read, which can refuse"
    )]
    fn answers(_: Access, key: &ClassGraphKey) -> Answer {
        Ok(match key.turn.context.perspective {
            Perspective::FullObserver => {
                ClassGraph::Full(Box::new(graph(key.turn.context.tick))).into()
            }
            Perspective::PlayerKnowledge => {
                ClassGraph::Public(public(key.turn.context.tick)).into()
            }
        })
    }

    /// The full reading of `period`.
    fn full(period: u64) -> ClassGraph {
        ClassGraph::Full(Box::new(graph(period)))
    }

    /// A read that answers the full reading whatever view asks.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the function stands in for the read, which can refuse"
    )]
    fn answers_full(_: Access, key: &ClassGraphKey) -> Answer {
        Ok(ClassGraph::Full(Box::new(graph(key.turn.context.tick))).into())
    }

    fn not_captured(_: Access, _: &ClassGraphKey) -> Answer {
        Err(ObserverEconomyError::ClassHypergraphNotCaptured)
    }

    /// The state tree and the Classes plugin at `position`, viewing period 1, with `source`
    /// as the read.
    fn app_at(position: At, source: Source) -> App {
        let mut app = classes::support::app();
        reading::read_with(&mut app, source);
        reading::observe(&mut app, 1);
        app.update();
        support::put_at(&mut app, position);
        app
    }

    fn reading(app: &App) -> &ClassGraphReading {
        app.world().resource::<ClassGraphReading>()
    }

    fn in_flight(app: &App) -> bool {
        app.world().resource::<Worker>().errand.is_out()
    }

    #[test]
    fn the_workspace_in_the_full_view_reads_wayne_at_the_installed_frame() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut app);

        let context = app.world().resource::<ObserverSession>().context();
        assert_eq!(context.perspective, Perspective::FullObserver);
        assert_eq!(
            reading(&app).key(),
            Some(&ClassGraphKey {
                turn: super::TurnOnScreen {
                    context,
                    foundation: FOUNDATION.into(),
                    tick_hash: reading::hash(1),
                },
                county: wayne(),
                inside: BTreeSet::new(),
            })
        );
        assert_eq!(wayne().as_str(), "26163");
        assert_eq!(
            reading(&app).graph(),
            Some(&ClassGraph::Full(Box::new(graph(1))))
        );
        assert_eq!(reading(&app).words(), None);
        assert!(!in_flight(&app));
    }

    #[test]
    fn a_graph_is_told_for_its_own_period_alone() {
        let report = Place::Organizer(OrganizerInspector::ClosingReport);
        let mut app = app_at(At::in_game_at(report), answers);
        app.world_mut().resource_mut::<ObserverSession>().complete();
        reading::settle(&mut app);
        assert_eq!(reading(&app).graph_at(1), Some(&full(1)));
        assert_eq!(reading(&app).graph_at(2), None);
        support::show(&mut app, Place::Organizer(OrganizerInspector::Closed));
        app.update();
        assert_eq!(
            reading(&app).graph_at(1),
            Some(&full(1)),
            "the bar at the foot still tells of it"
        );
    }

    /// A reader of the client's own database. What it may read tells a test one reader from another.
    fn reader_of(visibility: ObserverVisibility) -> Option<ObserverEconomyReader> {
        let config = "host=127.0.0.1 port=5432 dbname=babylon user=babylon_observer"
            .parse()
            .expect("the authored literal parses as the declared type");
        ObserverEconomyReader::connect(&config, visibility).ok()
    }

    #[test]
    fn an_organizer_campaign_keeps_one_reader_for_every_period() {
        let connect = || reader_of(ObserverVisibility::FullObserver);
        let mut worker = Worker::default();
        assert!(worker.reader(None, connect).is_some());
        let again = || panic!("a second reader admits the founding again");
        assert!(
            worker.reader(None, again).is_some(),
            "the read of the next period takes the reader of the first"
        );
    }

    #[test]
    fn a_session_s_own_reader_is_the_one_that_is_kept() {
        let session = || reader_of(ObserverVisibility::KnownPreview);
        let seen = |reader: Option<ObserverEconomyReader>| reader.map(|it| it.visibility());
        let theirs = seen(session());
        let mut worker = Worker::default();
        let first = worker.reader(None, || reader_of(ObserverVisibility::FullObserver));
        assert_ne!(seen(first), theirs);
        assert_eq!(seen(worker.reader(session(), || None)), theirs);
        assert_eq!(
            seen(worker.reader(None, || None)),
            theirs,
            "the view that has no reader of its own goes on with the last one, so no second admission stays in memory"
        );
    }

    #[test]
    fn the_history_rail_keeps_the_reading() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut app);
        support::show(&mut app, Place::Classes(ClassesRail::History));
        app.update();
        assert_eq!(
            reading(&app).graph(),
            Some(&ClassGraph::Full(Box::new(graph(1))))
        );
    }

    #[test]
    fn wayne_is_read_wherever_the_player_stands_in_a_game_and_nowhere_else() {
        for place in support::places() {
            let mut app = app_at(At::in_game_at(place), answers);
            app.update();
            let county = reading(&app).key().map(|key| key.county);
            assert_eq!(county, Some(wayne()), "at {place:?}");
            assert!(in_flight(&app), "at {place:?}");
        }
        for outside in [At::title_home(), At::warning()] {
            let mut app = app_at(outside, answers);
            app.update();
            assert_eq!(reading(&app).key(), None);
            assert_eq!(reading(&app).result(), None);
            assert!(!in_flight(&app));
            assert_eq!(reading(&app).words().as_deref(), Some(NOT_READ));
        }
    }

    /// The workspace in the known-only view at period 1, with the known preview's frame.
    fn known_app(source: Source) -> App {
        let mut app = app_at(At::in_game_at(Place::MAP), source);
        support::view(&mut app, Perspective::PlayerKnowledge);
        reading::observe(&mut app, 1);
        support::show(&mut app, Place::CLASSES);
        app
    }

    #[test]
    fn the_organizing_home_reads_the_hypergraph_ahead_in_the_player_s_view() {
        let mut app = app_at(At::in_game_at(Place::MAP), answers);
        support::view(&mut app, Perspective::PlayerKnowledge);
        reading::observe(&mut app, 1);
        let home = Place::Organizer(OrganizerInspector::Closed);
        support::show(&mut app, home);
        reading::settle(&mut app);
        assert_eq!(
            reading(&app).graph_at(1),
            Some(&ClassGraph::Public(public(1)))
        );
        support::show(&mut app, Place::CLASSES);
        app.update();
        assert_eq!(
            reading(&app).words(),
            None,
            "the workspace opens on the graph"
        );
        assert!(!in_flight(&app));
    }

    #[test]
    fn the_known_only_view_reads_the_public_statistics_at_the_installed_frame() {
        let mut app = known_app(answers);
        reading::settle(&mut app);
        let context = app.world().resource::<ObserverSession>().context();
        assert_eq!(context.perspective, Perspective::PlayerKnowledge);
        assert_eq!(
            reading(&app).key().map(|key| &key.turn.context),
            Some(&context)
        );
        assert_eq!(reading(&app).graph(), Some(&ClassGraph::Public(public(1))));
        assert_eq!(reading(&app).words(), None);
    }

    #[test]
    fn a_full_reading_answered_to_the_known_only_view_is_refused_and_never_held() {
        let mut app = known_app(answers_full);
        reading::settle(&mut app);
        assert_eq!(reading(&app).graph(), None);
        assert_eq!(
            reading(&app).result(),
            Some(Err(ClassGraphRefusal::Unavailable(
                ObserverEconomyError::Authority
            )))
        );
    }

    #[test]
    fn the_reading_stays_from_place_to_place_and_turns_with_the_view() {
        let mut left = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut left);
        support::show(&mut left, Place::MAP);
        left.update();
        assert_eq!(reading(&left).graph(), Some(&full(1)));
        assert!(!in_flight(&left));

        let mut known = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut known);
        support::view(&mut known, Perspective::PlayerKnowledge);
        reading::observe(&mut known, 1);
        known.update();
        assert!(
            !matches!(reading(&known).graph(), Some(ClassGraph::Full(_))),
            "the full reading leaves with the full view"
        );
        reading::settle(&mut known);
        assert_eq!(
            reading(&known).graph(),
            Some(&ClassGraph::Public(public(1)))
        );
    }

    #[test]
    fn a_new_period_changes_the_key_and_the_stale_answer_is_dropped() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), answers);
        // This frame starts the read of period 1. No later frame runs before the period
        // changes, so its answer can arrive only under the key of period 2.
        app.update();
        let first = reading(&app).key().cloned().expect("period 1 is asked for");
        assert!(in_flight(&app));

        reading::observe(&mut app, 2);
        app.update();
        let second = reading(&app).key().cloned().expect("period 2 is asked for");
        assert_ne!(first, second);
        assert_eq!(first.turn.context.tick, 1);
        assert_eq!(second.turn.context.tick, 2);
        assert_eq!(second.turn.tick_hash, reading::hash(2));
        assert_ne!(
            first.turn.context.generation,
            second.turn.context.generation
        );
        assert_eq!(reading(&app).result(), None, "the answer of period 1");

        reading::settle(&mut app);
        assert_eq!(reading(&app).key(), Some(&second));
        assert_eq!(
            reading(&app).graph(),
            Some(&ClassGraph::Full(Box::new(graph(2))))
        );
    }

    #[test]
    fn the_reading_says_which_period_it_is_reading() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), answers);
        app.update();
        if reading(&app).result().is_none() {
            assert_eq!(
                reading(&app).words().as_deref(),
                Some("Drawing Wayne County as period 1 closed…")
            );
        }
    }

    #[test]
    fn the_founding_period_is_named_and_starts_no_read() {
        let mut app = app_at(At::in_game_at(Place::MAP), answers);
        reading::observe(&mut app, 0);
        support::show(&mut app, Place::CLASSES);
        app.update();
        assert!(!in_flight(&app));
        assert_eq!(
            reading(&app).result(),
            Some(Err(ClassGraphRefusal::NoPeriodClosed))
        );
    }

    #[test]
    fn a_campaign_without_the_class_hypergraph_is_named() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), not_captured);
        reading::settle(&mut app);
        assert_eq!(
            reading(&app).result(),
            Some(Err(ClassGraphRefusal::NotCaptured))
        );
        assert_eq!(
            reading(&app).words(),
            Some(ClassGraphRefusal::NotCaptured.words())
        );
    }

    #[test]
    fn a_frame_without_its_tick_identity_refuses_before_any_reader() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), answers);
        app.update();
        let mut key = reading(&app).key().cloned().expect("period 1 is asked for");
        key.turn.tick_hash = None;
        assert_eq!(
            read(Access::default(), &key),
            Err(ObserverEconomyError::SourceChanged)
        );
    }

    #[test]
    fn each_refusal_of_the_reader_has_its_own_words() {
        use ObserverEconomyError as Reader;
        for (error, refusal, words) in [
            (
                Reader::ClassHypergraphNotCaptured,
                ClassGraphRefusal::NotCaptured,
                "This game was started before the picture of its classes was kept, so there is none to draw.",
            ),
            (
                Reader::ClassHypergraphPeriodNotKept,
                ClassGraphRefusal::NotKept,
                "Only the last two periods are kept here, and this one is older.",
            ),
            (
                Reader::SourceChanged,
                ClassGraphRefusal::SourceChanged,
                "The period moved on while this was being drawn.",
            ),
            (
                Reader::Database,
                ClassGraphRefusal::Unavailable(Reader::Database),
                "The picture of Wayne County couldn't be drawn (observer economics refused: Database).",
            ),
            (
                Reader::Authority,
                ClassGraphRefusal::Unavailable(Reader::Authority),
                "The picture of Wayne County couldn't be drawn (observer economics refused: Authority).",
            ),
        ] {
            assert_eq!(ClassGraphRefusal::from(error), refusal);
            assert_eq!(refusal.words(), words);
        }
        assert_eq!(
            ClassGraphRefusal::NoPeriodClosed.words(),
            "This picture is drawn when the first period closes. Advance one period to see who works for whom."
        );
    }

    // ---- The play check of 2026-12-16, third run: fault 17 ----

    static COUNTED_READS: AtomicUsize = AtomicUsize::new(0);

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the function stands in for the read, which can refuse"
    )]
    fn counted(_: Access, key: &ClassGraphKey) -> Answer {
        COUNTED_READS.fetch_add(1, Ordering::SeqCst);
        Ok(full(key.turn.context.tick).into())
    }

    #[test]
    fn the_graph_of_an_observation_left_comes_back_without_a_second_read() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), counted);
        app.insert_resource(class_page("26125"));
        reading::settle(&mut app);
        assert_eq!(COUNTED_READS.load(Ordering::SeqCst), 1);

        // The page of another county's class opens: the reading turns from Wayne.
        support::show(&mut app, Place::Map(MapRail::Dossier));
        app.update();
        assert_ne!(reading(&app).key().map(|key| key.county), Some(wayne()));
        assert_eq!(reading(&app).graph(), None);
        reading::settle(&mut app);
        assert_eq!(COUNTED_READS.load(Ordering::SeqCst), 2);

        // Wayne is asked for again: its graph is there at once.
        support::show(&mut app, Place::CLASSES);
        app.update();
        assert_eq!(reading(&app).key().map(|key| key.county), Some(wayne()));
        assert_eq!(reading(&app).graph(), Some(&full(1)));
        assert!(!in_flight(&app));
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(
            COUNTED_READS.load(Ordering::SeqCst),
            2,
            "one committed observation is read once"
        );
    }

    #[test]
    fn nothing_of_the_graph_stays_when_the_full_view_ends() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), answers);
        app.insert_resource(class_page("26125"));
        reading::settle(&mut app);
        support::show(&mut app, Place::Map(MapRail::Dossier));
        app.update();
        assert!(
            reading(&app).held.is_some(),
            "the graph of the observation left waits for a later ask"
        );

        support::view(&mut app, Perspective::PlayerKnowledge);
        app.update();
        assert!(reading(&app).held.is_none());
        assert_eq!(reading(&app).graph(), None);

        // Back in the full view the observation is read anew.
        support::view(&mut app, Perspective::FullObserver);
        support::show(&mut app, Place::CLASSES);
        app.update();
        assert_eq!(reading(&app).graph(), None);
        assert!(in_flight(&app));
    }

    #[test]
    fn a_graph_kept_aside_answers_only_its_own_observation() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut app);
        support::show(&mut app, Place::MAP);
        app.update();

        // Another period is another observation: its graph is read, and not taken from aside.
        reading::observe(&mut app, 2);
        support::show(&mut app, Place::CLASSES);
        app.update();
        assert_eq!(reading(&app).graph(), None);
        reading::settle(&mut app);
        assert_eq!(reading(&app).graph(), Some(&full(2)));
    }

    fn class_page(county: &str) -> WikiNavigation {
        let mut navigation = WikiNavigation::default();
        navigation.open(
            WikiPageTarget::new(
                ArchiveSubjectKind::Class,
                format!("{county}-lumpen"),
                Some("Lumpen".into()),
            )
            .expect("the authored fixture satisfies the constructor invariants"),
        );
        navigation
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the function stands in for the read, which can refuse"
    )]
    fn of_its_county(_: Access, key: &ClassGraphKey) -> Answer {
        Ok(ClassGraph::Full(Box::new(CountyClassGraph {
            county: key.county,
            ..graph(key.turn.context.tick)
        }))
        .into())
    }

    #[test]
    fn an_open_class_page_asks_for_the_graph_of_its_own_county() {
        let oakland = CountyGeoid::try_from("26125").expect("five ASCII digits");
        let mut app = app_at(At::in_game_at(Place::Map(MapRail::Dossier)), of_its_county);
        app.insert_resource(class_page("26125"));
        reading::settle(&mut app);
        assert_eq!(
            reading(&app).key().map(|key| key.county),
            Some(oakland),
            "the page's county, not the workspace's"
        );
        assert_eq!(
            reading(&app).graph().map(|graph| match graph {
                ClassGraph::Full(graph) => Some(graph.county),
                ClassGraph::Public(_) => None,
            }),
            Some(Some(oakland))
        );
        for _ in 0..3 {
            app.update();
        }
        assert!(
            app.world().resource::<ClassSceneModel>().scene().is_none(),
            "the workspace draws Wayne County alone"
        );

        // The page shows only on the dossier rail: elsewhere Wayne is asked for.
        support::show(&mut app, Place::MAP);
        app.update();
        assert_eq!(reading(&app).key().map(|key| key.county), Some(wayne()));
    }

    #[test]
    fn a_class_page_turns_nothing_in_the_known_only_view_and_no_other_page_does() {
        let mut known = app_at(At::in_game_at(Place::Map(MapRail::Dossier)), answers);
        support::view(&mut known, Perspective::PlayerKnowledge);
        reading::observe(&mut known, 1);
        known.insert_resource(class_page("26125"));
        for _ in 0..3 {
            known.update();
        }
        assert_eq!(reading(&known).key().map(|key| key.county), Some(wayne()));

        let mut workplace = app_at(At::in_game_at(Place::Map(MapRail::Dossier)), answers);
        let mut navigation = WikiNavigation::default();
        navigation.open(
            WikiPageTarget::new(ArchiveSubjectKind::Workplace, "7", None)
                .expect("the authored fixture satisfies the constructor invariants"),
        );
        workplace.insert_resource(navigation);
        for _ in 0..3 {
            workplace.update();
        }
        assert_eq!(
            reading(&workplace).key().map(|key| key.county),
            Some(wayne())
        );
    }
}
