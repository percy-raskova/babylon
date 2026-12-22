//! Bind the common initialization compiler to the existing authoritative replay.

use super::capture::CapturedSources;
use super::{CapturedEconomicCatalog, EconomicCatalogError, SourceArtifactKind};
use babylon_graph::stable_element::StableElementResolver;
use babylon_material_circuit::MaterialCatalog;
use babylon_material_circuit::MaterialCircuitState;
use babylon_material_circuit::PayFightWeighings;
use babylon_practice_contract::CityPdCaseSource;
use babylon_practice_contract::CityPdCaseStatus;
use babylon_practice_contract::CountyGovernmentTerms;
use babylon_practice_contract::PublicVenueHistory;
use babylon_practice_contract::{CityPdConfig, DetentionTerms, StateForces};
use babylon_tick::material_world::{
    CityPdRegister, ClassHoursRegister, CountyReviewRegister, PayFightRegister,
};

use crate::national_economy::NationalGamePolicy;

use crate::material_runtime::{
    AdmittedMaterial, MaterialFoundationSpec, MaterialRuntimeError, MaterialRuntimeFoundation,
};
use crate::{CampaignFoundation, FoundationContentBundle};

use crate::RustPersistenceRuntimeError;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};

impl CapturedEconomicCatalog {
    /// Initialize through the same graph/material replay and marker-last runtime.
    /// # Errors
    /// Refuses invalid opening state, graph bindings, explicit organizer authority,
    /// unsupported instance counts or nonreproducible foundation sources.
    pub fn create_foundation(
        self,
        session: ReplaySessionId,
        seed: ReplaySeed,
    ) -> Result<MaterialRuntimeFoundation, MaterialRuntimeError> {
        let bundle = FoundationContentBundle::from_economic_catalog(self)?;
        let catalog = bundle
            .economic_catalog()
            .ok_or(MaterialRuntimeError::FoundationMismatch)?;
        let graph = catalog
            .new_graph_session(
                session,
                seed,
                bundle.content_digest().clone(),
                bundle.reference_digest(),
            )
            .map_err(catalog_error)?;
        let spec = MaterialFoundationSpec {
            preset_id: catalog.input.preset_id.clone(),
            duration: catalog.input.duration,
            content_digest: catalog.digest,
        };
        MaterialRuntimeFoundation::capture_economic_opening(graph, bundle, spec)
    }

    pub(crate) fn initial_public_venue(
        &self,
    ) -> Result<Option<PublicVenueHistory>, EconomicCatalogError> {
        match (&self.sources, &self.input.organizer) {
            (CapturedSources::National(_), Some(_)) => Ok(Some(
                crate::national_economy::city_pd::public_venue(&self.input)?,
            )),
            (_, None) | (CapturedSources::Michigan(_), Some(_)) => Ok(None),
        }
    }

    pub(crate) fn initial_city_pd(
        &self,
        catalog: &MaterialCatalog,
        material: &MaterialCircuitState,
        resolver: &StableElementResolver,
    ) -> Result<Option<CityPdRegister>, EconomicCatalogError> {
        let Some(config) = &self.input.city_pd else {
            return Ok(None);
        };
        let organizer = self
            .input
            .organizer
            .as_ref()
            .ok_or(EconomicCatalogError::Identity)?;
        let venue = self
            .initial_public_venue()?
            .ok_or(EconomicCatalogError::Identity)?;
        let notice = venue
            .records
            .first()
            .ok_or(EconomicCatalogError::Identity)?;
        let sites = self
            .opening
            .sites
            .iter()
            .filter(|site| {
                site.processes
                    .iter()
                    .any(|process| process.process_id.as_bytes() == organizer.workplace_process_id)
            })
            .collect::<Vec<_>>();
        let [site] = sites.as_slice() else {
            return Err(EconomicCatalogError::Identity);
        };
        let subject_digest = babylon_kernel::content_digest::sha256_of(
            &site
                .subject
                .canonical_bytes()
                .map_err(|_| EconomicCatalogError::Identity)?,
        );
        let subject = u64::from_be_bytes(
            subject_digest[..8]
                .try_into()
                .map_err(|_| EconomicCatalogError::Identity)?,
        );
        if subject != organizer.workplace_id || notice.workplace_id != subject {
            return Err(EconomicCatalogError::Identity);
        }
        let mut case = babylon_practice_contract::CityPdCase {
            case_id: [0; 32],
            actor_id: config.actor_id,
            subject_id: subject,
            county: config.county,
            public_venue_id: notice.venue_id,
            source_id: notice.source_id,
            source_kind: CityPdCaseSource::CapturedPublicRecord,
            source_receipt_id: None,
            case_source_witness_id: None,
            observed_period: notice.period,
            acquired_period: 0,
            status: CityPdCaseStatus::Open,
        };
        case.case_id = babylon_practice_contract::city_pd_case_id(&case)
            .map_err(|_| EconomicCatalogError::Identity)?;
        let bindings = vec![
            (
                config.actor_id,
                crate::national_economy::city_pd::actor_key(),
            ),
            (subject, site.subject.clone()),
        ];
        let register = CityPdRegister::try_initial(
            config.clone(),
            case,
            bindings,
            catalog,
            material,
            resolver,
        )
        .map_err(|_| EconomicCatalogError::Foundation)?
        .with_state_tree();
        Ok(Some(match self.detention_terms(config)? {
            Some(terms) => register.with_detention(terms),
            None => register,
        }))
    }

    /// The detention act's terms, where the captured national policy authors them (ADR344 R1,
    /// PER-385): the authored force hours at the force's hourly wage, and support at the going
    /// wage of the county review's county, where the organization's members live. A policy that
    /// authors none opens without the act and keeps its bytes.
    pub(crate) fn detention_terms(
        &self,
        config: &CityPdConfig,
    ) -> Result<Option<DetentionTerms>, EconomicCatalogError> {
        let Some(authored) = self
            .input
            .sources
            .iter()
            .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
            .and_then(|source| NationalGamePolicy::from_captured_bytes(source.bytes()).ok())
            .and_then(|policy| policy.city_pd.and_then(|terms| terms.detention))
        else {
            return Ok(None);
        };
        let review = self
            .input
            .county_review
            .as_ref()
            .ok_or(EconomicCatalogError::Opening(
                "City PD detention terms need the county review's going wage",
            ))?;
        DetentionTerms::priced(
            config,
            authored.force_hours,
            authored.support_periods,
            review.going_wage_micros,
        )
        .map(Some)
        .map_err(|_| EconomicCatalogError::Foundation)
    }
    /// The state and federal forces the captured national policy authors (ADR347 B.1, E.2),
    /// recomputed from the defines and the opening each time the campaign is admitted and never
    /// stored. A campaign without City PD carries neither force.
    /// # Errors
    /// Refuses a force whose payroll site, wage or detention terms the opening does not hold.
    pub(crate) fn state_forces(&self) -> Result<StateForces, EconomicCatalogError> {
        if self.input.city_pd.is_none() {
            return Ok(StateForces::default());
        }
        let Some(policy) = self
            .input
            .sources
            .iter()
            .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
            .and_then(|source| NationalGamePolicy::from_captured_bytes(source.bytes()).ok())
        else {
            return Ok(StateForces::default());
        };
        crate::national_economy::forces::assemble(
            &policy,
            &self.opening,
            self.input
                .county_review
                .as_ref()
                .map(|review| review.going_wage_micros),
        )
    }

    /// The county review's section as the campaign opens: its captured configuration and the
    /// roster it was captured with.
    pub(crate) fn initial_county_review(
        &self,
    ) -> Result<Option<CountyReviewRegister>, EconomicCatalogError> {
        self.county_review_opening()
            .map(|opening| {
                CountyReviewRegister::try_new(opening.config.clone(), opening.state.clone())
                    .map_err(|_| EconomicCatalogError::Foundation)
            })
            .transpose()
    }

    /// The pay fight's section as the campaign opens (ADR323): an empty book and no orders, exactly where the
    /// captured national policy switches the weighings on; absent otherwise, so such a world keeps its bytes.
    pub(crate) fn initial_pay_fight(&self) -> Option<PayFightRegister> {
        let policy = self.game_policy()?;
        (policy.pay_fight_weighings == PayFightWeighings::On).then(PayFightRegister::opening)
    }

    /// The county's government as the campaign opens (ADR364; elections and government design,
    /// F.3 steps 4 and 13): the Commission's terms, its calendar, its filing fee, its parties and
    /// the lines its seats open on, and the incumbents who hold every seat,
    /// exactly where the captured national policy has a `[county_government]` table and the world
    /// opens with the county's section. The terms are held beside the register, never in its
    /// bytes, so a world without them keeps its bytes.
    /// # Errors
    /// Refuses a table for another county than the county review's.
    pub(crate) fn initial_county_government(
        &self,
    ) -> Result<Option<CountyGovernmentTerms>, EconomicCatalogError> {
        let (Some(opening), Some(policy)) = (self.county_review_opening(), self.game_policy())
        else {
            return Ok(None);
        };
        crate::national_economy::county_review::county_government_terms(
            &policy,
            opening.config.county,
        )
    }

    fn game_policy(&self) -> Option<NationalGamePolicy> {
        self.input
            .sources
            .iter()
            .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
            .and_then(|source| NationalGamePolicy::from_captured_bytes(source.bytes()).ok())
    }

    /// The class layer's ledger as the campaign opens (PER-412): the opening's stock valued at its recipe hours
    /// and every household's money of no recorded kind, exactly where the captured national policy seeds the
    /// class hypergraph (`[class_hypergraph]`), the one setting that also gives the graph its `CLASS`
    /// hyperedges; absent otherwise, so such a world keeps its bytes. Each close refuses a graph and a register
    /// that disagree.
    ///
    /// # Errors
    /// `Foundation` when the opening's recipes do not solve or its stock does not value.
    pub(crate) fn initial_class_hours(
        &self,
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
    ) -> Result<Option<ClassHoursRegister>, EconomicCatalogError> {
        let CapturedSources::National(sources) = &self.sources else {
            return Ok(None);
        };
        if !sources.class_hypergraph {
            return Ok(None);
        }
        ClassHoursRegister::open(catalog, state)
            .map(Some)
            .map_err(|_| EconomicCatalogError::Foundation)
    }

    /// Derive the one immutable definition set and opening its sources authorize.
    /// # Errors
    /// Refuses a spec, graph identity or organizer binding from another capture.
    pub(crate) fn admitted_material(
        &self,
        graph: &CampaignFoundation,
        spec: &MaterialFoundationSpec,
    ) -> Result<AdmittedMaterial, EconomicCatalogError> {
        let compiled = self.opening.compile()?;
        let initial_organizer = self
            .input
            .organizer
            .as_ref()
            .map(babylon_practice_contract::initial_organizer_state)
            .transpose()
            .map_err(|_| EconomicCatalogError::Foundation)?;
        if spec.preset_id != self.input.preset_id
            || spec.duration != self.input.duration
            || spec.content_digest != self.digest
            || graph.content_digest().defines_hash != self.digest
            || graph.reference_digest().as_bytes() != &self.digest
        {
            return Err(EconomicCatalogError::Foundation);
        }
        if let CapturedSources::Michigan(sources) = &self.sources {
            if sources
                .catalog
                .experiment()
                .is_some_and(|experiment| graph.rng_seed() != ReplaySeed::new(experiment.seed))
            {
                return Err(EconomicCatalogError::Foundation);
            }
        }
        Ok(AdmittedMaterial {
            catalog: compiled.catalog,
            state: compiled.state,
            staffing: compiled.staffing,
            organizer: self.input.organizer.clone().zip(initial_organizer),
        })
    }
}
fn catalog_error(error: EconomicCatalogError) -> MaterialRuntimeError {
    MaterialRuntimeError::Graph(RustPersistenceRuntimeError::EconomicCatalog(error))
}
