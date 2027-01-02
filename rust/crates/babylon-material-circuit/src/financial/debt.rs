//! Public debt (ADR362, PER-393 step 2): a public account that spends in order may keep a debt book.
//!
//! Where the market policy carries `public_debt`, each borrower it names keeps one book: one claim for each holder
//! of its bonds, the rate it pays, the periods of the last year in which it skipped, which of two claims it pays
//! first when short, and what it received in each period of the last year. At each opening, before the public funding
//! pays its rows, an account short of what it must pay in the period sells bonds to the businesses of its own
//! place out of their cash above their payroll floor, in proportion to that cash, as far as its room allows: its
//! bound (a number of periods of its receipts, at the last year's average) less what it owes. It then pays City PD's visit first, then the
//! claim it protects. When creditors come first, the force shares the next cut with the other offices.
//! A county protecting its force pays its other offices before creditors. Relief comes last. What it
//! does not pay of the interest due stays owed as arrears; a period in which it does not pay all of it is a
//! skip, and each skip of the last 13 periods adds a step to its rate, never past the legal highest rate. Cash
//! above one period of its rows repays principal. Last it is charged the period's interest, due at the next
//! opening. Money moves only by transfers of existing cash; a claim holds none (ADR314 A8).

use super::{PublicAllocation, PublicTransferTreatment, Result};
use crate::valuation::CostClose;
use crate::{
    AccountId, CashTransferPurpose, MaterialCircuitError, MonetaryBook, MoneyTransferReceipt,
    PublicAccountId, ReplenishmentPolicy, SiteId, MAX_MATERIAL_CIRCUIT_ROWS,
};
use babylon_kernel::currency::Currency;

/// The periods of a year (the Director's year, ADR344 Q3), over which skips are counted, receipts are averaged and
/// a yearly rate is charged.
pub const DEBT_YEAR_PERIODS: u32 = 13;

/// The bits of `DebtBook::skips` that hold the last year's periods.
const SKIP_WINDOW: u16 = (1 << DEBT_YEAR_PERIODS) - 1;

/// The terms of public debt in a market policy (ADR362 R11): the rates, the bound, and the accounts that keep a
/// book with the businesses that lend to each.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicDebtTerms {
    /// The rate of a borrower that skipped nothing in the last year, in basis points a year.
    pub base_rate_bps: u32,
    /// What each skip of the last year adds to the rate, in basis points a year.
    pub step_bps: u32,
    /// The legal highest rate, in basis points a year.
    pub highest_rate_bps: u32,
    /// The bound on what a borrower owes, in periods of its receipts, at the last year's average.
    pub bound_periods: u32,
    /// What the borrower the campaign's capture names opens owing (ADR362 R9 as amended; Observed for Wayne):
    /// the capture writes it as claims in the opening's book. Nothing where no debt is seeded.
    pub opening_debt: Currency,
    /// The accounts that keep a book, in account order.
    pub borrowers: Vec<PublicDebtBorrower>,
}

/// One account that keeps a debt book and the businesses of its place that lend to it, in site order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicDebtBorrower {
    pub account: PublicAccountId,
    pub lenders: Vec<SiteId>,
    /// Whether, owing nothing, it passes what it holds beyond a period of its rows on to its household support
    /// rows (ADR471 G5). A county pays each line its session wrote and no more (ADR381 R2), so it does not.
    pub passes_on: bool,
}

/// Which of the two contested first-class claims a short account pays first (ADR362 R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum DebtOrder {
    /// The interest and arrears due before City PD's force.
    Creditors = 1,
    /// City PD's force before the interest and arrears due.
    Force = 2,
}

impl DebtOrder {
    /// The order of a tag in state bytes.
    #[must_use]
    pub const fn of_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Creditors),
            2 => Some(Self::Force),
            _ => None,
        }
    }
}

/// What one public account owes one holder of its bonds. A claim, not money.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebtClaim {
    pub holder: SiteId,
    /// What the holder lent and was not repaid.
    pub principal: Currency,
    /// Interest that fell due and was not paid; owed until paid.
    pub arrears: Currency,
    /// Interest charged at the last opening; due at the next.
    pub due: Currency,
}

/// One public account's debt book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebtBook {
    pub account: PublicAccountId,
    /// One claim for each holder, in holder order; none all nothing.
    pub claims: Vec<DebtClaim>,
    /// The rate it pays, in basis points a year.
    pub rate_bps: u32,
    /// Bit `k` set: it skipped in the period `k` before the last opening's (bit 0 the last opening's own).
    pub skips: u16,
    /// The claim it pays first when short.
    pub protects: DebtOrder,
    /// What it received in each of the last 13 periods that closed, the oldest first: the taxes and payouts its
    /// budget follows. Fewer in a game's first year, none before its first close.
    pub year: Vec<Currency>,
    /// What its force's payroll rows asked at the last opening (ADR362 R7); nothing before its first.
    pub force_asked: Currency,
    /// What they were paid then.
    pub force_paid: Currency,
    /// The readings at the county's last change of order, or, before any, at its first choice while owing
    /// (ADR362 R6); `None` until then.
    pub memory: Option<DebtMemory>,
    /// What the last opening did to the book (ADR362 R8: the county's ledger).
    pub last: DebtPeriod,
}

/// What one opening did to a debt book: the bonds sold and to how many businesses, the debt service due and
/// paid, and the principal repaid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebtPeriod {
    pub sold: Currency,
    pub lenders: u32,
    pub service_due: Currency,
    pub service_paid: Currency,
    pub repaid: Currency,
}

impl Default for DebtPeriod {
    fn default() -> Self {
        let zero = super::zero();
        Self {
            sold: zero,
            lenders: 0,
            service_due: zero,
            service_paid: zero,
            repaid: zero,
        }
    }
}

impl DebtPeriod {
    /// The period of `account` from the events an opening wrote for it.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(crate) fn of(
        account: PublicAccountId,
        events: &[PublicDebtReceipt],
        service_due: i128,
        service_paid: i128,
    ) -> Result<Self> {
        let mut period = Self {
            service_due: Currency::from_micro_units(service_due),
            service_paid: Currency::from_micro_units(service_paid),
            ..Self::default()
        };
        for r in events.iter().filter(|r| r.account == account) {
            match r.event {
                PublicDebtEvent::Sold => {
                    period.sold = super::add(period.sold, r.amount)?;
                    period.lenders = period
                        .lenders
                        .checked_add(1)
                        .ok_or(MaterialCircuitError::Arithmetic)?;
                }
                PublicDebtEvent::Repaid => period.repaid = super::add(period.repaid, r.amount)?,
                _ => {}
            }
        }
        Ok(period)
    }
}

/// What the county compares when it chooses its order (ADR362 R6): City PD's documented threat (open cases,
/// known members, public acts documented in the last 13 periods) and its creditors' pressure (skips in the last
/// 13 periods, arrears owed).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DebtMemory {
    pub threat: [u64; 3],
    pub skips: u32,
    pub arrears: Currency,
}

/// Whether `now` is greater than `then` in the product order: no reading lower and one higher.
fn grown<T: PartialOrd + Copy>(now: &[T], then: &[T]) -> bool {
    now.iter().zip(then).all(|(a, b)| a >= b) && now.iter().zip(then).any(|(a, b)| a > b)
}

impl DebtBook {
    /// A book that owes nothing, at the base rate, protecting its creditors (the Director's first word).
    #[must_use]
    pub fn opening(account: PublicAccountId, terms: &PublicDebtTerms) -> Self {
        Self {
            account,
            claims: Vec::new(),
            rate_bps: terms.base_rate_bps.min(terms.highest_rate_bps),
            skips: 0,
            protects: DebtOrder::Creditors,
            year: Vec::new(),
            force_asked: super::zero(),
            force_paid: super::zero(),
            memory: None,
            last: DebtPeriod::default(),
        }
    }

    /// A book that opens owing `principal` (ADR362 R9 as amended: Wayne's real opening debt), held as claims of
    /// `lenders` in proportion to `idle`, their cash above their payroll floor at the opening: floor shares, then
    /// the micro-units left one each to the lenders with idle cash in their order. A claim is not money, so the
    /// debt may pass their idle cash. Owing nothing, no claim.
    ///
    /// # Errors
    /// `FinancialInvariant` for a negative debt or weight, lenders and weights of different lengths or out of
    /// order, or a debt with no idle cash to place it by; `Arithmetic` on overflow.
    pub fn seeded(
        account: PublicAccountId,
        terms: &PublicDebtTerms,
        principal: Currency,
        lenders: &[SiteId],
        idle: &[i128],
    ) -> Result<Self> {
        let mut book = Self::opening(account, terms);
        if lenders.len() != idle.len() || lenders.windows(2).any(|w| w[0] >= w[1]) {
            return Err(MaterialCircuitError::FinancialInvariant);
        }
        let shares = proportional(principal.micro_units(), idle)?;
        book.claims = lenders
            .iter()
            .zip(shares)
            .filter(|(_, share)| *share > 0)
            .map(|(&holder, share)| DebtClaim {
                holder,
                principal: Currency::from_micro_units(share),
                arrears: super::zero(),
                due: super::zero(),
            })
            .collect();
        Ok(book)
    }

    /// The county's choice at the end of a period (ADR362 R6), reading City PD's documented `threat`: in a
    /// period in which it owes anything, protect City PD's force where the threat has grown since its memory and
    /// its creditors' pressure has not, protect its creditors where the pressure has grown and the threat has
    /// not, and otherwise wait. A change of order, or the first choice, sets the memory. No weights.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn choose(&mut self, threat: [u64; 3]) -> Result<()> {
        if self.owed()?.micro_units() == 0 {
            return Ok(());
        }
        let arrears = self
            .claims
            .iter()
            .try_fold(super::zero(), |sum, c| super::add(sum, c.arrears))?;
        let now = DebtMemory {
            threat,
            skips: self.skips_in_year(),
            arrears,
        };
        let Some(then) = self.memory else {
            self.memory = Some(now);
            return Ok(());
        };
        let threat_grew = grown(&now.threat, &then.threat);
        let pressure = |m: &DebtMemory| [i128::from(m.skips), m.arrears.micro_units()];
        let pressure_grew = grown(&pressure(&now), &pressure(&then));
        let chosen = match (threat_grew, pressure_grew) {
            (true, false) => DebtOrder::Force,
            (false, true) => DebtOrder::Creditors,
            _ => self.protects,
        };
        if chosen != self.protects {
            self.protects = chosen;
            self.memory = Some(now);
        }
        Ok(())
    }

    /// The force's paid share at the last opening as (paid, asked), or `None` before any opening paid it
    /// (ADR362 R7: the State's budget is the force's paid time).
    #[must_use]
    pub fn force_share(&self) -> Option<(i128, i128)> {
        let asked = self.force_asked.micro_units();
        (asked > 0).then(|| (self.force_paid.micro_units(), asked))
    }

    /// What it received in the period that closed.
    #[must_use]
    pub fn receipts(&self) -> Currency {
        self.year.last().copied().unwrap_or_else(super::zero)
    }

    /// Keeps what it received in the period that closes and forgets what is a year old.
    pub(crate) fn close_period(&mut self, received: Currency) {
        self.year.push(received);
        let old = self.year.len().saturating_sub(DEBT_YEAR_PERIODS as usize);
        self.year.drain(..old);
    }

    /// The account that keeps the book.
    #[must_use]
    pub const fn public_account(&self) -> PublicAccountId {
        self.account
    }

    /// The skips among the last 13 periods.
    #[must_use]
    pub const fn skips_in_year(&self) -> u32 {
        (self.skips & SKIP_WINDOW).count_ones()
    }

    /// Principal and arrears together: what counts against the bound.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn owed_against_bound(&self) -> Result<Currency> {
        self.claims.iter().try_fold(super::zero(), |sum, c| {
            super::add(super::add(sum, c.principal)?, c.arrears)
        })
    }

    /// Everything the account owes: principal, arrears and the interest charged.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn owed(&self) -> Result<Currency> {
        self.claims
            .iter()
            .try_fold(super::zero(), |sum, c| super::add(sum, claim_owed(c)?))
    }

    /// The interest and arrears due at the next opening.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn service_due(&self) -> Result<Currency> {
        self.claims.iter().try_fold(super::zero(), |sum, c| {
            super::add(super::add(sum, c.due)?, c.arrears)
        })
    }
}

fn claim_owed(c: &DebtClaim) -> Result<Currency> {
    super::add(super::add(c.principal, c.arrears)?, c.due)
}

/// What happened to one holder's claim at one opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PublicDebtEvent {
    /// The holder bought bonds: it lent this much of its idle cash.
    Sold = 1,
    /// The account paid the holder this much of the interest and arrears due.
    Paid = 2,
    /// This much of the interest due was not paid and became arrears.
    Overdue = 3,
    /// The account repaid the holder this much principal out of its idle cash.
    Repaid = 4,
    /// The account was charged this much interest, due at the next opening.
    Charged = 5,
}

impl PublicDebtEvent {
    /// The event's tag in receipt bytes.
    #[must_use]
    pub const fn tag(self) -> u8 {
        self as u8
    }

    /// The event of a tag in receipt bytes.
    #[must_use]
    pub const fn of_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Sold),
            2 => Some(Self::Paid),
            3 => Some(Self::Overdue),
            4 => Some(Self::Repaid),
            5 => Some(Self::Charged),
            _ => None,
        }
    }
}

/// One thing that happened to one holder's claim on one public account at one opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublicDebtReceipt {
    pub period: u64,
    pub account: PublicAccountId,
    pub holder: SiteId,
    pub event: PublicDebtEvent,
    /// Always more than nothing.
    pub amount: Currency,
}

/// The rate after `skips`: the base and a step for each skip of the last year, never past the highest rate.
#[must_use]
pub fn rate_after(terms: &PublicDebtTerms, skips: u16) -> u32 {
    let steps = (skips & SKIP_WINDOW).count_ones();
    terms
        .base_rate_bps
        .saturating_add(terms.step_bps.saturating_mul(steps))
        .min(terms.highest_rate_bps)
}

/// The interest of one period on `owed` at `rate_bps` a year: `floor(owed x rate / (10,000 x 13))`.
///
/// # Errors
/// `Arithmetic` on overflow; `FinancialInvariant` for a negative amount.
pub fn period_interest(owed: Currency, rate_bps: u32) -> Result<Currency> {
    if owed.micro_units() < 0 {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    super::fraction(
        owed,
        u64::from(rate_bps),
        10_000 * u64::from(DEBT_YEAR_PERIODS),
    )
}

/// The most the account may owe: `bound_periods` times what a period of the last year brought it on average,
/// rounded down; nothing before a period closes. A year, so that one poor period doesn't close its credit in the
/// very period it needs it (ADR471 G4).
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn bound(terms: &PublicDebtTerms, book: &DebtBook) -> Result<Currency> {
    let Some(periods) = i128::try_from(book.year.len())
        .ok()
        .filter(|&periods| periods > 0)
    else {
        return Ok(super::zero());
    };
    let year = book
        .year
        .iter()
        .try_fold(super::zero(), |sum, &received| super::add(sum, received))?;
    year.micro_units()
        .checked_mul(i128::from(terms.bound_periods))
        .map(|most| Currency::from_micro_units(most / periods))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// The room left to borrow: the bound less what the account owes in principal and arrears; nothing at or over
/// the bound.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn room(terms: &PublicDebtTerms, book: &DebtBook) -> Result<Currency> {
    let most = bound(terms, book)?.micro_units();
    let owed = book.owed_against_bound()?.micro_units();
    Ok(Currency::from_micro_units(
        most.checked_sub(owed)
            .ok_or(MaterialCircuitError::Arithmetic)?
            .max(0),
    ))
}

/// Split `amount` over `weights` in proportion: `floor(amount x weight / total)` each, and the micro-units left
/// one each to the weights in their order, skipping weights of nothing. The shares add to `amount`, which must not
/// pass the total, and none passes its weight.
///
/// # Errors
/// `FinancialInvariant` for a negative weight or an amount outside zero to the total; `Arithmetic` on overflow.
pub(crate) fn split(amount: i128, weights: &[i128]) -> Result<Vec<i128>> {
    if weights.iter().any(|w| *w < 0) {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    let total = weights
        .iter()
        .try_fold(0_i128, |sum, w| sum.checked_add(*w))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    if amount < 0 || amount > total {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    if amount == 0 {
        return Ok(vec![0; weights.len()]);
    }
    let mut shares = Vec::with_capacity(weights.len());
    let mut given = 0_i128;
    for &w in weights {
        let share = w
            .checked_mul(amount)
            .ok_or(MaterialCircuitError::Arithmetic)?
            / total;
        given += share;
        shares.push(share);
    }
    // Each floor loses less than one micro-unit, so fewer micro-units are left than there are weights.
    let mut left = amount - given;
    for (share, &w) in shares.iter_mut().zip(weights) {
        if left == 0 {
            break;
        }
        if *share < w {
            *share += 1;
            left -= 1;
        }
    }
    if left != 0 {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    Ok(shares)
}

/// Split `amount` over `weights` in proportion, with no bound by the weights: `floor(amount x weight / total)`
/// each, then the micro-units left one each to the weights above nothing in their order.
///
/// # Errors
/// `FinancialInvariant` for a negative amount or weight, or an amount with no weight to place it by;
/// `Arithmetic` on overflow.
pub(super) fn proportional(amount: i128, weights: &[i128]) -> Result<Vec<i128>> {
    let total = weights
        .iter()
        .try_fold(0_i128, |sum, w| sum.checked_add(*w))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    if amount < 0 || weights.iter().any(|w| *w < 0) || (amount > 0 && total == 0) {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    if amount == 0 {
        return Ok(vec![0; weights.len()]);
    }
    let mut shares = weights
        .iter()
        .map(|&w| {
            w.checked_mul(amount)
                .map(|x| x / total)
                .ok_or(MaterialCircuitError::Arithmetic)
        })
        .collect::<Result<Vec<_>>>()?;
    // Each floor loses less than one micro-unit, so fewer are left than there are weights above nothing.
    let mut left = amount - shares.iter().sum::<i128>();
    for (share, &w) in shares.iter_mut().zip(weights) {
        if left == 0 {
            break;
        }
        if w > 0 {
            *share += 1;
            left -= 1;
        }
    }
    Ok(shares)
}

/// A lender's payroll floor: the highest cash floor of its own restocking rows, as bills read it; below it a
/// business lends nothing (ADR362 R2).
#[must_use]
pub fn lending_floor(policies: &[ReplenishmentPolicy], lender: SiteId) -> Currency {
    Currency::from_micro_units(payroll_floor(policies, lender))
}

fn payroll_floor(policies: &[ReplenishmentPolicy], lender: SiteId) -> i128 {
    policies
        .iter()
        .filter(|p| p.buyer_site_id == lender)
        .map(|p| p.cash_floor.micro_units())
        .max()
        .unwrap_or(0)
        .max(0)
}

/// Each lender's idle cash: its cash above its payroll floor, nothing below it, in the lenders' order.
///
/// # Errors
/// The book's refusal for a lender without an account.
pub(crate) fn idle_cash(
    book: &MonetaryBook,
    policies: &[ReplenishmentPolicy],
    lenders: &[SiteId],
) -> Result<Vec<i128>> {
    lenders
        .iter()
        .map(|&lender| {
            let cash = book.cash(AccountId::Site(lender))?.micro_units();
            Ok(cash.saturating_sub(payroll_floor(policies, lender)).max(0))
        })
        .collect()
}

/// City PD's visit stays first. An account protecting creditors pays its offices together after service.
/// In a county protecting its force, service comes after the other offices (ADR362 R5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Place {
    Visit = 0,
    Protected = 1,
    FirstClass = 2,
    Unprotected = 3,
    Rest = 4,
}

/// The place of a standing row under `protects`.
pub(crate) fn place_of_row(row: &PublicAllocation, protects: DebtOrder) -> Place {
    if row.priority > 0 {
        return Place::Rest;
    }
    match row.treatment {
        PublicTransferTreatment::AgencyAppropriation => Place::Visit,
        PublicTransferTreatment::AgencyPayroll => place_of_force(protects),
        _ => Place::FirstClass,
    }
}

/// The place of City PD's force.
pub(crate) const fn place_of_force(protects: DebtOrder) -> Place {
    match protects {
        DebtOrder::Force => Place::Protected,
        DebtOrder::Creditors => Place::FirstClass,
    }
}

/// The place of the debt service.
pub(crate) const fn place_of_service(protects: DebtOrder) -> Place {
    match protects {
        DebtOrder::Creditors => Place::Protected,
        DebtOrder::Force => Place::Unprotected,
    }
}

/// The book, costs and movements of one public account's opening, and the events it writes.
pub(crate) struct DebtRun<'a> {
    pub period: u64,
    pub book: &'a mut MonetaryBook,
    pub costs: &'a mut CostClose,
    pub movements: &'a mut Vec<MoneyTransferReceipt>,
    pub events: &'a mut Vec<PublicDebtReceipt>,
}

impl DebtRun<'_> {
    fn record(
        &mut self,
        account: PublicAccountId,
        holder: SiteId,
        event: PublicDebtEvent,
        amount: i128,
    ) {
        if amount > 0 {
            self.events.push(PublicDebtReceipt {
                period: self.period,
                account,
                holder,
                event,
                amount: Currency::from_micro_units(amount),
            });
        }
    }

    fn transfer(
        &mut self,
        from: AccountId,
        to: AccountId,
        amount: i128,
        purpose: CashTransferPurpose,
    ) -> Result<()> {
        if amount > 0 {
            self.movements.push(self.book.transfer_cash(
                from,
                to,
                Currency::from_micro_units(amount),
                purpose,
            )?);
        }
        Ok(())
    }
}

/// The claim of `holder` in `debt`, added in holder order where it has none.
fn claim_of(debt: &mut DebtBook, holder: SiteId) -> &mut DebtClaim {
    let at = match debt.claims.binary_search_by_key(&holder, |c| c.holder) {
        Ok(at) => at,
        Err(at) => {
            let zero = super::zero();
            debt.claims.insert(
                at,
                DebtClaim {
                    holder,
                    principal: zero,
                    arrears: zero,
                    due: zero,
                },
            );
            at
        }
    };
    &mut debt.claims[at]
}

fn plus(a: Currency, b: i128) -> Result<Currency> {
    a.micro_units()
        .checked_add(b)
        .map(Currency::from_micro_units)
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// R3: where `free` is less than `need`, sell bonds for the difference to the lenders, in proportion to their
/// idle cash, as far as the room and that cash allow. Returns what was sold.
///
/// # Errors
/// The book's refusal; `Arithmetic` on overflow.
pub(crate) fn sell(
    run: &mut DebtRun<'_>,
    debt: &mut DebtBook,
    terms: &PublicDebtTerms,
    lenders: &[SiteId],
    policies: &[ReplenishmentPolicy],
    need: i128,
    free: i128,
) -> Result<i128> {
    let want = need.saturating_sub(free).max(0);
    if want == 0 {
        return Ok(0);
    }
    let room = room(terms, debt)?.micro_units();
    if room == 0 {
        return Ok(0);
    }
    let idle = idle_cash(run.book, policies, lenders)?;
    let available = idle
        .iter()
        .try_fold(0_i128, |sum, x| sum.checked_add(*x))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let sale = want.min(room).min(available);
    let account = debt.account;
    for (&lender, share) in lenders.iter().zip(split(sale, &idle)?) {
        if share == 0 {
            continue;
        }
        run.transfer(
            AccountId::Site(lender),
            AccountId::Public(account),
            share,
            CashTransferPurpose::PublicDebtSale,
        )?;
        let claim = claim_of(debt, lender);
        claim.principal = plus(claim.principal, share)?;
        run.record(account, lender, PublicDebtEvent::Sold, share);
    }
    Ok(sale)
}

/// R5: what each row and the service are paid from `free`, the rows offered `offers`, in the order a book with
/// `protects` pays them. Offices that are all paid at one place in it and can't all be paid in full are each cut in
/// proportion to what they were offered (D261230-a-short-budget-cuts-its-offices-together). Returns the rows' payments
/// in the rows' order and the service's.
///
/// # Errors
/// `FinancialInvariant` for mismatched rows and offers or invalid shares. `Arithmetic` on overflow.
pub(crate) fn ordered_payments(
    rows: &[PublicAllocation],
    offers: &[Currency],
    service: i128,
    free: i128,
    protects: DebtOrder,
) -> Result<(Vec<i128>, i128)> {
    if rows.len() != offers.len() {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    // The service stands as the last entry, after the rows.
    let mut order: Vec<(Place, usize)> = rows
        .iter()
        .enumerate()
        .map(|(at, row)| (place_of_row(row, protects), at))
        .collect();
    order.push((place_of_service(protects), rows.len()));
    // Stable: rows keep their order within a place.
    order.sort_by_key(|&(place, _)| place);
    let mut paid = vec![0_i128; rows.len() + 1];
    let mut remaining = free.max(0);
    for group in order.chunk_by(|a, b| a.0 == b.0) {
        if group[0].0 == Place::FirstClass {
            // The account has already borrowed all it can. The offices divide what is left over their actual
            // offers, including their caps, so that none is closed for coming last (G10 of the public agencies).
            let weights: Vec<_> = group
                .iter()
                .map(|&(_, i)| offers[i].micro_units())
                .collect();
            let full = weights
                .iter()
                .try_fold(0_i128, |sum, &w| sum.checked_add(w))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            if remaining < full {
                for (&(_, at), amount) in group.iter().zip(split(remaining, &weights)?) {
                    paid[at] = amount;
                }
                break;
            }
        }
        for &(_, at) in group {
            let asked = offers.get(at).map_or(service, |offer| offer.micro_units());
            let amount = asked.min(remaining).max(0);
            remaining -= amount;
            paid[at] = amount;
        }
    }
    let service_paid = paid.pop().ok_or(MaterialCircuitError::Arithmetic)?;
    Ok((paid, service_paid))
}

/// R4: pay `paid` of the service over the claims in proportion to what each has due, arrears first; what is
/// still due becomes arrears. Counts the skip and sets the rate.
///
/// # Errors
/// The book's refusal; `Arithmetic` on overflow.
pub(crate) fn settle_service(
    run: &mut DebtRun<'_>,
    debt: &mut DebtBook,
    terms: &PublicDebtTerms,
    paid: i128,
) -> Result<()> {
    let owed: Vec<i128> = debt
        .claims
        .iter()
        .map(|c| super::add(c.due, c.arrears).map(Currency::micro_units))
        .collect::<Result<_>>()?;
    let service: i128 = owed.iter().sum();
    let account = debt.account;
    for (claim, share) in debt.claims.iter_mut().zip(split(paid, &owed)?) {
        run.transfer(
            AccountId::Public(account),
            AccountId::Site(claim.holder),
            share,
            CashTransferPurpose::PublicDebtInterest,
        )?;
        run.record(account, claim.holder, PublicDebtEvent::Paid, share);
        let from_arrears = share.min(claim.arrears.micro_units());
        claim.arrears = plus(claim.arrears, -from_arrears)?;
        let left = plus(claim.due, from_arrears - share)?;
        run.record(
            account,
            claim.holder,
            PublicDebtEvent::Overdue,
            left.micro_units(),
        );
        claim.arrears = super::add(claim.arrears, left)?;
        claim.due = super::zero();
    }
    let skipped = u16::from(paid < service);
    debt.skips = ((debt.skips << 1) | skipped) & SKIP_WINDOW;
    debt.rate_bps = rate_after(terms, debt.skips);
    Ok(())
}

/// R3: where `free_after` passes one period of the rows, `standing`, repay principal with the excess, in
/// proportion to principal.
///
/// # Errors
/// The book's refusal; `Arithmetic` on overflow.
pub(crate) fn repay(
    run: &mut DebtRun<'_>,
    debt: &mut DebtBook,
    free_after: i128,
    standing: i128,
) -> Result<()> {
    let excess = free_after.saturating_sub(standing).max(0);
    let principal: Vec<i128> = debt
        .claims
        .iter()
        .map(|c| c.principal.micro_units())
        .collect();
    let total: i128 = principal.iter().sum();
    let repaid = excess.min(total);
    let account = debt.account;
    for (claim, share) in debt.claims.iter_mut().zip(split(repaid, &principal)?) {
        run.transfer(
            AccountId::Public(account),
            AccountId::Site(claim.holder),
            share,
            CashTransferPurpose::PublicDebtRepayment,
        )?;
        claim.principal = plus(claim.principal, -share)?;
        run.record(account, claim.holder, PublicDebtEvent::Repaid, share);
    }
    Ok(())
}

/// R4: charge each claim a period's interest on its principal and arrears at the book's rate, due at the next
/// opening, booked as the holder's distribution income. Claims owed nothing are dropped.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn charge(run: &mut DebtRun<'_>, debt: &mut DebtBook) -> Result<()> {
    let account = debt.account;
    for claim in &mut debt.claims {
        let charged = period_interest(super::add(claim.principal, claim.arrears)?, debt.rate_bps)?;
        claim.due = super::add(claim.due, charged)?;
        if charged.micro_units() > 0 {
            run.costs.distribution(
                AccountId::Public(account),
                AccountId::Site(claim.holder),
                charged,
            )?;
        }
        run.record(
            account,
            claim.holder,
            PublicDebtEvent::Charged,
            charged.micro_units(),
        );
    }
    debt.claims
        .retain(|c| claim_owed(c).is_ok_and(|x| x.micro_units() != 0));
    Ok(())
}

/// A book that owes nothing for each borrower the terms name that has none yet (ADR362 R9: it opens owing
/// nothing), in account order.
pub(crate) fn open_books(books: &mut Vec<DebtBook>, terms: &PublicDebtTerms) {
    for borrower in &terms.borrowers {
        if let Err(at) = books.binary_search_by_key(&borrower.account, |b| b.account) {
            books.insert(at, DebtBook::opening(borrower.account, terms));
        }
    }
}

pub(crate) fn canonicalize(books: &mut [DebtBook]) {
    books.sort_by_key(|b| b.account);
    for book in books {
        book.claims.sort_by_key(|c| c.holder);
    }
}

/// Books unique and in account order, of public accounts with a book; claims unique, in holder order, of sites
/// with accounts, no part negative and not all nothing; skips and receipts within the year.
///
/// # Errors
/// `FinancialInvariant` for the first book or claim that breaks the rule.
pub(crate) fn validate(book: &MonetaryBook, books: &[DebtBook]) -> Result<()> {
    let invalid = MaterialCircuitError::FinancialInvariant;
    if books.len() > MAX_MATERIAL_CIRCUIT_ROWS
        || books.windows(2).any(|w| w[0].account >= w[1].account)
    {
        return Err(invalid);
    }
    for debt in books {
        book.cash(AccountId::Public(debt.account))?;
        if debt.claims.len() > MAX_MATERIAL_CIRCUIT_ROWS
            || debt.skips & !SKIP_WINDOW != 0
            || debt.year.len() > DEBT_YEAR_PERIODS as usize
            || debt.year.iter().any(|received| received.micro_units() < 0)
            || debt.force_paid.micro_units() < 0
            || debt.force_paid > debt.force_asked
            || debt.claims.windows(2).any(|w| w[0].holder >= w[1].holder)
        {
            return Err(invalid);
        }
        for c in &debt.claims {
            book.cash(AccountId::Site(c.holder))?;
            let parts = [c.principal, c.arrears, c.due].map(Currency::micro_units);
            if parts.iter().any(|x| *x < 0) || parts.iter().all(|x| *x == 0) {
                return Err(invalid);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "debt_tests.rs"]
mod tests;
