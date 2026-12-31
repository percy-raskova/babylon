//! Read-only presentation rows derived from a committed material envelope.
//! These rows report exact stocks and receipts; they never adjudicate a tick.

mod freight_orders;

mod physical_routes;

mod shared_text;

pub(crate) use freight_orders::FreightOrderRegistry;

pub use freight_orders::{freight_order_identity, FreightOrderError, FreightOrderIndex};

pub use shared_text::SharedText;
pub(crate) use shared_text::{reading_shared, Names};

pub use physical_routes::{PhysicalRouteError, PhysicalRouteIndex};

#[path = "production_observation/snapshot.rs"]
mod snapshot;

mod commuting;

pub use commuting::{county_commuting, Commuters, CountyCommuting};

mod stock_cover;

mod work_change;

pub use stock_cover::stock_cover_lines;
pub(crate) use work_change::grouped;
pub use work_change::{work_change_lines, NamedWorkplace, WorkChangeLine, WorkChangeScope};

pub use snapshot::{
    CompletedProductionFinalDemand, CompletedProductionFreightCapacity, CompletedProductionLabor,
    CompletedProductionMaintenance, CompletedProductionMerchantHandling,
    CompletedProductionStaffing, CompletedProductionStaffingMember, DesignedProcessAttribution,
    ObservedKnownSubtotal, ObservedNationalCohortContext, ObservedSectorContext,
    PhysicalRouteDefinition, ProductionAidCapacityOrder, ProductionBusinessSubject,
    ProductionCapacityKind, ProductionDeliveryEvidence, ProductionDeliveryStage, ProductionEvent,
    ProductionFinalDemandAccount, ProductionFinalDemandOrder, ProductionFreight,
    ProductionFreightCapacityAccount, ProductionFreightCapacityOrder,
    ProductionFreightOrderDefinition, ProductionFreightReservation, ProductionHandlingCoefficient,
    ProductionInput, ProductionLabor, ProductionLaborAccount, ProductionLaborCompensation,
    ProductionMaintenanceAccount, ProductionMerchantHandlingAccount,
    ProductionMerchantHandlingOrder, ProductionOutboundKind, ProductionPhysicalEdge,
    ProductionProcess, ProductionRoadSource, ProductionRoute, ProductionRouteStage,
    ProductionRouteTransport, ProductionSite, ProductionSiteRole, ProductionSnapshot,
    ProductionStaffingAccount, ProductionStaffingMemberAccount, ProductionStaffingSubject,
    ProductionStock,
};
