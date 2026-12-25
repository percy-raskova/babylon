//! Leaf implementation for the parent module; public paths stay on the parent.

use std::collections::TryReserveError;

use babylon_graph::hypergraph_store::HypergraphStore;

use babylon_graph::stable_element::StableElementResolver;

use babylon_kernel::content_digest::ContentDigest;

use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};

use babylon_kernel::tick_content_hash::RefDigest;

use babylon_tick::replay_session::ReplayTickSession;

use crate::runtime::RustPersistenceRuntimeError;

use crate::economic_catalog::CapturedEconomicCatalog;
use crate::economic_catalog::SourceArtifactKind;
use crate::semantic_codec;
use babylon_bsl::canonical_ast;
use babylon_bsl::rule_pipeline;
use babylon_bsl::scenario;
use babylon_graph::stable_state;
use babylon_kernel::content_digest;

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct AuthoredFoundationSources {
    scenario: Vec<u8>,
    prelude: Option<Vec<u8>>,
    rules: Vec<u8>,
    defines: Vec<u8>,
    reference_manifest: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum FoundationSources {
    Authored(AuthoredFoundationSources),
    Economic(Box<CapturedEconomicCatalog>),
}

#[derive(Debug, PartialEq, Eq)]
pub struct FoundationContentBundle {
    pub(crate) sources: FoundationSources,
    pub(super) content_digest: ContentDigest,
    pub(super) reference_digest: RefDigest,
    pub(super) canonical_bytes: Vec<u8>,
}

impl FoundationContentBundle {
    /// Capture bounded current content and its exact rule, defines, and reference identities.
    ///
    /// # Errors
    /// Refuses oversized content, invalid rule syntax, or content identity encoding errors.
    pub fn try_new(
        scenario_source: &str,
        prelude_source: Option<&str>,
        rule_source: &str,
        defines: &[u8],
        reference_manifest: &[u8],
    ) -> Result<Self, RustPersistenceRuntimeError> {
        let canonical_bytes = semantic_codec::encode_foundation_content(
            scenario_source,
            prelude_source,
            rule_source,
            defines,
            reference_manifest,
        )?;
        let (_, rules) = rule_pipeline::split_content(rule_source)
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let rule_forms = rules.into_iter().map(|rule| rule.form).collect::<Vec<_>>();
        let content_digest = ContentDigest {
            defines_hash: content_digest::sha256_of(defines),
            rules_hash: canonical_ast::rules_hash_of(&rule_forms)
                .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?,
        };
        let reference_digest = RefDigest::from_bytes(content_digest::sha256_of(reference_manifest));
        let scenario_source_bytes = copy_bytes(
            "foundation scenario source bytes",
            scenario_source.as_bytes(),
        )?;
        let prelude_source_bytes = prelude_source
            .map(|source| copy_bytes("foundation prelude source bytes", source.as_bytes()))
            .transpose()?;
        let rule_source_bytes = copy_bytes("foundation rule source bytes", rule_source.as_bytes())?;
        let defines_bytes = copy_bytes("foundation defines bytes", defines)?;
        let reference_bundle_manifest_bytes =
            copy_bytes("foundation reference manifest bytes", reference_manifest)?;
        Ok(Self {
            sources: FoundationSources::Authored(AuthoredFoundationSources {
                scenario: scenario_source_bytes,
                prelude: prelude_source_bytes,
                rules: rule_source_bytes,
                defines: defines_bytes,
                reference_manifest: reference_bundle_manifest_bytes,
            }),
            content_digest,
            reference_digest,
            canonical_bytes,
        })
    }
}

impl FoundationContentBundle {
    /// Borrow the exact scenario source bytes.
    /// # Panics
    /// Panics only if the private admitted-source invariant is violated.
    #[must_use]
    pub fn scenario_source_bytes(&self) -> &[u8] {
        match &self.sources {
            FoundationSources::Authored(sources) => &sources.scenario,
            FoundationSources::Economic(catalog) => catalog
                .scenario_source()
                .expect("admitted scenario source")
                .as_bytes(),
        }
    }

    /// Borrow the exact optional prelude source bytes.
    #[must_use]
    pub fn prelude_source_bytes(&self) -> Option<&[u8]> {
        match &self.sources {
            FoundationSources::Authored(sources) => sources.prelude.as_deref(),
            FoundationSources::Economic(catalog) => {
                catalog.source(SourceArtifactKind::PreludeDeclarations)
            }
        }
    }

    /// Borrow the exact rule source bytes.
    /// # Panics
    /// Panics only if the private admitted-source invariant is violated.
    #[must_use]
    pub fn rule_source_bytes(&self) -> &[u8] {
        match &self.sources {
            FoundationSources::Authored(sources) => &sources.rules,
            FoundationSources::Economic(catalog) => catalog
                .source(SourceArtifactKind::Rules)
                .expect("admitted rule source"),
        }
    }

    /// Borrow the exact defines artifact bytes.
    #[must_use]
    pub fn defines_bytes(&self) -> &[u8] {
        match &self.sources {
            FoundationSources::Authored(sources) => &sources.defines,
            FoundationSources::Economic(catalog) => catalog.canonical_bytes(),
        }
    }

    /// Borrow the exact reference-bundle manifest bytes.
    #[must_use]
    pub fn reference_bundle_manifest_bytes(&self) -> &[u8] {
        match &self.sources {
            FoundationSources::Authored(sources) => &sources.reference_manifest,
            FoundationSources::Economic(catalog) => catalog.canonical_bytes(),
        }
    }

    /// Borrow the exact mechanics identity derived from the retained artifacts.
    #[must_use]
    pub const fn content_digest(&self) -> &ContentDigest {
        &self.content_digest
    }

    /// Return the exact retained reference-manifest identity.
    #[must_use]
    pub const fn reference_digest(&self) -> RefDigest {
        self.reference_digest
    }

    /// Borrow the canonical tagged content-bundle bytes.
    #[must_use]
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }
}

/// Exact tick-zero sources from which one replay campaign can be reconstructed.
#[derive(Debug, PartialEq, Eq)]
pub struct CampaignFoundation {
    stable_graph_bytes: Vec<u8>,
    world_register_bytes: Vec<u8>,
    resolver_manifest_bytes: Vec<u8>,
    prepared_environment_bytes: Vec<u8>,
    replay_session_identity: ReplaySessionId,
    rng_seed: ReplaySeed,
    content_digest: ContentDigest,
    reference_digest: RefDigest,
    content_bundle: FoundationContentBundle,
    canonical_bytes: Vec<u8>,
}

impl CampaignFoundation {
    /// What the campaign was founded from, once nothing else of its founding is needed.
    pub(crate) fn into_content_bundle(self) -> FoundationContentBundle {
        self.content_bundle
    }

    /// Capture the exact sources of a prepared tick-zero session.
    /// # Errors
    /// Refuses a nonzero tick, mismatched content or invalid canonical sources.
    pub fn capture(
        session: &ReplayTickSession<HypergraphStore>,
        content_bundle: FoundationContentBundle,
    ) -> Result<Self, RustPersistenceRuntimeError> {
        if session.completed_tick() != 0 {
            return Err(RustPersistenceRuntimeError::FoundationAfterTickZero {
                actual: session.completed_tick(),
            });
        }
        let stable_graph = session
            .stable_graph_state()
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let world_registers = session
            .world_registers()
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let stable_graph_bytes = copy_bytes(
            "campaign foundation stable graph bytes",
            stable_graph.stored_bytes(),
        )?;
        let world_register_bytes = copy_bytes(
            "campaign foundation world register bytes",
            world_registers.canonical_bytes(),
        )?;
        let resolver_manifest_bytes = copy_bytes(
            "campaign foundation resolver manifest bytes",
            session.resolver_manifest_bytes(),
        )?;
        let prepared_environment_bytes = copy_bytes(
            "campaign foundation prepared environment bytes",
            session.prepared_environment_bytes(),
        )?;
        let replay_session_identity =
            ReplaySessionId::try_from(session.session_identity().as_bytes())
                .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let rng_seed = session.rng_seed();
        let content_digest = session.content_digest().clone();
        let reference_digest = session.reference_digest();
        if content_bundle.content_digest() != &content_digest
            || content_bundle.reference_digest() != reference_digest
        {
            return Err(RustPersistenceRuntimeError::ReplaySource);
        }
        Self::verify_bundle_scenario_reproduces_session_graph(session, &content_bundle)?;
        let replay_session_text = std::str::from_utf8(replay_session_identity.as_bytes())
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let canonical_bytes = semantic_codec::encode_foundation(
            &stable_graph_bytes,
            &world_register_bytes,
            &resolver_manifest_bytes,
            &prepared_environment_bytes,
            replay_session_text,
            i64::from_be_bytes(rng_seed.to_be_bytes()),
            &content_digest.defines_hash,
            &content_digest.rules_hash,
            reference_digest.as_bytes(),
            content_bundle.canonical_bytes(),
        )?;
        Ok(Self {
            stable_graph_bytes,
            world_register_bytes,
            resolver_manifest_bytes,
            prepared_environment_bytes,
            replay_session_identity,
            rng_seed,
            content_digest,
            reference_digest,
            content_bundle,
            canonical_bytes,
        })
    }

    /// Refuse a content bundle whose scenario does not reproduce the
    /// session's captured graph.
    ///
    /// The content digest binds defines + rules only, so a caller could
    /// otherwise pair a session built from scenario A with a bundle carrying
    /// scenario B and persist B's declared county mapping over A's live
    /// graph (a later `open` would then fail rebuilding the stored
    /// foundation). Re-loading the bundle's scenario — with its declaration
    /// prelude, exactly as session hydration does — into a disposable graph
    /// and sealing it with its own authored identities reproduces the
    /// session's stable-graph stored bytes if and only if the bundle
    /// describes the session's world.
    fn verify_bundle_scenario_reproduces_session_graph(
        session: &ReplayTickSession<HypergraphStore>,
        content_bundle: &FoundationContentBundle,
    ) -> Result<(), RustPersistenceRuntimeError> {
        let scenario = std::str::from_utf8(content_bundle.scenario_source_bytes())
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let prelude = content_bundle
            .prelude_source_bytes()
            .map(std::str::from_utf8)
            .transpose()
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let mut graph = HypergraphStore::new();
        let loaded = match content_bundle.economic_catalog() {
            Some(catalog) => catalog
                .load_graph(&mut graph)
                .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?,
            None => match prelude {
                Some(prelude) => {
                    scenario::load_scenario_with_prelude(prelude, scenario, &mut graph)
                }
                None => scenario::load_scenario(scenario, &mut graph),
            }
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?,
        };
        let resolver = StableElementResolver::seal(
            &graph,
            &loaded.id,
            &loaded.node_content_ids,
            &loaded.hyperedge_content_ids,
        )
        .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let reloaded = stable_state::encode_stable_graph_state(&graph, &resolver)
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let captured = session
            .stable_graph_state()
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        if reloaded.stored_bytes() != captured.stored_bytes()
            || resolver.manifest().canonical_bytes() != session.resolver_manifest_bytes()
        {
            return Err(RustPersistenceRuntimeError::FoundationScenarioMismatch);
        }
        Ok(())
    }

    /// Compare every reconstructed replay source without decoding or regenerating
    /// a second copy of the already admitted economic catalog.
    pub(crate) fn verify_reconstructed_session(
        &self,
        session: &ReplayTickSession<HypergraphStore>,
    ) -> Result<(), RustPersistenceRuntimeError> {
        let graph = session
            .stable_graph_state()
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let world = session
            .world_registers()
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        if session.completed_tick() != 0
            || graph.stored_bytes() != self.stable_graph_bytes
            || world.canonical_bytes() != self.world_register_bytes
            || session.resolver_manifest_bytes() != self.resolver_manifest_bytes
            || session.prepared_environment_bytes() != self.prepared_environment_bytes
            || session.session_identity() != &self.replay_session_identity
            || session.rng_seed() != self.rng_seed
            || session.content_digest() != &self.content_digest
            || session.reference_digest() != self.reference_digest
        {
            return Err(RustPersistenceRuntimeError::CampaignConflict);
        }
        Ok(())
    }

    #[allow(
        clippy::too_many_arguments,
        reason = "the durable foundation has nine exact replay sources and one tagged content blob"
    )]
    pub(crate) fn from_persisted(
        stable_graph_bytes: Vec<u8>,
        world_register_bytes: Vec<u8>,
        resolver_manifest_bytes: Vec<u8>,
        prepared_environment_bytes: Vec<u8>,
        replay_session_identity: &str,
        rng_seed: i64,
        defines_hash: [u8; 32],
        rules_hash: [u8; 32],
        reference_digest: [u8; 32],
        content_bundle_bytes: &[u8],
        expected_foundation_sha256: [u8; 32],
    ) -> Result<Self, RustPersistenceRuntimeError> {
        let content_bundle = FoundationContentBundle::decode(content_bundle_bytes)?;
        let content_digest = ContentDigest {
            defines_hash,
            rules_hash,
        };
        let reference_digest = RefDigest::from_bytes(reference_digest);
        if content_bundle.content_digest() != &content_digest
            || content_bundle.reference_digest() != reference_digest
        {
            return Err(RustPersistenceRuntimeError::ReplaySource);
        }
        let replay_session_identity = ReplaySessionId::try_from(replay_session_identity)
            .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?;
        let canonical_bytes = semantic_codec::encode_foundation(
            &stable_graph_bytes,
            &world_register_bytes,
            &resolver_manifest_bytes,
            &prepared_environment_bytes,
            std::str::from_utf8(replay_session_identity.as_bytes())
                .map_err(|_| RustPersistenceRuntimeError::ReplaySource)?,
            rng_seed,
            &content_digest.defines_hash,
            &content_digest.rules_hash,
            reference_digest.as_bytes(),
            content_bundle.canonical_bytes(),
        )?;
        if content_digest::sha256_of(&canonical_bytes) != expected_foundation_sha256 {
            return Err(RustPersistenceRuntimeError::ReplaySource);
        }
        Ok(Self {
            stable_graph_bytes,
            world_register_bytes,
            resolver_manifest_bytes,
            prepared_environment_bytes,
            replay_session_identity,
            rng_seed: ReplaySeed::new(rng_seed),
            content_digest,
            reference_digest,
            content_bundle,
            canonical_bytes,
        })
    }

    /// Borrow the exact stored stable graph bytes, which `StableGraphState::decode` reads.
    #[must_use]
    pub fn stable_graph_bytes(&self) -> &[u8] {
        &self.stable_graph_bytes
    }

    /// Borrow the exact tick-zero world-register bytes.
    #[must_use]
    pub fn world_register_bytes(&self) -> &[u8] {
        &self.world_register_bytes
    }

    /// Borrow the exact resolver-manifest bytes.
    #[must_use]
    pub fn resolver_manifest_bytes(&self) -> &[u8] {
        &self.resolver_manifest_bytes
    }

    /// Borrow the exact prepared-environment bytes.
    #[must_use]
    pub fn prepared_environment_bytes(&self) -> &[u8] {
        &self.prepared_environment_bytes
    }

    /// Borrow the exact replay-session namespace.
    #[must_use]
    pub const fn replay_session_identity(&self) -> &ReplaySessionId {
        &self.replay_session_identity
    }

    /// Return the exact replay seed.
    #[must_use]
    pub const fn rng_seed(&self) -> ReplaySeed {
        self.rng_seed
    }

    /// Borrow the exact mechanics-content identity.
    #[must_use]
    pub const fn content_digest(&self) -> &ContentDigest {
        &self.content_digest
    }

    /// Return the exact reference-data identity.
    #[must_use]
    pub const fn reference_digest(&self) -> RefDigest {
        self.reference_digest
    }

    /// Borrow the exact content bundle.
    #[must_use]
    pub const fn content_bundle(&self) -> &FoundationContentBundle {
        &self.content_bundle
    }

    /// Borrow the canonical complete foundation bytes.
    #[must_use]
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }
}

pub(crate) fn copy_bytes(
    field: &'static str,
    source: &[u8],
) -> Result<Vec<u8>, RustPersistenceRuntimeError> {
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(source.len())
        .map_err(
            |_: TryReserveError| RustPersistenceRuntimeError::Allocation {
                field,
                requested: source.len(),
            },
        )?;
    bytes.extend_from_slice(source);
    Ok(bytes)
}
