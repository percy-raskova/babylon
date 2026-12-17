//! The runner's own record of each payment to or from a fund, with the kind the engine does not keep.

use crate::fight::organization::OrganizationId;
use crate::Household;
use babylon_kernel::currency::Currency;

/// What a payment between a household and an organization was for. Designed (ADR323, PF3, PF18).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FundPaymentKind {
    /// A member's dues.
    Dues,
    /// Paying in to a fund in the making.
    PayingIn,
    /// Pay of a stoppage.
    StrikePay,
    /// Relief of a household that goes without.
    Relief,
    /// Money given back.
    Refund,
}

/// One payment of one period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaymentRecord {
    /// The period.
    pub period: u64,
    /// What it was for.
    pub kind: FundPaymentKind,
    /// The organization paid or paying.
    pub organization: OrganizationId,
    /// The household on the other side.
    pub household: Household,
    /// The amount.
    pub amount: Currency,
}
