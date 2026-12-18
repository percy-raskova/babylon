//! The read of Wayne County's class hypergraph for the viewed period (ADR342).
//!
//! The read follows the one loader pattern of rule UI-07. Its key is one committed
//! observation: the session's context, the county, the foundation and the tick identity. Its
//! result is the graph the reader returned, or the named refusal. It never holds an invented
//! value, a default or a zero. No status type exists: the task in flight and the result say
//! where the read stands.
//!
//! The class values are a full-view reading (UI-09). The client asks for them only while the
//! Classes workspace shows and the session is keyed to the full view, and it drops them when
//! either ends.

use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::{
    CountyClassGraph, ObserverEconomyError, ObserverEconomyReader,
};
use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};

use crate::navigation::{Navigation, Perspective, Workspace, WorldLive};
use crate::observer::{ObservationContext, ObserverSession};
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
    result: Option<Result<CountyClassGraph, ClassGraphRefusal>>,
}

impl ClassGraphReading {
    /// The observation asked for; `None` outside the workspace, outside the full view and
    /// while no frame of the viewed period is installed.
    #[cfg(test)]
    pub(crate) fn key(&self) -> Option<&ClassGraphKey> {
        self.key.as_ref()
    }

    /// The result for the observation asked for; `None` while its read is in flight.
    #[cfg(test)]
    pub(crate) fn result(&self) -> Option<&Result<CountyClassGraph, ClassGraphRefusal>> {
        self.result.as_ref()
    }

    /// The graph of the observation asked for, when its read returned one.
    pub(crate) fn graph(&self) -> Option<&CountyClassGraph> {
        self.result.as_ref()?.as_ref().ok()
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
    fn take(&mut self, key: &ClassGraphKey, answer: Answer) {
        if self.key.as_ref() == Some(key) {
            self.result = Some(answer.map_err(ClassGraphRefusal::from));
        }
    }
}

pub(crate) type Answer = Result<CountyClassGraph, ObserverEconomyError>;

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

/// One county's graph through the full observer's reader, bound to the frame's identity.
///
/// `reader` is the session's admitted reader when the cache holds one. The reader checks its
/// role, the campaign, the foundation and the tick identity again.
fn read(reader: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Answer {
    let hash = key
        .tick_hash
        .as_deref()
        .ok_or(ObserverEconomyError::SourceChanged)?;
    let reader = match reader {
        Some(reader) => reader,
        None => ObserverEconomyReader::from_observer_env()?,
    };
    reader.county_class_graph_for_frame(
        key.context.campaign,
        key.context.tick,
        key.county,
        &key.foundation,
        hash,
    )
}

/// The observation the workspace shows; `None` where no class value may show.
fn wanted(
    session: &ObserverSession,
    frame: &ObserverFrame,
    position: &Navigation,
) -> Option<ClassGraphKey> {
    let context = session.context();
    if position.workspace() != Some(Workspace::Classes)
        || position.perspective() != Perspective::FullObserver
        || context.perspective != Perspective::FullObserver
    {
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
    use crate::observer::ObserverSession;
    use crate::observer_ui::ObserverFrame;

    pub(crate) const FOUNDATION: &str = "foundation";

    pub(crate) fn hash(period: u64) -> Option<String> {
        (period > 0).then(|| format!("hash-{period}"))
    }

    /// Makes `source` the read of the workspace.
    pub(crate) fn read_with(app: &mut App, source: Source) {
        app.world_mut().resource_mut::<Worker>().source = source;
    }

    /// Installs the session and the full-view frame of `period`, as a committed view does.
    pub(crate) fn observe(app: &mut App, period: u64) {
        let world = app.world_mut();
        let campaign = CampaignId::from_uuid(Uuid::from_u128(7));
        let mut session = world
            .remove_resource::<ObserverSession>()
            .unwrap_or_else(|| ObserverSession::new(campaign));
        session.ready(period, hash(period));
        session.foundation_digest = Some(FOUNDATION.into());
        world.insert_resource(ObserverFrame(
            Some(ObserverEconomySnapshot {
                campaign_id: campaign.as_uuid().to_string(),
                resolve_tick: period,
                foundation_digest: FOUNDATION.into(),
                nominal_world_hash: None,
                tick_content_hash: hash(period),
                envelope_digest: None,
                visibility: ObserverVisibility::FullObserver,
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
        ObserverEconomyReader,
    };
    use bevy::prelude::*;

    use super::support::{self as reading, FOUNDATION};
    use super::{
        read, wayne, Answer, ClassGraphKey, ClassGraphReading, ClassGraphRefusal, Source, Worker,
        NOT_READ,
    };
    use crate::classes;
    use crate::navigation::{support, ClassesRail, NavigationSnapshot as At, Perspective, Place};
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
                banded: None,
                orientation: ClassOrientation::default(),
            }),
            workforces: Vec::new(),
            owners: Vec::new(),
            other_owners: None,
            links: Vec::new(),
        }
    }

    #[expect(
        clippy::unnecessary_wraps,
        reason = "the function stands in for the read, which can refuse"
    )]
    fn answers(_: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Answer {
        Ok(graph(key.context.tick))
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
        assert_eq!(reading(&app).graph(), Some(&graph(1)));
        assert_eq!(reading(&app).words(), None);
        assert!(!in_flight(&app));
    }

    #[test]
    fn the_history_rail_keeps_the_reading() {
        let mut app = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut app);
        support::show(&mut app, Place::Classes(ClassesRail::History));
        app.update();
        assert_eq!(reading(&app).graph(), Some(&graph(1)));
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

    #[test]
    fn no_read_starts_in_the_known_only_view() {
        // The frame of the full view stays installed: the view alone must stop the read.
        let mut app = app_at(At::in_game_at(Place::MAP), answers);
        support::view(&mut app, Perspective::PlayerKnowledge);
        support::show(&mut app, Place::CLASSES);
        for _ in 0..3 {
            app.update();
        }
        assert_eq!(reading(&app).key(), None);
        assert!(!in_flight(&app));
    }

    #[test]
    fn the_reading_leaves_with_the_workspace_and_with_the_full_view() {
        let mut left = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut left);
        support::show(&mut left, Place::MAP);
        left.update();
        assert_eq!(reading(&left).key(), None);
        assert_eq!(reading(&left).result(), None);

        let mut known = app_at(At::in_game_at(Place::CLASSES), answers);
        reading::settle(&mut known);
        support::view(&mut known, Perspective::PlayerKnowledge);
        known.update();
        assert_eq!(reading(&known).key(), None);
        assert_eq!(reading(&known).result(), None);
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
        assert_eq!(reading(&app).graph(), Some(&graph(2)));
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
