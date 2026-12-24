//! The read of what ties a place to every other, for the side of the class plate that shows it (ADR522).
//!
//! It follows the loader pattern of rule UI-07: its key is one committed observation of one
//! county, its result is the web or a named refusal, and no zero stands in for either. The full
//! view alone reads it (UI-09). A county that shares its books opens as the place that holds
//! them, with every county in it by name. The money and the goods show as soon as they are read;
//! the people come after them, since who lives where is told only once the opening is checked.

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::money_journal::{JournalError, PlacePayment};
use babylon_persistence::observer_reader::{
    CountyBooks, ObserverEconomyError, ObserverEconomyReader, SavedReadings,
};
use babylon_persistence::production_observation::ProductionSnapshot;
use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};

use super::ties::{self, People, Ties};
use crate::class_graph::read::{self, ClassGraphKey};
use crate::navigation::{ClassesPlate, Navigation, Perspective, WorldLive};
use crate::observer::ObserverSession;
use crate::observer_controls::FULL_VIEW_KEY;
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;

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
            Self::Money(JournalError::DetailExpired) => {
                "The game keeps who paid whom for a year of turns. This one is older.".into()
            }
            Self::Money(error) => {
                format!("The payments of this period were not read ({error}).")
            }
        }
    }
}

/// What the first read brings back: everything but the goods, which the installed frame holds, and the people, whose
/// read follows.
pub(crate) struct Answered {
    place: CountyGeoid,
    books: CountyBooks,
    payments: Vec<PlacePayment>,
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

    /// Puts the people in the middle of the web that waits for them.
    fn people_came(&mut self, people: People) {
        if let Some(Ok(ties)) = &mut self.result {
            ties.people = people;
            self.revision += 1;
        }
    }

    fn turn_to(&mut self, key: Option<ClassGraphKey>, result: Option<Result<Ties, TiesRefusal>>) {
        self.key = key;
        self.result = result;
        self.revision += 1;
    }
}

/// The place that holds the county's figures, and its payments. The books come from what was saved beside the full
/// view, where it holds them: the save itself answers only once the whole opening is checked again.
fn read_place(
    reader: Option<ObserverEconomyReader>,
    saved: Option<SavedReadings>,
    key: &ClassGraphKey,
) -> Answer {
    let (reader, hash) = source(reader, key).map_err(TiesRefusal::Place)?;
    let (campaign, tick) = (key.context.campaign, key.context.tick);
    let kept = saved
        .map(|saved| saved.county_books())
        .transpose()
        .map_err(TiesRefusal::Place)?;
    let books = match kept.flatten() {
        Some(books) => books,
        None => reader
            .county_books_for_frame(campaign, tick, &key.foundation, hash)
            .map_err(TiesRefusal::Place)?,
    };
    let place = books.place_of(key.county).ok_or(TiesRefusal::NotCounted)?;
    let home = EconomicLocation::domestic_county(place).map_err(|_| TiesRefusal::NotCounted)?;
    let payments = reader
        .place_payments_for_frame(campaign, tick, home, &key.foundation, hash)
        .map_err(TiesRefusal::Money)?;
    Ok(Answered {
        place,
        books,
        payments,
    })
}

/// The people of `place`, or the words that stand in for them.
fn read_people(
    reader: Option<ObserverEconomyReader>,
    key: &ClassGraphKey,
    place: CountyGeoid,
) -> People {
    let read = source(reader, key).and_then(|(reader, hash)| {
        reader.county_class_graph_for_frame(
            key.context.campaign,
            key.context.tick,
            place,
            &key.foundation,
            hash,
        )
    });
    match read {
        Ok(graph) => People::Here(
            graph
                .classes
                .iter()
                .map(|class| (class.relation, class.persons))
                .collect(),
        ),
        Err(ObserverEconomyError::ClassHypergraphPeriodNotKept) => People::Unread(
            "The game keeps who lives in a county for its two newest turns only.".into(),
        ),
        Err(error) => People::Unread(format!("Who lives here was not read ({error}).")),
    }
}

/// The reader of the save, and the tick identity the read is bound to.
fn source(
    reader: Option<ObserverEconomyReader>,
    key: &ClassGraphKey,
) -> Result<(ObserverEconomyReader, &str), ObserverEconomyError> {
    let hash = key
        .tick_hash
        .as_deref()
        .ok_or(ObserverEconomyError::SourceChanged)?;
    let reader = match reader {
        Some(reader) => reader,
        None => ObserverEconomyReader::from_observer_env()?,
    };
    Ok((reader, hash))
}

/// The web of an answer, with the goods of the installed frame.
fn web(
    answered: Answered,
    production: &ProductionSnapshot,
    period: u64,
) -> Result<Ties, TiesRefusal> {
    let home =
        EconomicLocation::domestic_county(answered.place).map_err(|_| TiesRefusal::NotCounted)?;
    let (inside, money) = ties::money(&answered.payments);
    Ok(Ties {
        place: answered.place,
        books: answered.books,
        people: People::Awaited,
        inside,
        gates: ties::gates(money, &ties::goods(production, period, home)),
    })
}

struct Pending<T> {
    key: ClassGraphKey,
    read: Task<T>,
}

impl<T: Send + 'static> Pending<T> {
    fn start(key: &ClassGraphKey, read: impl FnOnce(&ClassGraphKey) -> T + Send + 'static) -> Self {
        let asked = key.clone();
        Self {
            key: key.clone(),
            read: IoTaskPool::get_or_init(TaskPool::default).spawn(async move { read(&asked) }),
        }
    }
}

/// The key and the answer of a finished read, which leaves `pending`.
fn finished<T>(pending: &mut Option<Pending<T>>) -> Option<(ClassGraphKey, T)> {
    let job = pending.as_mut()?;
    let answer = tasks::block_on(tasks::futures_lite::future::poll_once(&mut job.read))?;
    pending.take().map(|job| (job.key, answer))
}

/// The reads in flight: at most one of a web, and one of the people in the middle of it.
#[derive(Resource, Default)]
struct Worker {
    pending: Option<Pending<Answer>>,
    people: Option<Pending<People>>,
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
    if let Some((_, people)) =
        finished(&mut worker.people).filter(|(asked, _)| reading.key.as_ref() == Some(asked))
    {
        reading.people_came(people);
    }
    let answered =
        finished(&mut worker.pending).filter(|(asked, _)| reading.key.as_ref() == Some(asked));
    match answered {
        Some((_, Err(TiesRefusal::Money(JournalError::CoverageAbsent)))) => {
            worker.again = Some(time.elapsed_secs_f64() + RETRY);
        }
        Some((asked, answer)) => {
            let production = frame
                .for_session(&session)
                .and_then(|installed| installed.production.as_ref());
            let result = answer.and_then(|answered| {
                let production = production.ok_or(TiesRefusal::Unreadable)?;
                web(answered, production, session.context().tick)
            });
            reading.turn_to(Some(asked), Some(result));
        }
        None => {}
    }
    ask(
        &reading,
        &mut worker,
        cache.as_deref(),
        time.elapsed_secs_f64(),
    );
}

/// Starts the read that the web on screen still waits for: the web itself, and then its people.
fn ask(reading: &TiesReading, worker: &mut Worker, cache: Option<&ObservationCache>, now: f64) {
    let Some(key) = &reading.key else { return };
    let reader = cache.and_then(ObservationCache::full_reader);
    let waits = worker.again.is_some_and(|again| now < again);
    if reading.result.is_none() && worker.pending.is_none() && !waits {
        worker.again = None;
        let saved = cache.and_then(|cache| cache.saved_readings(key.context.campaign));
        worker.pending = Some(Pending::start(key, move |key| {
            read_place(reader, saved, key)
        }));
    } else if let (Some(ties), None) = (reading.ties(), &worker.people) {
        if ties.people == People::Awaited {
            let place = ties.place;
            worker.people = Some(Pending::start(key, move |key| {
                read_people(reader, key, place)
            }));
        }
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
