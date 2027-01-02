use super::builder_keys::{
    self, RawFund, RawHandling, RawKeys, RawLuxuryScale, RawMapBasis, RawOpeningCustom,
    RawPlaceGrant, RawProgram, RawWant,
};
use super::land::RawLand;
use super::{
    GameAbroadPolitics, GameCargoWays, GameCommodity, GameCreditPolicy, GameEquipmentPolicy,
    GameFinancialPolicy, GameFreightPolicy, GameGoodsWay, GameHouseholdLifecyclePolicy,
    GameHouseholdPolicy, GameHouseholdTimePolicy, GameJourneyTiming, GameLives, GameMachines,
    GameMarketPolicy, GameMechanization, GameMemberHours, GameNeed, GameOwnershipClaim,
    GamePeripheryTechnique, GamePrice, GamePrison, GamePrisonKind, GamePrisonPrices, GamePrisons,
    GameProcurement, GameProfile, GameProfileWage, GamePublicDebt, GameRecipe, GameServiceReach,
    GameShareMarket, GameStocksByTrade, GameUnpaidWork, GameValueAccounts, GameWages,
    InitialAgeDistribution, NationalGamePolicy, NationalGamePolicyError, OwnershipIssuer,
    MAX_POLICY_BYTES, MAX_POLICY_BYTES_SCHEMA_8,
};
use crate::national_economy::grain::NationalCommutePolicy;
use crate::national_economy::grain::NationalGrainError;
use crate::national_economy::grain::NationalGrainGeneration;
use crate::national_economy::grain::NationalGrainPolicy;
use crate::national_transport::CargoClass;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, TradeSet};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_material_circuit::CompanyPortfolioPolicy;
use babylon_material_circuit::InputStop;

use super::GameOrganizerPolicy;
use super::{
    GameAidPolicy, GameCityPdPolicy, GameCountyGovernmentPolicy, GameCountyReviewPolicy,
    GameDetentionPolicy, GameForcePolicy, GameForces, GameHouseholdSupportClaimant,
};
use crate::national_economy::companies::{
    CompanyCaptureError, CompanyPolicy, ExperimentalPopulation,
};
use babylon_kernel::content_digest;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{
    CommodityKind, GrowthTerms, HouseholdNeedBasis, PayFightWeighings, ServiceStage, TradeTerms,
    UnitId, MAX_SITE_TURNS, MEMBER_DUES_BPS,
};
use babylon_practice_contract::{
    BodyTerms, CountyElectionCalendar, GovernmentError, Nomination, Party, PartyLine, PartyTerms,
    VoteShare, GOVERNMENT_OPENING,
};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

use super::homes::RawHomes;
use super::nations::RawNations;
use super::street::RawStreet;
use super::{GameHomesPolicy, GameNationsPolicy, GameStreetPolicy};

type Error = NationalGamePolicyError;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPolicy {
    companies: Option<RawCompanies>,
    grain: RawGrain,
    schema_version: u16,
    evidence_class: String,
    period_days: u64,
    work_hours_per_person: u64,
    default_wage_micros_per_hour: Option<i128>,
    opening_pantry_periods: u64,
    opening_input_periods: u64,
    working_capital_periods: u64,
    retailer_buffer_periods: u64,
    resource_reserve_output_periods: u64,
    handling_hours_per_unit: Option<u64>,
    missing_peer_weight_per_establishment: u64,
    household_enterprise_function: String,
    financial: RawFinancial,
    households: RawHouseholds,
    household_time: RawHouseholdTime,
    household_lifecycle: Option<RawHouseholdLifecycle>,
    aid: GameAidPolicy,
    household_support_claimant: Option<RawHouseholdSupportClaimant>,
    city_pd: Option<RawCityPd>,
    state_police: Option<RawForce>,
    federal_force: Option<RawForce>,
    county_review: Option<RawCountyReview>,
    county_government: Option<RawCountyGovernment>,
    homes: Option<RawHomes>,
    nations: Option<RawNations>,
    street: Option<RawStreet>,
    organizer: GameOrganizerPolicy,
    markets: RawMarkets,
    equipment: RawEquipment,
    commodity: BTreeMap<String, RawCommodity>,
    process: BTreeMap<String, RawRecipe>,
    household_needs: Vec<RawNeed>,
    household_wants: Option<Vec<RawWant>>,
    fund: Option<RawFund>,
    programs: Option<Vec<RawProgram>>,
    luxury_scale: Option<RawLuxuryScale>,
    place_grants: Option<Vec<RawPlaceGrant>>,
    opening_custom: Option<RawOpeningCustom>,
    equipment_ways: Option<RawEquipmentWays>,
    class_hypergraph: Option<RawClassHypergraph>,
    abroad: Option<RawAbroad>,
    pace: Option<RawPace>,
    land: Option<RawLand>,
    freight: Option<RawFreight>,
    prisons: Option<RawPrisons>,
    credit: Option<RawCredit>,
    economy_adjustment: Option<RawEconomyAdjustment>,
    mechanization: Option<RawMechanization>,
    stocks_by_trade: Option<RawStocksByTrade>,
    unpaid_work: Option<RawUnpaidWork>,
    value_accounts: Option<RawValueAccounts>,
    pay_by_trade: Option<RawPayByTrade>,
    /// The figures of a player's mods, each file a row (ADR460).
    #[serde(default)]
    mod_figures: Vec<RawModFigures>,
    growth_out_of_surplus: Option<RawGrowth>,
    /// What stops where a good is missing, a row for each group of pairs.
    #[serde(default)]
    missing_goods: Vec<RawMissingGoods>,
    counterpart: BTreeMap<String, RawProfile>,
    dependency: RawProfile,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHouseholdSupportClaimant {
    evidence_class: String,
    county: String,
    households: u64,
    reserve_persons: u64,
}

impl RawHouseholdSupportClaimant {
    fn admit(self) -> Result<GameHouseholdSupportClaimant, Error> {
        if self.evidence_class != "Designed" {
            return Err(Error::Evidence);
        }
        if self.county != "26163" || self.households == 0 || self.households > self.reserve_persons
        {
            return Err(Error::Profile("Wayne household support claimant".into()));
        }
        Ok(GameHouseholdSupportClaimant {
            county: babylon_kernel::geography::CountyGeoid::try_from(self.county.as_str())
                .map_err(|_| Error::Location)?,
            households: self.households,
            reserve_persons: self.reserve_persons,
        })
    }
}

/// One raw shape for the forces above City PD (ADR347 B.1): `[state_police]` authors Observed
/// positions and support, `[federal_force]` the national positions it takes Michigan's share
/// of and no support.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawForce {
    evidence_class: String,
    positions: Option<u64>,
    positions_source: Option<String>,
    national_positions: Option<u64>,
    national_positions_source: Option<String>,
    detention_hours: u64,
    detention_support_periods: Option<u64>,
}

impl RawForce {
    fn admit_both(state: Option<Self>, federal: Option<Self>) -> Result<GameForces, Error> {
        Ok(GameForces {
            state_police: state.map(Self::admit_state_police).transpose()?,
            federal_force: federal.map(Self::admit_federal).transpose()?,
        })
    }

    fn admit_state_police(self) -> Result<GameForcePolicy, Error> {
        if self.evidence_class != "Observed" {
            return Err(Error::Evidence);
        }
        match self {
            Self {
                positions: Some(positions),
                positions_source: Some(positions_source),
                national_positions: None,
                national_positions_source: None,
                detention_hours,
                detention_support_periods: Some(support),
                ..
            } if positions > 0
                && !positions_source.trim().is_empty()
                && detention_hours > 0
                && support > 0 =>
            {
                Ok(GameForcePolicy {
                    positions,
                    positions_source,
                    detention_hours,
                    detention_support_periods: Some(support),
                })
            }
            _ => Err(Error::Profile(
                "state police positions, source, detention hours or support".into(),
            )),
        }
    }

    fn admit_federal(self) -> Result<GameForcePolicy, Error> {
        if self.evidence_class != "Derived" {
            return Err(Error::Evidence);
        }
        match self {
            Self {
                positions: None,
                positions_source: None,
                national_positions: Some(positions),
                national_positions_source: Some(positions_source),
                detention_hours,
                detention_support_periods: None,
                ..
            } if positions > 0 && !positions_source.trim().is_empty() && detention_hours > 0 => {
                Ok(GameForcePolicy {
                    positions,
                    positions_source,
                    detention_hours,
                    detention_support_periods: None,
                })
            }
            _ => Err(Error::Profile(
                "federal force national positions, source or detention hours".into(),
            )),
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCityPd {
    evidence_class: String,
    positions: u64,
    positions_source: String,
    visits_per_period: u64,
    visit_hours: u64,
    detention_hours: Option<u64>,
    detention_support_periods: Option<u64>,
}

impl RawCityPd {
    fn admit(self) -> Result<GameCityPdPolicy, Error> {
        if self.evidence_class != "Designed" {
            return Err(Error::Evidence);
        }
        if self.positions == 0
            || self.visits_per_period == 0
            || self.visit_hours == 0
            || self.positions_source.trim().is_empty()
        {
            return Err(Error::Profile("City PD positions, source or visits".into()));
        }
        let detention = match (self.detention_hours, self.detention_support_periods) {
            (None, None) => None,
            (Some(force_hours), Some(support_periods))
                if force_hours > 0 && support_periods > 0 =>
            {
                Some(GameDetentionPolicy {
                    force_hours,
                    support_periods,
                })
            }
            _ => return Err(Error::Profile("City PD detention hours or support".into())),
        };
        Ok(GameCityPdPolicy {
            positions: self.positions,
            positions_source: self.positions_source,
            visits_per_period: self.visits_per_period,
            visit_hours: self.visit_hours,
            detention,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCountyReview {
    evidence_class: String,
    county: String,
    first_session_period: u64,
    session_hours: u64,
    bring_hours: u64,
    administration_label: String,
    claimants_body_label: String,
    aid_body_label: String,
}

impl RawCountyReview {
    fn admit(self) -> Result<GameCountyReviewPolicy, Error> {
        if self.evidence_class != "Designed" {
            return Err(Error::Evidence);
        }
        let invalid_text =
            |text: &String| text.trim().is_empty() || text.len() > 128 || text.contains('\0');
        if self.first_session_period == 0
            || self.session_hours == 0
            || self.bring_hours == 0
            || [
                &self.administration_label,
                &self.claimants_body_label,
                &self.aid_body_label,
            ]
            .into_iter()
            .any(invalid_text)
        {
            return Err(Error::Profile("county review terms".into()));
        }
        Ok(GameCountyReviewPolicy {
            county: babylon_kernel::geography::CountyGeoid::try_from(self.county.as_str())
                .map_err(|_| Error::Location)?,
            first_session_period: self.first_session_period,
            session_hours: self.session_hours,
            bring_hours: self.bring_hours,
            administration_label: self.administration_label,
            claimants_body_label: self.claimants_body_label,
            aid_body_label: self.aid_body_label,
        })
    }
}

/// The `[county_government]` table as written (ADR364): the Wayne County Commission's Observed terms, each with
/// its source.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCountyGovernment {
    evidence_class: String,
    county: String,
    seats: u16,
    seats_source: String,
    veto_override_numerator: u16,
    veto_override_denominator: u16,
    veto_override_source: String,
    term_years: u16,
    last_election_year: u16,
    term_source: String,
    /// Whole dollars.
    filing_fee_usd: u64,
    filing_fee_source: String,
    /// Each party's line and how it nominates (MCL 168.532).
    parties: Option<BTreeMap<String, String>>,
    parties_source: Option<String>,
    /// The line of each seat as the game opens, by seat number from 1.
    opening_lines: Option<Vec<String>>,
    opening_lines_source: Option<String>,
    qualifying_petition_signatures: Option<u64>,
    qualifying_petition_source: Option<String>,
}

/// The body's parties as written: all six keys, or none. Absent, no seat has a line and no primary is held
/// (design F.3 step 10). A line off the list, or of a party the table does not write, is refused by name.
fn county_parties(raw: &RawCountyGovernment) -> Result<Option<PartyTerms>, Error> {
    let parties_error = || Error::Profile("county government parties".into());
    let line_error = |_: GovernmentError| Error::Profile("county government line".into());
    let written = (
        &raw.parties,
        &raw.parties_source,
        &raw.opening_lines,
        &raw.opening_lines_source,
        raw.qualifying_petition_signatures,
        &raw.qualifying_petition_source,
    );
    let (parties, opening_lines, signatures, sources) = match written {
        (None, None, None, None, None, None) => return Ok(None),
        (Some(parties), Some(a), Some(lines), Some(b), Some(signatures), Some(c)) => {
            (parties, lines, signatures, [a, b, c])
        }
        _ => return Err(parties_error()),
    };
    if sources.into_iter().any(|source| source.trim().is_empty()) {
        return Err(parties_error());
    }
    let mut admitted = Vec::with_capacity(parties.len());
    for (line, nominates) in parties {
        admitted.push(Party {
            line: line.parse::<PartyLine>().map_err(line_error)?,
            nominates: nominates
                .parse::<Nomination>()
                .map_err(|_| parties_error())?,
        });
    }
    admitted.sort_by_key(|party| party.line);
    let lines = opening_lines
        .iter()
        .map(|line| line.parse::<PartyLine>().map_err(line_error))
        .collect::<Result<Vec<_>, _>>()?;
    if lines.len() != usize::from(raw.seats) {
        return Err(parties_error());
    }
    match PartyTerms::new(admitted, lines, signatures) {
        Ok(terms) => Ok(Some(terms)),
        Err(GovernmentError::LineNotListed) => Err(line_error(GovernmentError::LineNotListed)),
        Err(_) => Err(parties_error()),
    }
}

/// The `[county_government]` table admitted: under schema 8 only, for the county review's own county, and only
/// where the body's terms and its calendar hold. Absent, the game has no county government.
fn county_government(
    raw: Option<RawCountyGovernment>,
    schema_version: u16,
    county_review: Option<&GameCountyReviewPolicy>,
) -> Result<Option<GameCountyGovernmentPolicy>, Error> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    if schema_version != 8 {
        return Err(Error::Profile("county_government".into()));
    }
    let terms_error = || Error::Profile("county government terms".into());
    if raw.evidence_class != "Observed"
        || [
            &raw.seats_source,
            &raw.veto_override_source,
            &raw.term_source,
            &raw.filing_fee_source,
        ]
        .into_iter()
        .any(|source| source.trim().is_empty())
        || raw.filing_fee_usd == 0
    {
        return Err(terms_error());
    }
    let county = CountyGeoid::try_from(raw.county.as_str()).map_err(|_| Error::Location)?;
    if county_review.map(|review| review.county) != Some(county) {
        return Err(Error::Location);
    }
    let terms = BodyTerms {
        seats: raw.seats,
        veto_override: VoteShare {
            numerator: raw.veto_override_numerator,
            denominator: raw.veto_override_denominator,
        },
    };
    terms.validate().map_err(|_| terms_error())?;
    let parties = county_parties(&raw)?;
    let calendar =
        CountyElectionCalendar::new(GOVERNMENT_OPENING, raw.last_election_year, raw.term_years)
            .map_err(|_| terms_error())?;
    let filing_fee = i128::from(raw.filing_fee_usd)
        .checked_mul(1_000_000)
        .map(Currency::from_micro_units)
        .ok_or(Error::Arithmetic)?;
    Ok(Some(GameCountyGovernmentPolicy {
        county,
        terms,
        calendar,
        filing_fee,
        parties,
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHouseholdLifecycle {
    initial_age_distribution: InitialAgeDistribution,
    births_per_million_working_age_per_period: u32,
    deaths_per_million_per_period: [u32; 4],
    external_eligible_age_bps: Option<[u16; 3]>,
}

/// A region's `lives` as written: its people by age, and its births and deaths a period.
#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLives {
    ages_bps: [u16; 4],
    births_per_million_working_age: u32,
    deaths_per_million: [u32; 4],
}

impl RawLives {
    fn admit(self, key: &str) -> Result<GameLives, Error> {
        if self.ages_bps.into_iter().map(u32::from).sum::<u32>() != 10_000
            || self.ages_bps.contains(&0)
            || self.births_per_million_working_age > 1_000_000
            || self.deaths_per_million.iter().any(|rate| *rate > 1_000_000)
        {
            return Err(Error::Profile(key.to_owned()));
        }
        Ok(GameLives {
            ages_bps: self.ages_bps,
            rates: babylon_material_circuit::HouseholdLifecycleRates {
                births_per_million_working_age_per_period: self.births_per_million_working_age,
                deaths_per_million_per_period: self.deaths_per_million,
            },
        })
    }
}

impl RawHouseholdLifecycle {
    fn admit(self) -> Result<GameHouseholdLifecyclePolicy, Error> {
        if self
            .external_eligible_age_bps
            .is_some_and(|mix| mix.into_iter().map(u32::from).sum::<u32>() != 10_000)
            || self.births_per_million_working_age_per_period > 1_000_000
            || self
                .deaths_per_million_per_period
                .iter()
                .any(|rate| *rate > 1_000_000)
        {
            return Err(Error::Profile(
                "household lifecycle rates or external age mix".into(),
            ));
        }
        Ok(GameHouseholdLifecyclePolicy {
            initial_age_distribution: self.initial_age_distribution,
            rates: babylon_material_circuit::HouseholdLifecycleRates {
                births_per_million_working_age_per_period: self
                    .births_per_million_working_age_per_period,
                deaths_per_million_per_period: self.deaths_per_million_per_period,
            },
            external_eligible_age_bps: self.external_eligible_age_bps,
        })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCompanies {
    experiment_controller_count: Option<u16>,
    inherited_grain_policy_sha256: [u8; 32],
    opening_employment_bps: [u16; 3],
    opening_treasury_bps: u16,
    money_cost_ppm: u32,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCommodity {
    label: String,
    unit_label: String,
    kind: String,
    grams_per_unit: u64,
    cargo_class: Option<String>,
    opening_price_micros: Option<i128>,
    minimum_price_micros: Option<i128>,
    maximum_price_micros: Option<i128>,
    price_step_micros: Option<i128>,
    handling_hours: Option<u64>,
    handling_units: Option<u64>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRecipe {
    output: String,
    output_units_per_batch: u64,
    labor_hours_per_batch: u64,
    inputs: BTreeMap<String, u64>,
    margin_bps: Option<u32>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawNeed {
    good: String,
    basis: String,
    units_per_basis: u64,
}
#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawProfile {
    participation_bps: u16,
    opening_employment_bps: u16,
    persons_per_household: u64,
    wage_micros_per_hour: Option<i128>,
    wage_fraction_bps: Option<u16>,
    price_scale_bps: u16,
    export_bps: Option<BTreeMap<String, u16>>,
    lives: Option<RawLives>,
    function_weights_bps: Vec<u16>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHouseholds {
    private_owner_households_bps: u16,
    next_forty_households_bps: Option<u16>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFinancial {
    wage_tax_bps: u16,
    operating_income_tax_bps: u16,
    private_distribution_bps: u16,
    reserve_food_support_periods: u64,
    cross_border_ownership_bps: u16,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawHouseholdTime {
    hours_per_eligible_person: u64,
    ordinary_protected_hours_per_household: u64,
    ordinary_provisioning_hours_per_household: u64,
    collective_protected_hours_per_person: u64,
    collective_provisioning_hours_per_person: u64,
    external_eligible_persons_bps: Option<u16>,
    unmet_hours_per_unit: BTreeMap<String, u64>,
}

/// The `[value_accounts]` table as written (ADR461).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawValueAccounts {
    evidence_class: String,
    making_bps: BTreeMap<String, u16>,
}

/// The `[pay_by_trade]` table as written (ADR425).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPayByTrade {
    evidence_class: String,
    cents_an_hour: BTreeMap<String, Vec<u32>>,
}

/// The `[unpaid_work]` table as written (ADR461): one survey for each place.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawUnpaidWork {
    evidence_class: String,
    survey: Vec<RawUnpaidWorkSurvey>,
}

/// What surveys of time use found in one place: the minutes a day of unpaid work at home over every adult asked,
/// women and men alike, and the share of the people there who are adults. Whom it asked, when, and where it is
/// published stand beside the figure.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawUnpaidWorkSurvey {
    place: String,
    minutes_per_day: u64,
    adults_bps: Option<u16>,
    ages: String,
    years: String,
    source: String,
}

/// The `[equipment_ways]` table as written (PER-379).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEquipmentWays {
    makers: u8,
}

/// The `[class_hypergraph]` table as written (ADR342): the one campaign setting of the class hypergraph.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawClassHypergraph {
    enabled: bool,
}

/// The `[abroad]` table as written (PER-378): experiment switches of the economy abroad.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAbroad {
    #[serde(default)]
    owning_class: bool,
    periphery_technique: Option<RawPeripheryTechnique>,
    ownership: Option<Vec<RawOwnershipClaim>>,
    politics: Option<RawAbroadPolitics>,
    #[serde(default)]
    tax: Vec<RawAbroadTax>,
}

/// One `[[abroad.tax]]` row as written (ADR471 G3): a region's own rate on its businesses' operating income, solved
/// so that its taxes are a published share of its output.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAbroadTax {
    region: String,
    evidence_class: String,
    operating_income_tax_bps: u16,
    /// What the rate is solved for: the region's taxes over its output, in basis points.
    share_of_output_bps: u16,
    share_source: String,
}

/// The regions' own rates: each region named once, a rate and a share above zero and under the whole, a source.
fn abroad_tax(abroad: Option<&mut RawAbroad>) -> Result<BTreeMap<ForeignCounterpart, u16>, Error> {
    let bad = || Error::Profile("abroad.tax".to_owned());
    let mut rates = BTreeMap::new();
    for row in abroad
        .map(|table| std::mem::take(&mut table.tax))
        .unwrap_or_default()
    {
        let region = ForeignCounterpart::from_key(&row.region).ok_or_else(bad)?;
        if row.evidence_class != "Derived"
            || !(1..10_000).contains(&row.operating_income_tax_bps)
            || !(1..10_000).contains(&row.share_of_output_bps)
            || row.share_source.trim().is_empty()
            || rates.insert(region, row.operating_income_tax_bps).is_some()
        {
            return Err(bad());
        }
    }
    Ok(rates)
}

/// The `[abroad.politics]` table as written (ADR392).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawAbroadPolitics {
    member_hours: u16,
    recruit_hours: u16,
    arrest_hours: u16,
    rulers_on_a_cut: Vec<String>,
    movements_open: Vec<String>,
}

/// The `[pace]` table as written: the numbers tuned for play, one row each
/// (D261229-numbers-that-set-the-pace-stand-in-one-table).
#[derive(Deserialize)]
pub(super) struct RawPace {
    /// The part of a government's taxes that pays its police, in basis points.
    police_abroad: RawTuned,
    /// The members a movement abroad opens with, per million of the region's people.
    movements_abroad: RawTuned,
    /// Of a militia's people beaten in a fight, one in how many leaves for good (ADR481).
    pub(super) militia_leaves_one_in: Option<RawTuned>,
    /// The periods the rest of them sit out after it.
    pub(super) militia_out_periods: Option<RawTuned>,
    /// It comes for nobody before it has this many of its people on the street.
    pub(super) militia_comes_from_people: Option<RawTuned>,
    /// The lost fights that break a militia up (ADR507); 0 is never.
    pub(super) militia_breaks_up_at_losses: Option<RawTuned>,
    /// The periods from the first of those fights to the last, at most.
    pub(super) militia_breaks_up_within_periods: Option<RawTuned>,
    /// It breaks up with fewer than this many of its people left.
    pub(super) militia_breaks_up_under_people: Option<RawTuned>,
    /// The periods no other forms after that.
    pub(super) militia_gone_periods: Option<RawTuned>,
    /// The hours a period a member household gives a care program once the members are sent there.
    care_hours_per_household: Option<RawTuned>,
    member_hours_most: Option<RawTuned>,
    /// The rows named `site_...`: how long a new site takes (D261230-a-new-site-takes-time). Any other name is refused.
    #[serde(flatten)]
    sites: BTreeMap<String, RawSite>,
}

impl RawPace {
    /// The value of a row that only some scenarios need, refused where this one needs it and it isn't there.
    pub(super) fn of(row: Option<&RawTuned>, key: &str) -> Result<u64, Error> {
        row.ok_or_else(|| Error::Profile(format!("pace.{key}")))?
            .read(key)
            .map(u64::from)
    }
}

/// One row on how long the sites of the trades it names take: its value in turns, 0 for none, with what every tuned
/// number says of itself. It names the trades whose machines are big things: one more of them is reckoned over a year
/// before it is bought (D261230-a-machine-is-reckoned-over-a-year), whatever the turns.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSite {
    trades: Vec<String>,
    value: u32,
    unit: String,
    target: String,
    reason: String,
    record: String,
}

/// The turns a new site takes in each trade that has to build one before it has more machines than ever before.
///
/// # Errors
/// `Profile("pace.<row>")` for a row not named `site_...`, one that names no trade, an unknown one or one that another
/// row names, one that does not say what it is and why, or one of more than twenty years.
fn site_turns(
    pace: Option<RawPace>,
    trades: TradeSet,
) -> Result<BTreeMap<EconomicFunction, u16>, Error> {
    let mut turns = BTreeMap::new();
    let mut named = BTreeSet::new();
    for (key, row) in pace.map(|pace| pace.sites).unwrap_or_default() {
        let refused = || Error::Profile(format!("pace.{key}"));
        let tuned = RawTuned {
            value: row.value,
            unit: row.unit,
            target: row.target,
            reason: row.reason,
            record: row.record,
        };
        let value = u16::try_from(tuned.read(&key)?).map_err(|_| refused())?;
        if !key.starts_with("site_") || row.trades.is_empty() || value > MAX_SITE_TURNS {
            return Err(refused());
        }
        for trade in &row.trades {
            let trade = trades.from_source_key(trade).ok_or_else(refused)?;
            if !named.insert(trade) {
                return Err(refused());
            }
            turns.insert(trade, value);
        }
    }
    Ok(turns)
}

/// One row on what stops where a good is missing: the goods, the trades that buy them (every trade that does, where
/// the row names none), the part of the work that stops, whether that is ours and not yet a source's, and the reason
/// or the source.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMissingGoods {
    goods: Vec<String>,
    #[serde(default)]
    trades: Vec<String>,
    stops: RawStop,
    ours: bool,
    source: String,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum RawStop {
    All,
    Half,
    None,
}

/// What each trade's work loses without each good it buys, for the pairs that don't lose all of it. A row may say
/// "all" so that its source stands in the table too.
///
/// # Errors
/// `Profile("missing_goods")` for a row that names no good or gives no source, a trade the opening doesn't have, a
/// good a named trade doesn't buy, a good no trade buys, or a pair that two rows name.
fn missing_goods(
    rows: Vec<RawMissingGoods>,
    trades: TradeSet,
    recipes: &BTreeMap<EconomicFunction, GameRecipe>,
) -> Result<BTreeMap<(EconomicFunction, String), InputStop>, Error> {
    let refused = || Error::Profile("missing_goods".to_owned());
    let mut named = BTreeSet::new();
    let mut stops = BTreeMap::new();
    for row in rows {
        // A row that is ours says so in the settings, where the next reader looks; the game plays it all the same.
        let _ = row.ours;
        if row.goods.is_empty() || row.source.trim().is_empty() {
            return Err(refused());
        }
        for good in row.goods {
            let buys = |trade: &EconomicFunction| {
                recipes
                    .get(trade)
                    .is_some_and(|recipe| recipe.inputs.contains_key(&good))
            };
            let buyers: Vec<_> = if row.trades.is_empty() {
                recipes.keys().copied().filter(buys).collect()
            } else {
                row.trades
                    .iter()
                    .map(|key| trades.from_source_key(key).filter(buys).ok_or_else(refused))
                    .collect::<Result<_, _>>()?
            };
            if buyers.is_empty() {
                return Err(refused());
            }
            for trade in buyers {
                let pair = (trade, good.clone());
                if !named.insert(pair.clone()) {
                    return Err(refused());
                }
                match row.stops {
                    RawStop::All => {}
                    RawStop::Half => {
                        stops.insert(pair, InputStop::Half);
                    }
                    RawStop::None => {
                        stops.insert(pair, InputStop::None);
                    }
                }
            }
        }
    }
    Ok(stops)
}

/// One tuned number: its value, what it counts, what it is tuned to, why it stands where it does and the decision
/// record that sets it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RawTuned {
    value: u32,
    unit: String,
    target: String,
    reason: String,
    record: String,
}

impl RawTuned {
    /// The value of a row that says what it is and why.
    fn read(&self, key: &str) -> Result<u32, Error> {
        let words = [&self.unit, &self.target, &self.reason, &self.record];
        if words.iter().any(|text| text.trim().is_empty()) {
            return Err(Error::Profile(format!("pace.{key}")));
        }
        Ok(self.value)
    }
}

/// The politics abroad: every price above zero, no more than all of a government's taxes or of a region's people,
/// each region named once, and a movement only where rulers on a cut hold the region. Its police and the size its
/// movements open with are tuned numbers, read from `[pace]`.
fn abroad_politics(
    abroad: Option<&mut RawAbroad>,
    pace: Option<&RawPace>,
) -> Result<Option<GameAbroadPolitics>, Error> {
    let Some(raw) = abroad.and_then(|table| table.politics.take()) else {
        return Ok(None);
    };
    let bad = || Error::Profile("abroad.politics".to_owned());
    let pace = pace.ok_or_else(|| Error::Profile("abroad.politics without pace".to_owned()))?;
    let police_bps = u16::try_from(pace.police_abroad.read("police_abroad")?).map_err(|_| bad())?;
    let opening_members_per_million = pace.movements_abroad.read("movements_abroad")?;
    if [
        raw.member_hours,
        raw.recruit_hours,
        raw.arrest_hours,
        police_bps,
    ]
    .contains(&0)
        || police_bps > 10_000
        || opening_members_per_million > 1_000_000
    {
        return Err(bad());
    }
    let mut held = BTreeMap::new();
    for key in &raw.rulers_on_a_cut {
        let region = ForeignCounterpart::from_key(key).ok_or_else(bad)?;
        if held.insert(region, false).is_some() {
            return Err(bad());
        }
    }
    for key in &raw.movements_open {
        let region = ForeignCounterpart::from_key(key).ok_or_else(bad)?;
        if held.insert(region, true) != Some(false) {
            return Err(bad());
        }
    }
    Ok(Some(GameAbroadPolitics {
        member_hours: raw.member_hours,
        recruit_hours: raw.recruit_hours,
        arrest_hours: raw.arrest_hours,
        police_bps,
        opening_members_per_million,
        rulers_on_a_cut: held,
    }))
}

/// The `[prisons]` table as written (ADR450): the prices, the counties' jails and the State's prisons.
#[derive(Deserialize)]
struct RawPrisons {
    jail: Vec<RawJail>,
    state: RawStatePrisons,
    #[serde(flatten)]
    prices: GamePrisonPrices,
}

/// A row of `[[prisons.jail]]` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawJail {
    key: String,
    name: String,
    county: String,
    held: u64,
    posts: u64,
    officers: u64,
    intake_per_period: u64,
    leave_bps: u16,
    sent_bps: u16,
    elsewhere_bps: u32,
}

/// The `[prisons.state]` table as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStatePrisons {
    leave_bps: u16,
    prison: Vec<RawStatePrison>,
}

/// A row of `[[prisons.state.prison]]` as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStatePrison {
    key: String,
    name: String,
    county: String,
    held: u64,
    posts: u64,
    officers: u64,
    year_dollars: u64,
}

/// The jails and prisons: every price above zero and every share at most the whole, at least one jail and one prison,
/// each named once, with people held and no more officers than posts.
fn prisons(raw: RawPrisons) -> Result<GamePrisons, Error> {
    let bad = || Error::Profile("prisons".to_owned());
    let prices = raw.prices;
    if [
        prices.post_hours,
        prices.member_hours,
        prices.rising_hours,
        prices.recruit_hours,
        prices.search_hours,
        prices.shift_hours,
        prices.month_hours,
        prices.control_capacity,
        prices.hold_bps,
        prices.hold_periods,
        prices.terms_periods,
    ]
    .contains(&0)
        || [
            prices.search_bps,
            prices.hold_bps,
            prices.organized_bps,
            prices.drug_bps.saturating_add(prices.theft_bps),
            prices.looking_bps,
            prices.had_record_bps,
            prices.visited_bps,
            prices.death_bps,
        ]
        .iter()
        .any(|share| *share > 10_000)
        || raw.jail.is_empty()
        || raw.state.prison.is_empty()
    {
        return Err(bad());
    }
    let county = |county: &str| CountyGeoid::try_from(county).map_err(|_| bad());
    let mut places = Vec::with_capacity(raw.jail.len() + raw.state.prison.len());
    for row in raw.jail {
        if row.sent_bps > 10_000 {
            return Err(bad());
        }
        places.push(GamePrison {
            county: county(&row.county)?,
            key: row.key,
            name: row.name,
            kind: GamePrisonKind::Jail {
                intake_per_period: row.intake_per_period,
                sent_bps: row.sent_bps,
                elsewhere_bps: row.elsewhere_bps,
            },
            held: row.held,
            posts: row.posts,
            officers: row.officers,
            leave_bps: row.leave_bps,
        });
    }
    for row in raw.state.prison {
        places.push(GamePrison {
            county: county(&row.county)?,
            key: row.key,
            name: row.name,
            kind: GamePrisonKind::StatePrison {
                year_dollars: row.year_dollars,
            },
            held: row.held,
            posts: row.posts,
            officers: row.officers,
            leave_bps: raw.state.leave_bps,
        });
    }
    let mut keys = BTreeSet::new();
    if places.iter().any(|row| {
        row.held == 0
            || row.posts == 0
            || row.officers > row.posts
            || row.leave_bps > 10_000
            || row.name.trim().is_empty()
            || !keys.insert(row.key.as_str())
    }) {
        return Err(bad());
    }
    Ok(GamePrisons { prices, places })
}

/// A row of `[[abroad.ownership]]` as written (PER-378).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOwnershipClaim {
    issuer: String,
    trade: Option<String>,
    owner: String,
    share_bps: u16,
}

/// The ownership table abroad: each row's issuer is `counties` or a place abroad, its trade one of the set or
/// every private trade, its owner a place other than the issuer (abroad when the issuer is the counties), and its
/// share above 0; the shares a row set's issuer and trade give away come to at most 10,000.
fn abroad_ownership(
    abroad: Option<&mut RawAbroad>,
    trades: TradeSet,
) -> Result<Option<Vec<GameOwnershipClaim>>, Error> {
    let Some(rows) = abroad.and_then(|table| table.ownership.take()) else {
        return Ok(None);
    };
    let bad = || Error::Profile("abroad.ownership".to_owned());
    let mut claims = Vec::with_capacity(rows.len());
    for row in rows {
        let issuer = if row.issuer == "counties" {
            OwnershipIssuer::Counties
        } else {
            match row.issuer.parse::<EconomicLocation>().map_err(|_| bad())? {
                EconomicLocation::County(_) => return Err(bad()),
                place => OwnershipIssuer::Abroad(place),
            }
        };
        let owner = row.owner.parse::<EconomicLocation>().map_err(|_| bad())?;
        let trade = row
            .trade
            .map(|key| trades.from_source_key(&key).ok_or_else(bad))
            .transpose()?;
        let at_home = matches!(owner, EconomicLocation::County(_));
        if row.share_bps == 0
            || issuer == OwnershipIssuer::Abroad(owner)
            || (issuer == OwnershipIssuer::Counties && at_home)
        {
            return Err(bad());
        }
        claims.push(GameOwnershipClaim {
            issuer,
            trade,
            owner,
            share_bps: row.share_bps,
        });
    }
    for claim in &claims {
        for function in trades.functions() {
            let given: u32 = claims
                .iter()
                .filter(|c| c.issuer == claim.issuer && c.trade.is_none_or(|t| t == *function))
                .map(|c| u32::from(c.share_bps))
                .sum();
            if given > 10_000 {
                return Err(bad());
            }
        }
    }
    Ok(Some(claims))
}

/// The `[abroad.periphery_technique]` table as written (PER-378).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPeripheryTechnique {
    #[serde(rename = "periphery_below_bps")]
    periphery_below: u16,
    #[serde(rename = "price_distortion_bps")]
    price_distortion: u32,
    #[serde(rename = "output_per_worker_bps")]
    output_per_worker: BTreeMap<String, u16>,
    #[serde(rename = "need_weight_bps", default)]
    need_weight: BTreeMap<String, u16>,
    #[serde(rename = "factor_cap_bps", default)]
    factor_cap: Option<u32>,
    #[serde(default)]
    tribute_follows_factor: bool,
}

/// The periphery technique: a threshold in 1..=10,000, a price distortion factor of 10,000 to 100,000 basis
/// points, an output per worker above 0 for each of the twelve regions, need weights of at most 10,000 for
/// household needs the scenario has, and a factor cap, if any, of 10,000 to 1,000,000 basis points.
fn periphery_technique(
    abroad: Option<&mut RawAbroad>,
    household_needs: &[GameNeed],
) -> Result<Option<GamePeripheryTechnique>, Error> {
    let Some(raw) = abroad.and_then(|table| table.periphery_technique.take()) else {
        return Ok(None);
    };
    if !(1..=10_000).contains(&raw.periphery_below)
        || !(10_000..=100_000).contains(&raw.price_distortion)
        || raw
            .factor_cap
            .is_some_and(|cap| !(10_000..=1_000_000).contains(&cap))
    {
        return Err(Error::Profile("periphery_technique".to_owned()));
    }
    if raw.output_per_worker.len() != ForeignCounterpart::ALL.len() {
        return Err(Error::Shape);
    }
    let output_per_worker = raw
        .output_per_worker
        .into_iter()
        .map(|(key, bps)| {
            let counterpart =
                ForeignCounterpart::from_key(&key).ok_or_else(|| Error::Profile(key.clone()))?;
            if bps == 0 {
                return Err(Error::Profile(key));
            }
            Ok((counterpart, bps))
        })
        .collect::<Result<BTreeMap<_, _>, Error>>()?;
    for (key, bps) in &raw.need_weight {
        if *bps > 10_000 || !household_needs.iter().any(|need| need.key == *key) {
            return Err(Error::Profile(key.clone()));
        }
    }
    Ok(Some(GamePeripheryTechnique {
        periphery_below: raw.periphery_below,
        price_distortion: raw.price_distortion,
        output_per_worker,
        need_weight: raw.need_weight,
        factor_cap: raw.factor_cap,
        tribute_follows_factor: raw.tribute_follows_factor,
    }))
}

/// The `[credit]` table as written (PER-393): experiment switches of credit.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCredit {
    bills: bool,
    public_debt: Option<RawPublicDebt>,
    share_market: Option<RawShareMarket>,
}

/// `[credit.share_market]`: the switch and its numbers.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawShareMarket {
    evidence_class: String,
    loan_rate_bps: u32,
    loan_rate_source: String,
    opening_years: u32,
    trust_in_rise_bps: u32,
    most_over_profit_bps: u32,
    least_of_books_bps: u32,
    opens_at: u64,
    index_members: u32,
}

/// The terms of the share market as written; the engine refuses figures its rule cannot read.
fn admit_share_market(raw: &RawShareMarket) -> Result<GameShareMarket, Error> {
    if raw.evidence_class != "Designed"
        || raw.loan_rate_source.trim().is_empty()
        || raw.loan_rate_bps > 10_000
        || raw.trust_in_rise_bps > 10_000
        || !(10_000..=1_000_000).contains(&raw.most_over_profit_bps)
        || raw.least_of_books_bps > 10_000
    {
        return Err(Error::Profile("credit share market terms".into()));
    }
    Ok(GameShareMarket {
        loan_rate_bps: raw.loan_rate_bps,
        opening_years: raw.opening_years,
        trust_in_rise_bps: raw.trust_in_rise_bps,
        most_over_profit_bps: raw.most_over_profit_bps,
        least_of_books_bps: raw.least_of_books_bps,
        opens_at: raw.opens_at,
        index_members: raw.index_members,
    })
}

/// `[credit.public_debt]` (ADR362): the switch and its four numbers.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPublicDebt {
    evidence_class: String,
    base_rate_bps: u32,
    base_rate_source: String,
    step_bps: u32,
    highest_rate_bps: u32,
    highest_rate_source: String,
    bound_periods: u32,
    /// Whole dollars.
    opening_debt_usd: u64,
    opening_debt_class: String,
    opening_debt_source: String,
}

/// The `[credit]` table, every instrument off where it is absent.
fn admit_credit(raw: Option<RawCredit>) -> Result<GameCreditPolicy, Error> {
    Ok(raw
        .map(GameCreditPolicy::try_from)
        .transpose()?
        .unwrap_or_default())
}

impl TryFrom<RawCredit> for GameCreditPolicy {
    type Error = Error;
    fn try_from(raw: RawCredit) -> Result<Self, Self::Error> {
        let public_debt = match raw.public_debt {
            None => None,
            Some(debt) => {
                if debt.evidence_class != "Designed"
                    || debt.base_rate_source.trim().is_empty()
                    || debt.highest_rate_source.trim().is_empty()
                    || debt.base_rate_bps > debt.highest_rate_bps
                    || debt.highest_rate_bps > 10_000
                    || debt.bound_periods == 0
                    || debt.opening_debt_class != "Observed"
                    || debt.opening_debt_source.trim().is_empty()
                {
                    return Err(Error::Profile("credit public debt terms".into()));
                }
                Some(GamePublicDebt {
                    base_rate_bps: debt.base_rate_bps,
                    step_bps: debt.step_bps,
                    highest_rate_bps: debt.highest_rate_bps,
                    bound_periods: debt.bound_periods,
                    opening_debt: Currency::from_micro_units(
                        i128::from(debt.opening_debt_usd) * 1_000_000,
                    ),
                })
            }
        };
        Ok(Self {
            bills: raw.bills,
            public_debt,
            share_market: raw
                .share_market
                .as_ref()
                .map(admit_share_market)
                .transpose()?,
        })
    }
}

/// The `[economy_adjustment]` table as written (PER-371): the one campaign setting of the adjusted economy, and
/// the experiment switches of mechanization on reinvestment (PER-388), absent in the shipped game, of the pay
/// fight's weighings (ADR323), which the shipped game writes true (the Director's ruling of 2026-12-08), and of
/// members' dues (ADR323 PF3), which the shipped game writes true (the Director's ruling of 2026-12-10).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEconomyAdjustment {
    enabled: bool,
    mechanize_on_reinvest: Option<bool>,
    pay_fight_weighings: Option<bool>,
    member_dues: Option<bool>,
}

/// The pay fight's weighings: `On` exactly where the table writes the switch true.
fn pay_fight_weighings(raw: Option<&RawEconomyAdjustment>) -> PayFightWeighings {
    if raw.and_then(|table| table.pay_fight_weighings) == Some(true) {
        PayFightWeighings::On
    } else {
        PayFightWeighings::Off
    }
}

/// Members' dues: the Designed share of pay, exactly where the table writes both the weighings' switch and the
/// dues' switch true. The weighings write the dues among a period's orders, so a world that does not weigh takes
/// none.
fn member_dues_bps(raw: Option<&RawEconomyAdjustment>) -> Option<u16> {
    raw.filter(|table| table.pay_fight_weighings == Some(true) && table.member_dues == Some(true))
        .map(|_| MEMBER_DUES_BPS)
}

/// A row of `[freight.cargo]` as written: the class of cargo is its key.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawCargoWays {
    also_by: Vec<String>,
    last_leg: Option<String>,
}

fn cargo_class(name: &str) -> Option<CargoClass> {
    match name {
        "general" => Some(CargoClass::General),
        "dry_bulk" => Some(CargoClass::DryBulk),
        "crude_oil" => Some(CargoClass::CrudeOil),
        "refined_liquid" => Some(CargoClass::RefinedLiquid),
        _ => None,
    }
}

/// The other ways of each class of cargo, each class once and never its own other way.
fn cargo_ways(
    raw: &BTreeMap<String, RawCargoWays>,
) -> Result<BTreeMap<CargoClass, GameCargoWays>, Error> {
    let fail = || Error::Profile("freight".to_owned());
    raw.iter()
        .map(|(key, row)| {
            let class = cargo_class(key).ok_or_else(fail)?;
            let mut also_by = BTreeSet::new();
            for name in &row.also_by {
                let other = cargo_class(name).ok_or_else(fail)?;
                if other == class || !also_by.insert(other) {
                    return Err(fail());
                }
            }
            let last_leg = match row.last_leg.as_deref() {
                None => None,
                Some(name) => {
                    let other = cargo_class(name).ok_or_else(fail)?;
                    if other == class || also_by.contains(&other) {
                        return Err(fail());
                    }
                    Some(other)
                }
            };
            Ok((class, GameCargoWays { also_by, last_leg }))
        })
        .collect()
}

/// Whether the adjusted economy is asked for: the table is admitted under schema 8 only.
fn economy_adjustment(raw: Option<&RawEconomyAdjustment>, trades: TradeSet) -> Result<bool, Error> {
    let Some(raw) = raw else {
        return Ok(false);
    };
    if trades != TradeSet::Twelve {
        return Err(Error::Profile("economy_adjustment".to_owned()));
    }
    Ok(raw.enabled)
}

/// The `[mechanization]` table as written (PER-388): the side file `mechanization.toml` of the rebuilt country.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMechanization {
    evidence_class: String,
    hours_cut_bps: u16,
    cost_cut_bps: u16,
    unlock_share_bps: u16,
    floor_hours_bps: u16,
}

/// The `[growth_out_of_surplus]` table as written (ADR463).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGrowth {
    evidence_class: String,
    least_yearly_return_bps: u32,
    most_let_go_bps: u16,
    most_added_bps: u16,
    usual_use_bps: u16,
}

/// The terms of growth out of surplus: read under the adjusted economy only, `Designed`, with each share no more than
/// the whole and a use above none.
///
/// # Errors
/// `Profile("growth_out_of_surplus")` for the table without the adjusted economy or a term out of its bounds;
/// `Evidence` for a table that is not `Designed`.
fn growth(policy: &mut RawPolicy) -> Result<Option<GrowthTerms>, Error> {
    let Some(raw) = policy.growth_out_of_surplus.take() else {
        return Ok(None);
    };
    if raw.evidence_class != "Designed" {
        return Err(Error::Evidence);
    }
    let terms = GrowthTerms {
        least_yearly_return_bps: raw.least_yearly_return_bps,
        most_let_go_bps: raw.most_let_go_bps,
        most_added_bps: raw.most_added_bps,
        usual_use_bps: raw.usual_use_bps,
    };
    let adjusted = policy
        .economy_adjustment
        .as_ref()
        .is_some_and(|table| table.enabled);
    if !adjusted || !terms.valid() {
        return Err(Error::Profile("growth_out_of_surplus".to_owned()));
    }
    Ok(Some(terms))
}

/// The `[freight]` table as written (ADR405, ADR470).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFreight {
    way: Option<String>,
    #[serde(default)]
    cargo: BTreeMap<String, RawCargoWays>,
}

/// How goods are carried: the way as the table says, else by cost exactly under the adjusted economy. The table is
/// admitted under schema 8 only.
fn freight(raw: &RawPolicy, trades: TradeSet) -> Result<GameFreightPolicy, Error> {
    let fail = || Error::Profile("freight".to_owned());
    if raw.freight.is_some() && trades != TradeSet::Twelve {
        return Err(fail());
    }
    let table = raw.freight.as_ref();
    let way = match table.and_then(|table| table.way.as_deref()) {
        None if economy_adjustment(raw.economy_adjustment.as_ref(), trades)? => {
            GameGoodsWay::LeastCost
        }
        None | Some("fewest_links") => GameGoodsWay::FewestLinks,
        Some("least_cost") => GameGoodsWay::LeastCost,
        Some(_) => return Err(fail()),
    };
    let cargo = table.map_or_else(|| Ok(BTreeMap::new()), |table| cargo_ways(&table.cargo))?;
    Ok(GameFreightPolicy { way, cargo })
}

/// The terms of mechanization on reinvestment: `Some` exactly where the switch of `[economy_adjustment]` is on
/// (a table admitted under schema 8 only), with its table `Designed`, its hours cut and its floor above 0 and under
/// 10,000, its cost cut above 0 and under the hours cut, and its unlock share 1 to 10,000.
///
/// # Errors
/// `Profile("mechanization")` for the switch without its table, the table without the switch, or a term out of
/// its bounds; `Evidence` for a table that is not `Designed`.
fn mechanization(
    raw: Option<RawMechanization>,
    adjustment: Option<&RawEconomyAdjustment>,
) -> Result<Option<GameMechanization>, Error> {
    let refused = || Error::Profile("mechanization".to_owned());
    let switch = adjustment.and_then(|table| table.mechanize_on_reinvest) == Some(true);
    let raw = match (raw, switch) {
        (None, false) => return Ok(None),
        (Some(raw), true) => raw,
        _ => return Err(refused()),
    };
    if raw.evidence_class != "Designed" {
        return Err(Error::Evidence);
    }
    let within = |bps: u16| (1..10_000).contains(&bps);
    if !within(raw.hours_cut_bps)
        || !within(raw.floor_hours_bps)
        || !(1..raw.hours_cut_bps).contains(&raw.cost_cut_bps)
        || !(1..=10_000).contains(&raw.unlock_share_bps)
    {
        return Err(refused());
    }
    Ok(Some(GameMechanization {
        hours_cut_bps: raw.hours_cut_bps,
        cost_cut_bps: raw.cost_cut_bps,
        unlock_share_bps: raw.unlock_share_bps,
        floor_hours_bps: raw.floor_hours_bps,
    }))
}

/// The `[stocks_by_trade]` table as written (ADR460), in basis points of a period's use or output.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStocksByTrade {
    evidence_class: String,
    supplies_bps: BTreeMap<String, u64>,
    finished_bps: BTreeMap<String, u64>,
    #[serde(default)]
    supplies_of_bps: BTreeMap<String, u64>,
}

/// The figures of one mod file: the captured name and the rows it changes.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawModFigures {
    #[serde(rename = "file")]
    _file: String,
    stocks_by_trade: RawModStocks,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawModStocks {
    supplies_bps: BTreeMap<String, u64>,
    finished_bps: BTreeMap<String, u64>,
}

/// The game's stocks with the figures of a player's mods in place of its own, trade by trade.
///
/// # Errors
/// `Profile("mod_figures")` where the game gives its trades no stocks to change, or a row it does not have.
fn with_mod_stocks(
    raw: Option<RawStocksByTrade>,
    mods: Vec<RawModFigures>,
) -> Result<Option<RawStocksByTrade>, Error> {
    let refused = || Error::Profile("mod_figures".to_owned());
    let Some(mut stocks) = raw else {
        return if mods.is_empty() {
            Ok(None)
        } else {
            Err(refused())
        };
    };
    for file in mods {
        let changes = file.stocks_by_trade;
        for (rows, changed) in [
            (&mut stocks.supplies_bps, changes.supplies_bps),
            (&mut stocks.finished_bps, changes.finished_bps),
        ] {
            for (trade, bps) in changed {
                *rows.get_mut(&trade).ok_or_else(refused)? = bps;
            }
        }
    }
    Ok(Some(stocks))
}

/// One of the two rows of `[stocks_by_trade]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum StockTable {
    Supplies,
    Finished,
}

impl StockTable {
    /// The row's name in the table.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Self::Supplies => "supplies_bps",
            Self::Finished => "finished_bps",
        }
    }

    /// The least a trade may keep: one period of its supplies, and something of what it makes.
    const fn least(self) -> u64 {
        match self {
            Self::Supplies => 10_000,
            Self::Finished => 1,
        }
    }

    /// The trades that have a figure in this row: all but distribution, and the makers of a stored good.
    fn trades(self, trades: TradeSet) -> Vec<EconomicFunction> {
        match self {
            Self::Supplies => trades
                .functions()
                .iter()
                .copied()
                .filter(|trade| *trade != EconomicFunction::DistributionTransport)
                .collect(),
            Self::Finished => MAKERS_OF_STORED_GOODS.to_vec(),
        }
    }
}

/// Why a figure of a player's mod is refused, in the words the player reads; `None` for a good one.
pub(crate) fn refused_stock(table: StockTable, trade: &str, bps: u64) -> Option<String> {
    let trades = TradeSet::Twelve;
    let row = table.key();
    let of = table.trades(trades);
    if !trades
        .from_source_key(trade)
        .is_some_and(|trade| of.contains(&trade))
    {
        return Some(format!("{row} has no trade {trade}"));
    }
    let least = table.least();
    (!(least..=MOST_STOCK_BPS).contains(&bps)).then(|| {
        format!("{row}.{trade} is {bps}, and a trade keeps from {least} to {MOST_STOCK_BPS}")
    })
}

/// The most a trade may keep of a good, in basis points of a period: a year.
const MOST_STOCK_BPS: u64 = 130_000;

/// The stocks each trade keeps: admitted under schema 8 only and `Derived`, with a figure of supplies for every
/// trade but distribution, one period at the least, and a figure of finished goods for the trades that make a
/// stored good and no other.
///
/// # Errors
/// `Profile("stocks_by_trade")` for a trade or a good missing, unknown or out of place, or a figure out of its bounds;
/// `Evidence` for a table that is not `Derived`.
fn stocks(
    (raw, mods): (Option<RawStocksByTrade>, Vec<RawModFigures>),
    trades: TradeSet,
    goods: &BTreeMap<String, GameCommodity>,
) -> Result<Option<GameStocksByTrade>, Error> {
    let refused = || Error::Profile("stocks_by_trade".to_owned());
    let Some(raw) = with_mod_stocks(raw, mods)? else {
        return Ok(None);
    };
    if trades != TradeSet::Twelve {
        return Err(refused());
    }
    if raw.evidence_class != "Derived" {
        return Err(Error::Evidence);
    }
    let read = |rows: &BTreeMap<String, u64>, table: StockTable| {
        let of = table.trades(trades);
        let mut read = BTreeMap::new();
        for (key, bps) in rows {
            let trade = trades
                .from_source_key(key)
                .filter(|trade| of.contains(trade))
                .ok_or_else(refused)?;
            if !(table.least()..=MOST_STOCK_BPS).contains(bps) {
                return Err(refused());
            }
            read.insert(trade, *bps);
        }
        if read.len() == of.len() {
            Ok(read)
        } else {
            Err(refused())
        }
    };
    // A good with a figure of its own: one that keeps and is bought, and one period of it at the least.
    let bought = |key: &String| goods.get(key).is_some_and(|good| good.cargo.is_some());
    let range = StockTable::Supplies.least()..=MOST_STOCK_BPS;
    if !raw
        .supplies_of_bps
        .iter()
        .all(|(key, bps)| bought(key) && range.contains(bps))
    {
        return Err(refused());
    }
    Ok(Some(GameStocksByTrade {
        supplies_of_bps: raw.supplies_of_bps,
        supplies_bps: read(&raw.supplies_bps, StockTable::Supplies)?,
        finished_bps: read(&raw.finished_bps, StockTable::Finished)?,
    }))
}

/// The trades whose product is stored: every maker of a good, machines among them.
const MAKERS_OF_STORED_GOODS: [EconomicFunction; 12] = [
    EconomicFunction::Food,
    EconomicFunction::Extraction,
    EconomicFunction::Manufacturing,
    EconomicFunction::ConsumerGoods,
    EconomicFunction::Copper,
    EconomicFunction::Chips,
    EconomicFunction::IronOre,
    EconomicFunction::Steel,
    EconomicFunction::Lithium,
    EconomicFunction::Cobalt,
    EconomicFunction::Cars,
    EconomicFunction::CapitalGoods,
];

/// The most makers a process may be given a way to.
const MOST_EQUIPMENT_WAYS: u8 = 8;

/// The makers a home process gets a way to: admitted under schema 8 only, from 2 to 8.
fn equipment_ways(raw: Option<RawEquipmentWays>, trades: TradeSet) -> Result<Option<u8>, Error> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    if trades != TradeSet::Twelve || !(2..=MOST_EQUIPMENT_WAYS).contains(&raw.makers) {
        return Err(Error::Profile("equipment_ways".to_owned()));
    }
    Ok(Some(raw.makers))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawEquipment {
    batches_per_unit_per_period: Option<u64>,
    service_batches_per_unit: Option<u64>,
    installation_hours_per_unit: u64,
    installation_inputs: BTreeMap<String, u64>,
    installation_workforce_hours_bps: u16,
    expansion_earnings_fraction_bps: u16,
    opening_remaining_service_bps: Option<[u16; 4]>,
    workers_per_machine: Option<BTreeMap<String, u64>>,
    life_periods_per_year: Option<u64>,
    class_lives: Option<BTreeMap<String, RawClassLife>>,
}

/// A trade's machine life (ADR371): an asset class of Rev. Proc. 87-56 and its class life in whole years.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawClassLife {
    asset_class: String,
    class_life_years: u64,
}

/// The longest class life admitted, in years: Rev. Proc. 87-56's longest class lives are 50 years.
const LONGEST_CLASS_LIFE_YEARS: u64 = 50;
/// The four-week periods of a year (ADR257): 13.
const PERIODS_PER_YEAR: u64 = 13;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawMarkets {
    foreign_procurement_bps: Option<u16>,
    import_bps: Option<BTreeMap<String, u16>>,
    #[serde(default)]
    import_origins: BTreeMap<String, BTreeMap<String, u16>>,
    place_services: Option<Vec<String>>,
    crossing_services: Option<Vec<String>>,
    country_services: Option<Vec<String>>,
    journey_timing: String,
    service_reach: String,
    paying_order: Option<Vec<String>>,
}

/// Read the text under its size bound (E4): the schema is known only once the text is parsed, so a
/// text above the older bound is parsed and refused as `Bounds` unless it is schema 8 or later. Then the figures that
/// stand alone are checked, and the rebuilt opening's raw keys come out of it beside the policy's trades.
fn read_raw(source: &str) -> Result<(RawPolicy, RawKeys, TradeSet), Error> {
    if source.len() > MAX_POLICY_BYTES_SCHEMA_8 {
        return Err(Error::Bounds);
    }
    let large = source.len() > MAX_POLICY_BYTES;
    let mut raw: RawPolicy =
        toml::from_str(source).map_err(|_| if large { Error::Bounds } else { Error::Syntax })?;
    if large && raw.schema_version < 8 {
        return Err(Error::Bounds);
    }
    validate_globals(&raw)?;
    let (keys, trades) = (raw_keys(&mut raw), trade_set(raw.schema_version));
    Ok((raw, keys, trades))
}

/// Twelve trades from policy schema 8, ten before.
const fn trade_set(schema_version: u16) -> TradeSet {
    if schema_version >= 8 {
        TradeSet::Twelve
    } else {
        TradeSet::Ten
    }
}

pub(super) fn parse(source: &str) -> Result<NationalGamePolicy, Error> {
    let (mut raw, raw_keys, trades) = read_raw(source)?;
    let (household_support_claimant, city_pd) = agencies(&mut raw)?;
    let (wages, freight) = (wages(&raw, trades)?, freight(&raw, trades)?);
    let (county_review, county_government) = county_and_aid(&mut raw)?;
    let (homes, nations, street) = people_layers(&mut raw)?;
    let (households, growth) = (households(&raw.households, trades)?, growth(&mut raw)?);
    let (hours, time, surveys) = (work_time(&raw), raw.household_time, raw.unpaid_work);
    let mut commodities = commodities(raw.commodity, trades)?;
    let crossing_services = crossing_services(&mut raw.markets, trades, &commodities)?;
    let recipes = recipes(raw.process, &commodities, trades)?;
    let household_needs = needs(raw.household_needs, &commodities)?;
    let profile = |key: &str, raw| profile(key, raw, trades, &commodities, &crossing_services);
    let counterparts = counterparts(raw.counterpart, profile)?;
    let dependency = profile("dependency", raw.dependency)?;
    let keys = builder_keys::admit(
        raw_keys,
        trades,
        &mut commodities,
        &household_needs,
        raw.markets.paying_order.as_deref(),
    )?;
    let markets = markets(
        &raw.markets,
        trades,
        &commodities,
        &household_needs,
        &crossing_services,
    )?;
    let digests = source_digests(source, raw.companies.as_ref())?;
    Ok(NationalGamePolicy {
        companies: companies(raw.companies)?,
        grain: grain(&raw.grain)?,
        source_digest: digests.0,
        grain_identity_policy_digest: digests.1,
        period_days: raw.period_days,
        work_hours_per_person: raw.work_hours_per_person,
        trades,
        wages,
        opening_pantry_periods: raw.opening_pantry_periods,
        opening_input_periods: raw.opening_input_periods,
        working_capital_periods: raw.working_capital_periods,
        retailer_buffer_periods: raw.retailer_buffer_periods,
        resource_reserve_output_periods: raw.resource_reserve_output_periods,
        handling_hours_per_unit: raw.handling_hours_per_unit,
        missing_peer_weight_per_establishment: raw.missing_peer_weight_per_establishment,
        household_enterprise_function: EconomicFunction::HouseholdServices,
        aid: raw.aid,
        household_support_claimant,
        city_pd,
        forces: RawForce::admit_both(raw.state_police, raw.federal_force)?,
        county_review,
        county_government,
        homes,
        nations,
        street,
        organizer: raw.organizer,
        financial: financial(raw.financial)?,
        households,
        household_time: household_time(time, hours, &household_needs, surveys, &counterparts)?,
        household_lifecycle: admit_optional(raw.household_lifecycle, RawHouseholdLifecycle::admit)?,
        markets,
        stocks_by_trade: stocks((raw.stocks_by_trade, raw.mod_figures), trades, &commodities)?,
        equipment: equipment(raw.equipment, &commodities, trades)?,
        commodities,
        missing_goods: missing_goods(raw.missing_goods, trades, &recipes)?,
        recipes,
        periphery_technique: periphery_technique(raw.abroad.as_mut(), &household_needs)?,
        household_needs,
        household_wants: keys.wants,
        fund: keys.fund,
        programs: keys.programs,
        luxury_scales: keys.luxury_scales,
        place_services: keys.place_services,
        crossing_services,
        country_services: keys.country_services,
        place_grants: keys.place_grants,
        opening_custom: keys.opening_custom,
        equipment_ways: equipment_ways(raw.equipment_ways.take(), trades)?,
        class_hypergraph: raw.class_hypergraph.is_some_and(|table| table.enabled),
        abroad_owning_class: raw.abroad.as_ref().is_some_and(|table| table.owning_class),
        abroad_ownership: abroad_ownership(raw.abroad.as_mut(), trades)?,
        abroad_politics: abroad_politics(raw.abroad.as_mut(), raw.pace.as_ref())?,
        member_hours: member_hours(raw.pace.as_ref())?,
        site_turns: site_turns(raw.pace, trades)?,
        land: admit_optional(raw.land, RawLand::admit)?,
        prisons: raw.prisons.take().map(prisons).transpose()?,
        abroad_operating_income_tax_bps: abroad_tax(raw.abroad.as_mut())?,
        credit: admit_credit(raw.credit)?,
        freight,
        economy_adjustment: economy_adjustment(raw.economy_adjustment.as_ref(), trades)?,
        mechanization: mechanization(raw.mechanization.take(), raw.economy_adjustment.as_ref())?,
        value_accounts: value_accounts(raw.value_accounts.take(), trades)?,
        pay_by_trade: pay_by_trade(raw.pay_by_trade.take(), trades)?,
        growth,
        pay_fight_weighings: pay_fight_weighings(raw.economy_adjustment.as_ref()),
        member_dues_bps: member_dues_bps(raw.economy_adjustment.as_ref()),
        map_basis: keys.map_basis,
        counterparts,
        dependency,
    })
}

/// The hours of members that the programs they can be sent to take, and the most one household is asked for.
fn member_hours(pace: Option<&RawPace>) -> Result<GameMemberHours, Error> {
    let hours = hours_of_a_household;
    Ok(GameMemberHours {
        care: hours("care_hours_per_household", pace, |pace| {
            pace.care_hours_per_household.as_ref()
        })?,
        most: hours("member_hours_most", pace, |pace| {
            pace.member_hours_most.as_ref()
        })?,
    })
}

/// The hours of one household that a tuned number names, no more than a period has; none where nothing is said of it.
fn hours_of_a_household(
    key: &str,
    pace: Option<&RawPace>,
    row: fn(&RawPace) -> Option<&RawTuned>,
) -> Result<u64, Error> {
    let Some(row) = pace.and_then(row) else {
        return Ok(0);
    };
    let hours = row.read(key)?;
    if !(1..=672).contains(&hours) {
        return Err(Error::Profile(format!("pace.{key}")));
    }
    Ok(hours.into())
}

/// The days of a period and the hours a person works in it.
const fn work_time(raw: &RawPolicy) -> (u64, u64) {
    (raw.period_days, raw.work_hours_per_person)
}

/// Who asks for a household's relief, and the city's police.
fn agencies(
    raw: &mut RawPolicy,
) -> Result<
    (
        Option<GameHouseholdSupportClaimant>,
        Option<GameCityPdPolicy>,
    ),
    Error,
> {
    Ok((
        admit_optional(
            raw.household_support_claimant.take(),
            RawHouseholdSupportClaimant::admit,
        )?,
        admit_optional(raw.city_pd.take(), RawCityPd::admit)?,
    ))
}

/// The homes, the nations and the street economy of the county's people.
type PeopleLayers = (
    Option<GameHomesPolicy>,
    Option<GameNationsPolicy>,
    Option<GameStreetPolicy>,
);

/// The county's homes (ADR430) and its nations (ADR480), read by the class layer's graph and paid in the adjusted
/// economy, so refused without either; and its street economy (ADR490), which reads what tenants pay in rent, so
/// refused without homes.
fn people_layers(raw: &mut RawPolicy) -> Result<PeopleLayers, Error> {
    let homes = admit_optional(raw.homes.take(), RawHomes::admit)?;
    let nations = admit_optional(raw.nations.take(), |table| table.admit(raw.pace.as_ref()))?;
    let classes = raw
        .class_hypergraph
        .as_ref()
        .is_some_and(|table| table.enabled);
    let adjusted = raw
        .economy_adjustment
        .as_ref()
        .is_some_and(|table| table.enabled);
    if !(classes && adjusted) {
        for (asked, table) in [(homes.is_some(), "homes"), (nations.is_some(), "nations")] {
            if asked {
                return Err(Error::Profile(table.into()));
            }
        }
    }
    let street = admit_optional(raw.street.take(), RawStreet::admit)?;
    if street.is_some() && homes.is_none() {
        return Err(Error::Profile("street".into()));
    }
    Ok((homes, nations, street))
}

/// Admits an optional table: absent stays absent, present must admit.
fn admit_optional<R, T>(
    raw: Option<R>,
    admit: impl FnOnce(R) -> Result<T, Error>,
) -> Result<Option<T>, Error> {
    raw.map(admit).transpose()
}

/// K1: the crossing services, admitted before the shares that name them.
fn crossing_services(
    markets: &mut RawMarkets,
    trades: TradeSet,
    goods: &BTreeMap<String, GameCommodity>,
) -> Result<Vec<String>, Error> {
    builder_keys::service_list(
        markets.crossing_services.take(),
        trades == TradeSet::Twelve,
        goods,
        &[],
        "crossing_services",
    )
}

/// The grain identity's policy digest: the company table's inherited one, else the text's own.
fn grain_identity_digest(
    companies: Option<&RawCompanies>,
    source_digest: [u8; 32],
) -> Result<[u8; 32], Error> {
    let digest = companies.map_or(source_digest, |c| c.inherited_grain_policy_sha256);
    if digest == [0; 32] {
        return Err(Error::Shape);
    }
    Ok(digest)
}

/// The handling figures as written, by commodity key.
fn handling_rows(commodities: &BTreeMap<String, RawCommodity>) -> RawHandling {
    commodities
        .iter()
        .map(|(key, c)| (key.clone(), (c.handling_hours, c.handling_units)))
        .collect()
}

/// Take the rebuilt opening's raw keys out of the policy.
fn raw_keys(raw: &mut RawPolicy) -> RawKeys {
    RawKeys {
        handling: handling_rows(&raw.commodity),
        wants: raw.household_wants.take(),
        fund: raw.fund.take(),
        programs: raw.programs.take(),
        nations: (
            raw.nations.is_some(),
            raw.nations.as_ref().is_some_and(RawNations::has_council),
        ),
        luxury_scale: raw.luxury_scale.take(),
        basis: raw.grain.basis.take(),
        place_services: raw.markets.place_services.take(),
        country_services: raw.markets.country_services.take(),
        place_grants: raw.place_grants.take(),
        opening_custom: raw.opening_custom.take(),
    }
}

/// Admit the optional company policy.
fn companies(companies: Option<RawCompanies>) -> Result<Option<CompanyPolicy>, Error> {
    companies
        .map(|c| {
            let mut terms = CompanyPolicy::try_new(
                c.opening_employment_bps,
                c.opening_treasury_bps,
                CompanyPortfolioPolicy {
                    money_cost_ppm: c.money_cost_ppm,
                },
            )?;
            terms.experiment = c
                .experiment_controller_count
                .map(|n| {
                    ExperimentalPopulation::from_count(n).ok_or(CompanyCaptureError::InvalidTargets)
                })
                .transpose()?;
            Ok::<_, CompanyCaptureError>(terms)
        })
        .transpose()
        .map_err(|_| Error::Shape)
}

/// The `[county_review]` table admitted, checked against the organizer's hearing where it is written.
fn county_review(
    raw: Option<RawCountyReview>,
    organizer: &GameOrganizerPolicy,
) -> Result<Option<GameCountyReviewPolicy>, Error> {
    let terms = raw.map(RawCountyReview::admit).transpose()?;
    if let Some(terms) = &terms {
        validate_county_review(terms, organizer)?;
    }
    Ok(terms)
}

/// The review's county and its two body labels repeat the hearing's and the local partner's; the
/// capture reads the names from those, so a table that disagrees with them is refused here.
/// The organizer's, the county review's and the aid's terms checked; the county review's admitted.
/// The county review's terms and the county's government, which counts the review's roster; the organizer's and
/// the aid's terms checked on the way.
fn county_and_aid(
    raw: &mut RawPolicy,
) -> Result<
    (
        Option<GameCountyReviewPolicy>,
        Option<GameCountyGovernmentPolicy>,
    ),
    Error,
> {
    validate_organizer(&raw.organizer)?;
    let terms = county_review(raw.county_review.take(), &raw.organizer)?;
    validate_aid(&raw.aid)?;
    let government = county_government(
        raw.county_government.take(),
        raw.schema_version,
        terms.as_ref(),
    )?;
    // The neighbourhood's district is one of the body's seats (ADR364 R4).
    let district = raw
        .organizer
        .agitation
        .as_ref()
        .and_then(|agitation| agitation.neighbourhood_district);
    if let (Some(district), Some(government)) = (district, &government) {
        if !(1..=government.terms.seats).contains(&district) {
            return Err(Error::Profile("agitation terms".into()));
        }
    }
    Ok((terms, government))
}

/// The digest of the policy's text, and the digest its geographic identity is kept under.
fn source_digests(
    source: &str,
    companies: Option<&RawCompanies>,
) -> Result<([u8; 32], [u8; 32]), Error> {
    let source_digest = content_digest::sha256_of(source.as_bytes());
    Ok((
        source_digest,
        grain_identity_digest(companies, source_digest)?,
    ))
}

fn validate_county_review(
    terms: &GameCountyReviewPolicy,
    organizer: &GameOrganizerPolicy,
) -> Result<(), Error> {
    let hearing = organizer
        .hearing
        .as_ref()
        .ok_or_else(|| Error::Profile("county review needs the relief hearing".into()))?;
    if hearing.county_geoid != terms.county.as_str()
        || hearing.claimant_label != terms.claimants_body_label
        || organizer.local_partner_label != terms.aid_body_label
    {
        return Err(Error::Profile(
            "county review names differ from the hearing's".into(),
        ));
    }
    Ok(())
}

fn validate_organizer(organizer: &GameOrganizerPolicy) -> Result<(), Error> {
    if organizer.organization.as_ref().is_some_and(|terms| {
        terms.evidence_class != "Designed"
            || !(1..=organizer.contributor_hours_cap).contains(&terms.member_assignment_hours)
            || !(1..=organizer.contributor_hours_cap).contains(&terms.struggle_hours_per_item)
            || terms.split_threshold == 0
            // Members' contact hours (ADR363 R2): both written or neither, a household's within the cap.
            || (terms.member_contact_hours == 0) != (terms.member_contact_cost_hours == 0)
            || terms.member_contact_hours > organizer.contributor_hours_cap
    }) {
        return Err(Error::Profile("organization terms".into()));
    }
    if organizer.agitation.as_ref().is_some_and(|terms| {
        terms.evidence_class != "Designed"
            || terms.cells().is_none()
            || !(1..=organizer.contributor_hours_cap).contains(&terms.agitation_hours)
            || terms.neighbourhood_district == Some(0)
    }) {
        return Err(Error::Profile("agitation terms".into()));
    }
    if let Some(hearing) = &organizer.hearing {
        if hearing.evidence_class != "Designed"
            || babylon_kernel::geography::CountyGeoid::try_from(hearing.county_geoid.as_str())
                .is_err()
            || hearing.period == 0
            || hearing.period.checked_add(1) != Some(hearing.review_period)
            || !(1..=organizer.contributor_hours_cap).contains(&hearing.attendance_hours)
            || [
                &hearing.claimant_label,
                &hearing.claimant_claim,
                &hearing.partner_claim,
            ]
            .iter()
            .any(|text| text.trim().is_empty() || text.len() > 128 || text.contains('\0'))
        {
            return Err(Error::Profile("Wayne relief hearing terms".into()));
        }
    }
    if organizer.collection_maximum_cash_micros <= 0
        || organizer.collection_initial_cash_micros <= 0
        || organizer.collection_initial_cash_micros > organizer.collection_maximum_cash_micros
        || organizer.collection_protected_cash_floor_micros < 0
        || organizer
            .collection_maximum_cash_micros
            .checked_add(organizer.collection_protected_cash_floor_micros)
            .is_none()
        || organizer.collection_hours == 0
        || organizer.collection_hours > organizer.contributor_hours_cap
        || organizer.evidence_class != "Designed"
        || [
            &organizer.organization_label,
            &organizer.workplace_partner_label,
            &organizer.neighborhood_partner_label,
            &organizer.local_partner_label,
            &organizer.remote_partner_label,
        ]
        .iter()
        .any(|label| label.is_empty() || label.len() > 128 || label.contains('\0'))
        || [
            organizer.contributor_hours_cap,
            organizer.inquiry_hours,
            organizer.contact_hours,
            organizer.partner_response_hours,
            organizer.aid_coordination_hours,
            organizer.initial_agreement_through_period,
            organizer.contact_renewal_periods,
        ]
        .iter()
        .any(|n| !(1..=224).contains(n))
        || organizer
            .contact_hours
            .checked_add(organizer.partner_response_hours)
            .is_none_or(|hours| hours > organizer.contributor_hours_cap)
    {
        return Err(Error::Shape);
    }

    Ok(())
}

fn validate_aid(aid: &GameAidPolicy) -> Result<(), Error> {
    let actors = [
        aid.donor_actor,
        aid.local_recipient_actor,
        aid.remote_recipient_actor,
    ];
    let contributors = [
        aid.donor_contributor_id,
        aid.local_recipient_contributor_id,
        aid.remote_recipient_contributor_id,
    ];
    if aid.evidence_class != "Designed"
        || actors.contains(&0)
        || contributors.contains(&0)
        || actors.into_iter().collect::<BTreeSet<_>>().len() != 3
        || contributors.into_iter().collect::<BTreeSet<_>>().len() != 3
        || aid.organization_opening_cash_micros <= 0
        || aid.maximum_cash_micros <= 0
        || aid.maximum_cash_micros > 1_450_000_000
        || aid.initial_cash_micros < 0
        || aid.initial_cash_micros > aid.maximum_cash_micros
        || aid.initial_food_quantity > aid.maximum_quantity
        || (aid.initial_food_quantity == 0 && aid.initial_cash_micros == 0)
        || aid.fulfillment_hours_per_unit == 0
        || !(1..=4).contains(&aid.maximum_quantity)
    {
        return Err(Error::Shape);
    }
    Ok(())
}

fn equipment(
    raw: RawEquipment,
    goods: &BTreeMap<String, GameCommodity>,
    trades: TradeSet,
) -> Result<GameEquipmentPolicy, Error> {
    let machines = machines(&raw, trades)?;
    if raw.installation_hours_per_unit == 0
        || !(1..=10_000).contains(&raw.installation_workforce_hours_bps)
        || raw.expansion_earnings_fraction_bps > 10_000
        || raw.installation_inputs.is_empty()
        || raw.installation_inputs.iter().any(|(key, quantity)| {
            *quantity == 0
                || goods.get(key).is_none_or(|g| {
                    !matches!(g.kind, CommodityKind::Storable { .. }) || g.price.is_none()
                })
        })
    {
        return Err(Error::Profile("equipment policy".to_owned()));
    }
    Ok(GameEquipmentPolicy {
        machines,
        installation_hours_per_unit: raw.installation_hours_per_unit,
        installation_inputs: raw.installation_inputs,
        installation_workforce_hours_bps: raw.installation_workforce_hours_bps,
        expansion_earnings_fraction_bps: raw.expansion_earnings_fraction_bps,
    })
}

/// The machines' keys of the scenario's schema: three batch keys, or workers a machine and each trade's class
/// life.
fn machines(raw: &RawEquipment, trades: TradeSet) -> Result<GameMachines, Error> {
    let fail = || Error::Profile("equipment policy".to_owned());
    match (
        trades,
        raw.batches_per_unit_per_period,
        raw.service_batches_per_unit,
        raw.opening_remaining_service_bps,
        &raw.workers_per_machine,
        &raw.class_lives,
    ) {
        (TradeSet::Ten, Some(batches), Some(service), Some(remaining), None, None)
            if raw.life_periods_per_year.is_none() =>
        {
            if batches == 0 || service == 0 || remaining.iter().any(|n| !(1..=10_000).contains(n)) {
                return Err(fail());
            }
            Ok(GameMachines::Batches {
                batches_per_unit_per_period: batches,
                service_batches_per_unit: service,
                opening_remaining_service_bps: remaining,
            })
        }
        (TradeSet::Twelve, None, None, None, Some(rows), Some(lives)) => {
            let workers_per_machine = workers(rows, trades)?;
            let life_periods = class_lives(lives, raw.life_periods_per_year, trades)?;
            if !life_periods.keys().eq(workers_per_machine.keys()) {
                return Err(Error::Profile("class_lives".to_owned()));
            }
            Ok(GameMachines::Workers {
                workers_per_machine,
                life_periods,
            })
        }
        _ => Err(Error::Shape),
    }
}

/// Workers a machine, by every trade but distribution.
fn workers(
    rows: &BTreeMap<String, u64>,
    trades: TradeSet,
) -> Result<BTreeMap<EconomicFunction, u64>, Error> {
    let fail = || Error::Profile("workers_per_machine".to_owned());
    let mut workers = BTreeMap::new();
    for (key, count) in rows {
        let function = trades
            .from_source_key(key)
            .filter(|f| *f != EconomicFunction::DistributionTransport)
            .ok_or_else(fail)?;
        if *count == 0 {
            return Err(fail());
        }
        workers.insert(function, *count);
    }
    if workers.len() + 1 != trades.functions().len() {
        return Err(fail());
    }
    Ok(workers)
}

/// Each trade's machine life in periods (ADR371): its class life in years, from 1 to 50, times the 13 periods of a
/// year, which the scenario states. An asset class reads as digits, a point and digits, such as `57.0`.
fn class_lives(
    rows: &BTreeMap<String, RawClassLife>,
    per_year: Option<u64>,
    trades: TradeSet,
) -> Result<BTreeMap<EconomicFunction, u64>, Error> {
    let fail = || Error::Profile("class_lives".to_owned());
    if per_year != Some(PERIODS_PER_YEAR) {
        return Err(Error::Profile("life_periods_per_year".to_owned()));
    }
    let mut lives = BTreeMap::new();
    for (key, row) in rows {
        let function = trades.from_source_key(key).ok_or_else(fail)?;
        let class = row.asset_class.split_once('.');
        let numeric = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
        if !class.is_some_and(|(whole, part)| numeric(whole) && numeric(part))
            || !(1..=LONGEST_CLASS_LIFE_YEARS).contains(&row.class_life_years)
        {
            return Err(fail());
        }
        lives.insert(function, row.class_life_years * PERIODS_PER_YEAR);
    }
    Ok(lives)
}

fn financial(raw: RawFinancial) -> Result<GameFinancialPolicy, Error> {
    if [
        raw.wage_tax_bps,
        raw.operating_income_tax_bps,
        raw.private_distribution_bps,
        raw.cross_border_ownership_bps,
    ]
    .into_iter()
    .any(|n| n > 10_000)
        || raw.reserve_food_support_periods > 16
    {
        return Err(Error::Profile("financial policy".to_owned()));
    }
    Ok(GameFinancialPolicy {
        wage_tax_bps: raw.wage_tax_bps,
        operating_income_tax_bps: raw.operating_income_tax_bps,
        private_distribution_bps: raw.private_distribution_bps,
        reserve_food_support_periods: raw.reserve_food_support_periods,
        cross_border_ownership_bps: raw.cross_border_ownership_bps,
    })
}

fn household_time(
    raw: RawHouseholdTime,
    (period_days, work_hours): (u64, u64),
    needs: &[GameNeed],
    surveys: Option<RawUnpaidWork>,
    counterparts: &BTreeMap<ForeignCounterpart, GameProfile>,
) -> Result<GameHouseholdTimePolicy, Error> {
    let maximum = period_days.checked_mul(24).ok_or(Error::Arithmetic)?;
    if raw.hours_per_eligible_person < work_hours
        || raw.hours_per_eligible_person > maximum
        || [
            raw.ordinary_protected_hours_per_household,
            raw.ordinary_provisioning_hours_per_household,
            raw.collective_protected_hours_per_person,
            raw.collective_provisioning_hours_per_person,
        ]
        .into_iter()
        .any(|hours| !(1..=maximum).contains(&hours))
        || raw
            .external_eligible_persons_bps
            .is_some_and(|bps| !(1..=10_000).contains(&bps))
        || raw.unmet_hours_per_unit.is_empty()
        || raw
            .unmet_hours_per_unit
            .iter()
            .any(|(key, hours)| *hours == 0 || !needs.iter().any(|need| need.key == *key))
    {
        return Err(Error::Profile("household time policy".to_owned()));
    }
    let free = maximum - raw.hours_per_eligible_person;
    // A region with its own ages counts its own adults (ADR475), and any other the common share of its people.
    let counted = |region| match counterparts.get(&region)?.lives.as_ref() {
        Some(lives) => 10_000_u16.checked_sub(lives.ages_bps[0]),
        None => raw.external_eligible_persons_bps,
    };
    let unpaid_work = surveys
        .map(|table| unpaid_work(table, period_days, counted, free))
        .transpose()?;
    Ok(GameHouseholdTimePolicy {
        hours_per_eligible_person: raw.hours_per_eligible_person,
        ordinary_protected_hours_per_household: raw.ordinary_protected_hours_per_household,
        ordinary_provisioning_hours_per_household: raw.ordinary_provisioning_hours_per_household,
        collective_protected_hours_per_person: raw.collective_protected_hours_per_person,
        collective_provisioning_hours_per_person: raw.collective_provisioning_hours_per_person,
        external_eligible_persons_bps: raw.external_eligible_persons_bps,
        unmet_hours_per_unit: raw.unmet_hours_per_unit,
        unpaid_work,
    })
}

/// How much of each trade's hours makes value: every trade that sells, once, and never public provision, which no
/// price pays for (ADR461).
///
/// # Errors
/// `Evidence` for a table that is not `Designed`; `Profile("value_accounts")` for a trade missing, unknown or out of
/// place, or a share past the whole.
fn value_accounts(
    raw: Option<RawValueAccounts>,
    trades: TradeSet,
) -> Result<Option<GameValueAccounts>, Error> {
    let refused = || Error::Profile("value_accounts".to_owned());
    let Some(raw) = raw else {
        return Ok(None);
    };
    if raw.evidence_class != "Designed" {
        return Err(Error::Evidence);
    }
    let mut making_bps = BTreeMap::new();
    for (key, bps) in &raw.making_bps {
        let trade = trades
            .from_source_key(key)
            .filter(|trade| *trade != EconomicFunction::PublicProvisioning && *bps <= 10_000)
            .ok_or_else(refused)?;
        making_bps.insert(trade, *bps);
    }
    if making_bps.len() + 1 != trades.functions().len() {
        return Err(refused());
    }
    Ok(Some(GameValueAccounts { making_bps }))
}

/// How each trade's people are paid beside one another, lowest first (ADR425).
///
/// # Errors
/// `Evidence` for a table that is not `Derived`; `Profile("pay_by_trade")` for a trade missing or unknown, a list
/// longer than the catalog holds, a pay of nothing, or pays out of order.
fn pay_by_trade(
    raw: Option<RawPayByTrade>,
    trades: TradeSet,
) -> Result<BTreeMap<EconomicFunction, Vec<u32>>, Error> {
    let refused = || Error::Profile("pay_by_trade".to_owned());
    let Some(raw) = raw else {
        return Ok(BTreeMap::new());
    };
    if raw.evidence_class != "Derived" {
        return Err(Error::Evidence);
    }
    let mut spreads = BTreeMap::new();
    for (key, pay) in raw.cents_an_hour {
        let trade = trades.from_source_key(&key).ok_or_else(refused)?;
        if pay.is_empty() || !TradeTerms::is_a_spread(&pay) {
            return Err(refused());
        }
        spreads.insert(trade, pay);
    }
    if spreads.len() == trades.functions().len() {
        Ok(spreads)
    } else {
        Err(refused())
    }
}

/// The place a survey names when it is the country the game is played in.
const AT_HOME: &str = "united_states";

/// The surveys of unpaid work, in whole hours a period for each person the game counts as an adult (ADR461).
///
/// Abroad the game counts the share `counted` of a region's people as adults. A survey's hours are spread over those,
/// so that a region's people together give the hours its own adults give. At home the counties' people aged 16 and
/// over are counted as they are, so no share is written.
///
/// # Errors
/// `Evidence` for a table that is not `Derived`; `Profile("unpaid_work")` for a place missing, twice or unknown, a
/// figure of nothing or past the `free` hours of a period, a share out of place, or a survey not named.
fn unpaid_work(
    raw: RawUnpaidWork,
    period_days: u64,
    counted: impl Fn(ForeignCounterpart) -> Option<u16>,
    free: u64,
) -> Result<GameUnpaidWork, Error> {
    let refused = || Error::Profile("unpaid_work".to_owned());
    if raw.evidence_class != "Derived" {
        return Err(Error::Evidence);
    }
    let mut at_home = None;
    let mut abroad = BTreeMap::new();
    for survey in raw.survey {
        if [&survey.ages, &survey.years, &survey.source]
            .into_iter()
            .any(|text| text.trim().is_empty())
        {
            return Err(refused());
        }
        let hours = |adults: u16, counted: u16| {
            survey
                .minutes_per_day
                .checked_mul(period_days)
                .and_then(|minutes| minutes.checked_mul(u64::from(adults)))
                .and_then(|minutes| minutes.checked_div(60 * u64::from(counted)))
                .filter(|hours| (1..=free).contains(hours))
                .ok_or_else(refused)
        };
        let again = match (survey.place.as_str(), survey.adults_bps) {
            (AT_HOME, None) => at_home.replace(hours(1, 1)?).is_some(),
            (AT_HOME, Some(_)) => return Err(refused()),
            (place, Some(adults @ 1..=10_000)) => {
                let region = ForeignCounterpart::from_key(place).ok_or_else(refused)?;
                abroad
                    .insert(region, hours(adults, counted(region).ok_or_else(refused)?)?)
                    .is_some()
            }
            _ => return Err(refused()),
        };
        if again {
            return Err(refused());
        }
    }
    if abroad.len() != ForeignCounterpart::ALL.len() {
        return Err(refused());
    }
    Ok(GameUnpaidWork {
        at_home: at_home.ok_or_else(refused)?,
        abroad,
    })
}

fn validate_globals(raw: &RawPolicy) -> Result<(), Error> {
    let politics = |abroad: &RawAbroad| abroad.politics.is_some();
    if raw.land.is_some() && !raw.abroad.as_ref().is_some_and(politics) {
        // The farmland stands only beside the politics abroad (ADR440).
        return Err(Error::Profile("land without abroad.politics".to_owned()));
    }
    if raw.evidence_class != "Designed" {
        return Err(Error::Evidence);
    }
    if !matches!(
        (
            raw.schema_version,
            raw.companies.is_some(),
            raw.household_lifecycle.is_some(),
            raw.household_support_claimant.is_some(),
            raw.city_pd.is_some(),
            raw.county_review.is_some()
        ),
        (2, false, false, false, false, false)
            | (4, true, false, false, false, false)
            | (5, true, true, false, false, false)
            | (6, true, true, true, false, false)
            | (7 | 8, true, true, true, true, true)
    ) || raw.period_days != 28
        || !(1..=672).contains(&raw.work_hours_per_person)
        || raw.household_enterprise_function != "household_services"
        || [
            raw.opening_pantry_periods,
            raw.opening_input_periods,
            raw.working_capital_periods,
            raw.retailer_buffer_periods,
        ]
        .into_iter()
        .any(|n| !(1..=16).contains(&n))
        || raw.resource_reserve_output_periods == 0
        || raw.missing_peer_weight_per_establishment == 0
    {
        return Err(Error::Shape);
    }
    // The ages abroad: one mix for every region under schema 7 and earlier, each region's own under 8.
    if raw.household_time.external_eligible_persons_bps.is_some() == (raw.schema_version >= 8)
        || raw.household_lifecycle.as_ref().is_some_and(|life| {
            life.external_eligible_age_bps.is_some() == (raw.schema_version >= 8)
        })
    {
        return Err(Error::Shape);
    }
    // One handling figure for every good under schema 7 and earlier, one for each shop good under 8.
    match (raw.schema_version >= 8, raw.handling_hours_per_unit) {
        (false, Some(hours)) if hours > 0 => {}
        (true, None) => {}
        _ => return Err(Error::Shape),
    }
    Ok(())
}

/// The goods that schema 8 adds to the ten trades' own.
const TWELVE_GOODS: [&str; 8] = [
    "consumer_goods",
    "copper",
    "chips",
    "iron_ore",
    "steel",
    "lithium",
    "cobalt",
    "cars",
];

fn commodities(
    raw: BTreeMap<String, RawCommodity>,
    trades: TradeSet,
) -> Result<BTreeMap<String, GameCommodity>, Error> {
    let mut expected: BTreeSet<_> = [
        "food",
        "resources",
        "materials",
        "equipment",
        "utility",
        "housing",
        "household_services",
        "business_services",
        "public_provision",
        "resource_deposit",
    ]
    .into_iter()
    .collect();
    if trades == TradeSet::Twelve {
        expected.extend(TWELVE_GOODS);
        expected.insert("leisure");
    }
    if raw.keys().map(String::as_str).collect::<BTreeSet<_>>() != expected {
        return Err(Error::Shape);
    }
    let admitted: BTreeMap<String, GameCommodity> = raw
        .into_iter()
        .map(|(key, raw)| {
            let row = commodity(&key, raw)?;
            Ok((key, row))
        })
        .collect::<Result<_, Error>>()?;
    if trades == TradeSet::Twelve {
        // The goods that schema 8 adds all keep; leisure is a service of the period, of either
        // stage. No other product is tied to a stage: a scenario may place a service in either.
        let kind_of = |key: &str| admitted.get(key).map(|commodity| &commodity.kind);
        for good in TWELVE_GOODS {
            if !matches!(kind_of(good), Some(CommodityKind::Storable { .. })) {
                return Err(Error::Profile(format!("{good} must be a storable good")));
            }
        }
        if !matches!(
            kind_of("leisure"),
            Some(CommodityKind::PeriodService { .. })
        ) {
            return Err(Error::Profile("leisure must be a period service".into()));
        }
    }
    Ok(admitted)
}
fn commodity(key: &str, raw: RawCommodity) -> Result<GameCommodity, Error> {
    let fail = || Error::Commodity(key.to_owned());
    if raw.label.is_empty()
        || raw.label.len() > 256
        || raw.unit_label.is_empty()
        || raw.unit_label.len() > 128
        || raw.label.trim() != raw.label
        || raw.unit_label.trim() != raw.unit_label
        || raw.label.chars().any(char::is_control)
        || raw.unit_label.chars().any(char::is_control)
    {
        return Err(fail());
    }
    let kind = match (raw.kind.as_str(), raw.grams_per_unit) {
        ("storable", grams) if grams > 0 => CommodityKind::Storable {
            grams_per_unit: grams,
        },
        ("utility", 0) => CommodityKind::PeriodService {
            stage: ServiceStage::UtilityProvision,
        },
        ("service", 0) => CommodityKind::PeriodService {
            stage: ServiceStage::LocalServiceProvision,
        },
        _ => return Err(fail()),
    };
    let price = price(key, &raw)?;
    if (key == "resource_deposit") != price.is_none() {
        return Err(fail());
    }
    let cargo = match raw.cargo_class.as_deref() {
        None => None,
        Some(name) => Some(cargo_class(name).ok_or_else(fail)?),
    };
    if cargo.is_some() != (matches!(kind, CommodityKind::Storable { .. }) && price.is_some()) {
        return Err(fail());
    }
    let mut unit_bytes = b"NationalUnitV1\0".to_vec();
    unit_bytes.extend_from_slice(raw.unit_label.as_bytes());
    Ok(GameCommodity {
        good_id: crate::national_economy::commodity_good_id(key),
        unit_id: UnitId::from_bytes(content_digest::sha256_of(&unit_bytes)),
        label: raw.label,
        unit_label: raw.unit_label,
        kind,
        cargo,
        price,
        handling: None,
    })
}
fn price(key: &str, raw: &RawCommodity) -> Result<Option<GamePrice>, Error> {
    match (
        raw.opening_price_micros,
        raw.minimum_price_micros,
        raw.maximum_price_micros,
        raw.price_step_micros,
    ) {
        (None, None, None, None) => Ok(None),
        (Some(opening), Some(minimum), Some(maximum), Some(step))
            if minimum > 0
                && step > 0
                && opening >= minimum
                && opening <= maximum
                && maximum.checked_mul(i128::from(u16::MAX)).is_some() =>
        {
            Ok(Some(GamePrice {
                opening: Currency::from_micro_units(opening),
                minimum: Currency::from_micro_units(minimum),
                maximum: Currency::from_micro_units(maximum),
                step: Currency::from_micro_units(step),
            }))
        }
        _ => Err(Error::Commodity(key.to_owned())),
    }
}

fn recipes(
    raw: BTreeMap<String, RawRecipe>,
    goods: &BTreeMap<String, GameCommodity>,
    trades: TradeSet,
) -> Result<BTreeMap<EconomicFunction, GameRecipe>, Error> {
    // One recipe for each trade of the set but distribution.
    if raw.len() + 1 != trades.functions().len() {
        return Err(Error::Shape);
    }
    raw.into_iter()
        .map(|(key, row)| {
            let function = trades
                .from_source_key(&key)
                .ok_or_else(|| Error::Recipe(key.clone()))?;
            if function == EconomicFunction::DistributionTransport {
                return Err(Error::Recipe(key));
            }
            validate_recipe(&key, &row, goods)?;
            let margin_bps = margin(trades, function, row.margin_bps)?;
            Ok((
                function,
                GameRecipe {
                    output: row.output,
                    output_units_per_batch: row.output_units_per_batch,
                    labor_hours_per_batch: row.labor_hours_per_batch,
                    inputs: row.inputs,
                    margin_bps,
                },
            ))
        })
        .collect()
}
/// A private trade's margin over cost under schema 8; none for public provision, none before.
fn margin(
    trades: TradeSet,
    function: EconomicFunction,
    written: Option<u32>,
) -> Result<Option<u32>, Error> {
    match (trades, function, written) {
        (TradeSet::Ten, _, None)
        | (TradeSet::Twelve, EconomicFunction::PublicProvisioning, None) => Ok(None),
        (TradeSet::Twelve, EconomicFunction::PublicProvisioning, Some(_))
        | (TradeSet::Twelve, _, None)
        | (TradeSet::Ten, _, Some(_)) => Err(Error::Shape),
        (TradeSet::Twelve, _, Some(bps)) if bps > 100_000 => {
            Err(Error::Profile("margin_bps".to_owned()))
        }
        (TradeSet::Twelve, _, Some(bps)) => Ok(Some(bps)),
    }
}

fn validate_recipe(
    key: &str,
    row: &RawRecipe,
    goods: &BTreeMap<String, GameCommodity>,
) -> Result<(), Error> {
    let fail = || Error::Recipe(key.to_owned());
    let output = goods.get(&row.output).ok_or_else(fail)?;
    if row.output_units_per_batch == 0
        || row.labor_hours_per_batch == 0
        || row.inputs.is_empty()
        || row.inputs.contains_key(&row.output)
        || output.price.is_none()
    {
        return Err(fail());
    }
    let price = output.price.as_ref().ok_or_else(fail)?;
    price
        .maximum
        .micro_units()
        .checked_mul(i128::from(row.output_units_per_batch))
        .ok_or(Error::Arithmetic)?;
    for (input, coefficient) in &row.inputs {
        let input = goods.get(input).ok_or_else(fail)?;
        if *coefficient == 0 {
            return Err(fail());
        }
        if let (
            CommodityKind::PeriodService { stage: output },
            CommodityKind::PeriodService { stage: input },
        ) = (output.kind, input.kind)
        {
            if input >= output {
                return Err(fail());
            }
        }
    }
    Ok(())
}

fn needs(
    raw: Vec<RawNeed>,
    goods: &BTreeMap<String, GameCommodity>,
) -> Result<Vec<GameNeed>, Error> {
    if raw.len() != 6 {
        return Err(Error::Shape);
    }
    let mut seen = BTreeSet::new();
    let mut result = Vec::new();
    for row in raw {
        if !seen.insert(row.good.clone())
            || row.units_per_basis == 0
            || goods.get(&row.good).is_none_or(|g| g.price.is_none())
        {
            return Err(Error::HouseholdNeed(row.good));
        }
        let basis = match row.basis.as_str() {
            "persons" => HouseholdNeedBasis::Persons,
            "households" => HouseholdNeedBasis::Households,
            _ => return Err(Error::HouseholdNeed(row.good)),
        };
        result.push(GameNeed {
            key: row.good,
            basis,
            units_per_basis: row.units_per_basis,
        });
    }
    result.sort_by(|a, b| a.key.cmp(&b.key));
    Ok(result)
}
fn profile_wage(key: &str, raw: &RawProfile, trades: TradeSet) -> Result<GameProfileWage, Error> {
    let fail = || Error::Profile(key.to_owned());
    match (trades, raw.wage_micros_per_hour, raw.wage_fraction_bps) {
        (TradeSet::Ten, Some(wage), None) if wage > 0 && wage.checked_mul(672).is_some() => {
            Ok(GameProfileWage::PerHour(Currency::from_micro_units(wage)))
        }
        (TradeSet::Twelve, None, Some(bps)) if (1..=10_000).contains(&bps) => {
            Ok(GameProfileWage::FractionOfUnitedStates { bps })
        }
        // A wage key of the other schema, or the schema's own key missing, is a
        // shape fault; a present key with a bad value stays a profile fault.
        (TradeSet::Ten, None, _)
        | (TradeSet::Ten, _, Some(_))
        | (TradeSet::Twelve, _, None)
        | (TradeSet::Twelve, Some(_), _) => Err(Error::Shape),
        _ => Err(fail()),
    }
}
/// The priced storable goods: the products a share can be written for.
fn shop_goods(goods: &BTreeMap<String, GameCommodity>) -> BTreeSet<&str> {
    goods
        .iter()
        .filter(|(_, g)| matches!(g.kind, CommodityKind::Storable { .. }) && g.price.is_some())
        .map(|(key, _)| key.as_str())
        .collect()
}

/// A table of shares of exactly the shop goods and the crossing services, each at most 10,000 basis points.
fn shares(
    name: &str,
    rows: &BTreeMap<String, u16>,
    goods: &BTreeMap<String, GameCommodity>,
    crossing: &[String],
) -> Result<(), Error> {
    let mut expected = shop_goods(goods);
    expected.extend(crossing.iter().map(String::as_str));
    if rows.keys().map(String::as_str).collect::<BTreeSet<_>>() != expected
        || rows.values().any(|bps| *bps > 10_000)
    {
        return Err(Error::Profile(name.to_owned()));
    }
    Ok(())
}

fn profile(
    key: &str,
    raw: RawProfile,
    trades: TradeSet,
    goods: &BTreeMap<String, GameCommodity>,
    crossing: &[String],
) -> Result<GameProfile, Error> {
    let wage = profile_wage(key, &raw, trades)?;
    match (trades, &raw.export_bps) {
        (TradeSet::Ten, None) => {}
        (TradeSet::Twelve, Some(rows)) => shares("export_bps", rows, goods, crossing)?,
        _ => return Err(Error::Shape),
    }
    if raw.lives.is_some() != (trades == TradeSet::Twelve) {
        return Err(Error::Shape);
    }
    if !(1..=10_000).contains(&raw.participation_bps)
        || raw.opening_employment_bps > 10_000
        || raw.persons_per_household == 0
        || raw.price_scale_bps == 0
        // Under schema 8 a foreign workplace's prices follow its own wage (O5): a scale on top would
        // count the cut twice.
        || (trades == TradeSet::Twelve && raw.price_scale_bps != 10_000)
        || raw.function_weights_bps.len() != trades.functions().len()
        || raw
            .function_weights_bps
            .iter()
            .map(|n| u64::from(*n))
            .sum::<u64>()
            != 10_000
        || raw.function_weights_bps.contains(&0)
    {
        return Err(Error::Profile(key.to_owned()));
    }
    Ok(GameProfile {
        participation_bps: raw.participation_bps,
        opening_employment_bps: raw.opening_employment_bps,
        persons_per_household: raw.persons_per_household,
        wage,
        price_scale_bps: raw.price_scale_bps,
        export_bps: raw.export_bps,
        lives: raw.lives.map(|lives| lives.admit(key)).transpose()?,
        function_weights_bps: raw.function_weights_bps,
    })
}
fn counterparts(
    raw: BTreeMap<String, RawProfile>,
    profile: impl Fn(&str, RawProfile) -> Result<GameProfile, Error>,
) -> Result<BTreeMap<ForeignCounterpart, GameProfile>, Error> {
    if raw.len() != 12 {
        return Err(Error::Shape);
    }
    raw.into_iter()
        .map(|(key, row)| {
            let counterpart =
                ForeignCounterpart::from_key(&key).ok_or_else(|| Error::Profile(key.clone()))?;
            Ok((counterpart, profile(&key, row)?))
        })
        .collect()
}

fn wages(raw: &RawPolicy, trades: TradeSet) -> Result<GameWages, Error> {
    match (trades, raw.default_wage_micros_per_hour) {
        (TradeSet::Ten, Some(wage))
            if wage > 0
                && wage
                    .checked_mul(i128::from(raw.work_hours_per_person))
                    .is_some() =>
        {
            Ok(GameWages::Single(Currency::from_micro_units(wage)))
        }
        (TradeSet::Twelve, None) => Ok(GameWages::Observed),
        _ => Err(Error::Shape),
    }
}

fn households(raw: &RawHouseholds, trades: TradeSet) -> Result<GameHouseholdPolicy, Error> {
    if !(1..=10_000).contains(&raw.private_owner_households_bps) {
        return Err(Error::Profile("private owner household fraction".into()));
    }
    let next_forty_households_bps = match (trades, raw.next_forty_households_bps) {
        (TradeSet::Ten, None) => None,
        (TradeSet::Twelve, Some(bps)) => {
            // The bottom half must exist.
            if !(1..=10_000).contains(&bps)
                || u32::from(raw.private_owner_households_bps) + u32::from(bps) >= 10_000
            {
                return Err(Error::Profile("household bands need a bottom half".into()));
            }
            Some(bps)
        }
        _ => return Err(Error::Shape),
    };
    Ok(GameHouseholdPolicy {
        private_owner_households_bps: raw.private_owner_households_bps,
        next_forty_households_bps,
    })
}

/// The order of paying: each name a priced product once; every storable household need, and only
/// then the services, with utility before every local service.
fn paying_order(
    order: &[String],
    goods: &BTreeMap<String, GameCommodity>,
    needs: &[GameNeed],
) -> Result<(), Error> {
    let fail = || Error::Profile("paying order".to_owned());
    let mut seen = BTreeSet::new();
    let mut first_service = None;
    let mut utility = None;
    let mut first_local_service = None;
    for (index, key) in order.iter().enumerate() {
        let good = goods.get(key).ok_or_else(fail)?;
        if good.price.is_none() || !seen.insert(key.as_str()) {
            return Err(fail());
        }
        match good.kind {
            CommodityKind::Storable { .. } => {}
            CommodityKind::PeriodService { stage } => {
                first_service.get_or_insert(index);
                if stage == ServiceStage::UtilityProvision {
                    utility = Some(index);
                } else {
                    first_local_service.get_or_insert(index);
                }
            }
        }
    }
    for need in needs {
        let good = goods.get(&need.key).ok_or_else(fail)?;
        if matches!(good.kind, CommodityKind::Storable { .. }) {
            let at = order
                .iter()
                .position(|key| *key == need.key)
                .ok_or_else(fail)?;
            if first_service.is_some_and(|service| at > service) {
                return Err(fail());
            }
        }
    }
    if let (Some(utility), Some(local)) = (utility, first_local_service) {
        if utility > local {
            return Err(fail());
        }
    }
    Ok(())
}

/// The regions a home buyer takes a stored good from, each at its part of what comes from abroad
/// (`[markets.import_origins]`): the parts of a good add up to the whole. A good left out is taken from the one region
/// its buyer's rotation gives.
///
/// # Errors
/// `Profile("import_origins")` for a good that isn't bought abroad, a region with no name or no part, or parts that
/// don't add up.
fn import_origins(
    raw: &BTreeMap<String, BTreeMap<String, u16>>,
    imported: &BTreeMap<String, u16>,
    goods: &BTreeMap<String, GameCommodity>,
) -> Result<BTreeMap<String, BTreeMap<ForeignCounterpart, u16>>, Error> {
    let refused = || Error::Profile("import_origins".to_owned());
    raw.iter()
        .map(|(good, rows)| {
            let stored = goods.get(good).is_some_and(|good| good.cargo.is_some());
            let whole: u32 = rows.values().copied().map(u32::from).sum();
            if !stored || !imported.contains_key(good) || whole != 10_000 {
                return Err(refused());
            }
            let parts = rows
                .iter()
                .map(|(region, bps)| {
                    ForeignCounterpart::from_key(region)
                        .filter(|_| *bps > 0)
                        .map(|region| (region, *bps))
                        .ok_or_else(refused)
                })
                .collect::<Result<_, _>>()?;
            Ok((good.clone(), parts))
        })
        .collect()
}

fn markets(
    raw: &RawMarkets,
    trades: TradeSet,
    goods: &BTreeMap<String, GameCommodity>,
    needs: &[GameNeed],
    crossing: &[String],
) -> Result<GameMarketPolicy, Error> {
    let paying_order = match (trades, &raw.paying_order) {
        (TradeSet::Ten, None) => None,
        (TradeSet::Twelve, Some(order)) => {
            paying_order(order, goods, needs)?;
            Some(order.clone())
        }
        _ => return Err(Error::Shape),
    };
    let procurement = match (trades, raw.foreign_procurement_bps, &raw.import_bps) {
        (TradeSet::Ten, Some(bps), None) if raw.import_origins.is_empty() => {
            if bps > 10_000 {
                return Err(Error::Profile("market scope".to_owned()));
            }
            GameProcurement::Single(bps)
        }
        (TradeSet::Twelve, None, Some(rows)) => {
            shares("import_bps", rows, goods, crossing)?;
            GameProcurement::ByProduct {
                import_bps: rows.clone(),
                origins: import_origins(&raw.import_origins, rows, goods)?,
            }
        }
        _ => return Err(Error::Shape),
    };
    if raw.journey_timing != "slowest_profile"
        || raw.service_reach != "same_state_or_own_counterpart"
    {
        return Err(Error::Profile("market scope".to_owned()));
    }
    Ok(GameMarketPolicy {
        procurement,
        paying_order,
        journey_timing: GameJourneyTiming::SlowestProfile,
        service_reach: GameServiceReach::SameStateOrOwnCounterpart,
    })
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGrain {
    evidence_class: String,
    generation: String,
    protected_counties: Vec<String>,
    hub_selection: String,
    access_capacity: String,
    capacity_refinement: String,
    basis: Option<RawMapBasis>,
    commutes: Option<NationalCommutePolicy>,
}
fn grain(raw: &RawGrain) -> Result<NationalGrainPolicy, Error> {
    use babylon_kernel::geography::CountyGeoid;
    let generation = match raw.generation.as_str() {
        "state_faf_reserve_positions" => NationalGrainGeneration::StateFafReservePositions,
        "state_faf_regions" => NationalGrainGeneration::StateFafRegions,
        _ => return Err(Error::Grain(NationalGrainError::UnsupportedGeneration)),
    };
    // A commute joins two regions, so it needs regions that are not split.
    if raw.commutes.is_some_and(|commutes| commutes.kept == 0)
        || (raw.commutes.is_some() && generation != NationalGrainGeneration::StateFafRegions)
    {
        return Err(Error::Profile("national commutes".into()));
    }
    if raw.evidence_class != "Designed"
        || raw.hub_selection != "largest_observed_population_then_geoid"
        || raw.access_capacity != "captured_hub_lane"
        || raw.capacity_refinement != "essential_food_lower_bound_first_fit"
    {
        return Err(Error::Profile("national grain".into()));
    }
    let protected_counties: BTreeSet<_> = raw
        .protected_counties
        .iter()
        .map(|c| CountyGeoid::try_from(c.as_str()).map_err(|_| Error::Location))
        .collect::<Result<_, _>>()?;
    if protected_counties.len() != raw.protected_counties.len()
        || !["17031", "26163"].into_iter().all(|c| {
            protected_counties
                .iter()
                .any(|p| p.as_bytes() == *c.as_bytes())
        })
    {
        return Err(Error::Profile("protected national counties".into()));
    }
    Ok(NationalGrainPolicy {
        generation,
        protected_counties,
        commutes: raw.commutes,
    })
}
