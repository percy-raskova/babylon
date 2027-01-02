//! Household units in Wayne: what the pooled budget groups hold and are paid today, read from the
//! engine's own accounts.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::PublicProgramTerms;
use babylon_material_circuit::{
    self as engine, AccountId, AdjustmentReceipt, CircuitAccounting, EmploymentTerms,
    FinalDemandPrincipalId, GoodId, LaborCompensation, MaterialCircuitState,
    MemberLaborCapacityRow, OutboundOrderId, PoolMembers, PublicSpendingRule, RestartTest,
    RollingProcessSupply, SiteId, StaffingMemberState, StopHold, TaxBasis, TaxPolicy, UnitId,
    MAX_STAFFING_MEMBERS,
};
use babylon_persistence::economic_catalog;
use babylon_persistence::economic_catalog::{
    CapturedEconomicCatalog, CatalogCapacity, CommodityLabel, CompiledEconomicOpening,
    EconomicCatalogInput, EconomicOpening, EconomicSourceView, ModRules, SourceArtifact,
    SourceArtifactKind,
};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::national_economy;
use babylon_persistence::national_economy::NationalGamePolicy;
use babylon_persistence::runtime_session::Band;
use babylon_practice_contract::CountyPeriodFacts;
use babylon_tick::material_replay::PreparedMaterialTick;
use babylon_tick::material_world;
use babylon_tick::replay_session::ReplayCommitDisposition;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use strike_reading::StrikeReading;
use uuid::Uuid;

#[path = "support/bills_reading.rs"]
mod bills_reading;
#[path = "support/capacity_chain.rs"]
mod capacity_chain;
#[path = "support/country_bands.rs"]
mod country_bands;
#[path = "support/country_bench.rs"]
mod country_bench;
#[path = "support/country_fund.rs"]
mod country_fund;
#[path = "support/country_rules.rs"]
mod country_rules;
#[path = "support/country_seekers.rs"]
mod country_seekers;
#[path = "support/country_sizes.rs"]
mod country_sizes;
#[path = "support/demand_record.rs"]
mod demand_record;
#[path = "support/earnings.rs"]
mod earnings;
#[path = "support/economy_health.rs"]
mod economy_health;
#[path = "support/equipment_count.rs"]
mod equipment_count;
#[path = "support/first_periods.rs"]
mod first_periods;
#[path = "support/household_accounts.rs"]
mod household_accounts;
#[path = "support/household_services.rs"]
mod household_services;
#[path = "support/machine_orders.rs"]
mod machine_orders;
#[path = "support/money_by_holder.rs"]
mod money_by_holder;
#[path = "support/money_circuit.rs"]
mod money_circuit;
#[path = "support/plan_terms.rs"]
mod plan_terms;
#[path = "support/provider_plans.rs"]
mod provider_plans;
#[path = "support/public_accounts.rs"]
mod public_accounts;
#[path = "support/region_politics.rs"]
mod region_politics;
#[path = "support/region_trades.rs"]
mod region_trades;
#[path = "support/reproduction.rs"]
mod reproduction;
#[path = "support/share_prices.rs"]
mod share_prices;
#[path = "support/shared_custom_count.rs"]
mod shared_custom_count;
#[path = "support/shared_custom_rows.rs"]
mod shared_custom_rows;
#[path = "support/site_money.rs"]
mod site_money;
#[path = "support/strike_reading.rs"]
mod strike_reading;
#[path = "support/supply_chain.rs"]
mod supply_chain;
#[path = "support/tick_reading.rs"]
mod tick_reading;
#[path = "support/value_basket.rs"]
mod value_basket;
#[path = "support/value_lines.rs"]
mod value_lines;
#[path = "support/where_it_stops.rs"]
mod where_it_stops;
#[path = "support/work_limits.rs"]
mod work_limits;

use capacity_chain::{ChainCarried, ChainFacts, ChainOpen};
use country_bands::{Bands, Held};
use country_bench::{BenchError, BenchPeriod, CountryBench, Parts, RuleSet};
use country_seekers::Wages;
use country_sizes::{CountrySizes, PlaceKey, PlaceSizes, SEEKER_BOUND};
use demand_record::{Counties, Moving, Reading, Table};
use economy_health::{BenchReceipts, Census, Opening};
use equipment_count::{EquipmentClose, EquipmentFacts};
use first_periods::{Close, Facts};
use household_accounts::{AccountReading, AccountSpec, PeriodReading, Session, TopTenth};
use household_services::{AccountCarried, AccountFacts, AccountOpen};
use money_by_holder::{HolderCarried, HolderFacts, HolderOpen};
use money_circuit::{Carried, CircuitFacts, CircuitOpen, Made};
use plan_terms::{PlanFacts, PlanOpen, PriceBase};
use reproduction::ReproductionRun;
use share_prices::SharePrices;
use supply_chain::{ChainSite, Names};
use tick_reading::TickReaders;
use value_basket::Basket;
use value_lines::ValueFacts;
use where_it_stops::{StopsCarried, StopsOpen};
use work_limits::{Customers, LimitFacts, RunOpen};

/// The County Review's recorded campaign; no organizer commitment is made, so the run matches its
/// `no-contact` line.
fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036))
}

/// One spec for each county group, in the config's order, with its households by band.
fn pooled_specs(session: &Session) -> Vec<AccountSpec> {
    let register = session
        .material()
        .county_review()
        .expect("the national opening has a county section");
    let (config, roster) = (register.config(), &register.state().roster);
    config
        .groups
        .iter()
        .enumerate()
        .map(|(at, group)| {
            let at = u32::try_from(at).expect("few groups");
            let mut bands = BTreeMap::<Band, u64>::new();
            for row in roster.rows.iter().filter(|row| row.key.group == at) {
                *bands.entry(row.key.band).or_default() += row.households;
            }
            AccountSpec {
                label: group.label.clone(),
                principal: FinalDemandPrincipalId::from_bytes(group.group_id),
                bands: bands
                    .into_iter()
                    .filter(|(_, households)| *households > 0)
                    .collect(),
            }
        })
        .collect()
}

fn opened_session(catalog: CapturedEconomicCatalog, name: &str) -> Session {
    catalog
        .create_foundation(
            ReplaySessionId::try_from(name).expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("foundation")
        .into_session()
        .expect("session")
}

fn pooled_catalog() -> CapturedEconomicCatalog {
    let catalog = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_catalog_input(),
        campaign(),
    )
    .expect("the national campaign");
    assert_eq!(catalog.compiler_version(), "national-world-v12");
    catalog
}

/// The twelve-trade scenario's defines (policy schema 8): the rebuilt scenario the builder writes.
const TWELVE_TRADES_DEFINES: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/defines.toml");

/// The side file beside the rebuilt scenario: the switch of shared custom (Task 12 of the shared custom plan).
const OPENING_CUSTOM: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/opening-custom.toml");

/// The side file as it stood before it held a table (Tasks 12 and 13): the switch alone. The tests of the dealing
/// and of the table's compiler read the country with it.
const SHARED_ONLY_SIDE: &[u8] = include_bytes!("support/shared_only_side.toml");

/// The defines and a side file joined, `defines + "\n" + side`.
fn joined_with(side: &[u8]) -> Vec<u8> {
    let mut joined = TWELVE_TRADES_DEFINES.to_vec();
    joined.push(b'\n');
    joined.extend_from_slice(side);
    joined
}

/// The text the rebuilt country is read from: the defines and the committed side file.
fn twelve_trades_joined() -> Vec<u8> {
    joined_with(OPENING_CUSTOM)
}

/// The rebuilt country with the switch of shared custom and no table of day-one demand.
fn shared_only_input() -> EconomicCatalogInput {
    economic_catalog::national_catalog_input_for(&joined_with(SHARED_ONLY_SIDE))
        .expect("the defines and the switch parse")
}

/// The scenario a bench run names: the shipped one, or the twelve trades.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scenario {
    Shipped,
    TwelveTrades,
}

impl Scenario {
    const fn name(self) -> &'static str {
        match self {
            Self::Shipped => "shipped",
            Self::TwelveTrades => "twelve-trades",
        }
    }

    fn input(self) -> EconomicCatalogInput {
        match self {
            Self::Shipped => economic_catalog::national_catalog_input(),
            Self::TwelveTrades => {
                economic_catalog::national_catalog_input_for(&twelve_trades_joined())
                    .expect("the twelve-trade defines and the side file parse")
            }
        }
    }

    const fn compiler(self) -> &'static str {
        match self {
            Self::Shipped => "national-world-v12",
            Self::TwelveTrades => "national-world-v13",
        }
    }

    /// The wage a seeker is offered where its pool pays none.
    const fn wages(self) -> Wages {
        match self {
            Self::Shipped => Wages::Default,
            Self::TwelveTrades => Wages::PlaceAverage,
        }
    }

    /// The scenario captured as the campaign compiler builds it, with the census its record reads.
    fn captured(self) -> (CapturedEconomicCatalog, Census) {
        let input = self.input();
        let wage = match self {
            Self::Shipped => Some(default_wage(&input)),
            Self::TwelveTrades => None,
        };
        let catalog = CapturedEconomicCatalog::capture_national_campaign(input, campaign())
            .expect("the national campaign");
        assert_eq!(catalog.compiler_version(), self.compiler());
        let census = match wage {
            Some(wage) => Census::new(catalog.opening(), wage),
            None => {
                Census::observed(catalog.opening()).expect("the opening pays some member a wage")
            }
        };
        (catalog, census)
    }
}

#[test]
fn the_pooled_opening_accounts_add_back() {
    let session = opened_session(pooled_catalog(), "household-units-pooled");
    let specs = pooled_specs(&session);
    let accounts = household_accounts::read_accounts(&session, &specs);
    assert_eq!(specs.len(), 8);
    assert!(
        specs[4].bands.is_empty(),
        "the collective residence has no roster rows"
    );
    let ordinary: Vec<_> = (0..8).filter(|&i| accounts[i].households > 0).collect();
    assert_eq!(ordinary.len(), 7);
    assert_eq!(
        ordinary
            .iter()
            .map(|&i| accounts[i].households)
            .sum::<u64>(),
        700_591
    );
    for (spec, account) in specs.iter().zip(&accounts) {
        assert_eq!(
            spec.bands.iter().map(|b| b.1).sum::<u64>(),
            account.households,
            "{}",
            spec.label
        );
        assert_eq!(
            account.net_assets_micros,
            account.cash_micros + account.pantry_cost_micros + account.other_assets_micros,
            "{}",
            spec.label
        );
    }
    let mut totals = BTreeMap::<Band, u64>::new();
    for (band, households) in specs.iter().flat_map(|spec| spec.bands.iter()) {
        *totals.entry(*band).or_default() += households;
    }
    assert_eq!(
        totals,
        BTreeMap::from([
            (Band::Top1, 7_006),
            (Band::Next9, 63_054),
            (Band::Next40, 280_236),
            (Band::Bottom50, 350_295),
        ])
    );
    let config = session
        .material()
        .county_review()
        .expect("county section")
        .config();
    let named: BTreeSet<usize> = (0..specs.len())
        .filter(|&i| household_accounts::is_top_tenth(&specs[i]))
        .collect();
    let owning: BTreeSet<usize> = (0..specs.len())
        .filter(|&i| !specs[i].bands.is_empty() && config.groups[i].has_ownership_income)
        .collect();
    assert_eq!(
        named, owning,
        "the top tenth is the groups with ownership income"
    );
    assert_eq!(
        household_accounts::top_tenth(&specs, &accounts, None).households,
        70_060
    );
}

/// The reader's figures against the county register's facts for the period just committed.
fn check_period(
    facts: &CountyPeriodFacts,
    specs: &[AccountSpec],
    accounts: &[AccountReading],
    period_readings: &[PeriodReading],
    period: u64,
) {
    assert_eq!(
        facts.period, period,
        "the register's facts are of this close"
    );
    for (at, spec) in specs.iter().enumerate() {
        let (account, read, group) = (&accounts[at], &period_readings[at], &facts.groups[at]);
        let label = &spec.label;
        assert_eq!(
            account.net_assets_micros,
            account.cash_micros + account.pantry_cost_micros + account.other_assets_micros,
            "{label}: net assets add back in period {period}"
        );
        assert_eq!(
            read.ownership_income_micros, group.ownership_income_micros,
            "{label}"
        );
        assert_eq!(read.support_micros, group.support_income_micros, "{label}");
        assert_eq!(read.aid_micros, group.aid_income_micros, "{label}");
        assert_eq!(
            read.wage_tax_collected_micros, group.wage_tax_collected_micros,
            "{label}"
        );
        assert_eq!(account.households, group.closing_households, "{label}");
        if period == 1 {
            assert_eq!(
                read.ownership_income_micros, 0,
                "{label}: nothing is paid in period 1"
            );
        }
    }
}

fn account_json(account: &AccountReading, period: Option<&PeriodReading>) -> Value {
    let mut row = json!({
        "households": account.households,
        "persons": account.persons,
        "labor_force": account.labor_force,
        "cash_micros": account.cash_micros.to_string(),
        "pantry_cost_micros": account.pantry_cost_micros.to_string(),
        "other_assets_micros": account.other_assets_micros.to_string(),
        "net_assets_micros": account.net_assets_micros.to_string(),
    });
    let Some(period) = period else { return row };
    let needs: Map<String, Value> = period
        .needs
        .iter()
        .map(|need| {
            (
                need.key.clone(),
                json!({
                    "required": need.required,
                    "unmet": need.unmet,
                    "unpaid": need.unpaid,
                    "unsupplied": need.unsupplied,
                    "cost_micros": need.cost_micros.to_string(),
                }),
            )
        })
        .collect();
    let flows = json!({
        "wages_micros": period.wages_micros.to_string(),
        "support_micros": period.support_micros.to_string(),
        "aid_micros": period.aid_micros.to_string(),
        "company_payouts_micros": period.company_payouts_micros.to_string(),
        "site_distributions_micros": period.site_distributions_micros.to_string(),
        "ownership_income_micros": period.ownership_income_micros.to_string(),
        "wage_tax_assessed_micros": period.wage_tax_assessed_micros.to_string(),
        "wage_tax_collected_micros": period.wage_tax_collected_micros.to_string(),
        "needs_cost_micros": period.needs_cost_micros.to_string(),
        "needs": needs,
    });
    row.as_object_mut()
        .expect("a JSON object")
        .extend(flows.as_object().expect("a JSON object").clone());
    row
}

fn top_tenth_json(sums: &TopTenth) -> Value {
    assert!(
        sums.household_net_assets_micros > 0,
        "households hold wealth to be measured"
    );
    let share_bps = sums.net_assets_micros * 10_000 / sums.household_net_assets_micros;
    let mut row = json!({
        "households": sums.households,
        "net_assets_micros": sums.net_assets_micros.to_string(),
        "household_net_assets_micros": sums.household_net_assets_micros.to_string(),
        "ownership_income_micros": sums.ownership_income_micros.to_string(),
        "needs_cost_micros": sums.needs_cost_micros.to_string(),
        "share_bps": share_bps.to_string(),
        "law_share": "2/3",
    });
    if sums.needs_cost_micros > 0 {
        let over = sums.ownership_income_micros * 10_000 / sums.needs_cost_micros;
        row["ownership_over_needs_bps"] = json!(over.to_string());
    }
    row
}

/// Households in the roster rows of each spec's group that have no crew (nobody in the labor force).
fn crewless_households(session: &Session, specs: &[AccountSpec]) -> Vec<u64> {
    let register = session
        .material()
        .county_review()
        .expect("the national opening has a county section");
    let roster = &register.state().roster;
    (0..specs.len())
        .map(|at| {
            let at = u32::try_from(at).expect("few groups");
            roster
                .rows
                .iter()
                .filter(|row| row.key.group == at && row.key.crew.is_none())
                .map(|row| row.households)
                .sum()
        })
        .collect()
}

/// C8's test: at the opening, each ordinary account has a person outside the labor force for each
/// household. A crew row holds someone in the labor force for each household, so the opening's
/// persons rule can refuse only a group with crewless rows; the flag is `null` for the others.
fn other_persons_json(
    specs: &[AccountSpec],
    opening: &[AccountReading],
    crewless: &[u64],
) -> Vec<Value> {
    specs
        .iter()
        .zip(opening)
        .zip(crewless)
        .filter(|((_, account), _)| account.households > 0)
        .map(|((spec, account), &crewless)| {
            let other = account.persons - account.labor_force;
            json!({
                "label": spec.label,
                "persons": account.persons,
                "labor_force": account.labor_force,
                "households": account.households,
                "crewless_households": crewless,
                "other_persons": other,
                "admits_every_crewless_unit": (crewless > 0).then_some(other >= account.households),
            })
        })
        .collect()
}

fn period_json(
    specs: &[AccountSpec],
    accounts: &[AccountReading],
    period: Option<&[PeriodReading]>,
    at: u64,
) -> Value {
    let rows: Vec<Value> = accounts
        .iter()
        .enumerate()
        .map(|(i, account)| account_json(account, period.map(|rows| &rows[i])))
        .collect();
    json!({
        "period": at,
        "accounts": rows,
        "top_tenth": top_tenth_json(&household_accounts::top_tenth(specs, accounts, period)),
    })
}

/// Closes one period with no organizer commitment; `read` sees the candidate before it commits.
fn close_period_with<T>(
    session: &mut Session,
    period: u64,
    read: impl FnOnce(&Session, &PreparedMaterialTick<HypergraphStore>) -> T,
) -> T {
    let actions = babylon_practice_contract::organizer_action_batch(
        session.material().organizer_config().expect("organizer"),
        session.material().organizer_state().expect("state"),
        None,
        session.graph_session().session_identity().clone(),
    )
    .expect("the no-command organizer action batch");
    assert_eq!(actions.resolve_tick(), period);
    let candidate = session
        .prepare_advance(&actions)
        .expect("ordinary national close");
    let read = read(session, &candidate);
    session
        .commit_prepared_and_publish(&mut CollectingSink::default(), candidate, |_, _| {
            Ok::<_, &str>(ReplayCommitDisposition::Committed)
        })
        .expect("the period commits");
    read
}

/// Closes one period; returns the readings of the close and of the state after it.
fn close_period(
    session: &mut Session,
    labels: &[CommodityLabel],
    specs: &[AccountSpec],
    period: u64,
) -> (Vec<PeriodReading>, Vec<AccountReading>) {
    let readings = close_period_with(session, period, |session, candidate| {
        household_accounts::read_period(session, candidate, labels, specs)
    });
    (readings, household_accounts::read_accounts(session, specs))
}

#[test]
#[ignore = "writes reports/household-units-2026-11-20/wayne-pooled-accounts.json"]
fn record_wayne_pooled_accounts() {
    let catalog = pooled_catalog();
    let labels = catalog.opening().commodity_labels.clone();
    let compiler = catalog.compiler_version().to_owned();
    let mut session = opened_session(catalog, "household-units-pooled-record");
    let specs = pooled_specs(&session);
    let opening = household_accounts::read_accounts(&session, &specs);
    let crewless = crewless_households(&session, &specs);
    let mut periods = vec![period_json(&specs, &opening, None, 0)];
    for period in 1..=34 {
        let (readings, accounts) = close_period(&mut session, &labels, &specs, period);
        let facts = session
            .material()
            .county_review()
            .expect("county section")
            .state()
            .last_facts
            .clone()
            .expect("the close left facts");
        check_period(&facts, &specs, &accounts, &readings, period);
        periods.push(period_json(&specs, &accounts, Some(&readings), period));
    }
    let report = json!({
        "campaign": campaign().as_uuid().to_string(),
        "replay_seed": 319,
        "compiler": compiler,
        "accounts": specs.iter().map(|spec| json!({
            "label": spec.label,
            "bands": spec.bands.iter().map(|(band, households)| json!([band, households])).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "periods": periods,
        "other_persons": other_persons_json(&specs, &opening, &crewless),
    });
    let text = serde_json::to_string_pretty(&report).expect("the report serializes") + "\n";
    assert!(text.len() < 1_048_576, "the report is {} bytes", text.len());
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../reports/household-units-2026-11-20/wayne-pooled-accounts.json");
    std::fs::create_dir_all(path.parent().expect("the report has a directory"))
        .expect("the report directory is created");
    std::fs::write(&path, text).expect("the report is written");
}

/// One site's record across the recorded periods.
fn chain_json(site: &ChainSite, floors: &[Value], periods: &[Value]) -> Value {
    json!({
        "site": supply_chain::short(site.site),
        "label": site.label,
        "location": site.location,
        "roles": site.roles,
        "cash_floors": floors,
        "periods": periods,
    })
}

/// Households of one county in the opening, by principal.
fn county_principals(opening: &EconomicOpening, geoid: &str) -> BTreeSet<FinalDemandPrincipalId> {
    let location = format!("county:{geoid}");
    opening
        .households
        .iter()
        .filter(|row| row.location.to_string() == location && row.households > 0)
        .map(|row| row.principal_id)
        .collect()
}

/// Plays `periods` closes and returns the chain report: each Wayne need's seller, one step
/// upstream, the business-services providers of those, and the four needs of Wayne and Cook.
fn chain_report(catalog: CapturedEconomicCatalog, periods: u64) -> Value {
    let names = Names::new(catalog.opening());
    let cook = county_principals(catalog.opening(), "17031");
    let compiler = catalog.compiler_version().to_owned();
    let mut session = opened_session(catalog, "household-units-supply-chain");
    let names = names.with_processes(&session);
    let wayne: Vec<_> = pooled_specs(&session)
        .iter()
        .filter(|spec| !spec.bands.is_empty())
        .map(|spec| spec.principal)
        .collect();
    let sites = supply_chain::chain_sites(&session, &names, &wayne);
    let floors: Vec<_> = sites
        .iter()
        .map(|site| supply_chain::floors(&session, &names, site.site))
        .collect();
    let mut records = vec![Vec::new(); sites.len()];
    let mut counties = Vec::new();
    let wayne: BTreeSet<_> = wayne.into_iter().collect();
    for period in 1..=periods {
        let opening: Vec<_> = sites
            .iter()
            .map(|site| supply_chain::site_opening(&session, &names, site.site))
            .collect();
        let (closes, needs) = close_period_with(&mut session, period, |session, candidate| {
            let receipts =
                material_world::decode_material_receipts(candidate.material().receipt_bytes())
                    .expect("canonical material receipts");
            let closes: Vec<_> = sites
                .iter()
                .map(|site| supply_chain::site_close(&receipts, &names, site.site))
                .collect();
            let needs = json!({
                "period": period,
                "wayne_26163": supply_chain::county_needs(session, &receipts, &names, &wayne),
                "cook_17031": supply_chain::county_needs(session, &receipts, &names, &cook),
            });
            (closes, needs)
        });
        counties.push(needs);
        for (at, (open, close)) in opening.into_iter().zip(closes).enumerate() {
            let after = supply_chain::site_after(&session, &names, sites[at].site);
            records[at]
                .push(json!({"period": period, "opening": open, "close": close, "after": after}));
        }
    }
    json!({
        "campaign": campaign().as_uuid().to_string(),
        "replay_seed": 319,
        "compiler": compiler,
        "cook_household_principals": cook.len(),
        "county_needs": counties,
        "sites": sites.iter().zip(&floors).zip(&records).map(|((site, floors), periods)| chain_json(site, floors, periods)).collect::<Vec<_>>(),
    })
}

fn write_report(report: &Value, path: &Path) {
    let text = serde_json::to_string_pretty(report).expect("the report serializes") + "\n";
    assert!(text.len() < 1_048_576, "the report is {} bytes", text.len());
    std::fs::write(path, text).expect("the report is written");
}

#[test]
#[ignore = "writes reports/household-units-2026-11-20/wayne-supply-chain.json"]
fn record_wayne_supply_chain() {
    let report = chain_report(pooled_catalog(), 10);
    write_report(
        &report,
        &Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../reports/household-units-2026-11-20/wayne-supply-chain.json"),
    );
}

/// The shipped national policy text, as captured in the catalog input.
fn policy_text(input: &EconomicCatalogInput) -> String {
    let source = input
        .sources
        .iter()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the national input carries its game policy");
    String::from_utf8(source.bytes().to_vec()).expect("the policy is text")
}

/// The national catalog input with `edits` made to its policy text, each exactly once.
fn edited_input(edits: &[(&str, &str)]) -> EconomicCatalogInput {
    let mut input = economic_catalog::national_catalog_input();
    let mut text = policy_text(&input);
    for (old, new) in edits {
        assert_eq!(text.matches(old).count(), 1, "one exact place for {old:?}");
        text = text.replacen(old, new, 1);
    }
    let source = input
        .sources
        .iter_mut()
        .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
        .expect("the national input carries its game policy");
    *source = SourceArtifact::capture(source.kind(), text.into_bytes());
    input
}

/// The policy's default wage, read from its text.
fn default_wage(input: &EconomicCatalogInput) -> i128 {
    let text = policy_text(input);
    let line = text
        .lines()
        .find_map(|line| line.strip_prefix("default_wage_micros_per_hour = "))
        .expect("the policy names a default wage");
    line.trim().parse().expect("the default wage is an integer")
}

/// Plays `periods` closes of one policy and returns its health record.
fn health_report(name: &str, edits: &[(&str, &str)], periods: u64) -> Value {
    let input = edited_input(edits);
    let wage = default_wage(&input);
    let catalog = CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign");
    let compiler = catalog.compiler_version().to_owned();
    let census = Census::new(catalog.opening(), wage);
    let mut session = opened_session(catalog, "economy-health");
    let mut rows = Vec::new();
    for period in 1..=periods {
        let open = Opening::read(&census, session.catalog(), session.material().state());
        let receipts = close_period_with(&mut session, period, |_, candidate| {
            material_world::decode_material_receipts(candidate.material().receipt_bytes())
                .expect("canonical material receipts")
        });
        rows.push(economy_health::period_record(
            &census,
            &open,
            &receipts,
            session.catalog(),
            session.material().state(),
        ));
    }
    let panel: Vec<Value> = census
        .panel
        .iter()
        .map(|county| json!({"name": county.name, "geoid": county.geoid, "rule": county.rule}))
        .collect();
    json!({
        "campaign": campaign().as_uuid().to_string(),
        "replay_seed": 319,
        "compiler": compiler,
        "candidate": name,
        "policy_edits": edits,
        "default_wage_micros_per_hour": wage.to_string(),
        "columns": economy_health::columns(),
        "panel": panel,
        "periods": rows,
    })
}

/// Writes a record one period to a line, with a trailing newline, and returns the file's size.
fn write_compact_unbounded(report: &Value, path: &Path) -> usize {
    let mut head = report.clone();
    let periods = head
        .as_object_mut()
        .expect("a JSON object")
        .remove("periods")
        .expect("a record has periods");
    let lines: Vec<String> = periods
        .as_array()
        .expect("periods are a list")
        .iter()
        .map(|row| serde_json::to_string(row).expect("a period serializes"))
        .collect();
    let mut text = serde_json::to_string_pretty(&head).expect("the head serializes");
    text.truncate(text.len() - 2);
    text += ",\n  \"periods\": [\n    ";
    text += &lines.join(",\n    ");
    text += "\n  ]\n}\n";
    let size = text.len();
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("the directory is made");
    std::fs::write(path, text).expect("the record is written");
    size
}

/// Writes a record one period to a line, with a trailing newline, under 1 MiB.
fn write_compact(report: &Value, path: &Path) {
    let size = write_compact_unbounded(report, path);
    assert!(size < 1_048_576, "the record is {size} bytes");
}

#[test]
fn the_health_reader_adds_back_at_the_opening() {
    let input = economic_catalog::national_catalog_input();
    let wage = default_wage(&input);
    assert_eq!(wage, 24_000_000);
    let catalog = CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign");
    let census = Census::new(catalog.opening(), wage);
    let seeded = economy_health::opening_counts(catalog.opening());
    let sites = catalog.opening().sites.len();
    let session = opened_session(catalog, "economy-health-opening");
    assert_eq!(
        economy_health::session_counts(&census, session.material().state()),
        seeded
    );
    assert!(
        seeded["domestic"][0] > 100_000_000,
        "the nation's households"
    );
    assert_eq!(
        economy_health::site_counts(&census).values().sum::<u64>(),
        u64::try_from(sites).expect("few sites")
    );
    let geoids: Vec<&str> = census.panel.iter().map(|c| c.geoid.as_str()).collect();
    assert_eq!(geoids.len(), 6);
    assert_eq!(geoids[..4], ["26163", "17031", "06037", "48201"]);
    let money = economy_health::money_record(&census, session.material().state());
    let book: i128 = economy_health::economy(session.material().state())
        .book
        .snapshot()
        .accounts
        .iter()
        .map(|row| row.cash.micro_units())
        .sum();
    assert_eq!(money["cash_total"], json!(book.to_string()));
}

/// The lowercase hex of the shipped campaign's three-period health record, as the tick's reader
/// writes it. Filled in once, from the first run, and never edited after.
const THREE_PERIOD_RECORD_DIGEST: &str =
    "4976714827bc7c65e2b822b94a684828f3110b933f3ad2bbcae1def4898515b7";

#[test]
#[ignore = "three national periods through the tick; run by Task 2's gate"]
fn the_reader_writes_the_same_record_for_three_periods() {
    let record = health_report("shipped", &[], 3);
    let bytes = serde_json::to_vec(&record).expect("the record serializes");
    let mut digest = String::new();
    for byte in babylon_kernel::content_digest::sha256_of(&bytes) {
        write!(digest, "{byte:02x}").expect("a string takes text");
    }
    assert_eq!(digest, THREE_PERIOD_RECORD_DIGEST);
}

/// The periods the summaries and the README read.
const SUMMARY_PERIODS: [u64; 7] = [1, 2, 3, 4, 5, 13, 34];

fn int(value: &Value) -> i128 {
    value
        .as_str()
        .map_or_else(|| value.as_i64().map(i128::from), |text| text.parse().ok())
        .expect("an integer figure")
}

/// Unmet over required for each need, summed over every place abroad.
fn abroad_unmet(row: &Value) -> Map<String, Value> {
    let mut sums = BTreeMap::<&str, [u64; 2]>::new();
    for place in row["abroad"].as_object().expect("places abroad").values() {
        for need in economy_health::NEEDS {
            let cells = &place[need];
            let sum = sums.entry(need).or_default();
            sum[0] += cells[0].as_u64().unwrap_or(0);
            sum[1] += cells[1].as_u64().unwrap_or(0);
        }
    }
    sums.into_iter()
        .map(|(need, [required, unmet])| {
            let share = (required > 0).then(|| u128::from(unmet) * 10_000 / u128::from(required));
            (need.to_owned(), json!(share))
        })
        .collect()
}

/// Sites under each floor, idle with a plan, and the functions they are in.
fn business_summary(row: &Value) -> Value {
    let mut totals = [0_i128; 3];
    let mut under = BTreeSet::new();
    for (scope, functions) in row["businesses"].as_object().expect("businesses") {
        for (function, cells) in functions.as_object().expect("functions") {
            for (at, total) in totals.iter_mut().enumerate() {
                *total += int(&cells[at + 1]);
            }
            if int(&cells[1]) + int(&cells[2]) > 0 {
                under.insert(format!("{scope} {function}"));
            }
        }
    }
    json!({
        "under_service_input_floor": totals[0],
        "under_replenishment_floor": totals[1],
        "zero_output_with_a_plan": totals[2],
        "functions_with_sites_under_a_floor": under,
    })
}

/// The products whose designed process does not cover its cost.
fn below_cost(row: &Value) -> Vec<String> {
    let mut names = Vec::new();
    for (name, product) in row["products"].as_object().expect("products") {
        for process in product["processes"].as_array().expect("processes") {
            let verdict = process["verdict"].as_str().expect("a verdict");
            if verdict != "covers cost" {
                names.push(format!("{name}: {verdict}"));
            }
        }
    }
    names
}

fn summary_row(row: &Value) -> Value {
    let supply = &row["supply"];
    let mut unmet = Map::new();
    let mut bands = Map::new();
    for need in economy_health::NEEDS {
        unmet.insert(need.to_owned(), supply[need]["sum"][4].clone());
        bands.insert(need.to_owned(), supply[need]["county_bands"].clone());
    }
    let jobs = &row["jobs"];
    json!({
        "period": row["period"],
        "national_unmet_share_bps": unmet,
        "counties_by_band": bands,
        "abroad_unmet_share_bps": abroad_unmet(row),
        "domestic_at_work_close": jobs["domestic"]["all"][2],
        "domestic_looking_close": jobs["domestic"]["all"][3],
        "abroad_at_work_close": jobs["foreign"]["all"][2],
        "businesses": business_summary(row),
        "below_cost": below_cost(row),
    })
}

/// The README's table for one record.
fn summary(record: &Value) -> Vec<Value> {
    record["periods"]
        .as_array()
        .expect("periods")
        .iter()
        .filter(|row| SUMMARY_PERIODS.contains(&row["period"].as_u64().expect("a period")))
        .map(summary_row)
        .collect()
}

fn report_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../reports/economy-repair-2026-11-20")
        .join(name)
}

#[test]
#[ignore = "writes reports/economy-repair-2026-11-20/national-economy-health.json"]
fn record_national_economy_health() {
    let record = health_report("shipped", &[], 34);
    write_compact(&record, &report_path("national-economy-health.json"));
}

/// Candidate repairs, each a set of exact edits to the shipped policy text.
const SWEEP_OFF: (&str, &str) = (
    "opening_treasury_bps = 1000\n",
    "opening_treasury_bps = 0\n",
);
const BUSINESS_SERVICES_48: (&str, &str) = (
    "output = \"business_services\"\noutput_units_per_batch = 16\n",
    "output = \"business_services\"\noutput_units_per_batch = 48\n",
);
const EXTRACTION_16: (&str, &str) = (
    "output = \"resources\"\noutput_units_per_batch = 8\nlabor_hours_per_batch = 16\ninputs = { resource_deposit = 8,",
    "output = \"resources\"\noutput_units_per_batch = 16\nlabor_hours_per_batch = 16\ninputs = { resource_deposit = 16,",
);
/// Round 1 after C: extraction makes 32 units a batch from 32 units of deposit (16 hours).
const EXTRACTION_32: (&str, &str) = (
    "output = \"resources\"\noutput_units_per_batch = 8\nlabor_hours_per_batch = 16\ninputs = { resource_deposit = 8,",
    "output = \"resources\"\noutput_units_per_batch = 32\nlabor_hours_per_batch = 16\ninputs = { resource_deposit = 32,",
);
/// Round 2: energy makes 320 units of utility a batch (16 hours, 8 units of resources).
const ENERGY_320: (&str, &str) = (
    "output = \"utility\"\noutput_units_per_batch = 160\n",
    "output = \"utility\"\noutput_units_per_batch = 320\n",
);
/// Round 3: no secondary supplier abroad; every retailer and producer buys its whole need at home.
const NO_FOREIGN_PROCUREMENT: (&str, &str) = (
    "foreign_procurement_bps = 2500 ",
    "foreign_procurement_bps = 0 ",
);
/// Round 4: the county pays each opening job-seeker sixteen periods of food a period (the most
/// the policy admits), not one.
const SUPPORT_16: (&str, &str) = (
    "reserve_food_support_periods = 1\n",
    "reserve_food_support_periods = 16\n",
);
/// Round 4: food makes 32 parcels a batch (16 hours, the same inputs).
const FOOD_32: (&str, &str) = (
    "output = \"food\"\noutput_units_per_batch = 16\n",
    "output = \"food\"\noutput_units_per_batch = 32\n",
);
const C_EDITS: [(&str, &str); 3] = [SWEEP_OFF, BUSINESS_SERVICES_48, EXTRACTION_16];
const E_EDITS: [(&str, &str); 4] = [SWEEP_OFF, BUSINESS_SERVICES_48, EXTRACTION_32, ENERGY_320];
const F_EDITS: [(&str, &str); 5] = [
    SWEEP_OFF,
    BUSINESS_SERVICES_48,
    EXTRACTION_32,
    ENERGY_320,
    NO_FOREIGN_PROCUREMENT,
];
const G_EDITS: [(&str, &str); 4] = [
    SWEEP_OFF,
    BUSINESS_SERVICES_48,
    EXTRACTION_16,
    NO_FOREIGN_PROCUREMENT,
];
const H_EDITS: [(&str, &str); 6] = [
    SWEEP_OFF,
    BUSINESS_SERVICES_48,
    EXTRACTION_32,
    ENERGY_320,
    NO_FOREIGN_PROCUREMENT,
    SUPPORT_16,
];
const I_EDITS: [(&str, &str); 6] = [
    SWEEP_OFF,
    BUSINESS_SERVICES_48,
    EXTRACTION_32,
    ENERGY_320,
    NO_FOREIGN_PROCUREMENT,
    FOOD_32,
];
/// Round 5: no wage tax and no operating-income tax, so no money leaves circulation into the
/// public accounts.
const NO_WAGE_TAX: (&str, &str) = ("wage_tax_bps = 1500\n", "wage_tax_bps = 0\n");
const NO_OPERATING_TAX: (&str, &str) = (
    "operating_income_tax_bps = 1500\n",
    "operating_income_tax_bps = 0\n",
);
const J_EDITS: [(&str, &str); 8] = [
    SWEEP_OFF,
    BUSINESS_SERVICES_48,
    EXTRACTION_32,
    ENERGY_320,
    NO_FOREIGN_PROCUREMENT,
    FOOD_32,
    NO_WAGE_TAX,
    NO_OPERATING_TAX,
];
const K_EDITS: [(&str, &str); 7] = [
    SWEEP_OFF,
    BUSINESS_SERVICES_48,
    EXTRACTION_32,
    ENERGY_320,
    NO_FOREIGN_PROCUREMENT,
    FOOD_32,
    SUPPORT_16,
];
const CANDIDATES: [(&str, &[(&str, &str)]); 12] = [
    ("shipped", &[]),
    ("A", &[SWEEP_OFF]),
    ("B", &[SWEEP_OFF, BUSINESS_SERVICES_48]),
    ("C", &C_EDITS),
    ("D", &[SWEEP_OFF, BUSINESS_SERVICES_48, EXTRACTION_32]),
    ("E", &E_EDITS),
    ("F", &F_EDITS),
    ("G", &G_EDITS),
    ("H", &H_EDITS),
    ("I", &I_EDITS),
    ("J", &J_EDITS),
    ("K", &K_EDITS),
];

#[test]
#[ignore = "writes reports/economy-repair-2026-11-20/experiments.json; ECONOMY_CANDIDATES=A,B plays only those"]
fn record_economy_repair_candidates() {
    let only = std::env::var("ECONOMY_CANDIDATES").ok();
    let chosen = |name: &str| {
        only.as_deref()
            .is_none_or(|list| list.split(',').any(|n| n == name))
    };
    let mut rows = Vec::new();
    for (name, edits) in CANDIDATES.iter().filter(|(name, _)| chosen(name)) {
        let record = health_report(name, edits, 34);
        let full =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("economy-repair/{name}.json"));
        write_compact(&record, &full);
        rows.push(json!({"candidate": name, "policy_edits": edits, "summary": summary(&record)}));
    }
    let path = match only {
        None => report_path("experiments.json"),
        Some(_) => {
            Path::new(env!("CARGO_TARGET_TMPDIR")).join("economy-repair/experiments-partial.json")
        }
    };
    write_report(&json!({"candidates": rows}), &path);
}

#[test]
#[ignore = "writes the Wayne supply chain of one candidate (ECONOMY_CANDIDATE) under the target's tmp"]
fn record_wayne_supply_chain_of_a_candidate() {
    let name = std::env::var("ECONOMY_CANDIDATE").unwrap_or_else(|_| "C".to_owned());
    let (_, edits) = CANDIDATES
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .expect("a named candidate");
    let catalog =
        CapturedEconomicCatalog::capture_national_campaign(edited_input(edits), campaign())
            .expect("the national campaign");
    let path =
        Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("economy-repair/chain-{name}.json"));
    write_report(&chain_report(catalog, 10), &path);
}

/// The twenty places with the most new seeker rows, from the most, then by place.
fn busiest_places(sizes: &CountrySizes) -> Vec<(&PlaceKey, &PlaceSizes)> {
    let mut places: Vec<_> = sizes.by_place.iter().collect();
    places.sort_by(|a, b| b.1.new_rows.cmp(&a.1.new_rows).then(a.0.cmp(b.0)));
    places.truncate(20);
    places
}

/// A sum of sizes, failing with words rather than wrapping.
fn sum(mut values: impl Iterator<Item = u64>) -> u64 {
    values
        .try_fold(0_u64, u64::checked_add)
        .expect("a sum of sizes overflowed u64")
}

#[test]
fn the_country_s_sizes() {
    let catalog = pooled_catalog();
    let opening = catalog.opening();
    let compiled = opening.compile().expect("the shipped opening compiles");
    let sizes = country_sizes::country_sizes(opening, &compiled);
    println!(
        "members_with_seekers {} against SEEKER_BOUND {SEEKER_BOUND}: {}",
        sizes.members_with_seekers,
        if sizes.members_with_seekers <= SEEKER_BOUND {
            "fits"
        } else {
            "does not fit"
        }
    );
    for (key, place) in busiest_places(&sizes) {
        println!("{} {place:?}", key.0);
    }
    println!("{sizes:#?}");
    assert_eq!(
        sum(sizes.workplaces_by_scope.values().copied()),
        u64::try_from(opening.sites.len()).expect("a count")
    );
    assert_eq!(
        sizes.seeker_rows,
        sum(sizes.by_place.values().map(|p| p.seeker_rows))
    );
    assert_eq!(sizes.places_with_households, 187);
    assert_eq!(
        sizes.workplaces_by_scope,
        BTreeMap::from([("dependency", 50), ("domestic", 7283), ("foreign", 120)])
    );
    assert_eq!(
        sizes.household_accounts_by_scope,
        BTreeMap::from([("dependency", 5), ("domestic", 1584), ("foreign", 12)])
    );
    assert_eq!(sizes.pools, 7453);
    assert_eq!(sizes.members, 21052);
    assert_eq!(sizes.employment_terms, 21052);
    assert_eq!(sizes.member_labor_rows, 21052);
    assert_eq!(sizes.offers_goods, 2117);
    assert_eq!(sizes.offers_services, 4994);
    assert_eq!(sizes.market_rows_at_most, 9228);
    assert_eq!(sizes.members_outside_their_place, 0);
    assert_eq!(sizes.seeker_rows, 67451);
    assert_eq!(sizes.members_with_seekers, 67499);
}

/// The bench opens on the state the game's session opens with. Both states are digested under the
/// session's catalog: the digest covers the catalog's own digest (`wire/state.rs:542-558`), and the
/// bench's catalog differs from the session's by its portfolios setting (the bench leaves the
/// companies' portfolio choice out), so a digest under each one's own catalog would differ.
#[test]
fn the_bench_opens_on_the_session_s_state() {
    let catalog = pooled_catalog();
    let bench = CountryBench::open(catalog.opening(), RuleSet::None).expect("the bench opens");
    let session = opened_session(catalog, "country-bench-opening");
    let of_session =
        engine::material_circuit_state_digest(session.catalog(), session.material().state())
            .expect("the session's state digests");
    let of_bench = engine::material_circuit_state_digest(session.catalog(), bench.state())
        .expect("the bench's state digests under the session's catalog");
    assert_eq!(of_bench, of_session);
}

#[test]
fn one_bench_period_conserves_money_and_persons() {
    let catalog = pooled_catalog();
    let mut bench = CountryBench::open(catalog.opening(), RuleSet::None).expect("the bench opens");
    let money_of = |state: &MaterialCircuitState| {
        economy_health::economy(state)
            .book
            .total_cash_and_reserves()
            .expect("the book totals")
            .micro_units()
    };
    let opening_money = money_of(bench.state());
    let period = bench.step().expect("the first period closes");
    println!("one baseline period took {:?}", period.elapsed);
    assert_eq!(period.receipts.resolve_tick, 1);
    assert_eq!(money_of(bench.state()), opening_money);
    assert_ne!(period.receipts.staffing_members.len(), 0);
}

/// Each check passes when its two sides are equal and refuses a difference of one either way.
#[test]
fn the_three_checks_refuse_a_difference_of_one() {
    assert!(country_bench::check_money(7, 100, 100).is_ok());
    for closing in [101, 99] {
        assert!(matches!(
            country_bench::check_money(7, 100, closing),
            Err(BenchError::MoneyNotConserved { period: 7, opening: 100, closing: c }) if c == closing
        ));
    }
    assert!(country_bench::check_persons(7, 100, 3, 2, 101).is_ok());
    for closing in [100, 102] {
        assert!(matches!(
            country_bench::check_persons(7, 100, 3, 2, closing),
            Err(BenchError::PersonsNotExplained { period: 7, expected: 101, closing: c }) if c == closing
        ));
    }
    assert!(country_bench::check_labor_force(7, 50, (5, 1), 46).is_ok());
    for closing in [47, 45] {
        assert!(matches!(
            country_bench::check_labor_force(7, 50, (5, 1), closing),
            Err(BenchError::LaborForceNotExplained { period: 7, expected: 46, closing: c }) if c == closing
        ));
    }
}

/// What the bench's period holds beside the tick's receipts, as the reader takes it.
fn bench_receipts(stepped: &BenchPeriod) -> BenchReceipts<'_> {
    BenchReceipts {
        market_clearings: &stepped.market_clearings,
        adjustments: &stepped.adjustments,
        public_programs: &stepped.public_programs,
        closing_members: &stepped.closing_members,
        spare_money_raised: stepped.spare_money_raised,
    }
}

/// One bench period's row: the tick's reader with the market, the rules and the jobs after the moves.
fn bench_row(
    census: &Census,
    open: &Opening,
    stepped: &BenchPeriod,
    bench: &CountryBench,
) -> Value {
    let mut row = economy_health::period_record(
        census,
        open,
        &stepped.receipts,
        bench.catalog(),
        bench.state(),
    );
    let beside = bench_receipts(stepped);
    let object = row.as_object_mut().expect("a period row is an object");
    object.insert(
        "markets".to_owned(),
        economy_health::markets_record(census, &beside),
    );
    object.insert("rules".to_owned(), economy_health::rules_record(&beside));
    object.insert(
        "jobs_after_moves".to_owned(),
        economy_health::jobs_after_moves(census, beside.closing_members, bench.staffing()),
    );
    object.insert(
        "public".to_owned(),
        economy_health::public_record(open.providers(), &beside, bench.state(), bench.staffing()),
    );
    // The bench's own fund is read at its own account and keeps two programs; an opening's own fund at
    // the opening's account, with every program the opening carries.
    let own = bench.own_programs();
    let fund = if own.is_empty() {
        country_fund::fund_account()
    } else {
        national_economy::fund_account()
    };
    let fund_cash = (bench.no_earner_per_person().is_some() || !own.is_empty()).then(|| {
        economy_health::economy(bench.state())
            .book
            .cash(AccountId::Public(fund))
            .map(Currency::micro_units)
            .expect(
                "the fund's account is held at the close: a missing account is a failure, not 0",
            )
    });
    let keys: Vec<&str> = if own.is_empty() {
        vec![country_fund::NO_EARNER, country_fund::LAID_OFF]
    } else {
        own.iter().map(String::as_str).collect()
    };
    object.insert(
        "benefits".to_owned(),
        economy_health::benefits_record(&beside, &keys, fund_cash),
    );
    row
}

/// The twelve trades' row gains `earners`: the nation's period by band, with the sums that must hold.
fn add_earners(
    row: &mut Value,
    bands: &Bands,
    stepped: &BenchPeriod,
    bench: &CountryBench,
) -> Result<(), BenchError> {
    let earners = country_bands::earners(
        stepped.period,
        bands,
        bench.state(),
        &stepped.closing_members,
        &stepped.receipts.money_transfers,
        &stepped.public_programs,
        row,
    )?;
    row.as_object_mut()
        .expect("a period row is an object")
        .insert("earners".to_owned(), earners);
    Ok(())
}

/// Plays up to `periods` closes of the bench under one rule set and returns its record (head,
/// columns, panel, periods) and its refusal, if any. A refusal is written into the record, not
/// thrown: the record keeps the periods that closed, the error in the engine's words and the full row
/// of the period before it.
fn bench_report(set: RuleSet, periods: u64) -> (Value, Option<BenchError>) {
    scenario_report(Scenario::Shipped, set, periods, "")
}

/// The head of a record: the shipped scenario's is the committed one; the twelve trades' names its
/// scenario, its compiler, the file of the baseline it is judged against and what pays labor and
/// seekers.
fn scenario_header(scenario: Scenario, set: RuleSet, baseline: &str) -> Value {
    let mut head = country_bench::bench_header(set);
    if scenario == Scenario::TwelveTrades {
        let object = head.as_object_mut().expect("the header is an object");
        object.insert("bench".to_owned(), json!("country-opening-2026-11"));
        object.insert("scenario".to_owned(), json!(scenario.name()));
        object.insert("compiler".to_owned(), json!(scenario.compiler()));
        object.insert(
            "judged_against".to_owned(),
            json!(format!(
                "the bench's own baseline ({baseline}), never a record of the shipped scenario"
            )),
        );
        object.insert(
            "labor_cost".to_owned(),
            json!("The labor of a batch, in the products' costs, is its hours times the wage of the persons employed at the process's sites: the sum of wage times employed persons over the members paid a wage, divided by the sum of those persons, rounded down; a process with none takes the same average over the whole opening. A seeker whose pool pays no wage is offered its place's average wage, found the same way."),
        );
    }
    head
}

/// Plays up to `periods` closes of one scenario under one rule set: `bench_report` for any scenario.
/// `baseline` is the file name the head of a twelve-trade record names as its baseline; the shipped
/// scenario's head names none.
fn scenario_report(
    scenario: Scenario,
    set: RuleSet,
    periods: u64,
    baseline: &str,
) -> (Value, Option<BenchError>) {
    let (catalog, census) = scenario.captured();
    let mut bench =
        CountryBench::open_with(catalog.opening(), set, scenario.wages()).expect("the bench opens");
    let bands = (scenario == Scenario::TwelveTrades)
        .then(|| Bands::read(&catalog).expect("the bands of the opening are read"));
    let mut rows: Vec<Value> = Vec::new();
    let mut refusal = None;
    let mut total_nanos = 0_u128;
    for _ in 0..periods {
        let open = Opening::read(&census, bench.catalog(), bench.state());
        let stepped = match bench.step() {
            Ok(stepped) => stepped,
            Err(error) => {
                refusal = Some(error);
                break;
            }
        };
        let mut row = bench_row(&census, &open, &stepped, &bench);
        assert_eq!(row["period"], json!(stepped.period));
        if let Some(bands) = &bands {
            if let Err(error) = add_earners(&mut row, bands, &stepped, &bench) {
                refusal = Some(error);
                break;
            }
        }
        total_nanos += stepped.elapsed.as_nanos();
        let elapsed_ms = u64::try_from(stepped.elapsed.as_millis()).expect("a short time");
        row.as_object_mut()
            .expect("a period row is an object")
            .insert("elapsed_ms".to_owned(), json!(elapsed_ms));
        rows.push(row);
    }
    let panel: Vec<Value> = census
        .panel
        .iter()
        .map(|county| json!({"name": county.name, "geoid": county.geoid, "rule": county.rule}))
        .collect();
    let mut record = scenario_header(scenario, set, baseline);
    let head = record.as_object_mut().expect("the header is an object");
    let mut columns = economy_health::bench_columns();
    if scenario == Scenario::TwelveTrades {
        columns
            .as_object_mut()
            .expect("the legend is an object")
            .insert("earners".to_owned(), country_bands::earners_legend());
    }
    head.insert("columns".to_owned(), columns);
    head.insert("panel".to_owned(), json!(panel));
    head.insert("periods".to_owned(), json!(rows));
    if let Some(amount) = bench.no_earner_per_person() {
        let opening = catalog.opening();
        head.insert(
            "no_earner_per_person_micros".to_owned(),
            json!(amount.micro_units().to_string()),
        );
        let due = country_fund::no_earner_due_a_period(opening, amount).expect("the due figure");
        let bodies_cash = country_fund::public_bodies_cash(opening).expect("the bodies' cash");
        // The sentence is there only when the benefit's due is more than the bodies' cash.
        if due > bodies_cash {
            head.insert(
                "fund_reserve".to_owned(),
                json!("none: one period of the no-earner benefit is more than the country's public bodies hold between them"),
            );
        }
        head.insert(
            "no_earner_due_a_period_micros".to_owned(),
            json!(due.to_string()),
        );
        head.insert(
            "public_bodies_cash_micros".to_owned(),
            json!(bodies_cash.to_string()),
        );
    }
    head.insert("total_ms".to_owned(), json!(total_nanos / 1_000_000));
    head.insert("slowest_period".to_owned(), slowest_period(&rows));
    let acted_lists = acted(&record);
    let head = record.as_object_mut().expect("the header is an object");
    head.insert("acted".to_owned(), acted_lists);
    if let Some(error) = &refusal {
        let before = rows.last().cloned().unwrap_or(Value::Null);
        head.insert(
            "refused".to_owned(),
            json!({
                "period": rows.len() + 1,
                "error": format!("{error:?}"),
                "row_before": before,
            }),
        );
    }
    (record, refusal)
}

/// The period with the greatest `elapsed_ms` (the first, on a tie) and that time.
fn slowest_period(rows: &[Value]) -> Value {
    let mut slowest: Option<(&Value, u64)> = None;
    for row in rows {
        let elapsed = row["elapsed_ms"].as_u64().expect("a timed row");
        if slowest.is_none_or(|(_, best)| elapsed > best) {
            slowest = Some((&row["period"], elapsed));
        }
    }
    slowest.map_or(
        Value::Null,
        |(period, elapsed_ms)| json!({"period": period, "elapsed_ms": elapsed_ms}),
    )
}

/// For each kind of the `rules` column, the periods in which its first count was not zero.
fn acted(record: &Value) -> Value {
    let mut lists: Map<String, Value> = Map::new();
    for row in record["periods"].as_array().expect("periods are a list") {
        for (kind, count) in row["rules"].as_object().expect("a rules column") {
            let first = count.as_array().map_or(count, |counts| &counts[0]);
            let list = lists.entry(kind.clone()).or_insert_with(|| json!([]));
            if first.as_u64().expect("a count") != 0 {
                list.as_array_mut()
                    .expect("a list")
                    .push(row["period"].clone());
            }
        }
    }
    Value::Object(lists)
}

fn bench_report_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../reports/country-bench-2026-11-24")
        .join(name)
}

/// The rule sets, the baseline first, named by `COUNTRY_BENCH_SET` or all of them.
fn chosen_sets() -> Vec<RuleSet> {
    let all = [
        RuleSet::None,
        RuleSet::Market,
        RuleSet::NoSeekers,
        RuleSet::AllSix,
        RuleSet::AllSixWithBenefits,
    ];
    match std::env::var("COUNTRY_BENCH_SET") {
        Ok(name) => {
            let chosen: Vec<RuleSet> = all.into_iter().filter(|set| set.name() == name).collect();
            assert!(!chosen.is_empty(), "no rule set is named {name}");
            chosen
        }
        Err(_) => all.to_vec(),
    }
}

/// Every money total of a record's rows is equal: the bench's own check, seen again in the record.
fn assert_money_totals_equal(record: &Value) {
    let totals: Vec<&Value> = record["periods"]
        .as_array()
        .expect("periods")
        .iter()
        .map(|row| &row["money"]["total"])
        .collect();
    assert!(
        totals.iter().all(|total| *total == totals[0]),
        "the money total of every row is equal"
    );
}

#[test]
#[ignore = "writes the sets' records under reports/country-bench-2026-11-24/; COUNTRY_BENCH_SET=<name> plays one"]
fn record_country_bench_sets() {
    for set in chosen_sets() {
        let (record, refusal) = bench_report(set, 34);
        write_compact(&record, &bench_report_path(&format!("{}.json", set.name())));
        println!(
            "{}: {} rows",
            set.name(),
            record["periods"].as_array().map_or(0, Vec::len)
        );
        match refusal {
            Some(error) => println!("{}: refused: {error}", set.name()),
            None => assert_eq!(record["periods"].as_array().map(Vec::len), Some(34)),
        }
        assert_money_totals_equal(&record);
    }
}

/// The periods a long run's summary keeps: those of this list that exist, and the last.
const LONG_SUMMARY_PERIODS: [u64; 10] = [1, 2, 3, 4, 5, 13, 34, 100, 200, 400];

/// A record's head and `acted` with only the rows of the summary's periods.
fn long_summary(record: &Value) -> Value {
    rows_of(record, &LONG_SUMMARY_PERIODS)
}

/// A record whole but for its rows: only those of `keep` that exist, and the last.
fn rows_of(record: &Value, keep: &[u64]) -> Value {
    let rows = record["periods"].as_array().expect("periods are a list");
    let last = rows.last().map(|row| row["period"].clone());
    let kept: Vec<Value> = rows
        .iter()
        .filter(|row| {
            row["period"]
                .as_u64()
                .is_some_and(|period| keep.contains(&period))
                || Some(&row["period"]) == last.as_ref()
        })
        .cloned()
        .collect();
    let mut summary = record.clone();
    summary
        .as_object_mut()
        .expect("a record is an object")
        .insert("periods".to_owned(), json!(kept));
    summary
}

/// 400 periods (`COUNTRY_BENCH_LONG_PERIODS` sets the number) for the baseline and the set with
/// benefits. The whole records go under the target's tmp and are not committed; the summaries are.
#[test]
#[ignore = "400 periods; writes summaries under reports/country-bench-2026-11-24/"]
fn record_country_bench_long() {
    let periods: u64 = std::env::var("COUNTRY_BENCH_LONG_PERIODS")
        .map_or(400, |text| text.parse().expect("a number of periods"));
    for set in [RuleSet::None, RuleSet::AllSixWithBenefits] {
        let (record, refusal) = bench_report(set, periods);
        let whole = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("country-bench/long-{}.json", set.name()));
        let size = write_compact_unbounded(&record, &whole);
        let written: Value = serde_json::from_str(
            &std::fs::read_to_string(&whole).expect("the whole record is read back"),
        )
        .expect("the whole record is JSON");
        println!(
            "{}: whole record {} ({size} bytes, {} rows)",
            set.name(),
            whole.display(),
            written["periods"].as_array().map_or(0, Vec::len)
        );
        assert_eq!(written["periods"], record["periods"]);
        write_compact(
            &long_summary(&record),
            &bench_report_path(&format!("long-{}-summary.json", set.name())),
        );
        if let Some(error) = refusal {
            println!("{}: refused: {error}", set.name());
        }
        assert_money_totals_equal(&record);
    }
}

fn open_census(set: RuleSet) -> (CapturedEconomicCatalog, Census, CountryBench) {
    let input = economic_catalog::national_catalog_input();
    let wage = default_wage(&input);
    let catalog = CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign");
    let census = Census::new(catalog.opening(), wage);
    let bench = CountryBench::open(catalog.opening(), set).expect("the bench opens");
    (catalog, census, bench)
}

#[test]
fn a_market_policy_names_every_storable_need() {
    let catalog = pooled_catalog();
    let policy = country_rules::market_policy(catalog.opening(), RuleSet::Market)
        .expect("the labels are in the opening")
        .expect("the market set has a policy");
    assert_eq!(policy.paying_order.len(), 7);
    assert_eq!(policy.paying_order.len(), country_rules::PAYING_ORDER.len());
    assert!(!policy.plans_from_spare_money);
    assert_eq!(policy.adjustments.len(), 0);
    assert!(
        country_rules::market_policy(catalog.opening(), RuleSet::None)
            .expect("the baseline has no policy")
            .is_none()
    );
    let bench = CountryBench::open(catalog.opening(), RuleSet::Market)
        .expect("the catalog admits the policy");
    assert_eq!(
        bench
            .catalog()
            .market_clearing
            .as_ref()
            .map(|p| p.paying_order.len()),
        Some(7)
    );
}

/// The count of adjustment rows of each kind, in the order of the `rules` column's keys.
fn counted(period: &BenchPeriod) -> [u64; 8] {
    let mut counts = [0_u64; 8];
    for row in &period.adjustments {
        let at = match row {
            AdjustmentReceipt::HiringBound(_) => 0,
            AdjustmentReceipt::PlaceMove(_) => 1,
            AdjustmentReceipt::Stop(_) => 2,
            AdjustmentReceipt::RestingPrice(_) => 3,
            AdjustmentReceipt::RestingPriceToCost(_) => 4,
            AdjustmentReceipt::Restart(_) => 5,
            AdjustmentReceipt::OwnerSpare(_) => 6,
            AdjustmentReceipt::GoodsOffer(_) => 7,
            // An advance paid back, a delivery paid and a restocking row sized are no rule's row: the `rules` column has no key for it.
            AdjustmentReceipt::AdvanceReturn(_)
            | AdjustmentReceipt::DeliveryPayment(_)
            | AdjustmentReceipt::RestockSizing(_)
            | AdjustmentReceipt::Bill(_)
            | AdjustmentReceipt::PublicDebt(_)
            | AdjustmentReceipt::MoneyUse(_)
            | AdjustmentReceipt::Jail(_)
            | AdjustmentReceipt::WentWithout(_) => continue,
        };
        counts[at] += 1;
    }
    counts
}

/// Pins the columns' arithmetic only: it passes when every rule does nothing.
#[test]
fn the_rule_columns_add_back() {
    let (_catalog, census, mut bench) = open_census(RuleSet::NoSeekers);
    let open = Opening::read(&census, bench.catalog(), bench.state());
    let stepped = bench.step().expect("the first period closes");
    let row = bench_row(&census, &open, &stepped, &bench);
    let counts = counted(&stepped);
    let rules = &row["rules"];
    let first = |key: &str| rules[key][0].as_u64().or_else(|| rules[key].as_u64());
    assert_eq!(first("hiring_bound"), Some(counts[0]));
    assert_eq!(first("moves"), Some(counts[1]));
    assert_eq!(first("stops"), Some(counts[2]));
    assert_eq!(first("resting_prices"), Some(counts[3]));
    assert_eq!(first("resting_to_cost"), Some(counts[4]));
    let restarts: u64 = (0..3)
        .map(|at| rules["restarts"][at].as_u64().expect("a count"))
        .sum();
    let not_tested = u64::try_from(
        stepped
            .adjustments
            .iter()
            .filter(|row| {
                matches!(row, AdjustmentReceipt::Restart(r) if r.test == RestartTest::NotTested)
            })
            .count(),
    )
    .expect("few rows");
    assert_eq!(
        restarts + not_tested,
        counts[5],
        "restarted + failed + no buyer + not tested = the restart rows"
    );
    assert_eq!(first("owner_spare"), Some(counts[6]));
    assert_eq!(first("goods_offers"), Some(counts[7]));
    assert_eq!(
        rules["spare_money_raised"].as_u64(),
        Some(stepped.spare_money_raised)
    );
    let short: u64 = row["markets"]
        .as_object()
        .expect("markets are an object")
        .values()
        .flat_map(|scopes| scopes.as_object().expect("scopes are an object").values())
        .map(|cell| cell[0].as_u64().expect("a count"))
        .sum();
    assert_eq!(
        short,
        u64::try_from(stepped.market_clearings.len()).expect("few rows")
    );
    let after_moves = row["jobs_after_moves"].as_object().expect("jobs by scope");
    for (scope, cells) in after_moves {
        let close = &row["jobs"][scope]["all"];
        assert_eq!(cells[0], close[2], "at work, {scope}");
        assert_eq!(cells[1], close[3], "looking, {scope}");
    }
    for scope in row["jobs"].as_object().expect("jobs by scope").keys() {
        assert!(
            after_moves.contains_key(scope),
            "jobs_after_moves lacks {scope}"
        );
    }
    println!(
        "NoSeekers period 1: rules {rules}; short markets {short}; spare money raised {}; took {:?}",
        stepped.spare_money_raised, stepped.elapsed
    );
}

/// Rule A6 is off in the Market set, so no policy is raised above its plan there.
#[test]
fn spare_money_raises_nothing_where_rule_a6_is_off() {
    let (_catalog, _census, mut bench) = open_census(RuleSet::Market);
    let stepped = bench.step().expect("the first period closes");
    assert_eq!(
        stepped.spare_money_raised, 0,
        "the Market set has no spare-money rule"
    );
}

#[test]
fn one_period_of_each_set_without_seekers_closes() {
    for set in [RuleSet::Market, RuleSet::NoSeekers] {
        let catalog = pooled_catalog();
        let mut bench = CountryBench::open(catalog.opening(), set).expect("the bench opens");
        let opening_money = economy_health::economy(bench.state())
            .book
            .total_cash_and_reserves()
            .expect("the book totals");
        let period = bench
            .step()
            .unwrap_or_else(|error| panic!("{}: {error}", set.name()));
        assert_eq!(period.receipts.resolve_tick, 1);
        let closing_money = economy_health::economy(bench.state())
            .book
            .total_cash_and_reserves()
            .expect("the book totals");
        assert_eq!(closing_money, opening_money, "{}", set.name());
        println!("{} period 1 took {:?}", set.name(), period.elapsed);
    }
}

/// Persons of every household cohort of a state.
fn state_persons(state: &MaterialCircuitState) -> u64 {
    economy_health::economy(state)
        .recurring
        .as_deref()
        .expect("the national opening has a recurring economy")
        .households
        .iter()
        .map(|cohort| cohort.persons)
        .sum()
}

/// Every pool of a place holds a member of every household of the place, and the opening's members
/// grow to the count Task 1 found.
#[test]
fn every_pool_has_a_member_for_each_household_of_its_place() {
    let catalog = pooled_catalog();
    let bench = CountryBench::open(catalog.opening(), RuleSet::AllSix).expect("the bench opens");
    let held: BTreeMap<_, _> = bench
        .members()
        .iter()
        .map(|pool| (pool.pool_id, pool))
        .collect();
    let mut total = 0_usize;
    for place in bench.places() {
        let households: BTreeSet<_> = place
            .pools
            .iter()
            .flat_map(|pool| held[pool].members.iter())
            .map(|member| member.binding().household_id())
            .collect();
        for pool in &place.pools {
            let in_pool: BTreeSet<_> = held[pool]
                .members
                .iter()
                .map(|member| member.binding().household_id())
                .collect();
            assert_eq!(in_pool, households, "a pool lacks a household of its place");
        }
    }
    for pool in bench.members() {
        total += pool.members.len();
    }
    assert_eq!(total, 67_499);
    let rows = country_seekers::seeker_rows(catalog.opening(), bench.places(), Wages::Default)
        .expect("the seekers' rows build");
    assert_eq!(rows.members.len(), 67_499 - 21_052);
    assert_eq!(rows.terms.len(), rows.members.len());
    assert_eq!(rows.hours.len(), rows.members.len());
}

/// The rows add no person, no labor force and no money, and the state with them encodes.
#[test]
fn the_seekers_rows_keep_every_person() {
    let catalog = pooled_catalog();
    let plain = CountryBench::open(catalog.opening(), RuleSet::None).expect("the bench opens");
    let seekers = CountryBench::open(catalog.opening(), RuleSet::AllSix).expect("the bench opens");
    assert_eq!(state_persons(seekers.state()), state_persons(plain.state()));
    let money = |state: &MaterialCircuitState| {
        economy_health::economy(state)
            .book
            .total_cash_and_reserves()
            .expect("the book totals")
    };
    assert_eq!(money(seekers.state()), money(plain.state()));
    let force = |bench: &CountryBench| -> u64 {
        bench
            .staffing()
            .pools()
            .iter()
            .map(|pool| pool.employed() + pool.reserve())
            .sum()
    };
    assert_eq!(force(&seekers), force(&plain));
    let held: u64 = seekers
        .members()
        .iter()
        .flat_map(|pool| pool.members.iter())
        .map(|member| member.employed() + member.reserve())
        .sum();
    assert_eq!(held, force(&seekers), "the members hold every person once");
    engine::encode_material_circuit_state(seekers.catalog(), seekers.state())
        .expect("the state with the seekers' rows encodes");
}

/// All six rules close the country's first period; the counts of each kind of row are printed.
#[test]
fn one_period_with_all_six_rules_closes() {
    let (_catalog, _census, mut bench) = open_census(RuleSet::AllSix);
    let stepped = bench.step().expect("the first period closes");
    let counts = counted(&stepped);
    let mut persons_moved = 0_u64;
    let mut held = 0_u64;
    let mut restarts = [0_u64; 4];
    for row in &stepped.adjustments {
        match row {
            AdjustmentReceipt::PlaceMove(m) => {
                persons_moved = persons_moved
                    .checked_add(m.persons)
                    .expect("the persons moved fit");
            }
            AdjustmentReceipt::Stop(s) if s.hold == StopHold::Held => held += 1,
            AdjustmentReceipt::Restart(r) => match r.test {
                RestartTest::NotTested => restarts[0] += 1,
                RestartTest::Failed => restarts[1] += 1,
                RestartTest::NoBuyer => restarts[2] += 1,
                RestartTest::Restarted => restarts[3] += 1,
                RestartTest::WithoutCash => {}
            },
            _ => {}
        }
    }
    println!(
        "AllSix period 1: place moves {} ({persons_moved} persons moved); stops {} ({held} held); \
         hiring bounds {}; resting prices {}; resting-price-to-cost {}; restarts {} (not tested {}, \
         failed {}, no buyer {}, restarted {}); owner spare {}; goods offers {}; took {:?}",
        counts[1],
        counts[2],
        counts[0],
        counts[3],
        counts[4],
        counts[5],
        restarts[0],
        restarts[1],
        restarts[2],
        restarts[3],
        counts[6],
        counts[7],
        stepped.elapsed
    );
    assert_eq!(stepped.receipts.resolve_tick, 1);
}

/// A figure for the money tests: the amount does not matter to them, only that it is positive.
const TEST_PER_PERSON_MICROS: i128 = 1_000_000;

fn with_test_fund(opening: &EconomicOpening) -> EconomicOpening {
    country_fund::with_fund(opening, Currency::from_micro_units(TEST_PER_PERSON_MICROS))
        .expect("the fund is added")
}

fn opening_money(opening: &EconomicOpening) -> i128 {
    let cash = |amount: Currency| amount.micro_units();
    let institutions: i128 = opening
        .institutional_cash
        .iter()
        .map(|row| cash(row.cash))
        .sum();
    let sites: i128 = opening
        .sites
        .iter()
        .map(|site| cash(site.opening_cash))
        .sum();
    let households: i128 = opening
        .households
        .iter()
        .map(|household| cash(household.opening_cash))
        .sum();
    institutions + sites + households
}

/// The fund adds no money and takes none: the opening's total is the same, every domestic public body
/// keeps the cash it held, and the fund opens with none.
#[test]
fn the_fund_keeps_the_opening_s_money() {
    let catalog = pooled_catalog();
    let before = catalog.opening();
    let after = with_test_fund(before);
    assert_eq!(opening_money(&after), opening_money(before));
    let fund_id = AccountId::Public(country_fund::fund_account());
    let cash_of = |opening: &EconomicOpening| -> BTreeMap<AccountId, i128> {
        opening
            .institutional_cash
            .iter()
            .map(|row| (row.id, row.cash.micro_units()))
            .collect()
    };
    let held_before = cash_of(before);
    let mut held_after = cash_of(&after);
    let fund_cash = held_after.remove(&fund_id).expect("the fund has a row");
    assert_eq!(fund_cash, 0, "the fund opens with no cash");
    assert_eq!(
        held_after, held_before,
        "every body keeps exactly the cash it held"
    );
    println!(
        "{} bodies keep their cash; the fund opens with 0",
        held_after.len()
    );
}

/// Each payer's rows after the split sum to its rate before, basis by basis.
#[test]
fn the_split_taxes_keep_each_rate() {
    let catalog = pooled_catalog();
    let before = catalog.opening();
    let after = with_test_fund(before);
    let sums = |rows: &[TaxPolicy]| {
        let mut sums = BTreeMap::<(AccountId, TaxBasis), u64>::new();
        for row in rows {
            *sums.entry((row.payer, row.basis)).or_default() += u64::from(row.rate_bps);
        }
        sums
    };
    assert_eq!(
        sums(&after.institutions.taxes),
        sums(&before.institutions.taxes)
    );
    println!(
        "tax rows: {} before, {} after",
        before.institutions.taxes.len(),
        after.institutions.taxes.len()
    );
}

/// Each domestic household account is a recipient of exactly one of the two programs.
#[test]
fn every_domestic_account_is_in_one_program() {
    let catalog = pooled_catalog();
    let after = with_test_fund(catalog.opening());
    let programs = country_fund::program_recipients(&after);
    assert_eq!(programs.len(), 2);
    let no_earner: BTreeSet<_> = programs[country_fund::NO_EARNER].iter().copied().collect();
    let laid_off: BTreeSet<_> = programs[country_fund::LAID_OFF].iter().copied().collect();
    assert!(no_earner.is_disjoint(&laid_off));
    for household in &after.households {
        let domestic = household.location.to_string().starts_with("county:");
        let listed = u8::from(no_earner.contains(&household.principal_id))
            + u8::from(laid_off.contains(&household.principal_id));
        assert_eq!(listed, u8::from(domestic), "{}", household.location);
    }
    println!(
        "no_earner recipients {}; laid_off recipients {}",
        no_earner.len(),
        laid_off.len()
    );
}

/// The `no_earner` benefit reaches every domestic account with no earner (no member with anyone
/// employed, or no member at all); `laid_off` takes every other domestic account.
#[test]
fn the_no_earner_benefit_reaches_every_account_with_no_earner() {
    let catalog = pooled_catalog();
    let opening = catalog.opening();
    let after = with_test_fund(opening);
    let mut employed: BTreeMap<FinalDemandPrincipalId, u64> = BTreeMap::new();
    for member in opening.staffing.iter().flat_map(|pool| &pool.members) {
        *employed.entry(member.member.household_id()).or_default() += member.employed;
    }
    let programs = country_fund::program_recipients(&after);
    let no_earner = &programs[country_fund::NO_EARNER];
    let laid_off = &programs[country_fund::LAID_OFF];
    for account in no_earner {
        assert_eq!(
            employed.get(account).copied().unwrap_or(0),
            0,
            "a no_earner recipient has an earner"
        );
    }
    for account in laid_off {
        assert!(
            employed.get(account).copied().unwrap_or(0) > 0,
            "a laid_off recipient has no earner"
        );
    }
    let mut listed: Vec<_> = no_earner.iter().chain(laid_off).copied().collect();
    listed.sort_unstable();
    let mut domestic: Vec<_> = opening
        .households
        .iter()
        .filter(|household| household.location.to_string().starts_with("county:"))
        .map(|household| household.principal_id)
        .collect();
    domestic.sort_unstable();
    assert_eq!(listed, domestic);
}

/// The set with benefits closes the country's first period, and no program row is paid more than due.
#[test]
fn one_period_with_benefits_closes() {
    let (_catalog, _census, mut bench) = open_census(RuleSet::AllSixWithBenefits);
    let stepped = bench.step().expect("the first period closes");
    assert_eq!(stepped.receipts.resolve_tick, 1);
    for row in &stepped.public_programs {
        assert!(row.paid <= row.due, "a program row is paid more than due");
    }
    println!(
        "all-six-with-benefits period 1: {} program rows, no_earner {:?} micros a person, took {:?}",
        stepped.public_programs.len(),
        bench.no_earner_per_person().map(Currency::micro_units),
        stepped.elapsed
    );
}

/// The set with benefits closes the country's first three periods. Each period prints, for each of the two
/// programs, the rows, the sum due, the sum paid and the sum unfunded, and the fund's cash at that close.
#[test]
#[ignore = "three national periods with all six rules and benefits: about two minutes"]
fn three_periods_with_benefits_close() {
    let (_catalog, _census, mut bench) = open_census(RuleSet::AllSixWithBenefits);
    for period in 1..=3_u64 {
        let stepped = bench
            .step()
            .unwrap_or_else(|error| panic!("period {period} is refused: {error}"));
        assert_eq!(stepped.receipts.resolve_tick, period);
        let mut programs: BTreeMap<String, (usize, i128, i128, i128)> = BTreeMap::new();
        for row in &stepped.public_programs {
            let total = programs.entry(row.program.as_str().to_owned()).or_default();
            total.0 = total.0.checked_add(1).expect("the count of rows fits");
            total.1 = total
                .1
                .checked_add(row.due.micro_units())
                .expect("the sum due fits");
            total.2 = total
                .2
                .checked_add(row.paid.micro_units())
                .expect("the sum paid fits");
            total.3 = total
                .3
                .checked_add(row.unfunded.micro_units())
                .expect("the sum unfunded fits");
        }
        let fund_cash = economy_health::economy(bench.state())
            .book
            .cash(AccountId::Public(country_fund::fund_account()))
            .map(Currency::micro_units)
            .expect(
                "the fund's account is held at the close: a missing account is a failure, not 0",
            );
        for (program, (rows, due, paid, unfunded)) in &programs {
            println!(
                "period {period} {program}: rows {rows}, due {due}, paid {paid}, unfunded {unfunded} micros"
            );
        }
        println!("period {period} fund cash at the close: {fund_cash} micros");
    }
}

/// An opening that carries its own fund and programs keeps them on the bench: one fund account and the
/// scenario's three programs, the bench adding none.
#[test]
fn the_bench_keeps_an_opening_s_own_fund() {
    let (catalog, _census) = Scenario::TwelveTrades.captured();
    let opening = catalog.opening();
    let bench = CountryBench::open_with(
        opening,
        RuleSet::AllSixWithBenefits,
        Scenario::TwelveTrades.wages(),
    )
    .expect("the bench opens");
    assert_eq!(bench.own_programs(), ["laid_off", "no_earner", "residence"]);
    assert_eq!(bench.no_earner_per_person(), None);
    assert_eq!(opening.institutions.programs.len(), 3);
    let funds: Vec<_> = opening
        .institutions
        .public_budgets
        .iter()
        .filter(|row| row.rule == PublicSpendingRule::CashInProportion)
        .collect();
    assert_eq!(funds.len(), 1, "one fund account");
    assert_eq!(funds[0].public_account, national_economy::fund_account());
    economy_health::economy(bench.state())
        .book
        .cash(AccountId::Public(national_economy::fund_account()))
        .expect("the opening's fund is held on the bench");
}

/// One period of each set built so far, timed, beside the baseline's.
#[test]
#[ignore = "writes reports/country-bench-2026-11-24/timings.json"]
fn record_country_bench_timings() {
    let mut rows = Vec::new();
    let mut baseline = 0_u128;
    for set in [
        RuleSet::None,
        RuleSet::Market,
        RuleSet::NoSeekers,
        RuleSet::AllSix,
        RuleSet::AllSixWithBenefits,
    ] {
        let catalog = pooled_catalog();
        let mut bench = CountryBench::open(catalog.opening(), set).expect("the bench opens");
        let period = bench
            .step()
            .unwrap_or_else(|error| panic!("{}: {error}", set.name()));
        let nanos = period.elapsed.as_nanos();
        if matches!(set, RuleSet::None) {
            baseline = nanos;
        }
        assert!(
            baseline > 0,
            "the baseline period took no time to divide by"
        );
        let ratio = nanos * 10_000 / baseline;
        let elapsed_ms = u64::try_from(period.elapsed.as_millis()).expect("a short time");
        println!(
            "{:<12} {elapsed_ms:>8} ms {ratio:>8} bps of the baseline",
            set.name()
        );
        rows.push(json!({
            "set": set.name(),
            "elapsed_ms": elapsed_ms,
            "ratio_to_baseline_bps": u64::try_from(ratio).expect("a small ratio"),
        }));
    }
    let record = json!({
        "bench": "country-bench-2026-11-24",
        "periods_timed": 1,
        "sets": rows,
    });
    let path = bench_report_path("timings.json");
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("the directory is made");
    let text = serde_json::to_string_pretty(&record).expect("the record serializes");
    std::fs::write(path, text + "\n").expect("the record is written");
}

/// The sites of public provisioning at the opening, by scope: all, and those funded by a grant.
/// They are 976 (975 with a grant): 959 domestic (958), 5 in dependencies, 12 foreign.
#[test]
fn the_country_s_public_providers() {
    let (_catalog, census, bench) = open_census(RuleSet::None);
    let providers = economy_health::public_providers(&census, bench.state());
    let count = |scope: &str, granted: bool| {
        providers
            .values()
            .filter(|p| (scope.is_empty() || p.scope == scope) && (!granted || p.grant))
            .count()
    };
    let figures = [
        count("", false),
        count("", true),
        count("domestic", false),
        count("domestic", true),
        count("dependency", false),
        count("foreign", false),
    ];
    println!("public providers [all, granted, domestic, domestic granted, dependency, foreign]: {figures:?}");
    assert_eq!(figures, [976, 975, 959, 958, 5, 12]);
}

/// In the first period with all six rules, the `public` column holds every public-provider receipt of
/// each kind, split in two, and the persons at work at their pools.
#[test]
fn the_public_column_adds_back() {
    let (_catalog, census, mut bench) = open_census(RuleSet::AllSix);
    let open = Opening::read(&census, bench.catalog(), bench.state());
    let stepped = bench.step().expect("the first period closes");
    let row = bench_row(&census, &open, &stepped, &bench);
    let public = &row["public"];
    let providers = open.providers();
    let sum = |key: &str| -> u64 {
        public[key]
            .as_array()
            .expect("a pair")
            .iter()
            .map(|cell| cell.as_u64().expect("a count"))
            .sum()
    };
    let mut want = [0_u64; 7];
    for receipt in &stepped.adjustments {
        match receipt {
            AdjustmentReceipt::Stop(r) if providers.contains_key(&r.site_id) => {
                want[0] += 1;
                want[1] += u64::from(r.hold == StopHold::Held);
            }
            AdjustmentReceipt::HiringBound(r)
                if providers.contains_key(&r.site_id) && r.bound_hours < r.asked_hours =>
            {
                want[2] += 1;
            }
            AdjustmentReceipt::RestingPrice(r) if providers.contains_key(&r.site_id) => {
                want[3] += 1;
            }
            AdjustmentReceipt::RestingPriceToCost(r) if providers.contains_key(&r.site_id) => {
                want[4] += 1;
            }
            AdjustmentReceipt::Restart(r)
                if providers.contains_key(&r.site_id) && r.test != RestartTest::NotTested =>
            {
                want[5] += 1;
            }
            _ => {}
        }
    }
    assert_eq!(sum("stops"), want[0], "stop rows");
    assert_eq!(sum("stops_held"), want[1], "held stop rows");
    assert_eq!(
        sum("hiring_bound_below"),
        want[2],
        "hiring bound rows below asked"
    );
    assert_eq!(sum("resting"), want[3], "resting price rows");
    assert_eq!(sum("raised"), want[4], "resting price to cost rows");
    let restarts: u64 = public["restarts"]
        .as_array()
        .expect("a pair")
        .iter()
        .flat_map(|side| side.as_array().expect("three counts"))
        .map(|cell| cell.as_u64().expect("a count"))
        .sum();
    assert_eq!(restarts, want[5], "tested restart rows");
    let sites: BTreeMap<_, _> = bench
        .staffing()
        .pools()
        .iter()
        .map(|pool| (pool.binding().pool_id(), pool.binding().site_id()))
        .collect();
    let employed: u64 = stepped
        .closing_members
        .iter()
        .filter(|held| providers.contains_key(&sites[&held.pool_id]))
        .flat_map(|held| &held.members)
        .map(StaffingMemberState::employed)
        .sum();
    assert_eq!(sum("at_work"), employed, "persons at work");
    println!("AllSix period 1: public {public}");
}

/// In the first period with benefits, the `benefits` column holds every program receipt.
#[test]
fn the_benefits_column_adds_back() {
    let (_catalog, census, mut bench) = open_census(RuleSet::AllSixWithBenefits);
    let open = Opening::read(&census, bench.catalog(), bench.state());
    let stepped = bench.step().expect("the first period closes");
    let row = bench_row(&census, &open, &stepped, &bench);
    let benefits = &row["benefits"];
    let keys = [country_fund::NO_EARNER, country_fund::LAID_OFF];
    let total = |at: usize| -> i128 {
        keys.iter()
            .map(|key| {
                let cell = &benefits[*key][at];
                cell.as_str().map_or_else(
                    || i128::from(cell.as_u64().expect("a count")),
                    |text| text.parse::<i128>().expect("a money figure"),
                )
            })
            .sum()
    };
    assert_eq!(
        total(0),
        i128::try_from(stepped.public_programs.len()).expect("few rows")
    );
    let rules = &row["rules"]["programs"];
    let figure = |cell: &Value| {
        cell.as_str()
            .expect("money")
            .parse::<i128>()
            .expect("micros")
    };
    assert_eq!(total(2), figure(&rules[1]), "paid");
    assert_eq!(total(3), figure(&rules[2]), "unfunded");
    for key in keys {
        let cell = &benefits[key];
        let part = |at: usize| figure(&cell[at]);
        assert_eq!(part(1), part(2) + part(3), "{key}: due = paid + unfunded");
    }
    assert!(benefits["fund_cash_micros"].is_string());
    println!("AllSixWithBenefits period 1: public {}", row["public"]);
    println!("AllSixWithBenefits period 1: benefits {benefits}");
}

/// One period of a set as the pin keeps it: set, period, state digest in hex, adjustment receipts, market clearings.
type PinnedPeriod = (&'static str, u64, String, usize, usize);

/// The state's digest in lowercase hex.
fn digest_hex(bench: &CountryBench) -> String {
    let digest = engine::material_circuit_state_digest(bench.catalog(), bench.state())
        .expect("the state digests");
    digest.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

/// What the bench's periods were before the squares of the engine were mended, filled in once from the first run.
const PINNED: &[(&str, u64, &str, usize, usize)] = &[
    (
        "baseline",
        1,
        "5c5c7a178e2a10c66a16f6ccc79357e7c694697d468a235e3696af6577f54c71",
        0,
        0,
    ),
    (
        "baseline",
        2,
        "1b0c9c574a31100469f6e1b511362511089ca0c2c39181aba4ce7b80a774747a",
        0,
        0,
    ),
    (
        "market",
        1,
        "175e2c2f1e4256f398b788cc3c2c789cdacc0c2ebd0641fa73bd1e493ca2d861",
        0,
        728,
    ),
    (
        "market",
        2,
        "adb6ee9c296a21c32c1ae426523d73861443f3f64adb57f86239a6e20e37daf8",
        0,
        949,
    ),
    (
        "no-seekers",
        1,
        "2342b7aa1edbeb495e92ae34a9e785358bec8be9c9591778ceda356adfeb4057",
        8872,
        728,
    ),
    (
        "no-seekers",
        2,
        "0d8ec34339b9650c0c712e1feefa9a93b7bd49d469d0b35452637a0b04325233",
        8872,
        958,
    ),
    (
        "all-six",
        1,
        "99656dd6b198126b2bc59b424f2b0462772de7468e94d8add06066fead59bb4d",
        17425,
        728,
    ),
    (
        "all-six",
        2,
        "2f961fbc5029e09a77c963aa28bd03a0225bb885da40a25106464c5bf0544158",
        17425,
        958,
    ),
    (
        "all-six",
        3,
        "cc1a806656d8c833c419a2c0032585a422e70fc0a63a60b6f0311adca6ab0a89",
        23371,
        980,
    ),
    (
        "all-six",
        4,
        "d00f589720ffa435587087619f49778beab1cd3a0a939e424d254ad448cc06b8",
        25484,
        1068,
    ),
    (
        "all-six",
        5,
        "d3cada749fd90465ee6c856b3eaf0bf81eedd1f60bf088dd4c8f4d1967e220ef",
        25601,
        1082,
    ),
    (
        "all-six-with-benefits",
        1,
        "d8d605fad363f9640d50c1fa226d3e788acd4205c26aceb91841f6569a73ed1d",
        17425,
        728,
    ),
    (
        "all-six-with-benefits",
        2,
        "85aae5bf1f9f188207a9e0b0b85b7af0d929001159bfc5c4e134a468db9b3180",
        17425,
        967,
    ),
    (
        "all-six-with-benefits",
        3,
        "de89e9d43bf2cfb621b141dd22e5603dff8605fbdfd082a1fb2f8fa135a41d06",
        23370,
        1017,
    ),
    (
        "all-six-with-benefits",
        4,
        "de9a349252fbd7566b02f730852c68e83737a71730f5edc5d56a5fbb4f36713e",
        25460,
        1110,
    ),
    (
        "all-six-with-benefits",
        5,
        "9eb9b615f825259956053f631640b7634e4fe6771a27ef6786781d66ab366a90",
        25568,
        1125,
    ),
];

/// The bench's own periods before the squares of the engine are mended: the state's digest, the adjustment
/// receipts and the market clearings of each period, for every set. The restart tests nothing before period
/// 3, so the sets with the stop rule step five periods.
#[test]
#[ignore = "national periods of every set; run by Task 7's gate"]
fn the_bench_digests_before_the_squares() {
    let mut actual: Vec<PinnedPeriod> = Vec::new();
    for (set, periods) in [
        (RuleSet::None, 2_u64),
        (RuleSet::Market, 2),
        (RuleSet::NoSeekers, 2),
        (RuleSet::AllSix, 5),
        (RuleSet::AllSixWithBenefits, 5),
    ] {
        let catalog = pooled_catalog();
        let mut bench = CountryBench::open(catalog.opening(), set).expect("the bench opens");
        for _ in 0..periods {
            let period = bench
                .step()
                .unwrap_or_else(|error| panic!("{}: {error}", set.name()));
            actual.push((
                set.name(),
                period.period,
                digest_hex(&bench),
                period.adjustments.len(),
                period.market_clearings.len(),
            ));
        }
    }
    let expected: Vec<PinnedPeriod> = PINNED
        .iter()
        .map(|&(set, period, digest, adjustments, clearings)| {
            (set, period, digest.to_string(), adjustments, clearings)
        })
        .collect();
    assert_eq!(actual, expected, "the bench's periods");
}

/// The country bench's records of the twelve-trade scenario.
fn twelve_trades_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../reports/country-opening-2026-11")
        .join(name)
}

/// The sets the twelve trades are recorded under (`TWELVE_TRADES_SET=<name>` plays one): the
/// scenario's own policy is the baseline and the `market` set would be the same run.
fn twelve_trades_sets() -> Vec<RuleSet> {
    let all = [RuleSet::None, RuleSet::AllSix, RuleSet::AllSixWithBenefits];
    match std::env::var("TWELVE_TRADES_SET") {
        Ok(name) => {
            let chosen: Vec<RuleSet> = all.into_iter().filter(|set| set.name() == name).collect();
            assert!(!chosen.is_empty(), "no rule set is named {name}");
            chosen
        }
        Err(_) => all.to_vec(),
    }
}

/// What the twelve trades' opening holds, counted as `the_country_s_sizes` counts the shipped one.
#[test]
fn the_twelve_trades_sizes() {
    let (catalog, _census) = Scenario::TwelveTrades.captured();
    let opening = catalog.opening();
    let compiled = opening
        .compile()
        .expect("the twelve-trade opening compiles");
    let sizes = country_sizes::country_sizes(opening, &compiled);
    println!(
        "members_with_seekers {} against SEEKER_BOUND {SEEKER_BOUND}: {}",
        sizes.members_with_seekers,
        if sizes.members_with_seekers <= SEEKER_BOUND {
            "fits"
        } else {
            "does not fit"
        }
    );
    for (key, place) in busiest_places(&sizes) {
        println!("{} {place:?}", key.0);
    }
    println!("{sizes:#?}");
    assert!(
        sizes.members_with_seekers <= SEEKER_BOUND,
        "the seekers' rows do not fit: stop and report"
    );
    assert_eq!(
        sum(sizes.workplaces_by_scope.values().copied()),
        u64::try_from(opening.sites.len()).expect("a count")
    );
    assert_eq!(
        sizes.seeker_rows,
        sum(sizes.by_place.values().map(|p| p.seeker_rows))
    );
    assert_eq!(sizes.places_with_households, 187);
    assert_eq!(
        sizes.workplaces_by_scope,
        BTreeMap::from([("dependency", 95), ("domestic", 5619), ("foreign", 228)])
    );
    assert_eq!(
        sizes.household_accounts_by_scope,
        BTreeMap::from([("dependency", 5), ("domestic", 1126), ("foreign", 12)])
    );
    assert_eq!(sizes.pools, 5942);
    assert_eq!(sizes.members, 48698);
    assert_eq!(sizes.employment_terms, 48698);
    assert_eq!(sizes.member_labor_rows, 48698);
    assert_eq!(sizes.offers_goods, 4192);
    assert_eq!(sizes.offers_services, 3556);
    assert_eq!(sizes.market_rows_at_most, 11940);
    assert_eq!(sizes.members_outside_their_place, 32168);
    assert_eq!(sizes.seeker_rows, 34039);
    assert_eq!(sizes.members_with_seekers, 66207);
}

/// The twelve trades open on the bench: the baseline closes one period under the scenario's own policy,
/// and the bench's own checks (money, persons, the labor force) pass.
#[test]
fn the_twelve_trades_open_on_the_bench() {
    let (catalog, _census) = Scenario::TwelveTrades.captured();
    assert!(
        catalog.opening().market_clearing.is_some(),
        "schema 8 names its own order of paying"
    );
    let mut bench = CountryBench::open_with(
        catalog.opening(),
        RuleSet::None,
        Scenario::TwelveTrades.wages(),
    )
    .expect("the bench opens");
    let money_of = |state: &MaterialCircuitState| {
        economy_health::economy(state)
            .book
            .total_cash_and_reserves()
            .expect("the book totals")
            .micro_units()
    };
    let opening_money = money_of(bench.state());
    let period = bench.step().expect("the first period closes");
    println!("one baseline period took {:?}", period.elapsed);
    assert_eq!(period.receipts.resolve_tick, 1);
    assert_eq!(money_of(bench.state()), opening_money);
    assert_ne!(period.receipts.staffing_members.len(), 0);
}

/// The geoid of Wayne's pooled place.
const WAYNE: &str = "26163";

/// The six keys a band may carry and no other; "earning-nonowner" is the schema 7 band.
fn band_labels() -> BTreeSet<&'static str> {
    country_bands::KEYS.iter().map(|key| key.label()).collect()
}

#[test]
fn the_opening_names_every_band() {
    let (catalog, _census) = Scenario::TwelveTrades.captured();
    let bands = Bands::read(&catalog).expect("the bands are read");
    let read = country_bands::opening_bands(catalog.opening(), &bands).expect("the opening reads");
    let labels: BTreeSet<&str> = read.nation.keys().copied().collect();
    assert_eq!(labels, band_labels());
    assert!(!labels.contains("earning-nonowner"));
    let domestic = economy_health::opening_counts(catalog.opening())["domestic"];
    let total = |pick: fn(&Held) -> u64| -> u64 { read.nation.values().map(pick).sum() };
    assert_eq!(total(|held| held.accounts), 1126);
    assert_eq!(total(|held| held.households), domestic[0]);
    assert_eq!(total(|held| held.persons), domestic[1]);
    let sites: BTreeSet<_> = catalog
        .opening()
        .sites
        .iter()
        .filter(|site| economy_health::scope(&site.location.to_string()) == "domestic")
        .map(|site| site.site_id)
        .collect();
    let (mut employed, mut looking) = (0_u64, 0_u64);
    for seed in &catalog.opening().staffing {
        if sites.contains(&seed.pool.site_id()) {
            employed += seed.members.iter().map(|m| m.employed).sum::<u64>();
            looking += seed.members.iter().map(|m| m.reserve).sum::<u64>();
        }
    }
    assert_eq!(total(|held| held.employed_persons), employed);
    assert_eq!(total(|held| held.looking_persons), looking);
    for (geoid, keys) in &read.places {
        let earning = [
            "earning-lower-paid-half",
            "earning-better-paid-forty",
            "earning-owner",
        ];
        if earning.iter().any(|key| keys.contains_key(key)) {
            for key in &earning {
                assert!(keys.contains_key(key), "{geoid} lacks {key}");
            }
        }
    }
    let wayne = &read.places[WAYNE];
    let pay = |key: &str| {
        wayne[key]
            .hourly_pay_micros(read.hours_per_person)
            .expect("the band has paid persons")
    };
    let (owners, forty, half) = (
        pay("earning-owner"),
        pay("earning-better-paid-forty"),
        pay("earning-lower-paid-half"),
    );
    // Wayne's average hourly pay by band, in millionths of a dollar: the wage bill over the band's waged
    // persons and hours a person, rounded down.
    assert_eq!((owners, forty, half), (51_962_116, 43_981_542, 28_104_521));
    assert!(
        owners >= forty,
        "owners {owners} under the better-paid forty {forty}"
    );
    assert!(
        owners >= half,
        "owners {owners} under the lower-paid half {half}"
    );
    assert!(forty >= half);
    for held in read
        .nation
        .values()
        .chain(read.places.values().flat_map(BTreeMap::values))
    {
        assert!(held.waged_persons <= held.employed_persons);
    }
    let rated: BTreeSet<_> = catalog
        .opening()
        .employment
        .iter()
        .filter(|term| matches!(term.compensation, LaborCompensation::Wage(_)))
        .map(|term| term.member_id)
        .collect();
    let mut waged = 0_u64;
    for seed in &catalog.opening().staffing {
        if sites.contains(&seed.pool.site_id()) {
            waged += seed
                .members
                .iter()
                .filter(|m| rated.contains(&m.member.member_id()))
                .map(|m| m.employed)
                .sum::<u64>();
        }
    }
    assert_eq!(total(|held| held.waged_persons), waged);
}

#[test]
fn a_period_names_every_band() {
    let (catalog, census) = Scenario::TwelveTrades.captured();
    let mut bench = CountryBench::open_with(
        catalog.opening(),
        RuleSet::None,
        Scenario::TwelveTrades.wages(),
    )
    .expect("the bench opens");
    let bands = Bands::read(&catalog).expect("the bands are read");
    let open = Opening::read(&census, bench.catalog(), bench.state());
    let stepped = bench.step().expect("the first period closes");
    let mut row = bench_row(&census, &open, &stepped, &bench);
    add_earners(&mut row, &bands, &stepped, &bench).expect("the bands' sums hold");
    let earners = row["earners"].as_object().expect("the row has earners");
    let labels: BTreeSet<&str> = earners.keys().map(String::as_str).collect();
    assert_eq!(labels, band_labels());
    let sum = |at: usize| -> u64 {
        earners
            .values()
            .map(|v| v[at].as_u64().expect("persons"))
            .sum()
    };
    assert_eq!(
        sum(0),
        row["jobs_after_moves"]["domestic"][0]
            .as_u64()
            .expect("at work")
    );
    assert_eq!(
        sum(1),
        row["jobs_after_moves"]["domestic"][1]
            .as_u64()
            .expect("looking")
    );
    let money: i128 = earners
        .values()
        .map(|v| {
            v[4].as_str()
                .expect("money")
                .parse::<i128>()
                .expect("a number")
        })
        .sum();
    assert_eq!(
        row["money"]["households_domestic"],
        json!(money.to_string())
    );
}

#[test]
fn the_shipped_record_has_no_earners() {
    let (record, refusal) = scenario_report(Scenario::Shipped, RuleSet::None, 1, "");
    assert!(refusal.is_none());
    assert!(record["periods"][0].get("earners").is_none());
    assert!(record["columns"].get("earners").is_none());
}

/// One period of each set, timed, for the twelve trades.
#[test]
#[ignore = "writes reports/country-opening-2026-11/bands-timings.json"]
fn record_twelve_trades_timings() {
    let mut rows = Vec::new();
    let mut baseline = 0_u128;
    for set in [
        RuleSet::None,
        RuleSet::NoSeekers,
        RuleSet::AllSix,
        RuleSet::AllSixWithBenefits,
    ] {
        let (catalog, _census) = Scenario::TwelveTrades.captured();
        let mut bench =
            CountryBench::open_with(catalog.opening(), set, Scenario::TwelveTrades.wages())
                .expect("the bench opens");
        match bench.step() {
            Ok(period) => {
                let nanos = period.elapsed.as_nanos();
                if matches!(set, RuleSet::None) {
                    baseline = nanos;
                }
                assert!(
                    baseline > 0,
                    "the baseline period took no time to divide by"
                );
                let ratio = nanos * 10_000 / baseline;
                let elapsed_ms = u64::try_from(period.elapsed.as_millis()).expect("a short time");
                println!(
                    "{:<12} {elapsed_ms:>8} ms {ratio:>8} bps of the baseline",
                    set.name()
                );
                rows.push(json!({
                    "set": set.name(),
                    "elapsed_ms": elapsed_ms,
                    "ratio_to_baseline_bps": u64::try_from(ratio).expect("a small ratio"),
                }));
            }
            Err(error) => {
                println!("{}: refused: {error}", set.name());
                rows.push(json!({"set": set.name(), "refused": format!("{error:?}")}));
            }
        }
    }
    let record = json!({
        "bench": "country-opening-2026-11",
        "scenario": Scenario::TwelveTrades.name(),
        "periods_timed": 1,
        "sets": rows,
    });
    let path = twelve_trades_path("bands-timings.json");
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("the directory is made");
    let text = serde_json::to_string_pretty(&record).expect("the record serializes");
    std::fs::write(path, text + "\n").expect("the record is written");
}

/// The opening by place and band, written once before the first set is played: the nation and each place on
/// a line of its own.
fn write_bands_opening() {
    let (catalog, _census) = Scenario::TwelveTrades.captured();
    let bands = Bands::read(&catalog).expect("the bands are read");
    let read = country_bands::opening_bands(catalog.opening(), &bands).expect("the opening reads");
    let mut record = read.record(
        Scenario::TwelveTrades.name(),
        Scenario::TwelveTrades.compiler(),
    );
    let head = record.as_object_mut().expect("the record is an object");
    let places = head.remove("places").expect("a record has places");
    let lines: Vec<String> = places
        .as_object()
        .expect("the places are an object")
        .iter()
        .map(|(geoid, keys)| format!("{}: {}", json!(geoid), keys))
        .collect();
    let mut text = serde_json::to_string_pretty(&record).expect("the head serializes");
    text.truncate(text.len() - 2);
    text += ",\n  \"places\": {\n    ";
    text += &lines.join(",\n    ");
    text += "\n  }\n}\n";
    assert!(
        text.len() < 1_048_576,
        "the opening's record is {} bytes",
        text.len()
    );
    let path = twelve_trades_path("bands-opening.json");
    std::fs::create_dir_all(path.parent().expect("a directory")).expect("the directory is made");
    std::fs::write(&path, &text).expect("the record is written");
    println!("bands-opening.json: {} bytes", text.len());
}

/// 34 periods of the baseline, of all six rules and of all six with benefits, as `bands-<set>.json` beside
/// Task 8b's `twelve-trades-<set>.json`, which stay. A record over the
/// hygiene budget is written whole under the target's tmp, and its rows of the summary's periods are
/// committed instead.
#[test]
#[ignore = "writes the twelve trades' records with the bands under reports/country-opening-2026-11/; TWELVE_TRADES_SET=<name> plays one"]
fn record_twelve_trades_sets() {
    write_bands_opening();
    for set in twelve_trades_sets() {
        let (record, refusal) =
            scenario_report(Scenario::TwelveTrades, set, 34, "bands-baseline.json");
        let name = format!("bands-{}", set.name());
        let whole =
            Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("country-opening/{name}.json"));
        let size = write_compact_unbounded(&record, &whole);
        println!(
            "{}: {} rows, whole record {} bytes at {}",
            set.name(),
            record["periods"].as_array().map_or(0, Vec::len),
            size,
            whole.display()
        );
        if size < 1_048_576 {
            write_compact(&record, &twelve_trades_path(&format!("{name}.json")));
        } else {
            write_compact(
                &rows_of(&record, &SUMMARY_PERIODS),
                &twelve_trades_path(&format!("{name}-summary.json")),
            );
        }
        match refusal {
            Some(error) => println!("{}: refused: {error}", set.name()),
            None => assert_eq!(record["periods"].as_array().map(Vec::len), Some(34)),
        }
        assert_money_totals_equal(&record);
    }
}

/// A moment and a scope: the markets, their supply, their demand at the posted price, what was paid above posted
/// prices and the posted value of what they sold.
type ShortMarkets<'a> = BTreeMap<(String, &'a str), (u64, u128, u128, i128, i128)>;

/// The short markets of one closed period, by moment and by scope of the seller (the country, the dependencies,
/// abroad): how many, their supply, their demand at the posted price, what was paid above posted prices and the
/// posted value of what they sold; and the fifteen markets paid most above, each with its place and product.
fn print_short_markets(
    opening: &EconomicOpening,
    stepped: &BenchPeriod,
    scope: &BTreeMap<SiteId, &'static str>,
    label: &BTreeMap<(GoodId, UnitId), String>,
) {
    let period = stepped.period;
    // (markets, supply, demand at the posted price, paid above, posted value sold)
    let mut rows: ShortMarkets = BTreeMap::new();
    let mut paid_most: Vec<(i128, String)> = Vec::new();
    let place: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|s| (s.site_id, s.location.to_string()))
        .collect();
    for clearing in &stepped.market_clearings {
        let sold = i128::from(clearing.sold_quantity);
        let above =
            sold * (clearing.clearing_price.micro_units() - clearing.quote_price.micro_units());
        let whose = scope.get(&clearing.site_id).copied().unwrap_or("unknown");
        let row = rows
            .entry((format!("{:?}", clearing.moment), whose))
            .or_default();
        row.0 += 1;
        row.1 += u128::from(clearing.supply);
        row.2 += u128::from(clearing.demand_at_quote);
        row.3 += above;
        row.4 += sold * clearing.quote_price.micro_units();
        paid_most.push((
            above,
            format!(
                "{} {} supply {} demand at the posted price {} price {} against {}",
                place.get(&clearing.site_id).map_or("?", String::as_str),
                label
                    .get(&(clearing.good_id, clearing.unit_id))
                    .map_or("?", String::as_str),
                clearing.supply,
                clearing.demand_at_quote,
                clearing.clearing_price.micro_units(),
                clearing.quote_price.micro_units(),
            ),
        ));
    }
    for ((moment, whose), (markets, supply, demand, above, posted)) in &rows {
        println!(
            "FIRST-PERIODS period {period} short markets {moment} {whose}: {markets} markets, supply {supply}, demand at the posted price {demand}, paid above posted prices {above} micros, posted value of what they sold {posted} micros"
        );
    }
    paid_most.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    for (above, text) in paid_most.iter().take(15) {
        println!(
            "FIRST-PERIODS period {period} paid most above posted prices: {above} micros, {text}"
        );
    }
}

/// What the plan's first periods print for one closed period of the rebuilt country: not asserted.
fn print_first_period(
    opening: &EconomicOpening,
    bench: &CountryBench,
    stepped: &BenchPeriod,
    row: &Value,
) {
    let period = stepped.period;
    let scope: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|s| (s.site_id, economy_health::scope(&s.location.to_string())))
        .collect();
    let label: BTreeMap<_, _> = opening
        .commodity_labels
        .iter()
        .map(|r| ((r.good_id, r.unit_id), r.key.clone()))
        .collect();
    println!(
        "FIRST-PERIODS period {period}: elapsed {:?}",
        stepped.elapsed
    );
    print_short_markets(opening, stepped, &scope, &label);
    // Routed units ordered and carried.
    let receipts = &stepped.receipts;
    let procurement: u64 = receipts
        .procurement
        .iter()
        .map(|r| r.admitted_quantity)
        .sum();
    let investment: u64 = receipts.investment.iter().map(|r| r.admitted_units).sum();
    let carried: u64 = receipts.dispatches.iter().map(|r| r.quantity).sum();
    let ordered = procurement + investment;
    println!(
        "FIRST-PERIODS period {period} routed units: ordered {ordered} (procurement {procurement}, investment {investment}), carried {carried}, difference {}",
        i128::from(ordered) - i128::from(carried)
    );
    // By good: the units the domestic makers planned and the units ordered from them.
    let per_batch: BTreeMap<_, _> = bench
        .catalog()
        .process_outputs
        .iter()
        .map(|o| (o.process_id, ((o.good_id, o.unit_id), o.quantity_per_batch)))
        .collect();
    let mut by_good: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for plan in &receipts.production_plans {
        if scope.get(&plan.site_id) != Some(&"domestic") {
            continue;
        }
        if let Some((key, per)) = per_batch.get(&plan.process_id) {
            by_good.entry(label[key].clone()).or_default().0 += plan.planned_batches * per;
        }
    }
    for order in &receipts.procurement {
        if scope.get(&order.supplier_site_id) == Some(&"domestic") {
            by_good
                .entry(label[&(order.good_id, order.unit_id)].clone())
                .or_default()
                .1 += order.admitted_quantity;
        }
    }
    for (good, (planned, asked)) in &by_good {
        println!(
            "FIRST-PERIODS period {period} good {good}: domestic makers planned {planned} units, ordered from them {asked}"
        );
    }
    // Workplaces with a plan that ran no batch, by trade.
    if let Some(domestic) = row["businesses"]["domestic"].as_object() {
        for (trade, sums) in domestic {
            println!(
                "FIRST-PERIODS period {period} idle with a plan, domestic {trade}: {} of {} sites",
                sums[3], sums[0]
            );
        }
    }
}

/// Day one's floor: the private workplaces of every trade use at least this many parts in a million of the hours
/// their people offered (probe of 29 November: the lowest is extraction, 954,300; household services 971,500;
/// business services 984,300).
const DAY_ONE_USE_FLOOR_PPM: u128 = 940_000;
/// The first close's money test: the `Money` limit cuts at most this many parts in a million of the hours offered
/// at the private workplaces of household services (probe: 15,400; before Task 17: 180,800).
const FIRST_CLOSE_MONEY_CEILING_PPM: u128 = 30_000;
/// The people at work after period 2 are at least this many parts in a million of those after period 1 (probe:
/// 948,000 before Task 23; before Task 17: 916,100).
const SECOND_CLOSE_WORK_FLOOR_PPM: u128 = 940_000;
/// The public providers let go at most this many parts in a million of their people at the second close (probe,
/// before Task 23: 162,600).
const SECOND_CLOSE_PUBLIC_LET_GO_CEILING_PPM: u128 = 10_000;
/// Short markets of the counties' workplaces on day one were paid above posted prices at most this many parts in a
/// million of what the counties' households paid for what they bought, all moments summed (R37). Built: 54,304, of
/// it local services 28,342, utility 16,630, household goods 8,780 and restocking 553; the probe's table gave
/// 36,900. The design's 1% (10,000) is not met and is not asserted; this is a guard against the spree's return,
/// tightened when the three country services are closed (the world outside's Task 13, decision 5).
const DAY_ONE_SHORT_CEILING_PPM: u128 = 80_000;

/// The rebuilt opening plays its first eight periods under the country's rules and the committed side file. No
/// period is refused and money is equal in every row; after each close the tables of `first_periods` are printed,
/// and the lead's bands (each a floor under what the probe of 29 November gave) are asserted after the print.
fn print_lines(lines: &[String]) {
    for line in lines {
        println!("{line}");
    }
}

#[test]
#[ignore = "eight periods of the rebuilt country"]
fn the_rebuilt_opening_closes_its_first_periods() {
    let scenario = Scenario::TwelveTrades;
    let (catalog, census) = scenario.captured();
    let mut bench = CountryBench::open_with(catalog.opening(), RuleSet::Country, scenario.wages())
        .expect("the bench opens");
    let bands = Bands::read(&catalog).expect("the bands of the opening are read");
    let facts = Facts::read(catalog.opening(), bench.catalog());
    let limits = LimitFacts::read(catalog.opening(), bench.catalog());
    println!("{}", first_periods::header());
    println!("{}", work_limits::header());
    let circuit = CircuitFacts::read(catalog.opening(), bench.catalog());
    println!("{}", money_circuit::header());
    println!("{}", circuit.rules());
    let mut carried = Carried::default();
    let plan_facts = PlanFacts::read(bench.catalog());
    println!("{}", plan_terms::header());
    let chain = ChainFacts::read(&facts, bench.catalog());
    println!("{}", capacity_chain::header());
    let mut chain_carried = ChainCarried::default();
    let account = AccountFacts::read(catalog.opening());
    println!("{}", household_services::header());
    let mut account_carried = AccountCarried::default();
    let mut price_base = PriceBase::default();
    let mut nameplates = BTreeMap::new();
    for line in
        work_limits::opening_nameplate_lines(&facts, &limits, bench.state(), &mut nameplates)
    {
        println!("{line}");
    }
    let mut customers = Customers::default();
    let mut rows: Vec<Value> = Vec::new();
    let mut closes: Vec<Close> = Vec::new();
    for period in 1..=8_u64 {
        let open = Opening::read(&census, bench.catalog(), bench.state());
        let run_open = RunOpen::read(bench.state());
        let circuit_open = CircuitOpen::read(&circuit, bench.state());
        let plan_open = PlanOpen::read(bench.state());
        let chain_open = ChainOpen::read(bench.state());
        let account_open = AccountOpen::read(bench.state());
        let cash_open = facts.household_cash(bench.state());
        let stepped = bench.step().unwrap_or_else(|error| {
            panic!("period {period} of the rebuilt opening is refused: {error:?}")
        });
        let mut row = bench_row(&census, &open, &stepped, &bench);
        assert_eq!(row["period"], json!(stepped.period));
        add_earners(&mut row, &bands, &stepped, &bench)
            .unwrap_or_else(|error| panic!("period {period}'s earners are refused: {error:?}"));
        print_first_period(catalog.opening(), &bench, &stepped, &row);
        let state = bench.state();
        let freight = (
            state.freight.len(),
            economy_health::economy(state).aid.freight.len(),
        );
        let cash = (cash_open, facts.household_cash(state));
        let close = first_periods::close(&facts, &stepped, &row, cash, freight)
            .unwrap_or_else(|error| panic!("period {period}'s tables are refused: {error}"));
        print_lines(&close.lines);
        let limit_lines = work_limits::close(
            &facts,
            &limits,
            &run_open,
            &stepped,
            state,
            &mut nameplates,
            &mut customers,
        )
        .unwrap_or_else(|error| panic!("period {period}'s work limits are refused: {error}"));
        print_lines(&limit_lines);
        let circuit_lines =
            money_circuit::close(&circuit, &circuit_open, &stepped, state, &mut carried)
                .unwrap_or_else(|error| {
                    panic!("period {period}'s money circuit is refused: {error}")
                });
        print_lines(&circuit_lines);
        let plan_lines = plan_terms::close(
            (&facts, &circuit, &plan_facts),
            &plan_open,
            &stepped,
            state,
            &mut price_base,
        )
        .unwrap_or_else(|error| panic!("period {period}'s plan terms are refused: {error}"));
        print_lines(&plan_lines);
        capacity_chain::print_close(&chain, &chain_open, &stepped, state, &mut chain_carried);
        print_lines(&household_services::close(
            (&facts, &account),
            &account_open,
            &stepped,
            state,
            &mut account_carried,
        ));
        closes.push(close);
        rows.push(row);
    }
    println!("{}", work_limits::customers_total_line(&customers));
    assert_money_totals_equal(&json!({ "periods": rows }));
    assert_eq!(rows.len(), 8);
    assert_first_period_bands(&closes);
}

/// One close of the thirteen-period count: the bands' close, the row's money total, and goods and services made.
struct CountedClose {
    close: Close,
    money: Value,
    made: Made,
    equipment: EquipmentClose,
}

fn print_machines_at_the_open(set: RuleSet, bench: &CountryBench) {
    println!(
        "COUNT {} OPEN: machines installed {}",
        set.name(),
        EquipmentFacts::installed(bench.state()),
    );
}

/// The rebuilt opening played `periods` periods under `set`. No period is refused and no account is left under
/// zero. One line a close is printed: people at work, goods made, services made (by every seller, and by the
/// private service providers alone), the money total, the purchase reserve and the equipment orders.
fn count_closes(set: RuleSet, periods: u64) -> Vec<CountedClose> {
    let scenario = Scenario::TwelveTrades;
    let (catalog, census) = match makers_of(set) {
        Some(makers) => captured_with_ways(makers),
        None => scenario.captured(),
    };
    let mut bench =
        CountryBench::open_with(catalog.opening(), set, scenario.wages()).expect("the bench opens");
    let bands = Bands::read(&catalog).expect("the bands of the opening are read");
    let facts = Facts::read(catalog.opening(), bench.catalog());
    let circuit = CircuitFacts::read(catalog.opening(), bench.catalog());
    let mut equipment_facts = EquipmentFacts::read(bench.catalog());
    print_machines_at_the_open(set, &bench);
    // `COUNT_HOLDERS` asks for the tables of the money by kind of holder (PER-378) after each close.
    let holders = std::env::var_os("COUNT_HOLDERS")
        .map(|_| HolderFacts::read(catalog.opening(), bench.catalog()));
    let mut holders_carried = HolderCarried::default();
    let mut stops_carried = StopsCarried::default();
    if let Some(facts) = &holders {
        print_lines(&money_by_holder::opening_lines(
            facts,
            &mut holders_carried,
            bench.state(),
        ));
    }
    let mut reproduction = ReproductionRun::asked(catalog.opening(), bench.catalog());
    let mut counted = Vec::new();
    for period in 1..=periods {
        let open = Opening::read(&census, bench.catalog(), bench.state());
        reproduction.open(bench.state());
        let circuit_open = CircuitOpen::read(&circuit, bench.state());
        let holders_open = holders
            .as_ref()
            .map(|facts| HolderOpen::read(facts, &mut holders_carried, bench.state()));
        let stops_open = holders.as_ref().map(|_| StopsOpen::read(bench.state()));
        let cash_open = facts.household_cash(bench.state());
        let stepped = bench.step().unwrap_or_else(|error| {
            panic!("period {period} under {} is refused: {error:?}", set.name())
        });
        let mut row = bench_row(&census, &open, &stepped, &bench);
        add_earners(&mut row, &bands, &stepped, &bench)
            .unwrap_or_else(|error| panic!("period {period}'s earners are refused: {error:?}"));
        let state = bench.state();
        for (account, cash) in economy_health::economy(state).book.cash_accounts() {
            assert!(
                cash.micro_units() >= 0,
                "period {period} under {} leaves {account:?} under zero",
                set.name()
            );
        }
        let freight = (
            state.freight.len(),
            economy_health::economy(state).aid.freight.len(),
        );
        let cash = (cash_open, facts.household_cash(state));
        let close = first_periods::close(&facts, &stepped, &row, cash, freight)
            .unwrap_or_else(|error| panic!("period {period}'s tables are refused: {error}"));
        let made = money_circuit::made(&circuit, &circuit_open, &stepped);
        let equipment = equipment_facts.close(state, &stepped);
        println!(
            "COUNT {} CLOSE {period}: people at work (thousands) {}; goods made {}, services made {} and of them by private service providers {} (thousand millions of dollars at the prices posted at the open); money total {}; {}",
            set.name(),
            first_periods::people(close.at_work),
            money_circuit::bn(made.goods),
            money_circuit::bn(made.services),
            money_circuit::bn(made.private_services),
            row["money"]["total"],
            equipment.line(),
        );
        println!(
            "COUNT {} PUBLIC {period}: {}",
            set.name(),
            public_accounts::line(state, &stepped),
        );
        if let (Some(facts), Some(open)) = (&holders, &holders_open) {
            print_lines(&money_by_holder::close(
                facts,
                open,
                &stepped,
                state,
                &mut holders_carried,
            ));
        }
        print_lines(&reproduction.close(&stepped, state));
        if let (Some(facts), Some(open)) = (&holders, &stops_open) {
            print_lines(&where_it_stops::close(
                facts,
                open,
                &stepped,
                state,
                &mut stops_carried,
            ));
        }
        counted.push(CountedClose {
            close,
            money: row["money"]["total"].clone(),
            made,
            equipment,
        });
    }
    counted
}

/// The count of thirteen periods with service inputs from the market (PER-370) beside the country's set
/// without. It asserts invariants only: no period refused, no account under zero, money equal at every close of
/// both runs, no band of the first closes failed, and people at work at close 13 at least twice the figure
/// without the flag. It does not assert that the country holds: the probes of 3 December gave a fall of about
/// 2% a period under the mend.
#[test]
#[ignore = "thirteen periods of the rebuilt country, twice: with service inputs from the market and without"]
fn the_service_market_mend_counts_thirteen_periods() {
    let without = count_closes(RuleSet::Country, 13);
    let with = count_closes(RuleSet::CountryMarketInputs, 13);
    for (name, run) in [("without", &without), ("with", &with)] {
        assert_eq!(run.len(), 13, "{name} the flag, thirteen closes");
        assert!(
            run.iter().all(|row| row.money == without[0].money),
            "{name} the flag, the money total of every close is equal"
        );
    }
    let closes = |run: Vec<CountedClose>| run.into_iter().map(|row| row.close).collect::<Vec<_>>();
    let (last_without, last_with) = (&without[12], &with[12]);
    println!(
        "COUNT CLOSE 13: people at work (thousands) without {} with {}; goods made without {} with {}; services made without {} with {}; of them by private service providers without {} with {}",
        first_periods::people(last_without.close.at_work),
        first_periods::people(last_with.close.at_work),
        money_circuit::bn(last_without.made.goods),
        money_circuit::bn(last_with.made.goods),
        money_circuit::bn(last_without.made.services),
        money_circuit::bn(last_with.made.services),
        money_circuit::bn(last_without.made.private_services),
        money_circuit::bn(last_with.made.private_services),
    );
    assert!(
        last_with.close.at_work >= 2 * last_without.close.at_work,
        "people at work at close 13 with the flag are at least twice those without"
    );
    assert_first_period_bands(&closes(with));
}

/// The lead's four bands over the tables of the first closes. Each miss is printed before the assertion fails.
fn assert_first_period_bands(closes: &[Close]) {
    let misses = missed_first_period_bands(closes);
    assert!(
        misses.is_empty(),
        "a band is missed (a finding): {misses:?}"
    );
}

/// The makers of machines a home process has a way to in the count of a set: three (`COUNT_MAKERS` names
/// another number, 1 for the dealt maker alone) where the set lets any maker fill an order, else the opening as
/// the scenario gives it.
fn makers_of(set: RuleSet) -> Option<u8> {
    let RuleSet::CountryMended(parts) = set else {
        return None;
    };
    if !parts.has(Parts::ANY_MAKER) {
        return None;
    }
    let makers = std::env::var("COUNT_MAKERS").map_or(3, |text| {
        text.parse::<u8>()
            .expect("COUNT_MAKERS is a small whole number")
    });
    (makers > 1).then_some(makers)
}

/// The rebuilt country read with its side file and an `[equipment_ways]` table after it: each home process
/// that buys its machines at home has a way to its `makers` nearest makers (PER-379).
fn captured_with_ways(makers: u8) -> (CapturedEconomicCatalog, Census) {
    let mut side = OPENING_CUSTOM.to_vec();
    side.extend_from_slice(format!("\n[equipment_ways]\nmakers = {makers}\n").as_bytes());
    let input = economic_catalog::national_catalog_input_for(&joined_with(&side))
        .expect("the defines, the side file and the ways parse");
    let catalog = CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign");
    let census = Census::observed(catalog.opening()).expect("the opening pays some member a wage");
    let ways = catalog.opening().logistics.supplier_routes.len();
    println!("COUNT WAYS: {makers} makers a home process; {ways} supply ways in the opening");
    (catalog, census)
}

/// The adjusted country on the real tick for `BABYLON_TICK_PERIODS` periods (thirteen unless set), with the
/// bench's tables printed of each close (PER-370), the share market's prices and a digest of everything else in the
/// state. `BABYLON_TICK_SHARES=off` plays the same game without the market: the digests of the two are the same.
/// Nothing is asserted but that no period is refused.
#[test]
#[ignore = "PER-370: the adjusted country on the tick with the bench's readers, about a minute a period"]
fn the_adjusted_country_is_read_on_the_tick() {
    let periods = std::env::var("BABYLON_TICK_PERIODS").map_or(13, |text| {
        text.parse()
            .expect("BABYLON_TICK_PERIODS is a count of periods")
    });
    let opening = captured_game();
    // The session's name seeds what the tick draws, and the run's course follows it from the third period:
    // the default is the name of the plain run of `national_adjusted_tick`, whose course this then repeats.
    let name = std::env::var("BABYLON_TICK_SESSION")
        .unwrap_or_else(|_| "adjusted/national-tick".to_owned());
    let mut live = opened_session(captured_game(), &name);
    let EconomicSourceView::National { value, .. } = opening.view().sources else {
        panic!("the tick readers need the national opening");
    };
    let basket = value.map(|accounts| Basket::read(opening.opening(), accounts));
    let value = value
        .cloned()
        .map(|accounts| ValueFacts::read(opening.opening(), accounts));
    let mut readers =
        TickReaders::read(opening.opening(), live.catalog()).with_value(value, basket);
    drop(opening);
    readers.open(&live);
    let mut shares = SharePrices::read();
    for period in 1..=periods {
        let closed =
            readers.close_with_orders(&mut live, period, None, |receipts| shares.hear(receipts));
        if let Err(error) = closed {
            println!("TICK REFUSED period {period} {error}");
            std::process::exit(1);
        }
        shares.say(&live, period);
    }
}

/// A stoppage at one workplace of the adjusted country on the real tick (ADR343, criterion 4; PER-395). The
/// workplace's people withhold every hour from `BABYLON_STRIKE_FROM` (period 6 unless set) for
/// `BABYLON_STRIKE_PERIODS` periods (six unless set, to outlast the maker's stock: ADR343 G8); `BABYLON_STRIKE=off` runs the same periods without it,
/// for the paired run. The run is `BABYLON_TICK_PERIODS` long (twenty unless set) under `BABYLON_TICK_SESSION`.
/// Each period prints the tick readers' tables, a `STRIKE-READ` line of the workplace, its suppliers and its buyers,
/// and the share market's prices. Nothing is asserted but that no period is refused and a workplace is found. The game's own weighings
/// are off in both runs: they write each period's orders, members' dues among them, and a period takes its
/// orders from one hand alone.
#[test]
#[ignore = "PER-395: a strike on the tick, about a minute a period; run twice, with and without the strike"]
fn a_strike_moves_its_suppliers_and_buyers_on_the_tick() {
    let number = |name: &str, default: u64| {
        std::env::var(name).map_or(default, |text| {
            text.parse()
                .unwrap_or_else(|_| panic!("{name} is a count of periods"))
        })
    };
    let periods = number("BABYLON_TICK_PERIODS", 20);
    let from = number("BABYLON_STRIKE_FROM", 6);
    let length = number("BABYLON_STRIKE_PERIODS", 6);
    let striking = std::env::var("BABYLON_STRIKE").map_or(true, |text| text != "off");
    let name = std::env::var("BABYLON_TICK_SESSION")
        .unwrap_or_else(|_| "adjusted/national-tick".to_owned());
    let opening = captured_game_with_orders_given();
    let mut live = opened_session(captured_game_with_orders_given(), &name);
    let mut readers = TickReaders::read(opening.opening(), live.catalog());
    drop(opening);
    readers.open(&live);
    let mut strike = StrikeReading::default();
    let mut shares = SharePrices::read();
    for period in 1..=periods {
        strike.open(&live);
        if period == from {
            strike
                .choose(&live)
                .expect("a workplace that pays wages buys from and sells to other workplaces");
        }
        strike.at_open(period, &live);
        let struck_now = striking && period >= from && period < from + length;
        let orders = struck_now.then(|| strike.orders(&live, period)).flatten();
        if let Err(error) =
            readers.close_with_orders(&mut live, period, orders.as_ref(), |receipts| {
                strike.read(period, receipts, struck_now);
                shares.hear(receipts);
            })
        {
            println!("TICK REFUSED period {period} {error}");
            std::process::exit(1);
        }
        strike.cash(period, &live);
        shares.say(&live, period);
    }
}

/// Every account that a payout of profit in the played country leaves or reaches has a country in the accounts of
/// value against price (ADR461), so that no period's reading is refused for one.
#[test]
fn every_payer_and_owner_of_profit_has_a_country() {
    let game = captured_game();
    let opening = game.opening();
    let EconomicSourceView::National {
        value: Some(value), ..
    } = game.view().sources
    else {
        panic!("the game keeps the accounts");
    };
    let owned = opening
        .institutions
        .ownership
        .iter()
        .flat_map(|row| [AccountId::Site(row.issuer_site_id), row.beneficiary]);
    let paid = opening.policies.company_payouts.iter().flat_map(|row| {
        let owners = row.claims.iter().map(|(owner, _)| *owner);
        owners.chain([AccountId::Company(row.company)])
    });
    let accounts: BTreeSet<_> = owned.chain(paid).collect();
    assert!(accounts
        .iter()
        .any(|account| matches!(account, AccountId::Company(_))));
    let unplaced: Vec<_> = accounts
        .iter()
        .filter(|account| !value.countries.contains_key(account))
        .collect();
    assert_eq!(unplaced, Vec::<&AccountId>::new());
}

/// The country a new national game plays, as the runs on the tick read it. `BABYLON_TICK_BILLS` (`on` or `off`)
/// sets bills between businesses (PER-393) for a measuring run; unset, the game's own setting stands. `BABYLON_TICK_MODS`
/// names a mods folder whose figures the game takes (ADR460).
fn captured_game() -> CapturedEconomicCatalog {
    captured_from(&game_defines())
}

/// The same country with the pay fight's weighings off, so that a run gives a period its orders.
fn captured_game_with_orders_given() -> CapturedEconomicCatalog {
    const ON: &str = "pay_fight_weighings = true";
    let defines = String::from_utf8(game_defines()).expect("the game's defines are text");
    assert_eq!(defines.matches(ON).count(), 1, "the game's one switch");
    captured_from(
        defines
            .replace(ON, "pay_fight_weighings = false")
            .as_bytes(),
    )
}

/// The game's defines without the share market's table where `BABYLON_TICK_SHARES` is `off`.
fn with_or_without_shares(defines: String) -> String {
    const TABLE: &str = "\n[credit.share_market]\n";
    match std::env::var("BABYLON_TICK_SHARES").as_deref() {
        Err(_) | Ok("on") => defines,
        Ok("off") => {
            let (head, rest) = defines.split_once(TABLE).expect("the market's table");
            let end = rest.find("\n[").expect("a table after the market's");
            format!("{head}{}", &rest[end..])
        }
        Ok(other) => panic!("BABYLON_TICK_SHARES is on or off, not {other}"),
    }
}

/// The game's defines with what a run asks to change: `BABYLON_TICK_BILLS` is `on` or `off`; `BABYLON_TICK_GROWTH` is
/// `off`, or the least return, the most let go and the most added of growth out of surplus (ADR463), in basis points,
/// as `1000,25,100`; `BABYLON_TICK_SITE_TURNS` is the turns of a new mine and of a new
/// factory (D261230-a-new-site-takes-time), as `16,6`, or `off` for none and no reckoning over a year.
fn game_defines() -> Vec<u8> {
    let defines = String::from_utf8(RecordedWorld::Game.defines(OPENING_GAME))
        .expect("the game's defines are text");
    let defines = with_bills_asked(with_or_without_shares(defines).into_bytes());
    let defines = with_sites_asked(with_growth_asked(defines));
    let defines = match std::env::var("BABYLON_TICK_STOCKS").as_deref() {
        Ok("off") => without_stocks_by_trade(&defines),
        Ok("supplies") => with_supplies_alone(&defines),
        _ => defines,
    };
    let defines = if std::env::var("BABYLON_TICK_SURVEYS").is_ok_and(|text| text == "off") {
        without_surveys(&defines)
    } else {
        defines
    };
    let Some(folder) = std::env::var_os("BABYLON_TICK_MODS") else {
        return defines;
    };
    ModRules::read_folder(Path::new(&folder))
        .and_then(|mods| mods.compose_figures(&defines))
        .expect("the folder's figures")
}

/// The defines with bills between businesses as `BABYLON_TICK_BILLS` asks.
fn with_bills_asked(defines: Vec<u8>) -> Vec<u8> {
    let Ok(asked) = std::env::var("BABYLON_TICK_BILLS") else {
        return defines;
    };
    let defines = String::from_utf8(defines).expect("the game's defines are text");
    let (on, off) = ("\nbills = true\n", "\nbills = false\n");
    assert_eq!(
        defines.matches(on).count() + defines.matches(off).count(),
        1,
        "the game's one switch of bills"
    );
    match asked.as_str() {
        "on" => defines.replace(off, on),
        "off" => defines.replace(on, off),
        other => panic!("BABYLON_TICK_BILLS is on or off, not {other}"),
    }
    .into_bytes()
}

/// The defines whose makers keep a whole period of what they make, as every maker did (ADR460): the trades still
/// differ in their supplies.
fn with_supplies_alone(defines: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(defines).expect("the game's defines are text");
    let (before, rest) = text
        .split_once("finished_bps = {")
        .expect("the game writes the finished goods");
    let (_, after) = rest.split_once('}').expect("the row ends");
    let row = "capital_goods = 10000, consumer_goods = 10000, extraction = 10000, food = 10000, manufacturing = 10000";
    format!("{before}finished_bps = {{ {row} }}{after}").into_bytes()
}

/// The defines without `[unpaid_work]` (ADR461): every household works the same hours at home, as before.
fn without_surveys(defines: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(defines).expect("the game's defines are text");
    let (lead, rest) = text
        .split_once("[unpaid_work]\n")
        .expect("the game writes the surveys");
    let (before, _) = lead
        .rsplit_once("\n\n")
        .expect("the survey notes start a paragraph");
    let (surveys, after) = rest
        .split_once("[value_accounts]\n")
        .expect("the accounts follow the surveys");
    let (_, notes) = surveys
        .rsplit_once("\n\n")
        .expect("the last survey ends a paragraph");
    format!("{before}\n\n{notes}[value_accounts]\n{after}").into_bytes()
}

#[test]
fn removing_surveys_keeps_the_value_account_notes() {
    let before = "[homes]\n\n";
    let surveys =
        "# Time use\n[unpaid_work]\n\n[[unpaid_work.survey]]\n\n[[unpaid_work.survey]]\n\n";
    let after = "# Trade shares\n[value_accounts]\n";
    let source = format!("{before}{surveys}{after}");
    assert_eq!(
        without_surveys(source.as_bytes()),
        format!("{before}{after}").into_bytes()
    );
}

/// The defines without `[stocks_by_trade]` (ADR460): every trade keeps the same periods of stock.
fn without_stocks_by_trade(defines: &[u8]) -> Vec<u8> {
    let text = std::str::from_utf8(defines).expect("the game's defines are text");
    let (lead, table) = text
        .split_once("[stocks_by_trade]\n")
        .expect("the game writes the table");
    // The catalog captures the source bytes. Take the stock notes with the table and keep the next table's notes.
    let (before, _) = lead
        .rsplit_once("\n\n")
        .expect("the stock notes start a paragraph");
    let (_, after) = table
        .split_once("\n\n")
        .expect("the stock table ends a paragraph");
    format!("{before}\n\n{after}").into_bytes()
}

#[test]
fn removing_trade_stocks_keeps_the_other_tables_and_their_notes_byte_for_byte() {
    let before = "[homes]\n\n";
    let stocks = "# Stock notes\n[stocks_by_trade]\nevidence_class = \"Derived\"\n\n";
    let after = "# Freight notes\n[freight.cargo.dry_bulk]\n";
    let source = format!("{before}{stocks}{after}");
    assert_eq!(
        without_stocks_by_trade(source.as_bytes()),
        format!("{before}{after}").into_bytes()
    );
}

/// The defines with the turns of new sites that `BABYLON_TICK_SITE_TURNS` asks for, or without the rows for `off`.
fn with_sites_asked(defines: Vec<u8>) -> Vec<u8> {
    let Ok(asked) = std::env::var("BABYLON_TICK_SITE_TURNS") else {
        return defines;
    };
    let mut defines = String::from_utf8(defines).expect("the game's defines are text");
    let rows = ["site_mines", "site_chips", "site_factories"];
    let turns: Vec<&str> = asked.split(',').collect();
    for (at, row) in rows.into_iter().enumerate() {
        let header = format!("[pace.{row}]\n");
        let start = defines
            .find(&header)
            .expect("the game gives the turns of its sites");
        let end = start + defines[start..].find("\nrecord = ").expect("the last line") + 1;
        let end = end + defines[end..].find('\n').expect("its end") + 1;
        if asked == "off" {
            defines.replace_range(start..end, "");
            continue;
        }
        let value = start + defines[start..end].find("\nvalue = ").expect("its value") + 9;
        let stop = value + defines[value..].find('\n').expect("the line's end");
        defines.replace_range(value..stop, turns[at]);
    }
    defines.into_bytes()
}

/// The defines with the terms of growth out of surplus that `BABYLON_TICK_GROWTH` asks for, or without its table.
fn with_growth_asked(defines: Vec<u8>) -> Vec<u8> {
    let Ok(asked) = std::env::var("BABYLON_TICK_GROWTH") else {
        return defines;
    };
    let defines = String::from_utf8(defines).expect("the game's defines are text");
    let start = defines
        .find("[growth_out_of_surplus]\n")
        .expect("the game gives the terms of growth");
    let end = start + defines[start..].find("\n\n").expect("a table follows") + 1;
    let table = if asked == "off" {
        String::new()
    } else {
        let terms: Vec<&str> = asked.split(',').collect();
        let [least, let_go, added] = terms[..] else {
            panic!("BABYLON_TICK_GROWTH is off or three numbers, not {asked}");
        };
        format!(
            "[growth_out_of_surplus]\nevidence_class = \"Designed\"\nleast_yearly_return_bps = {least}\n\
             most_let_go_bps = {let_go}\nmost_added_bps = {added}\nusual_use_bps = 8000\n"
        )
    };
    format!("{}{table}{}", &defines[..start], &defines[end..]).into_bytes()
}

fn captured_from(defines: &[u8]) -> CapturedEconomicCatalog {
    let input =
        economic_catalog::national_catalog_input_for(defines).expect("the game's defines parse");
    CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign")
}

/// What a side file writes in its `[economy_adjustment]` table (PER-371).
#[derive(Clone, Copy)]
enum Adjustment {
    On,
    Off,
}

/// The rebuilt country read with its side file and an `[economy_adjustment]` table after it (PER-371).
fn captured_with_adjustment(written: Adjustment) -> CapturedEconomicCatalog {
    let enabled = matches!(written, Adjustment::On);
    let mut side = OPENING_CUSTOM.to_vec();
    side.extend_from_slice(format!("\n[economy_adjustment]\nenabled = {enabled}\n").as_bytes());
    let input = economic_catalog::national_catalog_input_for(&joined_with(&side))
        .expect("the defines, the side file and the setting parse");
    CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign")
}

/// The rules the setting of PER-371 asks for, as the bench names them: parts 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14,
/// 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27 and 28.
fn adjusted_parts() -> Parts {
    Parts::ANY_MAKER
        .and(Parts::PAID_AT_DELIVERY)
        .and(Parts::FREE_CASH)
        .and(Parts::FOLLOW_LABOUR)
        .and(Parts::NO_CEILING)
        .and(Parts::EQUIPMENT_ADVANCE)
        .and(Parts::NEED_BUDGET)
        .and(Parts::EQUIPMENT_FUND)
        .and(Parts::RESTOCK_MOVES)
        .and(Parts::IDLE_PUBLIC_CASH)
        .and(Parts::RESTART_SUPPLIERS)
        .and(Parts::RESTART_UNOFFERED)
        .and(Parts::OWNER_WAGES)
        .and(Parts::ON_ORDER_AT_OPENING)
        .and(Parts::PLAN_ROOM)
        .and(Parts::PLAN_HELD_BACK)
        .and(Parts::EQUIPMENT_AHEAD)
        .and(Parts::SHARED_MARGIN)
        .and(Parts::HOURS_WORKED)
        .and(Parts::WORKPLACES_FIRST)
        .and(Parts::EMPLOYERS_MOVE_PAY)
        .and(Parts::GAP_IN_PARTS)
        .and(Parts::RESTART_IN_PART)
        .and(Parts::GRANTS_COVER_NEEDS)
        .and(Parts::NO_PAYOUT_CAP)
        .and(Parts::FUND_COUNTS_SAVINGS)
        .and(Parts::WANT_BUDGET)
        .and(Parts::UNIT_LIMIT)
        .and(Parts::HANDS_PAY)
        .and(Parts::SOONEST_MAKER)
}

/// The bench's country for the setting: eight makers a home process (ADR466), and goods going the way that costs
/// least a tonne, as they do under the setting (ADR405).
fn captured_as_the_setting_supplies() -> CapturedEconomicCatalog {
    let mut side = OPENING_CUSTOM.to_vec();
    side.extend_from_slice(b"\n[equipment_ways]\nmakers = 8\n\n[freight]\nway = \"least_cost\"\n");
    captured_from(&joined_with(&side))
}

/// PER-371: with the setting on, the opening's market policy is the one the bench builds for the mended country
/// with parts 1, 2, 3, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24,
/// 25, 26, 27, 28, 29, 30, 31 and 32, and its supply ways are those of
/// `[equipment_ways] makers = 8` where goods go by cost (ADR405).
#[test]
fn the_setting_asks_what_the_mended_bench_asks() {
    let ways = captured_as_the_setting_supplies();
    let adjusted = captured_with_adjustment(Adjustment::On);
    let (ways, adjusted) = (ways.opening(), adjusted.opening());
    let set = RuleSet::CountryMended(adjusted_parts());
    assert_eq!(
        set.name(),
        "country-mended-parts-1-2-3-4-no-ceiling-advance-need-budget-fund-moves-idle-cash-every-supplier-unoffered-free-owner-wages-on-order-plan-room-held-back-ahead-shared-margin-hours-worked-workplaces-first-employers-move-pay-gap-in-parts-restart-in-part-grants-cover-needs-no-payout-cap-fund-counts-savings-want-budget-unit-limit-hands-pay-soonest-maker"
    );
    let bench = country_rules::market_policy(ways, set)
        .expect("the bench builds its policy")
        .expect("the rebuilt country clears by price");
    assert!(
        !bench.equipment_from_realized_surplus && !bench.public_budgets_follow_receipts,
        "parts 6 and 7 are not asked for"
    );
    assert_eq!(
        bench.adjustments.len(),
        8,
        "the seven rules of ADR314 and the one on a service's price"
    );
    assert!(
        adjusted.market_clearing.as_ref() == Some(&bench),
        "the setting's policy is the bench's"
    );
    let places: BTreeMap<SiteId, EconomicLocation> = adjusted
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let machine = adjusted
        .commodity_labels
        .iter()
        .find(|row| row.key == "equipment")
        .expect("the opening names equipment")
        .good_id;
    let bench_ways: BTreeSet<_> = ways.logistics.supplier_routes.iter().collect();
    let mut own = adjusted.logistics.supplier_routes.clone();
    own.retain(|way| {
        // The ways between two regions abroad are ADR378's, the added ways into a dependency ADR395's, those between
        // two counties ADR392 B13's, and those to makers at home of a home buyer whose own maker of machines is
        // abroad ADR466's.
        let (from, to) = (places[&way.supplier_site_id], places[&way.buyer_site_id]);
        match (from, to) {
            (EconomicLocation::County(_), EconomicLocation::County(_))
            | (_, EconomicLocation::Dependency(_)) => bench_ways.contains(way),
            (_, EconomicLocation::County(_)) => way.good_id != machine || bench_ways.contains(way),
            (EconomicLocation::Foreign(_), EconomicLocation::Foreign(_)) => from == to,
            _ => true,
        }
    });
    assert!(
        own == ways.logistics.supplier_routes,
        "at home the setting's supply ways are those of eight makers"
    );
}

/// ADR377: in the adjusted economy the first restocking replaces what the first period used. The engine sizes a
/// buyer's rows of a good to `target x need / (sum of maximum purchases)`, with `need` a period's use at the
/// batches planned, so the target must come to the stock the buyer opens with: two periods of that use. It came
/// to nine tenths of it abroad, and every maker's first orders fell short by a fifth.
#[test]
fn a_workplace_first_restocks_what_its_people_used() {
    let adjusted = captured_with_adjustment(Adjustment::On);
    let opening = adjusted.opening();
    let mut rows: BTreeMap<_, (u128, u128)> = BTreeMap::new();
    for row in &opening.policies.replenishment {
        let entry = rows
            .entry((row.buyer_site_id, row.good_id, row.unit_id))
            .or_default();
        entry.0 = entry.0.max(u128::from(row.target_stock));
        entry.1 += u128::from(row.maximum_purchase);
    }
    let periods = 2_u128;
    let mut checked = 0_u64;
    for site in &opening.sites {
        let [process] = site.processes.as_slice() else {
            continue;
        };
        for stock in &site.opening_stock {
            let key = (site.site_id, stock.amount.good_id, stock.amount.unit_id);
            let Some(&(target, caps)) = rows.get(&key) else {
                continue;
            };
            let held = u128::from(stock.amount.quantity);
            if held == 0 || caps == 0 || process.planned_batches == 0 {
                continue;
            }
            let output = u128::from(process.output_buffer);
            if output > 0 && held == output {
                continue; // its own product
            }
            let sized = (target * (held / periods)).div_ceil(caps);
            assert_eq!(sized, held, "{} restocks to its opening stock", site.label);
            checked += 1;
        }
    }
    assert!(checked > 10_000, "{checked} rows read");
}

/// ADR378: under the setting a buyer in a region abroad that takes a stored good from its own region can also
/// order it from the maker of every other region, a unit each, and asks no more in all for having them. Without
/// it no region buys from another.
#[test]
fn a_buyer_abroad_can_order_from_every_region() {
    #[derive(Default)]
    struct Ways {
        asked: u64,
        own: bool,
        regions: BTreeMap<EconomicLocation, u64>,
    }
    let ways = |opening: &EconomicOpening| {
        let places: BTreeMap<SiteId, EconomicLocation> = opening
            .sites
            .iter()
            .map(|site| (site.site_id, site.location))
            .collect();
        let mut found: BTreeMap<_, Ways> = BTreeMap::new();
        for row in &opening.policies.replenishment {
            let at = places[&row.buyer_site_id];
            if !matches!(at, EconomicLocation::Foreign(_)) {
                continue;
            }
            let ways = found
                .entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default();
            ways.asked += row.maximum_purchase;
            let from = places[&row.supplier_site_id];
            if from == at {
                ways.own = true;
            } else if matches!(from, EconomicLocation::Foreign(_)) {
                *ways.regions.entry(from).or_default() += row.maximum_purchase;
            }
        }
        found
    };
    let with = ways(captured_with_adjustment(Adjustment::On).opening());
    let without = ways(captured_with_adjustment(Adjustment::Off).opening());
    assert!(with.keys().eq(without.keys()), "the same buyers and goods");
    let mut trading = 0;
    for (key, ways) in &with {
        let before = &without[key];
        assert_eq!(ways.asked, before.asked, "a buyer asks no more in all");
        assert!(before.regions.is_empty(), "no region bought from another");
        // A maker's purchases of its own product come from the country alone: it holds the rest itself.
        assert_eq!(ways.regions.len(), if ways.own { 11 } else { 0 });
        // A unit for each of the buyer's needs of the good: its trade's, and its machines'.
        assert!(ways.regions.values().all(|&units| units <= 2));
        trading += usize::from(ways.own);
    }
    assert!(trading > 450, "{trading} buyers of a good abroad");
}

/// ADR392 B13: under the setting a buyer in a county of a stored good that it takes from makers at home, a shop as
/// well as a plant, has a way to each of its eight nearest makers at home, those it was dealt among them. It keeps
/// the rows it had, so it asks no more in all, and the ways abroad are as they were.
#[test]
fn a_buyer_at_home_has_ways_to_its_nearest_makers() {
    let adjusted = captured_with_adjustment(Adjustment::On);
    let opening = adjusted.opening();
    let places: BTreeMap<SiteId, EconomicLocation> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let at_home = |site: &SiteId| matches!(places[site], EconomicLocation::County(_));
    let mut makers = BTreeMap::<_, (BTreeSet<SiteId>, BTreeSet<SiteId>)>::new();
    for row in &opening.policies.replenishment {
        if at_home(&row.buyer_site_id) && at_home(&row.supplier_site_id) {
            makers
                .entry((row.good_id, row.buyer_site_id, row.unit_id))
                .or_default()
                .0
                .insert(row.supplier_site_id);
        }
    }
    let mut beside = 0;
    for way in &opening.logistics.supplier_routes {
        let key = (way.good_id, way.buyer_site_id, way.unit_id);
        if let Some(found) = makers.get_mut(&key) {
            if at_home(&way.supplier_site_id) {
                found.1.insert(way.supplier_site_id);
                beside += usize::from(!found.0.contains(&way.supplier_site_id));
            }
        }
    }
    let shops: BTreeSet<SiteId> = opening
        .sites
        .iter()
        .filter(|site| site.merchant.is_some())
        .map(|site| site.site_id)
        .collect();
    let (mut buyers, mut of_shops, mut full) = (BTreeMap::<GoodId, u64>::new(), 0, 0);
    for ((good, buyer, _), (rows, ways)) in &makers {
        assert!(rows.is_subset(ways), "a row has a way");
        assert!(!ways.contains(buyer), "nobody buys of itself");
        assert!(ways.len() <= 8.max(rows.len()), "{} ways", ways.len());
        *buyers.entry(*good).or_default() += 1;
        of_shops += u64::from(shops.contains(buyer));
        full += u64::from(ways.len() == 8);
    }
    let count = |rows: &BTreeMap<GoodId, u64>| rows.values().sum::<u64>();
    println!(
        "HOME-WAYS {} goods, {} buyers of a good, {of_shops} of them shops, {full} with eight makers, {beside} \
         ways beside the rows, {} supply ways in all, {} memberships of routes in pools",
        buyers.len(),
        count(&buyers),
        opening.logistics.supplier_routes.len(),
        opening.logistics.memberships.len(),
    );
    assert_eq!(
        buyers.len(),
        11,
        "materials, resources, food, consumer goods, cars and the six goods of one material"
    );
    assert!(of_shops > 1_700, "{of_shops} goods of shops");
    assert!(full * 100 > count(&buyers) * 95, "{full} have eight makers");
}

/// The most each workplace may take of each good and service, and what all of it costs at the prices its sellers post.
fn taken_from_sellers(
    opening: &EconomicOpening,
) -> BTreeMap<(SiteId, GoodId, UnitId), (i128, i128)> {
    let posted: BTreeMap<_, _> = opening
        .policies
        .offers
        .iter()
        .map(|row| {
            (
                (row.site_id, row.good_id, row.unit_id),
                row.unit_price.micro_units(),
            )
        })
        .collect();
    let mut taken: BTreeMap<_, (i128, i128)> = BTreeMap::new();
    let services = opening.policies.service_inputs.iter().map(|row| {
        let bought = (row.good_id, row.unit_id, row.maximum_purchase);
        (row.buyer_site_id, row.provider_site_id, bought)
    });
    let goods = opening.policies.replenishment.iter().map(|row| {
        let bought = (row.good_id, row.unit_id, row.maximum_purchase);
        (row.buyer_site_id, row.supplier_site_id, bought)
    });
    for (buyer, seller, (good, unit, most)) in services.chain(goods) {
        let row = taken.entry((buyer, good, unit)).or_default();
        row.0 += i128::from(most);
        row.1 += i128::from(most) * posted[&(seller, good, unit)];
    }
    taken
}

/// The regions abroad whose government keeps a debt book; every book's lenders are the place's own businesses.
fn regions_that_borrow(opening: &EconomicOpening) -> BTreeSet<EconomicLocation> {
    let terms = opening
        .market_clearing
        .as_ref()
        .and_then(|market| market.public_debt.as_ref())
        .expect("the game has public debt");
    let governments: BTreeMap<_, _> = opening
        .institutions
        .locations
        .iter()
        .map(|row| (row.account, row.location))
        .collect();
    let sites: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, (site.location, site.function)))
        .collect();
    let mut borrowing = BTreeSet::new();
    for borrower in &terms.borrowers {
        let at = governments[&AccountId::Public(borrower.account)];
        assert_ne!(borrower.lenders.len(), 0);
        for lender in &borrower.lenders {
            let (home, function) = sites[lender];
            assert_eq!(home, at, "a government borrows at home");
            assert_ne!(function, EconomicFunction::PublicProvisioning);
        }
        if matches!(at, EconomicLocation::Foreign(_)) {
            borrowing.insert(at);
        }
    }
    assert_eq!(
        terms.borrowers.len(),
        13,
        "the twelve regions and Wayne County"
    );
    borrowing
}

/// ADR471: a public workplace abroad opens asking its government for what its fees leave of its own costs: its pay,
/// its inputs at the prices of the sellers it buys from, and the wear of its machines. Each region's government
/// keeps a debt book and borrows from the region's own businesses alone.
#[test]
fn a_government_abroad_pays_its_own_prices_and_borrows_at_home() {
    let defines = game_defines();
    let policy = NationalGamePolicy::parse(std::str::from_utf8(&defines).expect("text"))
        .expect("the defines admit");
    let game = captured_from(&defines);
    let opening = game.opening();
    let price = |key: &str| {
        policy.commodities[key]
            .price
            .as_ref()
            .expect("a priced good")
            .opening
            .micro_units()
    };
    let taken = taken_from_sellers(opening);
    let employed: BTreeMap<_, _> = opening
        .staffing
        .iter()
        .flat_map(|pool| &pool.members)
        .map(|member| (member.member.member_id(), member.employed))
        .collect();
    let recipe = &policy.recipes[&EconomicFunction::PublicProvisioning];
    let (mut regions, mut saved, mut granted) = (BTreeSet::new(), 0, 0);
    for site in &opening.sites {
        if site.function != EconomicFunction::PublicProvisioning
            || !matches!(site.location, EconomicLocation::Foreign(_))
        {
            continue;
        }
        let pay: i128 = opening
            .employment
            .iter()
            .filter(|row| row.site_id == site.site_id)
            .map(|row| {
                i128::from(employed[&row.member_id])
                    * i128::from(policy.work_hours_per_person)
                    * row.compensation.wage_rate().micro_units()
            })
            .sum();
        let batches = i128::from(site.processes[0].planned_batches);
        let (mut own, mut countrys) = (0, 0);
        for (key, &a_batch) in &recipe.inputs {
            let good = &policy.commodities[key];
            let (units, paid) = taken[&(site.site_id, good.good_id, good.unit_id)];
            let needed = batches * i128::from(a_batch);
            own += (paid + units - 1) / units * needed;
            countrys += price(key) * needed;
        }
        let fees = batches * i128::from(recipe.output_units_per_batch) * price(&recipe.output);
        let grant: i128 = opening
            .institutions
            .public_allocations
            .iter()
            .filter(|row| row.recipient == AccountId::Site(site.site_id))
            .map(|row| row.amount_per_period.micro_units())
            .sum();
        let wear = grant + fees - pay - own;
        assert!(
            (0..=(pay + own) / 20).contains(&wear),
            "{}: {wear} of {} is left for wear",
            site.location,
            pay + own
        );
        regions.insert(site.location);
        saved += countrys - own;
        granted += grant;
    }
    assert_eq!(regions.len(), 12);
    assert!(
        saved * 2 > granted,
        "at the country's prices the grants would be half as large again and more"
    );
    assert_eq!(regions_that_borrow(opening), regions);
}

/// ADR471: businesses in Africa south of the Sahara pay their region's own rate on operating income, and every
/// other payer abroad the country's.
#[test]
fn a_region_with_a_tax_rate_of_its_own_pays_it() {
    let defines = game_defines();
    let policy = NationalGamePolicy::parse(std::str::from_utf8(&defines).expect("text"))
        .expect("the defines admit");
    let africa = ForeignCounterpart::SubSaharanAfrica;
    let own = policy.abroad_operating_income_tax_bps[&africa];
    let countrys = policy.financial.operating_income_tax_bps;
    assert_eq!(policy.abroad_operating_income_tax_bps.len(), 1);
    assert!(own > countrys);
    let game = captured_from(&defines);
    let opening = game.opening();
    let places: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (AccountId::Site(site.site_id), site.location))
        .collect();
    let mut rates: BTreeMap<_, BTreeSet<u16>> = BTreeMap::new();
    for row in &opening.institutions.taxes {
        if let Some(EconomicLocation::Foreign(region)) = places.get(&row.payer) {
            assert_eq!(row.basis, TaxBasis::PositiveOperatingIncome);
            rates.entry(*region).or_default().insert(row.rate_bps);
        }
    }
    assert_eq!(rates.len(), 12);
    for (region, rates) in rates {
        let expected = if region == africa { own } else { countrys };
        assert_eq!(rates, BTreeSet::from([expected]), "{region:?}");
    }
}

/// ADR403: the country's fund owes each dependency's working household a thirteenth of its yearly food aid and
/// pensions a period, less the fractions of a micro a person, and opens holding its reserve of what it owes.
/// Nobody lives in the Minor Outlying Islands, and no region abroad is paid.
#[test]
fn the_fund_owes_the_dependencies_their_food_aid_and_pensions() {
    let game = captured_game();
    let opening = game.opening();
    let households: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|household| (household.principal_id, household))
        .collect();
    let program = |key: &str| {
        opening
            .institutions
            .programs
            .iter()
            .find(|program| program.key.as_str() == key)
            .unwrap_or_else(|| panic!("the program {key}"))
    };
    let dollars = |key: &str| -> BTreeMap<&str, i128> {
        let program = program(key);
        assert_eq!(program.payer, national_economy::fund_account());
        assert_eq!(
            program.terms,
            PublicProgramTerms::PerPersonOwn { share_bps: 10_000 }
        );
        program
            .recipients
            .iter()
            .zip(&program.own_amounts)
            .map(|(id, own)| {
                let household = households[id];
                let EconomicLocation::Dependency(place) = household.location else {
                    panic!("{key} pays {}", household.location);
                };
                let year = own.micro_units() * i128::from(household.persons) * 13;
                (place.m49(), (year + 500_000) / 1_000_000)
            })
            .collect()
    };
    // Rounding a person's amount down to the micro loses at most 13 micros a person a year.
    for (key, expected) in [
        (
            "dependency_food_aid",
            [
                ("016", 11_739_000),
                ("316", 144_566_172),
                ("580", 34_812_000),
                ("630", 2_922_936_000),
                ("850", 64_867_548),
            ],
        ),
        (
            "dependency_pensions",
            [
                ("016", 84_000_000),
                ("316", 354_000_000),
                ("580", 55_000_000),
                ("630", 12_769_000_000),
                ("850", 440_000_000),
            ],
        ),
    ] {
        let paid = dollars(key);
        println!("{key}: {paid:?}");
        assert_eq!(paid.len(), expected.len());
        for (place, sum) in expected {
            assert!(
                (sum - 50..=sum).contains(&paid[place]),
                "{key} {place}: {}",
                paid[place]
            );
        }
    }
}

/// ADR395: under the setting a buyer in a dependency that takes a stored good from its own place can also order
/// it from three makers in the counties and one in every region abroad, a unit each, and asks no more in all.
#[test]
fn a_buyer_in_a_dependency_can_order_from_the_counties_and_the_regions() {
    #[derive(Default)]
    struct Ways {
        asked: u64,
        own: u64,
        counties: Vec<u64>,
        regions: BTreeMap<EconomicLocation, u64>,
    }
    let ways = |opening: &EconomicOpening| {
        let places: BTreeMap<SiteId, EconomicLocation> = opening
            .sites
            .iter()
            .map(|site| (site.site_id, site.location))
            .collect();
        let mut found: BTreeMap<_, Ways> = BTreeMap::new();
        for row in &opening.policies.replenishment {
            let at = places[&row.buyer_site_id];
            if !matches!(at, EconomicLocation::Dependency(_)) {
                continue;
            }
            let ways = found
                .entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default();
            ways.asked += row.maximum_purchase;
            match places[&row.supplier_site_id] {
                from if from == at => ways.own += row.maximum_purchase,
                EconomicLocation::County(_) => ways.counties.push(row.maximum_purchase),
                from @ EconomicLocation::Foreign(_) => {
                    *ways.regions.entry(from).or_default() += row.maximum_purchase;
                }
                other @ EconomicLocation::Dependency(_) => {
                    panic!("a dependency buys from {other:?}")
                }
            }
        }
        found
    };
    let with = ways(captured_with_adjustment(Adjustment::On).opening());
    let without = ways(captured_with_adjustment(Adjustment::Off).opening());
    let mut reached = 0;
    for (key, ways) in &with {
        let Some(before) = without.get(key).filter(|before| before.own > 0) else {
            continue;
        };
        assert_eq!(ways.asked, before.asked, "a buyer asks no more in all");
        assert!(before.counties.is_empty() && before.regions.is_empty());
        assert!(ways.counties.iter().all(|&units| units <= 2));
        assert!(
            ways.counties.len() <= 6,
            "three makers for each of two needs"
        );
        assert!(ways.regions.values().all(|&units| units <= 2));
        reached += usize::from(ways.counties.len() >= 3 && ways.regions.len() == 12);
    }
    assert!(
        reached > 100,
        "{reached} buyers of a good in the dependencies"
    );
}

/// The money of a compiled opening: every account's cash and every reserve.
fn compiled_money(compiled: &CompiledEconomicOpening) -> i128 {
    let CircuitAccounting::Monetary(economy) = &compiled.state.accounting else {
        panic!("the country is monetary");
    };
    economy
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units()
}

/// PER-370: under the setting the opening has machines on order. Each is the purchase of period 0 of a process
/// with an investment policy, paid at delivery with its advance on record; the same opening without the flag has
/// no order, and the advances move no money out of the opening's total.
#[test]
fn the_setting_opens_with_machines_on_order() {
    let adjusted = captured_with_adjustment(Adjustment::On);
    let with = adjusted.opening().compile().expect("the opening compiles");
    let mut quiet = adjusted.opening().clone();
    quiet
        .market_clearing
        .as_mut()
        .expect("the setting writes a market policy")
        .equipment_on_order_at_opening = false;
    let without = quiet
        .compile()
        .expect("the opening compiles without the flag");
    assert_eq!(without.state.orders.len(), 0, "no order without the flag");
    assert_eq!(
        compiled_money(&with),
        compiled_money(&without),
        "money is conserved"
    );
    let policies = &with
        .catalog
        .equipment_content()
        .expect("the country has machines")
        .investment_policies;
    let ids: BTreeSet<_> = policies
        .iter()
        .map(|policy| engine::equipment_purchase_order_id(0, policy.process_id))
        .collect();
    let CircuitAccounting::Monetary(economy) = &with.state.accounting else {
        panic!("the country is monetary");
    };
    let mut advance = 0_i128;
    for order in &with.state.orders {
        assert!(ids.contains(&order.order_id), "a purchase of period 0");
        assert_eq!((order.shipped, order.delivered), (0, 0));
        let record = economy
            .book
            .purchase(OutboundOrderId::Delivery(
                engine::equipment_advance_order_id(order.order_id),
            ))
            .map_or(0, |row| row.unit_price.micro_units());
        advance += record * i128::from(order.ordered);
    }
    let units: u64 = with.state.orders.iter().map(|order| order.ordered).sum();
    println!(
        "OPENING-ORDERS {} orders of {} buying processes for {units} machines; advances {} micro-dollars",
        with.state.orders.len(),
        policies.len(),
        advance
    );
    assert!(units > 0, "the opening has machines on order");
}

/// The wage terms and the member hours of a bench's state.
fn terms_and_hours(bench: &CountryBench) -> (&[EmploymentTerms], &[MemberLaborCapacityRow]) {
    match &bench.state().accounting {
        CircuitAccounting::Monetary(economy) => (&economy.employment, &economy.member_labor),
        CircuitAccounting::PhysicalControl => panic!("the country is monetary"),
    }
}

/// The members of every pool, counted.
fn members_of(pools: &[PoolMembers]) -> usize {
    pools.iter().map(|pool| pool.members.len()).sum()
}

/// PER-371: under the setting the opening itself holds the seekers' rows and the places. They are the rows the
/// bench makes in memory for the rebuilt country (the place's average wage where a pool pays none), in the
/// bench's order, so the bench finds nothing to add: 94,416 members against 23,283, under the engine's limit.
#[test]
fn the_setting_writes_the_seekers_the_bench_makes() {
    let ways = captured_as_the_setting_supplies();
    let adjusted = captured_with_adjustment(Adjustment::On);
    let (ways, adjusted) = (ways.opening(), adjusted.opening());
    let set = RuleSet::CountryMended(adjusted_parts());
    let wages = Scenario::TwelveTrades.wages();
    let bench =
        CountryBench::open_with(ways, set, wages).expect("the bench opens with its own rows");
    let own =
        CountryBench::open_with(adjusted, set, wages).expect("the bench opens on the opening");
    let added = country_seekers::seeker_rows(adjusted, own.places(), wages)
        .expect("the bench reads the opening's seekers");
    assert!(
        added.members.is_empty() && added.terms.is_empty() && added.hours.is_empty(),
        "the opening holds every seeker: the bench adds none"
    );
    assert!(own.places() == bench.places(), "the places are the bench's");
    assert!(
        adjusted.staffing_places().expect("the opening's places") == bench.places(),
        "the opening derives the places the bench runs"
    );
    assert!(
        own.members() == bench.members(),
        "the members are the bench's, in its order"
    );
    assert!(
        own.staffing() == bench.staffing(),
        "the pools are the bench's"
    );
    assert!(
        terms_and_hours(&own) == terms_and_hours(&bench),
        "the wage terms and the hours of period 1 are the bench's"
    );
    let without: usize = ways.staffing.iter().map(|pool| pool.members.len()).sum();
    let with: usize = adjusted
        .staffing
        .iter()
        .map(|pool| pool.members.len())
        .sum();
    println!("SEEKERS members without {without}, with {with}");
    assert_eq!((without, with), (48_698, 66_207));
    assert_eq!(members_of(own.members()), with);
    assert_eq!(
        adjusted.employment.len(),
        with,
        "a wage term for each member"
    );
    assert!(with <= MAX_STAFFING_MEMBERS, "under the engine's limit");
    // Each pool keeps its own members first, as the scenario gives them, and nothing else of the opening moves.
    for (seed, plain) in adjusted.staffing.iter().zip(&ways.staffing) {
        assert!(seed.pool == plain.pool && seed.workplace == plain.workplace);
        assert_eq!(seed.members[..plain.members.len()], plain.members[..]);
        assert!(seed.members[plain.members.len()..]
            .iter()
            .all(|member| member.employed == 0
                && member.reserve == 0
                && member.member.labor_force() == 0));
    }
    for (with, without) in adjusted.sites.iter().zip(&ways.sites) {
        assert_eq!(with, without, "the sites are the same");
    }
    assert_eq!(adjusted.sites.len(), ways.sites.len());
    assert!(
        adjusted.households == ways.households,
        "the households are the same"
    );
    assert!(
        adjusted
            .employment
            .windows(2)
            .all(|pair| pair[0].member_id < pair[1].member_id),
        "the wage terms stay in member order"
    );
}

/// PER-371: the country with the seekers in its opening builds its foundation: the graph takes a node for each
/// seeker and the staffing composition takes each member.
#[test]
fn the_opening_with_seekers_builds_its_foundation() {
    let started = Instant::now();
    let catalog = captured_with_adjustment(Adjustment::On);
    catalog
        .create_foundation(
            ReplaySessionId::try_from("adjusted-opening").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the adjusted country builds the foundation");
    println!("SEEKERS foundation built in {:?}", started.elapsed());
}

/// PER-371: with the setting written off, the opening asks for no rule and has the ways the scenario gives it.
#[test]
fn the_setting_written_off_asks_for_nothing() {
    let (plain, _census) = Scenario::TwelveTrades.captured();
    let off = captured_with_adjustment(Adjustment::Off);
    let (plain, off) = (plain.opening(), off.opening());
    assert!(
        off.market_clearing == plain.market_clearing,
        "no rule is asked for"
    );
    let clearing = off
        .market_clearing
        .as_ref()
        .expect("the rebuilt country clears by price");
    assert!(clearing.adjustments.is_empty() && !clearing.plans_from_spare_money);
    assert!(
        off.logistics.supplier_routes == plain.logistics.supplier_routes,
        "no supply way is added"
    );
    assert!(off.staffing == plain.staffing, "no member is added");
    assert!(off.employment == plain.employment, "no term is added");
}

/// The count of thirteen periods under the mend with some of the four rules of PER-379 beside the mend alone.
/// It asserts invariants only: no period refused, no account under zero (both in `count_closes`), money equal
/// at every close of both runs, and no band of the first closes missed with the rules that is passed without
/// them. It does not assert that the country holds.
fn count_parts_beside_the_mend(parts: Parts) {
    let without = count_closes(RuleSet::CountryMended(Parts::NONE), 13);
    let with = count_closes(RuleSet::CountryMended(parts), 13);
    for (name, run) in [("without", &without), ("with", &with)] {
        assert_eq!(run.len(), 13, "{name} the rules, thirteen closes");
        assert!(
            run.iter().all(|row| row.money == without[0].money),
            "{name} the rules, the money total of every close is equal"
        );
    }
    let (last_without, last_with) = (&without[12], &with[12]);
    println!(
        "COUNT CLOSE 13: people at work (thousands) without {} with {}; goods made without {} with {}; services made without {} with {}; purchase reserve without {} with {}; equipment units waiting unsent without {} with {}",
        first_periods::people(last_without.close.at_work),
        first_periods::people(last_with.close.at_work),
        money_circuit::bn(last_without.made.goods),
        money_circuit::bn(last_with.made.goods),
        money_circuit::bn(last_without.made.services),
        money_circuit::bn(last_with.made.services),
        money_circuit::bn(last_without.equipment.reserve),
        money_circuit::bn(last_with.equipment.reserve),
        last_without.equipment.waiting_units,
        last_with.equipment.waiting_units,
    );
    let closes = |run: Vec<CountedClose>| run.into_iter().map(|row| row.close).collect::<Vec<_>>();
    let missed_without = missed_first_period_bands(&closes(without));
    let missed_with = missed_first_period_bands(&closes(with));
    let new: Vec<&String> = missed_with
        .iter()
        .filter(|miss| !missed_without.contains(miss))
        .collect();
    assert!(
        new.is_empty(),
        "a band passed without the rules is missed with them: {new:?}"
    );
}

/// One run of the count under `COUNT_PARTS`, a list of the numbers of the rules asked for ("" for the mend
/// alone, "3" for the cash rule, "1,3" for two, "5" for equipment without the opening's ceiling,
/// "6" for equipment from realized surplus, "7" for public budgets that follow receipts, "8" for an advance on
/// equipment at the order, "9" for a budget for each need of a household, "10" for a fund for
/// equipment before the owners are paid, "11" for restocking that moves to a buyer's other makers, "12" for public accounts that spend their idle
/// cash), for `COUNT_PERIODS` periods (13 when absent). It asserts what
/// `count_closes` asserts and that the money total of every close is equal.
#[test]
#[ignore = "one run of the rebuilt country under the mend and the rules COUNT_PARTS names"]
fn the_mended_country_counts_the_parts_asked_for() {
    let named = std::env::var("COUNT_PARTS").unwrap_or_default();
    let mut parts = Parts::NONE;
    for number in named
        .split(',')
        .map(str::trim)
        .filter(|text| !text.is_empty())
    {
        parts = parts.and(match number {
            "1" => Parts::ANY_MAKER,
            "2" => Parts::PAID_AT_DELIVERY,
            "3" => Parts::FREE_CASH,
            "4" => Parts::FOLLOW_LABOUR,
            "5" => Parts::NO_CEILING,
            "6" => Parts::FROM_SURPLUS,
            "7" => Parts::BUDGETS_FOLLOW_RECEIPTS,
            "8" => Parts::EQUIPMENT_ADVANCE,
            "9" => Parts::NEED_BUDGET,
            "10" => Parts::EQUIPMENT_FUND,
            "11" => Parts::RESTOCK_MOVES,
            "12" => Parts::IDLE_PUBLIC_CASH,
            "13" => Parts::RESTART_SUPPLIERS,
            "14" => Parts::RESTART_UNOFFERED,
            "15" => Parts::OWNER_WAGES,
            "16" => Parts::ON_ORDER_AT_OPENING,
            "17" => Parts::PLAN_ROOM,
            "18" => Parts::PLAN_HELD_BACK,
            "19" => Parts::EQUIPMENT_AHEAD,
            "20" => Parts::SHARED_MARGIN,
            "21" => Parts::HOURS_WORKED,
            "22" => Parts::WORKPLACES_FIRST,
            "23" => Parts::EMPLOYERS_MOVE_PAY,
            "24" => Parts::GAP_IN_PARTS,
            "25" => Parts::RESTART_IN_PART,
            "26" => Parts::GRANTS_COVER_NEEDS,
            "27" => Parts::NO_PAYOUT_CAP,
            "28" => Parts::FUND_COUNTS_SAVINGS,
            "29" => Parts::WANT_BUDGET,
            "30" => Parts::UNIT_LIMIT,
            "31" => Parts::HANDS_PAY,
            other => panic!("COUNT_PARTS names {other}, which is not one of 1 to 31"),
        });
    }
    let periods = std::env::var("COUNT_PERIODS").map_or(13, |text| {
        text.parse::<u64>()
            .expect("COUNT_PERIODS is a whole number")
    });
    let run = count_closes(RuleSet::CountryMended(parts), periods);
    assert!(
        run.iter().all(|row| row.money == run[0].money),
        "the money total of every close is equal"
    );
}

/// The country's set with no flag of PER-370 or PER-379, eight periods: the figures the flags must leave as
/// they are. It asserts what `count_closes` asserts and that the money total of every close is equal.
#[test]
#[ignore = "eight periods of the rebuilt country under the country's set, no flag asked for"]
fn the_country_without_a_flag_counts_eight_periods() {
    let run = count_closes(RuleSet::Country, 8);
    assert!(
        run.iter().all(|row| row.money == run[0].money),
        "the money total of every close is equal"
    );
}

/// Any maker with stock fills an equipment order (PER-379), in a country whose processes have ways to three
/// makers, beside the mend in the country as the scenario gives it.
#[test]
#[ignore = "thirteen periods of the rebuilt country, twice: the mend alone and with equipment from any maker"]
fn equipment_from_any_maker_counts_thirteen_periods() {
    count_parts_beside_the_mend(Parts::ANY_MAKER);
}

/// The scenario's opening is the same with and without an `[equipment_ways]` table but for its supply ways:
/// the table adds ways for machines and changes no machine, no price and no buying policy.
#[test]
#[ignore = "compiles the rebuilt country twice: as the scenario gives it and with ways to three makers"]
fn equipment_ways_add_supply_ways_and_nothing_else() {
    let (plain, _census) = Scenario::TwelveTrades.captured();
    let (with, _census) = captured_with_ways(3);
    let (plain, with) = (plain.opening(), with.opening());
    let before: BTreeSet<_> = plain.logistics.supplier_routes.iter().collect();
    let after: BTreeSet<_> = with.logistics.supplier_routes.iter().collect();
    assert!(before.is_subset(&after), "no way of the scenario is lost");
    let added: Vec<_> = after.difference(&before).collect();
    assert!(!added.is_empty(), "the table adds ways");
    let machine = plain
        .commodity_labels
        .iter()
        .find(|row| row.key == "equipment")
        .expect("the opening names equipment");
    assert!(
        added
            .iter()
            .all(|way| way.good_id == machine.good_id && way.buyer_site_id != way.supplier_site_id),
        "every added way carries machines to another site"
    );
    let mut most = BTreeMap::<_, usize>::new();
    for way in after.iter().filter(|way| way.good_id == machine.good_id) {
        *most.entry(way.buyer_site_id).or_default() += 1;
    }
    assert!(
        most.values().all(|&ways| ways <= 3),
        "at most three makers a buyer"
    );
    assert!(
        plain.equipment_position == with.equipment_position,
        "the machines are the same"
    );
    assert!(
        plain.capacity == with.capacity,
        "their policies are the same"
    );
    // The aid mandates carry the digest of the scenario's text, which the table changes; no other policy does.
    let (before_policies, after_policies) = (&plain.policies, &with.policies);
    assert!(
        before_policies.offers == after_policies.offers
            && before_policies.replenishment == after_policies.replenishment
            && before_policies.service_inputs == after_policies.service_inputs
            && before_policies.service_connections == after_policies.service_connections
            && before_policies.household_purchases == after_policies.household_purchases
            && before_policies.company_payouts == after_policies.company_payouts,
        "the prices and the buying policies are the same"
    );
    assert!(plain.sites == with.sites, "the sites are the same");
    println!(
        "EQUIPMENT WAYS: {} ways as the scenario gives it, {} added; buyers with three makers {}",
        before.len(),
        added.len(),
        most.values().filter(|&&ways| ways == 3).count(),
    );
}

/// In the played country a process outside the counties has a way to the maker of machines of every region a route
/// reaches, and one in the counties to its nearest makers at home, so an order goes where the machines stand
/// (PER-388). One in the counties whose own maker is abroad has a way to no other region, and its policy keeps it to
/// that maker while the way is open (ADR466 R4).
#[test]
#[ignore = "compiles the played country once"]
fn a_buyer_of_machines_has_ways_to_every_region_or_to_its_nearest_makers_at_home() {
    let game = captured_game();
    let opening = game.opening();
    let machine = opening
        .commodity_labels
        .iter()
        .find(|row| row.key == "equipment")
        .expect("the opening names equipment");
    let place: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|site| (site.site_id, site.location))
        .collect();
    let mut ways = BTreeMap::<_, BTreeSet<_>>::new();
    for way in &opening.logistics.supplier_routes {
        if way.good_id == machine.good_id {
            ways.entry(way.buyer_site_id)
                .or_default()
                .insert(way.supplier_site_id);
        }
    }
    let abroad = |site: &SiteId| matches!(place[site], EconomicLocation::Foreign(_));
    let regions: BTreeSet<_> = ways
        .values()
        .flatten()
        .copied()
        .filter(|site| abroad(site))
        .collect();
    let CatalogCapacity::Rolling(RollingProcessSupply::Equipment(equipment)) = &opening.capacity
    else {
        panic!("the played country runs on machines");
    };
    let site_of: BTreeMap<_, _> = equipment
        .bindings
        .iter()
        .map(|row| (row.process_id, row.site_id))
        .collect();
    let own: BTreeMap<_, _> = equipment
        .investment_policies
        .iter()
        .map(|row| {
            (
                site_of[&row.process_id],
                (row.supplier_site_id, row.others_only_while_shut),
            )
        })
        .collect();
    assert_eq!(
        own.len(),
        equipment.investment_policies.len(),
        "a site has one process, so its ways are that process's"
    );
    let most = usize::from(national_economy::ADJUSTED_EQUIPMENT_MAKERS);
    let (mut at_home, mut kept, mut elsewhere) = (0_usize, 0_usize, 0_usize);
    for (buyer, makers) in &ways {
        assert!(!makers.contains(buyer), "no buyer is its own maker");
        if abroad(buyer) {
            elsewhere += 1;
            let others = regions.iter().filter(|&site| site != buyer).count();
            assert_eq!(
                makers.iter().filter(|site| abroad(site)).count(),
                others,
                "a buyer abroad reaches the maker of every region"
            );
            assert!(!own[buyer].1, "a buyer abroad is kept to no maker");
        } else if matches!(place[buyer], EconomicLocation::County(_)) {
            let (maker, others_only_while_shut) = own[buyer];
            assert_eq!(
                others_only_while_shut,
                abroad(&maker),
                "at home the buyers whose own maker is abroad are kept to it, and no other"
            );
            let far: Vec<_> = makers.iter().filter(|site| abroad(site)).collect();
            if others_only_while_shut {
                kept += 1;
                assert_eq!(far, [&maker], "it has a way to no other region");
                assert!(makers.len() > 1, "makers at home stand in for it");
            } else {
                at_home += 1;
                assert!(far.is_empty(), "a buyer dealt a maker at home buys at home");
            }
            assert!(makers.len() <= most);
        }
    }
    println!(
        "MACHINE WAYS: {} ways of {} in the opening; {at_home} buyers at home only, {kept} at home with a maker abroad, {elsewhere} abroad, {} regions with a maker",
        ways.values().map(BTreeSet::len).sum::<usize>(),
        opening.logistics.supplier_routes.len(),
        regions.len(),
    );
    assert!(at_home > 0 && kept > 0 && elsewhere > 0);
}

/// Equipment paid at delivery (PER-379) beside the mend.
#[test]
#[ignore = "thirteen periods of the rebuilt country, twice: the mend alone and with equipment paid at delivery"]
fn equipment_paid_at_delivery_counts_thirteen_periods() {
    count_parts_beside_the_mend(Parts::PAID_AT_DELIVERY);
}

/// The four rules of PER-379 together, in a country whose processes have ways to three makers, beside the mend.
#[test]
#[ignore = "thirteen periods of the rebuilt country, twice: the mend alone and with the four rules of PER-379"]
fn the_four_rules_count_thirteen_periods() {
    count_parts_beside_the_mend(
        Parts::ANY_MAKER
            .and(Parts::PAID_AT_DELIVERY)
            .and(Parts::FREE_CASH)
            .and(Parts::FOLLOW_LABOUR),
    );
}

/// Inputs follow the labour employed (PER-379) beside the mend.
#[test]
#[ignore = "thirteen periods of the rebuilt country, twice: the mend alone and with inputs that follow labour"]
fn inputs_that_follow_labour_count_thirteen_periods() {
    count_parts_beside_the_mend(Parts::FOLLOW_LABOUR);
}

/// The cash rule of PER-379 (an equipment order from the cash above the need of a period) beside the mend.
#[test]
#[ignore = "thirteen periods of the rebuilt country, twice: the mend alone and with equipment from free cash"]
fn equipment_from_free_cash_counts_thirteen_periods() {
    count_parts_beside_the_mend(Parts::FREE_CASH);
}

/// The bands the tables of the first closes miss, each printed.
fn missed_first_period_bands(closes: &[Close]) -> Vec<String> {
    let (first, second) = (&closes[0], &closes[1]);
    let mut misses: Vec<String> = Vec::new();
    for (trade, (used, offered)) in &first.private_use {
        println!(
            "{}",
            first_periods::band_line(
                &format!("1 day one, private {trade} use of the hours offered"),
                *used,
                *offered,
                DAY_ONE_USE_FLOOR_PPM,
                true
            )
        );
        if !first_periods::at_least(*used, *offered, DAY_ONE_USE_FLOOR_PPM) {
            misses.push(format!(
                "private {trade} uses {used} of {offered} hours offered"
            ));
        }
    }
    let (cut, offered) = first.money_cut_private_household_services;
    println!(
        "{}",
        first_periods::band_line(
            "2 first close, hours the Money limit cut at private household services",
            cut,
            offered,
            FIRST_CLOSE_MONEY_CEILING_PPM,
            false
        )
    );
    if !first_periods::at_most(cut, offered, FIRST_CLOSE_MONEY_CEILING_PPM) {
        misses.push(format!(
            "the Money limit cut {cut} of {offered} hours at the first close"
        ));
    }
    println!(
        "{}",
        first_periods::band_line(
            "3a people at work after period 2 over after period 1",
            second.at_work,
            first.at_work,
            SECOND_CLOSE_WORK_FLOOR_PPM,
            true
        )
    );
    if !first_periods::at_least(second.at_work, first.at_work, SECOND_CLOSE_WORK_FLOOR_PPM) {
        misses.push(format!(
            "{} at work after period 2 against {} after period 1",
            second.at_work, first.at_work
        ));
    }
    let (let_go, people) = second.public_provision;
    println!(
        "{}",
        first_periods::band_line(
            "3b public providers let go at the second close",
            let_go,
            people,
            SECOND_CLOSE_PUBLIC_LET_GO_CEILING_PPM,
            false
        )
    );
    if !first_periods::at_most(let_go, people, SECOND_CLOSE_PUBLIC_LET_GO_CEILING_PPM) {
        misses.push(format!(
            "public providers let go {let_go} of {people} people at the second close"
        ));
    }
    println!("{}", first_periods::short_line(first, "4 day one"));
    for (moment, above) in &first.above_by_moment {
        println!("FIRST-PERIODS BAND 4 day one, moment {moment}: paid above posted prices {above} micros");
    }
    let (above, bought) = (
        u128::try_from(first.above_posted)
            .expect("a short market is never paid below its posted price"),
        u128::try_from(first.bought).expect("the households' buying is a net outflow"),
    );
    println!(
        "{}",
        first_periods::band_line(
            "4 day one, short markets paid above posted prices of what households bought",
            above,
            bought,
            DAY_ONE_SHORT_CEILING_PPM,
            false
        )
    );
    if !first_periods::at_most(above, bought, DAY_ONE_SHORT_CEILING_PPM) {
        misses.push(format!(
            "short markets were paid {above} micros above posted prices of {bought} micros bought"
        ));
    }
    for miss in &misses {
        println!("FIRST-PERIODS BAND MISSED: {miss}");
    }
    misses
}

/// Counts and tries shared custom on the rebuilt country (Task 1 of the shared custom plan): rows, markets,
/// orders and hours the dealing of C2 and C3 gives, and period 1's services moved two ways. It asserts only
/// that it ran. `SHARED_CUSTOM_PRINT` names the file the print is also written to; nothing is written
/// without it.
#[test]
#[ignore = "counts and tries shared custom on the rebuilt country"]
fn count_and_try_shared_custom() {
    let started = Instant::now();
    // The count reads the country as the defines alone give it (one row a product), not with its side file.
    let catalog = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_catalog_input_for(TWELVE_TRADES_DEFINES)
            .expect("the twelve-trade defines parse"),
        campaign(),
    )
    .expect("the national campaign");
    let opening = catalog.opening();
    let compiled = opening
        .compile()
        .expect("the twelve-trade opening compiles");
    let text = std::str::from_utf8(TWELVE_TRADES_DEFINES).expect("the defines are text");
    let policy = NationalGamePolicy::parse(text).expect("the defines admit");
    let print = shared_custom_count::count_and_try(opening, &compiled, &policy, started)
        .unwrap_or_else(|error| panic!("the count is refused: {error}"));
    println!("{print}");
    if let Ok(target) = std::env::var("SHARED_CUSTOM_PRINT") {
        let target = Path::new(&target);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent).expect("the print's folder");
        }
        std::fs::write(target, format!("{print}\n")).expect("the print is written");
    }
    assert!(!print.is_empty(), "the count ran");
}

/// The rebuilt country compiled with the switch alone (Task 12's opening), once for the tests of the dealing.
fn dealt_country() -> &'static (CapturedEconomicCatalog, CompiledEconomicOpening) {
    static COUNTRY: OnceLock<(CapturedEconomicCatalog, CompiledEconomicOpening)> = OnceLock::new();
    COUNTRY.get_or_init(|| {
        let catalog =
            CapturedEconomicCatalog::capture_national_campaign(shared_only_input(), campaign())
                .expect("the national campaign");
        let compiled = catalog
            .opening()
            .compile()
            .expect("the dealt country compiles");
        (catalog, compiled)
    })
}

/// The products of public provision, by their key: the ones whose households keep one row.
fn public_products(opening: &EconomicOpening) -> BTreeSet<(GoodId, UnitId)> {
    opening
        .commodity_labels
        .iter()
        .filter(|label| label.key == "public_provision")
        .map(|label| (label.good_id, label.unit_id))
        .collect()
}

/// Task 12: every account of the country that is not carved holds every seller of its place; each key's weights
/// sum to 1,000,000,000,000; rows are written in seller order; the counts are printed beside Task 1's (83,759
/// purchase rows, 85,848 connections).
#[test]
fn the_rebuilt_country_deals_every_account_the_sellers_of_its_place() {
    let (catalog, compiled) = dealt_country();
    let opening = catalog.opening();
    let counts = shared_custom_rows::counts(opening);
    println!("SHARED-CUSTOM counts {counts:?} (Task 1 counted 83,759 purchase rows and 85,848 connections)");
    assert!(
        counts.keys_of_several_rows > 0,
        "no key holds several sellers"
    );
    assert!(counts.share_rows >= 2 * counts.keys_of_several_rows);
    let labels: BTreeMap<_, _> = opening
        .commodity_labels
        .iter()
        .map(|label| ((label.good_id, label.unit_id), label.key.clone()))
        .collect();
    let reading = shared_custom_rows::read(opening, compiled, &public_products(opening), &labels);
    println!(
        "SHARED-CUSTOM second rows (C3) {}; accounts of one row in a place of several {}; account-keys in a place with no seller {}; sellers with a reach {}, of them holding no row {}",
        reading.second_rows,
        reading.one_row_in_a_place_of_several,
        reading.sellerless,
        reading.expected,
        reading.dropped.len()
    );
    let mut by_product = BTreeMap::<&str, usize>::new();
    for (_, product, _) in &reading.dropped {
        *by_product.entry(product.as_str()).or_default() += 1;
    }
    println!("SHARED-CUSTOM sellers holding no row, by product: {by_product:?}");
    for (place, product, seller) in reading.dropped.iter().take(12) {
        println!("SHARED-CUSTOM dropped {place} {product} {seller}");
    }
    assert_eq!(reading.bad_weights, Vec::<String>::new());
    assert_eq!(reading.unlike, Vec::<String>::new());
    assert_eq!(reading.unsorted, 0);
}

/// Task 12, review focus 4: the opening reach the compiler writes is the engine's own period 1 figure.
#[test]
fn the_opening_reach_is_the_engine_s() {
    let (catalog, compiled) = dealt_country();
    let opening = catalog.opening();
    let differing = shared_custom_rows::reach_differences(opening, compiled);
    let rows = opening
        .market_clearing
        .as_ref()
        .map_or(0, |clearing| clearing.seller_reaches.len());
    assert!(rows > 0, "the country holds no reach row");
    assert_eq!(
        differing.len(),
        0,
        "{:?}",
        &differing[..differing.len().min(10)]
    );
}

/// Task 12: the defines alone, with no side file, deal no shared custom: one row a key, no share or reach row.
#[test]
fn without_the_side_file_every_account_holds_one_seller_a_product() {
    let catalog = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_catalog_input_for(TWELVE_TRADES_DEFINES)
            .expect("the twelve-trade defines parse"),
        campaign(),
    )
    .expect("the national campaign");
    let opening = catalog.opening();
    let counts = shared_custom_rows::counts(opening);
    assert_eq!(counts.keys_of_several_rows, 0);
    assert_eq!((counts.share_rows, counts.reach_rows), (0, 0));
    println!("SHARED-CUSTOM without the side file: {counts:?}");
}

/// The place of a location as the side file's table names it: the geoid of a county, the key of a region abroad,
/// the code of a dependency.
fn place_label(location: &str) -> String {
    location
        .split_once(':')
        .map_or(location, |(_, name)| name)
        .to_owned()
}

/// A table of day-one demand made up from the opening itself, for the compiler's tests (Task 13): a service is the
/// engine's reach of the place's sellers, times 9/10 for a place of even rank by key and 11/10 for an odd one; food
/// and materials the place's accounts' need units; consumer goods a fifth of their want units; the rest 0.
fn made_up_table(opening: &EconomicOpening, compiled: &CompiledEconomicOpening) -> String {
    let keys: BTreeMap<(GoodId, UnitId), String> = opening
        .commodity_labels
        .iter()
        .map(|label| ((label.good_id, label.unit_id), label.key.clone()))
        .collect();
    let places: BTreeSet<_> = opening.households.iter().map(|h| h.location).collect();
    let rank: BTreeMap<_, usize> = places.iter().enumerate().map(|(i, p)| (*p, i)).collect();
    let place_of: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|h| (h.principal_id, h.location))
        .collect();
    let mut units = BTreeMap::<(_, String), u64>::new();
    for ((product, place), reach) in shared_custom_rows::reach_by_place(opening, compiled) {
        let Some(key) = keys
            .get(&product)
            .filter(|key| key.as_str() != "public_provision")
        else {
            continue;
        };
        let scaled = if rank.get(&place).is_some_and(|rank| rank % 2 == 0) {
            reach * 9 / 10
        } else {
            reach * 11 / 10
        };
        *units.entry((place, key.clone())).or_default() += scaled;
    }
    let mut needs = BTreeMap::<(FinalDemandPrincipalId, GoodId, UnitId), u64>::new();
    for row in &opening.policies.household_purchases {
        needs
            .entry((row.principal_id, row.good_id, row.unit_id))
            .or_insert(row.target_closing_stock);
    }
    for ((principal, good, unit), need) in needs {
        let (Some(&place), Some(key)) = (place_of.get(&principal), keys.get(&(good, unit))) else {
            continue;
        };
        if key == "food" || key == "materials" {
            *units.entry((place, key.clone())).or_default() += need;
        }
    }
    let cohorts: BTreeMap<_, _> = opening
        .households
        .iter()
        .map(|h| {
            (
                h.principal_id,
                engine::HouseholdCohort {
                    kind: h.kind,
                    principal_id: h.principal_id,
                    households: h.households,
                    persons: h.persons,
                },
            )
        })
        .collect();
    for want in opening
        .market_clearing
        .iter()
        .flat_map(|clearing| &clearing.household_wants)
    {
        let (Some(&place), Some(cohort)) = (
            place_of.get(&want.principal_id),
            cohorts.get(&want.principal_id),
        ) else {
            continue;
        };
        if keys.get(&(want.good_id, want.unit_id)).map(String::as_str) == Some("consumer_goods") {
            let quantity = want.quantity(cohort).expect("the want counts");
            *units
                .entry((place, "consumer_goods".to_owned()))
                .or_default() += quantity / 5;
        }
    }
    let mut table = String::from("room_ppm = 3000\ncountry_pace = true\n");
    for place in &places {
        for product in national_economy::DEMAND_PRODUCTS {
            let figure = units
                .get(&(*place, (*product).to_owned()))
                .copied()
                .unwrap_or(0);
            let _ = write!(
                table,
                "[[opening_custom.demand]]\nplace = \"{}\"\nproduct = \"{product}\"\nunits = {figure}\n",
                place_label(&place.to_string())
            );
        }
    }
    table
}

/// The rebuilt country read with its side file and a table of day-one demand after it.
fn with_table(table: &str) -> Result<CapturedEconomicCatalog, String> {
    let mut text = joined_with(SHARED_ONLY_SIDE);
    text.push(b'\n');
    text.extend_from_slice(table.as_bytes());
    let input = economic_catalog::national_catalog_input_for(&text)
        .map_err(|error| format!("the text is refused: {error:?}"))?;
    CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .map_err(|error| format!("{error:?}"))
}

/// The trades' recipe ids run from 1 to this; a template above it is a paced site's own.
const TRADES: u16 = 19;

/// Task 13: the country compiled with a table made up from its own opening. The opening compiles and validates,
/// every key's weights sum to 1,000,000,000,000, every reach row equals the engine's `seller_reach` (at the
/// site's own units), and the rows by product are printed, inside the engine's bounds.
#[test]
fn a_made_up_table_compiles() {
    let (base, compiled) = dealt_country();
    let table = made_up_table(base.opening(), compiled);
    let catalog =
        with_table(&table).unwrap_or_else(|error| panic!("the table is refused: {error}"));
    let opening = catalog.opening();
    let paced = opening
        .compile()
        .expect("the opening with a table compiles and validates");
    let counts = shared_custom_rows::counts(opening);
    println!("PACE counts {counts:?}");
    println!(
        "PACE templates {} against the country's {}",
        opening.recipes.len(),
        base.opening().recipes.len()
    );
    assert!(
        opening.recipes.len() > base.opening().recipes.len(),
        "no site was paced"
    );
    let labels: BTreeMap<_, _> = opening
        .commodity_labels
        .iter()
        .map(|label| ((label.good_id, label.unit_id), label.key.clone()))
        .collect();
    let mut by_product = BTreeMap::<&str, usize>::new();
    for row in &opening.policies.household_purchases {
        if let Some(key) = labels.get(&(row.good_id, row.unit_id)) {
            *by_product.entry(key.as_str()).or_default() += 1;
        }
    }
    println!("PACE purchase rows by product {by_product:?}");
    let mut connections = BTreeMap::<&str, usize>::new();
    for row in &opening.policies.service_connections {
        if let Some(key) = labels.get(&(row.good_id, row.unit_id)) {
            *connections.entry(key.as_str()).or_default() += 1;
        }
    }
    println!("PACE service connections by product {connections:?}");
    let reading = shared_custom_rows::read(opening, &paced, &public_products(opening), &labels);
    assert_eq!(reading.bad_weights, Vec::<String>::new());
    assert_eq!(reading.unsorted, 0);
    let differing = shared_custom_rows::reach_differences(opening, &paced);
    assert_eq!(
        differing.len(),
        0,
        "{:?}",
        &differing[..differing.len().min(10)]
    );
    // A region abroad and a dependency are paced from their own rows: their sites carry a template of their own,
    // one the twelve trades' (ids 1 to 12) do not hold.
    let paced_places: BTreeSet<String> = opening
        .sites
        .iter()
        .filter(|site| {
            site.processes
                .iter()
                .any(|process| process.recipe.0 > TRADES)
        })
        .map(|site| economy_health::scope(&site.location.to_string()).to_owned())
        .collect();
    println!("PACE scopes with a paced site {paced_places:?}");
    assert_eq!(
        paced_places,
        BTreeSet::from([
            "dependency".to_owned(),
            "domestic".to_owned(),
            "foreign".to_owned()
        ])
    );
}

/// Task 13, step 1: with `country_pace = false` the country's utility, business services and leisure have no pace
/// there: no site of the domestic counties holds a template above the twelve trades', and the prices they post are
/// those of the country compiled without the table. A region abroad and a dependency stay paced.
#[test]
fn without_the_country_switch_the_country_s_three_services_keep_their_units_and_prices() {
    let (base, compiled) = dealt_country();
    let table = made_up_table(base.opening(), compiled)
        .replace("country_pace = true", "country_pace = false");
    let catalog =
        with_table(&table).unwrap_or_else(|error| panic!("the table is refused: {error}"));
    let opening = catalog.opening();
    let labels: BTreeMap<_, _> = opening
        .commodity_labels
        .iter()
        .map(|label| ((label.good_id, label.unit_id), label.key.clone()))
        .collect();
    let three = ["utility", "business_services", "leisure"];
    let domestic: BTreeSet<_> = opening
        .sites
        .iter()
        .filter(|site| economy_health::scope(&site.location.to_string()) == "domestic")
        .map(|site| site.site_id)
        .collect();
    let paced_domestic = opening
        .sites
        .iter()
        .filter(|site| domestic.contains(&site.site_id))
        .filter(|site| {
            site.processes
                .iter()
                .any(|process| process.recipe.0 > TRADES)
        })
        .count();
    let offers = |opening: &EconomicOpening| -> BTreeMap<_, _> {
        opening
            .policies
            .offers
            .iter()
            .filter(|offer| domestic.contains(&offer.site_id))
            .filter(|offer| {
                labels
                    .get(&(offer.good_id, offer.unit_id))
                    .is_some_and(|key| three.contains(&key.as_str()))
            })
            .map(|offer| ((offer.site_id, offer.good_id, offer.unit_id), offer.clone()))
            .collect()
    };
    let (with, without) = (offers(opening), offers(base.opening()));
    println!(
        "PACE country switch off: {} offers of the three services in the counties, {paced_domestic} paced county sites",
        with.len()
    );
    assert!(!with.is_empty(), "no county posts the three services");
    assert_eq!(with, without);
    // Only housing and household services are paced in the counties (a state's pace); the three services' sites
    // hold the country's template.
    for site in opening
        .sites
        .iter()
        .filter(|site| domestic.contains(&site.site_id))
    {
        let makes_three = opening.policies.offers.iter().any(|offer| {
            offer.site_id == site.site_id
                && labels
                    .get(&(offer.good_id, offer.unit_id))
                    .is_some_and(|key| three.contains(&key.as_str()))
        });
        if makes_three {
            assert!(
                site.processes
                    .iter()
                    .all(|process| process.recipe.0 <= TRADES),
                "a county site of the three services is paced: {:?}",
                site.site_id
            );
        }
    }
}

/// Task 13: a table the opening does not match is refused by the compiler: a place it does not hold, a pair missing.
#[test]
fn a_table_that_does_not_fit_the_opening_is_refused() {
    let head = "room_ppm = 3000\ncountry_pace = true\n[[opening_custom.demand]]\n";
    let unknown = format!("{head}place = \"nowhere\"\nproduct = \"food\"\nunits = 1\n");
    let missing = format!("{head}place = \"26163\"\nproduct = \"food\"\nunits = 1\n");
    for table in [unknown, missing] {
        let error = with_table(&table).expect_err("the table is refused");
        println!("PACE refused: {error}");
        assert!(error.contains("Policy"), "{error}");
    }
}

/// The rebuilt country read with the switch alone (no demand row): Task 12's opening as Task 13 compiles it. The foundation digest covers the compiled opening and its state; the catalog digest covers the
/// sources. Both were taken at the commit before Task 13 (81d4f9323) and held at the commit after it; Task 14 writes
/// the table and may move the foundation's once. Stage 5's Task 14p moved both once, with the defines the builder
/// wrote again (the side file `SHARED_ONLY_SIDE` joins them).
/// Commit 9be7b61d5 (a county relief session takes one hour in the rebuilt defines, PER-371) moved both once more;
/// the digests are those of the commit just after it. Commit b42e7af22 (City PD opens holding the State's tree,
/// ADR344 R3) then moved the foundation's alone.
/// The organization terms in `[organizer.organization]` (PER-401) then moved both.
/// Agitation's terms in `[organizer.agitation]` (PER-56) then moved both.
/// The detention act's terms in `[city_pd]` (PER-385) then moved both.
/// The doctrine tree's section `[organizer.doctrine]` (PER-403, #1210) then moved both.
/// Three merges then moved both by design without re-pinning them (PER-420): the slices with the flat
/// dues deleted (ADR348, #1232, fd034571e), the members' contact terms in the rebuilt defines (ADR363,
/// #1244, fe8f0875d), and `[state_police]` and `[federal_force]` (ADR347, PER-411, #1231, 09215e26b).
/// The county's election terms in the rebuilt defines (ADR364, cf1092aa5), merged with those, then moved
/// both. Each trade's class life (ADR371), merged with those, moved both again. The labels of the county's
/// workplaces, written in words (PER-366), then moved both, and so did the name of its households' own business.
/// The stored graph then wrote each name once (ADR467), which moved the foundation's alone.
/// What our members and the aid partners say of themselves, written in plain words (PER-372), then moved both. With the
/// old words put back in `national_economy/organizer.rs`, both hold.
/// Budgets of public workplaces abroad at their own region's prices (ADR471 G1) then moved the foundation's alone.
/// The Minor Outlying Islands, whose residents nobody has counted, opening with nobody (ADR473) then moved both.
/// Offices, care and leisure taking their fuel through the power supplier (ADR510) then moved both.
/// The company's cost of money replaces its old portfolio settings (ADR421), which moves both digests.
/// The new ages of machines at the largest businesses change the foundation too (D261225-machine-ages).
/// The national fund's grants, paid to each place's own account and no longer to its workplaces (ADR331 G9, commit
/// efc6fe3e4), then moved the foundation's alone. The fund's 345 rows to workplaces became 114 rows to places, and
/// each workplace is still owed what it was. The first grant opens at its place, so the fund opens with exactly that
/// much less and each of the 114 places with exactly its grant more. The other 342 balances and the public money of
/// all 457 accounts together are the same to the micro, and so is every other part of the opening. Commit e940736b7,
/// just before, still gives the digest that stood here.
/// The hours that City PD's office pays its first crew, kept with City PD's books
/// (D261229-police-are-paid-for-their-offices-first-crew), then moved both. The opening itself, read part by part, is
/// the same to the byte. City PD's terms gain that one count, and with it their own digest.
/// What a federal or state office hands back, going to its government
/// (D261230-what-an-office-hands-back-goes-to-its-government), then moved the foundation's alone. The 316 federal
/// offices at home are held by the national fund, and 327 of the 328 state offices by their state's places. The other
/// one is the District of Columbia's, which has one place. Each office is still held whole and for the same sum, and
/// every other part of the opening is the same to the byte.
/// People who live in one region and work in another, and one set of books for each region (ADR550), then moved both.
/// The offices' counts just above are of the world before it, with 316 places. On the joined line the same tree without
/// the two rulings about the offices still gives the commutes' own values, ec80b0fa... and 71236ca4..., so the first
/// crew's hours and what the offices hand back account for all that these two moved by.
/// Each region's own published births, deaths and ages (ADR475) then moved both. Both openings were written out and
/// compared line by line. The state differs in the country's rates, in the 17 rates of the regions abroad and US
/// territories, and in the ages of those 17 populations. The catalog differs in the adults who share the unpaid work of
/// those 17, and in the ids of the two aid mandates, which are made from the settings file's hash, so the two change
/// places. Nothing else moved: staffing is the same to the byte. The commit before still gives the digests that
/// stood here in its own branch.
/// On the joined line these ages and rates came in together with the homes that can be lost (ADR431, ADR432). Both
/// openings were written out again and compared part by part. The money, the places, the people at work, the machines,
/// the goods and who owns what are the same to the byte. What moved is what the paragraph above names, and two parts
/// that hold nothing yet: the hours a household without a home loses, 0 for each of the 1,143 household groups, and an
/// empty record of who came to look for work and who left it. The line without the two still gives 6f66cb6c... and
/// 43efab54....
/// Copper and then chips as trades of their own (D261229-copper-is-a-trade-of-its-own,
/// D261229-chips-are-a-trade-of-their-own), and iron, steel, cars, lithium and cobalt beside them
/// (D261230-iron-steel-and-car-plants-stand-apart, D261230-lithium-and-cobalt-stand-apart), then moved both.
/// Who buys from whom at the opening (D261231-orders-follow-what-a-workplace-asks) then moved the foundation alone.
const DEALT_OPENING_CATALOG_DIGEST: &str =
    "ca81ec8dd69991727d683eb71178b0286761b37a583296be1179d45590ee7d15";
const DEALT_OPENING_FOUNDATION_DIGEST: &str =
    "867252054e8c5ebe13f0180a2b5adbc3386a74b0328deb4e75cb6a1142493dd6";

/// Task 13, step 1: a side file with no demand row compiles every byte of Task 12's opening, catalog and state.
#[test]
fn a_side_file_with_no_demand_row_keeps_every_byte_of_the_dealt_opening() {
    let (dealt, _compiled) = dealt_country();
    let catalog =
        CapturedEconomicCatalog::capture_national_campaign(shared_only_input(), campaign())
            .expect("the national campaign");
    assert_eq!(catalog.digest(), dealt.digest());
    let catalog_digest_bytes = catalog.digest();
    let foundation = catalog
        .create_foundation(
            ReplaySessionId::try_from("dealt-opening-bytes")
                .expect("the fixture value fits the target range"),
            ReplaySeed::new(319),
        )
        .expect("the dealt country builds the foundation");
    let hex = |bytes: [u8; 32]| {
        let mut text = String::new();
        for byte in bytes {
            write!(text, "{byte:02x}").expect("a string takes text");
        }
        text
    };
    let (catalog_digest, foundation_digest) = (hex(catalog_digest_bytes), hex(foundation.digest()));
    println!("DEALT catalog {catalog_digest} foundation {foundation_digest}");
    assert_eq!(catalog_digest, DEALT_OPENING_CATALOG_DIGEST);
    assert_eq!(foundation_digest, DEALT_OPENING_FOUNDATION_DIGEST);
}

/// The local name of a household's subject key: the name a cash row gives it.
fn household_name(subject: &StableElementKey) -> String {
    match subject {
        StableElementKey::Node { local_name, .. } => local_name.clone(),
        other => panic!("a household's subject is a node: {other:?}"),
    }
}

/// A side file's cash table as text, one inline row to a household of the opening: written as an array of inline
/// tables so that the whole table stays inside the policy text's own bound (1,048,576 bytes for the defines and the
/// side file together).
fn cash_table(opening: &EconomicOpening, rows: &BTreeMap<String, u64>) -> String {
    let mut table = String::from("cash = [\n");
    for household in &opening.households {
        let name = household_name(&household.subject);
        let micros = rows
            .get(&name)
            .copied()
            .unwrap_or_else(|| u64::try_from(household.opening_cash.micro_units()).expect("cash"));
        let _ = writeln!(table, "{{household=\"{name}\",micros={micros}}},");
    }
    table.push_str("]\n");
    table
}

/// A parent, its aid child and the support claimant of one place (Wayne's), by the local name of their subjects.
fn three_of_wayne(opening: &EconomicOpening) -> (String, String, String) {
    use babylon_persistence::national_household_allocation::HouseholdBudgetKey;
    let child = opening
        .households
        .iter()
        .find(|h| household_name(&h.subject) == "wayne-aid-recipient")
        .expect("the aid recipient of Wayne");
    let parent_principal =
        national_economy::household_principal(child.location, HouseholdBudgetKey::NoEarnerNonowner);
    let parent = opening
        .households
        .iter()
        .find(|h| h.principal_id == parent_principal)
        .expect("the aid child's parent");
    let claimant = opening
        .households
        .iter()
        .find(|h| household_name(&h.subject) == "wayne-household-support-claimants")
        .expect("the support claimant");
    assert!(parent.location == child.location && child.location == claimant.location);
    (
        household_name(&parent.subject),
        household_name(&child.subject),
        household_name(&claimant.subject),
    )
}

/// Task 20: a cash row for every household that gives each its own money changes nothing, and rows for a parent, its
/// aid child and the claimant give those three their money and move nothing else.
#[test]
fn a_cash_row_sets_what_a_household_opens_with_and_moves_nothing_else() {
    let (base, _compiled) = dealt_country();
    let base = base.opening();
    let (parent, child, claimant) = three_of_wayne(base);
    println!(
        "CASH three households of Wayne: parent {parent}, aid child {child}, claimant {claimant}"
    );
    let text = cash_table(base, &BTreeMap::new());
    let mut joined = joined_with(SHARED_ONLY_SIDE);
    joined.extend_from_slice(text.as_bytes());
    println!(
        "CASH {} households, a table of {} bytes, the policy reads {:?}",
        base.households.len(),
        text.len(),
        NationalGamePolicy::parse(std::str::from_utf8(&joined).expect("text")).err()
    );
    let same = with_table(&text).expect("rows of their own cash admit");
    // The aid mandates' ids are taken from the source bytes, which differ with any text appended; nothing else may.
    let mut unchanged = base.clone();
    unchanged
        .policies
        .aid_mandates
        .clone_from(&same.opening().policies.aid_mandates);
    assert!(
        same.opening() == &unchanged,
        "rows of each household's own cash moved the opening"
    );
    let given: BTreeMap<String, u64> = [
        (parent.clone(), 111),
        (child.clone(), 222),
        (claimant.clone(), 333),
    ]
    .into();
    let set = with_table(&cash_table(base, &given)).expect("rows admit");
    let mut expected = base.clone();
    expected
        .policies
        .aid_mandates
        .clone_from(&set.opening().policies.aid_mandates);
    for household in &mut expected.households {
        if let Some(micros) = given.get(&household_name(&household.subject)) {
            household.opening_cash = Currency::from_micro_units(i128::from(*micros));
        }
    }
    assert!(
        set.opening() == &expected,
        "more than the three households' money moved"
    );
}

/// What an ordinary period's budget pays its households in support moves from the place's budget to them, and nothing
/// is added: the country opens with the same money. A budget that holds less than that is refused.
#[test]
fn support_a_household_opens_with_is_its_budget_s() {
    let (base, _compiled) = dealt_country();
    let base = base.opening();
    let (parent, _child, _claimant) = three_of_wayne(base);
    let whole = cash_table(base, &BTreeMap::new());
    let with_support = |micros: u64| {
        let row = whole
            .lines()
            .find(|line| line.contains(&format!("\"{parent}\"")))
            .expect("the parent's row");
        let given = row.replace("},", &format!(",support={micros}}},"));
        with_table(&whole.replacen(row, &given, 1))
    };
    let set = with_support(1_000).expect("the support admits");
    let held = |opening: &EconomicOpening| {
        let homes: BTreeMap<_, _> = opening
            .households
            .iter()
            .map(|h| (household_name(&h.subject), h.opening_cash.micro_units()))
            .collect();
        let budgets: BTreeMap<_, _> = opening
            .institutional_cash
            .iter()
            .map(|row| (row.id, row.cash.micro_units()))
            .collect();
        (homes, budgets)
    };
    let ((homes, budgets), (homes_set, budgets_set)) = (held(base), held(set.opening()));
    assert_eq!(homes_set[&parent], homes[&parent] + 1_000);
    let less: Vec<i128> = budgets
        .iter()
        .map(|(account, cash)| cash - budgets_set[account])
        .filter(|moved| *moved != 0)
        .collect();
    assert_eq!(less, [1_000], "one budget holds what the household does");
    let moved = homes
        .iter()
        .filter(|(name, cash)| homes_set[*name] != **cash);
    assert_eq!(moved.count(), 1, "one household holds more");
    let error =
        with_support(i64::MAX.unsigned_abs()).expect_err("more than the budget holds is refused");
    assert!(error.contains("SupportOverBudget"), "{error}");
}

/// Task 20: a household with no row, a row for no household and a name twice are each refused by name.
#[test]
fn a_cash_table_that_does_not_fit_the_opening_is_refused_by_name() {
    let (base, _compiled) = dealt_country();
    let base = base.opening();
    let (parent, _child, _claimant) = three_of_wayne(base);
    let whole = cash_table(base, &BTreeMap::new());
    let row = |name: &str| format!("{{household=\"{name}\",micros=1}},\n");
    // The table with the parent's row taken out, with a stranger's row put in, and with the parent's name twice.
    let parent_row = format!("\"{parent}\"");
    let skipped = whole
        .lines()
        .filter(|line| !line.contains(&parent_row))
        .collect::<Vec<_>>()
        .join("\n")
        + "\n";
    let close = |table: &str, extra: &str| table.replacen("]\n", &format!("{extra}]\n"), 1);
    let error = with_table(&skipped).expect_err("a household with no row is refused");
    println!("CASH refused: {error}");
    assert!(
        error.contains("MissingCash") && error.contains(&parent),
        "{error}"
    );
    let stranger = close(&whole, &row("nobody-at-all"));
    let error = with_table(&stranger).expect_err("a row for no household is refused");
    println!("CASH refused: {error}");
    assert!(
        error.contains("UnknownCashHousehold") && error.contains("nobody-at-all"),
        "{error}"
    );
    let twice = close(&whole, &row(&parent));
    let error = with_table(&twice).expect_err("a name twice is refused");
    println!("CASH refused: {error}");
    assert!(error.contains("NationalGamePolicy"), "{error}");
    let mut text = joined_with(SHARED_ONLY_SIDE);
    text.extend_from_slice(twice.as_bytes());
    let text = String::from_utf8(text).expect("text");
    assert_eq!(
        NationalGamePolicy::parse(&text).err(),
        Some(national_economy::NationalGamePolicyError::Profile(
            "opening_custom".to_owned()
        ))
    );
}

/// The sha256 of the committed side file's text, as the census pins its text (`national_opening_census.rs`). The
/// recorder writes the file; record it again, and this pin with it, whenever the numbers change.
const DEMAND_TEXT_SHA256: &str = "be58f99f250880f0d4711c8f39f5477deab6d977e7154ad68fd97cb4f9466014";

/// The sha256 of the game's own side file's text, pinned as the rebuilt country's is.
const GAME_DEMAND_TEXT_SHA256: &str =
    "cf10c67b0a72181e0eb7db4d90a0979acf714dcc59140a83f9096c48306741bd";

/// The side file of the country a new national game plays (ADR373).
const OPENING_GAME: &[u8] =
    include_bytes!("../../../../content/scenarios/national-rebuilt/opening-game.toml");

/// A world's committed side file, from the crate's manifest.
fn side_file_path(world: RecordedWorld) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/scenarios/national-rebuilt")
        .join(world.side_file())
}

/// Task 21: the committed table of day-one demand and money is the text the recorder wrote.
#[test]
fn the_committed_demand_is_its_digest() {
    let text = std::str::from_utf8(OPENING_CUSTOM).expect("the side file is text");
    assert!(text.contains("[[opening_custom.demand]]"), "no demand row");
    assert!(
        OPENING_CUSTOM.len() < 1_048_576,
        "the side file is over a mebibyte"
    );
    assert_eq!(demand_record::sha_hex(OPENING_CUSTOM), DEMAND_TEXT_SHA256);
}

/// ADR373: the game opens from the table recorded in its own world, and that table is the text the recorder wrote.
#[test]
fn the_game_opens_from_the_demand_of_its_own_world() {
    assert!(
        OPENING_GAME.len() < 1_048_576,
        "the side file is over a mebibyte"
    );
    assert_eq!(
        demand_record::sha_hex(OPENING_GAME),
        GAME_DEMAND_TEXT_SHA256
    );
    let game = economic_catalog::national_game_catalog_input();
    let written =
        economic_catalog::national_catalog_input_for(&RecordedWorld::Game.defines(OPENING_GAME))
            .expect("the defines and the side file parse");
    assert_eq!(game.sources, written.sources);
}

/// D261230-offices-serve-the-country: the country's offices are asked for no more than their people can do, so nobody
/// opens without public provision because of where an office stands. When each place used only its own offices, and
/// each account one of them, 50.5 million people opened short of it.
#[test]
fn the_country_s_offices_can_serve_everybody_at_the_opening() {
    let catalog = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign(),
    )
    .expect("the game captures");
    let opening = catalog.opening();
    let public = public_products(opening);
    let clearing = opening.market_clearing.as_ref().expect("a market policy");
    // A person needs one unit a period.
    let persons: BTreeMap<_, _> = opening
        .households
        .iter()
        .filter(|h| economy_health::scope(&h.location.to_string()) == "domestic")
        .map(|h| (h.principal_id, u128::from(h.persons)))
        .collect();
    let mut asked = BTreeMap::<SiteId, u128>::new();
    let mut read = BTreeSet::new();
    for row in &opening.policies.household_purchases {
        let key = (row.principal_id, row.good_id, row.unit_id);
        let Some(&ask) = persons.get(&row.principal_id) else {
            continue;
        };
        if !public.contains(&(row.good_id, row.unit_id)) || !read.insert(key) {
            continue;
        }
        let shares = clearing.shares_of(row.principal_id, row.good_id, row.unit_id);
        if shares.is_empty() {
            *asked.entry(row.retailer_site_id).or_default() += ask;
        }
        for share in shares {
            *asked.entry(share.seller_site_id).or_default() +=
                ask * u128::from(share.weight) / 1_000_000_000_000;
        }
    }
    let can: BTreeMap<_, _> = clearing
        .seller_reaches
        .iter()
        .filter(|row| public.contains(&(row.good_id, row.unit_id)))
        .map(|row| (row.site_id, u128::from(row.opening_reach)))
        .collect();
    let all: u128 = asked.values().sum();
    let short: u128 = asked
        .iter()
        .map(|(office, units)| units.saturating_sub(can.get(office).copied().unwrap_or(0)))
        .sum();
    println!(
        "OFFICES {} asked for {all} units, {short} more than they can do",
        asked.len()
    );
    assert!(all > 330_000_000, "every person needs a unit: {all}");
    assert!(
        short * 200 < all,
        "{short} of {all} units have no office to do them"
    );
}

/// O5 counts the units a crew serves at the opening: slow the country's crews to a day one on which restaurants and
/// hotels are asked for a fifth less, with the price left at their recipe's units, and the opening is refused. The game
/// opened that way, 18% under what leisure costs.
#[test]
fn a_crew_slowed_under_its_cost_is_refused() {
    let side = std::str::from_utf8(OPENING_GAME).expect("the side file is text");
    let mut leisure = false;
    let slowed: String = side
        .replace("country_pace = false", "country_pace = true")
        .lines()
        .map(|line| {
            let units = line.strip_prefix("units = ").filter(|_| leisure);
            leisure = line == "product = \"leisure\"";
            units.map_or_else(
                || format!("{line}\n"),
                |units| {
                    let units: u64 = units.parse().expect("a row holds its units");
                    format!("units = {}\n", units / 5 * 4)
                },
            )
        })
        .collect();
    assert!(slowed.contains("country_pace = true"));
    let input = economic_catalog::national_catalog_input_for(
        &RecordedWorld::Game.defines(slowed.as_bytes()),
    )
    .expect("the defines and the side file parse");
    let error = CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .err()
        .map(|error| format!("{error:?}"));
    assert_eq!(
        error.as_deref(),
        Some("NationalOpening(UnderCost(LeisureHospitality))")
    );
}

/// The world a recorder fits its table to.
#[derive(Clone, Copy)]
enum RecordedWorld {
    /// The rebuilt country alone under the bench's country rules.
    Rebuilt,
    /// The country a new national game plays, on the tick that plays it.
    Game,
}

impl RecordedWorld {
    /// The world's defines with `side` as its side file.
    fn defines(self, side: &[u8]) -> Vec<u8> {
        match self {
            Self::Rebuilt => joined_with(side),
            Self::Game => [
                TWELVE_TRADES_DEFINES,
                side,
                include_bytes!("../../../../content/scenarios/national-rebuilt/abroad.toml"),
                include_bytes!("../../../../content/scenarios/national-rebuilt/land.toml"),
                include_bytes!("../../../../content/scenarios/national-rebuilt/prisons.toml"),
                include_bytes!("../../../../content/scenarios/national-rebuilt/game.toml"),
            ]
            .join(&b'\n'),
        }
    }

    /// The side file the first round compiles with: the world's last record. With no table, so many markets of the
    /// game are short that a period's receipts pass their byte limit; and the rebuilt country's places abroad then
    /// open with six times the money they rest with, ask for services that nobody there can pay for once it is
    /// gone, and those asks fade too slowly, round by round, for the record to rest.
    fn first_side(self) -> &'static [u8] {
        match self {
            Self::Rebuilt => OPENING_CUSTOM,
            Self::Game => OPENING_GAME,
        }
    }

    /// The side file the recorder writes for the world.
    fn side_file(self) -> &'static str {
        match self {
            Self::Rebuilt => "opening-custom.toml",
            Self::Game => "opening-game.toml",
        }
    }

    /// The comment lines of that file.
    fn note(self) -> &'static str {
        match self {
            Self::Rebuilt => demand_record::REBUILT_NOTE,
            Self::Game => demand_record::GAME_NOTE,
        }
    }

    /// Plays the first period of a captured country of the world.
    fn play(self, catalog: CapturedEconomicCatalog) -> BenchPeriod {
        match self {
            Self::Rebuilt => {
                let mut bench = CountryBench::open_with(
                    catalog.opening(),
                    RuleSet::Country,
                    Scenario::TwelveTrades.wages(),
                )
                .expect("the bench opens");
                bench
                    .step()
                    .unwrap_or_else(|error| panic!("the round's period is refused: {error:?}"))
            }
            Self::Game => {
                tick_reading::first_period(&opened_session(catalog, "adjusted/national-tick"))
                    .unwrap_or_else(|error| panic!("the round's period is refused: {error}"))
            }
        }
    }
}

/// The first period whose public budgets pay what an ordinary one does. The first is paid the opening's own grants,
/// and the second pays out at once the reserves the budgets opened with.
const ORDINARY_PERIOD: u64 = 3;

/// What each household of the counties is paid in support in an ordinary period of the world that `side` opens.
fn ordinary_support(world: RecordedWorld, side: &[u8]) -> BTreeMap<String, u64> {
    let input = economic_catalog::national_catalog_input_for(&world.defines(side))
        .expect("the defines and the side text parse");
    let catalog = CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .unwrap_or_else(|error| panic!("the country is refused: {error:?}"));
    let opening = catalog.opening().clone();
    let stepped = match world {
        RecordedWorld::Rebuilt => {
            let mut bench =
                CountryBench::open_with(&opening, RuleSet::Country, Scenario::TwelveTrades.wages())
                    .expect("the bench opens");
            let mut last = None;
            for _ in 0..ORDINARY_PERIOD {
                last = Some(bench.step().expect("a period of the bench"));
            }
            last.expect("a period was played")
        }
        RecordedWorld::Game => tick_reading::later_period(
            opened_session(catalog, "adjusted/national-tick"),
            ORDINARY_PERIOD,
        )
        .unwrap_or_else(|error| panic!("an ordinary period is refused: {error}")),
    };
    demand_record::support_paid(&opening, &stepped)
}

/// One round of the recorder: the country compiled with `side`, one period played, read.
struct Round {
    opening: EconomicOpening,
    stepped: BenchPeriod,
    reading: Reading,
    /// What each household was paid as an owner at the close.
    paid: BTreeMap<FinalDemandPrincipalId, i128>,
    /// The seconds the country took to compile.
    compile: Duration,
}

fn play_round(world: RecordedWorld, side: &[u8]) -> Round {
    let started = Instant::now();
    let input = economic_catalog::national_catalog_input_for(&world.defines(side))
        .expect("the defines and the side text parse");
    let catalog = CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .unwrap_or_else(|error| panic!("the round's country is refused: {error:?}"));
    let compile = started.elapsed();
    let opening = catalog.opening().clone();
    let stepped = world.play(catalog);
    let mut reading = demand_record::read(&opening, &stepped);
    demand_record::mark_workplaces(&mut reading, &opening, &stepped);
    let paid = demand_record::paid_as_owner(&stepped);
    Round {
        opening,
        stepped,
        reading,
        paid,
        compile,
    }
}

/// How far the game's first period may be from the table it opens from, in parts of a million of each product's
/// total and of the households' money, in the counties and abroad. The recorder rests when half of what a round
/// moves is under `STILL_PPM`, so a table it has just written is within twice that.
const COMMITTED_DEMAND_PPM: u128 = 2 * demand_record::STILL_PPM;

/// The first period of the game a new player opens, played once for the tests that read it.
fn first_period() -> &'static Round {
    static PLAYED: OnceLock<Round> = OnceLock::new();
    PLAYED.get_or_init(|| play_round(RecordedWorld::Game, OPENING_GAME))
}

/// What the counties' workplaces of each product are asked for in the first period, each with its persons at work:
/// a service's as its market has it, a stored good's as its buyers order it.
fn asked_on_day_one(round: &Round, product: &str) -> Vec<(u128, u128)> {
    let opening = &round.opening;
    let good = opening
        .commodity_labels
        .iter()
        .find(|row| row.key == product)
        .map(|row| row.good_id)
        .expect("the product has a label");
    let mut persons = BTreeMap::<SiteId, u128>::new();
    for pool in &opening.staffing {
        *persons.entry(pool.pool.site_id()).or_default() += pool
            .members
            .iter()
            .map(|member| u128::from(member.employed))
            .sum::<u128>();
    }
    let recipes: BTreeSet<_> = opening
        .recipes
        .iter()
        .filter(|recipe| recipe.output.good_id == good)
        .map(|recipe| recipe.id)
        .collect();
    let mut asked: BTreeMap<SiteId, u128> = opening
        .sites
        .iter()
        .filter(|site| matches!(site.location, EconomicLocation::County(_)))
        .filter(|site| {
            site.processes
                .iter()
                .any(|row| recipes.contains(&row.recipe))
        })
        .map(|site| (site.site_id, 0))
        .collect();
    let receipts = &round.stepped.receipts;
    let services = receipts
        .service_markets
        .iter()
        .filter(|row| row.good_id == good)
        .map(|row| (row.site_id, row.requested_quantity));
    let goods = receipts
        .procurement
        .iter()
        .filter(|row| row.good_id == good)
        .map(|row| (row.supplier_site_id, row.desired_quantity));
    for (site, units) in services.chain(goods) {
        if let Some(sum) = asked.get_mut(&site) {
            *sum += u128::from(units);
        }
    }
    asked
        .into_iter()
        .map(|(site, units)| (units, persons.get(&site).copied().unwrap_or(0)))
        .filter(|(_, persons)| *persons > 0)
        .collect()
}

/// The jobs stand where the published counts have them, so the orders have to follow them: a workplace dealt too few
/// lets its people go in the second period, and a place loses them that did nothing
/// (D261231-orders-follow-what-a-workplace-asks).
#[test]
fn every_crew_opens_with_its_share_of_the_orders() {
    let round = first_period();
    let mut refused = Vec::new();
    // Of each trade, the persons that its short workplaces have no orders for, in parts of ten thousand of all.
    for (product, most) in [
        ("business_services", 50),
        ("cars", 50),
        ("food", 50),
        ("materials", 50),
        ("consumer_goods", 150),
    ] {
        let rows = asked_on_day_one(round, product);
        let units: u128 = rows.iter().map(|row| row.0).sum();
        let persons: u128 = rows.iter().map(|row| row.1).sum();
        let mut idle = 0;
        for (asked, at_work) in &rows {
            // Parts of ten thousand of what its people would have at the trade's own ratio.
            let part = asked * persons * 10_000 / (at_work * units);
            if part < 9_500 {
                idle += at_work * (10_000 - part) / 10_000;
            }
            if product == "business_services" && *at_work >= 10_000 {
                println!("ORDERS {product} {at_work} persons: {part}");
                if !(9_500..=10_500).contains(&part) {
                    refused.push(format!("{product}: {at_work} persons with {part}"));
                }
            }
        }
        let share = idle * 10_000 / persons;
        println!("ORDERS {product}: {idle} of {persons} persons without, {share} in 10,000");
        if share > most {
            refused.push(format!("{product}: {share} in 10,000 without orders"));
        }
    }
    assert!(refused.is_empty(), "{refused:#?}");
}

/// The game's table of day-one demand is what its own first period buys. A change to the rules, the numbers or the
/// programs that moves what people buy moves this too: then record the table again (`record_game_opening_demand`).
#[test]
fn the_committed_demand_is_what_the_game_s_first_period_buys() {
    let played = first_period();
    let text = std::str::from_utf8(OPENING_GAME).expect("the side file is text");
    let (table, cash) = demand_record::read_side(text);
    let bought = demand_record::table(&played.opening, &played.reading);
    let paid = cash_rows_of(&played.opening, &played.paid);
    let mut stale = Vec::new();
    for (scope, places) in [
        ("counties", Counties::domestic(&played.opening)),
        ("abroad", Counties::abroad(&played.opening)),
    ] {
        for (figure, ppm) in places.drift((&table, &bought), (&cash, &paid)) {
            println!("DEMAND {scope} {figure}: {ppm} ppm from the committed table");
            if ppm > COMMITTED_DEMAND_PPM {
                stale.push(format!("{scope} {figure} {ppm} ppm"));
            }
        }
    }
    let under = demand_record::under_the_need(&table, &demand_record::needs(&played.opening));
    for ((place, product), row, need) in &under {
        println!("DEMAND under the need {place} {product}: {row} of {need}");
    }
    assert!(
        stale.is_empty(),
        "the committed table is stale, record it again: {}",
        stale.join(", ")
    );
    let raised = demand_record::NEVER_UNDER_THE_NEED;
    assert!(
        !under.iter().any(|(pair, ..)| raised.contains(&pair.1)),
        "a place opens with less than its people need, record the table again: {under:?}"
    );
}

/// A row recorded where few could pay is raised to what the people of the place need, a row above its need stays,
/// and food stays as it was read.
#[test]
fn a_recorded_row_is_never_under_the_need_but_food_s() {
    let row = |product, units| (("somewhere".to_owned(), product), units);
    let needs: Table = [
        row("food", 100),
        row("household_services", 100),
        row("housing", 40),
    ]
    .into();
    let mut table: Table = [
        row("food", 3),
        row("household_services", 3),
        row("housing", 90),
        row("leisure", 7),
    ]
    .into();
    assert_eq!(
        demand_record::under_the_need(&table, &needs),
        vec![
            (("somewhere".to_owned(), "food"), 3, 100),
            (("somewhere".to_owned(), "household_services"), 3, 100)
        ]
    );
    demand_record::raise_to_need(&mut table, &needs);
    let expected: Table = [
        row("food", 3),
        row("household_services", 100),
        row("housing", 90),
        row("leisure", 7),
    ]
    .into();
    assert_eq!(table, expected);
}

/// What one round brought to the rest: the table and the money it compiled, what it recorded, the next table and
/// the next money, and whether the round is still.
struct Rest<'a> {
    compiled: Option<&'a Table>,
    recorded: &'a Table,
    next: &'a Table,
    cash: Option<&'a BTreeMap<String, u64>>,
    next_cash: &'a BTreeMap<String, u64>,
    counties: &'a Counties,
    still: bool,
}

/// What a round prints: the counties' totals by product, the counties' money, the pairs still moving, the bound of
/// the units counted twice, the short markets, whether the round is still, and the seconds.
fn print_round(
    round: usize,
    played: &Round,
    rest: &Rest<'_>,
    moving: &[Moving],
    large: &[(String, &'static str, u64, u64)],
) {
    let opening = &played.opening;
    println!(
        "RECORD round {round}: compiled in {:?}, period {} played in {:?}; {} pairs outside the band; {} pairs with a bound of units counted twice above {} ppm; still: {}",
        played.compile,
        played.stepped.period,
        played.stepped.elapsed,
        moving.len(),
        large.len(),
        demand_record::BAND_PPM,
        rest.still
    );
    let empty = Table::new();
    let (was, recorded, next) = (
        rest.counties.totals(rest.compiled.unwrap_or(&empty)),
        rest.counties.totals(rest.recorded),
        rest.counties.totals(rest.next),
    );
    for (product, units) in &recorded {
        println!(
            "RECORD round {round} counties {product}: compiled {}, recorded {units}, next {}",
            was[product], next[product]
        );
    }
    // The places abroad must rest too: what of theirs still moves is named.
    let abroad = Counties::abroad(opening);
    let paid = cash_rows_of(opening, &played.paid);
    if let (Some(compiled), Some(cash)) = (rest.compiled, rest.cash) {
        println!(
            "RECORD round {round} abroad, parts of a million from the table: {:?}; money compiled {}, paid {}",
            abroad.drift((compiled, rest.next), (cash, rest.next_cash)),
            abroad.money(cash),
            abroad.money(&paid)
        );
    }
    let at_open: u128 = opening
        .households
        .iter()
        .filter(|h| economy_health::scope(&h.location.to_string()) == "domestic")
        .map(|h| u128::try_from(h.opening_cash.micro_units()).unwrap_or(0))
        .sum();
    println!(
        "RECORD round {round} counties households' money: at the open {at_open} micros (compiled rows {:?}), paid at the close {} micros, next rows {} micros",
        rest.cash.map(|c| rest.counties.money(c)),
        rest.counties.money(&paid),
        rest.counties.money(rest.next_cash)
    );
    let mut worst: Vec<&Moving> = moving.iter().collect();
    worst.sort_by(|a, b| b.ppm().cmp(&a.ppm()).then_with(|| a.pair.cmp(&b.pair)));
    for row in worst.iter().take(15) {
        println!(
            "RECORD round {round} moving {} {}: {} to {} ({} ppm)",
            row.pair.0,
            row.pair.1,
            row.was,
            row.now,
            row.ppm()
        );
    }
    for (place, product, figure, twice) in large.iter().take(15) {
        println!("RECORD round {round} twice too large {place} {product}: figure {figure}, bound {twice}");
    }
    for ((product, scope), (figure, twice)) in
        &demand_record::by_product_and_scope(&played.reading, economy_health::scope)
    {
        println!(
            "RECORD round {round} units by product and scope {product} {scope}: figure {figure}, bound of units counted twice {twice}"
        );
    }
    for (product, units) in &played.reading.unplaced {
        println!("RECORD round {round} priced-out units with no place {product}: {units}");
    }
    let scope: BTreeMap<_, _> = opening
        .sites
        .iter()
        .map(|s| (s.site_id, economy_health::scope(&s.location.to_string())))
        .collect();
    let label: BTreeMap<_, _> = opening
        .commodity_labels
        .iter()
        .map(|r| ((r.good_id, r.unit_id), r.key.clone()))
        .collect();
    print_short_markets(opening, &played.stepped, &scope, &label);
    println!(
        "RECORD round {round} short markets with a buyer from another place: {}; with a workplace among their buyers: {}",
        played.reading.from_elsewhere.len(),
        played.reading.with_workplace.len()
    );
    for line in played.reading.from_elsewhere.iter().take(20) {
        println!("RECORD round {round} from elsewhere: {line}");
    }
    for line in played.reading.with_workplace.iter().take(20) {
        println!("RECORD round {round} with a workplace: {line}");
    }
}

/// The rows of the compiled country by product, and the paces, as the end of the recorder prints them.
fn print_paces(base: &EconomicOpening, paced: &EconomicOpening) {
    for line in demand_record::service_pace_lines(base, paced) {
        println!("{line}");
    }
    for line in demand_record::shop_pace_lines(base, paced) {
        println!("{line}");
    }
    let labels: BTreeMap<_, _> = paced
        .commodity_labels
        .iter()
        .map(|label| ((label.good_id, label.unit_id), label.key.clone()))
        .collect();
    let mut by_product = BTreeMap::<&str, usize>::new();
    for row in &paced.policies.household_purchases {
        if let Some(key) = labels.get(&(row.good_id, row.unit_id)) {
            *by_product.entry(key.as_str()).or_default() += 1;
        }
    }
    println!("RECORD purchase rows by product {by_product:?}");
    let mut connections = BTreeMap::<&str, usize>::new();
    for row in &paced.policies.service_connections {
        if let Some(key) = labels.get(&(row.good_id, row.unit_id)) {
            *connections.entry(key.as_str()).or_default() += 1;
        }
    }
    println!("RECORD service connections by product {connections:?}");
}

/// The cash rows of a played round: what each household was paid as an owner (refused by name where it fits no
/// `u64`).
fn cash_rows_of(
    opening: &EconomicOpening,
    paid: &BTreeMap<FinalDemandPrincipalId, i128>,
) -> BTreeMap<String, u64> {
    demand_record::cash_rows(opening, paid).unwrap_or_else(|error| panic!("{error}"))
}

/// Task 21, P4, R23 and R27: plays the opening's first period under the country's rule set, again and again. Round 0
/// compiles the last record. Round `k` compiles the mean of the tables so far and the mean of the money each
/// household opened with and was paid at the last close; a round is still when the counties' totals of each product
/// and the counties' households' money, and those of the places abroad, move less than 5,000 parts in a million. It
/// rests after two still rounds in a row, at most 120 rounds after the first, and writes the second still round's
/// text. Run it once, by name, in the background.
#[test]
#[ignore = "writes content/scenarios/national-rebuilt/opening-custom.toml; run once, by name"]
fn record_national_opening_demand() {
    record_opening_demand(RecordedWorld::Rebuilt);
}

/// The same record for the country a new national game plays, with its economy abroad and its rules: the
/// table that paces its shops and services is the demand of the world it opens.
///
/// To record: change the rules, the numbers or the programs first, then run it alone from `rust/`, in the
/// background. It takes no database, and a round takes about 45 seconds:
///
/// ```text
/// cargo test --release -p babylon-persistence --test national_household_units --locked -- \
///     --ignored --exact --nocapture record_game_opening_demand > record.log
/// ```
///
/// It has settled when `grep 'still:' record.log` ends on two rounds that say `still: true` and the test passes:
/// it then writes the file itself, and prints its new hash for `GAME_DEMAND_TEXT_SHA256`. It is running away, and is
/// to be stopped, when the units of `grep 'scope .* foreign' record.log` keep growing round by round: abroad an
/// hour's work makes as much as is asked, so more money there buys more at a lower price without end (ADR407 tells
/// of a record that did). Money that the first period pays out, a program's among it, is counted by itself.
#[test]
#[ignore = "writes content/scenarios/national-rebuilt/opening-game.toml; run once, by name"]
fn record_game_opening_demand() {
    record_opening_demand(RecordedWorld::Game);
}

fn record_opening_demand(world: RecordedWorld) {
    let mut played = play_round(world, world.first_side());
    // The support is a figure of the world and not of the table, so every round opens with the same: what an
    // ordinary period pays above what the first pays by itself.
    let first = demand_record::support_paid(&played.opening, &played.stepped);
    let support: BTreeMap<String, u64> = ordinary_support(world, world.first_side())
        .into_iter()
        .map(|(name, paid)| {
            let by_itself = first.get(&name).copied().unwrap_or(0);
            (name, paid.saturating_sub(by_itself))
        })
        .filter(|(_, more)| *more > 0)
        .collect();
    println!(
        "RECORD support of an ordinary period above the first's: {} micros to {} households",
        support.values().map(|paid| u128::from(*paid)).sum::<u128>(),
        support.len()
    );
    let base = played.opening.clone();
    let counties = Counties::domestic(&base);
    let abroad = Counties::abroad(&base);
    // The table and the money the round compiled with: none in round 0.
    let mut table: Option<Table> = None;
    let mut cash: Option<BTreeMap<String, u64>> = None;
    let mut run = 0_usize;
    let mut written: Option<String> = None;
    for round in 0..=demand_record::MAX_ROUNDS {
        let text = match (&table, &cash) {
            (Some(t), Some(c)) => demand_record::side_text(world.note(), t, c, &support),
            _ => String::new(),
        };
        if round > 0 {
            played = play_round(world, text.as_bytes());
        }
        let opening = &played.opening;
        let recorded = demand_record::table(opening, &played.reading);
        let paid = cash_rows_of(opening, &played.paid);
        let parts = demand_record::parts(round);
        let next = table.as_ref().map_or_else(
            || recorded.clone(),
            |t| demand_record::mean(t, &recorded, parts),
        );
        let next_cash = cash.as_ref().map_or_else(
            || paid.clone(),
            |c| demand_record::mean_cash(c, &paid, parts),
        );
        let still = match (&table, &cash) {
            (Some(t), Some(c)) => {
                counties.still((t, &next), (c, &next_cash))
                    && abroad.still((t, &next), (c, &next_cash))
            }
            _ => false,
        };
        let moving = demand_record::moving(table.as_ref(), &recorded);
        let large = demand_record::twice_too_large(opening, &played.reading);
        let rest = Rest {
            compiled: table.as_ref(),
            recorded: &recorded,
            next: &next,
            cash: cash.as_ref(),
            next_cash: &next_cash,
            counties: &counties,
            still,
        };
        print_round(round, &played, &rest, &moving, &large);
        run = if still { run + 1 } else { 0 };
        if run == 2 {
            print_paces(&base, &played.opening);
            written = Some(text);
            break;
        }
        table = Some(next);
        cash = Some(next_cash);
    }
    let text = written.unwrap_or_else(|| {
        panic!(
            "the recorder did not rest in {} rounds; nothing was written",
            demand_record::MAX_ROUNDS
        )
    });
    std::fs::write(side_file_path(world), &text).expect("the side file is written");
    println!(
        "RECORD wrote {} bytes, {} demand rows, {} cash rows, sha256 {}",
        text.len(),
        text.matches("[[opening_custom.demand]]").count(),
        text.matches("{ household = ").count(),
        demand_record::sha_hex(text.as_bytes())
    );
}

/// Task 21: a table of two pairs and two households' money give a text that the policy admits (joined to the
/// defines) and reads back to the same rows.
#[test]
fn the_side_text_carries_the_cash_rows() {
    let table: Table = [
        (("26163".to_owned(), "food"), 7_u64),
        (("26163".to_owned(), "housing"), 9),
    ]
    .into();
    let cash: BTreeMap<String, u64> = [("alpha".to_owned(), 5_u64), ("beta".to_owned(), 0)].into();
    let support: BTreeMap<String, u64> = [("beta".to_owned(), 3)].into();
    let text = demand_record::side_text(demand_record::REBUILT_NOTE, &table, &cash, &support);
    let joined = format!(
        "{}\n{text}",
        std::str::from_utf8(TWELVE_TRADES_DEFINES).expect("text")
    );
    let policy = NationalGamePolicy::parse(&joined).expect("the defines and the text admit");
    let custom = policy.opening_custom.expect("the table is read");
    let demand: Vec<(String, String, u64)> = custom
        .demand
        .iter()
        .map(|r| (r.place.clone(), r.product.clone(), r.units))
        .collect();
    assert_eq!(
        demand,
        vec![
            ("26163".to_owned(), "food".to_owned(), 7),
            ("26163".to_owned(), "housing".to_owned(), 9)
        ]
    );
    let rows: Vec<(String, u64, u64)> = custom
        .cash
        .iter()
        .map(|r| (r.household.clone(), r.micros, r.support))
        .collect();
    assert_eq!(
        rows,
        vec![("alpha".to_owned(), 5, 0), ("beta".to_owned(), 0, 3)]
    );
}
