//! Captured productive instruments, finite installation work and purchase intent.
use crate::InstalledProcessCapacity;
use crate::{
    GoodId, IndustryFrontier, MachineSize, ProcessGround, ProcessId, ProcessTechnique, SiteId,
    SiteTurns, UnitId, YearOfPlans,
};
use babylon_kernel::currency::Currency;
use std::fmt::{Debug, Formatter, Result as FmtResult};

crate::model::identity_type!(EquipmentDefinitionId);
crate::model::identity_type!(EquipmentCohortId);
crate::model::identity_type!(InstallationId);

/// A deliberately fixed control or the actual equipment owner, never both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RollingProcessSupply {
    CapturedNameplate(Vec<InstalledProcessCapacity>),
    Equipment(Box<ProductiveEquipment>),
}

/// All numeric coefficients are captured Designed content, not engine defaults.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentDefinition {
    pub id: EquipmentDefinitionId,
    pub equipment_good_id: GoodId,
    pub equipment_unit_id: UnitId,
    pub batches_per_unit_per_period: u64,
    pub service_batches_per_unit: u64,
    pub installation_labor_unit_id: UnitId,
    pub installation_hours_per_unit: u64,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentBinding {
    pub process_id: ProcessId,
    pub site_id: SiteId,
    pub definition_id: EquipmentDefinitionId,
}
/// Initial installation uses explicit storable complementary materials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallationInput {
    pub definition_id: EquipmentDefinitionId,
    pub good_id: GoodId,
    pub unit_id: UnitId,
    pub quantity_per_equipment_unit: u64,
}
/// A homogeneous cohort with finite remaining productive use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstalledEquipmentCohort {
    pub id: EquipmentCohortId,
    pub process_id: ProcessId,
    pub units: u64,
    pub remaining_service_batches: u64,
    pub usable_from_period: u64,
}
/// Equipment/materials have entered WIP; only actual work reduces remaining hours.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingInstallation {
    pub id: InstallationId,
    pub process_id: ProcessId,
    pub units: u64,
    pub started_period: u64,
    pub remaining_hours: u64,
}
/// Explicit desired installed position, independent of purchase admission ceilings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallationTarget {
    FixedUnits(u64),
    ProductionPlan { replacement_units: u64 },
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallationPolicy {
    pub process_id: ProcessId,
    pub target: InstallationTarget,
    pub maximum_started_units_per_period: u64,
    pub maximum_hours_per_period: u64,
}
/// Intent does not establish admitted orders, installed equipment, or output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvestmentPolicy {
    pub process_id: ProcessId,
    pub supplier_site_id: SiteId,
    pub replacement_target_units: u64,
    /// Upper target for new purchase decisions, not an installation ban on owned stock.
    pub maximum_installed_units: u64,
    pub maximum_purchase_per_period: u64,
    pub expansion_earnings_fraction_bps: u16,
    pub cash_floor: Currency,
    /// Whether the supplier alone is asked while a way to it is open, and the site's other makers only while a rule
    /// holds that way shut (ADR466 R4). Read where any maker with stock may fill an order.
    pub others_only_while_shut: bool,
}
/// Authored equipment definitions and policies; installed position is current state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProductiveEquipment {
    pub definitions: Vec<EquipmentDefinition>,
    pub bindings: Vec<EquipmentBinding>,
    pub installation_inputs: Vec<InstallationInput>,
    pub installation_policies: Vec<InstallationPolicy>,
    pub investment_policies: Vec<InvestmentPolicy>,
    /// The processes whose machines are big things, in process order, each with the turns a site takes for more of them
    /// than it ever had room for (D261230-a-new-site-takes-time), 0 for none. One more machine is reckoned over a year
    /// for each of them (D261230-a-machine-is-reckoned-over-a-year). A process not named builds no site.
    pub site_turns: Vec<SiteTurns>,
}

/// Installed cohorts and work in progress; only these quantities change.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct EquipmentPosition {
    pub cohorts: Vec<InstalledEquipmentCohort>,
    pub pending: Vec<PendingInstallation>,
    /// The step of each process off its catalog technique (PER-388), in process order: only a step above 0 or a
    /// step pending. Empty without mechanization.
    pub techniques: Vec<ProcessTechnique>,
    /// How far each industry has opened its mechanization range (PER-388), in definition order: only an industry
    /// with a step open or machines built toward one. Empty without mechanization.
    pub frontiers: Vec<IndustryFrontier>,
    /// The hours factor of each process whose ground is not as it opened (ADR440), in process order. Empty without
    /// a rule on the land.
    pub grounds: Vec<ProcessGround>,
    /// The size each business means to have of a process (ADR463), in process order. Empty without growth out of
    /// surplus, and before its first close.
    pub sizes: Vec<MachineSize>,
    /// The room of each process that has begun a site (D261230-a-new-site-takes-time), in process order: the machines it has room for once its
    /// sites are finished. A process without a row has room for the machines it opened with.
    pub rooms: Vec<MachineSize>,
    /// The last year's plans of each process a machine is reckoned over a year for, in process order
    /// (D261230-a-machine-is-reckoned-over-a-year). Empty without growth out of surplus, and before its first close.
    pub years: Vec<YearOfPlans>,
}

/// The techniques and frontiers are shown only where there are any, so a position without mechanization reads as
/// before.
impl Debug for EquipmentPosition {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let mut out = f.debug_struct("EquipmentPosition");
        out.field("cohorts", &self.cohorts)
            .field("pending", &self.pending);
        if !self.techniques.is_empty() {
            out.field("techniques", &self.techniques);
        }
        if !self.frontiers.is_empty() {
            out.field("frontiers", &self.frontiers);
        }
        if !self.grounds.is_empty() {
            out.field("grounds", &self.grounds);
        }
        if !self.sizes.is_empty() {
            out.field("sizes", &self.sizes);
        }
        if !self.rooms.is_empty() {
            out.field("rooms", &self.rooms);
        }
        if !self.years.is_empty() {
            out.field("years", &self.years);
        }
        out.finish()
    }
}

/// One explicit carrying row per physical asset, including an explicit zero cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum EquipmentAssetId {
    Installation(InstallationId),
    Installed(EquipmentCohortId),
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EquipmentCarryingValue {
    pub asset: EquipmentAssetId,
    pub owner: SiteId,
    pub amount: Currency,
}
