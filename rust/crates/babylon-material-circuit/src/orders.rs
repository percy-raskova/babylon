//! The orders of one period (ADR323): material acts a caller asks of one close, checked as a whole, applied at
//! named points of the close and answered with receipts. The engine decides none of them and keeps nothing of an
//! order after its period.

mod apply;
mod attendance;
mod digest;
mod error;
mod harvest;
mod model;
mod receipts;
mod validate;

pub use apply::wages_net_of_tax;
pub(crate) use apply::{pay_at_opening, set_rates, take_wage_shares};
pub(crate) use attendance::{kept_hours_by_site, withheld_receipts, OrderedHours};
pub use digest::period_orders_digest;
pub use error::{OrderKind, OrderedCloseError, PeriodOrderError};
pub(crate) use harvest::share_harvests;
pub use model::{
    AboveRollsCause, AboveRollsOrder, CommonHarvestOrder, FloorOrder, FundPaymentOrder,
    OffTheJobOrder, OrganizationPaymentOrder, PeriodOrders, RateOrder, ShareDuesOrder,
    StaffingOrder, StaffingOrderKind, WageShareOrder, WithheldHoursOrder, WithheldOrder,
};
pub use receipts::{
    common_harvests_of, off_the_job_of, AboveRollsReceipt, CommonHarvestReceipt, FloorHeld,
    FloorReceipt, FundPaymentReceipt, OffTheJobReceipt, OrderReceipt, OrganizationPaymentReceipt,
    RateReceipt, StaffingOrderReceipt, WageShareReceipt, WithheldReceipt,
};
pub(crate) use receipts::{withheld_by_site, withheld_for_staffing};
pub(crate) use validate::validate;
