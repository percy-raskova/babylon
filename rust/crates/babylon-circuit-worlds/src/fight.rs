//! The pay fight (ADR323): what decides in a small world that asks for it. Part One so far holds the world's
//! opening, the organizations' accounts and the book the runner keeps between periods.

pub mod organization;
pub mod payments;
pub mod period;
pub mod world;

pub use organization::{Line, Membership, Organization, OrganizationId, OrganizationStanding};
pub use payments::{FundPaymentKind, PaymentRecord};
pub use period::{FightBook, FightError, PeriodFight};
pub use world::{
    pay_step, Employers, Fight, FightOpening, OrganizationOpening, FOUNDING_ACCOUNTS_PER_WORKPLACE,
    NATIONAL_PAY_STEP_BPS, PAY_STEP_MICRO,
};

pub(crate) use period::{close, decide, open, ClosedView, DecideView, Decided};
