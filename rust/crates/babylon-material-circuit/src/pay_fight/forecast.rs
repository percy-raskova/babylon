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
//! 2. The employer's ask is on the mean hours the workplace's waged people worked over its last thirteen periods
//!    with no hours withheld there, the periods L is the mean of, as PF7 fixes it when the call is first put
//!    (ADR349 R11). Where it has no such period, or no hour worked in any, there is no forecast.
//! 3. A period with every waged hour there withheld sells nothing the workplace makes, and its machines still wear
//!    out: it loses their wear of a period (ADR406). Where owners or unpaid family have hours on the rolls there
//!    too they keep working, and such a period makes the usual profit less the part the waged hours make of that
//!    profit and wear, by hours on the rolls; L is what the struck close will count of that fall, its
//!    waged part (ADR363 R3.3 as the Director's card of 2026-12-15 18:27Z, "Count the actual profit drop", leaves
//!    it). A period with only some withheld is a struck period, as PF7 counts it, whose profit the forecast
//!    cannot know: it shows the employer's count both ways, where such a period costs what a full stoppage does
//!    and where it makes the usual profit. A maker with finished goods on hand sells from them while its people are
//!    out: until they run out, each period keeps the usual profit on the part the stock covers (ADR406 R3).
//! 4. The fund holds its cash as the period opens and takes nothing more.
//! 5. It looks one year ahead, the year PF5 and PF7 count within.
//!
//! It reads the book and the state and writes nothing either keeps.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::RangeInclusive;

use super::between_periods::{
    self, Ask, Decided, MemberShare, PayFightBook, StrikeFund, StrikeFunds,
};
use super::weighings::{self, PayFightError, StockCover, Stoppage};
use crate::orders::OrderedHours;
use crate::{
    AccountId, CircuitAccounting, EmploymentTerms, FinalDemandPrincipalId, LaborCompensation,
    MaterialCircuitState, MonetaryCircuit, OrganizationAccountId, PeriodOrders, SiteId,
    StaffingMemberId, UnitId,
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
    /// The wear of the workplace's machines in the period that closed, which a period with nobody at work books as
    /// a cost (ADR406).
    pub wear: Currency,
    /// The finished goods the workplace holds as the period opens against what it sent in the period that closed
    /// (ADR406 R3): nothing for a service, which cannot be held.
    pub stock: StockCover,
    /// The fund that would pay strike pay behind the call, if the organization has one.
    pub fund: Option<&'a StrikeFund>,
    /// The organization's member shares (ADR348 R6); those at the workplace decide apart.
    pub shares: &'a [MemberShare],
}

/// One decider at the workplace under one ask (PF5): a household group deciding whole, a member share of one, or
/// the rest of a group beside its share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeciderForecast {
    /// The household group.
    pub household: FinalDemandPrincipalId,
    /// The households of the member share that decides; none for a group deciding whole, or for the rest of a
    /// group beside its share.
    pub members: Option<u64>,
    /// Its hours on the rolls there a period.
    pub hours: u64,
    /// The periods of the year it stays out with no strike pay, were the employer never to give way.
    pub out_without_fund: u64,
    /// The same with the fund's cash as the period opens.
    pub out_with_fund: u64,
}

/// One period of a call run with the fund behind it, were the employer never to give way.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeriodForecast {
    /// The hours withheld at the workplace in it, by the close's own conversion of the households' orders.
    pub withheld: u64,
    /// What stoppages there have cost the employer within the year at its close where a period with any hours
    /// withheld makes the workplace no profit: each such period costs it L.
    pub count_if_no_profit: Currency,
    /// The same where a period with only some hours withheld makes the workplace its usual profit: only a period
    /// with every waged hour withheld costs it L.
    pub count_if_full_only: Currency,
}

/// The forecast of one ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AskForecast {
    /// The steps of pay asked.
    pub asked_steps: u16,
    /// A year of what is asked on the mean hours the workplace worked over its last thirteen unstruck periods.
    pub year_of_ask: Currency,
    /// The periods of full stoppage after which the employer gives way; none where a year of them would not.
    pub periods_needed: Option<u64>,
    /// The periods of the year with any hours withheld there (PF7's struck periods) with no strike pay, were the
    /// employer never to give way.
    pub struck_without_fund: u64,
    /// The same with the fund's cash as the period opens.
    pub struck_with_fund: u64,
    /// Each decider there, in household order: a group deciding whole, or the rest of a group and then its member
    /// share.
    pub deciders: Vec<DeciderForecast>,
    /// Each period of the year with the fund behind the call, from the first.
    pub periods: Vec<PeriodForecast>,
    /// The period of the call, counted from the first, at whose struck close the employer gives way with the fund
    /// behind the call, where a period with any hours withheld makes the workplace no profit; none where it would
    /// not within the year.
    pub wins_after: Option<u64>,
    /// The same where a period with only some hours withheld makes the workplace its usual profit.
    pub wins_after_full_only: Option<u64>,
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
    /// L: what a period with every waged hour there withheld costs its employer on PF7's count (no profit while
    /// struck, and the wear of idle machines; where owners or unpaid family work there too, the waged part of the fall in profit expected while
    /// they keep working, as the struck close counts it: `full_stoppage_cost`, ADR363 R3.3).
    pub lost_profit: Currency,
    /// The part of L that is the workplace's usual profit; the rest is the wear of its idle machines (ADR406).
    pub lost_usual_profit: Currency,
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

/// How a call would go, as the forecast runs it, were the employer never to give way.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Run {
    /// The periods with any hours withheld there.
    struck: u64,
    /// The periods each decider stays out, by household and the households of its member share.
    deciders: BTreeMap<(FinalDemandPrincipalId, Option<u64>), u64>,
    /// Each period's hours withheld and the employer's count both ways.
    periods: Vec<PeriodForecast>,
    /// The period of the call, counted from the first, at whose struck close the employer gives way where a
    /// struck period makes no profit.
    won: Option<u64>,
    /// The same where a period with only some hours withheld makes the usual profit.
    won_full_only: Option<u64>,
}

/// The employer's count as a run goes, both ways premise 3 leaves open: two copies of the book, of which only the
/// workplace's own ledger is written.
struct Counts {
    no_profit: PayFightBook,
    full_only: PayFightBook,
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
    /// L: what a full stoppage there costs the employer, the close's count of `stopped_profit`.
    lost_profit: Currency,
    /// The profit premise 3 sets for a period with every waged hour withheld.
    stopped_profit: Currency,
    /// The part of a period's product a full stoppage stops, in [`StockCover::PERIOD`]ths: the waged part.
    stopped_product: u64,
    /// The usual profit, which premise 3's second way sets for a period with only some hours withheld.
    usual_profit: Currency,
    /// The profit of each unstruck period of its last year.
    unstruck: &'a [Currency],
    /// The hours on the rolls there, everyone's: a walkout stops the part of the product its hours make.
    all_hours: u64,
}

/// The forecast of a call put now at `reading`'s workplace, for each ask in `asks`: none where nobody there is
/// paid a wage or has hours on the rolls, or where the book holds no unstruck period with hours worked there to
/// price an ask on (ADR349 R11), as a call put there would not be priced.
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
    let (site_waged, site_all) = rolls_at(economy, &hours, reading.site_id)?;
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
        lost_profit: weighings::full_stoppage_cost(unstruck, reading.wear, site_waged, site_all)?,
        stopped_profit: weighings::full_stoppage_profit(
            unstruck,
            reading.wear,
            site_waged,
            site_all,
        )?,
        stopped_product: weighings::waged_product(site_waged, site_all)?,
        usual_profit: weighings::usual_profit(unstruck)?,
        unstruck,
        all_hours: site_all,
    };
    let Some(hours_before) = reading
        .book
        .hours_before(reading.site_id, reading.unit_id)?
    else {
        return Ok(None);
    };
    let step = weighings::national_pay_step(rate)?;
    let forecasts = asks
        .map(|asked_steps| held.ask(asked_steps, step, rate, hours_before))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(SiteForecast {
        site_id: reading.site_id,
        unit_id: reading.unit_id,
        rate,
        hours: total_hours,
        strikers_pay,
        lost_profit: held.lost_profit,
        lost_usual_profit: weighings::waged_part_of_cost(
            held.usual_profit.max(Currency::from_micro_units(0)),
            site_waged,
            site_all,
        )?
        .min(held.lost_profit),
        unstruck_periods: u64::try_from(unstruck.len().min(year))
            .map_err(|_| PayFightError::Arithmetic)?,
        employer_count: reading
            .book
            .employer_count(reading.site_id, reading.state.period)?,
        asks: forecasts,
    }))
}

/// The hours on the rolls at a workplace as the period opens: its waged people's, and everyone's who works there,
/// working owners and unpaid family with them (ADR363 R3).
///
/// # Errors
/// `Arithmetic` on overflow.
fn rolls_at(
    economy: &MonetaryCircuit,
    hours: &BTreeMap<StaffingMemberId, u64>,
    site_id: SiteId,
) -> Result<(u64, u64), PayFightError> {
    let (mut waged, mut all) = (0_u64, 0_u64);
    for terms in economy
        .employment
        .iter()
        .filter(|terms| terms.site_id == site_id)
    {
        let own = hours.get(&terms.member_id).copied().unwrap_or(0);
        all = all.checked_add(own).ok_or(PayFightError::Arithmetic)?;
        if matches!(terms.compensation, LaborCompensation::Wage(_)) {
            waged = waged.checked_add(own).ok_or(PayFightError::Arithmetic)?;
        }
    }
    Ok((waged, all))
}

/// One row of employment at a workplace, as the test of where an organization may organize reads it: what the
/// row pays, and the work it holds on the rolls (hours in a period, or people at the opening).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WorkplaceRow {
    pub compensation: LaborCompensation,
    pub on_the_rolls: u64,
}

/// Whether a row pays a wage to people on the rolls.
fn pays_a_wage(row: &WorkplaceRow) -> bool {
    matches!(row.compensation, LaborCompensation::Wage(rate) if rate.micro_units() > 0)
        && row.on_the_rolls > 0
}

/// Whether an organization may organize at a workplace and call a stoppage there (ADR349 R10, ADR360 R2), read
/// from all its rows of employment: today, where one of them pays a wage to people on the rolls. This is the one
/// test of the workplaces a campaign may target; a rule that left out a workplace its owner and family run, most
/// of its work unwaged, would be written here, on the rows' compensation and work.
#[must_use]
pub fn organizable_workplace(rows: &[WorkplaceRow]) -> bool {
    rows.iter().any(pays_a_wage)
}

/// The workplaces and units among `rows` that pass [`organizable_workplace`] on all their rows, in workplace and
/// unit order.
#[must_use]
pub fn organizable_workplaces(
    rows: impl IntoIterator<Item = ((SiteId, UnitId), WorkplaceRow)>,
) -> BTreeSet<(SiteId, UnitId)> {
    let mut places: BTreeMap<(SiteId, UnitId), Vec<WorkplaceRow>> = BTreeMap::new();
    for (place, row) in rows {
        places.entry(place).or_default().push(row);
    }
    places
        .into_iter()
        .filter(|(_, rows)| organizable_workplace(rows))
        .map(|(place, _)| place)
        .collect()
}

/// The workplaces and units among `rows` where a row pays a wage above nothing, with people on the rolls or not,
/// in workplace and unit order: the places a campaign lists as its county's (ADR360 R2 as ADR363 R3 amends it).
/// Where the workplaces are does not change; who is on their rolls does, so [`organizable_workplace`] still
/// decides, on each period's rolls, whether an organization may organize or call at a listed one. A business its
/// owner works that hires helpers later is listed; while only its owner and family work it, it is not organizable.
#[must_use]
pub fn wage_paying_workplaces(
    rows: impl IntoIterator<Item = ((SiteId, UnitId), WorkplaceRow)>,
) -> BTreeSet<(SiteId, UnitId)> {
    rows.into_iter()
        .filter(|(_, row)| {
            matches!(row.compensation, LaborCompensation::Wage(rate) if rate.micro_units() > 0)
        })
        .map(|(place, _)| place)
        .collect()
}

/// The workplaces and units where any of `households` has people paid a wage with hours on the rolls as `state`'s
/// period opens, among those an organization may target ([`organizable_workplace`]), in workplace and unit order:
/// where a call put now would be put to them (PF5), and where the forecast reads their pay.
///
/// # Errors
/// `NotMonetary` for a state without money.
pub fn waged_workplaces(
    state: &MaterialCircuitState,
    households: &BTreeSet<FinalDemandPrincipalId>,
) -> Result<BTreeSet<(SiteId, UnitId)>, PayFightError> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(PayFightError::NotMonetary);
    };
    let hours = between_periods::hours_on_the_rolls(economy, state.period);
    let row = |terms: &EmploymentTerms| WorkplaceRow {
        compensation: terms.compensation,
        on_the_rolls: hours.get(&terms.member_id).copied().unwrap_or(0),
    };
    let organizable = organizable_workplaces(
        economy
            .employment
            .iter()
            .map(|terms| ((terms.site_id, terms.unit_id), row(terms))),
    );
    Ok(economy
        .employment
        .iter()
        .filter(|terms| households.contains(&terms.payee) && pays_a_wage(&row(terms)))
        .map(|terms| (terms.site_id, terms.unit_id))
        .filter(|place| organizable.contains(place))
        .collect())
}

impl Held<'_> {
    /// The forecast of one ask of `asked_steps` steps of `step` on `rate`, fixed on `hours_before`.
    fn ask(
        &self,
        asked_steps: u16,
        step: Currency,
        rate: Currency,
        hours_before: u64,
    ) -> Result<AskForecast, PayFightError> {
        let rise = step
            .micro_units()
            .checked_mul(i128::from(asked_steps))
            .map(Currency::from_micro_units)
            .ok_or(PayFightError::Arithmetic)?;
        let ask = Ask {
            rate_before: rate,
            asked_rate: between_periods::add(rate, rise)?,
            hours_before,
            since: self
                .reading
                .state
                .period
                .checked_add(1)
                .ok_or(PayFightError::Arithmetic)?,
        };
        let year_of_ask = weighings::year_of_ask(rise, hours_before)?;
        let without = self.run(ask, year_of_ask, Funding::Unpaid)?;
        let with = self.run(ask, year_of_ask, Funding::FromTheFund)?;
        let deciders = with
            .deciders
            .iter()
            .map(|(&(household, members), &out_with_fund)| DeciderForecast {
                household,
                members,
                hours: self.decider_hours(household, members),
                out_without_fund: without
                    .deciders
                    .get(&(household, members))
                    .copied()
                    .unwrap_or(0),
                out_with_fund,
            })
            .collect();
        Ok(AskForecast {
            asked_steps,
            year_of_ask,
            periods_needed: self.periods_needed(year_of_ask)?,
            struck_without_fund: without.struck,
            struck_with_fund: with.struck,
            deciders,
            periods: with.periods,
            wins_after: with.won,
            wins_after_full_only: with.won_full_only,
        })
    }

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
            self.count_struck(&mut book, period, self.full_stoppage(out)?)?;
            let count = book.employer_count(self.reading.site_id, period)?;
            if weighings::employer_gives_way(count, year_of_ask) {
                return Ok(Some(out));
            }
        }
        Ok(None)
    }

    /// The hours on the rolls there of one decider: a member share's own, the rest of its group's beside it, or a
    /// group's deciding whole.
    fn decider_hours(&self, household: FinalDemandPrincipalId, members: Option<u64>) -> u64 {
        let group: u64 = self
            .members
            .iter()
            .filter(|(_, (payee, _))| *payee == household)
            .map(|(member, _)| self.hours.get(member).copied().unwrap_or(0))
            .sum();
        let share = self
            .shares
            .get(&(household, self.reading.site_id, self.reading.unit_id));
        match (members, share) {
            (Some(_), Some(share)) => share.hours,
            (None, Some(share)) => group.saturating_sub(share.hours),
            (_, None) => group,
        }
    }

    /// A struck period on the employer's count in `book`, counted by the struck close's own code
    /// ([`SiteLedger::count_struck`](between_periods::SiteLedger)) on the profit premise 3 sets for it: a full
    /// stoppage's (L), or, for a period with only some hours withheld, a full stoppage's or the usual profit.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    fn count_struck(
        &self,
        book: &mut PayFightBook,
        period: u64,
        profit: Currency,
    ) -> Result<(), PayFightError> {
        book.sites
            .entry(self.reading.site_id)
            .or_default()
            .count_struck(period, profit)
    }

    /// The profit premise 3 sets for the `nth` period, from one, with every waged hour withheld: a full stoppage's,
    /// and the usual profit on what the finished goods on hand still cover of the product it stops (ADR406 R3).
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    fn full_stoppage(&self, nth: u64) -> Result<Currency, PayFightError> {
        let sold_before = nth
            .checked_sub(1)
            .and_then(|before| before.checked_mul(self.stopped_product))
            .ok_or(PayFightError::Arithmetic)?;
        let covered = self
            .reading
            .stock
            .0
            .saturating_sub(sold_before)
            .min(self.stopped_product);
        weighings::profit_from_stock(self.stopped_profit, self.usual_profit, covered)
    }

    /// The profit of a period with `withheld` hours out, as the struck close counts it: the usual profit less the part
    /// those hours make of it and of the machines' wear, and the usual profit on what the finished goods on hand still
    /// cover of the product they stop. `sold` is what the call's earlier periods drew on those goods.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    fn walkout(&self, withheld: u64, sold: &mut u64) -> Result<Currency, PayFightError> {
        let covered = self
            .reading
            .stock
            .0
            .saturating_sub(*sold)
            .min(weighings::waged_product(withheld, self.all_hours)?);
        *sold = sold.checked_add(covered).ok_or(PayFightError::Arithmetic)?;
        let stopped = weighings::full_stoppage_profit(
            self.unstruck,
            self.reading.wear,
            withheld,
            self.all_hours,
        )?;
        weighings::profit_from_stock(stopped, self.usual_profit, covered)
    }

    /// The call run period by period for a year, with the fund's cash or with no strike pay as `funding` says:
    /// the periods with any hours withheld there, the periods each decider stays out, each period's hours withheld
    /// and the employer's count at its close both ways premise 3 leaves open, and the period at whose struck close
    /// the employer gives way each way. PF7 counts a period with any hours withheld as struck, and gives way only at
    /// a struck close. The households decide on their own costs and the fund's money, never on the employer's
    /// count, so the run keeps deciding after the employer would give way.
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
        let mut counts = Counts {
            no_profit: self.book.clone(),
            full_only: self.book.clone(),
        };
        let mut run = Run::default();
        let mut sold = 0_u64;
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
            for row in decided
                .decisions
                .iter()
                .filter(|row| (row.site_id, row.unit_id) == key)
            {
                let out = run
                    .deciders
                    .entry((row.household, row.members))
                    .or_insert(0);
                if row.stoppage == Stoppage::Stops {
                    *out = out.checked_add(1).ok_or(PayFightError::Arithmetic)?;
                }
            }
            let withheld = self.close(&mut book, period, &decided)?;
            let struck = withheld > 0;
            if struck {
                run.struck = run.struck.checked_add(1).ok_or(PayFightError::Arithmetic)?;
                let profit = self.walkout(withheld, &mut sold)?;
                self.count_struck(&mut counts.no_profit, period, profit)?;
                self.count_struck(&mut counts.full_only, period, profit)?;
            }
            let row = PeriodForecast {
                withheld,
                count_if_no_profit: counts
                    .no_profit
                    .employer_count(self.reading.site_id, period)?,
                count_if_full_only: counts
                    .full_only
                    .employer_count(self.reading.site_id, period)?,
            };
            if struck
                && run.won.is_none()
                && weighings::employer_gives_way(row.count_if_no_profit, year_of_ask)
            {
                run.won = Some(index);
            }
            if struck
                && run.won_full_only.is_none()
                && weighings::employer_gives_way(row.count_if_full_only, year_of_ask)
            {
                run.won_full_only = Some(index);
            }
            run.periods.push(row);
        }
        Ok(run)
    }

    /// The close of `period` as PF5's count reads it: each household's pay given up at the workplace, its hours
    /// withheld by the close's own conversion of the orders at their rate, less what the fund paid it. Returns the
    /// hours withheld there.
    fn close(
        &self,
        book: &mut PayFightBook,
        period: u64,
        decided: &Decided,
    ) -> Result<u64, PayFightError> {
        let key = (self.reading.site_id, self.reading.unit_id);
        let orders = PeriodOrders {
            withheld: decided.withheld.clone(),
            withheld_hours: decided.withheld_hours.clone(),
            ..PeriodOrders::none(period)
        };
        let ordered = OrderedHours::of(&orders);
        let mut given_up: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), (Currency, u64)> =
            BTreeMap::new();
        let mut total: u64 = 0;
        for (member, (household, rate)) in &self.members {
            let capacity = self.hours.get(member).copied().unwrap_or(0);
            let withheld = ordered
                .withheld(*member, capacity)
                .map_err(|_| PayFightError::Arithmetic)?;
            if withheld == 0 {
                continue;
            }
            total = total
                .checked_add(withheld)
                .ok_or(PayFightError::Arithmetic)?;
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
        between_periods::record_costs(book, period, given_up, paid)?;
        Ok(total)
    }
}
