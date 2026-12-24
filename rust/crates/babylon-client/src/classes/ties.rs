//! What ties one place to every other, as numbers (ADR522).
//!
//! A gate is one other place with the money and the goods that went between the two in a period.
//! Every amount is the committed period's: money from the settled payments, goods from the
//! freight sent out. This module sums them and orders the gates, and it draws and names nothing.

use std::collections::BTreeMap;

use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::money_journal::FlowRow;
use babylon_persistence::observer_reader::{ClassRelation, CountyBooks};
use babylon_persistence::production_observation::ProductionSnapshot;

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

/// Another place, and what goes between it and this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gate {
    /// Where the gate leads. `None` stands for the accounts that stand in no one place: companies
    /// with workplaces in many.
    pub(crate) end: Option<EconomicLocation>,
    /// In millionths of a dollar.
    pub(crate) money: BothWays,
    /// In grams.
    pub(crate) goods: BothWays,
}

/// One place's web in one period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Ties {
    /// The county that names the place.
    pub(crate) place: CountyGeoid,
    /// Which counties keep one set of books, here and behind each gate.
    pub(crate) books: CountyBooks,
    /// The people of each class there, in declaration order.
    pub(crate) people: Vec<(ClassRelation, u64)>,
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

/// What people and workplaces of `home` paid one another, and what went between them and each other place, from
/// the ranked rows of the payments. `None` for a row that isn't a location or an amount that isn't a whole number.
///
/// A row tells its amounts from the other place's side, so what it took in went out of here.
pub(crate) fn money(
    rows: &[FlowRow],
    home: EconomicLocation,
) -> Option<(u128, BTreeMap<Option<EconomicLocation>, BothWays>)> {
    let mut inside = 0_u128;
    let mut crossed = BTreeMap::new();
    for row in rows {
        let end = match row.key.as_deref() {
            Some(key) => Some(key.parse::<EconomicLocation>().ok()?),
            None => None,
        };
        let amounts = &row.current;
        inside = inside.checked_add(amounts.internal_micros.parse().ok()?)?;
        let both = BothWays {
            out: amounts.inflow_micros.parse().ok()?,
            into: amounts.outflow_micros.parse().ok()?,
        };
        if end != Some(home) && both.both() != 0 {
            crossed.insert(end, both);
        }
    }
    Some((inside, crossed))
}

/// The gates of both kinds of tie, the most money first, then the most goods, then by place.
pub(crate) fn gates(
    money: &BTreeMap<Option<EconomicLocation>, BothWays>,
    goods: &BTreeMap<EconomicLocation, BothWays>,
) -> Vec<Gate> {
    let mut gates: BTreeMap<Option<EconomicLocation>, Gate> = BTreeMap::new();
    let empty = |end| Gate {
        end,
        money: BothWays::default(),
        goods: BothWays::default(),
    };
    for (&end, &amount) in money {
        gates.entry(end).or_insert_with(|| empty(end)).money = amount;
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
