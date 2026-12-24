//! The read of what ties a place to every other, for the side of the class plate that shows it (ADR522).
//!
//! It follows the loader pattern of rule UI-07: its key is one committed observation of one
//! county, its result is the web or a named refusal, and no zero stands in for either. The full
//! view alone reads it (UI-09). A county that shares its books opens as the place that holds
//! them, with every county in it by name.

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::money_journal::{
    FlowGroup, FlowQuery, FlowRow, JournalError, PeriodWindow,
};
use babylon_persistence::observer_reader::{
    ClassRelation, CountyBooks, ObserverEconomyError, ObserverEconomyReader,
};
use babylon_persistence::production_observation::ProductionSnapshot;
use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};

use super::ties::{self, Ties};
use crate::class_graph::read::{self, ClassGraphKey};
use crate::navigation::{ClassesPlate, Navigation, Perspective, WorldLive};
use crate::observer::ObserverSession;
use crate::observer_controls::FULL_VIEW_KEY;
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;

/// The rows of one page of ranked payments.
const PAGE: usize = 20;
/// The most pages one read asks for: twice the places the economy counts.
const PAGES: u64 = 20;
/// The wait before a read asks again for payments that are still being written down, in seconds.
const RETRY: f64 = 3.0;

/// The county whose ties the plate shows: Wayne until a gate or the map opens another.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct WebCounty(pub(crate) CountyGeoid);

impl Default for WebCounty {
    fn default() -> Self {
        Self(read::wayne())
    }
}

/// Why no web shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TiesRefusal {
    /// The organization doesn't know it, and only the full view reads it.
    Withheld,
    /// The viewed period is the founding: nothing has moved yet.
    NoPeriodClosed,
    /// The economy has no books that hold the county.
    NotCounted,
    /// The payments or the deliveries of the period do not read as the engine writes them.
    Unreadable,
    Place(ObserverEconomyError),
    Money(JournalError),
}

impl TiesRefusal {
    fn words(self) -> String {
        match self {
            Self::Withheld => format!(
                "Your organization doesn't know what goes in and out of a county. {FULL_VIEW_KEY}"
            ),
            Self::NoPeriodClosed => {
                "No period has closed yet, so nothing has gone in or out.".into()
            }
            Self::NotCounted => "The game keeps no books for this county.".into(),
            Self::Unreadable => "What went in and out this period could not be read.".into(),
            Self::Place(error) => {
                format!("What went in and out this period was not read ({error}).")
            }
            Self::Money(error) => {
                format!("The payments of this period were not read ({error}).")
            }
        }
    }
}

/// What a read brings back: everything but the goods, which the installed frame holds.
pub(crate) struct Answered {
    place: CountyGeoid,
    books: CountyBooks,
    people: Vec<(ClassRelation, u64)>,
    payments: Vec<FlowRow>,
}

type Answer = Result<Answered, TiesRefusal>;

/// The web of the observation the plate shows, as the last read left it.
#[derive(Resource, Debug, Default)]
pub(crate) struct TiesReading {
    key: Option<ClassGraphKey>,
    result: Option<Result<Ties, TiesRefusal>>,
    revision: u64,
}

impl TiesReading {
    /// A web as its read left it, for a test that needs no database.
    #[cfg(test)]
    pub(crate) const fn of(key: ClassGraphKey, result: Result<Ties, TiesRefusal>) -> Self {
        Self {
            key: Some(key),
            result: Some(result),
            revision: 1,
        }
    }

    pub(crate) fn ties(&self) -> Option<&Ties> {
        self.result.as_ref()?.as_ref().ok()
    }

    /// Grows with every change of what shows.
    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }

    /// The words that stand in place of the web; `None` while it shows.
    pub(crate) fn words(&self) -> Option<String> {
        match (&self.key, &self.result) {
            (_, Some(Ok(_))) => None,
            (_, Some(Err(refusal))) => Some(refusal.words()),
            (Some(key), None) => Some(format!(
                "Reading what went in and out at period {}…",
                key.context.tick
            )),
            (None, None) => Some("What goes in and out hasn't been read yet.".into()),
        }
    }

    fn turn_to(&mut self, key: Option<ClassGraphKey>, result: Option<Result<Ties, TiesRefusal>>) {
        self.key = key;
        self.result = result;
        self.revision += 1;
    }
}

/// Every ranked row of the payments of `place` in the key's period.
fn payments(
    reader: &ObserverEconomyReader,
    key: &ClassGraphKey,
    place: CountyGeoid,
    hash: &str,
) -> Result<Vec<FlowRow>, JournalError> {
    let period = key.context.tick;
    let mut rows = Vec::new();
    for page in 0..PAGES {
        let query = FlowQuery {
            window: PeriodWindow {
                first: period,
                last: period,
            },
            comparison: None,
            group: FlowGroup::Location,
            peer: None,
            focus_group: Some(FlowGroup::Location),
            focus: Some(format!("county:{}", place.as_str())),
            offset: page * PAGE as u64,
            viewport_4269: None,
        };
        let found = reader.economic_payment_flows_for_frame(
            key.context.campaign,
            &query,
            &key.foundation,
            hash,
        )?;
        let last = found.groups.len() < PAGE;
        rows.extend(found.groups);
        if last {
            return Ok(rows);
        }
    }
    Err(JournalError::Range)
}

fn read_place(reader: Option<ObserverEconomyReader>, key: &ClassGraphKey) -> Answer {
    let hash = key
        .tick_hash
        .as_deref()
        .ok_or(TiesRefusal::Place(ObserverEconomyError::SourceChanged))?;
    let reader = match reader {
        Some(reader) => reader,
        None => ObserverEconomyReader::from_observer_env().map_err(TiesRefusal::Place)?,
    };
    let (campaign, tick) = (key.context.campaign, key.context.tick);
    let books = reader
        .county_books_for_frame(campaign, tick, &key.foundation, hash)
        .map_err(TiesRefusal::Place)?;
    let place = books.place_of(key.county).ok_or(TiesRefusal::NotCounted)?;
    let payments = payments(&reader, key, place, hash).map_err(TiesRefusal::Money)?;
    let people = reader
        .county_class_graph_for_frame(campaign, tick, place, &key.foundation, hash)
        .map_err(TiesRefusal::Place)?
        .classes
        .iter()
        .map(|class| (class.relation, class.persons))
        .collect();
    Ok(Answered {
        place,
        books,
        people,
        payments,
    })
}

/// The web of an answer, with the goods of the installed frame.
fn web(
    answered: Answered,
    production: &ProductionSnapshot,
    period: u64,
) -> Result<Ties, TiesRefusal> {
    let home =
        EconomicLocation::domestic_county(answered.place).map_err(|_| TiesRefusal::NotCounted)?;
    let (inside, money) = ties::money(&answered.payments, home).ok_or(TiesRefusal::Unreadable)?;
    Ok(Ties {
        place: answered.place,
        books: answered.books,
        people: answered.people,
        inside,
        gates: ties::gates(&money, &ties::goods(production, period, home)),
    })
}

struct Pending {
    key: ClassGraphKey,
    read: Task<Answer>,
}

/// The one read in flight.
#[derive(Resource, Default)]
struct Worker {
    pending: Option<Pending>,
    /// When a read refused for payments not written down yet asks again.
    again: Option<f64>,
}

/// The observation the plate asks for, or the refusal that needs no read.
pub(super) fn wanted(
    session: &ObserverSession,
    frame: &ObserverFrame,
    county: CountyGeoid,
) -> Option<Result<ClassGraphKey, TiesRefusal>> {
    let context = session.context();
    if context.perspective != Perspective::FullObserver {
        return Some(Err(TiesRefusal::Withheld));
    }
    let installed = frame.for_session(session)?;
    if context.tick == 0 {
        return Some(Err(TiesRefusal::NoPeriodClosed));
    }
    Some(Ok(ClassGraphKey {
        context,
        county,
        foundation: installed.foundation_digest.clone(),
        tick_hash: installed.tick_content_hash.clone(),
    }))
}

#[allow(
    clippy::too_many_arguments,
    reason = "a Bevy system takes its world as parameters"
)]
fn follow(
    time: Res<Time<Real>>,
    session: Option<Res<ObserverSession>>,
    frame: Option<Res<ObserverFrame>>,
    cache: Option<Res<ObservationCache>>,
    county: Res<WebCounty>,
    position: Navigation,
    mut reading: ResMut<TiesReading>,
    mut worker: ResMut<Worker>,
) {
    let (Some(session), Some(frame)) = (session, frame) else {
        return;
    };
    // Nothing of the full view stays when that view ends.
    if position.perspective() != Perspective::FullObserver && reading.ties().is_some() {
        reading.turn_to(None, None);
    }
    if position.classes_plate() != Some(ClassesPlate::Ties) {
        return;
    }
    let (key, refused) = match wanted(&session, &frame, county.0) {
        Some(Ok(key)) => (Some(key), None),
        Some(Err(refusal)) => (None, Some(Err(refusal))),
        None => (None, None),
    };
    if reading.key != key || (key.is_none() && reading.result != refused) {
        reading.turn_to(key, refused);
        worker.again = None;
    }
    if let Some(job) = &mut worker.pending {
        let Some(answer) = tasks::block_on(tasks::futures_lite::future::poll_once(&mut job.read))
        else {
            return;
        };
        let asked = worker.pending.take().map(|job| job.key);
        if asked == reading.key {
            let production = frame
                .for_session(&session)
                .and_then(|installed| installed.production.as_ref());
            if matches!(
                answer,
                Err(TiesRefusal::Money(JournalError::CoverageAbsent))
            ) {
                worker.again = Some(time.elapsed_secs_f64() + RETRY);
            } else {
                let result = answer.and_then(|answered| {
                    let production = production.ok_or(TiesRefusal::Unreadable)?;
                    web(answered, production, session.context().tick)
                });
                let key = reading.key.take();
                reading.turn_to(key, Some(result));
            }
        }
    }
    let waits = worker
        .again
        .is_some_and(|again| time.elapsed_secs_f64() < again);
    if let (Some(key), None, false) = (&reading.key, &reading.result, waits) {
        worker.again = None;
        let reader = cache.as_deref().and_then(ObservationCache::full_reader);
        let asked = key.clone();
        worker.pending = Some(Pending {
            key: key.clone(),
            read: IoTaskPool::get_or_init(TaskPool::default)
                .spawn(async move { read_place(reader, &asked) }),
        });
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<WebCounty>()
        .init_resource::<TiesReading>()
        .init_resource::<Worker>()
        .add_systems(
            Update,
            follow
                .after(ObserverSet::Install)
                .before(ObserverSet::Paint)
                .run_if(in_state(WorldLive)),
        );
}
