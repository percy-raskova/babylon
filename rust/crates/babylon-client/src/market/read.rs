//! The read of a period's share market, for the strip and the page.
//!
//! It follows the loader pattern of rule UI-07: its key is one committed observation, and its result is a reading or
//! a named refusal. While the market of a new period is still being written down, the last one stays, and what shows
//! says which period it is of.

use babylon_persistence::money_journal::{JournalError, ShareLineKind, ShareMarketReading};
use babylon_persistence::observer_reader::{ObserverEconomyError, ObserverEconomyReader};
use bevy::prelude::*;

use super::page;
use crate::errand::Errand;
use crate::glance::Whose;
use crate::navigation::{Navigation, Perspective, Workspace, WorldLive};
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;
use crate::selection::Selection;
use crate::turn_on_screen::TurnOnScreen;

/// The wait before a read asks again for a market that is still being written down, in seconds.
const RETRY: f64 = 3.0;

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
    key: Option<TurnOnScreen>,
    result: Option<Read<ShareMarketReading>>,
    /// Whether the period's market is still being written down.
    unwritten: bool,
    /// The market of an earlier period of the same game, until the period's own is read.
    last: Option<(TurnOnScreen, ShareMarketReading)>,
}

impl Current {
    #[cfg(test)]
    pub(super) fn of(period: u64, result: Read<ShareMarketReading>) -> Self {
        Self {
            key: Some(TurnOnScreen::at(period)),
            result: Some(result),
            ..Self::default()
        }
    }

    /// A market whose read is still out.
    #[cfg(test)]
    pub(crate) fn being_read() -> Self {
        Self {
            key: Some(TurnOnScreen::at(3)),
            ..Self::default()
        }
    }

    /// A market that has been read, for a part that asks only whether shares have prices.
    #[cfg(test)]
    pub(crate) fn already_read(reading: ShareMarketReading) -> Self {
        Self::of(3, Ok(reading))
    }

    fn held(&self) -> Option<(&TurnOnScreen, &ShareMarketReading)> {
        match (&self.key, &self.result) {
            (Some(key), Some(Ok(reading))) => Some((key, reading)),
            (_, Some(Err(_))) => None,
            _ => self.last.as_ref().map(|(key, reading)| (key, reading)),
        }
    }

    /// The market that shows and the period it is of.
    pub(crate) fn reading(&self) -> Option<(u64, &ShareMarketReading)> {
        self.held()
            .map(|(key, reading)| (key.context.tick, reading))
    }

    /// Whether shares have prices to read.
    pub(crate) fn has_prices(&self) -> bool {
        self.reading()
            .is_some_and(|(_, reading)| !reading.history.is_empty())
    }

    /// Whether the read of the turn on screen is still out.
    pub(crate) const fn is_out(&self) -> bool {
        self.key.is_some() && self.result.is_none()
    }

    /// The earlier period whose prices still show while those of the period on screen are on their way.
    pub(super) fn behind(&self) -> Option<u64> {
        let (shown, _) = self.reading().filter(|_| self.has_prices())?;
        let on_screen = self.key.as_ref().map(|key| key.context.tick);
        (on_screen != Some(shown)).then_some(shown)
    }

    /// Why no price shows, or why the prices are an earlier period's; `None` while the period's own show.
    pub(super) fn words(&self) -> Option<String> {
        let shown = self.reading().map(|(period, _)| period);
        // A market that hadn't opened has no prices to speak of.
        let priced = shown.filter(|_| self.has_prices());
        match (&self.key, &self.result) {
            (_, Some(Ok(_))) => None,
            (_, Some(Err(refusal))) => Some(refusal.words()),
            // The other view asks again for the same prices.
            (Some(key), None) if shown == Some(key.context.tick) => None,
            (Some(key), None) => Some(match (priced, self.unwritten) {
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
            (None, None) => match priced {
                Some(period) => Some(format!("These are the prices of period {period}.")),
                None => Some("No price has been read yet.".to_owned()),
            },
        }
    }

    /// Turns to another observation, and keeps the market that showed while it is of the same game and no later.
    pub(super) fn turn_to(
        &mut self,
        now: &ObservationContext,
        key: Option<TurnOnScreen>,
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

/// What the shares of one line cost at every close up to a period.
#[derive(Resource, Debug, Default)]
pub(super) struct Past {
    of: Option<(TurnOnScreen, ShareLineKind)>,
    prices: Option<Read<Vec<(u64, i128)>>>,
    /// Whether nobody has been sent for the closes of this line yet.
    unread: bool,
}

impl Past {
    #[cfg(test)]
    pub(super) fn of(period: u64, line: ShareLineKind, prices: Vec<(u64, i128)>) -> Self {
        Self {
            of: Some((TurnOnScreen::at(period), line)),
            prices: Some(Ok(prices)),
            unread: false,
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
    let line = page::close_line(None, &reading).expect("a line");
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
        unread: false,
    };
    world.insert_resource(past);
    world.insert_resource(Current {
        key: Some(key),
        result: Some(Ok(reading)),
        ..Current::default()
    });
}

/// Sends for `key` with a reader that may read in its view.
fn ask<K: Clone + Send + Sync, T: Send + Sync>(
    errand: &mut Errand<K, Read<T>>,
    key: &K,
    perspective: Perspective,
    cache: Option<&ObservationCache>,
    read: impl FnOnce(&ObserverEconomyReader, &K) -> Read<T> + Send + 'static,
) {
    let shared = cache
        .filter(|_| perspective == Perspective::FullObserver)
        .and_then(ObservationCache::full_reader);
    errand.send(key, move |key| {
        let reader = match (shared, perspective) {
            (Some(reader), _) => Ok(reader),
            (None, Perspective::FullObserver) => ObserverEconomyReader::from_observer_env(),
            (None, Perspective::PlayerKnowledge) => ObserverEconomyReader::from_known_env(),
        }
        .map_err(Refusal::Reader)?;
        read(&reader, key)
    });
}

/// What the store calls the turn a price is of.
fn close_of(turn: &TurnOnScreen) -> Result<(&str, &str), Refusal> {
    turn.closed()
        .ok_or(Refusal::Prices(JournalError::SourceChanged))
}

type MarketErrand = Errand<TurnOnScreen, Read<ShareMarketReading>>;
type PastErrand = Errand<(TurnOnScreen, ShareLineKind), Read<Vec<(u64, i128)>>>;

/// The observation whose market is asked for, or the refusal that needs no read.
fn wanted(
    session: &ObserverSession,
    frame: &ObserverFrame,
) -> Option<Result<TurnOnScreen, Refusal>> {
    let turn = TurnOnScreen::of(session, frame)?;
    if turn.context.tick == 0 {
        return Some(Err(Refusal::NoPeriodClosed));
    }
    turn.closed()?;
    Some(Ok(turn))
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
        errand.rouse();
    }
    let now = time.elapsed_secs_f64();
    match errand
        .back()
        .filter(|(asked, _)| current.key.as_ref() == Some(asked))
    {
        Some((_, Err(Refusal::Prices(JournalError::CoverageAbsent)))) => {
            errand.rest_until(now + RETRY);
            if !current.unwritten {
                current.unwritten = true;
            }
        }
        Some((_, answer)) => current.result = Some(answer),
        None => {}
    }
    if let (Some(key), None, true) = (&current.key, &current.result, errand.is_free(now)) {
        let view = key.context.perspective;
        ask(&mut errand, key, view, cache.as_deref(), |reader, key| {
            let (campaign, period) = (key.context.campaign, key.context.tick);
            reader
                .share_market_for_frame(campaign, period, close_of(key)?)
                .map_err(Refusal::Prices)?
                .ok_or(Refusal::NoMarket)
        });
    }
}

/// Reads the closes of the line that the page shows.
fn follow_past(
    (current, selection, whose): (Res<Current>, Res<Selection>, Whose),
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
            Some((
                key.clone(),
                page::close_line(whose.line(&selection), reading)?.kind,
            ))
        });
    if past.of != of {
        // The closes that show stay until the ones of a later period are read.
        let same = past.of.as_ref().map(|(_, line)| *line) == of.as_ref().map(|(_, line)| *line);
        let prices = past.prices.take().filter(|prices| same && prices.is_ok());
        let unread = of.is_some();
        *past = Past { of, prices, unread };
    }
    if let Some((of, answer)) = errand.back() {
        if past.of.as_ref() == Some(&of) {
            past.prices = Some(answer);
        }
    }
    if past.unread && !errand.is_out() {
        past.unread = false;
        let Some(of) = &past.of else {
            return;
        };
        let view = of.0.context.perspective;
        ask(
            &mut errand,
            of,
            view,
            cache.as_deref(),
            |reader, (key, line)| {
                let (campaign, period) = (key.context.campaign, key.context.tick);
                reader
                    .share_prices_for_frame(campaign, period, close_of(key)?, *line)
                    .map_err(Refusal::Prices)
            },
        );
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
    use babylon_persistence::identity::CampaignId;
    use uuid::Uuid;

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
        let next = TurnOnScreen::at(5);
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
        assert_eq!(current.behind(), Some(4));
        current.result = Some(Ok(support::market()));
        assert_eq!(current.reading().map(|(period, _)| period), Some(5));
        assert_eq!(current.behind(), None);
        // The other view asks again for the prices that show.
        current.turn_to(&next.context, Some(next.clone()), None);
        current.result = None;
        current.last = Some((next.clone(), support::market()));
        assert_eq!((current.words(), current.behind()), (None, None));
        // Going back to an earlier period, or to another game, keeps nothing.
        let earlier = TurnOnScreen::at(3);
        current.turn_to(&earlier.context, Some(earlier.clone()), None);
        assert_eq!(current.reading(), None);
        let mut current = Current::of(4, Ok(support::market()));
        let mut other = TurnOnScreen::at(5);
        other.context.campaign = CampaignId::from_uuid(Uuid::max());
        current.turn_to(&other.context, Some(other.clone()), None);
        assert_eq!(current.reading(), None);
    }

    #[test]
    fn a_market_that_had_not_opened_has_no_prices_to_speak_of() {
        let mut early = support::market();
        early.history.clear();
        let mut current = Current::of(4, Ok(early));
        assert_eq!(current.words(), None);
        let next = TurnOnScreen::at(5);
        current.turn_to(&next.context, Some(next.clone()), None);
        current.unwritten = true;
        assert_eq!(
            current.words().as_deref(),
            Some("The prices of period 5 are being written down.")
        );
    }

    #[test]
    fn a_refusal_never_shows_the_last_prices() {
        let next = TurnOnScreen::at(5);
        let mut current = Current::of(4, Ok(support::market()));
        current.turn_to(&next.context, Some(next.clone()), None);
        current.result = Some(Err(Refusal::Prices(JournalError::SourceChanged)));
        assert_eq!(current.reading(), None);
    }
}
