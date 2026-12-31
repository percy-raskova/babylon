//! Leaf implementation for the parent module; public paths stay on the parent.

use super::SharedText;
use crate::ArchiveEvidenceClass;
use crate::CompletedMaterialBalance;
use crate::ProductionGoodsPriceAccount;
use crate::ProductionHouseholdAccount;
use crate::ProductionHouseholdServiceAccount;
use crate::ProductionValueAgainstPrice;
use crate::ProductionWorkplaceCause;
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::economic_location::EconomicLocation;
use serde::{Deserialize, Serialize};

/// One complete role-scoped view of the committed circuit.
/// Row collections are unordered multisets; duplicate rows remain significant.
/// Event sequence is meaningful, while each event's subject list is unordered.
/// The enclosing observation supplies the scope for
/// [`crate::observer_reader::ObserverEconomySnapshot::production_evidence_digest`].
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionSnapshot {
    pub scenario_label: String,
    pub duration: CampaignDuration,
    pub content_authority_sha256: String,
    pub physical_edges: Vec<ProductionPhysicalEdge>,
    pub road_source: Option<ProductionRoadSource>,
    pub sites: Vec<ProductionSite>,
    pub routes: Vec<ProductionRoute>,
    /// Shared physical definitions; supplier quantities remain on each relation.
    pub physical_routes: Vec<PhysicalRouteDefinition>,
    pub freight: Vec<ProductionFreight>,
    /// Each mass-capacity principal is disclosed once, with distinct reservation periods.
    pub freight_capacity_accounts: Vec<ProductionFreightCapacityAccount>,
    /// Exact complete order tuples shared by reservation occurrences.
    pub freight_order_definitions: Vec<ProductionFreightOrderDefinition>,
    /// Events for this selected period; historical observations provide earlier receipts.
    pub events: Vec<ProductionEvent>,
    pub merchant_handling_accounts: Vec<ProductionMerchantHandlingAccount>,
    pub final_demand_accounts: Vec<ProductionFinalDemandAccount>,
    /// Actual resident inventories and consumption; merchant fulfillment is separate.
    pub household_accounts: Vec<ProductionHouseholdAccount>,
    /// Current-period services satisfy needs directly and never become pantry inventory.
    pub household_service_accounts: Vec<ProductionHouseholdServiceAccount>,
    /// Per-good current quotes and their latest committed demand, stock and cost evidence.
    pub goods_price_accounts: Vec<ProductionGoodsPriceAccount>,
    /// One exact service dependency; absent in campaigns without maintenance.
    pub maintenance_account: Option<ProductionMaintenanceAccount>,
    /// Each exact site/unit labor principal occurs once, across all its processes.
    pub labor_accounts: Vec<ProductionLaborAccount>,
    /// Exact graph-owned modeled people and retained work requests at this scope.
    /// A missing account is not an observed zero; foundation has no completed event.
    pub staffing_accounts: Vec<ProductionStaffingAccount>,
    /// Exact completed-period stock accounting; absent at foundation.
    pub material_balance: Option<CompletedMaterialBalance>,
    /// Deduplicated public 2024 source cells, never current modeled employment.
    pub observed_contexts: Vec<ObservedSectorContext>,
    /// Source-cohort subtotals preserve missing cells and never allocate persons.
    pub national_observed_contexts: Vec<ObservedNationalCohortContext>,
    /// Designed attribution only; these are not supplier or employment relations.
    pub process_attributions: Vec<DesignedProcessAttribution>,
    /// Declared assumptions and source artifact identifiers.
    pub provenance: Vec<String>,
    /// Why work changed at the selected close (ADR343, criterion 5): one row a workplace that the stop rule, the
    /// restart or the bound on hiring acted on, that could not get an input in full, or whose plan fell. Empty at
    /// foundation and where nothing acted; left out of the record when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workplace_causes: Vec<ProductionWorkplaceCause>,
    /// Hours given against money got, by country, over the completed period (ADR461). Absent at foundation and in
    /// scenarios that keep no accounts of value; left out of the record when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value_against_price: Option<ProductionValueAgainstPrice>,
}

/// The exact authored BUSINESS node in an admitted cohort foundation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionBusinessSubject {
    pub scenario: String,
    pub local_name: String,
}

/// Observed private-industry county manufacturing totals from one source cell.
/// Metrics have their QCEW units: establishments, annual-average jobs, USD annual
/// payroll, and USD weekly mean wage. No metric allocates people to a process.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedSectorContext {
    pub subject: ProductionBusinessSubject,
    pub county_geoid: String,
    pub sector_code: String,
    pub sector_title: String,
    pub vintage: u16,
    pub annual_avg_estabs_count: u64,
    pub annual_avg_emplvl: Option<u64>,
    pub total_annual_wages: Option<u64>,
    pub annual_avg_wkly_wage: Option<u64>,
    pub source_url: String,
    pub source_file: String,
    pub source_sha256: String,
    pub artifact_sha256: String,
    pub evidence_class: ArchiveEvidenceClass,
}

/// A Designed process is set in this observed sector context. The link assigns
/// no workers, ownership, factory coordinates, market share, or physical output.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DesignedProcessAttribution {
    pub process_id: String,
    pub site_id: String,
    pub industry_code: String,
    pub cohort_subject: ProductionBusinessSubject,
    pub scenario_artifact_sha256: String,
    pub industry_artifact_sha256: String,
    pub evidence_class: ArchiveEvidenceClass,
}

/// One aggregate workplace with a typed geographic scope, never a factory coordinate.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionSite {
    pub id: String,
    pub location: EconomicLocation,
    pub name: String,
    pub industry_code: Option<String>,
    pub observed_employment: Option<u64>,
    pub roles: Vec<ProductionSiteRole>,
    pub sector_code: Option<String>,
    pub function: String,
    pub processes: Vec<ProductionProcess>,
    pub inventory: Vec<ProductionStock>,
}

impl ProductionSite {
    /// A county-only map has no invented position for foreign or dependency actors.
    #[must_use]
    pub fn county_geoid(&self) -> Option<String> {
        match self.location {
            EconomicLocation::County(county) => Some(county.geoid().to_string()),
            _ => None,
        }
    }
    #[must_use]
    pub fn is_in_county(&self, geoid: &str) -> bool {
        matches!(self.location,EconomicLocation::County(county) if county.geoid().as_str()==geoid)
    }
}

/// Known sums are not totals when one or more source cells are missing.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedKnownSubtotal {
    pub known_subtotal: u64,
    pub published_members: usize,
    pub missing_members: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObservedNationalCohortContext {
    pub site_id: String,
    pub subject: ProductionBusinessSubject,
    pub county_geoid: String,
    pub function: String,
    pub ownership: String,
    pub vintage: u16,
    pub establishments: ObservedKnownSubtotal,
    pub annual_average_jobs: ObservedKnownSubtotal,
    pub annual_payroll_usd: ObservedKnownSubtotal,
    pub artifact_sha256: String,
    pub function_mapping_sha256: String,
    pub evidence_class: ArchiveEvidenceClass,
}

/// An owner role does not imply a fabricated productive process.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductionSiteRole {
    Production,
    Wholesale,
    Retail,
    Maintenance,
}

/// One process within an owner; inventory and workforce belong to its site.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionProcess {
    pub id: String,
    pub name: String,
    /// Exact material identity; labels never serve as aggregation keys.
    pub output_good_id: String,
    pub output_unit_id: String,
    pub output_good: String,
    pub output_unit: String,
    pub output_per_batch: u64,
    /// Capacity at the next opening period, in exact process batches.
    pub available_batches: u64,
    /// Last committed production-family reading; absent at foundation.
    /// Omitted zero commitments in a complete family read as zero without
    /// inventing a producer receipt or event.
    pub planned_batches: Option<u64>,
    pub produced_batches: Option<u64>,
    pub inputs: Vec<ProductionInput>,
    pub labor: Vec<ProductionLabor>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionStock {
    pub good_id: String,
    pub unit_id: String,
    pub good: String,
    pub unit: String,
    pub quantity: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionInput {
    pub good_id: String,
    pub unit_id: String,
    pub good: String,
    pub unit: String,
    pub quantity_per_batch: u64,
    /// Period services have no durable on-hand stock.
    pub on_hand: Option<u64>,
    pub supplier_site_ids: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionLabor {
    pub unit: String,
    pub available: u64,
    pub quantity_per_batch: u64,
}

/// Exact time accounting, distinct from employment, headcount, or paid wages.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionLaborAccount {
    pub site_id: String,
    pub unit_id: String,
    pub unit: String,
    pub next_opening_period: u64,
    pub next_opening_available: u64,
    /// Absent at foundation; unused time expires within its completed period.
    pub completed: Option<CompletedProductionLabor>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedProductionLabor {
    pub period: u64,
    pub opening: u64,
    pub planned: u64,
    pub used: u64,
    pub unused: u64,
    pub handling_needed: u64,
    pub handling_used: u64,
    pub maintenance_needed: u64,
    pub maintenance_used: u64,
    pub installation_needed: u64,
    pub installation_used: u64,
}

/// Stable workplace or resident member subject of an admitted workforce composition.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionStaffingSubject {
    pub scenario: String,
    pub local_name: String,
}

/// Modeled population stocks at the selected committed period, separate from QCEW jobs.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionStaffingAccount {
    pub pool_id: String,
    pub site_id: String,
    pub unit_id: String,
    pub subject: ProductionStaffingSubject,
    pub hours_per_person: u64,
    pub labor_force: u64,
    pub employed: u64,
    pub reserve: u64,
    pub previous_unretained_hours: u64,
    /// The sole graph-owned resident person partitions of this workplace pool.
    pub members: Vec<ProductionStaffingMemberAccount>,
    pub next_opening_period: u64,
    pub next_opening_hours: u64,
    /// Absent at foundation; present only with exact committed staffing evidence.
    pub completed: Option<CompletedProductionStaffing>,
}

/// An aggregate household-residence/workplace group, never an individual person agent.
/// Its person counts remain separate from labor hours and source job estimates.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionStaffingMemberAccount {
    pub member_id: String,
    pub household_id: String,
    pub residence: EconomicLocation,
    pub subject: ProductionStaffingSubject,
    pub labor_force: u64,
    pub employed: u64,
    pub reserve: u64,
    pub next_opening_hours: u64,
    /// Physical controls have no captured compensation policy.
    pub compensation: Option<ProductionLaborCompensation>,
    pub completed: Option<CompletedProductionStaffingMember>,
}

/// Attendance mode does not identify political class or confer ownership.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum ProductionLaborCompensation {
    Wage { hourly_micro_units: i128 },
    WorkingOwner,
    UnpaidFamily,
}

/// Whether a count of moved persons is zero: such a count is left out, so a record of a period without moves
/// keeps the bytes it had before moves were recorded.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls `skip_serializing_if` with a reference"
)]
const fn moved_nobody(persons: &u64) -> bool {
    *persons == 0
}

/// Exact member transfers witnessed by the committed period receipt.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedProductionStaffingMember {
    pub period: u64,
    pub opening_employed: u64,
    pub opening_reserve: u64,
    /// Residents removed from the employed and reserve stocks before staffing.
    pub employed_removed: u64,
    pub reserve_removed: u64,
    /// Residents who came of age (ADR476) or came home from jail (ADR493) and look for work here. Left out of the
    /// record when nobody did.
    #[serde(default, skip_serializing_if = "moved_nobody")]
    pub reserve_returned: u64,
    pub hires: u64,
    pub separations: u64,
    /// Persons who came to work here from another pool of their place, after the staffing decision. Left out
    /// of the record when nobody moved.
    #[serde(default, skip_serializing_if = "moved_nobody")]
    pub arrived: u64,
    /// Persons who left the people looking for work here for another pool of their place.
    #[serde(default, skip_serializing_if = "moved_nobody")]
    pub left: u64,
}

/// Completed staffing decision. Closing E/R stocks belong to the enclosing account.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedProductionStaffing {
    pub period: u64,
    pub opening_employed: u64,
    pub opening_reserve: u64,
    /// Residents removed from the employed and reserve stocks before staffing.
    pub employed_removed: u64,
    pub reserve_removed: u64,
    /// Residents who came of age (ADR476) or came home from jail (ADR493) and look for work here. Left out of the
    /// record when nobody did.
    #[serde(default, skip_serializing_if = "moved_nobody")]
    pub reserve_returned: u64,
    pub previous_unretained_hours: u64,
    pub current_unretained_hours: u64,
    pub retained_hours: u64,
    pub target_employed: u64,
    pub hires: u64,
    pub separations: u64,
    /// Persons who came to work here from another pool of their place, after the staffing decision. Left out
    /// of the record when nobody moved.
    #[serde(default, skip_serializing_if = "moved_nobody")]
    pub arrived: u64,
    /// Persons who left the people looking for work here for another pool of their place.
    #[serde(default, skip_serializing_if = "moved_nobody")]
    pub left: u64,
}

/// A real supplier relation with its declared physical route and order account.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionRoute {
    /// Stable buyer/supplier/good/unit relationship identity.
    pub id: SharedText,
    pub physical_route_id: SharedText,
    pub supplier_site_id: SharedText,
    pub buyer_site_id: SharedText,
    pub good_id: SharedText,
    pub unit_id: SharedText,
    pub good: SharedText,
    pub unit: SharedText,
    pub grams_per_unit: u64,
    pub ordered: u64,
    pub shipped: u64,
    pub delivered: u64,
    pub lost: u64,
    pub realized: u64,
    pub backlog: u64,
}

/// One exact shared physical route, separate from supplier relationships.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PhysicalRouteDefinition {
    pub id: SharedText,
    pub travel_periods: u64,
    /// Stage indices order time; capacity memberships are unique multisets.
    pub stages: Vec<ProductionRouteStage>,
    pub transport_kind: ProductionRouteTransport,
    /// Repeated edges and their sequence remain meaningful.
    pub physical_edge_ids: Vec<SharedText>,
    pub distance_mm: Option<u64>,
}

/// One packet on screen corresponds to one actual in-transit freight lot.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionFreight {
    pub id: String,
    pub route_id: SharedText,
    pub source_site_id: SharedText,
    pub destination_site_id: SharedText,
    pub good_id: SharedText,
    pub unit_id: SharedText,
    pub good: SharedText,
    pub unit: SharedText,
    pub quantity: u64,
    pub dispatch_period: u64,
    pub arrival_period: u64,
    pub current_stage_index: u16,
    pub grams_per_unit: u64,
    pub mass_grams: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionEvent {
    pub id: String,
    pub period: u64,
    pub subject_site_ids: Vec<SharedText>,
    pub kind: SharedText,
    pub description: String,
    pub receipt_digest: SharedText,
    /// Typed receipt metadata, never inferred from the event's description.
    pub delivery_evidence: Option<ProductionDeliveryEvidence>,
}

/// Three distinct receipt stages for delivered material, never payment evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductionDeliveryStage {
    Arrival,
    Delivery,
    QuantityRealization,
}

/// Exact order, route and material identities for one original receipt row.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionDeliveryEvidence {
    /// Stable trade relationship, distinct from the native physical route below.
    pub supplier_relation_id: SharedText,
    pub stage: ProductionDeliveryStage,
    pub order_id: SharedText,
    pub route_id: SharedText,
    pub good_id: SharedText,
    pub unit_id: SharedText,
    pub quantity: u64,
}

/// One timed stage with nonduplicated capacity memberships.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionRouteStage {
    pub stage_index: u16,
    pub capacity_ids: Vec<SharedText>,
    pub travel_periods: u64,
}

/// Unreserved grams, shared across participating routes or merchant outbound work.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionFreightCapacityAccount {
    pub corridor_id: SharedText,
    pub corridor_label: SharedText,
    pub kind: ProductionCapacityKind,
    pub merchant_site_ids: Vec<SharedText>,
    /// Physical route identities; several supplier relationships can share one.
    pub route_ids: Vec<SharedText>,
    pub next_opening_period: u64,
    pub next_opening_available_grams: u64,
    /// Absent at foundation. Completed zero reservations remain explicit.
    pub completed: Option<CompletedProductionFreightCapacity>,
}

/// Reservations made by the latest completed dispatch family, not arrivals.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedProductionFreightCapacity {
    pub period: u64,
    /// Each reservation departure period occurs once within its mass principal.
    pub reservations: Vec<ProductionFreightReservation>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionFreightReservation {
    /// A later route leg reserves future capacity during the completed tick.
    pub reservation_period: u64,
    pub opening_available_grams: u64,
    pub newly_reserved_grams: u64,
    pub remaining_available_grams: u64,
    pub orders: Vec<SharedText>,
    pub support_orders: Vec<ProductionAidCapacityOrder>,
}

/// One exact complete tuple; references remain on every reservation occurrence.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionFreightOrderDefinition {
    pub id: SharedText,
    pub order: ProductionFreightCapacityOrder,
}

/// Whether no unit was taken off an order after it moved: such a count is left out, so an order the period
/// did not shrink keeps the bytes and the identity it had before the count was recorded.
#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls `skip_serializing_if` with a reference"
)]
const fn withdrew_nothing(units: &u64) -> bool {
    *units == 0
}

/// One order's opening request and actual committed dispatch for a reservation.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionFreightCapacityOrder {
    pub supplier_relation_id: Option<SharedText>,
    pub order_id: SharedText,
    pub route_id: Option<SharedText>,
    pub kind: ProductionOutboundKind,
    pub supplier_site_id: SharedText,
    pub good_id: SharedText,
    pub unit_id: SharedText,
    pub requested: u64,
    pub dispatched: u64,
    /// Units the period's rules took off the order after it moved: a restocking order's unsent units cancelled
    /// (the writer's `recurring::firms::cancel_unsent`) or an equipment order's unsent units withdrawn
    /// (`equipment::makers::withdraw_unsent`). Left out when zero.
    #[serde(default, skip_serializing_if = "withdrew_nothing")]
    pub withdrawn: u64,
    /// Ordered minus shipped at the close, distinct from the route's undelivered backlog.
    pub remaining_unshipped: u64,
    pub grams_per_unit: u64,
    pub requested_grams: u128,
    pub reserved_grams: u64,
}

/// Shared resource accounting distinguishes transport from merchant handling.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductionCapacityKind {
    Transport,
    MerchantHandling,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductionOutboundKind {
    Delivery,
    LocalFinalDemand,
}

/// Coefficients and last completed handling work for one merchant owner.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionMerchantHandlingAccount {
    pub site_id: String,
    pub capacity_id: String,
    pub labor_unit_id: String,
    pub coefficients: Vec<ProductionHandlingCoefficient>,
    pub completed: Option<CompletedProductionMerchantHandling>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionHandlingCoefficient {
    /// Listed suppliers, including unused backup routes and temporarily closed corridors.
    pub supplier_site_ids: Vec<String>,
    pub good_id: String,
    pub unit_id: String,
    pub grams_per_unit: u64,
    pub hours_per_unit: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedProductionMerchantHandling {
    pub period: u64,
    pub needed_hours: u64,
    pub used_hours: u64,
    pub handled_grams: u64,
    pub orders: Vec<ProductionMerchantHandlingOrder>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionMerchantHandlingOrder {
    pub order_id: String,
    pub kind: ProductionOutboundKind,
    pub good_id: String,
    pub unit_id: String,
    pub requested: u64,
    pub feasible_quantity: u64,
    pub handled_quantity: u64,
    pub needed_hours: u64,
    pub used_hours: u64,
    pub remaining_unshipped: u64,
}

/// One county and native-good account; delivery to end buyers is not consumption.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionFinalDemandAccount {
    pub demand_principal_id: String,
    pub location: EconomicLocation,
    pub good_id: String,
    pub unit_id: String,
    pub good: String,
    pub unit: String,
    pub ordered: u64,
    pub fulfilled: u64,
    pub outstanding: u64,
    pub expired: u64,
    pub retail_stock_on_hand: u64,
    pub retailer_site_ids: Vec<String>,
    /// Number of all admitted principals in the authenticated receipt prefix.
    pub total_order_count: u64,
    /// Current register rows plus completed-period witnesses, not a lifetime list.
    /// Aggregate quantities above cover the complete authenticated history.
    pub orders: Vec<ProductionFinalDemandOrder>,
    pub completed: Option<CompletedProductionFinalDemand>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionFinalDemandOrder {
    pub order_id: String,
    pub retailer_site_id: String,
    pub ordered: u64,
    pub fulfilled: u64,
    pub outstanding: u64,
    pub expired: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedProductionFinalDemand {
    pub period: u64,
    pub opening_fulfilled: u64,
    pub newly_fulfilled: u64,
    pub closing_fulfilled: u64,
}

/// Local internal transfers have no timed stage or physical journey.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProductionRouteTransport {
    Local,
    Staged,
}

/// Captured road geometry, disclosed once and never fetched by the observer.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionPhysicalEdge {
    pub id: String,
    pub shape_e7: Vec<[i64; 2]>,
    pub distance_mm: u64,
}

/// Exact captured source identity of the qualified physical network.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionRoadSource {
    pub pbf_sha256: String,
    pub pbf_bytes: u64,
    pub pbf_url: String,
    pub replication_timestamp: String,
    pub footprint_sha256: String,
    pub buffer_degrees_e7: u64,
    pub extraction_version: String,
    pub distance_version: String,
    pub routing_profile_version: String,
    pub graph_sha256: String,
}

/// One Designed provider/process binding and its current committed service account.
/// Service enables at most the named batches in the named next period. It is not
/// commodity stock, a productive process, or a promise of subsequent output.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionMaintenanceAccount {
    pub provider_site_id: String,
    pub consumer_site_id: String,
    pub consumer_process_id: String,
    pub spare_good_id: String,
    pub spare_unit_id: String,
    pub spare_good: String,
    pub spare_unit: String,
    pub labor_unit_id: String,
    pub labor_unit: String,
    pub output_good_id: String,
    pub output_unit_id: String,
    pub output_good: String,
    pub output_unit: String,
    pub output_per_batch: u64,
    pub spare_units_per_job: u64,
    pub labor_units_per_job: u64,
    pub enabled_batches_per_job: u64,
    pub maximum_jobs_per_period: u64,
    pub next_service_period: u64,
    pub next_service_batches: u64,
    /// Missing only at foundation; Some with zero jobs is a completed reading.
    pub completed: Option<CompletedProductionMaintenance>,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedProductionMaintenance {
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
}

/// A household gift reserves route mass without implying a commercial site sale.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionAidCapacityOrder {
    pub commitment_id: String,
    pub mandate_id: String,
    pub donor_principal_id: String,
    pub recipient_principal_id: String,
    pub route_id: String,
    pub good_id: String,
    pub unit_id: String,
    pub dispatched: u64,
    pub grams_per_unit: u64,
    pub reserved_grams: u64,
}
