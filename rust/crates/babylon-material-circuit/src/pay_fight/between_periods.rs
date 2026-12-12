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

use super::weighings::{self, GoesWithout, HouseholdWeighing, PayFightError, Stoppage};
use crate::{
    AccountId, CircuitAccounting, CompanyId, FinalDemandPrincipalId, FundPaymentOrder,
    FundPaymentReceipt, IncomeReceipt, LaborCompensation, MaterialCircuitState,
    MemberLaborUseReceipt, MonetaryCircuit, OrganizationAccountId, OrganizationPaymentOrder,
    PeriodOrders, RateOrder, SiteId, StaffingMemberId, UnitId, WageShareOrder, WithheldOrder,
    WithheldReceipt,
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
    /// The hours the workplace worked in the period before the stoppage.
    pub hours_before: u64,
    /// The first period the call stands for.
    pub since: u64,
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

/// What the weighings keep between periods. Not engine state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PayFightBook {
    pub(super) sites: BTreeMap<SiteId, SiteLedger>,
    pub(super) asks: BTreeMap<(SiteId, UnitId), Ask>,
    pub(super) households: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), Vec<Dated>>,
}

impl PayFightBook {
    /// What is asked at each workplace and unit with a call standing.
    #[must_use]
    pub const fn asks(&self) -> &BTreeMap<(SiteId, UnitId), Ask> {
        &self.asks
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

/// A household's decision for the next period at one workplace where something is asked (PF5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HouseholdDecision {
    /// The period it decides for.
    pub period: u64,
    /// The household.
    pub household: FinalDemandPrincipalId,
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
    /// Each household's decision, in workplace and household order.
    pub decisions: Vec<HouseholdDecision>,
}

fn overflow<E>(_: E) -> PayFightError {
    PayFightError::Arithmetic
}

fn add(left: Currency, right: Currency) -> Result<Currency, PayFightError> {
    left.checked_add(right).map_err(overflow)
}

fn times(rate: Currency, hours: u64) -> Result<Currency, PayFightError> {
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

fn employer_of(companies: &BTreeMap<SiteId, CompanyId>, site: SiteId) -> Employer {
    companies
        .get(&site)
        .map_or(Employer::Owners(site), |company| {
            Employer::Company(*company)
        })
}

/// The weighings of one close: PF7 for each workplace with hours withheld in the closed period, then PF5 for each
/// household with people where a call stands, from `calls` (in increasing order of workplace and unit). Each of
/// `funds` (in the same order, one for a call at most) pays strike pay to its members who stop (PF3), as payments
/// from a fund among the orders. Each of `dues` (in increasing order of organization) has its member households
/// pay it their share of the next period's pay, as shares of wages among the orders. `Off` returns the book as it
/// was and no order.
///
/// # Errors
/// `Period` for a state that is not the one after the period closed; `NotMonetary` for a state without money;
/// `Calls` for calls out of order or asking no step; `Funds` for funds out of order, or one with no call or whose
/// organization has no account; `Dues` for dues out of order, a share outside 1 to `10_000` or an organization
/// with no account; `NoWage` for a call at a workplace and unit that pays no wage; `Arithmetic` on overflow.
pub fn weigh(
    book: &PayFightBook,
    switch: PayFightWeighings,
    closed: &PayFightReading<'_>,
    calls: &[StrikeCall],
    funds: &[StrikeFund],
    dues: &[MemberDues],
) -> Result<Weighed, PayFightError> {
    weigh_with_payments(book, switch, closed, calls, funds, dues, &[])
}

/// As [`weigh`], with `payments` an organization decided this period to make to accounts that are not a
/// household's (PER-385: bail to the county), in increasing order of organization and payee. They are written among
/// the next period's orders, the close makes them before any payment from a fund, and each fund's strike pay has
/// only what its organization holds after them.
///
/// # Errors
/// As [`weigh`]; `Funds` for payments out of order, not positive, from an organization with no account, or
/// summing past what the organization holds.
pub fn weigh_with_payments(
    book: &PayFightBook,
    switch: PayFightWeighings,
    closed: &PayFightReading<'_>,
    calls: &[StrikeCall],
    funds: &[StrikeFund],
    dues: &[MemberDues],
    payments: &[OrganizationPaymentOrder],
) -> Result<Weighed, PayFightError> {
    let mut book = book.clone();
    if switch == PayFightWeighings::Off {
        return Ok(Weighed {
            book,
            orders: None,
            gave_way: Vec::new(),
            decisions: Vec::new(),
        });
    }
    if calls
        .windows(2)
        .any(|pair| (pair[0].site_id, pair[0].unit_id) >= (pair[1].site_id, pair[1].unit_id))
        || calls.iter().any(|call| call.asked_steps == 0)
    {
        return Err(PayFightError::Calls);
    }
    if closed.period.checked_add(1) != Some(closed.state.period) {
        return Err(PayFightError::Period);
    }
    let CircuitAccounting::Monetary(economy) = &closed.state.accounting else {
        return Err(PayFightError::NotMonetary);
    };
    let mut fund_money = fund_money(economy, calls, funds)?;
    spend_payments(economy, payments, &mut fund_money)?;
    let wage_shares = wage_shares(closed.state, economy, dues)?;
    let rates: BTreeMap<StaffingMemberId, (UnitId, Currency)> = closed
        .member_labor_use
        .iter()
        .map(|row| (row.member_id, (row.unit_id, row.compensation.wage_rate())))
        .collect();
    count_households(&mut book, closed, &rates)?;
    let struck = count_sites(&mut book, closed)?;
    let (rate_orders, gave_way) = give_way(&mut book, closed.period, &companies(economy), &struck)?;
    let won: BTreeSet<(SiteId, UnitId)> = gave_way
        .iter()
        .map(|row| (row.site_id, row.unit_id))
        .collect();
    put_calls(&mut book, closed, economy, calls, &won)?;
    let next = closed.state.period;
    let Decided {
        withheld,
        fund_payments,
        decisions,
    } = decide_households(&book, economy, next, funds, fund_money)?;
    for rows in book.households.values_mut() {
        rows.retain(|row| in_year(row.period, next));
    }
    book.households.retain(|_, rows| !rows.is_empty());
    let ordered = !rate_orders.is_empty()
        || !withheld.is_empty()
        || !wage_shares.is_empty()
        || !payments.is_empty();
    let orders = ordered.then(|| PeriodOrders {
        rates: rate_orders,
        withheld,
        fund_payments,
        wage_shares,
        organization_payments: payments.to_vec(),
        ..PeriodOrders::none(next)
    });
    Ok(Weighed {
        book,
        orders,
        gave_way,
        decisions,
    })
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

/// Take each organization's own payments of the next period out of what its fund has for strike pay: they are made
/// first.
///
/// # Errors
/// `Funds` for payments out of order of organization and payee, not positive, from an organization with no account
/// in the book, or summing past its cash.
fn spend_payments(
    economy: &MonetaryCircuit,
    payments: &[OrganizationPaymentOrder],
    fund_money: &mut BTreeMap<OrganizationAccountId, Currency>,
) -> Result<(), PayFightError> {
    let ordered = payments
        .windows(2)
        .all(|pair| (pair[0].organization, pair[0].payee) < (pair[1].organization, pair[1].payee));
    if !ordered || payments.iter().any(|row| row.amount.micro_units() <= 0) {
        return Err(PayFightError::Funds);
    }
    let mut spent: BTreeMap<OrganizationAccountId, Currency> = BTreeMap::new();
    for row in payments {
        let sum = spent
            .entry(row.organization)
            .or_insert(Currency::from_micro_units(0));
        *sum = add(*sum, row.amount)?;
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
fn count_households(
    book: &mut PayFightBook,
    closed: &PayFightReading<'_>,
    rates: &BTreeMap<StaffingMemberId, (UnitId, Currency)>,
) -> Result<(), PayFightError> {
    let nothing = Currency::from_micro_units(0);
    let mut given_up: BTreeMap<(FinalDemandPrincipalId, SiteId, UnitId), Currency> =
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
            .or_insert(nothing);
        *sum = add(*sum, cost)?;
    }
    let mut paid: BTreeMap<FinalDemandPrincipalId, Currency> = BTreeMap::new();
    for row in closed.fund_payments {
        let sum = paid.entry(row.order.household).or_insert(nothing);
        *sum = add(*sum, row.order.amount)?;
    }
    for (key, pay) in given_up {
        let left = paid.entry(key.0).or_insert(nothing);
        let covered = pay.min(*left);
        *left = left.checked_sub(covered).map_err(overflow)?;
        let cost = pay.checked_sub(covered).map_err(overflow)?;
        if cost > nothing {
            book.households.entry(key).or_default().push(Dated {
                period: closed.period,
                amount: cost,
            });
        }
    }
    Ok(())
}

/// PF7's count, workplace by workplace: its own profit of the closed period, its sales less the costs consumed
/// in making them (the wages and inputs of what it sold, and its other running costs), as its income statement
/// states them. A period with no hours withheld there is kept as one of its unstruck periods, the last thirteen.
/// A period with hours withheld there is read as a struck period's cost: the mean of its unstruck periods' profit
/// less its profit in this one, never less than nothing, added to its count. A workplace that pays its owners
/// nothing is counted the same: what a stoppage costs is the profit it stops, paid out or not. Returns the struck
/// workplaces.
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
            let cost = weighings::struck_period_cost(&ledger.unstruck, profit)?;
            if cost > nothing {
                ledger.counts.push(Dated {
                    period: closed.period,
                    amount: cost,
                });
            }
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

/// PF7's answer: at each workplace struck in the closed period where a call stands, its employer gives way when
/// what stoppages there cost it within the year, the workplace's own lost profit, is more than a year of what is
/// asked, the rise on the hours the workplace worked in the period before the stoppage. Giving way is the rate
/// asked from the next period; both counts start again and the ask is closed.
fn give_way(
    book: &mut PayFightBook,
    period: u64,
    companies: &BTreeMap<SiteId, CompanyId>,
    struck: &BTreeSet<SiteId>,
) -> Result<(Vec<RateOrder>, Vec<GaveWay>), PayFightError> {
    let mut orders = Vec::new();
    let mut gave_way = Vec::new();
    let asks: Vec<((SiteId, UnitId), Ask)> = book.asks.iter().map(|(k, v)| (*k, *v)).collect();
    for ((site, unit), ask) in asks {
        if !struck.contains(&site) {
            continue;
        }
        let employer = employer_of(companies, site);
        let count = book.employer_count(site, period)?;
        let rise = ask
            .asked_rate
            .checked_sub(ask.rate_before)
            .map_err(overflow)?;
        let year_of_ask = weighings::year_of_ask(rise, ask.hours_before)?;
        if !weighings::employer_gives_way(count, year_of_ask) {
            continue;
        }
        orders.push(RateOrder {
            site_id: site,
            unit_id: unit,
            rate: ask.asked_rate,
        });
        gave_way.push(GaveWay {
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
    }
    Ok((orders, gave_way))
}

/// The calls for the next period: a call withdrawn closes its ask; a new call fixes what is asked, its steps on the
/// rate standing and the hours the workplace worked in the closed period. A call at a workplace whose employer
/// gave way at this close is not put again.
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
        let mut hours_before: u64 = 0;
        for row in closed.member_labor_use {
            if (row.site_id, row.unit_id) == key
                && matches!(row.compensation, LaborCompensation::Wage(_))
            {
                hours_before = hours_before
                    .checked_add(row.attended_hours)
                    .ok_or(PayFightError::Arithmetic)?;
            }
        }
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
struct Decided {
    /// The hours withheld, in member order.
    withheld: Vec<WithheldOrder>,
    /// The strike pay, in order of organization and household.
    fund_payments: Vec<FundPaymentOrder>,
    /// Each decision, in workplace and household order.
    decisions: Vec<HouseholdDecision>,
}

/// The households with people paid a wage at a workplace and unit, each with its rate and its members there.
fn waged_households(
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

    /// What the call's fund would pay `household` for a period out that gives up `pay`: `pay` or the money the
    /// fund has left, whichever is less, and nothing for a household that is not its member.
    fn offer(
        &self,
        key: (SiteId, UnitId),
        household: FinalDemandPrincipalId,
        pay: Currency,
    ) -> Currency {
        let nothing = Currency::from_micro_units(0);
        match self.fund(key) {
            Some(fund) if fund.members.contains(&household) => pay.min(
                self.left
                    .get(&fund.organization)
                    .copied()
                    .unwrap_or(nothing),
            ),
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

/// PF5 for the next period: each household with people paid a wage where a call stands, and hours there, decides
/// from its own cash, its people's hours there and their rate, what stoppages there have cost it within the year,
/// what is asked, and what the call's fund pays it: where it is a member, the pay it would give up or what money
/// the fund has left (`fund_money`, by organization), whichever is less. A member that stops is paid that, and the
/// fund has that much less for the households after it. Whether it goes without at full work is not yet read.
fn decide_households(
    book: &PayFightBook,
    economy: &MonetaryCircuit,
    next: u64,
    funds: &[StrikeFund],
    fund_money: BTreeMap<OrganizationAccountId, Currency>,
) -> Result<Decided, PayFightError> {
    let nothing = Currency::from_micro_units(0);
    let hours: BTreeMap<StaffingMemberId, u64> = economy
        .member_labor
        .iter()
        .filter(|row| row.period == next)
        .map(|row| (row.member_id, row.available_hours))
        .collect();
    let mut strike_pay = StrikePay {
        funds,
        left: fund_money,
        ordered: BTreeMap::new(),
    };
    let mut withheld = Vec::new();
    let mut decisions = Vec::new();
    for (&(site, unit), ask) in &book.asks {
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
            let rise = ask
                .asked_rate
                .checked_sub(rate)
                .map_err(overflow)?
                .max(nothing);
            let cost_within_year = within_year(
                book.households
                    .get(&(household, site, unit))
                    .map_or(&[][..], Vec::as_slice),
                next,
            )?;
            let offered = strike_pay.offer((site, unit), household, times(rate, own_hours)?);
            let weighing = HouseholdWeighing {
                rise,
                cash: economy
                    .book
                    .cash(AccountId::Household(household))
                    .unwrap_or(nothing),
                fund_pay: offered,
                goes_without: GoesWithout::No,
                hours: own_hours,
                rate,
                cost_within_year,
            };
            let stoppage = weighings::household_stops(&weighing)?;
            let fund_pay = match stoppage {
                Stoppage::Stops => {
                    withheld.extend(members.iter().map(|member| WithheldOrder {
                        member_id: *member,
                        share_bps: STOPPAGE_SHARE_BPS,
                    }));
                    strike_pay.order((site, unit), household, offered)?;
                    offered
                }
                Stoppage::Works => nothing,
            };
            decisions.push(HouseholdDecision {
                period: next,
                household,
                site_id: site,
                unit_id: unit,
                stoppage,
                fund_pay,
                cost_within_year,
                year_of_ask: weighings::year_of_ask(rise, own_hours)?,
            });
        }
    }
    withheld.sort_by_key(|row| row.member_id);
    withheld.dedup_by_key(|row| row.member_id);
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
        fund_payments,
        decisions,
    })
}
