//! The street economy inside the close (ADR490). The caller gives the close, for each household group of a place,
//! what the group's people who go short lack and what the group spends on drugs, both decided by the rules of the
//! period before; after wages, support and rent, and before a household buys anything, the close moves the money.
//!
//! Nothing is made here. Buyers pay sellers, the owner of the trade and a supplier outside; what sellers still lack is
//! partly taken from homes and shops. Goods taken from a shop are booked as a sale the shop paid for itself: its cash
//! goes to the taker, who buys with it, so the shop ends the period without the goods and with nothing for them.
//! No hour of labour is entered for any of it: the cost book reads each payment as given without return.

use crate::valuation::CostClose;
use crate::{
    AccountId, CashTransferPurpose, CircuitAccounting, FinalDemandPrincipalId, JailedHousehold,
    MaterialCircuitError, MaterialCircuitState, MoneyTransferReceipt, SiteId,
};
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, MaterialCircuitError>;

const BPS: i128 = 10_000;

/// The figures of a place's street economy, each a field of the place's node that a mod can change.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Terms {
    /// Of what buyers pay, the part the sellers keep, in basis points.
    pub sellers_bps: u64,
    /// The part that goes to whoever runs the trade. The rest goes to the supplier outside.
    pub runners_bps: u64,
    /// Of what people lack, the most that selling makes up, in basis points: not everyone who goes short can sell.
    pub selling_bps: u64,
    /// Of what people still lack after selling, the part they take, in basis points.
    pub taken_bps: u64,
    /// Of what is taken, the part taken from shops; the rest is taken from homes.
    pub shops_bps: u64,
}

/// One household group of the place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub principal: FinalDemandPrincipalId,
    /// Its homes: a home is as likely to be robbed as any other.
    pub homes: u64,
    /// What its people who go short lack, in micro-units.
    pub short: i128,
    /// What it would spend on drugs, in micro-units.
    pub spends: i128,
    /// What its people in jail for the street would have brought home, in micro-units (ADR493).
    pub jailed: i128,
    /// What it did spend, what its people earned by selling, what they took and what was taken from it.
    pub spent: i128,
    pub earned: i128,
    pub took: i128,
    pub robbed: i128,
}

/// A place's street economy over one period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Book {
    pub terms: Terms,
    pub groups: Vec<Group>,
    /// The households that run the trade: owners, by what they own.
    pub runners: FinalDemandPrincipalId,
    /// The households outside the place that supply it.
    pub supplier: FinalDemandPrincipalId,
    /// The place's shops, each with its weight among them.
    pub shops: Vec<(SiteId, u64)>,
    /// The people of its groups who go to jail or come home as the period ends (ADR493), in the order of the accounts.
    pub jailed: Vec<JailedHousehold>,
    // What the period did.
    pub to_runners: i128,
    pub to_supplier: i128,
    pub from_shops: i128,
}

/// The period's payments, one row for each purpose, payer and payee.
type Payments = BTreeMap<(Kind, AccountId, AccountId), i128>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Sale,
    Theft,
}

/// `amount × part ÷ whole`, rounded down; nothing where the whole is nothing.
fn part_of(amount: i128, part: i128, whole: i128) -> Result<i128> {
    if whole == 0 {
        return Ok(0);
    }
    amount
        .checked_mul(part)
        .map(|product| product / whole)
        .ok_or(MaterialCircuitError::Arithmetic)
}

fn sum(rows: impl Iterator<Item = i128>) -> Result<i128> {
    let mut total = 0_i128;
    for row in rows {
        total = total
            .checked_add(row)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(total)
}

/// `amount` shared over `weights`, every micro-unit of it: the rows that rounding cut short get one more each, the
/// earliest first. No row gets more than its weight where the amount is no more than the weights' sum.
fn shared(amount: i128, weights: &[i128]) -> Result<Vec<i128>> {
    let whole = sum(weights.iter().copied())?;
    let mut rows = Vec::with_capacity(weights.len());
    let mut left = if whole == 0 { 0 } else { amount };
    for weight in weights {
        let row = part_of(amount, *weight, whole)?;
        left -= row;
        rows.push(row);
    }
    for (row, weight) in rows.iter_mut().zip(weights) {
        if left > 0 && (amount % whole) * (*weight % whole) % whole != 0 {
            *row += 1;
            left -= 1;
        }
    }
    Ok(rows)
}

impl Book {
    fn check(&self) -> Result<()> {
        let terms = self.terms;
        let (mut accounts, mut sites) = (BTreeSet::new(), BTreeSet::new());
        let sound = [self.to_runners, self.to_supplier, self.from_shops] == [0; 3]
            && self.shops.iter().all(|(site, _)| sites.insert(*site))
            && terms.sellers_bps > 0
            && terms.sellers_bps.saturating_add(terms.runners_bps) <= 10_000
            && terms.selling_bps <= 10_000
            && terms.taken_bps <= 10_000
            && terms.shops_bps <= 10_000
            && self.groups.iter().all(|row| {
                accounts.insert(row.principal)
                    && [row.earned, row.spent, row.robbed, row.took] == [0; 4]
                    && row.short >= 0
                    && row.spends >= 0
                    && row.jailed >= 0
                    && row.principal != self.supplier
            })
            && self.runners != self.supplier;
        if sound {
            Ok(())
        } else {
            Err(MaterialCircuitError::StreetInvariant)
        }
    }

    /// The period's payments. `cash` is each account's money as the step begins.
    ///
    /// # Errors
    /// `StreetInvariant` for figures out of range, a book that has closed already, the same purse twice or an account
    /// that is not there; `Arithmetic` on overflow.
    fn close(&mut self, cash: impl Fn(AccountId) -> Option<i128>) -> Result<Payments> {
        self.check()?;
        let mut payments = Payments::new();
        let purse = |account| {
            cash(account)
                .filter(|amount| *amount >= 0)
                .ok_or(MaterialCircuitError::StreetInvariant)
        };
        purse(AccountId::Household(self.runners))?;
        purse(AccountId::Household(self.supplier))?;
        let mut purses = Vec::with_capacity(self.groups.len());
        for row in &self.groups {
            purses.push(purse(AccountId::Household(row.principal))?);
        }
        self.sell(&mut purses, &mut payments)?;
        let mut tills = Vec::with_capacity(self.shops.len());
        for (site, _) in &self.shops {
            tills.push(purse(AccountId::Site(*site))?);
        }
        self.take(&purses, &tills, &mut payments)?;
        Ok(payments)
    }

    /// People who go short sell: as much as covers the part of what they lack that selling can, less what those in jail
    /// would have sold, and no more than buyers have money for.
    fn sell(&mut self, purses: &mut [i128], payments: &mut Payments) -> Result<()> {
        let offers: Vec<i128> = self
            .groups
            .iter()
            .zip(purses.iter())
            .map(|(row, purse)| row.spends.min(*purse).max(0))
            .collect();
        let offered = sum(offers.iter().copied())?;
        let mut lacks = Vec::with_capacity(self.groups.len());
        for row in &self.groups {
            let sells = part_of(row.short, self.terms.selling_bps.into(), BPS)?;
            lacks.push((sells - row.jailed).max(0));
        }
        let room = part_of(offered, self.terms.sellers_bps.into(), BPS)?;
        let sold = room.min(sum(lacks.iter().copied())?);
        // The trade is as large as its sellers make it.
        let trade = part_of(sold, BPS, self.terms.sellers_bps.into())?.min(offered);
        let runners = part_of(trade, self.terms.runners_bps.into(), BPS)?;
        let count = self.groups.len();
        let mut payees = shared(sold, &lacks)?;
        payees.push(runners);
        payees.push(trade - sold - runners);
        for (at, paid) in shared(trade, &offers)?.into_iter().enumerate() {
            self.groups[at].spent = paid;
            purses[at] -= paid;
            for (to, amount) in shared(paid, &payees)?.into_iter().enumerate() {
                // The next buyer pays what is still owed, so rounding never pays anyone twice.
                payees[to] -= amount;
                let seller = match self.groups.get_mut(to) {
                    Some(row) => {
                        row.earned += amount;
                        row.principal
                    }
                    None if to == count => {
                        self.to_runners += amount;
                        self.runners
                    }
                    None => {
                        self.to_supplier += amount;
                        self.supplier
                    }
                };
                let buyer = AccountId::Household(self.groups[at].principal);
                pay(payments, Kind::Sale, buyer, seller, amount);
            }
        }
        Ok(())
    }

    /// Of what they still lack, people take a part: from shops, and from homes as likely one as another.
    fn take(&mut self, purses: &[i128], tills: &[i128], payments: &mut Payments) -> Result<()> {
        let mut wants = Vec::with_capacity(self.groups.len());
        for row in &self.groups {
            let left = (row.short - row.earned).max(0);
            // What people in jail would have brought home is first what they would have sold.
            let sells = part_of(row.short, self.terms.selling_bps.into(), BPS)?;
            let inside = (row.jailed - sells).max(0);
            wants.push((part_of(left, self.terms.taken_bps.into(), BPS)? - inside).max(0));
        }
        let wanted = sum(wants.iter().copied())?;
        let from_shops = part_of(wanted, self.terms.shops_bps.into(), BPS)?;
        let weights: Vec<i128> = self.shops.iter().map(|(_, w)| i128::from(*w)).collect();
        for (at, amount) in shared(from_shops, &weights)?.into_iter().enumerate() {
            let amount = amount.min(tills[at]).max(0);
            self.from_shops += amount;
            let shop = AccountId::Site(self.shops[at].0);
            self.hand_out(shop, amount, &mut wants, payments)?;
        }
        let homes: Vec<i128> = self.groups.iter().map(|row| row.homes.into()).collect();
        for (at, amount) in shared(wanted - from_shops, &homes)?.into_iter().enumerate() {
            let amount = amount.min(purses[at]).max(0);
            self.groups[at].robbed = amount;
            let victim = AccountId::Household(self.groups[at].principal);
            self.hand_out(victim, amount, &mut wants, payments)?;
        }
        Ok(())
    }

    fn hand_out(
        &mut self,
        victim: AccountId,
        amount: i128,
        wants: &mut [i128],
        payments: &mut Payments,
    ) -> Result<()> {
        let shares = shared(amount, wants)?;
        for ((row, left), amount) in self.groups.iter_mut().zip(wants).zip(shares) {
            *left -= amount;
            row.took += amount;
            pay(payments, Kind::Theft, victim, row.principal, amount);
        }
        Ok(())
    }
}

/// One payment. What passes between people of one group stays in its purse and is no payment.
fn pay(
    payments: &mut Payments,
    kind: Kind,
    from: AccountId,
    to: FinalDemandPrincipalId,
    amount: i128,
) {
    let to = AccountId::Household(to);
    if amount > 0 && from != to {
        *payments.entry((kind, from, to)).or_insert(0) += amount;
    }
}

/// The street economy of the period: what is sold and taken, checked and paid.
///
/// # Errors
/// As [`Book::close`]; the monetary book's refusal or `RowLimit` for the payments.
pub(crate) fn settle(
    opened: Option<&Book>,
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Option<Book>> {
    let Some(opened) = opened else {
        return Ok(None);
    };
    let mut street = opened.clone();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(MaterialCircuitError::StreetInvariant);
    };
    let payments =
        street.close(|account| economy.book.cash(account).ok().map(Currency::micro_units))?;
    for ((kind, payer, payee), amount) in payments {
        if u32::try_from(money_transfers.len()).map_or(true, |rows| rows == u32::MAX) {
            return Err(MaterialCircuitError::RowLimit);
        }
        let amount = Currency::from_micro_units(amount);
        let purpose = match kind {
            Kind::Sale => CashTransferPurpose::StreetSale,
            Kind::Theft => CashTransferPurpose::Theft,
        };
        money_transfers.push(economy.book.transfer_cash(payer, payee, amount, purpose)?);
        costs.cash_gift(payer, payee, amount)?;
    }
    Ok(Some(street))
}

#[cfg(test)]
#[path = "street_tests.rs"]
mod tests;
