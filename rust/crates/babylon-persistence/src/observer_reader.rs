//! Separate read-only economic observer and per-signal granted preview capabilities.

mod bills;
mod class_graph;
mod company_decision;
mod company_hold;
mod government;
mod household;
mod money_use;
mod saved_readings;
mod saved_view;
mod site_procurement;
mod tiers;
pub use bills::{AllBillsReading, BillStanding, SiteBillsReading};
pub use company_hold::CompanyHoldReading;
pub use household::HouseholdPeriodReport;
pub use money_use::MoneyUseReading;
pub use saved_readings::{FrameEvidence, SavedReadings, SiteReadings};
pub use saved_view::{Keeper, SavedView, SavedViews, Wanted};
pub use site_procurement::{
    CommodityOutcome, EarlierOrderDelivery, ProcurementQuantities, SiteProcurementOrder,
    SiteProcurementReading, StockPosition,
};
mod counties;

pub use class_graph::{
    ClassLink, ClassLinkTarget, ClassNode, ClassOrientation, ClassRelation, ClassSurvival,
    CountyClassGraph, MovementStanding, OtherOwners, OwnerNode, OwnersAggregate, PublicClassGraph,
    PublicClassLink, PublicLinkTarget, SurvivalWeighing, WorkforceGroup, WorkforceGroupKey,
    WorkplacePlacement, NAMED_OWNERS, PUBLIC_UNITS,
};

pub use company_decision::CompanyDecisionReport;
pub(crate) use company_decision::CompanyDraws;

mod history;

pub use crate::observer_material::{ObserverMaterialCursor, ObserverOpeningFoundations};

pub use history::{ProductionHistoryTarget, ProductionOutputPoint};

#[path = "observer_reader/observer.rs"]
mod observer;

pub(crate) use observer::{confine_authority, ReceiptPurpose, MATERIAL_READ_TRANSACTION_OPTIONS};
pub use observer::{
    provision_observer_role, CampaignSummary, CommittedMaterialObservation,
    CommittedMaterialReceipts, ObserverCountyEconomy, ObserverEconomyError, ObserverEconomyReader,
    ObserverEconomySnapshot, ObserverVisibility, OBSERVER_DSN_ENV, OBSERVER_ROLE_NAME,
};
use observer::{read_commit_identity, read_committed_counties, read_foundation, SNAPSHOT_COLUMNS};

use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
