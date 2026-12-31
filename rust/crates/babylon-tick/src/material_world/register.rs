//! Leaf implementation for the parent module; public paths stay on the parent.

use super::adjustment_receipt::{self, Rests};
use super::agency_paid_receipt;
use super::aid_receipt;
use super::campaign_fee;
use super::city_pd::{self, CityPdRegister, CityPdRegisterError};
use super::city_pd_detention;
use super::city_pd_hours::OfficeHours;
use super::class_hours::{self, ClassHoursError, ClassHoursRegister};
use super::collection_receipt;
use super::county_law;
use super::county_review::{
    self, CountyLaborFacts, CountyReviewRegister, CountyReviewRegisterError,
};
use super::doctrine_purchase;
use super::equipment_receipt::{self, EquipmentPayment};
use super::financial_receipt::{self, OpeningPostings};
use super::household_time_receipt;
use super::income_receipt;
use super::installation_decision;
use super::maintenance_receipt;
use super::monetary_receipt;
use super::opening_receipt;
use super::organization_meeting;
use super::organization_meeting::{OrganizationPeriod, PeriodDetentions};
use super::organizer_collection;
use super::organizer_support;
use super::organizer_time;
use super::pay_fight;
use super::pay_fight::ContractDates;
use super::pay_fight::PayFightAsks;
use super::pay_fight::PayFightOutcomes;
use super::pay_fight::PayFightReceipts;
use super::pay_fight::PayFightRegister;
use super::recurring_receipt;
use super::register_bytes::RegisterBytes;
use super::service_receipt;
use super::workforce_receipt;
use super::AgencyPaidReceipt;
use super::EngagementOffer;
use crate::public_venue::{AdmittedPublicVenueSource, AgencyVisitRows};
use crate::workplace_events::WorkplaceChanges;
use babylon_graph::stable_element::StableElementResolver;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::AdjustmentReceipt;
use babylon_material_circuit::AgencyObservationFundingReceipt;
use babylon_material_circuit::CompanyBasisMovement;
use babylon_material_circuit::FundPaymentReceipt;
use babylon_material_circuit::HouseholdLifecycleReceipt;
use babylon_material_circuit::HouseholdTierReceipt;
use babylon_material_circuit::HouseholdWantReceipt;
use babylon_material_circuit::MarketClearingReceipt;
use babylon_material_circuit::OrganizationPaymentReceipt;
use babylon_material_circuit::PayStepReceipt;
use babylon_material_circuit::PeriodOrders;
use babylon_material_circuit::PublicAccountId;
use babylon_material_circuit::PublicProgramReceipt;
use babylon_material_circuit::RateReceipt;
use babylon_material_circuit::ResidentWorkforceAttrition;
use babylon_material_circuit::WageShareReceipt;
use babylon_material_circuit::WithheldReceipt;
use babylon_material_circuit::{CommonHarvestReceipt, OffTheJobReceipt};
use babylon_practice_contract::CityPdCaseSource;
use babylon_practice_contract::OrganizerChoice;
use babylon_practice_contract::OrganizerPartnerFacts;
use babylon_practice_contract::PerceivedThreat;
use babylon_practice_contract::PublicVenueHistory;
use babylon_practice_contract::PublicVenueRecordKind;
use babylon_practice_contract::ResolvedOrganizerPeriod;
use babylon_practice_contract::StateForces;
use babylon_practice_contract::{CityPdCase, ObservedStoppage};
use babylon_practice_contract::{CountyReviewState, HourCharge, SessionOutcome};
use babylon_practice_contract::{OrganizationContract, OrganizerStrikeCall};
use babylon_practice_contract::{OrganizerEngagement, OrganizerEngagementRecord};
use std::collections::BTreeMap;
use std::collections::BTreeSet;

use babylon_material_circuit::ArrivalReceipt;

use babylon_material_circuit::DeliveryReceipt;

use babylon_material_circuit::FinalDemandPrincipalId;

use babylon_material_circuit::FreightLossReceipt;

use babylon_material_circuit::FreightLotId;

use babylon_material_circuit::GoodId;

use babylon_material_circuit::LocalRetailFulfillmentReceipt;

use babylon_material_circuit::LocalTransferReceipt;

use babylon_material_circuit::MerchantHandlingReceipt;

use babylon_material_circuit::OrderId;

use babylon_material_circuit::OutboundOrderId;

use babylon_material_circuit::ProcessId;

use babylon_material_circuit::ProductionReceipt;

use babylon_material_circuit::RealizationReceipt;

use babylon_material_circuit::RouteId;

use babylon_material_circuit::RoutedDispatchReceipt;

use babylon_material_circuit::SiteId;

use babylon_material_circuit::UnitId;

use babylon_material_circuit::MAX_ROUTE_STAGES_PER_ROUTE;

use babylon_material_circuit::{
    MaterialCatalog, MaterialCircuitError, MaterialCircuitState, MaterialCircuitTransition,
};

use super::MaterialReceiptFormat;
use babylon_kernel::content_digest;
use babylon_kernel::replay::RngSeedContext;
use babylon_material_circuit::AidReceipt;
use babylon_material_circuit::CapitalContributionReceipt;
use babylon_material_circuit::CollectionReceipt;
use babylon_material_circuit::EquipmentWearReceipt;
use babylon_material_circuit::HouseholdConsumptionReceipt;
use babylon_material_circuit::HouseholdDemandReceipt;
use babylon_material_circuit::HouseholdServiceReceipt;
use babylon_material_circuit::HouseholdTimeReceipt;
use babylon_material_circuit::IncomeReceipt;
use babylon_material_circuit::InstallationDecisionReceipt;
use babylon_material_circuit::InstallationReceipt;
use babylon_material_circuit::InvestmentReceipt;
use babylon_material_circuit::LaborUseReceipt;
use babylon_material_circuit::MaintenanceReceipt;
use babylon_material_circuit::MemberLaborUseReceipt;
use babylon_material_circuit::MoneyTransferReceipt;
use babylon_material_circuit::PayFightError;
use babylon_material_circuit::PriceReceipt;
use babylon_material_circuit::ProcurementReceipt;
use babylon_material_circuit::ProductionPlanReceipt;
use babylon_material_circuit::PublicBudgetReceipt;
use babylon_material_circuit::ServiceMarketReceipt;
use babylon_material_circuit::ServiceOutputReceipt;
use babylon_material_circuit::ServicePerformanceReceipt;
use babylon_material_circuit::StaffingMemberReceipt;
use babylon_material_circuit::TaxReceipt;
use babylon_material_circuit::WageAccrualReceipt;
use babylon_material_circuit::{CompanyDistributionReceipt, DistributionReceipt};
use babylon_practice_contract::OrganizerAidSupport;
use babylon_practice_contract::OrganizerCollectionFact;
use babylon_practice_contract::OrganizerCommitment;
use babylon_practice_contract::OrganizerPeriodJournal;
use babylon_practice_contract::OrganizerPeriodTimeResources;
use babylon_practice_contract::{
    OrganizerConfig, OrganizerError, OrganizerLandlord, OrganizerLender, OrganizerState,
    OrganizerStreet, OrganizerWithoutHomes, OrganizerWorkplaceFacts,
};
use std::borrow::Cow;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::ops::Deref;
use std::sync::Arc;

use babylon_material_circuit::CompanyPortfolioRegister;
const COMPANY_REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.v8\0";
/// A register with a county review section. All three domains have the same length.
const COUNTY_REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.v9\0";
/// A register with the pay fight's section (version 10). Its domain has the others' length.
const PAY_FIGHT_REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.pf\0";
/// A register with the class layer's ledger (version 11). Its domain has the others' length.
const CLASS_HOURS_REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.ch\0";
fn register_version(bytes: &[u8]) -> Result<u32, MaterialWorldError> {
    for (domain, version) in [
        (REGISTER_DOMAIN, 7_u32),
        (COMPANY_REGISTER_DOMAIN, 8_u32),
        (COUNTY_REGISTER_DOMAIN, 9_u32),
        (PAY_FIGHT_REGISTER_DOMAIN, 10_u32),
        (CLASS_HOURS_REGISTER_DOMAIN, 11_u32),
    ] {
        if bytes
            .strip_prefix(domain)
            .is_some_and(|rest| rest.starts_with(&version.to_be_bytes()))
        {
            return Ok(version);
        }
    }
    Err(MaterialWorldError::Wire)
}
/// The version and completed tick of a register no shorter than its `header`.
fn register_header(bytes: &[u8], header: usize) -> Result<(u32, u64), MaterialWorldError> {
    if bytes.len() < header || bytes.len() > MAX_MATERIAL_WORLD_REGISTER_BYTES {
        return Err(MaterialWorldError::Wire);
    }
    let start = REGISTER_DOMAIN.len();
    let tick = bytes[start + 4..start + 12]
        .try_into()
        .map_err(|_| MaterialWorldError::Wire)?;
    Ok((register_version(bytes)?, u64::from_be_bytes(tick)))
}
/// The domain of the reference that stands for the class layer's ledger frame in a register's stored form
/// (PER-412): the domain, then the length of the frame as the canonical register ends with it (its eight-byte
/// length prefix included) as a big-endian u64, then the SHA-256 of those bytes.
pub const CLASS_HOURS_REFERENCE_DOMAIN: &[u8] =
    b"babylon.material-world-register.class-hours-reference.v1\0";

/// The class layer's ledger frame as a stored form names it: the length and SHA-256 of the bytes it ends the
/// canonical register with, its eight-byte length prefix included.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClassHoursReference {
    /// The frame's bytes in the canonical register, its eight-byte length prefix included.
    pub framed_length: u64,
    /// The SHA-256 of those bytes.
    pub sha256: [u8; 32],
}

impl ClassHoursReference {
    fn of(framed: &[u8]) -> Result<Self, MaterialWorldError> {
        Ok(Self {
            framed_length: u64::try_from(framed.len())
                .map_err(|_| MaterialWorldError::Arithmetic)?,
            sha256: content_digest::sha256_of(framed),
        })
    }

    /// The reference's frame body: its domain, the length and the SHA-256.
    #[must_use]
    pub fn body(&self) -> Vec<u8> {
        let mut body = Vec::with_capacity(CLASS_HOURS_REFERENCE_DOMAIN.len() + 40);
        body.extend_from_slice(CLASS_HOURS_REFERENCE_DOMAIN);
        body.extend_from_slice(&self.framed_length.to_be_bytes());
        body.extend_from_slice(&self.sha256);
        body
    }

    fn decode(body: &[u8]) -> Result<Self, MaterialWorldError> {
        let rest = body
            .strip_prefix(CLASS_HOURS_REFERENCE_DOMAIN)
            .filter(|rest| rest.len() == 40)
            .ok_or(MaterialWorldError::Wire)?;
        Ok(Self {
            framed_length: u64::from_be_bytes(
                rest[..8].try_into().map_err(|_| MaterialWorldError::Wire)?,
            ),
            sha256: rest[8..].try_into().map_err(|_| MaterialWorldError::Wire)?,
        })
    }
}

/// The frames that follow the City PD's: the company decisions, the county review section, the pay fight's and
/// the class layer's ledger, or in a stored form the ledger's reference.
#[derive(Clone, Copy, Default)]
struct TrailingFrames<'a> {
    company: Option<&'a [u8]>,
    county: Option<&'a [u8]>,
    pay_fight: Option<&'a [u8]>,
    class_hours: Option<&'a [u8]>,
    class_hours_reference: Option<&'a [u8]>,
}

impl TrailingFrames<'_> {
    /// The length of the header, the three leading sections' u64 prefixes and
    /// every trailing frame with its u64 prefix.
    fn framed_length(&self, header: usize) -> Option<usize> {
        [
            self.company,
            self.county,
            self.pay_fight,
            self.class_hours,
            self.class_hours_reference,
        ]
        .into_iter()
        .flatten()
        .try_fold(header.checked_add(24)?, |count, frame| {
            count.checked_add(frame.len().checked_add(8)?)
        })
    }
}

/// A stored form that names its ledger by reference carries the canonical digest;
/// every other register is named by the digest of its own bytes.
fn wire_digest(
    bytes: &[u8],
    stored: Option<[u8; 32]>,
    referenced: bool,
) -> Result<[u8; 32], MaterialWorldError> {
    match stored {
        Some(digest) if referenced => Ok(digest),
        Some(digest) if digest != content_digest::sha256_of(bytes) => Err(MaterialWorldError::Wire),
        _ => Ok(content_digest::sha256_of(bytes)),
    }
}

/// Version 7 has no further frame, version 8 has the company frame, and version 9 has the county
/// frame after the company frame, which is present exactly when its domain leads the next frame.
/// Version 10 ends with the pay fight's frame, after the company and the county frames, each present
/// exactly when its domain leads the next frame. Version 11 ends with the class layer's ledger, after the
/// company, the county and the pay fight's frames, each present exactly when its domain leads the next frame.
fn take_trailing_frames<'a>(
    version: u32,
    sections: &mut &'a [u8],
) -> Result<TrailingFrames<'a>, MaterialWorldError> {
    if version >= 10 {
        let mut frames = TrailingFrames::default();
        let mut frame = take_organizer_section(sections)?;
        if frame.starts_with(babylon_material_circuit::COMPANY_PORTFOLIO_DOMAIN) {
            frames.company = Some(frame);
            frame = take_organizer_section(sections)?;
        }
        if frame.starts_with(county_review::COUNTY_FRAME_DOMAIN) {
            frames.county = Some(frame);
            frame = take_organizer_section(sections)?;
        }
        if version == 11 && frame.starts_with(pay_fight::PAY_FIGHT_FRAME_DOMAIN) {
            frames.pay_fight = Some(frame);
            frame = take_organizer_section(sections)?;
        }
        // A stored form ends with the ledger's reference where the canonical register ends with the ledger;
        // each reader admits the one it reads.
        let (last, domain) = if version == 10 {
            (&mut frames.pay_fight, pay_fight::PAY_FIGHT_FRAME_DOMAIN)
        } else if frame.starts_with(CLASS_HOURS_REFERENCE_DOMAIN) {
            (
                &mut frames.class_hours_reference,
                CLASS_HOURS_REFERENCE_DOMAIN,
            )
        } else {
            (
                &mut frames.class_hours,
                class_hours::CLASS_HOURS_FRAME_DOMAIN,
            )
        };
        if !frame.starts_with(domain) || !sections.is_empty() {
            return Err(MaterialWorldError::Wire);
        }
        *last = Some(frame);
        return Ok(frames);
    }
    let mut company = None;
    let mut county = None;
    if version == 8 || version == 9 {
        let bytes = take_organizer_section(sections)?;
        if bytes.starts_with(babylon_material_circuit::COMPANY_PORTFOLIO_DOMAIN) {
            company = Some(bytes);
        } else if version == 8 {
            return Err(MaterialWorldError::Wire);
        } else {
            county = Some(bytes);
        }
    }
    if version == 9 && county.is_none() {
        county = Some(take_organizer_section(sections)?);
    }
    if county.is_some_and(|bytes| !bytes.starts_with(county_review::COUNTY_FRAME_DOMAIN)) {
        return Err(MaterialWorldError::Wire);
    }
    if !sections.is_empty() {
        return Err(MaterialWorldError::Wire);
    }
    Ok(TrailingFrames {
        company,
        county,
        ..TrailingFrames::default()
    })
}
pub(crate) const REGISTER_DOMAIN: &[u8] = b"babylon.material-world-register.v7\0";

pub(crate) const NOMINAL_DOMAIN: &[u8] = b"babylon.nominal-material-world.v3\0";

pub(crate) const RECEIPT_DOMAIN: &[u8] = b"babylon.material-tick-receipts.v20\0";

/// Designed 1 GB operational headroom explicitly authorized by the Director.
/// This standalone ceiling does not enlarge surrounding foundation or receipt bounds.
pub const MAX_MATERIAL_WORLD_REGISTER_BYTES: usize = 1_000_000_000;

/// Complete V21 transport budget. Both company families share the headroom added
/// for the captured payout roster. Each family also has an independent row limit.
pub const MAX_MATERIAL_TICK_RECEIPT_BYTES: usize = maximum_material_receipt_bytes()
    + 9
    + financial_receipt::COMPANY_BYTES * babylon_material_circuit::MAX_OWNERSHIP_CLAIMS;

/// Number of ordered families in the current canonical receipt schema.
pub const RECEIPT_FAMILY_COUNT: usize = 37;

/// Exact canonical row widths, indexed by the zero-based receipt family.
pub const RECEIPT_ROW_BYTES: [usize; RECEIPT_FAMILY_COUNT] = [
    80_usize,
    112,
    106,
    40,
    40,
    40,
    97,
    168,
    168,
    maintenance_receipt::ROW_BYTES,
    monetary_receipt::TRANSFER_BYTES,
    monetary_receipt::ACCRUAL_BYTES,
    monetary_receipt::LABOR_BYTES,
    recurring_receipt::DEMAND_BYTES,
    recurring_receipt::CONSUMPTION_BYTES,
    recurring_receipt::PROCUREMENT_BYTES,
    recurring_receipt::PLAN_BYTES,
    recurring_receipt::PRICE_BYTES,
    income_receipt::ROW_BYTES,
    service_receipt::PERFORMANCE_BYTES,
    service_receipt::HOUSEHOLD_BYTES,
    service_receipt::MARKET_BYTES,
    service_receipt::OUTPUT_BYTES,
    financial_receipt::PUBLIC_BUDGETS_BYTES,
    financial_receipt::TAXES_BYTES,
    financial_receipt::DISTRIBUTIONS_BYTES,
    financial_receipt::CONTRIBUTIONS_BYTES,
    workforce_receipt::STAFFING_BYTES,
    workforce_receipt::ATTENDANCE_BYTES,
    equipment_receipt::INSTALLATION_BYTES,
    equipment_receipt::WEAR_BYTES,
    equipment_receipt::INVESTMENT_BYTES,
    installation_decision::ROW_BYTES,
    household_time_receipt::ROW_BYTES,
    aid_receipt::ROW_BYTES,
    collection_receipt::ROW_BYTES,
    agency_paid_receipt::ROW_BYTES,
];

/// The rows of a zero-based family that the largest register is measured with. A family's own limit, but for the
/// procurement receipts: they stay at the figure they had before a buyer had ways beside its rows, so the largest
/// register, and the column that stores it, stay as they were. No period fills every family at once.
const fn full_register_rows(index: usize) -> usize {
    match index {
        15 => babylon_material_circuit::MAX_REPLENISHMENT_POLICIES,
        _ => receipt_row_limit(index),
    }
}

pub(crate) const fn maximum_material_receipt_bytes() -> usize {
    let mut total = RECEIPT_DOMAIN.len() + 12 + RECEIPT_FAMILY_COUNT * 9;
    let mut index = 0;
    while index < RECEIPT_FAMILY_COUNT {
        total += full_register_rows(index) * RECEIPT_ROW_BYTES[index];
        index += 1;
    }
    total
}

/// Immutable canonical register bytes that can be shared without copying.
///
/// The owned admission path adopts the caller's authenticated `Vec<u8>`
/// allocation, which `organizer_aid_replay` pins with a pointer comparison.
/// `Arc<[u8]>` cannot adopt an existing vector: it allocates a new inline
/// header and copies the bytes. The handle therefore keeps the `Arc<Vec<u8>>`
/// and hides the mutable vector behind [`Self::as_slice`], so no caller can
/// change canonical bytes through a retained clone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedCanonicalBytes(
    #[allow(
        clippy::rc_buffer,
        reason = "owned register admission adopts the caller's exact canonical byte allocation"
    )]
    // STYLE-EXCEPTION(EXC-04): the handle adopts the caller's authenticated canonical allocation.
    Arc<Vec<u8>>,
);

impl SharedCanonicalBytes {
    pub(super) fn from_vec(bytes: Vec<u8>) -> Self {
        // STYLE-EXCEPTION(EXC-04): adopts the caller's canonical byte allocation.
        Self(Arc::new(bytes))
    }

    fn from_slice(bytes: &[u8]) -> Result<Self, MaterialWorldError> {
        let mut owned = bounded_bytes(bytes.len(), MAX_MATERIAL_WORLD_REGISTER_BYTES)?;
        owned.extend_from_slice(bytes);
        Ok(Self::from_vec(owned))
    }

    /// Borrow the exact admitted canonical bytes.
    #[must_use]
    pub fn as_slice(&self) -> &[u8] {
        self.0.as_slice()
    }

    /// Whether both handles share one admitted allocation.
    #[must_use]
    pub fn shares_allocation(&self, other: &Self) -> bool {
        // STYLE-EXCEPTION(EXC-04): the no-copy sharing contract is asserted here.
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// One checked complete material register at a completed four-week boundary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialWorldRegister {
    completed_tick: u64,
    state: MaterialCircuitState,
    company_portfolios: Option<CompanyPortfolioRegister>,
    organizer: Option<(OrganizerConfig, OrganizerState, OrganizerPeriodJournal)>,
    public_venue: Option<PublicVenueHistory>,
    city_pd: Option<CityPdRegister>,
    county_review: Option<CountyReviewRegister>,
    pay_fight: Option<PayFightRegister>,
    class_hours: Option<ClassHoursRegister>,
    /// Present exactly for a register read from its stored form without its ledger: the ledger's frame by its
    /// length and SHA-256 (PER-412).
    class_hours_reference: Option<ClassHoursReference>,
    canonical_bytes: RegisterBytes,
    /// Digest of the immutable catalog that admitted this register's state frame.
    catalog_digest: [u8; 32],
    digest: [u8; 32],
    /// Whether a period is still writing this register. It has neither bytes nor a digest until it is sealed, once, at
    /// the period's end.
    open: bool,
}

/// Failure never publishes any part of a proposed material transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MaterialWorldError {
    Circuit(MaterialCircuitError),
    PeriodMismatch,
    Arithmetic,
    ByteLimit,
    Allocation,
    Wire,
    ReportSettlement,
    ReportRetailHandoff,
    ReportServicePerformance,
    ReportHouseholdTime,
    ReportSharingScope,
    Organizer(OrganizerError),
    CityPd(CityPdRegisterError),
    CountyReview(CountyReviewRegisterError),
    /// The pay fight's weighings refused a close, or its book did not read back (ADR323).
    PayFight(PayFightError),
    /// The class layer's ledger does not fit the state, or could not open or follow a period (PER-412).
    ClassHours(ClassHoursError),
}

impl std::fmt::Display for MaterialWorldError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "material world refused: {self:?}")
    }
}

impl std::error::Error for MaterialWorldError {}

impl From<MaterialCircuitError> for MaterialWorldError {
    fn from(error: MaterialCircuitError) -> Self {
        Self::Circuit(error)
    }
}

impl From<OrganizerError> for MaterialWorldError {
    fn from(error: OrganizerError) -> Self {
        Self::Organizer(error)
    }
}
impl From<CityPdRegisterError> for MaterialWorldError {
    fn from(error: CityPdRegisterError) -> Self {
        Self::CityPd(error)
    }
}

#[derive(Default)]
struct RegisterSections {
    company_portfolios: Option<CompanyPortfolioRegister>,
    organizer: Option<(OrganizerConfig, OrganizerState, OrganizerPeriodJournal)>,
    public_venue: Option<PublicVenueHistory>,
    city_pd: Option<CityPdRegister>,
    county_review: Option<CountyReviewRegister>,
    pay_fight: Option<PayFightRegister>,
    class_hours: Option<ClassHoursRegister>,
}

/// What stands beside a register's state, checked and written.
struct SectionBytes {
    /// The organizer's section and City PD's, which every register has.
    bound: [Vec<u8>; 2],
    /// The company decisions, the county's section, the pay fight's and the class layer's ledger.
    trailing: [Option<Vec<u8>>; 4],
}

#[derive(Clone, Copy)]
struct AssemblyEvidence<'a> {
    resolver: Option<&'a StableElementResolver>,
    state_bytes: &'a [u8],
}

type DecodedOrganizerFrame = (
    Option<(OrganizerConfig, OrganizerState, OrganizerPeriodJournal)>,
    Option<PublicVenueHistory>,
);

impl MaterialWorldRegister {
    /// Own and validate the full opening state for the next four-week interval.
    /// # Errors
    /// Refuses invalid circuit state, period mismatch, overflow or aggregate byte bound.
    pub fn try_new(
        catalog: &MaterialCatalog,
        completed_tick: u64,
        state: MaterialCircuitState,
    ) -> Result<Self, MaterialWorldError> {
        Self::build(
            catalog,
            completed_tick,
            state,
            RegisterSections::default(),
            None,
        )
    }

    /// The register that a close leaves for the rest of its period to write. [`Self::seal`] checks its state. `sections`
    /// carries only the company decisions, the pay fight's section and the class layer's ledger: the others are bound
    /// after the close.
    /// # Errors
    /// Refuses a zero period.
    fn from_candidate(
        catalog: &MaterialCatalog,
        state: MaterialCircuitState,
        sections: RegisterSections,
    ) -> Result<Self, MaterialWorldError> {
        let completed_tick = state
            .period
            .checked_sub(1)
            .ok_or(MaterialWorldError::PeriodMismatch)?;
        Ok(Self::open(catalog, completed_tick, state, sections))
    }

    /// As a close leaves it, and sealed at once.
    #[cfg(test)]
    pub(super) fn from_validated_candidate(
        catalog: &MaterialCatalog,
        state: MaterialCircuitState,
    ) -> Result<Self, MaterialWorldError> {
        let mut register = Self::from_candidate(catalog, state, RegisterSections::default())?;
        register.seal(catalog, None)?;
        Ok(register)
    }

    fn open(
        catalog: &MaterialCatalog,
        completed_tick: u64,
        state: MaterialCircuitState,
        sections: RegisterSections,
    ) -> Self {
        let RegisterSections {
            company_portfolios,
            organizer,
            public_venue,
            city_pd,
            county_review,
            pay_fight,
            class_hours,
        } = sections;
        Self {
            completed_tick,
            state,
            company_portfolios,
            organizer,
            public_venue,
            city_pd,
            county_review,
            pay_fight,
            class_hours,
            class_hours_reference: None,
            canonical_bytes: RegisterBytes::unwritten(),
            catalog_digest: catalog.catalog_digest(),
            digest: [0; 32],
            open: true,
        }
    }

    /// Check the state that the period leaves, whole, and write the register's bytes and its digest. A register that
    /// is sealed already stays as it is.
    fn seal(
        &mut self,
        catalog: &MaterialCatalog,
        resolver: Option<&StableElementResolver>,
    ) -> Result<(), MaterialWorldError> {
        if !self.open {
            return Ok(());
        }
        let state_bytes = babylon_material_circuit::admit_in_place(catalog, &mut self.state)?;
        let sections = self.section_bytes(catalog, resolver)?;
        self.close(&sections, &state_bytes)
    }

    fn build(
        catalog: &MaterialCatalog,
        completed_tick: u64,
        state: MaterialCircuitState,
        sections: RegisterSections,
        resolver: Option<&StableElementResolver>,
    ) -> Result<Self, MaterialWorldError> {
        if completed_tick
            .checked_add(1)
            .ok_or(MaterialWorldError::Arithmetic)?
            != state.period
        {
            return Err(MaterialWorldError::PeriodMismatch);
        }
        let (state, state_bytes) =
            babylon_material_circuit::admit_material_circuit_state(catalog, state)?;
        Self::assemble(
            catalog,
            completed_tick,
            state,
            sections,
            AssemblyEvidence {
                resolver,
                state_bytes: &state_bytes,
            },
        )
    }

    fn assemble(
        catalog: &MaterialCatalog,
        completed_tick: u64,
        state: MaterialCircuitState,
        sections: RegisterSections,
        evidence: AssemblyEvidence<'_>,
    ) -> Result<Self, MaterialWorldError> {
        let mut register = Self::open(catalog, completed_tick, state, sections);
        let sections = register.section_bytes(catalog, evidence.resolver)?;
        register.close(&sections, evidence.state_bytes)?;
        Ok(register)
    }

    /// What was written of this register no longer holds.
    fn reopen(&mut self) {
        self.open = true;
        self.digest = [0; 32];
        self.canonical_bytes = RegisterBytes::unwritten();
    }

    /// Check what stands beside the state, and write it.
    fn section_bytes(
        &self,
        catalog: &MaterialCatalog,
        resolver: Option<&StableElementResolver>,
    ) -> Result<SectionBytes, MaterialWorldError> {
        let completed_tick = self.completed_tick;
        let bound = self.bound_bytes(catalog, resolver)?;
        if (catalog.company_portfolios.is_some() && completed_tick > 0)
            != self.company_portfolios.is_some()
        {
            return Err(MaterialWorldError::Wire);
        }
        let companies = self
            .company_portfolios
            .as_ref()
            .map(|r| r.canonical_bytes(catalog, &self.state, completed_tick))
            .transpose()?;
        let [county, pay_fight] = self.fight_bytes()?;
        let class_hours = self
            .class_hours
            .as_ref()
            .map(class_hours::encode)
            .transpose()?;
        Ok(SectionBytes {
            bound,
            trailing: [companies, county, pay_fight, class_hours],
        })
    }

    /// The organizer's section and City PD's.
    fn bound_bytes(
        &self,
        catalog: &MaterialCatalog,
        resolver: Option<&StableElementResolver>,
    ) -> Result<[Vec<u8>; 2], MaterialWorldError> {
        validate_city_pd_venue(
            self.city_pd.as_ref(),
            self.public_venue.as_ref(),
            self.organizer.as_ref().map(|(config, _, _)| config),
        )?;
        let organizer = encode_bound_organizer(
            catalog,
            self.completed_tick,
            &self.state,
            self.organizer.as_ref(),
            self.public_venue.as_ref(),
        )?;
        let city_pd = city_pd::encode(
            self.city_pd.as_ref(),
            catalog,
            &self.state,
            self.completed_tick,
            resolver,
        )?;
        Ok([organizer, city_pd])
    }

    /// The county's section and the pay fight's.
    fn fight_bytes(&self) -> Result<[Option<Vec<u8>>; 2], MaterialWorldError> {
        let county = match &self.county_review {
            Some(register) => {
                county_review::validate_world(register, &self.state, self.completed_tick)?;
                Some(county_review::encode(register)?)
            }
            None => None,
        };
        let pay_fight = self
            .pay_fight
            .as_ref()
            .map(|register| pay_fight::encode(register, self.completed_tick))
            .transpose()?;
        Ok([county, pay_fight])
    }

    /// Write the register's bytes and its digest from those of its checked parts.
    fn close(
        &mut self,
        sections: &SectionBytes,
        state_bytes: &[u8],
    ) -> Result<(), MaterialWorldError> {
        let SectionBytes {
            bound: [organizer, city_pd],
            trailing: [companies, county, pay_fight, class_hours],
        } = sections;
        let bytes = register_bytes(
            self.completed_tick,
            state_bytes,
            &[organizer, city_pd],
            [
                companies.as_deref(),
                county.as_deref(),
                pay_fight.as_deref(),
                class_hours.as_deref(),
            ],
        )?;
        self.digest = content_digest::sha256_of(&bytes);
        self.canonical_bytes = RegisterBytes::of(SharedCanonicalBytes::from_vec(bytes));
        self.open = false;
        Ok(())
    }

    fn rebuild_binding(
        self,
        catalog: &MaterialCatalog,
        resolver: Option<&StableElementResolver>,
    ) -> Result<Self, MaterialWorldError> {
        // A register read without its ledger is bound again only with a ledger in its place.
        if self.class_hours_reference.is_some() && self.class_hours.is_none() {
            return Err(MaterialWorldError::ClassHours(ClassHoursError::NotKept));
        }
        if self.catalog_digest != catalog.catalog_digest() {
            return Self::build(
                catalog,
                self.completed_tick,
                self.state,
                RegisterSections {
                    company_portfolios: self.company_portfolios,
                    organizer: self.organizer,
                    public_venue: self.public_venue,
                    city_pd: self.city_pd,
                    county_review: self.county_review,
                    pay_fight: self.pay_fight,
                    class_hours: self.class_hours,
                },
                resolver,
            );
        }
        if self
            .completed_tick
            .checked_add(1)
            .ok_or(MaterialWorldError::Arithmetic)?
            != self.state.period
        {
            return Err(MaterialWorldError::PeriodMismatch);
        }
        // The private material state and frame were admitted under this exact
        // immutable catalog. Rebind components without admitting the core again.
        let canonical_bytes = self.shared_canonical_bytes();
        let mut sections = canonical_bytes
            .as_slice()
            .get(REGISTER_DOMAIN.len() + 12..)
            .ok_or(MaterialWorldError::Wire)?;
        let state_bytes = take_organizer_section(&mut sections)?;
        Self::assemble(
            catalog,
            self.completed_tick,
            self.state,
            RegisterSections {
                company_portfolios: self.company_portfolios,
                organizer: self.organizer,
                public_venue: self.public_venue,
                city_pd: self.city_pd,
                county_review: self.county_review,
                pay_fight: self.pay_fight,
                class_hours: self.class_hours,
            },
            AssemblyEvidence {
                resolver,
                state_bytes,
            },
        )
    }

    /// Bind captured organizer content and complete state into this world identity.
    /// # Errors
    /// Refuses invalid content/state, mismatched periods, or aggregate byte limits.
    pub fn with_organizer(
        mut self,
        catalog: &MaterialCatalog,
        config: OrganizerConfig,
        state: OrganizerState,
        journal: OrganizerPeriodJournal,
    ) -> Result<Self, MaterialWorldError> {
        self.organizer = Some((config, state, journal));
        self.rebuild_binding(catalog, None)
    }

    /// Bind the organizer on a register whose other sections need the graph session's
    /// resolver, as City PD's does.
    ///
    /// # Errors
    /// Refuses an organizer the register's other sections do not admit.
    pub fn with_organizer_resolved(
        mut self,
        catalog: &MaterialCatalog,
        config: OrganizerConfig,
        state: OrganizerState,
        journal: OrganizerPeriodJournal,
        resolver: &StableElementResolver,
    ) -> Result<Self, MaterialWorldError> {
        self.organizer = Some((config, state, journal));
        self.rebuild_binding(catalog, Some(resolver))
    }

    /// Bind the private opponent using the resolver of the same graph session.
    ///
    /// # Errors
    /// Refuses invalid opponent, material, venue, or resolver bindings.
    pub fn with_city_pd(
        mut self,
        catalog: &MaterialCatalog,
        city_pd: CityPdRegister,
        resolver: &StableElementResolver,
    ) -> Result<Self, MaterialWorldError> {
        self.city_pd = Some(city_pd);
        self.rebuild_binding(catalog, Some(resolver))
    }

    #[must_use]
    pub fn city_pd(&self) -> Option<&CityPdRegister> {
        self.city_pd.as_ref()
    }

    /// Bind the county administration, its roster and its session history into this world.
    ///
    /// # Errors
    /// Refuses a section that does not fit the world: a group that is not a household cohort of
    /// the roster's size, a crew that is not an employment row of its group, a missing public
    /// account, or support lines that are not the ones the section announces.
    pub fn with_county_review(
        mut self,
        catalog: &MaterialCatalog,
        register: CountyReviewRegister,
        resolver: Option<&StableElementResolver>,
    ) -> Result<Self, MaterialWorldError> {
        self.county_review = Some(register);
        self.rebuild_binding(catalog, resolver)
    }

    /// The county the campaign's organization works in, where it has an organization that has one.
    pub(crate) fn organized_county(&self) -> Option<EconomicLocation> {
        let config = self.organizer_config()?;
        doctrine_purchase::home_county(&self.state, config).map(EconomicLocation::County)
    }

    #[must_use]
    pub const fn county_review(&self) -> Option<&CountyReviewRegister> {
        self.county_review.as_ref()
    }

    /// Bind the pay fight's section: a world with it weighs the pay fight at each close (ADR323).
    ///
    /// # Errors
    /// Refuses orders that are not the next period's, or the bindings of the other sections.
    pub fn with_pay_fight(
        mut self,
        catalog: &MaterialCatalog,
        register: PayFightRegister,
        resolver: Option<&StableElementResolver>,
    ) -> Result<Self, MaterialWorldError> {
        self.pay_fight = Some(register);
        self.rebuild_binding(catalog, resolver)
    }

    /// The pay fight's section, present exactly where the world weighs the pay fight.
    #[must_use]
    pub const fn pay_fight(&self) -> Option<&PayFightRegister> {
        self.pay_fight.as_ref()
    }

    /// Bind the class layer's ledger (PER-412): a world with it follows the ledger at each close, and its
    /// register is version 11. A campaign binds it at its opening exactly where its graph carries the class
    /// hypergraph.
    ///
    /// # Errors
    /// `ClassHours` for a ledger whose book is not the state's positions or whose purses are not the
    /// households' money; the bindings of the other sections.
    pub fn with_class_hours(
        mut self,
        catalog: &MaterialCatalog,
        register: ClassHoursRegister,
        resolver: Option<&StableElementResolver>,
    ) -> Result<Self, MaterialWorldError> {
        self.class_hours = Some(register);
        self.rebuild_binding(catalog, resolver)
    }

    /// The class layer's ledger, present exactly where the world carries the class hypergraph.
    #[must_use]
    pub const fn class_hours(&self) -> Option<&ClassHoursRegister> {
        self.class_hours.as_ref()
    }

    /// Bind the independent public desk and its retained public records.
    ///
    /// # Errors
    /// Refuses invalid venue, organizer, material, or opponent bindings.
    pub fn with_public_venue(
        mut self,
        catalog: &MaterialCatalog,
        venue: PublicVenueHistory,
        resolver: Option<&StableElementResolver>,
    ) -> Result<Self, MaterialWorldError> {
        self.public_venue = Some(venue);
        self.rebuild_binding(catalog, resolver)
    }

    #[must_use]
    pub fn public_venue(&self) -> Option<&PublicVenueHistory> {
        self.public_venue.as_ref()
    }

    /// Verify dossier handles against the resolver owned by the destination graph.
    ///
    /// # Errors
    /// Refuses a mismatched resolver or noncanonical opponent frame.
    pub fn validate_city_pd_resolver(
        &self,
        catalog: &MaterialCatalog,
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        let mut sections = self
            .canonical_bytes()
            .get(REGISTER_DOMAIN.len() + 12..)
            .ok_or(MaterialWorldError::Wire)?;
        let _state = take_organizer_section(&mut sections)?;
        let _organizer = take_organizer_section(&mut sections)?;
        let city_pd_bytes = take_organizer_section(&mut sections)?;
        take_trailing_frames(register_version(self.canonical_bytes())?, &mut sections)?;
        if city_pd::encode(
            self.city_pd.as_ref(),
            catalog,
            &self.state,
            self.completed_tick,
            Some(resolver),
        )? != city_pd_bytes
        {
            return Err(MaterialWorldError::Wire);
        }
        Ok(())
    }

    #[must_use]
    pub fn organizer_config(&self) -> Option<&OrganizerConfig> {
        self.organizer.as_ref().map(|(config, _, _)| config)
    }

    #[must_use]
    pub fn organizer_state(&self) -> Option<&OrganizerState> {
        self.organizer.as_ref().map(|(_, state, _)| state)
    }

    /// Retained exact organizer evidence for the encode-time journal window.
    #[must_use]
    pub fn organizer_journal(&self) -> Option<&OrganizerPeriodJournal> {
        self.organizer.as_ref().map(|(_, _, journal)| journal)
    }

    /// What an engagement at `site` would be dealt in the next period (Contact), read from this
    /// register as that period opens and the campaign's `forces`; None where the campaign keeps
    /// no organizer.
    ///
    /// # Errors
    ///
    /// `Arithmetic` past the last period; `CityPd` when the opening detentions cannot be drawn;
    /// `Organizer` when the replay identity cannot key the engagement's dice.
    pub fn engagement_offer(
        &self,
        forces: &StateForces,
        rng: RngSeedContext<'_>,
        site: u64,
    ) -> Result<Option<EngagementOffer>, MaterialWorldError> {
        let Some((config, state, _)) = self.organizer.as_ref() else {
            return Ok(None);
        };
        let period = self
            .completed_tick
            .checked_add(1)
            .ok_or(MaterialWorldError::Arithmetic)?;
        let detentions = organization_meeting::period_detentions(
            self.city_pd.as_ref(),
            forces,
            rng,
            period,
            config,
            state,
        )?;
        super::engagement::offer(
            &self.state,
            self.city_pd.as_ref(),
            self.public_venue(),
            super::engagement::paid_bps(self.city_pd.as_ref(), &self.state),
            forces,
            rng,
            period,
            config,
            state,
            &detentions.held_members(),
            site,
        )
        .map(Some)
    }
    #[must_use]
    pub const fn completed_tick(&self) -> u64 {
        self.completed_tick
    }

    /// The dates of the organization's contracts at the close of the period after this one (PF11), from its book
    /// as that period opens and `commitment`, the order that resolves in it. A world without an organization has
    /// no contract.
    #[must_use]
    pub fn contract_dates(&self, commitment: Option<&OrganizerCommitment>) -> ContractDates {
        match (self.organizer_config(), self.organizer_state()) {
            (Some(config), Some(state)) => pay_fight::contract_dates(
                config,
                state,
                self.completed_tick.saturating_add(1),
                commitment,
            ),
            _ => pay_fight::ContractDates::default(),
        }
    }
    #[must_use]
    pub fn company_portfolios(&self) -> Option<&CompanyPortfolioRegister> {
        self.company_portfolios.as_ref()
    }
    #[must_use]
    pub fn state(&self) -> &MaterialCircuitState {
        &self.state
    }
    #[must_use]
    pub fn canonical_bytes(&self) -> &[u8] {
        self.held_bytes().as_slice()
    }
    /// Share the immutable canonical allocation without cloning the state or bytes.
    #[must_use]
    pub fn shared_canonical_bytes(&self) -> SharedCanonicalBytes {
        self.held_bytes().clone()
    }
    fn held_bytes(&self) -> &SharedCanonicalBytes {
        debug_assert!(
            !self.open,
            "a period's register has bytes once it is sealed"
        );
        self.canonical_bytes.get(self.catalog_digest, &self.state)
    }
    /// Give back the register's bytes, once its period is stored from them. Playing on from the register reads none of
    /// them, and whoever asks for them later gets them written again.
    ///
    /// # Errors
    /// Refuses canonical bytes that do not walk.
    pub fn let_go_of_canonical_bytes(&mut self) -> Result<(), MaterialWorldError> {
        self.canonical_bytes.let_go(REGISTER_DOMAIN.len() + 12)
    }
    #[must_use]
    pub const fn digest(&self) -> [u8; 32] {
        debug_assert!(
            !self.open,
            "a period's register has a digest once it is sealed"
        );
        self.digest
    }
    /// Digest of the immutable catalog this register was admitted under.
    #[must_use]
    pub const fn catalog_digest(&self) -> [u8; 32] {
        self.catalog_digest
    }

    /// Decode stored or external register bytes against their admitting catalog.
    ///
    /// External bytes carry no definitions; the campaign's captured catalog is
    /// the only provenance that can authenticate them, so the caller supplies it.
    /// # Errors
    /// Refuses unsupported/truncated/trailing/noncanonical bytes, a foreign
    /// catalog digest and invalid state.
    pub fn decode_external(
        catalog: &MaterialCatalog,
        bytes: Vec<u8>,
    ) -> Result<Self, MaterialWorldError> {
        Self::decode_canonical(catalog, Cow::Owned(bytes), None)
    }

    /// Decode external bytes using the resolver owned by the destination graph.
    ///
    /// # Errors
    /// Refuses invalid register bytes, catalog, or resolver bindings.
    pub fn decode_external_with_resolver(
        catalog: &MaterialCatalog,
        bytes: Vec<u8>,
        resolver: &StableElementResolver,
    ) -> Result<Self, MaterialWorldError> {
        Self::decode_canonical(catalog, Cow::Owned(bytes), Some(resolver))
    }

    /// This register with its City PD handles resolved by `resolver`, the destination graph's own. The rest
    /// of the register was admitted with it, so only the City PD section is read again.
    ///
    /// # Errors
    /// Refuses a register read from its stored form, a foreign catalog, and a resolver that does not hold the
    /// section's nodes.
    pub fn with_city_pd_resolver(
        mut self,
        catalog: &MaterialCatalog,
        resolver: &StableElementResolver,
    ) -> Result<Self, MaterialWorldError> {
        if !self.class_hours_kept() || self.catalog_digest != catalog.catalog_digest() {
            return Err(MaterialWorldError::Wire);
        }
        let city_pd = {
            let mut sections = self
                .canonical_bytes()
                .get(REGISTER_DOMAIN.len() + 12..)
                .ok_or(MaterialWorldError::Wire)?;
            let _state = take_organizer_section(&mut sections)?;
            let _organizer = take_organizer_section(&mut sections)?;
            let wire = take_organizer_section(&mut sections)?;
            city_pd::decode(
                wire,
                catalog,
                &self.state,
                self.completed_tick,
                Some(resolver),
            )?
        };
        self.city_pd = city_pd;
        Ok(self)
    }

    /// The bytes a committed period binds for this register (PER-412): its canonical bytes, except that the
    /// class layer's ledger frame stands as its reference (`CLASS_HOURS_REFERENCE_DOMAIN`). A register without
    /// the ledger, and one read from its stored form, is its own stored form.
    ///
    /// # Errors
    /// Refuses canonical bytes that do not walk.
    pub fn stored_form(&self) -> Result<Cow<'_, [u8]>, MaterialWorldError> {
        if !self.class_hours_kept() {
            return Ok(Cow::Borrowed(self.canonical_bytes()));
        }
        let Some(reference) = self.class_hours_framed()? else {
            return Ok(Cow::Borrowed(self.canonical_bytes()));
        };
        let bytes = self.canonical_bytes();
        let framed =
            usize::try_from(reference.framed_length).map_err(|_| MaterialWorldError::Arithmetic)?;
        let prefix = bytes
            .get(
                ..bytes
                    .len()
                    .checked_sub(framed)
                    .ok_or(MaterialWorldError::Wire)?,
            )
            .ok_or(MaterialWorldError::Wire)?;
        let body = reference.body();
        let mut stored = bounded_bytes(
            prefix.len() + 8 + body.len(),
            MAX_MATERIAL_WORLD_REGISTER_BYTES,
        )?;
        stored.extend_from_slice(prefix);
        stored.extend_from_slice(
            &u64::try_from(body.len())
                .map_err(|_| MaterialWorldError::Arithmetic)?
                .to_be_bytes(),
        );
        stored.extend_from_slice(&body);
        Ok(Cow::Owned(stored))
    }

    /// The class layer's ledger frame by its length and SHA-256: of the bytes it ends this register with where
    /// the ledger is kept, or as its stored form named it where it is not. `None` without the ledger.
    ///
    /// # Errors
    /// Refuses canonical bytes that do not walk.
    pub fn class_hours_framed(&self) -> Result<Option<ClassHoursReference>, MaterialWorldError> {
        if let Some(reference) = self.class_hours_reference {
            return Ok(Some(reference));
        }
        if self.class_hours.is_none() {
            return Ok(None);
        }
        let bytes = self.canonical_bytes();
        let mut sections = bytes
            .get(REGISTER_DOMAIN.len() + 12..)
            .ok_or(MaterialWorldError::Wire)?;
        for _ in 0..3 {
            take_organizer_section(&mut sections)?;
        }
        let frame = take_trailing_frames(register_version(bytes)?, &mut sections)?
            .class_hours
            .ok_or(MaterialWorldError::Wire)?;
        let framed = frame
            .len()
            .checked_add(8)
            .ok_or(MaterialWorldError::Arithmetic)?;
        let start = bytes
            .len()
            .checked_sub(framed)
            .ok_or(MaterialWorldError::Wire)?;
        ClassHoursReference::of(&bytes[start..]).map(Some)
    }

    /// Whether this register holds its class layer's ledger: false only for one read from its stored form
    /// without it.
    #[must_use]
    pub const fn class_hours_kept(&self) -> bool {
        self.class_hours_reference.is_none()
    }

    /// Admit a register from its stored form (PER-412), for a period that no longer keeps the class layer's
    /// ledger. The register's state and its other sections are admitted as from canonical bytes; the ledger
    /// is absent and its reference kept, and `canonical_bytes` answers the stored form. A register without the
    /// ledger is its own stored form and is admitted as canonical bytes, its digest checked.
    ///
    /// `digest` is the canonical register's digest, which the stored form cannot recompute: the caller
    /// carries it from storage that binds it (the period's world hash). The register can be read but not
    /// followed or bound again (`ClassHoursError::NotKept`).
    ///
    /// # Errors
    /// Refuses what `decode_external_with_resolver` refuses, a version 11 register that ends with its ledger
    /// rather than its reference, and a digest that is not that of the canonical bytes where they are given.
    pub fn decode_stored_form(
        catalog: &MaterialCatalog,
        bytes: Vec<u8>,
        digest: [u8; 32],
        resolver: Option<&StableElementResolver>,
    ) -> Result<Self, MaterialWorldError> {
        Self::decode_wire(catalog, Cow::Owned(bytes), resolver, Some(digest))
    }

    fn decode_canonical(
        catalog: &MaterialCatalog,
        bytes: Cow<'_, [u8]>,
        resolver: Option<&StableElementResolver>,
    ) -> Result<Self, MaterialWorldError> {
        Self::decode_wire(catalog, bytes, resolver, None)
    }

    /// `stored` is `None` for canonical bytes and the carried digest for a stored form.
    fn decode_wire(
        catalog: &MaterialCatalog,
        bytes: Cow<'_, [u8]>,
        resolver: Option<&StableElementResolver>,
        stored: Option<[u8; 32]>,
    ) -> Result<Self, MaterialWorldError> {
        let header = REGISTER_DOMAIN.len() + 12;
        let (version, tick) = register_header(&bytes, header)?;
        let mut sections = bytes.get(header..).ok_or(MaterialWorldError::Wire)?;
        let state_bytes = take_organizer_section(&mut sections)?;
        let organizer_wire = take_organizer_section(&mut sections)?;
        let city_pd_wire = take_organizer_section(&mut sections)?;
        let frames = take_trailing_frames(version, &mut sections)?;
        if (catalog.company_portfolios.is_some() && tick > 0) != frames.company.is_some()
            // Canonical bytes end with the ledger and a stored form of version 11 with its reference.
            || (frames.class_hours_reference.is_some() != (stored.is_some() && version == 11))
        {
            return Err(MaterialWorldError::Wire);
        }
        let class_hours_reference = frames
            .class_hours_reference
            .map(ClassHoursReference::decode)
            .transpose()?;
        let (organizer, public_venue) = decode_organizer_frame(organizer_wire)?;
        let decoded = babylon_material_circuit::decode_material_circuit_state_for_encoding(
            catalog,
            state_bytes,
        )?;
        if tick.checked_add(1).ok_or(MaterialWorldError::Arithmetic)? != decoded.state().period {
            return Err(MaterialWorldError::PeriodMismatch);
        }
        // Serialize the same admitted circuit before validating its bound organizer,
        // without repeating circuit admission or assembling a second outer register.
        let (state, canonical_state) = decoded.into_state_and_canonical_bytes()?;
        let company_portfolios = frames
            .company
            .map(|frame| CompanyPortfolioRegister::decode(catalog, &state, tick, frame))
            .transpose()?;
        let canonical_organizer = encode_bound_organizer(
            catalog,
            tick,
            &state,
            organizer.as_ref(),
            public_venue.as_ref(),
        )?;
        let city_pd = city_pd::decode(city_pd_wire, catalog, &state, tick, resolver)?;
        validate_city_pd_venue(
            city_pd.as_ref(),
            public_venue.as_ref(),
            organizer.as_ref().map(|(config, _, _)| config),
        )?;
        let canonical_city_pd = city_pd::encode(city_pd.as_ref(), catalog, &state, tick, resolver)?;
        let county_review = frames.county.map(county_review::decode).transpose()?;
        if let Some(register) = &county_review {
            county_review::validate_world(register, &state, tick)?;
        }
        let pay_fight = frames
            .pay_fight
            .map(|frame| pay_fight::decode(frame, tick))
            .transpose()?;
        let class_hours = frames.class_hours.map(class_hours::decode).transpose()?;
        let canonical_length = [
            canonical_state.len(),
            canonical_organizer.len(),
            canonical_city_pd.len(),
        ]
        .into_iter()
        .fold(frames.framed_length(header), |count, part| {
            count?.checked_add(part)
        })
        .ok_or(MaterialWorldError::Arithmetic)?;
        if canonical_length > MAX_MATERIAL_WORLD_REGISTER_BYTES {
            return Err(MaterialWorldError::ByteLimit);
        }
        if canonical_state != state_bytes
            || canonical_organizer != organizer_wire
            || canonical_city_pd != city_pd_wire
        {
            return Err(MaterialWorldError::Wire);
        }
        drop(canonical_state);
        drop(canonical_organizer);
        let digest = wire_digest(&bytes, stored, class_hours_reference.is_some())?;
        let canonical_bytes = match bytes {
            Cow::Owned(bytes) => SharedCanonicalBytes::from_vec(bytes),
            Cow::Borrowed(bytes) => SharedCanonicalBytes::from_slice(bytes)?,
        };
        Ok(Self {
            completed_tick: tick,
            state,
            company_portfolios,
            organizer,
            public_venue,
            city_pd,
            county_review,
            pay_fight,
            class_hours,
            class_hours_reference,
            canonical_bytes: RegisterBytes::of(canonical_bytes),
            catalog_digest: catalog.catalog_digest(),
            digest,
            open: false,
        })
    }

    /// Prepare one next-period successor without mutating this register.
    /// The existing material transition executes arrivals, prior commitments,
    /// dispatch and following-period commitments in its governed order.
    /// # Errors
    /// Refuses any circuit or receipt encoding failure without changing this owner.
    pub fn prepare_next(
        &self,
        catalog: &MaterialCatalog,
    ) -> Result<PreparedMaterialWorld, MaterialWorldError> {
        if !self.class_hours_kept() {
            return Err(MaterialWorldError::ClassHours(ClassHoursError::NotKept));
        }
        let transition = babylon_material_circuit::advance_material_circuit(catalog, &self.state)?;
        // No rule reads the classes on this route, so what they remember stands still.
        let class_hours = self.class_hours.clone();
        let mut prepared = self.prepare_transition(
            catalog,
            transition,
            None,
            &[],
            &StateForces::default(),
            None,
            class_hours,
        )?;
        // Nothing else writes to a period on this route.
        prepared.register.seal(catalog, None)?;
        Ok(prepared)
    }

    /// Take the result of the shared closed-period planner on this exact opening. The rest of the period writes to the
    /// world it answers, and then seals it ([`PreparedMaterialWorld::seal`]). `orders` are the orders the close
    /// took (ADR323), whose member shares' dues the meeting reads each share's pay by. `class_hours` is the class
    /// layer's ledger after the close, present exactly where this opening carries one.
    #[allow(
        clippy::too_many_arguments,
        reason = "every input of the close is named once at the one boundary that seals the next register"
    )]
    pub(crate) fn prepare_transition(
        &self,
        catalog: &MaterialCatalog,
        transition: MaterialCircuitTransition,
        commitment: Option<&OrganizerCommitment>,
        venue_sources: &[AdmittedPublicVenueSource],
        forces: &StateForces,
        orders: Option<&PeriodOrders>,
        class_hours: Option<ClassHoursRegister>,
    ) -> Result<PreparedMaterialWorld, MaterialWorldError> {
        if !self.class_hours_kept() {
            return Err(MaterialWorldError::ClassHours(ClassHoursError::NotKept));
        }
        if self.state.period.checked_add(1) != Some(transition.state.period) {
            return Err(MaterialWorldError::PeriodMismatch);
        }
        let receipts = encode_material_receipts(catalog, self.state.period, &transition)?;
        let agency_attendance = transition.agency_attendance.clone();
        let agency_visits = AgencyVisitRows::of(
            self.state.period,
            agency_paid_receipt::from_funding(&agency_attendance)?,
            &transition.wage_accruals,
            &transition.money_transfers,
        );
        let organizer_facts = self
            .organizer_config()
            .map(|config| organizer_workplace_facts(config, catalog, &self.state, &transition))
            .transpose()?;
        let organizer_aid_support = match (self.organizer_config(), self.organizer_state()) {
            (Some(config), Some(organizer)) => organizer_support::facts(
                catalog,
                config,
                organizer,
                commitment,
                &self.state,
                &transition,
            )?,
            (None, None) if commitment.is_none() => Vec::new(),
            _ => return Err(MaterialWorldError::Wire),
        };
        let organizer_collection_fact = match self.organizer_config() {
            Some(config) => organizer_collection::support(
                config,
                commitment,
                &transition.collections,
                &transition.state,
            )?,
            None if transition.collections.is_empty() => None,
            None => return Err(MaterialWorldError::Wire),
        };
        let partner_reports = self.partner_reports(&transition)?;
        let county_labor_facts = self
            .county_review
            .as_ref()
            .map(|register| county_review::labor_facts(register, &transition))
            .transpose()?;
        let sections = self.carried_sections(catalog, &transition, class_hours)?;
        // The close spent the orders the section held; the meeting reads each share's pay by their dues.
        let applied = orders.map_or(&[][..], |orders| orders.share_dues.as_slice());
        let pay_fight_receipts = self
            .pay_fight
            .as_ref()
            .map(|_| PayFightReceipts::of(catalog, &transition, applied))
            .transpose()?;
        let organization_household_pay = match self.organizer_config() {
            Some(config) if config.organization.is_some() => {
                organization_meeting::household_pay(&transition.member_labor_use)?
            }
            _ => Vec::new(),
        };
        let city_pd_office_hours = match self.city_pd.as_ref() {
            Some(pd) => OfficeHours::at_close(&pd.config, &self.state, &transition)?,
            None => None,
        };
        let register = Self::from_candidate(catalog, transition.state, sections)?;
        Ok(PreparedMaterialWorld {
            pay_fight_receipts,
            prior_digest: self.digest,
            register,
            receipt_bytes: receipts,
            organizer_facts,
            organizer_aid_support,
            organizer_collection_fact,
            partner_reports,
            city_pd_paid_opening: super::engagement::paid_bps(self.city_pd.as_ref(), &self.state),
            city_pd_opening: self.city_pd.clone(),
            city_pd_office_hours,
            county_review_opening: self.county_review.clone(),
            county_labor_facts,
            public_venue_opening: self.public_venue.clone(),
            agency_attendance,
            agency_visits,
            venue_sources: venue_sources.to_vec(),
            organization_household_pay,
            forces: *forces,
            landlords: Vec::new(),
            street: None,
            lender: None,
            without_homes: None,
            pay_steps: Vec::new(),
            workplaces: WorkplaceChanges::default(),
        })
    }

    /// What the organizer's partners report of the close, as their agreements let them.
    fn partner_reports(
        &self,
        transition: &MaterialCircuitTransition,
    ) -> Result<Vec<(u64, OrganizerPartnerFacts)>, MaterialWorldError> {
        let Some(config) = self.organizer_config() else {
            return Ok(Vec::new());
        };
        super::organizer_reports::closed(
            config.aid_bindings.iter().map(|binding| {
                (
                    binding.partner.actor_id,
                    FinalDemandPrincipalId::from_bytes(binding.recipient_principal_id),
                    &binding.report_sharing,
                )
            }),
            &self.state,
            self.state.period,
            transition,
        )
    }

    /// The sections the close itself carries to the successor: the company decisions it observed, the pay
    /// fight's book without the orders it spent, and the class layer's ledger after the close, which must be
    /// present exactly where this opening carries one.
    fn carried_sections(
        &self,
        catalog: &MaterialCatalog,
        transition: &MaterialCircuitTransition,
        class_hours: Option<ClassHoursRegister>,
    ) -> Result<RegisterSections, MaterialWorldError> {
        if self.class_hours.is_some() != class_hours.is_some() {
            return Err(MaterialWorldError::Wire);
        }
        let company_portfolios = catalog
            .company_portfolios
            .as_ref()
            .map(|_| CompanyPortfolioRegister::observe(catalog, &self.state, transition))
            .transpose()?;
        // The close spent the orders the section held; it carries the book until the weighings of this close.
        let pay_fight = self
            .pay_fight
            .as_ref()
            .map(|register| PayFightRegister::try_new(register.book().clone(), None))
            .transpose()?;
        Ok(RegisterSections {
            company_portfolios,
            pay_fight,
            class_hours,
            ..RegisterSections::default()
        })
    }
}

/// The register's bytes: the domain of its version, the completed tick, then the state, the
/// organizer and the City PD frames, then the company, county, pay fight and class-hours frames when
/// present. Every frame is length-prefixed. A class-hours frame makes version 11, else a pay fight
/// frame version 10, else a county frame version 9, a company frame alone version 8.
fn register_bytes(
    completed_tick: u64,
    state_bytes: &[u8],
    frames: &[&[u8]; 2],
    trailing: [Option<&[u8]>; 4],
) -> Result<Vec<u8>, MaterialWorldError> {
    let [company, county, pay_fight, class_hours] = trailing;
    let (domain, version) = if class_hours.is_some() {
        (CLASS_HOURS_REGISTER_DOMAIN, 11_u32)
    } else if pay_fight.is_some() {
        (PAY_FIGHT_REGISTER_DOMAIN, 10_u32)
    } else if county.is_some() {
        (COUNTY_REGISTER_DOMAIN, 9_u32)
    } else if company.is_some() {
        (COMPANY_REGISTER_DOMAIN, 8_u32)
    } else {
        (REGISTER_DOMAIN, 7)
    };
    let sections = [
        Some(state_bytes),
        Some(frames[0]),
        Some(frames[1]),
        company,
        county,
        pay_fight,
        class_hours,
    ];
    let mut length = domain
        .len()
        .checked_add(12)
        .ok_or(MaterialWorldError::Arithmetic)?;
    for frame in sections.iter().flatten() {
        length = length
            .checked_add(frame.len())
            .and_then(|total| total.checked_add(8))
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    let mut bytes = bounded_bytes(length, MAX_MATERIAL_WORLD_REGISTER_BYTES)?;
    bytes.extend_from_slice(domain);
    bytes.extend_from_slice(&version.to_be_bytes());
    bytes.extend_from_slice(&completed_tick.to_be_bytes());
    for frame in sections.into_iter().flatten() {
        bytes.extend_from_slice(
            &u64::try_from(frame.len())
                .map_err(|_| MaterialWorldError::Arithmetic)?
                .to_be_bytes(),
        );
        bytes.extend_from_slice(frame);
    }
    Ok(bytes)
}

/// Whether `case` is the case of a call at the workplace the organizer's terms name: no venue
/// record stands behind a case opened from a stoppage, so its source is the stoppage's own
/// identity under the campaign, the site, the unit and the period the call was put.
fn is_stoppage_case(
    city_pd: &CityPdRegister,
    organizer: Option<&OrganizerConfig>,
    case: &CityPdCase,
) -> bool {
    organizer
        .and_then(|config| config.strike)
        .is_some_and(|terms| {
            case.source_receipt_id.is_none()
                && case.case_source_witness_id.is_none()
                && case.source_id
                    == babylon_practice_contract::stoppage_source_id(
                        city_pd.config.campaign_id,
                        &ObservedStoppage {
                            site_id: terms.site_id,
                            unit_id: terms.unit_id,
                            called_period: case.observed_period,
                        },
                    )
        })
}

fn validate_city_pd_venue(
    city_pd: Option<&CityPdRegister>,
    venue: Option<&PublicVenueHistory>,
    organizer: Option<&OrganizerConfig>,
) -> Result<(), MaterialWorldError> {
    let Some(city_pd) = city_pd else {
        return Ok(());
    };
    let venue = venue.ok_or(MaterialWorldError::Wire)?;
    if venue.policy.campaign_id != city_pd.config.campaign_id
        || venue.policy.agency_reader_actor_id != city_pd.config.actor_id
        || venue.policy.source_terms_digest != city_pd.config.policy_source_digest
        || city_pd.state.cases.iter().any(|case| {
            case.public_venue_id != venue.policy.venue_id
                || case.subject_id != venue.policy.workplace_id
        })
    {
        return Err(MaterialWorldError::Wire);
    }
    let mut sources = BTreeSet::new();
    for case in &city_pd.state.cases {
        if !sources.insert(case.source_id) {
            return Err(MaterialWorldError::Wire);
        }
        if case.source_kind == CityPdCaseSource::ObservedStoppage {
            if is_stoppage_case(city_pd, organizer, case) {
                continue;
            }
            return Err(MaterialWorldError::Wire);
        }
        let matches: Vec<_> = venue
            .records
            .iter()
            .filter(|record| {
                record.source_id == case.source_id
                    && record.period == case.observed_period
                    && record.workplace_id == case.subject_id
            })
            .collect();
        let [record] = matches.as_slice() else {
            return Err(MaterialWorldError::Wire);
        };
        match (&case.source_kind, &record.kind) {
            (
                CityPdCaseSource::CapturedPublicRecord,
                PublicVenueRecordKind::AuthoredInitialNotice,
            ) if case.acquired_period == 0
                && case.source_receipt_id.is_none()
                && case.case_source_witness_id.is_none() => {}
            (CityPdCaseSource::ObservedOrganizerReceipt, kind)
                if kind.organizer_receipt_id().is_some()
                    && case.source_receipt_id == kind.organizer_receipt_id()
                    && case.case_source_witness_id.is_some()
                    && case.observed_period < case.acquired_period => {}
            _ => return Err(MaterialWorldError::Wire),
        }
    }
    Ok(())
}

/// Detached exact successor and its immutable material event evidence.
#[derive(Debug, PartialEq, Eq)]
pub struct PreparedMaterialWorld {
    /// The receipts the pay fight's weighings read, present exactly where the opening weighs it.
    pay_fight_receipts: Option<PayFightReceipts>,
    prior_digest: [u8; 32],
    register: MaterialWorldRegister,
    receipt_bytes: Vec<u8>,
    organizer_facts: Option<OrganizerWorkplaceFacts>,
    organizer_aid_support: Vec<OrganizerAidSupport>,
    organizer_collection_fact: Option<OrganizerCollectionFact>,
    partner_reports: Vec<(u64, OrganizerPartnerFacts)>,
    city_pd_opening: Option<CityPdRegister>,
    pub(super) city_pd_office_hours: Option<OfficeHours>,
    /// The share of City PD's payroll the county had paid as the period opened, in basis points: what the offer of the
    /// period's fight was dealt from, before this period's opening pays again.
    city_pd_paid_opening: u16,
    county_review_opening: Option<CountyReviewRegister>,
    county_labor_facts: Option<CountyLaborFacts>,
    public_venue_opening: Option<PublicVenueHistory>,
    agency_attendance: Vec<AgencyObservationFundingReceipt>,
    /// The rows of [`Self::receipt_bytes`] that speak of the agency's visits.
    agency_visits: AgencyVisitRows,
    venue_sources: Vec<AdmittedPublicVenueSource>,
    /// The wages each household's members accrued in the period, where the organizer keeps an organization
    /// book; a membership decision weighs them against dues (PER-401).
    organization_household_pay: Vec<(FinalDemandPrincipalId, i128)>,
    /// The state and federal forces the campaign carries, recomputed at admission and never
    /// stored (ADR347 E.2).
    forces: StateForces,
    /// What the public sees of the county's landlords at this close (ADR430), for the organizer's record.
    landlords: Vec<OrganizerLandlord>,
    /// What the organization can see of its county's street economy at this close (ADR490).
    street: Option<OrganizerStreet>,
    /// The same of the county's home loans (ADR431).
    lender: Option<OrganizerLender>,
    /// The same of its households without a home (ADR432).
    without_homes: Option<OrganizerWithoutHomes>,
    /// Each employer's step of pay at the close (PF4), in site and unit order: what the period's causal
    /// events and its news read. The successor holds the new rates; the steps are no part of its bytes.
    pay_steps: Vec<PayStepReceipt>,
    /// The workplaces the close closed or opened again: what the period's causal events read. The successor
    /// holds who is employed; this is no part of its bytes.
    workplaces: WorkplaceChanges,
}

impl PreparedMaterialWorld {
    /// Hold the close's reading of the county's landlords and its home loans until the organizer's period is resolved.
    pub(crate) fn read_landlords(
        &mut self,
        landlords: Vec<OrganizerLandlord>,
        lender: Option<OrganizerLender>,
        without_homes: OrganizerWithoutHomes,
    ) {
        self.landlords = landlords;
        self.lender = lender;
        self.without_homes = Some(without_homes);
    }

    /// Hold the close's reading of the county's street economy until the organizer's period is resolved.
    pub(crate) fn read_street(&mut self, street: Option<OrganizerStreet>) {
        self.street = street;
    }
    /// How many homes a rent strike takes to win at each landlord it could beat, by the landlord's identity.
    pub(crate) fn count_homes_to_win(&mut self, counts: &BTreeMap<u64, u64>) {
        for row in &mut self.landlords {
            row.homes_to_win = counts.get(&row.landlord).copied();
        }
    }
    /// The candidate with the steps of pay its close's staffing decided.
    #[must_use]
    pub(crate) fn with_pay_steps(mut self, pay_steps: Vec<PayStepReceipt>) -> Self {
        self.pay_steps = pay_steps;
        self
    }
    /// The candidate with the workplaces its close closed or opened again.
    #[must_use]
    pub(crate) fn with_workplace_changes(mut self, workplaces: WorkplaceChanges) -> Self {
        self.workplaces = workplaces;
        self
    }
    /// The workplaces the close closed or opened again (ADR420).
    #[must_use]
    pub const fn workplace_changes(&self) -> &WorkplaceChanges {
        &self.workplaces
    }
    /// Each employer's step of pay at the close (PF4), in site and unit order; empty where no employer moved
    /// its pay.
    #[must_use]
    pub fn pay_steps(&self) -> &[PayStepReceipt] {
        &self.pay_steps
    }
    /// The state and federal forces the State's tree reads this close (ADR347 C.2).
    #[must_use]
    pub const fn forces(&self) -> &StateForces {
        &self.forces
    }
    /// Every optional section of the candidate register. A writer changes the one it owns and
    /// keeps the rest, so no writer can drop another's section.
    pub(crate) fn organizer_collection_fact(&self) -> Option<&OrganizerCollectionFact> {
        self.organizer_collection_fact.as_ref()
    }
    pub(crate) fn organizer_aid_support(&self) -> &[OrganizerAidSupport] {
        &self.organizer_aid_support
    }
    pub(crate) fn organizer_period_time_resources(
        &self,
        config: &OrganizerConfig,
        detentions: &PeriodDetentions,
    ) -> Result<OrganizerPeriodTimeResources, MaterialWorldError> {
        organizer_time::resources(
            &self.register.state,
            config,
            self.register.completed_tick,
            &detentions.quiet_households,
        )
    }

    /// The detentions City PD's opening register puts before the organization this period
    /// (ADR344 R1 and R2), by any force and those that begin in it included, each priced from
    /// its own force's terms (ADR347 C.7).
    ///
    /// # Errors
    /// `CityPd` when the opening register's detention decision cannot be drawn.
    pub(crate) fn organization_period_detentions(
        &self,
        rng: RngSeedContext<'_>,
        config: &OrganizerConfig,
        opening: &OrganizerState,
    ) -> Result<PeriodDetentions, MaterialWorldError> {
        organization_meeting::period_detentions(
            self.city_pd_opening.as_ref(),
            &self.forces,
            rng,
            self.register.completed_tick,
            config,
            opening,
        )
    }

    /// Resolve the organization's meeting, memberships, invitations and liberal acts of this period from the
    /// candidate's closed receipts, after the period's practice resolved (PER-401). A campaign that keeps no
    /// organization book is returned unchanged.
    ///
    /// # Errors
    /// `Organizer` for a refusal of the organization's period; the household time book's bindings.
    /// What the act `choice` of this period can spend from the organization's account. A doctrine declaration
    /// (PER-409): the account's cash after the close where the world weighs the pay fight and holds a business in
    /// the organization's county for the price to pay; nothing otherwise, so every node with a money price
    /// resolves `DoctrineFundsShort`. A filing: the same cash where the county's account can take the fee
    /// (MCL 46.411); nothing otherwise, so it resolves `FilingFeeShort`. The meeting's support of the period pays
    /// from what the act left.
    ///
    /// # Errors
    /// `Wire` for an organization account the book does not hold.
    pub(crate) fn organizer_act_funds(
        &self,
        catalog: &MaterialCatalog,
        config: &OrganizerConfig,
        choice: Option<OrganizerChoice>,
    ) -> Result<i128, MaterialWorldError> {
        if choice.is_some_and(campaign_fee::pays_fee) {
            // The county's period runs after the organizer's, so the candidate holds no county
            // section yet: the county that takes the fee is the one the period opened with.
            return campaign_fee::funds(
                &self.register.state,
                config,
                self.register.pay_fight.as_ref(),
                self.county_review_opening
                    .as_ref()
                    .map(CountyReviewRegister::config),
            );
        }
        doctrine_purchase::funds(
            catalog,
            &self.register.state,
            config,
            self.register.pay_fight.as_ref(),
        )
    }

    /// The county `config`'s organization fights its engagements in, whose household pools the
    /// period's close keeps for the next period's fights (ADR368 and ADR369 as amended
    /// 2026-12-18); see [`super::engagement::engagement_county`].
    #[must_use]
    pub(crate) fn organizer_engagement_county(&self, config: &OrganizerConfig) -> Option<[u8; 5]> {
        super::engagement::engagement_county(&self.register.state, config)
    }

    /// Fight the organization's engagement of this period (Contact): deal the decks from the
    /// opening book, City PD's opening register and the forces, with the members `detentions`
    /// holds kept out, and replay the duel the command sealed.
    ///
    /// # Errors
    ///
    /// `Organizer` when the replay identity cannot key the engagement's dice.
    pub(crate) fn organizer_engagement(
        &self,
        rng: RngSeedContext<'_>,
        config: &OrganizerConfig,
        opening: &OrganizerState,
        detentions: &PeriodDetentions,
        engagement: &OrganizerEngagement,
    ) -> Result<OrganizerEngagementRecord, MaterialWorldError> {
        let offer = super::engagement::offer(
            &self.register.state,
            self.city_pd_opening.as_ref(),
            self.public_venue_opening.as_ref(),
            self.city_pd_paid_opening,
            &self.forces,
            rng,
            self.register.completed_tick,
            config,
            opening,
            &detentions.held_members(),
            engagement.site,
        )?;
        let side = babylon_practice_contract::engagement_against(engagement, opening, offer.state);
        Ok(babylon_practice_contract::fight_engagement(
            engagement,
            &offer.deck,
            &side,
            offer.key,
            offer.period,
        ))
    }

    /// Fight the county's faction where it finds the organizer alone (ADR481): the decks of the period's engagement at
    /// `site`, with the organizer's own card for a hand. None where the deck holds no organizer.
    ///
    /// # Errors
    ///
    /// `Organizer` when the replay identity cannot key the engagement's dice.
    pub(crate) fn organizer_found_alone(
        &self,
        rng: RngSeedContext<'_>,
        config: &OrganizerConfig,
        opening: &OrganizerState,
        detentions: &PeriodDetentions,
        site: u64,
    ) -> Result<Option<OrganizerEngagementRecord>, MaterialWorldError> {
        let offer = super::engagement::offer(
            &self.register.state,
            self.city_pd_opening.as_ref(),
            self.public_venue_opening.as_ref(),
            self.city_pd_paid_opening,
            &self.forces,
            rng,
            self.register.completed_tick,
            config,
            opening,
            &detentions.held_members(),
            site,
        )?;
        Ok(
            babylon_practice_contract::organizer_alone(site, &offer.deck).map(|engagement| {
                babylon_practice_contract::fight_engagement(
                    &engagement,
                    &offer.deck,
                    &offer.state,
                    offer.key,
                    offer.period,
                )
            }),
        )
    }

    pub(crate) fn resolve_organization_meeting(
        &self,
        inputs: &OrganizationPeriod<'_>,
        resolved: ResolvedOrganizerPeriod,
    ) -> Result<ResolvedOrganizerPeriod, MaterialWorldError> {
        let support_funds = organization_meeting::support_funds(
            &self.register.state,
            inputs.config,
            self.register.pay_fight.as_ref(),
        )?;
        organization_meeting::resolve(
            &organization_meeting::ClosedPeriod {
                state: &self.register.state,
                period: self.register.completed_tick,
                pay: &self.organization_household_pay,
                support_funds_micros: support_funds,
                pay_fight: self
                    .pay_fight_receipts
                    .as_ref()
                    .zip(self.register.pay_fight.as_ref()),
            },
            inputs,
            self.register.public_venue().map(|history| &history.policy),
            resolved,
        )
    }

    pub(crate) fn set_organizer_with_household_time(
        &mut self,
        catalog: &MaterialCatalog,
        config: OrganizerConfig,
        mut organizer: OrganizerState,
        mut journal: OrganizerPeriodJournal,
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        organizer.landlords.clone_from(&self.landlords);
        organizer.street.clone_from(&self.street);
        organizer.lender.clone_from(&self.lender);
        organizer.without_homes = self.without_homes;
        let entries = journal.latest().ok_or(MaterialWorldError::Wire)?;
        let uses = organizer_time::uses(
            &config,
            &organizer,
            entries,
            self.register.completed_tick,
            &self.register.state,
        )?;
        babylon_material_circuit::consume_household_contributions(
            catalog,
            &mut self.register.state,
            self.register.completed_tick,
            &uses,
        )?;
        // Contributions debit a separate ledger; the material time partition is
        // still the gross supply actually closed before later political work.
        let entries = journal.periods.last_mut().ok_or(MaterialWorldError::Wire)?;
        for (actor, facts) in
            self.partner_reports
                .drain(..)
                .chain(super::organizer_reports::completed_time(
                    &config,
                    self.register.completed_tick,
                    &self.register.state,
                )?)
        {
            babylon_practice_contract::record_partner_report(
                &config,
                &mut organizer,
                entries,
                actor,
                facts,
            )
            .map_err(MaterialWorldError::Organizer)?;
        }
        self.bind_organizer(catalog, (config, organizer, journal), resolver)
    }

    /// The organizer's section as the period leaves it, with the public desk that stood as the period opened where the
    /// close left none.
    fn bind_organizer(
        &mut self,
        catalog: &MaterialCatalog,
        organizer: (OrganizerConfig, OrganizerState, OrganizerPeriodJournal),
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        self.register.organizer = Some(organizer);
        if self.register.public_venue.is_none() {
            self.register
                .public_venue
                .clone_from(&self.public_venue_opening);
        }
        self.changed(catalog, resolver)
    }

    /// Refuse sections that don't fit the state the period has written so far: those that the period writes after its
    /// close. The company decisions and the class layer's ledger come from the close and wait for [`Self::seal`]. A
    /// register that was sealed is open again.
    fn changed(
        &mut self,
        catalog: &MaterialCatalog,
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        self.register.reopen();
        self.register.bound_bytes(catalog, Some(resolver))?;
        self.register.fight_bytes().map(drop)
    }

    /// The register as the period leaves it now.
    #[cfg(test)]
    pub(super) fn sealed(
        &mut self,
        catalog: &MaterialCatalog,
        resolver: &StableElementResolver,
    ) -> &MaterialWorldRegister {
        self.seal(catalog, resolver)
            .expect("the period's world is whole");
        &self.register
    }

    /// Check the period's whole state and write its register, once nothing in the period changes it any more.
    pub(crate) fn seal(
        &mut self,
        catalog: &MaterialCatalog,
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        self.register.seal(catalog, Some(resolver))
    }

    #[must_use]
    pub fn organizer_workplace_facts(&self) -> Option<&OrganizerWorkplaceFacts> {
        self.organizer_facts.as_ref()
    }

    /// The pay fight's weighings of this close (ADR323), once, where the opening weighs the fight: PF7 for each
    /// workplace struck in it and PF5 for each household where one of the calls of `asks` stands, each of its
    /// funds paying strike pay to its members who stop and each of its dues taken from the next period's pay
    /// (PF3). The section becomes the book after them and the next period's orders. A call whose employer gave
    /// way ends in the organizer's record (PF11), and the organization's book keeps where its whole members are
    /// paid a wage as the next period opens (ADR349 R10). `stood` is the organization's calls as the period opened:
    /// one withdrawn in the period still ends won where its employer gives way at this close (ADR323, the order
    /// inside a period). Returns what the weighings decided.
    ///
    /// # Errors
    /// `Wire` where the opening does not weigh the fight or this close was weighed; `PayFight` for a refusal of
    /// the weighings; the bindings of the other sections.
    pub(crate) fn weigh_pay_fight(
        &mut self,
        catalog: &MaterialCatalog,
        asks: &PayFightAsks,
        stood: &[OrganizerStrikeCall],
        renewing: &[OrganizationContract],
        resolver: &StableElementResolver,
    ) -> Result<PayFightOutcomes, MaterialWorldError> {
        let (Some(receipts), Some(carried)) = (&self.pay_fight_receipts, &self.register.pay_fight)
        else {
            return Err(MaterialWorldError::Wire);
        };
        // The bail the period's meeting paid (PER-385) and the price of the node the period declared (PER-409)
        // are the organization's own payments at the next opening, one row for each payee in key order.
        let bail = organization_meeting::bail_payments(
            self.register.organizer_config(),
            self.register.organizer_journal(),
            self.register.city_pd().map(|pd| &pd.config),
            self.register.completed_tick,
        );
        let purchase = doctrine_purchase::order(
            catalog,
            &self.register.state,
            self.register.organizer_config(),
            self.register.organizer_journal(),
            self.register.completed_tick,
        )?;
        // The fee of the candidacy the period filed (MCL 46.411) is the organization's payment to the county.
        let fee = campaign_fee::order(
            self.register.organizer_config(),
            self.register.organizer_journal(),
            self.register
                .county_review
                .as_ref()
                .map(CountyReviewRegister::config),
            self.register.completed_tick,
        )?;
        // The member shares are read from the roster and this close's staffing (ADR348 R6). A slice a force holds
        // in the next period pays no dues in it (the Director's ruling of 2026-12-16).
        let next_period = self
            .register
            .completed_tick
            .checked_add(1)
            .ok_or(MaterialWorldError::Arithmetic)?;
        let held = match self.register.city_pd().and_then(|pd| pd.detention.as_ref()) {
            Some(record) => city_pd_detention::held_in(record, next_period)?,
            None => BTreeSet::new(),
        };
        let payments = doctrine_purchase::merged(bail.into_iter().chain(purchase).chain(fee))?;
        let (shares, off_the_job) = match (
            self.register.organizer_config(),
            self.register.organizer_state(),
        ) {
            (Some(config), Some(state)) => {
                let (world, crews) = (&self.register.state, receipts.workers.as_slice());
                (
                    pay_fight::member_shares(config, state, world, crews, &held)?,
                    // Keep comes after the period's other payments (ADR505 R3).
                    pay_fight::off_the_job_orders(config, state, world, crews, &payments)?,
                )
            }
            _ => (Vec::new(), Vec::new()),
        };
        let asks = PayFightAsks {
            payments,
            shares,
            off_the_job,
            ..asks.clone()
        };
        let (next, mut outcomes) = pay_fight::weigh(
            carried,
            self.register.completed_tick,
            &self.register.state,
            receipts,
            &asks,
        )?;
        let next = self.with_county_floor(next)?;
        if let Some((config, state, _)) = &mut self.register.organizer {
            outcomes.called_period = state
                .strike_call
                .filter(|_| config.strike.is_some())
                .map(|call| call.called_period);
            outcomes.ended = pay_fight::end_won_calls(
                config,
                state,
                stood,
                carried.book(),
                self.register.completed_tick,
                &outcomes.gave_way,
            )?;
            // The contracts' dates fall at the close (ADR323, the order inside a period): one whose last period has
            // passed with nobody asking is renewed as it stands (PF11).
            pay_fight::renew_contracts(state, renewing)?;
            // Where the whole members are paid as the next period opens, after the meeting (ADR349 R10).
            let places = pay_fight::whole_member_workplaces(config, state, &self.register.state)?;
            if let Some(book) = state.organization.as_mut() {
                book.whole_member_workplaces = places;
            }
        }
        self.register.pay_fight = Some(next);
        self.changed(catalog, resolver)?;
        self.pay_fight_receipts = None;
        Ok(outcomes)
    }

    pub(crate) fn set_organizer(
        &mut self,
        catalog: &MaterialCatalog,
        config: OrganizerConfig,
        mut state: OrganizerState,
        journal: OrganizerPeriodJournal,
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        state.landlords.clone_from(&self.landlords);
        state.street.clone_from(&self.street);
        state.lender.clone_from(&self.lender);
        state.without_homes = self.without_homes;
        self.bind_organizer(catalog, (config, state, journal), resolver)
    }
    pub(crate) fn city_pd_opening(&self) -> Option<&CityPdRegister> {
        self.city_pd_opening.as_ref()
    }
    /// The labor and tax facts of this close, present exactly when the opening register carried
    /// a county review section.
    #[must_use]
    pub const fn county_labor_facts(&self) -> Option<&CountyLaborFacts> {
        self.county_labor_facts.as_ref()
    }
    /// The county's section as the period opened.
    pub(crate) const fn county_review_opening(&self) -> Option<&CountyReviewRegister> {
        self.county_review_opening.as_ref()
    }
    /// Write the county's next section and, when a session was held, its support lines and the
    /// hours it charged, and the hours a count's `votes` took.
    ///
    /// The household support rows of the configured groups are replaced by the session's lines at
    /// priority 1: a group with no line has no row, because every amount must be above zero. No
    /// other row of the state changes. Each charge is one use of the group's household hours under
    /// the county's actor. A period with no session and no vote writes neither.
    pub(crate) fn set_county_review(
        &mut self,
        catalog: &MaterialCatalog,
        next: CountyReviewState,
        session: Option<&SessionOutcome>,
        votes: &[HourCharge],
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        let config = self
            .county_review_opening
            .as_ref()
            .ok_or(CountyReviewRegisterError::Economy)?
            .config()
            .clone();
        let period = self.register.completed_tick;
        let state = &mut self.register.state;
        let mut uses = Vec::new();
        if let Some(held) = session {
            county_review::write_support_lines(
                &config,
                state,
                &held.record.lines,
                &held.record.collective_lines,
            )?;
            uses = county_review::hour_uses(&config, period, &held.hour_charges)?;
        }
        // A count's votes take their groups' hours as the session's do (ADR364, design B.3).
        uses.extend(super::county_government::vote_uses(&config, period, votes)?);
        if !uses.is_empty() {
            babylon_material_circuit::consume_household_contributions(
                catalog, state, period, &uses,
            )?;
        }
        let account = PublicAccountId::from_bytes(config.public_account_id);
        let opens = period
            .checked_add(1)
            .ok_or(CountyReviewRegisterError::Arithmetic)?;
        // A county pay floor in force at the next opening raises the grant of each workplace it lifts, before
        // the cap is held to the rows; the weighings of this close write the rates (ADR364, design D.2).
        if let Some(floor) =
            county_law::floor_in_force(next.government.as_ref(), config.county, opens)?
        {
            let lifts = county_law::floor_lifts(account, floor, state)?;
            if !lifts.is_empty() && self.register.pay_fight.is_none() {
                return Err(CountyReviewRegisterError::PayFloorWithoutOrders.into());
            }
            county_law::raise_grants(account, &lifts, state)?;
        }
        county_review::hold_cap_to_lines(&config, catalog, state)?;
        // The county's choice of order when short (ADR362 R6): its session runs after City PD's turn, so it
        // reads the threat City PD documented in the period that closed. A row of the county's law in force at
        // the next opening sets the order in its place, and the county's own rule is not called (design D.6).
        let threat =
            self.register.city_pd.as_ref().map(|pd| {
                PerceivedThreat::from_city_pd(&pd.state.cases, pd.known_members(), period)
            });
        let ordered = county_law::order_in_force(next.government.as_ref(), opens)?;
        county_law::hold_debt_order(account, ordered, threat, state)?;
        // The county's lines stand in the state's own order for whoever reads it next. The seal checks them.
        babylon_material_circuit::sort_circuit_state(state);
        self.register.county_review = Some(CountyReviewRegister::try_new(config, next)?);
        self.changed(catalog, resolver)
    }
    /// The weighed section with the county pay floor's rate orders for the next opening (ADR364, design D.2):
    /// the floor in force then lifts the rows the county's step raised the grants of, from the same closed
    /// state. A world whose county keeps no floor keeps the section as weighed.
    fn with_county_floor(
        &self,
        weighed: PayFightRegister,
    ) -> Result<PayFightRegister, MaterialWorldError> {
        let Some(county) = self.register.county_review.as_ref() else {
            return Ok(weighed);
        };
        let opens = self
            .register
            .completed_tick
            .checked_add(1)
            .ok_or(CountyReviewRegisterError::Arithmetic)?;
        let Some(floor) = county_law::floor_in_force(
            county.state().government.as_ref(),
            county.config().county,
            opens,
        )?
        else {
            return Ok(weighed);
        };
        let account = PublicAccountId::from_bytes(county.config().public_account_id);
        let lifts = county_law::floor_lifts(account, floor, &self.register.state)?;
        let orders = county_law::floor_orders(weighed.orders().cloned(), &lifts, floor, opens)?;
        PayFightRegister::try_new(weighed.book().clone(), orders)
    }
    pub(crate) fn set_public_venue(
        &mut self,
        catalog: &MaterialCatalog,
        venue: PublicVenueHistory,
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        self.register.public_venue = Some(venue);
        self.changed(catalog, resolver)
    }
    pub(crate) fn agency_attendance(&self) -> &[AgencyObservationFundingReceipt] {
        &self.agency_attendance
    }
    pub(crate) fn agency_visits(&self) -> &AgencyVisitRows {
        &self.agency_visits
    }
    pub(crate) fn venue_sources(&self) -> &[AdmittedPublicVenueSource] {
        &self.venue_sources
    }
    pub(crate) fn add_venue_source(&mut self, source: AdmittedPublicVenueSource) {
        self.venue_sources.push(source);
    }
    pub(crate) fn set_city_pd(
        &mut self,
        catalog: &MaterialCatalog,
        city_pd: CityPdRegister,
        resolver: &StableElementResolver,
    ) -> Result<(), MaterialWorldError> {
        self.register.city_pd = Some(city_pd);
        self.changed(catalog, resolver)
    }
    #[must_use]
    pub const fn prior_digest(&self) -> [u8; 32] {
        self.prior_digest
    }
    #[must_use]
    pub const fn register(&self) -> &MaterialWorldRegister {
        &self.register
    }
    /// The period's encoded receipts; empty once they are let go of.
    #[must_use]
    pub fn receipt_bytes(&self) -> &[u8] {
        &self.receipt_bytes
    }
    pub(crate) fn let_go_of_receipt_bytes(&mut self) {
        self.receipt_bytes = Vec::new();
    }
    pub(crate) fn let_go_of_register_bytes(&mut self) -> Result<(), MaterialWorldError> {
        self.register.let_go_of_canonical_bytes()
    }
    #[must_use]
    pub(crate) fn into_parts(self) -> (MaterialWorldRegister, Vec<AdmittedPublicVenueSource>) {
        (self.register, self.venue_sources)
    }
}

pub(crate) fn encode_bound_organizer(
    catalog: &MaterialCatalog,
    completed_tick: u64,
    circuit: &MaterialCircuitState,
    organizer: Option<&(OrganizerConfig, OrganizerState, OrganizerPeriodJournal)>,
    public_venue: Option<&PublicVenueHistory>,
) -> Result<Vec<u8>, MaterialWorldError> {
    let Some((config, state, journal)) = organizer else {
        if public_venue.is_some() {
            return Err(MaterialWorldError::Wire);
        }
        return Ok(vec![0]);
    };
    super::organizer_reports::validate_scopes(catalog, config)?;
    organizer_collection::validate_binding(catalog, config, circuit)?;
    organizer_collection::current(config, state, journal, circuit, completed_tick)?;
    organizer_support::validate_pending_freight(circuit, state)?;
    babylon_practice_contract::validate_organizer_journal(config, state, journal)?;
    if state.period != completed_tick {
        return Err(MaterialWorldError::PeriodMismatch);
    }
    let mut result = vec![1];
    for bytes in [
        babylon_practice_contract::encode_organizer_config(config)?,
        babylon_practice_contract::encode_organizer_state(state)?,
        babylon_practice_contract::encode_organizer_journal(config, journal)?,
    ] {
        result.extend_from_slice(
            &u64::try_from(bytes.len())
                .map_err(|_| MaterialWorldError::ByteLimit)?
                .to_be_bytes(),
        );
        result.extend_from_slice(&bytes);
    }
    let venue_bytes = if let Some(venue) = public_venue {
        venue.validate().map_err(|_| MaterialWorldError::Wire)?;
        let policy = &venue.policy;
        if policy.campaign_id != config.campaign_id
            || policy.workplace_id != config.workplace_id
            || policy.controlled_actor_id != config.controlled_actor_id
            || policy.committee_actor_id != config.workplace_partner.actor_id
            || policy.committee_authority_id != config.workplace_partner.authority_id
            || policy.organizer_content_digest != config.content_digest
            || venue
                .records
                .iter()
                .any(|record| record.period > completed_tick)
        {
            return Err(MaterialWorldError::Wire);
        }
        let mut value = vec![1];
        value.extend_from_slice(
            &babylon_practice_contract::encode_public_venue_history(venue)
                .map_err(|_| MaterialWorldError::Wire)?,
        );
        value
    } else {
        vec![0]
    };
    result.extend_from_slice(
        &u64::try_from(venue_bytes.len())
            .map_err(|_| MaterialWorldError::ByteLimit)?
            .to_be_bytes(),
    );
    result.extend_from_slice(&venue_bytes);
    Ok(result)
}

fn decode_organizer_frame(bytes: &[u8]) -> Result<DecodedOrganizerFrame, MaterialWorldError> {
    let mut remaining = bytes;
    match remaining.split_first() {
        Some((0, [])) => Ok((None, None)),
        Some((1, tail)) => {
            remaining = tail;
            let config = babylon_practice_contract::decode_organizer_config(
                take_organizer_section(&mut remaining)?,
            )?;
            let state = babylon_practice_contract::decode_organizer_state(take_organizer_section(
                &mut remaining,
            )?)?;
            let journal = babylon_practice_contract::decode_organizer_journal(
                &config,
                take_organizer_section(&mut remaining)?,
            )?;
            let venue_wire = take_organizer_section(&mut remaining)?;
            let public_venue = match venue_wire.split_first() {
                Some((0, [])) => None,
                Some((1, data)) => Some(
                    babylon_practice_contract::decode_public_venue_history(data)
                        .map_err(|_| MaterialWorldError::Wire)?,
                ),
                _ => return Err(MaterialWorldError::Wire),
            };
            if !remaining.is_empty() {
                return Err(MaterialWorldError::Wire);
            }
            Ok((Some((config, state, journal)), public_venue))
        }
        _ => Err(MaterialWorldError::Wire),
    }
}

pub(crate) fn take_organizer_section<'a>(
    remaining: &mut &'a [u8],
) -> Result<&'a [u8], MaterialWorldError> {
    let prefix = remaining.get(..8).ok_or(MaterialWorldError::Wire)?;
    let length = usize::try_from(u64::from_be_bytes(
        prefix.try_into().map_err(|_| MaterialWorldError::Wire)?,
    ))
    .map_err(|_| MaterialWorldError::ByteLimit)?;
    let end = 8_usize
        .checked_add(length)
        .ok_or(MaterialWorldError::ByteLimit)?;
    let section = remaining.get(8..end).ok_or(MaterialWorldError::Wire)?;
    *remaining = remaining.get(end..).ok_or(MaterialWorldError::Wire)?;
    Ok(section)
}

pub(crate) fn organizer_workplace_facts(
    config: &OrganizerConfig,
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    transition: &MaterialCircuitTransition,
) -> Result<OrganizerWorkplaceFacts, MaterialWorldError> {
    let process_id = babylon_material_circuit::ProcessId::from_bytes(config.workplace_process_id);
    let output = catalog
        .process_outputs
        .iter()
        .find(|row| row.process_id == process_id)
        .ok_or(MaterialWorldError::Wire)?;
    let produced_batches = transition
        .production
        .iter()
        .find(|row| row.process_id == process_id)
        .map_or(0, |receipt| receipt.produced_batches);
    // The hours of a batch at the step the process stood at through the period (PER-388).
    let labor = babylon_material_circuit::technique::labour(catalog, opening, process_id)
        .map_err(|error| match error {
            babylon_material_circuit::MaterialCircuitError::Arithmetic => {
                MaterialWorldError::Arithmetic
            }
            _ => MaterialWorldError::Wire,
        })?
        .ok_or(MaterialWorldError::Wire)?;
    let (maintenance_enabled_batches, maintenance_consumed_batches, maintenance_expired_batches) =
        match (
            &catalog.maintenance_binding,
            &opening.maintenance_service,
            &transition.maintenance,
        ) {
            (None, None, None) => (0, 0, 0),
            (Some(binding), Some(service), Some(receipt))
                if receipt.binding == *binding
                    && service.period == opening.period
                    && receipt.period == opening.period
                    && receipt.opening_service_batches == service.available_batches =>
            {
                if binding.consumer_process_id == process_id {
                    (
                        receipt.opening_service_batches,
                        receipt.consumed_service_batches,
                        receipt.expired_service_batches,
                    )
                } else {
                    (0, 0, 0)
                }
            }
            _ => return Err(MaterialWorldError::Wire),
        };
    let mass = catalog
        .commodities
        .iter()
        .find(|row| row.good_id == output.good_id && row.unit_id == output.unit_id)
        .ok_or(MaterialWorldError::Wire)?;
    let produced_units = produced_batches
        .checked_mul(output.quantity_per_batch)
        .ok_or(MaterialWorldError::Arithmetic)?;
    let output_grams = u128::from(produced_units)
        .checked_mul(u128::from(
            catalog
                .grams_per_unit(mass.good_id, mass.unit_id)
                .map_err(|_| MaterialWorldError::Wire)?,
        ))
        .ok_or(MaterialWorldError::Arithmetic)?;
    if output_grams % 1_000 != 0 {
        // The current report promises exact whole kilograms; never round away goods.
        return Err(MaterialWorldError::Wire);
    }
    let output_kg =
        u64::try_from(output_grams / 1_000).map_err(|_| MaterialWorldError::Arithmetic)?;
    Ok(OrganizerWorkplaceFacts {
        period: opening.period,
        workplace_id: config.workplace_id,
        performed_labor_hours: produced_batches
            .checked_mul(labor.quantity_per_batch)
            .ok_or(MaterialWorldError::Arithmetic)?,
        output_kg,
        maintenance_enabled_batches,
        maintenance_consumed_batches,
        maintenance_expired_batches,
    })
}

/// Successor nominal identity, binding both the graph world's identity and material state.
#[must_use]
pub fn nominal_material_world_hash(
    graph_world_hash: [u8; 32],
    register: &MaterialWorldRegister,
) -> [u8; 32] {
    nominal_material_world_hash_from_register_digest(graph_world_hash, register.digest)
}

/// Compose identity from the digest of the entire original canonical register.
/// A digest alone does not authenticate that register or its committed envelope.
#[must_use]
pub fn nominal_material_world_hash_from_register_digest(
    graph_world_hash: [u8; 32],
    register_digest: [u8; 32],
) -> [u8; 32] {
    let mut bytes = [0_u8; NOMINAL_DOMAIN.len() + 68];
    let domain = NOMINAL_DOMAIN.len();
    bytes[..domain].copy_from_slice(NOMINAL_DOMAIN);
    bytes[domain..domain + 4].copy_from_slice(&3_u32.to_be_bytes());
    bytes[domain + 4..domain + 36].copy_from_slice(&graph_world_hash);
    bytes[domain + 36..domain + 68].copy_from_slice(&register_digest);
    content_digest::sha256_of(&bytes[..domain + 68])
}

pub(crate) fn bounded_bytes(length: usize, maximum: usize) -> Result<Vec<u8>, MaterialWorldError> {
    if length > maximum {
        return Err(MaterialWorldError::ByteLimit);
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| MaterialWorldError::Allocation)?;
    Ok(bytes)
}

/// Family 19, service receipts: the stored record's bound, kept at the figure the engine's
/// `MAX_SERVICE_RECEIPTS_PER_PERIOD` had before it was raised. The stored bounds are ruled when the register
/// learns the market's receipts; the engine's larger bound on a period's receipts does not move them.
const STORED_SERVICE_RECEIPTS_PER_PERIOD: usize = 196_608;
/// Family 38, company basis movements: the stored record's bound, kept at the figure the engine's
/// `MAX_COMPANY_BASIS_MOVEMENTS` had before it was raised, for the same reason.
const STORED_COMPANY_BASIS_MOVEMENTS: usize = 1_769_472;

/// Family 30, equipment wear: a period stores one receipt for each installed cohort it wore, so the family takes
/// the cohorts' bound.
///
/// Canonical collection limit for an admitted zero-based receipt family.
/// Callers must first require `index < RECEIPT_FAMILY_COUNT`.
#[must_use]
pub const fn receipt_row_limit(index: usize) -> usize {
    match index {
        6 => babylon_material_circuit::MAX_HANDLING_RECEIPTS_PER_PERIOD,
        10 => babylon_material_circuit::MAX_MONEY_TRANSFERS_PER_PERIOD,
        19 => STORED_SERVICE_RECEIPTS_PER_PERIOD,
        30 => babylon_material_circuit::MAX_INSTALLED_EQUIPMENT_COHORTS,
        11 | 27 | 28 | 40 => babylon_material_circuit::MAX_STAFFING_MEMBERS,
        // One receipt a restocking order: a buyer orders over its rows, and over its ways beside them.
        15 => babylon_material_circuit::MAX_SUPPLIER_ROUTES,
        18 | 24 => babylon_material_circuit::MAX_MONETARY_ACCOUNTS,
        25 | 37 => babylon_material_circuit::MAX_OWNERSHIP_CLAIMS,
        34 => babylon_material_circuit::MAX_AID_RECEIPTS_PER_PERIOD,
        38 => STORED_COMPANY_BASIS_MOVEMENTS,
        35 => 1,
        36 => babylon_material_circuit::MAX_AGENCY_ATTENDANCE_PER_PERIOD,
        _ => babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS,
    }
}

pub(crate) fn encode_handling_receipts(
    rows: &[babylon_material_circuit::MerchantHandlingReceipt],
    bytes: &mut Vec<u8>,
) -> Result<(), MaterialWorldError> {
    use babylon_material_circuit::OutboundOrderId;
    for row in rows {
        bytes.extend_from_slice(&row.site_id.as_bytes());
        let (tag, id) = match row.order {
            OutboundOrderId::Delivery(id) => (1, id),
            OutboundOrderId::LocalFinalDemand(id) => (2, id),
            OutboundOrderId::Service(_) => return Err(MaterialWorldError::Wire),
        };
        bytes.push(tag);
        bytes.extend_from_slice(&id.as_bytes());
        for quantity in [
            row.feasible_quantity,
            row.handled_quantity,
            row.needed_hours,
            row.used_hours,
        ] {
            bytes.extend_from_slice(&quantity.to_be_bytes());
        }
    }
    Ok(())
}

macro_rules! encode_receipt_family_rows {
    ($tag:expr, $source:expr, $agency_paid:expr, $tick:expr, $bytes:expr) => {
        match $tag {
            0 => {
                for row in &$source.production {
                    $bytes.extend_from_slice(&row.process_id.as_bytes());
                    $bytes.extend_from_slice(&row.site_id.as_bytes());
                    $bytes.extend_from_slice(&row.planned_batches.to_be_bytes());
                    $bytes.extend_from_slice(&row.produced_batches.to_be_bytes());
                }
            }
            1 => {
                for row in &$source.dispatches {
                    $bytes.extend_from_slice(&row.lot_id.as_bytes());
                    $bytes.extend_from_slice(&row.order_id.as_bytes());
                    $bytes.extend_from_slice(&row.route_id.as_bytes());
                    $bytes.extend_from_slice(&row.quantity.to_be_bytes());
                    $bytes.extend_from_slice(&row.final_arrival_period.to_be_bytes());
                }
            }
            2 => {
                for row in &$source.losses {
                    $bytes.extend_from_slice(&row.lot_id.as_bytes());
                    $bytes.extend_from_slice(&row.order_id.as_bytes());
                    $bytes.extend_from_slice(&row.route_id.as_bytes());
                    $bytes.extend_from_slice(&row.stage_index.to_be_bytes());
                    $bytes.extend_from_slice(&row.quantity.to_be_bytes());
                }
            }
            3 => {
                for row in &$source.arrivals {
                    $bytes.extend_from_slice(&row.order_id.as_bytes());
                    $bytes.extend_from_slice(&row.quantity.to_be_bytes());
                }
            }
            4 => {
                for row in &$source.deliveries {
                    $bytes.extend_from_slice(&row.order_id.as_bytes());
                    $bytes.extend_from_slice(&row.quantity.to_be_bytes());
                }
            }
            5 => {
                for row in &$source.realizations {
                    $bytes.extend_from_slice(&row.order_id.as_bytes());
                    $bytes.extend_from_slice(&row.quantity.to_be_bytes());
                }
            }
            6 => encode_handling_receipts(&$source.handling, &mut $bytes)?,
            7 => {
                for row in &$source.local_fulfillments {
                    $bytes.extend_from_slice(&row.order_id.as_bytes());
                    $bytes.extend_from_slice(&row.retailer_site_id.as_bytes());
                    $bytes.extend_from_slice(&row.demand_principal_id.as_bytes());
                    $bytes.extend_from_slice(&row.good_id.as_bytes());
                    $bytes.extend_from_slice(&row.unit_id.as_bytes());
                    $bytes.extend_from_slice(&row.quantity.to_be_bytes());
                }
            }
            8 => {
                for row in &$source.local_transfers {
                    $bytes.extend_from_slice(&row.order_id.as_bytes());
                    $bytes.extend_from_slice(&row.supplier_site_id.as_bytes());
                    $bytes.extend_from_slice(&row.buyer_site_id.as_bytes());
                    $bytes.extend_from_slice(&row.good_id.as_bytes());
                    $bytes.extend_from_slice(&row.unit_id.as_bytes());
                    $bytes.extend_from_slice(&row.quantity.to_be_bytes());
                }
            }
            9 => {
                if let Some(row) = &$source.maintenance {
                    maintenance_receipt::encode(row, $tick, &mut $bytes)?;
                }
            }
            10 => {
                for row in &$source.money_transfers {
                    monetary_receipt::encode_transfer(row, &mut $bytes)?;
                }
            }
            11 => {
                for row in &$source.wage_accruals {
                    monetary_receipt::encode_accrual(row, $tick, &mut $bytes)?;
                }
            }
            12 => {
                for row in &$source.labor_use {
                    monetary_receipt::encode_labor(row, $tick, &mut $bytes)?;
                }
            }
            13 => {
                for row in &$source.household_demand {
                    recurring_receipt::encode_demand(row, $tick, &mut $bytes)?;
                }
            }
            14 => {
                for row in &$source.household_consumption {
                    recurring_receipt::encode_consumption(row, $tick, &mut $bytes)?;
                }
            }
            15 => {
                for row in &$source.procurement {
                    recurring_receipt::encode_procurement(row, $tick, &mut $bytes)?;
                }
            }
            16 => {
                for row in &$source.production_plans {
                    recurring_receipt::encode_plan(row, $tick, &mut $bytes)?;
                }
            }
            17 => {
                for row in &$source.prices {
                    recurring_receipt::encode_price(row, $tick, &mut $bytes)?;
                }
            }
            18 => income_receipt::encode(&$source.income, $tick, &mut $bytes)?,
            19 => service_receipt::encode_performance(
                &$source.service_performance,
                $tick,
                &mut $bytes,
            )?,
            20 => {
                service_receipt::encode_households(&$source.household_services, $tick, &mut $bytes)?
            }
            21 => service_receipt::encode_markets(&$source.service_markets, $tick, &mut $bytes)?,
            22 => service_receipt::encode_outputs(&$source.service_outputs, $tick, &mut $bytes)?,
            23 => financial_receipt::encode_public_budgets(
                &$source.public_budgets,
                $tick,
                &mut $bytes,
            )?,
            24 => financial_receipt::encode_taxes(&$source.taxes, $tick, &mut $bytes)?,
            25 => {
                financial_receipt::encode_distributions(&$source.distributions, $tick, &mut $bytes)?
            }
            26 => {
                financial_receipt::encode_contributions(&$source.contributions, $tick, &mut $bytes)?
            }
            27 => {
                for row in &$source.staffing_members {
                    workforce_receipt::encode_staffing(row, $tick, &mut $bytes)?;
                }
            }
            28 => {
                for row in &$source.member_labor_use {
                    workforce_receipt::encode_attendance(row, $tick, &mut $bytes)?;
                }
            }
            29 => {
                equipment_receipt::encode_installation(&$source.installation, $tick, &mut $bytes)?;
            }
            30 => equipment_receipt::encode_wear(&$source.equipment_wear, $tick, &mut $bytes)?,
            31 => equipment_receipt::encode_investment(&$source.investment, $tick, &mut $bytes)?,
            32 => {
                installation_decision::encode(&$source.installation_decisions, $tick, &mut $bytes)?;
            }
            33 => household_time_receipt::encode(&$source.household_time, $tick, &mut $bytes)?,
            34 => aid_receipt::encode(&$source.aid, $tick, &mut $bytes)?,
            35 => collection_receipt::encode(&$source.collections, $tick, &mut $bytes)?,
            36 => agency_paid_receipt::encode($agency_paid, &mut $bytes),
            37 => financial_receipt::encode_companies(
                &$source.company_distributions,
                $tick,
                &mut $bytes,
            )?,
            38 => super::basis_receipt::encode(&$source.company_basis, &mut $bytes)?,
            39 => {
                super::lifecycle_receipt::encode(&$source.household_lifecycle, $tick, &mut $bytes)?
            }
            40 => super::lifecycle_receipt::encode_attrition(
                &$source.resident_workforce_attrition,
                &mut $bytes,
            ),
            41 => opening_receipt::encode_markets(&$source.market_clearings, $tick, &mut $bytes)?,
            42 => opening_receipt::encode_wants(&$source.household_wants, $tick, &mut $bytes)?,
            43 => opening_receipt::encode_tiers(&$source.household_tiers, $tick, &mut $bytes)?,
            44 => opening_receipt::encode_programs(&$source.public_programs, $tick, &mut $bytes)?,
            45 => adjustment_receipt::encode(&$source.adjustments, $tick, &mut $bytes)?,
            46 => super::order_receipt::encode(
                &super::order_receipt::withheld_of(&$source.orders)?,
                $tick,
                &mut $bytes,
            )?,
            47 => super::order_receipt::encode_rates(
                &super::order_receipt::rates_of(&$source.orders),
                $tick,
                &mut $bytes,
            )?,
            48 => super::order_receipt::encode_fund_payments(
                &super::order_receipt::fund_payments_of(&$source.orders),
                $tick,
                &mut $bytes,
            )?,
            49 => super::order_receipt::encode_wage_shares(
                &super::order_receipt::wage_shares_of(&$source.orders),
                $tick,
                &mut $bytes,
            )?,
            50 => super::order_receipt::encode_organization_payments(
                &super::order_receipt::organization_payments_of(&$source.orders),
                $tick,
                &mut $bytes,
            )?,
            51 => super::order_receipt::encode_common_harvests(
                &babylon_material_circuit::common_harvests_of(&$source.orders),
                $tick,
                &mut $bytes,
            )?,
            52 => super::order_receipt::encode_off_the_job(
                &babylon_material_circuit::off_the_job_of(&$source.orders),
                $tick,
                &mut $bytes,
            )?,
            _ => unreachable!("the material receipt family tags are closed"),
        }
    };
}

/// Whether the transition comes from a world whose records format 22 cannot carry: a catalog with a market
/// policy, or a state with the public-program extension. Such a world writes format 23 in every period.
fn writes_opening_records(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
) -> bool {
    catalog.market_clearing.is_some() || transition.state.has_public_program_extension()
}

fn company_receipt_format(
    catalog: &MaterialCatalog,
    transition: &MaterialCircuitTransition,
) -> Result<MaterialReceiptFormat, MaterialWorldError> {
    let opening = writes_opening_records(catalog, transition);
    // Formats 20 to 22 carry no program, market, want, tier or adjustment row; a world that writes them
    // and has one is refused, as it always was.
    let has_opening_rows = !transition.public_programs.is_empty()
        || !transition.market_clearings.is_empty()
        || !transition.household_wants.is_empty()
        || !transition.household_tiers.is_empty()
        || !transition.adjustments.is_empty();
    if has_opening_rows && !opening {
        return Err(MaterialWorldError::Wire);
    }
    // Only format 24 carries what the orders of a period did (ADR323), and only hours withheld, rates set,
    // payments from a fund and shares of wages, in a world that writes the opening's records.
    let orders = !transition.orders.is_empty();
    if orders {
        if !opening {
            return Err(MaterialWorldError::Wire);
        }
        super::order_receipt::withheld_of(&transition.orders)?;
    }
    let lifecycle = super::lifecycle_receipt::validate_close(
        &transition.state,
        &transition.household_lifecycle,
    )?;
    let company = lifecycle || !catalog.company_payouts.is_empty();
    let format = if orders {
        MaterialReceiptFormat::Orders
    } else if opening {
        MaterialReceiptFormat::OpeningRecords
    } else if lifecycle {
        MaterialReceiptFormat::HouseholdLifecycle
    } else if company {
        MaterialReceiptFormat::Company
    } else {
        MaterialReceiptFormat::Site
    };
    let expected_claims = catalog.company_payouts.iter().flat_map(|c| {
        c.claims
            .iter()
            .map(move |&(owner, weight)| (c.company, owner, weight))
    });
    if !expected_claims.eq(transition
        .company_distributions
        .iter()
        .map(|r| (r.company, r.beneficiary, r.weight)))
    {
        return Err(MaterialWorldError::Wire);
    }
    if company {
        // Advances are paid only where the catalog asks for them beside equipment paid at delivery.
        let advances = catalog
            .market_clearing
            .as_ref()
            .filter(|policy| policy.equipment_advance_at_order && policy.equipment_paid_at_delivery)
            .map(|_| equipment_receipt::advances(&transition.investment));
        let advances = equipment_receipt::with_returns(
            advances,
            &transition.adjustments,
            &transition.money_transfers,
        )?;
        super::basis_receipt::validate(
            &transition.company_basis,
            &transition.income,
            &transition.money_transfers,
            advances.as_ref(),
        )?;
    } else if !transition.company_basis.is_empty() {
        return Err(MaterialWorldError::Wire);
    }
    Ok(format)
}

/// The families of format 23 and the families their rows explain.
struct OpeningRecords<'a> {
    markets: &'a [MarketClearingReceipt],
    wants: &'a [HouseholdWantReceipt],
    tiers: &'a [HouseholdTierReceipt],
    programs: &'a [PublicProgramReceipt],
    adjustments: &'a [AdjustmentReceipt],
    members: &'a [StaffingMemberReceipt],
    prices: &'a [PriceReceipt],
    service_markets: &'a [ServiceMarketReceipt],
    demand: &'a [HouseholdDemandReceipt],
    investment: &'a [InvestmentReceipt],
    money: &'a [MoneyTransferReceipt],
    /// When the money of an equipment order leaves its buyer.
    payment: EquipmentPayment,
    /// Whether an account's product may have several sellers (the opening's shares).
    several_sellers: bool,
    /// Whether the world has a market policy: its providers plan what their buyers could pay for.
    priced: bool,
}

impl<'a> OpeningRecords<'a> {
    /// The rows of a transition, under the rules its catalog's market policy asks for.
    fn of_transition(catalog: &MaterialCatalog, transition: &'a MaterialCircuitTransition) -> Self {
        let policy = catalog.market_clearing.as_ref();
        Self {
            markets: &transition.market_clearings,
            wants: &transition.household_wants,
            tiers: &transition.household_tiers,
            programs: &transition.public_programs,
            adjustments: &transition.adjustments,
            members: &transition.staffing_members,
            prices: &transition.prices,
            service_markets: &transition.service_markets,
            demand: &transition.household_demand,
            investment: &transition.investment,
            money: &transition.money_transfers,
            payment: if policy.is_some_and(|policy| policy.equipment_paid_at_delivery) {
                EquipmentPayment::AtDelivery
            } else {
                EquipmentPayment::AtOrder
            },
            several_sellers: policy.is_some_and(|policy| !policy.household_shares.is_empty()),
            priced: policy.is_some(),
        }
    }
}

/// The joins of the opening's records: each family's keys, the moves against the member receipts, every
/// held price that moved against the rests and raises, the demand rows' order and the money of the
/// equipment orders. A register of formats 20 to 22 has none of the new rows, and its prices, demand rows
/// and orders are held to the rules they always had.
fn validate_opening_records(records: &OpeningRecords<'_>) -> Result<(), MaterialWorldError> {
    recurring_receipt::validate_demand_order(records.demand, records.several_sellers)?;
    equipment_receipt::validate_investment(
        records.investment,
        records.adjustments,
        records.money,
        records.payment,
    )?;
    opening_receipt::validate(
        records.markets,
        records.wants,
        records.tiers,
        records.programs,
    )?;
    adjustment_receipt::validate(records.adjustments, records.members)?;
    let rests = Rests::new(records.adjustments)?;
    recurring_receipt::validate_held(records.prices, &rests)?;
    service_receipt::validate_held(records.service_markets, &rests, records.priced)
}

fn receipt_families(
    transition: &MaterialCircuitTransition,
    agency_paid_count: usize,
    format: MaterialReceiptFormat,
) -> Result<Vec<(usize, usize)>, MaterialWorldError> {
    let counts: [usize; RECEIPT_FAMILY_COUNT] = [
        transition.production.len(),
        transition.dispatches.len(),
        transition.losses.len(),
        transition.arrivals.len(),
        transition.deliveries.len(),
        transition.realizations.len(),
        transition.handling.len(),
        transition.local_fulfillments.len(),
        transition.local_transfers.len(),
        usize::from(transition.maintenance.is_some()),
        transition.money_transfers.len(),
        transition.wage_accruals.len(),
        transition.labor_use.len(),
        transition.household_demand.len(),
        transition.household_consumption.len(),
        transition.procurement.len(),
        transition.production_plans.len(),
        transition.prices.len(),
        transition.income.len(),
        transition.service_performance.len(),
        transition.household_services.len(),
        transition.service_markets.len(),
        transition.service_outputs.len(),
        transition.public_budgets.len(),
        transition.taxes.len(),
        transition.distributions.len(),
        transition.contributions.len(),
        transition.staffing_members.len(),
        transition.member_labor_use.len(),
        transition.installation.len(),
        transition.equipment_wear.len(),
        transition.investment.len(),
        transition.installation_decisions.len(),
        transition.household_time.len(),
        transition.aid.len(),
        transition.collections.len(),
        agency_paid_count,
    ];
    let families: Vec<_> = counts
        .into_iter()
        .chain([
            transition.company_distributions.len(),
            transition.company_basis.len(),
            transition.household_lifecycle.len(),
            transition.resident_workforce_attrition.len(),
            transition.market_clearings.len(),
            transition.household_wants.len(),
            transition.household_tiers.len(),
            transition.public_programs.len(),
            transition.adjustments.len(),
            super::order_receipt::withheld_of(&transition.orders)?.len(),
            super::order_receipt::rates_of(&transition.orders).len(),
            super::order_receipt::fund_payments_of(&transition.orders).len(),
            super::order_receipt::wage_shares_of(&transition.orders).len(),
            super::order_receipt::organization_payments_of(&transition.orders).len(),
            babylon_material_circuit::common_harvests_of(&transition.orders).len(),
            babylon_material_circuit::off_the_job_of(&transition.orders).len(),
        ])
        .zip(format.widths().iter().copied())
        .collect();
    if families
        .iter()
        .enumerate()
        .any(|(index, (count, _))| *count > format.row_limit(index))
    {
        return Err(MaterialWorldError::ByteLimit);
    }
    Ok(families)
}

fn encode_receipt_families(
    transition: &MaterialCircuitTransition,
    agency_paid: &[AgencyPaidReceipt],
    format: MaterialReceiptFormat,
    families: &[(usize, usize)],
    tick: u64,
) -> Result<Vec<u8>, MaterialWorldError> {
    let length = families.iter().try_fold(
        RECEIPT_DOMAIN.len() + 12 + families.len() * 9,
        |total, (count, width)| {
            total
                .checked_add(
                    count
                        .checked_mul(*width)
                        .ok_or(MaterialWorldError::Arithmetic)?,
                )
                .ok_or(MaterialWorldError::Arithmetic)
        },
    )?;
    let mut bytes = bounded_bytes(length, format.maximum_bytes())?;
    bytes.extend_from_slice(format.domain());
    bytes.extend_from_slice(&format.version().to_be_bytes());
    bytes.extend_from_slice(&tick.to_be_bytes());
    for (tag, (count, _)) in families.iter().enumerate() {
        bytes.push(u8::try_from(tag + 1).map_err(|_| MaterialWorldError::Arithmetic)?);
        bytes.extend_from_slice(
            &u64::try_from(*count)
                .map_err(|_| MaterialWorldError::Arithmetic)?
                .to_be_bytes(),
        );
        encode_receipt_family_rows!(tag, transition, agency_paid, tick, &mut bytes);
    }
    debug_assert_eq!(bytes.len(), length);
    Ok(bytes)
}

/// The workforce's joins on encode: the lifecycle's members, the hours withheld by order (PF2), each payment
/// from a fund and each share of wages with its transfer (PF3), and each member's rolls, use and pay.
fn validate_workforce_joins(
    transition: &MaterialCircuitTransition,
    agency_paid: &[AgencyPaidReceipt],
) -> Result<(), MaterialWorldError> {
    super::lifecycle_receipt::validate_workforce(
        &transition.household_lifecycle,
        &transition.staffing_members,
        &transition.resident_workforce_attrition,
        &transition.adjustments,
    )?;
    let withheld = super::order_receipt::validate_join(
        &super::order_receipt::withheld_of(&transition.orders)?,
        &babylon_material_circuit::off_the_job_of(&transition.orders),
        &transition.staffing_members,
        &transition.member_labor_use,
    )?;
    super::order_receipt::validate_fund_payment_join(
        &super::order_receipt::fund_payments_of(&transition.orders),
        &transition.money_transfers,
    )?;
    super::order_receipt::validate_wage_share_join(
        &super::order_receipt::wage_shares_of(&transition.orders),
        &transition.money_transfers,
    )?;
    super::order_receipt::validate_organization_payment_join(
        &super::order_receipt::organization_payments_of(&transition.orders),
        &transition.money_transfers,
    )?;

    workforce_receipt::validate_join(
        &transition.resident_workforce_attrition,
        &transition.staffing_members,
        &transition.member_labor_use,
        &transition.labor_use,
        &transition.wage_accruals,
        agency_paid,
        &withheld,
    )
}

/// Encode a complete material transition as canonical receipt evidence.
///
/// # Errors
/// Refuses invalid, inconsistent, or over-bound receipt families.
pub fn encode_material_receipts(
    catalog: &MaterialCatalog,
    tick: u64,
    transition: &MaterialCircuitTransition,
) -> Result<Vec<u8>, MaterialWorldError> {
    if tick == 0 {
        return Err(MaterialWorldError::Wire);
    }
    agency_paid_receipt::validate_nonpaid(
        &transition.agency_attendance,
        &transition.wage_accruals,
        &transition.money_transfers,
        &transition.household_time,
        tick,
    )?;
    let agency_paid = agency_paid_receipt::from_funding(&transition.agency_attendance)?;
    let format = company_receipt_format(catalog, transition)?;
    let families = receipt_families(transition, agency_paid.len(), format)?;
    monetary_receipt::validate_order(&transition.wage_accruals, &transition.labor_use)?;
    agency_paid_receipt::validate_cancellations(&transition.money_transfers)?;
    validate_workforce_joins(transition, &agency_paid)?;
    agency_paid_receipt::validate(
        &agency_paid,
        &transition.wage_accruals,
        &transition.money_transfers,
        &transition.income,
        tick,
    )?;
    equipment_receipt::validate_order(
        &transition.installation,
        &transition.equipment_wear,
        &transition.investment,
    )?;
    equipment_receipt::validate_installation(
        &transition.installation,
        &transition.member_labor_use,
        &transition.income,
    )?;
    equipment_receipt::validate_wear(
        &transition.equipment_wear,
        &transition.production,
        &transition.income,
    )?;
    installation_decision::validate(&transition.installation_decisions, &transition.installation)?;
    income_receipt::validate_order(&transition.income)?;
    aid_receipt::validate(&transition.aid, tick)?;
    aid_receipt::validate_state(catalog, &transition.aid, &transition.state)?;
    collection_receipt::validate(
        &transition.collections,
        &transition.money_transfers,
        &transition.household_time,
        &transition.income,
        (&transition.aid, &transition.adjustments),
        tick,
    )?;
    collection_receipt::validate_state(&transition.collections, &transition.state)?;
    financial_receipt::validate(
        &transition.public_budgets,
        &transition.taxes,
        &transition.distributions,
        &transition.contributions,
        &transition.company_distributions,
        OpeningPostings::of_transition(transition),
        &transition.money_transfers,
    )?;
    service_receipt::validate_order(
        &transition.service_performance,
        &transition.household_services,
        &transition.service_markets,
        &transition.service_outputs,
    )?;
    super::lifecycle_receipt::validate_time_scope(
        &transition.household_lifecycle,
        &transition.household_time,
    )?;
    recurring_receipt::validate_order(
        &transition.household_lifecycle,
        &transition.household_demand,
        &transition.household_consumption,
        &transition.household_services,
        &transition.procurement,
        &transition.production_plans,
        &transition.prices,
    )?;
    validate_opening_records(&OpeningRecords::of_transition(catalog, transition))?;
    household_time_receipt::validate(
        &transition.household_time,
        &transition.member_labor_use,
        &agency_paid,
        tick,
    )?;
    household_time_receipt::validate_state(&transition.state, &transition.household_time)?;
    super::order_receipt::validate_common_harvests(
        &babylon_material_circuit::common_harvests_of(&transition.orders),
        &transition.household_consumption,
        &transition.household_services,
        tick,
    )?;
    super::order_receipt::validate_off_the_job(
        &babylon_material_circuit::off_the_job_of(&transition.orders),
        &transition.money_transfers,
        tick,
    )?;
    encode_receipt_families(transition, &agency_paid, format, &families, tick)
}

/// Typed material evidence decoded only from an exact committed V20 receipt family.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialTickReceipts {
    pub agency_paid: Vec<AgencyPaidReceipt>,
    pub household_time: Vec<HouseholdTimeReceipt>,
    pub household_lifecycle: Vec<HouseholdLifecycleReceipt>,
    pub resident_workforce_attrition: Vec<ResidentWorkforceAttrition>,
    pub aid: Vec<AidReceipt>,
    pub collections: Vec<CollectionReceipt>,
    pub installation: Vec<InstallationReceipt>,
    pub installation_decisions: Vec<InstallationDecisionReceipt>,
    pub equipment_wear: Vec<EquipmentWearReceipt>,
    pub investment: Vec<InvestmentReceipt>,
    pub staffing_members: Vec<StaffingMemberReceipt>,
    pub member_labor_use: Vec<MemberLaborUseReceipt>,
    /// The hours withheld by order this period (ADR323), in member order; empty unless format 24.
    pub withheld: Vec<WithheldReceipt>,
    /// The rates set by order this period (ADR323, PF1), in workplace and unit order; empty unless format 24.
    pub rates: Vec<RateReceipt>,
    /// The payments from a fund by order this period (ADR323, PF3), in organization and household order; empty
    /// unless format 24.
    pub fund_payments: Vec<FundPaymentReceipt>,
    /// The shares of wages taken by order this period (ADR323, PF3: dues), in household and organization order;
    /// empty unless format 24.
    pub wage_shares: Vec<WageShareReceipt>,
    /// The organization payments by order this period (PER-385: bail), in organization and payee order; empty
    /// unless format 24.
    pub organization_payments: Vec<OrganizationPaymentReceipt>,
    /// What each household took of the food grown on common land this period (ADR441), in household, good and
    /// unit order; empty unless format 24.
    pub common_harvests: Vec<CommonHarvestReceipt>,
    /// Organizations' people off the job this period and their keep (ADR505), in organization and person order;
    /// empty unless format 24.
    pub off_the_job: Vec<OffTheJobReceipt>,
    pub public_budgets: Vec<PublicBudgetReceipt>,
    pub taxes: Vec<TaxReceipt>,
    pub distributions: Vec<DistributionReceipt>,
    pub company_basis: Vec<CompanyBasisMovement>,
    pub company_distributions: Vec<CompanyDistributionReceipt>,
    pub contributions: Vec<CapitalContributionReceipt>,

    pub service_performance: Vec<ServicePerformanceReceipt>,
    pub household_services: Vec<HouseholdServiceReceipt>,
    pub service_markets: Vec<ServiceMarketReceipt>,
    pub service_outputs: Vec<ServiceOutputReceipt>,
    pub income: Vec<IncomeReceipt>,
    pub resolve_tick: u64,
    pub household_demand: Vec<HouseholdDemandReceipt>,
    pub household_consumption: Vec<HouseholdConsumptionReceipt>,
    pub procurement: Vec<ProcurementReceipt>,
    pub production_plans: Vec<ProductionPlanReceipt>,
    pub prices: Vec<PriceReceipt>,
    pub money_transfers: Vec<MoneyTransferReceipt>,
    pub wage_accruals: Vec<WageAccrualReceipt>,
    pub labor_use: Vec<LaborUseReceipt>,
    pub production: Vec<babylon_material_circuit::ProductionReceipt>,
    pub dispatches: Vec<babylon_material_circuit::RoutedDispatchReceipt>,
    pub losses: Vec<babylon_material_circuit::FreightLossReceipt>,
    pub arrivals: Vec<babylon_material_circuit::ArrivalReceipt>,
    pub deliveries: Vec<babylon_material_circuit::DeliveryReceipt>,
    pub realizations: Vec<babylon_material_circuit::RealizationReceipt>,
    pub handling: Vec<babylon_material_circuit::MerchantHandlingReceipt>,
    pub local_fulfillments: Vec<babylon_material_circuit::LocalRetailFulfillmentReceipt>,
    pub local_transfers: Vec<babylon_material_circuit::LocalTransferReceipt>,
    pub maintenance: Option<MaintenanceReceipt>,
    /// The market's receipt: one row a market that was short (format 23).
    pub market_clearings: Vec<MarketClearingReceipt>,
    /// What each household account wanted and bought beyond its needs (format 23).
    pub household_wants: Vec<HouseholdWantReceipt>,
    /// Each account's wants summed by tier (format 23).
    pub household_tiers: Vec<HouseholdTierReceipt>,
    /// What each public program owed and paid each recipient (format 23).
    pub public_programs: Vec<PublicProgramReceipt>,
    /// What the adjustment rules did, in the order they acted (format 23). The moves between places are
    /// here: `staffing_members` closes each member before them.
    pub adjustments: Vec<AdjustmentReceipt>,
}

/// Shared handle to one immutable committed receipt family.
///
/// Storage admission and every observer hold this handle instead of naming the
/// backing shared pointer, so the ownership decision stays in one place.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MaterialReceiptHandle(
    // STYLE-EXCEPTION(EXC-04): one immutable receipt family shared by storage and observers.
    Arc<MaterialTickReceipts>,
);

impl MaterialReceiptHandle {
    /// Bind a decoded receipt family into its one shared owner.
    #[must_use]
    pub fn new(receipts: MaterialTickReceipts) -> Self {
        // STYLE-EXCEPTION(EXC-04): one immutable receipt family shared by storage and observers.
        Self(Arc::new(receipts))
    }

    /// Whether both handles share one admitted receipt family.
    #[must_use]
    pub fn shares_allocation(&self, other: &Self) -> bool {
        // STYLE-EXCEPTION(EXC-04): witness reuse is asserted through this allocation check.
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Deref for MaterialReceiptHandle {
    type Target = MaterialTickReceipts;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<MaterialTickReceipts> for MaterialReceiptHandle {
    fn as_ref(&self) -> &MaterialTickReceipts {
        &self.0
    }
}

/// Decode a bounded receipt family. Hash/campaign binding belongs to its V3 envelope.
/// # Errors
/// Refuses versions, tags, counts, truncation, trailing bytes and invalid quantity relations.
#[allow(
    clippy::too_many_lines,
    reason = "one match arm per closed receipt family keeps each family's decoder beside the shared cursor"
)]
pub fn decode_material_receipts(bytes: &[u8]) -> Result<MaterialTickReceipts, MaterialWorldError> {
    let format = MaterialReceiptFormat::identify(bytes).ok_or(MaterialWorldError::Wire)?;
    if bytes.len() > format.maximum_bytes() {
        return Err(MaterialWorldError::Wire);
    }
    let mut cursor = ReceiptCursor {
        bytes,
        position: format.domain().len(),
    };
    if cursor.take::<4>()? != format.version().to_be_bytes() {
        return Err(MaterialWorldError::Wire);
    }
    let resolve_tick = cursor.u64()?;
    if resolve_tick == 0 {
        return Err(MaterialWorldError::Wire);
    }
    let mut result = MaterialTickReceipts {
        agency_paid: Vec::new(),
        household_time: Vec::new(),
        household_lifecycle: Vec::new(),
        resident_workforce_attrition: Vec::new(),
        aid: Vec::new(),
        collections: Vec::new(),
        installation: Vec::new(),
        installation_decisions: Vec::new(),
        equipment_wear: Vec::new(),
        investment: Vec::new(),
        staffing_members: vec![],
        member_labor_use: vec![],
        public_budgets: vec![],
        taxes: vec![],
        distributions: vec![],
        company_basis: vec![],
        company_distributions: vec![],
        contributions: vec![],

        service_performance: vec![],
        household_services: vec![],
        service_markets: vec![],
        service_outputs: vec![],
        income: Vec::new(),
        resolve_tick,
        household_demand: Vec::new(),
        household_consumption: Vec::new(),
        procurement: Vec::new(),
        production_plans: Vec::new(),
        prices: Vec::new(),
        money_transfers: Vec::new(),
        wage_accruals: Vec::new(),
        labor_use: Vec::new(),
        production: Vec::new(),
        dispatches: Vec::new(),
        losses: Vec::new(),
        arrivals: Vec::new(),
        deliveries: Vec::new(),
        realizations: Vec::new(),
        handling: Vec::new(),
        local_fulfillments: Vec::new(),
        local_transfers: Vec::new(),
        maintenance: None,
        market_clearings: Vec::new(),
        household_wants: Vec::new(),
        household_tiers: Vec::new(),
        public_programs: Vec::new(),
        adjustments: Vec::new(),
        withheld: Vec::new(),
        rates: Vec::new(),
        fund_payments: Vec::new(),
        wage_shares: Vec::new(),
        organization_payments: Vec::new(),
        common_harvests: Vec::new(),
        off_the_job: Vec::new(),
    };
    for (index, &width) in format.widths().iter().enumerate() {
        let tag = u8::try_from(index + 1).map_err(|_| MaterialWorldError::Arithmetic)?;
        if cursor.take::<1>()? != [tag] {
            return Err(MaterialWorldError::Wire);
        }
        let count = usize::try_from(cursor.u64()?).map_err(|_| MaterialWorldError::ByteLimit)?;
        if count > format.row_limit(usize::from(tag - 1)) {
            return Err(MaterialWorldError::ByteLimit);
        }
        if tag == 10 && count > 1 {
            return Err(MaterialWorldError::Wire);
        }
        if count
            .checked_mul(width)
            .is_none_or(|length| length > bytes.len() - cursor.position)
        {
            return Err(MaterialWorldError::Wire);
        }
        match tag {
            1 => result.production.try_reserve_exact(count),
            2 => result.dispatches.try_reserve_exact(count),
            3 => result.losses.try_reserve_exact(count),
            4 => result.arrivals.try_reserve_exact(count),
            5 => result.deliveries.try_reserve_exact(count),
            6 => result.realizations.try_reserve_exact(count),
            7 => result.handling.try_reserve_exact(count),
            8 => result.local_fulfillments.try_reserve_exact(count),
            9 => result.local_transfers.try_reserve_exact(count),
            10 => Ok(()),
            11 => result.money_transfers.try_reserve_exact(count),
            12 => result.wage_accruals.try_reserve_exact(count),
            13 => result.labor_use.try_reserve_exact(count),
            14 => result.household_demand.try_reserve_exact(count),
            15 => result.household_consumption.try_reserve_exact(count),
            16 => result.procurement.try_reserve_exact(count),
            17 => result.production_plans.try_reserve_exact(count),
            18 => result.prices.try_reserve_exact(count),
            19 => result.income.try_reserve_exact(count),
            20 => result.service_performance.try_reserve_exact(count),
            21 => result.household_services.try_reserve_exact(count),
            22 => result.service_markets.try_reserve_exact(count),
            23 => result.service_outputs.try_reserve_exact(count),
            24 => result.public_budgets.try_reserve_exact(count),
            25 => result.taxes.try_reserve_exact(count),
            26 => result.distributions.try_reserve_exact(count),
            27 => result.contributions.try_reserve_exact(count),
            28 => result.staffing_members.try_reserve_exact(count),
            29 => result.member_labor_use.try_reserve_exact(count),
            30 => result.installation.try_reserve_exact(count),
            31 => result.equipment_wear.try_reserve_exact(count),
            32 => result.investment.try_reserve_exact(count),
            33 => result.installation_decisions.try_reserve_exact(count),
            34 => result.household_time.try_reserve_exact(count),
            35 => result.aid.try_reserve_exact(count),
            36 => result.collections.try_reserve_exact(count),
            37 => result.agency_paid.try_reserve_exact(count),
            39 => result.company_basis.try_reserve_exact(count),
            38 if count > 0 || format.carries_lifecycle() => {
                result.company_distributions.try_reserve_exact(count)
            }
            41 => result.resident_workforce_attrition.try_reserve_exact(count),
            40 if count > 0 => result.household_lifecycle.try_reserve_exact(count),
            // Under format 23 a world without a lifecycle book has no lifecycle row.
            40 if format.carries_opening_records() => Ok(()),
            42 => result.market_clearings.try_reserve_exact(count),
            43 => result.household_wants.try_reserve_exact(count),
            44 => result.household_tiers.try_reserve_exact(count),
            45 => result.public_programs.try_reserve_exact(count),
            46 => result.adjustments.try_reserve_exact(count),
            47 => result.withheld.try_reserve_exact(count),
            48 => result.rates.try_reserve_exact(count),
            49 => result.fund_payments.try_reserve_exact(count),
            50 => result.wage_shares.try_reserve_exact(count),
            51 => result.organization_payments.try_reserve_exact(count),
            52 => result.common_harvests.try_reserve_exact(count),
            53 => result.off_the_job.try_reserve_exact(count),

            _ => return Err(MaterialWorldError::Wire),
        }
        .map_err(|_| MaterialWorldError::Allocation)?;
        for _ in 0..count {
            match tag {
                42 => result
                    .market_clearings
                    .push(opening_receipt::decode_market(&mut cursor, resolve_tick)?),
                43 => result
                    .household_wants
                    .push(opening_receipt::decode_want(&mut cursor, resolve_tick)?),
                44 => result
                    .household_tiers
                    .push(opening_receipt::decode_tier(&mut cursor, resolve_tick)?),
                45 => result
                    .public_programs
                    .push(opening_receipt::decode_program(&mut cursor, resolve_tick)?),
                46 => result
                    .adjustments
                    .push(adjustment_receipt::decode(&mut cursor, resolve_tick)?),
                47 => result
                    .withheld
                    .push(super::order_receipt::decode(&mut cursor, resolve_tick)?),
                48 => result.rates.push(super::order_receipt::decode_rate(
                    &mut cursor,
                    resolve_tick,
                )?),
                49 => result
                    .fund_payments
                    .push(super::order_receipt::decode_fund_payment(
                        &mut cursor,
                        resolve_tick,
                    )?),
                50 => result
                    .wage_shares
                    .push(super::order_receipt::decode_wage_share(
                        &mut cursor,
                        resolve_tick,
                    )?),
                51 => result.organization_payments.push(
                    super::order_receipt::decode_organization_payment(&mut cursor, resolve_tick)?,
                ),
                52 => result
                    .common_harvests
                    .push(super::order_receipt::decode_common_harvest(
                        &mut cursor,
                        resolve_tick,
                    )?),

                53 => result
                    .off_the_job
                    .push(super::order_receipt::decode_off_the_job(
                        &mut cursor,
                        resolve_tick,
                    )?),
                41 => result
                    .resident_workforce_attrition
                    .push(super::lifecycle_receipt::decode_attrition(&mut cursor)?),
                40 => result
                    .household_lifecycle
                    .push(super::lifecycle_receipt::decode(&mut cursor, resolve_tick)?),
                39 => result
                    .company_basis
                    .push(super::basis_receipt::decode(&mut cursor)?),
                38 => result
                    .company_distributions
                    .push(financial_receipt::decode_company(
                        &mut cursor,
                        resolve_tick,
                    )?),
                37 => result
                    .agency_paid
                    .push(agency_paid_receipt::decode(&mut cursor)?),
                36 => result
                    .collections
                    .push(collection_receipt::decode(&mut cursor, resolve_tick)?),
                35 => result
                    .aid
                    .push(aid_receipt::decode(&mut cursor, resolve_tick)?),
                34 => result
                    .household_time
                    .push(household_time_receipt::decode(&mut cursor, resolve_tick)?),
                30 => result
                    .installation
                    .push(equipment_receipt::decode_installation(
                        &mut cursor,
                        resolve_tick,
                    )?),
                31 => result
                    .equipment_wear
                    .push(equipment_receipt::decode_wear(&mut cursor, resolve_tick)?),
                32 => result.investment.push(equipment_receipt::decode_investment(
                    &mut cursor,
                    resolve_tick,
                )?),
                33 => result
                    .installation_decisions
                    .push(installation_decision::decode(&mut cursor, resolve_tick)?),
                1 => {
                    let process_id = ProcessId::from_bytes(cursor.take()?);
                    let site_id = SiteId::from_bytes(cursor.take()?);
                    let planned_batches = cursor.u64()?;
                    let produced_batches = cursor.u64()?;
                    if produced_batches > planned_batches {
                        return Err(MaterialWorldError::Wire);
                    }
                    result.production.push(ProductionReceipt {
                        process_id,
                        site_id,
                        planned_batches,
                        produced_batches,
                    });
                }
                2 => {
                    let lot_id = FreightLotId::from_bytes(cursor.take()?);
                    let order_id = OrderId::from_bytes(cursor.take()?);
                    let route_id = RouteId::from_bytes(cursor.take()?);
                    let quantity = cursor.positive()?;
                    let final_arrival_period = cursor.u64()?;
                    if final_arrival_period <= resolve_tick {
                        return Err(MaterialWorldError::Wire);
                    }
                    result.dispatches.push(RoutedDispatchReceipt {
                        lot_id,
                        order_id,
                        route_id,
                        quantity,
                        final_arrival_period,
                    });
                }
                3 => {
                    let lot_id = FreightLotId::from_bytes(cursor.take()?);
                    let order_id = OrderId::from_bytes(cursor.take()?);
                    let route_id = RouteId::from_bytes(cursor.take()?);
                    let stage_index = u16::from_be_bytes(cursor.take()?);
                    if usize::from(stage_index) >= MAX_ROUTE_STAGES_PER_ROUTE {
                        return Err(MaterialWorldError::Wire);
                    }
                    let quantity = cursor.positive()?;
                    result.losses.push(FreightLossReceipt {
                        lot_id,
                        order_id,
                        route_id,
                        stage_index,
                        quantity,
                    });
                }
                4 => result.arrivals.push(ArrivalReceipt {
                    order_id: OrderId::from_bytes(cursor.take()?),
                    quantity: cursor.positive()?,
                }),
                5 => result.deliveries.push(DeliveryReceipt {
                    order_id: OrderId::from_bytes(cursor.take()?),
                    quantity: cursor.positive()?,
                }),
                6 => result.realizations.push(RealizationReceipt {
                    order_id: OrderId::from_bytes(cursor.take()?),
                    quantity: cursor.positive()?,
                }),
                7 => {
                    let site_id = SiteId::from_bytes(cursor.take()?);
                    let [order_tag] = cursor.take()?;
                    let id = OrderId::from_bytes(cursor.take()?);
                    let order = match order_tag {
                        1 => OutboundOrderId::Delivery(id),
                        2 => OutboundOrderId::LocalFinalDemand(id),
                        _ => return Err(MaterialWorldError::Wire),
                    };
                    let feasible_quantity = cursor.u64()?;
                    let handled_quantity = cursor.u64()?;
                    let needed_hours = cursor.u64()?;
                    let used_hours = cursor.u64()?;
                    if handled_quantity > feasible_quantity
                        || used_hours > needed_hours
                        || (feasible_quantity == 0) != (needed_hours == 0)
                        || (handled_quantity == 0) != (used_hours == 0)
                        || u128::from(feasible_quantity) * u128::from(used_hours)
                            != u128::from(handled_quantity) * u128::from(needed_hours)
                        || result
                            .handling
                            .last()
                            .is_some_and(|row| (row.site_id, row.order) >= (site_id, order))
                    {
                        return Err(MaterialWorldError::Wire);
                    }
                    result.handling.push(MerchantHandlingReceipt {
                        site_id,
                        order,
                        feasible_quantity,
                        handled_quantity,
                        needed_hours,
                        used_hours,
                    });
                }
                8 => {
                    let row = LocalRetailFulfillmentReceipt {
                        order_id: OrderId::from_bytes(cursor.take()?),
                        retailer_site_id: SiteId::from_bytes(cursor.take()?),
                        demand_principal_id: FinalDemandPrincipalId::from_bytes(cursor.take()?),
                        good_id: GoodId::from_bytes(cursor.take()?),
                        unit_id: UnitId::from_bytes(cursor.take()?),
                        quantity: cursor.positive()?,
                    };
                    // A market that clears by price hands over in the order it served its buyers; format 23
                    // holds each order to one hand-over after the family is read.
                    if !format.carries_opening_records()
                        && result
                            .local_fulfillments
                            .last()
                            .is_some_and(|prior| prior.order_id >= row.order_id)
                    {
                        return Err(MaterialWorldError::Wire);
                    }
                    result.local_fulfillments.push(row);
                }
                9 => {
                    let row = LocalTransferReceipt {
                        order_id: OrderId::from_bytes(cursor.take()?),
                        supplier_site_id: SiteId::from_bytes(cursor.take()?),
                        buyer_site_id: SiteId::from_bytes(cursor.take()?),
                        good_id: GoodId::from_bytes(cursor.take()?),
                        unit_id: UnitId::from_bytes(cursor.take()?),
                        quantity: cursor.positive()?,
                    };
                    if row.supplier_site_id == row.buyer_site_id
                        || result
                            .local_transfers
                            .last()
                            .is_some_and(|prior| prior.order_id >= row.order_id)
                    {
                        return Err(MaterialWorldError::Wire);
                    }
                    result.local_transfers.push(row);
                }
                10 => {
                    result.maintenance =
                        Some(maintenance_receipt::decode(&mut cursor, resolve_tick)?);
                }
                11 => result
                    .money_transfers
                    .push(monetary_receipt::decode_transfer(&mut cursor)?),
                12 => result
                    .wage_accruals
                    .push(monetary_receipt::decode_accrual(&mut cursor, resolve_tick)?),
                13 => result
                    .labor_use
                    .push(monetary_receipt::decode_labor(&mut cursor, resolve_tick)?),
                14 => result
                    .household_demand
                    .push(recurring_receipt::decode_demand(&mut cursor, resolve_tick)?),
                15 => result
                    .household_consumption
                    .push(recurring_receipt::decode_consumption(
                        &mut cursor,
                        resolve_tick,
                    )?),
                16 => result
                    .procurement
                    .push(recurring_receipt::decode_procurement(
                        &mut cursor,
                        resolve_tick,
                    )?),
                17 => result
                    .production_plans
                    .push(recurring_receipt::decode_plan(&mut cursor, resolve_tick)?),
                18 => result
                    .prices
                    .push(recurring_receipt::decode_price(&mut cursor, resolve_tick)?),
                20 => result
                    .service_performance
                    .push(service_receipt::decode_performance(
                        &mut cursor,
                        resolve_tick,
                    )?),
                21 => result
                    .household_services
                    .push(service_receipt::decode_household(
                        &mut cursor,
                        resolve_tick,
                    )?),
                22 => result
                    .service_markets
                    .push(service_receipt::decode_market(&mut cursor, resolve_tick)?),
                23 => result
                    .service_outputs
                    .push(service_receipt::decode_output(&mut cursor, resolve_tick)?),
                24 => result
                    .public_budgets
                    .push(financial_receipt::decode_public_budgets(
                        &mut cursor,
                        resolve_tick,
                    )?),
                25 => result
                    .taxes
                    .push(financial_receipt::decode_taxes(&mut cursor, resolve_tick)?),
                26 => result
                    .distributions
                    .push(financial_receipt::decode_distributions(
                        &mut cursor,
                        resolve_tick,
                    )?),
                27 => result
                    .contributions
                    .push(financial_receipt::decode_contributions(
                        &mut cursor,
                        resolve_tick,
                    )?),
                28 => result
                    .staffing_members
                    .push(workforce_receipt::decode_staffing(
                        format.carries_lifecycle(),
                        &mut cursor,
                        resolve_tick,
                    )?),
                29 => result
                    .member_labor_use
                    .push(workforce_receipt::decode_attendance(
                        &mut cursor,
                        resolve_tick,
                    )?),
                19 => result
                    .income
                    .push(income_receipt::decode(&mut cursor, resolve_tick)?),
                _ => return Err(MaterialWorldError::Wire),
            }
        }
    }
    if cursor.position != bytes.len() {
        return Err(MaterialWorldError::Wire);
    }
    let handed_over: BTreeSet<_> = result
        .local_fulfillments
        .iter()
        .map(|row| row.order_id)
        .collect();
    if handed_over.len() != result.local_fulfillments.len() {
        return Err(MaterialWorldError::Wire);
    }
    monetary_receipt::validate_order(&result.wage_accruals, &result.labor_use)?;
    agency_paid_receipt::validate_cancellations(&result.money_transfers)?;
    super::lifecycle_receipt::validate_workforce(
        &result.household_lifecycle,
        &result.staffing_members,
        &result.resident_workforce_attrition,
        &result.adjustments,
    )?;
    super::order_receipt::validate_family(&result.withheld, resolve_tick)?;
    super::order_receipt::validate_rates(&result.rates, resolve_tick)?;
    super::order_receipt::validate_fund_payments(
        &result.fund_payments,
        &result.money_transfers,
        resolve_tick,
    )?;
    super::order_receipt::validate_wage_shares(
        &result.wage_shares,
        &result.money_transfers,
        resolve_tick,
    )?;
    super::order_receipt::validate_organization_payments(
        &result.organization_payments,
        &result.money_transfers,
        resolve_tick,
    )?;
    super::order_receipt::validate_common_harvests(
        &result.common_harvests,
        &result.household_consumption,
        &result.household_services,
        resolve_tick,
    )?;
    super::order_receipt::validate_off_the_job(
        &result.off_the_job,
        &result.money_transfers,
        resolve_tick,
    )?;
    let withheld = super::order_receipt::validate_join(
        &result.withheld,
        &result.off_the_job,
        &result.staffing_members,
        &result.member_labor_use,
    )?;
    workforce_receipt::validate_join(
        &result.resident_workforce_attrition,
        &result.staffing_members,
        &result.member_labor_use,
        &result.labor_use,
        &result.wage_accruals,
        &result.agency_paid,
        &withheld,
    )?;
    agency_paid_receipt::validate(
        &result.agency_paid,
        &result.wage_accruals,
        &result.money_transfers,
        &result.income,
        resolve_tick,
    )?;
    equipment_receipt::validate_order(
        &result.installation,
        &result.equipment_wear,
        &result.investment,
    )?;
    equipment_receipt::validate_installation(
        &result.installation,
        &result.member_labor_use,
        &result.income,
    )?;
    equipment_receipt::validate_wear(&result.equipment_wear, &result.production, &result.income)?;
    let opening = format.carries_opening_records();
    installation_decision::validate(&result.installation_decisions, &result.installation)?;
    income_receipt::validate_order(&result.income)?;
    // Format 23 is also written by a world without companies or a lifecycle book, which has no basis row.
    let without_company = opening
        && result.company_basis.is_empty()
        && result.company_distributions.is_empty()
        && result.household_lifecycle.is_empty();
    if format != MaterialReceiptFormat::Site && !without_company {
        // A reader without the catalog: format 23 may carry advances, each held to its own rule.
        let advances = opening.then(|| equipment_receipt::advances(&result.investment));
        let advances = equipment_receipt::with_returns(
            advances,
            &result.adjustments,
            &result.money_transfers,
        )?;
        super::basis_receipt::validate(
            &result.company_basis,
            &result.income,
            &result.money_transfers,
            advances.as_ref(),
        )?;
    }
    aid_receipt::validate(&result.aid, resolve_tick)?;
    collection_receipt::validate(
        &result.collections,
        &result.money_transfers,
        &result.household_time,
        &result.income,
        (&result.aid, &result.adjustments),
        resolve_tick,
    )?;
    financial_receipt::validate(
        &result.public_budgets,
        &result.taxes,
        &result.distributions,
        &result.contributions,
        &result.company_distributions,
        OpeningPostings::of(&result.public_programs, &result.adjustments),
        &result.money_transfers,
    )?;
    service_receipt::validate_order(
        &result.service_performance,
        &result.household_services,
        &result.service_markets,
        &result.service_outputs,
    )?;
    super::lifecycle_receipt::validate_time_scope(
        &result.household_lifecycle,
        &result.household_time,
    )?;
    recurring_receipt::validate_order(
        &result.household_lifecycle,
        &result.household_demand,
        &result.household_consumption,
        &result.household_services,
        &result.procurement,
        &result.production_plans,
        &result.prices,
    )?;
    validate_opening_records(&OpeningRecords {
        markets: &result.market_clearings,
        wants: &result.household_wants,
        tiers: &result.household_tiers,
        programs: &result.public_programs,
        adjustments: &result.adjustments,
        members: &result.staffing_members,
        prices: &result.prices,
        service_markets: &result.service_markets,
        demand: &result.household_demand,
        investment: &result.investment,
        money: &result.money_transfers,
        // A reader without the catalog: format 23 may carry each mend, held to its own rule.
        payment: if opening {
            EquipmentPayment::Either
        } else {
            EquipmentPayment::AtOrder
        },
        several_sellers: opening,
        priced: opening,
    })?;
    household_time_receipt::validate(
        &result.household_time,
        &result.member_labor_use,
        &result.agency_paid,
        resolve_tick,
    )?;
    Ok(result)
}

pub(crate) struct ReceiptCursor<'a> {
    pub(crate) bytes: &'a [u8],
    pub(crate) position: usize,
}

impl ReceiptCursor<'_> {
    pub(crate) fn take<const N: usize>(&mut self) -> Result<[u8; N], MaterialWorldError> {
        let end = self
            .position
            .checked_add(N)
            .ok_or(MaterialWorldError::Wire)?;
        let bytes = self
            .bytes
            .get(self.position..end)
            .ok_or(MaterialWorldError::Wire)?;
        self.position = end;
        bytes.try_into().map_err(|_| MaterialWorldError::Wire)
    }
    pub(crate) fn u64(&mut self) -> Result<u64, MaterialWorldError> {
        Ok(u64::from_be_bytes(self.take()?))
    }
    fn positive(&mut self) -> Result<u64, MaterialWorldError> {
        let value = self.u64()?;
        if value == 0 {
            Err(MaterialWorldError::Wire)
        } else {
            Ok(value)
        }
    }
}

/// Verify collection against the exact retained original command and shared time ledger.
/// # Errors
/// Refuses changed or missing receipt, mandate, actor, original action or consumed use.
pub fn validate_retained_collection(
    register: &MaterialWorldRegister,
    receipts: &MaterialTickReceipts,
) -> Result<(), MaterialWorldError> {
    if register.completed_tick() != receipts.resolve_tick {
        return Err(MaterialWorldError::PeriodMismatch);
    }
    super::lifecycle_receipt::validate_close(register.state(), &receipts.household_lifecycle)?;
    match (
        register.organizer_config(),
        register.organizer_state(),
        register.organizer_journal(),
    ) {
        (Some(config), Some(organizer), Some(journal)) => organizer_collection::retained(
            config,
            organizer,
            journal,
            &receipts.collections,
            register.state(),
            receipts.resolve_tick,
        ),
        (None, None, None) if receipts.collections.is_empty() => Ok(()),
        _ => Err(MaterialWorldError::Wire),
    }
}
