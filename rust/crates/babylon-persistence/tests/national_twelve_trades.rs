//! The twelve-trade national scenario (policy schema 8): its sources, its compiler and, in later tasks, its world.
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership, TradeSet};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::geography::CountyGeoid;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{
    AccountId, AidTransport, CommodityKind, CorridorId, EquipmentAssetId, FinalDemandPrincipalId,
    GoodId, HouseholdCohort, HouseholdKind, HouseholdNeedBasis, HouseholdWant, LaborCompensation,
    ProcessId, ProductiveEquipment, PublicAccountId, PublicProgramTerms, PublicSpendingRule,
    PublicTransferTreatment, RollingProcessSupply, RouteId, SellerOffer, ServiceConnection, SiteId,
    TaxBasis, UnitId, WantTier,
};
use babylon_persistence::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogError, EconomicCatalogInput, SourceArtifact,
    SourceArtifactKind as Kind,
};
use babylon_persistence::economic_catalog::{
    CatalogCapacity, EconomicHouseholdSeed, EconomicSiteSeed, EconomicSiteSource,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::national_cohorts::CohortKey;
use babylon_persistence::national_economy::grain::{
    ContributionDestination, FinancialDomainId, ReservePosition,
};
use babylon_persistence::national_economy::GameMachines;
use babylon_persistence::national_economy::{self, NationalGamePolicy, ResidentWorkplaceSource};
use babylon_persistence::national_household_allocation::{self, NationalHouseholdAllocation};
use babylon_persistence::national_household_allocation::{
    CountyHouseholdAllocation, HouseholdBudgetKey,
};
use babylon_persistence::national_household_refinement::{self, NationalHouseholdLeafRoster};
use babylon_persistence::national_resident_allocation::ResidentWorkplaceAllocation;
use babylon_persistence::{
    national_cohorts, national_counties, national_household_time_allocation, national_households,
    national_resident_allocation, national_resident_workforce, national_trade_pay,
};
use babylon_practice_contract::{Band, Roster};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;
use uuid::Uuid;

const SHIPPED: &[u8] = include_bytes!("../../../../content/scenarios/national/defines.toml");
const FIXTURE: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/defines.toml");
const COHORTS_V1: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../src/babylon/data/reference/economy/national_cohort_reference_2024.csv.gz"
));
const MAPPING_V1: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../contracts/national_qcew_function_mapping_v1.json"
));

fn row(input: &EconomicCatalogInput, kind: Kind) -> Option<&SourceArtifact> {
    input.sources.iter().find(|row| row.kind() == kind)
}

fn replace(input: &mut EconomicCatalogInput, kind: Kind, bytes: &[u8]) {
    let slot = input
        .sources
        .iter_mut()
        .find(|row| row.kind() == kind)
        .expect("the row exists");
    *slot = SourceArtifact::capture(kind, bytes.to_vec());
}

#[test]
fn the_shipped_input_keeps_its_sources() {
    let shipped = economic_catalog::national_catalog_input();
    let again =
        economic_catalog::national_catalog_input_for(SHIPPED).expect("the shipped defines parse");
    assert_eq!(shipped.sources.len(), 16);
    assert_eq!(again.sources.len(), shipped.sources.len());
    for (a, b) in shipped.sources.iter().zip(&again.sources) {
        assert_eq!((a.kind(), a.bytes()), (b.kind(), b.bytes()));
    }
    assert!(row(&again, Kind::NationalTradePay).is_none());
}

#[test]
fn the_fixture_input_carries_the_v2_sources() {
    let input = economic_catalog::national_catalog_input_for(FIXTURE).expect("the fixture parses");
    assert_eq!(input.sources.len(), 18);
    let cohorts = national_cohorts::national_cohort_reference_v2().expect("v2 cohorts");
    let pay = national_trade_pay::national_trade_pay_reference().expect("pay table");
    let digest = |kind| row(&input, kind).expect("the row exists").digest();
    assert_eq!(digest(Kind::NationalCohorts), cohorts.artifact_sha256());
    assert_eq!(
        digest(Kind::CohortFunctionMapping),
        cohorts.function_mapping_sha256()
    );
    assert_eq!(digest(Kind::NationalTradePay), pay.artifact_sha256());
    assert_eq!(
        row(&input, Kind::NationalGamePolicy)
            .expect("policy")
            .bytes(),
        FIXTURE
    );
    let kinds: Vec<Kind> = input.sources.iter().map(SourceArtifact::kind).collect();
    assert_eq!(
        kinds[16..],
        [Kind::NationalTradePay, Kind::NationalCommuting]
    );
}

#[test]
fn a_twelve_trade_policy_with_ten_trade_tables_is_refused() {
    let mut input =
        economic_catalog::national_catalog_input_for(FIXTURE).expect("the fixture parses");
    replace(&mut input, Kind::NationalCohorts, COHORTS_V1);
    replace(&mut input, Kind::CohortFunctionMapping, MAPPING_V1);
    assert_eq!(
        CapturedEconomicCatalog::capture(input, None).err(),
        Some(EconomicCatalogError::Source(Kind::NationalCohorts))
    );
    let mut input =
        economic_catalog::national_catalog_input_for(FIXTURE).expect("the fixture parses");
    input
        .sources
        .retain(|row| row.kind() != Kind::NationalTradePay);
    assert_eq!(
        CapturedEconomicCatalog::capture(input, None).err(),
        Some(EconomicCatalogError::Source(Kind::NationalTradePay))
    );
}

#[test]
fn a_ten_trade_policy_refuses_the_pay_table() {
    let mut input = economic_catalog::national_catalog_input();
    input.sources.push(SourceArtifact::capture(
        Kind::NationalTradePay,
        b"not the pay table".to_vec(),
    ));
    assert_eq!(
        CapturedEconomicCatalog::capture(input, None).err(),
        Some(EconomicCatalogError::UnexpectedSource(
            Kind::NationalTradePay
        ))
    );
}

#[test]
fn a_twelve_trade_policy_with_an_experiment_is_refused() {
    let mut input =
        economic_catalog::national_catalog_input_for(FIXTURE).expect("the fixture parses");
    let text = std::str::from_utf8(FIXTURE).expect("utf8").replacen(
        "[companies]",
        "[companies]\nexperiment_controller_count = 300",
        1,
    );
    assert_ne!(text.as_bytes(), FIXTURE);
    replace(&mut input, Kind::NationalGamePolicy, text.as_bytes());
    "national-company-scale-experiment".clone_into(&mut input.preset_id);
    assert_eq!(
        CapturedEconomicCatalog::capture(input, None).err(),
        Some(EconomicCatalogError::ExperimentOnTwelveTrades)
    );
}

fn household_budgets() -> NationalHouseholdAllocation {
    national_household_allocation::allocate_households(
        national_counties::national_county_reference().expect("the county reference loads"),
        national_households::national_household_reference().expect("the household reference loads"),
        national_resident_workforce::national_resident_workforce_reference()
            .expect("the workforce reference loads"),
        1_000,
        Some(4_000),
    )
    .expect("the households fit the authored cohorts")
}

fn empty_leaves(budgets: &NationalHouseholdAllocation) -> NationalHouseholdLeafRoster {
    let time = national_household_time_allocation::allocate_household_time(
        national_counties::national_county_reference().expect("the county reference loads"),
        budgets,
    )
    .expect("the household time fits the authored budget");
    national_household_refinement::refine_households(budgets, &time, &[])
        .expect("the household refinement succeeds")
}

#[test]
fn the_twelve_trade_source_allocation_fits_its_bounds() {
    let policy = NationalGamePolicy::parse(std::str::from_utf8(FIXTURE).expect("utf8"))
        .expect("the fixture admits");
    let budgets = household_budgets();
    let allocation = national_resident_allocation::allocate_home_county(
        national_counties::national_county_reference().expect("the county reference loads"),
        national_cohorts::national_cohort_reference_v2().expect("v2 cohorts"),
        national_resident_workforce::national_resident_workforce_reference()
            .expect("the workforce reference loads"),
        &budgets,
        &empty_leaves(&budgets),
        &policy,
        Some(national_trade_pay::national_trade_pay_reference().expect("pay table")),
    )
    .expect("the twelve-trade source allocation fits its own bounds");
    let members: usize = allocation.workplaces.iter().map(|w| w.members.len()).sum();
    assert!(allocation.workplaces.len() < 131_072);
    assert!(members < 262_144);
    assert_eq!(allocation.workplaces.len(), 71_317);
    assert_eq!(members, 115_601);
}

/// The fixture, captured once: every test below reads this one catalog.
fn captured() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let input =
            economic_catalog::national_catalog_input_for(FIXTURE).expect("the fixture parses");
        CapturedEconomicCatalog::capture(input, None).expect("the fixture captures")
    })
}

fn county(code: &str) -> EconomicLocation {
    EconomicLocation::domestic_county(CountyGeoid::try_from(code).expect("county"))
        .expect("a domestic county")
}

fn site_named<'a>(catalog: &'a CapturedEconomicCatalog, name: &str) -> &'a EconomicSiteSeed {
    catalog
        .opening()
        .sites
        .iter()
        .find(|site| {
            matches!(&site.subject,
                babylon_graph::stable_element::StableElementKey::Node { local_name, .. }
                    if local_name == name)
        })
        .expect("the site exists")
}

/// The wage every employee of a site is paid; the figure must be one for all of them.
fn site_wage(catalog: &CapturedEconomicCatalog, site: SiteId) -> Option<Currency> {
    let mut wages = catalog
        .opening()
        .employment
        .iter()
        .filter(|term| term.site_id == site)
        .filter_map(|term| match term.compensation {
            LaborCompensation::Wage(wage) => Some(wage),
            _ => None,
        });
    let first = wages.next()?;
    assert!(wages.all(|w| w == first), "one wage for one site");
    Some(first)
}

#[test]
fn twelve_trades_open() {
    let catalog = captured();
    let opening = catalog.opening();
    for function in TradeSet::Twelve.functions() {
        assert!(
            opening
                .sites
                .iter()
                .any(|s| s.function == *function
                    && matches!(s.location, EconomicLocation::County(_))),
            "{function:?} has a domestic site"
        );
    }
    for function in [EconomicFunction::Cars, EconomicFunction::LeisureHospitality] {
        assert!(
            opening
                .sites
                .iter()
                .any(|s| s.function == function && s.location == county("26163")),
            "{function:?} has a site in Wayne"
        );
    }
    assert_eq!(opening.recipes.len(), 18);
    assert_eq!(opening.commodities.len(), 19);
    assert_eq!(catalog.compiler_version(), "national-world-v13");
}

#[test]
fn wayne_car_plants_pay_their_observed_wage() {
    let catalog = captured();
    let site = site_named(catalog, "site-26163-cars-5");
    let pay = national_trade_pay::national_trade_pay_reference().expect("pay table");
    let row = pay
        .row(CohortKey {
            county: CountyGeoid::try_from("26163").expect("county"),
            function: Some(EconomicFunction::Cars),
            ownership: QcewOwnership::Private,
        })
        .expect("the row of Wayne's private car plants");
    let terms: Vec<_> = catalog
        .opening()
        .employment
        .iter()
        .filter(|term| term.site_id == site.site_id)
        .collect();
    assert_ne!(terms.len(), 0, "Wayne's plant employs people");
    for term in terms {
        assert_eq!(
            term.compensation,
            LaborCompensation::Wage(row.hourly_wage().expect("a wage")),
            "every employment term pays the row's wage"
        );
    }
}

/// A site's ownership claims as first authored: the company layer keeps them as its sources.
fn claims(catalog: &CapturedEconomicCatalog, site: SiteId) -> Vec<(AccountId, u64)> {
    let sourced: Vec<_> = catalog
        .national_company_finances()
        .map(|finances| {
            finances
                .sources
                .iter()
                .filter(|source| source.site == site)
                .map(|source| (source.beneficiary, source.original_shares))
                .collect()
        })
        .unwrap_or_default();
    if !sourced.is_empty() {
        return sourced;
    }
    catalog
        .opening()
        .institutions
        .ownership
        .iter()
        .filter(|claim| claim.issuer_site_id == site)
        .map(|claim| (claim.beneficiary, claim.shares))
        .collect()
}

fn claim_shares(catalog: &CapturedEconomicCatalog, site: SiteId, beneficiary: AccountId) -> u64 {
    claims(catalog, site)
        .into_iter()
        .filter(|(who, _)| *who == beneficiary)
        .map(|(_, shares)| shares)
        .sum()
}

fn pooled(location: EconomicLocation) -> AccountId {
    AccountId::Household(national_economy::household_principal(
        location,
        HouseholdBudgetKey::PooledExternal,
    ))
}

fn all_shares(catalog: &CapturedEconomicCatalog, site: SiteId) -> u64 {
    claims(catalog, site)
        .into_iter()
        .map(|(_, shares)| shares)
        .sum()
}

/// What a public workplace can't use goes back to the government whose money it was: its owners are who it pays its
/// payout to (R261225-police-cuts-and-unused-grants).
#[test]
fn what_an_office_hands_back_goes_to_its_government() {
    let catalog = captured();
    let fund = AccountId::Public(national_economy::fund_account());
    let offices: Vec<_> = catalog
        .opening()
        .sites
        .iter()
        .filter(|site| site.function == EconomicFunction::PublicProvisioning)
        .filter_map(|site| match &site.source {
            EconomicSiteSource::Qcew(key) => Some((key.ownership, site)),
            EconomicSiteSource::Designed {
                source_ownership, ..
            } => source_ownership.map(|owner| (owner, site)),
            EconomicSiteSource::MichiganSector { .. } => None,
        })
        .filter(|(_, site)| matches!(site.location, EconomicLocation::County(_)))
        .collect();
    let of = |kind| offices.iter().filter(|(own, _)| *own == kind).count();
    assert!(of(QcewOwnership::FederalGovernment) > 100);
    assert!(of(QcewOwnership::StateGovernment) > 100);
    for (government, site) in &offices {
        assert_eq!(all_shares(catalog, site.site_id), 10_000, "held whole");
        let from_fund = claim_shares(catalog, site.site_id, fund);
        let federal = *government == QcewOwnership::FederalGovernment;
        assert_eq!(from_fund, if federal { 10_000 } else { 0 });
    }
    // Wayne's own office pays its own place back, and a state office pays Michigan's places.
    let wayne = |government| {
        let (_, site) = offices
            .iter()
            .find(|(own, site)| *own == government && site.location == county("26163"))
            .expect("Wayne has the office");
        claims(catalog, site.site_id)
    };
    let own = wayne(QcewOwnership::LocalGovernment);
    let [(city, 10_000)] = own[..] else {
        panic!("Wayne's own office pays its own place back: {own:?}")
    };
    assert_ne!(city, fund);
    let state = wayne(QcewOwnership::StateGovernment);
    assert!(state.len() > 1, "a state is more than one place");
    assert!(state.iter().all(|(owner, _)| *owner != fund));
    // Wayne holds about 1.75 of Michigan's 10 million people.
    let (_, waynes) = state
        .iter()
        .find(|(owner, _)| *owner == city)
        .expect("Wayne is one of Michigan's places");
    assert!((1_500..2_000).contains(waynes), "Wayne's part: {waynes}");
}

/// Wayne's owner households: the principals of the budget keys that carry owner exposure.
fn wayne_owners() -> Vec<AccountId> {
    [
        HouseholdBudgetKey::EarningOwner,
        HouseholdBudgetKey::NoEarnerOwner,
    ]
    .into_iter()
    .map(|key| AccountId::Household(national_economy::household_principal(county("26163"), key)))
    .collect()
}

fn owners_shares(catalog: &CapturedEconomicCatalog, site: SiteId) -> u64 {
    let owners = wayne_owners();
    claims(catalog, site)
        .into_iter()
        .filter(|(who, _)| owners.contains(who))
        .map(|(_, shares)| shares)
        .sum()
}

#[test]
fn wayne_car_plants_carry_the_two_claims() {
    let catalog = captured();
    let japan = pooled(EconomicLocation::Foreign(ForeignCounterpart::Japan));
    let canada = pooled(EconomicLocation::Foreign(ForeignCounterpart::Canada));
    let wayne = site_named(catalog, "site-26163-cars-5");
    assert_eq!(claim_shares(catalog, wayne.site_id, japan), 2_000);
    assert_eq!(owners_shares(catalog, wayne.site_id), 8_000);
    assert_eq!(all_shares(catalog, wayne.site_id), 10_000);
    let canadian = catalog
        .opening()
        .sites
        .iter()
        .find(|s| {
            s.function == EconomicFunction::Cars
                && s.location == EconomicLocation::Foreign(ForeignCounterpart::Canada)
        })
        .expect("Canada's car plants");
    assert_eq!(claim_shares(catalog, canadian.site_id, canada), 8_000);
    assert_eq!(owners_shares(catalog, canadian.site_id), 2_000);
    assert_eq!(all_shares(catalog, canadian.site_id), 10_000);
    // Where each household account stands: a claim holder is foreign by its own location, not by
    // being a foreign counterpart's pooled account.
    let location_of: BTreeMap<_, _> = catalog
        .opening()
        .households
        .iter()
        .map(|row| (row.principal_id, row.location))
        .collect();
    for site in catalog.opening().sites.iter().filter(|s| {
        s.function == EconomicFunction::CapitalGoods
            && (s.location == county("26163")
                || s.location == EconomicLocation::Foreign(ForeignCounterpart::Canada))
    }) {
        assert_eq!(claim_shares(catalog, site.site_id, japan), 0);
        if site.location == EconomicLocation::Foreign(ForeignCounterpart::Canada) {
            assert_eq!(claim_shares(catalog, site.site_id, canada), 10_000);
        } else {
            for (who, _) in claims(catalog, site.site_id) {
                if let AccountId::Household(principal) = who {
                    let location = location_of
                        .get(&principal)
                        .expect("every household claim holder has an opening account");
                    assert!(
                        !matches!(location, EconomicLocation::Foreign(_)),
                        "Wayne's capital goods site has a foreign claimant at {location:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn a_place_pays_its_counties_pay_over_jobs() {
    let catalog = captured();
    let witness = catalog.national_generation().expect("the witness");
    let pay = national_trade_pay::national_trade_pay_reference().expect("pay table");
    let mut by_site = BTreeMap::<SiteId, Vec<CohortKey>>::new();
    for incidence in &witness.source_incidence {
        if let ResidentWorkplaceSource::Qcew(key) = incidence.source {
            by_site
                .entry(incidence.destination_site)
                .or_default()
                .push(key);
        }
    }
    let (site, keys) = by_site
        .iter()
        .find(|(site, keys)| keys.len() >= 2 && site_wage(catalog, **site).is_some())
        .expect("a coarsened site of two or more source counties pays wages");
    let (payroll, jobs) = keys.iter().fold((0_u128, 0_u128), |(p, j), key| {
        let row = pay.row(*key).expect("the pay row");
        (p + u128::from(row.payroll_usd), j + u128::from(row.jobs))
    });
    assert!(jobs > 0);
    let expected = i128::try_from(payroll * 1_000_000 / (jobs * 2_080)).expect("fits");
    assert_eq!(
        site_wage(catalog, *site).expect("a wage").micro_units(),
        expected
    );
}

#[test]
fn a_representative_site_of_one_source_row_pays_the_place_wage() {
    let catalog = captured();
    let witness = catalog.national_generation().expect("the witness");
    let pay = national_trade_pay::national_trade_pay_reference().expect("pay table");
    let mut by_site = BTreeMap::<SiteId, Vec<CohortKey>>::new();
    for incidence in &witness.source_incidence {
        if let ResidentWorkplaceSource::Qcew(key) = incidence.source {
            if incidence.destination_site != incidence.source_site {
                by_site
                    .entry(incidence.destination_site)
                    .or_default()
                    .push(key);
            }
        }
    }
    let mut checked = 0;
    for (site, keys) in by_site.iter().filter(|(_, keys)| keys.len() == 1) {
        let Some(wage) = site_wage(catalog, *site) else {
            continue;
        };
        let row = pay.row(keys[0]).expect("the pay row");
        if row.jobs == 0 {
            continue;
        }
        let expected = i128::try_from(
            u128::from(row.payroll_usd) * 1_000_000 / (u128::from(row.jobs) * 2_080),
        )
        .expect("fits");
        assert_eq!(wage.micro_units(), expected, "{keys:?}");
        checked += 1;
    }
    assert!(checked > 0, "some one-row representative site was checked");
}

#[test]
fn a_fallback_workplace_pays_the_place_average() {
    let catalog = captured();
    let witness = catalog.national_generation().expect("the witness");
    let pay = national_trade_pay::national_trade_pay_reference().expect("pay table");
    let place_of = |county: CountyGeoid| {
        witness
            .counties
            .iter()
            .find(|c| c.controls.county == county)
            .expect("the county contributes")
            .destination
    };
    let mut checked = 0;
    let mut multi = 0;
    for incidence in witness.source_incidence.iter().filter(|i| {
        matches!(i.source, ResidentWorkplaceSource::ResidentEmployerFallback)
            && site_wage(catalog, i.destination_site).is_some()
    }) {
        let place = place_of(incidence.source_county);
        let counties: Vec<CountyGeoid> = witness
            .counties
            .iter()
            .filter(|c| c.destination == place)
            .map(|c| c.controls.county)
            .collect();
        let rows: Vec<_> = counties
            .iter()
            .flat_map(|county| pay.county_rows(*county))
            .collect();
        let jobs: u128 = rows.iter().map(|r| u128::from(r.jobs)).sum();
        let payroll: u128 = rows.iter().map(|r| u128::from(r.payroll_usd)).sum();
        let expected = if counties.len() == 1 || rows.is_empty() || jobs == 0 {
            pay.county_average(counties[0]).micro_units()
        } else {
            i128::try_from(payroll * 1_000_000 / (jobs * 2_080)).expect("fits")
        };
        assert_eq!(
            site_wage(catalog, incidence.destination_site)
                .expect("a wage")
                .micro_units(),
            expected,
            "a fallback site of {counties:?} pays its place's average"
        );
        checked += 1;
        multi += usize::from(counties.len() > 1);
    }
    assert!(checked > 0, "some fallback site was checked");
    assert!(
        multi > 0,
        "a fallback site of a multi-county place was checked"
    );
}

#[test]
fn foreign_plants_pay_a_fraction() {
    let catalog = captured();
    let pay = national_trade_pay::national_trade_pay_reference().expect("pay table");
    let site = catalog
        .opening()
        .sites
        .iter()
        .find(|s| {
            s.function == EconomicFunction::ConsumerGoods
                && s.location == EconomicLocation::Foreign(ForeignCounterpart::Canada)
        })
        .expect("Canada's consumer goods site");
    let expected = pay
        .national_wage(EconomicFunction::ConsumerGoods)
        .micro_units()
        * 8_333
        / 10_000;
    assert_eq!(
        site_wage(catalog, site.site_id)
            .expect("a wage")
            .micro_units(),
        expected
    );
}

/// The fixture captured as a campaign, once: the City PD and the county review read its opening.
fn campaign_catalog() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        let input =
            economic_catalog::national_catalog_input_for(FIXTURE).expect("the fixture parses");
        CapturedEconomicCatalog::capture_national_campaign(
            input,
            CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
        )
        .expect("the fixture captures as a campaign")
    })
}

#[test]
fn the_going_wage_is_wayne_average_pay() {
    let catalog = campaign_catalog();
    let pay = national_trade_pay::national_trade_pay_reference().expect("pay table");
    let wayne = CountyGeoid::try_from("26163").expect("Wayne");
    let config = catalog
        .county_review_config()
        .expect("the campaign carries the county review");
    assert_eq!(
        config.going_wage_micros,
        pay.county_average(wayne).micro_units()
    );
}

#[test]
fn the_city_pd_pays_its_payroll_site() {
    let catalog = campaign_catalog();
    let config = catalog.city_pd_config().expect("the City PD");
    let site = catalog
        .opening()
        .sites
        .iter()
        .find(|site| site.site_id.as_bytes() == config.payroll_site_account_id)
        .expect("the payroll site exists");
    let rate = site_wage(catalog, site.site_id).expect("the payroll site pays a wage");
    assert_eq!(config.hourly_wage_micros, rate.micro_units());
    let positions = i128::from(config.payroll_positions);
    assert_eq!(
        config.payroll_micros,
        positions * i128::from(config.payroll_hours_per_position) * rate.micro_units()
    );
    assert_eq!(config.payroll_hours_per_position, 160);
    // Its officers are counted by the hours the office pays, against these: its whole crew's first period.
    let crew: u64 = catalog
        .opening()
        .staffing
        .iter()
        .filter(|pool| pool.workplace == site.subject)
        .flat_map(|pool| &pool.members)
        .map(|member| member.employed)
        .sum();
    assert!(crew > config.payroll_positions);
    assert_eq!(config.payroll_site_hours, Some(crew * 160));
}

const BAND_KEYS: [HouseholdBudgetKey; 3] = [
    HouseholdBudgetKey::EarningOwner,
    HouseholdBudgetKey::EarningLowerPaidHalf,
    HouseholdBudgetKey::EarningBetterPaidForty,
];

/// The domains that carry the three earning accounts, pinned once from a run.
const PLACES: u64 = 187;

#[test]
fn every_place_has_three_earning_accounts() {
    let catalog = captured();
    let accounts: BTreeMap<_, _> = catalog
        .opening()
        .households
        .iter()
        .map(|row| (row.principal_id, row))
        .collect();
    let witness = catalog
        .national_generation()
        .expect("the generation witness");
    // No county is missing from the household incidence, and none is extra.
    let incident: BTreeSet<CountyGeoid> = witness
        .household_incidence
        .iter()
        .map(|row| row.county)
        .collect();
    let budgeted: BTreeSet<CountyGeoid> = household_budgets()
        .counties()
        .iter()
        .map(CountyHouseholdAllocation::county)
        .collect();
    assert_eq!(incident, budgeted);
    // Each county's financial domain, as the capture itself recorded it.
    let domain_of: BTreeMap<CountyGeoid, String> = witness
        .counties
        .iter()
        .map(|c| (c.controls.county, format!("{:?}", c.destination)))
        .collect();
    let budgets = household_budgets();
    let donors = &catalog
        .national_aid_capture()
        .expect("the aid cohorts")
        .children;
    // domain -> key -> (account principal, households its member counties' budget rows sum to)
    let mut domains: BTreeMap<String, BTreeMap<HouseholdBudgetKey, (_, u64)>> = BTreeMap::new();
    for row in &witness.household_incidence {
        let key = row.margins.key;
        let from_budgets = budgets
            .county(row.county)
            .expect("the county's budgets")
            .budgets()
            .iter()
            .find(|budget| budget.key == key)
            .map_or(0, |budget| budget.households);
        assert_eq!(
            row.margins.households, from_budgets,
            "{:?} {key:?}",
            row.county
        );
        let domain = domain_of
            .get(&row.county)
            .expect("every county has a domain");
        let entry = domains
            .entry(domain.clone())
            .or_default()
            .entry(key)
            .or_insert((row.destination, 0));
        assert_eq!(entry.0, row.destination, "one account for {domain} {key:?}");
        entry.1 += from_budgets;
    }
    let mut places = 0_u64;
    for (domain, keys) in &domains {
        assert!(
            !keys.contains_key(&HouseholdBudgetKey::EarningNonowner),
            "{domain} makes no account of the schema 7 band"
        );
        if !BAND_KEYS.iter().any(|k| keys.contains_key(k)) {
            continue;
        }
        places += 1;
        for key in BAND_KEYS {
            let (principal, counted) = keys
                .get(&key)
                .unwrap_or_else(|| panic!("{domain} lacks the account {key:?}"));
            let account = accounts
                .get(principal)
                .unwrap_or_else(|| panic!("{domain} {key:?} has no opening account"));
            let carved: u64 = donors
                .iter()
                .filter(|d| d.parent == *principal)
                .map(|d| d.households)
                .sum();
            assert_eq!(account.households + carved, *counted, "{domain} {key:?}");
        }
    }
    assert_eq!(
        places, PLACES,
        "every pooled place and each detailed county"
    );
}

#[test]
fn the_aid_donor_comes_from_the_lower_paid_half() {
    let catalog = campaign_catalog();
    let aid = catalog.national_aid_capture().expect("the aid cohorts");
    let donor = aid.children.first().expect("the donor is the first child");
    assert_eq!(donor.budget, HouseholdBudgetKey::EarningLowerPaidHalf);
    assert_eq!(
        donor.parent,
        national_economy::household_principal(
            donor.location,
            HouseholdBudgetKey::EarningLowerPaidHalf
        )
    );
    // Its one employing site is the organizer's workplace.
    let opening = catalog.opening();
    let employed: Vec<_> = opening
        .employment
        .iter()
        .filter(|term| term.payee == donor.principal)
        .collect();
    assert_eq!(employed.len(), 1);
    let site = opening
        .sites
        .iter()
        .find(|site| site.site_id == employed[0].site_id)
        .expect("the donor's site");
    let organizer = catalog.organizer_config().expect("the organizer");
    assert_eq!(organizer.workplace_label, site.label);
    assert_eq!(
        organizer.workplace_process_id,
        site.processes[0].process_id.as_bytes()
    );
}

/// The county-level allocation of the fixture world, made once: who works where, by band.
fn county_allocation() -> &'static ResidentWorkplaceAllocation {
    static ALLOCATION: OnceLock<ResidentWorkplaceAllocation> = OnceLock::new();
    ALLOCATION.get_or_init(|| {
        let policy = NationalGamePolicy::parse(std::str::from_utf8(FIXTURE).expect("utf8"))
            .expect("the fixture admits");
        let budgets = household_budgets();
        national_resident_allocation::allocate_home_county(
            national_counties::national_county_reference().expect("the county reference loads"),
            national_cohorts::national_cohort_reference_v2().expect("v2 cohorts"),
            national_resident_workforce::national_resident_workforce_reference()
                .expect("the workforce reference loads"),
            &budgets,
            &empty_leaves(&budgets),
            &policy,
            Some(national_trade_pay::national_trade_pay_reference().expect("pay table")),
        )
        .expect("the county-level allocation")
    })
}

#[test]
fn the_best_paid_jobs_go_to_the_owners() {
    use national_resident_allocation::ResidentAttendanceMode::Employee;
    let allocation = county_allocation();
    // Per county and band: the lowest and the highest wage among employee members.
    let mut spans: BTreeMap<(EconomicLocation, HouseholdBudgetKey), (Currency, Currency)> =
        BTreeMap::new();
    let mut counties = Vec::new();
    for workplace in &allocation.workplaces {
        let wage = workplace.county_wage.expect("observed pay ranks every job");
        for member in workplace
            .members
            .iter()
            .filter(|m| m.mode == Employee && m.seed.employed > 0)
        {
            let location = member.seed.member.residence();
            let Some(band) = BAND_KEYS.into_iter().find(|key| {
                national_economy::household_principal(location, *key)
                    == member.seed.member.household_id()
            }) else {
                continue;
            };
            counties.push(location);
            let span = spans.entry((location, band)).or_insert((wage, wage));
            span.0 = span.0.min(wage);
            span.1 = span.1.max(wage);
        }
    }
    counties.sort();
    counties.dedup();
    let mut compared = 0_u64;
    for location in counties {
        let span = |key| spans.get(&(location, key));
        for (better, worse) in [
            (
                HouseholdBudgetKey::EarningOwner,
                HouseholdBudgetKey::EarningBetterPaidForty,
            ),
            (
                HouseholdBudgetKey::EarningBetterPaidForty,
                HouseholdBudgetKey::EarningLowerPaidHalf,
            ),
        ] {
            if let (Some(better_span), Some(worse_span)) = (span(better), span(worse)) {
                assert!(
                    better_span.0 >= worse_span.1,
                    "{location:?}: {better:?} lowest {:?} under {worse:?} highest {:?}",
                    better_span.0,
                    worse_span.1
                );
                compared += 1;
            }
        }
    }
    assert!(compared > 100, "counties compared: {compared}");
    let wayne = county("26163");
    for key in BAND_KEYS {
        assert!(spans.contains_key(&(wayne, key)), "Wayne {key:?} works");
    }
}

const WAYNE_NEXT_FORTY_HOUSEHOLDS: u64 = 280_236;
const WAYNE_BETTER_PAID_HOUSEHOLDS: u64 = 202_903;

#[test]
fn the_county_review_sees_three_earning_groups() {
    let catalog = campaign_catalog();
    let config = catalog.county_review_config().expect("the county review");
    let labels: Vec<_> = config.groups.iter().map(|g| g.label.as_str()).collect();
    for want in [
        "earning-lower-paid-half",
        "earning-better-paid-forty",
        "earning-owner",
        "earning-lower-paid-half (aid donors)",
    ] {
        assert!(labels.contains(&want), "{want} in {labels:?}");
    }
    let roster = review_roster();
    babylon_practice_contract::validate_roster(config, &roster).expect("the roster builds");
    for row in &roster.rows {
        if matches!(row.key.band, Band::Top1 | Band::Next9) {
            assert!(
                config.groups[row.key.group as usize].has_ownership_income,
                "{} has no ownership income",
                config.groups[row.key.group as usize].label
            );
        }
    }
}

/// The county review's roster, from a campaign captured afresh: the foundation takes its catalog.
fn review_roster() -> Roster {
    use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
    let input = economic_catalog::national_catalog_input_for(FIXTURE).expect("the fixture parses");
    CapturedEconomicCatalog::capture_national_campaign(
        input,
        CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036)),
    )
    .expect("the fixture captures as a campaign")
    .create_foundation(
        ReplaySessionId::try_from("twelve-trades-review").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the review opens inside the material register")
    .initial_register()
    .county_review()
    .expect("the opening register carries the county section")
    .state()
    .roster
    .clone()
}

#[test]
fn the_review_and_the_accounts_use_their_own_words() {
    let catalog = campaign_catalog();
    let config = catalog.county_review_config().expect("the county review");
    let roster = review_roster();
    let next_forty = roster.band_counts()[2].households;
    let better_paid = household_budgets()
        .county(CountyGeoid::try_from("26163").expect("Wayne"))
        .expect("Wayne's budgets")
        .budgets()
        .iter()
        .find(|b| b.key == HouseholdBudgetKey::EarningBetterPaidForty)
        .map_or(0, |b| b.households);
    assert_eq!(next_forty, WAYNE_NEXT_FORTY_HOUSEHOLDS);
    assert_eq!(better_paid, WAYNE_BETTER_PAID_HOUSEHOLDS);
    assert_ne!(next_forty, better_paid, "two cuts, two counts");
    for group in &config.groups {
        for word in ["Top", "Next", "Bottom", "%"] {
            assert!(!group.label.contains(word), "{} holds {word}", group.label);
        }
    }
    for band in [Band::Top1, Band::Next9, Band::Next40, Band::Bottom50] {
        assert!(!babylon_practice_contract::band_label(band).contains("paid"));
    }
}

#[test]
fn owners_keep_the_business_shares() {
    let catalog = captured();
    let witness = catalog
        .national_generation()
        .expect("the generation witness");
    let key_of: BTreeMap<_, _> = witness
        .household_incidence
        .iter()
        .map(|row| (row.destination, row.margins.key))
        .collect();
    let mut domestic_claims = 0_u64;
    for claim in &catalog.opening().institutions.ownership {
        let AccountId::Household(principal) = claim.beneficiary else {
            continue;
        };
        let Some(key) = key_of.get(&principal) else {
            continue;
        };
        domestic_claims += 1;
        assert!(key.owner_exposure(), "{key:?} holds a claim");
    }
    assert!(domestic_claims > 0, "domestic owners hold claims");
}

/// The fixture's work hours a person, as its policy states them.
const WORK_HOURS_PER_PERSON: i128 = 160;

/// A site's payroll for one period: its employed persons paid a wage, at their wage and the policy's hours.
fn payroll_of(catalog: &CapturedEconomicCatalog, site: &EconomicSiteSeed) -> i128 {
    let opening = catalog.opening();
    let wages: BTreeMap<_, _> = opening
        .employment
        .iter()
        .filter(|term| term.site_id == site.site_id)
        .filter_map(|term| match term.compensation {
            LaborCompensation::Wage(wage) => Some((term.member_id, wage.micro_units())),
            _ => None,
        })
        .collect();
    opening
        .staffing
        .iter()
        .filter(|pool| pool.workplace == site.subject)
        .flat_map(|pool| pool.members.iter())
        .filter_map(|member| {
            wages
                .get(&member.member.member_id())
                .map(|wage| i128::from(member.employed) * WORK_HOURS_PER_PERSON * wage)
        })
        .sum()
}

/// What a site's service inputs of one period cost at their providers' opening prices.
fn service_input_cost(catalog: &CapturedEconomicCatalog, site: SiteId) -> i128 {
    let policies = &catalog.opening().policies;
    policies
        .service_inputs
        .iter()
        .filter(|row| row.buyer_site_id == site)
        .map(|row| {
            let offer = policies
                .offers
                .iter()
                .find(|offer| {
                    offer.site_id == row.provider_site_id
                        && offer.good_id == row.good_id
                        && offer.unit_id == row.unit_id
                })
                .expect("a provider of a service input offers it");
            i128::from(row.quantity_per_period) * offer.unit_price.micro_units()
        })
        .sum()
}

#[test]
fn every_workplace_can_pay_for_its_first_period() {
    let catalog = captured();
    let opening = catalog.opening();
    let mut short: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    // A short workplace that plans no batch: its cash holds no inputs (cash is the working capital of its
    // payroll and of its inputs at PLANNED batches), while its service-input rows are sized at its whole
    // workforce, which may fill a batch the site's hours do not.
    let mut unplanned: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    let mut shown = 0;
    let mut checked = 0_u64;
    // The national price of each service, and for the workplaces short at the opening the dearest provider's
    // price over it (basis points), by trade.
    let national =
        national_prices(&NationalGamePolicy::parse(fixture_text()).expect("the text admits"));
    let mut dearest: BTreeMap<String, i128> = BTreeMap::new();
    let mut domestic_cash = 0_i128;
    for site in opening
        .sites
        .iter()
        .filter(|site| matches!(site.location, EconomicLocation::County(_)))
    {
        domestic_cash += site.opening_cash.micro_units();
        let floor = opening
            .policies
            .service_inputs
            .iter()
            .filter(|row| row.buyer_site_id == site.site_id)
            .map(|row| row.cash_floor.micro_units())
            .max();
        let Some(floor) = floor else {
            continue;
        };
        checked += 1;
        let payroll = payroll_of(catalog, site);
        let inputs = service_input_cost(catalog, site.site_id);
        let cash = site.opening_cash.micro_units();
        if cash - payroll - floor < inputs {
            let workers = opening
                .staffing
                .iter()
                .filter(|pool| pool.workplace == site.subject)
                .flat_map(|pool| pool.members.iter())
                .map(|member| member.employed)
                .sum::<u64>();
            let planned: u64 = site.processes.iter().map(|p| p.planned_batches).sum();
            for row in opening
                .policies
                .service_inputs
                .iter()
                .filter(|row| row.buyer_site_id == site.site_id)
            {
                let offer = opening
                    .policies
                    .offers
                    .iter()
                    .find(|o| o.site_id == row.provider_site_id && o.good_id == row.good_id)
                    .expect("the provider offers it");
                let over = offer.unit_price.micro_units() * 10_000 / national[&row.good_id];
                let entry = dearest.entry(format!("{:?}", site.function)).or_default();
                *entry = (*entry).max(over);
            }
            let table = if planned == 0 {
                &mut unplanned
            } else {
                &mut short
            };
            let entry = table.entry(format!("{:?}", site.function)).or_default();
            entry.0 += 1;
            entry.1 += workers;
            if shown < 10 {
                shown += 1;
                println!(
                    "short: {} cash {cash} payroll {payroll} floor {floor} inputs {inputs}",
                    site.label
                );
            }
        }
    }
    println!("workplaces with a service input: {checked}");
    println!("domestic workplaces' opening cash in all: {domestic_cash} micros");
    println!(
        "dearest provider's price over the national, in basis points of it, by trade: {dearest:?}"
    );
    println!("short by trade (workplaces, workers): {short:?}");
    println!("short and planning no batch, by trade (workplaces, workers): {unplanned:?}");
    assert!(short.is_empty(), "workplaces short: {short:?}");
    assert_eq!(
        unplanned,
        BTreeMap::from([
            ("Food".to_owned(), (1, 1)),
            ("LeisureHospitality".to_owned(), (1, 1))
        ])
    );
}

#[test]
fn a_company_takes_nothing_at_the_opening() {
    let catalog = campaign_catalog();
    let finances = catalog
        .national_company_finances()
        .expect("the campaign carries the companies' finances");
    assert_eq!(finances.sweep_bps, 0);
    assert!(
        finances.members.len() > 1,
        "the fixture has company members"
    );
    for member in &finances.members {
        assert_eq!(member.swept.micro_units(), 0, "{:?}", member.site);
        assert_eq!(member.remaining_cash, member.original_cash);
        let site = catalog
            .opening()
            .sites
            .iter()
            .find(|site| site.site_id == member.site)
            .expect("a company's workplace is a site");
        assert_eq!(site.opening_cash, member.original_cash);
    }
    assert!(finances.treasuries.len() > 1, "the fixture has companies");
    for treasury in &finances.treasuries {
        assert_eq!(treasury.cash.micro_units(), 0, "{:?}", treasury.company);
    }
    let company_money: i128 = catalog
        .opening()
        .institutional_cash
        .iter()
        .filter(|account| matches!(account.id, AccountId::Company(_)))
        .map(|account| account.cash.micro_units())
        .sum();
    assert_eq!(company_money, 0);
}

/// The fixture's counts of the rows that wants add to: purchase rows, handling rows and offers.
fn want_sensitive_counts(catalog: &CapturedEconomicCatalog) -> (usize, usize, usize) {
    let opening = catalog.opening();
    let handling = opening
        .sites
        .iter()
        .filter_map(|site| site.merchant.as_ref())
        .map(|merchant| merchant.handling.len())
        .sum();
    (
        opening.policies.household_purchases.len(),
        handling,
        opening.policies.offers.len(),
    )
}

#[test]
fn the_fixture_without_wants_keeps_its_rows() {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    let catalog = CATALOG
        .get_or_init(|| captured_text(&without_wants(std::str::from_utf8(FIXTURE).expect("utf8"))));
    let counts = want_sensitive_counts(catalog);
    println!("purchase rows, handling rows, offers: {counts:?}");
    assert_eq!(counts, (6_484, 1_206, 6_117));
}

/// The text with `old` replaced by `new`; `old` must be in it exactly once.
fn replace_once(text: &str, old: &str, new: &str) -> String {
    assert_eq!(text.matches(old).count(), 1, "{old}");
    text.replacen(old, new, 1)
}

/// The text with the line that starts with `prefix` replaced by `new` (which ends its own line, or is empty
/// to drop the line); exactly one line starts so.
fn replace_line(text: &str, prefix: &str, new: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with(prefix))
        .collect();
    assert_eq!(lines.len(), 1, "{prefix}");
    replace_once(text, &format!("{}\n", lines[0]), new)
}

/// The text without the block that opens at `start` (through its blank line).
fn remove_block(text: &str, start: &str) -> String {
    let from = text.find(start).expect("a block to remove");
    let to = from + text[from..].find("\n\n").expect("its blank line") + 2;
    let mut out = text.to_owned();
    out.replace_range(from..to, "");
    out
}

/// The text without any `[[place_grants]]` row.
fn without_grants(text: &str) -> String {
    let mut out = text.to_owned();
    while out.contains("[[place_grants]]\n") {
        out = remove_block(&out, "[[place_grants]]\n");
    }
    out
}

/// The text without its luxury scales, which are its last table.
fn without_luxury_scales(text: &str) -> String {
    let at = text.find("[luxury_scale.by_account]").expect("the scales");
    assert!(
        text[at..]
            .lines()
            .skip(1)
            .all(|line| line.is_empty() || line.starts_with('"')),
        "the scales are the last table"
    );
    text[..at].to_owned()
}

/// The text without any `[[household_wants]]` row, and without the handling row that only a want gives
/// consumer goods: a scenario with the needs alone.
fn without_wants(text: &str) -> String {
    let mut out = text.to_owned();
    while out.contains("[[household_wants]]\n") {
        out = remove_block(&out, "[[household_wants]]\n");
    }
    for good in ["consumer_goods", "cars"] {
        out = without_handling(&out, good);
    }
    out
}

/// The text without the two handling lines of one good.
fn without_handling(text: &str, good: &str) -> String {
    let start = text
        .find(&format!("[commodity.{good}]\n"))
        .expect("the good's block");
    let end = start + text[start..].find("\n\n").expect("the block ends");
    let kept: Vec<&str> = text[start..end]
        .lines()
        .filter(|line| !line.starts_with("handling_"))
        .collect();
    assert_eq!(kept.len() + 2, text[start..end].lines().count(), "{good}");
    format!("{}{}{}", &text[..start], kept.join("\n"), &text[end..])
}

/// The text with every share of a service that crosses the border taken out, and no crossing service.
fn without_crossing(text: &str) -> String {
    let mut out = replace_once(
        text,
        "crossing_services = [\"business_services\"]",
        "crossing_services = []",
    );
    let mut found = 0;
    for line in text
        .lines()
        .filter(|line| line.starts_with("import_bps = {") || line.starts_with("export_bps = {"))
    {
        found += 1;
        // The share and its comma, after the key.
        let at = line.find("business_services = ").expect("a share");
        let after = &line[at + "business_services = ".len()..];
        let digits = after.find(',').expect("another share follows");
        let cut = format!("{}{}", &line[..at], &after[digits + 2..]);
        out = replace_once(&out, line, &cut);
    }
    assert!(found > 1, "the shares of the crossing service");
    out
}

/// The text with a share of business services, in basis points of its own key, on the markets' import line and on
/// every counterpart's and the dependency's export line.
fn with_crossing_shares(text: &str, imports: u64, exports: u64) -> String {
    let mut out = replace_once(
        text,
        "crossing_services = []",
        "crossing_services = [\"business_services\"]",
    );
    out = replace_once(
        &out,
        "import_bps = { ",
        &format!("import_bps = {{ business_services = {imports}, "),
    );
    out.replace(
        "export_bps = { ",
        &format!("export_bps = {{ business_services = {exports}, "),
    )
}

/// Two want rows on the scenario, as the builder will write them: a comfort of shop goods and a luxury
/// service, with the shop's handling row for the good that is only wanted. The text's own wants and luxury
/// scales are replaced; `scale` is a table of scales, or empty.
fn wants_text(leisure_per_person: u64, scale: &str) -> String {
    let text = without_luxury_scales(&without_wants(std::str::from_utf8(FIXTURE).expect("utf8")));
    let text = replace_once(
        &text,
        "[commodity.consumer_goods]\n",
        "[commodity.consumer_goods]\nhandling_hours = 1\nhandling_units = 1\n",
    );
    format!(
        "{text}\n[[household_wants]]\ngood = \"consumer_goods\"\ntier = \"comfort\"\nbasis = \"persons\"\nunits_per_basis = 3\n\n[[household_wants]]\ngood = \"leisure\"\ntier = \"luxury\"\nbasis = \"persons\"\nunits_per_basis = {leisure_per_person}\n{scale}"
    )
}

fn captured_text(text: &str) -> CapturedEconomicCatalog {
    let input =
        economic_catalog::national_catalog_input_for(text.as_bytes()).expect("the text parses");
    CapturedEconomicCatalog::capture(input, None).expect("the text captures")
}

/// The fixture with its wants, captured once.
fn wanting() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| captured_text(&wants_text(2, "")))
}

fn cohort(row: &EconomicHouseholdSeed) -> HouseholdCohort {
    HouseholdCohort {
        kind: row.kind,
        principal_id: row.principal_id,
        households: row.households,
        persons: row.persons,
    }
}

#[test]
fn every_account_wants_its_tiers() {
    let text = wants_text(2, "");
    let policy = NationalGamePolicy::parse(&text).expect("the text admits");
    let opening = wanting().opening();
    let mut expected = Vec::new();
    for household in &opening.households {
        for want in &policy.household_wants {
            if household.kind == HouseholdKind::CollectiveResidence
                && want.basis == HouseholdNeedBasis::Households
            {
                continue;
            }
            let good = &policy.commodities[&want.key];
            expected.push(HouseholdWant {
                principal_id: household.principal_id,
                tier: want.tier,
                good_id: good.good_id,
                unit_id: good.unit_id,
                basis: want.basis,
                units_per_basis: want.units_per_basis,
                scale_bps: babylon_material_circuit::WANT_SCALE_ONE_BPS,
            });
        }
    }
    expected.sort_by_key(|w| (w.principal_id, w.tier, w.good_id, w.unit_id));
    let clearing = opening
        .market_clearing
        .as_ref()
        .expect("schema 8 clears by price");
    assert!(
        clearing.restock_by_shares,
        "schema 8 shares a buyer's order over its makers"
    );
    let wants = &clearing.household_wants;
    assert_eq!(wants.len(), opening.households.len() * 2);
    assert_eq!(wants, &expected);
    let seeds: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|h| (h.principal_id, h))
        .collect();
    for want in wants {
        let seed = seeds[&want.principal_id];
        let count = match want.basis {
            HouseholdNeedBasis::Persons => seed.persons,
            HouseholdNeedBasis::Households => seed.households,
        };
        assert_eq!(
            want.quantity(&cohort(seed)).expect("a quantity"),
            count * want.units_per_basis
        );
    }
}

#[test]
fn every_want_has_a_seller_that_offers_it() {
    let text = wants_text(2, "");
    let policy = NationalGamePolicy::parse(&text).expect("the text admits");
    let opening = wanting().opening();
    let needed: BTreeSet<_> = policy
        .household_needs
        .iter()
        .map(|need| {
            let good = &policy.commodities[&need.key];
            (good.good_id, good.unit_id)
        })
        .collect();
    let wants = &opening
        .market_clearing
        .as_ref()
        .expect("schema 8 clears by price")
        .household_wants;
    assert_ne!(wants.len(), 0);
    let mut services = 0;
    for want in wants {
        let row = opening
            .policies
            .household_purchases
            .iter()
            .find(|row| {
                (row.principal_id, row.good_id, row.unit_id)
                    == (want.principal_id, want.good_id, want.unit_id)
            })
            .expect("a want has a purchase row");
        assert!(row.enabled);
        assert!(
            opening.policies.offers.iter().any(|offer| {
                (offer.site_id, offer.good_id, offer.unit_id)
                    == (row.retailer_site_id, want.good_id, want.unit_id)
            }),
            "the seller offers the good"
        );
        if !needed.contains(&(want.good_id, want.unit_id)) {
            assert_eq!(row.target_closing_stock, 0);
            assert!(row.maximum_purchase > 0);
        }
        let good = policy
            .commodities
            .values()
            .find(|g| (g.good_id, g.unit_id) == (want.good_id, want.unit_id))
            .expect("a want names a good");
        if matches!(good.kind, CommodityKind::PeriodService { .. }) {
            services += 1;
            let connection = ServiceConnection {
                provider_site_id: row.retailer_site_id,
                buyer: AccountId::Household(want.principal_id),
                good_id: want.good_id,
                unit_id: want.unit_id,
            };
            assert!(opening.policies.service_connections.contains(&connection));
        }
    }
    assert!(services > 0, "the luxury is a service");
}

#[test]
fn the_shop_handles_consumer_goods() {
    let text = wants_text(2, "");
    let policy = NationalGamePolicy::parse(&text).expect("the text admits");
    let goods = &policy.commodities["consumer_goods"];
    let key = (goods.good_id, goods.unit_id);
    let opening = wanting().opening();
    let retailers: BTreeSet<SiteId> = opening
        .policies
        .household_purchases
        .iter()
        .filter(|row| (row.good_id, row.unit_id) == key)
        .map(|row| row.retailer_site_id)
        .collect();
    assert_ne!(retailers.len(), 0);
    for retailer in retailers {
        let site = opening
            .sites
            .iter()
            .find(|site| site.site_id == retailer)
            .expect("the retailer is a site");
        let handling = &site.merchant.as_ref().expect("a merchant").handling;
        let row = handling
            .iter()
            .find(|row| (row.good_id, row.unit_id) == key)
            .expect("a handling row for consumer goods");
        assert_eq!((row.hours_per_unit, row.units), (1, 1));
        assert!(opening
            .policies
            .offers
            .iter()
            .any(|o| (o.site_id, o.good_id, o.unit_id) == (retailer, key.0, key.1)));
        assert!(site
            .opening_stock
            .iter()
            .any(|s| (s.amount.good_id, s.amount.unit_id) == key && s.amount.quantity > 0));
        assert!(
            opening
                .policies
                .replenishment
                .iter()
                .any(|r| (r.buyer_site_id, r.good_id, r.unit_id) == (retailer, key.0, key.1)),
            "{} at {:?} stock {:?} restocks no consumer goods",
            site.label,
            site.location,
            site.opening_stock
                .iter()
                .filter(|s| (s.amount.good_id, s.amount.unit_id) == key)
                .map(|s| s.amount.quantity)
                .collect::<Vec<_>>()
        );
    }
}

#[test]
fn a_scaled_account_wants_more_luxuries() {
    // Two a person at 12,500 basis points is floor(2 x persons x 5 / 4) in all: more than 2 a person,
    // and not a whole number a person.
    let text = wants_text(
        2,
        "\n[luxury_scale]\nby_account = { \"26163:earning-owner\" = 12500 }\n",
    );
    let policy = NationalGamePolicy::parse(&text).expect("the text admits");
    let catalog = captured_text(&text);
    let opening = catalog.opening();
    let owner: FinalDemandPrincipalId =
        national_economy::household_principal(county("26163"), HouseholdBudgetKey::EarningOwner);
    let leisure = &policy.commodities["leisure"];
    let seeds: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|h| (h.principal_id, h))
        .collect();
    let wants = &opening
        .market_clearing
        .as_ref()
        .expect("schema 8 clears by price")
        .household_wants;
    let mut scaled = 0;
    for want in wants {
        let seed = seeds[&want.principal_id];
        let quantity = want.quantity(&cohort(seed)).expect("a quantity");
        if want.principal_id == owner && want.good_id == leisure.good_id {
            scaled += 1;
            assert!(seed.persons > 0);
            assert_eq!(want.units_per_basis, 2, "the scenario's own figure");
            assert_eq!(want.scale_bps, 12_500);
            assert_eq!(quantity, 2 * seed.persons * 5 / 4);
            assert!(quantity > 2 * seed.persons);
            // Its purchase row is sized by the same number.
            let row = opening
                .policies
                .household_purchases
                .iter()
                .find(|row| row.principal_id == owner && row.good_id == leisure.good_id)
                .expect("a purchase row for the want");
            assert_eq!(
                row.maximum_purchase,
                quantity * policy.retailer_buffer_periods
            );
        } else if want.tier == WantTier::Luxury {
            assert_eq!(want.scale_bps, 10_000);
            assert_eq!(quantity, 2 * seed.persons, "no other luxury moves");
        } else {
            assert_eq!(want.scale_bps, 10_000);
            assert_eq!(quantity, 3 * seed.persons, "no comfort moves");
        }
    }
    assert_eq!(scaled, 1);
}

#[test]
fn a_scale_that_names_no_account_is_refused() {
    // A rightly formed label that no account of the opening has: Wayne holds no part at a position.
    let text = wants_text(
        2,
        "\n[luxury_scale]\nby_account = { \"26163/below:earning-owner\" = 12500 }\n",
    );
    NationalGamePolicy::parse(&text).expect("the text admits");
    let input =
        economic_catalog::national_catalog_input_for(text.as_bytes()).expect("the text parses");
    assert!(matches!(
        CapturedEconomicCatalog::capture(input, None),
        Err(EconomicCatalogError::NationalOpening(
            national_economy::NationalOpeningError::Policy
        ))
    ));
}

// ---- Task 4: the national fund, the split taxes, the place grants and the programs ----

const WAYNE: &str = "26163";
const PLACE_GRANT_PRIORITY: u32 = 256;

fn fixture_text() -> &'static str {
    std::str::from_utf8(FIXTURE).expect("utf8")
}

/// The scenario with the fund's two shares at 2,530, its table of shares by part replaced by `table` (or
/// left out when empty) and its place grants taken out.
fn fund_text(table: &str) -> String {
    let text = replace_once(
        fixture_text(),
        "operating_income_tax_share_bps = 2654\nreserve_periods = 2\nwage_tax_share_bps = 2654\n",
        "operating_income_tax_share_bps = 2530\nreserve_periods = 2\nwage_tax_share_bps = 2530\n",
    );
    without_grants(&replace_line(&text, "share_by_part = ", table))
}

/// The scenario with its fund at 2,530, its `no_earner` and `residence` programs (each account paid its own
/// needs), no place grants but the rows the test adds, and its table of shares by part replaced by `table`.
fn programmed_text(table: &str, grants: &str) -> String {
    format!("{}{grants}", fund_text(table))
}

fn capture_text(text: &str) -> Result<CapturedEconomicCatalog, EconomicCatalogError> {
    let input =
        economic_catalog::national_catalog_input_for(text.as_bytes()).expect("the text parses");
    CapturedEconomicCatalog::capture(input, None)
}

fn refused_as_policy(text: &str) -> bool {
    matches!(
        capture_text(text),
        Err(EconomicCatalogError::NationalOpening(
            national_economy::NationalOpeningError::Policy
        ))
    )
}

/// The scenario with the fund at 2,530 and no grants, captured once.
fn funded() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| capture_text(&fund_text("")).expect("the funded fixture captures"))
}

/// The scenario with the fund at 2,530, its own-needs programs and no grants, captured once.
fn programmed() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        capture_text(&programmed_text("", "")).expect("the programmed fixture captures")
    })
}

/// A part's label as the scenario writes it: the hub's geoid, then `/<position>` for a part with one.
fn part_label(hub: CountyGeoid, position: Option<ReservePosition>) -> String {
    match position {
        None | Some(ReservePosition::WholeCell) => hub.as_str().to_owned(),
        Some(position) => format!(
            "{}/{}",
            hub.as_str(),
            match position {
                ReservePosition::NoLaborForce => "none",
                ReservePosition::BelowCellReserveRate => "below",
                ReservePosition::AtCellReserveRate => "at",
                ReservePosition::AboveCellReserveRate => "above",
                ReservePosition::WholeCell => unreachable!("a whole region has no position"),
            }
        ),
    }
}

/// Every domestic part of the opening, by label, with its domain, from the capture's own witness.
fn parts(catalog: &CapturedEconomicCatalog) -> BTreeMap<String, FinancialDomainId> {
    let witness = catalog.national_generation().expect("the witness");
    let mut found = BTreeMap::new();
    for county in &witness.counties {
        let (label, domain) = match county.destination {
            ContributionDestination::Detailed(geoid) => (
                part_label(geoid, None),
                FinancialDomainId::detailed(
                    EconomicLocation::domestic_county(geoid).expect("a domestic county"),
                ),
            ),
            ContributionDestination::Representative {
                catchment,
                position,
            } => {
                let hub = witness
                    .catchments
                    .iter()
                    .find(|c| c.id == catchment)
                    .expect("the catchment")
                    .key
                    .hub;
                (
                    part_label(hub, Some(position)),
                    FinancialDomainId {
                        location: EconomicLocation::domestic_county(hub)
                            .expect("a domestic county"),
                        representative: Some((catchment, position)),
                    },
                )
            }
        };
        found.insert(label, domain);
    }
    found
}

fn location_of(catalog: &CapturedEconomicCatalog) -> BTreeMap<AccountId, EconomicLocation> {
    let opening = catalog.opening();
    let mut found = BTreeMap::new();
    for household in &opening.households {
        found.insert(
            AccountId::Household(household.principal_id),
            household.location,
        );
    }
    for site in &opening.sites {
        found.insert(AccountId::Site(site.site_id), site.location);
    }
    found
}

/// The rows of each (payer, basis) of the opening's tax policy.
fn tax_rows(
    catalog: &CapturedEconomicCatalog,
) -> BTreeMap<(AccountId, TaxBasis), Vec<(PublicAccountId, u16)>> {
    let mut rows: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for row in &catalog.opening().institutions.taxes {
        rows.entry((row.payer, row.basis))
            .or_default()
            .push((row.public_recipient, row.rate_bps));
    }
    rows
}

fn fund_part(rate: u16, share: u16) -> u16 {
    u16::try_from(u32::from(rate) * u32::from(share) / 10_000).expect("a rate")
}

#[test]
fn the_fund_takes_its_share_of_each_tax() {
    let catalog = funded();
    let policy = NationalGamePolicy::parse(&fund_text("")).expect("the text admits");
    let fund = national_economy::fund_account();
    let locations = location_of(catalog);
    let rows = tax_rows(catalog);
    let mut fund_rates = BTreeSet::new();
    for ((payer, basis), parts) in &rows {
        let rate = match basis {
            TaxBasis::WageIncome => policy.financial.wage_tax_bps,
            TaxBasis::PositiveOperatingIncome => policy.financial.operating_income_tax_bps,
        };
        let domestic = matches!(locations[payer], EconomicLocation::County(_));
        let to_fund: Vec<_> = parts.iter().filter(|(to, _)| *to == fund).collect();
        let total: u16 = parts.iter().map(|(_, r)| *r).sum();
        assert_eq!(total, rate, "{payer:?} {basis:?} pays its rate");
        if domestic {
            assert_eq!(parts.len(), 2, "{payer:?} {basis:?}");
            assert_eq!(to_fund.len(), 1);
            fund_rates.insert((rate, to_fund[0].1));
            assert_eq!(to_fund[0].1, fund_part(rate, 2_530));
        } else {
            assert!(to_fund.is_empty(), "no foreign payer pays the fund");
            assert_eq!(parts.len(), 1);
        }
    }
    println!(
        "tax rows: {}; fund rates by rate: {fund_rates:?}",
        catalog.opening().institutions.taxes.len()
    );
    assert!(catalog.opening().institutions.taxes.len() < 262_144);
    assert_eq!(fund_rates.len(), 1, "the fund's rate follows the rate");
}

/// The table of shares by part, as TOML text: `wayne` at 0, `special` at 10,000, every other at 2,530, a
/// part named `skip` left out and `extra` added.
fn share_table(
    labels: &BTreeSet<String>,
    special: &str,
    skip: Option<&str>,
    extra: Option<&str>,
) -> String {
    let mut entries: Vec<String> = labels
        .iter()
        .filter(|label| Some(label.as_str()) != skip)
        .map(|label| {
            let share = if label.starts_with(WAYNE) {
                0
            } else if label == special {
                10_000
            } else {
                2_530
            };
            format!("\"{label}\" = {share}")
        })
        .collect();
    if let Some(extra) = extra {
        entries.push(format!("\"{extra}\" = 2530"));
    }
    format!("share_by_part = {{ {} }}\n", entries.join(", "))
}

#[test]
fn a_part_s_own_share_sets_its_rows() {
    let parts = parts(funded());
    let labels: BTreeSet<String> = parts.keys().cloned().collect();
    assert_eq!(labels.len(), 187);
    let special = labels
        .iter()
        .find(|label| !label.contains('/') && !label.starts_with(WAYNE))
        .expect("a detailed part")
        .clone();
    let table = share_table(&labels, &special, None, None);
    let catalog = capture_text(&fund_text(&table)).expect("the table admits");
    let fund = national_economy::fund_account();
    let by_account: BTreeMap<PublicAccountId, String> = parts
        .iter()
        .map(|(label, domain)| (domain.public_account(), label.clone()))
        .collect();
    let policy = NationalGamePolicy::parse(&fund_text(&table)).expect("the text admits");
    let (mut at_zero, mut at_all) = (0_u64, 0_u64);
    for ((payer, basis), rows) in tax_rows(&catalog) {
        let rate = match basis {
            TaxBasis::WageIncome => policy.financial.wage_tax_bps,
            TaxBasis::PositiveOperatingIncome => policy.financial.operating_income_tax_bps,
        };
        let Some((place, place_rate)) = rows.iter().find(|(to, _)| *to != fund).copied() else {
            panic!("{payer:?} has no row to its own body");
        };
        let Some(label) = by_account.get(&place) else {
            continue; // a foreign payer's body
        };
        let to_fund = rows
            .iter()
            .find(|(to, _)| *to == fund)
            .map_or(0, |(_, rate)| *rate);
        if label.starts_with(WAYNE) {
            at_zero += 1;
            assert_eq!(to_fund, 0, "{label} sends nothing");
            assert_eq!(place_rate, rate);
        } else if *label == special {
            at_all += 1;
            assert_eq!(to_fund, rate, "{label} sends everything");
            assert_eq!(place_rate, 0);
        } else {
            assert_eq!(to_fund, fund_part(rate, 2_530), "{label}");
            assert_eq!(place_rate + to_fund, rate);
        }
    }
    assert!(at_zero > 0 && at_all > 0, "{at_zero} {at_all}");
    // A part left out of the table, and an entry for a county that is no part.
    let skip = labels
        .iter()
        .find(|label| *label != &special && !label.starts_with(WAYNE))
        .expect("another part");
    assert!(refused_as_policy(&fund_text(&share_table(
        &labels,
        &special,
        Some(skip),
        None
    ))));
    let witness = funded().national_generation().expect("the witness");
    let no_hub = witness
        .counties
        .iter()
        .map(|county| county.controls.county.as_str().to_owned())
        .find(|geoid| !labels.contains(geoid))
        .expect("a county that is no part");
    assert!(refused_as_policy(&fund_text(&share_table(
        &labels,
        &special,
        None,
        Some(&no_hub)
    ))));
}

/// Every provider operating grant of the opening from a public body at one priority: site -> (body, amount).
fn grants_at(
    catalog: &CapturedEconomicCatalog,
    account: Option<PublicAccountId>,
    priority: u32,
) -> BTreeMap<SiteId, (PublicAccountId, i128)> {
    let mut found = BTreeMap::new();
    for row in &catalog.opening().institutions.public_allocations {
        let (AccountId::Site(site), PublicTransferTreatment::ProviderOperatingGrant) =
            (row.recipient, row.treatment)
        else {
            continue;
        };
        if row.priority == priority && account.is_none_or(|a| a == row.public_account) {
            let slot = found.entry(site).or_insert((row.public_account, 0));
            slot.1 += row.amount_per_period.micro_units();
        }
    }
    found
}

fn payroll_site() -> SiteId {
    let config = campaign_catalog().city_pd_config().expect("the City PD");
    SiteId::from_bytes(config.payroll_site_account_id)
}

fn public_cap_and_cash(
    catalog: &CapturedEconomicCatalog,
    account: PublicAccountId,
) -> (i128, i128) {
    let opening = catalog.opening();
    let cap = opening
        .institutions
        .public_budgets
        .iter()
        .find(|b| b.public_account == account)
        .map_or(0, |b| b.period_cap.micro_units());
    let cash = opening
        .institutional_cash
        .iter()
        .find(|c| c.id == AccountId::Public(account))
        .map_or(0, |c| c.cash.micro_units());
    (cap, cash)
}

fn grant_row(part: &str, micros: i128) -> String {
    format!("\n[[place_grants]]\npart = \"{part}\"\namount_per_period_micros = {micros}\n")
}

/// The part of the largest public provider's own grant in Wayne, its funded providers' grants (the City PD's
/// payroll site left out), and its public body.
fn wayne_part(
    base: &CapturedEconomicCatalog,
    parts: &BTreeMap<String, FinancialDomainId>,
) -> (String, PublicAccountId, BTreeMap<SiteId, i128>) {
    let wayne = county(WAYNE);
    let wayne_sites: BTreeSet<SiteId> = base
        .opening()
        .sites
        .iter()
        .filter(|site| site.location == wayne)
        .map(|site| site.site_id)
        .collect();
    let own = grants_at(base, None, 0);
    let (_, (body, _)) = own
        .iter()
        .filter(|(site, _)| wayne_sites.contains(site))
        .max_by_key(|(_, (_, grant))| *grant)
        .expect("a public provider in Wayne");
    let label = parts
        .iter()
        .find(|(_, domain)| domain.public_account() == *body)
        .map(|(label, _)| label.clone())
        .expect("a part");
    let funded: BTreeMap<SiteId, i128> = own
        .iter()
        .filter(|(site, (account, _))| account == body && **site != payroll_site())
        .map(|(site, (_, grant))| (*site, *grant))
        .collect();
    (label, *body, funded)
}

#[test]
fn a_place_grant_is_paid_by_the_fund() {
    let base = programmed();
    let parts = parts(base);
    let (label, body, funded_grants) = wayne_part(base, &parts);
    let total: i128 = funded_grants.values().sum();
    let row = total / 2;
    assert!(row > 0, "{label} has grants to share");
    let policy = NationalGamePolicy::parse(&programmed_text("", &grant_row(&label, row)))
        .expect("the text admits");
    let granted =
        capture_text(&programmed_text("", &grant_row(&label, row))).expect("the grant admits");
    let fund = national_economy::fund_account();
    let national: Vec<_> = granted
        .opening()
        .institutions
        .public_allocations
        .iter()
        .filter(|r| r.public_account == fund)
        .collect();
    let [transfer] = national.as_slice() else {
        panic!("one grant goes to the place's budget, not to its individual providers");
    };
    assert_eq!(transfer.recipient, AccountId::Public(body));
    assert_eq!(transfer.treatment, PublicTransferTreatment::PlaceGrant);
    assert_eq!(transfer.priority, PLACE_GRANT_PRIORITY);
    assert_eq!(transfer.amount_per_period.micro_units(), row);
    assert_eq!(
        grants_at(&granted, Some(body), 0),
        grants_at(base, Some(body), 0),
        "the local body still owes every workplace its full grant, including City PD"
    );
    let (cap_before, cash_before) = public_cap_and_cash(base, body);
    let (cap_after, cash_after) = public_cap_and_cash(&granted, body);
    assert_eq!(cap_after, cap_before);
    assert_eq!(
        cash_after,
        cash_before - i128::from(policy.working_capital_periods) * row + row,
        "the first grant is already in the local treasury"
    );
    let national_before = public_cap_and_cash(base, fund).1;
    let national_after = public_cap_and_cash(&granted, fund).1;
    assert_eq!(
        cash_before + national_before,
        cash_after + national_after,
        "the two treasuries use the same reserve periods here"
    );
    // No other part's rows move.
    for (other, domain) in &parts {
        if domain.public_account() != body {
            assert_eq!(
                public_cap_and_cash(&granted, domain.public_account()),
                public_cap_and_cash(base, domain.public_account()),
                "{other}"
            );
            assert_eq!(
                grants_at(&granted, Some(domain.public_account()), 0),
                grants_at(base, Some(domain.public_account()), 0),
                "{other}"
            );
        }
    }
    // A row above the part's grants, and a row for a part with no funded provider.
    assert!(refused_as_policy(&programmed_text(
        "",
        &grant_row(&label, total + 1)
    )));
    let labels: BTreeSet<String> = parts.keys().cloned().collect();
    let witness = base.national_generation().expect("the witness");
    let no_part = witness
        .counties
        .iter()
        .map(|county| county.controls.county.as_str().to_owned())
        .find(|geoid| !labels.contains(geoid))
        .expect("a county that is no part");
    assert!(refused_as_policy(&programmed_text(
        "",
        &grant_row(&no_part, 1)
    )));
}

/// The household accounts' class at the opening, by the fixture's own facts: a collective residence, an
/// account with no one at work, and an earning account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Residence,
    NoEarner,
    Earning,
}

fn employed_by_household(
    catalog: &CapturedEconomicCatalog,
) -> BTreeMap<FinalDemandPrincipalId, u64> {
    let mut employed: BTreeMap<_, u64> = BTreeMap::new();
    for member in catalog
        .opening()
        .staffing
        .iter()
        .flat_map(|pool| &pool.members)
    {
        *employed.entry(member.member.household_id()).or_default() += member.employed;
    }
    employed
}

fn class_of(row: &EconomicHouseholdSeed, employed: u64) -> Class {
    if row.kind == HouseholdKind::CollectiveResidence {
        Class::Residence
    } else if employed == 0 {
        Class::NoEarner
    } else {
        Class::Earning
    }
}

fn recipients_of(catalog: &CapturedEconomicCatalog, key: &str) -> BTreeSet<FinalDemandPrincipalId> {
    catalog
        .opening()
        .institutions
        .programs
        .iter()
        .find(|program| program.key.as_str() == key)
        .map(|program| program.recipients.iter().copied().collect())
        .unwrap_or_default()
}

#[test]
fn every_domestic_account_is_in_its_programs() {
    let catalog = programmed();
    let employed = employed_by_household(catalog);
    let (no_earner, laid_off, residence) = (
        recipients_of(catalog, "no_earner"),
        recipients_of(catalog, "laid_off"),
        recipients_of(catalog, "residence"),
    );
    let mut seen = BTreeMap::<&str, u64>::new();
    for row in &catalog.opening().households {
        let id = row.principal_id;
        let domestic = matches!(row.location, EconomicLocation::County(_));
        let at_work = employed.get(&id).copied().unwrap_or(0);
        let class = class_of(row, at_work);
        let (n, l, r) = (
            no_earner.contains(&id),
            laid_off.contains(&id),
            residence.contains(&id),
        );
        if !domestic {
            assert!(!n && !l && !r, "a foreign account is no recipient");
            continue;
        }
        match class {
            Class::NoEarner => {
                assert_eq!((n, l, r), (row.persons > 0, false, false), "{id:?}");
                *seen.entry("no_earner").or_default() += u64::from(n);
            }
            Class::Earning => {
                assert_eq!((n, l, r), (false, true, false), "{id:?}");
                *seen.entry("earning").or_default() += 1;
            }
            Class::Residence => {
                assert!(!n && l, "{id:?}");
                assert_eq!(r, row.persons > at_work, "{id:?}");
                *seen.entry("residence").or_default() += u64::from(r);
            }
        }
    }
    println!("recipients: {seen:?}");
    assert!(seen.values().all(|count| *count > 0), "{seen:?}");
}

/// What the account's needs cost, from its purchase rows and its sellers' offers.
fn needs_cost_of(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    row: &EconomicHouseholdSeed,
) -> i128 {
    let opening = catalog.opening();
    let mut cost = 0_i128;
    for need in &policy.household_needs {
        if row.kind == HouseholdKind::CollectiveResidence
            && need.basis == HouseholdNeedBasis::Households
        {
            continue;
        }
        let count = match need.basis {
            HouseholdNeedBasis::Persons => row.persons,
            HouseholdNeedBasis::Households => row.households,
        };
        let good = &policy.commodities[&need.key];
        let seller = opening
            .policies
            .household_purchases
            .iter()
            .find(|p| {
                (p.principal_id, p.good_id, p.unit_id)
                    == (row.principal_id, good.good_id, good.unit_id)
            })
            .expect("a need has a purchase row")
            .retailer_site_id;
        let offer = opening
            .policies
            .offers
            .iter()
            .find(|o| (o.site_id, o.good_id, o.unit_id) == (seller, good.good_id, good.unit_id))
            .expect("the seller offers the good");
        cost += i128::from(count * need.units_per_basis) * offer.unit_price.micro_units();
    }
    cost
}

/// What county support pays the account a period: its reserve persons times a period of the food need.
fn support_of(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    row: &EconomicHouseholdSeed,
) -> i128 {
    let reserve: u64 = catalog
        .opening()
        .staffing
        .iter()
        .flat_map(|pool| &pool.members)
        .filter(|m| {
            m.member.household_id() == row.principal_id && m.member.residence() == row.location
        })
        .map(|m| m.reserve)
        .sum();
    let food = policy.commodities["food"]
        .price
        .as_ref()
        .expect("a price")
        .opening;
    let units = policy
        .household_needs
        .iter()
        .find(|need| need.key == "food")
        .expect("food is a need")
        .units_per_basis;
    i128::from(reserve * policy.financial.reserve_food_support_periods * units) * food.micro_units()
}

/// ceil(numerator / divisor) for a divisor above 0, at least 1.
fn ceil_at_least_one(numerator: i128, divisor: i128) -> i128 {
    if numerator <= 0 {
        1
    } else {
        ((numerator - 1) / divisor + 1).max(1)
    }
}

#[test]
fn each_account_is_paid_its_own_needs() {
    let catalog = programmed();
    let policy = NationalGamePolicy::parse(&programmed_text("", "")).expect("the text admits");
    let opening = catalog.opening();
    let employed = employed_by_household(catalog);
    let households: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|row| (row.principal_id, row))
        .collect();
    let carved: BTreeSet<_> = catalog
        .national_aid_capture()
        .map(|aid| aid.children.iter().map(|child| child.principal).collect())
        .unwrap_or_default();
    let mut carved_recipients = 0_u64;
    let mut programs_of_own_needs = 0;
    for program in &opening.institutions.programs {
        let PublicProgramTerms::PerPersonOwn { share_bps } = program.terms else {
            assert_eq!(program.key.as_str(), "laid_off");
            continue;
        };
        programs_of_own_needs += 1;
        assert_eq!(share_bps, 10_000);
        assert_eq!(program.own_amounts.len(), program.recipients.len());
        let residence = program.key.as_str() == "residence";
        let mut amounts: Vec<i128> = Vec::new();
        for (id, own) in program.recipients.iter().zip(&program.own_amounts) {
            let row = households[id];
            assert!(row.persons > 0, "an account of no persons is no recipient");
            let persons = i128::from(row.persons);
            let cost = needs_cost_of(catalog, &policy, row);
            let support = support_of(catalog, &policy, row);
            let own = own.micro_units();
            amounts.push(own);
            let income = own * persons + support;
            if residence {
                let jobless = persons - i128::from(employed.get(id).copied().unwrap_or(0));
                assert!(jobless > 0);
                // Needs of the jobless residents over persons: cost x jobless / persons.
                let numerator = cost * jobless - support * persons;
                assert_eq!(
                    own,
                    ceil_at_least_one(numerator, persons * persons),
                    "{id:?}"
                );
                if own > 1 {
                    assert!(
                        income * persons >= cost * jobless,
                        "{id:?} covers its needs"
                    );
                    assert!(
                        income * persons < cost * jobless + persons * persons,
                        "{id:?} is paid above its needs"
                    );
                }
            } else {
                assert_eq!(
                    own,
                    ceil_at_least_one(cost - support, persons),
                    "{} {id:?}: cost {cost} support {support} persons {persons} at {}",
                    program.key.as_str(),
                    row.location
                );
                if own > 1 {
                    assert!(income >= cost, "{id:?} covers its needs");
                    assert!(income < cost + persons, "{id:?} is paid above its needs");
                }
                carved_recipients += u64::from(carved.contains(id));
            }
        }
        amounts.sort_unstable();
        println!(
            "{}: lowest {} median {} highest {} micros a person over {} recipients",
            program.key.as_str(),
            amounts[0],
            amounts[amounts.len() / 2],
            amounts[amounts.len() - 1],
            amounts.len()
        );
    }
    assert_eq!(programs_of_own_needs, 2, "no_earner and residence");
    println!("carved no-earner recipients: {carved_recipients}");
    assert!(
        carved_recipients > 0,
        "Wayne's carved accounts are recipients"
    );
}

/// What a program owes at the opening, by the engine's rule at each recipient's persons.
fn dues_of(catalog: &CapturedEconomicCatalog) -> i128 {
    let opening = catalog.opening();
    let persons: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|row| (row.principal_id, i128::from(row.persons)))
        .collect();
    let mut dues = 0_i128;
    for program in &opening.institutions.programs {
        match program.terms {
            PublicProgramTerms::PerPerson { amount_per_person } => {
                dues += program
                    .recipients
                    .iter()
                    .map(|id| amount_per_person.micro_units() * persons[id])
                    .sum::<i128>();
            }
            PublicProgramTerms::PerPersonOwn { share_bps } => {
                dues += program
                    .recipients
                    .iter()
                    .zip(&program.own_amounts)
                    .map(|(id, own)| {
                        own.micro_units() * persons[id] * i128::from(share_bps) / 10_000
                    })
                    .sum::<i128>();
            }
            PublicProgramTerms::AfterLayoff { .. }
            | PublicProgramTerms::FoodAid { .. }
            | PublicProgramTerms::Preference
            | PublicProgramTerms::SetAside => {}
        }
    }
    dues
}

fn fund_cash_and_budget(catalog: &CapturedEconomicCatalog) -> (i128, i128) {
    let opening = catalog.opening();
    let fund = national_economy::fund_account();
    let cash = opening
        .institutional_cash
        .iter()
        .find(|row| row.id == AccountId::Public(fund))
        .expect("the fund holds cash")
        .cash
        .micro_units();
    let budgets: Vec<_> = opening
        .institutions
        .public_budgets
        .iter()
        .filter(|row| row.public_account == fund)
        .collect();
    assert_eq!(budgets.len(), 1, "one budget for the fund");
    assert_eq!(budgets[0].rule, PublicSpendingRule::CashInProportion);
    assert_eq!(budgets[0].period_cap.micro_units(), 0);
    assert_eq!(budgets[0].cash_floor.micro_units(), 0);
    assert_eq!(
        opening
            .institutions
            .locations
            .iter()
            .filter(|row| row.account == AccountId::Public(fund))
            .count(),
        1
    );
    assert!(opening.institutions.layoffs.is_empty(), "no layoff record");
    let grants: i128 = opening
        .institutions
        .public_allocations
        .iter()
        .filter(|row| row.public_account == fund)
        .map(|row| row.amount_per_period.micro_units())
        .sum();
    // Two program periods remain at the fund. The first grant period
    // already sits in the recipient treasuries.
    (cash, 2 * dues_of(catalog) + grants)
}

#[test]
fn the_fund_opens_with_two_periods_less_the_grants_already_advanced() {
    for (name, catalog) in [("rebuilt", captured()), ("programmed", programmed())] {
        let (cash, expected) = fund_cash_and_budget(catalog);
        println!("{name}: the fund opens with {cash} micros");
        assert_eq!(cash, expected, "{name}");
        assert!(cash > 0, "{name}");
    }
}

#[test]
fn the_campaign_credits_each_grant_to_its_own_public_budget_once() {
    let catalog = campaign_catalog();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let parts = parts(catalog);
    let fund = national_economy::fund_account();
    let mut expected: BTreeMap<_, _> = policy
        .place_grants
        .iter()
        .map(|grant| (parts[&grant.part].public_account(), grant.amount_per_period))
        .collect();
    assert!(!expected.is_empty());
    assert_eq!(expected.len(), policy.place_grants.len());
    let rows = &catalog.opening().institutions.public_allocations;
    for transfer in rows.iter().filter(|r| r.public_account == fund) {
        let AccountId::Public(body) = transfer.recipient else {
            panic!("the fund must pay a place");
        };
        let grant = expected.remove(&body).expect("one grant per named part");
        assert_eq!(transfer.treatment, PublicTransferTreatment::PlaceGrant);
        assert_eq!(transfer.priority, PLACE_GRANT_PRIORITY);
        assert_eq!(transfer.amount_per_period, grant);
        let local_obligations: i128 = rows
            .iter()
            .filter(|r| r.public_account == body)
            .map(|r| r.amount_per_period.micro_units())
            .sum();
        let (cap, cash) = public_cap_and_cash(catalog, body);
        assert_eq!(cap, local_obligations);
        let advanced = grant.micro_units();
        assert_eq!(
            cash,
            (cap - advanced) * i128::from(policy.working_capital_periods) + advanced
        );
    }
    assert!(expected.is_empty());
}

#[test]
fn a_short_fund_cuts_the_grants_first() {
    let base = programmed();
    let parts = parts(base);
    let (label, _, funded_grants) = wayne_part(base, &parts);
    let row = funded_grants.values().sum::<i128>() / 2;
    let text = programmed_text("", &grant_row(&label, row));
    let catalog = capture_text(&text).expect("the grant admits");
    let fund = national_economy::fund_account();
    let rows: Vec<_> = catalog
        .opening()
        .institutions
        .public_allocations
        .iter()
        .filter(|r| r.public_account == fund)
        .collect();
    assert_ne!(rows.len(), 0, "rows exist");
    assert!(rows.iter().all(|r| r.priority == PLACE_GRANT_PRIORITY));
    assert!(catalog
        .opening()
        .institutions
        .programs
        .iter()
        .all(|program| program.rank <= 255));
}

#[test]
fn the_support_unit_is_a_period_of_food() {
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let unit = i128::from(policy.financial.reserve_food_support_periods)
        * i128::from(
            policy
                .household_needs
                .iter()
                .find(|need| need.key == "food")
                .expect("food is a need")
                .units_per_basis,
        )
        * policy.commodities["food"]
            .price
            .as_ref()
            .expect("a price")
            .opening
            .micro_units();
    let opening = catalog.opening();
    let rows: Vec<_> = opening
        .institutions
        .public_allocations
        .iter()
        .filter(|r| r.treatment == PublicTransferTreatment::HouseholdIncomeSupport)
        .collect();
    assert_ne!(rows.len(), 0, "rows exist");
    let mut domestic = 0_u64;
    for row in rows {
        let AccountId::Household(id) = row.recipient else {
            panic!("support pays a household");
        };
        let account = opening
            .households
            .iter()
            .find(|h| h.principal_id == id)
            .expect("the household");
        if !matches!(account.location, EconomicLocation::County(_)) {
            continue; // a region abroad is paid at its own price scale
        }
        domestic += 1;
        let reserve: u64 = opening
            .staffing
            .iter()
            .flat_map(|pool| &pool.members)
            .filter(|m| m.member.household_id() == id && m.member.residence() == account.location)
            .map(|m| m.reserve)
            .sum();
        assert_eq!(
            row.amount_per_period.micro_units(),
            i128::from(reserve) * unit,
            "{id:?} at {} holds {} persons, reserve {reserve}, unit {unit}",
            account.location,
            account.persons
        );
    }
    assert!(domestic > 0);
}

#[test]
fn a_public_provider_s_grant_covers_its_wear() {
    // A grant is payroll + inputs + wear - receipts (never below 0), recomputed from the opening's own rows.
    // The wear is the machines `ceil(force / workers_per_machine)` of public provision at the machine's
    // opening price over the life in periods, rounded up (`opening/equipment.rs` `wear`).
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let opening = catalog.opening();
    let price_of = |good: GoodId| {
        policy
            .commodities
            .values()
            .find(|c| c.good_id == good)
            .and_then(|c| c.price.as_ref())
            .expect("a priced good")
            .opening
            .micro_units()
    };
    let GameMachines::Workers {
        workers_per_machine,
        life_periods,
    } = &policy.equipment.machines
    else {
        panic!("the scenario counts workers a machine");
    };
    let workers = workers_per_machine[&EconomicFunction::PublicProvisioning];
    let life = i128::from(life_periods[&EconomicFunction::PublicProvisioning]);
    let mut force: BTreeMap<SiteId, u64> = BTreeMap::new();
    for pool in &opening.staffing {
        *force.entry(pool.pool.site_id()).or_default() += pool.pool.labor_force();
    }
    let grants = grants_at(catalog, None, 0);
    assert!(grants_at(catalog, None, PLACE_GRANT_PRIORITY).is_empty());
    let (mut checked, mut machines) = (0_u64, 0_i128);
    for site in opening.sites.iter().filter(|site| {
        site.function == EconomicFunction::PublicProvisioning
            && matches!(site.location, EconomicLocation::County(_))
    }) {
        let Some((_, grant)) = grants.get(&site.site_id) else {
            continue;
        };
        let process = &site.processes[0];
        let recipe = opening
            .recipes
            .iter()
            .find(|r| r.id == process.recipe)
            .expect("the recipe");
        let batches = i128::from(process.planned_batches);
        let inputs: i128 = recipe
            .inputs
            .iter()
            .map(|i| batches * i128::from(i.quantity) * price_of(i.good_id))
            .sum();
        let receipts =
            batches * i128::from(recipe.output.quantity) * price_of(recipe.output.good_id);
        let without_wear = payroll_of(catalog, site) + inputs - receipts;
        let wear = grant - without_wear;
        assert!(
            wear >= 0,
            "{}: the grant {grant} covers more than payroll {} and inputs {inputs} less receipts {receipts} at {batches} batches",
            site.label,
            payroll_of(catalog, site)
        );
        let site_machines = i128::from(force[&site.site_id].div_ceil(workers));
        // The machines are carried at the price of the process's own maker where it has one (Task 14c).
        let (price, _) = machine_price_of(catalog, &policy, process.process_id);
        assert_eq!(
            wear,
            (site_machines * price + life - 1) / life,
            "{}: wear comes in machines",
            site.label
        );
        machines += site_machines;
        checked += 1;
    }
    println!("public providers checked: {checked}; machines worn: {machines}");
    assert!(checked > 0 && machines > 0);
}

// ---- Task 14c: an owner's work is paid out; a machine is carried at its maker's price ----

#[test]
fn an_owner_s_work_may_be_paid_out() {
    // A site's payout cap is its opening cash plus one period of its unpaid work at its own wage:
    // `(persons at work - paid employees) x 160 x wage`. The paid employees are the members with a wage term.
    let catalog = captured();
    let opening = catalog.opening();
    let caps: BTreeMap<SiteId, i128> = opening
        .institutions
        .distributions
        .iter()
        .map(|row| (row.issuer_site_id, row.period_cap.micro_units()))
        .collect();
    let (mut with_unpaid, mut added, mut checked, mut workers) = (0_u64, 0_i128, 0_u64, 0_u64);
    for site in opening
        .sites
        .iter()
        .filter(|site| matches!(site.location, EconomicLocation::County(_)))
    {
        let Some(cap) = caps.get(&site.site_id) else {
            continue;
        };
        let wages: BTreeSet<_> = opening
            .employment
            .iter()
            .filter(|term| term.site_id == site.site_id)
            .filter(|term| matches!(term.compensation, LaborCompensation::Wage(_)))
            .map(|term| term.member_id)
            .collect();
        let unpaid: u64 = opening
            .staffing
            .iter()
            .filter(|pool| pool.workplace == site.subject)
            .flat_map(|pool| pool.members.iter())
            .filter(|member| !wages.contains(&member.member.member_id()))
            .map(|member| member.employed)
            .sum();
        let wage = catalog
            .national_workplace_wage(site.site_id)
            .expect("a domestic site has its wage")
            .micro_units();
        let extra = i128::from(unpaid) * WORK_HOURS_PER_PERSON * wage;
        assert_eq!(
            *cap,
            site.opening_cash.micro_units() + extra,
            "{}: {unpaid} persons with no wage at {wage}",
            site.label
        );
        checked += 1;
        if unpaid > 0 {
            with_unpaid += 1;
            added += extra;
            workers += unpaid;
        }
    }
    println!(
        "sites with a payout row: {checked}; with unpaid persons: {with_unpaid} ({workers} persons); the caps add {added} micros a period"
    );
    assert!(with_unpaid > 0);
}

/// A machine's life in batches of a process, and the price it is carried at: the supplier's posted price of
/// equipment where the process has an investment policy, the scenario's opening price where it has none.
fn machine_price_of(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    process: ProcessId,
) -> (i128, Option<SiteId>) {
    let equipment_good = &policy.commodities["equipment"];
    let own = equipment_good
        .price
        .as_ref()
        .expect("a price")
        .opening
        .micro_units();
    let Some(row) = productive_equipment(catalog)
        .investment_policies
        .iter()
        .find(|row| row.process_id == process)
    else {
        return (own, None);
    };
    let offer = catalog
        .opening()
        .policies
        .offers
        .iter()
        .find(|offer| {
            offer.site_id == row.supplier_site_id && offer.good_id == equipment_good.good_id
        })
        .expect("a maker of equipment offers it");
    (offer.unit_price.micro_units(), Some(row.supplier_site_id))
}

#[test]
fn a_machine_is_carried_at_its_maker_s_price() {
    // A cohort of `m` machines at age `a` per cent carries `c = floor(m x price x a / 100)` and has
    // `r = max(1, floor(life x m x a / 100))` batches of service left. With `A = life x m x a / 100`:
    // `c x life = price x A - e1 x life` and `price x r = price x A - e2 x price` (e1, e2 in [0, 1)),
    // and a clamp of `r` to 1 adds under one price. So `|c x life - price x r| < life + price`.
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let equipment = productive_equipment(catalog);
    let opening = catalog.opening();
    let life_of: BTreeMap<_, _> = equipment
        .definitions
        .iter()
        .map(|d| (d.id, i128::from(d.service_batches_per_unit)))
        .collect();
    let definition_of: BTreeMap<_, _> = equipment
        .bindings
        .iter()
        .map(|b| (b.process_id, b.definition_id))
        .collect();
    let carrying: BTreeMap<_, i128> = opening
        .equipment
        .iter()
        .map(|row| (row.asset, row.amount.micro_units()))
        .collect();
    let site_of: BTreeMap<_, _> = opening
        .sites
        .iter()
        .flat_map(|site| site.processes.iter().map(move |p| (p.process_id, site)))
        .collect();
    let (mut at_home, mut abroad_machines, mut home_machines) = (0_i128, 0_i128, 0_u64);
    let (mut carried_home, mut carried_abroad, mut cohorts) = (0_i128, 0_i128, 0_u64);
    for cohort in &opening.equipment_position.cohorts {
        let (price, supplier) = machine_price_of(catalog, &policy, cohort.process_id);
        let life = life_of[&definition_of[&cohort.process_id]];
        let value = carrying[&EquipmentAssetId::Installed(cohort.id)];
        let difference =
            (value * life - price * i128::from(cohort.remaining_service_batches)).abs();
        assert!(
            difference < life + price,
            "{}: carried {value}, {} batches left of {life}, price {price}",
            site_of[&cohort.process_id].label,
            cohort.remaining_service_batches
        );
        let domestic = matches!(
            site_of[&cohort.process_id].location,
            EconomicLocation::County(_)
        );
        let maker_abroad = supplier.is_some_and(|maker| {
            opening
                .sites
                .iter()
                .find(|site| site.site_id == maker)
                .is_some_and(|site| !matches!(site.location, EconomicLocation::County(_)))
        });
        if domestic {
            home_machines += cohort.units;
            carried_home += value;
            if maker_abroad {
                abroad_machines += i128::from(cohort.units);
            }
        } else {
            carried_abroad += value;
        }
        at_home += i128::from(supplier.is_some());
        cohorts += 1;
    }
    println!(
        "cohorts {cohorts} ({at_home} at a maker's price); domestic machines {home_machines}, of them carried at a price abroad {abroad_machines}; carrying values at home {carried_home} and abroad {carried_abroad} micros"
    );
    assert!(at_home > 0 && abroad_machines > 0);
}

/// A life no game reaches (`opening/equipment.rs` `SOLE_MAKER_LIFE`).
const SOLE_MAKER_LIFE: i128 = 1_000;

#[test]
fn a_lone_maker_of_machines_keeps_its_own() {
    let catalog = captured();
    let equipment = productive_equipment(catalog);
    let opening = catalog.opening();
    let domestic = |location: EconomicLocation| matches!(location, EconomicLocation::County(_));
    let site_by_id: BTreeMap<_, _> = opening.sites.iter().map(|s| (s.site_id, s)).collect();
    let life_of: BTreeMap<_, _> = equipment
        .definitions
        .iter()
        .map(|d| (d.id, i128::from(d.service_batches_per_unit)))
        .collect();
    let definition_of: BTreeMap<_, _> = equipment
        .bindings
        .iter()
        .map(|b| (b.process_id, b.definition_id))
        .collect();
    let policy_of: BTreeMap<_, _> = equipment
        .investment_policies
        .iter()
        .map(|p| (p.process_id, p))
        .collect();
    let mut machines_of = BTreeMap::<_, u64>::new();
    for cohort in &opening.equipment_position.cohorts {
        *machines_of.entry(cohort.process_id).or_default() += cohort.units;
    }
    // The trade's ordinary life: that of a county's maker of machines.
    let ordinary = opening
        .sites
        .iter()
        .find(|s| s.function == EconomicFunction::CapitalGoods && domestic(s.location))
        .and_then(|s| s.processes.first())
        .map(|p| life_of[&definition_of[&p.process_id]])
        .expect("a county's maker of machines");
    let (mut lone, mut lone_machines, mut abroad_policies, mut domestic_without) =
        (0_u64, 0_u64, 0_u64, 0_u64);
    for site in &opening.sites {
        let Some(process) = site.processes.first().map(|p| p.process_id) else {
            continue;
        };
        let machines = machines_of.get(&process).copied().unwrap_or(0);
        let policy = policy_of.get(&process);
        if let Some(policy) = policy {
            let maker = site_by_id[&policy.supplier_site_id];
            assert!(
                domestic(site.location) || !domestic(maker.location),
                "{}: a buyer outside the counties has a maker in a county",
                site.label
            );
        }
        if machines == 0 {
            continue;
        }
        if domestic(site.location) {
            assert!(
                policy.is_some(),
                "{}: a domestic process with machines has a policy",
                site.label
            );
            domestic_without += u64::from(policy.is_none());
        } else if site.function == EconomicFunction::CapitalGoods {
            assert!(policy.is_none(), "{}: a lone maker buys none", site.label);
            let life = life_of[&definition_of[&process]];
            assert_eq!(life, SOLE_MAKER_LIFE * ordinary, "{}", site.label);
            for cohort in opening
                .equipment_position
                .cohorts
                .iter()
                .filter(|c| c.process_id == process)
            {
                assert!(
                    i128::from(cohort.remaining_service_batches) <= life * i128::from(cohort.units),
                    "{}: service fits the life",
                    site.label
                );
            }
            lone += 1;
            lone_machines += machines;
        } else {
            let policy = policy.unwrap_or_else(|| panic!("{}: has a policy", site.label));
            assert_eq!(
                site_by_id[&policy.supplier_site_id].location, site.location,
                "{}: its maker is in its own place",
                site.label
            );
            abroad_policies += 1;
        }
    }
    println!(
        "lone makers {lone} with {lone_machines} machines; other processes outside the counties with a policy {abroad_policies}; domestic processes with machines and no policy {domestic_without}"
    );
    assert_eq!(lone, 17, "twelve regions and five dependencies");
}

// ---- Task 6: machines by trade, of every age, for the whole workforce ----

/// The fixture's productive equipment, as the compiler wrote it.
fn productive_equipment(catalog: &CapturedEconomicCatalog) -> &ProductiveEquipment {
    let CatalogCapacity::Rolling(RollingProcessSupply::Equipment(equipment)) =
        &catalog.opening().capacity
    else {
        panic!("the fixture has rolling equipment");
    };
    equipment
}

fn workers_per_machine() -> BTreeMap<EconomicFunction, u64> {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture's policy");
    let GameMachines::Workers {
        workers_per_machine,
        ..
    } = policy.equipment.machines
    else {
        panic!("the fixture counts workers a machine");
    };
    workers_per_machine
}

#[test]
fn the_engine_admits_a_definition_per_trade() {
    let catalog = captured();
    let equipment = productive_equipment(catalog);
    // One definition a trade, and one more: the machine of a place's only maker of machines (Task 14c),
    // which has no installation input.
    assert_eq!(
        equipment.definitions.len(),
        19,
        "a definition a trade and the sole maker's"
    );
    let good = equipment.definitions[0].equipment_good_id;
    assert!(equipment
        .definitions
        .iter()
        .all(|d| d.equipment_good_id == good));
    assert_eq!(equipment.installation_inputs.len(), 18);
    let mut without_inputs = 0;
    for definition in &equipment.definitions {
        let rows: Vec<_> = equipment
            .installation_inputs
            .iter()
            .filter(|input| input.definition_id == definition.id)
            .collect();
        if rows.is_empty() {
            without_inputs += 1;
            continue;
        }
        assert_eq!(rows.len(), 1, "each definition has its own input row");
        assert_eq!(rows[0].quantity_per_equipment_unit, 4);
    }
    assert_eq!(
        without_inputs, 1,
        "only the sole maker's definition has none"
    );
    // The foundation admits the material catalog: `MaterialCatalog::try_new` returns `Ok`.
    capture_text(fixture_text())
        .expect("the fixture captures again")
        .create_foundation(
            ReplaySessionId::try_from("twelve-trade-machines").expect("session identity"),
            ReplaySeed::new(6),
        )
        .expect("the foundation admits every definition");
}

/// Per site with a process: its machines (the cohorts' units) and its labor force.
fn machines_and_force(
    catalog: &CapturedEconomicCatalog,
) -> Vec<(EconomicFunction, u64, u64, bool)> {
    let opening = catalog.opening();
    let mut units = BTreeMap::<_, u64>::new();
    for cohort in &opening.equipment_position.cohorts {
        *units.entry(cohort.process_id).or_default() += cohort.units;
    }
    let force: BTreeMap<SiteId, u64> = opening
        .staffing
        .iter()
        .map(|s| (s.pool.site_id(), s.pool.labor_force()))
        .collect();
    opening
        .sites
        .iter()
        .filter(|site| !site.processes.is_empty())
        .map(|site| {
            (
                site.function,
                units
                    .get(&site.processes[0].process_id)
                    .copied()
                    .unwrap_or(0),
                force.get(&site.site_id).copied().unwrap_or(0),
                matches!(site.location, EconomicLocation::County(_)),
            )
        })
        .collect()
}

#[test]
fn coarsened_sites_have_machines_for_their_force() {
    let workers = workers_per_machine();
    let rows = machines_and_force(captured());
    let mut checked = 0_u64;
    for (function, machines, force, domestic) in rows {
        if !domestic {
            continue;
        }
        assert_eq!(
            machines,
            force.div_ceil(workers[&function]),
            "{function:?}: {force} workers"
        );
        checked += 1;
    }
    println!("domestic sites with a process: {checked}");
    assert!(checked > 0);
}

/// Pinned once from the first run: the domestic processes with machines and the cohorts they open with.
const PROCESSES_WITH_MACHINES: u64 = 5_017;
const OPENING_COHORTS: u64 = 74_889;
/// Thirteen four-week periods to the year (ADR257).
const PERIODS_PER_YEAR: u64 = 13;

/// A count of machines: (machines, due within the first year, due in the first period, worn in the first
/// period in millionths of a machine, cohorts with one batch of service left, their machines).
type Count = (u128, u128, u128, u128, u64, u128);

/// One line of counts a trade.
fn print_trades(by_trade: &BTreeMap<String, Count>) {
    for (trade, (m, d, o, w, c1, m1)) in by_trade {
        println!(
            "{trade}: machines {m}; due within a year {d}; due in the first period {o}; worn {w} millionths; cohorts with one batch left {c1}, their machines {m1}"
        );
    }
}

#[test]
fn about_one_machine_in_a_hundred_is_due() {
    // The cohorts age as the engine ages them (ADR371; `babylon-material-circuit`, `valuation/equipment.rs`
    // `age`): every cohort, run or idle, spends `min(units x batches_per_unit_per_period,
    // remaining_service_batches)` a period, and a cohort left with no service retires, its machines due. The
    // planned batches still fit the cohorts' nameplate in the opening's stored order.
    let catalog = captured();
    let equipment = productive_equipment(catalog);
    let definitions: BTreeMap<_, _> = equipment.definitions.iter().map(|d| (d.id, d)).collect();
    let definition_of: BTreeMap<_, _> = equipment
        .bindings
        .iter()
        .map(|b| (b.process_id, b.definition_id))
        .collect();
    let mut planned = BTreeMap::new();
    let mut trade_of = BTreeMap::new();
    for site in catalog
        .opening()
        .sites
        .iter()
        .filter(|s| matches!(s.location, EconomicLocation::County(_)))
    {
        for process in &site.processes {
            planned.insert(process.process_id, process.planned_batches);
            trade_of.insert(process.process_id, format!("{:?}", site.function));
        }
    }
    let cohorts: Vec<_> = catalog
        .opening()
        .equipment_position
        .cohorts
        .iter()
        .filter(|c| planned.contains_key(&c.process_id))
        .collect();
    assert!(
        cohorts.iter().all(|c| c.usable_from_period == 1),
        "every cohort is in use from the first period"
    );
    // The engine's `cohorts_for` range depends on the stored order being (process_id, id).
    let stored = &catalog.opening().equipment_position.cohorts;
    assert!(stored
        .windows(2)
        .all(|w| (w[0].process_id, w[0].id) < (w[1].process_id, w[1].id)));
    // The counts, by trade.
    let mut by_trade: BTreeMap<String, Count> = BTreeMap::new();
    let mut worn_by_process: BTreeMap<_, u128> = BTreeMap::new();
    let mut left: BTreeMap<_, u64> = planned.clone();
    for cohort in &cohorts {
        let definition = definitions[&definition_of[&cohort.process_id]];
        let rate = definition.batches_per_unit_per_period;
        let row = by_trade
            .entry(trade_of[&cohort.process_id].clone())
            .or_default();
        let nameplate = cohort.units * rate;
        row.0 += u128::from(cohort.units);
        if cohort.remaining_service_batches <= nameplate * PERIODS_PER_YEAR {
            row.1 += u128::from(cohort.units);
        }
        if cohort.remaining_service_batches <= nameplate {
            row.2 += u128::from(cohort.units);
        }
        let remaining = left.get_mut(&cohort.process_id).expect("a planned process");
        *remaining -= (*remaining).min(nameplate.min(cohort.remaining_service_batches));
        if cohort.remaining_service_batches == 1 {
            row.4 += 1;
            row.5 += u128::from(cohort.units);
        }
        *worn_by_process.entry(cohort.process_id).or_default() +=
            u128::from(nameplate.min(cohort.remaining_service_batches)) * 1_000_000
                / u128::from(definition.service_batches_per_unit);
    }
    assert!(
        left.values().all(|batches| *batches == 0),
        "every process's planned batches are used up: {left:?}"
    );
    for (process, worn) in &worn_by_process {
        by_trade.entry(trade_of[process].clone()).or_default().3 += worn;
    }
    let sum = |pick: fn(&Count) -> u128| by_trade.values().map(pick).sum::<u128>();
    let (machines, due, old, worn) = (sum(|c| c.0), sum(|c| c.1), sum(|c| c.2), sum(|c| c.3));
    let one_left: u64 = by_trade.values().map(|c| c.4).sum();
    let one_left_machines = sum(|c| c.5);
    println!(
        "all: machines {machines}; due within a year {due} ({} per 10,000 a period); due in the first period {old}; worn {worn} millionths; cohorts with one batch left {one_left}, their machines {one_left_machines}",
        due * 10_000 / machines / u128::from(PERIODS_PER_YEAR)
    );
    print_trades(&by_trade);
    let processes: BTreeSet<_> = cohorts.iter().map(|c| c.process_id).collect();
    println!(
        "processes with machines {}; cohorts {}",
        processes.len(),
        cohorts.len()
    );
    // The machines worn between 5 and 15 in 1,000 of the machines.
    assert!(worn * 1_000 >= machines * 1_000_000 * 5 && worn * 1_000 <= machines * 1_000_000 * 15);
    // Due in the first year, 5 to 15 in 1,000 a period: one period alone is lumpy, because a cohort's age is a whole percent of its life.
    let year = u128::from(PERIODS_PER_YEAR);
    assert!(due * 1_000 >= machines * 5 * year && due * 1_000 <= machines * 15 * year);
    assert_eq!(processes.len() as u64, PROCESSES_WITH_MACHINES);
    assert_eq!(cohorts.len() as u64, OPENING_COHORTS);
}

// ---- Task 5: trade by product ----

/// The scenario with its wants replaced by two (so that the shop buys consumer goods), and Canada's
/// consumer goods at 1,000 in its export shares. The imports are the text's own: food 1,193, consumer goods
/// 5,000 and equipment 3,124.
fn trade_text() -> String {
    let text = wants_text(2, "");
    let start = text.find("[counterpart.\"canada\"]").expect("canada");
    let end = start + text[start..].find("\n\n").expect("its blank line");
    let block = replace_once(
        &text[start..end],
        "consumer_goods = 339,",
        "consumer_goods = 1000,",
    );
    let changed = format!("{}{block}{}", &text[..start], &text[end..]);
    assert_ne!(changed, text);
    changed
}

fn traded() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| capture_text(&trade_text()).expect("the trading fixture captures"))
}

/// For each buyer of a good, its restocking rows as (supplier's location, cap).
fn restocking_rows(
    catalog: &CapturedEconomicCatalog,
    good: &str,
) -> BTreeMap<SiteId, Vec<(EconomicLocation, u64)>> {
    let policy = NationalGamePolicy::parse(&trade_text()).expect("the text admits");
    let good_id = policy.commodities[good].good_id;
    let opening = catalog.opening();
    let at: BTreeMap<SiteId, EconomicLocation> = opening
        .sites
        .iter()
        .map(|s| (s.site_id, s.location))
        .collect();
    let mut rows: BTreeMap<SiteId, Vec<_>> = BTreeMap::new();
    for row in opening
        .policies
        .replenishment
        .iter()
        .filter(|r| r.good_id == good_id)
    {
        rows.entry(row.buyer_site_id)
            .or_default()
            .push((at[&row.supplier_site_id], row.maximum_purchase));
    }
    rows
}

#[test]
fn imports_follow_each_product() {
    let catalog = traded();
    let policy = NationalGamePolicy::parse(&trade_text()).expect("the text admits");
    let at: BTreeMap<SiteId, EconomicLocation> = catalog
        .opening()
        .sites
        .iter()
        .map(|s| (s.site_id, s.location))
        .collect();
    for (good, share, pinned_under) in [("food", 1_193_u64, 1_u32), ("consumer_goods", 5_000, 0)] {
        // A workplace that sells the good for want of a shop in its place, and whose recipe takes it, has two needs
        // of it whose shares abroad are one row, each rounded down: its row abroad may be one unit under.
        let commodity = &policy.commodities[good];
        let sellers: BTreeSet<SiteId> = catalog
            .opening()
            .policies
            .household_purchases
            .iter()
            .filter(|row| (row.good_id, row.unit_id) == (commodity.good_id, commodity.unit_id))
            .map(|row| row.retailer_site_id)
            .collect();
        let function_of: BTreeMap<SiteId, EconomicFunction> = catalog
            .opening()
            .sites
            .iter()
            .map(|s| (s.site_id, s.function))
            .collect();
        let (mut checked, mut one_under) = (0_u32, 0_u32);
        for (buyer, rows) in restocking_rows(catalog, good) {
            if !matches!(at[&buyer], EconomicLocation::County(_)) {
                continue;
            }
            let foreign: u64 = rows
                .iter()
                .filter(|(from, _)| matches!(from, EconomicLocation::Foreign(_)))
                .map(|(_, cap)| cap)
                .sum();
            let required: u64 = rows.iter().map(|(_, cap)| cap).sum();
            if rows.len() < 2 || foreign == 0 {
                continue;
            }
            let floor = required * share / 10_000;
            assert!(foreign <= floor, "{good} {buyer:?} {rows:?}");
            let under = floor - foreign;
            // One unit under is allowed only for a buyer that sells goods AND whose recipe takes the good.
            let takes_it = policy
                .recipes
                .get(&function_of[&buyer])
                .is_some_and(|recipe| recipe.inputs.contains_key(good));
            let allowed = u64::from(sellers.contains(&buyer) && takes_it);
            assert!(under <= allowed, "{good} {buyer:?} {rows:?}: {under} under");
            one_under += u32::from(under == 1);
            checked += 1;
        }
        println!(
            "{good}: {checked} domestic buyers with a foreign second row, {one_under} one under"
        );
        assert!(checked > 0, "{good}");
        assert_eq!(one_under, pinned_under, "{good}: buyers one unit under");
    }
}

#[test]
fn a_foreign_buyer_takes_its_export_share() {
    let catalog = traded();
    let at: BTreeMap<SiteId, EconomicLocation> = catalog
        .opening()
        .sites
        .iter()
        .map(|s| (s.site_id, s.location))
        .collect();
    let canada = EconomicLocation::Foreign(ForeignCounterpart::Canada);
    let mut checked = 0;
    for (buyer, rows) in restocking_rows(catalog, "consumer_goods") {
        if at[&buyer] != canada || rows.len() < 2 {
            continue;
        }
        let home: u64 = rows
            .iter()
            .filter(|(from, _)| matches!(from, EconomicLocation::County(_)))
            .map(|(_, cap)| cap)
            .sum();
        let required: u64 = rows.iter().map(|(_, cap)| cap).sum();
        assert_eq!(home, required * 1_000 / 10_000, "{buyer:?}");
        checked += 1;
    }
    println!("Canadian buyers with a domestic row: {checked}");
    assert!(checked > 0);
}

#[test]
fn equipment_abroad_follows_its_share() {
    let catalog = traded();
    let equipment = productive_equipment(catalog);
    let at: BTreeMap<SiteId, EconomicLocation> = catalog
        .opening()
        .sites
        .iter()
        .map(|s| (s.site_id, s.location))
        .collect();
    let site_of: BTreeMap<_, _> = equipment
        .bindings
        .iter()
        .map(|b| (b.process_id, b.site_id))
        .collect();
    let (mut total, mut abroad, mut largest) = (0_u64, 0_u64, 0_u64);
    for policy in &equipment.investment_policies {
        if !matches!(
            at[&site_of[&policy.process_id]],
            EconomicLocation::County(_)
        ) {
            continue;
        }
        total += policy.replacement_target_units;
        if matches!(at[&policy.supplier_site_id], EconomicLocation::Foreign(_)) {
            abroad += policy.replacement_target_units;
            largest = largest.max(policy.replacement_target_units);
        }
    }
    let bound = total * 3_124 / 10_000;
    println!(
        "replacement machines {total}, bought abroad {abroad}, bound {bound}, largest {largest}"
    );
    assert!(abroad > 0 && abroad <= bound);
    assert!(
        abroad + largest >= bound,
        "within the largest process of it"
    );
}

#[test]
fn the_fixture_sends_no_equipment_abroad_by_share() {
    // The scenario with equipment out of its import shares (the text's own is 3,124).
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    let catalog = CATALOG.get_or_init(|| {
        captured_text(&replace_once(
            fixture_text(),
            "equipment = 3124, food = 1193,",
            "equipment = 0, food = 1193,",
        ))
    });
    let equipment = productive_equipment(catalog);
    let at: BTreeMap<SiteId, EconomicLocation> = catalog
        .opening()
        .sites
        .iter()
        .map(|s| (s.site_id, s.location))
        .collect();
    let site_of: BTreeMap<_, _> = equipment
        .bindings
        .iter()
        .map(|b| (b.process_id, b.site_id))
        .collect();
    assert!(equipment.investment_policies.iter().all(|p| {
        !matches!(at[&site_of[&p.process_id]], EconomicLocation::County(_))
            || matches!(at[&p.supplier_site_id], EconomicLocation::County(_))
    }));
}

/// Each county of the fixture's opening with the label of the part that keeps it, in county order.
fn county_labels(catalog: &CapturedEconomicCatalog) -> Vec<(String, String)> {
    let witness = catalog.national_generation().expect("the witness");
    let mut found: Vec<(String, String)> = witness
        .counties
        .iter()
        .map(|county| {
            let label = match county.destination {
                ContributionDestination::Detailed(geoid) => part_label(geoid, None),
                ContributionDestination::Representative {
                    catchment,
                    position,
                } => {
                    let hub = witness
                        .catchments
                        .iter()
                        .find(|c| c.id == catchment)
                        .expect("the catchment")
                        .key
                        .hub;
                    part_label(hub, Some(position))
                }
            };
            (county.controls.county.as_str().to_owned(), label)
        })
        .collect();
    found.sort();
    found
}

/// The number of places (hubs), the number of parts and a digest of every county's part, as hex.
fn places_and_digest(catalog: &CapturedEconomicCatalog) -> (usize, usize, String) {
    use sha2::{Digest, Sha256};
    use std::fmt::Write;
    let labels = county_labels(catalog);
    let parts: BTreeSet<&String> = labels.iter().map(|(_, label)| label).collect();
    let hubs: BTreeSet<&str> = parts
        .iter()
        .map(|label| label.split('/').next().expect("a hub"))
        .collect();
    let mut hasher = Sha256::new();
    for (county, label) in &labels {
        hasher.update(format!("{county}={label}\n").as_bytes());
    }
    let mut digest = String::new();
    for byte in hasher.finalize() {
        write!(digest, "{byte:02x}").expect("a string takes text");
    }
    (hubs.len(), parts.len(), digest)
}

const FIXTURE_PLACES: usize = 187;
const FIXTURE_PARTS: usize = 187;
const FIXTURE_PARTS_DIGEST: &str =
    "da5754911be533f71c201f1be0ab511dadbc0532918ff58219cf10bfa0514d73";

#[test]
fn the_fixture_keeps_its_places() {
    let (places, parts, digest) = places_and_digest(captured());
    println!("places {places}, parts {parts}, digest {digest}");
    assert_eq!(places, FIXTURE_PLACES);
    assert_eq!(parts, FIXTURE_PARTS);
    assert_eq!(digest, FIXTURE_PARTS_DIGEST);
}

#[test]
fn the_map_does_not_follow_the_food_recipe() {
    let text = std::str::from_utf8(FIXTURE).expect("the fixture is text");
    // The food recipe's batch (10,000 units in 251 hours) and the food need (28 a person) as the text has
    // them, each replaced by another. The new batch is made far more productive (25 hours for 10,000 units, about
    // ten times the units an hour), because a less productive one is now UnderCost at the nation's wage (O5, Task 14b).
    let recipe = "labor_hours_per_batch = 251\nmargin_bps = 1791\noutput = \"food\"\noutput_units_per_batch = 10000\n";
    let need = "[[household_needs]]\nbasis = \"persons\"\ngood = \"food\"\nunits_per_basis = 28\n";
    let changed = replace_once(
        &replace_once(
            text,
            recipe,
            "labor_hours_per_batch = 25\nmargin_bps = 1791\noutput = \"food\"\noutput_units_per_batch = 10000\n",
        ),
        need,
        "[[household_needs]]\nbasis = \"persons\"\ngood = \"food\"\nunits_per_basis = 1\n",
    );
    let other = capture_text(&changed).expect("the changed fixture captures");
    assert_eq!(county_labels(captured()), county_labels(&other));
    assert_eq!(
        captured()
            .national_generation()
            .expect("witness")
            .catchments,
        other.national_generation().expect("witness").catchments
    );
}

// ---- Task 7b: a buyer of a service is dealt its provider ----

/// Persons at work at each site: the employed of every member of the site's staffing pools.
fn persons_at_work(catalog: &CapturedEconomicCatalog) -> BTreeMap<SiteId, u64> {
    let mut work = BTreeMap::<SiteId, u64>::new();
    for pool in &catalog.opening().staffing {
        *work.entry(pool.pool.site_id()).or_default() += pool
            .members
            .iter()
            .map(|member| member.employed)
            .sum::<u64>();
    }
    work
}

fn state_of(location: EconomicLocation) -> [u8; 2] {
    let EconomicLocation::County(county) = location else {
        panic!("a domestic location is a county");
    };
    county.geoid().state_fips()
}

/// The domestic sites that make the service `key`, with the persons at work at each.
fn providers_of(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    key: &str,
) -> Vec<(SiteId, EconomicLocation, u64)> {
    let function = policy
        .recipes
        .iter()
        .find(|(_, recipe)| recipe.output == key)
        .map(|(function, _)| *function)
        .expect("a trade makes the service");
    let work = persons_at_work(catalog);
    catalog
        .opening()
        .sites
        .iter()
        .filter(|site| site.function == function && !site.processes.is_empty())
        .filter(|site| matches!(site.location, EconomicLocation::County(_)))
        .filter_map(|site| {
            let persons = work.get(&site.site_id).copied().unwrap_or(0);
            (persons > 0).then_some((site.site_id, site.location, persons))
        })
        .collect()
}

/// What each domestic buyer of the service `key` is dealt: its location, its provider and the units a period.
fn dealings(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    key: &str,
) -> Vec<(EconomicLocation, SiteId, u64)> {
    let opening = catalog.opening();
    let good = &policy.commodities[key];
    let households: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|row| (row.principal_id, row.location))
        .collect();
    let sites: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let mut rows = Vec::new();
    for row in &opening.policies.household_purchases {
        if (row.good_id, row.unit_id) != (good.good_id, good.unit_id) {
            continue;
        }
        let location = households[&row.principal_id];
        if matches!(location, EconomicLocation::County(_)) {
            rows.push((
                location,
                row.retailer_site_id,
                row.maximum_purchase / policy.retailer_buffer_periods,
            ));
        }
    }
    for row in &opening.policies.service_inputs {
        if (row.good_id, row.unit_id) != (good.good_id, good.unit_id) {
            continue;
        }
        let location = sites[&row.buyer_site_id];
        if matches!(location, EconomicLocation::County(_)) {
            rows.push((location, row.provider_site_id, row.quantity_per_period));
        }
    }
    rows
}

/// For a service: (providers with a buyer, providers, persons at providers with none, persons at all providers).
fn custom_of(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    key: &str,
) -> (usize, usize, u64, u64) {
    let providers = providers_of(catalog, policy, key);
    let bought: BTreeSet<SiteId> = dealings(catalog, policy, key)
        .into_iter()
        .map(|(_, provider, _)| provider)
        .collect();
    let with = providers
        .iter()
        .filter(|(site, _, _)| bought.contains(site))
        .count();
    let without: u64 = providers
        .iter()
        .filter(|(site, _, _)| !bought.contains(site))
        .map(|(_, _, persons)| persons)
        .sum();
    let all: u64 = providers.iter().map(|(_, _, persons)| persons).sum();
    (with, providers.len(), without, all)
}

#[test]
fn every_provider_with_workers_has_a_buyer() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    for key in [
        "utility",
        "housing",
        "household_services",
        "public_provision",
    ] {
        let (with, providers, without, all) = custom_of(captured(), &policy, key);
        println!("{key}: {with} of {providers} providers have a buyer; {without} of {all} persons at none");
        assert!(without * 100 < all * 5, "{key}: {without} of {all}");
    }
}

/// The scenario with two wants and utility out of its country services.
fn state_utility_text() -> String {
    replace_once(
        &wants_text(2, ""),
        "country_services = [\"business_services\", \"leisure\", \"utility\"]",
        "country_services = [\"business_services\", \"leisure\"]",
    )
}

fn state_utility() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| captured_text(&state_utility_text()))
}

#[test]
fn a_service_of_the_place_is_bought_in_the_place() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    let catalog = captured();
    for key in ["housing", "household_services", "public_provision"] {
        let providers = providers_of(catalog, &policy, key);
        let places: BTreeSet<_> = providers.iter().map(|(_, place, _)| *place).collect();
        let place_of: BTreeMap<_, _> = providers
            .iter()
            .map(|(site, place, _)| (*site, *place))
            .collect();
        let mut elsewhere = 0_u64;
        for (buyer, provider, _) in dealings(catalog, &policy, key) {
            let at = place_of[&provider];
            if places.contains(&buyer) {
                assert_eq!(at, buyer, "{key}: a buyer in a place that has a provider");
            } else {
                elsewhere += 1;
                assert_eq!(state_of(at), state_of(buyer), "{key}: a buyer without one");
            }
        }
        println!("{key}: {elsewhere} buyers in a place with no provider");
    }
    // Utility is bought in the buyer's own state where `country_services` does not name it: the text
    // with utility taken out of the three country services (`country_services_are_bought_across_the_country`
    // holds the rule with it in).
    let policy = NationalGamePolicy::parse(&state_utility_text()).expect("the text admits");
    let catalog = state_utility();
    let providers = providers_of(catalog, &policy, "utility");
    let place_of: BTreeMap<_, _> = providers
        .iter()
        .map(|(site, place, _)| (*site, *place))
        .collect();
    let mut elsewhere = 0_u64;
    for (buyer, provider, _) in dealings(catalog, &policy, "utility") {
        let at = place_of[&provider];
        assert_eq!(
            state_of(at),
            state_of(buyer),
            "no provider is in another state"
        );
        elsewhere += u64::from(at != buyer);
    }
    assert!(elsewhere > 0, "some buyer's utility is at another location");
}

/// The scenario's own three country services (business services, leisure and utility) with two wants.
fn country_text() -> String {
    wants_text(2, "")
}

/// The scenario with its three country services and two wants, captured once.
fn countrywide() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| captured_text(&country_text()))
}

#[test]
fn country_services_are_bought_across_the_country() {
    let policy = NationalGamePolicy::parse(&country_text()).expect("the text admits");
    let catalog = countrywide();
    // Units of each service dealt out of state, units dealt to a provider at home, and units whose provider is
    // abroad (set aside from both sums; `crossing_rows_fit_their_bounds` holds those rows). They follow the numbers.
    for (key, pinned_out, pinned_dealt, pinned_abroad) in [
        ("utility", 1_456_404_884_u64, 21_297_551_000_u64, 0u64),
        ("leisure", 31_461_961, 998_397_961, 0),
        (
            "business_services",
            11_351_425_579,
            118_962_400_788,
            4_404_185_324,
        ),
    ] {
        let (with, providers, without, all) = custom_of(catalog, &policy, key);
        let found = providers_of(catalog, &policy, key);
        let place_of: BTreeMap<_, _> = found
            .iter()
            .map(|(site, place, _)| (*site, *place))
            .collect();
        let mut persons_by_state = BTreeMap::<[u8; 2], u64>::new();
        for (_, place, persons) in &found {
            *persons_by_state.entry(state_of(*place)).or_default() += persons;
        }
        let (mut out, mut dealt, mut abroad) = (0_u64, 0_u64, 0_u64);
        let mut asked = BTreeMap::<[u8; 2], u64>::new();
        for (buyer, provider, units) in dealings(catalog, &policy, key) {
            let Some(place) = place_of.get(&provider) else {
                abroad += units;
                continue;
            };
            dealt += units;
            *asked.entry(state_of(buyer)).or_default() += units;
            if state_of(*place) != state_of(buyer) {
                out += units;
            }
        }
        // What would cross at an even fill: each state's asked units above its own providers' share of the dealt
        // units, by persons at work. Not a least: a home provider may be filled past the level, and less crosses.
        let persons: u64 = persons_by_state.values().sum();
        let even_fill: u64 = asked
            .iter()
            .map(|(state, asked)| {
                let own = u128::from(dealt)
                    * u128::from(persons_by_state.get(state).copied().unwrap_or(0))
                    / u128::from(persons);
                (u128::from(*asked)).saturating_sub(own)
            })
            .sum::<u128>()
            .try_into()
            .expect("fits");
        println!(
            "{key}: {with} of {providers} providers have a buyer; {without} of {all} persons at none; {out} of {dealt} units out of state; at an even fill {even_fill} would cross; {abroad} units at a provider abroad"
        );
        assert!(
            without * 100 < all,
            "{key}: {without} of {all} persons at providers with no buyer"
        );
        assert_eq!(
            (out, dealt, abroad),
            (pinned_out, pinned_dealt, pinned_abroad),
            "{key}: units out of state, dealt at home, at a provider abroad"
        );
        // A bound that is not fitted, so that a return to a plain dealing shows as more than a moved pin: dealt
        // plainly over the country, utility sent 34.7% and business services 39.6% of their units out of state.
        if key != "leisure" {
            assert!(
                out * 4 < dealt,
                "{key}: {out} of {dealt} units out of state"
            );
        }
    }
}

/// The accounts carved from another, with their parents.
fn carved_pairs(
    catalog: &CapturedEconomicCatalog,
) -> Vec<(FinalDemandPrincipalId, FinalDemandPrincipalId)> {
    let mut pairs: Vec<_> = catalog
        .national_aid_capture()
        .map(|aid| {
            aid.children
                .iter()
                .map(|c| (c.principal, c.parent))
                .collect()
        })
        .unwrap_or_default();
    pairs.extend(
        catalog
            .national_support_claimant()
            .map(|claimant| (claimant.principal, claimant.parent)),
    );
    pairs
}

fn carved_follow_parents(catalog: &CapturedEconomicCatalog, policy: &NationalGamePolicy) {
    let pairs = carved_pairs(catalog);
    assert!(pairs.len() >= 3, "Wayne's carved accounts: {}", pairs.len());
    let rows = &catalog.opening().policies.household_purchases;
    let mut services = 0;
    for (child, parent) in pairs {
        for row in rows.iter().filter(|row| row.principal_id == child) {
            let good = policy
                .commodities
                .values()
                .find(|good| (good.good_id, good.unit_id) == (row.good_id, row.unit_id))
                .expect("a row names a good");
            if !matches!(good.kind, CommodityKind::PeriodService { .. }) {
                continue;
            }
            services += 1;
            let parents = rows
                .iter()
                .find(|other| {
                    other.principal_id == parent
                        && (other.good_id, other.unit_id) == (row.good_id, row.unit_id)
                })
                .expect("the parent buys the service");
            assert_eq!(row.retailer_site_id, parents.retailer_site_id);
        }
    }
    assert!(services > 0, "the carved accounts buy services");
}

#[test]
fn carved_accounts_follow_their_parents() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    carved_follow_parents(captured(), &policy);
    let policy = NationalGamePolicy::parse(&country_text()).expect("the text admits");
    carved_follow_parents(countrywide(), &policy);
}

// ---- Task 7e: a business buys a crossing service at home and abroad, by shares ----

const CROSSING_KEY: &str = "business_services";
const HOME_IMPORT_BPS: u64 = 1_500;
const EXPORT_BPS: u64 = 2_000;

/// The scenario with two wants and business services crossing the border at one share each way, as the
/// builder writes the keys (the text's own shares differ by region).
fn crossing_text() -> String {
    with_crossing_shares(&uncrossed_text(), HOME_IMPORT_BPS, EXPORT_BPS)
}

/// The scenario with two wants and no service crossing the border.
fn uncrossed_text() -> String {
    without_crossing(&wants_text(2, ""))
}

/// The scenario with two wants and no service crossing the border, captured once.
fn uncrossed() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| captured_text(&uncrossed_text()))
}

fn crossed() -> &'static CapturedEconomicCatalog {
    static CATALOG: OnceLock<CapturedEconomicCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| captured_text(&crossing_text()))
}

fn same_side(a: EconomicLocation, b: EconomicLocation) -> bool {
    match (a, b) {
        (EconomicLocation::County(_), EconomicLocation::County(_)) => true,
        _ => a == b,
    }
}

fn site_locations(catalog: &CapturedEconomicCatalog) -> BTreeMap<SiteId, EconomicLocation> {
    catalog
        .opening()
        .sites
        .iter()
        .map(|s| (s.site_id, s.location))
        .collect()
}

/// Each buying site's rows of a service as (provider, cap), in the catalog's order.
fn input_rows(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    key: &str,
) -> BTreeMap<SiteId, Vec<(SiteId, u64)>> {
    let good = &policy.commodities[key];
    let mut rows = BTreeMap::<SiteId, Vec<_>>::new();
    for row in &catalog.opening().policies.service_inputs {
        if (row.good_id, row.unit_id) == (good.good_id, good.unit_id) {
            assert_eq!(row.quantity_per_period, row.maximum_purchase);
            rows.entry(row.buyer_site_id)
                .or_default()
                .push((row.provider_site_id, row.quantity_per_period));
        }
    }
    rows
}

#[test]
fn a_home_site_buys_its_share_abroad() {
    let policy = NationalGamePolicy::parse(&crossing_text()).expect("the text admits");
    let (base, cross) = (uncrossed(), crossed());
    let at = site_locations(cross);
    let (before, after) = (
        input_rows(base, &policy, CROSSING_KEY),
        input_rows(cross, &policy, CROSSING_KEY),
    );
    let (mut checked, mut with_abroad) = (0_u64, 0_u64);
    let mut by_region = BTreeMap::<EconomicLocation, u64>::new();
    for (buyer, rows) in &before {
        if !matches!(at[buyer], EconomicLocation::County(_)) {
            continue;
        }
        assert_eq!(rows.len(), 1, "one provider a buyer without crossing");
        let (home, required) = rows[0];
        let abroad = required * HOME_IMPORT_BPS / 10_000;
        let now = &after[buyer];
        assert_eq!(now.iter().map(|r| r.1).sum::<u64>(), required, "{buyer:?}");
        let at_home: Vec<_> = now
            .iter()
            .filter(|(p, _)| matches!(at[p], EconomicLocation::County(_)))
            .collect();
        let overseas: Vec<_> = now
            .iter()
            .filter(|(p, _)| matches!(at[p], EconomicLocation::Foreign(_)))
            .collect();
        assert!(now
            .iter()
            .all(|(p, _)| !matches!(at[p], EconomicLocation::Dependency(_))));
        if required - abroad > 0 {
            assert_eq!(at_home, vec![&(home, required - abroad)], "{buyer:?}");
        } else {
            assert_eq!(at_home.len(), 0);
        }
        if abroad > 0 {
            assert_eq!(overseas.len(), 1, "{buyer:?}");
            assert_eq!(overseas[0].1, abroad);
            *by_region.entry(at[&overseas[0].0]).or_default() += abroad;
            with_abroad += 1;
        } else {
            assert_eq!(overseas.len(), 0);
        }
        checked += 1;
    }
    println!("{checked} domestic buying sites, {with_abroad} with a row abroad; units a period bought abroad by region {by_region:?}");
    assert!(checked > 0 && with_abroad > 0);
}

#[test]
fn a_site_abroad_buys_its_share_at_home() {
    let policy = NationalGamePolicy::parse(&crossing_text()).expect("the text admits");
    let (base, cross) = (uncrossed(), crossed());
    let at = site_locations(cross);
    let (before, after) = (
        input_rows(base, &policy, CROSSING_KEY),
        input_rows(cross, &policy, CROSSING_KEY),
    );
    let (mut sites, mut rows_from_abroad, mut widest, mut exports) = (0_u64, 0_u64, 0_usize, 0_u64);
    let mut asked = BTreeMap::<SiteId, u64>::new();
    for (buyer, rows) in &before {
        if matches!(at[buyer], EconomicLocation::County(_)) {
            continue;
        }
        let (own, required) = rows[0];
        let export = required * EXPORT_BPS / 10_000;
        let now = &after[buyer];
        let at_own: Vec<_> = now
            .iter()
            .filter(|(p, _)| !matches!(at[p], EconomicLocation::County(_)))
            .collect();
        let at_home: Vec<_> = now
            .iter()
            .filter(|(p, _)| matches!(at[p], EconomicLocation::County(_)))
            .collect();
        assert_eq!(
            at_home.iter().map(|r| r.1).sum::<u64>(),
            export,
            "{buyer:?}"
        );
        if required > export {
            assert_eq!(at_own, vec![&(own, required - export)], "{buyer:?}");
        } else {
            assert_eq!(at_own.len(), 0);
        }
        widest = widest.max(at_home.len());
        for (provider, cap) in at_home {
            *asked.entry(*provider).or_default() += cap;
            rows_from_abroad += 1;
        }
        exports += export;
        sites += 1;
    }
    let providers = providers_of(cross, &policy, CROSSING_KEY);
    let all: u64 = providers.iter().map(|p| p.2).sum();
    assert!(exports > 0 && all > 0);
    let (mut under_half, mut over_twice, mut most) = (0_u64, 0_u64, 0_u64);
    for (site, _, persons) in &providers {
        let asked = asked.get(site).copied().unwrap_or(0);
        // Room is persons / all x exports, in units; compared by cross-multiplying.
        let (ask, room) = (
            u128::from(asked) * u128::from(all),
            u128::from(*persons) * u128::from(exports),
        );
        if ask * 2 < room {
            under_half += persons;
        }
        if ask > room * 2 {
            over_twice += persons;
        }
        most = most.max(u64::try_from(ask * 1_000 / room.max(1)).expect("fits"));
    }
    println!(
        "{sites} sites abroad ask {exports} units over {rows_from_abroad} rows, the widest buyer {widest}; {} providers asked of {}; persons under half their room {under_half}, over twice {over_twice} of {all}; the most asked {most} per mille of its room",
        asked.len(),
        providers.len()
    );
    assert!(sites > 0);
    assert!(
        rows_from_abroad < providers.len() as u64 + sites,
        "the rows from abroad pass the providers plus the buyers less one"
    );
    assert!(under_half * 100 < all, "under half their room");
    assert!(over_twice * 100 < all, "over twice their room");
    assert!(most <= 2_000, "no provider asked more than twice its room");
}

#[test]
fn no_household_crosses() {
    let policy = NationalGamePolicy::parse(&crossing_text()).expect("the text admits");
    let catalog = crossed();
    let at = site_locations(catalog);
    let homes: BTreeMap<_, _> = catalog
        .opening()
        .households
        .iter()
        .map(|row| (row.principal_id, row.location))
        .collect();
    let good = &policy.commodities[CROSSING_KEY];
    let mut checked = 0_u64;
    for row in &catalog.opening().policies.household_purchases {
        if (row.good_id, row.unit_id) == (good.good_id, good.unit_id) {
            assert!(
                same_side(homes[&row.principal_id], at[&row.retailer_site_id]),
                "{:?}",
                row.principal_id
            );
            checked += 1;
        }
    }
    println!("{checked} household rows of {CROSSING_KEY}");
}

const CROSSING_SERVICE_INPUTS: usize = 18_763;
const CROSSING_CONNECTIONS: usize = 24_291;

#[test]
fn crossing_rows_fit_their_bounds() {
    let (base, cross) = (uncrossed(), crossed());
    let rows = |catalog: &CapturedEconomicCatalog| {
        let policies = &catalog.opening().policies;
        (
            policies.service_inputs.len(),
            policies.service_connections.len(),
        )
    };
    let (before, after) = (rows(base), rows(cross));
    println!("service inputs and connections: without {before:?}, with crossing {after:?}");
    assert!(after.0 <= babylon_material_circuit::MAX_MATERIAL_CIRCUIT_ROWS);
    assert!(after.1 <= babylon_material_circuit::MAX_SERVICE_CONNECTIONS);
    assert_eq!(after.0 - before.0, after.1 - before.1);
    assert_eq!(after.0, CROSSING_SERVICE_INPUTS);
    assert_eq!(after.1, CROSSING_CONNECTIONS);
}

#[test]
fn the_fixture_crosses_nothing() {
    let catalog = uncrossed();
    let at = site_locations(catalog);
    let homes: BTreeMap<_, _> = catalog
        .opening()
        .households
        .iter()
        .map(|row| (row.principal_id, row.location))
        .collect();
    let policies = &catalog.opening().policies;
    for row in &policies.service_inputs {
        assert!(same_side(at[&row.buyer_site_id], at[&row.provider_site_id]));
    }
    for row in &policies.service_connections {
        let buyer = match row.buyer {
            AccountId::Site(site) => at[&site],
            AccountId::Household(principal) => homes[&principal],
            _ => panic!("a service buyer is a site or a household"),
        };
        assert!(same_side(buyer, at[&row.provider_site_id]));
    }
}

// ---- Task 7c: a household is dealt its shop ----

/// The domestic shops with persons at work, with those persons and the persons of the accounts that buy a stored
/// good at each.
fn shops_and_customers(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
) -> Vec<(SiteId, u64, u64)> {
    let opening = catalog.opening();
    let work = persons_at_work(catalog);
    let persons: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|row| (row.principal_id, row.persons))
        .collect();
    let storable: BTreeSet<_> = policy
        .commodities
        .values()
        .filter(|good| matches!(good.kind, CommodityKind::Storable { .. }))
        .map(|good| (good.good_id, good.unit_id))
        .collect();
    let mut customers = BTreeMap::<SiteId, BTreeSet<FinalDemandPrincipalId>>::new();
    for row in &opening.policies.household_purchases {
        if storable.contains(&(row.good_id, row.unit_id)) {
            customers
                .entry(row.retailer_site_id)
                .or_default()
                .insert(row.principal_id);
        }
    }
    opening
        .sites
        .iter()
        .filter(|site| site.merchant.is_some())
        .filter(|site| matches!(site.location, EconomicLocation::County(_)))
        .filter_map(|site| {
            let employed = work.get(&site.site_id).copied().unwrap_or(0);
            (employed > 0).then(|| {
                let people = customers
                    .get(&site.site_id)
                    .map_or(0, |set| set.iter().map(|id| persons[id]).sum());
                (site.site_id, employed, people)
            })
        })
        .collect()
}

#[test]
fn every_shop_with_workers_has_customers() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    let shops = shops_and_customers(captured(), &policy);
    let all: u64 = shops.iter().map(|(_, employed, _)| employed).sum();
    let without: u64 = shops
        .iter()
        .filter(|(_, _, people)| *people == 0)
        .map(|(_, employed, _)| employed)
        .sum();
    let with = shops.iter().filter(|(_, _, people)| *people > 0).count();
    println!(
        "{with} of {} shops have customers; {without} of {all} persons at work at none",
        shops.len()
    );
    assert!(without * 100 < all * 2, "{without} of {all}");
}

#[test]
fn shops_customers_follow_their_workers() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    let shops = shops_and_customers(captured(), &policy);
    let all: u128 = shops
        .iter()
        .map(|(_, employed, _)| u128::from(*employed))
        .sum();
    let people: u128 = shops.iter().map(|(_, _, people)| u128::from(*people)).sum();
    let under: u128 = shops
        .iter()
        .filter(|(_, employed, own)| u128::from(*own) * all * 2 < people * u128::from(*employed))
        .map(|(_, employed, _)| u128::from(*employed))
        .sum();
    let over: u128 = shops
        .iter()
        .filter(|(_, employed, own)| u128::from(*own) * all > people * u128::from(*employed) * 2)
        .map(|(_, employed, _)| u128::from(*employed))
        .sum();
    println!("persons at work at shops under half the ratio: {under} of {all}; over twice: {over}");
    assert!(under * 100 < all * 5, "{under} of {all}");
}

// ---- Task 7d: a business is dealt its makers of goods and machines ----

/// Each domestic maker's restocking rows of the good `key` as (buyer, cap): for a machine, the buyer of each
/// investment row, its cap the machines it may buy a period.
fn rows_at_makers(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    key: &str,
) -> Vec<(SiteId, SiteId, u64)> {
    let good = &policy.commodities[key];
    let opening = catalog.opening();
    if key == "equipment" {
        let equipment = productive_equipment(catalog);
        let site_of: BTreeMap<_, _> = equipment
            .bindings
            .iter()
            .map(|b| (b.process_id, b.site_id))
            .collect();
        return equipment
            .investment_policies
            .iter()
            .map(|p| {
                (
                    p.supplier_site_id,
                    site_of[&p.process_id],
                    p.maximum_purchase_per_period,
                )
            })
            .collect();
    }
    opening
        .policies
        .replenishment
        .iter()
        .filter(|row| (row.good_id, row.unit_id) == (good.good_id, good.unit_id))
        .map(|row| {
            (
                row.supplier_site_id,
                row.buyer_site_id,
                row.maximum_purchase,
            )
        })
        .collect()
}

#[test]
fn every_maker_with_workers_has_a_buyer() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    let catalog = captured();
    let mut refused = Vec::new();
    for key in [
        "food",
        "materials",
        "resources",
        "consumer_goods",
        "equipment",
    ] {
        let makers = providers_of(catalog, &policy, key);
        let rows = rows_at_makers(catalog, &policy, key);
        let bought: BTreeSet<SiteId> = rows.iter().map(|(maker, _, _)| *maker).collect();
        let with = makers.iter().filter(|(s, _, _)| bought.contains(s)).count();
        let all: u64 = makers.iter().map(|(_, _, persons)| persons).sum();
        let without: u64 = makers
            .iter()
            .filter(|(s, _, _)| !bought.contains(s))
            .map(|(_, _, persons)| persons)
            .sum();
        println!(
            "{key}: {with} of {} makers have a buyer; {without} of {all} persons at none",
            makers.len()
        );
        if rows.is_empty() {
            println!("{key}: nothing in the fixture buys it");
            continue;
        }
        if without * 100 >= all * 5 {
            refused.push(format!("{key}: {without} of {all}"));
        }
    }
    assert!(refused.is_empty(), "{refused:?}");
}

/// The caps asked of each maker of `key` by every buyer, with its persons at work.
fn asked_of_makers(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
    key: &str,
    from: impl Fn(SiteId) -> bool,
) -> Vec<(u64, u64)> {
    let mut asked = BTreeMap::<SiteId, u64>::new();
    for (maker, buyer, cap) in rows_at_makers(catalog, policy, key) {
        if from(buyer) {
            *asked.entry(maker).or_default() += cap;
        }
    }
    providers_of(catalog, policy, key)
        .into_iter()
        .map(|(site, _, persons)| (asked.get(&site).copied().unwrap_or(0), persons))
        .collect()
}

#[test]
fn makers_are_asked_in_proportion() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    let catalog = captured();
    let mut refused = Vec::new();
    for key in ["food", "materials", "resources"] {
        let makers = asked_of_makers(catalog, &policy, key, |_| true);
        let asked: u128 = makers.iter().map(|(a, _)| u128::from(*a)).sum();
        let persons: u128 = makers.iter().map(|(_, p)| u128::from(*p)).sum();
        // A maker is under half the nation's ratio when asked x persons x 2 < its persons x all asked.
        let under: u128 = makers
            .iter()
            .filter(|(a, p)| u128::from(*a) * persons * 2 < u128::from(*p) * asked)
            .map(|(_, p)| u128::from(*p))
            .sum();
        let over: u128 = makers
            .iter()
            .filter(|(a, p)| u128::from(*a) * persons > u128::from(*p) * asked * 2)
            .map(|(_, p)| u128::from(*p))
            .sum();
        println!(
            "{key}: persons at makers under half the ratio {under}, over twice {over}, of {persons}"
        );
        if key != "resources" && (under + over) * 10 >= persons {
            refused.push(format!("{key}: {under} + {over} of {persons}"));
        }
    }
    // Handed over, not asserted: the same two shares for what home buyers alone ask, for each good.
    let at = site_locations(catalog);
    let home = |buyer: SiteId| matches!(at[&buyer], EconomicLocation::County(_));
    for key in ["food", "materials", "resources"] {
        let makers = asked_of_makers(catalog, &policy, key, home);
        let asked: u128 = makers.iter().map(|(a, _)| u128::from(*a)).sum();
        let persons: u128 = makers.iter().map(|(_, p)| u128::from(*p)).sum();
        let under: u128 = makers
            .iter()
            .filter(|(a, p)| u128::from(*a) * persons * 2 < u128::from(*p) * asked)
            .map(|(_, p)| u128::from(*p))
            .sum();
        let over: u128 = makers
            .iter()
            .filter(|(a, p)| u128::from(*a) * persons > u128::from(*p) * asked * 2)
            .map(|(_, p)| u128::from(*p))
            .sum();
        println!("{key} (home buyers alone): under half {under}, over twice {over}, of {persons}");
    }
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn buyers_abroad_are_dealt_over_the_country() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    let catalog = captured();
    let at = site_locations(catalog);
    let abroad = |buyer: SiteId| !matches!(at[&buyer], EconomicLocation::County(_));
    let mut refused = Vec::new();
    for key in ["food", "materials", "resources", "consumer_goods"] {
        let rows: Vec<_> = rows_at_makers(catalog, &policy, key)
            .into_iter()
            .filter(|(maker, buyer, _)| {
                abroad(*buyer) && matches!(at[maker], EconomicLocation::County(_))
            })
            .collect();
        let mut per_maker = BTreeMap::<SiteId, u64>::new();
        let mut per_buyer = BTreeMap::<SiteId, usize>::new();
        for (maker, buyer, cap) in &rows {
            *per_maker.entry(*maker).or_default() += cap;
            *per_buyer.entry(*buyer).or_default() += 1;
        }
        let makers = providers_of(catalog, &policy, key);
        // The dealing's stalls are the makers asked from abroad: the rest reach no buyer abroad by a route.
        let (outside, outside_persons) = makers
            .iter()
            .filter(|(site, _, _)| !per_maker.contains_key(site))
            .fold((0_usize, 0_u64), |(n, p), (_, _, persons)| {
                (n + 1, p + persons)
            });
        let stalls: Vec<(u64, u64)> = makers
            .iter()
            .filter_map(|(site, _, persons)| per_maker.get(site).map(|a| (*a, *persons)))
            .collect();
        let total: u128 = stalls.iter().map(|(a, _)| u128::from(*a)).sum();
        let persons: u128 = stalls.iter().map(|(_, p)| u128::from(*p)).sum();
        let worst = stalls
            .iter()
            .filter(|(a, p)| u128::from(*a) * persons > total * u128::from(*p) * 2)
            .count();
        // The largest multiple of its share by people that a maker is asked, in hundredths.
        let multiple = stalls
            .iter()
            .map(|(a, p)| u128::from(*a) * persons * 100 / (total.max(1) * u128::from(*p)))
            .max()
            .unwrap_or(0);
        println!(
            "{key}: {} buyers abroad, {} rows, widest buyer {} rows, {} home makers asked; \
             outside the dealing {outside} makers and {outside_persons} persons; makers asked more \
             than twice their share {worst}; largest multiple {multiple} hundredths",
            per_buyer.len(),
            rows.len(),
            per_buyer.values().max().copied().unwrap_or(0),
            per_maker.len()
        );
        if key == "food" {
            assert!(per_maker.len() > 1);
        }
        if worst > 0 {
            refused.push(format!("{key}: {worst}"));
        }
    }
    assert!(refused.is_empty(), "{refused:?}");
}

#[test]
fn an_installation_need_follows_its_site_s_makers() {
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture admits");
    let catalog = captured();
    let at = site_locations(catalog);
    let equipment = productive_equipment(catalog);
    let installing: BTreeSet<SiteId> = equipment
        .bindings
        .iter()
        .filter(|b| {
            equipment
                .installation_policies
                .iter()
                .any(|p| p.process_id == b.process_id)
        })
        .map(|b| b.site_id)
        .collect();
    let function_of: BTreeMap<_, _> = catalog
        .opening()
        .sites
        .iter()
        .map(|s| (s.site_id, s.function))
        .collect();
    let mut suppliers = BTreeMap::<SiteId, BTreeSet<SiteId>>::new();
    for (maker, buyer, _) in rows_at_makers(catalog, &policy, "materials") {
        if matches!(at[&maker], EconomicLocation::County(_))
            && matches!(at[&buyer], EconomicLocation::County(_))
        {
            suppliers.entry(buyer).or_default().insert(maker);
        }
    }
    let (mut checked, mut sharing, mut many) = (0_u32, 0_u32, 0_u32);
    for site in installing
        .iter()
        .filter(|s| matches!(at[*s], EconomicLocation::County(_)))
    {
        let Some(makers) = suppliers.get(site) else {
            continue;
        };
        checked += 1;
        // One dealing a good: a site's materials for its recipe and for its machines come from the same
        // makers, three at most.
        assert!(makers.len() <= 3, "{} makers", makers.len());
        many += u32::from(makers.len() > 1);
        if policy.recipes[&function_of[site]]
            .inputs
            .contains_key("materials")
        {
            sharing += 1;
        }
    }
    println!("{checked} installing sites restock materials; {sharing} of them also use it in their recipe; {many} have more than one maker");
    assert!(checked > 0 && sharing > 0 && many > 0);
}

#[test]
fn the_dealing_of_goods_fits_its_bounds() {
    let logistics = &captured().opening().logistics;
    let policies = &captured().opening().policies;
    let counts = (
        policies.replenishment.len(),
        logistics.supplier_routes.len(),
        logistics.route_stages.len(),
        logistics.memberships.len(),
    );
    let pools = counts.3 * 100 / counts.2;
    println!("restocking rows, supplier routes, route stages, memberships: {counts:?}; {pools} hundredths of a pool a stage on mean");
    assert!(counts.0 <= 262_144 && counts.1 <= 262_144);
    assert!(counts.2 <= 65_536 && counts.3 <= 262_144);
    assert_eq!(counts, (83_924, 89_230, 10_334, 58_731));
}

// ---- Task 14b: own prices, the shop's paid price and the refusal under cost ----

/// The national opening price of each product by its good, from the policy as the text has it.
fn national_prices(policy: &NationalGamePolicy) -> BTreeMap<GoodId, i128> {
    policy
        .commodities
        .values()
        .filter_map(|good| Some((good.good_id, good.price.as_ref()?.opening.micro_units())))
        .collect()
}

/// The sites of one trade with their county, wage and persons at work: every member's `employed` at the
/// site, the working owners and unpaid family too (Task 14p, decision 11). A county site's wage is the one the
/// compiler's own price reads (`national_workplace_wage`), which an owner-run site with no paid employee has
/// as well; a site outside the counties keeps the wage its employees are paid (`site_wage`).
fn trade_wages(
    catalog: &CapturedEconomicCatalog,
    function: EconomicFunction,
) -> Vec<(SiteId, EconomicLocation, i128, i128)> {
    let opening = catalog.opening();
    let mut persons = BTreeMap::<SiteId, i128>::new();
    for pool in &opening.staffing {
        for member in &pool.members {
            *persons.entry(pool.pool.site_id()).or_default() += i128::from(member.employed);
        }
    }
    opening
        .sites
        .iter()
        .filter(|site| site.function == function)
        .filter_map(|site| {
            let wage = match site.location {
                EconomicLocation::County(_) => catalog.national_workplace_wage(site.site_id)?,
                _ => site_wage(catalog, site.site_id)?,
            };
            Some((
                site.site_id,
                site.location,
                wage.micro_units(),
                *persons.get(&site.site_id).filter(|n| **n > 0)?,
            ))
        })
        .collect()
}

/// The nation's wage of a trade as the compiler reads it: every hour at work of its domestic sites at the
/// site's wage, over those hours, rounded down.
fn national_wage_of(catalog: &CapturedEconomicCatalog, function: EconomicFunction) -> i128 {
    let (mut payroll, mut persons) = (0_i128, 0_i128);
    for (_, location, wage, employed) in trade_wages(catalog, function) {
        if matches!(location, EconomicLocation::County(_)) {
            payroll += wage * employed;
            persons += employed;
        }
    }
    payroll / persons
}

/// Task 14p, decision 10: the builder's wage of each trade with a recipe margin is the compiler's, to the
/// micro: the metadata's `trades.<trade>.wage.exact` against every hour at work at its site's wage.
#[test]
fn the_builder_s_wage_is_the_compiler_s() {
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let metadata: Value = serde_json::from_str(include_str!(
        "../../../../content/scenarios/national-rebuilt/defines.metadata.json"
    ))
    .expect("the metadata is JSON");
    let mut checked = 0_u32;
    for function in TradeSet::Twelve.functions() {
        let Some(recipe) = policy.recipes.get(function) else {
            continue;
        };
        if recipe.margin_bps.is_none() {
            continue;
        }
        let exact = metadata["trades"][function.source_key()]["wage"]["exact"]
            .as_str()
            .expect("a trade's wage is written exactly");
        let (numerator, denominator) = exact.split_once('/').expect("an exact fraction n/d");
        let numerator: i128 = numerator.parse().expect("a numerator");
        let denominator: i128 = denominator.parse().expect("a denominator");
        assert_eq!(
            (numerator * 1_000_000) % denominator,
            0,
            "{function:?}: the builder's wage is whole micros"
        );
        let builder = numerator * 1_000_000 / denominator;
        let compiler = national_wage_of(catalog, *function);
        println!(
            "{function:?}: the builder's wage {builder} micros an hour, the compiler's {compiler}"
        );
        assert_eq!(builder, compiler, "{function:?}");
        checked += 1;
    }
    assert_eq!(checked, 17);
}

/// The offer a seller posts for a good.
fn offer_of(catalog: &CapturedEconomicCatalog, site: SiteId, good: GoodId) -> Option<&SellerOffer> {
    catalog
        .opening()
        .policies
        .offers
        .iter()
        .find(|offer| offer.site_id == site && offer.good_id == good)
}

/// O5's price on figures read from the text: the national price plus the labor part at the site's wage.
fn own_price_of(
    policy: &NationalGamePolicy,
    function: EconomicFunction,
    wage: i128,
    national_wage: i128,
) -> i128 {
    let recipe = &policy.recipes[&function];
    let national = policy.commodities[&recipe.output]
        .price
        .as_ref()
        .expect("a priced product")
        .opening
        .micro_units();
    let margin = i128::from(recipe.margin_bps.expect("a private trade"));
    national
        + ((wage - national_wage) * i128::from(recipe.labor_hours_per_batch) * (10_000 + margin))
            .div_euclid(10_000 * i128::from(recipe.output_units_per_batch))
}

#[test]
fn every_private_workplace_posts_its_own_price() {
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let mut by_trade = BTreeMap::<String, (u64, u64)>::new();
    for function in TradeSet::Twelve.functions() {
        let Some(recipe) = policy.recipes.get(function) else {
            continue;
        };
        let Some(margin) = recipe.margin_bps else {
            continue;
        };
        assert!(margin > 0);
        let good = &policy.commodities[&recipe.output];
        let national = national_wage_of(catalog, *function);
        let national_price = good.price.as_ref().expect("a price").opening.micro_units();
        let (mut sites, mut moved) = (0_u64, 0_u64);
        for (site, location, wage, _) in trade_wages(catalog, *function) {
            let offer = offer_of(catalog, site, good.good_id).expect("a maker offers its product");
            let expected = own_price_of(&policy, *function, wage, national);
            assert_eq!(
                offer.unit_price.micro_units(),
                expected,
                "{function:?} at {location:?}"
            );
            sites += 1;
            moved += u64::from(expected != national_price);
        }
        by_trade.insert(format!("{function:?}"), (sites, moved));
    }
    println!("private trades: (workplaces with a wage, of them at a price other than the national): {by_trade:?}");
    assert_eq!(by_trade.len(), 17);
    assert!(by_trade
        .values()
        .all(|(sites, moved)| *sites > 0 && *moved > 0));
}

#[test]
fn wayne_services_cost_more_where_pay_is_higher() {
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let function = EconomicFunction::HouseholdServices;
    let recipe = &policy.recipes[&function];
    let good = &policy.commodities[&recipe.output];
    let national_price = good.price.as_ref().expect("a price").opening.micro_units();
    let national_wage = national_wage_of(catalog, function);
    let sites = trade_wages(catalog, function);
    let wayne: Vec<_> = sites
        .iter()
        .filter(|(_, location, ..)| *location == county(WAYNE))
        .collect();
    assert!(!wayne.is_empty(), "household services in Wayne");
    let margin = i128::from(recipe.margin_bps.expect("a margin"));
    for (site, _, wage, _) in &wayne {
        let over = offer_of(catalog, *site, good.good_id)
            .expect("an offer")
            .unit_price
            .micro_units()
            - national_price;
        let labor =
            ((wage - national_wage) * i128::from(recipe.labor_hours_per_batch) * (10_000 + margin))
                .div_euclid(10_000 * i128::from(recipe.output_units_per_batch));
        assert_eq!(over, labor);
        println!("Wayne household services at {wage} micros an hour (the nation's {national_wage}) posts {over} micros over the national price");
    }
    // Pay and price rise together across the trade's county sites.
    let mut priced: Vec<(i128, i128)> = sites
        .iter()
        .filter(|(_, location, ..)| matches!(location, EconomicLocation::County(_)))
        .map(|(site, _, wage, _)| {
            let price = offer_of(catalog, *site, good.good_id)
                .expect("an offer")
                .unit_price
                .micro_units();
            (*wage, price)
        })
        .collect();
    priced.sort_unstable();
    assert!(priced.windows(2).all(|pair| pair[0].1 <= pair[1].1));
    assert!(priced.first().expect("a site").1 < priced.last().expect("a site").1);
}

#[test]
fn a_public_provider_posts_the_scenario_s_fee() {
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let fee = &policy.commodities[&policy.recipes[&EconomicFunction::PublicProvisioning].output];
    let fee_micros = fee.price.as_ref().expect("a fee").opening.micro_units();
    let (mut home, mut abroad) = (0_u64, 0_u64);
    for site in catalog
        .opening()
        .sites
        .iter()
        .filter(|site| site.function == EconomicFunction::PublicProvisioning)
    {
        let offer =
            offer_of(catalog, site.site_id, fee.good_id).expect("a provider offers its fee");
        assert_eq!(offer.unit_price.micro_units(), fee_micros, "{}", site.label);
        if matches!(site.location, EconomicLocation::County(_)) {
            home += 1;
        } else {
            abroad += 1;
        }
    }
    println!("public provision posts the scenario's fee of {fee_micros} micros at {home} sites at home and {abroad} abroad");
    assert!(home > 0 && abroad > 0);
}

#[test]
fn a_product_under_cost_is_refused() {
    let text = replace_once(
        fixture_text(),
        "label = \"Food for one person for a day\"\nmaximum_price_micros = 7199808\nminimum_price_micros = 449988\nopening_price_micros = 1799952\nprice_step_micros = 44998\n",
        "label = \"Food for one person for a day\"\nmaximum_price_micros = 1\nminimum_price_micros = 1\nopening_price_micros = 1\nprice_step_micros = 1\n",
    );
    match capture_text(&text) {
        Err(EconomicCatalogError::NationalOpening(
            national_economy::NationalOpeningError::UnderCost(function),
        )) => assert_eq!(function, EconomicFunction::Food),
        other => panic!(
            "food at one micro should be refused as under cost, got {:?}",
            other.map(|_| ())
        ),
    }
    // The scenario as written compiles.
    assert_eq!(captured().compiler_version(), "national-world-v13");
}

/// The (shop, good) pairs of the opening: each retailer of a stored good with the households it serves.
fn shop_pairs(
    catalog: &CapturedEconomicCatalog,
    policy: &NationalGamePolicy,
) -> BTreeSet<(SiteId, String)> {
    let keys: BTreeMap<GoodId, &String> = policy
        .commodities
        .iter()
        .filter(|(_, good)| good.cargo.is_some())
        .map(|(key, good)| (good.good_id, key))
        .collect();
    catalog
        .opening()
        .policies
        .household_purchases
        .iter()
        .filter_map(|row| Some((row.retailer_site_id, (*keys.get(&row.good_id)?).clone())))
        .collect()
}

#[test]
fn the_shop_posts_what_it_pays() {
    let catalog = captured();
    let opening = catalog.opening();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the text admits");
    let function_at: BTreeMap<SiteId, (EconomicFunction, EconomicLocation)> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, (site.function, site.location)))
        .collect();
    let (mut pairs, mut foreign_pairs, mut cheaper) = (0_u64, 0_u64, 0_u64);
    let mut largest_gap = (0_i128, String::new());
    let mut by_good = BTreeMap::<String, u64>::new();
    let mut at_national = 0_u64;
    let mut off_national = BTreeMap::<String, u64>::new();
    for (shop, key) in shop_pairs(catalog, &policy) {
        let good = &policy.commodities[&key];
        let national = good.price.as_ref().expect("a price").opening.micro_units();
        let rows: Vec<_> = opening
            .policies
            .replenishment
            .iter()
            .filter(|row| {
                row.buyer_site_id == shop && row.good_id == good.good_id && row.maximum_purchase > 0
            })
            .collect();
        if rows.is_empty() {
            at_national += 1;
            continue;
        }
        let priced: Vec<(i128, i128, EconomicLocation)> = rows
            .iter()
            .map(|row| {
                (
                    i128::from(row.maximum_purchase),
                    offer_of(catalog, row.supplier_site_id, good.good_id)
                        .expect("a supplier offers it")
                        .unit_price
                        .micro_units(),
                    function_at[&row.supplier_site_id].1,
                )
            })
            .collect();
        let caps: i128 = priced.iter().map(|row| row.0).sum();
        let paid = (priced.iter().map(|row| row.0 * row.1).sum::<i128>() + caps - 1) / caps;
        let handling = good.handling.expect("a shop good has handling");
        let wage = site_wage(catalog, shop)
            .expect("a shop pays a wage")
            .micro_units();
        let charge = (i128::from(handling.hours) * wage + i128::from(handling.units) - 1)
            / i128::from(handling.units);
        let posted = offer_of(catalog, shop, good.good_id)
            .expect("a shop offers the good")
            .unit_price
            .micro_units();
        assert_eq!(posted, paid + charge, "{shop:?} {key}");
        pairs += 1;
        // Counted for the hand-over: a posted price more than 1% from the national price plus the charge.
        if (posted - (national + charge)).abs() * 100 > national + charge {
            *off_national.entry(key.clone()).or_default() += 1;
        }
        if !matches!(function_at[&shop].1, EconomicLocation::County(_)) {
            continue;
        }
        let home: Vec<_> = priced
            .iter()
            .filter(|row| matches!(row.2, EconomicLocation::County(_)))
            .collect();
        let abroad: Vec<_> = priced
            .iter()
            .filter(|row| !matches!(row.2, EconomicLocation::County(_)))
            .collect();
        if !abroad.is_empty() && !home.is_empty() {
            foreign_pairs += 1;
            let home_caps: i128 = home.iter().map(|row| row.0).sum();
            let home_paid =
                (home.iter().map(|row| row.0 * row.1).sum::<i128>() + home_caps - 1) / home_caps;
            let abroad_caps: i128 = abroad.iter().map(|row| row.0).sum();
            let abroad_paid = abroad.iter().map(|row| row.0 * row.1).sum::<i128>() / abroad_caps;
            if abroad_paid < home_paid {
                // The cheaper goods from abroad bring the shop's price under what its home rows alone cost.
                assert!(paid < home_paid, "{shop:?} {key}");
                cheaper += 1;
                *by_good.entry(key.clone()).or_default() += 1;
                if home_paid - paid > largest_gap.0 {
                    largest_gap = (
                        home_paid - paid,
                        format!("{key} against the national {national}"),
                    );
                }
            }
        }
    }
    println!("shop and good pairs priced from their rows: {pairs}; with rows at home and abroad: {foreign_pairs}; of them with a cheaper foreign row: {cheaper} by good {by_good:?}; largest gap under the home rows alone: {largest_gap:?}");
    println!(
        "(shop, good) pairs with no maker anywhere, posted at the national price: {at_national}"
    );
    println!("shops whose posted price differs from the national price plus charge by more than 1%, by good: {off_national:?}");
    assert_eq!(at_national, 0);
    assert!(pairs > 0 && cheaper > 0);
}

// ---- Task 14g: a shop's room counts the units its hours handle ----

#[test]
fn a_shops_room_holds_the_units_its_hours_handle() {
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture's policy");
    let opening = catalog.opening();
    let work = persons_at_work(catalog);
    let room: BTreeMap<_, _> = opening
        .logistics
        .shared_capacity
        .iter()
        .map(|row| (row.corridor_id, row.grams_per_period))
        .collect();
    let mut rows = 0_u64;
    let mut blocks = 0_u64;
    for site in &opening.sites {
        let Some(merchant) = &site.merchant else {
            continue;
        };
        let hours = work.get(&site.site_id).copied().unwrap_or(0) * policy.work_hours_per_person;
        for row in &merchant.handling {
            let grams = policy
                .commodities
                .values()
                .find(|good| (good.good_id, good.unit_id) == (row.good_id, row.unit_id))
                .and_then(|good| match good.kind {
                    CommodityKind::Storable { grams_per_unit } => Some(grams_per_unit),
                    CommodityKind::PeriodService { .. } => None,
                })
                .expect("a handled good is storable");
            let handled =
                u128::from(hours) * u128::from(row.units) / u128::from(row.hours_per_unit);
            let held = u128::from(room[&merchant.capacity_id]);
            assert!(
                held >= handled * u128::from(grams),
                "{:?}: room {held} grams under {handled} units of {grams} grams",
                site.site_id
            );
            rows += 1;
            blocks += u64::from(row.units > 1);
        }
    }
    println!("{rows} handling rows, {blocks} of them blocks of several units");
    assert!(blocks > 0, "the rebuilt scenario has blocks");
}

// ---- Task 14l: a workplace opens at its restocking target ----

#[test]
fn a_workplace_opens_at_its_restocking_target() {
    let catalog = captured();
    let policy = NationalGamePolicy::parse(fixture_text()).expect("the fixture's policy");
    let opening = catalog.opening();
    let sites: BTreeMap<SiteId, &EconomicSiteSeed> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site))
        .collect();
    let (mut set, mut made, mut none) = (
        BTreeMap::<EconomicFunction, u64>::new(),
        BTreeMap::<EconomicFunction, u64>::new(),
        BTreeMap::<EconomicFunction, (u64, u128, u128)>::new(),
    );
    let mut empty_buyers = BTreeMap::<EconomicFunction, BTreeSet<SiteId>>::new();
    let work = persons_at_work(catalog);
    let mut nobody = BTreeSet::new();
    for row in &opening.policies.replenishment {
        let site = sites[&row.buyer_site_id];
        if site.processes.is_empty() {
            continue;
        }
        let key = (row.good_id, row.unit_id);
        let makes = policy.recipes.get(&site.function).is_some_and(|recipe| {
            let good = &policy.commodities[&recipe.output];
            (good.good_id, good.unit_id) == key
        });
        let stock = site
            .opening_stock
            .iter()
            .filter(|s| (s.amount.good_id, s.amount.unit_id) == key)
            .map(|s| s.amount.quantity)
            .sum::<u64>();
        if makes {
            *made.entry(site.function).or_default() += 1;
        } else if stock == 0 {
            let entry = none.entry(site.function).or_default();
            entry.0 += 1;
            entry.1 += u128::from(row.target_stock);
            entry.2 += u128::from(row.maximum_purchase);
            empty_buyers
                .entry(site.function)
                .or_default()
                .insert(site.site_id);
            if work.get(&site.site_id).copied().unwrap_or(0) == 0 {
                nobody.insert(site.site_id);
            }
        } else {
            assert_eq!(
                row.target_stock, stock,
                "{:?} restocks to its opening stock",
                site.site_id
            );
            *set.entry(site.function).or_default() += 1;
        }
    }
    println!("restocking rows at their opening stock, by trade: {set:?}");
    println!("rows left alone because the buyer makes the good, by trade: {made:?}");
    println!("rows left alone because the buyer opens with none (rows, sum of targets, sum of caps), by trade: {none:?}");
    println!(
        "buyers that open with none of a good: {}; of them with nobody at work: {}",
        empty_buyers.values().map(BTreeSet::len).sum::<usize>(),
        nobody.len()
    );
    assert!(set.values().sum::<u64>() > 0);
}

// ---- Task 14k: a route opens with room for the opening's own traffic ----

/// What the opening's own rows may ask of one pool in a period, in grams: its restocking rows, its machine orders
/// and its routed aid.
#[derive(Default, Clone, Copy)]
struct PoolAsk {
    goods: u128,
    machines: u128,
    aid: u128,
}

impl PoolAsk {
    fn total(self) -> u128 {
        self.goods + self.machines + self.aid
    }
}

/// The pools' asks, recomputed from the compiled opening alone.
fn pool_asks(opening: &economic_catalog::CapturedEconomicCatalog) -> BTreeMap<CorridorId, PoolAsk> {
    let opening = opening.opening();
    let grams: BTreeMap<(GoodId, UnitId), u128> = opening
        .commodities
        .iter()
        .filter_map(|row| match row.kind {
            CommodityKind::Storable { grams_per_unit } => {
                Some(((row.good_id, row.unit_id), u128::from(grams_per_unit)))
            }
            CommodityKind::PeriodService { .. } => None,
        })
        .collect();
    let routes: BTreeMap<_, RouteId> = opening
        .logistics
        .supplier_routes
        .iter()
        .map(|r| {
            (
                (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id),
                r.route_id,
            )
        })
        .collect();
    let mut pools_of = BTreeMap::<RouteId, Vec<CorridorId>>::new();
    for member in &opening.logistics.memberships {
        pools_of
            .entry(member.route_id)
            .or_default()
            .push(member.corridor_id);
    }
    let mut asks = BTreeMap::<CorridorId, PoolAsk>::new();
    let mut add = |route: &RouteId, grams: u128, kind: fn(&mut PoolAsk) -> &mut u128| {
        for pool in pools_of.get(route).map_or(&[][..], Vec::as_slice) {
            *kind(asks.entry(*pool).or_default()) += grams;
        }
    };
    for row in &opening.policies.replenishment {
        let key = (row.good_id, row.unit_id);
        if let Some(route) = routes.get(&(row.buyer_site_id, row.supplier_site_id, key.0, key.1)) {
            add(route, u128::from(row.maximum_purchase) * grams[&key], |a| {
                &mut a.goods
            });
        }
    }
    if let CatalogCapacity::Rolling(RollingProcessSupply::Equipment(equipment)) = &opening.capacity
    {
        let definitions: BTreeMap<_, _> = equipment.definitions.iter().map(|d| (d.id, d)).collect();
        let bindings: BTreeMap<_, _> = equipment
            .bindings
            .iter()
            .map(|b| (b.process_id, b))
            .collect();
        for policy in &equipment.investment_policies {
            let binding = bindings[&policy.process_id];
            let definition = definitions[&binding.definition_id];
            let key = (definition.equipment_good_id, definition.equipment_unit_id);
            let cohort = opening
                .equipment_position
                .cohorts
                .iter()
                .filter(|c| c.process_id == policy.process_id)
                .map(|c| c.units)
                .max()
                .unwrap_or(0);
            let Some(route) = routes.get(&(binding.site_id, policy.supplier_site_id, key.0, key.1))
            else {
                continue;
            };
            add(route, u128::from(cohort) * grams[&key], |a| &mut a.machines);
        }
    }
    for mandate in &opening.policies.aid_mandates {
        if let AidTransport::Routed { route_id, .. } = mandate.transport {
            let key = (mandate.good_id, mandate.unit_id);
            add(
                &route_id,
                u128::from(mandate.maximum_quantity) * grams[&key],
                |a| &mut a.aid,
            );
        }
    }
    asks
}

#[test]
fn a_route_has_room_for_the_openings_own_traffic() {
    let catalog = captured();
    let opening = catalog.opening();
    let reference = babylon_persistence::national_transport::national_transport_reference()
        .expect("the transport reference");
    let named: BTreeMap<CorridorId, (&str, u128)> = reference
        .pools()
        .iter()
        .map(|pool| {
            let mut bytes = b"NationalFreightPoolV1\0".to_vec();
            bytes.extend_from_slice(pool.id.as_bytes());
            (
                CorridorId::from_bytes(babylon_kernel::content_digest::sha256_of(&bytes)),
                (pool.id.as_str(), u128::from(pool.capacity_grams)),
            )
        })
        .collect();
    let asks = pool_asks(catalog);
    let member: BTreeSet<CorridorId> = opening
        .logistics
        .memberships
        .iter()
        .map(|m| m.corridor_id)
        .collect();
    // kind of pool -> (pools, pools raised, designed room, goods asked, machines asked, aid asked, fitted room)
    let mut kinds = BTreeMap::<String, [u128; 7]>::new();
    for supply in &opening.logistics.shared_capacity {
        if !member.contains(&supply.corridor_id) {
            continue;
        }
        let (id, designed) = named[&supply.corridor_id];
        let ask = asks.get(&supply.corridor_id).copied().unwrap_or_default();
        let room = u128::from(supply.grams_per_period);
        assert!(
            room >= ask.total(),
            "{id}: room {room} under an ask of {}",
            ask.total()
        );
        assert_eq!(room, designed.max(ask.total()), "{id}");
        let parts: Vec<&str> = id.split('|').collect();
        let kind = if parts[0] == "lane" {
            format!(
                "{}|{}|{}",
                parts[0],
                parts[1].split(':').next().unwrap_or(""),
                parts[parts.len() - 1]
            )
        } else {
            format!("{}|{}", parts[0], parts[1].split(':').next().unwrap_or(""))
        };
        let row = kinds.entry(kind).or_default();
        row[0] += 1;
        row[1] += u128::from(room > designed);
        row[2] += designed;
        row[3] += ask.goods;
        row[4] += ask.machines;
        row[5] += ask.aid;
        row[6] += room;
    }
    println!("by kind of pool: pools, raised, designed room, goods asked, machines asked, aid asked, fitted room (grams)");
    for (kind, row) in &kinds {
        println!("  {kind}: {row:?}");
    }
    let total: Vec<u128> = (0..7).map(|i| kinds.values().map(|r| r[i]).sum()).collect();
    println!("  all: {total:?}");
    // Reported, not asserted: a merchant that is also a maker is a SUPPLIER of its restocking rows.
    let grams: BTreeMap<(GoodId, UnitId), u128> = opening
        .commodities
        .iter()
        .filter_map(|row| match row.kind {
            CommodityKind::Storable { grams_per_unit } => {
                Some(((row.good_id, row.unit_id), u128::from(grams_per_unit)))
            }
            CommodityKind::PeriodService { .. } => None,
        })
        .collect();
    let mut as_supplier = BTreeMap::<SiteId, u128>::new();
    for row in &opening.policies.replenishment {
        *as_supplier.entry(row.supplier_site_id).or_default() +=
            u128::from(row.maximum_purchase) * grams[&(row.good_id, row.unit_id)];
    }
    let room: BTreeMap<_, _> = opening
        .logistics
        .shared_capacity
        .iter()
        .map(|r| (r.corridor_id, u128::from(r.grams_per_period)))
        .collect();
    let (mut makers, mut over) = (0_u64, 0_u64);
    for site in &opening.sites {
        let Some(merchant) = &site.merchant else {
            continue;
        };
        if site.processes.is_empty() {
            continue;
        }
        makers += 1;
        over += u64::from(
            as_supplier.get(&site.site_id).copied().unwrap_or(0) > room[&merchant.capacity_id],
        );
    }
    println!("merchants that are also makers: {makers}; of them asked as a supplier more than their own pool's room: {over}");
    assert!(total[1] > 0, "the opening raises pools");
}
