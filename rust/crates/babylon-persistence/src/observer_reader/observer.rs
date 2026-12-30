//! Leaf implementation for the parent module; public paths stay on the parent.

use super::ObserverMaterialCursor;

use super::counties;

use postgres::{Config, IsolationLevel, NoTls};

use serde::{Deserialize, Serialize};

use crate::company_statements::{self, CompanyOpeningReport, CompanyStatementsError};
use crate::economic_catalog::{EconomicProjectionView, EconomicSiteSource, EconomicSourceView};
use crate::economic_content;
use crate::economic_content::{
    EconomicAdmissionOwner, EconomicContentAdmission, EconomicContentHandle,
};
use crate::economic_flows::{EconomicFlowError, EconomicPaymentPeriod};
use crate::identity::CampaignId;
use crate::michigan_content::{MichiganContentPreset, MICHIGAN_CONTENT_PRESETS};
use crate::michigan_economy;
use crate::michigan_economy::MichiganCountyEconomy;
use crate::national_cohorts::IndustrySourceComposition;
use crate::national_economy::government::GovernmentPageError;
use crate::national_economy::tiers::TierError;
use crate::observer_material::MaterialHeader;
use crate::postgres_catalog;
use crate::production_observation::ProductionSnapshot;
use crate::recorded_labor::RecordedLaborError;
use crate::site_financial_statements::{SiteFinancialStatements, SiteStatementsError};
use crate::CampaignFoundation;
use crate::ProductionEvidenceDigest;
use babylon_kernel::content_digest;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_material_circuit::{HouseholdContributionReceipt, SiteId};
use babylon_tick::material_replay::IdentifiedMaterialTick;
use babylon_tick::material_world::MaterialReceiptHandle;
use postgres::Client;
use postgres::Row;
use postgres::Transaction;
use std::collections::BTreeSet;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::sync::OnceLock;
use uuid::Uuid;

pub const OBSERVER_DSN_ENV: &str = "BABYLON_OBSERVER_DSN";

pub const OBSERVER_ROLE_NAME: &str = "babylon_observer";

// Large material captures use the runtime query budget after catalog authority checks.
pub(crate) const MATERIAL_READ_TRANSACTION_OPTIONS: &str =
    "SET LOCAL statement_timeout = '120s'; SET LOCAL idle_in_transaction_session_timeout = '120s'";

pub(crate) const SNAPSHOT_COLUMNS: &str = "campaign_id, resolve_tick, county_geoid, annual_avg_estabs_count, annual_avg_emplvl, total_annual_wages, annual_avg_wkly_wage, establishments_granted, employment_granted, annual_wages_granted, weekly_wage_granted";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ObserverVisibility {
    FullObserver,
    KnownPreview,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObserverCountyEconomy {
    pub county_geoid: String,
    pub annual_avg_estabs_count: Option<u64>,
    pub annual_avg_emplvl: Option<u64>,
    pub total_annual_wages: Option<u64>,
    pub annual_avg_wkly_wage: Option<u64>,
}

/// Safe local campaign catalog; no material registers or ungranted signals.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CampaignSummary {
    pub id: String,
    pub preset: String,
    pub label: String,
    pub durable_tick: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObserverEconomySnapshot {
    pub campaign_id: String,
    pub resolve_tick: u64,
    pub foundation_digest: String,
    /// Combined graph and material world identity; distinct from committed evidence.
    pub nominal_world_hash: Option<String>,
    pub tick_content_hash: Option<String>,
    pub envelope_digest: Option<String>,
    pub visibility: ObserverVisibility,
    pub counties: Vec<ObserverCountyEconomy>,
    pub production: Option<ProductionSnapshot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ObserverEconomyError {
    MissingDsn,
    InvalidDsn,
    ConnectionTarget,
    Database,
    Authority,
    SchemaDrift,
    CampaignAbsent,
    ScenarioMismatch,
    TickAbsent,
    InvalidProjection,
    EconomicFlow(EconomicFlowError),
    InvalidSiteAccounting,
    SiteAbsent,
    SourceChanged,
    CompanyPortfoliosNotCaptured,
    /// The campaign's opening seeded no class hypergraph (ADR342), so no period stores one.
    ClassHypergraphNotCaptured,
    /// The campaign keeps the whole graph, and so the class hypergraph, for its last two
    /// periods alone (`committed_material_tick_v4`); this period is older.
    ClassHypergraphPeriodNotKept,
    CompanyDecisionAbsent,
    HouseholdAbsent,
    RecordedLabor(RecordedLaborError),
    ProductionHistoryUnavailable,
    Reference,
    /// The saved full view of the period cannot be written, or is damaged (ADR399).
    SavedView,
    /// The frame cannot build the god-mode tier page (ADR347 A).
    Tier(TierError),
    /// The frame cannot build the county's government page (ADR364).
    Government(GovernmentPageError),
}

impl std::fmt::Display for ObserverEconomyError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "observer economics refused: {self:?}")
    }
}

impl std::error::Error for ObserverEconomyError {}

/// Complete typed receipts returned only after full observer authentication commits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedMaterialReceipts {
    pub campaign_id: CampaignId,
    pub identity: IdentifiedMaterialTick,
    /// Length of the canonical register authenticated with this receipt identity.
    pub material_register_bytes: usize,
    pub receipts: MaterialReceiptHandle,
    /// Once-only contribution debits from this period's authenticated closing time ledger.
    /// Gross `household_time` receipts precede these authorized debits.
    pub household_contributions: Vec<HouseholdContributionReceipt>,
}

/// Independent presentation and complete accounting outputs of one authenticated read.
/// The presentation digest is an output, never authority for decoding accounting evidence.
pub struct CommittedMaterialObservation {
    pub snapshot: ObserverEconomySnapshot,
    pub accounting: CommittedMaterialReceipts,
    pub production_evidence: ProductionEvidenceDigest,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ReceiptPurpose {
    Observation,
    Publication,
    /// Publish a period from the cursor that this process has just read it with, not from a second reading. The
    /// publication's transaction still binds what it writes to the period as the save has it then.
    PublicationAsRead,
}

/// A capability whose visibility is fixed when its separate credential is admitted.
#[derive(Clone)]
pub struct ObserverEconomyReader {
    pub(crate) config: Config,
    pub(crate) visibility: ObserverVisibility,
    foundation: EconomicAdmissionOwner,
}

impl ObserverEconomyReader {
    /// # Errors
    /// Refuses absent/malformed DSN or any target outside the loopback contract.
    pub fn from_observer_env() -> Result<Self, ObserverEconomyError> {
        Self::from_env(OBSERVER_DSN_ENV, ObserverVisibility::FullObserver)
    }
    /// # Errors
    /// Refuses absent/malformed DSN or any target outside the loopback contract.
    pub fn from_known_env() -> Result<Self, ObserverEconomyError> {
        Self::from_env(crate::READER_DSN_ENV, ObserverVisibility::KnownPreview)
    }
    fn from_env(name: &str, visibility: ObserverVisibility) -> Result<Self, ObserverEconomyError> {
        let dsn = std::env::var(name).map_err(|_| ObserverEconomyError::MissingDsn)?;
        let config: Config = dsn.parse().map_err(|_| ObserverEconomyError::InvalidDsn)?;
        Self::connect(&config, visibility)
    }
    /// Validate the target. Every read rechecks actual database authority.
    /// # Errors
    /// Refuses non-loopback or caller-controlled startup configuration.
    pub fn connect(
        config: &Config,
        visibility: ObserverVisibility,
    ) -> Result<Self, ObserverEconomyError> {
        postgres_catalog::validate_connection_target(config)
            .map_err(|_| ObserverEconomyError::ConnectionTarget)?;
        Ok(Self {
            config: config.clone(),
            visibility,
            foundation: EconomicAdmissionOwner::default(),
        })
    }
    #[must_use]
    pub const fn visibility(&self) -> ObserverVisibility {
        self.visibility
    }

    /// Read three connected site statements at an exact committed period, or foundation zero.
    /// # Errors
    /// Refuses restricted credentials, absent sites/periods, unavailable monetary books,
    /// and any broken book, income, equity or cash reconciliation.
    pub fn site_financial_statements(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
        site: SiteId,
    ) -> Result<SiteFinancialStatements, SiteStatementsError> {
        self.with_statement_source(campaign, expected_tick, |tx, expected| {
            let result = crate::observer_material::site_financial_statements(
                tx,
                campaign,
                expected_tick,
                expected,
                site,
            )?;
            let hash = result.tick_content_hash;
            Ok((result, hash))
        })
    }

    /// Read the immutable national QCEW source table for one selected function.
    /// Michigan controls have no equivalent national source table.
    /// # Errors
    /// Refuses restricted readers, a changed foundation, or an invalid captured source.
    pub fn industry_source_composition(
        &self,
        campaign: CampaignId,
        foundation_hex: &str,
        function: EconomicFunction,
    ) -> Result<Option<IndustrySourceComposition>, ObserverEconomyError> {
        self.with_captured_view(campaign, foundation_hex, |view| match view.sources {
            EconomicSourceView::National { cohorts, .. } => cohorts
                .industry_composition(function)
                .map(Some)
                .map_err(|_| ObserverEconomyError::Reference),
            EconomicSourceView::MichiganControl { .. } => Ok(None),
        })
    }

    /// Read the NAICS members of the selected operating site's own captured cohort.
    /// # Errors
    /// Refuses restricted roles, changed foundations, and sites without direct QCEW evidence.
    pub fn site_source_member_codes(
        &self,
        campaign: CampaignId,
        foundation_hex: &str,
        site: SiteId,
    ) -> Result<Vec<String>, ObserverEconomyError> {
        self.with_captured_view(campaign, foundation_hex, |view| {
            let EconomicSourceView::National { cohorts, .. } = view.sources else {
                return Err(ObserverEconomyError::Reference);
            };
            let source = view
                .opening
                .sites
                .iter()
                .find(|row| row.site_id == site)
                .ok_or(ObserverEconomyError::InvalidProjection)?;
            let EconomicSiteSource::Qcew(key) = source.source else {
                return Err(ObserverEconomyError::Reference);
            };
            let group = cohorts
                .group(key)
                .filter(|row| row.is_admitted())
                .ok_or(ObserverEconomyError::Reference)?;
            Ok(group
                .members()
                .iter()
                .map(|row| row.naics_code.clone())
                .collect())
        })
    }

    fn with_captured_view<T>(
        &self,
        campaign: CampaignId,
        foundation_hex: &str,
        project: impl FnOnce(EconomicProjectionView<'_>) -> Result<T, ObserverEconomyError>,
    ) -> Result<T, ObserverEconomyError> {
        self.with_statement_source(campaign, 0, |_, admitted| {
            if michigan_economy::digest_hex(&admitted.digest()) != foundation_hex {
                return Err(ObserverEconomyError::ScenarioMismatch);
            }
            Ok((project(admitted.view())?, None))
        })
    }

    /// Read all captured parents and subsidiaries at their common founding boundary.
    /// # Errors
    /// Refuses restricted readers, uncaptured membership and unbalanced legal or group books.
    pub fn company_opening_statements(
        &self,
        campaign: CampaignId,
    ) -> Result<CompanyOpeningReport, CompanyStatementsError> {
        self.with_statement_source(campaign, 0, |_, expected| {
            let catalog = expected
                .foundation()
                .graph_foundation()
                .content_bundle()
                .economic_catalog()
                .ok_or(ObserverEconomyError::ScenarioMismatch)?;
            let companies =
                company_statements::project_opening(catalog, expected.initial_register().state())?;
            Ok((
                CompanyOpeningReport {
                    campaign,
                    foundation: expected.digest(),
                    companies,
                },
                None,
            ))
        })
    }

    /// Give back the admitted founding this reader kept from its last read.
    pub(crate) fn let_go_of_foundation(&self) {
        self.foundation.let_go();
    }

    pub(super) fn with_statement_source<T, E: From<ObserverEconomyError>>(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
        project: impl FnOnce(
            &mut Transaction<'_>,
            &EconomicContentHandle,
        ) -> Result<(T, Option<[u8; 32]>), E>,
    ) -> Result<T, E> {
        if self.visibility != ObserverVisibility::FullObserver {
            return Err(ObserverEconomyError::Authority.into());
        }
        let tick = i64::try_from(expected_tick).map_err(|_| ObserverEconomyError::TickAbsent)?;
        let mut config = self.config.clone();
        config
            .connect_timeout(crate::postgres_catalog::CATALOG_CONNECT_TIMEOUT)
            .tcp_user_timeout(crate::postgres_catalog::CATALOG_TCP_USER_TIMEOUT)
            .options(crate::postgres_catalog::CATALOG_STARTUP_OPTIONS);
        let mut client = config
            .connect(NoTls)
            .map_err(|_| ObserverEconomyError::Database)?;
        confine_authority(&mut client, self.visibility)?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|_| ObserverEconomyError::Database)?;
        transaction
            .batch_execute(MATERIAL_READ_TRANSACTION_OPTIONS)
            .map_err(|_| ObserverEconomyError::Database)?;
        let candidate = self
            .foundation
            .candidate(campaign)
            .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
        let (_, _, header) = read_foundation(
            &mut transaction,
            campaign,
            expected_tick,
            self.visibility,
            candidate.as_ref(),
        )?;
        let expected = header
            .as_ref()
            .and_then(|h| h.admission.as_ref())
            .ok_or(ObserverEconomyError::ScenarioMismatch)?;
        let (content, _) = read_commit_identity(&mut transaction, campaign, tick, true)?;
        let (result, hash) = project(&mut transaction, expected)?;
        if content != hash.map(|hash| michigan_economy::digest_hex(&hash)) {
            return Err(ObserverEconomyError::InvalidProjection.into());
        }
        transaction
            .commit()
            .map_err(|_| ObserverEconomyError::Database)?;
        self.foundation
            .publish(campaign, expected.clone())
            .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
        Ok(result)
    }

    /// Read complete accounting evidence through the existing full-observer authority.
    /// # Errors
    /// Refuses restricted roles, absent periods and incomplete or mismatched committed evidence.
    pub fn committed_material_receipts(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
    ) -> Result<CommittedMaterialReceipts, ObserverEconomyError> {
        self.committed_material_receipts_with_cursor(campaign, expected_tick, &mut None)
    }

    /// Reuse admitted receipt history after freshly authenticating its stored prefix.
    /// No production presentation is constructed. The cursor changes only after admission commits.
    /// # Errors
    /// Refuses the same authority and evidence failures as a cold receipt read.
    pub fn committed_material_receipts_with_cursor(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<CommittedMaterialReceipts, ObserverEconomyError> {
        self.with_committed_receipts(campaign, expected_tick, cursor, |_, _, source| Ok(source))
    }

    /// Read custody evidence and the economic parties of every settled payment together.
    /// Advancing the cursor requires successful authentication and principal resolution.
    /// # Errors
    /// Refuses restricted roles, unavailable committed periods and unproved counterparties.
    pub fn committed_economic_payments_with_cursor(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<EconomicPaymentPeriod, ObserverEconomyError> {
        self.with_committed_receipts(
            campaign,
            expected_tick,
            cursor,
            ObserverMaterialCursor::economic_payments,
        )
    }

    pub(crate) fn with_committed_receipts<T>(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
        project: impl FnOnce(
            &ObserverMaterialCursor,
            &EconomicContentAdmission,
            CommittedMaterialReceipts,
        ) -> Result<T, ObserverEconomyError>,
    ) -> Result<T, ObserverEconomyError> {
        self.with_receipt_source(
            campaign,
            expected_tick,
            cursor,
            ReceiptPurpose::Observation,
            project,
        )
    }

    pub(crate) fn with_receipt_source<T>(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
        purpose: ReceiptPurpose,
        project: impl FnOnce(
            &ObserverMaterialCursor,
            &EconomicContentAdmission,
            CommittedMaterialReceipts,
        ) -> Result<T, ObserverEconomyError>,
    ) -> Result<T, ObserverEconomyError> {
        if self.visibility != ObserverVisibility::FullObserver {
            return Err(ObserverEconomyError::Authority);
        }
        if expected_tick == 0 {
            return Err(ObserverEconomyError::TickAbsent);
        }
        if purpose == ReceiptPurpose::PublicationAsRead {
            if let Some((cursor, read)) = cursor.as_ref().and_then(|cursor| {
                Some((cursor, cursor.receipts_as_read(campaign, expected_tick)?))
            }) {
                let (admission, receipts) = read?;
                return project(cursor, &admission, receipts);
            }
        }
        let mut cursor_candidate = cursor.clone();
        let tick = i64::try_from(expected_tick).map_err(|_| ObserverEconomyError::TickAbsent)?;
        let mut config = self.config.clone();
        config
            .connect_timeout(crate::postgres_catalog::CATALOG_CONNECT_TIMEOUT)
            .tcp_user_timeout(crate::postgres_catalog::CATALOG_TCP_USER_TIMEOUT)
            .options(crate::postgres_catalog::CATALOG_STARTUP_OPTIONS);
        let mut client = config
            .connect(NoTls)
            .map_err(|_| ObserverEconomyError::Database)?;
        confine_authority(&mut client, self.visibility)?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|_| ObserverEconomyError::Database)?;
        transaction
            .batch_execute(MATERIAL_READ_TRANSACTION_OPTIONS)
            .map_err(|_| ObserverEconomyError::Database)?;
        let candidate = self
            .foundation
            .candidate(campaign)
            .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
        let (_, _, header) = read_foundation(
            &mut transaction,
            campaign,
            expected_tick,
            self.visibility,
            candidate.as_ref(),
        )?;
        let expected = header
            .as_ref()
            .and_then(|h| h.admission.as_ref())
            .ok_or(ObserverEconomyError::ScenarioMismatch)?;
        let (content, _) = read_commit_identity(&mut transaction, campaign, tick, true)?;
        let result = crate::observer_material::committed_receipts(
            &mut transaction,
            campaign,
            expected_tick,
            expected,
            &mut cursor_candidate,
            match purpose {
                ReceiptPurpose::Publication | ReceiptPurpose::PublicationAsRead => Some(&config),
                ReceiptPurpose::Observation => None,
            },
        )?;
        if content.as_deref()
            != Some(
                michigan_economy::digest_hex(result.identity.tick_content_hash().as_bytes())
                    .as_str(),
            )
        {
            return Err(ObserverEconomyError::InvalidProjection);
        }
        let result = project(
            cursor_candidate
                .as_ref()
                .ok_or(ObserverEconomyError::InvalidProjection)?,
            expected,
            result,
        )?;
        transaction
            .commit()
            .map_err(|_| ObserverEconomyError::Database)?;
        self.foundation
            .publish(campaign, expected.clone())
            .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
        *cursor = cursor_candidate;
        Ok(result)
    }

    /// Authenticate one period once, then independently check accounting and presentation.
    /// Neither output is published before evidence validation and transaction commit.
    /// # Errors
    /// Refuses restricted authority, tick zero, incomplete components and invalid presentation.
    pub fn committed_material_observation(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
    ) -> Result<CommittedMaterialObservation, ObserverEconomyError> {
        self.committed_material_observation_with_cursor(campaign, expected_tick, &mut None)
    }

    /// Reuse admitted history only after freshly authenticating its exact input prefix.
    /// The caller's cursor changes only after commit and complete evidence validation.
    /// # Errors
    /// Refuses the same authority, clock and evidence failures as a cold observation.
    pub fn committed_material_observation_with_cursor(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<CommittedMaterialObservation, ObserverEconomyError> {
        if self.visibility != ObserverVisibility::FullObserver {
            return Err(ObserverEconomyError::Authority);
        }
        if expected_tick == 0 {
            return Err(ObserverEconomyError::TickAbsent);
        }
        let mut cursor_candidate = cursor.clone();
        let tick = i64::try_from(expected_tick).map_err(|_| ObserverEconomyError::TickAbsent)?;
        let mut config = self.config.clone();
        config
            .connect_timeout(crate::postgres_catalog::CATALOG_CONNECT_TIMEOUT)
            .tcp_user_timeout(crate::postgres_catalog::CATALOG_TCP_USER_TIMEOUT)
            .options(crate::postgres_catalog::CATALOG_STARTUP_OPTIONS);
        let mut client = config
            .connect(NoTls)
            .map_err(|_| ObserverEconomyError::Database)?;
        confine_authority(&mut client, self.visibility)?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|_| ObserverEconomyError::Database)?;
        transaction
            .batch_execute(MATERIAL_READ_TRANSACTION_OPTIONS)
            .map_err(|_| ObserverEconomyError::Database)?;
        let candidate = self
            .foundation
            .candidate(campaign)
            .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
        let (_, geography_scope, header) = read_foundation(
            &mut transaction,
            campaign,
            expected_tick,
            self.visibility,
            candidate.as_ref(),
        )?;
        let expected = header
            .as_ref()
            .and_then(|h| h.admission.as_ref())
            .ok_or(ObserverEconomyError::ScenarioMismatch)?;
        let (tick_content_hash, envelope_digest) =
            read_commit_identity(&mut transaction, campaign, tick, true)?;
        let counties = counties::read(
            &mut transaction,
            campaign,
            expected_tick,
            self.visibility,
            &geography_scope,
            Some(expected.as_ref()),
        )?;
        let (material, accounting) = crate::observer_material::committed_observation(
            &mut transaction,
            campaign,
            expected_tick,
            expected,
            &mut cursor_candidate,
        )?;
        if tick_content_hash.as_deref()
            != Some(
                michigan_economy::digest_hex(accounting.identity.tick_content_hash().as_bytes())
                    .as_str(),
            )
        {
            return Err(ObserverEconomyError::InvalidProjection);
        }
        let mut snapshot = ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: expected_tick,
            foundation_digest: material.foundation_digest,
            nominal_world_hash: material.nominal_world_hash,
            tick_content_hash,
            envelope_digest,
            visibility: self.visibility,
            counties,
            production: material.production,
        };
        transaction
            .commit()
            .map_err(|_| ObserverEconomyError::Database)?;
        // All coherent database evidence is now owned. Pure presentation checks
        // must not hold the read transaction open during national-sized hashing.
        let production_evidence = snapshot
            .production_evidence_digest()
            .map_err(|_| ObserverEconomyError::InvalidProjection)?
            .ok_or(ObserverEconomyError::InvalidProjection)?;
        self.foundation
            .publish(campaign, expected.clone())
            .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
        *cursor = cursor_candidate;
        Ok(CommittedMaterialObservation {
            snapshot,
            accounting,
            production_evidence,
        })
    }

    /// Read at most 64 explicitly founded current economic campaigns.
    /// # Errors
    /// Refuses authority, malformed identities, unknown presets or invalid clocks.
    pub fn campaigns(&self) -> Result<Vec<CampaignSummary>, ObserverEconomyError> {
        self.with_catalog(|transaction| {
            let mut presets: Vec<_> = MICHIGAN_CONTENT_PRESETS.iter().map(|p| p.id()).collect();
            presets.push("national-world");
            transaction
                .query(CAMPAIGN_CATALOG_SQL, &[&presets])
                .map_err(|_| ObserverEconomyError::Database)?
                .iter()
                .map(campaign_summary)
                .collect()
        })
    }

    /// One read of the catalog's rows, on a connection of its own whose authority is rechecked.
    pub(super) fn with_catalog<T>(
        &self,
        read: impl FnOnce(&mut Transaction<'_>) -> Result<T, ObserverEconomyError>,
    ) -> Result<T, ObserverEconomyError> {
        let mut config = self.config.clone();
        config
            .connect_timeout(crate::postgres_catalog::CATALOG_CONNECT_TIMEOUT)
            .tcp_user_timeout(crate::postgres_catalog::CATALOG_TCP_USER_TIMEOUT)
            .options(crate::postgres_catalog::CATALOG_STARTUP_OPTIONS);
        let mut client = config
            .connect(NoTls)
            .map_err(|_| ObserverEconomyError::Database)?;
        confine_authority(&mut client, self.visibility)?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|_| ObserverEconomyError::Database)?;
        let result = read(&mut transaction)?;
        transaction
            .commit()
            .map_err(|_| ObserverEconomyError::Database)?;
        Ok(result)
    }

    /// Project exactly the requested committed tick, or the true foundation at zero.
    /// No query substitutes the latest tick. The client cannot request arbitrary SQL.
    /// # Errors
    /// Refuses writer credentials, other scenario foundations, missing ticks, corrupt
    /// integers, missing observer fields or rows, and mismatched campaign identities.
    pub fn snapshot(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
    ) -> Result<ObserverEconomySnapshot, ObserverEconomyError> {
        self.snapshot_with_cursor(campaign, expected_tick, &mut None)
    }

    /// Read with a bounded cache whose contents were authenticated by this reader.
    /// The cache is replaced only after the complete read transaction succeeds.
    /// Cold or historical reads authenticate the prefix in bounded pages.
    /// # Errors
    /// Refuses the same authority, clock and evidence failures as `snapshot`.
    pub fn snapshot_with_cursor(
        &self,
        campaign: CampaignId,
        expected_tick: u64,
        cursor: &mut Option<ObserverMaterialCursor>,
    ) -> Result<ObserverEconomySnapshot, ObserverEconomyError> {
        let mut candidate = if self.visibility == ObserverVisibility::FullObserver {
            cursor.clone()
        } else {
            None
        };
        let tick = i64::try_from(expected_tick).map_err(|_| ObserverEconomyError::TickAbsent)?;
        let mut config = self.config.clone();
        config
            .connect_timeout(crate::postgres_catalog::CATALOG_CONNECT_TIMEOUT)
            .tcp_user_timeout(crate::postgres_catalog::CATALOG_TCP_USER_TIMEOUT)
            .options(crate::postgres_catalog::CATALOG_STARTUP_OPTIONS);
        let mut client = config
            .connect(NoTls)
            .map_err(|_| ObserverEconomyError::Database)?;
        confine_authority(&mut client, self.visibility)?;
        let mut transaction = client
            .build_transaction()
            .isolation_level(IsolationLevel::RepeatableRead)
            .read_only(true)
            .start()
            .map_err(|_| ObserverEconomyError::Database)?;
        if self.visibility == ObserverVisibility::FullObserver {
            // Complete material captures transfer national registers and source bytes.
            // Bound their SQL and Rust admission like runtime material reads;
            // catalog, lock and connection checks keep their five-second limits.
            transaction
                .batch_execute(MATERIAL_READ_TRANSACTION_OPTIONS)
                .map_err(|_| ObserverEconomyError::Database)?;
        }
        let cached_admission = if self.visibility == ObserverVisibility::FullObserver {
            candidate
                .as_ref()
                .and_then(|cursor| cursor.admission(campaign))
                .or(self
                    .foundation
                    .candidate(campaign)
                    .map_err(|_| ObserverEconomyError::ScenarioMismatch)?)
        } else {
            None
        };
        let (foundation_hash, geography_scope, material_header) = read_foundation(
            &mut transaction,
            campaign,
            expected_tick,
            self.visibility,
            cached_admission.as_ref(),
        )?;
        let admission = material_header
            .as_ref()
            .and_then(|header| header.admission.as_ref());
        let (tick_content_hash, envelope_digest) =
            read_commit_identity(&mut transaction, campaign, tick, material_header.is_some())?;
        let counties = counties::read(
            &mut transaction,
            campaign,
            expected_tick,
            self.visibility,
            &geography_scope,
            admission.map(AsRef::as_ref),
        )?;
        let material = if let Some(admission) = admission {
            crate::observer_material::material_observation(
                &mut transaction,
                campaign,
                expected_tick,
                self.visibility,
                admission,
                &mut candidate,
            )?
        } else {
            // Baseline conformance has no material family. Restricted preview
            // keeps material content opaque and publishes no material facts.
            crate::observer_material::MaterialObservation {
                foundation_digest: michigan_economy::digest_hex(
                    material_header
                        .as_ref()
                        .map_or(foundation_hash.as_slice(), |header| {
                            header.foundation_digest.as_slice()
                        }),
                ),
                production: None,
                nominal_world_hash: None,
            }
        };
        transaction
            .commit()
            .map_err(|_| ObserverEconomyError::Database)?;
        if let Some(admitted) = admission {
            self.foundation
                .publish(campaign, admitted.clone())
                .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
        }
        *cursor = candidate;
        Ok(ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: expected_tick,
            foundation_digest: material.foundation_digest,
            nominal_world_hash: material.nominal_world_hash,
            tick_content_hash,
            envelope_digest,
            visibility: self.visibility,
            counties,
            production: material.production,
        })
    }
}

pub(crate) fn read_foundation(
    transaction: &mut impl postgres::GenericClient,
    campaign: CampaignId,
    tick: u64,
    visibility: ObserverVisibility,
    cached: Option<&EconomicContentHandle>,
) -> Result<(Vec<u8>, String, Option<MaterialHeader>), ObserverEconomyError> {
    let foundation = transaction.query_opt("SELECT campaign_id, foundation_sha256, source_sha256, geography_scope FROM public.v_observer_economy_foundation_v1 WHERE campaign_id = $1", &[campaign.as_uuid()]).map_err(|_| ObserverEconomyError::Database)?.ok_or(ObserverEconomyError::CampaignAbsent)?;
    let found_campaign: Uuid = foundation
        .try_get(0)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    if &found_campaign != campaign.as_uuid() {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    let foundation_hash: Vec<u8> = foundation
        .try_get(1)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let scenario_hash: Vec<u8> = foundation
        .try_get(2)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let material_header = crate::observer_material::read_material_header(
        transaction,
        campaign,
        tick,
        visibility,
        cached,
    )?;
    let admission = material_header
        .as_ref()
        .and_then(|header| header.admission.as_ref());
    if material_header.is_some() && admission.is_none() {
        if foundation_hash.len() != 32
            || scenario_hash.len() != 32
            || foundation_hash.iter().all(|b| *b == 0)
            || scenario_hash.iter().all(|b| *b == 0)
        {
            return Err(ObserverEconomyError::ScenarioMismatch);
        }
    } else {
        validate_observer_graph(
            admission.map(AsRef::as_ref),
            &foundation_hash,
            &scenario_hash,
        )?;
    }
    let geography_scope: String = foundation
        .try_get(3)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    if !matches!(
        geography_scope.as_str(),
        "michigan-control" | "national-counties"
    ) {
        return Err(ObserverEconomyError::ScenarioMismatch);
    }
    Ok((foundation_hash, geography_scope, material_header))
}

pub(crate) fn read_commit_identity(
    transaction: &mut impl postgres::GenericClient,
    campaign: CampaignId,
    tick: i64,
    material: bool,
) -> Result<(Option<String>, Option<String>), ObserverEconomyError> {
    if tick == 0 {
        return Ok((None, None));
    }
    let marker = transaction.query_opt("SELECT tick_content_hash, envelope_digest, envelope_layout_version FROM public.v_committed_tick_status_v1 WHERE campaign_id = $1 AND resolve_tick = $2", &[campaign.as_uuid(), &tick]).map_err(|_| ObserverEconomyError::Database)?.ok_or(ObserverEconomyError::TickAbsent)?;
    let content: Vec<u8> = marker
        .try_get(0)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let envelope: Vec<u8> = marker
        .try_get(1)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let layout: i16 = marker
        .try_get(2)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    if (material && layout != 4) || content.len() != 32 || envelope.len() != 32 {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    Ok((
        Some(michigan_economy::digest_hex(&content)),
        Some(michigan_economy::digest_hex(&envelope)),
    ))
}

// Catalog rows expose only safe identities. Dynamic material configuration is
// opaque here; full observation independently reconstructs its stored content.
/// The list of saved campaigns. It never asks for the view's `source_sha256`: the view hashes a save's whole opening
/// for it, tens of megabytes for each, and with some dozens of saves the list ran past the database's time limit.
pub(crate) const CAMPAIGN_CATALOG_SQL: &str = "SELECT header.campaign_id,header.preset_id,header.duration_kind,header.final_period,header.content_sha256,
 header.foundation_sha256,header.continued,COALESCE(max(marker.resolve_tick),0)::bigint AS durable_tick
FROM public.v_material_campaign_identity_v2 AS header
JOIN public.v_observer_economy_foundation_v1 AS graph USING(campaign_id)
LEFT JOIN public.v_committed_tick_status_v1 AS marker ON marker.campaign_id=header.campaign_id
WHERE header.preset_id=ANY($1::text[])
 AND header.campaign_id <> '00000000-0000-0000-0000-000000000000'::uuid
 AND ((header.duration_kind='continuous' AND header.final_period IS NULL) OR (header.duration_kind='finite' AND header.final_period>0))
 AND octet_length(header.content_sha256)=32 AND header.content_sha256<>decode(repeat('00',32),'hex')
 AND octet_length(header.foundation_sha256)=32 AND header.foundation_sha256<>decode(repeat('00',32),'hex')
 AND octet_length(graph.foundation_sha256)=32 AND graph.foundation_sha256<>decode(repeat('00',32),'hex')
GROUP BY header.campaign_id,header.preset_id,header.duration_kind,header.final_period,header.content_sha256,header.foundation_sha256,header.continued
HAVING COALESCE(max(marker.resolve_tick),0)>=0 AND (header.duration_kind='continuous' OR header.continued OR COALESCE(max(marker.resolve_tick),0)<=header.final_period)
 AND bool_and(marker.envelope_layout_version IS NULL OR marker.envelope_layout_version=4)
ORDER BY header.campaign_id LIMIT 64";

pub(crate) fn campaign_summary(row: &Row) -> Result<CampaignSummary, ObserverEconomyError> {
    let campaign: Uuid = row
        .try_get(0)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let preset_id: String = row
        .try_get(1)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let duration = crate::material_runtime::read_duration(row)
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let content: Vec<u8> = row
        .try_get("content_sha256")
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let foundation: Vec<u8> = row
        .try_get("foundation_sha256")
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let continued: bool = row
        .try_get("continued")
        .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    let tick = u64::try_from(
        row.try_get::<_, i64>("durable_tick")
            .map_err(|_| ObserverEconomyError::InvalidProjection)?,
    )
    .map_err(|_| ObserverEconomyError::InvalidProjection)?;
    economic_content::validate_economic_header(
        &preset_id,
        duration,
        continued,
        &content,
        &foundation,
        tick,
    )
    .map_err(|_| ObserverEconomyError::ScenarioMismatch)?;
    if campaign.is_nil() {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    let label = if preset_id == "national-world" {
        "United States and world markets"
    } else {
        MichiganContentPreset::from_id(&preset_id)
            .ok_or(ObserverEconomyError::ScenarioMismatch)?
            .label()
    }
    .to_owned();
    Ok(CampaignSummary {
        id: campaign.to_string(),
        preset: preset_id,
        label,
        durable_tick: tick,
    })
}

pub(crate) fn validate_observer_graph(
    material: Option<&EconomicContentAdmission>,
    graph: &[u8],
    scenario: &[u8],
) -> Result<(), ObserverEconomyError> {
    if let Some(admitted) = material {
        return admitted
            .validate_graph(graph, scenario)
            .map_err(|_| ObserverEconomyError::ScenarioMismatch);
    }
    // A graph-only observer has its own explicit foundation. It never borrows
    // a material preset or admits a predecessor staffed campaign.
    let (expected_graph, expected_scenario) = graph_only_observer_identity()?;
    if graph != expected_graph || scenario != expected_scenario {
        return Err(ObserverEconomyError::ScenarioMismatch);
    }
    Ok(())
}

pub(crate) fn graph_only_observer_identity() -> Result<([u8; 32], [u8; 32]), ObserverEconomyError> {
    type Identity = Result<([u8; 32], [u8; 32]), ObserverEconomyError>;
    static IDENTITY: OnceLock<Identity> = OnceLock::new();
    *IDENTITY.get_or_init(|| {
        let (session, bundle) = crate::michigan_economy::michigan_observer_foundation()
            .map_err(|_| ObserverEconomyError::Reference)?;
        let foundation = CampaignFoundation::capture(&session, bundle)
            .map_err(|_| ObserverEconomyError::Reference)?;
        Ok((
            content_digest::sha256_of(foundation.canonical_bytes()),
            content_digest::sha256_of(foundation.content_bundle().canonical_bytes()),
        ))
    })
}

/// Read the complete county family through the admitted role's fixed view.
/// All rows remain in the caller's one read-only repeatable-read transaction.
pub(crate) fn read_committed_counties(
    transaction: &mut Transaction<'_>,
    campaign: CampaignId,
    expected_tick: u64,
    visibility: ObserverVisibility,
    baselines: &[MichiganCountyEconomy],
) -> Result<Vec<ObserverCountyEconomy>, ObserverEconomyError> {
    let tick = i64::try_from(expected_tick).map_err(|_| ObserverEconomyError::TickAbsent)?;
    let view = match visibility {
        ObserverVisibility::FullObserver => "public.v_observer_county_economy_v1",
        ObserverVisibility::KnownPreview => "public.v_known_county_economy_v1",
    };
    let query = format!("SELECT {SNAPSHOT_COLUMNS} FROM {view} WHERE campaign_id = $1 AND resolve_tick = $2 ORDER BY county_geoid LIMIT 84");
    let rows = transaction
        .query(&query, &[campaign.as_uuid(), &tick])
        .map_err(|_| ObserverEconomyError::Database)?;
    if rows.len() != 83 {
        return Err(ObserverEconomyError::InvalidProjection);
    }
    let mut counties = Vec::with_capacity(83);
    for (row, baseline) in rows.iter().zip(baselines) {
        let row_campaign: Uuid = row
            .try_get(0)
            .map_err(|_| ObserverEconomyError::InvalidProjection)?;
        let row_tick: i64 = row
            .try_get(1)
            .map_err(|_| ObserverEconomyError::InvalidProjection)?;
        let geoid: String = row
            .try_get(2)
            .map_err(|_| ObserverEconomyError::InvalidProjection)?;
        if &row_campaign != campaign.as_uuid() || row_tick != tick || geoid != baseline.county_geoid
        {
            return Err(ObserverEconomyError::InvalidProjection);
        }
        let mut values = [None; 4];
        let mut grants = [false; 4];
        for index in 0..4 {
            values[index] = row
                .try_get::<_, Option<i64>>(index + 3)
                .map_err(|_| ObserverEconomyError::InvalidProjection)?;
            grants[index] = row
                .try_get(index + 7)
                .map_err(|_| ObserverEconomyError::InvalidProjection)?;
        }
        counties.push(project_county(
            baseline,
            expected_tick,
            visibility,
            values,
            grants,
        )?);
    }
    Ok(counties)
}

pub(crate) fn project_county(
    baseline: &MichiganCountyEconomy,
    tick: u64,
    visibility: ObserverVisibility,
    stored: [Option<i64>; 4],
    grants: [bool; 4],
) -> Result<ObserverCountyEconomy, ObserverEconomyError> {
    let baseline_values = [
        baseline.annual_avg_estabs_count,
        baseline.annual_avg_emplvl,
        baseline.total_annual_wages,
        baseline.annual_avg_wkly_wage,
    ];
    let mut values = [None; 4];
    for index in 0..4 {
        if visibility == ObserverVisibility::FullObserver && !grants[index] {
            return Err(ObserverEconomyError::InvalidProjection);
        }
        if !grants[index] {
            if stored[index].is_some() {
                return Err(ObserverEconomyError::InvalidProjection);
            }
            continue;
        }
        values[index] = Some(if tick == 0 {
            if stored[index].is_some() {
                return Err(ObserverEconomyError::InvalidProjection);
            }
            baseline_values[index]
        } else {
            u64::try_from(stored[index].ok_or(ObserverEconomyError::InvalidProjection)?)
                .map_err(|_| ObserverEconomyError::InvalidProjection)?
        });
    }
    Ok(ObserverCountyEconomy {
        county_geoid: baseline.county_geoid.clone(),
        annual_avg_estabs_count: values[0],
        annual_avg_emplvl: values[1],
        total_annual_wages: values[2],
        annual_avg_wkly_wage: values[3],
    })
}

pub(crate) const AUTHORITY_SQL: &str = "SELECT role.rolsuper, role.rolcreatedb, role.rolcreaterole, role.rolreplication, role.rolbypassrls, pg_catalog.pg_has_role(current_user, $1, 'MEMBER'), pg_catalog.pg_has_role(current_user, 'babylon_observer', 'MEMBER') FROM pg_catalog.pg_roles role WHERE role.rolname = current_user";

pub(crate) const HELD_SQL: &str = "WITH RECURSIVE role_closure(oid) AS (SELECT 0::oid UNION SELECT oid FROM pg_catalog.pg_roles WHERE rolname = current_user UNION SELECT membership.roleid FROM pg_catalog.pg_auth_members membership JOIN role_closure ON role_closure.oid = membership.member), restricted AS (SELECT relation.*, namespace.nspname FROM pg_catalog.pg_class relation JOIN pg_catalog.pg_namespace namespace ON namespace.oid = relation.relnamespace WHERE relation.relkind IN ('r','p','v','m','f') AND (namespace.nspname IN ('babylon_state','babylon_meta') OR (namespace.nspname = 'public' AND relation.relname IN ('v_committed_tick_status_v1','v_archive_page_known_v1','v_archive_atom_visible','v_county_card_atoms','v_archive_subject_atoms','v_archive_verification_v1','v_observer_economy_foundation_v1','v_observer_county_economy_v1','v_known_county_economy_v1','v_material_campaign_identity_v2','v_observer_material_state_v1','v_observer_material_foundation_v1','v_archive_revision_known_v2','v_archive_revision_atom_v2','v_archive_revision_grant_v2','v_archive_retention_v2','v_archive_subject_grant_v2','v_archive_revision_index_v2','v_archive_tick_knowledge_v2','v_archive_revision_scope_v2','v_observer_graph_node_v1','v_observer_graph_node_f64_v1','v_observer_graph_component_digest_v1','v_observer_graph_keyframe_v1','v_observer_world_register_v1','v_observer_hex_state_delta_v1','v_observer_territory_state_v1','v_observer_territory_state_field_v1','v_observer_organization_state_v1','v_observer_organization_state_field_v1','v_observer_organization_territory_v1','v_observer_tick_event_v2','v_observer_tick_event_field_v2','v_observer_tick_choice_receipt_v1','v_observer_tick_choice_receipt_branch_v1','v_observer_tick_choice_receipt_carrier_element_v1','v_observer_checkpoint_manifest','v_observer_checkpoint_section_v1','v_observer_archive_dirty_receipt_v1','v_observer_tick_action_batch_v1','v_observer_history_checkpoint_v1','v_observer_money_journal_period_v1','v_observer_money_movement_v1','v_observer_money_movement_total_v1','v_observer_economic_flow_location_v1','v_observer_economic_flow_account_v1','v_observer_economic_company_v1','v_observer_economic_company_member_v1','v_observer_economic_company_claim_v1','v_observer_economic_company_claim_source_v1','v_observer_economic_flow_account_v2','v_observer_economic_payment_v1','v_observer_site_statement_v1','v_observer_site_stock_balance_v1','v_observer_company_accounting_period_v1','v_observer_company_accounting_checkpoint_v1','v_observer_company_statement_balance_v1','v_observer_company_statement_income_v1','v_observer_company_statement_cash_flow_v1','v_observer_company_elimination_v1','v_observer_company_realization_entry_v1','v_observer_labor_period_v1','v_observer_labor_checkpoint_v1','v_observer_labor_node_v1','v_observer_labor_movement_v1','v_observer_labor_position_v1','v_share_market_period_v1','v_share_line_v1','v_observer_share_place_v1','v_observer_causal_event_v1','v_observer_event_decision_v1','v_observer_actor_v1','v_observer_workplace_v1')))) SELECT DISTINCT restricted.nspname || '.' || restricted.relname AS relation_name, acl.privilege_type, acl.is_grantable FROM restricted CROSS JOIN LATERAL pg_catalog.aclexplode(restricted.relacl) acl JOIN role_closure ON role_closure.oid = acl.grantee UNION SELECT restricted.nspname || '.' || restricted.relname, 'OWNERSHIP', false FROM restricted JOIN role_closure ON role_closure.oid = restricted.relowner UNION SELECT restricted.nspname || '.' || restricted.relname, acl.privilege_type, acl.is_grantable FROM restricted JOIN pg_catalog.pg_attribute attribute ON attribute.attrelid = restricted.oid AND attribute.attnum > 0 AND NOT attribute.attisdropped CROSS JOIN LATERAL pg_catalog.aclexplode(attribute.attacl) acl JOIN role_closure ON role_closure.oid = acl.grantee";

pub(crate) fn confine_authority(
    client: &mut Client,
    visibility: ObserverVisibility,
) -> Result<(), ObserverEconomyError> {
    let role = match visibility {
        ObserverVisibility::FullObserver => "babylon_observer",
        ObserverVisibility::KnownPreview => "babylon_reader",
    };
    let flags = client
        .query_one(AUTHORITY_SQL, &[&role])
        .map_err(|_| ObserverEconomyError::Database)?;
    for index in 0..5 {
        if flags
            .try_get::<_, bool>(index)
            .map_err(|_| ObserverEconomyError::Authority)?
        {
            return Err(ObserverEconomyError::Authority);
        }
    }
    if !flags
        .try_get::<_, bool>(5)
        .map_err(|_| ObserverEconomyError::Authority)?
        || (visibility == ObserverVisibility::KnownPreview
            && flags
                .try_get::<_, bool>(6)
                .map_err(|_| ObserverEconomyError::Authority)?)
    {
        return Err(ObserverEconomyError::Authority);
    }
    let rows = client
        .query(HELD_SQL, &[])
        .map_err(|_| ObserverEconomyError::Database)?;
    let observer_views = observer_role_views();
    let mut held = BTreeSet::new();
    for row in rows {
        let relation: String = row
            .try_get(0)
            .map_err(|_| ObserverEconomyError::Authority)?;
        let privilege: String = row
            .try_get(1)
            .map_err(|_| ObserverEconomyError::Authority)?;
        let grantable: bool = row
            .try_get(2)
            .map_err(|_| ObserverEconomyError::Authority)?;
        let allowed = match visibility {
            ObserverVisibility::FullObserver => observer_views.contains(&relation.as_str()),
            ObserverVisibility::KnownPreview => matches!(
                relation.as_str(),
                "public.v_observer_economy_foundation_v1"
                    | "public.v_known_county_economy_v1"
                    | "public.v_material_campaign_identity_v2"
                    | "public.v_committed_tick_status_v1"
                    | "public.v_archive_page_known_v1"
                    | "public.v_archive_atom_visible"
                    | "public.v_county_card_atoms"
                    | "public.v_archive_subject_atoms"
                    | "public.v_archive_verification_v1"
                    | "public.v_archive_revision_known_v2"
                    | "public.v_archive_revision_atom_v2"
                    | "public.v_archive_revision_grant_v2"
                    | "public.v_archive_retention_v2"
                    | "public.v_archive_subject_grant_v2"
                    | "public.v_archive_revision_index_v2"
                    | "public.v_archive_tick_knowledge_v2"
                    | "public.v_archive_revision_scope_v2"
                    | "public.v_share_market_period_v1"
                    | "public.v_share_line_v1"
            ),
        };
        if !allowed || privilege != "SELECT" || grantable {
            return Err(ObserverEconomyError::Authority);
        }
        held.insert(relation);
    }
    let economy_view = match visibility {
        ObserverVisibility::FullObserver => "public.v_observer_county_economy_v1",
        ObserverVisibility::KnownPreview => "public.v_known_county_economy_v1",
    };
    if [
        "public.v_observer_economy_foundation_v1",
        "public.v_committed_tick_status_v1",
        "public.v_material_campaign_identity_v2",
        economy_view,
    ]
    .iter()
    .any(|view| !held.contains(*view))
        || (visibility == ObserverVisibility::FullObserver
            && crate::observer_tick_components::OBSERVER_TICK_COMPONENT_VIEWS
                .iter()
                .chain(crate::money_journal::VIEWS.iter())
                .any(|view| !held.contains(*view)))
    {
        return Err(ObserverEconomyError::Authority);
    }
    Ok(())
}

/// Provision the confined observer group on an already verified current schema.
///
/// # Errors
/// Refuses schema or privilege drift and roles with administrative attributes.
pub fn provision_observer_role(config: &Config) -> Result<(), ObserverEconomyError> {
    postgres_catalog::validate_connection_target(config)
        .map_err(|_| ObserverEconomyError::ConnectionTarget)?;
    let mut client = crate::current_schema::bounded_config(config)
        .connect(NoTls)
        .map_err(|_| ObserverEconomyError::Database)?;
    let mut tx = client
        .build_transaction()
        .isolation_level(IsolationLevel::Serializable)
        .read_only(false)
        .start()
        .map_err(|_| ObserverEconomyError::Database)?;
    tx.query_one(
        "SELECT pg_catalog.pg_advisory_xact_lock($1)",
        &[&crate::SCHEMA_ADVISORY_LOCK_KEY],
    )
    .map_err(|_| ObserverEconomyError::Database)?;
    crate::current_schema::require_current_schema(&mut tx)
        .map_err(|_| ObserverEconomyError::SchemaDrift)?;
    let role = tx.query_opt("SELECT rolsuper, rolcreatedb, rolcreaterole, rolcanlogin, rolreplication, rolbypassrls FROM pg_catalog.pg_roles WHERE rolname = 'babylon_observer'", &[]).map_err(|_| ObserverEconomyError::Database)?;
    if let Some(role) = role {
        for index in 0..6 {
            if role
                .try_get::<_, bool>(index)
                .map_err(|_| ObserverEconomyError::SchemaDrift)?
            {
                return Err(ObserverEconomyError::Authority);
            }
        }
    } else {
        tx.batch_execute("CREATE ROLE babylon_observer NOLOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS").map_err(|_| ObserverEconomyError::Database)?;
    }
    let mut expected = observer_role_views()
        .iter()
        .map(|view| format!("{view}:SELECT"))
        .collect::<Vec<_>>();
    expected.sort_unstable();
    let held =
        crate::reader::census_role_privileges(&mut tx, OBSERVER_ROLE_NAME, "census observer role")
            .map_err(|_| ObserverEconomyError::Authority)?;
    if held.is_empty() {
        let grants = format!(
            "GRANT SELECT ON {} TO babylon_observer",
            observer_role_views().join(", ")
        );
        tx.batch_execute(&grants)
            .map_err(|_| ObserverEconomyError::Database)?;
    } else if held != expected {
        return Err(ObserverEconomyError::Authority);
    }
    crate::current_schema::require_current_schema(&mut tx)
        .map_err(|_| ObserverEconomyError::SchemaDrift)?;
    let observed =
        crate::reader::census_role_privileges(&mut tx, OBSERVER_ROLE_NAME, "verify observer role")
            .map_err(|_| ObserverEconomyError::Authority)?;
    if observed != expected {
        return Err(ObserverEconomyError::Authority);
    }
    tx.commit().map_err(|_| ObserverEconomyError::Database)
}

pub(crate) fn observer_role_views() -> Vec<&'static str> {
    let mut views = vec![
        "public.v_observer_economy_foundation_v1",
        "public.v_observer_county_economy_v1",
        "public.v_committed_tick_status_v1",
        "public.v_material_campaign_identity_v2",
        "public.v_observer_material_state_v1",
        "public.v_observer_material_foundation_v1",
    ];
    views.extend(crate::observer_tick_components::OBSERVER_TICK_COMPONENT_VIEWS);
    views.extend(crate::money_journal::VIEWS);
    views.extend(crate::causal_events::VIEWS);
    views
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn material_headers_bind_the_matching_graph_and_graph_only_is_separate() {
        let (graph, scenario) = graph_only_observer_identity().expect(
            "the fixture call `graph_only_observer_identity` succeeds for the authored inputs",
        );
        assert!(validate_observer_graph(None, &graph, &scenario).is_ok());
        for preset in MICHIGAN_CONTENT_PRESETS
            .into_iter()
            .filter(|preset| !preset.delivery().is_statewide())
        {
            let entry = preset
                .admitted(&crate::test_support::catalog())
                .expect("the fixture admits the authored value");
            assert!(validate_observer_graph(
                Some(&entry),
                &entry.graph_digest,
                &entry.source_digest
            )
            .is_ok());
            let baseline_only =
                validate_observer_graph(None, &entry.graph_digest, &entry.source_digest);
            assert_eq!(baseline_only, Err(ObserverEconomyError::ScenarioMismatch));
            for other in MICHIGAN_CONTENT_PRESETS
                .into_iter()
                .filter(|preset| !preset.delivery().is_statewide())
            {
                let other = other
                    .admitted(&crate::test_support::catalog())
                    .expect("the fixture admits the authored value");
                assert_eq!(
                    validate_observer_graph(
                        Some(&entry),
                        &other.graph_digest,
                        &other.source_digest
                    )
                    .is_ok(),
                    entry.graph_digest == other.graph_digest
                );
            }
        }
    }
    #[test]
    fn foundation_grants_mask_individual_fields_before_values_exist() {
        let baseline = &michigan_economy::michigan_economy()
            .expect("the Michigan economy fixture builds")
            .counties()[0];
        let row = project_county(
            baseline,
            0,
            ObserverVisibility::KnownPreview,
            [None; 4],
            [true, false, true, false],
        )
        .expect("the fixture projection accepts the authored input");
        assert_eq!(row.annual_avg_estabs_count, Some(214));
        assert_eq!(row.annual_avg_emplvl, None);
        assert_eq!(row.total_annual_wages, Some(62_042_985));
        assert_eq!(row.annual_avg_wkly_wage, None);
    }
    #[test]
    fn committed_values_never_fallback_to_baseline_or_turn_missing_into_zero() {
        let baseline = &michigan_economy::michigan_economy()
            .expect("the Michigan economy fixture builds")
            .counties()[0];
        assert_eq!(
            project_county(
                baseline,
                1,
                ObserverVisibility::FullObserver,
                [Some(1), None, Some(3), Some(4)],
                [true; 4]
            ),
            Err(ObserverEconomyError::InvalidProjection)
        );
        assert_eq!(
            project_county(
                baseline,
                1,
                ObserverVisibility::FullObserver,
                [Some(-1), Some(2), Some(3), Some(4)],
                [true; 4]
            ),
            Err(ObserverEconomyError::InvalidProjection)
        );
        let row = project_county(
            baseline,
            1,
            ObserverVisibility::KnownPreview,
            [Some(1), None, Some(3), None],
            [true, false, true, false],
        )
        .expect("the fixture projection accepts the authored input");
        assert_eq!(row.annual_avg_estabs_count, Some(1));
        assert_eq!(row.annual_avg_emplvl, None);
    }
    #[test]
    fn leaked_ungiven_value_is_refused_even_if_ui_would_hide_it() {
        let baseline = &michigan_economy::michigan_economy()
            .expect("the Michigan economy fixture builds")
            .counties()[0];
        assert_eq!(
            project_county(
                baseline,
                1,
                ObserverVisibility::KnownPreview,
                [Some(1); 4],
                [true, false, true, true]
            ),
            Err(ObserverEconomyError::InvalidProjection)
        );
    }
}
