//! What everybody paid in one closed turn, added up once for every screen that shows it (ADR574).
//!
//! It follows the loader pattern of rule UI-07: its key is one committed observation, its result is
//! the turn's money or a named refusal, and no zero stands in for either. The full view alone reads
//! it (UI-09). A screen takes its own picture out of [`Money::flows`] and adds nothing up itself.

use babylon_kernel::economic_location::EconomicLocation;
use babylon_persistence::money_journal::{
    CountryFlow, CountryMoney, JournalError, MoneyPurpose, MoneyReferenceKind, PlaceBooks,
};
use babylon_persistence::observer_reader::{
    CountyBooks, ObserverEconomyError, ObserverEconomyReader, SavedReadings,
};
use babylon_persistence::turn_graph::Flows;
use bevy::prelude::*;
use bevy::tasks::{self, IoTaskPool, Task, TaskPool};

use crate::navigation::{ClassesPlate, Navigation, Perspective, Workspace, WorldLive};
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_controls::FULL_VIEW_KEY;
use crate::observer_io::{ObservationCache, ObserverSet};
use crate::observer_ui::ObserverFrame;

/// The wait before a read asks again for payments that are still being written down, in seconds.
const RETRY: f64 = 3.0;

/// What a payment was for.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PaidFor {
    /// Work sold as it is done, by the industry that did it. It has no weight and is no freight.
    Services(Option<String>),
    /// Goods, paid for as they arrive.
    Goods,
    Taxes,
    PublicMoney,
    Profits,
    Wages,
    Rent,
    Mortgages,
    /// What businesses owe each other for goods and work.
    Bills,
    /// What governments borrow, pay back and pay on it.
    PublicDebt,
    Aid,
    Other,
}

impl PaidFor {
    fn of(flow: &CountryFlow) -> Self {
        match (flow.purpose, flow.reference) {
            (MoneyPurpose::DeliverySettlement, Some(MoneyReferenceKind::Service)) => {
                Self::Services(flow.trade.clone())
            }
            (MoneyPurpose::DeliverySettlement, _) => Self::Goods,
            (MoneyPurpose::Tax, _) => Self::Taxes,
            (MoneyPurpose::PublicTransfer, _) => Self::PublicMoney,
            (MoneyPurpose::OwnershipDistribution, _) => Self::Profits,
            (MoneyPurpose::WagePayment, _) => Self::Wages,
            (MoneyPurpose::Rent | MoneyPurpose::RentTake, _) => Self::Rent,
            (MoneyPurpose::MortgagePayment, _) => Self::Mortgages,
            (MoneyPurpose::TradeCredit | MoneyPurpose::TradeCreditPayment, _) => Self::Bills,
            (
                MoneyPurpose::PublicDebtSale
                | MoneyPurpose::PublicDebtInterest
                | MoneyPurpose::PublicDebtRepayment,
                _,
            ) => Self::PublicDebt,
            (MoneyPurpose::MutualAid | MoneyPurpose::HouseholdTransfer, _) => Self::Aid,
            _ => Self::Other,
        }
    }

    pub(crate) const fn name(&self) -> &'static str {
        match self {
            Self::Services(_) => "services",
            Self::Goods => "goods that arrived",
            Self::Taxes => "taxes",
            Self::PublicMoney => "public money",
            Self::Profits => "profits",
            Self::Wages => "wages",
            Self::Rent => "rent",
            Self::Mortgages => "mortgages",
            Self::Bills => "bills between businesses",
            Self::PublicDebt => "public debt",
            Self::Aid => "aid",
            Self::Other => "other payments",
        }
    }
}

/// Where an account stands; `None` for one that stands in no one place, as a company's with
/// workplaces in many does.
pub(crate) type Place = Option<EconomicLocation>;

/// The money of one turn.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Money {
    /// Every payment, by the places of its two ends and what it was for, in millionths of a dollar.
    pub(crate) flows: Flows<Place, PaidFor>,
    /// What the businesses of each place held.
    pub(crate) held: Vec<PlaceBooks>,
    /// Which counties keep one set of books.
    pub(crate) books: CountyBooks,
}

impl Money {
    /// The turn's money out of its payments as the save has them.
    /// # Errors
    /// Refuses a sum that doesn't fit.
    pub(crate) fn of(money: CountryMoney, books: CountyBooks) -> Result<Self, Refusal> {
        let flows = Flows::gather(
            money
                .flows
                .iter()
                .map(|flow| (flow.from, flow.to, PaidFor::of(flow), flow.amount_micros)),
        )
        .map_err(|_| Refusal::Money(JournalError::Projection))?;
        Ok(Self {
            flows,
            held: money.books,
            books,
        })
    }
}

/// The committed observation a turn's money is of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Key {
    pub(crate) context: ObservationContext,
    pub(crate) foundation: String,
    pub(crate) tick_hash: Option<String>,
}

/// Why no money shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// The organization doesn't know it, and only the full view reads it.
    Withheld,
    /// The viewed turn is the founding: nothing has moved yet.
    NoPeriodClosed,
    Books(ObserverEconomyError),
    Money(JournalError),
}

impl Refusal {
    pub(crate) fn words(self) -> String {
        match self {
            Self::Withheld => {
                format!("Your organization doesn't know who paid whom everywhere. {FULL_VIEW_KEY}")
            }
            Self::NoPeriodClosed => "No period has closed yet, so no money has moved.".into(),
            Self::Books(error) => format!("The country's places were not read ({error})."),
            Self::Money(JournalError::DetailExpired) => {
                "The game keeps who paid whom for a year of turns. This one is older.".into()
            }
            Self::Money(error) => {
                format!("The payments of this period were not read ({error}).")
            }
        }
    }
}

/// The money of the observation on screen, as the last read left it.
#[derive(Resource, Debug, Default)]
pub(crate) struct TurnMoney {
    key: Option<Key>,
    result: Option<Result<Money, Refusal>>,
    /// Whether the turn's payments are still being written down.
    unwritten: bool,
}

impl TurnMoney {
    /// A turn's money as its read left it, for a test that needs no database.
    #[cfg(test)]
    pub(crate) fn read(key: Option<Key>, result: Result<Money, Refusal>) -> Self {
        Self {
            key,
            result: Some(result),
            unwritten: false,
        }
    }

    pub(crate) const fn key(&self) -> Option<&Key> {
        self.key.as_ref()
    }

    pub(crate) const fn result(&self) -> Option<&Result<Money, Refusal>> {
        self.result.as_ref()
    }

    pub(crate) fn money(&self) -> Option<&Money> {
        self.result.as_ref()?.as_ref().ok()
    }

    /// The period that shows.
    pub(crate) fn period(&self) -> Option<u64> {
        self.key.as_ref().map(|key| key.context.tick)
    }

    /// The words that stand in place of the money; `None` while it shows.
    pub(crate) fn words(&self) -> Option<String> {
        match (&self.key, &self.result) {
            (_, Some(Ok(_))) => None,
            (_, Some(Err(refusal))) => Some(refusal.words()),
            (Some(key), None) if self.unwritten => Some(format!(
                "The game is still writing down who paid whom in period {}…",
                key.context.tick
            )),
            (Some(key), None) => Some(format!(
                "Reading who paid whom in period {}…",
                key.context.tick
            )),
            (None, None) => Some("Who paid whom hasn't been read yet.".into()),
        }
    }
}

type Answer = Result<Money, Refusal>;

/// The money of the turn, and which counties keep one set of books. The books come from what was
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
    Money::of(money, books)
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

/// The observation the screens ask for, or the refusal that needs no read.
pub(crate) fn wanted(
    session: &ObserverSession,
    frame: &ObserverFrame,
) -> Option<Result<Key, Refusal>> {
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

/// Whether a screen on show takes its picture out of the turn's money.
fn shown(position: &Navigation) -> bool {
    position.workspace() == Some(Workspace::Circulation)
        || position.classes_plate() == Some(ClassesPlate::Ties)
}

fn follow(
    time: Res<Time<Real>>,
    (session, frame): (Option<Res<ObserverSession>>, Option<Res<ObserverFrame>>),
    cache: Option<Res<ObservationCache>>,
    position: Navigation,
    mut turn: ResMut<TurnMoney>,
    mut worker: ResMut<Worker>,
) {
    let (Some(session), Some(frame)) = (session, frame) else {
        return;
    };
    // Nothing of the full view stays when that view ends.
    if position.perspective() != Perspective::FullObserver && turn.money().is_some() {
        *turn = TurnMoney::default();
    }
    if !shown(&position) {
        // A refused read asks again the next time a screen opens.
        if matches!(turn.result, Some(Err(_))) {
            *turn = TurnMoney::default();
        }
        return;
    }
    let (key, refused) = match wanted(&session, &frame) {
        Some(Ok(key)) => (Some(key), None),
        Some(Err(refusal)) => (None, Some(Err(refusal))),
        None => (None, None),
    };
    if turn.key != key || (key.is_none() && turn.result != refused) {
        *turn = TurnMoney {
            key,
            result: refused,
            unwritten: false,
        };
        worker.again = None;
    }
    let now = time.elapsed_secs_f64();
    match worker
        .finished()
        .filter(|(asked, _)| turn.key.as_ref() == Some(asked))
    {
        Some((_, Err(Refusal::Money(JournalError::CoverageAbsent)))) => {
            worker.again = Some(now + RETRY);
            turn.unwritten = true;
        }
        Some((_, answer)) => turn.result = Some(answer),
        None => {}
    }
    let waits = worker.again.is_some_and(|again| now < again);
    if let (Some(key), None, None, false) = (&turn.key, &turn.result, &worker.pending, waits) {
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

/// When the turn's money is taken in. A screen makes its picture after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct TurnMoneyRead;

/// Registers the turn's money. Every screen that shows it calls this; the second call adds nothing.
pub(crate) fn install(app: &mut App) {
    if app.world().contains_resource::<TurnMoney>() {
        return;
    }
    app.init_resource::<TurnMoney>()
        .init_resource::<Worker>()
        .add_systems(
            Update,
            follow
                .in_set(TurnMoneyRead)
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
            let turn = TurnMoney::read(None, Err(refusal));
            assert!(turn.money().is_none());
            let words = turn.words().expect("the reason");
            assert!(
                words.ends_with('.') || words.contains(FULL_VIEW_KEY),
                "{words}"
            );
        }
        assert_eq!(TurnMoney::read(None, Ok(Money::default())).words(), None);
    }

    #[test]
    fn a_payment_is_told_by_what_it_was_for_and_a_service_by_who_did_it() {
        let flow = |purpose, trade: Option<&str>| CountryFlow {
            from: None,
            to: None,
            purpose,
            reference: trade.map(|_| MoneyReferenceKind::Service),
            trade: trade.map(str::to_owned),
            amount_micros: 1,
        };
        let sold = MoneyPurpose::DeliverySettlement;
        assert_eq!(PaidFor::of(&flow(sold, None)), PaidFor::Goods);
        assert_eq!(
            PaidFor::of(&flow(sold, Some("Food"))),
            PaidFor::Services(Some("Food".into()))
        );
        assert_eq!(
            PaidFor::of(&flow(MoneyPurpose::RentTake, None)),
            PaidFor::Rent
        );
        assert_eq!(
            PaidFor::of(&flow(MoneyPurpose::PublicDebtInterest, None)),
            PaidFor::PublicDebt
        );
    }
}
