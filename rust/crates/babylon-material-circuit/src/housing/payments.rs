//! The payments of the homes: their kinds, and the rent of a period checked and paid.
use super::HomesBook;
use crate::valuation::CostClose;
use crate::{
    AccountId, CashTransferPurpose, CircuitAccounting, MaterialCircuitError, MaterialCircuitState,
    MoneyLocation, MoneyTransferPurpose, MoneyTransferReceipt,
};
use babylon_kernel::currency::Currency;
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;

/// What a housing payment is for, in the order the payments of a period are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum HousingPaymentKind {
    /// A tenant household to its landlord: this period's rent and arrears of earlier ones.
    Rent,
    /// A tenant household on rent strike to the strike's account.
    RentWithheld,
    /// The strike's account to the landlord.
    RentReleased,
    /// The strike's account back to a tenant household.
    RentReturned,
    /// An owner household to the lender of its home loan: the interest.
    HomeLoanInterest,
    /// The same: what comes off the loan.
    HomeLoanPrincipal,
    /// A landlord to its lender.
    MortgagePayment,
    /// A landlord for a home a lender took: what was owed on it to the lender, the rest to its last owner.
    HomePurchase,
    /// A landlord to the household of its owner.
    RentTake,
}

impl HousingPaymentKind {
    /// The purpose its money transfer carries.
    #[must_use]
    pub const fn purpose(self) -> CashTransferPurpose {
        match self {
            Self::Rent => CashTransferPurpose::Rent,
            Self::RentWithheld => CashTransferPurpose::RentWithheld,
            Self::RentReleased => CashTransferPurpose::RentReleased,
            Self::RentReturned => CashTransferPurpose::RentReturned,
            Self::HomeLoanInterest => CashTransferPurpose::HomeLoanInterest,
            Self::HomeLoanPrincipal => CashTransferPurpose::HomeLoanPrincipal,
            Self::MortgagePayment => CashTransferPurpose::MortgagePayment,
            Self::HomePurchase => CashTransferPurpose::HomePurchase,
            Self::RentTake => CashTransferPurpose::RentTake,
        }
    }

    /// Whether the kind runs between accounts of these two owners.
    const fn joins(self, debtor: AccountId, creditor: AccountId) -> bool {
        matches!(
            (self, debtor, creditor),
            (
                Self::Rent | Self::RentWithheld,
                AccountId::Household(_),
                AccountId::Organization(_)
            ) | (
                Self::RentReleased,
                AccountId::Organization(_),
                AccountId::Organization(_)
            ) | (
                Self::RentReturned | Self::RentTake | Self::HomePurchase,
                AccountId::Organization(_),
                AccountId::Household(_)
            ) | (
                Self::MortgagePayment | Self::HomePurchase,
                AccountId::Organization(_),
                AccountId::Company(_)
            ) | (
                Self::HomeLoanInterest | Self::HomeLoanPrincipal,
                AccountId::Household(_),
                AccountId::Company(_)
            )
        )
    }
}

/// One payment of the homes. A list of them is canonical when it strictly increases by `(kind, payer, payee)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HousingPayment {
    /// What it is for.
    pub kind: HousingPaymentKind,
    /// The account that pays.
    pub payer: AccountId,
    /// The account paid.
    pub payee: AccountId,
    /// A positive amount.
    pub amount: Currency,
}

impl HousingPayment {
    /// The key a list is sorted by.
    #[must_use]
    pub const fn key(&self) -> (HousingPaymentKind, AccountId, AccountId) {
        (self.kind, self.payer, self.payee)
    }
}

/// The period's rent: what the homes owe and can pay, checked and paid.
///
/// # Errors
/// `HousingInvariant` for homes that do not add up or an account the book does not hold; as `pay`.
pub(crate) fn settle(
    opened: Option<&HomesBook>,
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<Option<HomesBook>, MaterialCircuitError> {
    let Some(opened) = opened else {
        return Ok(None);
    };
    let mut homes = opened.clone();
    for group in &mut homes.groups {
        let purse = MoneyLocation::Cash(AccountId::Household(group.principal));
        group.wages = money_transfers
            .iter()
            .filter(|row| {
                matches!(row.purpose, MoneyTransferPurpose::WagePayment(_))
                    && row.credit.location == purse
            })
            .try_fold(0_i128, |sum, row| {
                sum.checked_add(row.credit.delta.micro_units().abs())
            })
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let payments = {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return Err(MaterialCircuitError::HousingInvariant);
        };
        homes.open(|account| economy.book.cash(account).ok().map(Currency::micro_units))?
    };
    validate(state, &payments)?;
    pay(state, costs, &payments, money_transfers)?;
    Ok(Some(homes))
}

/// Check the whole list against the state it is paid from: canonical, each kind between the accounts it runs between, each
/// amount positive, and no account asked at any point for more than it then holds.
///
/// # Errors
/// `HousingInvariant` for a list that breaks one of these; `Arithmetic` on overflow.
fn validate(
    opening: &MaterialCircuitState,
    payments: &[HousingPayment],
) -> Result<(), MaterialCircuitError> {
    if payments.is_empty() {
        return Ok(());
    }
    let CircuitAccounting::Monetary(economy) = &opening.accounting else {
        return Err(MaterialCircuitError::HousingInvariant);
    };
    if payments.windows(2).any(|two| two[0].key() >= two[1].key()) {
        return Err(MaterialCircuitError::HousingInvariant);
    }
    let mut held: BTreeMap<AccountId, i128> = BTreeMap::new();
    for payment in payments {
        let amount = payment.amount.micro_units();
        if amount <= 0
            || payment.payer == payment.payee
            || !payment.kind.joins(payment.payer, payment.payee)
        {
            return Err(MaterialCircuitError::HousingInvariant);
        }
        for account in [payment.payer, payment.payee] {
            if let Entry::Vacant(slot) = held.entry(account) {
                let cash = economy
                    .book
                    .cash(account)
                    .map_err(|_| MaterialCircuitError::HousingInvariant)?;
                slot.insert(cash.micro_units());
            }
        }
        for (account, delta) in [(payment.payer, -amount), (payment.payee, amount)] {
            let cash = held
                .get_mut(&account)
                .ok_or(MaterialCircuitError::HousingInvariant)?;
            *cash = cash
                .checked_add(delta)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            if *cash < 0 {
                return Err(MaterialCircuitError::HousingInvariant);
            }
        }
    }
    Ok(())
}

/// Make the payments in the list's order.
///
/// # Errors
/// The monetary book's refusal, `RowLimit`, or `HousingInvariant` when the state holds no money.
fn pay(
    state: &mut MaterialCircuitState,
    costs: &mut CostClose,
    payments: &[HousingPayment],
    money_transfers: &mut Vec<MoneyTransferReceipt>,
) -> Result<(), MaterialCircuitError> {
    for payment in payments {
        let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
            return Err(MaterialCircuitError::HousingInvariant);
        };
        if u32::try_from(money_transfers.len()).map_or(true, |rows| rows == u32::MAX) {
            return Err(MaterialCircuitError::RowLimit);
        }
        money_transfers.push(economy.book.transfer_cash(
            payment.payer,
            payment.payee,
            payment.amount,
            payment.kind.purpose(),
        )?);
        match payment.kind {
            // The interest of a home loan is what living in the home costs, as rent is.
            HousingPaymentKind::Rent
            | HousingPaymentKind::RentReleased
            | HousingPaymentKind::HomeLoanInterest => {
                costs.rent(payment.payer, payment.payee, payment.amount)?;
            }
            // Tenants on strike put their money together and take it back: a gift, as other mutual aid is.
            HousingPaymentKind::RentWithheld | HousingPaymentKind::RentReturned => {
                costs.cash_gift(payment.payer, payment.payee, payment.amount)?;
            }
            HousingPaymentKind::HomeLoanPrincipal
            | HousingPaymentKind::MortgagePayment
            | HousingPaymentKind::HomePurchase
            | HousingPaymentKind::RentTake => {
                costs.distribution(payment.payer, payment.payee, payment.amount)?;
            }
        }
    }
    Ok(())
}
