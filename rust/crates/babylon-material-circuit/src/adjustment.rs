//! The rules of ADR314 measured in rounds eight to ten, each asked for by a market policy.

mod bound;
mod pay;
mod policy;
mod receipts;
mod rest;
mod restart;
mod restart_wages;
mod standing;

pub(crate) use bound::{batches_within, bound_hiring, HiringBound};

pub(crate) use pay::{apply_steps as apply_pay_steps, employers_decide, ClosedPeriod};
pub use pay::{workplace_rates, PayStepCause, PayStepReceipt, PAY_STEP_BPS};
#[cfg(test)]
pub(crate) use policy::refuse_combinations;
pub use policy::AdjustmentRule;
pub(crate) use policy::{admit, asks, is_shared_service};
pub use receipts::{
    gone_without, AdjustmentReceipt, AdvanceReturnReceipt, DeliveryPaymentReceipt, GoneWithout,
    GoodsOfferReceipt, HiringBoundReceipt, HiringLimit, JailReceipt, OwnerSpareReceipt,
    PlaceMoveReceipt, RestartReceipt, RestartTest, RestingPriceReceipt, RestingPriceToCostReceipt,
    RestockSizingReceipt, StopReceipt, WentWithoutReceipt,
};
pub(crate) use rest::resting_among;
#[cfg(test)]
pub(crate) use rest::rests;
pub(crate) use restart::restart_stopped;
pub use restart::RESTART_QUIET_PERIODS;
#[cfg(test)]
pub(crate) use standing::{judge, judge_struck, people_out, SiteTest};
pub(crate) use standing::{test_workplaces, StopRound};
pub use standing::{StopHold, WorkplaceStanding, WorkplaceStandingRow};
