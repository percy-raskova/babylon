//! The weighings between two periods (ADR323, the order inside a period): at the close of period N each employer
//! with hours withheld in N applies PF7, and each household with people at a workplace where something is asked
//! decides by PF5 for N+1. Both read the closed period's receipts and the state after it, and write their answers
//! as the orders of N+1: a rate (PF1) where an employer gives way, hours withheld (PF2) where a household stops.
//!
//! What each side has lost within the year is kept in a `PayFightBook` that the caller holds between periods. It
//! is not engine state: the close never reads it.
//!
//! The weighings also write the dues of the next period (PF3): each member household's share of its pay, to its
//! organization's account, where a caller hands them an organization that takes dues.
//!
//! A member share (ADR348 R6) is a few households of a household group at a workplace that are an organization's
//! members while the rest of the group is not. The share decides PF5 apart from the rest, on its own hours and its
//! part of the group's cash; its fund pays it alone; its hours withheld are ordered exactly, in hours; and its dues
//! are a share of the pay of its own hours.

use super::weighings::{self, GoesWithout, HouseholdWeighing, PayFightError, StockCover, Stoppage};
use crate::{
    AccountId, CircuitAccounting, CompanyId, FinalDemandPrincipalId, FundPaymentOrder,
    FundPaymentReceipt, IncomeReceipt, LaborCompensation, MaterialCircuitState,
    MemberLaborUseReceipt, MonetaryCircuit, OffTheJobOrder, OrganizationAccountId,
    OrganizationPaymentOrder, PeriodOrders, RateOrder, ShareDuesOrder, SiteId, StaffingMemberId,
    UnitId, WageShareOrder, WithheldHoursOrder, WithheldOrder, WithheldReceipt,
};
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

/// Designed (ADR323, PF5): a household that stops withholds all its people's hours at the workplace.
pub const STOPPAGE_SHARE_BPS: u16 = 10_000;

/// Designed (ADR323, PF3; the Director's ruling of 2026-12-10, "members pay dues"): the share of its pay a member
/// household pays its organization each period, in basis points: 200, two percent. It is a designed number, not
/// a measured one: unions in the United States charge their members between one and two percent of pay, and the
/// United Auto Workers' two and a half hours of pay a month is 1.44%. The close takes it from the household's
/// wages of the period net of the wage tax to come, when wages are paid; a period with no pay owes nothing.
pub const MEMBER_DUES_BPS: u16 = 200;

/// An organization that takes dues (PF3): each of its member households pays it `share_bps` of its pay of each
/// period, as a share of wages among the orders of that period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberDues {
    /// The organization paid.
    pub organization: OrganizationAccountId,
    /// Its member households.
    pub members: BTreeSet<FinalDemandPrincipalId>,
    /// The share of a member's pay, in basis points, 1 to `10_000`.
    pub share_bps: u16,
}

/// The experiment switch of the weighings (`[economy_adjustment] pay_fight_weighings`): `Off` decides nothing and
/// writes no order, so a game without it keeps its bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PayFightWeighings {
    /// Nothing is weighed.
    #[default]
    Off,
    /// PF5 and PF7 decide at each close.
    On,
}

/// What an organization has put to the people of one workplace for the next period (PF10): a call to stop and what
/// is asked, in steps of pay above the rate the workplace paid when the call was first put. The organizer's strike
/// order supplies it; the call itself carries no figure but the steps (ADR234).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StrikeCall {
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit of hours, whose rate is asked to rise.
    pub unit_id: UnitId,
    /// The steps of pay asked (`weighings::national_pay_step` of the rate), at least one.
    pub asked_steps: u16,
}

/// The fund behind a call (PF3, PF10): the organization that put the call pays strike pay from its own account to
/// its member households whose people there stop. The pay is the pay a household gives up, its people's hours on
/// the rolls at their rate, while the money lasts; households are paid in increasing order of their ids, and the
/// last one paid gets what is left.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StrikeFund {
    /// The workplace of the call.
    pub site_id: SiteId,
    /// Its unit of hours.
    pub unit_id: UnitId,
    /// The organization that pays.
    pub organization: OrganizationAccountId,
    /// Its member households.
    pub members: BTreeSet<FinalDemandPrincipalId>,
}

/// A member share (ADR348 R6): `households` of a household group's people paid a wage at a workplace and unit that
/// are members of an organization, each one worker there, while the rest of the group is not. Where a call stands
/// there the share decides PF5 apart from the rest, and its organization's fund pays it alone; its dues are a share
/// of the pay of its own hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemberShare {
    /// The organization the share's households are members of.
    pub organization: OrganizationAccountId,
    /// The household group.
    pub household: FinalDemandPrincipalId,
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit of hours.
    pub unit_id: UnitId,
    /// The share's households, at least one: one worker each at the workplace.
    pub households: u64,
    /// The group's households, which its cash is split over by households; where the share holds more, the
    /// share's count is the whole.
    pub group_households: u64,
    /// The share's hours on the rolls there in the next period: its workers' at their hours a person, never more
    /// than its group's own there.
    pub hours: u64,
    /// The part of `hours` whose pay owes the organization dues: the hours of the share's households that no force
    /// holds in the next period (the Director's ruling of 2026-12-16), never more than `hours`.
    pub dues_hours: u64,
}

/// What organizations put to one close's weighings (PF3, PF10; ADR348).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PayFightAsked<'a> {
    /// The calls standing, in increasing order of workplace and unit.
    pub calls: &'a [StrikeCall],
    /// The fund behind each call that has one, in the same order, one for a call at most.
    pub funds: &'a [StrikeFund],
    /// The dues taken, in increasing order of organization.
    pub dues: &'a [MemberDues],
    /// What organizations decided this period to pay accounts that are not a household's (PER-385: bail to the
    /// county), in increasing order of organization and payee: paid at the next opening, before strike pay.
    pub payments: &'a [OrganizationPaymentOrder],
    /// The member shares, in increasing order of household, workplace and unit.
    pub shares: &'a [MemberShare],
    /// Those organizations feed off the job next period (ADR505), in increasing order of organization and member:
    /// their keep is paid at the opening, before strike pay, and their hours are nobody's to withhold.
    pub off_the_job: &'a [OffTheJobOrder],
}

/// Who answers for a workplace (PF7): the company that owns it or, where none does, its own owners.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Employer {
    /// The company with the largest claim on the workplace (the smaller id on a tie).
    Company(CompanyId),
    /// The workplace's owners, whoever they are.
    Owners(SiteId),
}

/// What is asked at one workplace, fixed when the call is first put.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ask {
    /// The rate when the call was first put.
    pub rate_before: Currency,
    /// The rate asked.
    pub asked_rate: Currency,
    /// The hours the ask is priced on: the mean waged hours the workplace and unit worked over the workplace's last
    /// thirteen unstruck periods, as of the close the call was first put at (PF7, amended by ADR349 R11).
    pub hours_before: u64,
    /// The first period the call stands for.
    pub since: u64,
}

impl Ask {
    /// A year of what is asked: the rise on the hours the ask is priced on (PF7).
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn year(&self) -> Result<Currency, PayFightError> {
        let rise = self
            .asked_rate
            .checked_sub(self.rate_before)
            .map_err(overflow)?;
        weighings::year_of_ask(rise, self.hours_before)
    }
}

/// An amount of one period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Dated {
    pub(super) period: u64,
    pub(super) amount: Currency,
}

/// One workplace's own receipts (PF7): its profit in each of the last periods in which no hours were withheld
/// there, oldest first, and what each struck period within the year cost its employer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct SiteLedger {
    pub(super) unstruck: Vec<Currency>,
    pub(super) counts: Vec<Dated>,
}

/// A member share's own count (ADR348 R6): the hours the weighings ordered it to withhold in the period they
/// ordered, so the close's hours withheld are told apart from the rest of its group's, and what its periods out
/// cost it within the year. The count is the share's, whichever of the group's households it holds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct ShareLedger {
    pub(super) out_hours: u64,
    pub(super) costs: Vec<Dated>,
}

/// What the weighings keep between periods. Not engine state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PayFightBook {
    pub(super) sites: BTreeMap<SiteId, SiteLedger>,
    pub(super) asks: BTreeMap<(SiteId, UnitId), Ask>,
    /// The hours each workplace and unit's waged people worked in each of the workplace's unstruck periods its
    /// ledger keeps, oldest first and one for each of them (ADR349 R11): the periods L is the mean of, whose mean a
    /// call put there fixes its ask on. A workplace and unit where they worked none in any of them has no row.
    pub(super) worked: BTreeMap<(SiteId, UnitId), Vec<u64>>,
    pub(super) households: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), Vec<Dated>>,
    pub(super) shares: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), ShareLedger>,
}

impl SiteLedger {
    /// PF7's count of one struck period: what `period`, making `profit`, cost the employer
    /// ([`weighings::struck_period_cost`] on the workplace's unstruck periods), kept where it cost anything. The
    /// struck close counts the profit its receipts state; the forecast counts, by this same code, the profit its
    /// premise 3 sets (ADR349 R5).
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(super) fn count_struck(
        &mut self,
        period: u64,
        profit: Currency,
    ) -> Result<(), PayFightError> {
        let cost = weighings::struck_period_cost(&self.unstruck, profit)?;
        if cost > Currency::from_micro_units(0) {
            self.counts.push(Dated {
                period,
                amount: cost,
            });
        }
        Ok(())
    }
}

impl PayFightBook {
    /// What is asked at each workplace and unit with a call standing.
    #[must_use]
    pub const fn asks(&self) -> &BTreeMap<(SiteId, UnitId), Ask> {
        &self.asks
    }

    /// Whether the last close's weighings sent the member share of `household` at `site` and `unit` out in the period
    /// that opens: its own hours, told apart from the rest of its group's (ADR348 R6).
    #[must_use]
    pub fn share_is_out(
        &self,
        household: FinalDemandPrincipalId,
        site: SiteId,
        unit: UnitId,
    ) -> bool {
        self.shares
            .get(&(household, site, unit))
            .is_some_and(|share| share.out_hours > 0)
    }

    /// The hours a call put at `site` and `unit` fixes its ask on (PF7 as ADR349 R11 amends it, the Director's
    /// ruling of 2026-12-14): the mean of the hours its waged people worked there in each of the workplace's last
    /// thirteen unstruck periods, the periods L is the mean of, as of the last close, rounded up to the hour. None
    /// where the workplace has no unstruck period kept, or its waged people there worked no hours in any of them:
    /// there is then no year of the ask to weigh, and no call there is priced.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn hours_before(&self, site: SiteId, unit: UnitId) -> Result<Option<u64>, PayFightError> {
        match self.worked.get(&(site, unit)) {
            Some(hours) => weighings::mean_hours(hours),
            None => Ok(None),
        }
    }

    /// The hours a call put at `site` and `unit` in the period that opens will fix its ask on at that period's close,
    /// with `on_the_rolls` hours on the rolls there (ADR349 R14): [`Self::hours_before`] once the period's own hours
    /// have joined it and the oldest have left. A workplace that has just begun to hire counts more of its hours at
    /// each close, so an ask read at the last close would come out below the one its employer weighs. The waged
    /// people cannot work more hours than they have on the rolls, so the ask fixed is never above this one. Where a
    /// call stands at the workplace its people may be out in the period, whose hours then do not join: the greater
    /// of the two. None where [`Self::hours_before`] has none.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(super) fn hours_at_the_call(
        &self,
        site: SiteId,
        unit: UnitId,
        on_the_rolls: u64,
    ) -> Result<Option<u64>, PayFightError> {
        let Some(before) = self.hours_before(site, unit)? else {
            return Ok(None);
        };
        let mut hours = self.worked.get(&(site, unit)).cloned().unwrap_or_default();
        hours.push(on_the_rolls);
        let year = usize::try_from(weighings::YEAR_PERIODS).map_err(overflow)?;
        let extra = hours.len().saturating_sub(year);
        hours.drain(..extra);
        let joined = weighings::mean_hours(&hours)?.unwrap_or(0);
        let stands = self.asks.keys().any(|(at, _)| *at == site);
        // Nobody on the rolls through the whole year: there is nothing left to price an ask on.
        let fixed = if stands { joined.max(before) } else { joined };
        Ok(Some(fixed).filter(|hours| *hours > 0))
    }

    /// What stoppages at `site` have cost its employer within the year counted to `period`: the workplace's own
    /// profit lost in each struck period (PF7).
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn employer_count(&self, site: SiteId, period: u64) -> Result<Currency, PayFightError> {
        let rows = self
            .sites
            .get(&site)
            .map_or(&[][..], |ledger| ledger.counts.as_slice());
        within_year(rows, period)
    }

    /// The book's entries at one workplace and unit, with no ask: the workplace's own ledger, and each
    /// household's and each member share's count there. The weighings of a call at that workplace read and
    /// write nothing else of the book, so a forecast runs on these alone (ADR349 R5).
    pub(super) fn at(&self, site: SiteId, unit: UnitId) -> Self {
        let here = |key: &(FinalDemandPrincipalId, SiteId, UnitId)| (key.1, key.2) == (site, unit);
        Self {
            sites: self
                .sites
                .get(&site)
                .map(|ledger| BTreeMap::from([(site, ledger.clone())]))
                .unwrap_or_default(),
            asks: BTreeMap::new(),
            worked: self
                .worked
                .get(&(site, unit))
                .map(|hours| BTreeMap::from([((site, unit), hours.clone())]))
                .unwrap_or_default(),
            households: self
                .households
                .iter()
                .filter(|(key, _)| here(key))
                .map(|(key, rows)| (*key, rows.clone()))
                .collect(),
            shares: self
                .shares
                .iter()
                .filter(|(key, _)| here(key))
                .map(|(key, ledger)| (*key, ledger.clone()))
                .collect(),
        }
    }
}

/// A closed period as the weighings read it: its receipts, and the state after it (the next period's opening).
#[derive(Clone, Copy, Debug)]
pub struct PayFightReading<'a> {
    /// The period closed.
    pub period: u64,
    /// The state after the close.
    pub state: &'a MaterialCircuitState,
    /// Each account's income of the period; PF7 reads each workplace's own.
    pub income: &'a [IncomeReceipt],
    /// Each member's hours and pay.
    pub member_labor_use: &'a [MemberLaborUseReceipt],
    /// The hours withheld by order.
    pub withheld: &'a [WithheldReceipt],
    /// What funds paid households by order.
    pub fund_payments: &'a [FundPaymentReceipt],
    /// The wear of each workplace's machines in the period.
    pub wear: &'a [(SiteId, Currency)],
    /// What each maker sold in the period from goods made before it, against what it meant to make in it.
    pub sold_from_stock: &'a [(SiteId, StockCover)],
}

/// An employer gave way (PF7): the cause of the rate order it writes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GaveWay {
    /// The closed period it gave way at.
    pub period: u64,
    /// Who gave way.
    pub employer: Employer,
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit.
    pub unit_id: UnitId,
    /// What stoppages there cost it within the year.
    pub count: Currency,
    /// A year of what is asked.
    pub year_of_ask: Currency,
    /// The rate it pays from the next period.
    pub rate: Currency,
}

/// An employer refused what is asked (PF7): stoppages there cost it no more than a year of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Refused {
    /// The closed period it refused at.
    pub period: u64,
    /// Who refused.
    pub employer: Employer,
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit.
    pub unit_id: UnitId,
    /// What stoppages there cost it within the year.
    pub count: Currency,
    /// A year of what is asked.
    pub year_of_ask: Currency,
}

/// A household's decision for the next period at one workplace where something is asked (PF5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HouseholdDecision {
    /// The period it decides for.
    pub period: u64,
    /// The household.
    pub household: FinalDemandPrincipalId,
    /// The households of the member share that decided (ADR348 R6); none for a group deciding whole, or for the
    /// rest of a group with a share.
    pub members: Option<u64>,
    /// The workplace.
    pub site_id: SiteId,
    /// Its unit.
    pub unit_id: UnitId,
    /// What it does.
    pub stoppage: Stoppage,
    /// What a fund pays it in that period for the hours it withholds: nothing where it works.
    pub fund_pay: Currency,
    /// What stoppages there have cost it within the year.
    pub cost_within_year: Currency,
    /// A year of what is asked on its own hours.
    pub year_of_ask: Currency,
}

/// What the weighings of one close decided.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Weighed {
    /// The book after them.
    pub book: PayFightBook,
    /// The orders of the next period: `None` when nothing is ordered.
    pub orders: Option<PeriodOrders>,
    /// Each employer that gave way, in workplace order.
    pub gave_way: Vec<GaveWay>,
    /// Each employer that refused, in workplace order.
    pub refused: Vec<Refused>,
    /// Each household's decision, in workplace and household order.
    pub decisions: Vec<HouseholdDecision>,
}

fn overflow<E>(_: E) -> PayFightError {
    PayFightError::Arithmetic
}

pub(super) fn add(left: Currency, right: Currency) -> Result<Currency, PayFightError> {
    left.checked_add(right).map_err(overflow)
}

pub(super) fn times(rate: Currency, hours: u64) -> Result<Currency, PayFightError> {
    rate.micro_units()
        .checked_mul(i128::from(hours))
        .map(Currency::from_micro_units)
        .ok_or(PayFightError::Arithmetic)
}

/// The sum of the amounts dated within the year that ends at `period`.
fn within_year(rows: &[Dated], period: u64) -> Result<Currency, PayFightError> {
    let mut total = Currency::from_micro_units(0);
    for row in rows {
        if in_year(row.period, period) {
            total = add(total, row.amount)?;
        }
    }
    Ok(total)
}

/// Whether `dated` is within the year that ends at `period`: one of its last `YEAR_PERIODS` periods.
const fn in_year(dated: u64, period: u64) -> bool {
    dated.saturating_add(weighings::YEAR_PERIODS) > period
}

/// Who answers for each workplace of an economy, read from its register of shares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Employers {
    /// The company with the most shares of each workplace a company claims, the smaller id on a tie.
    companies: BTreeMap<SiteId, CompanyId>,
}

impl Employers {
    /// The employers of `economy`.
    #[must_use]
    pub fn of(economy: &MonetaryCircuit) -> Self {
        Self {
            companies: companies(economy),
        }
    }

    /// Who answers for `site`.
    #[must_use]
    pub fn at(&self, site: SiteId) -> Employer {
        self.companies
            .get(&site)
            .map_or(Employer::Owners(site), |company| {
                Employer::Company(*company)
            })
    }
}

/// The employer of each workplace a company claims: the company with the most shares, the smaller id on a tie.
fn companies(economy: &MonetaryCircuit) -> BTreeMap<SiteId, CompanyId> {
    let mut best: BTreeMap<SiteId, (u64, CompanyId)> = BTreeMap::new();
    for claim in &economy.financial.ownership {
        let AccountId::Company(company) = claim.beneficiary else {
            continue;
        };
        let better = best
            .get(&claim.issuer_site_id)
            .is_none_or(|(shares, held)| {
                claim.shares > *shares || (claim.shares == *shares && company < *held)
            });
        if better {
            best.insert(claim.issuer_site_id, (claim.shares, company));
        }
    }
    best.into_iter()
        .map(|(site, (_, company))| (site, company))
        .collect()
}

/// Refuse calls out of the order of their workplace and unit, two at one place, or a call that asks nothing.
fn validate_calls(calls: &[StrikeCall]) -> Result<(), PayFightError> {
    if calls
        .windows(2)
        .any(|pair| (pair[0].site_id, pair[0].unit_id) >= (pair[1].site_id, pair[1].unit_id))
        || calls.iter().any(|call| call.asked_steps == 0)
    {
        return Err(PayFightError::Calls);
    }
    Ok(())
}

/// The weighings of one close: PF7 for each workplace with hours withheld in the closed period, then PF5 for each
/// household with people where one of `asked.calls` stands (in increasing order of workplace and unit), each member
/// share apart from the rest of its group. Each of `asked.funds` (in the same order, one for a call at most) pays
/// strike pay to its members who stop (PF3), as payments from a fund among the orders. Each of `asked.dues` (in
/// increasing order of organization) has its member households, and its member shares that work, pay it their
/// share of the next period's pay, as shares of wages among the orders. `asked.payments` are written among the
/// next period's orders; the close makes them before any payment from a fund, and each fund's strike pay has only
/// what its organization holds after them. The hours of those in `asked.off_the_job` are nobody's to withhold, and the
/// keep they are fed is paid with those payments. `Off` returns the book as it was and no order.
///
/// # Errors
/// `Period` for a state that is not the one after the period closed; `NotMonetary` for a state without money;
/// `Calls` for calls out of order or asking no step; `Funds` for funds out of order, or one with no call or whose
/// organization has no account, and for payments out of order, not positive, from an organization with no account,
/// or summing past what it holds; `Dues` for dues out of order, a share outside 1 to `10_000` or an organization
/// with no account; `Shares` for member shares out of order, empty, of an organization with no account, of a
/// household that is also a whole member of its dues, or holding more hours than their group; `NoWage` for a call
/// at a workplace and unit that pays no wage; `Arithmetic` on overflow.
pub fn weigh(
    book: &PayFightBook,
    switch: PayFightWeighings,
    closed: &PayFightReading<'_>,
    asked: &PayFightAsked<'_>,
) -> Result<Weighed, PayFightError> {
    let mut book = book.clone();
    if switch == PayFightWeighings::Off {
        return Ok(Weighed {
            book,
            orders: None,
            gave_way: Vec::new(),
            refused: Vec::new(),
            decisions: Vec::new(),
        });
    }
    let calls = asked.calls;
    validate_calls(calls)?;
    if closed.period.checked_add(1) != Some(closed.state.period) {
        return Err(PayFightError::Period);
    }
    let CircuitAccounting::Monetary(economy) = &closed.state.accounting else {
        return Err(PayFightError::NotMonetary);
    };
    let mut fund_money = fund_money(economy, calls, asked.funds)?;
    spend_payments(economy, asked.payments, asked.off_the_job, &mut fund_money)?;
    let mut wage_shares = wage_shares(closed.state, economy, asked.dues)?;
    let shares = member_shares(economy, asked)?;
    let rates: BTreeMap<StaffingMemberId, (UnitId, Currency)> = closed
        .member_labor_use
        .iter()
        .map(|row| (row.member_id, (row.unit_id, row.compensation.wage_rate())))
        .collect();
    count_households(&mut book, closed, &rates)?;
    let struck = count_sites(&mut book, closed)?;
    count_worked(&mut book, closed, &struck)?;
    let Answers {
        orders: rate_orders,
        gave_way,
        refused,
    } = answer_calls(&mut book, closed.period, &Employers::of(economy), &struck)?;
    let won: BTreeSet<(SiteId, UnitId)> = gave_way
        .iter()
        .map(|row| (row.site_id, row.unit_id))
        .collect();
    put_calls(&mut book, closed, economy, calls, &won)?;
    let next = closed.state.period;
    let Decided {
        withheld,
        withheld_hours,
        fund_payments,
        decisions,
        ..
    } = decide_households(
        &mut book,
        economy,
        &hours_on_the_job(economy, next, asked.off_the_job)?,
        next,
        &StrikeFunds {
            funds: asked.funds,
            money: fund_money,
        },
        &shares,
    )?;
    let share_dues = share_dues(economy, asked.dues, &shares, &decisions)?;
    wage_shares.retain(|order| {
        !share_dues
            .iter()
            .any(|row| (row.payer, row.organization) == (order.payer, order.organization))
    });
    for rows in book.households.values_mut() {
        rows.retain(|row| in_year(row.period, next));
    }
    book.households.retain(|_, rows| !rows.is_empty());
    for ledger in book.shares.values_mut() {
        ledger.costs.retain(|row| in_year(row.period, next));
    }
    book.shares
        .retain(|_, ledger| ledger.out_hours > 0 || !ledger.costs.is_empty());
    let ordered = !rate_orders.is_empty()
        || !withheld.is_empty()
        || !withheld_hours.is_empty()
        || !wage_shares.is_empty()
        || !share_dues.is_empty()
        || !asked.payments.is_empty()
        || !asked.off_the_job.is_empty();
    let orders = ordered.then(|| PeriodOrders {
        rates: rate_orders,
        withheld,
        fund_payments,
        wage_shares,
        organization_payments: asked.payments.to_vec(),
        withheld_hours,
        share_dues,
        off_the_job: asked.off_the_job.to_vec(),
        ..PeriodOrders::none(next)
    });
    Ok(Weighed {
        book,
        orders,
        gave_way,
        refused,
        decisions,
    })
}

/// The member shares by household, workplace and unit (ADR348 R6).
///
/// # Errors
/// `Shares` for shares out of order, holding no household, owing dues on more than their hours, of an organization
/// with no account in the book, or of a
/// household that pays the same organization dues as a whole member.
fn member_shares(
    economy: &MonetaryCircuit,
    asked: &PayFightAsked<'_>,
) -> Result<BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), MemberShare>, PayFightError> {
    let key = |share: &MemberShare| (share.household, share.site_id, share.unit_id);
    let ordered = asked
        .shares
        .windows(2)
        .all(|pair| key(&pair[0]) < key(&pair[1]));
    let whole = |share: &MemberShare| {
        asked.dues.iter().any(|dues| {
            dues.organization == share.organization && dues.members.contains(&share.household)
        })
    };
    let valid = asked.shares.iter().all(|share| {
        share.households > 0
            && share.dues_hours <= share.hours
            && !whole(share)
            && economy
                .book
                .cash(AccountId::Organization(share.organization))
                .is_ok()
    });
    if !ordered || !valid {
        return Err(PayFightError::Shares);
    }
    Ok(asked
        .shares
        .iter()
        .map(|share| (key(share), *share))
        .collect())
}

/// The dues of the next period (PF3): for each organization that takes them, a share of wages from each of its
/// member households that the state after the close still holds, in order of household and organization. The
/// close takes the share when it pays the period's wages; a household that is out has no pay and owes nothing.
///
/// # Errors
/// `Dues` for dues out of order of organization, a share outside 1 to `10_000`, or an organization with no account
/// in the book.
fn wage_shares(
    state: &MaterialCircuitState,
    economy: &MonetaryCircuit,
    dues: &[MemberDues],
) -> Result<Vec<WageShareOrder>, PayFightError> {
    let ordered = dues
        .windows(2)
        .all(|pair| pair[0].organization < pair[1].organization);
    let shares = dues.iter().all(|row| (1..=10_000).contains(&row.share_bps));
    let accounts = dues.iter().all(|row| {
        economy
            .book
            .cash(AccountId::Organization(row.organization))
            .is_ok()
    });
    if !ordered || !shares || !accounts {
        return Err(PayFightError::Dues);
    }
    let households: BTreeSet<FinalDemandPrincipalId> = state
        .final_demand_principals
        .iter()
        .map(|principal| principal.id)
        .collect();
    let mut orders: Vec<WageShareOrder> = dues
        .iter()
        .flat_map(|row| {
            row.members
                .iter()
                .filter(|member| households.contains(member))
                .map(|member| WageShareOrder {
                    payer: *member,
                    organization: row.organization,
                    share_bps: row.share_bps,
                })
        })
        .collect();
    orders.sort_by_key(|order| (order.payer, order.organization));
    Ok(orders)
}

/// Take each organization's own payments of the next period, and the keep of those it feeds off the job (ADR505), out
/// of what its fund has for strike pay: they are made first.
///
/// # Errors
/// `Funds` for payments out of order of organization and payee, or of organization and member, not positive, from an
/// organization with no account in the book, or summing past its cash.
fn spend_payments(
    economy: &MonetaryCircuit,
    payments: &[OrganizationPaymentOrder],
    off_the_job: &[OffTheJobOrder],
    fund_money: &mut BTreeMap<OrganizationAccountId, Currency>,
) -> Result<(), PayFightError> {
    let ordered = payments
        .windows(2)
        .all(|pair| (pair[0].organization, pair[0].payee) < (pair[1].organization, pair[1].payee))
        && off_the_job.windows(2).all(|pair| {
            (pair[0].organization, pair[0].person) < (pair[1].organization, pair[1].person)
        });
    let refused = payments.iter().any(|row| row.amount.micro_units() <= 0)
        || off_the_job.iter().any(|row| row.keep.micro_units() < 0);
    if !ordered || refused {
        return Err(PayFightError::Funds);
    }
    let paid = payments
        .iter()
        .map(|row| (row.organization, row.amount))
        .chain(off_the_job.iter().map(|row| (row.organization, row.keep)));
    let mut spent: BTreeMap<OrganizationAccountId, Currency> = BTreeMap::new();
    for (organization, amount) in paid {
        let sum = spent
            .entry(organization)
            .or_insert(Currency::from_micro_units(0));
        *sum = add(*sum, amount)?;
    }
    for (organization, sum) in spent {
        let cash = economy
            .book
            .cash(AccountId::Organization(organization))
            .map_err(|_| PayFightError::Funds)?;
        let left = cash.checked_sub(sum).map_err(overflow)?;
        if left.micro_units() < 0 {
            return Err(PayFightError::Funds);
        }
        if let Some(money) = fund_money.get_mut(&organization) {
            *money = left;
        }
    }
    Ok(())
}

/// The money each fund's organization holds as the next period opens, which is all its strike pay of that period
/// can come to.
///
/// # Errors
/// `Funds` for funds out of order of workplace and unit, a fund where no call stands, or an organization with no
/// account in the book.
fn fund_money(
    economy: &MonetaryCircuit,
    calls: &[StrikeCall],
    funds: &[StrikeFund],
) -> Result<BTreeMap<OrganizationAccountId, Currency>, PayFightError> {
    let ordered = funds
        .windows(2)
        .all(|pair| (pair[0].site_id, pair[0].unit_id) < (pair[1].site_id, pair[1].unit_id));
    let called = funds.iter().all(|fund| {
        calls
            .iter()
            .any(|call| (call.site_id, call.unit_id) == (fund.site_id, fund.unit_id))
    });
    if !ordered || !called {
        return Err(PayFightError::Funds);
    }
    let mut money = BTreeMap::new();
    for fund in funds {
        let cash = economy
            .book
            .cash(AccountId::Organization(fund.organization))
            .map_err(|_| PayFightError::Funds)?;
        money.insert(fund.organization, cash.max(Currency::from_micro_units(0)));
    }
    Ok(money)
}

/// PF5's count: each household's pay given up at a workplace in the closed period, its people's hours withheld
/// at their rate, less what funds paid it in the period and never less than nothing. A household struck at
/// several workplaces sets what funds paid it against them in increasing order of workplace and unit. A period
/// that cost it nothing is not kept.
///
/// Where a member share was ordered out (ADR348 R6), the hours it was ordered are the share's and the rest of the
/// hours withheld are its group's: the pay given up is split by those hours, and what funds paid the household,
/// which pay members only, is set against the share's first.
fn count_households(
    book: &mut PayFightBook,
    closed: &PayFightReading<'_>,
    rates: &BTreeMap<StaffingMemberId, (UnitId, Currency)>,
) -> Result<(), PayFightError> {
    let nothing = Currency::from_micro_units(0);
    let mut given_up: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), (Currency, u64)> =
        BTreeMap::new();
    for row in closed.withheld {
        if row.withheld_hours == 0 {
            continue;
        }
        let Some((unit, rate)) = rates.get(&row.member_id) else {
            continue;
        };
        let cost = times(*rate, row.withheld_hours)?;
        let sum = given_up
            .entry((row.payee, row.site_id, *unit))
            .or_insert((nothing, 0));
        sum.0 = add(sum.0, cost)?;
        sum.1 = sum
            .1
            .checked_add(row.withheld_hours)
            .ok_or(PayFightError::Arithmetic)?;
    }
    let mut paid: BTreeMap<FinalDemandPrincipalId, Currency> = BTreeMap::new();
    for row in closed.fund_payments {
        let sum = paid.entry(row.order.household).or_insert(nothing);
        *sum = add(*sum, row.order.amount)?;
    }
    record_costs(book, closed.period, given_up, paid)
}

/// What each household's pay given up at a workplace in `period` cost it (PF5's count): `given_up` holds, by
/// household, workplace and unit, the pay its people's hours withheld there would have earned and those hours;
/// `paid` what funds paid each household in the period. In increasing order of workplace and unit, what funds
/// paid a household is set first against its member share's part (ADR348 R6), then against the rest of its
/// group's. A period that cost a decider nothing is not kept.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn record_costs(
    book: &mut PayFightBook,
    period: u64,
    given_up: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), (Currency, u64)>,
    mut paid: BTreeMap<FinalDemandPrincipalId, Currency>,
) -> Result<(), PayFightError> {
    let nothing = Currency::from_micro_units(0);
    for (key, (pay, hours)) in given_up {
        let share_out = book
            .shares
            .get(&key)
            .map_or(0, |ledger| ledger.out_hours.min(hours));
        let share_pay = part(pay, share_out, hours)?;
        let rest_pay = pay.checked_sub(share_pay).map_err(overflow)?;
        let left = paid.entry(key.0).or_insert(nothing);
        if let Some(cost) = uncovered(share_pay, left)? {
            book.shares.entry(key).or_default().costs.push(Dated {
                period,
                amount: cost,
            });
        }
        if let Some(cost) = uncovered(rest_pay, left)? {
            book.households.entry(key).or_default().push(Dated {
                period,
                amount: cost,
            });
        }
    }
    Ok(())
}

/// `floor(amount * of / whole)`, nothing where `whole` is nothing.
///
/// # Errors
/// `Arithmetic` on overflow.
fn part(amount: Currency, of: u64, whole: u64) -> Result<Currency, PayFightError> {
    if whole == 0 {
        return Ok(Currency::from_micro_units(0));
    }
    amount
        .micro_units()
        .checked_mul(i128::from(of))
        .map(|product| product.div_euclid(i128::from(whole)))
        .map(Currency::from_micro_units)
        .ok_or(PayFightError::Arithmetic)
}

/// What of `pay` the money `left` does not cover, which it spends; none when it covers all of it.
///
/// # Errors
/// `Arithmetic` on overflow.
fn uncovered(pay: Currency, left: &mut Currency) -> Result<Option<Currency>, PayFightError> {
    let nothing = Currency::from_micro_units(0);
    let covered = pay.min(*left).max(nothing);
    *left = left.checked_sub(covered).map_err(overflow)?;
    let cost = pay.checked_sub(covered).map_err(overflow)?;
    Ok((cost > nothing).then_some(cost))
}

/// PF7's count, workplace by workplace: its own profit of the closed period, its sales less the costs consumed
/// in making them (the wages and inputs of what it sold, and its other running costs), as its income statement
/// states them. A period with no hours withheld there is kept as one of its unstruck periods, the last thirteen.
/// A period with hours withheld there is read as a struck period's cost: the mean of its unstruck periods' profit
/// less its profit in this one, never less than nothing, added to its count. A workplace that pays its owners
/// nothing is counted the same: what a stoppage costs is the profit it stops, paid out or not. Where its owners
/// work too, the profit their own hours keep making is already in the struck period's profit, so the fall is the
/// waged hours' part alone and is counted whole, as the Director's card of 2026-12-15 has it ("count the actual
/// profit drop"); parting it again by hours on the rolls counted the owners' work twice (ADR363 director question
/// R3.3, settled 2026-12-17). Returns the struck workplaces.
fn count_sites(
    book: &mut PayFightBook,
    closed: &PayFightReading<'_>,
) -> Result<BTreeSet<SiteId>, PayFightError> {
    let nothing = Currency::from_micro_units(0);
    let year = usize::try_from(weighings::YEAR_PERIODS).map_err(overflow)?;
    let mut profits: BTreeMap<SiteId, Currency> = BTreeMap::new();
    for row in closed.income {
        if let AccountId::Site(site) = row.account {
            profits.insert(site, row.statement.operating_income().map_err(overflow)?);
        }
    }
    let struck: BTreeSet<SiteId> = closed
        .withheld
        .iter()
        .filter(|row| row.withheld_hours > 0)
        .map(|row| row.site_id)
        .collect();
    let mut sites: BTreeSet<SiteId> = book.sites.keys().copied().collect();
    sites.extend(profits.keys().copied());
    sites.extend(struck.iter().copied());
    for site in sites {
        let ledger = book.sites.entry(site).or_default();
        let profit = profits.get(&site).copied().unwrap_or(nothing);
        if struck.contains(&site) {
            let profit = stopped_profit(closed, site, &ledger.unstruck)?;
            ledger.count_struck(closed.period, profit)?;
        } else {
            ledger.unstruck.push(profit);
            let extra = ledger.unstruck.len().saturating_sub(year);
            ledger.unstruck.drain(..extra);
        }
        ledger
            .counts
            .retain(|row| in_year(row.period, closed.period));
    }
    Ok(struck)
}

/// The profit a struck period would have made at `site` had nothing but the hours withheld been different from its
/// unstruck periods: the usual profit less the part those hours make of it and of its machines' wear, by the hours
/// withheld among all the hours there in the period, and the usual profit on what it sold from goods made before
/// it. It is the forecast's own code (premise 3) on the hours and the goods of the period, so the count is what the
/// walkout stopped and nothing else that moved the workplace's profit.
///
/// # Errors
/// `Arithmetic` on overflow.
fn stopped_profit(
    closed: &PayFightReading<'_>,
    site: SiteId,
    unstruck: &[Currency],
) -> Result<Currency, PayFightError> {
    let hours = |mut rows: Box<dyn Iterator<Item = u64> + '_>| {
        rows.try_fold(0_u64, u64::checked_add)
            .ok_or(PayFightError::Arithmetic)
    };
    let withheld = hours(Box::new(
        closed
            .withheld
            .iter()
            .filter(|row| row.site_id == site)
            .map(|row| row.withheld_hours),
    ))?;
    let worked = hours(Box::new(
        closed
            .member_labor_use
            .iter()
            .filter(|row| row.site_id == site)
            .map(|row| row.attended_hours),
    ))?;
    let all = withheld
        .checked_add(worked)
        .ok_or(PayFightError::Arithmetic)?;
    let wear = closed
        .wear
        .iter()
        .filter(|(at, _)| *at == site)
        .try_fold(Currency::from_micro_units(0), |sum, (_, wear)| {
            add(sum, *wear)
        })?;
    // With nobody at work, whatever the workplace bought for the period and could not use is lost with the wear.
    let idle = if worked == 0 {
        closed
            .income
            .iter()
            .filter(|row| row.account == AccountId::Site(site))
            .map(|row| row.statement.unused_service_expense)
            .fold(wear, Currency::max)
    } else {
        wear
    };
    let from_stock = closed
        .sold_from_stock
        .iter()
        .filter(|(at, _)| *at == site)
        .map(|(_, cover)| cover.0)
        .min()
        .unwrap_or(0);
    let stopped = weighings::full_stoppage_profit(unstruck, idle, withheld, all)?;
    let covered = from_stock.min(weighings::waged_product(withheld, all)?);
    weighings::profit_from_stock(stopped, weighings::usual_profit(unstruck)?, covered)
}

/// PF7's base of what is asked (ADR349 R11): at each workplace with no hours withheld in the closed period, the
/// hours its waged people worked there in it, unit by unit, join the hours of its earlier unstruck periods, one for
/// each period its ledger keeps, so a unit that worked none in it adds nothing worked; the oldest leave with the
/// profits L reads. A workplace with hours withheld keeps its hours unchanged, so a call put after a stoppage asks
/// on the periods before it. Run after `count_sites`, which has kept the closed period's profit. Hours at a
/// workplace with no ledger, which made no income statement, are not kept: it has no unstruck period to price on.
///
/// # Errors
/// `Arithmetic` where a workplace's hours pass `u64`.
fn count_worked(
    book: &mut PayFightBook,
    closed: &PayFightReading<'_>,
    struck: &BTreeSet<SiteId>,
) -> Result<(), PayFightError> {
    let mut worked: BTreeMap<(SiteId, UnitId), u64> = BTreeMap::new();
    for row in closed.member_labor_use.iter().filter(|row| {
        !struck.contains(&row.site_id) && matches!(row.compensation, LaborCompensation::Wage(_))
    }) {
        let hours = worked.entry((row.site_id, row.unit_id)).or_insert(0);
        *hours = hours
            .checked_add(row.attended_hours)
            .ok_or(PayFightError::Arithmetic)?;
    }
    // Each workplace kept the closed period's profit, and its ledger holds this many unstruck periods now.
    let kept: BTreeMap<SiteId, usize> = book
        .sites
        .iter()
        .filter(|(site, _)| !struck.contains(site))
        .map(|(site, ledger)| (*site, ledger.unstruck.len()))
        .collect();
    for ((site, unit), rows) in &mut book.worked {
        if kept.contains_key(site) {
            // The hours worked there in the closed period: none where nobody worked.
            rows.push(worked.remove(&(*site, *unit)).unwrap_or(0));
        }
    }
    for ((site, unit), hours) in worked {
        if let Some(periods) = kept.get(&site) {
            if hours > 0 {
                // First worked in the closed period: nothing worked in the periods kept before it.
                let mut rows = vec![0; periods.saturating_sub(1)];
                rows.push(hours);
                book.worked.insert((site, unit), rows);
            }
        }
    }
    for ((site, _), rows) in &mut book.worked {
        if let Some(periods) = kept.get(site) {
            let extra = rows.len().saturating_sub(*periods);
            rows.drain(..extra);
        }
    }
    book.worked
        .retain(|_, rows| rows.iter().any(|hours| *hours > 0));
    Ok(())
}

/// What the employers answered at one close, each list in workplace order.
#[derive(Default)]
struct Answers {
    orders: Vec<RateOrder>,
    gave_way: Vec<GaveWay>,
    refused: Vec<Refused>,
}

/// PF7's answer: at each workplace struck in the closed period where a call stands, its employer gives way when
/// what stoppages there cost it within the year, the workplace's own lost profit, is more than a year of what is
/// asked, the rise on the hours the workplace worked in the period before the stoppage. Giving way is the rate
/// asked from the next period; both counts start again and the ask is closed. Otherwise the employer refuses, and
/// the ask stands.
fn answer_calls(
    book: &mut PayFightBook,
    period: u64,
    employers: &Employers,
    struck: &BTreeSet<SiteId>,
) -> Result<Answers, PayFightError> {
    let mut answers = Answers::default();
    let asks: Vec<((SiteId, UnitId), Ask)> = book.asks.iter().map(|(k, v)| (*k, *v)).collect();
    for ((site, unit), ask) in asks {
        if !struck.contains(&site) {
            continue;
        }
        let employer = employers.at(site);
        let count = book.employer_count(site, period)?;
        let year_of_ask = ask.year()?;
        if !weighings::employer_gives_way(count, year_of_ask) {
            answers.refused.push(Refused {
                period,
                employer,
                site_id: site,
                unit_id: unit,
                count,
                year_of_ask,
            });
            continue;
        }
        answers.orders.push(RateOrder {
            site_id: site,
            unit_id: unit,
            rate: ask.asked_rate,
        });
        answers.gave_way.push(GaveWay {
            period,
            employer,
            site_id: site,
            unit_id: unit,
            count,
            year_of_ask,
            rate: ask.asked_rate,
        });
        book.asks.remove(&(site, unit));
        if let Some(ledger) = book.sites.get_mut(&site) {
            ledger.counts.clear();
        }
        book.households
            .retain(|(_, held_site, held_unit), _| (*held_site, *held_unit) != (site, unit));
        book.shares
            .retain(|(_, held_site, held_unit), _| (*held_site, *held_unit) != (site, unit));
    }
    Ok(answers)
}

/// The calls for the next period: a call withdrawn closes its ask; a new call fixes what is asked, its steps on the
/// rate standing and the mean hours the workplace and unit worked over the workplace's last thirteen unstruck
/// periods (PF7 as ADR349 R11 amends it), the closed period among them where none were withheld. A call at a
/// workplace whose employer gave way at this close is not put again. A call where the book has no such hours is
/// not priced: no ask is fixed, so nobody is asked to stop, until a close gives it hours.
fn put_calls(
    book: &mut PayFightBook,
    closed: &PayFightReading<'_>,
    economy: &MonetaryCircuit,
    calls: &[StrikeCall],
    won: &BTreeSet<(SiteId, UnitId)>,
) -> Result<(), PayFightError> {
    let called: BTreeSet<(SiteId, UnitId)> = calls
        .iter()
        .map(|call| (call.site_id, call.unit_id))
        .collect();
    book.asks.retain(|key, _| called.contains(key));
    for call in calls {
        let key = (call.site_id, call.unit_id);
        if won.contains(&key) || book.asks.contains_key(&key) {
            continue;
        }
        let rate = economy
            .employment
            .iter()
            .find_map(|terms| match terms.compensation {
                LaborCompensation::Wage(rate)
                    if (terms.site_id, terms.unit_id) == key
                        && rate > Currency::from_micro_units(0) =>
                {
                    Some(rate)
                }
                LaborCompensation::Wage(_)
                | LaborCompensation::WorkingOwner
                | LaborCompensation::UnpaidFamily => None,
            })
            .ok_or(PayFightError::NoWage {
                site_id: call.site_id,
            })?;
        let step = weighings::national_pay_step(rate)?;
        let steps = step
            .micro_units()
            .checked_mul(i128::from(call.asked_steps))
            .map(Currency::from_micro_units)
            .ok_or(PayFightError::Arithmetic)?;
        let Some(hours_before) = book.hours_before(call.site_id, call.unit_id)? else {
            // No unstruck period to price the ask on (ADR349 R11): the call is refused a price, nothing is asked
            // and nobody is asked to stop; it is priced at the first close that gives it one.
            continue;
        };
        book.asks.insert(
            key,
            Ask {
                rate_before: rate,
                asked_rate: add(rate, steps)?,
                hours_before,
                since: closed.state.period,
            },
        );
    }
    Ok(())
}

/// What the households decided for the next period.
pub(super) struct Decided {
    /// The hours withheld as a share of a member's hours, in member order.
    pub(super) withheld: Vec<WithheldOrder>,
    /// The hours withheld exactly, where a member share and the rest of its group decided apart, in member order.
    pub(super) withheld_hours: Vec<WithheldHoursOrder>,
    /// The strike pay, in order of organization and household.
    pub(super) fund_payments: Vec<FundPaymentOrder>,
    /// Each decision, in workplace and household order, a member share's before the rest of its group's.
    pub(super) decisions: Vec<HouseholdDecision>,
    /// The money each fund's organization has left after the strike pay ordered.
    pub(super) left: BTreeMap<OrganizationAccountId, Currency>,
}

/// The funds behind the calls (PF3), and the money each one's organization holds for strike pay as the period
/// decided for opens.
pub(super) struct StrikeFunds<'a> {
    pub(super) funds: &'a [StrikeFund],
    pub(super) money: BTreeMap<OrganizationAccountId, Currency>,
}

/// Each member's hours on the rolls in `period`, as the state holds them.
pub(super) fn hours_on_the_rolls(
    economy: &MonetaryCircuit,
    period: u64,
) -> BTreeMap<StaffingMemberId, u64> {
    economy
        .member_labor
        .iter()
        .filter(|row| row.period == period)
        .map(|row| (row.member_id, row.available_hours))
        .collect()
}

/// Each member's hours in `period` of its people on the job: those on the rolls, less those of people an organization
/// feeds (ADR505), who have none to withhold.
///
/// # Errors
/// `Shares` for somebody fed whose member has no hours, or fewer than theirs, on the rolls.
pub(super) fn hours_on_the_job(
    economy: &MonetaryCircuit,
    period: u64,
    off_the_job: &[OffTheJobOrder],
) -> Result<BTreeMap<StaffingMemberId, u64>, PayFightError> {
    let mut hours = hours_on_the_rolls(economy, period);
    for order in off_the_job {
        let left = hours
            .get_mut(&order.member_id)
            .ok_or(PayFightError::Shares)?;
        *left = left.checked_sub(order.hours).ok_or(PayFightError::Shares)?;
    }
    Ok(hours)
}

/// The households with people paid a wage at a workplace and unit, each with its rate and its members there.
pub(super) fn waged_households(
    economy: &MonetaryCircuit,
    key: (SiteId, UnitId),
) -> BTreeMap<FinalDemandPrincipalId, (Currency, BTreeSet<StaffingMemberId>)> {
    let mut groups: BTreeMap<FinalDemandPrincipalId, (Currency, BTreeSet<StaffingMemberId>)> =
        BTreeMap::new();
    for terms in &economy.employment {
        if let LaborCompensation::Wage(rate) = terms.compensation {
            if (terms.site_id, terms.unit_id) == key {
                groups
                    .entry(terms.payee)
                    .or_insert_with(|| (rate, BTreeSet::new()))
                    .1
                    .insert(terms.member_id);
            }
        }
    }
    groups
}

/// The strike pay of each fund as the households decide: the money each organization has left, and what it has
/// been ordered to pay each household.
struct StrikePay<'a> {
    funds: &'a [StrikeFund],
    left: BTreeMap<OrganizationAccountId, Currency>,
    ordered: BTreeMap<(OrganizationAccountId, FinalDemandPrincipalId), Currency>,
}

impl StrikePay<'_> {
    /// The fund of the call at a workplace and unit, if one pays there.
    fn fund(&self, key: (SiteId, UnitId)) -> Option<&StrikeFund> {
        self.funds
            .iter()
            .find(|fund| (fund.site_id, fund.unit_id) == key)
    }

    /// What the call's fund would pay a decider for a period out that gives up `pay`: `pay` or the money the fund
    /// has left, whichever is less, and nothing for a decider that is not its member: a member household
    /// (`household`) or a member share of its organization (`share`).
    fn offer(
        &self,
        key: (SiteId, UnitId),
        household: FinalDemandPrincipalId,
        share: Option<&MemberShare>,
        pay: Currency,
    ) -> Currency {
        let nothing = Currency::from_micro_units(0);
        match self.fund(key) {
            Some(fund)
                if share.map_or_else(
                    || fund.members.contains(&household),
                    |share| share.organization == fund.organization,
                ) =>
            {
                pay.min(
                    self.left
                        .get(&fund.organization)
                        .copied()
                        .unwrap_or(nothing),
                )
            }
            Some(_) | None => nothing,
        }
    }

    /// Order `amount` of the call's fund to `household`, which stops; the fund has that much less left.
    fn order(
        &mut self,
        key: (SiteId, UnitId),
        household: FinalDemandPrincipalId,
        amount: Currency,
    ) -> Result<(), PayFightError> {
        let nothing = Currency::from_micro_units(0);
        let Some(organization) = self.fund(key).map(|fund| fund.organization) else {
            return Ok(());
        };
        if amount <= nothing {
            return Ok(());
        }
        if let Some(left) = self.left.get_mut(&organization) {
            *left = left.checked_sub(amount).map_err(overflow)?;
        }
        let sum = self
            .ordered
            .entry((organization, household))
            .or_insert(nothing);
        *sum = add(*sum, amount)?;
        Ok(())
    }
}

/// One household group's people paid a wage at a workplace and unit where something is asked, as PF5 reads them.
struct Group<'a> {
    key: (SiteId, UnitId),
    household: FinalDemandPrincipalId,
    rate: Currency,
    rise: Currency,
    members: &'a BTreeSet<StaffingMemberId>,
    hours: u64,
    cash: Currency,
}

/// One decider of a group: the group whole, a member share of it, or the rest of it beside a share.
struct Decider<'a> {
    share: Option<&'a MemberShare>,
    hours: u64,
    cash: Currency,
    cost_within_year: Currency,
}

impl Group<'_> {
    /// PF5 for one decider; a member stopping is ordered its strike pay. Returns the decision.
    fn decide(
        &self,
        decider: &Decider<'_>,
        next: u64,
        strike_pay: &mut StrikePay<'_>,
    ) -> Result<HouseholdDecision, PayFightError> {
        let offered = strike_pay.offer(
            self.key,
            self.household,
            decider.share,
            times(self.rate, decider.hours)?,
        );
        let stoppage = weighings::household_stops(&HouseholdWeighing {
            rise: self.rise,
            cash: decider.cash,
            fund_pay: offered,
            goes_without: GoesWithout::No,
            hours: decider.hours,
            rate: self.rate,
            cost_within_year: decider.cost_within_year,
        })?;
        let fund_pay = match stoppage {
            Stoppage::Stops => {
                strike_pay.order(self.key, self.household, offered)?;
                offered
            }
            Stoppage::Works => Currency::from_micro_units(0),
        };
        Ok(HouseholdDecision {
            period: next,
            household: self.household,
            members: decider.share.map(|share| share.households),
            site_id: self.key.0,
            unit_id: self.key.1,
            stoppage,
            fund_pay,
            cost_within_year: decider.cost_within_year,
            year_of_ask: weighings::year_of_ask(self.rise, decider.hours)?,
        })
    }

    /// The group's one member at the workplace, which a member share's hours are ordered through.
    ///
    /// # Errors
    /// `Shares` for a group with more than one member there.
    fn one_member(&self) -> Result<StaffingMemberId, PayFightError> {
        match self.members.iter().collect::<Vec<_>>().as_slice() {
            [member] => Ok(**member),
            _ => Err(PayFightError::Shares),
        }
    }
}

/// What PF5 decided for the next period, as it grows.
struct Deciding<'a> {
    strike_pay: StrikePay<'a>,
    withheld: Vec<WithheldOrder>,
    withheld_hours: Vec<WithheldHoursOrder>,
    decisions: Vec<HouseholdDecision>,
}

impl Deciding<'_> {
    /// The whole group decides: a stop withholds all its people's hours there.
    fn whole(
        &mut self,
        book: &PayFightBook,
        group: &Group<'_>,
        next: u64,
    ) -> Result<(), PayFightError> {
        let cost_within_year = within_year(
            book.households
                .get(&(group.household, group.key.0, group.key.1))
                .map_or(&[][..], Vec::as_slice),
            next,
        )?;
        let decision = group.decide(
            &Decider {
                share: None,
                hours: group.hours,
                cash: group.cash,
                cost_within_year,
            },
            next,
            &mut self.strike_pay,
        )?;
        if decision.stoppage == Stoppage::Stops {
            self.withheld
                .extend(group.members.iter().map(|member| WithheldOrder {
                    member_id: *member,
                    share_bps: STOPPAGE_SHARE_BPS,
                }));
        }
        self.decisions.push(decision);
        Ok(())
    }

    /// A member share and the rest of its group decide apart (ADR348 R6): the share on its own hours and its
    /// households' part of the group's cash, its fund paying it alone; the rest on the other hours and cash. Where
    /// both stop all the group's hours are withheld; where one stops, its hours exactly.
    fn shared(
        &mut self,
        book: &mut PayFightBook,
        group: &Group<'_>,
        share: &MemberShare,
        next: u64,
    ) -> Result<(), PayFightError> {
        let key = (group.household, group.key.0, group.key.1);
        let member = group.one_member()?;
        let rest_hours = group
            .hours
            .checked_sub(share.hours)
            .ok_or(PayFightError::Shares)?;
        let held = group.cash.max(Currency::from_micro_units(0));
        let share_cash = part(
            held,
            share.households,
            share.households.max(share.group_households),
        )?;
        let ledger = book.shares.entry(key).or_default();
        let share_decision = group.decide(
            &Decider {
                share: Some(share),
                hours: share.hours,
                cash: share_cash,
                cost_within_year: within_year(&ledger.costs, next)?,
            },
            next,
            &mut self.strike_pay,
        )?;
        let share_out = share.hours > 0 && share_decision.stoppage == Stoppage::Stops;
        ledger.out_hours = if share_out { share.hours } else { 0 };
        self.decisions.push(share_decision);
        // A share that holds all its group's hours there leaves no rest to decide.
        let rest_out = if rest_hours == 0 {
            share_out
        } else {
            let rest = group.decide(
                &Decider {
                    share: None,
                    hours: rest_hours,
                    cash: group.cash.checked_sub(share_cash).map_err(overflow)?,
                    cost_within_year: within_year(
                        book.households.get(&key).map_or(&[][..], Vec::as_slice),
                        next,
                    )?,
                },
                next,
                &mut self.strike_pay,
            )?;
            let out = rest.stoppage == Stoppage::Stops;
            self.decisions.push(rest);
            out
        };
        match (share_out, rest_out) {
            (true, true) => self.withheld.push(WithheldOrder {
                member_id: member,
                share_bps: STOPPAGE_SHARE_BPS,
            }),
            (true, false) => self.withheld_hours.push(WithheldHoursOrder {
                member_id: member,
                hours: share.hours,
            }),
            (false, true) => self.withheld_hours.push(WithheldHoursOrder {
                member_id: member,
                hours: rest_hours,
            }),
            (false, false) => {}
        }
        Ok(())
    }
}

/// PF5 for the period `next`: each household with people paid a wage where a call stands, and hours there
/// (`hours`, each member's on the rolls in `next`), decides from its own cash, its people's hours there and their
/// rate, what stoppages there have cost it within the year, what is asked, and what the call's fund pays it: where
/// it is a member, the pay it would give up or what money the fund has left (`funds.money`, by organization),
/// whichever is less. A member that stops is paid that, and the fund has that much less for the households after
/// it. A group with a member share decides as two, the share and the rest (ADR348 R6). Whether it goes without at
/// full work is not yet read.
pub(super) fn decide_households(
    book: &mut PayFightBook,
    economy: &MonetaryCircuit,
    hours: &BTreeMap<StaffingMemberId, u64>,
    next: u64,
    funds: &StrikeFunds<'_>,
    shares: &BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), MemberShare>,
) -> Result<Decided, PayFightError> {
    let nothing = Currency::from_micro_units(0);
    for ledger in book.shares.values_mut() {
        ledger.out_hours = 0;
    }
    let mut deciding = Deciding {
        strike_pay: StrikePay {
            funds: funds.funds,
            left: funds.money.clone(),
            ordered: BTreeMap::new(),
        },
        withheld: Vec::new(),
        withheld_hours: Vec::new(),
        decisions: Vec::new(),
    };
    let asks: Vec<((SiteId, UnitId), Ask)> = book.asks.iter().map(|(k, v)| (*k, *v)).collect();
    for ((site, unit), ask) in asks {
        for (household, (rate, members)) in waged_households(economy, (site, unit)) {
            let mut own_hours: u64 = 0;
            for member in &members {
                own_hours = own_hours
                    .checked_add(hours.get(member).copied().unwrap_or(0))
                    .ok_or(PayFightError::Arithmetic)?;
            }
            if own_hours == 0 {
                continue;
            }
            let group = Group {
                key: (site, unit),
                household,
                rate,
                rise: ask
                    .asked_rate
                    .checked_sub(rate)
                    .map_err(overflow)?
                    .max(nothing),
                members: &members,
                hours: own_hours,
                cash: economy
                    .book
                    .cash(AccountId::Household(household))
                    .unwrap_or(nothing),
            };
            match shares.get(&(household, site, unit)) {
                Some(share) => deciding.shared(book, &group, share, next)?,
                None => deciding.whole(book, &group, next)?,
            }
        }
    }
    let Deciding {
        strike_pay,
        mut withheld,
        mut withheld_hours,
        decisions,
    } = deciding;
    withheld.sort_by_key(|row| row.member_id);
    withheld.dedup_by_key(|row| row.member_id);
    withheld_hours.sort_by_key(|row| row.member_id);
    let fund_payments = strike_pay
        .ordered
        .into_iter()
        .map(|((organization, household), amount)| FundPaymentOrder {
            organization,
            household,
            amount,
        })
        .collect();
    Ok(Decided {
        withheld,
        withheld_hours,
        fund_payments,
        decisions,
        left: strike_pay.left,
    })
}

/// The dues of the next period of each member share whose organization takes dues and that works there (ADR348
/// R6): `share_bps` of the pay of its own hours, through its group's one member at the workplace, in order of
/// household, organization and member: a group with shares at several workplaces owes each its own (ADR360 R5). A share that stops has no pay and owes nothing; a share with no hours or whose group
/// has no member paid a wage there has no row. The hours that owe are the share's `dues_hours`: a household a
/// force holds pays no dues while held.
///
/// # Errors
/// `Shares` for a group with more than one member at a share's workplace.
fn share_dues(
    economy: &MonetaryCircuit,
    dues: &[MemberDues],
    shares: &BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), MemberShare>,
    decisions: &[HouseholdDecision],
) -> Result<Vec<ShareDuesOrder>, PayFightError> {
    let mut orders = Vec::new();
    for (&(household, site, unit), share) in shares {
        let Some(terms) = dues
            .iter()
            .find(|row| row.organization == share.organization)
        else {
            continue;
        };
        let out = decisions.iter().any(|row| {
            (row.household, row.site_id, row.unit_id) == (household, site, unit)
                && row.members.is_some()
                && row.stoppage == Stoppage::Stops
        });
        let members: Vec<StaffingMemberId> = economy
            .employment
            .iter()
            .filter(|row| {
                (row.payee, row.site_id, row.unit_id) == (household, site, unit)
                    && matches!(row.compensation, LaborCompensation::Wage(_))
            })
            .map(|row| row.member_id)
            .collect();
        if members.len() > 1 {
            return Err(PayFightError::Shares);
        }
        let (Some(member_id), false, true) = (members.first(), out, share.dues_hours > 0) else {
            continue;
        };
        orders.push(ShareDuesOrder {
            payer: household,
            organization: share.organization,
            member_id: *member_id,
            hours: share.dues_hours,
            share_bps: terms.share_bps,
        });
    }
    orders.sort_by_key(|row| (row.payer, row.organization, row.member_id));
    Ok(orders)
}
