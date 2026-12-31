//! Database-free execution of fully identified replay ticks.

use std::collections::{BTreeMap, TryReserveError};

use babylon_bsl::identity_codec::{IdentityCodecError, StableBslValue};
use babylon_bsl::reader::{Atom, SExpr};
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::allocator_state::AllocatorState;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{StableElementResolver, StableIdentityError};
use babylon_graph::stable_state::{StableGraphState, StableGraphStateHash};
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_graph::working_copy::DetachedCopy;
use babylon_kernel::content_digest::ContentDigest;
use babylon_kernel::replay::{ReplayIdentityError, ReplaySeed, ReplaySessionId};
use babylon_kernel::tick_content_hash::{
    OrderedPracticeActionBatchDigest, PreparedEnvironmentDigest, RefDigest, TickContentHash,
    TickContentHashError, TickContentParts, TickContentPreimage,
};
use babylon_practice_contract::{
    OrderedPracticeActionBatch, ORDERED_PRACTICE_ACTION_BATCH_LAYOUT_VERSION,
};

use crate::choice_receipt::ChoiceReceiptRef;
use crate::committed_event::CommittedEvent;
use crate::material_replay::MaterialBaseInputs;
use crate::material_state::{
    MaterialAllocationGate, MaterialProjectionContext, MaterialState, MaterialStateError,
    MaterialStateRows, ProductionMaterialAllocationGate,
};
use crate::material_world::PreparedMaterialWorld;
use crate::replay_identity;
use crate::replay_identity::{
    PreparedEnvironment, ReplayTickIdentityError, StableWorld, TickPayload, WorldRegisterManifest,
    WorldRegisterSet,
};
use crate::strike_reading::{self, StrikeReadingError, StrikeRoom, Walkout};
use crate::{EventRecord, PreparedRules, TickReport};
use babylon_bsl::causal_contract;
use babylon_bsl::evaluator::Value;
use babylon_bsl::identity_codec;
use babylon_graph::stable_state;
use babylon_practice_contract::OrganizerReceipt;
use std::fmt::Formatter;
use std::fmt::Result as FmtResult;

/// A checked replay-session construction or tick refusal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayTickError {
    /// Scenario, declaration, rule, or schedule preparation failed.
    Preparation {
        /// Human-readable preparation refusal.
        message: String,
    },
    /// One detached adjudication or publication stage failed.
    Execution {
        /// Human-readable execution refusal.
        message: String,
    },
    /// The next completed tick could not be represented.
    TickCounterOverflow,
    /// A runtime action batch contained actions, which this gate forbids.
    NonEmptyActionBatch {
        /// Refused number of accepted actions.
        count: usize,
    },
    /// The action batch belonged to another replay session.
    ActionSessionMismatch,
    /// The action batch named a different resolve tick.
    ActionTickMismatch {
        /// Required next resolve tick.
        expected: u64,
        /// Tick carried by the supplied batch.
        actual: u64,
    },
    /// A tick-owned canonical identity refused its semantic input.
    Identity(ReplayTickIdentityError),
    /// Copying the exact replay-session namespace failed its own typed boundary.
    ReplaySessionIdentity(ReplayIdentityError),
    /// A successful event field could not be projected to stable identity.
    EventIdentity(IdentityCodecError),
    /// One successfully emitted event repeated a retained field name.
    DuplicateSuccessfulEventField {
        /// Exact emitted event type.
        event_type: String,
        /// Repeated field name.
        field: String,
    },
    /// Tick-owned material source identity or projection refused publication.
    MaterialState(MaterialStateError),
    /// Coupled physical closing or graph-owned staffing refused before publication.
    MaterialBase(crate::material_replay::MaterialBaseError),
    /// Stable graph or resolver identity refused the graph.
    Stable(StableIdentityError),
    /// The fixed outer preimage could not be composed.
    Outer(TickContentHashError),
    /// A bounded report buffer could not reserve its exact capacity.
    Allocation {
        /// Stable buffer name.
        field: &'static str,
        /// Exact requested capacity.
        requested: usize,
    },
    /// A deterministic test composer refused before publication.
    Composer {
        /// Stable injected refusal detail.
        message: String,
    },
    /// A prepared tick belongs to another replay session.
    PreparedSessionMismatch,
    /// Another prepared tick was published after this candidate was detached.
    StalePreparedTick {
        /// Completed tick observed when the candidate was prepared.
        prepared_after: i64,
        /// Current completed tick owned by the live session.
        live_completed: i64,
    },
    /// The durable acknowledgement named another resolve tick.
    CommitAcknowledgementTickMismatch {
        /// Resolve tick carried by the prepared report.
        expected: u64,
        /// Resolve tick carried by the acknowledgement.
        actual: u64,
    },
    /// The durable acknowledgement named another tick-content identity.
    CommitAcknowledgementHashMismatch {
        /// Tick-content hash carried by the prepared report.
        expected: [u8; 32],
        /// Tick-content hash carried by the acknowledgement.
        actual: [u8; 32],
    },
    /// A typed restart source did not reproduce one checkpoint section.
    CheckpointMismatch {
        /// Stable section name.
        section: &'static str,
    },
}

impl From<ReplayTickIdentityError> for ReplayTickError {
    fn from(value: ReplayTickIdentityError) -> Self {
        Self::Identity(value)
    }
}

impl From<IdentityCodecError> for ReplayTickError {
    fn from(value: IdentityCodecError) -> Self {
        Self::EventIdentity(value)
    }
}

impl From<StableIdentityError> for ReplayTickError {
    fn from(value: StableIdentityError) -> Self {
        Self::Stable(value)
    }
}

impl From<TickContentHashError> for ReplayTickError {
    fn from(value: TickContentHashError) -> Self {
        Self::Outer(value)
    }
}

impl std::fmt::Display for ReplayTickError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        match self {
            Self::Preparation { message } => {
                write!(formatter, "replay preparation failed: {message}")
            }
            Self::Execution { message } => write!(formatter, "replay execution failed: {message}"),
            Self::TickCounterOverflow => formatter.write_str("replay tick counter overflowed"),
            Self::NonEmptyActionBatch { count } => {
                write!(
                    formatter,
                    "replay action batch must be empty, got {count} actions"
                )
            }
            Self::ActionSessionMismatch => {
                formatter.write_str("replay action batch session does not match")
            }
            Self::ActionTickMismatch { expected, actual } => write!(
                formatter,
                "replay action batch tick mismatch: expected {expected}, got {actual}"
            ),
            Self::Identity(error) => write!(formatter, "replay identity refused: {error:?}"),
            Self::ReplaySessionIdentity(error) => {
                write!(formatter, "replay session identity refused: {error:?}")
            }
            Self::EventIdentity(error) => {
                write!(formatter, "replay event identity refused: {error:?}")
            }
            Self::DuplicateSuccessfulEventField { event_type, field } => write!(
                formatter,
                "replay event {event_type} repeated retained field {field}"
            ),
            Self::MaterialState(error) => write!(formatter, "material state refused: {error:?}"),
            Self::MaterialBase(error) => write!(formatter, "{error}"),
            Self::Stable(error) => write!(formatter, "stable identity refused: {error:?}"),
            Self::Outer(error) => write!(formatter, "tick-content preimage refused: {error:?}"),
            Self::Allocation { field, requested } => {
                write!(formatter, "{field} allocation of {requested} bytes failed")
            }
            Self::Composer { message } => write!(formatter, "replay composer refused: {message}"),
            Self::PreparedSessionMismatch => {
                formatter.write_str("prepared replay tick belongs to another session")
            }
            Self::StalePreparedTick {
                prepared_after,
                live_completed,
            } => write!(
                formatter,
                "prepared replay tick followed {prepared_after}, but the live session completed {live_completed}"
            ),
            Self::CommitAcknowledgementTickMismatch { expected, actual } => write!(
                formatter,
                "commit acknowledgement tick mismatch: expected {expected}, got {actual}"
            ),
            Self::CommitAcknowledgementHashMismatch { .. } => {
                formatter.write_str("commit acknowledgement tick-content hash mismatch")
            }
            Self::CheckpointMismatch { section } => {
                write!(formatter, "checkpoint {section} bytes do not match")
            }
        }
    }
}

impl std::error::Error for ReplayTickError {}

/// Closed durable dispositions that may publish one prepared replay tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReplayCommitDisposition {
    /// The commit operation returned success directly.
    Committed,
    /// An ambiguous commit was reconnected and proven byte-exact.
    ReconciledAfterAmbiguousCommit,
}

/// A prepared replay tick refused before durability or its commit operation failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PreparedReplayCommitError<E> {
    /// Candidate validation or event-publication capacity refused before the commit operation ran.
    Preflight(ReplayTickError),
    /// The caller-owned durable commit operation failed before publication.
    Commit(E),
}

/// Exact durable identity supplied before a prepared replay tick may publish.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReplayCommitAcknowledgement {
    disposition: ReplayCommitDisposition,
    resolve_tick: u64,
    tick_content_hash: TickContentHash,
}

impl ReplayCommitAcknowledgement {
    /// Construct one typed acknowledgement from a durable commit outcome.
    #[must_use]
    pub const fn new(
        disposition: ReplayCommitDisposition,
        resolve_tick: u64,
        tick_content_hash: TickContentHash,
    ) -> Self {
        Self {
            disposition,
            resolve_tick,
            tick_content_hash,
        }
    }

    /// Return the exact durable disposition.
    #[must_use]
    pub const fn disposition(self) -> ReplayCommitDisposition {
        self.disposition
    }

    /// Return the acknowledged resolve tick.
    #[must_use]
    pub const fn resolve_tick(self) -> u64 {
        self.resolve_tick
    }

    /// Return the acknowledged tick-content identity.
    #[must_use]
    pub const fn tick_content_hash(self) -> TickContentHash {
        self.tick_content_hash
    }
}

/// One typed event retained from a successfully published replay tick.
#[derive(Debug, Clone, PartialEq)]
pub struct SuccessfulEvent {
    emitting_rule: String,
    choice_receipt: Option<ChoiceReceiptRef>,
    event_type: String,
    fields: Vec<(String, StableBslValue)>,
}

impl SuccessfulEvent {
    /// Borrow the rule that emitted this observation.
    #[must_use]
    pub fn emitting_rule(&self) -> &str {
        &self.emitting_rule
    }

    /// Return the adjacent realized-choice reference, when present.
    #[must_use]
    pub const fn choice_receipt(&self) -> Option<ChoiceReceiptRef> {
        self.choice_receipt
    }

    /// Borrow the declared event type.
    #[must_use]
    pub fn event_type(&self) -> &str {
        &self.event_type
    }

    /// Borrow retained fields in strict UTF-8 field-name byte order.
    ///
    /// The live event sink preserves emitted order. Only this detached typed
    /// persistence projection is canonicalized, and duplicate names refuse the
    /// replay tick before publication.
    #[must_use]
    pub fn fields(&self) -> &[(String, StableBslValue)] {
        &self.fields
    }
}

/// Exact typed events from one successfully published replay tick.
#[derive(Debug, Clone, PartialEq)]
pub struct SuccessfulEventBatch {
    events: Vec<SuccessfulEvent>,
    source_digest: [u8; 32],
}

trait SuccessfulEventRetention {
    fn copy_string(&self, field: &'static str, source: &str) -> Result<String, ReplayTickError>;

    fn project_value(
        &self,
        value: &Value,
        resolver: &StableElementResolver,
    ) -> Result<StableBslValue, ReplayTickError>;
}

struct ProductionSuccessfulEventRetention;

impl SuccessfulEventRetention for ProductionSuccessfulEventRetention {
    fn copy_string(&self, field: &'static str, source: &str) -> Result<String, ReplayTickError> {
        let mut output = String::new();
        output
            .try_reserve_exact(source.len())
            .map_err(|_: TryReserveError| ReplayTickError::Allocation {
                field,
                requested: source.len(),
            })?;
        output.push_str(source);
        Ok(output)
    }

    fn project_value(
        &self,
        value: &Value,
        resolver: &StableElementResolver,
    ) -> Result<StableBslValue, ReplayTickError> {
        Ok(identity_codec::project_stable_value(value, resolver)?)
    }
}

impl SuccessfulEventBatch {
    /// Borrow retained events in executable order.
    #[must_use]
    pub fn events(&self) -> &[SuccessfulEvent] {
        &self.events
    }

    /// Return SHA-256 of the exact V2 tick event-section bytes.
    #[must_use]
    pub const fn source_digest(&self) -> [u8; 32] {
        self.source_digest
    }

    fn try_from_committed_events<R: SuccessfulEventRetention>(
        source: &[CommittedEvent],
        resolver: &StableElementResolver,
        retention: &R,
        source_digest: [u8; 32],
    ) -> Result<Self, ReplayTickError> {
        let mut events = Vec::new();
        events
            .try_reserve_exact(source.len())
            .map_err(|_: TryReserveError| ReplayTickError::Allocation {
                field: "successful event batch",
                requested: source.len(),
            })?;
        for event in source {
            let emitting_rule =
                retention.copy_string("successful event emitting rule", event.emitting_rule())?;
            let retained_event_type =
                retention.copy_string("successful event type", event.event_type())?;
            let mut retained_fields = Vec::new();
            retained_fields
                .try_reserve_exact(event.payload().len())
                .map_err(|_: TryReserveError| ReplayTickError::Allocation {
                    field: "successful event fields",
                    requested: event.payload().len(),
                })?;
            for (name, value) in event.payload() {
                retained_fields.push((
                    retention.copy_string("successful event field name", name)?,
                    retention.project_value(value, resolver)?,
                ));
            }
            retained_fields
                .sort_unstable_by(|left, right| left.0.as_bytes().cmp(right.0.as_bytes()));
            if let Some(duplicate_index) = retained_fields
                .windows(2)
                .position(|adjacent| adjacent[0].0 == adjacent[1].0)
            {
                let (field, _) = retained_fields.remove(duplicate_index + 1);
                return Err(ReplayTickError::DuplicateSuccessfulEventField {
                    event_type: retained_event_type,
                    field,
                });
            }
            events.push(SuccessfulEvent {
                emitting_rule,
                choice_receipt: event.choice_receipt(),
                event_type: retained_event_type,
                fields: retained_fields,
            });
        }
        Ok(Self {
            events,
            source_digest,
        })
    }
}

/// Non-durable evidence returned by one successful identified replay tick.
#[derive(Debug)]
pub struct IdentifiedTickReport {
    report: TickReport,
    action_batch_bytes: Vec<u8>,
    action_batch_layout_version: u32,
    action_batch_digest: OrderedPracticeActionBatchDigest,
    prior_registers: WorldRegisterSet,
    prior_world: StableWorld,
    result_registers: WorldRegisterSet,
    result_world: StableWorld,
    result_stable_graph: StableGraphState,
    successful_event_batch: SuccessfulEventBatch,
    material_state_rows: MaterialStateRows,
    resolver_manifest_bytes: Vec<u8>,
    prepared_environment_bytes: Vec<u8>,
    replay_session_identity: ReplaySessionId,
    rng_seed: ReplaySeed,
    content_digest: ContentDigest,
    reference_digest: RefDigest,
    payload: TickPayload,
    outer_preimage: TickContentPreimage,
    resolver_manifest_digest: [u8; 32],
    prepared_environment_digest: PreparedEnvironmentDigest,
    prior_stable_graph_digest: StableGraphStateHash,
    result_stable_graph_digest: StableGraphStateHash,
    tick_content_hash: TickContentHash,
}

impl IdentifiedTickReport {
    /// Borrow the existing administrative tick evidence.
    #[must_use]
    pub const fn report(&self) -> &TickReport {
        &self.report
    }

    /// Consume the identified evidence and return its administrative tick report.
    ///
    /// The durable runtime uses this after acknowledgement when a bounded
    /// observation replaces the detailed persistence evidence.
    #[must_use]
    pub fn into_report(self) -> TickReport {
        self.report
    }

    /// Borrow the exact accepted-action batch bytes.
    #[must_use]
    pub fn action_batch_bytes(&self) -> &[u8] {
        &self.action_batch_bytes
    }

    /// Return the accepted-action batch layout version.
    #[must_use]
    pub const fn action_batch_layout_version(&self) -> u32 {
        self.action_batch_layout_version
    }

    /// Return the accepted-action batch digest.
    #[must_use]
    pub const fn action_batch_digest(&self) -> OrderedPracticeActionBatchDigest {
        self.action_batch_digest
    }

    /// Borrow the exact prior register set.
    #[must_use]
    pub const fn prior_registers(&self) -> &WorldRegisterSet {
        &self.prior_registers
    }

    /// Borrow the exact prior stable world.
    #[must_use]
    pub const fn prior_world(&self) -> &StableWorld {
        &self.prior_world
    }

    /// Borrow the exact result register set.
    #[must_use]
    pub const fn result_registers(&self) -> &WorldRegisterSet {
        &self.result_registers
    }

    /// Borrow the exact result stable world.
    #[must_use]
    pub const fn result_world(&self) -> &StableWorld {
        &self.result_world
    }

    /// Borrow the exact typed result graph and its canonical identity bytes.
    #[must_use]
    pub const fn result_stable_graph(&self) -> &StableGraphState {
        &self.result_stable_graph
    }

    /// Borrow the exact typed events from the successful tick.
    #[must_use]
    pub const fn successful_event_batch(&self) -> &SuccessfulEventBatch {
        &self.successful_event_batch
    }

    /// Return SHA-256 of the exact ordered choice-receipt payload section.
    #[must_use]
    pub const fn choice_receipt_source_digest(&self) -> [u8; 32] {
        self.payload.choice_receipt_section_digest()
    }

    /// Borrow the detached typed material projection for this completed tick.
    #[must_use]
    pub const fn material_state_rows(&self) -> &MaterialStateRows {
        &self.material_state_rows
    }

    /// Borrow the exact resolver manifest used to adjudicate this tick.
    #[must_use]
    pub fn resolver_manifest_bytes(&self) -> &[u8] {
        &self.resolver_manifest_bytes
    }

    /// Borrow the exact prepared environment used to adjudicate this tick.
    #[must_use]
    pub fn prepared_environment_bytes(&self) -> &[u8] {
        &self.prepared_environment_bytes
    }

    /// Borrow the exact replay-session namespace used by this tick.
    #[must_use]
    pub const fn replay_session_identity(&self) -> &ReplaySessionId {
        &self.replay_session_identity
    }

    /// Return the exact replay seed used by this tick.
    #[must_use]
    pub const fn rng_seed(&self) -> ReplaySeed {
        self.rng_seed
    }

    /// Borrow the immutable mechanics-content digest used by this tick.
    #[must_use]
    pub const fn content_digest(&self) -> &ContentDigest {
        &self.content_digest
    }

    /// Return the immutable reference-data digest used by this tick.
    #[must_use]
    pub const fn reference_digest(&self) -> RefDigest {
        self.reference_digest
    }

    /// Borrow the exact governed tick payload.
    #[must_use]
    pub const fn payload(&self) -> &TickPayload {
        &self.payload
    }

    /// Borrow the exact fixed outer preimage.
    #[must_use]
    pub const fn outer_preimage(&self) -> &TickContentPreimage {
        &self.outer_preimage
    }

    /// Return the sealed resolver-manifest digest.
    #[must_use]
    pub const fn resolver_manifest_digest(&self) -> [u8; 32] {
        self.resolver_manifest_digest
    }

    /// Return the prepared-environment digest.
    #[must_use]
    pub const fn prepared_environment_digest(&self) -> PreparedEnvironmentDigest {
        self.prepared_environment_digest
    }

    /// Return the prior stable-graph digest.
    #[must_use]
    pub const fn prior_stable_graph_digest(&self) -> StableGraphStateHash {
        self.prior_stable_graph_digest
    }

    /// Return the result stable-graph digest.
    #[must_use]
    pub const fn result_stable_graph_digest(&self) -> StableGraphStateHash {
        self.result_stable_graph_digest
    }

    /// Return the authoritative tick-content identity.
    #[must_use]
    pub const fn tick_content_hash(&self) -> TickContentHash {
        self.tick_content_hash
    }
}

/// One loaded replay environment advanced through the sealed V2 identity path.
pub struct ReplayTickSession<G> {
    graph: G,
    prepared: PreparedRules,
    completed_tick: i64,
    session: ReplaySessionId,
    seed: ReplaySeed,
    content: ContentDigest,
    reference: RefDigest,
    resolver: StableElementResolver,
    register_manifest: WorldRegisterManifest,
    prepared_environment: PreparedEnvironment,
    material_state: MaterialState,
    /// How the last published tick identified the graph and the registers it left, which are the next tick's opening.
    /// `None` before the first tick and after a restore.
    left: Option<ReplayPriorIdentity>,
}

/// One fully adjudicated replay tick held outside every live session owner.
///
/// Dropping this value abandons the candidate. Only [`ReplayTickSession::acknowledge_prepared`]
/// or [`ReplayTickSession::commit_prepared_and_publish`] may move its graph, material state, event
/// batch, and tick counter into the live session.
pub struct PreparedReplayTick<G> {
    source_session: ReplaySessionId,
    prepared_after: i64,
    resolve_tick: i64,
    graph: G,
    /// The identities of `graph`, where the tick changed its shape.
    shape: Option<StableElementResolver>,
    material_state: MaterialState,
    events: Vec<EventRecord>,
    report: IdentifiedTickReport,
}

trait ReplayPublicationAllocationGate {
    fn reserve(&self, sink: &mut CollectingSink, additional: usize) -> Result<(), ReplayTickError>;
}

struct ProductionReplayPublicationAllocationGate;

impl ReplayPublicationAllocationGate for ProductionReplayPublicationAllocationGate {
    fn reserve(&self, sink: &mut CollectingSink, additional: usize) -> Result<(), ReplayTickError> {
        sink.events
            .try_reserve_exact(additional)
            .map_err(|_: TryReserveError| ReplayTickError::Allocation {
                field: "acknowledged replay event publication",
                requested: additional,
            })
    }
}

impl<G> PreparedReplayTick<G> {
    /// Borrow the sole identified report from which persistence rows derive.
    #[must_use]
    pub const fn report(&self) -> &IdentifiedTickReport {
        &self.report
    }
}

impl<G: GraphSubstrate + CanonicalState + AllocatorState + DetachedCopy> ReplayTickSession<G> {
    /// Load, verify, and seal one replay environment without executing a tick.
    ///
    /// # Errors
    /// Returns the first preparation, stable-identity, rules-hash, or bounded
    /// canonical-composition refusal.
    #[allow(
        clippy::too_many_arguments,
        reason = "the constructor makes every authoritative replay identity explicit"
    )]
    pub fn new(
        scenario_src: &str,
        prelude_src: Option<&str>,
        rule_src: &str,
        graph: G,
        session: ReplaySessionId,
        seed: ReplaySeed,
        content: ContentDigest,
        reference: RefDigest,
        material_state: MaterialState,
    ) -> Result<Self, ReplayTickError> {
        Self::new_with_instances(
            scenario_src,
            prelude_src,
            rule_src,
            graph,
            session,
            seed,
            content,
            reference,
            material_state,
            None,
        )
    }

    /// Compile native captured instances against the same BSL declarations,
    /// rules and replay environment as an authored scenario.
    ///
    /// # Errors
    /// Refuses invalid seed admission or any ordinary replay preparation failure.
    #[allow(
        clippy::too_many_arguments,
        reason = "the constructor makes every authoritative replay identity explicit"
    )]
    pub fn new_with_graph_seed(
        scenario_src: &str,
        prelude_src: Option<&str>,
        rule_src: &str,
        graph: G,
        session: ReplaySessionId,
        seed: ReplaySeed,
        content: ContentDigest,
        reference: RefDigest,
        material_state: MaterialState,
        instances: &babylon_bsl::scenario_seed::GraphSeed,
    ) -> Result<Self, ReplayTickError> {
        Self::new_with_instances(
            scenario_src,
            prelude_src,
            rule_src,
            graph,
            session,
            seed,
            content,
            reference,
            material_state,
            Some(instances),
        )
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "shared constructor retains explicit replay identity and instance source"
    )]
    fn new_with_instances(
        scenario_src: &str,
        prelude_src: Option<&str>,
        rule_src: &str,
        mut graph: G,
        session: ReplaySessionId,
        seed: ReplaySeed,
        content: ContentDigest,
        reference: RefDigest,
        material_state: MaterialState,
        instances: Option<&babylon_bsl::scenario_seed::GraphSeed>,
    ) -> Result<Self, ReplayTickError> {
        let expected_reference = material_state.reference_bundle_digest();
        let actual_reference = *reference.as_bytes();
        if actual_reference != expected_reference {
            return Err(ReplayTickError::MaterialState(
                MaterialStateError::ReferenceBundleMismatch {
                    expected: expected_reference,
                    actual: actual_reference,
                },
            ));
        }
        let prepared = match instances {
            Some(instances) => crate::prepare_rules_with_graph_seed(
                scenario_src,
                prelude_src,
                rule_src,
                &mut graph,
                instances,
            ),
            None => crate::prepare_rules(scenario_src, prelude_src, rule_src, &mut graph),
        }
        .map_err(|error| ReplayTickError::Preparation {
            message: error.to_string(),
        })?;
        if let Some(room) = StrikeRoom::declared(&prepared.room) {
            if prepared.rules.iter().any(|(_, loaded)| {
                loaded.execution == babylon_bsl::rule_pipeline::RuleExecution::MaterialCycle
            }) {
                room.admit(&graph).map_err(|error| {
                    ReplayTickError::MaterialBase(
                        crate::material_replay::MaterialBaseError::Strikes(error),
                    )
                })?;
            }
        }
        let resolver = StableElementResolver::seal(
            &graph,
            &prepared.scenario_scope,
            &prepared.node_content_ids,
            &prepared.hyperedge_content_ids,
        )?;
        let register_manifest = replay_identity::world_register_manifest()?;
        let prepared_environment = replay_identity::encode_prepared_environment(
            &content,
            &prepared,
            &resolver,
            &register_manifest,
        )?;
        Ok(Self {
            graph,
            prepared,
            completed_tick: 0,
            session,
            seed,
            content,
            reference,
            resolver,
            register_manifest,
            prepared_environment,
            material_state,
            left: None,
        })
    }

    /// Require the sole authored invocation before binding the material register.
    ///
    /// # Errors
    /// Refuses absent or repeated material-cycle rules. Graph-only analysis may
    /// load a material rule, but it cannot supply the material execution host.
    pub fn validate_material_cycle(&self) -> Result<(), ReplayTickError> {
        let found = self
            .prepared
            .rules
            .iter()
            .filter(|(_, rule)| {
                rule.execution == babylon_bsl::rule_pipeline::RuleExecution::MaterialCycle
            })
            .count();
        if found != 1 {
            return Err(ReplayTickError::MaterialBase(
                crate::material_replay::MaterialBaseError::InvocationCount { found },
            ));
        }
        Ok(())
    }

    /// The captured organizer register and its two role-separated operations agree exactly.
    pub(crate) fn validate_organizer_cycle(&self, active: bool) -> Result<(), ReplayTickError> {
        use babylon_bsl::rule_pipeline::RuleExecution;
        for operation in [
            RuleExecution::OrganizerProducts,
            RuleExecution::OrganizerPractice,
        ] {
            let found = self
                .prepared
                .rules
                .iter()
                .filter(|(_, rule)| rule.execution == operation)
                .count();
            if found != usize::from(active) {
                return Err(ReplayTickError::Execution { message: format!("organizer host requires exactly {} {operation:?} operations, found {found}", usize::from(active)) });
            }
        }
        Ok(())
    }

    /// Match the exact private opponent host to its single ordered native rule.
    pub(crate) fn validate_city_pd_cycle(&self, active: bool) -> Result<(), ReplayTickError> {
        use babylon_bsl::rule_pipeline::RuleExecution;
        let found = self
            .prepared
            .rules
            .iter()
            .enumerate()
            .filter(|(_, (_, rule))| rule.execution == RuleExecution::CityPdObserve)
            .map(|(index, _)| index)
            .collect::<Vec<_>>();
        if found.len() != usize::from(active) {
            return Err(ReplayTickError::Execution {
                message: format!(
                    "City PD host requires {} observations, found {}",
                    usize::from(active),
                    found.len()
                ),
            });
        }
        if let Some(&index) = found.first() {
            let practice = self
                .prepared
                .rules
                .iter()
                .position(|(_, rule)| rule.execution == RuleExecution::OrganizerPractice)
                .ok_or_else(|| ReplayTickError::Execution {
                    message: "City PD requires organizer practice".to_owned(),
                })?;
            if practice >= index {
                return Err(ReplayTickError::Execution {
                    message: "City PD must follow organizer practice".to_owned(),
                });
            }
        }
        Ok(())
    }

    /// Match the county's session rule to the captured county administration: it is absent without
    /// one, and with one it runs once after the organizer's practice and the City PD's observation.
    pub(crate) fn validate_county_review_cycle(&self, active: bool) -> Result<(), ReplayTickError> {
        let order = self
            .prepared
            .rules
            .iter()
            .map(|(_, rule)| rule.execution)
            .collect::<Vec<_>>();
        county_review_placement(&order, active)
    }

    /// Admit graph field ownership and require one governed decision after the material close.
    /// The normal effect scanner includes every possible guarded/loop write.
    pub(crate) fn validate_material_field_ownership(
        &self,
        companies: bool,
    ) -> Result<(), ReplayTickError> {
        use crate::company_graph::{FIELDS, LEAST_RATE, ORDER_PERIOD};
        use crate::food_stamps;
        use crate::material_replay::portfolios::DECISION_RULE;
        use crate::material_replay::MaterialBaseError;
        use crate::material_staffing::{STAFFING_FIELDS, STANDING_FIELDS};
        use babylon_bsl::causal_contract::EffectSignature;
        let order = self
            .prepared
            .rules
            .iter()
            .position(|(id, _)| id == DECISION_RULE);
        let close = self.prepared.rules.iter().position(|(_, r)| {
            r.execution == babylon_bsl::rule_pipeline::RuleExecution::MaterialCycle
        });
        if order.is_some() != companies
            || order.is_some_and(|index| close.is_none_or(|j| j >= index))
        {
            return Err(ReplayTickError::Execution {
                message:
                    "companies require their governed investment order after the material period"
                        .to_owned(),
            });
        }

        self.validate_removals()?;
        for (rule_id, loaded) in &self.prepared.rules {
            let effects = causal_contract::effect_footprint(&loaded.rule).map_err(|error| {
                ReplayTickError::MaterialBase(MaterialBaseError::StaffingEffectAnalysis {
                    rule_id: rule_id.clone(),
                    error,
                })
            })?;
            if names_call(
                &loaded.rule,
                "add-hyperedge",
                |target| matches!(target, Atom::EnumRef {enum_type, member} if enum_type == "HyperedgeType" && member == "STRIKE"),
            ) || effects.iter().any(|effect| {
                matches!(effect,
                EffectSignature::HyperedgeField(field) | EffectSignature::MembershipField(field)
                if crate::strike_reading::FIELDS.contains(&field.as_str()))
            }) {
                return Err(ReplayTickError::MaterialBase(
                    MaterialBaseError::StrikeOwner {
                        rule_id: rule_id.clone(),
                    },
                ));
            }
            for effect in effects {
                if let EffectSignature::NodeField(field) = effect {
                    if companies
                        && FIELDS.contains(&field.as_str())
                        && !(rule_id == DECISION_RULE
                            && matches!(field.as_str(), LEAST_RATE | ORDER_PERIOD))
                    {
                        return Err(ReplayTickError::MaterialBase(
                            MaterialBaseError::CompanyFieldOwner {
                                rule_id: rule_id.clone(),
                                field,
                            },
                        ));
                    }
                    let decides = [food_stamps::STAMPS, food_stamps::COVERED];
                    if food_stamps::EVIDENCE.contains(&field.as_str())
                        || (decides.contains(&field.as_str())
                            && rule_id != food_stamps::DECISION_RULE)
                    {
                        return Err(ReplayTickError::MaterialBase(
                            MaterialBaseError::FoodStampsFieldOwner {
                                rule_id: rule_id.clone(),
                                field,
                            },
                        ));
                    }
                    if STAFFING_FIELDS.contains(&field.as_str())
                        || STANDING_FIELDS.contains(&field.as_str())
                        || crate::labour_access::ENGINE_FIELDS.contains(&field.as_str())
                        || crate::prisons::ENGINE_FIELDS.contains(&field.as_str())
                        || crate::farmland::ENGINE_FIELDS.contains(&field.as_str())
                        || field == crate::roster_graph::WORKPLACE_MEMBERS
                    {
                        return Err(ReplayTickError::MaterialBase(
                            MaterialBaseError::StaffingFieldOwner {
                                rule_id: rule_id.clone(),
                                field,
                            },
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    /// Refuse a rule that takes itself out of the graph where no rule brings a node of its type in: what the opening
    /// put there is the engine's (ADR423). A removal of another node is refused in the period it would happen.
    fn validate_removals(&self) -> Result<(), ReplayTickError> {
        use crate::material_replay::MaterialBaseError;
        let rules = &self.prepared.rules;
        for (rule_id, loaded) in rules {
            if !names_call(
                &loaded.rule,
                "remove-node",
                |target| matches!(target, Atom::Symbol(name) if name == "self"),
            ) {
                continue;
            }
            let node_type =
                babylon_bsl::tick::subject_type_of_rule(loaded, None).map_err(|error| {
                    ReplayTickError::Execution {
                        message: error.message,
                    }
                })?;
            let minted = rules.iter().any(|(_, rule)| {
                names_call(
                    &rule.rule,
                    "add-node",
                    |target| matches!(target, Atom::EnumRef { member, .. } if *member == node_type),
                )
            });
            if !minted {
                return Err(ReplayTickError::MaterialBase(
                    MaterialBaseError::OpeningElementRemoval {
                        rule_id: rule_id.clone(),
                        node_type,
                    },
                ));
            }
        }
        Ok(())
    }

    /// Execute and atomically publish the next fully identified tick.
    ///
    /// # Errors
    /// Returns the first action, tick, execution, identity, stable-state,
    /// outer-hash, or event-reservation refusal without advancing the session.
    pub fn advance(
        &mut self,
        sink: &mut CollectingSink,
        actions: &OrderedPracticeActionBatch,
    ) -> Result<IdentifiedTickReport, ReplayTickError> {
        self.advance_with_boundaries(
            sink,
            actions,
            &ProductionReplayIdentityComposer,
            &ProductionMaterialAllocationGate,
        )
    }

    /// Adjudicate the next tick into detached owners without publishing it.
    ///
    /// # Errors
    /// Returns the same checked action, execution, identity, material, and
    /// allocation refusals as [`Self::advance`]. The live session and every
    /// caller-owned event sink remain untouched on both success and failure.
    pub fn prepare_advance(
        &self,
        actions: &OrderedPracticeActionBatch,
    ) -> Result<PreparedReplayTick<G>, ReplayTickError> {
        self.prepare_with_material(actions, None)
            .map(|(graph, _)| graph)
    }

    pub(crate) fn prepare_material_advance(
        &self,
        actions: &OrderedPracticeActionBatch,
        material: MaterialBaseInputs<'_>,
    ) -> Result<(PreparedReplayTick<G>, PreparedMaterialWorld), ReplayTickError> {
        let (graph, material) = self.prepare_with_material(actions, Some(material))?;
        let material = material.ok_or(ReplayTickError::MaterialBase(
            crate::material_replay::MaterialBaseError::MissingCandidate,
        ))?;
        Ok((graph, material))
    }

    fn prepare_with_material(
        &self,
        actions: &OrderedPracticeActionBatch,
        material: Option<MaterialBaseInputs<'_>>,
    ) -> Result<(PreparedReplayTick<G>, Option<PreparedMaterialWorld>), ReplayTickError> {
        let next_tick = self
            .completed_tick
            .checked_add(1)
            .ok_or(ReplayTickError::TickCounterOverflow)?;
        let organizer_actions_admitted = material
            .as_ref()
            .map(|inputs| inputs.validate_actions(actions))
            .transpose()
            .map_err(ReplayTickError::MaterialBase)?
            .unwrap_or(false);
        validate_replay_action_batch(
            &self.session,
            actions,
            next_tick,
            organizer_actions_admitted,
        )?;
        let candidate_material = self
            .material_state
            .try_detached(&ProductionMaterialAllocationGate)
            .map_err(replay_material_error)?;
        let mut candidate_graph = self.graph.detached_copy();
        let mut candidate_sink = CollectingSink::default();
        let execution = ReplayExecutionInputs {
            session: &self.session,
            seed: self.seed,
            content: &self.content,
            reference: self.reference,
            resolver: &self.resolver,
            register_manifest: &self.register_manifest,
            prepared_environment: &self.prepared_environment,
            actions,
            opening: self.left.as_ref(),
            organizer_actions_admitted,
            composer: &ProductionReplayIdentityComposer,
            material_state: &candidate_material,
            material_allocation: &ProductionMaterialAllocationGate,
        };
        let ticked = crate::run_prepared_replay_tick(
            &self.prepared,
            &mut candidate_graph,
            &mut candidate_sink,
            next_tick,
            execution,
            material,
        )?;
        Ok((
            PreparedReplayTick {
                source_session: self.session.clone(),
                prepared_after: self.completed_tick,
                resolve_tick: next_tick,
                graph: candidate_graph,
                shape: ticked.shape,
                material_state: candidate_material,
                events: candidate_sink.events,
                report: ticked.report,
            },
            ticked.material,
        ))
    }

    /// Publish one detached candidate after exact durable acknowledgement.
    ///
    /// # Errors
    /// Refuses a foreign or stale candidate, a mismatched acknowledgement, or
    /// event capacity that cannot be reserved. Every refusal leaves the live
    /// graph, material state, tick counter, allocator cursors, and sink intact.
    pub fn acknowledge_prepared(
        &mut self,
        sink: &mut CollectingSink,
        prepared: PreparedReplayTick<G>,
        acknowledgement: ReplayCommitAcknowledgement,
    ) -> Result<IdentifiedTickReport, ReplayTickError> {
        let resolve_tick = self.validate_prepared_publication(&prepared)?;
        if acknowledgement.resolve_tick != resolve_tick {
            return Err(ReplayTickError::CommitAcknowledgementTickMismatch {
                expected: resolve_tick,
                actual: acknowledgement.resolve_tick,
            });
        }
        let expected_hash = *prepared.report.tick_content_hash().as_bytes();
        let actual_hash = *acknowledgement.tick_content_hash.as_bytes();
        if actual_hash != expected_hash {
            return Err(ReplayTickError::CommitAcknowledgementHashMismatch {
                expected: expected_hash,
                actual: actual_hash,
            });
        }
        ProductionReplayPublicationAllocationGate.reserve(sink, prepared.events.len())?;
        Ok(self.publish_prepared_infallibly(sink, prepared))
    }

    /// Preflight one detached candidate, run its durable commit operation, then publish it.
    ///
    /// Candidate identity, session freshness, tick conversion, and exact event-buffer capacity are
    /// checked before `commit` runs. A successful commit closure is followed only by moves into the
    /// already-reserved live owners, so durable success has no fallible acknowledgement tail.
    ///
    /// # Errors
    /// Returns [`PreparedReplayCommitError::Preflight`] without invoking `commit` when candidate
    /// validation or event reservation refuses. Returns [`PreparedReplayCommitError::Commit`]
    /// without publishing when the caller-owned durable operation refuses.
    pub fn commit_prepared_and_publish<E, F>(
        &mut self,
        sink: &mut CollectingSink,
        prepared: PreparedReplayTick<G>,
        commit: F,
    ) -> Result<(IdentifiedTickReport, ReplayCommitDisposition), PreparedReplayCommitError<E>>
    where
        F: FnOnce(&IdentifiedTickReport) -> Result<ReplayCommitDisposition, E>,
    {
        self.commit_prepared_and_publish_with_allocation(
            sink,
            prepared,
            commit,
            &ProductionReplayPublicationAllocationGate,
        )
    }

    fn commit_prepared_and_publish_with_allocation<E, F, A>(
        &mut self,
        sink: &mut CollectingSink,
        prepared: PreparedReplayTick<G>,
        commit: F,
        allocation: &A,
    ) -> Result<(IdentifiedTickReport, ReplayCommitDisposition), PreparedReplayCommitError<E>>
    where
        F: FnOnce(&IdentifiedTickReport) -> Result<ReplayCommitDisposition, E>,
        A: ReplayPublicationAllocationGate,
    {
        self.validate_prepared_publication(&prepared)
            .map_err(PreparedReplayCommitError::Preflight)?;
        allocation
            .reserve(sink, prepared.events.len())
            .map_err(PreparedReplayCommitError::Preflight)?;
        let disposition = commit(&prepared.report).map_err(PreparedReplayCommitError::Commit)?;
        let report = self.publish_prepared_infallibly(sink, prepared);
        Ok((report, disposition))
    }

    fn validate_prepared_publication(
        &self,
        prepared: &PreparedReplayTick<G>,
    ) -> Result<u64, ReplayTickError> {
        if self.session != prepared.source_session {
            return Err(ReplayTickError::PreparedSessionMismatch);
        }
        if self.completed_tick != prepared.prepared_after {
            return Err(ReplayTickError::StalePreparedTick {
                prepared_after: prepared.prepared_after,
                live_completed: self.completed_tick,
            });
        }
        u64::try_from(prepared.resolve_tick).map_err(|_| ReplayTickError::TickCounterOverflow)
    }

    fn publish_prepared_infallibly(
        &mut self,
        sink: &mut CollectingSink,
        prepared: PreparedReplayTick<G>,
    ) -> IdentifiedTickReport {
        self.graph = prepared.graph;
        if let Some(resolver) = prepared.shape {
            self.resolver = resolver;
        }
        self.material_state = prepared.material_state;
        self.completed_tick = prepared.resolve_tick;
        self.left = Some(ReplayPriorIdentity {
            registers: prepared.report.result_registers.clone(),
            world: prepared.report.result_world.clone(),
            stable_graph_digest: prepared.report.result_stable_graph_digest,
        });
        sink.events.extend(prepared.events);
        prepared.report
    }

    #[cfg(test)]
    fn advance_with_composer<C: ReplayIdentityComposer>(
        &mut self,
        sink: &mut CollectingSink,
        actions: &OrderedPracticeActionBatch,
        composer: &C,
    ) -> Result<IdentifiedTickReport, ReplayTickError> {
        self.advance_with_boundaries(sink, actions, composer, &ProductionMaterialAllocationGate)
    }

    #[cfg(test)]
    fn advance_with_material_allocation(
        &mut self,
        sink: &mut CollectingSink,
        actions: &OrderedPracticeActionBatch,
        material_allocation: &dyn MaterialAllocationGate,
    ) -> Result<IdentifiedTickReport, ReplayTickError> {
        self.advance_with_boundaries(
            sink,
            actions,
            &ProductionReplayIdentityComposer,
            material_allocation,
        )
    }

    fn advance_with_boundaries<C: ReplayIdentityComposer>(
        &mut self,
        sink: &mut CollectingSink,
        actions: &OrderedPracticeActionBatch,
        composer: &C,
        material_allocation: &dyn MaterialAllocationGate,
    ) -> Result<IdentifiedTickReport, ReplayTickError> {
        let next_tick = self
            .completed_tick
            .checked_add(1)
            .ok_or(ReplayTickError::TickCounterOverflow)?;
        validate_replay_action_batch(&self.session, actions, next_tick, false)?;
        let candidate_material = self
            .material_state
            .try_detached(material_allocation)
            .map_err(replay_material_error)?;
        let execution = ReplayExecutionInputs {
            session: &self.session,
            seed: self.seed,
            content: &self.content,
            reference: self.reference,
            resolver: &self.resolver,
            register_manifest: &self.register_manifest,
            prepared_environment: &self.prepared_environment,
            actions,
            opening: None,
            organizer_actions_admitted: false,
            composer,
            material_state: &candidate_material,
            material_allocation,
        };
        let ticked = crate::run_prepared_replay_tick(
            &self.prepared,
            &mut self.graph,
            sink,
            next_tick,
            execution,
            None,
        )?;
        if let Some(resolver) = ticked.shape {
            self.resolver = resolver;
        }
        self.material_state = candidate_material;
        self.left = None;
        self.completed_tick = next_tick;
        Ok(ticked.report)
    }

    /// Return the number of fully published ticks.
    #[must_use]
    pub const fn completed_tick(&self) -> i64 {
        self.completed_tick
    }

    /// Borrow the held graph.
    #[must_use]
    pub const fn graph(&self) -> &G {
        &self.graph
    }

    /// Read the most recent walkout at each workplace from this close.
    ///
    /// # Errors
    /// Refuses malformed strike ties and totals outside the range of hours.
    pub fn latest_walkouts(&self) -> Result<BTreeMap<NodeId, Walkout>, StrikeReadingError> {
        strike_reading::latest_walkouts(&self.graph, &self.prepared.enums)
    }

    /// Borrow the session-owned material sources.
    #[must_use]
    pub const fn material_state(&self) -> &MaterialState {
        &self.material_state
    }

    /// Recompose the current graph through the session's sealed resolver.
    ///
    /// # Errors
    /// Returns the first stable identity, topology, bound, or allocation
    /// refusal without mutating the replay session.
    pub fn stable_graph_state(&self) -> Result<StableGraphState, ReplayTickError> {
        stable_state::encode_stable_graph_state(&self.graph, &self.resolver).map_err(Into::into)
    }

    /// Project the current typed material rows through the captured graph and scope.
    ///
    /// This also supplies tick-zero definitions to persistent campaign creation.
    /// # Errors
    /// Refuses graph identity, field typing, order, bounds or allocation without
    /// mutating the replay session.
    pub fn current_material_state_rows(&self) -> Result<MaterialStateRows, ReplayTickError> {
        let graph = self.stable_graph_state()?;
        self.material_state
            .project_rows(
                self.completed_tick,
                &MaterialProjectionContext::new(
                    &graph,
                    &self.prepared.scenario_scope,
                    &self.prepared.types,
                    &self.prepared.enums,
                    &self.resolver,
                    &ProductionMaterialAllocationGate,
                ),
            )
            .map_err(replay_material_error)
    }

    /// Recompose the current completed-tick world-register set.
    ///
    /// # Errors
    /// Returns the first completed-tick, bound, or allocation refusal without
    /// mutating the replay session.
    pub fn world_registers(&self) -> Result<WorldRegisterSet, ReplayTickError> {
        replay_identity::encode_world_register_set(&self.register_manifest, self.completed_tick)
            .map_err(Into::into)
    }

    /// Borrow the exact replay-session namespace.
    #[must_use]
    pub const fn session_identity(&self) -> &ReplaySessionId {
        &self.session
    }

    /// Return the exact replay seed.
    #[must_use]
    pub const fn rng_seed(&self) -> ReplaySeed {
        self.seed
    }

    /// Borrow the immutable mechanics-content digest.
    #[must_use]
    pub const fn content_digest(&self) -> &ContentDigest {
        &self.content
    }

    /// Return the immutable reference-data digest.
    #[must_use]
    pub const fn reference_digest(&self) -> RefDigest {
        self.reference
    }

    /// Borrow the session-owned resolver-manifest bytes.
    #[must_use]
    pub fn resolver_manifest_bytes(&self) -> &[u8] {
        self.resolver.manifest().canonical_bytes()
    }

    /// Borrow the sealed identity resolver belonging to this exact graph session.
    #[must_use]
    pub const fn stable_resolver(&self) -> &StableElementResolver {
        &self.resolver
    }

    /// Borrow the session-owned register-manifest bytes.
    #[must_use]
    pub fn register_manifest_bytes(&self) -> &[u8] {
        self.register_manifest.canonical_bytes()
    }

    /// Borrow the session-owned prepared-environment bytes.
    #[must_use]
    pub fn prepared_environment_bytes(&self) -> &[u8] {
        self.prepared_environment.canonical_bytes()
    }
}

impl ReplayTickSession<HypergraphStore> {
    /// Restore one already-prepared session from a complete typed checkpoint.
    ///
    /// Scenario and rule preparation still constructs the sealed opening and
    /// execution environment. This method gives the opening the checkpoint's
    /// shape, then replaces checkpoint-owned graph values, material values,
    /// and the completed tick after reproducing the exact graph, register, and aggregate material section bytes.
    ///
    /// # Errors
    /// Returns the first tick, topology, material, or exact-section mismatch
    /// without changing the live session.
    pub fn restore_full_checkpoint(
        &mut self,
        completed_tick: i64,
        graph_state: &StableGraphState,
        material_rows: &MaterialStateRows,
        expected_world_registers: &[u8],
    ) -> Result<(), ReplayTickError> {
        if completed_tick <= 0 {
            return Err(ReplayTickError::TickCounterOverflow);
        }
        let mut graph = self.graph.detached_copy();
        let shaped = graph.restore_stable_shape(&self.resolver, graph_state)?;
        let resolver = shaped.as_ref().unwrap_or(&self.resolver);
        graph.restore_stable_state(resolver, graph_state)?;
        let restored_graph = stable_state::encode_stable_graph_state(&graph, resolver)?;
        if restored_graph.stored_bytes() != graph_state.stored_bytes() {
            return Err(ReplayTickError::CheckpointMismatch {
                section: "stable graph",
            });
        }
        let registers =
            replay_identity::encode_world_register_set(&self.register_manifest, completed_tick)?;
        if registers.canonical_bytes() != expected_world_registers {
            return Err(ReplayTickError::CheckpointMismatch {
                section: "world registers",
            });
        }
        let material_state = self
            .material_state
            .try_restore_from_rows(material_rows)
            .map_err(ReplayTickError::MaterialState)?;
        let projected_material = material_state
            .project_rows(
                completed_tick,
                &MaterialProjectionContext::new(
                    &restored_graph,
                    &self.prepared.scenario_scope,
                    &self.prepared.types,
                    &self.prepared.enums,
                    resolver,
                    &ProductionMaterialAllocationGate,
                ),
            )
            .map_err(ReplayTickError::MaterialState)?;
        if projected_material.canonical_bytes() != material_rows.canonical_bytes() {
            return Err(ReplayTickError::CheckpointMismatch {
                section: "semantic state",
            });
        }
        self.graph = graph;
        if let Some(resolver) = shaped {
            self.resolver = resolver;
        }
        self.material_state = material_state;
        self.left = None;
        self.completed_tick = completed_tick;
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReplayPriorIdentity {
    registers: WorldRegisterSet,
    world: StableWorld,
    stable_graph_digest: StableGraphStateHash,
}

pub(crate) struct ReplayExecutionInputs<'a, C> {
    pub(crate) session: &'a ReplaySessionId,
    pub(crate) seed: ReplaySeed,
    pub(crate) content: &'a ContentDigest,
    pub(crate) reference: RefDigest,
    pub(crate) resolver: &'a StableElementResolver,
    pub(crate) register_manifest: &'a WorldRegisterManifest,
    pub(crate) prepared_environment: &'a PreparedEnvironment,
    pub(crate) actions: &'a OrderedPracticeActionBatch,
    /// The opening's identity, where the tick before it was published here.
    pub(crate) opening: Option<&'a ReplayPriorIdentity>,
    pub(crate) organizer_actions_admitted: bool,
    pub(crate) composer: &'a C,
    pub(crate) material_state: &'a MaterialState,
    pub(crate) material_allocation: &'a dyn MaterialAllocationGate,
}

pub(crate) struct ReplayIdentityInputs<'a, G, C> {
    pub(crate) execution: &'a ReplayExecutionInputs<'a, C>,
    pub(crate) prepared: &'a PreparedRules,
    pub(crate) prior: ReplayPriorIdentity,
    pub(crate) result_graph: &'a G,
    /// The identities of the result graph, which also name what left it during the tick.
    pub(crate) result_resolver: &'a StableElementResolver,
    pub(crate) report: &'a TickReport,
    pub(crate) events: &'a [EventRecord],
    pub(crate) action_outcomes: &'a [OrganizerReceipt],
    pub(crate) resolve_tick: i64,
}

pub(crate) trait ReplayIdentityComposer {
    fn compose<G: CanonicalState>(
        &self,
        inputs: ReplayIdentityInputs<'_, G, Self>,
    ) -> Result<ReplayIdentityArtifacts, ReplayTickError>
    where
        Self: Sized;
}

pub(crate) struct ProductionReplayIdentityComposer;

impl ReplayIdentityComposer for ProductionReplayIdentityComposer {
    fn compose<G: CanonicalState>(
        &self,
        inputs: ReplayIdentityInputs<'_, G, Self>,
    ) -> Result<ReplayIdentityArtifacts, ReplayTickError> {
        compose_replay_identity_with_retention(inputs, &ProductionSuccessfulEventRetention)
    }
}

pub(crate) struct ReplayIdentityArtifacts {
    action_batch_bytes: Vec<u8>,
    action_batch_layout_version: u32,
    action_batch_digest: OrderedPracticeActionBatchDigest,
    prior_registers: WorldRegisterSet,
    prior_world: StableWorld,
    result_registers: WorldRegisterSet,
    result_world: StableWorld,
    result_stable_graph: StableGraphState,
    successful_event_batch: SuccessfulEventBatch,
    material_state_rows: MaterialStateRows,
    resolver_manifest_bytes: Vec<u8>,
    prepared_environment_bytes: Vec<u8>,
    replay_session_identity: ReplaySessionId,
    rng_seed: ReplaySeed,
    content_digest: ContentDigest,
    reference_digest: RefDigest,
    payload: TickPayload,
    outer_preimage: TickContentPreimage,
    resolver_manifest_digest: [u8; 32],
    prepared_environment_digest: PreparedEnvironmentDigest,
    prior_stable_graph_digest: StableGraphStateHash,
    result_stable_graph_digest: StableGraphStateHash,
    tick_content_hash: TickContentHash,
}

/// The county's session rule against the rules' execution order. Without a county section no
/// session rule may be present. With one there is exactly one, after the organizer's practice and,
/// when that is present, after the City PD's observation.
/// Whether a rule's form calls `verb` with a first operand that `wanted` accepts.
fn names_call(form: &SExpr, verb: &str, wanted: impl Fn(&Atom) -> bool + Copy) -> bool {
    let SExpr::List(items) = form else {
        return false;
    };
    matches!(
        items.as_slice(),
        [SExpr::Atom(Atom::Symbol(head)), SExpr::Atom(target), ..] if head == verb && wanted(target)
    ) || items.iter().any(|item| names_call(item, verb, wanted))
}

fn county_review_placement(
    order: &[babylon_bsl::rule_pipeline::RuleExecution],
    active: bool,
) -> Result<(), ReplayTickError> {
    use babylon_bsl::rule_pipeline::RuleExecution;
    let sessions = order
        .iter()
        .enumerate()
        .filter(|(_, execution)| **execution == RuleExecution::CountyReview)
        .map(|(index, _)| index)
        .collect::<Vec<_>>();
    if !active {
        return if sessions.is_empty() {
            Ok(())
        } else {
            Err(ReplayTickError::Execution {
                message: "County review needs a captured county administration".to_owned(),
            })
        };
    }
    let placed = match sessions.as_slice() {
        &[session] => {
            let practice = order
                .iter()
                .position(|execution| *execution == RuleExecution::OrganizerPractice);
            let observation = order
                .iter()
                .position(|execution| *execution == RuleExecution::CityPdObserve);
            practice.is_some_and(|index| index < session)
                && observation.is_none_or(|index| index < session)
        }
        _ => false,
    };
    if placed {
        Ok(())
    } else {
        Err(ReplayTickError::Execution {
            message: "County review must run once after organizer practice".to_owned(),
        })
    }
}

pub(crate) fn validate_replay_actions<C>(
    execution: &ReplayExecutionInputs<'_, C>,
    resolve_tick: i64,
) -> Result<u64, ReplayTickError> {
    validate_replay_action_batch(
        execution.session,
        execution.actions,
        resolve_tick,
        execution.organizer_actions_admitted,
    )
}

fn validate_replay_action_batch(
    session: &ReplaySessionId,
    actions: &OrderedPracticeActionBatch,
    resolve_tick: i64,
    organizer_actions_admitted: bool,
) -> Result<u64, ReplayTickError> {
    let resolve_tick =
        u64::try_from(resolve_tick).map_err(|_| ReplayTickError::TickCounterOverflow)?;
    if !actions.is_empty() && !organizer_actions_admitted {
        return Err(ReplayTickError::NonEmptyActionBatch {
            count: actions.items().len(),
        });
    }
    if actions.session() != session {
        return Err(ReplayTickError::ActionSessionMismatch);
    }
    if actions.resolve_tick() != resolve_tick {
        return Err(ReplayTickError::ActionTickMismatch {
            expected: resolve_tick,
            actual: actions.resolve_tick(),
        });
    }
    Ok(resolve_tick)
}

pub(crate) fn compose_replay_prior<G: CanonicalState, C>(
    graph: &G,
    execution: &ReplayExecutionInputs<'_, C>,
    completed_tick: i64,
) -> Result<ReplayPriorIdentity, ReplayTickError> {
    if let Some(opening) = execution.opening {
        debug_assert_eq!(
            identify_opening(graph, execution, completed_tick)
                .ok()
                .as_ref(),
            Some(opening),
            "a tick opens on the graph and the registers that the last one left"
        );
        return Ok(opening.clone());
    }
    identify_opening(graph, execution, completed_tick)
}

fn identify_opening<G: CanonicalState, C>(
    graph: &G,
    execution: &ReplayExecutionInputs<'_, C>,
    completed_tick: i64,
) -> Result<ReplayPriorIdentity, ReplayTickError> {
    let stable_graph = stable_state::encode_stable_graph_state(graph, execution.resolver)?;
    let stable_graph_digest = stable_graph.digest();
    let registers =
        replay_identity::encode_world_register_set(execution.register_manifest, completed_tick)?;
    let world = replay_identity::encode_stable_world(&stable_graph, &registers)?;
    drop(stable_graph);
    Ok(ReplayPriorIdentity {
        registers,
        world,
        stable_graph_digest,
    })
}

fn compose_replay_identity_with_retention<G: CanonicalState, C, R: SuccessfulEventRetention>(
    inputs: ReplayIdentityInputs<'_, G, C>,
    retention: &R,
) -> Result<ReplayIdentityArtifacts, ReplayTickError> {
    let result_graph =
        stable_state::encode_stable_graph_state(inputs.result_graph, inputs.result_resolver)?;
    let result_stable_graph_digest = result_graph.digest();
    let result_registers = replay_identity::encode_world_register_set(
        inputs.execution.register_manifest,
        inputs.resolve_tick,
    )?;
    let result_world = replay_identity::encode_stable_world(&result_graph, &result_registers)?;
    validate_committed_event_sink(inputs.report, inputs.events)?;
    let payload = replay_identity::encode_tick_payload_for_prepared(
        inputs.prepared,
        inputs.report,
        inputs.action_outcomes,
        inputs.result_resolver,
    )?;
    let successful_event_batch = SuccessfulEventBatch::try_from_committed_events(
        &inputs.report.committed_events,
        inputs.result_resolver,
        retention,
        payload.event_section_digest(),
    )?;
    let material_state_rows = inputs
        .execution
        .material_state
        .project_rows(
            inputs.resolve_tick,
            &MaterialProjectionContext::new(
                &result_graph,
                &inputs.prepared.scenario_scope,
                &inputs.prepared.types,
                &inputs.prepared.enums,
                inputs.result_resolver,
                inputs.execution.material_allocation,
            ),
        )
        .map_err(replay_material_error)?;
    let outer_preimage = compose_outer_preimage(&inputs, &result_world, &payload)?;
    let tick_content_hash = outer_preimage.digest();
    let action_batch_bytes = copy_action_bytes(inputs.execution.actions.canonical_bytes())?;
    let resolver_manifest_bytes = copy_report_bytes(
        inputs.execution.resolver.manifest().canonical_bytes(),
        "identified resolver manifest bytes",
    )?;
    let prepared_environment_bytes = copy_report_bytes(
        inputs.execution.prepared_environment.canonical_bytes(),
        "identified prepared environment bytes",
    )?;
    let replay_session_identity = ReplaySessionId::try_from(inputs.execution.session.as_bytes())
        .map_err(ReplayTickError::ReplaySessionIdentity)?;
    Ok(ReplayIdentityArtifacts {
        action_batch_bytes,
        action_batch_layout_version: ORDERED_PRACTICE_ACTION_BATCH_LAYOUT_VERSION,
        action_batch_digest: inputs.execution.actions.digest(),
        prior_registers: inputs.prior.registers,
        prior_world: inputs.prior.world,
        result_registers,
        result_world,
        result_stable_graph: result_graph,
        successful_event_batch,
        material_state_rows,
        resolver_manifest_bytes,
        prepared_environment_bytes,
        replay_session_identity,
        rng_seed: inputs.execution.seed,
        content_digest: inputs.execution.content.clone(),
        reference_digest: inputs.execution.reference,
        payload,
        outer_preimage,
        resolver_manifest_digest: inputs.execution.resolver.manifest().digest(),
        prepared_environment_digest: inputs.execution.prepared_environment.digest(),
        prior_stable_graph_digest: inputs.prior.stable_graph_digest,
        result_stable_graph_digest,
        tick_content_hash,
    })
}

fn validate_committed_event_sink(
    report: &TickReport,
    sink_events: &[EventRecord],
) -> Result<(), ReplayTickError> {
    if report.committed_events.len() != sink_events.len() {
        return Err(ReplayTickIdentityError::CommittedEventSinkMismatch {
            ordinal: report.committed_events.len().min(sink_events.len()),
        }
        .into());
    }
    let committed_with_sink = report.committed_events.iter().zip(sink_events).enumerate();
    for (ordinal, (committed, sink)) in committed_with_sink {
        if committed.event_type() != sink.0 || committed.payload() != sink.1 {
            return Err(ReplayTickIdentityError::CommittedEventSinkMismatch { ordinal }.into());
        }
    }
    Ok(())
}

fn compose_outer_preimage<G, C>(
    inputs: &ReplayIdentityInputs<'_, G, C>,
    result_world: &StableWorld,
    payload: &TickPayload,
) -> Result<TickContentPreimage, ReplayTickError> {
    let resolve_tick =
        u64::try_from(inputs.resolve_tick).map_err(|_| ReplayTickError::TickCounterOverflow)?;
    Ok(TickContentPreimage::compose(&TickContentParts {
        session: inputs.execution.session,
        resolve_tick,
        seed: inputs.execution.seed,
        content: inputs.execution.content,
        reference: inputs.execution.reference,
        prepared: inputs.execution.prepared_environment.digest(),
        prior_world: inputs.prior.world.digest(),
        actions: inputs.execution.actions.digest(),
        result_world: result_world.digest(),
        payload: payload.digest(),
    })?)
}

fn copy_action_bytes(source: &[u8]) -> Result<Vec<u8>, ReplayTickError> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(source.len())
        .map_err(|_: TryReserveError| ReplayTickError::Allocation {
            field: "identified action batch bytes",
            requested: source.len(),
        })?;
    bytes.extend_from_slice(source);
    Ok(bytes)
}

fn copy_report_bytes(source: &[u8], field: &'static str) -> Result<Vec<u8>, ReplayTickError> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(source.len())
        .map_err(|_: TryReserveError| ReplayTickError::Allocation {
            field,
            requested: source.len(),
        })?;
    bytes.extend_from_slice(source);
    Ok(bytes)
}

pub(crate) fn identified_report(
    report: TickReport,
    artifacts: ReplayIdentityArtifacts,
) -> IdentifiedTickReport {
    IdentifiedTickReport {
        report,
        action_batch_bytes: artifacts.action_batch_bytes,
        action_batch_layout_version: artifacts.action_batch_layout_version,
        action_batch_digest: artifacts.action_batch_digest,
        prior_registers: artifacts.prior_registers,
        prior_world: artifacts.prior_world,
        result_registers: artifacts.result_registers,
        result_world: artifacts.result_world,
        result_stable_graph: artifacts.result_stable_graph,
        successful_event_batch: artifacts.successful_event_batch,
        material_state_rows: artifacts.material_state_rows,
        resolver_manifest_bytes: artifacts.resolver_manifest_bytes,
        prepared_environment_bytes: artifacts.prepared_environment_bytes,
        replay_session_identity: artifacts.replay_session_identity,
        rng_seed: artifacts.rng_seed,
        content_digest: artifacts.content_digest,
        reference_digest: artifacts.reference_digest,
        payload: artifacts.payload,
        outer_preimage: artifacts.outer_preimage,
        resolver_manifest_digest: artifacts.resolver_manifest_digest,
        prepared_environment_digest: artifacts.prepared_environment_digest,
        prior_stable_graph_digest: artifacts.prior_stable_graph_digest,
        result_stable_graph_digest: artifacts.result_stable_graph_digest,
        tick_content_hash: artifacts.tick_content_hash,
    }
}

fn replay_material_error(error: MaterialStateError) -> ReplayTickError {
    match error {
        MaterialStateError::Allocation { field, requested } => {
            ReplayTickError::Allocation { field, requested }
        }
        other => ReplayTickError::MaterialState(other),
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use babylon_graph::allocator_state::AllocatorState;
    use babylon_graph::memory::MemoryGraph;
    use babylon_graph::state_hash::CanonicalState;
    use babylon_graph::substrate::GraphSubstrate;
    use babylon_kernel::content_digest::ContentDigest;
    use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
    use babylon_kernel::tick_content_hash::RefDigest;
    use babylon_kernel::H3CellId;

    use babylon_practice_contract::ActorOrganizationId;
    use babylon_practice_contract::OrderedPracticeActionBatch;
    use babylon_practice_contract::{
        CampaignId, InputAuthorityId, PracticeAuthorityKind, PracticeId, PracticeInputAuthority,
        PracticeInputAuthorityLedger, PracticeIntent, PracticeTargetIdentity, PracticeTargetTag,
        ProposalNonce, ResolvedPracticeBatch, ResolvedPracticeBatchItem, TaggedPracticeTarget,
    };

    use super::{
        PreparedReplayCommitError, ProductionSuccessfulEventRetention, ReplayCommitDisposition,
        ReplayExecutionInputs, ReplayIdentityArtifacts, ReplayIdentityComposer,
        ReplayIdentityInputs, ReplayPublicationAllocationGate, ReplayTickError, ReplayTickSession,
        SuccessfulEventRetention,
    };
    use crate::h3_runtime::{
        MichiganDynamicHexValueBits, MICHIGAN_DYNAMIC_HEX_REFERENCE_BUNDLE_DIGEST,
    };
    use crate::material_state::{
        MaterialAllocationGate, MaterialState, MaterialStateError, ProductionMaterialAllocationGate,
    };
    use crate::ExecutionIdentity;
    use crate::{EventRecord, PreparedEventBatchSink};
    use babylon_bsl::canonical_ast;
    use babylon_bsl::evaluator::Value;
    use babylon_bsl::rule_pipeline;
    use babylon_practice_contract;

    const SCENARIO: &str = include_str!("../tests/fixtures/engine_smallest_world.bscn");
    const RULE: &str = include_str!("../tests/fixtures/engine_smallest_rule.bsl");
    const EVENT_RULE: &str = r#"
(rule economics/retention-allocation
  :role mechanic
  :evidence derived
  :material-basis "retention allocation atomicity fixture"
  :fuel 16
  (bindings
    (binding wages :field social-class/wages))
  (when #t)
  (effects
    (update-node self social-class/wages (add 1))
    (emit EventType/RETENTION_ALLOCATION (subject self))))
"#;
    const MATERIAL_ATOMIC_SCENARIO: &str = r"
(scenario test/material-atomicity
  (defenum OrgKind (POLITICAL_FACTION))
  (deffield social-class/wages int extensive)
  (deffield territory/population int extensive)
  (deffield organization/kind enum OrgKind)
  (deffield organization/members int extensive)
  (node workers NodeType/SOCIAL_CLASS
    (social-class/wages 10))
  (node territory-a NodeType/TERRITORY
    (territory/population 11))
  (node org-a NodeType/ORGANIZATION
    (organization/kind OrgKind/POLITICAL_FACTION)
    (organization/members 31))
  (edge EdgeType/PRESENCE org-a territory-a 1))
";

    fn session() -> ReplayTickSession<MemoryGraph> {
        session_for_rule(RULE)
    }

    fn session_for_rule(rule: &str) -> ReplayTickSession<MemoryGraph> {
        let replay = ReplaySessionId::try_from("per60/atomic")
            .expect("the fixture value fits the target range");
        let (_, rules) = rule_pipeline::split_content(rule)
            .expect("the authored content splits into its sections");
        let forms = rules.into_iter().map(|rule| rule.form).collect::<Vec<_>>();
        ReplayTickSession::new(
            SCENARIO,
            None,
            rule,
            MemoryGraph::new(),
            replay,
            ReplaySeed::new(17),
            ContentDigest {
                defines_hash: [0x31; 32],
                rules_hash: canonical_ast::rules_hash_of(&forms)
                    .expect("the rule set has a canonical hash"),
            },
            RefDigest::from_bytes(MICHIGAN_DYNAMIC_HEX_REFERENCE_BUNDLE_DIGEST),
            dynamic_fixture_material_state(),
        )
        .expect("the constructor accepts the authored fixture arguments")
    }

    #[test]
    fn measured_aggregate_node_count_reaches_the_same_prepared_replay_session() {
        use babylon_bsl::scenario_seed::{GraphSeed, NodeSeed};
        let instances = GraphSeed::try_new(
            (0..129_865)
                .map(|index| NodeSeed {
                    local_name: format!("workplace-{index:06}"),
                    node_type: "BUSINESS".to_owned(),
                    attributes: vec![],
                })
                .collect(),
            vec![],
            vec![],
        )
        .expect("the authored fixture satisfies the constructor invariants");
        let replay = ReplayTickSession::new_with_graph_seed(
            "(scenario capture/aggregate-count (defvocabulary NodeType (BUSINESS)))",
            None,
            "",
            MemoryGraph::new(),
            ReplaySessionId::try_from("capture/aggregate-count")
                .expect("the fixture value fits the target range"),
            ReplaySeed::new(17),
            ContentDigest {
                defines_hash: [0x73; 32],
                rules_hash: canonical_ast::rules_hash_of(&[])
                    .expect("the rule set has a canonical hash"),
            },
            RefDigest::from_bytes(MICHIGAN_DYNAMIC_HEX_REFERENCE_BUNDLE_DIGEST),
            dynamic_fixture_material_state(),
            &instances,
        );
        assert!(replay.is_ok(), "{:?}", replay.as_ref().err());
        assert_eq!(
            replay
                .expect("the fixture value `replay` is present before this read")
                .stable_graph_state()
                .expect("the fixture graph has a stable state")
                .rows()
                .nodes()
                .len(),
            129_865
        );
    }

    #[test]
    fn native_seed_and_authored_instances_use_the_same_replay_machine() {
        use babylon_bsl::scenario_seed::{GraphSeed, NodeSeed, SeedAttribute, SeedValue};
        let declarations = "(scenario capture/native-replay
          (defvocabulary NodeType (SOCIAL_CLASS))
          (defvocabulary EventType (RETENTION_ALLOCATION))
          (deffield social-class/wages int extensive))";
        let instances = GraphSeed::try_new(
            ["workers-a", "workers-b"]
                .into_iter()
                .map(|name| NodeSeed {
                    local_name: name.to_owned(),
                    node_type: "SOCIAL_CLASS".to_owned(),
                    attributes: vec![SeedAttribute {
                        field: "social-class/wages".to_owned(),
                        value: SeedValue::Integer(10),
                    }],
                })
                .collect(),
            vec![],
            vec![],
        )
        .expect("the authored fixture satisfies the constructor invariants");
        let authored = declarations
            .strip_suffix(')')
            .expect("the fixture call `strip_suffix` succeeds for the authored inputs")
            .to_owned()
            + "(node workers-a NodeType/SOCIAL_CLASS (social-class/wages 10))
               (node workers-b NodeType/SOCIAL_CLASS (social-class/wages 10)))";
        let identity = ReplaySessionId::try_from("capture/native-replay")
            .expect("the fixture value fits the target range");
        let (_, rules) = rule_pipeline::split_content(EVENT_RULE)
            .expect("the authored content splits into its sections");
        let forms = rules.into_iter().map(|rule| rule.form).collect::<Vec<_>>();
        let content = ContentDigest {
            defines_hash: [0x73; 32],
            rules_hash: canonical_ast::rules_hash_of(&forms)
                .expect("the rule set has a canonical hash"),
        };
        let reference = RefDigest::from_bytes(MICHIGAN_DYNAMIC_HEX_REFERENCE_BUNDLE_DIGEST);
        let mut native = ReplayTickSession::new_with_graph_seed(
            declarations,
            None,
            EVENT_RULE,
            MemoryGraph::new(),
            identity.clone(),
            ReplaySeed::new(17),
            content.clone(),
            reference,
            dynamic_fixture_material_state(),
            &instances,
        )
        .expect("the fixture call `new_with_graph_seed` succeeds for the authored inputs");
        let mut text = ReplayTickSession::new(
            &authored,
            None,
            EVENT_RULE,
            MemoryGraph::new(),
            identity.clone(),
            ReplaySeed::new(17),
            content,
            reference,
            dynamic_fixture_material_state(),
        )
        .expect("the constructor accepts the authored fixture arguments");
        assert_eq!(
            native
                .stable_graph_state()
                .expect("the fixture graph has a stable state"),
            text.stable_graph_state()
                .expect("the fixture graph has a stable state")
        );
        for period in 1..=3 {
            let actions = OrderedPracticeActionBatch::empty(identity.clone(), period)
                .expect("the empty authored batch constructs");
            let mut native_sink = babylon_bsl::structural_verbs::CollectingSink::default();
            let mut text_sink = babylon_bsl::structural_verbs::CollectingSink::default();
            let native_report = native
                .advance(&mut native_sink, &actions)
                .expect("the fixture advances the authored period");
            let text_report = text
                .advance(&mut text_sink, &actions)
                .expect("the fixture advances the authored period");
            assert_eq!(
                native_report.tick_content_hash(),
                text_report.tick_content_hash()
            );
            assert_eq!(native_report.result_world(), text_report.result_world());
            assert_eq!(
                native_report.successful_event_batch(),
                text_report.successful_event_batch()
            );
        }
    }

    fn dynamic_fixture_material_state() -> MaterialState {
        dynamic_allocation_material_state()
    }

    fn material_state() -> MaterialState {
        dynamic_allocation_material_state()
    }

    fn dynamic_allocation_material_state() -> MaterialState {
        MaterialState::try_dynamic_runtime_fixture_for_test(vec![(
            H3CellId::try_from(0x0872_6648_00ff_ffff_u64)
                .expect("the fixture value fits the target range"),
            MichiganDynamicHexValueBits {
                c: 1.0_f64.to_bits(),
                v: 2.0_f64.to_bits(),
                s: 3.0_f64.to_bits(),
                k: 4.0_f64.to_bits(),
                biocapacity_stock: 5.0_f64.to_bits(),
                energy_stock: 6.0_f64.to_bits(),
                raw_material_stock: 7.0_f64.to_bits(),
                internet_access_pct: 0.5_f64.to_bits(),
                surveillance_coupling: 0.25_f64.to_bits(),
            },
        )])
        .expect("the fixture input satisfies the fallible conversion")
    }

    fn dynamic_allocation_session() -> ReplayTickSession<MemoryGraph> {
        let replay = ReplaySessionId::try_from("per281/dynamic-allocation")
            .expect("the fixture value fits the target range");
        let (_, rules) = rule_pipeline::split_content(EVENT_RULE)
            .expect("the authored content splits into its sections");
        let forms = rules.into_iter().map(|rule| rule.form).collect::<Vec<_>>();
        ReplayTickSession::new(
            MATERIAL_ATOMIC_SCENARIO,
            None,
            EVENT_RULE,
            MemoryGraph::new(),
            replay,
            ReplaySeed::new(19),
            ContentDigest {
                defines_hash: [0x51; 32],
                rules_hash: canonical_ast::rules_hash_of(&forms)
                    .expect("the rule set has a canonical hash"),
            },
            RefDigest::from_bytes(MICHIGAN_DYNAMIC_HEX_REFERENCE_BUNDLE_DIGEST),
            dynamic_allocation_material_state(),
        )
        .expect("the constructor accepts the authored fixture arguments")
    }

    fn material_session() -> ReplayTickSession<MemoryGraph> {
        material_session_for_scenario(MATERIAL_ATOMIC_SCENARIO)
    }

    #[test]
    fn city_pd_host_refuses_a_missing_rule_but_inactive_host_accepts_none() {
        let session = material_session();
        assert!(session.validate_city_pd_cycle(false).is_ok());
        assert!(session.validate_city_pd_cycle(true).is_err());
    }

    const PRACTICE_RULE: &str = r#"
(rule organizer/organizer-practice
  :role intent :evidence designed
  :material-basis "Execute the accepted ruling or authorized routine through committed time"
  :fuel 1000000
  (anchor :after ooda)
  (organizer-practice))
"#;
    const COUNTY_RULE: &str =
        include_str!("../../../../content/scenarios/national/county-review-cycle.bsl");

    #[test]
    fn a_county_rule_without_a_county_section_is_refused_by_name() {
        let session = session_for_rule(&format!("{PRACTICE_RULE}\n{COUNTY_RULE}"));
        let error = session
            .validate_county_review_cycle(false)
            .expect_err("a county rule needs a county section");
        assert!(
            error
                .to_string()
                .contains("County review needs a captured county administration"),
            "{error}"
        );
        let bare = session_for_rule(PRACTICE_RULE);
        assert!(bare.validate_county_review_cycle(false).is_ok());
    }

    #[test]
    fn an_active_county_needs_one_rule_after_the_organizers_practice() {
        let refusal = "County review must run once after organizer practice";
        let without = session_for_rule(PRACTICE_RULE);
        let error = without
            .validate_county_review_cycle(true)
            .expect_err("an active county needs its session rule");
        assert!(error.to_string().contains(refusal), "{error}");
        let with = session_for_rule(&format!("{PRACTICE_RULE}\n{COUNTY_RULE}"));
        assert!(with.validate_county_review_cycle(true).is_ok());
        let no_practice = session_for_rule(COUNTY_RULE);
        let error = no_practice
            .validate_county_review_cycle(true)
            .expect_err("the session rule has no practice to follow");
        assert!(error.to_string().contains(refusal), "{error}");
    }

    #[test]
    fn the_county_session_runs_after_the_practice_and_after_the_city_pd() {
        use babylon_bsl::rule_pipeline::RuleExecution::{
            CityPdObserve, CountyReview, Graph, OrganizerPractice,
        };
        assert!(super::county_review_placement(&[OrganizerPractice, CountyReview], true).is_ok());
        assert!(super::county_review_placement(
            &[Graph, OrganizerPractice, CityPdObserve, CountyReview],
            true
        )
        .is_ok());
        for order in [
            vec![CountyReview, OrganizerPractice],
            vec![OrganizerPractice, CountyReview, CityPdObserve],
            vec![OrganizerPractice, CountyReview, CountyReview],
            vec![OrganizerPractice],
            vec![CountyReview],
        ] {
            assert!(
                super::county_review_placement(&order, true).is_err(),
                "{order:?} must be refused"
            );
        }
        assert!(super::county_review_placement(&[OrganizerPractice], false).is_ok());
        assert!(super::county_review_placement(&[OrganizerPractice, CountyReview], false).is_err());
    }

    fn material_session_for_scenario(scenario: &str) -> ReplayTickSession<MemoryGraph> {
        let replay = ReplaySessionId::try_from("per281/material-allocation")
            .expect("the fixture value fits the target range");
        let (_, rules) = rule_pipeline::split_content(EVENT_RULE)
            .expect("the authored content splits into its sections");
        let forms = rules.into_iter().map(|rule| rule.form).collect::<Vec<_>>();
        ReplayTickSession::new(
            scenario,
            None,
            EVENT_RULE,
            MemoryGraph::new(),
            replay,
            ReplaySeed::new(19),
            ContentDigest {
                defines_hash: [0x51; 32],
                rules_hash: canonical_ast::rules_hash_of(&forms)
                    .expect("the rule set has a canonical hash"),
            },
            RefDigest::from_bytes(MICHIGAN_DYNAMIC_HEX_REFERENCE_BUNDLE_DIGEST),
            material_state(),
        )
        .expect("the constructor accepts the authored fixture arguments")
    }

    struct RefusingComposer;

    struct RefusingPublicationAllocation;

    impl ReplayPublicationAllocationGate for RefusingPublicationAllocation {
        fn reserve(
            &self,
            _sink: &mut babylon_bsl::structural_verbs::CollectingSink,
            additional: usize,
        ) -> Result<(), ReplayTickError> {
            Err(ReplayTickError::Allocation {
                field: "injected acknowledged replay event publication",
                requested: additional,
            })
        }
    }

    impl ReplayIdentityComposer for RefusingComposer {
        fn compose<G: CanonicalState>(
            &self,
            _inputs: ReplayIdentityInputs<'_, G, Self>,
        ) -> Result<ReplayIdentityArtifacts, ReplayTickError> {
            Err(ReplayTickError::Composer {
                message: "injected identity reservation refusal".to_owned(),
            })
        }
    }

    struct RefusingEventRetention;

    impl SuccessfulEventRetention for RefusingEventRetention {
        fn copy_string(
            &self,
            field: &'static str,
            source: &str,
        ) -> Result<String, ReplayTickError> {
            ProductionSuccessfulEventRetention.copy_string(field, source)
        }

        fn project_value(
            &self,
            value: &Value,
            resolver: &babylon_graph::stable_element::StableElementResolver,
        ) -> Result<babylon_bsl::identity_codec::StableBslValue, ReplayTickError> {
            if matches!(value, Value::NodeRef(_)) {
                return Err(ReplayTickError::Allocation {
                    field: "injected stable event value retention",
                    requested: 1,
                });
            }
            ProductionSuccessfulEventRetention.project_value(value, resolver)
        }
    }

    struct RetentionRefusingComposer;

    impl ReplayIdentityComposer for RetentionRefusingComposer {
        fn compose<G: CanonicalState>(
            &self,
            inputs: ReplayIdentityInputs<'_, G, Self>,
        ) -> Result<ReplayIdentityArtifacts, ReplayTickError> {
            super::compose_replay_identity_with_retention(inputs, &RefusingEventRetention)
        }
    }

    struct RefusingMaterialAllocationGate {
        field: &'static str,
        refuse_on_occurrence: usize,
        observed: Cell<usize>,
    }

    impl MaterialAllocationGate for RefusingMaterialAllocationGate {
        fn before_reserve(
            &self,
            field: &'static str,
            requested: usize,
        ) -> Result<(), MaterialStateError> {
            if field == self.field {
                let observed = self.observed.get() + 1;
                self.observed.set(observed);
                if observed == self.refuse_on_occurrence {
                    return Err(MaterialStateError::Allocation { field, requested });
                }
            }
            Ok(())
        }
    }

    fn refusing_material_gate(
        field: &'static str,
        refuse_on_occurrence: usize,
    ) -> RefusingMaterialAllocationGate {
        RefusingMaterialAllocationGate {
            field,
            refuse_on_occurrence,
            observed: Cell::new(0),
        }
    }

    fn nonempty_action_batch(session: ReplaySessionId) -> OrderedPracticeActionBatch {
        let authority = PracticeInputAuthority {
            schema_version: 2,
            campaign_id: CampaignId::from_bytes([0x10; 16]),
            authority_kind: PracticeAuthorityKind::PlayerSeat,
            input_authority_id: InputAuthorityId::from_bytes([0x20; 16]),
            actor_org_id: ActorOrganizationId::from_bytes(7_u64.to_be_bytes()),
            effective_from_tick: 10,
            effective_through_tick_exclusive: 20,
            decision_content_digest: [0x30; 32],
        };
        let ledger = PracticeInputAuthorityLedger {
            schema_version: 2,
            rows: vec![authority.clone()],
        };
        let intent = PracticeIntent {
            schema_version: 2,
            submit_after_tick: 10,
            resolve_tick: 11,
            input_authority_id: InputAuthorityId::from_bytes([0x20; 16]),
            actor_org_id: ActorOrganizationId::from_bytes(7_u64.to_be_bytes()),
            practice_id: PracticeId::Strike,
            target: TaggedPracticeTarget {
                tag: PracticeTargetTag::LaborProcess,
                identity: PracticeTargetIdentity::from_bytes([0x50; 32]),
            },
            proposal_nonce: ProposalNonce::from_bytes([0x60; 16]),
            quoted_content_digest: [0x30; 32],
            quoted_resource_contract_digest: [0x40; 32],
            parameters: Vec::new(),
            evidence_digests: vec![[0x70; 32]],
        };
        let source = ResolvedPracticeBatch {
            schema_version: 2,
            campaign_id: CampaignId::from_bytes([0x10; 16]),
            resolve_tick: 11,
            authority_ledger_digest: babylon_practice_contract::input_authority_ledger_digest(
                &ledger,
            )
            .expect(
                "the fixture call `input_authority_ledger_digest` succeeds for the authored inputs",
            ),
            resource_allocation_contract_digest: [0x40; 32],
            content_digest: [0x30; 32],
            items: vec![ResolvedPracticeBatchItem { authority, intent }],
        };
        OrderedPracticeActionBatch::project(session, &source, &ledger)
            .expect("the fixture projection accepts the authored state")
    }

    #[derive(Default)]
    struct RefusingSink {
        prepare_attempts: usize,
        commit_attempts: usize,
    }

    impl PreparedEventBatchSink for RefusingSink {
        fn try_prepare(&mut self, _additional: usize) -> Result<(), String> {
            self.prepare_attempts += 1;
            Err("injected replay event reservation refusal".to_owned())
        }

        fn commit_prepared(&mut self, _events: Vec<EventRecord>) {
            self.commit_attempts += 1;
        }
    }

    #[test]
    fn topology_change_refuses_without_advancing_or_reverting_the_external_change() {
        let mut session = session();
        session
            .graph
            .add_node("DYNAMIC")
            .expect("the fixture adds a node with a registered kind");
        let before = session
            .graph
            .encode_state()
            .expect("the graph encodes its canonical state")
            .as_bytes()
            .to_vec();
        let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
            .expect("the empty authored batch constructs");
        let mut sink = babylon_bsl::structural_verbs::CollectingSink::default();

        assert!(matches!(
            session.advance(&mut sink, &actions),
            Err(ReplayTickError::Stable(_))
        ));
        assert_eq!(session.completed_tick, 0);
        assert_eq!(sink.events.len(), 0);
        assert_eq!(
            session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes(),
            before
        );
    }

    #[test]
    fn composer_refusal_leaves_graph_events_and_counter_unpublished() {
        let mut session = session();
        let before = session
            .graph
            .encode_state()
            .expect("the graph encodes its canonical state")
            .as_bytes()
            .to_vec();
        let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
            .expect("the empty authored batch constructs");
        let mut sink = babylon_bsl::structural_verbs::CollectingSink::default();
        let execution = ReplayExecutionInputs {
            session: &session.session,
            seed: session.seed,
            content: &session.content,
            reference: session.reference,
            resolver: &session.resolver,
            register_manifest: &session.register_manifest,
            prepared_environment: &session.prepared_environment,
            actions: &actions,
            opening: None,
            organizer_actions_admitted: false,
            composer: &RefusingComposer,
            material_state: &session.material_state,
            material_allocation: &ProductionMaterialAllocationGate,
        };

        let error = crate::run_prepared_replay_tick(
            &session.prepared,
            &mut session.graph,
            &mut sink,
            1,
            execution,
            None,
        )
        .expect_err("the fixture run completes");
        assert!(matches!(error, ReplayTickError::Composer { .. }));
        assert_eq!(session.completed_tick, 0);
        assert_eq!(sink.events.len(), 0);
        assert_eq!(
            session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes(),
            before
        );
    }

    #[test]
    fn retention_allocation_refusal_leaves_graph_events_and_counter_unpublished() {
        let mut session = session_for_rule(EVENT_RULE);
        let before = session
            .graph
            .encode_state()
            .expect("the graph encodes its canonical state")
            .as_bytes()
            .to_vec();
        let before_cursors = session.graph.allocator_cursors();
        let before_completed_tick = session.completed_tick();
        let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
            .expect("the empty authored batch constructs");
        let mut sink = babylon_bsl::structural_verbs::CollectingSink {
            events: vec![("EventType/PRIOR".to_owned(), Vec::new())],
        };
        let before_events = sink.events.clone();

        let error = session
            .advance_with_composer(&mut sink, &actions, &RetentionRefusingComposer)
            .expect_err("the fixture call `advance_with_composer` fails for the authored inputs");
        assert!(matches!(
            error,
            ReplayTickError::Allocation {
                field: "injected stable event value retention",
                ..
            }
        ));
        assert_eq!(session.completed_tick(), before_completed_tick);
        assert_eq!(sink.events, before_events);
        assert_eq!(
            session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes(),
            before
        );
        assert_eq!(session.graph.allocator_cursors(), before_cursors);
    }

    #[test]
    fn durable_commit_never_runs_when_publication_allocation_preflight_refuses() {
        let mut session = dynamic_allocation_session();
        let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
            .expect("the empty authored batch constructs");
        let prepared = session
            .prepare_advance(&actions)
            .expect("the session prepares the authored advance");
        assert_ne!(prepared.events.len(), 0);
        let before_graph = session
            .graph
            .encode_state()
            .expect("the graph encodes its canonical state")
            .as_bytes()
            .to_vec();
        let before_material = dynamic_allocation_material_state();
        let mut sink = babylon_bsl::structural_verbs::CollectingSink {
            events: vec![("EventType/PRIOR".to_owned(), Vec::new())],
        };
        let before_events = sink.events.clone();
        let commit_called = Cell::new(false);

        let error = session
            .commit_prepared_and_publish_with_allocation(
                &mut sink,
                prepared,
                |_report| {
                    commit_called.set(true);
                    Ok::<ReplayCommitDisposition, ()>(ReplayCommitDisposition::Committed)
                },
                &RefusingPublicationAllocation,
            )
            .expect_err("the fixture call `commit_prepared_and_publish_with_allocation` fails for the authored inputs");

        assert_eq!(
            error,
            PreparedReplayCommitError::Preflight(ReplayTickError::Allocation {
                field: "injected acknowledged replay event publication",
                requested: 1,
            })
        );
        assert!(!commit_called.get());
        assert_eq!(session.completed_tick, 0);
        assert_eq!(
            session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes(),
            before_graph
        );
        assert_eq!(session.material_state, before_material);
        assert_eq!(sink.events, before_events);
    }

    #[test]
    #[allow(
        clippy::too_many_lines,
        reason = "one scenario asserts every owner stays unpublished across each refusal stage"
    )]
    fn material_detachment_allocation_refusals_leave_every_session_owner_unpublished() {
        for (actions, expected) in [
            (
                nonempty_action_batch(
                    ReplaySessionId::try_from("per281/material-allocation")
                        .expect("the fixture value fits the target range"),
                ),
                ReplayTickError::NonEmptyActionBatch { count: 1 },
            ),
            (
                OrderedPracticeActionBatch::empty(
                    ReplaySessionId::try_from("per281/material-allocation-other")
                        .expect("the fixture value fits the target range"),
                    1,
                )
                .expect("the empty authored batch constructs"),
                ReplayTickError::ActionSessionMismatch,
            ),
            (
                OrderedPracticeActionBatch::empty(
                    ReplaySessionId::try_from("per281/material-allocation")
                        .expect("the fixture value fits the target range"),
                    2,
                )
                .expect("the empty authored batch constructs"),
                ReplayTickError::ActionTickMismatch {
                    expected: 1,
                    actual: 2,
                },
            ),
        ] {
            let mut session = material_session();
            let before_graph = session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes()
                .to_vec();
            let before_cursors = session.graph.allocator_cursors();
            let before_material = material_state();
            let before_tick = session.completed_tick();
            let mut sink = babylon_bsl::structural_verbs::CollectingSink {
                events: vec![("EventType/PRIOR".to_owned(), Vec::new())],
            };
            let before_events = sink.events.clone();
            let gate = refusing_material_gate("material family rows", 1);

            assert_eq!(
                session
                    .advance_with_material_allocation(&mut sink, &actions, &gate)
                    .expect_err("the fixture call `advance_with_material_allocation` fails for the authored inputs"),
                expected
            );
            assert_eq!(gate.observed.get(), 0);
            assert_eq!(
                session
                    .graph
                    .encode_state()
                    .expect("the graph encodes its canonical state")
                    .as_bytes(),
                before_graph
            );
            assert_eq!(session.graph.allocator_cursors(), before_cursors);
            assert_eq!(session.material_state(), &before_material);
            assert_eq!(session.completed_tick(), before_tick);
            assert_eq!(sink.events, before_events);
        }

        let baseline = {
            let mut session = material_session();
            let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
                .expect("the empty authored batch constructs");
            let mut sink = babylon_bsl::structural_verbs::CollectingSink::default();
            let report = session
                .advance(&mut sink, &actions)
                .expect("the fixture advances the authored period");
            (
                report.result_stable_graph().stored_bytes().to_vec(),
                report.result_registers().canonical_bytes().to_vec(),
                report.payload().canonical_bytes().to_vec(),
                report.tick_content_hash(),
                report.material_state_rows().canonical_bytes().to_vec(),
                sink.events,
            )
        };

        for (field, occurrence) in [
            ("material territory key", 1),
            ("material territory field name", 1),
            ("material territory field value", 1),
            ("material territory row", 1),
            ("material organization presence topology", 1),
            ("material organization rows", 1),
            ("material organization identity", 1),
            ("material organization fields", 1),
            ("material organization field value", 2),
            ("material organization field name", 1),
            ("material organization territory keys", 1),
            ("material organization territory identity", 1),
            ("material organization territory key", 1),
            ("material organization territory ids", 1),
            ("material organization key", 1),
            ("material organization row", 1),
        ] {
            let mut session = material_session();
            let before_graph = session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes()
                .to_vec();
            let before_cursors = session.graph.allocator_cursors();
            let before_material = material_state();
            let before_tick = session.completed_tick();
            let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
                .expect("the empty authored batch constructs");
            let mut sink = babylon_bsl::structural_verbs::CollectingSink {
                events: vec![("EventType/PRIOR".to_owned(), Vec::new())],
            };
            let before_events = sink.events.clone();
            let gate = refusing_material_gate(field, occurrence);

            assert!(matches!(
                session.advance_with_material_allocation(&mut sink, &actions, &gate),
                Err(ReplayTickError::Allocation {
                    field: refused,
                    ..
                }) if refused == field
            ));
            assert_eq!(gate.observed.get(), occurrence);
            assert_eq!(
                session
                    .graph
                    .encode_state()
                    .expect("the graph encodes its canonical state")
                    .as_bytes(),
                before_graph
            );
            assert_eq!(session.graph.allocator_cursors(), before_cursors);
            assert_eq!(session.material_state(), &before_material);
            assert_eq!(session.completed_tick(), before_tick);
            assert_eq!(sink.events, before_events);

            let recovered = session
                .advance(&mut sink, &actions)
                .expect("the fixture advances the authored period");
            assert_eq!(
                (
                    recovered.result_stable_graph().stored_bytes(),
                    recovered.result_registers().canonical_bytes(),
                    recovered.payload().canonical_bytes(),
                    recovered.tick_content_hash(),
                    recovered.material_state_rows().canonical_bytes(),
                ),
                (
                    baseline.0.as_slice(),
                    baseline.1.as_slice(),
                    baseline.2.as_slice(),
                    baseline.3,
                    baseline.4.as_slice(),
                )
            );
            assert_eq!(sink.events.first(), before_events.first());
            assert_eq!(&sink.events[1..], baseline.5.as_slice());
        }
    }

    #[test]
    fn dynamic_runtime_detachment_and_projection_refusals_are_atomic_and_retry_identical() {
        let baseline = {
            let mut session = dynamic_allocation_session();
            let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
                .expect("the empty authored batch constructs");
            let mut sink = babylon_bsl::structural_verbs::CollectingSink::default();
            let report = session
                .advance(&mut sink, &actions)
                .expect("the fixture advances the authored period");
            (
                report
                    .material_state_rows()
                    .dynamic_hexes()
                    .canonical_bytes()
                    .to_vec(),
                sink.events,
            )
        };

        for (field, occurrence) in [
            ("material dynamic rows", 1),
            ("material dynamic rows", 2),
            ("material dynamic row", 1),
        ] {
            let mut session = dynamic_allocation_session();
            let before_graph = session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes()
                .to_vec();
            let before_cursors = session.graph.allocator_cursors();
            let before_material = dynamic_allocation_material_state();
            let before_tick = session.completed_tick();
            let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
                .expect("the empty authored batch constructs");
            let mut sink = babylon_bsl::structural_verbs::CollectingSink {
                events: vec![("EventType/PRIOR".to_owned(), Vec::new())],
            };
            let before_events = sink.events.clone();
            let gate = refusing_material_gate(field, occurrence);

            assert!(matches!(
                session.advance_with_material_allocation(&mut sink, &actions, &gate),
                Err(ReplayTickError::Allocation { field: refused, .. }) if refused == field
            ));
            assert_eq!(gate.observed.get(), occurrence);
            assert_eq!(
                session
                    .graph
                    .encode_state()
                    .expect("the graph encodes its canonical state")
                    .as_bytes(),
                before_graph
            );
            assert_eq!(session.graph.allocator_cursors(), before_cursors);
            assert_eq!(session.material_state(), &before_material);
            assert_eq!(session.completed_tick(), before_tick);
            assert_eq!(sink.events, before_events);

            let recovered = session
                .advance(&mut sink, &actions)
                .expect("the fixture advances the authored period");
            assert_eq!(
                recovered
                    .material_state_rows()
                    .dynamic_hexes()
                    .canonical_bytes(),
                baseline.0
            );
            assert_eq!(sink.events.first(), before_events.first());
            assert_eq!(&sink.events[1..], baseline.1.as_slice());
        }
    }

    #[test]
    fn derived_territory_owner_and_declaration_refusals_roll_back_every_owner() {
        for (qname, expected) in [
            (
                "social-class/wages",
                MaterialStateError::TerritoryFieldOwner,
            ),
            (
                "territory/undeclared",
                MaterialStateError::TerritoryFieldUndeclared,
            ),
        ] {
            let mut session = material_session();
            let territory = session.graph.nodes("TERRITORY")[0];
            session
                .graph
                .update_node(territory, qname, 7.0)
                .expect("the fixture node carries the authored attribute");
            let before_graph = session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes()
                .to_vec();
            let before_cursors = session.graph.allocator_cursors();
            let before_material = material_state();
            let before_tick = session.completed_tick();
            let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
                .expect("the empty authored batch constructs");
            let mut sink = babylon_bsl::structural_verbs::CollectingSink {
                events: vec![("EventType/PRIOR".to_owned(), Vec::new())],
            };
            let before_events = sink.events.clone();

            assert_eq!(
                session
                    .advance(&mut sink, &actions)
                    .expect_err("the fixture call `advance` fails for the authored inputs"),
                ReplayTickError::MaterialState(expected)
            );
            assert_eq!(
                session
                    .graph
                    .encode_state()
                    .expect("the graph encodes its canonical state")
                    .as_bytes(),
                before_graph
            );
            assert_eq!(session.graph.allocator_cursors(), before_cursors);
            assert_eq!(session.material_state(), &before_material);
            assert_eq!(session.completed_tick(), before_tick);
            assert_eq!(sink.events, before_events);
        }
    }

    #[test]
    fn derived_organization_fields_and_presence_refuse_without_publication() {
        for (qname, expected) in [
            (
                "social-class/wages",
                MaterialStateError::OrganizationFieldOwner,
            ),
            (
                "organization/undeclared",
                MaterialStateError::OrganizationFieldUndeclared,
            ),
        ] {
            let mut session = material_session();
            let organization = session.graph.nodes("ORGANIZATION")[0];
            session
                .graph
                .update_node(organization, qname, 7.0)
                .expect("the fixture node carries the authored attribute");
            assert_material_refusal_rolls_back(&mut session, expected);
        }

        for scenario in [
            MATERIAL_ATOMIC_SCENARIO.replace(
                "(edge EdgeType/PRESENCE org-a territory-a 1)",
                "(edge EdgeType/PRESENCE territory-a org-a 1)",
            ),
            MATERIAL_ATOMIC_SCENARIO.replace(
                "(edge EdgeType/PRESENCE org-a territory-a 1)",
                "(edge EdgeType/PRESENCE org-a workers 1)",
            ),
        ] {
            let mut session = material_session_for_scenario(&scenario);
            assert_material_refusal_rolls_back(
                &mut session,
                MaterialStateError::OrganizationTerritoryPresence,
            );
        }
    }

    fn assert_material_refusal_rolls_back(
        session: &mut ReplayTickSession<MemoryGraph>,
        expected: MaterialStateError,
    ) {
        let before_graph = session
            .graph
            .encode_state()
            .expect("the graph encodes its canonical state")
            .as_bytes()
            .to_vec();
        let before_cursors = session.graph.allocator_cursors();
        let before_material = material_state();
        let before_tick = session.completed_tick();
        let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
            .expect("the empty authored batch constructs");
        let mut sink = babylon_bsl::structural_verbs::CollectingSink {
            events: vec![("EventType/PRIOR".to_owned(), Vec::new())],
        };
        let before_events = sink.events.clone();

        assert_eq!(
            session
                .advance(&mut sink, &actions)
                .expect_err("the fixture call `advance` fails for the authored inputs"),
            ReplayTickError::MaterialState(expected)
        );
        assert_eq!(
            session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes(),
            before_graph
        );
        assert_eq!(session.graph.allocator_cursors(), before_cursors);
        assert_eq!(session.material_state(), &before_material);
        assert_eq!(session.completed_tick(), before_tick);
        assert_eq!(sink.events, before_events);
    }

    #[test]
    fn event_reservation_refuses_after_identity_and_before_graph_publication() {
        let mut session = session();
        let before = session
            .graph
            .encode_state()
            .expect("the graph encodes its canonical state")
            .as_bytes()
            .to_vec();
        let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
            .expect("the empty authored batch constructs");
        let composer = super::ProductionReplayIdentityComposer;
        let execution = ReplayExecutionInputs {
            session: &session.session,
            seed: session.seed,
            content: &session.content,
            reference: session.reference,
            resolver: &session.resolver,
            register_manifest: &session.register_manifest,
            prepared_environment: &session.prepared_environment,
            actions: &actions,
            opening: None,
            organizer_actions_admitted: false,
            composer: &composer,
            material_state: &session.material_state,
            material_allocation: &ProductionMaterialAllocationGate,
        };
        let mut sink = RefusingSink::default();
        let result = crate::run_prepared_tick_transaction(
            &session.prepared,
            &mut session.graph,
            &mut sink,
            &ExecutionIdentity::Replay(execution),
            1,
            |_boundary, graph: &MemoryGraph| graph.state_hash(),
            None,
        );

        assert!(result.is_err());
        assert_eq!(sink.prepare_attempts, 1);
        assert_eq!(sink.commit_attempts, 0);
        assert_eq!(session.completed_tick, 0);
        assert_eq!(
            session
                .graph
                .encode_state()
                .expect("the graph encodes its canonical state")
                .as_bytes(),
            before
        );
    }

    #[test]
    fn completed_tick_overflow_refuses_before_action_or_graph_work() {
        let mut session = session();
        session.completed_tick = i64::MAX;
        session
            .graph
            .update_node(
                babylon_graph::substrate::NodeId(0),
                "social-class/wages",
                f64::NAN,
            )
            .expect("the fixture node carries the authored attribute");
        let actions = OrderedPracticeActionBatch::empty(session.session.clone(), 1)
            .expect("the empty authored batch constructs");
        let mut sink = babylon_bsl::structural_verbs::CollectingSink::default();

        assert!(matches!(
            session.advance(&mut sink, &actions),
            Err(ReplayTickError::TickCounterOverflow)
        ));
        assert_eq!(session.completed_tick, i64::MAX);
        assert_eq!(sink.events.len(), 0);
    }
}
