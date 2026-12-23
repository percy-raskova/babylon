//! Bills between businesses (PER-393, credit step 1): commercial credit at restocking.
//!
//! Where the market policy sets `bills_between_businesses`, a maker sells to a business buyer on terms when the
//! buyer's cash above its floor does not pay for what it orders. The maker extends the credit out of its own cash
//! above its payroll floor, so it cannot starve itself to extend it, and extends none to a buyer that owes it an
//! overdue bill. The credit is money the maker advances the buyer for the goods it buys of that maker, paid in the
//! same step as the order's purchase, so the order is funded as every other order is: the maker's cash falls by
//! the credit, and rises again when the goods are delivered and the order settles. The buyer owes the maker the
//! credit as a bill, due at the next close's open before wages.
//!
//! One record a pair of maker and buyer holds what falls due at the next open and what is overdue. At the open
//! the bills of two businesses that owe each other cancel first (Marx's bills that cancel out, III ch.25), the
//! overdue part before the part due; then each debtor, in the order of the debtors, pays what its cash pays,
//! overdue bills before bills due, its makers in their order. What was overdue before the open and is still unpaid
//! is written off, a loss to the maker and a gain to the buyer in their income statements (ADR398). What is still
//! due becomes overdue, and the maker extends the buyer no credit while any of it is unpaid. No maker extends
//! credit to a business in the period its debt is written off. Bills move no money themselves; every movement is an
//! ordinary cash transfer, so the conservation of money is unchanged. No premium is charged until a bank rate exists.

use super::Result;
use crate::valuation::CostClose;
use crate::OrderId;
use crate::{
    AccountId, CashTransferPurpose, CircuitAccounting, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, MonetaryBook, MoneyTransferReceipt, ReplenishmentPolicy, SiteId,
    MAX_MATERIAL_CIRCUIT_ROWS,
};
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

/// What one buyer owes one maker on bills: what falls due at the next open and what is overdue since the last.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bill {
    /// The maker that sold on terms.
    pub creditor: SiteId,
    /// The business that bought on terms.
    pub debtor: SiteId,
    /// Falls due at the next open, before wages.
    pub due: Currency,
    /// Fell due at an open and was not paid; paid or written off at the next.
    pub overdue: Currency,
}

/// What happened to a bill at one close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum BillEvent {
    /// The maker extended the buyer credit at restocking; the bill due grew by it.
    Drawn = 1,
    /// The buyer paid back at once credit drawn for goods its maker did not send.
    Returned = 2,
    /// Two businesses that owe each other cancelled this much of their bills.
    Cancelled = 3,
    /// The buyer paid this much of the bill in cash at the open.
    Paid = 4,
    /// This much fell due at the open and was not paid: it is overdue, and the maker extends the buyer nothing
    /// more until the buyer has paid all it owes.
    Overdue = 5,
    /// The buyer had not paid this much one period after it fell overdue, and the maker wrote it off: the maker's
    /// loss and the buyer's gain (ADR398).
    WrittenOff = 6,
}

impl BillEvent {
    /// The event's tag in receipt bytes.
    #[must_use]
    pub const fn tag(self) -> u8 {
        self as u8
    }

    /// The event of a tag in receipt bytes.
    #[must_use]
    pub const fn of_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Drawn),
            2 => Some(Self::Returned),
            3 => Some(Self::Cancelled),
            4 => Some(Self::Paid),
            5 => Some(Self::Overdue),
            6 => Some(Self::WrittenOff),
            _ => None,
        }
    }
}

/// One thing that happened to the bill of one maker and one buyer at one close, and the money it concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BillReceipt {
    /// The period that closed.
    pub period: u64,
    /// The maker that sold on terms.
    pub creditor: SiteId,
    /// The business that bought on terms.
    pub debtor: SiteId,
    pub event: BillEvent,
    /// Always more than nothing.
    pub amount: Currency,
}

/// Whether the catalog's market policy asks for bills between businesses.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.bills_between_businesses)
}

pub(crate) fn canonicalize(bills: &mut [Bill]) {
    bills.sort_by_key(|bill| (bill.creditor, bill.debtor));
}

/// Records unique and sorted by maker and buyer, of two distinct businesses with accounts, no part negative and
/// not both parts nothing.
///
/// # Errors
/// `FinancialInvariant` for the first record that breaks the rule; the book's refusal for a missing account.
pub(crate) fn validate(book: &MonetaryBook, bills: &[Bill]) -> Result<()> {
    let invalid = MaterialCircuitError::FinancialInvariant;
    if bills.len() > MAX_MATERIAL_CIRCUIT_ROWS {
        return Err(invalid);
    }
    for bill in bills {
        book.cash(AccountId::Site(bill.creditor))?;
        book.cash(AccountId::Site(bill.debtor))?;
        if bill.creditor == bill.debtor
            || bill.due.micro_units() < 0
            || bill.overdue.micro_units() < 0
            || (bill.due.micro_units() == 0 && bill.overdue.micro_units() == 0)
        {
            return Err(invalid);
        }
    }
    if bills
        .windows(2)
        .any(|w| (w[0].creditor, w[0].debtor) >= (w[1].creditor, w[1].debtor))
    {
        return Err(invalid);
    }
    Ok(())
}

fn bills_mut(state: &mut MaterialCircuitState) -> Result<(&mut MonetaryBook, &mut Vec<Bill>)> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    let economy = &mut **economy;
    Ok((&mut economy.book, &mut economy.financial.bills))
}

fn money(value: i128) -> Currency {
    Currency::from_micro_units(value)
}

fn plus(a: Currency, b: i128) -> Result<Currency> {
    a.micro_units()
        .checked_add(b)
        .map(money)
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// What each business owes on its bills, due and overdue. The makers are paid at the next open before wages, so
/// money a business owes on bills is not money it can plan on, keep for machines or pay its owners (ADR398).
#[derive(Debug, Clone, Default)]
pub(crate) struct Owing(BTreeMap<SiteId, i128>);

impl Owing {
    /// What the state's bills add up to, by debtor.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(crate) fn of(bills: &[Bill]) -> Result<Self> {
        let mut rows = BTreeMap::new();
        for bill in bills {
            let sum = rows.entry(bill.debtor).or_insert(0_i128);
            *sum = sum
                .checked_add(owed(bill)?)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        Ok(Self(rows))
    }

    /// What `site` owes.
    pub(crate) fn by(&self, site: SiteId) -> i128 {
        self.0.get(&site).copied().unwrap_or(0)
    }

    /// What is left of `cash` once `site` has paid its bills; under nothing where they are more than it holds.
    pub(crate) fn after_bills(&self, site: SiteId, cash: i128) -> i128 {
        cash.saturating_sub(self.by(site))
    }
}

/// What the makers of a restocking pass keep of their cash before they sell on terms.
#[derive(Debug)]
pub(crate) struct Lending {
    /// The money each maker opens its next period on (ADR383), its captured payroll floor at least.
    keeps: BTreeMap<SiteId, i128>,
    /// The businesses a maker wrote debt off for at this period's open: nobody sells to them on terms in it.
    failed: BTreeSet<SiteId>,
}

impl Lending {
    /// Read as the pass begins.
    ///
    /// # Errors
    /// What the reading of the crews refuses.
    pub(crate) fn of(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        policies: &[ReplenishmentPolicy],
        settled: &[BillReceipt],
    ) -> Result<Self> {
        let failed = settled
            .iter()
            .filter(|row| row.event == BillEvent::WrittenOff)
            .map(|row| row.debtor)
            .collect();
        let mut keeps = if crate::recurring::crews::asked_for(catalog) {
            crate::recurring::crews::standing(catalog, state)?
        } else {
            BTreeMap::new()
        };
        for policy in policies {
            let kept = keeps.entry(policy.buyer_site_id).or_insert(0);
            *kept = policy.cash_floor.micro_units().max(*kept);
        }
        Ok(Self { keeps, failed })
    }
}

/// What a maker may extend this buyer on terms now: its cash above what it opens its next period on and owes on
/// its own bills, nothing where the buyer owes it an overdue bill, had debt written off at this period's open or
/// is the maker itself. Credit extended earlier in the pass has already left its cash.
pub(crate) fn room(
    state: &MaterialCircuitState,
    lending: &Lending,
    owing: &Owing,
    maker: SiteId,
    buyer: SiteId,
) -> Result<i128> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(MaterialCircuitError::MonetaryInvariant);
    };
    if maker == buyer
        || lending.failed.contains(&buyer)
        || economy
            .financial
            .bills
            .binary_search_by_key(&(maker, buyer), |b| (b.creditor, b.debtor))
            .is_ok_and(|i| economy.financial.bills[i].overdue.micro_units() > 0)
    {
        return Ok(0);
    }
    let cash = economy.book.cash(AccountId::Site(maker))?.micro_units();
    let kept = lending.keeps.get(&maker).copied().unwrap_or(0);
    Ok(owing.after_bills(maker, cash).saturating_sub(kept).max(0))
}

/// Deal `room` over the buyers' `shortfalls` in proportion, rounded down, the units of money left over one each to
/// the largest remainders, ties to the earlier buyer. The sum is `room` limited to the sum of the shortfalls; no
/// share passes its shortfall.
pub(crate) fn deal(room: i128, shortfalls: &[i128]) -> Result<Vec<i128>> {
    let total = shortfalls
        .iter()
        .try_fold(0_i128, |sum, &s| sum.checked_add(s.max(0)))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let dealt = room.max(0).min(total);
    if dealt == total {
        return Ok(shortfalls.iter().map(|&s| s.max(0)).collect());
    }
    let mut shares = Vec::with_capacity(shortfalls.len());
    let mut remainders = Vec::with_capacity(shortfalls.len());
    let mut floors = 0_i128;
    for (index, &shortfall) in shortfalls.iter().enumerate() {
        let product = u128::try_from(dealt)
            .ok()
            .zip(u128::try_from(shortfall.max(0)).ok())
            .and_then(|(a, b)| a.checked_mul(b))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let whole = u128::try_from(total).map_err(|_| MaterialCircuitError::Arithmetic)?;
        let share =
            i128::try_from(product / whole).map_err(|_| MaterialCircuitError::Arithmetic)?;
        let remainder = product % whole;
        floors = floors
            .checked_add(share)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        shares.push(share);
        remainders.push((std::cmp::Reverse(remainder), index));
    }
    remainders.sort_unstable();
    let left = usize::try_from(dealt - floors).map_err(|_| MaterialCircuitError::Arithmetic)?;
    for &(_, index) in remainders.iter().take(left) {
        shares[index] += 1;
    }
    Ok(shares)
}

/// The maker advances the buyer `amount` on terms: the money moves now and the buyer's bill due at the next open
/// grows by it.
///
/// # Errors
/// The book's refusals; `Arithmetic` on overflow.
pub(crate) fn draw(
    state: &mut MaterialCircuitState,
    maker: SiteId,
    buyer: SiteId,
    amount: i128,
    transfers: &mut Vec<MoneyTransferReceipt>,
    receipts: &mut Vec<BillReceipt>,
) -> Result<()> {
    if amount <= 0 {
        return Ok(());
    }
    let period = state.period;
    let (book, bills) = bills_mut(state)?;
    transfers.push(book.transfer_cash(
        AccountId::Site(maker),
        AccountId::Site(buyer),
        money(amount),
        CashTransferPurpose::TradeCredit,
    )?);
    match bills.binary_search_by_key(&(maker, buyer), |b| (b.creditor, b.debtor)) {
        Ok(i) => bills[i].due = plus(bills[i].due, amount)?,
        Err(i) => bills.insert(
            i,
            Bill {
                creditor: maker,
                debtor: buyer,
                due: money(amount),
                overdue: money(0),
            },
        ),
    }
    receipts.push(BillReceipt {
        period,
        creditor: maker,
        debtor: buyer,
        event: BillEvent::Drawn,
        amount: money(amount),
    });
    Ok(())
}

/// The buyer pays back at once up to `amount` of the credit drawn this close for goods its maker did not send, out
/// of the money their order refunded it. Returns what it paid.
///
/// # Errors
/// The book's refusals; `Arithmetic` on overflow.
pub(crate) fn return_unsent(
    state: &mut MaterialCircuitState,
    maker: SiteId,
    buyer: SiteId,
    amount: i128,
    transfers: &mut Vec<MoneyTransferReceipt>,
    receipts: &mut Vec<BillReceipt>,
) -> Result<i128> {
    let period = state.period;
    let (book, bills) = bills_mut(state)?;
    let Ok(i) = bills.binary_search_by_key(&(maker, buyer), |b| (b.creditor, b.debtor)) else {
        return Ok(0);
    };
    let cash = book.cash(AccountId::Site(buyer))?.micro_units();
    let paid = amount.min(bills[i].due.micro_units()).min(cash);
    if paid <= 0 {
        return Ok(0);
    }
    transfers.push(book.transfer_cash(
        AccountId::Site(buyer),
        AccountId::Site(maker),
        money(paid),
        CashTransferPurpose::TradeCreditPayment,
    )?);
    bills[i].due = plus(bills[i].due, -paid)?;
    if bills[i].due.micro_units() == 0 && bills[i].overdue.micro_units() == 0 {
        bills.remove(i);
    }
    receipts.push(BillReceipt {
        period,
        creditor: maker,
        debtor: buyer,
        event: BillEvent::Returned,
        amount: money(paid),
    });
    Ok(paid)
}

/// Take `amount` off a bill, its overdue part first.
fn reduce(bill: &mut Bill, amount: i128) -> Result<()> {
    let from_overdue = amount.min(bill.overdue.micro_units());
    bill.overdue = plus(bill.overdue, -from_overdue)?;
    bill.due = plus(bill.due, -(amount - from_overdue))?;
    Ok(())
}

fn owed(bill: &Bill) -> Result<i128> {
    bill.due
        .micro_units()
        .checked_add(bill.overdue.micro_units())
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// Settle the bills at the open, before wages: bills that cancel, then payments in cash; what was overdue and is
/// still unpaid is written off, and what is still due becomes overdue.
///
/// # Errors
/// The book's and the cost register's refusals; `Arithmetic` on overflow.
pub(crate) fn settle(
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Vec<BillReceipt>> {
    let period = state.period;
    let (book, bills) = bills_mut(state)?;
    let mut receipts = Vec::new();
    if bills.is_empty() {
        return Ok(receipts);
    }
    let receipt = |creditor, debtor, event, amount: i128| BillReceipt {
        period,
        creditor,
        debtor,
        event,
        amount: money(amount),
    };
    // Bills that cancel: two businesses that owe each other owe only the difference.
    let index: BTreeMap<(SiteId, SiteId), usize> = bills
        .iter()
        .enumerate()
        .map(|(i, b)| ((b.creditor, b.debtor), i))
        .collect();
    for (&(creditor, debtor), &i) in &index {
        if creditor > debtor {
            continue;
        }
        let Some(&j) = index.get(&(debtor, creditor)) else {
            continue;
        };
        let cancelled = owed(&bills[i])?.min(owed(&bills[j])?);
        if cancelled > 0 {
            reduce(&mut bills[i], cancelled)?;
            reduce(&mut bills[j], cancelled)?;
            receipts.push(receipt(creditor, debtor, BillEvent::Cancelled, cancelled));
            receipts.push(receipt(debtor, creditor, BillEvent::Cancelled, cancelled));
        }
    }
    // Payments in cash: each debtor in its order, overdue bills before bills due, its makers in their order.
    let mut by_debtor: BTreeMap<SiteId, Vec<usize>> = BTreeMap::new();
    for (i, bill) in bills.iter().enumerate() {
        by_debtor.entry(bill.debtor).or_default().push(i);
    }
    for (debtor, rows) in &by_debtor {
        for overdue_first in [true, false] {
            for &i in rows {
                let part = if overdue_first {
                    bills[i].overdue
                } else {
                    bills[i].due
                }
                .micro_units();
                let cash = book.cash(AccountId::Site(*debtor))?.micro_units();
                let paid = part.min(cash);
                if paid <= 0 {
                    continue;
                }
                transfers.push(book.transfer_cash(
                    AccountId::Site(*debtor),
                    AccountId::Site(bills[i].creditor),
                    money(paid),
                    CashTransferPurpose::TradeCreditPayment,
                )?);
                if overdue_first {
                    bills[i].overdue = plus(bills[i].overdue, -paid)?;
                } else {
                    bills[i].due = plus(bills[i].due, -paid)?;
                }
                receipts.push(receipt(bills[i].creditor, *debtor, BillEvent::Paid, paid));
            }
        }
    }
    // What was overdue has had its period: the maker writes it off. What is still due becomes overdue.
    for bill in bills.iter_mut() {
        if bill.overdue.micro_units() > 0 {
            costs.write_off(bill.creditor, bill.debtor, bill.overdue)?;
            receipts.push(receipt(
                bill.creditor,
                bill.debtor,
                BillEvent::WrittenOff,
                bill.overdue.micro_units(),
            ));
        }
        if bill.due.micro_units() > 0 {
            receipts.push(receipt(
                bill.creditor,
                bill.debtor,
                BillEvent::Overdue,
                bill.due.micro_units(),
            ));
        }
        bill.overdue = bill.due;
        bill.due = money(0);
    }
    bills.retain(|bill| bill.overdue.micro_units() > 0);
    Ok(receipts)
}

/// The businesses a pass extended credit to, by order: the maker, the buyer and the credit drawn for the order.
pub(crate) type Drawn = BTreeMap<OrderId, (SiteId, SiteId, i128)>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deal_splits_by_shortfall_and_never_passes_one() {
        assert_eq!(deal(100, &[30, 20]).expect("deal"), vec![30, 20]);
        assert_eq!(deal(10, &[30, 20]).expect("deal"), vec![6, 4]);
        assert_eq!(deal(7, &[1, 1, 1]).expect("deal"), vec![1, 1, 1]);
        assert_eq!(deal(2, &[1, 1, 1]).expect("deal"), vec![1, 1, 0]);
        assert_eq!(deal(0, &[5, 5]).expect("deal"), vec![0, 0]);
        assert_eq!(deal(5, &[0, -3, 10]).expect("deal"), vec![0, 0, 5]);
    }

    #[test]
    fn reduce_takes_the_overdue_part_first() {
        let mut bill = Bill {
            creditor: SiteId::from_bytes([1; 32]),
            debtor: SiteId::from_bytes([2; 32]),
            due: money(10),
            overdue: money(4),
        };
        reduce(&mut bill, 6).expect("reduce");
        assert_eq!((bill.due, bill.overdue), (money(8), money(0)));
    }
}
