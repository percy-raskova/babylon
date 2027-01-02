//! Shared immutable initialization inputs for the captured economic campaign.
//!
//! Source observations, Designed policy and regenerated opening assignments are
//! distinct. These input rows never own a second mutable material world.

mod capture;
mod class_graph;
mod codec;
mod compile;
mod control;
mod error;
mod foundation;
mod graph;
mod michigan;
mod mod_figures;
mod model;
mod mods;
#[cfg(test)]
mod mods_tests;
mod national;
mod places;
mod preset;
mod prisons;
mod rule_pack;
#[cfg(test)]
pub(crate) mod rule_pack_tests;

pub use preset::{
    national_catalog_input, national_catalog_input_for, national_class_game_catalog_input,
    national_game_catalog_input, national_mechanized_game_catalog_input,
    NATIONAL_GAME_FINAL_PERIOD,
};
mod session;
mod sources;
mod view;

pub use mod_figures::{ModFigures, MOD_FIGURES_EXTENSION};
pub use model::{
    CatalogAccounting, CatalogCapacity, CatalogGeography, CatalogLogistics, CatalogMaintenance,
    CatalogOpeningOrders, CatalogPolicies, CommodityAmount, CommodityLabel, EconomicCatalogInput,
    EconomicHouseholdSeed, EconomicOpening, EconomicSiteSeed, EconomicSiteSource,
    HandlingRequirement, HouseholdNeedCoefficient, HouseholdTemplate, HouseholdTemplateId,
    LaborRequirement, MerchantSeed, OpeningCommodityStock, ProcessInstallation, RecipeTemplate,
    RecipeTemplateId, ResidentStaffingMemberSeed, ResidentStaffingPoolSeed,
};
pub use mods::{
    ModFolderError, ModRuleFile, ModRules, MAX_MOD_FILES, MAX_MOD_FILE_BYTES, MOD_FILE_EXTENSION,
};
pub use rule_pack::{RulePackReason, RulePackRefusal};
pub use sources::{SourceArtifact, SourceArtifactKind};

pub use view::{EconomicProjectionView, EconomicSourceView};

pub use error::EconomicCatalogError;

pub use compile::CompiledEconomicOpening;
pub use michigan::import_michigan_opening;

pub use capture::{CapturedEconomicCatalog, NationalOpponent};
