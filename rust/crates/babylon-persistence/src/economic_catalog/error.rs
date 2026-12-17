//! Refusals at the captured source and deterministic initialization boundary.
use super::rule_pack::RulePackRefusal;
use super::SourceArtifactKind;
use crate::national_economy::county_review::CountyReviewCaptureError;
use crate::national_economy::NationalOpeningError;
use babylon_bsl::scenario::ScenarioError;
use babylon_material_circuit::MaterialCircuitError;
use babylon_tick::material_staffing::MaterialStaffingError;
use babylon_tick::material_state::MaterialStateError;
use babylon_tick::replay_session::ReplayTickError;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EconomicCatalogError {
    Bound,
    Identity,
    Source(SourceArtifactKind),
    DuplicateSource(SourceArtifactKind),
    UnexpectedSource(SourceArtifactKind),
    Opening(&'static str),
    CompilerVersion,
    Digest,
    WireDomain,
    WireVersion,
    WireTruncated,
    WireTag,
    WireNoncanonical,
    WireTrailing,
    Graph,
    Scenario(Box<ScenarioError>),
    Replay(Box<ReplayTickError>),
    Geography(Box<MaterialStateError>),
    NationalOpening(NationalOpeningError),
    Foundation,
    Arithmetic,
    /// A policy of twelve trades carries a company-scale experiment, which only the ten-trade
    /// world compiles.
    ExperimentOnTwelveTrades,
    Circuit(MaterialCircuitError),
    Staffing(MaterialStaffingError),
    /// The county review could not be captured from the opening.
    CountyReview(CountyReviewCaptureError),
    /// The rule pack lacks a shipped rule or adds one the BSL checker or governance refuses.
    RulePack(RulePackRefusal),
}
impl std::fmt::Display for EconomicCatalogError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::RulePack(refusal) => write!(f, "economic catalog refused: {refusal}"),
            _ => write!(f, "economic catalog refused: {self:?}"),
        }
    }
}
impl std::error::Error for EconomicCatalogError {}
impl From<MaterialCircuitError> for EconomicCatalogError {
    fn from(error: MaterialCircuitError) -> Self {
        Self::Circuit(error)
    }
}

impl From<ScenarioError> for EconomicCatalogError {
    fn from(error: ScenarioError) -> Self {
        Self::Scenario(Box::new(error))
    }
}
impl From<ReplayTickError> for EconomicCatalogError {
    fn from(error: ReplayTickError) -> Self {
        Self::Replay(Box::new(error))
    }
}

impl From<MaterialStateError> for EconomicCatalogError {
    fn from(error: MaterialStateError) -> Self {
        Self::Geography(Box::new(error))
    }
}
