//! Leaf implementation for the parent module; public paths stay on the parent.

use super::decision_host::{AskedAhead, DecisionHost, MayAsk};
use super::{envelope, observer_actions, open, runtime_checkpoint, MaterialComponentIdentity};
use crate::causal_events::CausalEventError;
use crate::organizer_runtime::{ClosedFundReceipts, OrganizerBodyAttribution};
use babylon_graph::stable_element::StableElementResolver;
use babylon_practice_contract::OrganizerPeriodJournal;
use babylon_practice_contract::OrganizerPeriodJournalEntries;

use super::observer_endpoints::AuthenticatedPreviousMaterialTick;

use crate::stored_tick::{StoredEvent, StoredTickReadSource, StoredTickRelation};

use crate::CommittedTickReceipt;

use crate::checkpoint::{CommittedFullCheckpoint, CommittedResolveTick};
use crate::committed_tick_envelope::CommittedTickRowFamilies;
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::foundation::{CampaignFoundation, FoundationContentBundle};
use crate::graph_keyframe::{AdmittedGraph, GraphComponentDigests, GraphKeyframe};
use crate::history_checkpoint;
use crate::identity::CampaignId;
use crate::material_envelope::CommittedMaterialTickAttestation;
use crate::money_journal::{ClosedPeriodWorld, GameRecords};
use crate::observer_reader::{ClosedPeriod, GameViews, Making, SavedViews, SeenPeriod};
use crate::production_projection::diagnostics::{self, Stage};
use crate::production_projection::history::OrderHistory;
use crate::production_projection::{self, CompletedPeriod, ProductionProjectionError};
use crate::receipt_storage::AdmittedReceipts;
use crate::runtime::RustPersistenceRuntimeError;
use crate::stored_tick;

use crate::material_storage;
use crate::material_storage::EncodedMaterial;
use crate::state_storage::TypedLookup;

use babylon_bsl::structural_verbs::CollectingSink;

use babylon_graph::hypergraph_store::HypergraphStore;

use babylon_graph::stable_state::StableGraphState;

use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialCircuitState;

use babylon_practice_contract::CountyGovernmentTerms;
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_practice_contract::OrganizerConfig;
use babylon_practice_contract::OrganizerState;
use babylon_practice_contract::StateForces;

use babylon_tick::choice_receipt::ChoiceReceipt;

use babylon_tick::material_replay::{
    CommittedPeriod, IdentifiedMaterialTick, MaterialCommitError, MaterialReplayError,
    MaterialReplaySession, PreparedMaterialTick,
};
use babylon_tick::material_world::{
    self, MaterialReceiptHandle, MaterialTickReceipts, MaterialWorldError, MaterialWorldRegister,
};
use babylon_tick::replay_session::{ReplayCommitDisposition, ReplayTickSession};
use babylon_tick::shared::Shared;

use postgres::fallible_iterator::FallibleIterator as _;
use postgres::{Config, GenericClient, NoTls};

use crate::class_hours_keyframe::ClassHoursKeyframe;
use crate::economic_content::{EconomicContentAdmission, EconomicContentHandle};
#[cfg(test)]
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_economy::MichiganEconomyError;
use crate::michigan_material::MichiganMaterialError;
use crate::runtime;
use crate::runtime::CapturedCampaignFoundation;
use crate::semantic_batches;
use crate::semantic_batches::SemanticBatchError;
use crate::simulation_experiment::ExperimentProfile;
use crate::CurrentSchemaError;
use crate::PendingArchiveReceipt;
use babylon_kernel::content_digest;
use babylon_tick::material_staffing::StaffingComposition;
use babylon_tick::material_state::MaterialStateRows;
use envelope::CanonicalMaterialFoundation;
use material_storage::AdmittedReceiptWitness;
use material_storage::DecodedPeriodLookup;
use material_storage::LookupAnchor;
use material_storage::MaterialStorageWitnesses;
use material_storage::OpeningRegister;
use postgres::error::SqlState;
use postgres::Client;
use postgres::Row;
use postgres::Transaction;
use runtime_checkpoint::CapturedRuntimeCheckpoint;
use std::borrow::Cow;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};

use crate::advance_timing::{AdvanceTiming, PreparationTiming, PublicationTiming, SchemaTiming};
use stored_tick::CapturedArchiveReceiptRows;
use stored_tick::CapturedCheckpointRows;
use stored_tick::CapturedChoiceReceiptRows;
use stored_tick::CapturedEventRows;
use stored_tick::CapturedGraphState;
use stored_tick::CapturedMaterialRows;
use stored_tick::CheckpointSections;

/// Actual operational stage starts; these observations never enter canonical output.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum MaterialAdvanceStage {
    PreparingCommitments,
    ResolvingEconomy,
    PreparingStorage,
    SavingPeriod,
}

pub(crate) const FOUNDATION_DOMAIN: &[u8] = b"babylon.material-campaign-foundation.v3\0";

pub(crate) const WRITER_CONNECT_TIMEOUT: Duration = Duration::from_secs(5);

pub(crate) const WRITER_TCP_USER_TIMEOUT: Duration = Duration::from_secs(30);

// Tick computation is detached before these transactions begin. Individual
// material statements get a larger budget than catalog checks.
// Match the catalog reader's JIT setting: every fresh writer connection checks
// the same census, whose compilation cost is not amortized across ticks.
pub(crate) const WRITER_STARTUP_OPTIONS: &str =
    "-c search_path=pg_catalog -c quote_all_identifiers=off \
    -c statement_timeout=120000ms -c lock_timeout=5000ms \
    -c idle_in_transaction_session_timeout=120000ms -c jit=off";

pub(crate) fn bounded_material_writer_config(
    config: &Config,
) -> Result<Config, MaterialRuntimeError> {
    // Validate the caller before introducing trusted startup settings. Never
    // accept caller options merely because they resemble our timeout values.
    crate::postgres_catalog::validate_connection_target(config).map_err(|error| {
        RustPersistenceRuntimeError::CurrentSchema(CurrentSchemaError::ConnectionTarget(error))
    })?;
    let mut bounded = config.clone();
    bounded
        .connect_timeout(WRITER_CONNECT_TIMEOUT)
        .tcp_user_timeout(WRITER_TCP_USER_TIMEOUT)
        .options(WRITER_STARTUP_OPTIONS);
    Ok(bounded)
}

/// Pinned authored identity; quantities remain in the complete material register.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MaterialFoundationSpec {
    pub preset_id: String,
    pub duration: babylon_kernel::clock::CampaignDuration,
    pub content_digest: [u8; 32],
}

/// One captured definition set, its authorized opening and staffing authority.
///
/// The catalog is derived exactly once from the captured sources; every register
/// in the campaign is admitted and advanced beneath it.
pub(crate) struct AdmittedMaterial {
    pub(crate) catalog: MaterialCatalog,
    pub(crate) state: MaterialCircuitState,
    pub(crate) staffing: StaffingComposition,
    /// Explicit organizer authority captured beside the material opening.
    pub(crate) organizer: Option<(OrganizerConfig, OrganizerState)>,
}

/// Fresh tick-zero owners and their exact combined foundation.
pub struct MaterialRuntimeFoundation {
    pub(crate) graph: ReplayTickSession<HypergraphStore>,
    pub(crate) graph_foundation: CampaignFoundation,
    pub(crate) register: MaterialWorldRegister,
    pub(super) spec: MaterialFoundationSpec,
    digest: [u8; 32],
    pub(super) labor: StaffingComposition,
    /// The one immutable definition set shared by every period of this campaign.
    pub(super) catalog: MaterialCatalog,
    /// The state and federal forces, recomputed from the captured content at every admission and
    /// never stored (ADR347 E.2).
    pub(crate) forces: StateForces,
    /// The county's government terms its campaign captured (ADR364), held beside the register and
    /// never in its bytes: read again from the stored catalog whenever the foundation opens.
    county_government: Option<CountyGovernmentTerms>,
}

/// Precise successor refusal classes. No fallback to a graph-only campaign.
#[derive(Debug)]
pub enum MaterialRuntimeError {
    Graph(RustPersistenceRuntimeError),
    Replay(MaterialReplayError),
    Register(MaterialWorldError),
    Storage(material_storage::Error),
    Database(postgres::Error),
    DatabaseLockRefused(postgres::Error),
    DatabaseStatementCanceled(postgres::Error),
    SchemaDrift,
    FoundationMismatch,
    #[cfg(test)]
    InjectedCommitLoss,
    LegacyCampaign,
    MissingCampaign,
    AlreadyExists,
    TailConflict,
    InvalidCheckpoint,
    Bounds,
    OrganizerStorage,
    OrganizerObserverProjectionRefused,
    /// The period's causal events or decision bodies could not be stored.
    CausalEvents(CausalEventError),
    MichiganEconomy(MichiganEconomyError),
    MichiganMaterial(MichiganMaterialError),
}

impl std::fmt::Display for MaterialRuntimeError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "material runtime refused: {self:?}")
    }
}

impl std::error::Error for MaterialRuntimeError {}

impl From<RustPersistenceRuntimeError> for MaterialRuntimeError {
    fn from(error: RustPersistenceRuntimeError) -> Self {
        Self::Graph(error)
    }
}

impl From<MaterialReplayError> for MaterialRuntimeError {
    fn from(error: MaterialReplayError) -> Self {
        Self::Replay(error)
    }
}

impl From<MaterialWorldError> for MaterialRuntimeError {
    fn from(error: MaterialWorldError) -> Self {
        Self::Register(error)
    }
}

impl From<SemanticBatchError> for MaterialRuntimeError {
    fn from(error: SemanticBatchError) -> Self {
        Self::Graph(error.into())
    }
}

impl From<material_storage::Error> for MaterialRuntimeError {
    fn from(value: material_storage::Error) -> Self {
        Self::Storage(value)
    }
}

impl From<postgres::Error> for MaterialRuntimeError {
    fn from(error: postgres::Error) -> Self {
        if error.code() == Some(&SqlState::LOCK_NOT_AVAILABLE) {
            Self::DatabaseLockRefused(error)
        } else if error.code() == Some(&SqlState::QUERY_CANCELED) {
            Self::DatabaseStatementCanceled(error)
        } else {
            Self::Database(error)
        }
    }
}

/// Exact SQL representation; null means continuous only with its explicit tag.
pub(crate) fn duration_columns(
    duration: babylon_kernel::clock::CampaignDuration,
) -> Result<(&'static str, Option<i64>), MaterialRuntimeError> {
    use babylon_kernel::clock::CampaignDuration;
    duration
        .validate()
        .map_err(|_| MaterialRuntimeError::Bounds)?;
    match duration {
        CampaignDuration::Continuous => Ok(("continuous", None)),
        CampaignDuration::Finite { final_period } => Ok((
            "finite",
            Some(i64::try_from(final_period).map_err(|_| MaterialRuntimeError::Bounds)?),
        )),
    }
}

pub(crate) fn read_duration(
    row: &Row,
) -> Result<babylon_kernel::clock::CampaignDuration, MaterialRuntimeError> {
    use babylon_kernel::clock::CampaignDuration;
    let kind: String = row.try_get("duration_kind")?;
    let final_period: Option<i64> = row.try_get("final_period")?;
    let value = match (kind.as_str(), final_period) {
        ("continuous", None) => CampaignDuration::Continuous,
        ("finite", Some(period)) => CampaignDuration::Finite {
            final_period: u64::try_from(period)
                .map_err(|_| MaterialRuntimeError::FoundationMismatch)?,
        },
        _ => return Err(MaterialRuntimeError::FoundationMismatch),
    };
    value
        .validate()
        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
    Ok(value)
}

pub(crate) fn validate_foundation_spec(
    spec: &MaterialFoundationSpec,
) -> Result<(), MaterialRuntimeError> {
    if spec.preset_id.is_empty()
        || spec.preset_id.len() > 128
        || !spec
            .preset_id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        || spec.duration.validate().is_err()
    {
        return Err(MaterialRuntimeError::Bounds);
    }
    Ok(())
}

impl MaterialRuntimeFoundation {
    /// Capture a foundation whose content explicitly uses the current tagged source encoding.
    /// # Errors
    /// Refuses invalid graph, material register, spec or aggregate bounds.
    pub fn capture(
        graph: ReplayTickSession<HypergraphStore>,
        bundle: FoundationContentBundle,
        state: MaterialCircuitState,
        spec: MaterialFoundationSpec,
    ) -> Result<Self, MaterialRuntimeError> {
        validate_foundation_spec(&spec)?;
        let graph_foundation = CampaignFoundation::capture(&graph, bundle)?;
        let admitted = admitted_material(&graph_foundation, &spec)?;
        let register = MaterialWorldRegister::try_new(&admitted.catalog, 0, state)?;
        Self::from_parts(graph, graph_foundation, admitted, register, spec)
    }

    /// Capture the initial register authorized by the economic source.
    /// # Errors
    /// Refuses invalid captured source identities or opening graph/material composition.
    pub(crate) fn capture_economic_opening(
        graph: ReplayTickSession<HypergraphStore>,
        bundle: FoundationContentBundle,
        spec: MaterialFoundationSpec,
    ) -> Result<Self, MaterialRuntimeError> {
        validate_foundation_spec(&spec)?;
        let graph_foundation = CampaignFoundation::capture(&graph, bundle)?;
        let admitted = admitted_material(&graph_foundation, &spec)?;
        let source = graph_foundation
            .content_bundle()
            .economic_catalog()
            .ok_or(MaterialRuntimeError::FoundationMismatch)?;
        let mut register =
            MaterialWorldRegister::try_new(&admitted.catalog, 0, admitted.state.clone())?;
        if let Some((config, state)) = &admitted.organizer {
            register = register.with_organizer(
                &admitted.catalog,
                config.clone(),
                state.clone(),
                OrganizerPeriodJournal::empty(),
            )?;
        }
        if let Some(venue) = source.initial_public_venue().map_err(|error| {
            MaterialRuntimeError::Graph(RustPersistenceRuntimeError::EconomicCatalog(error))
        })? {
            register = register.with_public_venue(&admitted.catalog, venue, None)?;
        }
        if let Some(city_pd) = source
            .initial_city_pd(&admitted.catalog, register.state(), graph.stable_resolver())
            .map_err(|error| {
                MaterialRuntimeError::Graph(RustPersistenceRuntimeError::EconomicCatalog(error))
            })?
        {
            register =
                register.with_city_pd(&admitted.catalog, city_pd, graph.stable_resolver())?;
        }
        if let Some(county_review) = source.initial_county_review().map_err(|error| {
            MaterialRuntimeError::Graph(RustPersistenceRuntimeError::EconomicCatalog(error))
        })? {
            register = register.with_county_review(
                &admitted.catalog,
                county_review,
                Some(graph.stable_resolver()),
            )?;
        }
        if let Some(pay_fight) = source.initial_pay_fight() {
            register = register.with_pay_fight(
                &admitted.catalog,
                pay_fight,
                Some(graph.stable_resolver()),
            )?;
        }
        if let Some(class_hours) = source.initial_class_hours() {
            register = register.with_class_hours(
                &admitted.catalog,
                class_hours,
                Some(graph.stable_resolver()),
            )?;
        }
        Self::from_parts(graph, graph_foundation, admitted, register, spec)
    }

    // Both initial capture and stored reconstruction use this exact encoder.
    // Callers first prove that graph_foundation describes the prepared graph.
    fn from_parts(
        graph: ReplayTickSession<HypergraphStore>,
        graph_foundation: CampaignFoundation,
        admitted: AdmittedMaterial,
        register: MaterialWorldRegister,
        spec: MaterialFoundationSpec,
    ) -> Result<Self, MaterialRuntimeError> {
        validate_foundation_spec(&spec)?;
        if graph.completed_tick() != 0 || register.completed_tick() != 0 {
            return Err(MaterialRuntimeError::FoundationMismatch);
        }
        graph
            .validate_material_cycle()
            .map_err(|error| MaterialRuntimeError::Replay(MaterialReplayError::Graph(error)))?;
        register.validate_city_pd_resolver(&admitted.catalog, graph.stable_resolver())?;
        let AdmittedMaterial {
            catalog,
            state,
            staffing: labor,
            organizer,
        } = admitted;
        let captured_city_pd = graph_foundation
            .content_bundle()
            .economic_catalog()
            .and_then(|catalog| catalog.city_pd_config());
        let county_government = graph_foundation
            .content_bundle()
            .economic_catalog()
            .map(CapturedEconomicCatalog::initial_county_government)
            .transpose()
            .map_err(|_| MaterialRuntimeError::FoundationMismatch)?
            .flatten();
        let forces = match graph_foundation.content_bundle().economic_catalog() {
            Some(source) => source.state_forces().map_err(|error| {
                MaterialRuntimeError::Graph(RustPersistenceRuntimeError::EconomicCatalog(error))
            })?,
            None => StateForces::default(),
        };
        let (expected_venue, expected_city_pd, expected_county_review, expected_pay_fight) =
            match graph_foundation.content_bundle().economic_catalog() {
                Some(source) => (
                    source
                        .initial_public_venue()
                        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?,
                    source
                        .initial_city_pd(&catalog, &state, graph.stable_resolver())
                        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?,
                    source
                        .initial_county_review()
                        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?,
                    source.initial_pay_fight(),
                ),
                None => (None, None, None, None),
            };
        // The class layer opens with nothing remembered, exactly where its sources seed it.
        let expected_class_hours = graph_foundation
            .content_bundle()
            .economic_catalog()
            .and_then(CapturedEconomicCatalog::initial_class_hours);
        if register.state() != &state
            || register.catalog_digest() != catalog.catalog_digest()
            || register.organizer_config() != organizer.as_ref().map(|(config, _)| config)
            || register.organizer_state() != organizer.as_ref().map(|(_, state)| state)
            || register.city_pd().map(|pd| &pd.config) != captured_city_pd
            || register.public_venue() != expected_venue.as_ref()
            || register.city_pd() != expected_city_pd.as_ref()
            || register.county_review() != expected_county_review.as_ref()
            || register.pay_fight() != expected_pay_fight.as_ref()
            || register.class_hours() != expected_class_hours.as_ref()
        {
            return Err(MaterialRuntimeError::FoundationMismatch);
        }
        let digest = CanonicalMaterialFoundation::new(
            spec.preset_id.as_bytes(),
            spec.duration,
            &spec.content_digest,
            graph_foundation.canonical_bytes(),
            register.canonical_bytes(),
        )?
        .digest();
        Ok(Self {
            graph,
            graph_foundation,
            register,
            spec,
            digest,
            labor,
            catalog,
            forces,
            county_government,
        })
    }
    /// Reconstruct from the exact captured components, through the same path as
    /// a durable open, without reading current authored experiment inputs.
    /// # Errors
    /// Refuses any component, source, register or aggregate identity mismatch.
    pub fn reconstruct_captured(&self) -> Result<Self, MaterialRuntimeError> {
        let original = &self.graph_foundation;
        let bundle = original.content_bundle();
        let text = |bytes: &[u8]| {
            std::str::from_utf8(bytes)
                .map(str::to_owned)
                .map_err(|_| MaterialRuntimeError::FoundationMismatch)
        };
        let session = text(original.replay_session_identity().as_bytes())?;
        let graph = CampaignFoundation::from_persisted(
            original.stable_graph_bytes().to_vec(),
            original.world_register_bytes().to_vec(),
            original.resolver_manifest_bytes().to_vec(),
            original.prepared_environment_bytes().to_vec(),
            &session,
            i64::from_be_bytes(original.rng_seed().to_be_bytes()),
            original.content_digest().defines_hash,
            original.content_digest().rules_hash,
            *original.reference_digest().as_bytes(),
            bundle.canonical_bytes(),
            content_digest::sha256_of(original.canonical_bytes()),
        )?;
        reconstruct_material_foundation(
            StoredMaterialFoundation {
                spec: self.spec.clone(),
                initial_register_bytes: self.register.canonical_bytes().to_vec(),
                foundation_digest: self.digest,
                graph_foundation_digest: content_digest::sha256_of(original.canonical_bytes()),
            },
            graph,
            self.digest,
        )
    }
    #[must_use]
    pub const fn digest(&self) -> [u8; 32] {
        self.digest
    }
    pub(crate) fn canonical_encoding(
        &self,
    ) -> Result<CanonicalMaterialFoundation<'_>, MaterialRuntimeError> {
        CanonicalMaterialFoundation::new(
            self.spec.preset_id.as_bytes(),
            self.spec.duration,
            &self.spec.content_digest,
            self.graph_foundation.canonical_bytes(),
            self.register.canonical_bytes(),
        )
    }
    /// Return the complete canonical length without allocating an export.
    /// # Errors
    /// Refuses invalid canonical component bounds or duration.
    pub fn canonical_len(&self) -> Result<usize, MaterialRuntimeError> {
        Ok(self.canonical_encoding()?.len())
    }
    /// Allocate the complete binary export only for its caller's lifetime.
    /// # Errors
    /// Refuses invalid canonical framing or an allocation failure.
    pub fn export_canonical_bytes(&self) -> Result<Vec<u8>, MaterialRuntimeError> {
        self.canonical_encoding()?.export()
    }
    #[must_use]
    pub const fn initial_register(&self) -> &MaterialWorldRegister {
        &self.register
    }
    #[must_use]
    pub const fn spec(&self) -> &MaterialFoundationSpec {
        &self.spec
    }
    #[must_use]
    pub const fn graph_foundation(&self) -> &CampaignFoundation {
        &self.graph_foundation
    }
    pub(crate) fn opening_graph_state(
        &self,
    ) -> Result<babylon_graph::stable_state::StableGraphState, MaterialRuntimeError> {
        self.graph
            .stable_graph_state()
            .map_err(|_| MaterialRuntimeError::FoundationMismatch)
    }
    /// Exact labor authority decoded from the admitted stored definitions.
    #[must_use]
    pub const fn labor(&self) -> &StaffingComposition {
        &self.labor
    }
    /// The immutable authored definitions every period of this campaign shares.
    #[must_use]
    pub const fn material_catalog(&self) -> &MaterialCatalog {
        &self.catalog
    }
    /// Consume the exact foundation into its admitted graph and labor authority.
    /// # Errors
    /// Refuses invalid initial clocks or material replay bounds.
    pub fn into_session(
        self,
    ) -> Result<MaterialReplaySession<HypergraphStore>, MaterialRuntimeError> {
        self.into_played().map(|(session, _)| session)
    }
    /// The session that plays the campaign, and what the campaign's own views go on reading of its founding.
    pub(super) fn into_played(
        self,
    ) -> Result<(MaterialReplaySession<HypergraphStore>, GameViews), MaterialRuntimeError> {
        let capture = self
            .graph_foundation
            .into_content_bundle()
            .into_economic_catalog();
        let grants = capture
            .as_deref()
            .map(crate::national_economy::grants::capture)
            .transpose()
            .map_err(RustPersistenceRuntimeError::EconomicCatalog)?
            .flatten();
        let views = GameViews::of(capture, &self.register);
        let mut session = MaterialReplaySession::new(
            self.graph,
            self.register,
            self.catalog,
            self.digest,
            self.spec.duration,
            self.labor,
        )?
        .with_food(crate::national_economy::commodity_good_id("food"))
        .with_forces(self.forces)?
        .with_county_government(self.county_government)?;
        if let Some(grants) = grants {
            session = session.with_grant_opening(grants);
        }
        Ok((session, views))
    }
    /// The county's government terms the campaign captured (ADR364), if its game has them.
    #[must_use]
    pub const fn county_government(&self) -> Option<&CountyGovernmentTerms> {
        self.county_government.as_ref()
    }
}

/// Canonical writer for explicitly founded circuit campaigns.
pub struct DurableMaterialRuntime {
    pub(super) config: Config,
    pub(super) campaign: CampaignId,
    pub(super) session: MaterialReplaySession<HypergraphStore>,
    pub(crate) lookup: OpeningRegister,
    pub(super) lookup_chain: [u8; 32],
    pub(super) tail: Option<IdentifiedMaterialTick>,
    pub(super) tail_envelope_digest: Option<[u8; 32]>,
    pub(super) last_receipt: Option<crate::CommittedTickReceipt>,
    pub(super) last_choice_receipts: Vec<babylon_tick::choice_receipt::ChoiceReceipt>,
    /// The receipts that name a fund in the last period committed or restored (PER-403), where the campaign
    /// keeps a strike fund. The register keeps none of them.
    pub(crate) closed_fund: Option<ClosedFundReceipts>,
    pub(crate) body_attribution: Option<OrganizerBodyAttribution>,
    /// The observer's order history after the completed tick, folded as its replay folds it.
    /// Absent once unknown (a campaign stored before checkpoints, or a refused fold): the
    /// runtime then stores periods without a history checkpoint and observers replay them.
    pub(super) history: Option<Shared<OrderHistory>>,
    /// The decision-model host (Amendment AN; PER-398), when the host installed one: asked for
    /// City PD's odds at each advance. Absent, City PD keeps its rotation.
    pub(super) decision: Option<DecisionHost>,
    /// The host while it asks for the next period's odds ahead of it. Before `views`, so a game that ends stops it
    /// before it waits for the last view.
    pub(super) asked: Option<AskedAhead>,
    /// The records of the campaign's periods, which the game that plays it stores itself (ADR465 R7).
    pub(super) records: GameRecords,
    /// The full views of the campaign's periods, which the game that plays it makes itself (ADR399).
    pub(super) views: GameViews,
}

/// What a prepared period stores, beside the rows of its graph report.
struct PreparedStorage {
    encoded: EncodedMaterial,
    class_hours: Option<ClassHoursKeyframe>,
    history_bytes: Option<Vec<u8>>,
    envelope: CommittedMaterialTickAttestation,
}

impl DurableMaterialRuntime {
    /// Store the records of every period played from here on, as the game does for the campaign it plays. A tool
    /// that only plays periods leaves them to their publisher.
    pub fn store_own_records(&mut self, storage: &Config) {
        self.records.play(storage);
        if !self.records.catch_up(&self.session.shared_catalog()) {
            self.ready_records();
        }
    }

    /// Make the full view of every period played from here on in `views`, as the game does for the campaign it plays.
    pub fn make_own_views(&mut self, views: Option<SavedViews>) {
        self.views.play(views);
    }

    /// Have what the next period's records go on from.
    fn ready_records(&mut self) {
        self.records.ready(
            self.campaign,
            self.session.catalog(),
            (self.session.material(), self.tail.as_ref()),
        );
    }

    /// Ask `host` for City PD's odds at each advance, as the player's settings allow.
    pub fn set_decision_host(&mut self, host: Option<DecisionHost>) {
        self.asked = None;
        self.decision = host;
    }

    /// Install both foundation components in one transaction, without an implicit tick.
    /// # Errors
    /// Refuses absent authority, existing graph-only campaigns, mismatched foundation or DB failure.
    pub fn create(
        config: &Config,
        campaign: CampaignId,
        foundation: MaterialRuntimeFoundation,
    ) -> Result<Self, MaterialRuntimeError> {
        Self::create_with_admission(config, campaign, foundation, false)
    }
    /// Lifecycle New requires absence under the same founding lock/transaction.
    pub(crate) fn create_new(
        config: &Config,
        campaign: CampaignId,
        foundation: MaterialRuntimeFoundation,
    ) -> Result<Self, MaterialRuntimeError> {
        Self::create_with_admission(config, campaign, foundation, true)
    }
    fn create_with_admission(
        config: &Config,
        campaign: CampaignId,
        foundation: MaterialRuntimeFoundation,
        require_absent: bool,
    ) -> Result<Self, MaterialRuntimeError> {
        if foundation
            .register
            .organizer_config()
            .is_some_and(|organizer| organizer.campaign_id != *campaign.canonical_bytes())
        {
            return Err(MaterialRuntimeError::FoundationMismatch);
        }
        let lookup = OpeningRegister::from_opening(&foundation.register)
            .map_err(material_storage::Error::State)?;
        let initial_lookup_chain = material_storage::initial_lookup_chain(&lookup)?;
        let bounded = bounded_material_writer_config(config)?;
        let mut client = bounded.connect(NoTls)?;
        runtime::verify_runtime_schema_client(&mut client)?;
        let mut tx = client.transaction()?;
        tx.batch_execute(
            "SET LOCAL search_path TO pg_catalog; SET LOCAL synchronous_commit TO on",
        )?;
        tx.query_one(
            "SELECT pg_catalog.pg_advisory_xact_lock($1)",
            &[&crate::SCHEMA_ADVISORY_LOCK_KEY],
        )?;
        let existed=tx.query_opt("SELECT campaign_id FROM babylon_state.campaign WHERE campaign_id=$1::uuid FOR UPDATE",&[campaign.as_uuid()])?.is_some();
        if existed && require_absent {
            return Err(MaterialRuntimeError::AlreadyExists);
        }
        if existed {
            let stored = hydrate_material_foundation(&mut tx, campaign, foundation.digest())?;
            if !stored
                .canonical_encoding()?
                .matches_encoding(&foundation.canonical_encoding()?)
            {
                return Err(MaterialRuntimeError::FoundationMismatch);
            }
            if read_tail_tick(&mut tx, campaign)? != 0 {
                return Err(MaterialRuntimeError::TailConflict);
            }
        } else {
            runtime::insert_campaign_foundation_rows(
                &mut tx,
                campaign,
                &foundation.graph_foundation,
            )?;
            let opening_graph = foundation.opening_graph_state()?;
            crate::graph_storage::seed(
                &mut tx,
                campaign,
                opening_graph.rows().nodes(),
                opening_graph.rows().node_f64(),
            )?;
            drop(opening_graph);
            let opening_rows = foundation
                .graph
                .current_material_state_rows()
                .map_err(|error| MaterialRuntimeError::Replay(MaterialReplayError::Graph(error)))?;
            crate::territory_storage::seed(&mut tx, campaign, opening_rows.territories().rows())?;
            drop(opening_rows);
            let (duration_kind, final_period) = duration_columns(foundation.spec.duration)?;
            tx.execute("INSERT INTO babylon_state.material_campaign_foundation_v3 (campaign_id,preset_id,duration_kind,final_period,content_sha256,initial_register_bytes,foundation_sha256) VALUES ($1::uuid,$2,$3,$4,$5,$6,$7)",&[campaign.as_uuid(),&foundation.spec.preset_id,&duration_kind,&final_period,&&foundation.spec.content_digest[..],&foundation.register.canonical_bytes(),&&foundation.digest[..]])?;
        }
        // Staffed rule ownership is fallible: refuse before any founding rows
        // become durable, so dropping this transaction also removes enrollment.
        crate::organizer_archive::insert_projection(&mut tx, campaign, &foundation.register)?;
        crate::campaign_names::insert(&mut tx, campaign, &foundation)?;
        let body_attribution = crate::organizer_runtime::opening_body_attribution(&foundation);
        let records = GameRecords::at_opening(&foundation);
        let (session, views) = foundation.into_played()?;
        tx.commit()?;
        let history = OrderHistory::from_opening(session.catalog(), session.material().state())
            .ok()
            .map(Shared::of);
        Ok(Self {
            config: bounded,
            campaign,
            session,
            lookup,
            lookup_chain: initial_lookup_chain,
            tail: None,
            tail_envelope_digest: None,
            last_receipt: None,
            last_choice_receipts: Vec::new(),
            closed_fund: None,
            body_attribution,
            history,
            decision: None,
            asked: None,
            records,
            views,
        })
    }
    /// Reconstruct the stored foundation and hydrate the latest complete V3 checkpoint.
    /// The expected digest is supplied by the caller's content-admission policy;
    /// reopening never substitutes a newly constructed scenario or material state.
    /// # Errors
    /// Refuses old campaigns, gaps, altered component rows, identity mismatch or missing checkpoints.
    pub fn open(
        config: &Config,
        campaign: CampaignId,
        expected_foundation_digest: [u8; 32],
    ) -> Result<Self, MaterialRuntimeError> {
        Self::open_with_foundation_admission(
            config,
            campaign,
            |snapshot| {
                capture_material_foundation_components(
                    snapshot,
                    campaign,
                    expected_foundation_digest,
                    FoundationReadSource::Runtime,
                )
                .map(|captured| (captured, ()))
            },
            |captured, ()| captured.admit(),
        )
    }

    /// Capture the complete foundation/checkpoint in one consistent snapshot,
    /// then authenticate and restore outside SQL transactions. The detached
    /// result is refused if a fresh foundation or committed marker differs.
    pub(crate) fn open_with_foundation_admission<C>(
        config: &Config,
        campaign: CampaignId,
        capture: impl FnOnce(
            &mut Transaction<'_>,
        ) -> Result<(CapturedMaterialFoundation, C), MaterialRuntimeError>,
        admit: impl FnOnce(
            CapturedMaterialFoundation,
            C,
        ) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError>,
    ) -> Result<Self, MaterialRuntimeError> {
        open::restore(config, campaign, capture, admit)
    }
    pub(crate) fn organizer_connection(&self) -> Result<Client, MaterialRuntimeError> {
        self.config
            .connect(NoTls)
            .map_err(MaterialRuntimeError::from)
    }
    #[must_use]
    pub const fn session(&self) -> &MaterialReplaySession<HypergraphStore> {
        &self.session
    }
    #[must_use]
    pub const fn campaign_id(&self) -> CampaignId {
        self.campaign
    }
    #[must_use]
    pub const fn tail(&self) -> Option<&IdentifiedMaterialTick> {
        self.tail.as_ref()
    }
    pub(crate) const fn tail_envelope_digest(&self) -> Option<[u8; 32]> {
        self.tail_envelope_digest
    }
    /// Whether the next committed period stores an observer history checkpoint beside it.
    #[must_use]
    pub const fn stores_history_checkpoints(&self) -> bool {
        self.history.is_some()
    }
    /// Store every later period without an observer history checkpoint, as a campaign saved
    /// before checkpoints were stored does: observers replay such periods from the founding.
    /// Nothing returns a runtime to storing them; a campaign reopened from such a save stores
    /// none either. It writes saves of the older shape, for the tests that read them.
    pub fn stop_storing_history_checkpoints(&mut self) {
        self.history = None;
    }
    /// Keep playing past the finite campaign's final period, which stays its verdict period
    /// (ADR370). The choice is recorded durably before the session runs on, once the final
    /// period is the durable tail; recording it again changes nothing.
    /// # Errors
    /// Refuses a continuous campaign or a tail short of the final period (`Bounds`), a durable
    /// tail other than the session's (`TailConflict`), and database failure.
    pub fn continue_past_final_period(&mut self) -> Result<(), MaterialRuntimeError> {
        let Some(final_period) = self.session.duration().final_period() else {
            return Err(MaterialRuntimeError::Bounds);
        };
        if self.session.completed_tick() != final_period {
            return Err(MaterialRuntimeError::Bounds);
        }
        let verdict = i64::try_from(final_period).map_err(|_| MaterialRuntimeError::Bounds)?;
        let mut client = self.config.connect(NoTls)?;
        let mut tx = client.transaction()?;
        tx.batch_execute(
            "SET LOCAL search_path TO pg_catalog; SET LOCAL synchronous_commit TO on",
        )?;
        // Serialize with period installation, as the advance does.
        let locked = tx.query_opt(
            "SELECT campaign_id FROM babylon_state.material_campaign_foundation_v3
             WHERE campaign_id=$1::uuid FOR NO KEY UPDATE",
            &[self.campaign.as_uuid()],
        )?;
        if locked.is_none() {
            return Err(MaterialRuntimeError::MissingCampaign);
        }
        runtime::verify_runtime_schema_client(&mut tx)?;
        if read_tail_tick(&mut tx, self.campaign)? != final_period {
            return Err(MaterialRuntimeError::TailConflict);
        }
        tx.execute(
            "INSERT INTO babylon_state.material_campaign_continuation_v1 (campaign_id,verdict_period) \
             VALUES ($1::uuid,$2) ON CONFLICT (campaign_id) DO NOTHING",
            &[self.campaign.as_uuid(), &verdict],
        )?;
        tx.commit()?;
        self.session.continue_past_final_period()?;
        Ok(())
    }

    /// Process-local diagnostics for the last acknowledged tick.
    #[must_use]
    pub const fn diagnostic_receipt(&self) -> Option<&crate::CommittedTickReceipt> {
        self.last_receipt.as_ref()
    }

    /// Recompose the exact graph state bound to the current acknowledged receipt.
    ///
    /// This observation stays separate from the bounded receipt so persistence
    /// acknowledgements remain identity- and value-free. The caller must present
    /// the current runtime tail, and recomposition must reproduce its sealed
    /// post-tick graph digest before any state is returned.
    ///
    /// # Errors
    /// Refuses a receipt for any other tick, graph-state recomposition failure,
    /// or a recomposed digest that differs from the acknowledged graph digest.
    pub fn observe_committed_graph_state(
        &self,
        receipt: &CommittedTickReceipt,
    ) -> Result<StableGraphState, RustPersistenceRuntimeError> {
        if self.tail.as_ref().map(IdentifiedMaterialTick::resolve_tick)
            != Some(receipt.resolve_tick().get())
        {
            return Err(
                RustPersistenceRuntimeError::ObservationNotCurrentCommittedTail {
                    receipt_tick: receipt.resolve_tick().get(),
                    current_tail: self.tail.as_ref().map(IdentifiedMaterialTick::resolve_tick),
                },
            );
        }
        let observed = self.observe_current_stable_graph_state()?;
        if observed.digest().as_bytes() != &receipt.result_stable_graph_digest() {
            return Err(RustPersistenceRuntimeError::ObservationGraphDigestMismatch);
        }
        Ok(observed)
    }

    /// Borrow detailed choice evidence for the just-acknowledged process-local tick.
    ///
    /// This is an optional post-commit operational observation seam. It never
    /// participates in adjudication, hashing, persistence, retry, or restart.
    ///
    /// # Errors
    /// Refuses a receipt other than the current tail or detail not retained by
    /// this process (for example immediately after reopening a campaign).
    pub fn observe_committed_choice_receipts(
        &self,
        receipt: &CommittedTickReceipt,
    ) -> Result<&[ChoiceReceipt], RustPersistenceRuntimeError> {
        if self.tail.as_ref().map(IdentifiedMaterialTick::resolve_tick)
            != Some(receipt.resolve_tick().get())
        {
            return Err(
                RustPersistenceRuntimeError::ObservationNotCurrentCommittedTail {
                    receipt_tick: receipt.resolve_tick().get(),
                    current_tail: self.tail.as_ref().map(IdentifiedMaterialTick::resolve_tick),
                },
            );
        }
        if self.last_receipt.as_ref() != Some(receipt)
            || self.last_choice_receipts.len() != receipt.choice_receipt_count()
        {
            return Err(RustPersistenceRuntimeError::ObservationChoiceReceiptUnavailable);
        }
        Ok(&self.last_choice_receipts)
    }

    /// Recompose the runtime's current stable graph without mutating it.
    ///
    /// This unbound observation supports capturing a pre-tick state. A caller
    /// must bind its digest to the next acknowledged receipt before exposing
    /// any derived values.
    ///
    /// # Errors
    /// Refuses any stable-identity, topology, numeric, bound, or allocation
    /// failure while recomposing the current graph.
    pub fn observe_current_stable_graph_state(
        &self,
    ) -> Result<StableGraphState, RustPersistenceRuntimeError> {
        self.session
            .graph_session()
            .stable_graph_state()
            .map_err(|_| RustPersistenceRuntimeError::ReplayTick)
    }

    /// Prepare both owners, durably commit all eight families, then publish both.
    /// # Errors
    /// Refuses stale state, adjudication, row bounds or database failures without live publication.
    // Keep candidate preparation, marker-last ordering and ambiguous-commit
    // reconciliation visible together as one authoritative transaction.
    pub fn advance_and_commit(
        &mut self,
        sink: &mut CollectingSink,
        actions: &OrderedPracticeActionBatch,
    ) -> Result<IdentifiedMaterialTick, MaterialRuntimeError> {
        self.advance_and_commit_with_progress(sink, actions, &mut |_| {})
    }

    /// Observe genuine stage starts without changing detached preparation or durable publication.
    /// # Errors
    /// Returns the same admission, material and persistence refusals as `advance_and_commit`.
    #[allow(
        clippy::too_many_lines,
        reason = "`advance_and_commit_with_progress` keeps one authored sequence in a single place"
    )]
    pub fn advance_and_commit_with_progress(
        &mut self,
        sink: &mut CollectingSink,
        actions: &OrderedPracticeActionBatch,
        progress: &mut dyn FnMut(MaterialAdvanceStage),
    ) -> Result<IdentifiedMaterialTick, MaterialRuntimeError> {
        let started = Instant::now();
        let mut detail = AdvanceTiming::default();
        let next_period = self
            .session
            .completed_tick()
            .checked_add(1)
            .ok_or(MaterialRuntimeError::Bounds)?;
        progress(MaterialAdvanceStage::ResolvingEconomy);
        self.views.finish_last();
        // Before City PD is asked: what a game still owed after a stop is made with the worlds of several periods in
        // memory, and the model never stands beside those.
        self.ready_records();
        let pending = if self.has_organizer() {
            let mut client = self.organizer_connection()?;
            crate::organizer_runtime::pending(&mut client, self.campaign, next_period)?
        } else {
            None
        };
        // Asked once, after the close and before the period (Amendment AN, A6): the committed
        // decision keeps what the roll used, so nothing here is asked again on replay.
        let odds = if let Some(asked) = self.asked.take() {
            let (host, odds) = asked.answer(self.session.material());
            self.decision = host;
            odds
        } else {
            self.decision
                .as_mut()
                .and_then(|host| host.city_pd_odds(self.session.material()))
        };
        let mut candidate = self.session.prepare_advance_with_recorded_odds(
            actions,
            pending.as_ref(),
            None,
            odds.as_ref(),
        )?;
        let adjudicated = Instant::now();
        progress(MaterialAdvanceStage::PreparingStorage);
        let identity = *candidate.identity();
        let mut diagnostic = crate::CommittedTickReceipt::from_material_candidate(&candidate)?;
        let choices = candidate.graph_report().report().choice_receipts.clone();
        detail.preparation.diagnostic_choices = adjudicated.elapsed();
        let from = PlayedFrom {
            campaign: self.campaign,
            session: &self.session,
            lookup: &self.lookup,
            lookup_chain: self.lookup_chain,
            history: self.history.as_deref(),
        };
        let start = PeriodStart {
            from,
            closing: &candidate,
            read: ReadPeriod::default(),
        };
        // Said before the period is committed, so whoever finds the period waits for its view.
        let making = self.views.closing(self.campaign);
        let recorded = self.records.are_kept();
        let tick_sql =
            i64::try_from(identity.resolve_tick()).map_err(|_| MaterialRuntimeError::Bounds)?;
        let mut client = self.config.connect(NoTls)?;
        let mut tx = client.transaction()?;
        // It stands idle while the world is still being encoded, and a slow machine takes minutes for that.
        tx.batch_execute(
            "SET LOCAL search_path TO pg_catalog; SET LOCAL synchronous_commit TO on; \
             SET LOCAL idle_in_transaction_session_timeout TO '900s'",
        )?;
        let AdvanceTiming {
            preparation,
            schema,
            publication,
        } = &mut detail;
        let (graph_stands, graph) = mpsc::channel();
        let (storage, opening_graph, closed_fund, graph_rows) = thread::scope(|scope| {
            let (start, tx) = (&start, &mut tx);
            let graph_rows = scope
                .spawn(move || store_graph(tx, start, tick_sql, &graph, (schema, publication)));
            // The period's storage asks for the orders after it last, so they are joined beside it.
            scope.spawn(|| start.orders());
            let opening_graph = making
                .as_ref()
                .map(|_| scope.spawn(|| start.from.session.graph_session().stable_graph_state()));
            let closed_fund = scope.spawn(|| start.closed_fund());
            let storage = prepare_storage(start, preparation, graph_stands);
            (
                storage,
                opening_graph.and_then(|work| work.join().ok()?.ok()),
                closed_fund.join().unwrap_or(Err(MaterialWorldError::Wire)),
                graph_rows
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            )
        });
        let closed_fund = closed_fund?;
        // The view is made from these once the period is committed. The bytes that the period is stored from can go.
        if making.is_some() {
            start.completed();
        }
        let read = start.read;
        candidate.let_go_of_receipt_bytes();
        candidate.let_go_of_register_bytes()?;
        let ReadPeriod {
            receipts,
            completed,
            orders,
        } = read;
        let history = orders.into_inner().flatten().map(Shared::of);
        let receipts = receipts.into_inner().flatten().map(Shared::of);
        let recorded = recorded.then(|| receipts.clone()).flatten();
        let seen = making.and_then(|making| {
            Some((
                SeenPeriod {
                    opening_graph: opening_graph?,
                    receipts: receipts?,
                    completed: completed.into_inner().flatten()?,
                    orders: history.clone()?,
                },
                making,
            ))
        });
        let PreparedStorage {
            encoded,
            class_hours,
            history_bytes,
            envelope,
        } = storage?;
        graph_rows?;
        let prepared = Instant::now();
        progress(MaterialAdvanceStage::SavingPeriod);
        // Serialize period installation and organizer admission without blocking financial foreign keys.
        let locked = tx.query_opt(
            "SELECT campaign_id FROM babylon_state.material_campaign_foundation_v3
             WHERE campaign_id=$1::uuid FOR NO KEY UPDATE",
            &[self.campaign.as_uuid()],
        )?;
        if locked.is_none() {
            return Err(MaterialRuntimeError::MissingCampaign);
        }
        let serialized = Instant::now();
        let timing = [started, adjudicated, prepared, serialized];
        let durable = read_tail_tick(&mut tx, self.campaign)?;
        if durable == identity.resolve_tick() {
            let stored = read_stored_material_tick(
                &mut tx,
                self.campaign,
                durable,
                &self.session,
                &self.lookup,
            )?;
            if stored.envelope != envelope
                || stored.lookup_identity != material_storage::lookup_identity(&encoded.lookup)?
                || stored.lookup_chain != encoded.lookup_chain
            {
                return Err(MaterialRuntimeError::TailConflict);
            }
            tx.rollback()?;
            let (period, _) = self
                .session
                .commit_prepared_and_keep(sink, candidate, |_, _| {
                    Ok::<_, MaterialRuntimeError>(
                        ReplayCommitDisposition::ReconciledAfterAmbiguousCommit,
                    )
                })
                .map_err(commit_error)?;
            let ack = period.identity;
            self.lookup_chain = encoded.lookup_chain;
            self.tail = Some(ack);
            self.tail_envelope_digest = Some(envelope.digest());
            self.history = history;
            diagnostic.acknowledge(ReplayCommitDisposition::ReconciledAfterAmbiguousCommit);
            self.last_receipt = Some(diagnostic);
            self.last_choice_receipts = choices;
            self.closed_fund = closed_fund;
            // An earlier advance stored this period, so its records are somebody else's to go on from.
            self.records.let_go();
            self.work_ahead(period, seen, envelope.digest());
            detail.publication.reconciliation = Some(serialized.elapsed());
            record_advance_timing(self.campaign, ack.resolve_tick(), timing, &detail);
            return Ok(ack);
        }
        if durable != self.session.completed_tick() {
            return Err(MaterialRuntimeError::TailConflict);
        }
        if crate::organizer_runtime::pending(&mut tx, self.campaign, identity.resolve_tick())?
            != pending
        {
            return Err(MaterialRuntimeError::TailConflict);
        }
        detail.publication.tail_admission = serialized.elapsed();
        let material_started = Instant::now();
        tx.execute("INSERT INTO babylon_state.material_tick_v3 (campaign_id,resolve_tick,identity_bytes,register_storage_bytes,receipt_storage_bytes,lookup_delta_bytes) VALUES ($1::uuid,$2,$3,$4,$5,$6)",&[self.campaign.as_uuid(),&tick_sql,&identity.canonical_bytes(),&encoded.register_storage_bytes,&encoded.receipt_storage_bytes,&encoded.lookup_delta_bytes])?;
        // The ledger's frame is kept beside the tail and the period before it only (PER-412).
        if let Some(keyframe) = &class_hours {
            tx.execute(
                "INSERT INTO babylon_state.class_hours_keyframe_v1 \
                 (campaign_id, resolve_tick, codec, decoded_length, decoded_sha256, frame) \
                 VALUES ($1::uuid, $2, $3, $4, $5, $6)",
                &[
                    self.campaign.as_uuid(),
                    &tick_sql,
                    &crate::class_hours_keyframe::CLASS_HOURS_KEYFRAME_CODEC_ZSTD,
                    &keyframe.decoded_length,
                    &&keyframe.decoded_sha256[..],
                    &keyframe.frame,
                ],
            )?;
            tx.execute(
                crate::class_hours_keyframe::PRUNE_CLASS_HOURS_KEYFRAMES,
                &[self.campaign.as_uuid(), &tick_sql],
            )?;
        }
        drop(class_hours);
        if let Some(bytes) = &history_bytes {
            tx.execute("INSERT INTO babylon_state.history_checkpoint_v1 (campaign_id,resolve_tick,checkpoint_bytes) VALUES ($1::uuid,$2,$3)",&[self.campaign.as_uuid(),&tick_sql,bytes])?;
        }
        drop(history_bytes);
        detail.publication.material_register_receipt = material_started.elapsed();
        let organizer_started = Instant::now();
        crate::organizer_archive::insert_projection(
            &mut tx,
            self.campaign,
            candidate.material().register(),
        )?;
        if let Some(pending) = &pending {
            let affected = tx.execute("UPDATE babylon_state.organizer_command_v1 SET consumed_period=$3 WHERE campaign_id=$1 AND nonce=$2 AND consumed_period IS NULL", &[self.campaign.as_uuid(), &&pending.command.nonce[..], &tick_sql])?;
            if affected != 1 {
                return Err(MaterialRuntimeError::TailConflict);
            }
        }
        crate::causal_events::insert_period_events(
            &mut tx,
            self.campaign,
            tick_sql,
            identity.tick_content_hash().as_bytes(),
            candidate.events(),
        )
        .map_err(MaterialRuntimeError::CausalEvents)?;
        detail.publication.organizer = organizer_started.elapsed();
        let catalog_started = Instant::now();
        crate::metadata::advance_campaign_catalog_tick(
            &mut tx,
            self.campaign,
            tick_sql - 1,
            tick_sql,
        )?;
        detail.publication.catalog = catalog_started.elapsed();
        let scope = candidate
            .graph_report()
            .result_stable_graph()
            .scenario_scope()
            .to_owned();
        let components = MaterialComponentIdentity::from_session(self.session.graph_session());
        let resolver = self.session.graph_session().stable_resolver().clone();
        let (period, disposition) = self
            .session
            .commit_prepared_and_keep(sink, candidate, |_, catalog| {
                commit_material_envelope(
                    tx,
                    &self.config,
                    self.campaign,
                    &identity,
                    &envelope,
                    MaterialReadAuthority {
                        scope: &scope,
                        foundation_digest: identity.foundation_digest(),
                        components: &components,
                        opening: &self.lookup,
                        catalog,
                        resolver: &resolver,
                        lookup_chain: None,
                        witnesses: [None, None],
                        receipt_witness: None,
                        previous: None,
                    },
                    MaterialCommitObservation {
                        expected_lookup: (&encoded.lookup, encoded.lookup_chain),
                        timing: &mut detail.publication,
                    },
                )
            })
            .map_err(commit_error)?;
        let ack = period.identity;
        self.lookup_chain = encoded.lookup_chain;
        self.tail = Some(ack);
        self.tail_envelope_digest = Some(envelope.digest());
        self.history = history;
        diagnostic.acknowledge(disposition);
        self.last_receipt = Some(diagnostic);
        self.last_choice_receipts = choices;
        self.closed_fund = closed_fund;
        self.records
            .committed(ClosedPeriodWorld::of(self.campaign, &period, recorded));
        self.work_ahead(period, seen, envelope.digest());
        record_advance_timing(self.campaign, ack.resolve_tick(), timing, &detail);
        Ok(ack)
    }

    /// Have the full view of a committed period made, and then City PD's odds for the next one asked for, while the
    /// player reads and plans. One after the other, because each asks for more than a gigabyte of memory.
    fn work_ahead(
        &mut self,
        period: CommittedPeriod,
        seen: Option<(SeenPeriod, Making)>,
        envelope: [u8; 32],
    ) {
        self.asked = self
            .decision
            .take()
            .map(|host| AskedAhead::after(host, period.closing.clone()));
        let may_ask = self.asked.as_ref().map(AskedAhead::may_ask);
        let ask = move || {
            if let Some(may_ask) = may_ask {
                // A question that is called off needs no word.
                let _ = may_ask.send(MayAsk::Now);
            }
        };
        let Some((seen, making)) = seen else {
            ask();
            return;
        };
        let closed = ClosedPeriod {
            campaign: self.campaign,
            period,
            seen,
            envelope,
        };
        self.views.committed(closed, making, ask);
    }
}

/// Where a period goes on from.
#[derive(Clone, Copy)]
struct PlayedFrom<'a> {
    campaign: CampaignId,
    session: &'a MaterialReplaySession<HypergraphStore>,
    lookup: &'a OpeningRegister,
    lookup_chain: [u8; 32],
    history: Option<&'a OrderHistory>,
}

/// What anyone has read of a period that is being prepared, each part once.
#[derive(Default)]
struct ReadPeriod {
    /// The period's receipts. `None` where they can't be read.
    receipts: OnceLock<Option<MaterialTickReceipts>>,
    /// The period's own orders and what moved on them. `None` where they don't carry one world to the other.
    completed: OnceLock<Option<CompletedPeriod>>,
    /// The orders after the period. `None` where they can't be worked out.
    orders: OnceLock<Option<OrderHistory>>,
}

/// A period that is being prepared: where it goes on from, and the world it closes with.
struct PeriodStart<'a> {
    from: PlayedFrom<'a>,
    closing: &'a PreparedMaterialTick<HypergraphStore>,
    read: ReadPeriod,
}

impl PeriodStart<'_> {
    fn receipts(&self) -> Option<&MaterialTickReceipts> {
        self.read
            .receipts
            .get_or_init(|| {
                material_world::decode_material_receipts(self.closing.material().receipt_bytes())
                    .ok()
            })
            .as_ref()
    }

    /// What the strike fund and the news of pay read of the period.
    fn closed_fund(&self) -> Result<Option<ClosedFundReceipts>, MaterialWorldError> {
        let prepared = self.closing.material();
        match self.receipts() {
            Some(receipts) => ClosedFundReceipts::of_decoded(prepared.register(), receipts),
            // Receipts that can't be read are refused where the fund reads them.
            None => ClosedFundReceipts::of_close(prepared),
        }
    }

    /// Joining a country's orders takes several seconds, so the orders after the period and its view read one join.
    fn completed(&self) -> Option<&CompletedPeriod> {
        self.read
            .completed
            .get_or_init(|| {
                diagnostics::timed_projection(
                    Stage::LifecycleOrders,
                    self.closing.identity().resolve_tick(),
                    || {
                        production_projection::complete(
                            self.from.session.catalog(),
                            self.from.session.material().state(),
                            self.closing.material().register().state(),
                            self.receipts().ok_or(ProductionProjectionError::State)?,
                        )
                    },
                )
                .ok()
            })
            .as_ref()
    }

    /// Whoever asks first works them out, and the others wait for that.
    fn orders(&self) -> Option<&OrderHistory> {
        self.read
            .orders
            .get_or_init(|| {
                history_checkpoint::orders_after(
                    self.from.history,
                    self.from.session.catalog(),
                    self.from.session.material().state(),
                    self.closing.material().register().state(),
                    self.receipts()?,
                    self.completed()?,
                )
            })
            .as_ref()
    }
}

/// Encode everything the period stores, before its transaction opens. The graph's families and the envelope that closes
/// the period are made beside the world's own storage. The envelope waits for one thing of it: the digest of the order
/// history, which stands last in both. The graph's part goes to `graph_stands` as soon as it is made.
fn prepare_storage(
    start: &PeriodStart<'_>,
    preparation: &mut PreparationTiming,
    graph_stands: Sender<GraphStorage>,
) -> Result<PreparedStorage, MaterialRuntimeError> {
    let (history_stands, history) = mpsc::channel();
    let (sealed, material) = thread::scope(|scope| {
        let timing = &mut *preparation;
        let sealed = scope.spawn(move || seal_storage(start, timing, &graph_stands, &history));
        let material = encode_world(start, &history_stands);
        // Nobody waits for the order history of a world that can't be stored.
        drop(history_stands);
        (
            sealed
                .join()
                .unwrap_or_else(|panic| std::panic::resume_unwind(panic)),
            material,
        )
    });
    // The world's own refusal comes first: without its order history the envelope is not the period's.
    let (material, envelope) = (material?, sealed?);
    preparation.material_encode = material.encode;
    preparation.history_checkpoint = material.history;
    preparation.history_checkpoint_bytes = material.history_bytes.as_ref().map(Vec::len);
    Ok(PreparedStorage {
        encoded: material.encoded,
        class_hours: material.class_hours,
        history_bytes: material.history_bytes,
        envelope,
    })
}

/// The graph's part of a period's storage.
struct GraphStorage {
    checkpoint: CommittedFullCheckpoint,
    digests: GraphComponentDigests,
    keyframe: GraphKeyframe,
}

/// Store the graph's rows of a period while its world is still being encoded, because they wait for nothing of it. The
/// rest of the period follows in the same transaction, and nobody sees either before it is committed. Whoever stores the
/// same period at the same time waits for the graph's names first, and then finds the period stored.
fn store_graph(
    tx: &mut Transaction<'_>,
    start: &PeriodStart<'_>,
    tick: i64,
    graph: &Receiver<GraphStorage>,
    (schema, publication): (&mut SchemaTiming, &mut PublicationTiming),
) -> Result<(), MaterialRuntimeError> {
    runtime::verify_runtime_schema_client_timed(tx, schema)?;
    crate::graph_storage::lock_lookups(tx, start.from.campaign)?;
    // Where the period doesn't follow the stored ones, or its storage is refused, the caller says so.
    if read_tail_tick(tx, start.from.campaign)? != start.from.session.completed_tick() {
        return Ok(());
    }
    let Ok(graph) = graph.recv() else {
        return Ok(());
    };
    let started = Instant::now();
    runtime::insert_typed_tick_pre_marker_rows(
        tx,
        start.from.campaign,
        tick,
        start.closing.graph_report(),
        &graph.checkpoint,
        &runtime::PeriodGraphStorage {
            digests: &graph.digests,
            keyframe: &graph.keyframe,
        },
        start.closing.identity().tick_content_hash(),
        publication,
    )?;
    publication.typed_families = started.elapsed();
    Ok(())
}

/// The world's part of a period's storage, and how long it took.
struct EncodedWorld {
    encoded: EncodedMaterial,
    class_hours: Option<ClassHoursKeyframe>,
    history_bytes: Option<Vec<u8>>,
    encode: Duration,
    history: Duration,
}

fn encode_world(
    start: &PeriodStart<'_>,
    history_stands: &Sender<Option<[u8; 32]>>,
) -> Result<EncodedWorld, MaterialRuntimeError> {
    let encode_started = Instant::now();
    let material = start.closing.material();
    let (register, receipt_bytes) = (material.register(), material.receipt_bytes());
    let admitted = match start.receipts() {
        Some(receipts) => AdmittedReceipts::of_decoded(receipt_bytes, receipts, Some(register)),
        // The storage says why it can't take them.
        None => AdmittedReceipts::new(receipt_bytes, Some(register)),
    }
    .map_err(material_storage::Error::from)?;
    let encoded = material_storage::encode_admitted(
        register,
        &admitted,
        start.from.lookup,
        start.from.lookup_chain,
    )?;
    let class_hours =
        ClassHoursKeyframe::compose(register).map_err(|_| MaterialRuntimeError::Bounds)?;
    let encode = encode_started.elapsed();
    let history_started = Instant::now();
    let history_bytes = start.orders().and_then(|orders| {
        history_checkpoint::checkpoint_bytes(
            orders,
            start.closing.identity(),
            history_checkpoint::LookupChains {
                previous: start.from.lookup_chain,
                current: encoded.lookup_chain,
            },
        )
    });
    // The envelope may have been refused already, and then nobody listens.
    let _ = history_stands.send(history_bytes.as_deref().map(history_checkpoint::digest));
    Ok(EncodedWorld {
        encoded,
        class_hours,
        history_bytes,
        encode,
        history: history_started.elapsed(),
    })
}

fn seal_storage(
    start: &PeriodStart<'_>,
    timing: &mut PreparationTiming,
    graph_stands: &Sender<GraphStorage>,
    history: &Receiver<Option<[u8; 32]>>,
) -> Result<CommittedMaterialTickAttestation, MaterialRuntimeError> {
    let candidate = start.closing;
    let identity = candidate.identity();
    let tick = CommittedResolveTick::try_from(identity.resolve_tick())
        .map_err(|_| MaterialRuntimeError::Bounds)?;
    let checkpoint_started = Instant::now();
    let checkpoint =
        CommittedFullCheckpoint::capture(start.from.campaign, tick, candidate.graph_report())?;
    timing.full_checkpoint = checkpoint_started.elapsed();
    let families_started = Instant::now();
    let families = runtime::prepare_committed_tick_timed(candidate.graph_report(), timing)?;
    timing.report_families = families_started.elapsed();
    let digests = *families.graph_digests();
    let keyframe_started = Instant::now();
    let keyframe = GraphKeyframe::compose(candidate.graph_report().result_stable_graph())
        .map_err(|_| MaterialRuntimeError::Bounds)?;
    timing.graph_keyframe = keyframe_started.elapsed();
    // Nobody listens where the period doesn't follow the stored ones.
    let _ = graph_stands.send(GraphStorage {
        checkpoint,
        digests,
        keyframe,
    });
    let families_started = Instant::now();
    let families = families.into_material_families(identity.tick_content_hash())?;
    timing.envelope_families = families_started.elapsed();
    let envelope_started = Instant::now();
    // The envelope binds the register's stored form: a register with the class layer's ledger names the
    // ledger's frame by its length and SHA-256, which every period keeps (PER-412).
    let envelope = CommittedMaterialTickAttestation::of(
        start.from.campaign,
        identity,
        families,
        &candidate
            .material()
            .register()
            .stored_form()
            .map_err(|_| MaterialRuntimeError::Bounds)?,
        candidate.material().receipt_bytes(),
        // Without a word there is no world to store, and the caller refuses the period for that.
        || history.recv().ok().flatten(),
    )?;
    timing.envelope = envelope_started.elapsed();
    Ok(envelope)
}

pub(crate) struct MaterialCommitObservation<'observation> {
    expected_lookup: (&'observation TypedLookup, [u8; 32]),
    timing: &'observation mut PublicationTiming,
}

fn refresh_first_publication_statistics(
    tx: &mut Transaction<'_>,
    campaign: CampaignId,
    tick: i64,
) -> Result<(), MaterialRuntimeError> {
    if tick != 1 {
        return Ok(());
    }
    // Chunk rows can represent thousands of logical values before automatic
    // analysis runs. Populate their estimates before the deferred marker checks.
    let refresh_started = Instant::now();
    let refreshed = tx.batch_execute(
        "ANALYZE babylon_state.event_field_chunk_v1 (campaign_id,resolve_tick,value_tag,event_ordinals); \
         ANALYZE babylon_state.event_parent_chunk_v1 (campaign_id,resolve_tick,event_ordinals); \
         ANALYZE babylon_state.event_text_lookup_v1 (campaign_id,text_id,first_tick); \
         ANALYZE babylon_state.event_key_lookup_v1 (campaign_id,key_id,first_tick); \
         ANALYZE babylon_state.graph_string_lookup_v1 (campaign_id,string_id,first_tick); \
         ANALYZE babylon_state.tick_choice_receipt_v1 (campaign_id,resolve_tick,encounter_ordinal); \
         ANALYZE babylon_state.tick_commit (campaign_id,resolve_tick); \
         ANALYZE babylon_state.territory_tick_membership_v1 (campaign_id,resolve_tick,definition_id); \
         ANALYZE babylon_state.graph_node_chunk_v1 (campaign_id,resolve_tick,vector_id,ordinal); \
         ANALYZE babylon_state.graph_node_f64_chunk_v1 (campaign_id,resolve_tick,vector_id,qname_id,ordinal); \
         ANALYZE babylon_state.graph_node_vector_v1 (campaign_id,vector_id,node_ids,first_tick); \
         ANALYZE babylon_state.graph_node_lookup_v1 (campaign_id,node_id,name_id,type_id,first_tick)",
    );
    let refresh_elapsed = refresh_started.elapsed();
    if std::env::var("BABYLON_TIMINGS").as_deref() == Ok("1") {
        eprintln!(
            "babylon-publication-statistics campaign={} period={tick} first_positive=true refresh_us={} sql_completed={}",
            campaign.as_uuid(),
            refresh_elapsed.as_micros(),
            refreshed.is_ok(),
        );
    }
    refreshed?;
    Ok(())
}

// Commit the marker last, then reconcile an ambiguous acknowledgement against
// the complete authenticated candidate before permitting live publication.
pub(crate) fn commit_material_envelope(
    mut tx: Transaction<'_>,
    config: &Config,
    campaign: CampaignId,
    identity: &IdentifiedMaterialTick,
    envelope: &CommittedMaterialTickAttestation,
    authority: MaterialReadAuthority<'_, '_>,
    observation: MaterialCommitObservation<'_>,
) -> Result<ReplayCommitDisposition, MaterialRuntimeError> {
    let MaterialCommitObservation {
        expected_lookup: (expected_lookup, expected_lookup_chain),
        timing,
    } = observation;
    let MaterialReadAuthority {
        scope,
        components,
        opening,
        catalog,
        resolver,
        ..
    } = authority;
    let tick = i64::try_from(identity.resolve_tick()).map_err(|_| MaterialRuntimeError::Bounds)?;
    #[cfg(test)]
    inject_marker_trigger_failure(&mut tx)?;
    let marker_started = Instant::now();
    tx.execute(
        "INSERT INTO babylon_state.tick_commit \
         (campaign_id,resolve_tick,envelope_layout_version,tick_content_hash,envelope_digest) \
         VALUES ($1::uuid,$2,4,$3,$4)",
        &[
            campaign.as_uuid(),
            &tick,
            &&identity.tick_content_hash().as_bytes()[..],
            &&envelope.digest()[..],
        ],
    )?;
    timing.marker = Some(marker_started.elapsed());
    refresh_first_publication_statistics(&mut tx, campaign, tick)?;
    match commit_material_transaction(tx, timing) {
        Ok(()) => Ok(ReplayCommitDisposition::Committed),
        Err(error) => {
            let reconciliation_started = Instant::now();
            let mut retry_client = config.connect(NoTls)?;
            let mut retry = retry_client.transaction()?;
            runtime::verify_runtime_schema_client(&mut retry)?;
            if !marker_matches(
                &mut retry,
                StoredTickReadSource::Runtime,
                campaign,
                identity,
                envelope,
            )? {
                return Err(error);
            }
            let stored = read_authenticated_material_tick(
                &mut retry,
                StoredTickReadSource::Runtime,
                campaign,
                identity.resolve_tick(),
                MaterialReadAuthority {
                    scope,
                    foundation_digest: identity.foundation_digest(),
                    components,
                    opening,
                    catalog,
                    resolver,
                    lookup_chain: None,
                    witnesses: [None, None],
                    receipt_witness: None,
                    previous: None,
                },
            )?;
            if stored.identity != *identity
                || stored.envelope != *envelope
                || stored.lookup_identity != material_storage::lookup_identity(expected_lookup)?
                || stored.lookup_chain != expected_lookup_chain
            {
                return Err(MaterialRuntimeError::TailConflict);
            }
            timing.reconciliation = Some(reconciliation_started.elapsed());
            Ok(ReplayCommitDisposition::ReconciledAfterAmbiguousCommit)
        }
    }
}

// Inject only after exact schema admission and all candidate rows are prepared.
// The replacement and its marker-trigger failure share the candidate transaction,
// so PostgreSQL rollback restores the original function without external repair.
#[cfg(test)]
pub(crate) fn inject_marker_trigger_failure(
    tx: &mut Transaction<'_>,
) -> Result<(), MaterialRuntimeError> {
    let armed = COMMIT_FAULT.with(|slot| {
        if slot.get() == Some(CommitFault::MarkerTrigger) {
            slot.set(None);
            true
        } else {
            false
        }
    });
    if armed {
        tx.batch_execute(
            "CREATE OR REPLACE FUNCTION babylon_meta.archive_wakeup_v1() RETURNS trigger \
             LANGUAGE plpgsql SET search_path = pg_catalog AS $fault$ BEGIN \
             RAISE EXCEPTION USING ERRCODE='P0001',MESSAGE='test-owned Archive wakeup failure'; END $fault$",
        )?;
    }
    Ok(())
}

// Keep commit acknowledgement loss inside the same reconciliation boundary as
// transport failure: only the persisted complete candidate can authorize publication.
pub(crate) fn commit_material_transaction(
    tx: Transaction<'_>,
    timing: &mut PublicationTiming,
) -> Result<(), MaterialRuntimeError> {
    #[cfg(test)]
    let fault = COMMIT_FAULT.with(|slot| slot.replace(None));
    #[cfg(test)]
    if fault == Some(CommitFault::BeforeCommit) {
        tx.rollback()?;
        return Err(MaterialRuntimeError::InjectedCommitLoss);
    }
    let commit_started = Instant::now();
    let committed = tx.commit();
    timing.commit_ack = Some(commit_started.elapsed());
    committed?;
    #[cfg(test)]
    if fault == Some(CommitFault::AfterCommit) {
        return Err(MaterialRuntimeError::InjectedCommitLoss);
    }
    Ok(())
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum CommitFault {
    BeforeCommit,
    AfterCommit,
    MarkerTrigger,
}

#[cfg(test)]
thread_local! {
    pub(crate) static COMMIT_FAULT: std::cell::Cell<Option<CommitFault>> = const { std::cell::Cell::new(None) };
}

// Operator diagnostics only: clocks never enter state, hashes, receipts or the
// protocol. Emit two campaign/period-correlated bounded records after successful publication.
pub(crate) fn record_advance_timing(
    campaign: CampaignId,
    period: u64,
    [started, adjudicated, prepared, locked]: [Instant; 4],
    detail: &AdvanceTiming,
) {
    if std::env::var("BABYLON_TIMINGS").as_deref() == Ok("1") {
        let campaign_uuid = campaign.as_uuid();
        eprintln!(
            "babylon-timing period={period} campaign={campaign_uuid} simulation_us={} preparation_us={} writer_lock_us={} write_publish_us={} durable_write_publish_us={} total_us={}",
            adjudicated.duration_since(started).as_micros(),
            prepared.duration_since(adjudicated).as_micros(),
            locked.duration_since(prepared).as_micros(),
            locked.elapsed().as_micros(),
            prepared.elapsed().as_micros(),
            started.elapsed().as_micros(),
        );
        record_advance_detail(campaign, period, detail);
    }
}

fn record_advance_detail(campaign: CampaignId, period: u64, detail: &AdvanceTiming) {
    let campaign = campaign.as_uuid();
    let preparation = &detail.preparation;
    let schema = &detail.schema;
    let publication = &detail.publication;
    eprintln!(
        "babylon-timing-detail campaign={campaign} period={period} preparation_diagnostic_choices_us={} preparation_full_checkpoint_us={} preparation_report_families_us={} report_graph_event_choice_us={} report_material_state_us={} report_second_checkpoint_us={} second_checkpoint_source_us={} second_checkpoint_rows_us={} report_archive_receipt_us={} preparation_envelope_families_us={} preparation_envelope_us={} preparation_material_encode_us={} preparation_graph_keyframe_us={} preparation_history_checkpoint_us={} preparation_history_checkpoint_bytes={:?} schema_settings_owner_sentinels_us={} schema_census_query_fetch_us={} schema_census_decode_us={} schema_fixture_match_us={} schema_source_identity_us={} publication_tail_admission_us={} publication_typed_families_us={} typed_full_checkpoint_us={} publication_material_register_receipt_us={} publication_organizer_us={} publication_catalog_us={} publication_marker_us={:?} publication_commit_ack_us={:?} publication_reconciliation_us={:?}",
        preparation.diagnostic_choices.as_micros(),
        preparation.full_checkpoint.as_micros(),
        preparation.report_families.as_micros(),
        preparation.graph_event_choice.as_micros(),
        preparation.material_state.as_micros(),
        preparation.second_checkpoint.as_micros(),
        preparation.second_checkpoint_source.as_micros(),
        preparation.second_checkpoint_rows.as_micros(),
        preparation.archive_receipt.as_micros(),
        preparation.envelope_families.as_micros(),
        preparation.envelope.as_micros(),
        preparation.material_encode.as_micros(),
        preparation.graph_keyframe.as_micros(),
        preparation.history_checkpoint.as_micros(),
        preparation.history_checkpoint_bytes,
        schema.settings_owner_sentinels.as_micros(),
        schema.census.query_fetch.as_micros(),
        schema.census.decode.as_micros(),
        schema.fixture_match.as_micros(),
        schema.source_identity.as_micros(),
        publication.tail_admission.as_micros(),
        publication.typed_families.as_micros(),
        publication.full_checkpoint.as_micros(),
        publication.material_register_receipt.as_micros(),
        publication.organizer.as_micros(),
        publication.catalog.as_micros(),
        publication.marker.map(|duration| duration.as_micros()),
        publication.commit_ack.map(|duration| duration.as_micros()),
        publication.reconciliation.map(|duration| duration.as_micros()),
    );
}

pub(crate) fn commit_error(
    error: MaterialCommitError<MaterialRuntimeError>,
) -> MaterialRuntimeError {
    match error {
        MaterialCommitError::Preflight(error) => error.into(),
        MaterialCommitError::Commit(error) => error,
    }
}

pub(crate) struct StoredMaterialFoundation {
    pub(super) spec: MaterialFoundationSpec,
    pub(super) initial_register_bytes: Vec<u8>,
    pub(super) foundation_digest: [u8; 32],
    pub(super) graph_foundation_digest: [u8; 32],
}

impl StoredMaterialFoundation {
    fn from_row(row: &Row) -> Result<Self, MaterialRuntimeError> {
        let digest = |column: &str| -> Result<[u8; 32], MaterialRuntimeError> {
            row.try_get::<_, Vec<u8>>(column)?
                .try_into()
                .map_err(|_| MaterialRuntimeError::FoundationMismatch)
        };
        Ok(Self {
            spec: MaterialFoundationSpec {
                preset_id: row.try_get("preset_id")?,
                duration: read_duration(row)?,
                content_digest: digest("content_sha256")?,
            },
            initial_register_bytes: row.try_get("initial_register_bytes")?,
            foundation_digest: digest("foundation_sha256")?,
            graph_foundation_digest: digest("graph_foundation_sha256")?,
        })
    }
}

#[derive(Clone, Copy)]
pub(crate) enum FoundationReadSource {
    Runtime,
    FullObserver,
}

pub(crate) fn hydrate_material_foundation(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    expected_foundation_digest: [u8; 32],
) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError> {
    load_material_foundation_components(
        client,
        campaign,
        expected_foundation_digest,
        FoundationReadSource::Runtime,
    )
}

pub(crate) enum CapturedGraphFoundation {
    Runtime(CapturedCampaignFoundation),
    FullObserver,
}

pub(crate) struct CapturedMaterialFoundation {
    components: Row,
    graph: CapturedGraphFoundation,
    expected_foundation_digest: [u8; 32],
}

/// Admit the single stored component representation through the same reconstruction.
/// Observer reads use only their restricted view; runtime retains geography checks.
pub(crate) fn load_material_foundation_components(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    expected_foundation_digest: [u8; 32],
    source: FoundationReadSource,
) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError> {
    capture_material_foundation_components(client, campaign, expected_foundation_digest, source)?
        .admit()
}

pub(crate) fn capture_material_foundation_components(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    expected_foundation_digest: [u8; 32],
    source: FoundationReadSource,
) -> Result<CapturedMaterialFoundation, MaterialRuntimeError> {
    use crate::production_projection::diagnostics::{Stage, Timing};
    let query = match source {
        FoundationReadSource::Runtime => {
            "SELECT f.preset_id,f.duration_kind,f.final_period,f.content_sha256,f.initial_register_bytes,f.foundation_sha256,g.foundation_sha256 AS graph_foundation_sha256 FROM babylon_state.material_campaign_foundation_v3 f JOIN babylon_state.campaign_foundation g USING(campaign_id) WHERE campaign_id=$1::uuid"
        }
        FoundationReadSource::FullObserver => {
            "SELECT * FROM public.v_observer_material_foundation_v1 WHERE campaign_id=$1::uuid"
        }
    };
    let query_timing = Timing::start(Stage::FoundationQuery, 0);
    let row = client.query_opt(query, &[campaign.as_uuid()])?;
    drop(query_timing);
    let Some(row) = row else {
        return Err(match source {
            FoundationReadSource::FullObserver => MaterialRuntimeError::MissingCampaign,
            FoundationReadSource::Runtime => {
                if client
                    .query_opt(
                        "SELECT campaign_id FROM babylon_state.campaign WHERE campaign_id=$1::uuid",
                        &[campaign.as_uuid()],
                    )?
                    .is_some()
                {
                    MaterialRuntimeError::LegacyCampaign
                } else {
                    MaterialRuntimeError::MissingCampaign
                }
            }
        });
    };
    if row.try_get::<_, &[u8]>("foundation_sha256")? != expected_foundation_digest {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    let graph = match source {
        FoundationReadSource::Runtime => CapturedGraphFoundation::Runtime(
            crate::runtime::capture_campaign_foundation(client, campaign)?,
        ),
        FoundationReadSource::FullObserver => CapturedGraphFoundation::FullObserver,
    };
    Ok(CapturedMaterialFoundation {
        components: row,
        graph,
        expected_foundation_digest,
    })
}

impl CapturedMaterialFoundation {
    pub(crate) fn capture_fingerprint(&self) -> Result<[u8; 32], MaterialRuntimeError> {
        let components = super::capture_rows_digest([&self.components])?;
        let graph = match &self.graph {
            CapturedGraphFoundation::Runtime(captured) => captured.capture_fingerprint()?,
            CapturedGraphFoundation::FullObserver => [0; 32],
        };
        Ok(content_digest::sha256_of(
            &[
                components.as_slice(),
                graph.as_slice(),
                self.expected_foundation_digest.as_slice(),
            ]
            .concat(),
        ))
    }

    /// Every hit checks actual current snapshot components against an admitted
    /// canonical source. Captured SQL buffers are released after this witness.
    pub(crate) fn validate_against(
        &self,
        admitted: &EconomicContentAdmission,
    ) -> Result<(), MaterialRuntimeError> {
        let row = &self.components;
        let foundation = admitted.foundation();
        let spec = foundation.spec();
        if row.try_get::<_, &str>("preset_id")? != spec.preset_id
            || read_duration(row)? != spec.duration
            || row.try_get::<_, &[u8]>("content_sha256")? != spec.content_digest
            || row.try_get::<_, &[u8]>("initial_register_bytes")?
                != foundation.initial_register().canonical_bytes()
            || row.try_get::<_, &[u8]>("foundation_sha256")? != admitted.digest()
            || self.expected_foundation_digest != admitted.digest()
            || row.try_get::<_, &[u8]>("graph_foundation_sha256")? != admitted.graph_digest
        {
            return Err(MaterialRuntimeError::FoundationMismatch);
        }
        let graph = foundation.graph_foundation();
        match &self.graph {
            CapturedGraphFoundation::Runtime(captured) => {
                captured.validate_against(graph, &admitted.graph_digest)?;
            }
            CapturedGraphFoundation::FullObserver => {
                crate::runtime::verify_captured_foundation_components(
                    row,
                    graph,
                    &admitted.graph_digest,
                    "graph_foundation_sha256",
                )?;
            }
        }
        Ok(())
    }

    /// Reuse an owned graph only after comparing this capture's actual components.
    /// Opening material admission and canonical foundation authentication stay complete.
    fn admit_with_graph(
        self,
        graph_foundation: CampaignFoundation,
    ) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError> {
        let stored = StoredMaterialFoundation::from_row(&self.components)?;
        match &self.graph {
            CapturedGraphFoundation::Runtime(captured) => {
                captured.validate_against(&graph_foundation, &stored.graph_foundation_digest)?;
            }
            CapturedGraphFoundation::FullObserver => {
                crate::runtime::verify_captured_foundation_components(
                    &self.components,
                    &graph_foundation,
                    &stored.graph_foundation_digest,
                    "graph_foundation_sha256",
                )?;
            }
        }
        let expected_foundation_digest = self.expected_foundation_digest;
        drop(self);
        reconstruct_material_foundation(stored, graph_foundation, expected_foundation_digest)
    }

    pub(crate) fn admit(self) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError> {
        use crate::production_projection::diagnostics::{Stage, Timing};
        let Self {
            components: row,
            graph,
            expected_foundation_digest,
        } = self;
        let stored = StoredMaterialFoundation::from_row(&row)?;
        let graph = match graph {
            CapturedGraphFoundation::Runtime(captured) => {
                drop(row);
                captured.admit()?
            }
            CapturedGraphFoundation::FullObserver => {
                let _graph_admission_timing = Timing::start(Stage::FoundationGraphAdmission, 0);
                let digest = |name: &str| -> Result<[u8; 32], MaterialRuntimeError> {
                    row.try_get::<_, Vec<u8>>(name)?
                        .try_into()
                        .map_err(|_| MaterialRuntimeError::FoundationMismatch)
                };
                let stable_graph = row.try_get("stable_graph")?;
                let world_registers = row.try_get("world_registers")?;
                let resolver_manifest = row.try_get("resolver_manifest")?;
                let prepared_environment = row.try_get("prepared_environment")?;
                let replay_session_id: String = row.try_get("replay_session_id")?;
                let rng_seed = row.try_get("rng_seed")?;
                let defines_hash = digest("defines_hash")?;
                let rules_hash = digest("rules_hash")?;
                let ref_digest = digest("ref_digest")?;
                let bundle: Vec<u8> = row.try_get("content_bundle_bytes")?;
                drop(row);
                CampaignFoundation::from_persisted(
                    stable_graph,
                    world_registers,
                    resolver_manifest,
                    prepared_environment,
                    &replay_session_id,
                    rng_seed,
                    defines_hash,
                    rules_hash,
                    ref_digest,
                    &bundle,
                    stored.graph_foundation_digest,
                )?
            }
        };
        reconstruct_material_foundation(stored, graph, expected_foundation_digest)
    }
}

/// Derive the one admitted definition set the captured sources authorize.
pub(crate) fn admitted_material(
    graph_foundation: &CampaignFoundation,
    spec: &MaterialFoundationSpec,
) -> Result<AdmittedMaterial, MaterialRuntimeError> {
    if let Some(catalog) = graph_foundation.content_bundle().economic_catalog() {
        let admitted = catalog
            .admitted_material(graph_foundation, spec)
            .map_err(|error| {
                MaterialRuntimeError::Graph(RustPersistenceRuntimeError::EconomicCatalog(error))
            })?;
        return Ok(admitted);
    }
    if spec.preset_id != ExperimentProfile::HistoricalFreight.foundation_id() {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    let (catalog, state, staffing) =
        crate::simulation_experiment::admitted_freight_material(graph_foundation, spec)
            .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
    Ok(AdmittedMaterial {
        catalog,
        state,
        staffing,
        organizer: None,
    })
}

pub(crate) fn reconstruct_material_foundation(
    stored: StoredMaterialFoundation,
    graph_foundation: CampaignFoundation,
    expected_foundation_digest: [u8; 32],
) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError> {
    use crate::production_projection::diagnostics::{Stage, Timing};
    let component_timing = Timing::start(Stage::FoundationComponentHash, 0);
    if stored.foundation_digest != expected_foundation_digest
        || content_digest::sha256_of(graph_foundation.canonical_bytes())
            != stored.graph_foundation_digest
    {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    // Authenticate canonical component framing before catalog regeneration.
    // This hashes borrowed components without allocating a second full export.
    let component_digest = CanonicalMaterialFoundation::new(
        stored.spec.preset_id.as_bytes(),
        stored.spec.duration,
        &stored.spec.content_digest,
        graph_foundation.canonical_bytes(),
        &stored.initial_register_bytes,
    )?
    .digest();
    if component_digest != expected_foundation_digest {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    drop(component_timing);
    // The catalog is regenerated from the captured sources before any stored
    // register frame is decoded: state bytes never carry their definitions.
    //
    // The private register's dossier resolves into handles owned by this graph,
    // so prepare and verify the destination graph before decoding its bytes. The
    // graph and the catalog only read the authenticated sources, so a game that
    // opens makes both at once.
    let (admitted, graph) = std::thread::scope(|scope| {
        let catalog = scope.spawn(|| {
            let _timing = Timing::start(Stage::FoundationCatalog, 0);
            admitted_material(&graph_foundation, &stored.spec)
        });
        let graph_timing = Timing::start(Stage::FoundationGraphSession, 0);
        let graph = runtime::reconstruct_graph_foundation_session(&graph_foundation);
        drop(graph_timing);
        let catalog = catalog
            .join()
            .unwrap_or_else(|panic| std::panic::resume_unwind(panic));
        (catalog, graph)
    });
    let (admitted, graph) = (admitted?, graph?);
    let register_timing = Timing::start(Stage::FoundationRegisterDecode, 0);
    let register = MaterialWorldRegister::decode_external_with_resolver(
        &admitted.catalog,
        stored.initial_register_bytes,
        graph.stable_resolver(),
    )?;
    if register.completed_tick() != 0 {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    drop(register_timing);
    let _admission_timing = Timing::start(Stage::FoundationAdmission, 0);
    let reconstructed = MaterialRuntimeFoundation::from_parts(
        graph,
        graph_foundation,
        admitted,
        register,
        stored.spec,
    )?;
    if reconstructed.digest() != expected_foundation_digest {
        return Err(MaterialRuntimeError::FoundationMismatch);
    }
    Ok(reconstructed)
}

pub(crate) fn read_tail_tick(
    client: &mut impl GenericClient,
    campaign: CampaignId,
) -> Result<u64, MaterialRuntimeError> {
    let row=client.query_one("SELECT count(*),coalesce(max(resolve_tick),0),coalesce(bool_and(envelope_layout_version=4),true) FROM babylon_state.tick_commit WHERE campaign_id=$1::uuid",&[campaign.as_uuid()])?;
    let count: i64 = row.try_get(0)?;
    let tick: i64 = row.try_get(1)?;
    let version: bool = row.try_get(2)?;
    if count != tick || !version {
        return Err(MaterialRuntimeError::TailConflict);
    }
    u64::try_from(tick).map_err(|_| MaterialRuntimeError::TailConflict)
}

/// Whether the player chose to keep playing past the finite campaign's final period (ADR370).
pub(crate) fn read_continued(
    client: &mut impl GenericClient,
    campaign: CampaignId,
) -> Result<bool, MaterialRuntimeError> {
    Ok(client
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM babylon_state.material_campaign_continuation_v1 \
             WHERE campaign_id=$1::uuid)",
            &[campaign.as_uuid()],
        )?
        .try_get(0)?)
}

pub(crate) fn marker_matches(
    client: &mut impl GenericClient,
    source: StoredTickReadSource,
    campaign: CampaignId,
    identity: &IdentifiedMaterialTick,
    envelope: &CommittedMaterialTickAttestation,
) -> Result<bool, MaterialRuntimeError> {
    let tick = i64::try_from(identity.resolve_tick()).map_err(|_| MaterialRuntimeError::Bounds)?;
    let row = capture_marker(client, source, campaign, tick)?;
    admitted_marker_matches(row.as_ref(), identity, envelope.digest())
}

pub(crate) fn capture_marker(
    client: &mut impl GenericClient,
    source: StoredTickReadSource,
    campaign: CampaignId,
    tick: i64,
) -> Result<Option<Row>, MaterialRuntimeError> {
    Ok(client.query_opt(&format!("SELECT envelope_layout_version,tick_content_hash,envelope_digest FROM {} WHERE campaign_id=$1::uuid AND resolve_tick=$2", source.relation(StoredTickRelation::TickCommit)), &[campaign.as_uuid(), &tick])?)
}

pub(crate) fn admitted_marker_matches(
    row: Option<&Row>,
    identity: &IdentifiedMaterialTick,
    envelope_digest: [u8; 32],
) -> Result<bool, MaterialRuntimeError> {
    let Some(row) = row else {
        return Ok(false);
    };
    if row.try_get::<_, i16>(0)? != 4
        || row.try_get::<_, Vec<u8>>(1)? != identity.tick_content_hash().as_bytes()
        || row.try_get::<_, Vec<u8>>(2)? != envelope_digest
    {
        return Err(MaterialRuntimeError::TailConflict);
    }
    Ok(true)
}

/// Complete admission of a stored period and the digest of its exact envelope.
fn attest(
    campaign: CampaignId,
    identity: &IdentifiedMaterialTick,
    families: CommittedTickRowFamilies,
    register: &[u8],
    receipts: &[u8],
    history_checkpoint: Option<[u8; 32]>,
) -> Result<CommittedMaterialTickAttestation, MaterialRuntimeError> {
    use crate::production_projection::diagnostics::{Stage, Timing};
    let tick = identity.resolve_tick();
    let _timing = Timing::start(Stage::TickEnvelope, tick);
    let attested = CommittedMaterialTickAttestation::of(
        campaign,
        identity,
        families,
        register,
        receipts,
        || history_checkpoint,
    )?;
    if std::env::var("BABYLON_TIMINGS").as_deref() == Ok("1") {
        eprintln!(
            "material_envelope_attestation tick={tick} canonical_bytes={} scratch_limit_bytes=65536",
            attested.encoded_bytes(),
        );
    }
    Ok(attested)
}

/// A fully authenticated committed material tick, never a partial checkpoint read.
pub(crate) struct StoredMaterialTick<'w> {
    pub(crate) identity: IdentifiedMaterialTick,
    pub(super) envelope: CommittedMaterialTickAttestation,
    /// The period's graph: its component digests and node rows, and the whole graph where the
    /// period keeps its keyframe (the tail and the period before it).
    pub(crate) graph: AdmittedGraph,
    pub(crate) material: MaterialStateRows,
    pub(crate) sections: CheckpointSections,
    pub(crate) register: Cow<'w, MaterialWorldRegister>,
    pub(crate) events: Vec<StoredEvent>,
    /// The receipts of the tick that name a fund (PER-403), from its admitted receipt family, where the
    /// runtime keeps them.
    pub(crate) closed_fund: Option<ClosedFundReceipts>,
    pub(super) lookup_identity: (usize, [u8; 32]),
    pub(crate) lookup_chain: [u8; 32],
    /// The SHA-256 of the observer history checkpoint stored with the period, which its
    /// authenticated envelope binds as family 9; absent where none was stored.
    pub(crate) history_checkpoint: Option<[u8; 32]>,
}

pub(crate) type RegisterWitnesses<'w> = [Option<&'w MaterialWorldRegister>; 2];

/// Uses the same complete decoder and envelope proof as durable reconciliation.
/// The caller retains its role confinement and repeatable-read transaction.
pub(crate) fn read_observer_material_tick<'w>(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    read: ObserverReadAuthority<'_>,
    lookup_authority: (&OpeningRegister, [u8; 32], RegisterWitnesses<'w>),
) -> Result<StoredMaterialTick<'w>, MaterialRuntimeError> {
    let ObserverReadAuthority {
        scope,
        foundation_digest,
        components,
        catalog,
        resolver,
    } = read;
    let (opening, chain, witnesses) = lookup_authority;
    read_authenticated_material_tick(
        client,
        StoredTickReadSource::FullObserver,
        campaign,
        tick,
        MaterialReadAuthority {
            scope,
            foundation_digest,
            components,
            opening,
            catalog,
            resolver,
            lookup_chain: Some(chain),
            witnesses,
            receipt_witness: None,
            previous: None,
        },
    )
}

pub(crate) fn read_stored_material_tick(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    session: &MaterialReplaySession<HypergraphStore>,
    opening: &OpeningRegister,
) -> Result<StoredMaterialTick<'static>, MaterialRuntimeError> {
    let scope = session
        .graph_session()
        .stable_graph_state()
        .map_err(MaterialReplayError::Graph)?
        .scenario_scope()
        .to_owned();
    let components = MaterialComponentIdentity::from_session(session.graph_session());
    read_authenticated_material_tick(
        client,
        StoredTickReadSource::Runtime,
        campaign,
        tick,
        MaterialReadAuthority {
            scope: &scope,
            foundation_digest: session.foundation_digest(),
            components: &components,
            opening,
            catalog: session.catalog(),
            resolver: session.graph_session().stable_resolver(),
            lookup_chain: None,
            witnesses: [None, None],
            receipt_witness: None,
            previous: None,
        },
    )
}

/// Authenticate one requested Archive period against the existing committed
/// envelope and captured foundation, without replaying or restoring history.
pub(crate) enum ArchiveFoundationCandidate {
    Admitted(EconomicContentHandle),
    Graph(Box<CampaignFoundation>),
}

pub(crate) struct CapturedArchiveOrganizerRegister {
    content_hash: [u8; 32],
    foundation: CapturedMaterialFoundation,
    checkpoint: CapturedRuntimeCheckpoint,
}

pub(crate) fn capture_archive_organizer_register(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    receipt: &PendingArchiveReceipt,
) -> Result<Option<CapturedArchiveOrganizerRegister>, MaterialRuntimeError> {
    let _capture_timing = crate::production_projection::diagnostics::Timing::start(
        crate::production_projection::diagnostics::Stage::ArchiveRegisterCapture,
        receipt.resolve_tick(),
    );
    let Some(row) = client.query_opt("SELECT foundation_sha256 FROM babylon_state.material_campaign_foundation_v3 WHERE campaign_id=$1", &[campaign.as_uuid()])? else { return Ok(None); };
    let digest = row
        .try_get::<_, Vec<u8>>(0)?
        .try_into()
        .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
    let foundation = capture_material_foundation_components(
        client,
        campaign,
        digest,
        FoundationReadSource::Runtime,
    )?;
    let checkpoint = CapturedRuntimeCheckpoint::capture(client, campaign, receipt.resolve_tick())?;
    Ok(Some(CapturedArchiveOrganizerRegister {
        content_hash: *receipt.tick_content_hash(),
        foundation,
        checkpoint,
    }))
}

impl CapturedArchiveOrganizerRegister {
    pub(crate) fn admit(
        self,
        cached: Option<ArchiveFoundationCandidate>,
    ) -> Result<(MaterialWorldRegister, EconomicContentHandle), MaterialRuntimeError> {
        let foundation_timing = crate::production_projection::diagnostics::Timing::start(
            crate::production_projection::diagnostics::Stage::ArchiveFoundationAdmission,
            self.checkpoint.tick(),
        );
        let admitted = admit_archive_foundation(self.foundation, cached)?;
        drop(foundation_timing);
        let opening = admitted
            .opening()
            .map_err(|_| MaterialRuntimeError::FoundationMismatch)?;
        let stored = self.checkpoint.admit(MaterialReadAuthority::cold(
            admitted.foundation_graph().scenario_scope(),
            admitted.digest(),
            &admitted.component_identity,
            opening,
            admitted.material_catalog(),
            admitted.stable_resolver(),
        ))?;
        if stored.identity.tick_content_hash().as_bytes() != &self.content_hash {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        Ok((stored.register.into_owned(), admitted))
    }
}

pub(crate) fn admit_archive_foundation(
    foundation: CapturedMaterialFoundation,
    cached: Option<ArchiveFoundationCandidate>,
) -> Result<EconomicContentHandle, MaterialRuntimeError> {
    match cached {
        Some(ArchiveFoundationCandidate::Admitted(admitted)) => {
            foundation.validate_against(&admitted)?;
            drop(foundation);
            Ok(admitted)
        }
        Some(ArchiveFoundationCandidate::Graph(graph)) => {
            let admitted = EconomicContentHandle::new(
                EconomicContentAdmission::from_foundation(foundation.admit_with_graph(*graph)?)
                    .map_err(|_| MaterialRuntimeError::FoundationMismatch)?,
            );
            Ok(admitted)
        }
        None => Ok(EconomicContentHandle::new(
            EconomicContentAdmission::from_foundation(foundation.admit()?)
                .map_err(|_| MaterialRuntimeError::FoundationMismatch)?,
        )),
    }
}

/// Campaign-scoped authorities every authenticated observer read shares.
///
/// The two-endpoint reader and the single-tick reader authenticate against the
/// same admitted content; bundling them keeps the catalog beside the identity it
/// authenticates instead of adding a trailing parameter to each signature.
#[derive(Clone, Copy)]
pub(crate) struct ObserverReadAuthority<'a> {
    pub(crate) scope: &'a str,
    pub(crate) foundation_digest: [u8; 32],
    pub(crate) components: &'a MaterialComponentIdentity,
    pub(crate) catalog: &'a MaterialCatalog,
    pub(crate) resolver: &'a StableElementResolver,
}

#[derive(Clone, Copy)]
pub(crate) struct MaterialReadAuthority<'a, 'w> {
    pub(super) scope: &'a str,
    pub(crate) foundation_digest: [u8; 32],
    pub(crate) components: &'a MaterialComponentIdentity,
    pub(crate) opening: &'a OpeningRegister,
    /// The captured definitions that authenticate every stored state frame.
    pub(crate) catalog: &'a MaterialCatalog,
    pub(crate) resolver: &'a StableElementResolver,
    pub(super) lookup_chain: Option<[u8; 32]>,
    pub(super) witnesses: RegisterWitnesses<'w>,
    pub(super) receipt_witness: Option<&'w AdmittedReceiptWitness>,
    pub(super) previous: Option<&'a AuthenticatedPreviousMaterialTick<'w>>,
}

impl<'a, 'w> MaterialReadAuthority<'a, 'w> {
    pub(super) fn cold(
        scope: &'a str,
        foundation_digest: [u8; 32],
        components: &'a MaterialComponentIdentity,
        opening: &'a OpeningRegister,
        catalog: &'a MaterialCatalog,
        resolver: &'a StableElementResolver,
    ) -> Self {
        Self {
            scope,
            foundation_digest,
            components,
            opening,
            catalog,
            resolver,
            lookup_chain: None,
            witnesses: [None, None],
            receipt_witness: None,
            previous: None,
        }
    }

    fn storage_witnesses(self, tick: u64) -> MaterialStorageWitnesses<'w> {
        MaterialStorageWitnesses {
            register: self
                .witnesses
                .into_iter()
                .flatten()
                .find(|register| register.completed_tick() == tick),
            receipt: self.receipt_witness,
        }
    }
}

/// The ledger frame of a captured class-hours keyframe row (PER-412). The period's package then checks it
/// against the length and SHA-256 it stores for the frame.
fn class_hours_frame(row: Option<&Row>) -> Result<Option<Vec<u8>>, MaterialRuntimeError> {
    let Some(row) = row else {
        return Ok(None);
    };
    ClassHoursKeyframe::decode(
        row.try_get(0)?,
        row.try_get(1)?,
        row.try_get::<_, &[u8]>(2)?,
        row.try_get::<_, &[u8]>(3)?,
    )
    .map(Some)
    .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)
}

pub(crate) fn read_authenticated_material_tick<'w>(
    client: &mut impl GenericClient,
    source: StoredTickReadSource,
    campaign: CampaignId,
    tick: u64,
    authority: MaterialReadAuthority<'_, 'w>,
) -> Result<StoredMaterialTick<'w>, MaterialRuntimeError> {
    CapturedMaterialTick::capture(client, source, campaign, tick)?
        .authenticate(client, source, campaign, tick, authority)
}

/// The lookups through `$2`, whole from `$3` on and, before it, only the front that links each to the one
/// before (ADR388): a period's identities take some 14 MB, and a load reads the last period's alone.
fn lookup_query(source: StoredTickReadSource) -> String {
    format!(
        "SELECT m.resolve_tick,CASE WHEN m.resolve_tick>=$3 THEN m.lookup_delta_bytes
         ELSE substring(m.lookup_delta_bytes FROM 1 FOR {}) END
         FROM {} m JOIN {} c ON c.campaign_id=m.campaign_id AND c.resolve_tick=m.resolve_tick
         WHERE m.campaign_id=$1::uuid AND m.resolve_tick>=1 AND m.resolve_tick<=$2 ORDER BY m.resolve_tick",
        material_storage::LOOKUP_LINK_BYTES,
        source.relation(StoredTickRelation::MaterialTick),
        source.relation(StoredTickRelation::TickCommit),
    )
}

// Preserve original cold contract: consecutive lookup metadata through the
// requested marker, then only that period's full canonical envelope. No older
// state/receipt/envelope is decoded here. One local table is live at a time.
pub(crate) fn read_material_lookup(
    client: &mut impl GenericClient,
    source: StoredTickReadSource,
    campaign: CampaignId,
    tick: u64,
    opening: &OpeningRegister,
) -> Result<DecodedPeriodLookup, MaterialRuntimeError> {
    if tick == 0 {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    let tick_sql = i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?;
    let parameters: &[&(dyn postgres::types::ToSql + Sync)] =
        &[campaign.as_uuid(), &tick_sql, &tick_sql];
    let mut rows = client.query_raw(&lookup_query(source), parameters.iter().copied())?;
    admit_lookup_chain(
        || rows.next().map_err(MaterialRuntimeError::from),
        tick,
        opening,
        false,
    )
    .map(|(current, _)| current)
}

/// The lookups of `tick` and of the period before it, on the links that lead to them.
pub(crate) fn capture_material_lookup(
    client: &mut impl GenericClient,
    source: StoredTickReadSource,
    campaign: CampaignId,
    tick: u64,
) -> Result<Vec<Row>, MaterialRuntimeError> {
    if tick == 0 {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    let tick_sql = i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?;
    let prior = tick_sql - 1;
    Ok(client.query(
        &lookup_query(source),
        &[campaign.as_uuid(), &tick_sql, &prior],
    )?)
}

pub(crate) fn admit_archive_lookup(
    rows: Vec<Row>,
    tick: u64,
    opening: &OpeningRegister,
) -> Result<(DecodedPeriodLookup, Option<DecodedPeriodLookup>), MaterialRuntimeError> {
    let mut rows = rows.into_iter();
    admit_lookup_chain(|| Ok(rows.next()), tick, opening, true)
}

pub(crate) fn admit_lookup_chain(
    mut next: impl FnMut() -> Result<Option<Row>, MaterialRuntimeError>,
    tick: u64,
    opening: &OpeningRegister,
    retain_prior: bool,
) -> Result<(DecodedPeriodLookup, Option<DecodedPeriodLookup>), MaterialRuntimeError> {
    let mut expected = 1_u64;
    let mut chain = material_storage::initial_lookup_chain(opening)?;
    let mut tail = None;
    let mut prior = None;
    while let Some(row) = next()? {
        if u64::try_from(row.try_get::<_, i64>(0)?).ok() != Some(expected) {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        let is_prior = retain_prior && expected.checked_add(1) == Some(tick);
        if expected == tick || is_prior {
            let decoded = material_storage::read_period_lookup(
                opening,
                expected,
                row.try_get(1)?,
                LookupAnchor::Previous(chain),
            )?;
            chain = decoded.chain;
            if is_prior {
                prior = Some(decoded);
            } else {
                tail = Some(decoded);
            }
        } else {
            chain =
                material_storage::follow_period_lookup(opening, expected, row.try_get(1)?, chain)?;
        }
        expected = expected
            .checked_add(1)
            .ok_or(MaterialRuntimeError::Bounds)?;
    }
    if expected != tick.checked_add(1).ok_or(MaterialRuntimeError::Bounds)? {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    Ok((tail.ok_or(MaterialRuntimeError::InvalidCheckpoint)?, prior))
}

pub(crate) fn read_stored_material_tick_rows<'w>(
    client: &mut impl GenericClient,
    source: StoredTickReadSource,
    campaign: CampaignId,
    tick: u64,
    authority: MaterialReadAuthority<'_, 'w>,
) -> Result<StoredMaterialTick<'w>, MaterialRuntimeError> {
    CapturedMaterialTick::capture(client, source, campaign, tick)?
        .read(client, source, campaign, tick, authority)
}

/// The server's SHA-256 of the period's stored history checkpoint, from the package row.
fn history_checkpoint_digest(row: &Row) -> Result<Option<[u8; 32]>, MaterialRuntimeError> {
    row.try_get::<_, Option<Vec<u8>>>(4)?
        .map(|digest| {
            <[u8; 32]>::try_from(digest).map_err(|_| MaterialRuntimeError::InvalidCheckpoint)
        })
        .transpose()
}

pub(crate) struct CapturedMaterialTick {
    row: Row,
    /// The class layer's ledger keyframe of a period that keeps one, read by the runtime alone: an observer
    /// reads every register from its stored form (PER-412).
    class_hours: Option<Row>,
    graph: CapturedGraphState,
    material: CapturedMaterialRows,
    checkpoint: CapturedCheckpointRows,
    events: CapturedEventRows,
    choices: CapturedChoiceReceiptRows,
    archive: CapturedArchiveReceiptRows,
    marker: Option<Row>,
}

impl CapturedMaterialTick {
    pub(super) fn authenticate<'w>(
        self,
        client: &mut impl GenericClient,
        source: StoredTickReadSource,
        campaign: CampaignId,
        tick: u64,
        authority: MaterialReadAuthority<'_, 'w>,
    ) -> Result<StoredMaterialTick<'w>, MaterialRuntimeError> {
        use crate::production_projection::diagnostics::{Stage, Timing};
        let stored = self.read(client, source, campaign, tick, authority)?;
        if stored.identity.foundation_digest() != authority.foundation_digest {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        Timing::measure(Stage::TickActionAdmission, tick, || {
            validate_component_identity(client, source, campaign, tick, &stored, authority)
        })?;
        if source == StoredTickReadSource::Runtime {
            crate::organizer_archive::validate_projection(client, campaign, &stored.register)?;
        }
        Ok(stored)
    }

    fn read<'w>(
        self,
        client: &mut impl GenericClient,
        source: StoredTickReadSource,
        campaign: CampaignId,
        tick: u64,
        authority: MaterialReadAuthority<'_, 'w>,
    ) -> Result<StoredMaterialTick<'w>, MaterialRuntimeError> {
        let decoded = if let Some(chain) = authority.lookup_chain {
            material_storage::read_period_lookup(
                authority.opening,
                tick,
                self.row.try_get(3)?,
                LookupAnchor::Current(chain),
            )?
        } else {
            read_material_lookup(client, source, campaign, tick, authority.opening)?
        };
        self.admit(campaign, tick, authority, decoded)
    }

    pub(super) fn capture(
        client: &mut impl GenericClient,
        source: StoredTickReadSource,
        campaign: CampaignId,
        tick: u64,
    ) -> Result<Self, MaterialRuntimeError> {
        use crate::production_projection::diagnostics::{Stage, Timing};
        let tick_sql = i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?;
        let package = format!(
            "SELECT state.identity_bytes, state.register_storage_bytes, state.receipt_storage_bytes,
                    state.lookup_delta_bytes, pg_catalog.sha256(history.checkpoint_bytes)
             FROM {} AS state LEFT JOIN {} AS history
               ON history.campaign_id = state.campaign_id AND history.resolve_tick = state.resolve_tick
             WHERE state.campaign_id=$1::uuid AND state.resolve_tick=$2",
            source.relation(StoredTickRelation::MaterialTick),
            source.relation(StoredTickRelation::HistoryCheckpoint)
        );
        let row = Timing::measure(Stage::TickPackageCapture, tick, || {
            client.query_opt(&package, &[campaign.as_uuid(), &tick_sql])
        })?
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
        let class_hours = match source {
            StoredTickReadSource::Runtime => client.query_opt(
                "SELECT codec, decoded_length, decoded_sha256, frame \
                 FROM babylon_state.class_hours_keyframe_v1 WHERE campaign_id=$1::uuid AND resolve_tick=$2",
                &[campaign.as_uuid(), &tick_sql],
            )?,
            StoredTickReadSource::FullObserver => None,
        };
        Ok(Self {
            row,
            class_hours,
            graph: Timing::measure(Stage::TickGraphCapture, tick, || {
                CapturedGraphState::capture(client, source, campaign, tick_sql)
            })?,
            material: Timing::measure(Stage::TickMaterialCapture, tick, || {
                CapturedMaterialRows::capture(client, source, campaign, tick_sql)
            })?,
            checkpoint: Timing::measure(Stage::TickCheckpointCapture, tick, || {
                CapturedCheckpointRows::capture(client, source, campaign, tick_sql)
            })?,
            events: Timing::measure(Stage::TickEventCapture, tick, || {
                CapturedEventRows::capture(client, source, campaign, tick_sql)
            })?,
            choices: Timing::measure(Stage::TickChoiceCapture, tick, || {
                CapturedChoiceReceiptRows::capture(client, source, campaign, tick_sql)
            })?,
            archive: Timing::measure(Stage::TickArchiveCapture, tick, || {
                CapturedArchiveReceiptRows::capture(client, source, campaign, tick_sql)
            })?,
            marker: Timing::measure(Stage::TickMarkerCapture, tick, || {
                capture_marker(client, source, campaign, tick_sql)
            })?,
        })
    }
    pub(crate) fn admit<'w>(
        self,
        campaign: CampaignId,
        tick: u64,
        authority: MaterialReadAuthority<'_, 'w>,
        decoded: DecodedPeriodLookup,
    ) -> Result<StoredMaterialTick<'w>, MaterialRuntimeError> {
        self.admit_giving(campaign, tick, authority, decoded, drop)
    }

    /// The same, and hands on the receipts that the stored tick doesn't keep, as soon as they are proved.
    #[allow(
        clippy::too_many_lines,
        reason = "admission proves each stored package in order and releases each owner as soon as it is proved"
    )]
    pub(super) fn admit_giving<'w>(
        self,
        campaign: CampaignId,
        tick: u64,
        authority: MaterialReadAuthority<'_, 'w>,
        decoded: DecodedPeriodLookup,
        receipts: impl FnOnce(MaterialReceiptHandle),
    ) -> Result<StoredMaterialTick<'w>, MaterialRuntimeError> {
        use crate::production_projection::diagnostics::{Stage, Timing};
        let MaterialReadAuthority {
            scope,
            opening,
            components,
            catalog,
            resolver,
            ..
        } = authority;
        let storage_timing = Timing::start(Stage::TickStorageAdmission, tick);
        let row = self.row;
        let identity = IdentifiedMaterialTick::decode(&row.try_get::<_, Vec<u8>>(0)?)?;
        let history_checkpoint = history_checkpoint_digest(&row)?;
        let register_storage: Vec<u8> = row.try_get(1)?;
        let receipt_storage: Vec<u8> = row.try_get(2)?;
        // try_get owns the package copies; release the raw PostgreSQL backing row.
        drop(row);
        let lookup_chain = decoded.chain;
        let admitted = material_storage::decode_typed_with_witness(
            material_storage::MaterialProvenance {
                catalog,
                opening,
                resolver: Some(resolver),
            },
            tick,
            material_storage::PeriodPackages {
                state: &register_storage,
                receipts: &receipt_storage,
                // The frame is a temporary of this statement, released once the package is read.
                class_hours: class_hours_frame(self.class_hours.as_ref())?.as_deref(),
            },
            &decoded.lookup,
            lookup_chain,
            authority.storage_witnesses(tick),
        )?;
        drop((register_storage, receipt_storage));
        let lookup_identity = material_storage::lookup_identity(&decoded.lookup)?;
        drop(decoded);
        let decoded_register = admitted.register;
        // Storage admission proved the immutable register, whether owned or
        // borrowed. Retain that owner while releasing the decoded receipt owners.
        let closed_fund = ClosedFundReceipts::kept_by(&decoded_register)
            .then(|| ClosedFundReceipts::of_register(&decoded_register, &admitted.receipts))
            .transpose()?;
        receipts(admitted.receipts);
        drop(admitted.receipt_witness);
        if identity.resolve_tick() != tick || decoded_register.completed_tick() != tick {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        drop(storage_timing);
        let graph_timing = Timing::start(Stage::TickGraphAdmission, tick);
        let graph = self
            .graph
            .admit(scope, self.checkpoint.graph_reference()?)?;
        drop(graph_timing);
        let material_timing = Timing::start(Stage::TickMaterialAdmission, tick);
        let material = self.material.admit()?;
        drop(material_timing);
        let (checkpoint, sections) = self.checkpoint.admit(
            tick,
            stored_tick::CheckpointSectionSources {
                graph: &graph,
                material: &material,
                foundation_sections: components.checkpoint_sources(),
            },
        )?;
        let families_timing = Timing::start(Stage::CheckpointFamilies, tick);
        let (graph_rows, _) = graph.digests().rows()?;
        let events = self.events.admit()?;
        let choice_receipt = self.choices.admit()?;
        let families = CommittedTickRowFamilies {
            graph: graph_rows,
            state: semantic_batches::compose_material_state_rows(&material)?,
            event: events.encoded,
            choice_receipt,
            checkpoint,
            archive_dirty_receipt: self.archive.admit()?,
        };
        drop(families_timing);
        let envelope = attest(
            campaign,
            &identity,
            families,
            &decoded_register
                .stored_form()
                .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?,
            &admitted.receipt_bytes,
            history_checkpoint,
        )?;
        drop(admitted.receipt_bytes);
        if !admitted_marker_matches(self.marker.as_ref(), &identity, envelope.digest())? {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        Ok(StoredMaterialTick {
            identity,
            envelope,
            graph,
            material,
            sections,
            register: decoded_register,
            lookup_identity,
            lookup_chain,
            history_checkpoint,
            events: events.decoded,
            closed_fund,
        })
    }
}

// Only runtime authority can authenticate organizer inputs. The player uses
// the restricted projection; no observer SQL view acquires private input access.
pub(crate) fn authenticated_organizer_actions(
    client: &mut impl GenericClient,
    source: StoredTickReadSource,
    campaign: CampaignId,
    tick: u64,
    stored: &StoredMaterialTick<'_>,
    authority: MaterialReadAuthority<'_, '_>,
) -> Result<Option<OrderedPracticeActionBatch>, MaterialRuntimeError> {
    let MaterialReadAuthority {
        components,
        opening: foundation_opening,
        catalog,
        resolver,
        ..
    } = authority;
    let register = &stored.register;
    let Some(config) = register.organizer_config() else {
        return Ok(None);
    };
    if source != StoredTickReadSource::Runtime {
        return Err(MaterialRuntimeError::OrganizerObserverProjectionRefused);
    }
    let previous_tick = tick
        .checked_sub(1)
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    let opening = if previous_tick == 0 {
        babylon_practice_contract::initial_organizer_state(config)
            .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?
    } else {
        let previous = read_stored_material_tick_rows(
            client,
            source,
            campaign,
            previous_tick,
            MaterialReadAuthority {
                scope: stored.graph.scenario_scope(),
                foundation_digest: stored.identity.foundation_digest(),
                components,
                opening: foundation_opening,
                catalog,
                resolver,
                lookup_chain: None,
                witnesses: [None, None],
                receipt_witness: None,
                previous: None,
            },
        )?;
        components.validate_sections(&previous.sections)?;
        if previous.identity.foundation_digest() != stored.identity.foundation_digest()
            || previous.register.organizer_config() != Some(config)
        {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        previous
            .register
            .organizer_state()
            .cloned()
            .ok_or(MaterialRuntimeError::InvalidCheckpoint)?
    };
    let command = crate::organizer_runtime::capture_pending(client, campaign, tick)?.admit()?;
    if command.as_ref().is_some_and(|(_, consumed)| {
        consumed.and_then(|period| u64::try_from(period).ok()) != Some(tick)
    }) {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    let commitment = command.map(|(commitment, _)| commitment);
    let receipt = register
        .organizer_journal()
        .and_then(|journal| {
            journal
                .periods
                .iter()
                .flat_map(OrganizerPeriodJournalEntries::receipts)
                .find(|receipt| {
                    receipt.actor_id == config.controlled_actor_id && receipt.period == tick
                })
        })
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    if receipt.commitment_id != commitment.as_ref().map(|input| input.commitment_id) {
        return Err(MaterialRuntimeError::InvalidCheckpoint);
    }
    babylon_practice_contract::organizer_action_batch(
        config,
        &opening,
        commitment.as_ref(),
        components.session_id().clone(),
    )
    .map(Some)
    .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)
}

pub(crate) fn observer_organizer_actions(
    client: &mut impl GenericClient,
    campaign: CampaignId,
    tick: u64,
    stored: &StoredMaterialTick<'_>,
    authority: MaterialReadAuthority<'_, '_>,
    bytes: &[u8],
) -> Result<Option<OrderedPracticeActionBatch>, MaterialRuntimeError> {
    let MaterialReadAuthority {
        components,
        opening,
        catalog,
        resolver,
        witnesses,
        previous,
        ..
    } = authority;
    let Some(config) = stored.register.organizer_config() else {
        return Ok(None);
    };
    let previous_tick = tick
        .checked_sub(1)
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    let prior = if previous_tick == 0 {
        babylon_practice_contract::initial_organizer_state(config)
            .map_err(|_| MaterialRuntimeError::InvalidCheckpoint)?
    } else if let Some(previous) = previous {
        let register = previous.register_for(campaign, stored, components)?;
        if register.organizer_config() != Some(config) {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        register
            .organizer_state()
            .cloned()
            .ok_or(MaterialRuntimeError::InvalidCheckpoint)?
    } else {
        let previous = read_stored_material_tick_rows(
            client,
            StoredTickReadSource::FullObserver,
            campaign,
            previous_tick,
            MaterialReadAuthority {
                scope: stored.graph.scenario_scope(),
                foundation_digest: stored.identity.foundation_digest(),
                components,
                opening,
                catalog,
                resolver,
                lookup_chain: None,
                witnesses,
                receipt_witness: None,
                previous: None,
            },
        )?;
        components.validate_sections(&previous.sections)?;
        if previous.identity.foundation_digest() != stored.identity.foundation_digest()
            || previous.register.organizer_config() != Some(config)
        {
            return Err(MaterialRuntimeError::InvalidCheckpoint);
        }
        previous
            .register
            .organizer_state()
            .cloned()
            .ok_or(MaterialRuntimeError::InvalidCheckpoint)?
    };
    let current = stored
        .register
        .organizer_state()
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    let journal = stored
        .register
        .organizer_journal()
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    observer_actions::reconstruct(
        config,
        &prior,
        current,
        journal,
        components.session_id(),
        tick,
        bytes,
    )
    .map(Some)
}

pub(crate) fn validate_component_identity(
    client: &mut impl GenericClient,
    source: StoredTickReadSource,
    campaign: CampaignId,
    tick: u64,
    stored: &StoredMaterialTick<'_>,
    authority: MaterialReadAuthority<'_, '_>,
) -> Result<(), MaterialRuntimeError> {
    let MaterialReadAuthority { components, .. } = authority;
    components.validate_sections(&stored.sections)?;
    let tick_sql = i64::try_from(tick).map_err(|_| MaterialRuntimeError::Bounds)?;
    let row = client
        .query_opt(
            &format!(
                "SELECT layout_version,action_batch_digest,exact_action_batch_bytes FROM {} \
            WHERE campaign_id=$1::uuid AND resolve_tick=$2",
                source.relation(StoredTickRelation::TickActionBatch)
            ),
            &[campaign.as_uuid(), &tick_sql],
        )?
        .ok_or(MaterialRuntimeError::InvalidCheckpoint)?;
    let bytes = row.try_get::<_, Vec<u8>>(2)?;
    let accepted = match source {
        StoredTickReadSource::Runtime => {
            authenticated_organizer_actions(client, source, campaign, tick, stored, authority)?
        }
        StoredTickReadSource::FullObserver => {
            observer_organizer_actions(client, campaign, tick, stored, authority, &bytes)?
        }
    };
    components.validate_actions(
        tick,
        row.try_get(0)?,
        &row.try_get::<_, Vec<u8>>(1)?,
        &bytes,
        accepted.as_ref(),
    )
}

#[cfg(test)]
#[path = "closing_turn_tests.rs"]
mod closing_turn_tests;

#[cfg(test)]
mod writer_bounds_tests {
    use super::*;
    use crate::CurrentSchemaError;

    #[test]
    fn validated_caller_gets_bounded_writer_settings_without_mutating_the_input() {
        let mut caller = Config::new();
        caller
            .host("127.0.0.1")
            .user("writer")
            .dbname("campaigns")
            .connect_timeout(Duration::from_secs(3600))
            .tcp_user_timeout(Duration::from_secs(3600));
        let bounded = bounded_material_writer_config(&caller).expect(
            "the fixture call `bounded_material_writer_config` succeeds for the authored inputs",
        );
        assert_eq!(bounded.get_user(), caller.get_user());
        assert_eq!(bounded.get_dbname(), caller.get_dbname());
        assert_eq!(
            bounded.get_connect_timeout().copied(),
            Some(WRITER_CONNECT_TIMEOUT)
        );
        assert_eq!(
            bounded.get_tcp_user_timeout().copied(),
            Some(WRITER_TCP_USER_TIMEOUT)
        );
        assert_eq!(bounded.get_options(), Some(WRITER_STARTUP_OPTIONS));
        assert_eq!(caller.get_options(), None);
        crate::postgres_catalog::validate_connection_target(&caller)
            .expect("the authored fixture satisfies the rule");
        assert!(!WRITER_STARTUP_OPTIONS.contains("default_transaction_read_only=on"));
        assert!(WRITER_STARTUP_OPTIONS.contains("-c jit=off"));
    }

    #[test]
    fn caller_startup_options_are_refused_even_when_equal_to_trusted_settings() {
        for options in [
            "-c lock_timeout=0 -c statement_timeout=0",
            WRITER_STARTUP_OPTIONS,
            "",
        ] {
            let mut caller = Config::new();
            caller.host("127.0.0.1").options(options);
            assert!(matches!(
                bounded_material_writer_config(&caller),
                Err(MaterialRuntimeError::Graph(
                    RustPersistenceRuntimeError::CurrentSchema(
                        CurrentSchemaError::ConnectionTarget(_)
                    )
                ))
            ));
            assert_eq!(caller.get_options(), Some(options));
        }
    }

    #[test]
    fn writer_settings_do_not_bypass_the_loopback_target_boundary() {
        let mut caller = Config::new();
        caller.host("192.0.2.1");
        assert!(matches!(
            bounded_material_writer_config(&caller),
            Err(MaterialRuntimeError::Graph(
                RustPersistenceRuntimeError::CurrentSchema(CurrentSchemaError::ConnectionTarget(_))
            ))
        ));
    }

    #[test]
    #[ignore = "requires a bootstrapped local BABYLON_RUNTIME_DSN; reads authority and settings only"]
    fn live_bounded_writer_verifies_authority_and_timeouts_in_read_only_transaction() {
        let raw: Config = std::env::var("BABYLON_RUNTIME_DSN")
            .expect("explicit bootstrapped local runtime target")
            .parse()
            .expect("runtime connection configuration");
        let bounded = bounded_material_writer_config(&raw).expect(
            "the fixture call `bounded_material_writer_config` succeeds for the authored inputs",
        );
        let mut client = bounded.connect(NoTls).expect("bounded writer connection");
        let mut transaction = client
            .build_transaction()
            .read_only(true)
            .start()
            .expect("read-only authority probe");
        runtime::verify_runtime_schema_client(&mut transaction)
            .expect("trusted timeout options preserve the active authority check");
        let settings = transaction
            .query_one(
                "SELECT current_setting('statement_timeout')::interval = interval '120 seconds', \
                 current_setting('lock_timeout')::interval = interval '5 seconds', \
                 current_setting('idle_in_transaction_session_timeout')::interval = interval '120 seconds', \
                 current_setting('transaction_read_only') = 'on', \
                 current_setting('jit') = 'off'",
                &[],
            )
            .expect("read bounded connection settings");
        for index in 0..5 {
            assert!(settings.get::<_, bool>(index), "connection setting {index}");
        }
        transaction.rollback().expect("end read-only probe");
        assert_eq!(raw.get_options(), None);
    }
}

#[cfg(test)]
#[test]
pub(crate) fn foundation_session_shares_the_exact_opening_canonical_allocation() {
    let foundation = MichiganContentPreset::FourWeekStandard
        .create_foundation(&crate::test_support::catalog())
        .expect("the authored catalog builds the foundation");
    let opening = foundation.initial_register().shared_canonical_bytes();
    let session = foundation
        .into_session()
        .expect("the fixture opens a session");
    let shared = session.material().shared_canonical_bytes();
    assert!(
        opening.shares_allocation(&shared),
        "the session must clone the opening canonical allocation, not copy it"
    );
    assert_eq!(opening.as_slice(), session.material().canonical_bytes());
    assert_eq!(
        content_digest::sha256_of(opening.as_slice()),
        session.material().digest()
    );
}
