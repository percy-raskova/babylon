//! The homes people own (ADR431): the loans on them, who misses a payment, and how a home is lost to its lender
//! by the law's own steps. Whole homes and whole micro-units only, as the rest of the homes ([`super::book`]).
//!
//! A group's homes with a loan at one lender are one row. Every home of it owes the same payment, and its loans end
//! one after another, evenly from the soonest to the latest. A home that misses its payment moves one step a period:
//! late for as long as the law gives, then a notice, then the sale. Until the sale it can pay everything it missed
//! and be square again. After the sale its owner may stay for the periods the law gives to buy the home back. Then
//! the home waits for the court's officers, who clear it like any other home under an order, and it is the lender's to
//! sell.

use super::book::{self, Payments, Result};
use super::HousingPaymentKind;
use crate::{AccountId, CompanyId, MaterialCircuitError};

/// The most periods a loan can be late before its lender may give notice, whatever the place's law says.
pub const LATE_STEPS: usize = 6;
/// The most periods an owner can have to buy a sold home back.
pub const REDEEM_STEPS: usize = 13;
const BILLION: i128 = 1_000_000_000;
/// Part of a loan, in basis points of what was borrowed, above which the law gives the shorter time to buy back.
const BPS: i128 = 10_000;

/// The figures of a place's home loans, each a field of the place's market that a mod can change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LoanTerms {
    /// The interest of a period, in billionths of what is owed.
    pub rate: u64,
    /// Periods a payment is late before the lender may give notice.
    pub late_periods: u64,
    /// Periods to buy the home back after the sale, for a loan of which most is still owed.
    pub redeem_periods: u64,
    /// The same, for a loan of which a good part is paid.
    pub long_redeem_periods: u64,
    /// The part of the first debt, in basis points, above which most of it counts as still owed.
    pub mostly_owed_bps: u64,
}

/// One group's homes with a loan at one lender.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loans {
    /// The group, by its place in the book.
    pub group: usize,
    /// Homes whose payments are square.
    pub square: u64,
    /// Homes behind, by the payments they have missed: one, two and so on.
    pub late: [u64; LATE_STEPS],
    /// Homes whose sale has been given notice of.
    pub noticed: u64,
    /// Homes sold, by the periods left to buy them back: one, two and so on.
    pub redeeming: [u64; REDEEM_STEPS],
    /// Homes whose time is over, waiting for the court's officers.
    pub ordered: u64,
    /// Homes the lender holds and has not sold on.
    pub unsold: u64,
    /// Homes behind or sold whose owners are in the owners' committee.
    pub committee: u64,
    /// What the homes not yet sold owe on their loans, their missed payments aside.
    pub owed: i128,
    /// What was borrowed on them.
    pub borrowed: i128,
    /// What was owed on the homes sold and not yet sold on.
    pub called: i128,
    /// What each home pays a period.
    pub payment: i128,
    /// Periods until the first of the loans is paid, and until the last is.
    pub soonest: u64,
    pub latest: u64,
    // What the period did.
    pub interest: i128,
    pub principal: i128,
    /// Homes whose loan ended, paid.
    pub paid_off: u64,
    /// Homes sold by the law's sale.
    pub foreclosed: u64,
    /// Homes cleared by the court's officers.
    pub put_out: u64,
    /// Homes the officers left because people stood at their doors.
    pub stopped: u64,
}

impl Loans {
    /// Homes behind and not yet sold.
    #[must_use]
    pub fn behind(&self) -> u64 {
        self.late.iter().sum::<u64>() + self.noticed
    }
    /// Homes that owe payments.
    #[must_use]
    pub fn paying(&self) -> u64 {
        self.square + self.behind()
    }
    /// Homes sold whose owners still live in them.
    #[must_use]
    pub fn leaving(&self) -> u64 {
        self.redeeming.iter().sum::<u64>() + self.ordered
    }
    /// Homes whose owners stand to lose them, before the sale or after it.
    #[must_use]
    pub fn losing(&self) -> u64 {
        self.behind() + self.leaving()
    }
    /// Homes this row's households live in.
    #[must_use]
    pub fn lived_in(&self) -> u64 {
        self.paying() + self.leaving()
    }
    /// What one home owes, its missed payments aside.
    #[must_use]
    pub fn owed_each(&self) -> i128 {
        self.owed / i128::from(self.paying().max(1))
    }

    /// The payments a home `missed` behind must find to be square: those it missed and this period's.
    fn cost(&self, missed: usize, homes: u64) -> Result<i128> {
        let payments = i128::try_from(missed + 1).map_err(|_| MaterialCircuitError::Arithmetic)?;
        book::times(self.payment, homes)?
            .checked_mul(payments)
            .ok_or(MaterialCircuitError::Arithmetic)
    }

    /// The homes that owe, each kind by the payments it has missed. The kinds are in the law's order, the furthest
    /// behind first.
    fn kinds(&self, late_periods: usize) -> Vec<(usize, u64)> {
        let mut rows = vec![(late_periods + 1, self.noticed)];
        rows.extend((1..=late_periods).rev().map(|n| (n, self.late[n - 1])));
        rows.push((0, self.square));
        rows
    }

    /// One period of the row: who pays, who falls behind, and what the law does. `short` tells, for homes behind
    /// and homes square, how many of each kind lack the payment; `left` is the money its homes can hand over.
    ///
    /// # Errors
    /// `HousingInvariant` for terms past the law's steps; `Arithmetic` for a sum past its range.
    pub(super) fn collect(
        &mut self,
        terms: LoanTerms,
        left: i128,
        short: impl Fn(&[u64], &[u64]) -> (Vec<u64>, Vec<u64>),
        household: AccountId,
        lender: CompanyId,
        payments: &mut Payments,
    ) -> Result<()> {
        let late_periods = usize::try_from(terms.late_periods)
            .ok()
            .filter(|n| (1..=LATE_STEPS).contains(n))
            .ok_or(MaterialCircuitError::HousingInvariant)?;
        self.interest = 0;
        self.principal = 0;
        self.paid_off = 0;
        self.foreclosed = 0;
        self.put_out = 0;
        self.stopped = 0;
        self.wait_out_the_sale();
        let kinds = self.kinds(late_periods);
        let homes: Vec<u64> = kinds.iter().map(|(_, homes)| *homes).collect();
        let (square, behind) = homes
            .split_last()
            .ok_or(MaterialCircuitError::HousingInvariant)?;
        let (mut lacking, new) = short(behind, &[*square]);
        lacking.extend(new);
        let due =
            kinds
                .iter()
                .zip(&lacking)
                .try_fold(0_i128, |sum, ((missed, homes), lacking)| {
                    sum.checked_add(self.cost(*missed, homes - lacking)?)
                        .ok_or(MaterialCircuitError::Arithmetic)
                })?;
        if due > left {
            for ((_, homes), lacking) in kinds.iter().zip(&mut lacking) {
                let pays = part_money(i128::from(homes - *lacking), left.max(0), due)?;
                *lacking =
                    homes - u64::try_from(pays).map_err(|_| MaterialCircuitError::Arithmetic)?;
            }
        }
        let mut paid = 0_u64;
        let mut square = 0;
        for ((missed, homes), lacking) in kinds.iter().zip(&lacking) {
            let pays = homes - lacking;
            square += pays;
            let count = u64::try_from(missed + 1).map_err(|_| MaterialCircuitError::Arithmetic)?;
            paid = pays
                .checked_mul(count)
                .and_then(|n| n.checked_add(paid))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        self.take(terms.rate, paid, household, lender, payments)?;
        self.step(terms, &lacking, square, late_periods)?;
        self.committee = self.committee.min(self.losing());
        self.end_loans()
    }

    /// `paid` payments reach the lender: the interest on what a home owes, and the rest off the loan.
    fn take(
        &mut self,
        rate: u64,
        paid: u64,
        household: AccountId,
        lender: CompanyId,
        payments: &mut Payments,
    ) -> Result<()> {
        let total = book::times(self.payment, paid)?;
        let each = part_money(self.owed_each(), i128::from(rate), BILLION)?.min(self.payment);
        self.principal = (total - book::times(each, paid)?).min(self.owed);
        self.interest = total - self.principal;
        self.owed -= self.principal;
        for (kind, amount) in [
            (HousingPaymentKind::HomeLoanInterest, self.interest),
            (HousingPaymentKind::HomeLoanPrincipal, self.principal),
        ] {
            payments.add(kind, household, AccountId::Company(lender), amount)?;
        }
        Ok(())
    }

    /// Those who lacked the payment move one step on; the sale of those already given notice closes their loan.
    fn step(
        &mut self,
        terms: LoanTerms,
        lacking: &[u64],
        square: u64,
        late_periods: usize,
    ) -> Result<()> {
        let paying = self.paying();
        // In the law's order: given notice, late from the longest to one payment, and square.
        let sold = lacking[0];
        let called = book::part_of(self.owed, sold, paying)?;
        let mostly = self
            .owed
            .checked_mul(BPS)
            .ok_or(MaterialCircuitError::Arithmetic)?
            > self
                .borrowed
                .checked_mul(i128::from(terms.mostly_owed_bps))
                .ok_or(MaterialCircuitError::Arithmetic)?;
        self.borrowed -= book::part_of(self.borrowed, sold, paying)?;
        self.owed -= called;
        self.called += called;
        self.foreclosed = sold;
        self.noticed = lacking[1];
        self.late = [0; LATE_STEPS];
        for missed in 2..=late_periods {
            // The homes that had missed one payment fewer.
            self.late[missed - 1] = lacking[late_periods + 2 - missed];
        }
        self.late[0] = lacking[late_periods + 1];
        self.square = square;
        let periods = if mostly {
            terms.redeem_periods
        } else {
            terms.long_redeem_periods
        };
        let slot = usize::try_from(periods)
            .ok()
            .filter(|n| (1..=REDEEM_STEPS).contains(n))
            .ok_or(MaterialCircuitError::HousingInvariant)?;
        self.redeeming[slot - 1] += sold;
        Ok(())
    }

    /// A period of the time to buy a sold home back goes by; where it is over, the home waits for the officers.
    fn wait_out_the_sale(&mut self) {
        self.ordered += self.redeeming[0];
        self.redeeming.rotate_left(1);
        self.redeeming[REDEEM_STEPS - 1] = 0;
    }

    /// The loans that reach their end this period are paid, and their homes are free of debt.
    fn end_loans(&mut self) -> Result<()> {
        if self.latest == 0 {
            return Ok(());
        }
        let ending = if self.soonest <= 1 {
            self.paying() / self.latest
        } else {
            0
        };
        self.latest -= 1;
        self.soonest = self.soonest.saturating_sub(1).max(1);
        // A home behind has not paid its loan, whatever its age.
        self.paid_off = ending.min(self.square);
        self.borrowed -= book::part_of(self.borrowed, self.paid_off, self.paying())?;
        self.square -= self.paid_off;
        if self.paying() == 0 {
            // A last rounding of what was owed goes with the last loan.
            self.owed = 0;
            self.borrowed = 0;
        }
        Ok(())
    }

    /// The court's officers clear `out` of the homes whose time is over; the lender holds them. `stopped` more stay
    /// because people stood at their doors, and the lender must ask for the order again.
    pub(super) fn clear(&mut self, out: u64, stopped: u64) {
        self.ordered -= out + stopped;
        self.redeeming[0] += stopped;
        self.put_out = out;
        self.stopped = stopped;
        self.unsold += out;
        self.committee = self.committee.min(self.losing());
    }

    /// As many as `out` of the homes that are square leave the place, with their debt; answers how many did.
    pub(super) fn leave(&mut self, out: u64) -> Result<u64> {
        let gone = out.min(self.square);
        self.owed -= book::part_of(self.owed, gone, self.paying())?;
        self.borrowed -= book::part_of(self.borrowed, gone, self.paying())?;
        self.square -= gone;
        Ok(gone)
    }

    /// A landlord takes `homes` of those the lender holds, and what was owed on them goes with them.
    pub(super) fn sell(&mut self, homes: u64) -> Result<i128> {
        let called = book::part_of(self.called, homes, self.leaving() + self.unsold)?;
        self.called -= called;
        self.unsold -= homes;
        Ok(called)
    }
}

/// `amount × part ÷ whole`, rounded down, for money at or above nothing and a whole above it.
fn part_money(amount: i128, part: i128, whole: i128) -> Result<i128> {
    amount
        .checked_mul(part)
        .map(|product| product / whole.max(1))
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// What a group has in the homes it owns: its homes by where their loans stand, and their price less what is owed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stake {
    /// Homes with no loan.
    pub paid_off: u64,
    /// Homes with a loan and every payment made.
    pub square: u64,
    /// Homes with missed payments, and homes sold that their owners still live in.
    pub behind: u64,
    /// Homes that owe more than their price.
    pub under_water: u64,
    /// The price of its homes less what is owed on each, and nothing for a home that owes more.
    pub equity: i128,
}

/// A place's owned homes: what a home costs, and the loans on them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owners {
    pub terms: LoanTerms,
    /// The price of a home.
    pub price: i128,
    /// The company the loans are owed to.
    pub lender: Option<CompanyId>,
    pub loans: Vec<Loans>,
}

impl Owners {
    /// Homes the lender holds.
    #[must_use]
    pub fn unsold(&self) -> u64 {
        self.loans.iter().map(|row| row.unsold).sum()
    }

    /// Homes the lender held through the whole period: nobody bought them.
    #[must_use]
    pub fn stood_unsold(&self) -> u64 {
        self.loans.iter().map(|row| row.unsold - row.put_out).sum()
    }

    /// What the group at `group` has in the `owned` homes it lives in.
    ///
    /// # Errors
    /// `Arithmetic` for a sum past its range.
    pub fn stake(&self, group: usize, owned: u64) -> Result<Stake> {
        let mut stake = Stake {
            paid_off: owned,
            ..Stake::default()
        };
        for row in self.loans.iter().filter(|row| row.group == group) {
            stake.paid_off = stake
                .paid_off
                .checked_sub(row.lived_in())
                .ok_or(MaterialCircuitError::HousingInvariant)?;
            stake.square += row.square;
            stake.behind += row.behind() + row.leaving();
            let (under_water, equity) = self.owned_of(row)?;
            stake.under_water += under_water;
            stake.equity += equity;
        }
        stake.equity = stake
            .equity
            .checked_add(book::times(self.price, stake.paid_off)?)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(stake)
    }

    /// Of the homes of `row` that owe, those that owe more than their price, and what the others are worth past their
    /// debt. A loan owes by its age: the row's debt is spread over its ages as their payments are worth today.
    fn owned_of(&self, row: &Loans) -> Result<(u64, i128)> {
        let paying = row.paying();
        if paying == 0 || row.latest < row.soonest || row.soonest == 0 {
            return Ok((0, 0));
        }
        let mut left = 0_i128;
        let mut ages = Vec::new();
        for period in 1..=row.latest {
            left = part_money(
                left + row.payment,
                BILLION,
                BILLION + i128::from(self.terms.rate),
            )?;
            if period >= row.soonest {
                ages.push(left);
            }
        }
        let all: i128 = ages.iter().sum();
        let count = i128::try_from(ages.len()).map_err(|_| MaterialCircuitError::Arithmetic)?;
        let each = part_money(row.owed, count, i128::from(paying))?;
        let (mut under, mut past) = (0_i128, 0_i128);
        for age in ages {
            let owes = part_money(age, each, all)?;
            if owes > self.price {
                under += 1;
            } else {
                past += self.price - owes;
            }
        }
        let under = part_money(i128::from(paying), under, count)?;
        Ok((
            u64::try_from(under).map_err(|_| MaterialCircuitError::Arithmetic)?,
            part_money(past, i128::from(paying), count)?,
        ))
    }

    /// The owners' committee grows by the homes an organizer reached, over the rows by the homes that stand to be
    /// lost and are not in it.
    pub fn organize(&mut self, homes: u64) {
        let free: Vec<u64> = self
            .loans
            .iter()
            .map(|row| row.losing() - row.committee)
            .collect();
        for (row, homes) in self.loans.iter_mut().zip(book::apportion(homes, &free)) {
            row.committee += homes;
        }
    }

    /// `homes` of those the lender holds, over the groups they were taken from.
    pub(super) fn split_sale(&self, homes: u64) -> Vec<u64> {
        let held: Vec<u64> = self.loans.iter().map(|row| row.unsold).collect();
        book::apportion(homes, &held)
    }
}

#[cfg(test)]
#[path = "owners_tests.rs"]
mod tests;
