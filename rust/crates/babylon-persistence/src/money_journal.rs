//! Versioned PostgreSQL money movement facts from authenticated committed receipts.
//! The database owner publishes; the full observer can only read. This journal never
//! participates in adjudication. All micros and SQL sums are exact decimal strings.
mod company_books;
mod company_dimensions;
mod country_flows;

mod county_accounts;
mod custody_storage;
mod flow_model;
mod flow_query;
mod founding;
mod handover;
#[cfg(test)]
mod handover_tests;
#[cfg(test)]
mod labor_fact_tests;
mod labor_facts;
mod labor_flows;
mod labor_positions;
mod labor_replay;
mod labor_source;
mod labor_storage;
mod labor_verification;
mod model;
mod payment_storage;
mod period_records;
mod place_payments;
mod publication_watch;
mod queue;
mod share_prices;
mod site_blocks;
mod site_storage_keys;
mod statement_integrity;
mod statement_lines;
mod statement_read;
mod statement_storage;
mod stock_storage;
mod storage;
#[cfg(test)]
mod tests;

pub use company_books::SelectedCompanyAccounts;
pub use country_flows::{CountryFlow, CountryMoney, Held, PlaceBooks};
pub use county_accounts::{CountySiteAccounts, CountySitePage};
pub use flow_model::{
    FlowAmounts, FlowDirection, FlowGroup, FlowPage, FlowPeer, FlowQuery, FlowRow, FlowViewport,
    PeriodWindow,
};
pub(crate) use founding::JournalFounding;
#[cfg(test)]
pub(crate) use handover::RecordsCarry;
pub(crate) use handover::{ClosedPeriodWorld, GameRecords};
pub(crate) use labor_facts::LaborFacts;
pub use labor_flows::{
    CountyLaborCarry, LaborAmount, LaborCarryAmount, LaborDirections, LaborFlowPage, LaborFlowRow,
};
pub(crate) use labor_replay::{through as read_labor_through, LaborCarry};
pub use model::{
    derive_movements, JournalError, MoneyEndpoint, MoneyLocationKind, MoneyMovement, MoneyPurpose,
    MoneyReference, MoneyReferenceKind, MoneyTotal, PublishReport,
};
use period_records::PeriodRecords;
pub(crate) use period_records::{ClosedWorld, RecordedPeriod};
pub use place_payments::{PaymentSide, PlacePayment};
pub use publication_watch::JournalPublicationWatch;
pub use queue::{JournalQueue, JournalQueueError};
pub use share_prices::{
    CompanyOwners, CompanyPlant, CompanyTurn, PlaceShares, ShareIndex, ShareLineKind,
    ShareMarketReading, ShareMoved, ShareQuote, ShareReason, Walkout,
};
pub use statement_read::PublishedSitePeriod;
pub(crate) use storage::{newest_recorded, VIEWS};
pub use storage::{prune_money_journal_detail, MoneyJournalWriter};
