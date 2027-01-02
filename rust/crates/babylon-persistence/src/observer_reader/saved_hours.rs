//! The hours of a period as the saved view keeps them (ADR399, ADR573): everybody's day, place by place, and a page for
//! each county. The topology of a county opens those two, and not the books of the whole world.

use super::hours::{Day, Everybody, GroupDay, PlaceDay, Shift, Workplace};
use super::prices::Prices;
use super::saved_readings::wire;
use crate::michigan_economy;
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::production_projection::value_against_price::ProductionValueAgainstPrice;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{CompanyId, FinalDemandPrincipalId, SiteId};
use babylon_tick::value_price::LabourAndMoney;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The day of every place on Earth where people live.
#[derive(Serialize, Deserialize)]
pub(super) struct Places(Vec<(EconomicLocation, Day)>);

impl Places {
    /// `None` for a county that no place can have been saved for.
    pub(super) fn of(everybody: &Everybody) -> Option<Self> {
        let counties = everybody.counties.iter().map(|(county, day)| {
            let place = EconomicLocation::domestic_county(*county).ok()?;
            Some((place, *day))
        });
        let abroad = everybody.abroad.iter().map(|(place, day)| (*place, *day));
        counties
            .chain(abroad.map(Some))
            .collect::<Option<_>>()
            .map(Self)
    }

    /// Everybody's day again. The kept graph of the period says which regions broke away, so none does here.
    pub(super) fn everybody(self) -> Everybody {
        let (mut counties, mut abroad) = (BTreeMap::new(), BTreeMap::new());
        for (place, day) in self.0 {
            match place {
                EconomicLocation::County(county) => {
                    counties.insert(county.geoid(), day);
                }
                place => {
                    abroad.insert(place, day);
                }
            }
        }
        Everybody::of(counties, abroad, BTreeSet::new())
    }
}

/// What the workplaces gave and got, by place, by company and one by one: the hours that make value and the new money.
#[derive(Serialize, Deserialize)]
pub(super) struct Work {
    places: Vec<(EconomicLocation, u64, i128)>,
    companies: Vec<(String, u64, i128)>,
    sites: Vec<(String, u64, i128)>,
    countries: ProductionValueAgainstPrice,
}

impl From<&Prices> for Work {
    fn from(prices: &Prices) -> Self {
        fn rows<'a, K: 'a, N>(
            sums: &'a BTreeMap<K, LabourAndMoney>,
            name: impl Fn(&K) -> N + 'a,
        ) -> impl Iterator<Item = (N, u64, i128)> + 'a {
            sums.iter()
                .map(move |(key, work)| (name(key), work.micro_hours, work.money_micros))
        }
        Self {
            places: rows(&prices.places, |place| *place).collect(),
            companies: rows(&prices.companies, |company| {
                michigan_economy::digest_hex(&company.as_bytes())
            })
            .collect(),
            sites: rows(&prices.sites, |site| {
                michigan_economy::digest_hex(&site.as_bytes())
            })
            .collect(),
            countries: prices.countries.clone(),
        }
    }
}

impl Work {
    /// The sums again. `None` for a name that is no identity.
    pub(super) fn prices(self) -> Option<Prices> {
        fn sums<K: Ord, N>(
            rows: Vec<(N, u64, i128)>,
            key: impl Fn(N) -> Option<K>,
        ) -> Option<BTreeMap<K, LabourAndMoney>> {
            let rows = rows.into_iter().map(|(name, micro_hours, money_micros)| {
                let work = LabourAndMoney {
                    micro_hours,
                    money_micros,
                };
                Some((key(name)?, work))
            });
            rows.collect()
        }
        Some(Prices {
            places: sums(self.places, Some)?,
            companies: sums(self.companies, |id| {
                Some(CompanyId::from_bytes(wire::digest(&id)?))
            })?,
            sites: sums(self.sites, |id| {
                Some(SiteId::from_bytes(wire::digest(&id)?))
            })?,
            countries: self.countries,
        })
    }
}

/// The page of one county. A shift names its group and its workplace by their places on the page.
#[derive(Serialize, Deserialize)]
pub(super) struct Page {
    groups: Vec<(String, String, Option<HouseholdBudgetKey>, Day)>,
    workplaces: Vec<(String, String, EconomicLocation)>,
    shifts: Vec<(usize, usize, u64)>,
    struck: Vec<(usize, usize, u64)>,
}

impl Page {
    /// `None` where a shift is of a group or a workplace that isn't on the page.
    pub(super) fn of(day: &PlaceDay) -> Option<Self> {
        let homes: BTreeMap<_, _> = (0..)
            .zip(&day.groups)
            .map(|(at, group)| (group.principal, at))
            .collect();
        let sites: BTreeMap<_, _> = (0..)
            .zip(&day.workplaces)
            .map(|(at, place)| (place.site, at))
            .collect();
        let rows = |shifts: &[Shift]| -> Option<Vec<_>> {
            let rows = shifts.iter().map(|shift| {
                Some((
                    *homes.get(&shift.home)?,
                    *sites.get(&shift.site)?,
                    shift.hours,
                ))
            });
            rows.collect()
        };
        Some(Self {
            groups: day
                .groups
                .iter()
                .map(|group| {
                    let id = michigan_economy::digest_hex(&group.principal.as_bytes());
                    (id, group.name.clone(), group.budget, group.day)
                })
                .collect(),
            workplaces: day
                .workplaces
                .iter()
                .map(|place| {
                    let id = michigan_economy::digest_hex(&place.site.as_bytes());
                    (id, place.label.clone(), place.location)
                })
                .collect(),
            shifts: rows(&day.shifts)?,
            struck: rows(&day.struck)?,
        })
    }

    /// The county's day again, without everybody's beside it. `None` where the page contradicts itself.
    pub(super) fn day(self) -> Option<PlaceDay> {
        let groups = self.groups.into_iter().map(|(id, name, budget, day)| {
            let principal = FinalDemandPrincipalId::from_bytes(wire::digest(&id)?);
            Some(GroupDay {
                principal,
                name,
                budget,
                day,
            })
        });
        let groups = groups.collect::<Option<Vec<_>>>()?;
        let workplaces = self.workplaces.into_iter().map(|(id, label, location)| {
            let site = SiteId::from_bytes(wire::digest(&id)?);
            Some(Workplace {
                site,
                label,
                location,
            })
        });
        let workplaces = workplaces.collect::<Option<Vec<_>>>()?;
        let shifts = |rows: Vec<(usize, usize, u64)>| -> Option<Vec<_>> {
            let shifts = rows.into_iter().map(|(home, site, hours)| {
                let (home, site) = (groups.get(home)?.principal, workplaces.get(site)?.site);
                Some(Shift { home, site, hours })
            });
            shifts.collect()
        };
        Some(PlaceDay {
            shifts: shifts(self.shifts)?,
            struck: shifts(self.struck)?,
            here: Everybody::sum(groups.iter().map(|group| &group.day)).ok()?,
            groups,
            workplaces,
            everybody: Everybody::default(),
        })
    }
}
