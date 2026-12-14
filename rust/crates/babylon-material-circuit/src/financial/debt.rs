//! Public debt (ADR362, PER-393 step 2): a public account that spends in order may keep a debt book.
//!
//! Where the market policy carries `public_debt`, each borrower it names keeps one book: one claim for each holder
//! of its bonds, the rate it pays, the periods of the last year in which it skipped, which of two claims it pays
//! first when short, and what it received in the period that closed. At each opening, before the public funding
//! pays its rows, an account short of what it must pay in the period sells bonds to the businesses of its own
//! place out of their cash above their payroll floor, in proportion to that cash, as far as its room allows: its
//! bound (a number of periods of its receipts) less what it owes. It then pays City PD's visit first, then the
//! claim it protects, then its other first-class rows, then the claim it does not protect, then relief. What it
//! does not pay of the interest due stays owed as arrears; a period in which it does not pay all of it is a
//! skip, and each skip of the last 13 periods adds a step to its rate, never past the legal highest rate. Cash
//! above one period of its rows repays principal. Last it is charged the period's interest, due at the next
//! opening. Money moves only by transfers of existing cash; a claim holds none (ADR314 A8).

use super::{PublicAllocation, PublicTransferTreatment, Result};
use crate::{
    AccountId, MaterialCircuitError, MonetaryBook, PublicAccountId, ReplenishmentPolicy, SiteId,
    MAX_MATERIAL_CIRCUIT_ROWS,
};
use babylon_kernel::currency::Currency;

/// The periods of a year (the Director's year, ADR344 Q3), over which skips are counted and a yearly rate is
/// charged.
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
    /// The bound on what a borrower owes, in periods of its receipts.
    pub bound_periods: u32,
    /// The accounts that keep a book, in account order.
    pub borrowers: Vec<PublicDebtBorrower>,
}

/// One account that keeps a debt book and the businesses of its place that lend to it, in site order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicDebtBorrower {
    pub account: PublicAccountId,
    pub lenders: Vec<SiteId>,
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
    /// What it received in the period that closed: the taxes and payouts its budget follows.
    pub receipts: Currency,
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
            receipts: super::zero(),
        }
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

/// The room left to borrow: the bound, `bound_periods` times the receipts of the period that closed, less what
/// the account owes in principal and arrears; nothing at or over the bound.
///
/// # Errors
/// `Arithmetic` on overflow.
pub fn room(terms: &PublicDebtTerms, book: &DebtBook) -> Result<Currency> {
    let bound = book
        .receipts
        .micro_units()
        .checked_mul(i128::from(terms.bound_periods))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let owed = book.owed_against_bound()?.micro_units();
    Ok(Currency::from_micro_units(
        bound.checked_sub(owed).ok_or(MaterialCircuitError::Arithmetic)?.max(0),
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
        let share = w.checked_mul(amount).ok_or(MaterialCircuitError::Arithmetic)? / total;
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

/// A lender's payroll floor: the highest cash floor of its own restocking rows, as bills read it.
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

/// Where a row stands in a short account's order (ADR362 R5): City PD's visit, the claim protected, the other
/// first-class rows, the claim not protected, then the rest.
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
        DebtOrder::Creditors => Place::Unprotected,
    }
}

/// The place of the debt service.
pub(crate) const fn place_of_service(protects: DebtOrder) -> Place {
    match protects {
        DebtOrder::Creditors => Place::Protected,
        DebtOrder::Force => Place::Unprotected,
    }
}

pub(crate) fn canonicalize(books: &mut [DebtBook]) {
    books.sort_by_key(|b| b.account);
    for book in books {
        book.claims.sort_by_key(|c| c.holder);
    }
}

/// Books unique and in account order, of public accounts with a book; claims unique, in holder order, of sites
/// with accounts, no part negative and not all nothing; skips within the year.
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
            || debt.receipts.micro_units() < 0
            || debt.claims.windows(2).any(|w| w[0].holder >= w[1].holder)
        {
            return Err(invalid);
        }
        for c in &debt.claims {
            book.cash(AccountId::Site(c.holder))?;
            let parts = [c.principal, c.arrears, c.due].map(|x| x.micro_units());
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
