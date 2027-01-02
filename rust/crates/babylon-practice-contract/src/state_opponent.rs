//! Captured, private City PD decisions and resolution evidence.
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FormatResult, Write};

use babylon_kernel::geography::CountyGeoid;

use crate::state_opponent_codec;
use serde::{Deserialize, Serialize};

/// Current wire schema.
pub const CITY_PD_SCHEMA_VERSION: u32 = 2;
/// Wire schema of the detention intent, the act ADR344 R1 added to City PD.
///
/// The captured config and the visit intent keep [`CITY_PD_SCHEMA_VERSION`],
/// so a campaign with no detention keeps the bytes it had before the act.
pub const CITY_PD_DETENTION_SCHEMA_VERSION: u32 = 3;
/// Maximum retained case or acquired-fact count.
pub const CITY_PD_MAX_ROWS: usize = 4096;
/// Largest exactly rankable Capacity price.
pub const CITY_PD_MAX_COST: i128 = 1_i128 << 53;

/// A malformed or noncanonical City PD contract.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CityPdError {
    UnsupportedSchema,
    InvalidId,
    InvalidCounty,
    InvalidPrice,
    InvalidPayroll,
    Arithmetic,
    InvalidProvenance,
    InvalidTiming,
    InvalidReceipt,
    InvalidIdentity,
    SizeLimit,
    Codec,
    NonCanonical,
    WrongOwner,
    CountyMismatch,
    UnknownSubject,
    DuplicateCase,
    NegativeBalance,
    Capacity,
}
impl Display for CityPdError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "City PD contract: {self:?}")
    }
}
impl std::error::Error for CityPdError {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdConfig {
    pub schema_version: u32,
    pub campaign_id: [u8; 16],
    pub actor_id: u64,
    pub authority_id: [u8; 16],
    pub county: [u8; 5],
    pub public_account_id: [u8; 32],
    pub agency_account_id: [u8; 32],
    pub investigator_household_account_id: [u8; 32],
    pub investigator_entitlement_id: [u8; 32],
    pub labor_unit_id: [u8; 32],
    pub visit_hours: u64,
    #[serde(with = "super::state_opponent_decimal")]
    pub hourly_wage_micros: i128,
    #[serde(with = "super::state_opponent_decimal")]
    pub visit_cost_micros: i128,
    #[serde(with = "super::state_opponent_decimal")]
    pub appropriation_micros: i128,
    pub appropriation_priority: u32,
    /// The public workplace that employs the force; its payroll is named, not moved.
    pub payroll_site_account_id: [u8; 32],
    pub payroll_positions: u64,
    pub payroll_hours_per_position: u64,
    /// The hours that workplace pays its whole crew in the game's first period: the force is paid for the part of
    /// them it still pays (ADR362 R7). None where they were not counted, and then its crew of the period stands in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payroll_site_hours: Option<u64>,
    #[serde(with = "super::state_opponent_decimal")]
    pub payroll_micros: i128,
    /// Visits allowed in one period; the appropriation pays for exactly these.
    pub visits_per_period: u64,
    pub content_digest: [u8; 32],
    pub policy_source_digest: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CityPdCaseSource {
    CapturedPublicRecord,
    ObservedOrganizerReceipt,
    /// A call of a stoppage standing at a workplace City PD's file links to the organization
    /// (ADR344 R3, watch-the-workplace). No venue record and no visit stands behind it.
    ObservedStoppage,
}
/// Where a case stands in City PD's watch on its venue.
///
/// A case is open until a completed visit on it documents at least one public record City PD
/// held no case on ([`CityPdReceipt::closes_its_case`]). That visit closes it, and each record it
/// documented opens a case of its own, so the watch passes from case to case. A visit that
/// documents nothing new, or that City PD cannot pay for or staff, leaves the case open. Each
/// period City PD visits the open case it has visited least recently: the cases never visited
/// first, the one acquired earliest first, then the one whose last completed visit is oldest;
/// among equals, the lowest case identity. A case no visit can close therefore waits its turn
/// behind the others and never holds City PD for good, and a case never visited waits only
/// behind cases acquired before it, however many arrive after it.
/// The visit's price and hours are those of the one visit a period that the appropriation pays
/// (ADR304 R1), so returning never spends more.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CityPdCaseStatus {
    Open,
    Closed,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdCase {
    pub case_id: [u8; 32],
    pub actor_id: u64,
    pub subject_id: u64,
    pub county: [u8; 5],
    pub public_venue_id: [u8; 32],
    pub source_id: [u8; 32],
    pub source_kind: CityPdCaseSource,
    pub source_receipt_id: Option<[u8; 32]>,
    pub case_source_witness_id: Option<[u8; 32]>,
    pub observed_period: u64,
    pub acquired_period: u64,
    pub status: CityPdCaseStatus,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdIntent {
    pub intent_id: [u8; 32],
    pub schema_version: u32,
    pub campaign_id: [u8; 16],
    pub actor_id: u64,
    pub authority_id: [u8; 16],
    pub config_digest: [u8; 32],
    pub decision_basis_digest: [u8; 32],
    pub case_id: [u8; 32],
    pub subject_id: u64,
    pub source_period: u64,
    pub resolve_period: u64,
    #[serde(with = "super::state_opponent_decimal")]
    pub cost_micros: i128,
}
/// City PD's intent to detain one documented member in the next period
/// (ADR344 R1). The length is not part of it: it is drawn when it resolves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdDetentionIntent {
    pub intent_id: [u8; 32],
    pub schema_version: u32,
    pub campaign_id: [u8; 16],
    pub actor_id: u64,
    pub authority_id: [u8; 16],
    pub config_digest: [u8; 32],
    /// The identity the organization's roster gives the member to detain.
    pub target_member_id: [u8; 32],
    /// The organization City PD's file places the member in.
    pub organization_id: u64,
    /// The digest of the ranking, what the force had and the price.
    pub ranking_digest: [u8; 32],
    pub source_period: u64,
    pub resolve_period: u64,
    /// The price in the force's paid hours.
    pub price_hours: u64,
    /// The price in the force's payroll money.
    #[serde(with = "super::state_opponent_decimal")]
    pub price_micros: i128,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum CityPdDecision {
    NoCases,
    NoFunds {
        #[serde(with = "super::state_opponent_decimal")]
        available_micros: i128,
        #[serde(with = "super::state_opponent_decimal")]
        required_micros: i128,
    },
    Selected(CityPdIntent),
    /// Detain the best-documented member (schema v3, ADR344 R1).
    Detain(CityPdDetentionIntent),
    /// The roll on recorded odds came up `wait` (Amendment AN; PER-398): no visit this period.
    Waited,
}

/// The act id of a visit to the workplace `subject_id` in a recorded menu: `visit_` and the
/// subject in hexadecimal. The model weighs where to watch, not a case row: a case closes when a
/// visit documents it while the workplace stays to be watched, so the act outlives its cases. The
/// roll visits the workplace's case the rotation would take. The host's sheet and the tick's roll
/// name acts the same way.
#[must_use]
pub fn city_pd_visit_act(subject_id: u64) -> String {
    let mut id = String::from("visit_");
    let _ = write!(id, "{subject_id:016x}");
    id
}

/// The act every recorded menu carries.
pub const CITY_PD_WAIT_ACT: &str = "wait";

/// One act's exact mass, in Amendment AJ nanounits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdActMass {
    pub act: String,
    pub mass_nanounits: u64,
}

/// A decision model's odds for City PD, recorded between periods (Amendment AN, A6): what the
/// model answered after the close of `source_period`, read by the period after it. The engine
/// reads the record and never asks a model.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdRecordedOdds {
    pub actor_id: u64,
    pub source_period: u64,
    /// sha256 of the stored record (sheet digest, question digest, pin and masses).
    pub record_sha256: [u8; 32],
    /// Menu order.
    pub acts: Vec<CityPdActMass>,
}

/// The roll a recorded-odds decision took: the masses it rolled on (the recorded ones still
/// open), the one keyed draw, and the act it picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdRoll {
    pub source_period: u64,
    pub record_sha256: [u8; 32],
    pub acts: Vec<CityPdActMass>,
    pub draw: u64,
    pub selected: String,
}

/// Check a recorded-odds input: a menu of two or more unique, well-formed acts with `wait`, and
/// some mass.
///
/// # Errors
/// [`CityPdError::InvalidReceipt`] for a malformed record.
pub fn validate_city_pd_recorded_odds(odds: &CityPdRecordedOdds) -> Result<(), CityPdError> {
    validate_acts(&odds.acts)?;
    if odds.actor_id == 0 || odds.record_sha256 == [0; 32] {
        return Err(CityPdError::InvalidReceipt);
    }
    Ok(())
}

fn validate_acts(acts: &[CityPdActMass]) -> Result<(), CityPdError> {
    let mut seen = BTreeSet::new();
    let mut total: u64 = 0;
    for act in acts {
        let well_formed = !act.act.is_empty()
            && act
                .act
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
        if !well_formed || !seen.insert(act.act.as_str()) {
            return Err(CityPdError::InvalidReceipt);
        }
        total = total
            .checked_add(act.mass_nanounits)
            .ok_or(CityPdError::Arithmetic)?;
    }
    if acts.is_empty() || total == 0 {
        return Err(CityPdError::InvalidReceipt);
    }
    Ok(())
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdDecisionReceipt {
    pub decision_id: [u8; 32],
    pub campaign_id: [u8; 16],
    pub actor_id: u64,
    pub period: u64,
    pub decision_basis_digest: [u8; 32],
    pub decision: CityPdDecision,
    /// The roll, when the decision was taken on recorded odds; absent for the rotation, so a
    /// rotation receipt keeps its bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roll: Option<CityPdRoll>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CityPdOutcome {
    Completed,
    InsufficientFunds,
    InsufficientTime,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityPdReceipt {
    pub receipt_id: [u8; 32],
    pub campaign_id: [u8; 16],
    pub actor_id: u64,
    pub case_id: [u8; 32],
    pub intent_id: [u8; 32],
    pub resolve_period: u64,
    pub outcome: CityPdOutcome,
    pub attendance_hours: u64,
    #[serde(with = "super::state_opponent_decimal")]
    pub wage_micros: i128,
    pub shift_receipt_id: Option<[u8; 32]>,
    pub payment_receipt_id: Option<[u8; 32]>,
    pub acquired_public_fact_ids: Vec<[u8; 32]>,
    pub case_source_evidence_id: Option<[u8; 32]>,
    pub player_witness_evidence_id: Option<[u8; 32]>,
}

impl CityPdReceipt {
    /// Whether this visit closes the case it was made on: it was completed and documented at
    /// least one public record City PD held no case on. A visit that documented nothing new
    /// leaves its case open (see [`CityPdCaseStatus`]).
    #[must_use]
    pub fn closes_its_case(&self) -> bool {
        self.outcome == CityPdOutcome::Completed && !self.acquired_public_fact_ids.is_empty()
    }
}

/// Check captured arithmetic, identity, and county syntax.
///
/// # Errors
/// Returns the specific contract error for an invalid field, identity, or bound.
pub fn validate_city_pd_config(c: &CityPdConfig) -> Result<(), CityPdError> {
    if c.schema_version != CITY_PD_SCHEMA_VERSION {
        return Err(CityPdError::UnsupportedSchema);
    }
    if c.campaign_id == [0; 16]
        || c.actor_id == 0
        || c.authority_id == [0; 16]
        || [
            c.public_account_id,
            c.agency_account_id,
            c.payroll_site_account_id,
            c.investigator_household_account_id,
            c.investigator_entitlement_id,
            c.labor_unit_id,
            c.content_digest,
            c.policy_source_digest,
        ]
        .contains(&[0; 32])
    {
        return Err(CityPdError::InvalidId);
    }
    county(c.county)?;
    if c.visit_hours == 0
        || c.hourly_wage_micros <= 0
        || c.visit_cost_micros <= 0
        || c.appropriation_micros <= 0
        || c.visit_cost_micros > CITY_PD_MAX_COST
    {
        return Err(CityPdError::InvalidPrice);
    }
    if i128::from(c.visit_hours)
        .checked_mul(c.hourly_wage_micros)
        .ok_or(CityPdError::Arithmetic)?
        != c.visit_cost_micros
    {
        return Err(CityPdError::InvalidPrice);
    }
    if c.visits_per_period == 0
        || i128::from(c.visits_per_period)
            .checked_mul(c.visit_cost_micros)
            .ok_or(CityPdError::Arithmetic)?
            != c.appropriation_micros
    {
        return Err(CityPdError::InvalidPrice);
    }
    if c.payroll_positions == 0
        || c.payroll_hours_per_position == 0
        || i128::from(c.payroll_positions)
            .checked_mul(i128::from(c.payroll_hours_per_position))
            .and_then(|hours| hours.checked_mul(c.hourly_wage_micros))
            .ok_or(CityPdError::Arithmetic)?
            != c.payroll_micros
    {
        return Err(CityPdError::InvalidPayroll);
    }
    Ok(())
}
fn county(value: [u8; 5]) -> Result<(), CityPdError> {
    CountyGeoid::try_from(value)
        .map(|_| ())
        .map_err(|_| CityPdError::InvalidCounty)
}
fn optional_id(id: Option<[u8; 32]>) -> bool {
    id.is_none_or(|v| v != [0; 32])
}
/// Validate a case's identity and intrinsic source shape; caller checks the decision period.
///
/// # Errors
/// Returns the specific contract error for an invalid field, identity, or bound.
pub fn validate_city_pd_case(c: &CityPdCase) -> Result<(), CityPdError> {
    if c.actor_id == 0
        || c.subject_id == 0
        || c.case_id == [0; 32]
        || c.public_venue_id == [0; 32]
        || c.source_id == [0; 32]
        || !optional_id(c.source_receipt_id)
        || !optional_id(c.case_source_witness_id)
    {
        return Err(CityPdError::InvalidId);
    }
    county(c.county)?;
    match c.source_kind {
        CityPdCaseSource::CapturedPublicRecord | CityPdCaseSource::ObservedStoppage
            if c.source_receipt_id.is_none() && c.case_source_witness_id.is_none() => {}
        CityPdCaseSource::ObservedOrganizerReceipt
            if c.source_receipt_id.is_some() && c.case_source_witness_id.is_some() => {}
        _ => return Err(CityPdError::InvalidProvenance),
    }
    if c.observed_period > c.acquired_period {
        return Err(CityPdError::InvalidTiming);
    }
    if state_opponent_codec::city_pd_case_id(c)? != c.case_id {
        return Err(CityPdError::InvalidIdentity);
    }
    Ok(())
}
/// Validate the intent's intrinsic shape and identity.
///
/// # Errors
/// Returns the specific contract error for an invalid field, identity, or bound.
pub fn validate_city_pd_intent(i: &CityPdIntent) -> Result<(), CityPdError> {
    if i.schema_version != CITY_PD_SCHEMA_VERSION {
        return Err(CityPdError::UnsupportedSchema);
    }
    if i.intent_id == [0; 32]
        || i.campaign_id == [0; 16]
        || i.actor_id == 0
        || i.authority_id == [0; 16]
        || i.config_digest == [0; 32]
        || i.decision_basis_digest == [0; 32]
        || i.case_id == [0; 32]
        || i.subject_id == 0
    {
        return Err(CityPdError::InvalidId);
    }
    if i.cost_micros <= 0 || i.cost_micros > CITY_PD_MAX_COST {
        return Err(CityPdError::InvalidPrice);
    }
    if i.source_period
        .checked_add(1)
        .ok_or(CityPdError::Arithmetic)?
        != i.resolve_period
    {
        return Err(CityPdError::InvalidTiming);
    }
    if state_opponent_codec::city_pd_intent_id(i)? != i.intent_id {
        return Err(CityPdError::InvalidIdentity);
    }
    Ok(())
}
/// Validate the detention intent's intrinsic shape and identity.
///
/// # Errors
/// Returns the specific contract error for an invalid field, identity, or bound.
pub fn validate_city_pd_detention_intent(i: &CityPdDetentionIntent) -> Result<(), CityPdError> {
    if i.schema_version != CITY_PD_DETENTION_SCHEMA_VERSION {
        return Err(CityPdError::UnsupportedSchema);
    }
    if i.intent_id == [0; 32]
        || i.campaign_id == [0; 16]
        || i.actor_id == 0
        || i.authority_id == [0; 16]
        || i.config_digest == [0; 32]
        || i.target_member_id == [0; 32]
        || i.organization_id == 0
        || i.ranking_digest == [0; 32]
    {
        return Err(CityPdError::InvalidId);
    }
    if i.price_micros < 0 || i.price_micros > CITY_PD_MAX_COST {
        return Err(CityPdError::InvalidPrice);
    }
    if i.source_period
        .checked_add(1)
        .ok_or(CityPdError::Arithmetic)?
        != i.resolve_period
    {
        return Err(CityPdError::InvalidTiming);
    }
    if state_opponent_codec::city_pd_detention_intent_id(i)? != i.intent_id {
        return Err(CityPdError::InvalidIdentity);
    }
    Ok(())
}
/// Validate the decision and its embedded intent binding.
///
/// # Errors
/// Returns the specific contract error for an invalid field, identity, or bound.
pub fn validate_city_pd_decision(d: &CityPdDecisionReceipt) -> Result<(), CityPdError> {
    if d.decision_id == [0; 32]
        || d.campaign_id == [0; 16]
        || d.actor_id == 0
        || d.decision_basis_digest == [0; 32]
    {
        return Err(CityPdError::InvalidId);
    }
    match &d.decision {
        CityPdDecision::NoCases => (),
        CityPdDecision::NoFunds {
            available_micros,
            required_micros,
        } if *available_micros >= 0
            && *required_micros > 0
            && *required_micros <= CITY_PD_MAX_COST
            && available_micros < required_micros => {}
        CityPdDecision::NoFunds { .. } => return Err(CityPdError::InvalidPrice),
        CityPdDecision::Selected(intent) => {
            validate_city_pd_intent(intent)?;
            if intent.campaign_id != d.campaign_id
                || intent.actor_id != d.actor_id
                || intent.source_period != d.period
                || intent.decision_basis_digest != d.decision_basis_digest
            {
                return Err(CityPdError::InvalidIdentity);
            }
        }
        CityPdDecision::Waited => {
            if d.roll
                .as_ref()
                .is_none_or(|roll| roll.selected != CITY_PD_WAIT_ACT)
            {
                return Err(CityPdError::InvalidReceipt);
            }
        }
        CityPdDecision::Detain(intent) => {
            validate_city_pd_detention_intent(intent)?;
            if intent.campaign_id != d.campaign_id
                || intent.actor_id != d.actor_id
                || intent.source_period != d.period
                || intent.ranking_digest != d.decision_basis_digest
            {
                return Err(CityPdError::InvalidIdentity);
            }
        }
    }
    if let Some(roll) = &d.roll {
        validate_acts(&roll.acts)?;
        let rolled = roll.acts.iter().any(|act| act.act == roll.selected);
        let agrees = match &d.decision {
            CityPdDecision::Waited => roll.selected == CITY_PD_WAIT_ACT,
            CityPdDecision::Selected(intent) => {
                roll.selected == city_pd_visit_act(intent.subject_id)
            }
            _ => false,
        };
        if !rolled || !agrees || roll.record_sha256 == [0; 32] || roll.source_period >= d.period {
            return Err(CityPdError::InvalidReceipt);
        }
    }
    if state_opponent_codec::city_pd_decision_id(d)? != d.decision_id {
        return Err(CityPdError::InvalidIdentity);
    }
    Ok(())
}
/// Validate resolution shape only; no underlying posting or witness is authenticated.
///
/// # Errors
/// Returns the specific contract error for an invalid field, identity, or bound.
pub fn validate_city_pd_receipt(r: &CityPdReceipt) -> Result<(), CityPdError> {
    if r.receipt_id == [0; 32]
        || r.campaign_id == [0; 16]
        || r.actor_id == 0
        || r.case_id == [0; 32]
        || r.intent_id == [0; 32]
        || !optional_id(r.shift_receipt_id)
        || !optional_id(r.payment_receipt_id)
        || !optional_id(r.case_source_evidence_id)
        || !optional_id(r.player_witness_evidence_id)
    {
        return Err(CityPdError::InvalidId);
    }
    if r.acquired_public_fact_ids.len() > CITY_PD_MAX_ROWS {
        return Err(CityPdError::SizeLimit);
    }
    if r.acquired_public_fact_ids.contains(&[0; 32])
        || !r.acquired_public_fact_ids.windows(2).all(|v| v[0] < v[1])
    {
        return Err(CityPdError::InvalidReceipt);
    }
    match r.outcome {
        CityPdOutcome::Completed if r.attendance_hours > 0 && r.wage_micros > 0 => (),
        CityPdOutcome::InsufficientFunds | CityPdOutcome::InsufficientTime
            if r.attendance_hours == 0
                && r.wage_micros == 0
                && r.acquired_public_fact_ids.is_empty()
                && r.player_witness_evidence_id.is_none()
                && r.payment_receipt_id.is_none() => {}
        _ => return Err(CityPdError::InvalidReceipt),
    }
    if state_opponent_codec::city_pd_receipt_id(r)? != r.receipt_id {
        return Err(CityPdError::InvalidIdentity);
    }
    Ok(())
}

/// Canonicalize a draft's facts and derive its identity before publication.
/// This validates wire shape, but does not authenticate the underlying evidence.
///
/// # Errors
/// Returns the specific contract error for an invalid field, identity, or bound.
pub fn finalize_city_pd_receipt(mut receipt: CityPdReceipt) -> Result<CityPdReceipt, CityPdError> {
    if receipt.acquired_public_fact_ids.len() > CITY_PD_MAX_ROWS {
        return Err(CityPdError::SizeLimit);
    }
    receipt.acquired_public_fact_ids.sort_unstable();
    receipt.acquired_public_fact_ids.dedup();
    receipt.receipt_id = state_opponent_codec::city_pd_receipt_id(&receipt)?;
    validate_city_pd_receipt(&receipt)?;
    Ok(receipt)
}
