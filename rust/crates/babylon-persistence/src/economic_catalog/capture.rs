//! Source-only durable capture and deterministic importer selection.
use super::preset::NationalGraph;
use crate::national_economy::grain::NationalGenerationWitness;

use super::mods::ModRules;
use super::national::NationalSources;
use super::{
    codec, CatalogGeography, EconomicCatalogError, EconomicCatalogInput, EconomicOpening,
    EconomicProjectionView, SourceArtifact, SourceArtifactKind,
};
use crate::national_economy::county_review::{CountyReviewCapture, CountyReviewOpening};
use babylon_practice_contract::CityPdConfig;
use babylon_practice_contract::CountyReviewConfig;
use babylon_practice_contract::OrganizerConfig;
use babylon_practice_contract::OrganizerReviewConfig;

use babylon_kernel::clock::CampaignDuration;

use super::control::MichiganSources;
use crate::identity::CampaignId;
use crate::michigan_material::MichiganMaterialCatalog;
use crate::national_economy::companies::{CompanyCapture, CompanyFinances};
use crate::national_economy::NationalGamePolicy;
use crate::national_economy::{NationalAidCapture, NationalSupportClaimant};
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::national_household_refinement::NationalDetailPartition;
use crate::spatial_reference_products::SpatialReferenceProducts;
use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::TradeSet;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_tick::h3_runtime::MichiganDynamicHexFoundation;
use std::collections::BTreeSet;
use std::fmt::Formatter;

type Result<T> = std::result::Result<T, EconomicCatalogError>;

/// Explicit campaign choice; the control preserves the organizer's public route.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NationalOpponent {
    CityPd,
    None,
}

pub(super) enum CapturedSources {
    National(Box<NationalSources>),
    Michigan(Box<MichiganSources>),
}
/// One durable source table and current compiler pin. The opening is regenerated
/// in memory; no derived per-site or global state is encoded inside the catalog.
pub struct CapturedEconomicCatalog {
    compiler: &'static str,
    pub(super) input: EconomicCatalogInput,
    pub(super) sources: CapturedSources,
    pub(super) opening: EconomicOpening,
    pub(super) bytes: Vec<u8>,
    pub(super) digest: [u8; 32],
    pub(super) local_detail: Option<MichiganDynamicHexFoundation>,
    spatial_detail: Option<SpatialReferenceProducts>,
    /// The county review's configuration with the roster it opens with, regenerated from the
    /// opening on every capture; only the configuration is encoded.
    county_review: Option<CountyReviewOpening>,
}
impl std::fmt::Debug for CapturedEconomicCatalog {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CapturedEconomicCatalog")
            .field("scenario", &self.input.scenario_id)
            .field("preset", &self.input.preset_id)
            .field("compiler", &self.compiler_version())
            .field("digest", &self.digest)
            .finish_non_exhaustive()
    }
}
impl PartialEq for CapturedEconomicCatalog {
    fn eq(&self, other: &Self) -> bool {
        self.bytes == other.bytes
    }
}
impl Eq for CapturedEconomicCatalog {}
impl CapturedEconomicCatalog {
    /// Admit all sources, regenerate once, and optionally compare supplied inputs
    /// against the complete deterministic result before accepting authority.
    /// # Errors
    /// Refuses incomplete/malformed evidence, incompatible compiler scope or a
    /// supplied opening differing from the source-derived initialization.
    pub fn capture(
        mut input: EconomicCatalogInput,
        expected: Option<&EconomicOpening>,
    ) -> Result<Self> {
        input.sources.sort_by_key(SourceArtifact::kind);
        for pair in input.sources.windows(2) {
            if pair[0].kind() == pair[1].kind() {
                return Err(EconomicCatalogError::DuplicateSource(pair[0].kind()));
            }
        }
        validate_text_sources(&input)?;
        let compiler = compiler_for(&input)?;
        let graph = NationalGraph::from_compiler(compiler);
        if graph == NationalGraph::Companies {
            super::preset::capture_company_graph(&mut input);
        }
        // Check framing and byte bounds before source expansion or generation.
        // Check and release request framing before expansion; finalize after admission.
        drop(codec::encode(&input, compiler)?);
        let local_detail = local_detail(&input)?;
        let spatial_detail = spatial_detail(&input, local_detail.as_ref())?;
        let (mut sources, mut opening) = match input.geography {
            CatalogGeography::NationalCounties
            | CatalogGeography::NationalCountiesWithMichiganDetail => {
                let (sources, opening) = NationalSources::admit(&input, graph)?;
                (CapturedSources::National(Box::new(sources)), opening)
            }
            CatalogGeography::MichiganControl => {
                let (sources, opening) = MichiganSources::admit(&mut input)?;
                (CapturedSources::Michigan(Box::new(sources)), opening)
            }
        };
        if let (CapturedSources::National(national), Some(config)) = (&sources, &input.organizer) {
            check_organizer(config, &input, national, &opening, (graph, compiler))?;
        }
        if let Some(config) = &input.city_pd {
            let CapturedSources::National(national) = &mut sources else {
                return Err(EconomicCatalogError::Identity);
            };
            if input.organizer.is_none()
                || *config
                    != crate::national_economy::city_pd::assemble(
                        config.campaign_id,
                        &input,
                        &opening,
                        &national.aid,
                    )?
            {
                return Err(EconomicCatalogError::Identity);
            }
            national.add_city_pd(&mut opening, config)?;
        }
        let county_review = match &input.county_review {
            None => None,
            Some(config) => {
                let CapturedSources::National(national) = &sources else {
                    return Err(EconomicCatalogError::Identity);
                };
                let assembled =
                    assemble_county_review(config.campaign_id, &input, &opening, national)?;
                if assembled.config != *config {
                    return Err(EconomicCatalogError::Identity);
                }
                Some(assembled)
            }
        };
        if expected.is_some_and(|expected| *expected != opening) {
            return Err(EconomicCatalogError::Opening("supplied opening mismatch"));
        }
        let bytes = codec::encode(&input, compiler)?;
        let digest = content_digest::sha256_of(&bytes);
        Ok(Self {
            compiler,
            input,
            sources,
            opening,
            bytes,
            digest,
            local_detail,
            spatial_detail,
            county_review,
        })
    }
    /// Capture a playable national campaign with authenticated immutable organizer content.
    /// # Errors
    /// Refuses nonnational input, contradictory captured actors, unavailable actual workplace,
    /// invalid source-derived config or malformed current framing.
    pub fn capture_national_campaign(
        input: EconomicCatalogInput,
        campaign: CampaignId,
    ) -> Result<Self> {
        Self::capture_national_campaign_with_opponent(input, campaign, NationalOpponent::CityPd)
    }

    /// Capture the same public organizer route with an explicit opponent choice.
    /// # Errors
    /// Refuses a nonnational source or inconsistent authored terms.
    pub fn capture_national_campaign_with_opponent(
        input: EconomicCatalogInput,
        campaign: CampaignId,
        opponent: NationalOpponent,
    ) -> Result<Self> {
        Self::capture_national(input, campaign, opponent, &ModRules::none())
    }

    /// Capture a playable national campaign whose rule pack adds a modder's rules after the
    /// shipped ones, and whose defines add a modder's figures after the game's (ADR460). The captured
    /// catalog holds the composed bytes, so reopening and replay run these whatever the mods folder
    /// holds later.
    /// # Errors
    /// As [`Self::capture_national_campaign`], and [`EconomicCatalogError::RulePack`] when an added
    /// rule invokes a native operation or the BSL checker or governance tables refuse it.
    pub fn capture_national_campaign_with_mods(
        input: EconomicCatalogInput,
        campaign: CampaignId,
        mods: &ModRules,
    ) -> Result<Self> {
        Self::capture_national(input, campaign, NationalOpponent::CityPd, mods)
    }

    fn capture_national(
        mut input: EconomicCatalogInput,
        campaign: CampaignId,
        opponent: NationalOpponent,
        mods: &ModRules,
    ) -> Result<Self> {
        if input.organizer.is_some() || input.city_pd.is_some() || input.county_review.is_some() {
            return Err(EconomicCatalogError::Identity);
        }
        add_mod_figures(&mut input, mods)?;
        let mut catalog = Self::capture(input, None)?;
        let CapturedSources::National(national) = &mut catalog.sources else {
            return Err(EconomicCatalogError::Identity);
        };
        let graph = NationalGraph::from_compiler(catalog.compiler);
        let index = catalog
            .input
            .sources
            .iter()
            .position(|row| row.kind() == SourceArtifactKind::Rules)
            .ok_or(EconomicCatalogError::Source(SourceArtifactKind::Rules))?;
        catalog.input.sources[index] = SourceArtifact::capture(
            SourceArtifactKind::Rules,
            super::preset::national_organizer_rules(graph, national.roster()),
        );
        let source_basis =
            content_digest::sha256_of(&codec::encode(&catalog.input, catalog.compiler)?);
        let config = crate::national_economy::organizer::assemble(
            *campaign.canonical_bytes(),
            crate::national_economy::organizer::NationalOrganizerSourceBasis(source_basis),
            &catalog.opening,
            &national.aid,
            national.support_claimant.as_ref(),
            &catalog.input,
        )?;
        catalog.input.organizer = Some(config);
        if opponent == NationalOpponent::CityPd {
            let city_pd = crate::national_economy::city_pd::assemble(
                *campaign.canonical_bytes(),
                &catalog.input,
                &catalog.opening,
                &national.aid,
            )?;
            national.add_city_pd(&mut catalog.opening, &city_pd)?;
            catalog.input.city_pd = Some(city_pd);
            let county = assemble_county_review(
                *campaign.canonical_bytes(),
                &catalog.input,
                &catalog.opening,
                national,
            )?;
            let election =
                crate::national_economy::organizer::election_terms(&catalog.input, &county.config)?;
            if let Some(organizer) = &mut catalog.input.organizer {
                organizer.review = Some(organizer_review(&county.config)?);
                organizer.election = election;
            }
            catalog.input.county_review = Some(county.config.clone());
            catalog.county_review = Some(county);
            catalog.input.sources[index] = SourceArtifact::capture(
                SourceArtifactKind::Rules,
                super::preset::national_county_review_rules(graph, national.roster()),
            );
        }
        if !mods.files().is_empty() {
            let pack = mods.compose(catalog.input.sources[index].bytes());
            catalog.input.sources[index] = SourceArtifact::capture(SourceArtifactKind::Rules, pack);
            super::national::admit_rule_pack(&catalog.input, graph, national.roster()).map_err(
                |error| match error {
                    EconomicCatalogError::RulePack(mut refusal) => {
                        refusal.mod_file = refusal
                            .rule_id
                            .as_deref()
                            .and_then(|rule_id| mods.file_of(rule_id))
                            .map(str::to_owned);
                        EconomicCatalogError::RulePack(refusal)
                    }
                    other => other,
                },
            )?;
        }
        catalog.bytes = codec::encode(&catalog.input, catalog.compiler)?;
        catalog.digest = content_digest::sha256_of(&catalog.bytes);
        Ok(catalog)
    }
    /// Keep what the views of a campaign's periods ask of its founding. The raw sources, their encoding and what only a
    /// new game is founded from are given back, so the catalog can't be stored, compared or founded from any more.
    pub(crate) fn keep_for_readers(&mut self) {
        self.bytes = Vec::new();
        self.input.sources = Vec::new();
        self.opening.keep_for_readers();
    }
    /// Captured national gift bindings, regenerated only from admitted source bytes.
    #[must_use]
    pub fn national_aid_capture(&self) -> Option<&NationalAidCapture> {
        match &self.sources {
            CapturedSources::National(sources) => Some(&sources.aid),
            CapturedSources::Michigan(_) => None,
        }
    }
    /// Independently accounted Wayne support claimant, regenerated from admitted source bytes.
    #[must_use]
    pub fn national_support_claimant(&self) -> Option<&NationalSupportClaimant> {
        match &self.sources {
            CapturedSources::National(sources) => sources.support_claimant.as_ref(),
            CapturedSources::Michigan(_) => None,
        }
    }
    /// Captured opening budget for an exact household principal, where authored.
    #[must_use]
    pub fn national_household_budget(
        &self,
        principal: FinalDemandPrincipalId,
    ) -> Option<HouseholdBudgetKey> {
        match &self.sources {
            CapturedSources::National(sources) => sources.household_keys.get(&principal).copied(),
            CapturedSources::Michigan(_) => None,
        }
    }
    /// The observed wage a domestic site pays, micros an hour, under policy schema 8; the wage of a site with
    /// no employee is in no row of the opening, so the census reads it here.
    #[must_use]
    pub fn national_workplace_wage(&self, site: SiteId) -> Option<Currency> {
        match &self.sources {
            CapturedSources::National(sources) => sources.workplace_wages.get(&site).copied(),
            CapturedSources::Michigan(_) => None,
        }
    }
    /// Captured national agency terms, when this campaign includes the opponent.
    #[must_use]
    pub fn city_pd_config(&self) -> Option<&CityPdConfig> {
        self.input.city_pd.as_ref()
    }
    /// Captured county review terms, when this campaign includes the opponent's county.
    #[must_use]
    pub fn county_review_config(&self) -> Option<&CountyReviewConfig> {
        self.input.county_review.as_ref()
    }
    /// The county review's configuration and the roster it opens with.
    pub(crate) fn county_review_opening(&self) -> Option<&CountyReviewOpening> {
        self.county_review.as_ref()
    }
    /// Captured organizer terms shared by the national control and opponent.
    #[must_use]
    pub fn organizer_config(&self) -> Option<&OrganizerConfig> {
        self.input.organizer.as_ref()
    }
    /// Authored national detail partition held by the same admitted source owner.
    /// The foundation content bundle stores this catalog, so the partition survives
    /// foundation capture without regenerating the opening.
    #[must_use]
    pub fn national_detail(&self) -> Option<&NationalDetailPartition> {
        match &self.sources {
            CapturedSources::National(sources) => Some(&sources.detail),
            CapturedSources::Michigan(_) => None,
        }
    }
    /// The source-authenticated generation witness is regenerated once on admission.
    #[must_use]
    pub fn national_generation(&self) -> Option<&NationalGenerationWitness> {
        match &self.sources {
            CapturedSources::National(sources) => Some(&sources.representation),
            CapturedSources::Michigan(_) => None,
        }
    }
    /// Reopening uses only these captured bytes and the supported compiler version.
    /// # Errors
    /// Refuses changed digest, unsupported versions or noncanonical source framing.
    pub fn decode(bytes: &[u8], expected_digest: [u8; 32]) -> Result<Self> {
        if bytes.len() > codec::MAX_CATALOG_BYTES {
            return Err(EconomicCatalogError::Bound);
        }
        if content_digest::sha256_of(bytes) != expected_digest {
            return Err(EconomicCatalogError::Digest);
        }
        let (input, compiler) = codec::decode(bytes)?;
        if compiler_for(&input)? != compiler {
            return Err(EconomicCatalogError::CompilerVersion);
        }
        let catalog = Self::capture(input, None)?;
        if catalog.bytes != bytes {
            return Err(EconomicCatalogError::WireNoncanonical);
        }
        Ok(catalog)
    }
    #[must_use]
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.bytes
    }
    #[must_use]
    pub const fn digest(&self) -> [u8; 32] {
        self.digest
    }
    #[must_use]
    pub const fn compiler_version(&self) -> &'static str {
        self.compiler
    }
    /// Whole-site company membership fixed by a company-enabled national foundation.
    #[must_use]
    pub fn national_companies(&self) -> Option<&CompanyCapture> {
        match &self.sources {
            CapturedSources::National(sources) => sources.companies.as_ref(),
            CapturedSources::Michigan(_) => None,
        }
    }
    /// Immutable treasury transfers and ultimate claims rebuilt from authenticated opening sources.
    #[must_use]
    pub fn national_company_finances(&self) -> Option<&CompanyFinances> {
        match &self.sources {
            CapturedSources::National(sources) => sources.finances.as_ref(),
            CapturedSources::Michigan(_) => None,
        }
    }
    #[must_use]
    pub const fn opening(&self) -> &EconomicOpening {
        &self.opening
    }
    #[must_use]
    pub fn view(&self) -> EconomicProjectionView<'_> {
        EconomicProjectionView {
            scenario_id: &self.input.scenario_id,
            preset_id: &self.input.preset_id,
            duration: self.input.duration,
            continued: false,
            source_digest: self.digest,
            opening: &self.opening,
            sources: match &self.sources {
                CapturedSources::National(s) => s.view(),
                CapturedSources::Michigan(s) => s.view(),
            },
        }
    }
    pub(crate) fn spatial_detail(&self) -> Option<&SpatialReferenceProducts> {
        self.spatial_detail.as_ref()
    }
    pub(crate) fn has_organizer(&self) -> bool {
        self.input.organizer.is_some()
    }
    #[must_use]
    pub fn source(&self, kind: SourceArtifactKind) -> Option<&[u8]> {
        self.input
            .sources
            .binary_search_by_key(&kind, SourceArtifact::kind)
            .ok()
            .map(|i| self.input.sources[i].bytes())
    }
}
/// The captured organizer must be exactly the one the sources and the county review derive.
fn check_organizer(
    config: &OrganizerConfig,
    input: &EconomicCatalogInput,
    national: &NationalSources,
    opening: &EconomicOpening,
    (graph, compiler): (NationalGraph, &str),
) -> Result<()> {
    let mut source_only = input.clone();
    source_only.organizer = None;
    source_only.city_pd = None;
    source_only.county_review = None;
    let rules = source_only
        .sources
        .iter_mut()
        .find(|row| row.kind() == SourceArtifactKind::Rules)
        .ok_or(EconomicCatalogError::Source(SourceArtifactKind::Rules))?;
    *rules = SourceArtifact::capture(
        SourceArtifactKind::Rules,
        super::preset::national_organizer_rules(graph, national.roster()),
    );
    let source_basis = content_digest::sha256_of(&codec::encode(&source_only, compiler)?);
    let expected_config = crate::national_economy::organizer::assemble(
        config.campaign_id,
        crate::national_economy::organizer::NationalOrganizerSourceBasis(source_basis),
        opening,
        &national.aid,
        national.support_claimant.as_ref(),
        input,
    )?;
    // The strike terms stay as the policy derives them: a campaign that weighs the pay fight holds
    // them, and its stored bytes must reopen. The county review and the election terms are the
    // county's, derived where the campaign has its review.
    let expected_config = OrganizerConfig {
        review: input
            .county_review
            .as_ref()
            .map(organizer_review)
            .transpose()?,
        election: input
            .county_review
            .as_ref()
            .map(|county| crate::national_economy::organizer::election_terms(input, county))
            .transpose()?
            .flatten(),
        ..expected_config
    };
    if *config == expected_config {
        Ok(())
    } else {
        Err(EconomicCatalogError::Identity)
    }
}

/// What the organizer's configuration holds of the county review: the county, the first session
/// and the identity of the county's configuration.
fn organizer_review(config: &CountyReviewConfig) -> Result<OrganizerReviewConfig> {
    Ok(OrganizerReviewConfig {
        county_geoid: std::str::from_utf8(&config.county)
            .map_err(|_| EconomicCatalogError::Identity)?
            .to_owned(),
        first_session_period: config.first_session_period,
        county_config_digest: babylon_practice_contract::county_review_config_digest(config)
            .map_err(|_| EconomicCatalogError::Identity)?,
    })
}

/// Assembles the county review from the captured policy, the hearing and the opening the
/// campaign's national sources produced.
fn assemble_county_review(
    campaign: [u8; 16],
    input: &EconomicCatalogInput,
    opening: &EconomicOpening,
    national: &NationalSources,
) -> Result<CountyReviewOpening> {
    let policy = NationalGamePolicy::from_captured_bytes(source(
        input,
        SourceArtifactKind::NationalGamePolicy,
    )?)
    .map_err(|_| EconomicCatalogError::Source(SourceArtifactKind::NationalGamePolicy))?;
    let hearing = input
        .organizer
        .as_ref()
        .and_then(|organizer| organizer.hearing.as_ref())
        .ok_or(EconomicCatalogError::Identity)?;
    let claimant = national
        .support_claimant
        .as_ref()
        .ok_or(EconomicCatalogError::Identity)?;
    let county = crate::national_economy::county_review::assemble(
        campaign,
        &CountyReviewCapture {
            opening,
            policy: &policy,
            aid: &national.aid,
            claimant,
            household_keys: &national.household_keys,
            hearing,
            pay: national.pay(),
        },
    )?;
    let city_pd = input
        .city_pd
        .as_ref()
        .ok_or(EconomicCatalogError::Identity)?;
    crate::national_economy::county_review::check_payroll_site(&county.config, city_pd)?;
    Ok(county)
}

fn compiler_for(input: &EconomicCatalogInput) -> Result<&'static str> {
    input
        .duration
        .validate()
        .map_err(|_| EconomicCatalogError::Identity)?;
    match input.geography {
        CatalogGeography::NationalCounties
        | CatalogGeography::NationalCountiesWithMichiganDetail
            if input.scenario_id == crate::national_economy::NATIONAL_SCENARIO_ID
                && national_duration(input.duration) =>
        {
            let kind = SourceArtifactKind::NationalGamePolicy;
            let policy = NationalGamePolicy::from_captured_bytes(source(input, kind)?)
                .map_err(|_| EconomicCatalogError::Source(kind))?;
            match (input.preset_id.as_str(), policy.companies) {
                ("national-world", None) => Ok("national-world-v7"),
                ("national-world", Some(terms))
                    if terms.experiment.is_none() && policy.trades == TradeSet::Twelve =>
                {
                    Ok("national-world-v13")
                }
                ("national-world", Some(terms)) if terms.experiment.is_none() => {
                    Ok(if policy.city_pd.is_some() {
                        "national-world-v12"
                    } else if policy.household_support_claimant.is_some() {
                        "national-world-v11"
                    } else if policy.household_lifecycle.is_some() {
                        "national-world-v10"
                    } else {
                        "national-world-v9"
                    })
                }
                ("national-company-scale-experiment", Some(terms))
                    if terms.experiment.is_some() && policy.trades == TradeSet::Twelve =>
                {
                    Err(EconomicCatalogError::ExperimentOnTwelveTrades)
                }
                ("national-company-scale-experiment", Some(terms))
                    if terms.experiment.is_some()
                        && input.geography == CatalogGeography::NationalCounties
                        && input.organizer.is_none()
                        && input.city_pd.is_none()
                        && input.county_review.is_none() =>
                {
                    Ok(if policy.household_support_claimant.is_some() {
                        "national-company-scale-v4"
                    } else if policy.household_lifecycle.is_some() {
                        "national-company-scale-v3"
                    } else {
                        "national-company-scale-v2"
                    })
                }
                _ => Err(EconomicCatalogError::Identity),
            }
        }
        CatalogGeography::MichiganControl
            if input.scenario_id == crate::michigan_cohorts::MICHIGAN_COHORT_SCENARIO =>
        {
            Ok("michigan-control-v2")
        }
        _ => Err(EconomicCatalogError::Identity),
    }
}
/// A national world runs on, or ends after the game's final period (ADR341 D3). No other horizon
/// admits.
fn national_duration(duration: CampaignDuration) -> bool {
    matches!(
        duration,
        CampaignDuration::Continuous
            | CampaignDuration::Finite {
                final_period: super::preset::NATIONAL_GAME_FINAL_PERIOD
            }
    )
}
pub(super) fn source(input: &EconomicCatalogInput, kind: SourceArtifactKind) -> Result<&[u8]> {
    input
        .sources
        .iter()
        .find(|row| row.kind() == kind)
        .map(SourceArtifact::bytes)
        .ok_or(EconomicCatalogError::Source(kind))
}
pub(super) fn source_coverage(
    input: &EconomicCatalogInput,
    required: &[SourceArtifactKind],
    optional: &[SourceArtifactKind],
) -> Result<()> {
    let found: BTreeSet<_> = input.sources.iter().map(SourceArtifact::kind).collect();
    for kind in required {
        if !found.contains(kind) {
            return Err(EconomicCatalogError::Source(*kind));
        }
    }
    for kind in found {
        if !required.contains(&kind) && !optional.contains(&kind) {
            return Err(EconomicCatalogError::UnexpectedSource(kind));
        }
    }
    Ok(())
}
fn local_detail(input: &EconomicCatalogInput) -> Result<Option<MichiganDynamicHexFoundation>> {
    let bytes = input
        .sources
        .iter()
        .find(|s| s.kind() == SourceArtifactKind::MichiganDynamicHexes);
    match (input.geography, bytes) {
        (CatalogGeography::NationalCounties, None) => Ok(None),
        (
            CatalogGeography::MichiganControl
            | CatalogGeography::NationalCountiesWithMichiganDetail,
            Some(bytes),
        ) => crate::decode_michigan_dynamic_hex_foundation(bytes.bytes())
            .map(Some)
            .map_err(|_| EconomicCatalogError::Source(SourceArtifactKind::MichiganDynamicHexes)),
        _ => Err(EconomicCatalogError::Source(
            SourceArtifactKind::MichiganDynamicHexes,
        )),
    }
}

fn spatial_detail(
    input: &EconomicCatalogInput,
    local: Option<&MichiganDynamicHexFoundation>,
) -> Result<Option<SpatialReferenceProducts>> {
    let kind = SourceArtifactKind::MichiganSpatialProducts;
    let bytes = input.sources.iter().find(|row| row.kind() == kind);
    match (local, bytes) {
        (None, None) => Ok(None),
        (Some(local), Some(bytes)) => {
            SpatialReferenceProducts::decode_captured(bytes.bytes(), local)
                .map(Some)
                .map_err(|_| EconomicCatalogError::Source(kind))
        }
        _ => Err(EconomicCatalogError::Source(kind)),
    }
}

fn validate_text_sources(input: &EconomicCatalogInput) -> Result<()> {
    for kind in [
        SourceArtifactKind::GraphDeclarations,
        SourceArtifactKind::Rules,
        SourceArtifactKind::PreludeDeclarations,
    ] {
        if let Some(row) = input.sources.iter().find(|row| row.kind() == kind) {
            if row.bytes().len() > 1_048_576
                || row.bytes().contains(&0)
                || std::str::from_utf8(row.bytes()).is_err()
            {
                return Err(EconomicCatalogError::Source(kind));
            }
        }
    }
    Ok(())
}

impl CapturedEconomicCatalog {
    /// Capture a freshly authored Michigan control and its explicit local detail.
    /// Reuse local detail already captured by a decoded control. Subsequent
    /// decoding uses these bytes, never the current fixture accessor.
    /// # Errors
    /// Refuses missing original source inputs or any change during regeneration.
    pub fn from_michigan(catalog: &MichiganMaterialCatalog) -> Result<Self> {
        let mut sources = catalog.captured_sources().to_vec();
        if !sources
            .iter()
            .any(|source| source.kind() == SourceArtifactKind::MichiganDynamicHexes)
        {
            sources.push(SourceArtifact::capture(
                SourceArtifactKind::MichiganDynamicHexes,
                crate::michigan_dynamic_hex_foundation_fixture_parts().concat(),
            ));
        }
        if !sources
            .iter()
            .any(|source| source.kind() == SourceArtifactKind::MichiganSpatialProducts)
        {
            sources.push(SourceArtifact::capture(
                SourceArtifactKind::MichiganSpatialProducts,
                crate::spatial_reference_products::fixture_bytes().to_vec(),
            ));
        }
        let input = EconomicCatalogInput {
            scenario_id: crate::michigan_cohorts::MICHIGAN_COHORT_SCENARIO.to_owned(),
            preset_id: catalog
                .experiment()
                .map_or(catalog.preset().id(), |spec| spec.profile.foundation_id())
                .to_owned(),
            duration: catalog.duration(),
            sources,
            geography: CatalogGeography::MichiganControl,
            organizer: catalog.organizer_config().cloned(),
            city_pd: None,
            county_review: None,
        };
        Self::capture(
            input,
            Some(&super::michigan::import_michigan_opening(catalog)?),
        )
    }
}

/// Put a modder's figures after the game's defines, before anything is read from them.
fn add_mod_figures(input: &mut EconomicCatalogInput, mods: &ModRules) -> Result<()> {
    const POLICY: SourceArtifactKind = SourceArtifactKind::NationalGamePolicy;
    if mods.figures().is_empty() {
        return Ok(());
    }
    let refused = || EconomicCatalogError::Source(POLICY);
    let source = input
        .sources
        .iter_mut()
        .find(|row| row.kind() == POLICY)
        .ok_or_else(refused)?;
    let defines = mods
        .compose_figures(source.bytes())
        .map_err(|_| refused())?;
    *source = SourceArtifact::capture(POLICY, defines);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::michigan_material::MichiganMaterialCatalog;
    use babylon_material_circuit::LaborCompensation;
    use uuid::Uuid;

    #[test]
    fn missing_or_changed_captured_detail_cannot_reload_the_embedded_fixture() {
        let control = MichiganMaterialCatalog::from_defines_toml(include_str!(
            "../../../../../content/scenarios/michigan/defines.toml"
        ))
        .expect("the authored input admits the derived value");
        let captured = CapturedEconomicCatalog::from_michigan(&control)
            .expect("the Michigan fixture content loads");
        let mut missing = captured.input.clone();
        missing
            .sources
            .retain(|row| row.kind() != SourceArtifactKind::MichiganSpatialProducts);
        assert!(matches!(
            CapturedEconomicCatalog::capture(missing, None),
            Err(EconomicCatalogError::Source(
                SourceArtifactKind::MichiganSpatialProducts
            ))
        ));
        let mut changed = captured.input;
        let source = changed
            .sources
            .iter_mut()
            .find(|row| row.kind() == SourceArtifactKind::MichiganSpatialProducts)
            .expect("the fixture holds the searched element");
        let mut bytes = source.bytes().to_vec();
        bytes[52] ^= 1;
        *source = SourceArtifact::capture(SourceArtifactKind::MichiganSpatialProducts, bytes);
        assert!(matches!(
            CapturedEconomicCatalog::capture(changed, None),
            Err(EconomicCatalogError::Source(
                SourceArtifactKind::MichiganSpatialProducts
            ))
        ));
    }
    fn previous_compiler_refuses(catalog: &CapturedEconomicCatalog, compiler: &str) {
        let previous =
            codec::encode(&catalog.input, compiler).expect("the fixture value encodes canonically");
        // Genuine prior compiler framing and an exact recomputed digest: refusal
        // must come from supported authority, not damaged or unauthenticated bytes.
        assert_eq!(
            CapturedEconomicCatalog::decode(&previous, content_digest::sha256_of(&previous)),
            Err(EconomicCatalogError::CompilerVersion)
        );
    }
    #[test]
    fn the_fixture_compiles_as_v13_and_the_shipped_input_as_v12() {
        let fixture = super::super::preset::national_catalog_input_for(include_bytes!(
            "../../../../../content/scenarios/national-rebuilt/defines.toml"
        ))
        .expect("the fixture parses");
        assert_eq!(compiler_for(&fixture), Ok("national-world-v13"));
        assert_eq!(
            compiler_for(&super::super::preset::national_catalog_input()),
            Ok("national-world-v12")
        );
    }
    /// The game's input is the rebuilt country with the economy abroad's tables and the adjusted economy asked
    /// for, assembled by hand: defines, side file, abroad's tables, farmland and setting, a line apart. It
    /// ends after period 260. The best stack holds the ownership claims across a border and the pay fight's weighings.
    #[test]
    fn the_game_s_input_is_the_adjusted_country_on_twelve_trades() {
        let game = super::super::preset::national_game_catalog_input();
        assert_eq!(compiler_for(&game), Ok("national-world-v13"));
        let kind = SourceArtifactKind::NationalGamePolicy;
        let defines = source(&game, kind).expect("the game's defines");
        let policy = NationalGamePolicy::from_captured_bytes(defines).expect("the defines parse");
        assert!(policy.economy_adjustment);
        assert!(
            policy.periphery_technique.is_none(),
            "abroad works the country's hours at its own wage (ADR334 V4)"
        );
        assert!(policy.abroad_ownership.is_some());
        assert_eq!(
            policy.pay_fight_weighings,
            babylon_material_circuit::PayFightWeighings::On
        );
        let mut by_hand =
            include_bytes!("../../../../../content/scenarios/national-rebuilt/defines.toml")
                .to_vec();
        by_hand.push(b'\n');
        by_hand.extend_from_slice(include_bytes!(
            "../../../../../content/scenarios/national-rebuilt/opening-game.toml"
        ));
        by_hand.push(b'\n');
        by_hand.extend_from_slice(include_bytes!(
            "../../../../../content/scenarios/national-rebuilt/abroad.toml"
        ));
        by_hand.push(b'\n');
        by_hand.extend_from_slice(include_bytes!(
            "../../../../../content/scenarios/national-rebuilt/land.toml"
        ));
        by_hand.push(b'\n');
        by_hand.extend_from_slice(include_bytes!(
            "../../../../../content/scenarios/national-rebuilt/prisons.toml"
        ));
        by_hand.push(b'\n');
        by_hand.extend_from_slice(include_bytes!(
            "../../../../../content/scenarios/national-rebuilt/game.toml"
        ));
        assert_eq!(defines, by_hand);
        let mut country = super::super::preset::national_catalog_input_for(&by_hand)
            .expect("the defines by hand parse");
        country.duration = CampaignDuration::Finite { final_period: 260 };
        assert_eq!(game, country);
    }
    /// ADR463 R10: growth out of surplus takes the place of the companies' ranking of their workplaces (ADR421), so the
    /// game holds the first and not the script of the second. The ten-trade world keeps the ranking.
    #[test]
    fn one_rule_decides_who_buys_machines_in_the_game() {
        let ranks = |input: &EconomicCatalogInput| {
            std::str::from_utf8(source(input, SourceArtifactKind::Rules).expect("the rules"))
                .expect("the rules are text")
                .contains("(rule company/portfolio-investment")
        };
        let grows = |input: &EconomicCatalogInput| {
            let defines = source(input, SourceArtifactKind::NationalGamePolicy).expect("defines");
            NationalGamePolicy::from_captured_bytes(defines)
                .expect("the defines parse")
                .growth
                .is_some()
        };
        let game = super::super::preset::national_game_catalog_input();
        assert_eq!((grows(&game), ranks(&game)), (true, false));
        let ten = super::super::preset::national_catalog_input();
        assert_eq!((grows(&ten), ranks(&ten)), (false, true));
    }
    /// ADR341 D3 (ruled 2026-12-03): a national game runs 260 periods from founding, then ends.
    /// Period 260 can close and no period 261 runs. The observer-only national economy stays
    /// continuous.
    #[test]
    fn the_national_game_ends_after_period_260() {
        let game = super::super::preset::national_game_catalog_input();
        assert_eq!(
            game.duration,
            CampaignDuration::Finite { final_period: 260 }
        );
        assert_eq!(compiler_for(&game), Ok("national-world-v13"));
        assert!(game.duration.can_advance(259));
        assert!(game.duration.complete(260));
        assert!(!game.duration.can_advance(260));
        assert_eq!(
            super::super::preset::national_catalog_input().duration,
            CampaignDuration::Continuous
        );
    }
    /// PER-388: the game's captured input does not read the mechanization side file. The experiment's input is
    /// the game's with the switch and the side file appended, and only it asks for mechanization.
    #[test]
    fn the_national_game_captures_todays_bytes() {
        let kind = SourceArtifactKind::NationalGamePolicy;
        let game = super::super::preset::national_game_catalog_input();
        let defines = source(&game, kind).expect("the game's defines");
        let policy = NationalGamePolicy::from_captured_bytes(defines).expect("the defines parse");
        assert_eq!(policy.mechanization, None);
        let mechanized = super::super::preset::national_mechanized_game_catalog_input()
            .expect("the experiment's input");
        let with = source(&mechanized, kind).expect("the experiment's defines");
        let mut by_hand = defines.to_vec();
        by_hand.extend_from_slice(b"mechanize_on_reinvest = true\n\n");
        by_hand.extend_from_slice(include_bytes!(
            "../../../../../content/scenarios/national-rebuilt/mechanization.toml"
        ));
        assert_eq!(with, by_hand);
        let policy = NationalGamePolicy::from_captured_bytes(with).expect("the experiment parses");
        assert!(policy.economy_adjustment);
        assert!(policy.mechanization.is_some());
        for (shipped, experiment) in game.sources.iter().zip(&mechanized.sources) {
            if shipped.kind() != kind {
                assert_eq!(shipped, experiment, "{:?}", shipped.kind());
            }
        }
    }
    /// ADR342, the Director's card of 2026-12-12: the game switches the class hypergraph on, so the class
    /// game's input is the game's, byte for byte, and its graph declarations are the ones with the class layer.
    #[test]
    fn the_class_game_is_the_game() {
        let kind = SourceArtifactKind::NationalGamePolicy;
        let game = super::super::preset::national_game_catalog_input();
        let defines = source(&game, kind).expect("the game's defines");
        let policy = NationalGamePolicy::from_captured_bytes(defines).expect("the defines parse");
        assert!(policy.class_hypergraph);
        let classes = super::super::preset::national_class_game_catalog_input()
            .expect("the class game's input");
        assert_eq!(classes, game);
        assert_eq!(compiler_for(&classes), Ok("national-world-v13"));
    }
    /// PER-371: the pay fight's weighings (ADR323, PF5 and PF7) are an experiment switch of `[economy_adjustment]`.
    /// The Director ruled (2026-12-08) that a strike in the Wayne campaign can win a raise, so the shipped game
    /// writes `pay_fight_weighings = true` and weighs; the shipped ten-trade world, which stored games open as,
    /// does not. The switch writes nothing into the opening: the weighings run between periods, outside the close.
    #[test]
    fn the_shipped_game_weighs_the_pay_fight_and_the_ten_trade_world_does_not() {
        use babylon_material_circuit::PayFightWeighings;
        let kind = SourceArtifactKind::NationalGamePolicy;
        let game = super::super::preset::national_game_catalog_input();
        let defines = source(&game, kind).expect("the game's defines");
        let shipped = NationalGamePolicy::from_captured_bytes(defines).expect("the defines parse");
        assert_eq!(shipped.pay_fight_weighings, PayFightWeighings::On);
        let world = super::super::preset::national_catalog_input();
        let world = NationalGamePolicy::from_captured_bytes(
            source(&world, kind).expect("the ten-trade world's defines"),
        )
        .expect("the ten-trade world's defines parse");
        assert_eq!(world.pay_fight_weighings, PayFightWeighings::Off);
        let line: &[u8] = b"pay_fight_weighings = true\n";
        let at = defines
            .windows(line.len())
            .position(|window| window == line)
            .expect("the game writes the switch");
        let mut unasked = defines[..at].to_vec();
        unasked.extend_from_slice(&defines[at + line.len()..]);
        let policy =
            NationalGamePolicy::from_captured_bytes(&unasked).expect("the game without it parses");
        assert_eq!(policy.pay_fight_weighings, PayFightWeighings::Off);
        assert_eq!(
            policy.member_dues_bps, None,
            "a world that does not weigh takes no dues, whatever it writes: the weighings order them"
        );
        assert_eq!(
            NationalGamePolicy {
                pay_fight_weighings: PayFightWeighings::On,
                member_dues_bps: shipped.member_dues_bps,
                source_digest: shipped.source_digest,
                ..policy
            },
            shipped,
            "the switch changes nothing else of the policy"
        );
    }
    /// PER-371: members' dues (ADR323 PF3) are an experiment switch of `[economy_adjustment]`. The Director ruled
    /// (2026-12-10) that members pay dues, so the shipped game writes `member_dues = true`; the shipped ten-trade
    /// world does not. The switch writes nothing into the opening but the organizer's captured terms: the
    /// weighings order the dues between periods.
    #[test]
    fn the_shipped_game_s_members_pay_dues_and_the_ten_trade_world_s_do_not() {
        let kind = SourceArtifactKind::NationalGamePolicy;
        let game = super::super::preset::national_game_catalog_input();
        let defines = source(&game, kind).expect("the game's defines");
        let shipped = NationalGamePolicy::from_captured_bytes(defines).expect("the defines parse");
        assert_eq!(shipped.member_dues_bps, Some(200));
        let world = super::super::preset::national_catalog_input();
        let world = NationalGamePolicy::from_captured_bytes(
            source(&world, kind).expect("the ten-trade world's defines"),
        )
        .expect("the ten-trade world's defines parse");
        assert_eq!(world.member_dues_bps, None);
        let line: &[u8] = b"member_dues = true\n";
        let at = defines
            .windows(line.len())
            .position(|window| window == line)
            .expect("the game writes the switch");
        let mut unasked = defines[..at].to_vec();
        unasked.extend_from_slice(&defines[at + line.len()..]);
        let policy =
            NationalGamePolicy::from_captured_bytes(&unasked).expect("the game without it parses");
        assert_eq!(policy.member_dues_bps, None);
        assert_eq!(
            NationalGamePolicy {
                member_dues_bps: Some(200),
                source_digest: shipped.source_digest,
                ..policy
            },
            shipped,
            "the switch changes nothing else of the policy"
        );
    }
    /// PER-388: the experiment's country opens with the switch, a range for every process of a private trade
    /// with machines, each a tenth of the hours and 2% of a unit's cost a step, to a quarter of the hours in
    /// thirteen steps, and a row for each of their industries holding its fleet at the opening. No industry has
    /// opened a step and no process stands off its catalog technique.
    #[test]
    fn the_mechanized_country_opens_with_a_range_for_each_trade_with_machines() {
        use crate::economic_catalog::CatalogCapacity;
        use babylon_material_circuit::RollingProcessSupply;
        let input = super::super::preset::national_mechanized_game_catalog_input()
            .expect("the experiment's input");
        let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
        let captured = CapturedEconomicCatalog::capture_national_campaign(input, campaign)
            .expect("the mechanized country captures");
        let opening = captured.view().opening;
        let policy = opening.market_clearing.as_ref().expect("the market policy");
        assert!(policy.mechanize_on_reinvest);
        assert_ne!(policy.mechanization.len(), 0);
        let CatalogCapacity::Rolling(RollingProcessSupply::Equipment(content)) = &opening.capacity
        else {
            panic!("the national opening's machines");
        };
        let definition_of = |process| {
            content
                .bindings
                .iter()
                .find(|row| row.process_id == process)
                .expect("a ranged process has machines")
                .definition_id
        };
        for row in &policy.mechanization {
            assert_eq!(
                (row.hours_cut_bps, row.cost_cut_bps, row.max_steps),
                (1_000, 200, 13)
            );
            let definition = definition_of(row.process_id);
            assert!(policy
                .mechanization_industries
                .iter()
                .any(|industry| industry.definition_id == definition));
        }
        for industry in &policy.mechanization_industries {
            let fleet: u64 = opening
                .equipment_position
                .cohorts
                .iter()
                .filter(|cohort| definition_of(cohort.process_id) == industry.definition_id)
                .map(|cohort| cohort.units)
                .sum();
            assert_eq!(industry.opening_units, fleet);
            assert!(fleet > 0);
            assert_eq!(industry.unlock_share_bps, 1_000);
        }
        assert_eq!(opening.equipment_position.techniques, []);
        assert_eq!(opening.equipment_position.frontiers, []);
    }
    #[test]
    fn previous_national_world_compiler_is_refused() {
        let catalog =
            CapturedEconomicCatalog::capture(super::super::preset::national_catalog_input(), None)
                .expect("the fixture captures the authored state");
        previous_compiler_refuses(&catalog, "national-world-v6");
    }
    #[test]
    fn national_catalog_retains_the_authored_detail_partition() {
        let catalog =
            CapturedEconomicCatalog::capture(super::super::preset::national_catalog_input(), None)
                .expect("the national preset captures its admitted opening");
        let detail = catalog
            .national_detail()
            .expect("the national source owner retains the authored partition");
        assert_ne!(detail.background_households().len(), 0);
        assert_ne!(detail.background_workplaces().len(), 0);
        assert_ne!(detail.foreground().household_principals().len(), 0);
        assert_eq!(
            detail.background_households().len() + detail.foreground().household_principals().len(),
            catalog.opening().households.len(),
            "foundation capture keeps the same conserved partition the opening published"
        );
        let background = detail.background_households();
        assert!(background
            .iter()
            .any(|row| row.key.budget == HouseholdBudgetKey::PooledExternal));
        for row in background {
            assert_eq!(
                catalog.national_household_budget(row.key.principal),
                Some(row.key.budget)
            );
        }
        let claimant = catalog
            .national_support_claimant()
            .expect("independent Wayne claimant");
        assert_eq!(
            catalog.national_household_budget(claimant.principal),
            Some(HouseholdBudgetKey::NoEarnerNonowner)
        );
        assert!(detail
            .foreground()
            .household_principals()
            .contains(&claimant.principal));
        assert_eq!(
            claimant.source_hash,
            content_digest::sha256_of(
                source(&catalog.input, SourceArtifactKind::NationalGamePolicy)
                    .expect("exact current national policy")
            )
        );
        for child in &catalog
            .national_aid_capture()
            .expect("captured aid cohorts")
            .children
        {
            assert_eq!(
                catalog.national_household_budget(child.principal),
                Some(child.budget)
            );
            assert_eq!(
                catalog.national_household_budget(child.parent),
                Some(child.budget)
            );
        }
    }
    /// A campaign that weighs the pay fight reopens: the game's capture, whose organizer holds the
    /// strike terms its policy derives, decodes from its own bytes to the same catalog. Every reader
    /// of a stored game admits its foundation through this decode. Terms the sources do not derive
    /// are still refused.
    #[test]
    fn a_campaign_that_weighs_the_pay_fight_decodes_from_its_captured_bytes() {
        let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
        let game = super::super::preset::national_game_catalog_input();
        let captured = CapturedEconomicCatalog::capture_national_campaign(game, campaign)
            .expect("the game captures");
        let organizer = captured.organizer_config().expect("the organizer");
        let strike = organizer.strike.expect("the game weighs the pay fight");
        let decoded =
            CapturedEconomicCatalog::decode(captured.canonical_bytes(), captured.digest())
                .expect("the game's captured bytes decode");
        assert_eq!(decoded.canonical_bytes(), captured.canonical_bytes());
        assert_eq!(decoded.digest(), captured.digest());
        assert_eq!(decoded.organizer_config(), Some(organizer));
        let mut elsewhere = captured.input.clone();
        let mut site_id = strike.site_id;
        site_id[0] ^= 1;
        elsewhere.organizer.as_mut().expect("the organizer").strike =
            Some(babylon_practice_contract::OrganizerStrikeTerms { site_id, ..strike });
        assert_eq!(
            CapturedEconomicCatalog::capture(elsewhere, None).err(),
            Some(EconomicCatalogError::Identity),
            "a stoppage at a workplace the sources do not derive is not the campaign's"
        );
        let mut without = captured.input.clone();
        without.organizer.as_mut().expect("the organizer").strike = None;
        assert_eq!(
            CapturedEconomicCatalog::capture(without, None).err(),
            Some(EconomicCatalogError::Identity),
            "the pay fight's terms are the campaign's, not an option of its bytes"
        );
    }
    /// The game's campaign captures, once, the workplaces of its county where it may organize (ADR360 R2 as
    /// ADR363 R3 amends it, the Director's ruling of 2026-12-15): each other workplace and unit of hours in the
    /// county of its own where a row pays a wage, with people employed at the opening or not, labelled as the
    /// source labels its site, in site and unit order. The helpers an owner-run business hires may be organized
    /// once it has them on the rolls. A list the sources do not derive is refused.
    #[test]
    fn a_campaign_captures_the_waged_workplaces_of_its_county_besides_its_own() {
        let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
        let game = super::super::preset::national_game_catalog_input();
        let captured = CapturedEconomicCatalog::capture_national_campaign(game, campaign)
            .expect("the game captures");
        let organizer = captured.organizer_config().expect("the organizer");
        let strike = organizer.strike.expect("the game weighs the pay fight");
        let opening = &captured.opening;
        let site_of = |site_id: [u8; 32]| {
            opening
                .sites
                .iter()
                .find(|site| site.site_id.as_bytes() == site_id)
                .expect("a captured workplace is a site of the opening")
        };
        let own = site_of(strike.site_id);
        let waged: BTreeSet<_> = opening
            .employment
            .iter()
            .filter(|term| {
                matches!(term.compensation, LaborCompensation::Wage(rate) if rate.micro_units() > 0)
            })
            .map(|term| (term.site_id.as_bytes(), term.unit_id.as_bytes()))
            .collect();
        let expected: Vec<_> = waged
            .into_iter()
            .filter(|(site, unit)| {
                site_of(*site).location == own.location
                    && (*site, *unit) != (strike.site_id, strike.unit_id)
            })
            .collect();
        let rows: Vec<_> = organizer
            .county_workplaces
            .iter()
            .map(|row| (row.workplace.site_id, row.workplace.unit_id))
            .collect();
        assert_eq!(
            rows, expected,
            "every waged workplace of the county but ours, in order"
        );
        for row in &organizer.county_workplaces {
            assert_eq!(row.label, site_of(row.workplace.site_id).label);
        }
        // Wayne's, as the shipped source writes it: 29 workplaces besides the organization's food store, among
        // them its car plants, steel mills, copper maker and chip plants, the business-services and energy
        // sites the strike forecast reads (ADR349), and the household-services enterprise whose owner and
        // family do its work: its wage rows employ no one at the opening and take on helpers in play.
        assert_eq!(own.label, "Wayne County: Food (private)");
        assert_eq!(organizer.county_workplaces.len(), 29);
        let named = |prefix: [u8; 4]| {
            organizer
                .county_workplaces
                .iter()
                .any(|row| row.workplace.site_id[..4] == prefix)
        };
        assert!(named([0x89, 0x55, 0x6f, 0x7b]) && named([0x67, 0x7b, 0x2c, 0xf2]));
        assert!(named([0x5a, 0x0e, 0x90, 0x63]));
        let mut forged = captured.input.clone();
        forged
            .organizer
            .as_mut()
            .expect("the organizer")
            .county_workplaces
            .pop();
        assert_eq!(
            CapturedEconomicCatalog::capture(forged, None).err(),
            Some(EconomicCatalogError::Identity),
            "a county the sources do not derive is not the campaign's"
        );
    }
    #[test]
    fn previous_michigan_control_v1_compiler_is_refused() {
        let control = MichiganMaterialCatalog::from_defines_toml(include_str!(
            "../../../../../content/scenarios/michigan/defines.toml"
        ))
        .expect("the authored input admits the derived value");
        let catalog = CapturedEconomicCatalog::from_michigan(&control)
            .expect("the Michigan fixture content loads");
        previous_compiler_refuses(&catalog, "michigan-control-v1");
    }
}
