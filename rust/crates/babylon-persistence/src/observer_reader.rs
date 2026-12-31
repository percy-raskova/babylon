//! Separate read-only economic observer and per-signal granted preview capabilities.

mod bills;
mod came_over;
mod class_graph;
mod closing_view;
mod company_decision;
mod county_books;
mod government;
mod hours;
mod household;
mod money_use;
mod prices;
mod rent_reader;
mod saved_hours;
mod saved_readings;
mod saved_view;
mod site_procurement;
mod tiers;
mod view_parts;
pub use bills::{AllBillsReading, BillStanding, SiteBillsReading};
pub use came_over::CameOver;
pub(crate) use closing_view::{ClosedPeriod, GameViews, SeenPeriod};
pub use county_books::CountyBooks;
pub use hours::{Day, Everybody, GroupDay, PlaceDay, Shift, Workplace, WorldPay};
pub use household::HouseholdPeriodReport;
pub use money_use::MoneyUseReading;
pub use prices::{Priced, Prices};
pub use saved_readings::{FrameEvidence, SavedReadings, SiteReadings};
pub(crate) use saved_view::Making;
pub use saved_view::{Keeper, SavedView, SavedViews, Wanted};
pub use site_procurement::{
    CommodityOutcome, EarlierOrderDelivery, ProcurementQuantities, SiteProcurementOrder,
    SiteProcurementReading, StockPosition,
};
mod counties;

pub use class_graph::rent_history::{
    CountyRentCache, RentHistory as CountyRentHistory, RentHours as CountyRentHours,
};
#[cfg(test)]
pub(crate) use class_graph::social_graph;
pub use class_graph::social_graph::{
    ActKind, ActPart, ActPlace, CommonHours, CrewSide, Figure, FigureBook, FigureUnit, KnownTies,
    PullSource, SocialAct, SocialCrew, SocialGraph, SocialGroup, SocialMovement, SocialPlace,
    SocialPull, SocialTie, SocialTransfer, TieEnd, TieKind,
};
pub use class_graph::topology::{CountyTopology, KnownGroup, KnownTopology};
pub use class_graph::{
    ClassLink, ClassLinkTarget, ClassNode, ClassOrientation, ClassRelation, ClassSurvival,
    CountyClassGraph, HouseholdGroup, HouseholdTie, MovementStanding, OtherOwners, OwnerNode,
    OwnersAggregate, PublicClassGraph, PublicClassLink, PublicLinkTarget, SurvivalWeighing,
    WorkforceGroup, WorkforceGroupKey, WorkplacePlacement, NAMED_OWNERS, PUBLIC_UNITS,
};

pub use company_decision::CompanyDecisionReport;
pub(crate) use company_decision::CompanyOrders;

mod history;

pub use crate::observer_material::{ObserverMaterialCursor, ObserverOpeningFoundations};

pub use history::{ProductionHistoryTarget, ProductionOutputPoint};

#[path = "observer_reader/observer.rs"]
mod observer;

use observer::{
    begin_read, read_commit_identity, read_committed_counties, read_foundation, SNAPSHOT_COLUMNS,
};
pub(crate) use observer::{confine_authority, ReceiptPurpose, MATERIAL_READ_TRANSACTION_OPTIONS};
pub use observer::{
    provision_observer_role, CampaignSummary, CommittedMaterialObservation,
    CommittedMaterialReceipts, ObserverCountyEconomy, ObserverEconomyError, ObserverEconomyReader,
    ObserverEconomySnapshot, ObserverVisibility, OBSERVER_DSN_ENV, OBSERVER_ROLE_NAME,
};

use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
