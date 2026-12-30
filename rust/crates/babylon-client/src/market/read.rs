//! The read of a period's share market, for the strip and the page.
//!
//! It follows the loader pattern of rule UI-07: its key is one committed observation, and its result is a reading or
//! a named refusal. While the market of a new period is still being written down, the last one stays, and what shows
//! says which period it is of.

#[cfg(test)]
use babylon_persistence::identity::CampaignId;
use babylon_persistence::money_journal::{JournalError, ShareLineKind, ShareMarketReading};
use babylon_persistence::observer_reader::{ObserverEconomyError, ObserverEconomyReader};
use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};
#[cfg(test)]
use uuid::Uuid;

use super::page::close_line;
use crate::navigation::{Navigation, Perspective, Workspace, WorldLive};
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;
use crate::selection::Selection;

/// The wait before a read asks again for a market that is still being written down, in seconds.
const RETRY: f64 = 3.0;

/// The committed observation a reading is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Key {
    context: ObservationContext,
    foundation: String,
    tick_hash: String,
}

/// Why no price shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Refusal {
    /// The viewed period is the founding.
    NoPeriodClosed,
    /// This world has no share market.
    NoMarket,
    Reader(ObserverEconomyError),
    Prices(JournalError),
}

impl Refusal {
    fn words(self) -> String {
        match self {
            Self::NoPeriodClosed => "No period has closed yet, so no share has a price.".to_owned(),
            Self::NoMarket => "No shares are sold in this game.".to_owned(),
            Self::Reader(error) => format!("The share prices were not read ({error})."),
            Self::Prices(error) => format!("The share prices were not read ({error})."),
        }
    }
}

type Read<T> = Result<T, Refusal>;

/// The share market that shows, as the last read left it.
#[derive(Resource, Debug, Default)]
pub(crate) struct Current {
    key: Option<Key>,
    result: Option<Read<ShareMarketReading>>,
    /// Whether the period's market is still being written down.
    unwritten: bool,
    /// The market of an earlier period of the same game, until the period's own is read.
    last: Option<(Key, ShareMarketReading)>,
}

impl Current {
    #[cfg(test)]
    pub(super) fn of(period: u64, result: Read<ShareMarketReading>) -> Self {
        Self {
            key: Some(Key::of(period)),
            result: Some(result),
            ..Self::default()
        }
    }

    /// A market that has been read, for a part that asks only whether shares have prices.
    #[cfg(test)]
    pub(crate) fn already_read(reading: ShareMarketReading) -> Self {
        Self::of(3, Ok(reading))
    }

    fn held(&self) -> Option<(&Key, &ShareMarketReading)> {
        match (&self.key, &self.result) {
            (Some(key), Some(Ok(reading))) => Some((key, reading)),
            (_, Some(Err(_))) => None,
            _ => self.last.as_ref().map(|(key, reading)| (key, reading)),
        }
    }

    /// The market that shows and the period it is of.
    pub(super) fn reading(&self) -> Option<(u64, &ShareMarketReading)> {
        self.held()
            .map(|(key, reading)| (key.context.tick, reading))
    }

    /// Whether shares have prices to read.
    pub(crate) fn has_prices(&self) -> bool {
        self.reading()
            .is_some_and(|(_, reading)| !reading.history.is_empty())
    }

    /// Why no price shows, or why the prices are an earlier period's; `None` while the period's own show.
    pub(super) fn words(&self) -> Option<String> {
        let shown = self.reading().map(|(period, _)| period);
        match (&self.key, &self.result) {
            (_, Some(Ok(_))) => None,
            (_, Some(Err(refusal))) => Some(refusal.words()),
            (Some(key), None) => Some(match (shown, self.unwritten) {
                (Some(period), _) => format!(
                    "The prices of period {} are being written down. These are period {period}'s.",
                    key.context.tick
                ),
                (None, true) => format!(
                    "The prices of period {} are being written down.",
                    key.context.tick
                ),
                (None, false) => format!("Reading the prices of period {}…", key.context.tick),
            }),
            (None, None) => match shown {
                Some(period) => Some(format!("These are the prices of period {period}.")),
                None => Some("No price has been read yet.".to_owned()),
            },
        }
    }

    /// Turns to another observation, and keeps the market that showed while it is of the same game and no later.
    fn turn_to(
        &mut self,
        now: &ObservationContext,
        key: Option<Key>,
        refused: Option<Read<ShareMarketReading>>,
    ) {
        let held = match (self.key.take(), self.result.take()) {
            (Some(key), Some(Ok(reading))) => Some((key, reading)),
            _ => self.last.take(),
        };
        *self = Self {
            key,
            result: refused,
            unwritten: false,
            last: held.filter(|(of, _)| {
                of.context.campaign == now.campaign && of.context.tick <= now.tick
            }),
        };
    }
}

impl Key {
    #[cfg(test)]
    fn of(tick: u64) -> Self {
        Self {
            context: ObservationContext {
                campaign: CampaignId::from_uuid(Uuid::nil()),
                perspective: Perspective::FullObserver,
                tick,
                generation: 0,
            },
            foundation: String::new(),
            tick_hash: tick.to_string(),
        }
    }

    fn frame(&self) -> (&str, &str) {
        (&self.foundation, &self.tick_hash)
    }
}

/// What the shares of one line cost at every close up to a period.
#[derive(Resource, Debug, Default)]
pub(super) struct Past {
    of: Option<(Key, ShareLineKind)>,
    prices: Option<Read<Vec<(u64, i128)>>>,
}

impl Past {
    #[cfg(test)]
    pub(super) fn of(period: u64, line: ShareLineKind, prices: Vec<(u64, i128)>) -> Self {
        Self {
            of: Some((Key::of(period), line)),
            prices: Some(Ok(prices)),
        }
    }

    /// The closes of `line`; `None` until they are read.
    pub(super) fn prices(&self, line: ShareLineKind) -> Option<&[(u64, i128)]> {
        let (_, of) = self.of.as_ref()?;
        (*of == line)
            .then(|| self.prices.as_ref()?.as_ref().ok().map(Vec::as_slice))
            .flatten()
    }
}

/// Holds `reading` as a read of the observation that shows would leave it, with closes of the line that the page opens
/// at in the shape of the index.
#[cfg(test)]
pub(crate) fn hold(world: &mut World, reading: ShareMarketReading) {
    let key = wanted(
        world.resource::<ObserverSession>(),
        world.resource::<ObserverFrame>(),
    )
    .and_then(Result::ok)
    .expect("a period has closed");
    let line = close_line(None, &reading).expect("a line");
    let last = reading.history.last().map_or(1, |close| close.index.max(1));
    let closes = reading
        .history
        .iter()
        .map(|close| {
            (
                close.period,
                line.price / i128::from(last) * i128::from(close.index),
            )
        })
        .collect();
    let past = Past {
        of: Some((key.clone(), line.kind)),
        prices: Some(Ok(closes)),
    };
    world.insert_resource(past);
    world.insert_resource(Current {
        key: Some(key),
        result: Some(Ok(reading)),
        ..Current::default()
    });
}

/// One read at a time, and when one that was refused as not written down yet asks again.
#[derive(Resource)]
struct Errand<K: Send + Sync + 'static, T: Send + Sync + 'static> {
    pending: Option<(K, Task<Read<T>>)>,
    again: Option<f64>,
}

impl<K: Send + Sync, T: Send + Sync> Default for Errand<K, T> {
    fn default() -> Self {
        Self {
            pending: None,
            again: None,
        }
    }
}

impl<K: Send + Sync + Clone, T: Send + Sync> Errand<K, T> {
    fn finished(&mut self) -> Option<(K, Read<T>)> {
        let (_, task) = self.pending.as_mut()?;
        let answer = tasks::block_on(tasks::futures_lite::future::poll_once(task))?;
        self.pending.take().map(|(key, _)| (key, answer))
    }

    /// Asks unless a read is under way or the wait is not over.
    fn ask(
        &mut self,
        now: f64,
        key: &K,
        perspective: Perspective,
        cache: Option<&ObservationCache>,
        read: impl FnOnce(&ObserverEconomyReader, &K) -> Result<T, Refusal> + Send + 'static,
    ) {
        if self.pending.is_some() || self.again.is_some_and(|again| now < again) {
            return;
        }
        let shared = cache
            .filter(|_| perspective == Perspective::FullObserver)
            .and_then(ObservationCache::full_reader);
        let asked = key.clone();
        let task = IoTaskPool::get_or_init(TaskPool::default).spawn(async move {
            let reader = match (shared, perspective) {
                (Some(reader), _) => Ok(reader),
                (None, Perspective::FullObserver) => ObserverEconomyReader::from_observer_env(),
                (None, Perspective::PlayerKnowledge) => ObserverEconomyReader::from_known_env(),
            }
            .map_err(Refusal::Reader)?;
            read(&reader, &asked)
        });
        self.pending = Some((key.clone(), task));
        self.again = None;
    }
}

type MarketErrand = Errand<Key, ShareMarketReading>;
type PastErrand = Errand<(Key, ShareLineKind), Vec<(u64, i128)>>;

/// The observation whose market is asked for, or the refusal that needs no read.
fn wanted(session: &ObserverSession, frame: &ObserverFrame) -> Option<Result<Key, Refusal>> {
    let context = session.context();
    let installed = frame.for_session(session)?;
    if context.tick == 0 {
        return Some(Err(Refusal::NoPeriodClosed));
    }
    Some(Ok(Key {
        context,
        foundation: installed.foundation_digest.clone(),
        tick_hash: installed.tick_content_hash.clone()?,
    }))
}

fn follow(
    time: Res<Time<Real>>,
    session: Option<Res<ObserverSession>>,
    frame: Option<Res<ObserverFrame>>,
    cache: Option<Res<ObservationCache>>,
    mut current: ResMut<Current>,
    mut errand: ResMut<MarketErrand>,
) {
    let (Some(session), Some(frame)) = (session, frame) else {
        return;
    };
    let (key, refused) = match wanted(&session, &frame) {
        Some(Ok(key)) => (Some(key), None),
        Some(Err(refusal)) => (None, Some(Err(refusal))),
        None => (None, None),
    };
    if current.key != key || (key.is_none() && current.result != refused) {
        current.turn_to(&session.context(), key, refused);
        errand.again = None;
    }
    let now = time.elapsed_secs_f64();
    match errand
        .finished()
        .filter(|(asked, _)| current.key.as_ref() == Some(asked))
    {
        Some((_, Err(Refusal::Prices(JournalError::CoverageAbsent)))) => {
            errand.again = Some(now + RETRY);
            if !current.unwritten {
                current.unwritten = true;
            }
        }
        Some((_, answer)) => current.result = Some(answer),
        None => {}
    }
    if let (Some(key), None) = (&current.key, &current.result) {
        let view = key.context.perspective;
        errand.ask(now, key, view, cache.as_deref(), |reader, key| {
            let (campaign, period) = (key.context.campaign, key.context.tick);
            reader
                .share_market_for_frame(campaign, period, key.frame())
                .map_err(Refusal::Prices)?
                .ok_or(Refusal::NoMarket)
        });
    }
}

/// Reads the closes of the line that the page shows.
fn follow_past(
    time: Res<Time<Real>>,
    (current, selection): (Res<Current>, Res<Selection>),
    cache: Option<Res<ObservationCache>>,
    position: Navigation,
    mut past: ResMut<Past>,
    mut errand: ResMut<PastErrand>,
) {
    if position.workspace() != Some(Workspace::Market) {
        return;
    }
    let of = current
        .held()
        .filter(|(_, reading)| !reading.history.is_empty())
        .and_then(|(key, reading)| {
            Some((key.clone(), close_line(selection.company(), reading)?.kind))
        });
    if past.of != of {
        // The closes that show stay until the ones of a later period are read.
        let same = past.of.as_ref().map(|(_, line)| *line) == of.as_ref().map(|(_, line)| *line);
        let prices = past.prices.take().filter(|prices| same && prices.is_ok());
        *past = Past { of, prices };
        errand.again = Some(0.0);
    }
    let asked = errand.again.is_some();
    if let Some((of, answer)) = errand.finished() {
        if past.of.as_ref() == Some(&of) {
            past.prices = Some(answer);
        }
    }
    if let (Some(of), true) = (&past.of, asked) {
        let view = of.0.context.perspective;
        let now = time.elapsed_secs_f64();
        errand.ask(now, of, view, cache.as_deref(), |reader, (key, line)| {
            let (campaign, period) = (key.context.campaign, key.context.tick);
            reader
                .share_prices_for_frame(campaign, period, key.frame(), *line)
                .map_err(Refusal::Prices)
        });
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Current>()
        .init_resource::<Past>()
        .init_resource::<MarketErrand>()
        .init_resource::<PastErrand>()
        .add_systems(
            Update,
            (follow, follow_past)
                .chain()
                .after(ObserverSet::Install)
                .before(ObserverSet::Paint)
                .run_if(in_state(WorldLive)),
        );
}

#[cfg(test)]
mod tests {
    use super::super::words::support;
    use super::*;

    #[test]
    fn each_refusal_says_why_and_no_price_stands_in_for_it() {
        for refusal in [
            Refusal::NoPeriodClosed,
            Refusal::NoMarket,
            Refusal::Reader(ObserverEconomyError::SourceChanged),
            Refusal::Prices(JournalError::Database),
        ] {
            let current = Current::of(4, Err(refusal));
            assert_eq!(current.reading(), None);
            assert!(!current.has_prices());
            assert!(current.words().expect("the reason").ends_with('.'));
        }
        let read = Current::of(4, Ok(support::market()));
        assert_eq!(read.words(), None);
        assert!(read.has_prices());
    }

    #[test]
    fn the_last_prices_stay_with_their_period_until_the_next_are_written_down() {
        let next = Key::of(5);
        let mut current = Current::of(4, Ok(support::market()));
        current.turn_to(&next.context, None, None);
        assert_eq!(current.reading().map(|(period, _)| period), Some(4));
        current.turn_to(&next.context, Some(next.clone()), None);
        current.unwritten = true;
        assert_eq!(current.reading().map(|(period, _)| period), Some(4));
        assert_eq!(
            current.words().as_deref(),
            Some("The prices of period 5 are being written down. These are period 4's.")
        );
        current.result = Some(Ok(support::market()));
        assert_eq!(current.reading().map(|(period, _)| period), Some(5));
        // Going back to an earlier period, or to another game, keeps nothing.
        let earlier = Key::of(3);
        current.turn_to(&earlier.context, Some(earlier.clone()), None);
        assert_eq!(current.reading(), None);
        let mut current = Current::of(4, Ok(support::market()));
        let mut other = Key::of(5);
        other.context.campaign =
            babylon_persistence::identity::CampaignId::from_uuid(uuid::Uuid::max());
        current.turn_to(&other.context, Some(other.clone()), None);
        assert_eq!(current.reading(), None);
    }

    #[test]
    fn a_refusal_never_shows_the_last_prices() {
        let next = Key::of(5);
        let mut current = Current::of(4, Ok(support::market()));
        current.turn_to(&next.context, Some(next.clone()), None);
        current.result = Some(Err(Refusal::Prices(JournalError::SourceChanged)));
        assert_eq!(current.reading(), None);
    }
}
