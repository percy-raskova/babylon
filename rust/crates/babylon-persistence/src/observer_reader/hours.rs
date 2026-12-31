//! How people spent the hours of one closed period: every household group's day, and who gave their
//! hours to what (ADR573).
//!
//! An hour has one owner and goes to one thing. So a group's day adds up to the hours it had, and a
//! county's day is the sum of its groups' days, down to the hour. The hours a person sleeps or that the
//! game doesn't count are in no sum here; [`PlaceDay::uncounted`] says how many those are.
use super::prices::Prices;
use super::{ObserverEconomyError, ObserverMaterialCursor};
use crate::economic_catalog::{CapturedEconomicCatalog, EconomicOpening};
use crate::identity::CampaignId;
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::observer_material::{self, ClosedFrame};
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{AccountId, FinalDemandPrincipalId, SiteId};
use babylon_tick::value_price::Melt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// The hours in a period of four weeks, for one person.
const HOURS_IN_A_PERIOD: u64 = 28 * 24;

/// Where the hours of some people went. The six add up to the hours they had.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Day {
    /// The people whose hours the game counts: everyone of 16 and over.
    pub adults: u64,
    pub had: u64,
    /// Sold to a workplace, or worked in a business of one's own.
    pub at_work: u64,
    /// Unpaid work at home.
    pub at_home: u64,
    /// Set aside for the people one looks after.
    pub kept: u64,
    /// Given to an organization.
    pub given: u64,
    pub free: u64,
    /// Of the hours at work, those that an agency paid away from any workplace, as a police shift is.
    pub on_duty: u64,
    /// What the workplaces paid for the others, in millionths of the currency unit.
    pub wages: u64,
}

impl Day {
    fn add(&mut self, other: &Self) -> Result<(), ObserverEconomyError> {
        for (sum, part) in [
            (&mut self.adults, other.adults),
            (&mut self.had, other.had),
            (&mut self.at_work, other.at_work),
            (&mut self.at_home, other.at_home),
            (&mut self.kept, other.kept),
            (&mut self.given, other.given),
            (&mut self.free, other.free),
            (&mut self.on_duty, other.on_duty),
            (&mut self.wages, other.wages),
        ] {
            *sum = sum.checked_add(part).ok_or(REFUSED)?;
        }
        Ok(())
    }

    /// The hours of a person's period that the game doesn't count, with sleep among them.
    #[must_use]
    pub fn uncounted(&self) -> u64 {
        (self.adults * HOURS_IN_A_PERIOD).saturating_sub(self.had)
    }

    /// The hours given to the world's work, at a workplace or at home. A shift that no workplace paid is not among them.
    #[must_use]
    pub fn worked(&self) -> u64 {
        (self.at_work - self.on_duty).saturating_add(self.at_home)
    }
}

/// What the world pays for an hour given to its work, on the average: all the wages of a period, and all the hours given
/// for them at a workplace and at home, but those of the regions that broke away (ADR425). It is kept as its two parts
/// and never as a rounded rate, so over the whole world the hours that pay buys back are the hours given.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorldPay {
    wages: u128,
    hours: u128,
}

impl WorldPay {
    /// The average over these people. Without wages or hours there is none.
    fn over<'a>(days: impl Iterator<Item = &'a Day>) -> Option<Self> {
        let mut pay = Self { wages: 0, hours: 0 };
        for day in days {
            pay.wages += u128::from(day.wages);
            pay.hours += u128::from(day.worked());
        }
        (pay.wages > 0 && pay.hours > 0).then_some(pay)
    }

    /// The hours of the world's work that the wages of `day` buy back, rounded down.
    #[must_use]
    pub fn buys_back(self, day: &Day) -> u64 {
        // A period's wages are under 2^64 millionths and its hours under 2^64, so the product fits.
        u64::try_from(u128::from(day.wages) * self.hours / self.wages).unwrap_or(u64::MAX)
    }
}

/// How everybody on Earth spent a period, place by place.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Everybody {
    /// Each county's day.
    pub counties: BTreeMap<CountyGeoid, Day>,
    /// Every other place's day: the countries and regions abroad, and the dependencies.
    pub abroad: BTreeMap<EconomicLocation, Day>,
    /// The regions that broke away. Their hours are out of the world's average pay, and it buys them nothing.
    pub apart: BTreeSet<EconomicLocation>,
    pub pay: Option<WorldPay>,
    /// What the hours got in money. `None` where the game keeps no accounts of it.
    pub prices: Option<Prices>,
    /// The money that an hour of the world's work stands for, those at home and in every region among them.
    pub melt: Option<Melt>,
}

impl Everybody {
    /// The sum of some days. A day is a count of people and their hours, so days of different people add up.
    /// # Errors
    /// Refuses a sum that leaves its range.
    pub fn sum<'a>(days: impl IntoIterator<Item = &'a Day>) -> Result<Day, ObserverEconomyError> {
        let mut sum = Day::default();
        for day in days {
            sum.add(day)?;
        }
        Ok(sum)
    }

    /// What the pay of the people of `place` buys back. `None` without an average, and for a region that broke away.
    #[must_use]
    pub fn buys_back(&self, place: Option<EconomicLocation>, day: &Day) -> Option<u64> {
        let apart = place.is_some_and(|place| self.apart.contains(&place));
        self.pay.filter(|_| !apart).map(|pay| pay.buys_back(day))
    }

    /// These places' days, with the average pay of all of them but those `apart`.
    #[must_use]
    pub fn of(
        counties: BTreeMap<CountyGeoid, Day>,
        abroad: BTreeMap<EconomicLocation, Day>,
        apart: BTreeSet<EconomicLocation>,
    ) -> Self {
        let near = abroad.iter().filter(|(at, _)| !apart.contains(at));
        let pay = WorldPay::over(counties.values().chain(near.map(|(_, day)| day)));
        Self {
            counties,
            abroad,
            apart,
            pay,
            prices: None,
            melt: None,
        }
    }

    /// The same days with what their hours got in money.
    #[must_use]
    pub fn with_prices(mut self, prices: Option<Prices>) -> Self {
        let days = self.counties.values().chain(self.abroad.values());
        self.melt = prices.as_ref().and_then(|prices| prices.melt(days));
        self.prices = prices;
        self
    }

    /// The same turn, where the regions `apart` broke away.
    #[must_use]
    pub(super) fn where_these_left(self, apart: BTreeSet<EconomicLocation>) -> Self {
        Self::of(self.counties, self.abroad, apart).with_prices(self.prices)
    }
}

const REFUSED: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

/// One household group's day.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupDay {
    pub principal: FinalDemandPrincipalId,
    /// The local name of the group's graph node, as the class reading has it.
    pub name: String,
    /// The kind of household that the game began with it as; `None` where the game's opening names none.
    pub budget: Option<HouseholdBudgetKey>,
    pub day: Day,
}

/// The hours one group gave to one workplace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shift {
    pub home: FinalDemandPrincipalId,
    pub site: SiteId,
    pub hours: u64,
}

/// A workplace that people of the place gave hours to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Workplace {
    pub site: SiteId,
    pub label: String,
    pub location: EconomicLocation,
}

/// How the people of one county spent a period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlaceDay {
    pub groups: Vec<GroupDay>,
    pub shifts: Vec<Shift>,
    /// The hours that each group's people held back from a workplace by striking.
    pub struck: Vec<Shift>,
    /// Every workplace of the two above, in the order the campaign opened with them.
    pub workplaces: Vec<Workplace>,
    /// Everybody in the county.
    pub here: Day,
    pub everybody: Everybody,
}

/// The hours of each group at each workplace, by the county of the group's home, then by group and workplace.
fn shifts_of(
    homes: &BTreeMap<FinalDemandPrincipalId, CountyGeoid>,
    rows: impl Iterator<Item = (FinalDemandPrincipalId, SiteId, u64)>,
) -> Result<BTreeMap<CountyGeoid, Vec<Shift>>, ObserverEconomyError> {
    let mut sums = BTreeMap::<(FinalDemandPrincipalId, SiteId), u64>::new();
    for (home, site, hours) in rows.filter(|(_, _, hours)| *hours > 0) {
        if homes.contains_key(&home) {
            let sum = sums.entry((home, site)).or_default();
            *sum = sum.checked_add(hours).ok_or(REFUSED)?;
        }
    }
    let mut shifts = BTreeMap::<_, Vec<_>>::new();
    for ((home, site), hours) in sums {
        let shift = Shift { home, site, hours };
        shifts.entry(homes[&home]).or_default().push(shift);
    }
    Ok(shifts)
}

/// The sum of each group's rows.
fn by_group(
    rows: impl Iterator<Item = (FinalDemandPrincipalId, u64)>,
) -> Result<BTreeMap<FinalDemandPrincipalId, u64>, ObserverEconomyError> {
    let mut sums = BTreeMap::<_, u64>::new();
    for (group, amount) in rows {
        let sum = sums.entry(group).or_default();
        *sum = sum.checked_add(amount).ok_or(REFUSED)?;
    }
    Ok(sums)
}

/// Every group's day in the closed period, by its principal.
fn days_of(
    opening: &EconomicOpening,
    close: &ClosedFrame<'_>,
    tick: u64,
) -> Result<BTreeMap<FinalDemandPrincipalId, Day>, ObserverEconomyError> {
    let given = by_group(
        observer_material::household_contributions(close.register, tick)?
            .iter()
            .map(|gift| (gift.contribution.principal_id, gift.contribution.hours)),
    )?;
    let on_duty = by_group(
        close
            .receipts
            .agency_paid
            .iter()
            .map(|row| (row.principal_id, row.hours)),
    )?;
    let wages = by_group(close.receipts.wage_accruals.iter().filter_map(|row| {
        let (AccountId::Site(_), AccountId::Household(payee)) = (row.employer, row.payee) else {
            return None;
        };
        // No wage is under zero, so a negative one comes out as a sum that no group can have.
        let amount = u64::try_from(row.amount.micro_units()).unwrap_or(u64::MAX);
        Some((payee, amount))
    }))?;
    let of = |sums: &BTreeMap<_, u64>, group| sums.get(group).copied().unwrap_or_default();
    let a_person: BTreeMap<_, _> = opening
        .policies
        .household_time_policy
        .iter()
        .map(|policy| (policy.principal_id, policy.hours_per_eligible_person))
        .collect();
    close
        .receipts
        .household_time
        .iter()
        .map(|row| {
            let given = of(&given, &row.principal_id);
            let day = Day {
                adults: a_person
                    .get(&row.principal_id)
                    .and_then(|hours| row.endowment_hours.checked_div(*hours))
                    .ok_or(REFUSED)?,
                had: row.endowment_hours,
                at_work: row.attended_hours,
                at_home: row.unpaid_allocated_hours,
                kept: row.protected_hours,
                given,
                free: row
                    .contribution_available_hours
                    .checked_sub(given)
                    .ok_or(REFUSED)?,
                on_duty: of(&on_duty, &row.principal_id),
                wages: of(&wages, &row.principal_id),
            };
            // `Day::worked` takes the one from the other.
            if day.on_duty > day.at_work {
                return Err(REFUSED);
            }
            Ok((row.principal_id, day))
        })
        .collect()
}

/// Refuses hours of work that are neither at a workplace nor on duty.
fn every_hour_is_somewhere(
    groups: &[GroupDay],
    shifts: &[Shift],
) -> Result<(), ObserverEconomyError> {
    let mut worked: BTreeMap<_, _> = groups
        .iter()
        .map(|group| (group.principal, group.day.on_duty))
        .collect();
    for shift in shifts {
        let sum = worked.get_mut(&shift.home).ok_or(REFUSED)?;
        *sum = sum.checked_add(shift.hours).ok_or(REFUSED)?;
    }
    let adds_up = groups
        .iter()
        .all(|group| worked.get(&group.principal) == Some(&group.day.at_work));
    adds_up.then_some(()).ok_or(REFUSED)
}

/// The hours of one close: everybody's, and each county's own.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Hours {
    pub(super) everybody: Everybody,
    /// The counties asked for whose hours add up. Their own `everybody` is empty.
    pub(super) counties: BTreeMap<CountyGeoid, PlaceDay>,
}

impl Hours {
    /// The day of one of the counties asked for, with everybody's beside it. A county where nobody lives has an empty one.
    pub(super) fn of(mut self, county: CountyGeoid) -> Result<PlaceDay, ObserverEconomyError> {
        let lived_in = self.everybody.counties.contains_key(&county);
        let mut day = match self.counties.remove(&county) {
            Some(day) => day,
            None if lived_in => return Err(REFUSED),
            None => PlaceDay::default(),
        };
        day.everybody = self.everybody;
        Ok(day)
    }
}

/// Reads the hours of a close once, for each county that is `wanted`.
pub(super) fn hours_of(
    capture: &CapturedEconomicCatalog,
    close: &ClosedFrame<'_>,
    tick: u64,
    wanted: impl Fn(CountyGeoid) -> bool,
) -> Result<Hours, ObserverEconomyError> {
    let opening = capture.opening();
    let days = days_of(opening, close, tick)?;
    let (mut everywhere, mut abroad) = (BTreeMap::new(), BTreeMap::new());
    let mut homes = BTreeMap::new();
    let mut counties = BTreeMap::<CountyGeoid, PlaceDay>::new();
    for home in &opening.households {
        let Some(day) = days.get(&home.principal_id) else {
            continue;
        };
        let EconomicLocation::County(at) = home.location else {
            let place = abroad.entry(home.location).or_insert_with(Day::default);
            place.add(day)?;
            continue;
        };
        let at = at.geoid();
        everywhere.entry(at).or_insert_with(Day::default).add(day)?;
        if !wanted(at) {
            continue;
        }
        let StableElementKey::Node { local_name, .. } = &home.subject else {
            return Err(REFUSED);
        };
        homes.insert(home.principal_id, at);
        let county = counties.entry(at).or_default();
        county.here.add(day)?;
        county.groups.push(GroupDay {
            principal: home.principal_id,
            name: local_name.clone(),
            budget: capture.national_household_budget(home.principal_id),
            day: *day,
        });
    }
    let worked = close.receipts.member_labor_use.iter();
    let mut shifts = shifts_of(
        &homes,
        worked.map(|row| (row.payee, row.site_id, row.attended_hours)),
    )?;
    let withheld = close.receipts.withheld.iter();
    let mut struck = shifts_of(
        &homes,
        withheld.map(|row| (row.payee, row.site_id, row.withheld_hours)),
    )?;
    let sites: BTreeMap<_, _> = opening
        .sites
        .iter()
        .enumerate()
        .map(|(place, site)| (site.site_id, (place, site)))
        .collect();
    counties.retain(|at, county| {
        county.shifts = shifts.remove(at).unwrap_or_default();
        county.struck = struck.remove(at).unwrap_or_default();
        let used: BTreeSet<_> = county
            .shifts
            .iter()
            .chain(&county.struck)
            .filter_map(|shift| sites.get(&shift.site))
            .map(|(place, _)| *place)
            .collect();
        let used = used.into_iter().map(|place| &opening.sites[place]);
        county.workplaces = used
            .map(|site| Workplace {
                site: site.site_id,
                label: site.label.clone(),
                location: site.location,
            })
            .collect();
        every_hour_is_somewhere(&county.groups, &county.shifts).is_ok()
    });
    Ok(Hours {
        everybody: Everybody::of(everywhere, abroad, BTreeSet::new())
            .with_prices(Prices::of(capture, close)?),
        counties,
    })
}

impl ObserverMaterialCursor {
    /// Read how the people of a county spent the period of the frame on screen.
    /// # Errors
    /// Refuses a changed frame and a day that doesn't add up.
    pub fn county_day_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        county: CountyGeoid,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<PlaceDay, ObserverEconomyError> {
        let (admission, close) = self.displayed_frame(campaign, tick, foundation, tick_hash)?;
        let capture = admission.economic_catalog();
        hours_of(capture, &close.frame(&admission), tick, |at| at == county)?.of(county)
    }
}

#[cfg(test)]
#[path = "hours_tests.rs"]
mod tests;
