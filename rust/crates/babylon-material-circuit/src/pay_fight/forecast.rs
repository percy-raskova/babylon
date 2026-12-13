//! The forecast of a call (ADR349 R5): before an organization calls a stoppage at a workplace, what a stoppage
//! there would cost the employer against what it costs the strikers, and how the call would go at each ask.
//!
//! The forecast runs the weighings' own code on a copy of their book's entries at the workplace, one period after
//! another, as if the call were put at the close of the period that opens: PF5's deciders (with what the call's fund would pay each
//! member), the close's own conversion of the hours they withhold, PF5's count of each household's costs within
//! the year, PF7's struck period cost, a year of what is asked and PF7's test. Nothing in it is a second copy of a
//! rule. It holds the world to five premises:
//!
//! 1. The economy is held as the period opens: each group's cash, its hours on the rolls and its rate.
//! 2. The employer's ask is on the hours the workplace's waged people worked in the period that closed, as PF7
//!    fixes it when the call is first put.
//! 3. A period with every waged hour there withheld makes the workplace no profit; a period with only some
//!    withheld counts nothing.
//! 4. The fund holds its cash as the period opens and takes nothing more.
//! 5. It looks one year ahead, the year PF5 and PF7 count within.
//!
//! It reads the book and the state and writes nothing either keeps.

use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use super::between_periods::{
    self, Ask, Dated, Decided, MemberShare, PayFightBook, StrikeFund, StrikeFunds,
};
use super::weighings::{self, PayFightError, Stoppage};
use crate::orders::OrderedHours;
use crate::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, MaterialCircuitState, MonetaryCircuit,
    OrganizationAccountId, PeriodOrders, SiteId, StaffingMemberId, UnitId,
};
use babylon_kernel::currency::Currency;

/// What a forecast of a call at one workplace reads.
#[derive(Clone, Copy, Debug)]
pub struct ForecastReading<'a> {
    /// The weighings' book after the last close.
    pub book: &'a PayFightBook,
    /// The state as the period opens: the period the organization would call in.
    pub state: &'a MaterialCircuitState,
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit of hours.
    pub unit_id: UnitId,
    /// The hours its waged people worked in the period that closed: what a call put now fixes its ask on.
    pub hours_worked: u64,
    /// The fund that would pay strike pay behind the call, if the organization has one.
    pub fund: Option<&'a StrikeFund>,
    /// The organization's member shares (ADR348 R6); those at the workplace decide apart.
    pub shares: &'a [MemberShare],
}

/// The forecast of one ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AskForecast {
    /// The steps of pay asked.
    pub asked_steps: u16,
    /// A year of what is asked on the hours the workplace worked.
    pub year_of_ask: Currency,
    /// The periods of full stoppage after which the employer gives way; none where a year of them would not.
    pub periods_needed: Option<u64>,
    /// The periods every waged household there stays out with no strike pay, from the first, were the employer
    /// never to give way.
    pub out_without_fund: u64,
    /// The same with the fund's cash as the period opens.
    pub out_with_fund: u64,
    /// The period of the call, counted from the first, at whose close the employer gives way with the fund
    /// behind the call; none where it would not within the year.
    pub wins_after: Option<u64>,
}

/// The forecast of a call at one workplace.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteForecast {
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit of hours.
    pub unit_id: UnitId,
    /// The rate of an hour there.
    pub rate: Currency,
    /// The hours its waged people have on the rolls in a period.
    pub hours: u64,
    /// W: the strikers' pay a period, those hours at their rates.
    pub strikers_pay: Currency,
    /// L: what a period with every waged hour there withheld costs its employer (PF7, no profit while struck).
    pub lost_profit: Currency,
    /// The unstruck periods L is the mean of.
    pub unstruck_periods: u64,
    /// What stoppages there have cost the employer within the year already.
    pub employer_count: Currency,
    /// Each ask, in increasing order of steps.
    pub asks: Vec<AskForecast>,
}

/// Whether a run of the call pays its households strike pay from the call's fund.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Funding {
    /// The fund pays each member what the weighings order, while its cash lasts.
    FromTheFund,
    /// No strike pay: the households weigh their own costs alone.
    Unpaid,
}

/// How a call would go, as the forecast runs it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Run {
    /// The periods every waged household there stays out, from the first, were the employer never to give way.
    out: u64,
    /// The period of the call, counted from the first, at whose close the employer gives way.
    won: Option<u64>,
}

/// The held world a forecast runs in.
struct Held<'a> {
    reading: &'a ForecastReading<'a>,
    /// The book's entries at the workplace: all a call there reads and writes of it.
    book: PayFightBook,
    economy: &'a MonetaryCircuit,
    hours: BTreeMap<StaffingMemberId, u64>,
    /// Each waged member at the workplace, with its household and rate.
    members: BTreeMap<StaffingMemberId, (FinalDemandPrincipalId, Currency)>,
    shares: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), MemberShare>,
    lost_profit: Currency,
}

/// The forecast of a call put now at `reading`'s workplace, for each ask in `asks`: none where nobody there is
/// paid a wage or has hours on the rolls.
///
/// # Errors
/// `NotMonetary` for a state without money; `Shares` for a member share at the workplace whose group has more
/// than one member there or more hours than its group; `Arithmetic` on overflow.
pub fn forecast(
    reading: &ForecastReading<'_>,
    asks: RangeInclusive<u16>,
) -> Result<Option<SiteForecast>, PayFightError> {
    let CircuitAccounting::Monetary(economy) = &reading.state.accounting else {
        return Err(PayFightError::NotMonetary);
    };
    let key = (reading.site_id, reading.unit_id);
    let hours = between_periods::hours_on_the_rolls(economy, reading.state.period);
    let mut members = BTreeMap::new();
    let (mut total_hours, mut strikers_pay, mut rate) =
        (0_u64, Currency::from_micro_units(0), None);
    for (household, (group_rate, group)) in between_periods::waged_households(economy, key) {
        for member in group {
            let own = hours.get(&member).copied().unwrap_or(0);
            members.insert(member, (household, group_rate));
            if own > 0 {
                total_hours = total_hours
                    .checked_add(own)
                    .ok_or(PayFightError::Arithmetic)?;
                strikers_pay =
                    between_periods::add(strikers_pay, between_periods::times(group_rate, own)?)?;
                rate.get_or_insert(group_rate);
            }
        }
    }
    let Some(rate) = rate.filter(|rate| rate.micro_units() > 0) else {
        return Ok(None);
    };
    let ledger = reading.book.sites.get(&reading.site_id);
    let unstruck = ledger.map_or(&[][..], |ledger| ledger.unstruck.as_slice());
    let year = usize::try_from(weighings::YEAR_PERIODS).map_err(|_| PayFightError::Arithmetic)?;
    let held = Held {
        reading,
        book: reading.book.at(reading.site_id, reading.unit_id),
        economy,
        hours,
        members,
        shares: reading
            .shares
            .iter()
            .filter(|share| (share.site_id, share.unit_id) == key)
            .map(|share| ((share.household, share.site_id, share.unit_id), *share))
            .collect(),
        lost_profit: weighings::struck_period_cost(unstruck, Currency::from_micro_units(0))?,
    };
    let step = weighings::national_pay_step(rate)?;
    let mut forecasts = Vec::new();
    for asked_steps in asks {
        let rise = step
            .micro_units()
            .checked_mul(i128::from(asked_steps))
            .map(Currency::from_micro_units)
            .ok_or(PayFightError::Arithmetic)?;
        let ask = Ask {
            rate_before: rate,
            asked_rate: between_periods::add(rate, rise)?,
            hours_before: reading.hours_worked,
            since: reading
                .state
                .period
                .checked_add(1)
                .ok_or(PayFightError::Arithmetic)?,
        };
        let year_of_ask = weighings::year_of_ask(rise, reading.hours_worked)?;
        let without = held.run(ask, year_of_ask, Funding::Unpaid)?;
        let with = held.run(ask, year_of_ask, Funding::FromTheFund)?;
        forecasts.push(AskForecast {
            asked_steps,
            year_of_ask,
            periods_needed: held.periods_needed(year_of_ask)?,
            out_without_fund: without.out,
            out_with_fund: with.out,
            wins_after: with.won,
        });
    }
    Ok(Some(SiteForecast {
        site_id: reading.site_id,
        unit_id: reading.unit_id,
        rate,
        hours: total_hours,
        strikers_pay,
        lost_profit: held.lost_profit,
        unstruck_periods: u64::try_from(unstruck.len().min(year))
            .map_err(|_| PayFightError::Arithmetic)?,
        employer_count: reading
            .book
            .employer_count(reading.site_id, reading.state.period)?,
        asks: forecasts,
    }))
}

impl Held<'_> {
    /// The periods decided for, from the first after the call would be put: one year of them.
    fn periods(&self) -> Result<RangeInclusive<u64>, PayFightError> {
        let first = self
            .reading
            .state
            .period
            .checked_add(1)
            .ok_or(PayFightError::Arithmetic)?;
        let last = self
            .reading
            .state
            .period
            .checked_add(weighings::YEAR_PERIODS)
            .ok_or(PayFightError::Arithmetic)?;
        Ok(first..=last)
    }

    /// The periods of full stoppage after which the employer gives way to `year_of_ask` (PF7), each costing it
    /// the lost profit; none where a year of them would not make it.
    fn periods_needed(&self, year_of_ask: Currency) -> Result<Option<u64>, PayFightError> {
        let mut book = self.book.clone();
        for (out, period) in (1_u64..).zip(self.periods()?) {
            self.count_full_stoppage(&mut book, period);
            let count = book.employer_count(self.reading.site_id, period)?;
            if weighings::employer_gives_way(count, year_of_ask) {
                return Ok(Some(out));
            }
        }
        Ok(None)
    }

    /// A period of full stoppage on the employer's count (premise 3).
    fn count_full_stoppage(&self, book: &mut PayFightBook, period: u64) {
        let ledger = book.sites.entry(self.reading.site_id).or_default();
        if self.lost_profit.micro_units() > 0 {
            ledger.counts.push(Dated {
                period,
                amount: self.lost_profit,
            });
        }
    }

    /// The call run period by period for a year, with the fund's cash or with no strike pay as `funding` says:
    /// the periods every waged household there stays out from the first, and the period at whose close the
    /// employer gives way. The households decide on their own costs and the fund's money, never on the
    /// employer's count, so the run keeps deciding after the employer would give way.
    fn run(&self, ask: Ask, year_of_ask: Currency, funding: Funding) -> Result<Run, PayFightError> {
        let key = (self.reading.site_id, self.reading.unit_id);
        let mut book = self.book.clone();
        book.asks = BTreeMap::from([(key, ask)]);
        let funds: Vec<StrikeFund> = self
            .reading
            .fund
            .filter(|_| funding == Funding::FromTheFund)
            .into_iter()
            .cloned()
            .collect();
        let mut money: BTreeMap<OrganizationAccountId, Currency> = BTreeMap::new();
        for fund in &funds {
            let cash = self
                .economy
                .book
                .cash(AccountId::Organization(fund.organization))
                .map_err(|_| PayFightError::Funds)?;
            money.insert(fund.organization, cash.max(Currency::from_micro_units(0)));
        }
        let mut run = Run { out: 0, won: None };
        let mut out_so_far = true;
        for (index, period) in (1_u64..).zip(self.periods()?) {
            let decided = between_periods::decide_households(
                &mut book,
                self.economy,
                &self.hours,
                period,
                &StrikeFunds {
                    funds: &funds,
                    money,
                },
                &self.shares,
            )?;
            money = decided.left.clone();
            let mut at_site = decided
                .decisions
                .iter()
                .filter(|row| (row.site_id, row.unit_id) == key)
                .peekable();
            let full =
                at_site.peek().is_some() && at_site.all(|row| row.stoppage == Stoppage::Stops);
            self.close(&mut book, period, &decided)?;
            out_so_far &= full;
            if out_so_far {
                run.out = run.out.checked_add(1).ok_or(PayFightError::Arithmetic)?;
            }
            if full {
                self.count_full_stoppage(&mut book, period);
            }
            let count = book.employer_count(self.reading.site_id, period)?;
            if run.won.is_none() && weighings::employer_gives_way(count, year_of_ask) {
                run.won = Some(index);
            }
        }
        Ok(run)
    }

    /// The close of `period` as PF5's count reads it: each household's pay given up at the workplace, its hours
    /// withheld by the close's own conversion of the orders at their rate, less what the fund paid it.
    fn close(
        &self,
        book: &mut PayFightBook,
        period: u64,
        decided: &Decided,
    ) -> Result<(), PayFightError> {
        let key = (self.reading.site_id, self.reading.unit_id);
        let orders = PeriodOrders {
            withheld: decided.withheld.clone(),
            withheld_hours: decided.withheld_hours.clone(),
            ..PeriodOrders::none(period)
        };
        let ordered = OrderedHours::of(&orders);
        let mut given_up: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), (Currency, u64)> =
            BTreeMap::new();
        for (member, (household, rate)) in &self.members {
            let capacity = self.hours.get(member).copied().unwrap_or(0);
            let withheld = ordered
                .withheld(*member, capacity)
                .map_err(|_| PayFightError::Arithmetic)?;
            if withheld == 0 {
                continue;
            }
            let sum = given_up
                .entry((*household, key.0, key.1))
                .or_insert((Currency::from_micro_units(0), 0));
            sum.0 = between_periods::add(sum.0, between_periods::times(*rate, withheld)?)?;
            sum.1 = sum
                .1
                .checked_add(withheld)
                .ok_or(PayFightError::Arithmetic)?;
        }
        let mut paid: BTreeMap<FinalDemandPrincipalId, Currency> = BTreeMap::new();
        for order in &decided.fund_payments {
            let sum = paid
                .entry(order.household)
                .or_insert(Currency::from_micro_units(0));
            *sum = between_periods::add(*sum, order.amount)?;
        }
        between_periods::record_costs(book, period, given_up, paid)
    }
}
