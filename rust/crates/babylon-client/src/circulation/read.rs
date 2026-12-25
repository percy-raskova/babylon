//! The read of a period's money and work, for the two maps (ADR524).
//!
//! It follows the loader pattern of rule UI-07: its key is one committed observation, its result
//! is a reading or a named refusal, and no zero stands in for either. The full view alone reads
//! it (UI-09).

use babylon_persistence::money_journal::{CountryMoney, JournalError};
use babylon_persistence::observer_reader::{
    CountyBooks, ObserverEconomyError, ObserverEconomyReader, SavedReadings,
};
use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};

use super::reading::Reading;
use crate::navigation::{Navigation, Perspective, Workspace, WorldLive};
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_controls::FULL_VIEW_KEY;
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;

/// The wait before a read asks again for payments that are still being written down, in seconds.
const RETRY: f64 = 3.0;

/// The committed observation a reading is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Key {
    context: ObservationContext,
    foundation: String,
    tick_hash: Option<String>,
}

/// Why nothing shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The organization doesn't know it, and only the full view reads it.
    Withheld,
    /// The viewed period is the founding: nothing has moved yet.
    NoPeriodClosed,
    Books(ObserverEconomyError),
    Money(JournalError),
}

impl Refusal {
    fn words(self) -> String {
        match self {
            Self::Withheld => format!(
                "Your organization doesn't know what moves in the whole country. {FULL_VIEW_KEY}"
            ),
            Self::NoPeriodClosed => "No period has closed yet, so no money has moved.".into(),
            Self::Books(error) => {
                format!("The country's places were not read ({error}).")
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

/// The observation the maps show, as the last read left it.
#[derive(Resource, Debug, Default)]
pub(super) struct Current {
    key: Option<Key>,
    result: Option<Result<Reading, Refusal>>,
    /// Whether the period's payments are still being written down.
    unwritten: bool,
}

impl Current {
    #[cfg(test)]
    pub(super) fn of(result: Result<Reading, Refusal>) -> Self {
        Self {
            result: Some(result),
            ..Self::default()
        }
    }

    pub(super) fn reading(&self) -> Option<&Reading> {
        self.result.as_ref()?.as_ref().ok()
    }

    /// The period that shows.
    pub(super) fn period(&self) -> Option<u64> {
        self.key.as_ref().map(|key| key.context.tick)
    }

    /// The words that stand in place of the maps' money and work; `None` while they show.
    pub(super) fn words(&self) -> Option<String> {
        match (&self.key, &self.result) {
            (_, Some(Ok(_))) => None,
            (_, Some(Err(refusal))) => Some(refusal.words()),
            (Some(key), None) if self.unwritten => Some(format!(
                "The game is still writing down who paid whom in period {}…",
                key.context.tick
            )),
            (Some(key), None) => Some(format!(
                "Reading what moved in period {}…",
                key.context.tick
            )),
            (None, None) => Some("What moved hasn't been read yet.".into()),
        }
    }
}

type Answer = Result<(CountryMoney, CountyBooks), Refusal>;

/// The money of the period, and which counties keep one set of books. The books come from what was
/// saved beside the full view, where it holds them: the save itself answers only once the whole
/// opening is checked again.
fn bring(reader: Option<ObserverEconomyReader>, saved: Option<SavedReadings>, key: &Key) -> Answer {
    let hash = key
        .tick_hash
        .as_deref()
        .ok_or(Refusal::Books(ObserverEconomyError::SourceChanged))?;
    let reader = match reader {
        Some(reader) => reader,
        None => ObserverEconomyReader::from_observer_env().map_err(Refusal::Books)?,
    };
    let (campaign, tick) = (key.context.campaign, key.context.tick);
    let money = reader
        .country_money_for_frame(campaign, tick, &key.foundation, hash)
        .map_err(Refusal::Money)?;
    let kept = saved
        .map(|saved| saved.county_books())
        .transpose()
        .map_err(Refusal::Books)?;
    let books = match kept.flatten() {
        Some(books) => books,
        None => reader
            .county_books_for_frame(campaign, tick, &key.foundation, hash)
            .map_err(Refusal::Books)?,
    };
    Ok((money, books))
}

/// The read in flight, and when one refused for payments not written down yet asks again.
#[derive(Resource, Default)]
struct Worker {
    pending: Option<(Key, Task<Answer>)>,
    again: Option<f64>,
}

impl Worker {
    fn finished(&mut self) -> Option<(Key, Answer)> {
        let (_, task) = self.pending.as_mut()?;
        let answer = tasks::block_on(tasks::futures_lite::future::poll_once(task))?;
        self.pending.take().map(|(key, _)| (key, answer))
    }
}

/// The observation the maps ask for, or the refusal that needs no read.
fn wanted(session: &ObserverSession, frame: &ObserverFrame) -> Option<Result<Key, Refusal>> {
    let context = session.context();
    if context.perspective != Perspective::FullObserver {
        return Some(Err(Refusal::Withheld));
    }
    let installed = frame.for_session(session)?;
    if context.tick == 0 {
        return Some(Err(Refusal::NoPeriodClosed));
    }
    Some(Ok(Key {
        context,
        foundation: installed.foundation_digest.clone(),
        tick_hash: installed.tick_content_hash.clone(),
    }))
}

fn follow(
    time: Res<Time<Real>>,
    session: Option<Res<ObserverSession>>,
    frame: Option<Res<ObserverFrame>>,
    cache: Option<Res<ObservationCache>>,
    position: Navigation,
    mut current: ResMut<Current>,
    mut worker: ResMut<Worker>,
) {
    let (Some(session), Some(frame)) = (session, frame) else {
        return;
    };
    // Nothing of the full view stays when that view ends.
    if position.perspective() != Perspective::FullObserver && current.reading().is_some() {
        *current = Current::default();
    }
    if position.workspace() != Some(Workspace::Circulation) {
        // A refused read asks again the next time the maps open.
        if matches!(current.result, Some(Err(_))) {
            *current = Current::default();
        }
        return;
    }
    let (key, refused) = match wanted(&session, &frame) {
        Some(Ok(key)) => (Some(key), None),
        Some(Err(refusal)) => (None, Some(Err(refusal))),
        None => (None, None),
    };
    if current.key != key || (key.is_none() && current.result != refused) {
        *current = Current {
            key,
            result: refused,
            unwritten: false,
        };
        worker.again = None;
    }
    let now = time.elapsed_secs_f64();
    match worker
        .finished()
        .filter(|(asked, _)| current.key.as_ref() == Some(asked))
    {
        Some((_, Err(Refusal::Money(JournalError::CoverageAbsent)))) => {
            worker.again = Some(now + RETRY);
            current.unwritten = true;
        }
        Some((_, answer)) => {
            let production = frame
                .for_session(&session)
                .and_then(|installed| installed.production.as_ref());
            current.result = Some(answer.and_then(|(money, books)| {
                production
                    .map(|production| Reading::of(&money, books, production))
                    .ok_or(Refusal::Books(ObserverEconomyError::InvalidProjection))
            }));
        }
        None => {}
    }
    let waits = worker.again.is_some_and(|again| now < again);
    if let (Some(key), None, None, false) = (&current.key, &current.result, &worker.pending, waits)
    {
        let reader = cache.as_deref().and_then(ObservationCache::full_reader);
        let saved = cache
            .as_deref()
            .and_then(|cache| cache.saved_readings(key.context.campaign));
        let asked = key.clone();
        let task = IoTaskPool::get_or_init(TaskPool::default)
            .spawn(async move { bring(reader, saved, &asked) });
        worker.pending = Some((key.clone(), task));
        worker.again = None;
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Current>()
        .init_resource::<Worker>()
        .add_systems(
            Update,
            follow
                .after(ObserverSet::Install)
                .before(ObserverSet::Paint)
                .run_if(in_state(WorldLive)),
        );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_says_why_and_no_number_stands_in_for_it() {
        for refusal in [
            Refusal::Withheld,
            Refusal::NoPeriodClosed,
            Refusal::Books(ObserverEconomyError::SourceChanged),
            Refusal::Money(JournalError::DetailExpired),
            Refusal::Money(JournalError::Database),
        ] {
            let current = Current::of(Err(refusal));
            assert!(current.reading().is_none());
            let words = current.words().expect("the reason");
            assert!(
                words.ends_with('.') || words.contains(FULL_VIEW_KEY),
                "{words}"
            );
        }
        assert_eq!(Current::of(Ok(Reading::default())).words(), None);
    }
}
