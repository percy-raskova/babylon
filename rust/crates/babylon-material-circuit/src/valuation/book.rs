//! Bounded carrying amounts and captured equity; no duplicate money balances.
use super::CapitalAccount;
use super::EquityCarryingValue;
use super::FreightCarryingValue;
use super::HistoricalCostSnapshot;
use super::Result;
use super::StockCarryingValue;
use super::MAX_CARRYING_STOCKS;
use crate::DebtBook;
use crate::EquipmentAssetId;
use crate::EquipmentCarryingValue;
use crate::{AccountId, FreightLotId, GoodId, MaterialCircuitError, MonetaryBook, SiteId, UnitId};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

// A close retains durable stocks until publication, plus one key per possible
// service provider output and per positive admitted service buyer grant.
// Zero-request receipts never credit a grant. ServiceClose::finish removes these
// service keys before final state admission; snapshots retain the durable bound.
const MAX_WORKING_CARRYING_STOCKS: usize =
    MAX_CARRYING_STOCKS + crate::MAX_MATERIAL_CIRCUIT_ROWS + crate::MAX_SERVICE_ORDERS;

pub(super) type StockKey = (AccountId, GoodId, UnitId);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoricalCostBook {
    pub(super) accounts: BTreeMap<AccountId, CapitalAccount>,
    pub(super) stocks: BTreeMap<StockKey, Currency>,
    pub(super) freight: BTreeMap<FreightLotId, (AccountId, Currency)>,
    pub(super) equity: BTreeMap<(AccountId, SiteId), Currency>,
    pub(super) equipment: BTreeMap<EquipmentAssetId, (SiteId, Currency)>,
}

impl HistoricalCostBook {
    /// Account capital in canonical order without copying stock or equity positions.
    pub fn capital_accounts(&self) -> impl Iterator<Item = &CapitalAccount> {
        self.accounts.values()
    }

    /// Capture explicit opening carrying amounts and derive initial book capital.
    /// Physical stock/lot identity and zero-quantity validation occurs when the
    /// containing material state is admitted. This is never a period balancing plug.
    /// # Errors
    /// Refuses duplicate/unknown owners, negative costs, row limits and overflow.
    pub fn open(
        money: &MonetaryBook,
        stocks: Vec<StockCarryingValue>,
        freight: Vec<FreightCarryingValue>,
        equity: Vec<EquityCarryingValue>,
        equipment: Vec<EquipmentCarryingValue>,
    ) -> Result<Self> {
        let accounts = money
            .snapshot()
            .accounts
            .into_iter()
            .map(|row| CapitalAccount {
                account: row.id,
                opening_capital: super::zero(),
                contributed_capital: super::zero(),
                retained_earnings: super::zero(),
            })
            .collect();
        let mut book = Self::from_snapshot(HistoricalCostSnapshot {
            accounts,
            stocks,
            freight,
            equity,
            equipment,
        })?;
        let assets = book.net_assets(money)?;
        for (account, value) in assets {
            book.accounts
                .get_mut(&account)
                .ok_or(MaterialCircuitError::ValuationInvariant)?
                .opening_capital = value;
        }
        Ok(book)
    }

    /// An opening debt (ADR362): each claim of a public debt book is its holder's opening capital and a charge
    /// on the account that owes it. Run once, on a book just opened.
    /// # Errors
    /// `ValuationInvariant` for an account the book does not hold or one left with negative opening capital;
    /// `Arithmetic` on overflow.
    pub fn open_public_debt(&mut self, books: &[DebtBook]) -> Result<()> {
        for debt in books {
            for claim in &debt.claims {
                let owed = super::add(super::add(claim.principal, claim.arrears)?, claim.due)?;
                for (account, value) in [
                    (AccountId::Site(claim.holder), owed),
                    (
                        AccountId::Public(debt.account),
                        super::sub(super::zero(), owed)?,
                    ),
                ] {
                    let row = self
                        .accounts
                        .get_mut(&account)
                        .ok_or(MaterialCircuitError::ValuationInvariant)?;
                    row.opening_capital = super::add(row.opening_capital, value)?;
                }
            }
        }
        if self
            .accounts
            .values()
            .any(|row| row.opening_capital.micro_units() < 0)
        {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
        Ok(())
    }

    /// Restore only complete explicit captured state, without recapturing capital.
    /// # Errors
    /// Refuses duplicates, negative costs, unknown owners or bounded row excess.
    pub fn from_snapshot(rows: HistoricalCostSnapshot) -> Result<Self> {
        if rows.accounts.len() > crate::MAX_MONETARY_ACCOUNTS
            || rows.stocks.len() > MAX_CARRYING_STOCKS
            || rows.freight.len() > crate::MAX_FREIGHT_LOTS
            || rows.equity.len() > crate::MAX_OWNERSHIP_CLAIMS
            || rows.equipment.len() > crate::MAX_EQUIPMENT_CARRYING_ROWS
        {
            return Err(MaterialCircuitError::RowLimit);
        }
        let mut book = Self {
            accounts: BTreeMap::new(),
            stocks: BTreeMap::new(),
            freight: BTreeMap::new(),
            equity: BTreeMap::new(),
            equipment: BTreeMap::new(),
        };
        for row in rows.accounts {
            if row.opening_capital.micro_units() < 0 || row.contributed_capital.micro_units() < 0 {
                return Err(MaterialCircuitError::ValuationInvariant);
            }
            if book.accounts.insert(row.account, row).is_some() {
                return Err(MaterialCircuitError::DuplicateRow);
            }
        }
        for row in rows.stocks {
            if row.amount.micro_units() < 0
                || !book.accounts.contains_key(&row.owner)
                || !matches!(row.owner, AccountId::Site(_) | AccountId::Household(_))
            {
                return Err(MaterialCircuitError::ValuationInvariant);
            }
            if book
                .stocks
                .insert((row.owner, row.good_id, row.unit_id), row.amount)
                .is_some()
            {
                return Err(MaterialCircuitError::DuplicateRow);
            }
        }
        for row in rows.freight {
            if row.amount.micro_units() < 0 || !book.accounts.contains_key(&row.owner) {
                return Err(MaterialCircuitError::ValuationInvariant);
            }
            if book
                .freight
                .insert(row.lot_id, (row.owner, row.amount))
                .is_some()
            {
                return Err(MaterialCircuitError::DuplicateRow);
            }
        }
        for row in rows.equity {
            if row.amount.micro_units() < 0
                || row.owner == AccountId::Site(row.issuer_site_id)
                || !book.accounts.contains_key(&row.owner)
                || !book
                    .accounts
                    .contains_key(&AccountId::Site(row.issuer_site_id))
            {
                return Err(MaterialCircuitError::ValuationInvariant);
            }
            if book
                .equity
                .insert((row.owner, row.issuer_site_id), row.amount)
                .is_some()
            {
                return Err(MaterialCircuitError::DuplicateRow);
            }
        }
        for row in rows.equipment {
            if row.amount.micro_units() < 0
                || !book.accounts.contains_key(&AccountId::Site(row.owner))
            {
                return Err(MaterialCircuitError::ValuationInvariant);
            }
            if book
                .equipment
                .insert(row.asset, (row.owner, row.amount))
                .is_some()
            {
                return Err(MaterialCircuitError::DuplicateRow);
            }
        }
        Ok(book)
    }

    /// An owner's capital paid into a workplace after the close: the owner's equity carrying amount and the
    /// workplace's contributed capital, each up by `amount`; an equity row is made if there is none.
    ///
    /// # Errors
    /// `ValuationInvariant` for a negative amount, an owner that is the workplace itself, or an account the book
    /// does not hold; `Arithmetic` for a sum that does not fit.
    pub(crate) fn add_contribution(
        &mut self,
        owner: AccountId,
        issuer: SiteId,
        amount: Currency,
    ) -> Result<()> {
        let site = AccountId::Site(issuer);
        if amount.micro_units() < 0
            || owner == site
            || !self.accounts.contains_key(&owner)
            || !self.accounts.contains_key(&site)
        {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
        let equity = self
            .equity
            .entry((owner, issuer))
            .or_insert_with(super::zero);
        *equity = super::add(*equity, amount)?;
        let capital = self
            .accounts
            .get_mut(&site)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        capital.contributed_capital = super::add(capital.contributed_capital, amount)?;
        Ok(())
    }

    #[must_use]
    pub fn snapshot(&self) -> HistoricalCostSnapshot {
        HistoricalCostSnapshot {
            equipment: self
                .equipment
                .iter()
                .map(|(&asset, &(owner, amount))| EquipmentCarryingValue {
                    asset,
                    owner,
                    amount,
                })
                .collect(),
            accounts: self.accounts.values().cloned().collect(),
            equity: self
                .equity
                .iter()
                .map(|(&(owner, issuer_site_id), &amount)| EquityCarryingValue {
                    owner,
                    issuer_site_id,
                    amount,
                })
                .collect(),
            stocks: self
                .stocks
                .iter()
                .map(|(&(owner, good_id, unit_id), &amount)| StockCarryingValue {
                    owner,
                    good_id,
                    unit_id,
                    amount,
                })
                .collect(),
            freight: self
                .freight
                .iter()
                .map(|(&lot_id, &(owner, amount))| FreightCarryingValue {
                    lot_id,
                    owner,
                    amount,
                })
                .collect(),
        }
    }

    pub(super) fn take_stock(
        &mut self,
        key: StockKey,
        available: u64,
        quantity: u64,
    ) -> Result<Currency> {
        if quantity == 0 {
            return Ok(super::zero());
        }
        let cost = self
            .stocks
            .get_mut(&key)
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        let taken = super::portion(*cost, available, quantity)?;
        *cost = super::sub(*cost, taken)?;
        Ok(taken)
    }

    pub(super) fn credit_stock(&mut self, key: StockKey, value: Currency) -> Result<()> {
        if !self.stocks.contains_key(&key) && self.stocks.len() >= MAX_WORKING_CARRYING_STOCKS {
            return Err(MaterialCircuitError::RowLimit);
        }
        let cost = self.stocks.entry(key).or_insert_with(super::zero);
        *cost = super::add(*cost, value)?;
        Ok(())
    }

    pub(super) fn net_assets(&self, money: &MonetaryBook) -> Result<BTreeMap<AccountId, Currency>> {
        let snapshot = money.snapshot();
        let mut totals: BTreeMap<_, _> = snapshot.accounts.iter().map(|a| (a.id, a.cash)).collect();
        if !totals.keys().eq(self.accounts.keys()) {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
        for purchase in snapshot.purchases {
            accumulate(&mut totals, purchase.buyer, purchase.reserved_amount()?)?;
        }
        for shift in snapshot.shifts {
            accumulate(&mut totals, shift.employer, shift.reserved_amount()?)?;
            let owed = shift.outstanding_wages()?;
            accumulate(
                &mut totals,
                shift.employer,
                super::sub(super::zero(), owed)?,
            )?;
            accumulate(&mut totals, shift.payee, owed)?;
        }
        for ((owner, _, _), &value) in &self.stocks {
            accumulate(&mut totals, *owner, value)?;
        }
        for &(owner, value) in self.freight.values() {
            accumulate(&mut totals, owner, value)?;
        }
        for (&(owner, _), &value) in &self.equity {
            accumulate(&mut totals, owner, value)?;
        }
        for &(owner, value) in self.equipment.values() {
            accumulate(&mut totals, AccountId::Site(owner), value)?;
        }
        Ok(totals)
    }
}

fn accumulate(
    totals: &mut BTreeMap<AccountId, Currency>,
    owner: AccountId,
    value: Currency,
) -> Result<()> {
    let total = totals
        .get_mut(&owner)
        .ok_or(MaterialCircuitError::ValuationInvariant)?;
    *total = super::add(*total, value)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EquipmentCohortId;

    fn key(index: usize) -> StockKey {
        let mut identity = [0; 32];
        identity[24..].copy_from_slice(
            &u64::try_from(index)
                .expect("the fixture value fits the target range")
                .to_be_bytes(),
        );
        (
            AccountId::Site(SiteId::from_bytes([1; 32])),
            GoodId::from_bytes(identity),
            UnitId::from_bytes([2; 32]),
        )
    }

    fn empty_book() -> HistoricalCostBook {
        let money = MonetaryBook::open(vec![crate::CashAccount {
            id: key(0).0,
            cash: crate::valuation::zero(),
        }])
        .expect("the fixture opens the authored source");
        HistoricalCostBook::open(&money, vec![], vec![], vec![], vec![])
            .expect("the fixture opens the authored source")
    }

    #[test]
    fn transient_carrying_keys_have_an_exact_separate_insertion_bound() {
        let mut book = empty_book();
        book.stocks = (0..MAX_WORKING_CARRYING_STOCKS - 1)
            .map(|i| (key(i), crate::valuation::zero()))
            .collect();
        book.credit_stock(
            key(MAX_WORKING_CARRYING_STOCKS - 1),
            Currency::from_micro_units(7),
        )
        .expect("the fixture stock account admits the credit");
        assert_eq!(book.stocks.len(), 524_288);
        book.credit_stock(
            key(MAX_WORKING_CARRYING_STOCKS - 1),
            Currency::from_micro_units(3),
        )
        .expect("the fixture stock account admits the credit");
        assert_eq!(
            book.stocks[&key(MAX_WORKING_CARRYING_STOCKS - 1)],
            Currency::from_micro_units(10)
        );
        assert_eq!(
            book.credit_stock(key(MAX_WORKING_CARRYING_STOCKS), crate::valuation::zero()),
            Err(MaterialCircuitError::RowLimit)
        );
        assert_eq!(book.stocks.len(), MAX_WORKING_CARRYING_STOCKS);
        assert!(!book.stocks.contains_key(&key(MAX_WORKING_CARRYING_STOCKS)));
        assert_eq!(
            HistoricalCostBook::from_snapshot(book.snapshot()),
            Err(MaterialCircuitError::RowLimit)
        );
    }

    #[test]
    fn equipment_rows_follow_the_installed_cohorts_bound() {
        let site = SiteId::from_bytes([1; 32]);
        let asset = |index: usize| {
            let mut identity = [0; 32];
            identity[24..].copy_from_slice(
                &u64::try_from(index)
                    .expect("the fixture value fits the target range")
                    .to_be_bytes(),
            );
            EquipmentAssetId::Installed(EquipmentCohortId::from_bytes(identity))
        };
        // One row a cohort and one an installation in work: 1,048,576 + 65,536.
        assert_eq!(crate::MAX_EQUIPMENT_CARRYING_ROWS, 1_048_576 + 65_536);
        assert_eq!(crate::MAX_EQUIPMENT_CARRYING_ROWS, 1_114_112);
        let mut book = empty_book();
        book.equipment = (0..crate::MAX_EQUIPMENT_CARRYING_ROWS)
            .map(|i| (asset(i), (site, crate::valuation::zero())))
            .collect();
        assert!(book.equipment.len() > 2 * crate::MAX_MATERIAL_CIRCUIT_ROWS);
        assert_eq!(
            HistoricalCostBook::from_snapshot(book.snapshot())
                .expect("the snapshot admits a row for each cohort and installation"),
            book
        );
        book.equipment.insert(
            asset(crate::MAX_EQUIPMENT_CARRYING_ROWS),
            (site, crate::valuation::zero()),
        );
        assert_eq!(
            HistoricalCostBook::from_snapshot(book.snapshot()),
            Err(MaterialCircuitError::RowLimit)
        );
    }

    #[test]
    fn durable_carrying_snapshot_still_refuses_the_first_excess_key() {
        let mut book = empty_book();
        book.stocks = (0..MAX_CARRYING_STOCKS)
            .map(|i| (key(i), crate::valuation::zero()))
            .collect();
        assert_eq!(
            HistoricalCostBook::from_snapshot(book.snapshot())
                .expect("the snapshot admits the derived value"),
            book
        );
        book.credit_stock(key(MAX_CARRYING_STOCKS), crate::valuation::zero())
            .expect("the fixture stock account admits the credit");
        assert_eq!(
            HistoricalCostBook::from_snapshot(book.snapshot()),
            Err(MaterialCircuitError::RowLimit)
        );
    }
}
