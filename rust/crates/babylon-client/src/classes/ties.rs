//! What ties one place to every other, as numbers (ADR522).
//!
//! A gate is one other place with the money and the goods that went between the two in a period.
//! Every amount is the committed period's: money from the settled payments, goods from the
//! freight sent out. This module sums them and orders the gates, and it draws and names nothing.

use std::collections::BTreeMap;

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::money_journal::{
    MoneyPurpose, MoneyReferenceKind, PaymentSide, PlacePayment,
};
use babylon_persistence::observer_reader::{ClassRelation, CountyBooks};
use babylon_persistence::production_observation::ProductionSnapshot;

/// The money that crossed the border of a place, by its other end and by what it was for.
pub(crate) type Crossed = BTreeMap<Option<EconomicLocation>, BTreeMap<Use, BothWays>>;

/// The gates the plate draws; the others are a list.
pub(crate) const DRAWN: usize = 10;

/// What went each way between two places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct BothWays {
    /// Out of the place the web is of.
    pub(crate) out: u128,
    /// Into it.
    pub(crate) into: u128,
}

impl BothWays {
    pub(crate) const fn both(self) -> u128 {
        self.out.saturating_add(self.into)
    }

    fn add(&mut self, other: Self) {
        self.out = self.out.saturating_add(other.out);
        self.into = self.into.saturating_add(other.into);
    }
}

/// What money that crosses a border is for.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Use {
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
    /// Bills between businesses, and public debt.
    Debts,
    Aid,
    Other,
}

impl Use {
    fn of(payment: &PlacePayment) -> Self {
        match (payment.purpose, payment.reference) {
            (MoneyPurpose::DeliverySettlement, Some(MoneyReferenceKind::Service)) => {
                Self::Services(payment.trade.clone())
            }
            (MoneyPurpose::DeliverySettlement, _) => Self::Goods,
            (MoneyPurpose::Tax, _) => Self::Taxes,
            (MoneyPurpose::PublicTransfer, _) => Self::PublicMoney,
            (MoneyPurpose::OwnershipDistribution, _) => Self::Profits,
            (MoneyPurpose::WagePayment, _) => Self::Wages,
            (MoneyPurpose::Rent | MoneyPurpose::RentTake, _) => Self::Rent,
            (MoneyPurpose::MortgagePayment, _) => Self::Mortgages,
            (
                MoneyPurpose::TradeCredit
                | MoneyPurpose::TradeCreditPayment
                | MoneyPurpose::PublicDebtSale
                | MoneyPurpose::PublicDebtInterest
                | MoneyPurpose::PublicDebtRepayment,
                _,
            ) => Self::Debts,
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
            Self::Debts => "debts",
            Self::Aid => "aid",
            Self::Other => "other payments",
        }
    }
}

/// Another place, and what goes between it and this one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Gate {
    /// Where the gate leads. `None` stands for the accounts that stand in no one place: companies
    /// with workplaces in many.
    pub(crate) end: Option<EconomicLocation>,
    /// In millionths of a dollar.
    pub(crate) money: BothWays,
    /// The same money by what it is for, the most first.
    pub(crate) uses: Vec<(Use, BothWays)>,
    /// In grams.
    pub(crate) goods: BothWays,
}

impl Gate {
    /// What most of the money of one side, `of`, is for, and whether nearly all of it is. `None` where no one
    /// use takes more than half.
    pub(crate) fn mostly(&self, of: fn(BothWays) -> u128) -> Option<(&'static str, bool)> {
        let mut named = BTreeMap::<&'static str, u128>::new();
        for (what, amount) in &self.uses {
            let sum = named.entry(what.name()).or_default();
            *sum = sum.saturating_add(of(*amount));
        }
        let all = of(self.money);
        let (name, most) = named.into_iter().max_by_key(|(_, amount)| *amount)?;
        (most > all / 2).then_some((name, all - most <= all / 20))
    }
}

/// Who lives in a place, as far as it is read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum People {
    /// The read of them takes longer than the read of the money.
    Awaited,
    /// The people of each class, in declaration order.
    Here(Vec<(ClassRelation, u64)>),
    /// They were not read, and why.
    Unread(String),
}

impl People {
    pub(crate) fn classes(&self) -> &[(ClassRelation, u64)] {
        match self {
            Self::Here(classes) => classes,
            _ => &[],
        }
    }
}

/// One place's web in one period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ties {
    /// The county that names the place.
    pub(crate) place: CountyGeoid,
    /// Which counties keep one set of books, here and behind each gate.
    pub(crate) books: CountyBooks,
    pub(crate) people: People,
    /// What people and workplaces there paid one another, in millionths of a dollar.
    pub(crate) inside: u128,
    /// The most money first, then the most goods.
    pub(crate) gates: Vec<Gate>,
}

/// The goods sent off in `period` between `home` and each other place, in grams. Aid and
/// sales to households inside one place cross no border and are in no gate.
pub(crate) fn goods(
    production: &ProductionSnapshot,
    period: u64,
    home: EconomicLocation,
) -> BTreeMap<EconomicLocation, BothWays> {
    let sites: BTreeMap<&str, EconomicLocation> = production
        .sites
        .iter()
        .map(|site| (site.id.as_str(), site.location))
        .collect();
    let mut crossed = BTreeMap::<EconomicLocation, BothWays>::new();
    // Freight is a period or more on its way, so all that left in a period is still out at its close.
    for lot in production
        .freight
        .iter()
        .filter(|lot| lot.dispatch_period == period)
    {
        let (Some(&from), Some(&to)) = (
            sites.get(lot.source_site_id.as_str()),
            sites.get(lot.destination_site_id.as_str()),
        ) else {
            continue;
        };
        let moved = u128::from(lot.mass_grams);
        let (other, ways) = match (from == home, to == home) {
            (true, false) => (
                to,
                BothWays {
                    out: moved,
                    into: 0,
                },
            ),
            (false, true) => (
                from,
                BothWays {
                    out: 0,
                    into: moved,
                },
            ),
            _ => continue,
        };
        crossed.entry(other).or_default().add(ways);
    }
    crossed
}

/// What people and workplaces of a place paid one another, and what went between them and each other end, by what it
/// was for.
pub(crate) fn money(payments: &[PlacePayment]) -> (u128, Crossed) {
    let mut inside = 0_u128;
    let mut crossed = Crossed::new();
    for payment in payments {
        let amount = payment.amount_micros;
        let ways = match payment.side {
            PaymentSide::Inside => {
                inside = inside.saturating_add(amount);
                continue;
            }
            PaymentSide::Out => BothWays {
                out: amount,
                into: 0,
            },
            PaymentSide::In => BothWays {
                out: 0,
                into: amount,
            },
        };
        crossed
            .entry(payment.end)
            .or_default()
            .entry(Use::of(payment))
            .or_default()
            .add(ways);
    }
    (inside, crossed)
}

/// The gates of both kinds of tie, the most money first, then the most goods, then by place.
pub(crate) fn gates(money: Crossed, goods: &BTreeMap<EconomicLocation, BothWays>) -> Vec<Gate> {
    let mut gates: BTreeMap<Option<EconomicLocation>, Gate> = BTreeMap::new();
    let empty = |end| Gate {
        end,
        money: BothWays::default(),
        uses: Vec::new(),
        goods: BothWays::default(),
    };
    for (end, uses) in money {
        let gate = gates.entry(end).or_insert_with(|| empty(end));
        for amount in uses.values() {
            gate.money.add(*amount);
        }
        gate.uses = uses.into_iter().collect();
        gate.uses
            .sort_by_key(|(_, amount)| std::cmp::Reverse(amount.both()));
    }
    for (&end, &amount) in goods {
        let end = Some(end);
        gates.entry(end).or_insert_with(|| empty(end)).goods = amount;
    }
    let mut ordered: Vec<Gate> = gates.into_values().collect();
    ordered.sort_by_key(|gate| {
        (
            std::cmp::Reverse((gate.money.both(), gate.goods.both())),
            gate.end,
        )
    });
    ordered
}

impl Ties {
    /// Every county whose homes, workplaces and money the place's books hold, in code order.
    pub(crate) fn counties(&self) -> &[CountyGeoid] {
        self.books.counties(self.place)
    }

    /// The counties behind a gate that leads to a place of the country; none for one that leads abroad.
    pub(crate) fn behind(&self, gate: &Gate) -> &[CountyGeoid] {
        match gate.end {
            Some(EconomicLocation::County(county)) => self.books.counties(county.geoid()),
            _ => &[],
        }
    }

    /// The gates the plate draws.
    pub(crate) fn drawn(&self) -> &[Gate] {
        &self.gates[..self.gates.len().min(DRAWN)]
    }

    /// The gates it lists.
    pub(crate) fn listed(&self) -> &[Gate] {
        &self.gates[self.drawn().len()..]
    }

    /// All the money that crosses the border, both ways.
    pub(crate) fn crossing(&self) -> u128 {
        self.gates
            .iter()
            .fold(0, |sum, gate| sum.saturating_add(gate.money.both()))
    }

    /// The money of the drawn gates, in a hundredth of all that crosses; `None` where nothing does.
    pub(crate) fn drawn_part(&self) -> Option<u128> {
        let drawn = self
            .drawn()
            .iter()
            .fold(0_u128, |sum, gate| sum.saturating_add(gate.money.both()));
        drawn.saturating_mul(100).checked_div(self.crossing())
    }
}

#[cfg(test)]
#[path = "ties_tests.rs"]
mod tests;
