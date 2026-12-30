//! Who lives off the transfer (ADR425 C1): whether an hour's pay commands more labour, at what the world pays for an
//! hour of labour on the average, than all the labour the household gives, the unpaid work at home included.
//!
//! The Director, 2026-12-24, on imperial rent: "The differential in labor hours that can be purchased between the first
//! and the third world". An hour of labour is purchased for its pay, so pay is set against the world's average pay of an
//! hour given. What some workers get beyond their own hours is then what others get short of theirs, and the two come
//! to the same sum over the world: that is the transfer. What owners keep is not in it. It is measured apart, in the
//! accounts of value against price (`crate::value_accounts`, ADR461).
//!
//! A household's line is the pay of an hour on the clock that brings back exactly the hours it gives: its paid hours
//! and its hours at home. A person paid above the line lives off the transfer; one paid at it or below gives as much as
//! they get, or more.
//!
//! A trade pays each of its workplaces' people differently, and the money flows keep one average. So each
//! workplace's people are read along their trade's spread of pay (`TradeTerms::pay`), equal part by equal part, and
//! each part is set against the line on its own: five people whose average is above the line can hold three below it.
//! Nobody's money moves, and the parts come to the whole.
//!
//! The average is taken over the labour that the country's pay can still buy (`purchasable`). A region that broke
//! away sends nothing, so its labour is out of that average, and each break takes some of what every hour of pay at
//! home commands.
//!
//! The same reading holds for a county and for a region abroad. A region's people get back what the line gives those
//! below it and no more than they gave for the rest, so nobody's gain hides another's loss.

use babylon_material_circuit::{
    AccountId, FinalDemandPrincipalId, HouseholdLifecycleReceipt, HouseholdTimeReceipt,
    LaborCompensation, MemberLaborUseReceipt, SiteId, StaffingMemberReceipt, TradeTerms,
    WageAccrualReceipt,
};
use babylon_recorded_labor::MICROS_PER_HOUR;
use std::collections::{BTreeMap, BTreeSet};

/// The receipts of one closed period that the reading takes.
#[derive(Clone, Copy, Debug)]
pub struct TransferReceipts<'a> {
    /// The hours of every member of every workplace.
    pub labor_use: &'a [MemberLaborUseReceipt],
    /// The wages accrued.
    pub wages: &'a [WageAccrualReceipt],
    /// Every household's day.
    pub household_time: &'a [HouseholdTimeReceipt],
    /// Who stood at work as the period opened, by household group.
    pub staffing: &'a [StaffingMemberReceipt],
    /// How many households each group holds.
    pub households: &'a [HouseholdLifecycleReceipt],
    /// The workplaces and households of the regions that sell the country nothing any more.
    pub broken_away: &'a BTreeSet<AccountId>,
}

/// Closed refusals of the reading.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransferError {
    /// A wage accrued below zero.
    NegativeWage,
    /// A figure left the range of the numbers.
    Arithmetic,
}

/// A part of a household's paid work at one workplace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PaidWork {
    /// Hours on the clock.
    pub hours: u64,
    /// In micro-units of money.
    pub wages: u64,
    /// The micro-hours that part of the household gave, at home included.
    pub given: u128,
    /// The micro-hours its wages command over the world.
    pub commanded: u128,
}

/// One household group's work at one workplace, split at its line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WorkReading {
    /// Those whose pay brings back no more than they give.
    pub under: PaidWork,
    /// Those who live off the transfer.
    pub over: PaidWork,
    /// The equal parts of the workplace's people that stand over the line, and all of its parts.
    parts: (u64, u64),
}

impl WorkReading {
    /// A reading whose people stand `over` the line in that many of `all` equal parts.
    #[cfg(test)]
    pub(crate) const fn of_parts(under: PaidWork, over: PaidWork, parts: (u64, u64)) -> Self {
        Self { under, over, parts }
    }

    /// Whether anybody here gave hours for a wage.
    #[must_use]
    pub const fn was_paid(&self) -> bool {
        self.under.hours > 0 || self.over.hours > 0
    }

    /// How many of `people` here live off the transfer: the nearest whole number, so that a small workplace is not
    /// always read as having none.
    #[must_use]
    pub fn living_off_it(&self, people: u64) -> u64 {
        let (over, all) = self.parts;
        let twice = 2 * u128::from(people) * u128::from(over) + u128::from(all);
        u64::try_from(twice.checked_div(2 * u128::from(all)).unwrap_or(0)).unwrap_or(people)
    }
}

/// What one household group gave and got over the period.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HouseholdReading {
    /// Hours on the clock for a wage.
    pub clock: u64,
    /// Those of them worked by people who live off the transfer.
    pub clock_over: u64,
    /// The micro-hours it gave, at home included.
    pub given: u128,
    /// The micro-hours its wages brought back, nobody counted for more than they gave.
    pub returned: u128,
    /// The micro-hours that the pay of its people who live off the transfer commands beyond those they gave.
    pub beyond: u128,
    /// What its people who live off the transfer were paid beyond their own hours, in micro-units of money.
    pub gain: u128,
}

/// Who lived off the transfer in one closed period.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransferReading {
    /// Each household group's work at each workplace where it was on the clock or paid.
    pub work: BTreeMap<(SiteId, FinalDemandPrincipalId), WorkReading>,
    /// How the people hired at each workplace as the period closed stand, before it has paid them anything.
    pub newly_hired: BTreeMap<SiteId, WorkReading>,
    /// Each household group that was on the clock for a wage.
    pub households: BTreeMap<FinalDemandPrincipalId, HouseholdReading>,
    /// The micro-hours that each household group's people who work for themselves gave, at home included.
    pub for_themselves: BTreeMap<FinalDemandPrincipalId, u128>,
}

impl TransferReading {
    /// People hired as the period closed gave no hours in it and were paid nothing. They stand as the people whom
    /// their workplace did pay.
    pub(crate) fn read_the_newly_hired(&mut self) -> Result<(), TransferError> {
        self.newly_hired.clear();
        for ((site, _), work) in &self.work {
            let (over, all) = &mut self.newly_hired.entry(*site).or_default().parts;
            add(over, work.over.hours)?;
            add(all, work.over.hours)?;
            add(all, work.under.hours)?;
        }
        Ok(())
    }
}

/// A household's hours on the clock and its wages of the period at one workplace.
#[derive(Clone, Copy, Default)]
struct Paid {
    /// The hours of its people who work for a wage.
    hours: u64,
    /// The hours of its people who work for themselves, or unpaid for their family's business.
    own: u64,
    wages: u64,
}

impl Paid {
    /// All of its hours on the clock.
    fn clock(self) -> Option<u64> {
        self.hours.checked_add(self.own)
    }
}

/// What the world pays for the labour that goes with its paid work, on the average: all the wages of a period and all
/// the hours given for them, on the clock and at home. Kept as its two parts and never as a rounded rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct AveragePay {
    /// In micro-units of money. Never zero.
    wages: u128,
    /// Never zero.
    hours: u128,
}

/// Read one closed period. Without hours or wages over the world there is no average, and nobody lives off the
/// transfer.
///
/// # Errors
/// `NegativeWage`; `Arithmetic`.
pub fn read(
    receipts: &TransferReceipts<'_>,
    trades: &[TradeTerms],
) -> Result<TransferReading, TransferError> {
    let spreads: BTreeMap<SiteId, &[u32]> = trades
        .iter()
        .flat_map(|trade| trade.sites.iter().map(|site| (*site, &*trade.pay)))
        .collect();
    let at_home: BTreeMap<_, _> = receipts
        .household_time
        .iter()
        .map(|row| (row.principal_id, row.unpaid_allocated_hours))
        .collect();
    let paid = paid_work(receipts)?;
    let average = purchasable(&paid, &at_home, receipts.broken_away);
    let mut clocks = BTreeMap::<FinalDemandPrincipalId, u64>::new();
    for ((_, household), row) in &paid {
        let clock = row.clock().ok_or(TransferError::Arithmetic)?;
        add(clocks.entry(*household).or_default(), clock)?;
    }
    let paid_homes = homes_with_somebody_paid(receipts)?;
    let mut reading = TransferReading::default();
    for ((site, household), row) in paid {
        let clock = clocks.get(&household).copied().unwrap_or_default();
        let home = at_home.get(&household).copied().unwrap_or_default();
        let home = match paid_homes.get(&household) {
            Some(homes) => homes.share_of(home),
            None => home,
        };
        let line = Line {
            average,
            clock,
            home,
            apart: receipts
                .broken_away
                .contains(&AccountId::Household(household)),
        };
        if row.own > 0 {
            let given = line.given(row.own).ok_or(TransferError::Arithmetic)?;
            *reading.for_themselves.entry(household).or_default() += given;
        }
        let spread = spreads.get(&site).copied().unwrap_or_default();
        let (work, gain) = line.split(row, spread).ok_or(TransferError::Arithmetic)?;
        reading
            .households
            .entry(household)
            .or_default()
            .add(&work, gain)
            .ok_or(TransferError::Arithmetic)?;
        reading.work.insert((site, household), work);
    }
    reading.households.retain(|_, row| row.clock > 0);
    reading.read_the_newly_hired()?;
    Ok(reading)
}

/// How many of a group's households have somebody at work.
#[derive(Clone, Copy, Debug, Default)]
struct PaidHomes {
    at_work: u64,
    households: u64,
}

impl PaidHomes {
    /// The part of the group's hours at home that goes with its hours on the clock. A household where nobody is at work
    /// does its own work at home, and nobody else's pay has to bring that back. The count holds people and not their
    /// households, so it takes the most households that they can be: one for each person, up to all of them.
    fn share_of(self, home: u64) -> u64 {
        let some = u128::from(self.at_work.min(self.households));
        (u128::from(home) * some)
            .checked_div(u128::from(self.households))
            .and_then(|hours| u64::try_from(hours).ok())
            .unwrap_or(home)
    }
}

fn homes_with_somebody_paid(
    receipts: &TransferReceipts<'_>,
) -> Result<BTreeMap<FinalDemandPrincipalId, PaidHomes>, TransferError> {
    let mut homes = BTreeMap::<_, PaidHomes>::new();
    for row in receipts.households {
        homes.entry(row.principal_id).or_default().households = row.opening_households;
    }
    for row in receipts.staffing {
        if let Some(home) = homes.get_mut(&row.member.household_id()) {
            add(&mut home.at_work, row.opening_employed)?;
        }
    }
    Ok(homes)
}

/// The average pay of an hour given, over all the labour that the country's pay can buy: everyone's but that of the
/// regions that broke away. The one place that says whose labour is in the average.
///
/// The Director, 2026-12-17: "the first world can have a revolution due to a combination of losing access to
/// peripheral labor + an organized domestic resistance". That a region which leaves goes out of the average is a
/// reading of it with the words on imperial rent above, not a ruling (ADR425).
fn purchasable(
    paid: &BTreeMap<(SiteId, FinalDemandPrincipalId), Paid>,
    at_home: &BTreeMap<FinalDemandPrincipalId, u64>,
    broken_away: &BTreeSet<AccountId>,
) -> Option<AveragePay> {
    let apart = |household| broken_away.contains(&AccountId::Household(household));
    let mut average = AveragePay { wages: 0, hours: 0 };
    for ((_, household), row) in paid {
        if !apart(*household) {
            average.wages += u128::from(row.wages);
            average.hours += u128::from(row.hours) + u128::from(row.own);
        }
    }
    average.hours += at_home
        .iter()
        .filter(|(household, _)| !apart(**household))
        .map(|(_, hours)| u128::from(*hours))
        .sum::<u128>();
    (average.wages > 0 && average.hours > 0).then_some(average)
}

/// Each household's attended hours and wages at each workplace. People who work for themselves have no wage to set
/// against the line: they live off their business, and what it leaves them is profit (ADR425 C2.1). An agency's paid visit stands at no workplace, so its
/// hours and its wage are both left out.
fn paid_work(
    receipts: &TransferReceipts<'_>,
) -> Result<BTreeMap<(SiteId, FinalDemandPrincipalId), Paid>, TransferError> {
    let mut paid = BTreeMap::<_, Paid>::new();
    for row in receipts.labor_use {
        let paid = paid.entry((row.site_id, row.payee)).or_default();
        let hours = match row.compensation {
            LaborCompensation::Wage(_) => &mut paid.hours,
            LaborCompensation::WorkingOwner | LaborCompensation::UnpaidFamily => &mut paid.own,
        };
        add(hours, row.attended_hours)?;
    }
    for row in receipts.wages {
        if let (AccountId::Site(site), AccountId::Household(payee)) = (row.employer, row.payee) {
            let amount =
                u64::try_from(row.amount.micro_units()).map_err(|_| TransferError::NegativeWage)?;
            add(&mut paid.entry((site, payee)).or_default().wages, amount)?;
        }
    }
    Ok(paid)
}

fn add(total: &mut u64, amount: u64) -> Result<(), TransferError> {
    *total = total.checked_add(amount).ok_or(TransferError::Arithmetic)?;
    Ok(())
}

/// A household group's line: the world's average pay of an hour, and its own hours paid and unpaid.
struct Line {
    average: Option<AveragePay>,
    clock: u64,
    home: u64,
    /// Whether it lives in a region that broke away. Nobody buys its labour there and its pay buys nobody's, so it
    /// gets back what it gives and nobody lives off anybody.
    apart: bool,
}

impl Line {
    /// The pay of an hour on the clock that brings back all the hours that go with it, in micro-units, rounded down.
    /// None without an average or an hour on the clock: then no pay is above it.
    fn micros_an_hour(&self) -> Option<u128> {
        let average = self.average.filter(|_| !self.apart)?;
        let whole = u128::from(self.clock) + u128::from(self.home);
        average
            .wages
            .checked_mul(whole)?
            .checked_div(average.hours.checked_mul(u128::from(self.clock))?)
    }

    /// The micro-hours that go with `hours` on the clock, at home included.
    fn given(&self, hours: u64) -> Option<u128> {
        let whole = u128::from(self.clock) + u128::from(self.home);
        u128::from(hours)
            .checked_mul(whole)?
            .checked_mul(MICROS_PER_HOUR)?
            .checked_div(u128::from(self.clock))
    }

    /// The micro-hours that `wages` command over the world.
    fn commanded(&self, wages: u64) -> Option<u128> {
        let Some(average) = self.average else {
            return Some(0);
        };
        u128::from(wages)
            .checked_mul(average.hours)?
            .checked_mul(MICROS_PER_HOUR)?
            .checked_div(average.wages)
    }

    /// One workplace's work split along its spread of pay, and what those over the line got beyond their own hours.
    /// None past the integers' range.
    fn split(&self, paid: Paid, spread: &[u32]) -> Option<(WorkReading, u128)> {
        let even = [1];
        let spread = if spread.is_empty() { &even } else { spread };
        let parts = u32::try_from(spread.len()).ok()?;
        let scale: u128 = spread.iter().map(|pay| u128::from(*pay)).sum();
        // A part is paid wages x pay / scale for hours / parts, so its hour is above the line where
        // wages x pay x parts exceeds line x hours x scale.
        let line = match self.micros_an_hour() {
            Some(line) => Some(
                line.checked_mul(u128::from(paid.hours))?
                    .checked_mul(scale)?,
            ),
            None => None,
        };
        let (mut over, mut over_pay) = (0_u32, 0_u128);
        for pay in spread {
            let earned = u128::from(paid.wages)
                .checked_mul(u128::from(*pay))?
                .checked_mul(u128::from(parts))?;
            if line.is_some_and(|line| earned > line) {
                over += 1;
                over_pay += u128::from(*pay);
            }
        }
        let hours_over = u128::from(paid.hours) * u128::from(over) / u128::from(parts);
        let hours_over = u64::try_from(hours_over).ok()?;
        let wages_over = u128::from(paid.wages)
            .checked_mul(over_pay)?
            .checked_div(scale)?;
        let wages_over = u64::try_from(wages_over).ok()?;
        let part = |hours, wages| {
            let given = if hours == 0 { 0 } else { self.given(hours)? };
            let commanded = if self.apart {
                given
            } else {
                self.commanded(wages)?
            };
            Some(PaidWork {
                hours,
                wages,
                given,
                commanded,
            })
        };
        let own = self
            .micros_an_hour()
            .unwrap_or(0)
            .checked_mul(u128::from(hours_over))?;
        Some((
            WorkReading {
                under: part(paid.hours - hours_over, paid.wages - wages_over)?,
                over: part(hours_over, wages_over)?,
                parts: (over.into(), parts.into()),
            },
            u128::from(wages_over).saturating_sub(own),
        ))
    }
}

impl HouseholdReading {
    fn add(&mut self, work: &WorkReading, gain: u128) -> Option<()> {
        let (under, over) = (work.under, work.over);
        self.clock = self
            .clock
            .checked_add(under.hours)?
            .checked_add(over.hours)?;
        self.clock_over = self.clock_over.checked_add(over.hours)?;
        self.given = self
            .given
            .checked_add(under.given)?
            .checked_add(over.given)?;
        self.returned = self
            .returned
            .checked_add(under.commanded.min(under.given))?
            .checked_add(over.given)?;
        self.beyond = self
            .beyond
            .checked_add(over.commanded.saturating_sub(over.given))?;
        self.gain = self.gain.checked_add(gain)?;
        Some(())
    }
}

#[cfg(test)]
#[path = "transfer_tests.rs"]
mod tests;
