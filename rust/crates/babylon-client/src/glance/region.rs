//! What the bar says of a region abroad: what it sent here, what it paid owners here, who holds it, and what an hour of
//! work there buys.
//!
//! Every number is one that its screen shows. Both views know who holds a region and how its people spend their hours.
//! The full view alone has read who paid whom.

use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_persistence::national_economy::World;
use babylon_persistence::runtime_session::{RegionAbroad, RegionHolder};

use super::reading::{self, Said, Sources, Stop, NOT_COUNTED, NOT_KNOWN};
use crate::circulation::WithRegion;
use crate::classes::day;
use crate::human_numbers;
use crate::market::words;

const ITS_OWN_OWNERS: &str = "held by its own owners";
const RULERS_ON_A_CUT: &str = "held by rulers on a cut";

/// The tonnes in `grams`, short enough for the bar.
fn tonnes(grams: u64) -> String {
    const MILLION: u64 = 1_000_000;
    let tonnes = grams / 1_000_000;
    if tonnes < MILLION {
        return format!("{} tonnes", human_numbers::grouped(tonnes.into()));
    }
    let tenths = (tonnes + MILLION / 20) / (MILLION / 10);
    format!("{}.{}m tonnes", tenths / 10, tenths % 10)
}

impl<'a> Sources<'a> {
    /// What a screen has of the picked region. `None` for the market, which tells of the plants there that owners here
    /// hold as it tells of a company.
    pub(super) fn of_the_region(self, region: ForeignCounterpart, stop: Stop) -> Option<Said> {
        Some(match stop {
            Stop::Market => return None,
            Stop::Map => self.sent(region),
            Stop::Production => self.works(region),
            Stop::Money => self.paid_owners_here(region),
            Stop::Classes => self.who_holds(region),
            Stop::Day => self.an_hour_there(region),
        })
    }

    /// The region as the organization's page about the world abroad has it.
    fn row(self, region: ForeignCounterpart) -> Option<&'a RegionAbroad> {
        let mut rows = self.abroad?.regions.iter();
        rows.find(|row| row.region == EconomicLocation::Foreign(region))
    }

    /// The goods that came from there, as the customs weighed them.
    fn sent(self, region: ForeignCounterpart) -> Said {
        match self.row(region).map(|row| row.shipped_grams) {
            None => Said::why(NOT_COUNTED),
            Some(0) => Said::number("sent us nothing"),
            Some(grams) => Said::number(format!("sent us {}", tonnes(grams))),
        }
    }

    /// The workplaces there, or in the organization's view the hours that people worked in them.
    fn works(self, region: ForeignCounterpart) -> Said {
        let there = EconomicLocation::Foreign(region);
        if !self.full() {
            return match self.everybody() {
                Err(why) => why,
                Ok(everybody) => everybody.abroad.get(&there).map_or_else(
                    || Said::why(NOT_COUNTED),
                    |day| {
                        let hours = u128::from(day.at_work) * 1_000_000;
                        Said::number(human_numbers::hours_at_a_glance(hours))
                    },
                ),
            };
        }
        let Some(sites) = self.sites() else {
            return self.not_counted();
        };
        let count = sites.iter().filter(|site| site.location == there).count();
        Said::number(reading::counted(count, ["workplace", "workplaces"]))
    }

    /// The profit that left the region for owners here.
    fn paid_owners_here(self, region: ForeignCounterpart) -> Said {
        if !self.full() {
            return Said::why(NOT_KNOWN);
        }
        match self.payments() {
            Err(why) => why,
            Ok(money) => Said::number(match WithRegion::of(money, region).profits_here {
                0 => "paid owners here nothing".to_owned(),
                paid => {
                    let paid = i128::try_from(paid).unwrap_or(i128::MAX);
                    format!("paid owners here {}", words::dollars(paid))
                }
            }),
        }
    }

    /// Who holds the region, and since when it's free where it is.
    fn who_holds(self, region: ForeignCounterpart) -> Said {
        if let Some(row) = self.row(region) {
            return Said::number(match (row.loss, row.standing.holder) {
                (Some(loss), RegionHolder::WorkingPeople) => {
                    format!("free since period {}", loss.since)
                }
                (Some(loss), _) => format!("shut out since period {}", loss.since),
                (None, RegionHolder::WorkingPeople) => "free".to_owned(),
                (None, RegionHolder::RulersOnACut) => RULERS_ON_A_CUT.to_owned(),
                (None, RegionHolder::OwnOwners) => ITS_OWN_OWNERS.to_owned(),
            });
        }
        let everybody = match self.everybody() {
            Ok(everybody) => everybody,
            Err(why) => return why,
        };
        let there = Some(EconomicLocation::Foreign(region));
        let worlds = everybody
            .prices
            .iter()
            .flat_map(|prices| prices.worlds(&everybody.apart));
        match worlds.into_iter().find(|(place, _)| *place == there) {
            None => Said::why(NOT_COUNTED),
            Some((_, World::BrokenAway)) => Said::number("free"),
            Some((_, World::Third)) => Said::number(RULERS_ON_A_CUT),
            Some((_, World::First | World::Rival)) => Said::number(ITS_OWN_OWNERS),
        }
    }

    /// What an hour of work there is paid, in hours of the world's work. That of a region that broke away buys nothing
    /// here.
    fn an_hour_there(self, region: ForeignCounterpart) -> Said {
        let there = EconomicLocation::Foreign(region);
        let everybody = match self.everybody() {
            Ok(everybody) => everybody,
            Err(why) => return why,
        };
        if everybody.apart.contains(&there) {
            return Said::number("its pay buys nothing here");
        }
        let day = everybody.abroad.get(&there);
        day.and_then(|day| {
            let back = everybody.buys_back(Some(there), day)?;
            day::an_hour_buys(day.worked(), back)
        })
        .map_or_else(
            || Said::why(NOT_COUNTED),
            |buys| Said::number(format!("an hour buys {buys}")),
        )
    }
}

#[cfg(test)]
#[path = "region_tests.rs"]
mod tests;
