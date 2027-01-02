//! Current production, inventory, freight and order state.

use crate::AdjustmentReceipt;
use crate::CompanyBasisMovement;
use crate::HouseholdLifecycleReceipt;
use crate::HouseholdTierReceipt;
use crate::HouseholdWantReceipt;
use crate::MarketClearingReceipt;
use crate::ResidentWorkforceAttrition;
use babylon_kernel::economic_location::EconomicLocation;

/// Designed serialization and validation ceiling, not material abundance.
pub const MAX_MATERIAL_CIRCUIT_ROWS: usize = 65_536;
/// Designed ceiling for the installed equipment cohorts of a 260-period game. The national opening installs
/// 55,529 cohorts and a going country adds about 1,330 to 1,400 a period (87,912 after 33 closes), so 260
/// periods need about 390,000 to 420,000 rows; the next power of two leaves room for about 335 periods at
/// that rate. Installations in work keep `MAX_MATERIAL_CIRCUIT_ROWS`.
pub const MAX_INSTALLED_EQUIPMENT_COHORTS: usize = 524_288;
/// Derived ceiling of the cost book's equipment rows: one for each installed cohort and each installation in
/// work.
pub const MAX_EQUIPMENT_CARRYING_ROWS: usize =
    MAX_INSTALLED_EQUIPMENT_COHORTS + MAX_MATERIAL_CIRCUIT_ROWS;
/// Designed ceiling after a calm national close held 65,696 freight lots (58,336 at the first
/// close and 64,484 at the second on a going period's money). It bounds the state's freight lots,
/// and the state's and the aid book's lots together; the aid book's own lots keep
/// `MAX_MATERIAL_CIRCUIT_ROWS`.
pub const MAX_FREIGHT_LOTS: usize = 262_144;
/// Designed ceiling after the actual national close exceeded 65,536 service orders; raised to
/// hold the orders of several sellers a household (shared custom).
pub const MAX_SERVICE_ORDERS: usize = 262_144;
/// Designed ceiling after the actual national close exceeded 65,536 delivery orders.
///
/// PER-354 national qualification: 116,080 orders before the fourth close and
/// 193,606 before the twelfth; the former 131,072 ceiling refuses the required
/// 52/325-period horizon. The raised bound keeps a 2.7x margin over the
/// measured twelfth-period book.
pub const MAX_DELIVERY_ORDERS: usize = 524_288;
/// Derived total of independently bounded delivery, retail and service principals.
pub const MAX_MATERIAL_ORDER_PRINCIPALS: usize =
    MAX_DELIVERY_ORDERS + MAX_MATERIAL_CIRCUIT_ROWS + MAX_SERVICE_ORDERS;
/// Designed ceiling for the measured 73,504 national site-stock rows.
pub const MAX_INVENTORY_ROWS: usize = 131_072;
/// Designed ceiling for the measured 114,680 national recipe inputs.
pub const MAX_INPUT_COEFFICIENTS: usize = 131_072;
/// Designed ceiling for the measured 306,620 national supply ways: the relations, and the ways of buyers at home and of
/// machines to their nearest makers (ADR392 B13).
pub const MAX_SUPPLIER_ROUTES: usize = 524_288;
/// Designed ceiling for the measured 247,928 route/capacity memberships.
pub const MAX_ROUTE_CAPACITY_MEMBERSHIPS: usize = 262_144;
/// Designed ceiling for the measured 118,881 technical service connections.
pub const MAX_SERVICE_CONNECTIONS: usize = 131_072;
/// Designed ceiling for the measured 79,489 cash and capital account owners.
pub const MAX_MONETARY_ACCOUNTS: usize = 131_072;
/// Two bases and two recipients for each captured account.
pub const MAX_TAX_POLICIES: usize = 262_144;
/// Named programs of the public accounts.
pub const MAX_PUBLIC_PROGRAMS: usize = 256;
/// Designed ceiling for 87,960 captured household needs and purchase policies.
pub const MAX_HOUSEHOLD_NEEDS: usize = 131_072;
/// Two tiers of the bound on household needs.
pub const MAX_HOUSEHOLD_WANTS: usize = 262_144;
/// Designed ceiling for 90,794 independently captured ownership/equity claims.
pub const MAX_OWNERSHIP_CLAIMS: usize = 131_072;
/// Designed ceiling for the measured 138,337 national procurement policies.
pub const MAX_REPLENISHMENT_POLICIES: usize = 262_144;
/// Designed ceiling for 112,805 distinct work purposes sharing counted workers.
pub const MAX_STAFFING_WORK_SOURCES: usize = 131_072;
/// Derived ceiling: retail retirement permits a second bounded handling pass.
pub const MAX_HANDLING_RECEIPTS_PER_PERIOD: usize = 2 * MAX_MATERIAL_CIRCUIT_ROWS;
/// Derived transition ceiling for disjoint input and labor resource groups.
pub const MAX_PRODUCTION_RESOURCE_GROUPS: usize =
    MAX_INPUT_COEFFICIENTS + MAX_MATERIAL_CIRCUIT_ROWS;

macro_rules! identity_type {
    ($name:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(transparent)]
        pub struct $name([u8; 32]);

        impl $name {
            #[must_use]
            pub const fn from_bytes(bytes: [u8; 32]) -> Self {
                Self(bytes)
            }

            #[must_use]
            pub const fn as_bytes(self) -> [u8; 32] {
                self.0
            }
        }
    };
}

use crate::AgencyObservationFundingReceipt;
use crate::AidReceipt;
use crate::CapitalContributionReceipt;
use crate::CircuitAccounting;
use crate::CollectionReceipt;
use crate::EquipmentPosition;
use crate::EquipmentWearReceipt;
use crate::HouseholdConsumptionReceipt;
use crate::HouseholdContributionUse;
use crate::HouseholdDemandReceipt;
use crate::HouseholdServiceReceipt;
use crate::HouseholdTimeReceipt;
use crate::IncomeReceipt;
use crate::InstallationDecisionReceipt;
use crate::InstallationReceipt;
use crate::InvestmentReceipt;
use crate::LaborUseReceipt;
use crate::MaterialCatalog;
use crate::MemberLaborUseReceipt;
use crate::MoneyTransferReceipt;
use crate::OrderReceipt;
use crate::PreferenceTaking;
use crate::PriceReceipt;
use crate::ProcurementReceipt;
use crate::ProductionPlanReceipt;
use crate::PublicBudgetReceipt;
use crate::PublicProgramReceipt;
use crate::RecurringEconomy;
use crate::RollingProcessSupply;
use crate::ServiceConnection;
use crate::ServiceMarketReceipt;
use crate::ServiceOrder;
use crate::ServiceOutputReceipt;
use crate::ServicePerformanceReceipt;
use crate::ShareMarket;
use crate::StaffingMemberReceipt;
use crate::StaffingState;
use crate::TaxReceipt;
use crate::WageAccrualReceipt;
use crate::{CompanyDistributionReceipt, DistributionReceipt};
pub(crate) use identity_type;
use std::collections::BTreeMap;

identity_type!(SiteId);
identity_type!(GoodId);
identity_type!(UnitId);
identity_type!(ProcessId);
identity_type!(OrderId);

/// One process output coefficient in exact units per batch.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProcessOutput {
    pub process_id: ProcessId,
    pub site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub quantity_per_batch: u64,
}

/// How much of a workplace's work stops for the part of an input it doesn't have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum InputStop {
    /// Every batch without the input is a batch not made.
    All = 1,
    /// One in two of the batches without the input is still made.
    Half = 2,
    /// The work goes on without the input.
    None = 3,
}

impl InputStop {
    /// The batches made of the `wanted`, where the input covers `covered` of them. Half of an odd number of batches
    /// is rounded down.
    #[must_use]
    pub const fn batches(self, wanted: u64, covered: u64) -> u64 {
        if covered >= wanted {
            return wanted;
        }
        match self {
            Self::All => covered,
            Self::Half => covered + (wanted - covered) / 2,
            Self::None => wanted,
        }
    }
}

/// One material-input coefficient in exact units per batch, and what stops where the input is short.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct InputOutputCoefficient {
    pub process_id: ProcessId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub quantity_per_batch: u64,
    /// `All` is the rule of fixed proportions.
    pub stops: InputStop,
}

/// Exact labor-time required for one process batch.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LaborCoefficient {
    pub process_id: ProcessId,
    pub unit_id: UnitId,
    pub quantity_per_batch: u64,
}

/// How the accounts of labour (ADR461) and the reading of classes (ADR425) take one trade's workplaces.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct TradeTerms {
    /// The part of its hours that makes value and goes into what it makes, in ten-thousandths; the rest is given to
    /// lending, renting out or guarding, which store nothing (ADR322 H2, the Director's pick of 2026-11-23). None
    /// for a trade that no price pays for, public provision: it stands in no account, and its goods store all.
    pub making_bps: Option<u16>,
    /// Whether it sells a service, which is used as it is made.
    pub sells_a_service: bool,
    /// How pay is spread over the people of one of its workplaces: the pay of each equal part of them, lowest first,
    /// on any scale. Empty where all are paid the same.
    pub pay: Vec<u32>,
    /// Its workplaces.
    pub sites: Vec<SiteId>,
}

impl TradeTerms {
    /// Every hour.
    pub const WHOLE_BPS: u16 = 10_000;

    /// Whether `pay` can stand for the parts of a workplace: no pay of nothing, and the lowest first.
    #[must_use]
    pub fn is_a_spread(pay: &[u32]) -> bool {
        pay.first().is_none_or(|least| *least > 0) && pay.is_sorted()
    }

    /// Whether its figures can be read: a part of its hours no larger than all of them, and a spread of pay.
    #[must_use]
    pub fn is_well_formed(&self) -> bool {
        self.making_bps.is_none_or(|bps| bps <= Self::WHOLE_BPS) && Self::is_a_spread(&self.pay)
    }
}

/// Exact on-hand inventory at one site.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct InventoryRow {
    pub site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub quantity: u64,
}

/// Closed V1 access mode for orders that can realize after delivery.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum OrderAccessMode {
    CommoditySale = 1,
}

/// Materialized unshipped demand for one order.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct BacklogRow {
    pub order_id: OrderId,
    pub quantity: u64,
}

/// Available process batches at one site and period.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CapacityRow {
    pub process_id: ProcessId,
    pub site_id: SiteId,
    pub period: u64,
    pub available_batches: u64,
}

/// Available attributed labor-time at one site and period.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct LaborCapacityRow {
    pub site_id: SiteId,
    pub unit_id: UnitId,
    pub period: u64,
    pub available: u64,
}

/// A plan derived at the prior close and bounded again when executed.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProductionCommitment {
    pub process_id: ProcessId,
    pub site_id: SiteId,
    pub period: u64,
    pub planned_batches: u64,
}

/// Actual production and its planned upper bound.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductionReceipt {
    pub process_id: ProcessId,
    pub site_id: SiteId,
    pub planned_batches: u64,
    pub produced_batches: u64,
}

/// One lot credited to destination inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArrivalReceipt {
    pub order_id: OrderId,
    pub quantity: u64,
}

/// Accepted commodity-sale delivery after destination inventory is credited.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryReceipt {
    pub order_id: OrderId,
    pub quantity: u64,
}

/// Commodity quantity realized only after its accepted arrival.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RealizationReceipt {
    pub order_id: OrderId,
    pub quantity: u64,
}

/// Parts-per-million denominator for exact freight loss.
pub const FREIGHT_LOSS_PARTS_PER_MILLION: u32 = 1_000_000;
identity_type!(LogisticsNodeId);
identity_type!(CorridorId);
identity_type!(RouteId);
identity_type!(FreightLotId);

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SiteLogisticsNode {
    pub site_id: SiteId,
    pub node_id: LogisticsNodeId,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct OrderRow {
    pub order_id: OrderId,
    pub access_mode: OrderAccessMode,
    pub buyer_site_id: SiteId,
    pub supplier_site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub ordered: u64,
    pub shipped: u64,
    pub lost: u64,
    pub delivered: u64,
    pub realized: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoutedDispatchReceipt {
    pub lot_id: FreightLotId,
    pub order_id: OrderId,
    pub route_id: RouteId,
    pub quantity: u64,
    pub final_arrival_period: u64,
}

/// Bound on timed stages, independently of physical path length.
pub const MAX_ROUTE_STAGES_PER_ROUTE: usize = 16;
/// Designed bound on total order/resource requests during one freight close.
///
/// PER-354 national qualification: the twelfth close produced 1,114,113
/// freight resource requests, one above the former bound. The raised bound
/// keeps a 4x margin for the 52/325-period horizon.
pub const MAX_FREIGHT_RESOURCE_REQUESTS: usize = 4_456_448;

/// Transport attached to an internal supply relation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum SupplierTransport {
    Local = 1,
    Staged = 2,
}

/// One exact supplier relationship; local circulation creates no freight lot.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SupplierRoute {
    pub buyer_site_id: SiteId,
    pub supplier_site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub route_id: RouteId,
    pub transport_kind: SupplierTransport,
}

/// Positive inter-owner local transfer; distinct from physical freight arrival.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalTransferReceipt {
    pub order_id: OrderId,
    pub supplier_site_id: SiteId,
    pub buyer_site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub quantity: u64,
}

/// One timed transport stage; physical geometry does not advance this clock.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RouteStage {
    pub route_id: RouteId,
    pub stage_index: u16,
    pub from_node_id: LogisticsNodeId,
    pub to_node_id: LogisticsNodeId,
    pub travel_periods: u16,
    pub loss_ppm: u32,
}
/// One nonduplicated capacity membership of a transport stage.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RouteStageCapacity {
    pub route_id: RouteId,
    pub stage_index: u16,
    pub corridor_id: CorridorId,
}
/// Unreserved grams for one shared principal and departure period.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct CorridorCapacity {
    pub corridor_id: CorridorId,
    pub period: u64,
    pub available_grams: u64,
}
/// Native goods in transit through one timed stage.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RoutedFreightLot {
    pub lot_id: FreightLotId,
    pub order_id: OrderId,
    pub route_id: RouteId,
    pub dispatch_period: u64,
    pub current_stage_index: u16,
    pub stage_arrival_period: u64,
    pub source_site_id: SiteId,
    pub destination_site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub quantity: u64,
}
identity_type!(FinalDemandPrincipalId);

/// One row's opening weight in an account's ask for a product that has several sellers (C1). The rows of a
/// key `(principal, good, unit)` take its ask in proportion to their weights. The compiler writes weights
/// that sum to 1,000,000,000,000 for a key, so a weight keeps its digits when it is cut for a smaller reach.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HouseholdPurchaseShare {
    pub principal_id: FinalDemandPrincipalId,
    pub seller_site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub weight: u64,
}

impl HouseholdPurchaseShare {
    /// The order of the table: account, good, unit, then seller.
    #[must_use]
    pub const fn key(&self) -> (FinalDemandPrincipalId, GoodId, UnitId, SiteId) {
        (
            self.principal_id,
            self.good_id,
            self.unit_id,
            self.seller_site_id,
        )
    }
}

/// What one seller could make for households at the opening (C4): units a period for a service provider,
/// hours for a shop (one row a shop and good, the same hours on each).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SellerOpeningReach {
    pub site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub opening_reach: u64,
}

/// Staffed circulation role; neither role transforms its goods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum MerchantRole {
    Wholesale = 1,
    Retail = 2,
}

/// One outbound handling and labor principal for a merchant site.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MerchantHandling {
    pub site_id: SiteId,
    pub location: EconomicLocation,
    pub role: MerchantRole,
    pub capacity_id: CorridorId,
    pub labor_unit_id: UnitId,
}

/// Exact positive outbound handling hours for one native unit.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct MerchantHandlingCoefficient {
    pub site_id: SiteId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub hours_per_unit: u64,
    /// The units that `hours_per_unit` hours handle. 1 is the rule of a whole number of hours for each unit.
    pub units: u64,
}

/// End-buyer account identity and market location, without a stock assertion.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FinalDemandPrincipal {
    pub id: FinalDemandPrincipalId,
    pub location: EconomicLocation,
}

/// Finite native-good handoff order; fulfillment does not assert consumption.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct FinalDemandOrder {
    pub order_id: OrderId,
    pub retailer_site_id: SiteId,
    pub demand_principal_id: FinalDemandPrincipalId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub ordered: u64,
    pub fulfilled: u64,
}

/// Disjoint identities for routed shipment and local retail handoff requests.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum OutboundOrderId {
    Delivery(OrderId),
    LocalFinalDemand(OrderId),
    Service(OrderId),
}

/// Independent per-order physical ceiling before handling labor, excluding
/// competition, and actual outbound handling. The ceiling is a Designed demand
/// approximation, not a jointly feasible allocation or promised employment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerchantHandlingReceipt {
    pub site_id: SiteId,
    pub order: OutboundOrderId,
    pub feasible_quantity: u64,
    pub handled_quantity: u64,
    pub needed_hours: u64,
    pub used_hours: u64,
}

/// Positive local handoff, credited once without freight or a journey.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalRetailFulfillmentReceipt {
    pub order_id: OrderId,
    pub retailer_site_id: SiteId,
    pub demand_principal_id: FinalDemandPrincipalId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub quantity: u64,
}

/// One explicitly bound repair provider and dependent production process.
/// Coefficients and nameplate service capacity are Designed content quantities.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintenanceBinding {
    pub provider_site_id: SiteId,
    pub consumer_process_id: ProcessId,
    pub spare_good_id: GoodId,
    pub spare_unit_id: UnitId,
    pub labor_unit_id: UnitId,
    pub spare_units_per_job: u64,
    pub labor_units_per_job: u64,
    pub enabled_batches_per_job: u64,
    pub maximum_jobs_per_period: u64,
}

/// Nonbankable enabled batches valid only in the named opening period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MaintenanceService {
    pub period: u64,
    pub available_batches: u64,
}

/// Complete whole-job accounting, including explicit zero completed work.
/// Same-close local deliveries occur later and cannot supply these jobs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaintenanceReceipt {
    pub binding: MaintenanceBinding,
    pub period: u64,
    pub opening_service_batches: u64,
    pub consumed_service_batches: u64,
    pub expired_service_batches: u64,
    pub prospective_batches: u64,
    pub requested_jobs: u64,
    pub opening_spare_parts: u64,
    pub arrived_spare_parts: u64,
    pub available_spare_parts: u64,
    pub available_labor_hours: u64,
    pub completed_jobs: u64,
    pub consumed_spare_parts: u64,
    pub consumed_labor_hours: u64,
    pub next_service: MaintenanceService,
}

/// Physical capacity supply is explicit and independent of accounting or prices.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CapacitySupply {
    /// Existing dated residual tables are finite; missing periods supply zero.
    FiniteSchedule,
    /// Existing equipment supplies a new period, net of advance freight bookings.
    Rolling(Box<RollingCapacitySupply>),
}

/// Installed equipment nameplate; cash or an equipment order does not create it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledProcessCapacity {
    pub process_id: ProcessId,
    pub site_id: SiteId,
    pub batches_per_period: u64,
}

/// Physical shared throughput, including separately bound merchant handling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedCapacitySupply {
    pub corridor_id: CorridorId,
    pub grams_per_period: u64,
}

/// Original dispatch grams remain booked even if the associated freight is lost.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FutureCapacityReservation {
    pub departure_period: u64,
    pub corridor_id: CorridorId,
    pub reserved_grams: u64,
}

/// Authored rolling policy shared by every period of one campaign.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RollingCapacitySupply {
    pub processes: RollingProcessSupply,
    pub shared: Vec<SharedCapacitySupply>,
}

/// Current advance bookings and installed-equipment position.
///
/// The authored policy lives in the catalog; only these quantities change.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CapacityReservations {
    pub equipment: EquipmentPosition,
    pub future: Vec<FutureCapacityReservation>,
}

/// Complete current state; stock and recipe quantities retain their native units.
///
/// Immutable definitions live once in [`MaterialCatalog`]; this struct
/// owns only quantities that change between periods.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialCircuitState {
    pub period: u64,
    pub accounting: CircuitAccounting,
    pub service_connections: Vec<ServiceConnection>,
    pub service_orders: Vec<ServiceOrder>,
    pub route_stage_capacities: Vec<RouteStageCapacity>,
    pub inventory: Vec<InventoryRow>,
    pub orders: Vec<OrderRow>,
    pub freight: Vec<RoutedFreightLot>,
    pub corridor_capacities: Vec<CorridorCapacity>,
    pub capacities: Vec<CapacityRow>,
    /// Admitted commitments installed by the preceding close.
    pub labor: Vec<LaborCapacityRow>,
    pub production_commitments: Vec<ProductionCommitment>,
    pub final_demand_principals: Vec<FinalDemandPrincipal>,
    pub final_demand_orders: Vec<FinalDemandOrder>,
    pub maintenance_service: Option<MaintenanceService>,
    pub capacity_reservations: CapacityReservations,
}

impl MaterialCircuitState {
    /// The recurring economy of a monetary state that has one.
    #[must_use]
    pub(crate) fn recurring_economy(&self) -> Option<&RecurringEconomy> {
        let CircuitAccounting::Monetary(e) = &self.accounting else {
            return None;
        };
        e.recurring.as_deref()
    }
    /// Version 27 or 28: bills between businesses (PER-393).
    #[must_use]
    pub fn has_bills(&self) -> bool {
        let CircuitAccounting::Monetary(e) = &self.accounting else {
            return false;
        };
        e.financial.has_bills()
    }
    /// Versions 35 to 46: public debt books (ADR362).
    #[must_use]
    pub fn has_debt(&self) -> bool {
        let CircuitAccounting::Monetary(e) = &self.accounting else {
            return false;
        };
        e.financial.has_debt()
    }
    /// 300 added to the version: the share market.
    #[must_use]
    pub fn share_market(&self) -> Option<&ShareMarket> {
        let CircuitAccounting::Monetary(e) = &self.accounting else {
            return None;
        };
        e.financial.share_market.as_ref()
    }
    /// Version 25 or 26: a budget in proportion, a program or a layoff record.
    #[must_use]
    pub fn has_public_program_extension(&self) -> bool {
        let CircuitAccounting::Monetary(e) = &self.accounting else {
            return false;
        };
        e.financial.has_public_program_extension()
    }
    /// Exact admitted-minus-shipped demand, derived from current orders.
    ///
    /// # Errors
    /// Refuses an order that shipped more than it admitted.
    pub fn derived_backlog(&self) -> Result<Vec<BacklogRow>, MaterialCircuitError> {
        self.orders
            .iter()
            .map(|order| {
                order
                    .ordered
                    .checked_sub(order.shipped)
                    .map(|quantity| BacklogRow {
                        order_id: order.order_id,
                        quantity,
                    })
                    .ok_or(MaterialCircuitError::BacklogInvariant)
            })
            .collect()
    }

    /// Exact labor schedule for this period, joined from admitted staffing.
    ///
    /// Every catalog work principal appears, including an explicit zero; pool
    /// principals outside the catalog are preserved so validation can refuse them.
    ///
    /// # Errors
    /// Refuses a staffing period that is not this state's period, a row bound or
    /// an unrepresentable aggregate.
    pub fn derived_labor_schedule(
        &self,
        catalog: &MaterialCatalog,
        staffing: &StaffingState,
    ) -> Result<Vec<LaborCapacityRow>, MaterialCircuitError> {
        if staffing.period() != self.period {
            return Err(MaterialCircuitError::PeriodInvariant);
        }
        if self.labor.len() > MAX_MATERIAL_CIRCUIT_ROWS {
            return Err(MaterialCircuitError::RowLimit);
        }
        let mut hours = BTreeMap::<(SiteId, UnitId), u64>::new();
        for pool in staffing.pools() {
            let available = pool
                .employed()
                .checked_mul(pool.binding().policy().hours_per_person())
                .ok_or(MaterialCircuitError::Arithmetic)?;
            *hours
                .entry((pool.binding().site_id(), pool.binding().unit_id()))
                .or_default() = available;
        }
        for (output, coefficient) in catalog
            .process_outputs
            .iter()
            .zip(&catalog.labor_coefficients)
        {
            hours
                .entry((output.site_id, coefficient.unit_id))
                .or_default();
        }
        for merchant in &catalog.merchants {
            hours
                .entry((merchant.site_id, merchant.labor_unit_id))
                .or_default();
        }
        if let Some(binding) = &catalog.maintenance_binding {
            hours
                .entry((binding.provider_site_id, binding.labor_unit_id))
                .or_default();
        }
        Ok(hours
            .into_iter()
            .map(|((site_id, unit_id), available)| LaborCapacityRow {
                site_id,
                unit_id,
                period: self.period,
                available,
            })
            .collect())
    }
}
/// Exact V3 mass-weighted freight refusal classes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u16)]
pub enum MaterialCircuitError {
    ShareMarketInvariant = 42,
    HousingInvariant = 40,
    StreetInvariant = 41,
    PublicProgramInvariant = 39,
    CompanyPortfolioEvidence = 35,
    CompanyPortfolioSelection = 36,
    MarketClearingInvariant = 38,
    HouseholdLifecycleInvariant = 37,
    HouseholdTimeInvariant = 31,
    AidInvariant = 32,
    AidAuthority = 33,
    CollectionInvariant = 34,
    EquipmentInvariant = 30,
    RowLimit = 1,
    ZeroQuantity = 2,
    DuplicateRow = 3,
    OrderInvariant = 4,
    BacklogInvariant = 5,
    FreightInvariant = 6,
    ProcessInvariant = 7,
    PeriodInvariant = 8,
    Arithmetic = 9,
    RouteInvariant = 10,
    CapacityInvariant = 11,
    WireLimit = 12,
    WireDomain = 13,
    WireVersion = 14,
    WireTruncated = 15,
    WireTrailing = 16,
    WireEnum = 17,
    WireNoncanonical = 18,
    MassInvariant = 19,
    MerchantInvariant = 20,
    FinalDemandInvariant = 21,
    MaintenanceInvariant = 22,
    MonetaryInvariant = 23,
    PayrollInvariant = 24,
    PurchaseInvariant = 25,
    ValuationInvariant = 26,
    ServiceInvariant = 27,
    FinancialInvariant = 28,
}

/// Unknown language-neutral routed-material refusal code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownMaterialCircuitErrorCode(pub u16);

impl TryFrom<u16> for MaterialCircuitError {
    type Error = UnknownMaterialCircuitErrorCode;

    fn try_from(value: u16) -> Result<Self, Self::Error> {
        match value {
            1 => Ok(Self::RowLimit),
            2 => Ok(Self::ZeroQuantity),
            3 => Ok(Self::DuplicateRow),
            4 => Ok(Self::OrderInvariant),
            5 => Ok(Self::BacklogInvariant),
            6 => Ok(Self::FreightInvariant),
            7 => Ok(Self::ProcessInvariant),
            8 => Ok(Self::PeriodInvariant),
            9 => Ok(Self::Arithmetic),
            10 => Ok(Self::RouteInvariant),
            11 => Ok(Self::CapacityInvariant),
            12 => Ok(Self::WireLimit),
            13 => Ok(Self::WireDomain),
            14 => Ok(Self::WireVersion),
            15 => Ok(Self::WireTruncated),
            16 => Ok(Self::WireTrailing),
            17 => Ok(Self::WireEnum),
            18 => Ok(Self::WireNoncanonical),
            19 => Ok(Self::MassInvariant),
            20 => Ok(Self::MerchantInvariant),
            21 => Ok(Self::FinalDemandInvariant),
            22 => Ok(Self::MaintenanceInvariant),
            23 => Ok(Self::MonetaryInvariant),
            24 => Ok(Self::PayrollInvariant),
            25 => Ok(Self::PurchaseInvariant),
            26 => Ok(Self::ValuationInvariant),
            27 => Ok(Self::ServiceInvariant),
            28 => Ok(Self::FinancialInvariant),
            30 => Ok(Self::EquipmentInvariant),
            31 => Ok(Self::HouseholdTimeInvariant),
            32 => Ok(Self::AidInvariant),
            33 => Ok(Self::AidAuthority),
            34 => Ok(Self::CollectionInvariant),
            35 => Ok(Self::CompanyPortfolioEvidence),
            37 => Ok(Self::HouseholdLifecycleInvariant),
            38 => Ok(Self::MarketClearingInvariant),
            39 => Ok(Self::PublicProgramInvariant),
            40 => Ok(Self::HousingInvariant),
            41 => Ok(Self::StreetInvariant),
            42 => Ok(Self::ShareMarketInvariant),
            36 => Ok(Self::CompanyPortfolioSelection),
            _ => Err(UnknownMaterialCircuitErrorCode(value)),
        }
    }
}

impl From<MaterialCircuitError> for u16 {
    fn from(value: MaterialCircuitError) -> Self {
        value as Self
    }
}

/// Loss attributed to a timed stage, independently of its capacity memberships.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreightLossReceipt {
    pub lot_id: FreightLotId,
    pub order_id: OrderId,
    pub route_id: RouteId,
    pub stage_index: u16,
    pub quantity: u64,
}
/// Atomic successor with native quantity receipts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialCircuitTransition {
    pub household_lifecycle: Vec<HouseholdLifecycleReceipt>,
    pub resident_workforce_attrition: Vec<ResidentWorkforceAttrition>,
    pub agency_attendance: Vec<AgencyObservationFundingReceipt>,
    pub aid: Vec<AidReceipt>,
    pub collections: Vec<CollectionReceipt>,
    pub aid_contributions: Vec<HouseholdContributionUse>,
    pub household_time: Vec<HouseholdTimeReceipt>,
    pub installation: Vec<InstallationReceipt>,
    pub installation_decisions: Vec<InstallationDecisionReceipt>,
    pub equipment_wear: Vec<EquipmentWearReceipt>,
    pub investment: Vec<InvestmentReceipt>,
    pub public_budgets: Vec<PublicBudgetReceipt>,
    /// One row for each program and recipient, in (program key, recipient) order.
    pub public_programs: Vec<PublicProgramReceipt>,
    /// What a preference took out of each program's payment to each account (ADR480), in the dues' order.
    pub preference_takings: Vec<PreferenceTaking>,
    pub taxes: Vec<TaxReceipt>,
    pub distributions: Vec<DistributionReceipt>,
    pub company_basis: Vec<CompanyBasisMovement>,
    pub company_distributions: Vec<CompanyDistributionReceipt>,
    pub contributions: Vec<CapitalContributionReceipt>,
    pub staffing_members: Vec<StaffingMemberReceipt>,
    pub member_labor_use: Vec<MemberLaborUseReceipt>,
    pub service_performance: Vec<ServicePerformanceReceipt>,
    pub household_services: Vec<HouseholdServiceReceipt>,
    pub service_markets: Vec<ServiceMarketReceipt>,
    pub service_outputs: Vec<ServiceOutputReceipt>,
    pub income: Vec<IncomeReceipt>,
    pub state: MaterialCircuitState,
    pub household_demand: Vec<HouseholdDemandReceipt>,
    pub household_consumption: Vec<HouseholdConsumptionReceipt>,
    pub procurement: Vec<ProcurementReceipt>,
    pub production_plans: Vec<ProductionPlanReceipt>,
    pub prices: Vec<PriceReceipt>,
    pub money_transfers: Vec<MoneyTransferReceipt>,
    pub wage_accruals: Vec<WageAccrualReceipt>,
    pub labor_use: Vec<LaborUseReceipt>,
    pub production: Vec<ProductionReceipt>,
    pub dispatches: Vec<RoutedDispatchReceipt>,
    pub losses: Vec<FreightLossReceipt>,
    pub arrivals: Vec<ArrivalReceipt>,
    pub deliveries: Vec<DeliveryReceipt>,
    pub realizations: Vec<RealizationReceipt>,
    pub handling: Vec<MerchantHandlingReceipt>,
    pub local_fulfillments: Vec<LocalRetailFulfillmentReceipt>,
    pub local_transfers: Vec<LocalTransferReceipt>,
    pub maintenance: Option<MaintenanceReceipt>,
    /// The short markets of the period, in the order of the moments of sale. Empty without a market
    /// policy.
    pub market_clearings: Vec<MarketClearingReceipt>,
    /// What each account wanted and bought of each want, by account, tier, good and unit. Empty
    /// unless the catalog has wants.
    pub household_wants: Vec<HouseholdWantReceipt>,
    /// What each account wanted and bought in each tier, at posted prices, by account and tier.
    pub household_tiers: Vec<HouseholdTierReceipt>,
    /// What the rules of ADR314 did, in the order they acted. Empty unless the catalog asks.
    pub adjustments: Vec<AdjustmentReceipt>,
    /// What the orders of the period did, in the order they acted (ADR323). Empty unless the close was given
    /// orders.
    pub orders: Vec<OrderReceipt>,
}
