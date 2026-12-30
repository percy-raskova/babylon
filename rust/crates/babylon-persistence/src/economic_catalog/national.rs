//! National admission uses supplied checked source bytes only.
use super::preset::{ClassTheory, NationalGraph, Roster};
use super::{
    EconomicCatalogError, EconomicCatalogInput, EconomicOpening, EconomicSourceView,
    SourceArtifactKind as Kind,
};
use crate::national_ages::NationalAgeReference;
use crate::national_cohorts::NationalCohortReference;
use crate::national_commuting::NationalCommutingReference;
use crate::national_counties::NationalCountyReference;
use crate::national_economy::companies::{CompanyCapture, CompanyFinances};
use crate::national_economy::grain::NationalGenerationWitness;
use crate::national_economy::homes::HomesOpening;
use crate::national_economy::nations::NationsOpening;
use crate::national_economy::street::StreetOpening;
use crate::national_economy::{
    GameAbroadPolitics, GameLand, GamePrisons, NationalGamePolicy, ValueOpening,
};
use crate::national_economy::{NationalAidCapture, NationalSupportClaimant};
use crate::national_household_allocation::HouseholdBudgetKey;
use crate::national_household_refinement::NationalDetailPartition;
use crate::national_households::NationalHouseholdReference;
use crate::national_resident_workforce::NationalResidentWorkforceReference;
use crate::national_trade_pay::NationalTradePayReference;
use crate::national_transport::NationalTransportReference;
use crate::world_reference::WorldReference;
use babylon_bsl::scenario_seed::GraphSeed;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::TradeSet;
use babylon_material_circuit::{FinalDemandPrincipalId, SiteId};
use babylon_practice_contract::CityPdConfig;
use std::collections::BTreeMap;
use std::result::Result as StdResult;

type Result<T> = StdResult<T, EconomicCatalogError>;

pub(super) struct NationalSources {
    pub(super) companies: Option<CompanyCapture>,
    pub(super) finances: Option<CompanyFinances>,
    pub(super) counties: NationalCountyReference,
    pub(super) aid: NationalAidCapture,
    pub(super) support_claimant: Option<NationalSupportClaimant>,
    pub(super) household_keys: BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>,
    /// The observed wage of each domestic site (schema 8; empty before).
    pub(super) workplace_wages: BTreeMap<SiteId, Currency>,
    pub(super) representation: NationalGenerationWitness,
    /// Whether the opening seeds the class hypergraph of ADR342 (the policy's one setting).
    pub(super) class_hypergraph: bool,
    /// Whether companies rank their workplaces for machines (ADR421): where growth out of surplus is off (ADR463).
    pub(super) companies_rank: bool,
    /// The county's homes and their landlords (ADR430); `None` where the policy writes none.
    pub(super) homes: Option<HomesOpening>,
    /// The nations of the county's people (ADR480); `None` where the policy writes none.
    pub(super) nations: Option<NationsOpening>,
    /// The county's street economy (ADR490); `None` where the policy writes none.
    pub(super) street: Option<StreetOpening>,
    /// Who holds the regions abroad, and what their movements open with (ADR392).
    pub(super) abroad_politics: Option<GameAbroadPolitics>,
    /// Each place's farmland (ADR440).
    pub(super) land: Option<GameLand>,
    /// The jails and prisons (ADR450).
    pub(super) prisons: Option<GamePrisons>,
    /// Authored foreground identities and counted background cohorts fixed at opening.
    pub(super) detail: NationalDetailPartition,
    /// What the accounts of value against price know of the opening (ADR461); none where the policy keeps no accounts of it.
    value: Option<ValueOpening>,
    cohorts: NationalCohortReference,
    /// The pay table: `Some` exactly under `TradeSet::Twelve`.
    pay: Option<NationalTradePayReference>,
    residents: NationalResidentWorkforceReference,
    households: NationalHouseholdReference,
    ages: Option<NationalAgeReference>,
    world: WorldReference,
    transport: NationalTransportReference,
}

/// The ages of the counties' people, where the policy has them born and die.
fn captured_ages(
    input: &EconomicCatalogInput,
    policy: &NationalGamePolicy,
    counties: &NationalCountyReference,
) -> Result<Option<NationalAgeReference>> {
    if policy.household_lifecycle.is_none() {
        return Ok(None);
    }
    let bytes = super::capture::source(input, Kind::NationalAges)?;
    NationalAgeReference::decode_captured(bytes, counties)
        .map(Some)
        .map_err(|_| EconomicCatalogError::Source(Kind::NationalAges))
}

impl NationalSources {
    /// Whether the roster holds the theory rules on the class bodies (ADR365), those on the regions abroad (ADR392) and the
    /// soil's (ADR440), and whether companies rank their workplaces (ADR421).
    pub(super) const fn roster(&self) -> Roster {
        Roster {
            classes: ClassTheory::Included {
                abroad: self.abroad_politics.is_some(),
                land: self.land.is_some(),
                homes: self.homes.is_some(),
                street: self.street.is_some(),
                prisons: self.prisons.is_some(),
                nations: self.nations.is_some(),
            }
            .beside(self.class_hypergraph),
            ranking: self.companies_rank,
        }
    }
}
/// The commuting table, where the game's policy has its commuters work outside their own region.
fn commuting(
    input: &EconomicCatalogInput,
    policy: &NationalGamePolicy,
    counties: &NationalCountyReference,
) -> Result<Option<NationalCommutingReference>> {
    if policy.grain.commutes.is_none() {
        return Ok(None);
    }
    let bytes = super::capture::source(input, Kind::NationalCommuting)?;
    NationalCommutingReference::decode_captured(bytes, counties)
        .map(Some)
        .map_err(|_| EconomicCatalogError::Source(Kind::NationalCommuting))
}
impl NationalSources {
    pub(super) fn admit(
        input: &EconomicCatalogInput,
        graph: NationalGraph,
    ) -> Result<(Self, EconomicOpening)> {
        let b = |kind| super::capture::source(input, kind);
        let policy_bytes = b(Kind::NationalGamePolicy)?;
        let policy = NationalGamePolicy::from_captured_bytes(policy_bytes)
            .map_err(|_| EconomicCatalogError::Source(Kind::NationalGamePolicy))?;
        validate_graph_sources(input, graph, &policy)?;
        let counties = NationalCountyReference::decode_pinned(b(Kind::NationalCounties)?)
            .map_err(|_| EconomicCatalogError::Source(Kind::NationalCounties))?;
        let cohorts = NationalCohortReference::decode_captured_for(
            b(Kind::NationalCohorts)?,
            b(Kind::CohortFunctionMapping)?,
            &counties,
            policy.trades,
        )
        .map_err(|_| EconomicCatalogError::Source(Kind::NationalCohorts))?;
        let pay = if policy.trades == TradeSet::Twelve {
            Some(
                NationalTradePayReference::decode_captured(
                    b(Kind::NationalTradePay)?,
                    &cohorts,
                    &counties,
                )
                .map_err(|_| EconomicCatalogError::Source(Kind::NationalTradePay))?,
            )
        } else {
            None
        };
        let commuting = commuting(input, &policy, &counties)?;
        let residents = NationalResidentWorkforceReference::decode_captured(
            b(Kind::ResidentWorkforce)?,
            &counties,
        )
        .map_err(|_| EconomicCatalogError::Source(Kind::ResidentWorkforce))?;
        let households =
            NationalHouseholdReference::decode_captured(b(Kind::NationalHouseholds)?, &counties)
                .map_err(|_| EconomicCatalogError::Source(Kind::NationalHouseholds))?;
        let world = WorldReference::decode_captured(
            b(Kind::WorldPopulation)?,
            b(Kind::InternationalTrade)?,
            b(Kind::CounterpartMembership)?,
            b(Kind::PopulationScopePolicy)?,
        )
        .map_err(|_| EconomicCatalogError::Source(Kind::WorldPopulation))?;
        let transport = NationalTransportReference::decode_captured(
            b(Kind::NationalTransport)?,
            b(Kind::TransportPolicy)?,
            b(Kind::TransportSourceManifest)?,
            &counties,
        )
        .map_err(|_| EconomicCatalogError::Source(Kind::NationalTransport))?;

        let ages = captured_ages(input, &policy, &counties)?;
        let opening = crate::national_economy::build_national_opening(
            &counties,
            &cohorts,
            &residents,
            &households,
            &world,
            &transport,
            crate::national_economy::NationalOpeningPolicy {
                policy: &policy,
                ages: ages.as_ref(),
                pay: pay.as_ref(),
                commuting: commuting.as_ref(),
                source_hash: babylon_kernel::content_digest::sha256_of(policy_bytes),
            },
        )
        .map_err(EconomicCatalogError::NationalOpening)?;
        Ok((
            Self {
                aid: opening.aid,
                support_claimant: opening.support_claimant,
                household_keys: opening.household_keys,
                workplace_wages: opening.workplace_wages,
                companies: opening.companies,
                finances: opening.finances,
                representation: opening.representation,
                class_hypergraph: policy.class_hypergraph,
                companies_rank: policy.growth.is_none(),
                homes: opening.homes,
                nations: opening.nations,
                street: opening.street,
                abroad_politics: policy.abroad_politics.clone(),
                land: policy.land.clone(),
                prisons: policy.prisons.clone(),
                detail: opening.detail,
                value: policy.value_accounts.as_ref().map(|accounts| {
                    accounts.open(&opening.opening, policy.abroad_politics.as_ref())
                }),
                counties,
                cohorts,
                pay,
                residents,
                households,
                ages,
                world,
                transport,
            },
            opening.opening,
        ))
    }
    /// Wayne's institutions join after the national accounts have been opened.
    /// Record each new domestic account on both capture and re-admission.
    pub(super) fn add_city_pd(
        &mut self,
        opening: &mut EconomicOpening,
        config: &CityPdConfig,
    ) -> Result<()> {
        let start = opening.institutions.locations.len();
        crate::national_economy::city_pd::add_opening(opening, config)?;
        if let Some(value) = &mut self.value {
            for row in &opening.institutions.locations[start..] {
                if value.countries.insert(row.account, None).is_some() {
                    return Err(EconomicCatalogError::Identity);
                }
            }
        }
        Ok(())
    }
    /// The pay table, when the scenario's trades are twelve.
    pub(super) const fn pay(&self) -> Option<&NationalTradePayReference> {
        self.pay.as_ref()
    }
    pub(super) fn view(&self) -> EconomicSourceView<'_> {
        EconomicSourceView::National {
            counties: &self.counties,
            cohorts: &self.cohorts,
            pay: self.pay.as_ref(),
            residents: &self.residents,
            households: &self.households,
            ages: self.ages.as_ref(),
            world: &self.world,
            transport: &self.transport,
            value: self.value.as_ref(),
        }
    }
}

fn validate_graph_sources(
    input: &EconomicCatalogInput,
    graph: NationalGraph,
    policy: &NationalGamePolicy,
) -> Result<()> {
    let mut required = vec![
        Kind::GraphDeclarations,
        Kind::Rules,
        Kind::NationalGamePolicy,
        Kind::NationalCounties,
        Kind::NationalCohorts,
        Kind::ResidentWorkforce,
        Kind::NationalHouseholds,
        Kind::NationalTransport,
        Kind::InternationalTrade,
        Kind::WorldPopulation,
        Kind::CohortFunctionMapping,
        Kind::CounterpartMembership,
        Kind::PopulationScopePolicy,
        Kind::TransportPolicy,
        Kind::TransportSourceManifest,
    ];
    if policy.household_lifecycle.is_some() {
        required.push(Kind::NationalAges);
    }
    if policy.trades == TradeSet::Twelve {
        required.push(Kind::NationalTradePay);
    }
    if policy.grain.commutes.is_some() {
        required.push(Kind::NationalCommuting);
    }
    super::capture::source_coverage(
        input,
        &required,
        &[
            Kind::PreludeDeclarations,
            Kind::MichiganDynamicHexes,
            Kind::MichiganSpatialProducts,
        ],
    )?;
    if graph == NationalGraph::Companies
        && super::capture::source(input, Kind::GraphDeclarations)?
            != super::preset::company_structure(Some(policy)).as_slice()
    {
        return Err(EconomicCatalogError::Source(Kind::GraphDeclarations));
    }
    // The class hypergraph's owners are companies, so only the company graph declares it.
    if graph != NationalGraph::Companies && policy.class_hypergraph {
        return Err(EconomicCatalogError::Source(Kind::NationalGamePolicy));
    }
    validate_declarations(input)?;
    admit_rule_pack(input, graph, Roster::of_policy(Some(policy)))
}

/// The captured rule pack holds every shipped rule the campaign's sections require, unchanged, and
/// any rule a modder added passes the BSL checker and the governance tables.
pub(super) fn admit_rule_pack(
    input: &EconomicCatalogInput,
    graph: NationalGraph,
    roster: Roster,
) -> Result<()> {
    let shipped = if input.county_review.is_some() {
        super::preset::national_county_review_rules(graph, roster)
    } else if input.city_pd.is_some() {
        super::preset::national_city_pd_rules(graph, roster)
    } else if input.organizer.is_some() {
        super::preset::national_organizer_rules(graph, roster)
    } else {
        super::preset::national_material_rules(graph, roster)
    };
    let declarations = std::str::from_utf8(super::capture::source(input, Kind::GraphDeclarations)?)
        .map_err(|_| EconomicCatalogError::Source(Kind::GraphDeclarations))?;
    let prelude = input
        .sources
        .iter()
        .find(|row| row.kind() == Kind::PreludeDeclarations)
        .map(|row| std::str::from_utf8(row.bytes()))
        .transpose()
        .map_err(|_| EconomicCatalogError::Source(Kind::PreludeDeclarations))?;
    super::rule_pack::admit(
        super::capture::source(input, Kind::Rules)?,
        &shipped,
        declarations,
        prelude,
    )
    .map_err(EconomicCatalogError::RulePack)
}

fn validate_declarations(input: &EconomicCatalogInput) -> Result<()> {
    let bytes = super::capture::source(input, Kind::GraphDeclarations)?;
    let text = std::str::from_utf8(bytes)
        .map_err(|_| EconomicCatalogError::Source(Kind::GraphDeclarations))?;
    let prelude = input
        .sources
        .iter()
        .find(|row| row.kind() == Kind::PreludeDeclarations)
        .map(|row| std::str::from_utf8(row.bytes()))
        .transpose()
        .map_err(|_| EconomicCatalogError::Source(Kind::PreludeDeclarations))?;
    let empty = GraphSeed::try_new(vec![], vec![], vec![]).map_err(EconomicCatalogError::from)?;
    let loaded = babylon_bsl::scenario_seed::load_scenario_with_seed(
        text,
        prelude,
        &empty,
        &mut HypergraphStore::new(),
    )
    .map_err(EconomicCatalogError::from)?;
    if loaded.id != input.scenario_id {
        return Err(EconomicCatalogError::Identity);
    }
    Ok(())
}
