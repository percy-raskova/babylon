//! The read of what ties a place to every other, for the side of the class plate that shows it (ADR522).
//!
//! The payments come from [`TurnMoney`], which every screen shares (ADR574): this module takes
//! out of them what has an end at the county the player stands in. It follows rule UI-07: its key
//! is one committed observation of one county, its result is the web or a named refusal, and no
//! zero stands in for either. A county that shares its books opens as the place that holds them,
//! with every county in it by name. The money and the goods show as soon as they are read; the
//! people come after them, since who lives where is told only once the opening is checked.

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::{ObserverEconomyError, ObserverEconomyReader};
use babylon_persistence::production_observation::ProductionSnapshot;
use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};

use super::ties::{self, People, Ties};
use crate::class_graph::read::ClassGraphKey;
use crate::navigation::{ClassesPlate, Navigation, Perspective, WorldLive};
use crate::observer::ObserverSession;
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;
use crate::selection::Selection;
use crate::turn_money::{self, Key, Money, Refusal, TurnMoney, TurnMoneyRead};

/// Why no web shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TiesRefusal {
    /// The turn's money doesn't show, and why.
    Money(Refusal),
    /// The economy has no books that hold the county.
    NotCounted,
    /// The installed frame holds no goods to go with the money.
    Unreadable,
}

impl TiesRefusal {
    fn words(self) -> String {
        match self {
            Self::Money(refusal) => refusal.words(),
            Self::NotCounted => "The game keeps no books for this county.".into(),
            Self::Unreadable => "What went in and out this period could not be read.".into(),
        }
    }
}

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

/// The web of the place whose books hold the county, out of the turn's money and the goods of the installed frame.
fn web(
    money: &Money,
    production: &ProductionSnapshot,
    key: &ClassGraphKey,
) -> Result<Ties, TiesRefusal> {
    let place = money
        .books
        .place_of(key.county)
        .ok_or(TiesRefusal::NotCounted)?;
    let home = EconomicLocation::domestic_county(place).map_err(|_| TiesRefusal::NotCounted)?;
    let (inside, crossed) = ties::money(&money.flows, Some(home));
    Ok(Ties {
        place,
        books: money.books.clone(),
        people: People::Awaited,
        inside,
        gates: ties::gates(crossed, &ties::goods(production, key.context.tick, home)),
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

/// The read in flight of the people in the middle of the web.
#[derive(Resource, Default)]
struct Worker(Option<Pending<People>>);

/// The observation of one county, out of the observation the turn's money is of.
pub(super) fn at(key: &Key, county: CountyGeoid) -> ClassGraphKey {
    ClassGraphKey {
        context: key.context.clone(),
        county,
        foundation: key.foundation.clone(),
        tick_hash: key.tick_hash.clone(),
    }
}

fn follow(
    turn: Res<TurnMoney>,
    (session, frame): (Option<Res<ObserverSession>>, Option<Res<ObserverFrame>>),
    cache: Option<Res<ObservationCache>>,
    selected: Res<Selection>,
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
    let key = turn.key().map(|key| at(key, selected.place()));
    if reading.key != key {
        reading.turn_to(key.clone(), None);
    }
    match (turn.result(), &key) {
        (Some(Ok(money)), Some(key)) if reading.result.is_none() => {
            let production = frame
                .for_session(&session)
                .and_then(|installed| installed.production.as_ref());
            let result = production
                .ok_or(TiesRefusal::Unreadable)
                .and_then(|production| web(money, production, key));
            reading.turn_to(Some(key.clone()), Some(result));
        }
        (Some(Err(refusal)), _) => {
            let refused = Some(Err(TiesRefusal::Money(*refusal)));
            if reading.result != refused {
                reading.turn_to(key.clone(), refused);
            }
        }
        _ => {}
    }
    if let Some((_, people)) =
        finished(&mut worker.0).filter(|(asked, _)| reading.key.as_ref() == Some(asked))
    {
        reading.people_came(people);
    }
    let (Some(key), Some(ties), None) = (&reading.key, reading.ties(), &worker.0) else {
        return;
    };
    if ties.people == People::Awaited {
        let reader = cache.as_deref().and_then(ObservationCache::full_reader);
        let place = ties.place;
        worker.0 = Some(Pending::start(key, move |key| {
            read_people(reader, key, place)
        }));
    }
}

pub(super) fn install(app: &mut App) {
    turn_money::install(app);
    app.init_resource::<Selection>()
        .init_resource::<TiesReading>()
        .init_resource::<Worker>()
        .add_systems(
            Update,
            follow
                .after(TurnMoneyRead)
                .before(ObserverSet::Paint)
                .run_if(in_state(WorldLive)),
        );
}
