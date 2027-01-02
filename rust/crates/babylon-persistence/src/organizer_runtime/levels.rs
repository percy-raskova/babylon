//! Where each fight the organization is in stands, and where it is decided (ADR426), on the page of the
//! contradictions. Read as a period closes, shown in the full view, and read by no rule.
//!
//! A strike is decided by who buys. The employer gives way once what stoppages stop costs it more in a year than a
//! year of what is asked (ADR323 PF7), and what they stop is what buyers would have paid. So the count is taken again
//! with the buyers of the county alone, then of the state, the country and the world: the strike is decided at the
//! smallest of those from which the answer no longer changes.

use std::collections::BTreeMap;

use babylon_kernel::economic_location::{DomesticCounty, EconomicLocation};
use babylon_kernel::level::{self, Level};
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, MoneyLocation, MoneyTransferPurpose,
    OutboundOrderId, SiteId,
};
use babylon_practice_contract::{
    ForceKind, OrganizerConfig, OrganizerStrikeAskForecast, OrganizerStrikeForecast,
    OrganizerStrikeTerms,
};
use babylon_tick::material_world::{
    self, MaterialTickReceipts, MaterialWorldRegister, StrikeForecastReceipts,
};
use serde::{Deserialize, Serialize};

use super::contradictions::PoliceAgainstOrganization;
use super::holding;
use super::{RegionHolder, RegionStanding};

/// The turns of a year, the longest a stoppage counts (ADR323 PF7).
const YEAR: i128 = 13;

/// What buyers set aside for a workplace's goods in one period, in micros, by how far from the organization's county
/// they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Buyers {
    #[serde(with = "super::decimal_i128")]
    pub county: i128,
    /// In the rest of the county's state.
    #[serde(with = "super::decimal_i128")]
    pub state: i128,
    /// In the rest of the fifty states and DC.
    #[serde(with = "super::decimal_i128")]
    pub country: i128,
    /// Abroad, in a dependency, or nowhere the books say.
    #[serde(with = "super::decimal_i128")]
    pub world: i128,
}

impl Buyers {
    fn at(&mut self, level: Level) -> &mut i128 {
        match level {
            Level::Household | Level::Crew | Level::County => &mut self.county,
            Level::State => &mut self.state,
            Level::Country => &mut self.country,
            Level::World => &mut self.world,
        }
    }

    /// The buyers of the county, of the state with it, of the country with those, and all of them.
    fn within(&self) -> Option<[i128; 4]> {
        let state = self.county.checked_add(self.state)?;
        let country = state.checked_add(self.country)?;
        Some([
            self.county,
            state,
            country,
            country.checked_add(self.world)?,
        ])
    }
}

/// One ask at a workplace, with everybody out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AskLevel {
    pub asked_steps: u16,
    /// The turns out that win it, counting only the buyers of the county, of the state, of the country and of the
    /// world. None where a year of them would not.
    pub turns_out: [Option<u16>; 4],
    /// None where a year out would not win it with every buyer counted, or where a walkout left no buyer to count.
    pub decided: Option<Level>,
}

/// Where a strike at one workplace of the county stands and would be decided.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StrikeLevels {
    pub workplace: OrganizerStrikeTerms,
    /// Absent where nobody has withheld hours there in the last year. A call is put at one workplace, so today a strike
    /// stands no wider than its crew.
    pub stands: Option<Level>,
    pub buyers: Buyers,
    pub asks: Vec<AskLevel>,
}

/// How far a place is from `home`.
fn reach(home: DomesticCounty, place: EconomicLocation) -> Level {
    let EconomicLocation::County(county) = place else {
        return Level::World;
    };
    let state = |county: DomesticCounty| county.geoid().as_str()[..2].to_owned();
    if county == home {
        Level::County
    } else if state(county) == state(home) {
        Level::State
    } else {
        Level::Country
    }
}

/// The workplaces of the organization's county that a call may be put at.
fn workplaces(config: &OrganizerConfig) -> impl Iterator<Item = SiteId> + '_ {
    config
        .strike
        .into_iter()
        .chain(config.county_workplaces.iter().map(|row| row.workplace))
        .map(|terms| SiteId::from_bytes(terms.site_id))
}

/// Who bought from each workplace of the county in the period `register` closed.
///
/// It counts what buyers set aside as they ordered and not what they paid at delivery: the books forget who ordered
/// once an order is closed, and a reopened save has only the last period's. None where the campaign names no county or
/// a sum does not fit.
pub(super) fn buyers(
    register: &MaterialWorldRegister,
    receipts: &MaterialTickReceipts,
) -> Option<BTreeMap<SiteId, Buyers>> {
    let config = register.organizer_config()?;
    let EconomicLocation::County(home) = holding::county(config)? else {
        return None;
    };
    let CircuitAccounting::Monetary(economy) = &register.state().accounting else {
        return None;
    };
    let mut bought: BTreeMap<SiteId, Buyers> = workplaces(config)
        .map(|site| (site, Buyers::default()))
        .collect();
    // The people of a workplace live in its county, and the books place no workplace in another way.
    let sites: BTreeMap<SiteId, EconomicLocation> = receipts
        .staffing_members
        .iter()
        .map(|row| (row.site_id, row.member.residence()))
        .collect();
    let households: BTreeMap<FinalDemandPrincipalId, EconomicLocation> = register
        .state()
        .final_demand_principals
        .iter()
        .map(|row| (row.id, row.location))
        .collect();
    let institutions: BTreeMap<AccountId, EconomicLocation> = economy
        .financial
        .locations
        .iter()
        .map(|row| (row.account, row.location))
        .collect();
    let place = |account: AccountId| match account {
        AccountId::Site(site) => sites.get(&site).copied(),
        AccountId::Household(household) => households.get(&household).copied(),
        _ => institutions.get(&account).copied(),
    };
    // An order still open is in the book. One that closed in the period paid its seller in it.
    let mut sellers: BTreeMap<OutboundOrderId, AccountId> = economy
        .book
        .purchases()
        .map(|purchase| (purchase.order, purchase.seller))
        .collect();
    for transfer in &receipts.money_transfers {
        if let (MoneyTransferPurpose::DeliverySettlement(order), MoneyLocation::Cash(seller)) =
            (transfer.purpose, transfer.credit.location)
        {
            sellers.insert(order, seller);
        }
    }
    for transfer in &receipts.money_transfers {
        let (order, buyer, amount) = match (transfer.purpose, &transfer.debit, &transfer.credit) {
            (MoneyTransferPurpose::PurchaseReservation(order), from, to) => {
                (order, from.location, to.delta)
            }
            (MoneyTransferPurpose::PurchaseRefund(order), from, to) => {
                (order, to.location, from.delta)
            }
            _ => continue,
        };
        let (Some(AccountId::Site(seller)), MoneyLocation::Cash(buyer)) =
            (sellers.get(&order), buyer)
        else {
            continue;
        };
        if let Some(row) = bought.get_mut(seller) {
            let level = place(buyer).map_or(Level::World, |place| reach(home, place));
            let sum = row.at(level);
            *sum = sum.checked_add(amount.micro_units())?;
        }
    }
    Some(bought)
}

/// The turns of a full stoppage after which the employer gives way to `ask`, counting only what each of `within` buys
/// of the `whole`: that part of what stoppages have cost it this year, and of what each further turn would.
fn turns_out(
    forecast: &OrganizerStrikeForecast,
    ask: &OrganizerStrikeAskForecast,
    within: [i128; 4],
    whole: i128,
) -> Option<[Option<u16>; 4]> {
    let needed = ask.year_of_ask_micros.checked_mul(whole)?;
    let mut won = [None; 4];
    for (won, part) in won.iter_mut().zip(within) {
        for turns in 1..=YEAR {
            let cost = forecast
                .lost_profit_micros
                .checked_mul(turns)?
                .checked_add(forecast.employer_count_micros)?
                .checked_mul(part)?;
            if cost > needed {
                *won = Some(u16::try_from(turns).ok()?);
                break;
            }
        }
    }
    Some(won)
}

/// One ask's level, where the workplace sells anything or people have walked out of it. A walkout that stops the whole
/// workplace leaves no sales to place, so it has turns to win and no level that decides it. None where a figure does
/// not fit.
fn ask_level(
    forecast: &OrganizerStrikeForecast,
    ask: &OrganizerStrikeAskForecast,
    buyers: &Buyers,
) -> Option<AskLevel> {
    let within = buyers.within()?;
    let whole = within[3];
    if whole <= 0 {
        if forecast.employer_count_micros <= 0 {
            return None;
        }
        let turns = turns_out(forecast, ask, [0, 0, 0, 1], 1)?;
        return Some(AskLevel {
            asked_steps: ask.asked_steps,
            turns_out: turns,
            decided: None,
        });
    }
    let turns = turns_out(forecast, ask, within, whole)?;
    let [near, state, home, world] = turns;
    // Nothing narrower than the county is counted: a crew does not buy what it makes.
    let decided = world.map(|_| {
        level::decided_from(&[None, None, Some(near), Some(state), Some(home), Some(world)])
    });
    Some(AskLevel {
        asked_steps: ask.asked_steps,
        turns_out: turns,
        decided,
    })
}

/// Every workplace of the county with a price on its work, in the order of the forecasts: first those where a call may
/// stand now.
pub(super) fn strikes(
    register: &MaterialWorldRegister,
    receipts: &StrikeForecastReceipts,
    buyers: &BTreeMap<SiteId, Buyers>,
) -> Vec<StrikeLevels> {
    // A forecast that cannot be made shows no row, as on the strike page.
    let forecasts = [
        material_world::strike_forecasts(register, receipts),
        material_world::county_forecasts(register, receipts),
    ];
    forecasts
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|forecast| {
            let buyers = *buyers.get(&SiteId::from_bytes(forecast.workplace.site_id))?;
            Some(StrikeLevels {
                workplace: forecast.workplace,
                stands: (forecast.employer_count_micros > 0).then_some(Level::Crew),
                buyers,
                asks: forecast
                    .asks
                    .iter()
                    .map(|ask| ask_level(&forecast, ask, &buyers))
                    .collect::<Option<_>>()?,
            })
        })
        .collect()
}

/// Where a fight stands and where it is decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Standing {
    pub stands: Level,
    pub decided: Level,
}

impl PoliceAgainstOrganization {
    /// Where the police against the organization stand: as wide as the widest force that acted in the last 13 periods,
    /// whether or not either side gave hours in the last one (ADR426 L2); and the place whose own forces decide who
    /// leads. None where no force acted in them.
    #[must_use]
    pub fn level(&self) -> Option<Standing> {
        let stands = match self.widest? {
            ForceKind::CityPd => Level::County,
            ForceKind::StatePolice => Level::State,
            ForceKind::Federal => Level::Country,
        };
        let state = self.police_hours.saturating_sub(self.federal_hours);
        let county = state.saturating_sub(self.state_police_hours);
        let leads = |police_hours| {
            Some(
                Self {
                    police_hours,
                    ..*self
                }
                .sides()
                .leading(),
            )
        };
        let whole = leads(self.police_hours);
        Some(Standing {
            stands,
            decided: level::decided_from(&[None, None, leads(county), leads(state), whole, whole]),
        })
    }
}

impl RegionStanding {
    /// Where a region's rulers against its movement stand and are decided: in the region, as wide as a country, unless
    /// movements that hold other regions sent hours; then it stands at the world, and is decided there where the
    /// members whom such hours brought change who leads.
    #[must_use]
    pub fn level(&self) -> Option<Standing> {
        if self.holder != RegionHolder::RulersOnACut || self.movement_hours == 0 {
            return None;
        }
        let alone = Self {
            movement_hours: self.movement_hours.saturating_sub(self.helped_hours),
            helped_hours: 0,
            aid_hours: 0,
            ..*self
        };
        Some(Standing {
            stands: if self.aid_hours > 0 || self.helped_hours > 0 {
                Level::World
            } else {
                Level::Country
            },
            decided: if alone.sides().leading() == self.sides().leading() {
                Level::Country
            } else {
                Level::World
            },
        })
    }
}

#[cfg(test)]
#[path = "levels_tests.rs"]
mod tests;
