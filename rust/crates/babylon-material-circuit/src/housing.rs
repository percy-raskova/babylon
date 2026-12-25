//! Homes and rent inside the close (ADR430). The caller gives the close a place's homes as the period opens,
//! with the landlords' decisions already taken; the close collects the rent out of the period's wages and
//! support, before a tenant buys anything, and answers with the homes after it. Every payment is one of the
//! period's money transfers, which name payer, payee and purpose.
//!
//! In the cost book a tenant's rent is spending on a final use, and the landlord's is income from property: no
//! hour of labour is entered for it. What a landlord pays its lender or its owner is paid out of that income.

mod book;
mod owners;
mod payments;
mod strike_trial;
mod waiting;

pub use book::{
    apportion as apportion_homes, Book as HomesBook, Decided as LandlordDecided, Door as HomesDoor,
    DoorAt as HomesDoorAt, Group as HomesGroup, Landlord as HomesLandlord, StrikeEnd,
    Tenancy as HomesTenancy, Terms as HomesTerms,
};
pub use owners::{
    LoanTerms as HomeLoanTerms, Loans as HomeLoans, Owners as HomeOwners, Stake as HomeStake,
    LATE_STEPS, REDEEM_STEPS,
};
pub(crate) use payments::settle;
pub use payments::{HousingPayment, HousingPaymentKind};
pub(crate) use waiting::without_a_home;
pub use waiting::{
    AfterTerms as HomesAfterTerms, Waiting as HomesWaiting, SAVE_STEPS, SPREAD_AT, WAIT_STEPS,
};
