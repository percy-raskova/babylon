//! The laws of a turn's graph, held on every closed turn of a game that was played and saved.
//!
//! `BABYLON_OBSERVER_DSN=... BABYLON_PLAYED_CAMPAIGN=<id> BABYLON_PLAYED_TURNS=1-20 cargo test -p babylon-persistence
//! --lib turn_graph::played -- --ignored --nocapture`. The money pages of those turns must be written down already.
//!
//! The things are the game's accounts: one identity for a workplace, a household group, a company, a government and
//! an organization, whether money moves or hours do.
use super::{BothWays, Flows};
use crate::economic_content::EconomicContentAdmission;
use crate::economic_flows::{self, FlowAccount, FoundingAccounts};
use crate::identity::CampaignId;
use crate::michigan_economy;
use crate::money_journal::{MoneyEndpoint, MoneyLocationKind};
use crate::observer_material::{self, ClosedFrame};
use crate::observer_reader::{ObserverEconomyError, ObserverEconomyReader, ObserverMaterialCursor};
use babylon_material_circuit::{
    AccountId, CashTransferPurpose, CircuitAccounting, MonetaryBook, MoneyTransferPurpose,
};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

/// What a payment was for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Paid {
    Purchase,
    Wage,
    Cash(&'static str),
}

/// What an hour of a household group went to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Spent {
    AtWork,
    AtHome,
    Kept,
    /// To an organization, by the actor it was given to.
    Given(u64),
    Free,
}

type Money = Flows<AccountId, Paid>;
type Hours = Flows<AccountId, Spent>;

/// One closed turn, with where its accounts stand and what each held at its two ends.
struct Turn {
    money: Money,
    hours: Hours,
    accounts: BTreeMap<AccountId, FlowAccount>,
    opened: BTreeMap<AccountId, u128>,
    closed: BTreeMap<AccountId, u128>,
    /// The hours each household group had.
    day: BTreeMap<AccountId, u128>,
    /// Wages earned in the turn, employer to household group.
    earned: Flows<AccountId, ()>,
    foundation: String,
    hash: String,
}

fn whole(amount: i128) -> u128 {
    u128::try_from(amount).expect("an amount is never below nothing")
}

/// What each account holds: its cash, and what it has set aside for goods and shifts it has not paid yet.
fn holdings(book: &MonetaryBook) -> BTreeMap<AccountId, u128> {
    let book = book.snapshot();
    let mut held = BTreeMap::<AccountId, u128>::new();
    for account in &book.accounts {
        *held.entry(account.id).or_default() += whole(account.cash.micro_units());
    }
    for order in &book.purchases {
        let aside = order.reserved_amount().expect("a reserve");
        *held.entry(order.buyer).or_default() += whole(aside.micro_units());
    }
    for shift in &book.shifts {
        let aside = shift.reserved_amount().expect("a reserve");
        *held.entry(shift.employer).or_default() += whole(aside.micro_units());
    }
    held
}

fn paid(purpose: MoneyTransferPurpose) -> Paid {
    match purpose {
        MoneyTransferPurpose::DeliverySettlement(_) => Paid::Purchase,
        MoneyTransferPurpose::WagePayment(_) => Paid::Wage,
        MoneyTransferPurpose::Cash(cash) => Paid::Cash(match cash {
            CashTransferPurpose::Tax => "tax",
            CashTransferPurpose::OwnershipDistribution => "profit",
            CashTransferPurpose::Rent => "rent",
            CashTransferPurpose::MutualAid => "aid",
            _ => "other",
        }),
        _ => panic!("money set aside has one party"),
    }
}

fn hours(close: ClosedFrame<'_>) -> (Hours, BTreeMap<AccountId, u128>) {
    let mut hours = Hours::default();
    let mut day = BTreeMap::new();
    let mut add = |from, to, spent, amount: u64| {
        hours
            .add(from, to, spent, u128::from(amount))
            .expect("a turn's hours fit");
    };
    for row in &close.receipts.member_labor_use {
        add(
            AccountId::Household(row.payee),
            AccountId::Site(row.site_id),
            Spent::AtWork,
            row.attended_hours,
        );
    }
    for row in &close.receipts.agency_paid {
        add(
            AccountId::Household(row.principal_id),
            AccountId::Organization(row.agency),
            Spent::AtWork,
            row.hours,
        );
    }
    let given =
        observer_material::household_contributions(close.register, close.identity.resolve_tick())
            .expect("the hours given");
    for row in &close.receipts.household_time {
        let group = AccountId::Household(row.principal_id);
        let mut free = row.contribution_available_hours;
        for gift in given {
            if gift.contribution.principal_id == row.principal_id {
                let gift = &gift.contribution;
                free = free
                    .checked_sub(gift.hours)
                    .expect("nobody gives hours they lack");
                add(group, group, Spent::Given(gift.actor_id), gift.hours);
            }
        }
        add(group, group, Spent::AtHome, row.unpaid_allocated_hours);
        add(group, group, Spent::Kept, row.protected_hours);
        add(group, group, Spent::Free, free);
        day.insert(group, u128::from(row.endowment_hours));
    }
    (hours, day)
}

fn read(close: ClosedFrame<'_>, admission: &EconomicContentAdmission) -> Turn {
    let (CircuitAccounting::Monetary(before), CircuitAccounting::Monetary(after)) = (
        &close.opening.state().accounting,
        &close.register.state().accounting,
    ) else {
        panic!("the game keeps books of money");
    };
    let founding = FoundingAccounts::of(admission).expect("the founding accounts");
    let (accounts, settled) =
        economic_flows::settle(close.receipts, &founding, close.opening, close.register)
            .expect("every payment has its two parties");
    let money = Money::gather(settled.iter().map(|payment| {
        let ordinal = usize::try_from(payment.ordinal).expect("an ordinal");
        let transfer = &close.receipts.money_transfers[ordinal];
        (
            party(&payment.payer),
            party(&payment.recipient),
            paid(transfer.purpose),
            whole(transfer.credit.delta.micro_units()),
        )
    }))
    .expect("a turn's money fits");
    let earned = Flows::gather(
        close
            .receipts
            .wage_accruals
            .iter()
            .map(|row| (row.employer, row.payee, (), whole(row.amount.micro_units()))),
    )
    .expect("a turn's wages fit");
    let (hours, day) = hours(close);
    Turn {
        money,
        hours,
        accounts: accounts
            .into_iter()
            .map(|account| (party(&account.account), account))
            .collect(),
        opened: holdings(&before.book),
        closed: holdings(&after.book),
        day,
        earned,
        foundation: michigan_economy::digest_hex(&close.identity.foundation_digest()),
        hash: michigan_economy::digest_hex(close.identity.tick_content_hash().as_bytes()),
    }
}

/// The account that a payment left or came to.
fn party(end: &MoneyEndpoint) -> AccountId {
    let kind = match end.kind {
        MoneyLocationKind::SiteCash => 1,
        MoneyLocationKind::HouseholdCash => 2,
        MoneyLocationKind::OrganizationCash => 3,
        MoneyLocationKind::PublicCash => 4,
        MoneyLocationKind::CompanyCash => 5,
        aside => panic!("money set aside is no party: {aside:?}"),
    };
    AccountId::from_wire_parts(kind, end.id).expect("an account")
}

/// The turns to read, as `first-last`.
fn turns() -> RangeInclusive<u64> {
    let text = std::env::var("BABYLON_PLAYED_TURNS").expect("BABYLON_PLAYED_TURNS=first-last");
    let (first, last) = text.split_once('-').expect("first-last");
    first.parse().expect("a turn")..=last.parse().expect("a turn")
}

impl Turn {
    fn place(&self, account: &AccountId) -> Option<String> {
        self.accounts[account].location.clone()
    }

    fn company(&self, account: &AccountId) -> String {
        self.accounts[account]
            .company
            .as_ref()
            .map_or_else(|| format!("{account:?}"), |company| format!("{company:?}"))
    }
}

/// A county's state is the first two digits of its code. Another place is its own.
fn state(mut place: String) -> String {
    if place.len() == 5 && place.bytes().all(|digit| digit.is_ascii_digit()) {
        place.truncate(2);
    }
    place
}

/// Law 4 on the graph: what an account holds at the close is what it held, with what came in and without what left.
fn money_keeps_its_books(turn: &Turn) -> usize {
    let moved = turn.money.both_ways().expect("a turn's money fits");
    let things: BTreeSet<_> = turn
        .opened
        .keys()
        .chain(turn.closed.keys())
        .chain(moved.keys())
        .collect();
    for thing in &things {
        let held = |book: &BTreeMap<AccountId, u128>| book.get(thing).copied().unwrap_or_default();
        let BothWays { into, out } = moved.get(thing).copied().unwrap_or_default();
        assert_eq!(
            held(&turn.closed) + out,
            held(&turn.opened) + into,
            "{thing:?} balances to the millionth of a dollar"
        );
    }
    assert_eq!(
        turn.opened.values().sum::<u128>(),
        turn.closed.values().sum::<u128>(),
        "no payment makes money or loses it"
    );
    things.len()
}

/// Law 4 on a screen: the balance it shows is the balance of what it stands in each spot.
fn a_screen_balances<K: Clone + Ord, W: Clone + Ord + std::fmt::Debug>(
    flows: &Flows<AccountId, K>,
    spot: impl Fn(&AccountId) -> W,
) {
    let mut stood = BTreeMap::<W, BothWays>::new();
    for (thing, both) in flows.both_ways().expect("a turn fits") {
        let there = stood.entry(spot(&thing)).or_default();
        there.into += both.into;
        there.out += both.out;
    }
    let shown = flows.along(&spot, K::clone).expect("a turn fits");
    assert_eq!(shown.both_ways().expect("a turn fits"), stood);
    assert_eq!(shown.all(), flows.all());
}

/// Every hour a household group had is in the graph once, and no group has one it didn't.
fn hours_come_to_the_day(turn: &Turn) {
    let spent = turn.hours.both_ways().expect("a turn's hours fit");
    for (group, day) in &turn.day {
        assert_eq!(
            spent.get(group).copied().unwrap_or_default().out,
            *day,
            "{group:?} spends exactly the hours it has"
        );
    }
    let all: u128 = turn.day.values().sum();
    assert_eq!(turn.hours.all(), Ok(all));
}

/// The signed change from one graph to the next.
fn change<V: Clone + Ord, K: Clone + Ord>(
    before: &Flows<V, K>,
    after: &Flows<V, K>,
) -> BTreeMap<(V, V, K), i128> {
    let mut change = BTreeMap::<_, i128>::new();
    for (flows, sign) in [(before, -1), (after, 1)] {
        for (from, to, kind, amount) in flows.arrows() {
            let amount = i128::try_from(amount).expect("a turn fits");
            *change
                .entry((from.clone(), to.clone(), kind.clone()))
                .or_default() += sign * amount;
        }
    }
    change.retain(|_, amount| *amount != 0);
    change
}

#[test]
#[ignore = "reads a saved game: BABYLON_OBSERVER_DSN, BABYLON_PLAYED_CAMPAIGN and BABYLON_PLAYED_TURNS"]
fn the_laws_hold_in_a_played_game() {
    let reader = ObserverEconomyReader::from_observer_env().expect("the full view of a saved game");
    let campaign = CampaignId::from_uuid(
        std::env::var("BABYLON_PLAYED_CAMPAIGN")
            .expect("BABYLON_PLAYED_CAMPAIGN")
            .parse()
            .expect("a campaign id"),
    );
    let mut cursor: Option<ObserverMaterialCursor> = None;
    let mut before: Option<Turn> = None;
    for tick in turns() {
        let turn = reader
            .with_committed_receipts(campaign, tick, &mut cursor, |cursor, _, source| {
                let (admission, close) = cursor.displayed_frame(
                    campaign,
                    tick,
                    source.identity.foundation_digest(),
                    *source.identity.tick_content_hash().as_bytes(),
                )?;
                Ok::<_, ObserverEconomyError>(read(close.frame(&admission), &admission))
            })
            .expect("a closed turn");
        let things = money_keeps_its_books(&turn);
        hours_come_to_the_day(&turn);
        a_screen_balances(&turn.money, |thing| turn.place(thing));
        a_screen_balances(&turn.money, |thing| turn.company(thing));
        a_screen_balances(&turn.hours, |thing| turn.place(thing));

        // Law 3: accounts to counties to states is accounts to states.
        let places = turn
            .money
            .along(|thing| turn.place(thing), |kind| *kind)
            .expect("a turn fits");
        let states = turn
            .money
            .along(|thing| turn.place(thing).map(state), |kind| *kind)
            .expect("a turn fits");
        assert_eq!(
            places.along(|place| place.clone().map(state), |kind| *kind),
            Ok(states)
        );

        // The money pages of the window show this same graph, and no other.
        let shown = reader
            .country_money_for_frame(campaign, tick, &turn.foundation, &turn.hash)
            .expect("the turn's money pages are written down");
        let shown = Flows::gather(shown.flows.iter().map(|row| {
            let [from, to] = [row.from, row.to].map(|end| end.map(|end| end.to_string()));
            (from, to, (), row.amount_micros)
        }))
        .expect("a turn fits");
        assert_eq!(places.along(Clone::clone, |_| ()), Ok(shown));

        // Law 6: what changed since the turn before, on a screen, is the screen of what changed.
        if let Some(before) = &before {
            let earlier = before
                .money
                .along(|thing| before.place(thing), |kind| *kind)
                .expect("a turn fits");
            let mut image = BTreeMap::<_, i128>::new();
            for ((from, to, kind), amount) in change(&before.money, &turn.money) {
                *image
                    .entry((turn.place(&from), turn.place(&to), kind))
                    .or_default() += amount;
            }
            image.retain(|_, amount| *amount != 0);
            assert_eq!(image, change(&earlier, &places));
        }
        let wages = turn
            .money
            .along(|thing| *thing, |kind| *kind == Paid::Wage)
            .expect("a turn fits");
        let wages: Flows<AccountId, ()> = Flows::gather(
            wages
                .arrows()
                .filter(|(_, _, wage, _)| **wage)
                .map(|(from, to, _, amount)| (*from, *to, (), amount)),
        )
        .expect("a turn fits");
        println!(
            "LAWS turn {tick}: {things} things, {} money arrows of ${}, {} hour arrows of {} hours, {} between places; wages paid = earned this turn {}, last turn {}",
            turn.money.arrows().count(),
            turn.money.all().expect("a turn fits") / 1_000_000,
            turn.hours.arrows().count(),
            turn.hours.all().expect("a turn fits"),
            places.arrows().count(),
            wages == turn.earned,
            before.as_ref().is_some_and(|before| before.earned == wages),
        );
        before = Some(turn);
    }
}
