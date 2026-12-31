//! What an hour of each company's work gets in dollars, beside an hour of the whole world's (ADR461, ADR574).
//!
//! It is value against price, one company at a time: all the new money of its workplaces over the hours in them that
//! make value. A company above the world's gets the work of others. From one below it prices take work, and spread it over
//! everybody above. It isn't profit: wages are in it too.

use std::collections::BTreeMap;

use babylon_interface::theme::ColorToken;
use babylon_material_circuit::CompanyId;
use babylon_persistence::money_journal::ShareLineKind;
use babylon_persistence::observer_reader::Everybody;
use bevy::prelude::*;

use crate::class_graph::read::ClassGraphReading;
use crate::human_numbers;

/// The figures of the turn on screen, in millionths of a dollar.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HourGets {
    /// `None` until everybody's hours are read, and where the game keeps no accounts of it.
    pub(super) world: Option<i128>,
    companies: BTreeMap<CompanyId, i128>,
}

impl HourGets {
    /// Before anything is read.
    #[cfg(test)]
    pub(super) const NONE: Self = Self {
        world: None,
        companies: BTreeMap::new(),
    };

    pub(super) fn of(everybody: &Everybody) -> Self {
        let companies = everybody.prices.iter().flat_map(|prices| &prices.companies);
        Self {
            world: everybody.an_hour_stands_for(),
            companies: companies
                .filter_map(|(company, work)| {
                    let gets = work
                        .money_micros
                        .checked_mul(1_000_000)?
                        .checked_div(i128::from(work.micro_hours))?;
                    Some((*company, gets))
                })
                .collect(),
        }
    }

    /// `None` for a line that is no company, and for one where nobody's hour makes value.
    pub(super) fn at(&self, line: ShareLineKind) -> Option<i128> {
        let ShareLineKind::Company(company) = line else {
            return None;
        };
        self.companies.get(&CompanyId::from_bytes(company)).copied()
    }

    /// What `gets` reads as in a figure or a cell.
    pub(super) fn dollars(gets: Option<i128>) -> (String, ColorToken) {
        gets.map_or_else(
            || ("not counted".to_owned(), ColorToken::InkFaint),
            |gets| (human_numbers::money(gets), ColorToken::Ink),
        )
    }
}

/// Follows the reading of everybody's hours.
pub(super) fn follow(reading: Res<ClassGraphReading>, mut gets: ResMut<HourGets>) {
    if reading.is_changed() {
        let topology = reading.topology();
        gets.set_if_neq(topology.map_or_else(HourGets::default, |topology| {
            HourGets::of(topology.everybody())
        }));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use babylon_persistence::observer_reader::{Day, Prices};
    use babylon_tick::value_price::LabourAndMoney;

    use super::super::words::{support, Order};
    use super::*;
    use crate::classes::topology::tests as hours;

    const LINEN: ShareLineKind = ShareLineKind::Company([3; 32]);

    /// The world's 300 hours at work and 100 at home got 800 dollars. The spinners' ten got 90 of them.
    #[test]
    fn an_hour_at_a_company_stands_beside_the_world_s_and_the_list_goes_by_it() {
        let work = |hours: u64, dollars: i128| LabourAndMoney {
            micro_hours: hours * 1_000_000,
            money_micros: dollars * 1_000_000,
        };
        let company = |id: u8| CompanyId::from_bytes([id; 32]);
        let prices = Prices {
            places: BTreeMap::from([("county:26163".parse().expect("a place"), work(300, 800))]),
            companies: BTreeMap::from([(company(3), work(10, 90)), (company(9), work(0, 50))]),
            ..Prices::default()
        };
        let home = Day {
            adults: 1,
            at_home: 100,
            ..Day::default()
        };
        let world = Everybody::of(
            BTreeMap::from([(hours::county("26163"), home)]),
            BTreeMap::new(),
            BTreeSet::new(),
        )
        .with_prices(Some(prices));
        let gets = HourGets::of(&world);
        assert_eq!(gets.world, Some(2_000_000));
        assert_eq!(gets.at(LINEN), Some(9_000_000));
        assert_eq!(gets.at(ShareLineKind::Company([9; 32])), None);
        assert_eq!(HourGets::dollars(gets.world).0, "$2.00");
        assert_eq!(HourGets::dollars(None).0, "not counted");
        let market = support::market();
        let first = |gets: &HourGets| Order::GetsMost.sort(&market, gets)[0].kind;
        assert_eq!(first(&gets), LINEN);
        assert_ne!(
            first(&HourGets::NONE),
            LINEN,
            "with nothing read, the dearest"
        );
    }
}
