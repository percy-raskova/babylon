//! The read of Wayne County's class hypergraph for the viewed period (ADR342).
//!
//! The read follows the one loader pattern of rule UI-07. Its key is one committed
//! observation: the session's context, the county, the foundation and the tick identity. Its
//! result is the graph the reader returned, or the named refusal. It never holds an invented
//! value, a default or a zero. No status type exists: the task in flight and the result say
//! where the read stands.
//!
//! The view decides which reading is asked for (UI-09). The full view reads the whole county
//! graph, with each named owner. The known-only view reads the county's public statistics
//! (the call of 2026-12-17: county aggregates are census and tax-return figures): the class
//! totals, the workforce groups by function and every owner as one node, with no company
//! named and no figure of one household, one workplace or one company. A full reading that
//! answers a known-only key is refused and never held. The client asks only while the Classes
//! workspace or the closing report of a completed campaign shows (its verdict counts where the
//! county's persons survive), and it drops the reading when the page or the view changes.

use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::{
    ClassNode, CountyClassGraph, ObserverEconomyError, ObserverEconomyReader, PublicClassGraph,
};
use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};

use crate::navigation::{Navigation, OrganizerInspector, Perspective, Workspace, WorldLive};
use crate::observer::{ObservationContext, ObserverSession, SessionPhase};

use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;

/// The FIPS code of Wayne County, Michigan: the one county the workspace shows.
pub(crate) const WAYNE_FIPS: [u8; 5] = *b"26163";

/// What the workspace says while no observation is asked for.
pub(crate) const NOT_READ: &str = "The class hypergraph of Wayne County is not read yet.";

/// The county the workspace shows.
pub(crate) fn wayne() -> CountyGeoid {
    CountyGeoid::try_from(WAYNE_FIPS).expect("the authored FIPS code is five ASCII digits")
}

/// One committed observation of one county's class hypergraph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ClassGraphKey {
    /// The campaign, the view, the period and the generation of the session's reads.
    pub(crate) context: ObservationContext,
    pub(crate) county: CountyGeoid,
    /// The foundation digest of the installed frame.
    pub(crate) foundation: String,
    /// The tick identity of the installed frame; absent only at the founding.
    pub(crate) tick_hash: Option<String>,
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

    /// The view that may hold this reading.
    pub(crate) const fn perspective(&self) -> Perspective {
        match self {
            Self::Full(_) => Perspective::FullObserver,
            Self::Public(_) => Perspective::PlayerKnowledge,
        }
    }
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
                "No period has closed yet, so the record holds no class hypergraph.".into()
            }
            Self::NotCaptured => "This campaign has no class hypergraph: its opening seeded none, so no period stores one.".into(),
            Self::NotKept => "The class reading is kept for the last two periods only; this period is older.".into(),
            Self::SourceChanged => "The class hypergraph of Wayne County was not read: the committed period changed under the read.".into(),
            Self::Unavailable(error) => {
                format!("The class hypergraph of Wayne County was not read ({error}).")
            }
        }
    }
}

/// The class hypergraph of the observation the workspace shows, as the last read left it.
#[derive(Resource, Default, Debug)]
pub(crate) struct ClassGraphReading {
    key: Option<ClassGraphKey>,
    result: Option<Result<ClassGraph, ClassGraphRefusal>>,
}

impl ClassGraphReading {
    /// The observation asked for; `None` outside the workspace, while the view is changing
    /// and while no frame of the viewed period is installed.
    pub(crate) fn key(&self) -> Option<&ClassGraphKey> {
        self.key.as_ref()
    }

    /// The result for the observation asked for; `None` while its read is in flight.
    #[cfg(test)]
    pub(crate) fn result(&self) -> Option<&Result<ClassGraph, ClassGraphRefusal>> {
        self.result.as_ref()
    }

    /// The graph of the observation asked for, when its read returned one.
    pub(crate) fn graph(&self) -> Option<&ClassGraph> {
        self.result.as_ref()?.as_ref().ok()
    }

    /// The graph read for `period`, when the read of that period returned one.
    pub(crate) fn graph_at(&self, period: u64) -> Option<&ClassGraph> {
        self.key
            .as_ref()
            .filter(|key| key.context.tick == period)
            .and(self.graph())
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
                "Reading the class hypergraph of Wayne County at period {}…",
                key.context.tick
            )),
        }
    }

    /// Turns to `wanted`. A result stays only while its own observation is asked for.
    fn turn_to(&mut self, wanted: Option<ClassGraphKey>) {
        if self.key == wanted {
            return;
        }
        // The founding stores no class reading, so no read is asked of the database.
        let founding = wanted.as_ref().is_some_and(|key| key.context.tick == 0);
        self.result = founding.then_some(Err(ClassGraphRefusal::NoPeriodClosed));
        self.key = wanted;
    }

    /// Takes the answer of the read of `key`, and drops the answer of any other observation.
    ///
    /// A reading of another view than the key's is refused (`Authority`) and not held, so
    /// no full-view value reaches a known-only page.
    fn take(&mut self, key: &ClassGraphKey, answer: Answer) {
        if self.key.as_ref() != Some(key) {
            return;
        }
        let answer = answer.and_then(|graph| {
            if graph.perspective() == key.context.perspective {
                Ok(graph)
            } else {
                Err(ObserverEconomyError::Authority)
            }
        });
        self.result = Some(answer.map_err(ClassGraphRefusal::from));
    }
}

pub(crate) type Answer = Result<ClassGraph, ObserverEconomyError>;

/// The read itself, as a value, so that a test answers without a database.
pub(crate) type Source = fn(Option<ObserverEconomyReader>, &ClassGraphKey) -> Answer;

struct Pending {
    key: ClassGraphKey,
    read: Task<Answer>,
}

impl Pending {
    fn start(source: Source, reader: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Self {
        let asked = key.clone();
        Self {
            key: key.clone(),
            read: IoTaskPool::get_or_init(TaskPool::default)
                .spawn(async move { source(reader, &asked) }),
        }
    }
}

/// The one read in flight and the function that answers it.
#[derive(Resource)]
struct Worker {
    source: Source,
    pending: Option<Pending>,
}

impl Default for Worker {
    fn default() -> Self {
        Self {
            source: read,
            pending: None,
        }
    }
}

/// One county's graph through the observer's reader, bound to the frame's identity, in the
/// reading of the key's view.
///
/// `reader` is the session's admitted reader when the cache holds one. The reader checks its
/// role, the campaign, the foundation and the tick identity again. The known-only view takes
/// the public sums alone: the reader projects them before it returns, so the client never
/// holds a company's name or a figure of its own there.
fn read(reader: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Answer {
    let hash = key
        .tick_hash
        .as_deref()
        .ok_or(ObserverEconomyError::SourceChanged)?;
    let reader = match reader {
        Some(reader) => reader,
        None => ObserverEconomyReader::from_observer_env()?,
    };
    let (campaign, tick) = (key.context.campaign, key.context.tick);
    match key.context.perspective {
        Perspective::FullObserver => reader
            .county_class_graph_for_frame(campaign, tick, key.county, &key.foundation, hash)
            .map(|graph| ClassGraph::Full(Box::new(graph))),
        Perspective::PlayerKnowledge => reader
            .county_public_class_graph_for_frame(campaign, tick, key.county, &key.foundation, hash)
            .map(ClassGraph::Public),
    }
}

/// Whether a page that reads the class hypergraph shows: the Classes workspace, or the closing
/// report of a completed campaign, whose verdict counts where the county's persons survive.
fn asks_for_classes(session: &ObserverSession, position: &Navigation) -> bool {
    position.workspace() == Some(Workspace::Classes)
        || (position.workspace() == Some(Workspace::Organizer)
            && position.inspector() == OrganizerInspector::ClosingReport
            && session.phase == SessionPhase::Complete)
}

/// The observation the page that reads the graph shows; `None` while none shows, and while
/// the view shown and the view of the session's reads differ.
fn wanted(
    session: &ObserverSession,
    frame: &ObserverFrame,
    position: &Navigation,
) -> Option<ClassGraphKey> {
    let context = session.context();
    if !asks_for_classes(session, position) || position.perspective() != context.perspective {
        return None;
    }
    let installed = frame.for_session(session)?;
    Some(ClassGraphKey {
        context,
        county: wayne(),
        foundation: installed.foundation_digest.clone(),
        tick_hash: installed.tick_content_hash.clone(),
    })
}

/// Keeps the reading on the observation the workspace shows. It runs only while the world is
/// live, as rule UI-03 asks of a system that keeps no change tick.
fn follow(
    session: Option<Res<ObserverSession>>,
    frame: Option<Res<ObserverFrame>>,
    cache: Option<Res<ObservationCache>>,
    position: Navigation,
    mut reading: ResMut<ClassGraphReading>,
    mut worker: ResMut<Worker>,
) {
    let wanted = session
        .as_deref()
        .zip(frame.as_deref())
        .and_then(|(session, frame)| wanted(session, frame, &position));
    if reading.key != wanted {
        reading.turn_to(wanted);
    }
    if let Some(job) = &mut worker.pending {
        let Some(answer) = tasks::block_on(tasks::futures_lite::future::poll_once(&mut job.read))
        else {
            return;
        };
        reading.take(&job.key, answer);
        worker.pending = None;
    }
    if let (Some(key), None) = (&reading.key, &reading.result) {
        let reader = cache.as_deref().and_then(ObservationCache::full_reader);
        worker.pending = Some(Pending::start(worker.source, reader, key));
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
                context: session.context(),
                county: super::wayne(),
                foundation: FOUNDATION.into(),
                tick_hash: hash(session.viewed_tick),
            }),
            result: Some(Ok(graph)),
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
        ObserverEconomyReader, PublicClassGraph,
    };
    use bevy::prelude::*;

    use super::support::{self as reading, FOUNDATION};
    use super::{
        read, wayne, Answer, ClassGraph, ClassGraphKey, ClassGraphReading, ClassGraphRefusal,
        Source, Worker, NOT_READ,
    };
    use crate::classes;
    use crate::navigation::{
        support, ClassesRail, NavigationSnapshot as At, OrganizerInspector, Perspective, Place,
    };
    use crate::observer::ObserverSession;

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
                hours_unknown_micros: 0,
                units_unmeasured_micros: 0,
                imperial_rent_micros: None,
                survival: None,
                banded: None,
                orientation: ClassOrientation::default(),
            }),
            workforces: Vec::new(),
            owners: Vec::new(),
            other_owners: None,
            links: Vec::new(),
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
    fn answers(_: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Answer {
        Ok(match key.context.perspective {
            Perspective::FullObserver => ClassGraph::Full(Box::new(graph(key.context.tick))),
            Perspective::PlayerKnowledge => ClassGraph::Public(public(key.context.tick)),
        })
    }

    /// A read that answers the full reading whatever view asks.
    #[expect(
        clippy::unnecessary_wraps,
        reason = "the function stands in for the read, which can refuse"
    )]
    fn answers_full(_: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Answer {
        Ok(ClassGraph::Full(Box::new(graph(key.context.tick))))
    }

    fn not_captured(_: Option<ObserverEconomyReader>, _: &ClassGraphKey) -> Answer {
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
        app.world().resource::<Worker>().pending.is_some()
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
                context,
                county: wayne(),
                foundation: FOUNDATION.into(),
                tick_hash: reading::hash(1),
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
    fn the_closing_report_of_a_completed_campaign_reads_its_final_period() {
        let mut app = app_at(
            At::in_game_at(Place::Organizer(OrganizerInspector::ClosingReport)),
            answers,
        );
        app.update();
        assert_eq!(
            reading(&app).key(),
            None,
            "a running campaign has no report"
        );
        app.world_mut().resource_mut::<ObserverSession>().complete();
        reading::settle(&mut app);
        assert_eq!(
            reading(&app).graph_at(1),
            Some(&ClassGraph::Full(Box::new(graph(1))))
        );
        assert_eq!(
            reading(&app).graph_at(2),
            None,
            "the read is of period 1 alone"
        );
        support::show(&mut app, Place::Organizer(OrganizerInspector::Closed));
        app.update();
        assert_eq!(
            reading(&app).key(),
            None,
            "the reading leaves with the report"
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
    fn no_read_starts_outside_the_workspace() {
        for place in support::places() {
            if matches!(place, Place::Classes(_)) {
                continue;
            }
            let mut app = app_at(At::in_game_at(place), answers);
            app.update();
            assert_eq!(reading(&app).key(), None, "at {place:?}");
            assert_eq!(reading(&app).result(), None, "at {place:?}");
            assert!(!in_flight(&app), "at {place:?}");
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
    fn the_known_only_view_reads_the_public_statistics_at_the_installed_frame() {
        let mut app = known_app(answers);
        reading::settle(&mut app);
        let context = app.world().resource::<ObserverSession>().context();
        assert_eq!(context.perspective, Perspective::PlayerKnowledge);
        assert_eq!(reading(&app).key().map(|key| &key.context), Some(&context));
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
            Some(&Err(ClassGraphRefusal::Unavailable(
                ObserverEconomyError::Authority
            )))
        );
    }

    #[test]
    fn the_reading_leaves_with_the_workspace_and_turns_with_the_view() {
        let mut left = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut left);
        support::show(&mut left, Place::MAP);
        left.update();
        assert_eq!(reading(&left).key(), None);
        assert_eq!(reading(&left).result(), None);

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
        assert_eq!(first.context.tick, 1);
        assert_eq!(second.context.tick, 2);
        assert_eq!(second.tick_hash, reading::hash(2));
        assert_ne!(first.context.generation, second.context.generation);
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
                Some("Reading the class hypergraph of Wayne County at period 1…")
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
            Some(&Err(ClassGraphRefusal::NoPeriodClosed))
        );
    }

    #[test]
    fn a_campaign_without_the_class_hypergraph_is_named() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), not_captured);
        reading::settle(&mut app);
        assert_eq!(
            reading(&app).result(),
            Some(&Err(ClassGraphRefusal::NotCaptured))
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
        key.tick_hash = None;
        assert_eq!(read(None, &key), Err(ObserverEconomyError::SourceChanged));
    }

    #[test]
    fn each_refusal_of_the_reader_has_its_own_words() {
        use ObserverEconomyError as Reader;
        for (error, refusal, words) in [
            (
                Reader::ClassHypergraphNotCaptured,
                ClassGraphRefusal::NotCaptured,
                "This campaign has no class hypergraph: its opening seeded none, so no period stores one.",
            ),
            (
                Reader::ClassHypergraphPeriodNotKept,
                ClassGraphRefusal::NotKept,
                "The class reading is kept for the last two periods only; this period is older.",
            ),
            (
                Reader::SourceChanged,
                ClassGraphRefusal::SourceChanged,
                "The class hypergraph of Wayne County was not read: the committed period changed under the read.",
            ),
            (
                Reader::Database,
                ClassGraphRefusal::Unavailable(Reader::Database),
                "The class hypergraph of Wayne County was not read (observer economics refused: Database).",
            ),
            (
                Reader::Authority,
                ClassGraphRefusal::Unavailable(Reader::Authority),
                "The class hypergraph of Wayne County was not read (observer economics refused: Authority).",
            ),
        ] {
            assert_eq!(ClassGraphRefusal::from(error), refusal);
            assert_eq!(refusal.words(), words);
        }
        assert_eq!(
            ClassGraphRefusal::NoPeriodClosed.words(),
            "No period has closed yet, so the record holds no class hypergraph."
        );
    }
}
