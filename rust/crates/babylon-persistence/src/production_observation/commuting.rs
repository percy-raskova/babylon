//! Who comes into a county to work, who goes out of it, and where the pay goes (ADR550): one reading of a production
//! snapshot. Shown only; no rule reads it.

use super::{ProductionLaborCompensation, ProductionSnapshot, ProductionStaffingMemberAccount};
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use std::collections::{BTreeMap, BTreeSet};

/// People at work for a wage, the hours they work a period, and what those hours pay.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Commuters {
    pub persons: u64,
    pub hours: u64,
    pub pay_micros: i128,
}

impl Commuters {
    fn add(&mut self, member: &ProductionStaffingMemberAccount) {
        self.persons = self.persons.saturating_add(member.employed);
        self.hours = self.hours.saturating_add(member.next_opening_hours);
        if let Some(ProductionLaborCompensation::Wage { hourly_micro_units }) = member.compensation
        {
            let pay = hourly_micro_units.saturating_mul(i128::from(member.next_opening_hours));
            self.pay_micros = self.pay_micros.saturating_add(pay);
        }
    }

    /// What one of them earns a period, rounded down; `None` of nobody.
    #[must_use]
    pub fn pay_a_person(&self) -> Option<i128> {
        self.pay_micros.checked_div(i128::from(self.persons))
    }
}

/// The commuting of one county that keeps books of its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CountyCommuting {
    /// Those who live and work here.
    pub stay: Commuters,
    /// Those who live elsewhere and work here.
    pub come_in: Commuters,
    /// Those who live here and work elsewhere.
    pub go_out: Commuters,
    /// Where those who come in live, most people first.
    pub from: Vec<(CountyGeoid, u64)>,
    /// Where those who go out work, most people first.
    pub to: Vec<(CountyGeoid, u64)>,
}

/// The county's commuting at the snapshot's period. `None` where no workplace and nobody at work is counted in the
/// county: its people and workplaces are then in the books of the county that its region is named for.
#[must_use]
pub fn county_commuting(
    snapshot: &ProductionSnapshot,
    county: CountyGeoid,
) -> Option<CountyCommuting> {
    let at = |location: EconomicLocation| match location {
        EconomicLocation::County(county) => Some(county.geoid()),
        _ => None,
    };
    let sites: BTreeMap<&str, CountyGeoid> = snapshot
        .sites
        .iter()
        .filter_map(|site| Some((site.id.as_str(), at(site.location)?)))
        .collect();
    let mut found = CountyCommuting::default();
    let mut from = BTreeMap::<CountyGeoid, u64>::new();
    let mut to = BTreeMap::<CountyGeoid, u64>::new();
    let mut here: BTreeSet<&str> = BTreeSet::new();
    for pool in &snapshot.staffing_accounts {
        let Some(&work) = sites.get(pool.site_id.as_str()) else {
            continue;
        };
        if work == county {
            here.insert(&pool.site_id);
        }
        for member in &pool.members {
            let Some(home) = at(member.residence) else {
                continue;
            };
            match (home == county, work == county) {
                (true, true) => found.stay.add(member),
                (false, true) if member.employed > 0 => {
                    found.come_in.add(member);
                    *from.entry(home).or_default() += member.employed;
                }
                (true, false) if member.employed > 0 => {
                    found.go_out.add(member);
                    *to.entry(work).or_default() += member.employed;
                }
                _ => {}
            }
        }
    }
    let most_first = |rows: BTreeMap<CountyGeoid, u64>| {
        let mut rows: Vec<_> = rows.into_iter().collect();
        rows.sort_by_key(|(county, persons)| (std::cmp::Reverse(*persons), *county));
        rows
    };
    found.from = most_first(from);
    found.to = most_first(to);
    (!here.is_empty() || found.go_out.persons > 0).then_some(found)
}

#[cfg(test)]
#[path = "commuting_tests.rs"]
mod tests;
