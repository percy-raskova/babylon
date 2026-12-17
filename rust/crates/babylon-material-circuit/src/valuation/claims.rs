//! The claims between accounts that stand outside the money book and the cost register.
//!
//! The net-asset law counts them beside cash, reserves, wages owed and carrying cost, so a balance sheet that
//! reconciles with the law reads this one list.
use super::Result;
use crate::{AccountId, CircuitAccounting, MaterialCircuitState};
use babylon_kernel::currency::Currency;

/// What a claim is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AccountClaimKind {
    /// An advance paid on equipment not yet delivered (PER-379): its buyer's asset and its maker's debt.
    EquipmentAdvance,
    /// A bill between businesses, due and overdue (PER-393): its maker's asset and its buyer's debt.
    Bill,
    /// A claim on a public account's debt book, its principal and the interest in arrears and due (ADR362):
    /// its holder's asset and the account's debt.
    PublicDebt,
}

/// One claim an account holds on another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccountClaim {
    pub kind: AccountClaimKind,
    /// The account the claim is an asset of.
    pub creditor: AccountId,
    /// The account that owes it.
    pub debtor: AccountId,
    pub amount: Currency,
}

impl MaterialCircuitState {
    /// Every claim between accounts that the net-asset law counts beside the book and the costs: the advances
    /// in the order of the state's orders, then the bills, then each debt book's claims, each in its stored
    /// order. A state without monetary books has none.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub fn account_claims(&self) -> Result<Vec<AccountClaim>> {
        let CircuitAccounting::Monetary(economy) = &self.accounting else {
            return Ok(Vec::new());
        };
        let mut claims = Vec::new();
        for (creditor, debtor, amount) in crate::equipment::advance::outstanding(self)? {
            claims.push(AccountClaim {
                kind: AccountClaimKind::EquipmentAdvance,
                creditor,
                debtor,
                amount,
            });
        }
        for bill in &economy.financial.bills {
            claims.push(AccountClaim {
                kind: AccountClaimKind::Bill,
                creditor: AccountId::Site(bill.creditor),
                debtor: AccountId::Site(bill.debtor),
                amount: super::add(bill.due, bill.overdue)?,
            });
        }
        for debt in &economy.financial.debt_books {
            for claim in &debt.claims {
                claims.push(AccountClaim {
                    kind: AccountClaimKind::PublicDebt,
                    creditor: AccountId::Site(claim.holder),
                    debtor: AccountId::Public(debt.account),
                    amount: super::add(super::add(claim.principal, claim.arrears)?, claim.due)?,
                });
            }
        }
        Ok(claims)
    }
}
