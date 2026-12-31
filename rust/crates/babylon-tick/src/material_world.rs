//! Exact successor world-register ownership for the routed material circuit.
//!
//! An active register contains the complete current opening state, never an economic
//! summary or a second inventory ledger. The graph-only digest stays unchanged.

mod adjustment_receipt;
mod agency_paid_receipt;
#[cfg(test)]
mod campaign_fee_tests;
#[cfg(test)]
mod campaign_slates_tests;
mod city_pd;
pub mod city_pd_detention;
pub(crate) mod city_pd_execution;
mod city_pd_hours;
pub mod city_pd_stoppage;
#[cfg(test)]
mod county_debt_bind_tests;
pub(crate) mod county_government;
#[cfg(test)]
mod county_government_tests;
pub(crate) mod county_law;
#[cfg(test)]
mod county_law_tests;
mod county_review;
pub(crate) mod county_review_execution;
#[cfg(test)]
mod county_review_tests;
#[cfg(test)]
mod county_seats_fixture_tests;
mod opening_receipt;
mod order_receipt;
pub mod state_tree_turn;

mod aid_receipt;

mod collection_receipt;

mod equipment_receipt;

mod basis_receipt;
mod financial_receipt;

mod household_time_receipt;
mod lifecycle_receipt;

#[cfg(test)]
mod household_time_tests;

mod income_receipt;

mod installation_decision;

mod maintenance_receipt;

#[cfg(test)]
mod mechanized_tests;

mod campaign_fee;
mod doctrine_purchase;
mod monetary_receipt;

pub(crate) mod organization_meeting;
mod organization_workplace;
pub(crate) mod organizer_collection;

mod organizer_reports;
#[cfg(test)]
mod organizer_reports_tests;
mod organizer_support;

mod organizer_time;

mod class_hours;
#[cfg(test)]
mod class_hours_tests;
pub use class_hours::{
    ClassHoursError, ClassHoursRegister, GroupMemory, WorkplaceMemory, PERSON, REMEMBERED_PERIODS,
    YEAR_PERIODS,
};
#[cfg(test)]
pub(crate) mod cadre_strike_tests;
#[cfg(test)]
mod organize_at_tests;
mod pay_fight;
#[cfg(test)]
mod pay_fight_tests;
pub use pay_fight::{
    contract_dates, member_households, strike_calls, strike_dues, strike_funds, strike_members,
    ContractDates, PayFightAsks, PayFightOutcomes, PayFightRegister,
};

mod pay_cuts;
pub(crate) use pay_cuts::county_places;
pub use pay_cuts::{opening_pay, pay_cuts, pay_cuts_answer, OpeningPay, PayCutReceipts};

mod recurring_receipt;

mod strike_forecast;
pub use strike_forecast::{cadre_jobs, county_forecasts, strike_forecasts, StrikeForecastReceipts};

mod service_receipt;

mod workforce_receipt;

#[cfg(test)]
pub(crate) mod tests;

mod receipt_format;
pub use receipt_format::MaterialReceiptFormat;
mod engagement;
pub use engagement::EngagementOffer;
mod register;
mod register_bytes;

pub use adjustment_receipt::{PlaceMoves, ADJUSTMENT_BYTES, MAX_ADJUSTMENTS_PER_PERIOD};
pub use agency_paid_receipt::AgencyPaidReceipt;
pub use city_pd::{CityPdAttempt, CityPdRegister, CityPdRegisterError};
pub use county_government::county_body_as_it_stands;
pub use county_law::{register_of as county_law_register, relief_config as county_relief_config};
pub use county_review::{
    CountyGroupLabor, CountyLaborFacts, CountyReviewRegister, CountyReviewRegisterError,
};
pub use opening_receipt::{MARKET_BYTES, PROGRAM_BYTES, TIER_BYTES, WANT_BYTES};
use register::ReceiptCursor;
#[cfg(test)]
use register::{bounded_bytes, RECEIPT_DOMAIN};
pub use register::{
    decode_material_receipts, encode_material_receipts, nominal_material_world_hash,
    nominal_material_world_hash_from_register_digest, receipt_row_limit,
    validate_retained_collection, ClassHoursReference, MaterialReceiptHandle, MaterialTickReceipts,
    MaterialWorldError, MaterialWorldRegister, PreparedMaterialWorld, SharedCanonicalBytes,
    CLASS_HOURS_REFERENCE_DOMAIN, MAX_MATERIAL_TICK_RECEIPT_BYTES,
    MAX_MATERIAL_WORLD_REGISTER_BYTES, RECEIPT_FAMILY_COUNT, RECEIPT_ROW_BYTES,
};
