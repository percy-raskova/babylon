//! Leaf implementation for the parent module; public paths stay on the parent.

use super::{CohortKey, CohortReference};

use super::{mapping, parse};

use crate::national_counties::{NationalCountyReference, NationalCountyReferenceError};

use babylon_kernel::economic_identity::TradeSet;
use babylon_kernel::geography::{CountyGeoid, CountyGeoidError, NationalCountyRoster};

use crate::national_counties;
use babylon_kernel::content_digest;
use flate2::bufread::GzDecoder;
use mapping::FunctionMapping;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::io::Read;
use std::sync::OnceLock;

pub(crate) const ARTIFACT: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../src/babylon/data/reference/economy/national_cohort_reference_2024.csv.gz"
));

/// The twelve-trade table of stage 1, embedded.
pub(crate) const ARTIFACT_V2: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../src/babylon/data/reference/economy/national_cohort_reference_v2_2024.csv.gz"
));

/// The twelve-trade mapping of stage 1, embedded.
pub(crate) const MAPPING_V3: &[u8] = mapping::DOCUMENT_V3;

pub(crate) const MAX_COMPRESSED_BYTES: usize = 2_097_152;

pub(crate) const MAX_CSV_BYTES: usize = 8_388_608;

pub(crate) const GROUP_COUNT: usize = 59_058;

pub(crate) const MEMBER_COUNT: usize = 144_881;

pub(crate) const ADMITTED_COUNT: usize = 57_238;

// Exact deterministic gzip digest recorded by the source builder.
pub(crate) const ARTIFACT_SHA256: [u8; 32] = [
    28, 150, 63, 107, 112, 156, 49, 247, 152, 37, 62, 65, 102, 38, 25, 163, 42, 211, 29, 69, 50, 2,
    41, 49, 57, 44, 242, 251, 215, 142, 180, 151,
];

const ARTIFACT_V2_SHA256: [u8; 32] = [
    170, 143, 173, 173, 231, 238, 188, 87, 18, 152, 103, 226, 78, 2, 145, 193, 13, 156, 131, 243,
    100, 119, 209, 246, 44, 104, 168, 182, 157, 225, 116, 176,
];

/// Version 2's source Parquet basis digest: leaves, parents, states and nation, before grouping.
pub const JOBS_BASIS_V2_SHA256: [u8; 32] = [
    237, 20, 248, 185, 141, 30, 48, 253, 242, 50, 197, 8, 115, 52, 141, 126, 168, 48, 148, 67, 5,
    80, 253, 212, 72, 145, 60, 36, 86, 192, 126, 18,
];

/// What one trade set pins of its table: digest, groups, members and admitted groups.
#[derive(Clone, Copy)]
pub(super) struct TablePins {
    pub(super) trades: TradeSet,
    pub(super) sha256: [u8; 32],
    pub(super) groups: usize,
    pub(super) members: usize,
    pub(super) admitted: usize,
}
pub(super) const fn table_pins(set: TradeSet) -> TablePins {
    match set {
        TradeSet::Ten => TablePins {
            trades: TradeSet::Ten,
            sha256: ARTIFACT_SHA256,
            groups: GROUP_COUNT,
            members: MEMBER_COUNT,
            admitted: ADMITTED_COUNT,
        },
        TradeSet::Twelve => TablePins {
            trades: TradeSet::Twelve,
            sha256: ARTIFACT_V2_SHA256,
            groups: 67_598,
            members: 151_780,
            admitted: 65_743,
        },
    }
}

/// Exact source Parquet basis digest, before lossless compact grouping.
pub const LEAF_BASIS_SHA256: [u8; 32] = [
    223, 123, 105, 55, 84, 10, 14, 106, 250, 179, 52, 222, 20, 108, 130, 41, 250, 196, 134, 88, 41,
    52, 127, 143, 202, 55, 200, 108, 154, 5, 109, 124,
];

pub(crate) static REFERENCE: OnceLock<
    Result<NationalCohortReference, NationalCohortReferenceError>,
> = OnceLock::new();

static REFERENCE_V2: OnceLock<Result<NationalCohortReference, NationalCohortReferenceError>> =
    OnceLock::new();

/// All admitted and context groups, sorted by county, optional function and ownership.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NationalCohortReference {
    set: TradeSet,
    roster: NationalCountyRoster,
    groups: Box<[CohortReference]>,
}

impl NationalCohortReference {
    /// Capture only the qualified source artifact; changed bytes require qualification.
    ///
    /// # Errors
    /// Refuses altered bytes, bounds, malformed records or inconsistent source measures.
    pub fn decode_pinned(bytes: &[u8]) -> Result<Self, NationalCohortReferenceError> {
        let counties = national_counties::national_county_reference()
            .map_err(NationalCohortReferenceError::CountyReference)?;
        Self::decode_captured(bytes, mapping::DOCUMENT, counties)
    }
    /// Admit supplied source and mapping bytes of version 1 (the ten trades) against the supplied
    /// checked county capture. This path never reacquires policy or county evidence from compiled
    /// defaults.
    /// # Errors
    /// Refuses changed dependencies and all ordinary source-contract violations.
    pub fn decode_captured(
        bytes: &[u8],
        mapping_bytes: &[u8],
        counties: &NationalCountyReference,
    ) -> Result<Self, NationalCohortReferenceError> {
        Self::decode_captured_for(bytes, mapping_bytes, counties, TradeSet::Ten)
    }
    /// The table and mapping that `set` names, each checked against its own pins.
    ///
    /// # Errors
    /// Refuses changed dependencies and all ordinary source-contract violations.
    pub fn decode_captured_for(
        bytes: &[u8],
        mapping_bytes: &[u8],
        counties: &NationalCountyReference,
        set: TradeSet,
    ) -> Result<Self, NationalCohortReferenceError> {
        let pins = table_pins(set);
        if bytes.len() > MAX_COMPRESSED_BYTES {
            return Err(NationalCohortReferenceError::Bound);
        }
        if content_digest::sha256_of(bytes) != pins.sha256 {
            return Err(NationalCohortReferenceError::ArtifactDigest);
        }
        let mapping = FunctionMapping::decode_pinned(mapping_bytes, set)?;
        let groups = parse::parse_csv(&decode_gzip(bytes)?, &mapping, counties, pins)?;
        Ok(Self {
            set,
            roster: counties.roster().clone(),
            groups: groups.into_boxed_slice(),
        })
    }
    /// Every captured observation group, including unknown activity and code 99 context.
    #[must_use]
    pub fn groups(&self) -> &[CohortReference] {
        &self.groups
    }
    /// Mapped groups with any positive source-supported establishments, jobs or payroll.
    pub fn admitted_cohorts(&self) -> impl Iterator<Item = &CohortReference> {
        self.groups.iter().filter(|row| row.is_admitted())
    }
    /// Exact group lookup; an absent source cell is not an observed zero.
    #[must_use]
    pub fn group(&self, key: CohortKey) -> Option<&CohortReference> {
        self.groups
            .binary_search_by_key(&key, CohortReference::key)
            .ok()
            .map(|index| &self.groups[index])
    }
    /// All groups for a roster-admitted county. An empty slice is explicit absence.
    ///
    /// # Errors
    /// Refuses a syntactically valid county not present in the pinned domestic roster.
    pub fn groups_in_county(
        &self,
        county: CountyGeoid,
    ) -> Result<&[CohortReference], NationalCohortReferenceError> {
        if !self.roster.contains(county) {
            return Err(NationalCohortReferenceError::UnknownCounty(county));
        }
        let start = self.groups.partition_point(|row| row.key().county < county);
        let end = self
            .groups
            .partition_point(|row| row.key().county <= county);
        Ok(&self.groups[start..end])
    }
    /// SHA-256 of the exact compact gzip bytes captured here.
    #[must_use]
    pub const fn artifact_sha256(&self) -> [u8; 32] {
        table_pins(self.set).sha256
    }
    /// SHA-256 of the Designed function mapping, separate from observed values.
    #[must_use]
    pub const fn function_mapping_sha256(&self) -> [u8; 32] {
        match self.set {
            TradeSet::Ten => mapping::MAPPING_SHA256,
            TradeSet::Twelve => mapping::MAPPING_V3_SHA256,
        }
    }
    /// The trade list this table and its mapping were decoded for.
    #[must_use]
    pub const fn trades(&self) -> TradeSet {
        self.set
    }
}

/// Specific source refusals; no repair, zero fill or partial capture fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NationalCohortReferenceError {
    /// Compressed bytes, decoded bytes, rows or members exceed the bound.
    Bound,
    /// Compact bytes differ from the qualified source artifact.
    ArtifactDigest,
    /// Gzip, UTF-8 or trailing compressed bytes are invalid.
    Compression,
    /// The exact header or canonical line shape differs.
    Header,
    /// Record field count or delimiter use differs from the contract.
    CsvShape,
    /// The pinned Designed mapping digest or membership contract differs.
    FunctionMapping,
    /// A source function key is unknown.
    Function,
    /// An ownership code is unknown or an aggregate control.
    Ownership,
    /// The county identity is not exactly five ASCII digits.
    CountyIdentity(CountyGeoidError),
    /// The independently pinned county capture was refused.
    CountyReference(NationalCountyReferenceError),
    /// A county lies outside the exact domestic roster.
    UnknownCounty(CountyGeoid),
    /// A source integer is noncanonical, negative or outside the signed-64-bit bound.
    NumericValue,
    /// A member is outside the disjoint source cut or assigned to the wrong function.
    MemberIdentity,
    /// Members are duplicated or not in strict lexical order.
    MemberOrder,
    /// Declared and actual member counts differ.
    MemberCount,
    /// Publication/suppression and measure availability contradict each other.
    Disclosure,
    /// A measure's known subtotal or publication count differs from its members.
    Subtotal,
    /// Admission disagrees with the explicit positive-source-activity rule.
    Admission,
    /// Groups are duplicated or not in strict canonical order.
    GroupOrder,
    /// Source-wide row, member or admission counts differ from the qualified artifact.
    Coverage,
}

impl std::fmt::Display for NationalCohortReferenceError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "national cohort reference refused: {self:?}")
    }
}

impl std::error::Error for NationalCohortReferenceError {}

/// Capture embedded source evidence once. This function does not initialize a campaign.
///
/// # Errors
/// Returns the exact pinned-artifact or source-admission failure without a fallback.
pub fn national_cohort_reference(
) -> Result<&'static NationalCohortReference, NationalCohortReferenceError> {
    REFERENCE
        .get_or_init(|| NationalCohortReference::decode_pinned(ARTIFACT))
        .as_ref()
        .map_err(Clone::clone)
}

/// The embedded twelve-trade table, decoded once.
///
/// # Errors
/// Returns the exact pinned-artifact or source-admission failure without a fallback.
pub fn national_cohort_reference_v2(
) -> Result<&'static NationalCohortReference, NationalCohortReferenceError> {
    REFERENCE_V2
        .get_or_init(|| {
            let counties = national_counties::national_county_reference()
                .map_err(NationalCohortReferenceError::CountyReference)?;
            NationalCohortReference::decode_captured_for(
                ARTIFACT_V2,
                MAPPING_V3,
                counties,
                TradeSet::Twelve,
            )
        })
        .as_ref()
        .map_err(Clone::clone)
}

pub(crate) fn decode_gzip(bytes: &[u8]) -> Result<String, NationalCohortReferenceError> {
    let mut decoder = GzDecoder::new(bytes);
    let mut text = String::new();
    decoder
        .by_ref()
        .take((MAX_CSV_BYTES + 1) as u64)
        .read_to_string(&mut text)
        .map_err(|_| NationalCohortReferenceError::Compression)?;
    if text.len() > MAX_CSV_BYTES {
        return Err(NationalCohortReferenceError::Bound);
    }
    if !decoder.into_inner().is_empty() {
        return Err(NationalCohortReferenceError::Compression);
    }
    Ok(text)
}
