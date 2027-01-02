//! A country small enough to play on every pull request: the two places of the doubled world, eight workplaces
//! whose people look for work in their own place, stepped by the real tick as a campaign is.
//!
//! The real country takes about a minute a period, so its rules are played at night. What a rule does to people,
//! money and homes shows as well on forty-eight workers.

use crate::michigan_dynamic_hex_foundation;
use crate::organizer_aid_fixture as fixture;
use babylon_bsl::canonical_ast;
use babylon_bsl::rule_pipeline;
use babylon_circuit_worlds::{doubled, Household, Kind, Place, Workplace, World};
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::content_digest::{self, ContentDigest};
use babylon_kernel::economic_location::{EconomicLocation, ForeignCounterpart};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_kernel::tick_content_hash::RefDigest;
use babylon_material_circuit::{
    AccountId, CapacitySupply, CashAccount, CircuitAccounting, CommodityKind, CompanyId,
    CompanyPayoutPolicy, CorridorCapacity, HistoricalCostBook, HouseholdLifecycleBook,
    HouseholdLifecycleRates, HouseholdTimeAccounting, HouseholdTimeBasis, HouseholdTimeBook,
    HouseholdTimeCommitment, HouseholdTimePolicy, InstalledProcessCapacity, InstitutionLocation,
    LogisticsNodeId, MaterialCatalog, MaterialCatalogDefinition, MaterialCircuitState,
    MonetaryBook, MonetaryCircuit, OrganizationAccountId, ResidentAges, RollingCapacitySupply,
    RollingProcessSupply, RouteId, RouteStage, RouteStageCapacity, SharedCapacitySupply, SiteId,
    StaffingMemberBinding, StaffingPoolBinding, SupplierTransport,
};
use babylon_practice_contract::{
    OrganizerConfig, OrganizerPeriodJournal, OrganizerTimeBindingMode,
};
use babylon_tick::labour_access;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_staffing::{
    HouseholdNodeBinding, StaffingComposition, StaffingMemberNodeBinding, StaffingNodeBinding,
};
use babylon_tick::material_state::MaterialState;
use babylon_tick::material_world::{MaterialWorldRegister, PayFightRegister};
use babylon_tick::replay_session::ReplayTickSession;
use std::collections::BTreeMap;
use std::fmt::Write as _;

pub(crate) type Session = MaterialReplaySession<HypergraphStore>;

/// The scenario every node of the country belongs to.
pub(crate) const SCOPE: &str = "small/country";

/// What a unit of any good weighs.
pub(crate) const GRAMS: u64 = 1_000;

const ADJUSTMENT_FIELDS: &str =
    include_str!("../../../../../content/scenarios/national/structure-adjustment-fields.bscn");

/// What a test adds to the country.
#[derive(Default)]
pub(crate) struct Additions<'a> {
    /// Node and hyperedge types beside the country's own.
    pub(crate) node_types: &'a str,
    pub(crate) hyperedge_types: &'a str,
    /// The `deffield` forms.
    pub(crate) fields: &'a str,
    /// The seeds of every household's node.
    pub(crate) household_fields: &'a str,
    /// The nodes and hyperedges.
    pub(crate) elements: &'a str,
    /// The rules, beside the period's own.
    pub(crate) rules: &'a str,
    /// Organizations' accounts, opened empty.
    pub(crate) accounts: Vec<OrganizationAccountId>,
    /// The people who look for work at a workplace, beside those who have it there.
    pub(crate) looking: Vec<(Workplace, u64)>,
    /// The region abroad that the second place lies in. Its farm then sells to the shop of the first as well, over
    /// the region's own lane.
    pub(crate) abroad: Option<ForeignCounterpart>,
    /// Each household of workers has young people aged 16 and 17, and the workforce follows those who turn 18
    /// (ADR476).
    pub(crate) growing_up: bool,
}

/// A household's node.
pub(crate) fn household_name(household: Household) -> String {
    format!("household-{}", household.principal().as_bytes()[0])
}

pub(crate) fn workplace_name(workplace: Workplace) -> String {
    format!("workplace-{}", workplace.index())
}

/// The node of the people of `home` at `host`.
fn workers_name(home: Workplace, host: Workplace) -> String {
    format!("workers-{}-at-{}", home.index(), host.index())
}

pub(crate) fn node(name: &str) -> StableElementKey {
    StableElementKey::Node {
        scenario: SCOPE.to_owned(),
        local_name: name.to_owned(),
    }
}

/// The country opened at its first period.
pub(crate) fn open(added: &Additions<'_>, organizer: OrganizerConfig) -> Session {
    open_with_pay_fight(added, organizer, None)
}

/// Open a country with the pay fight's book and the first period's orders when provided.
pub(crate) fn open_with_pay_fight(
    added: &Additions<'_>,
    organizer: OrganizerConfig,
    pay_fight: Option<PayFightRegister>,
) -> Session {
    let world = World {
        rules: World::switches(&World::scene()).to_vec(),
        ..World::scene()
    };
    let catalog = doubled::catalog_of(&world, &world.opening_figures(), &world.rules)
        .expect("the country's catalog");
    // The organizer's workplace reports its output in whole kilograms.
    let mut goods = catalog.into_definition();
    for good in &mut goods.commodities {
        if let CommodityKind::Storable { grams_per_unit } = &mut good.kind {
            *grams_per_unit = GRAMS;
        }
    }
    let mut state = doubled::opening_state_of(&world).expect("the country's opening");
    let mut accounts: Vec<_> = added
        .accounts
        .iter()
        .map(|account| AccountId::Organization(*account))
        .collect();
    if let Some(region) = added.abroad {
        trade_with(region, &mut goods, &mut state);
    }
    if added.growing_up {
        grow_up(&world, added, &mut goods, &mut state);
    }
    accounts.extend(
        goods
            .company_payouts
            .iter()
            .map(|row| AccountId::Company(row.company)),
    );
    let catalog = MaterialCatalog::try_new(goods).expect("the goods weigh a kilogram a unit");
    open_accounts(&mut state, &accounts);
    let rules = format!(
        "{}\n{}\n{}\n{}",
        fixture::MATERIAL,
        fixture::PRODUCTS,
        fixture::PRACTICE,
        added.rules
    );
    let (_, parsed) = rule_pipeline::split_content(&rules).expect("the rules parse");
    let forms: Vec<_> = parsed.into_iter().map(|rule| rule.form).collect();
    let foundation = michigan_dynamic_hex_foundation::michigan_dynamic_hex_foundation()
        .expect("the Michigan hex foundation builds");
    let graph = ReplayTickSession::new(
        &scenario(&world, added),
        None,
        &rules,
        HypergraphStore::new(),
        ReplaySessionId::try_from("small/country").expect("a session's name"),
        ReplaySeed::new(530),
        ContentDigest {
            defines_hash: [53; 32],
            rules_hash: canonical_ast::rules_hash_of(&forms).expect("the rules have a hash"),
        },
        RefDigest::from_bytes(foundation.reference_bundle_digest()),
        MaterialState::try_new(foundation).expect("the foundation is a material state"),
    )
    .expect("the country's graph opens");
    let opinion = babylon_practice_contract::initial_organizer_state(&organizer)
        .expect("the organizer's opening state");
    let register = MaterialWorldRegister::try_new(&catalog, 0, state)
        .expect("the opening is a register")
        .with_organizer(
            &catalog,
            organizer,
            opinion,
            OrganizerPeriodJournal::empty(),
        )
        .expect("the register takes the organizer");
    let register = match pay_fight {
        None => register,
        Some(section) => register
            .with_pay_fight(&catalog, section, None)
            .expect("the pay fight orders fit the opening"),
    };
    MaterialReplaySession::new(
        graph,
        register,
        catalog,
        content_digest::sha256_of(b"small-country"),
        CampaignDuration::Finite { final_period: 20 },
        composition(&world, added),
    )
    .expect("the country opens")
}

/// The people of `home` at `host` as the country opens: at work, and looking for it.
fn people(world: &World, added: &Additions<'_>, home: Workplace, host: Workplace) -> (u64, u64) {
    if home != host {
        return (0, 0);
    }
    let looking = added
        .looking
        .iter()
        .find(|(at, _)| *at == host)
        .map_or(0, |(_, people)| *people);
    (world.persons(host.workers()), looking)
}

fn homes_of(host: Workplace) -> impl Iterator<Item = Workplace> {
    Workplace::ALL
        .into_iter()
        .filter(move |home| home.place == host.place)
}

/// The people aged 16 and 17 who live with each household of workers in a country that grows up.
pub(crate) const TEENS: u64 = 10;

/// Every household of workers has [`TEENS`] more people, aged 16 and 17, and the book knows how many of each
/// household are at work or looking for it.
fn grow_up(
    world: &World,
    added: &Additions<'_>,
    goods: &mut MaterialCatalogDefinition,
    state: &mut MaterialCircuitState,
) {
    let homes: BTreeMap<_, _> = state
        .final_demand_principals
        .iter()
        .map(|home| (home.id, home.location))
        .collect();
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the country has money");
    };
    if !matches!(economy.household_time, HouseholdTimeAccounting::Modeled(_)) {
        // Only a country with a company counts its people as they grow up.
        company_farm(goods, economy);
        count_people(goods, economy);
    }
    let mut forces: BTreeMap<_, u64> = BTreeMap::new();
    for host in Workplace::ALL {
        for home in homes_of(host) {
            let (working, looking) = people(world, added, home, host);
            *forces.entry(home.workers().principal()).or_default() += working + looking;
        }
    }
    let mut ages = Vec::new();
    for cohort in &mut economy
        .recurring
        .as_mut()
        .expect("the country restocks")
        .households
    {
        let teens = if forces.contains_key(&cohort.principal_id) {
            TEENS
        } else {
            0
        };
        ages.push((
            cohort.principal_id,
            ResidentAges {
                age_16_17: teens,
                age_18_64: cohort.persons,
                ..ResidentAges::default()
            },
        ));
        cohort.persons += teens;
    }
    for policy in &mut goods.household_time_policy {
        if forces.contains_key(&policy.principal_id) {
            policy.eligible_persons += TEENS;
        }
    }
    let HouseholdTimeAccounting::Modeled(time) = &mut economy.household_time else {
        panic!("the country counts its people's time");
    };
    let life = time
        .lifecycle
        .as_mut()
        .expect("the country counts its people");
    *life = HouseholdLifecycleBook::new(life.rates, ages)
        .and_then(|book| {
            let people = forces.into_iter();
            book.with_workforce(people.map(|(id, people)| (id, homes[&id], people)))
        })
        .expect("the people are counted");
}

fn composition(world: &World, added: &Additions<'_>) -> StaffingComposition {
    let (bindings, _) = doubled::staffing_of(world).expect("the country's staffing");
    let rows = Workplace::ALL
        .into_iter()
        .zip(bindings)
        .map(|(host, pool)| {
            let force = |home| {
                let (working, looking) = people(world, added, home, host);
                working + looking
            };
            let pool = StaffingPoolBinding::try_new(
                pool.pool_id(),
                pool.site_id(),
                pool.unit_id(),
                homes_of(host).map(force).sum(),
                pool.policy(),
                pool.work_sources().to_vec(),
            )
            .expect("a workplace's pool");
            let members = homes_of(host)
                .map(|home| {
                    StaffingMemberNodeBinding::try_new(
                        node(&workers_name(home, host)),
                        StaffingMemberBinding::from_living_force(
                            host.pair_member_id(home),
                            home.workers().principal(),
                            location_of(added, home.place),
                            force(home),
                        ),
                    )
                    .expect("the people of a workplace")
                })
                .collect();
            StaffingNodeBinding::try_new(node(&workplace_name(host)), pool, members)
                .expect("a workplace and its people")
        })
        .collect();
    let households = world
        .households()
        .into_iter()
        .map(|household| {
            HouseholdNodeBinding::try_new(household.principal(), node(&household_name(household)))
                .expect("a household's node")
        })
        .collect();
    StaffingComposition::try_new(rows)
        .and_then(|rows| rows.with_places(doubled::places()))
        .and_then(|rows| rows.with_households(households))
        .expect("the country's staffing")
}

fn scenario(world: &World, added: &Additions<'_>) -> String {
    let mut text = format!(
        "(scenario {SCOPE}
  (defvocabulary NodeType (SOCIAL_CLASS BUSINESS HOUSEHOLD {}))
  (defvocabulary HyperedgeType (WORKFORCE {}))
  (deffield social-class/employed-population int extensive)
  (deffield social-class/reserve-population int extensive)
  (deffield business/previous-unretained-labor-hours int extensive)
  {ADJUSTMENT_FIELDS}
  {}",
        added.node_types, added.hyperedge_types, added.fields
    );
    let mut line = |row: String| write!(text, "\n  {row}").expect("a string takes text");
    let (_, staffing) = doubled::staffing_of(world).expect("the country's staffing");
    for (host, pool) in Workplace::ALL.into_iter().zip(staffing.pools()) {
        line(format!(
            "(node {} NodeType/BUSINESS (business/previous-unretained-labor-hours {})
    (business/stop-hold 0) (business/periods-since-work 0) (business/quiet-periods 0))",
            workplace_name(host),
            pool.previous_unretained_hours()
        ));
        for home in homes_of(host) {
            let (working, looking) = people(world, added, home, host);
            line(format!(
                "(node {} NodeType/SOCIAL_CLASS (social-class/employed-population {working})
    (social-class/reserve-population {looking}))",
                workers_name(home, host)
            ));
        }
    }
    for household in world.households() {
        line(format!(
            "(node {} NodeType/HOUSEHOLD {})",
            household_name(household),
            added.household_fields
        ));
    }
    line(added.elements.to_owned());
    text + ")"
}

/// Where a place lies: the country's county, or the region abroad.
fn location_of(added: &Additions<'_>, place: Place) -> EconomicLocation {
    match (place, added.abroad) {
        (Place::B, Some(region)) => EconomicLocation::Foreign(region),
        _ => babylon_circuit_worlds::location().expect("the country's county"),
    }
}

/// The country's capacities open again every period, as a shared lane needs, in place of the dated tables.
fn open_again_every_period(
    goods: &mut MaterialCatalogDefinition,
    state: &mut MaterialCircuitState,
) {
    state.corridor_capacities.retain(|row| row.period == 1);
    state.corridor_capacities.sort_unstable();
    state.capacities.retain(|row| row.period == 1);
    let mut processes: Vec<_> = state
        .capacities
        .iter()
        .map(|row| InstalledProcessCapacity {
            process_id: row.process_id,
            site_id: row.site_id,
            batches_per_period: row.available_batches,
        })
        .collect();
    processes.sort_unstable_by_key(|row| (row.site_id, row.process_id));
    goods.capacity_policy = CapacitySupply::Rolling(Box::new(RollingCapacitySupply {
        processes: RollingProcessSupply::CapturedNameplate(processes),
        shared: state
            .corridor_capacities
            .iter()
            .map(|row| SharedCapacitySupply {
                corridor_id: row.corridor_id,
                grams_per_period: row.available_grams,
            })
            .collect(),
    }));
}

/// The people are counted, and nobody is born or dies.
fn count_people(goods: &mut MaterialCatalogDefinition, economy: &mut MonetaryCircuit) {
    let mut people = Vec::new();
    for cohort in &economy
        .recurring
        .as_ref()
        .expect("the country restocks")
        .households
    {
        let nothing = || HouseholdTimeCommitment {
            basis: HouseholdTimeBasis::Persons,
            hours_per_basis: 0,
        };
        goods.household_time_policy.push(HouseholdTimePolicy {
            principal_id: cohort.principal_id,
            labor_unit_id: babylon_circuit_worlds::hours_unit(),
            eligible_persons: cohort.persons,
            hours_per_eligible_person: 40,
            protected: nothing(),
            routine_provisioning: nothing(),
            unmet_burdens: vec![],
            hours_without_a_home: 0,
        });
        people.push((
            cohort.principal_id,
            ResidentAges {
                age_18_64: cohort.persons,
                ..ResidentAges::default()
            },
        ));
    }
    let rates = HouseholdLifecycleRates {
        births_per_million_working_age_per_period: 0,
        deaths_per_million_per_period: [0; 4],
    };
    economy.household_time = HouseholdTimeAccounting::Modeled(HouseholdTimeBook {
        lifecycle: Some(
            HouseholdLifecycleBook::new(rates, people).expect("the people are counted"),
        ),
        receipts: vec![],
        contributions: vec![],
    });
}

/// The farm of the second place belongs to a company, whose profit goes to the owners in the first.
fn company_farm(goods: &mut MaterialCatalogDefinition, economy: &mut MonetaryCircuit) {
    let farm = Workplace {
        place: Place::B,
        kind: Kind::Farm,
    };
    let company = CompanyId::from_bytes([98; 32]);
    for claim in &mut economy.financial.ownership {
        if claim.issuer_site_id == farm.site_id() {
            claim.beneficiary = AccountId::Company(company);
        }
    }
    goods.company_payouts.push(CompanyPayoutPolicy {
        company,
        earnings_bps: 10_000,
        claims: vec![(
            AccountId::Household(Household::Owner(Place::A).principal()),
            1,
        )],
    });
}

/// The second place lies in `region`, and its farm sells to the shop of the first over the region's lane, which
/// takes a period and holds more than the farm ever sends.
fn trade_with(
    region: ForeignCounterpart,
    goods: &mut MaterialCatalogDefinition,
    state: &mut MaterialCircuitState,
) {
    let at = |place, kind| Workplace { place, kind }.site_id();
    let (farm, shop) = (at(Place::B, Kind::Farm), at(Place::A, Kind::Shop));
    let (route, lane) = (
        RouteId::from_bytes([99; 32]),
        labour_access::region_lane(region),
    );
    let node_of = |site: SiteId| LogisticsNodeId::from_bytes(site.as_bytes());
    let mut supply = goods.supplier_routes[0].clone();
    supply.buyer_site_id = shop;
    supply.supplier_site_id = farm;
    supply.route_id = route;
    supply.transport_kind = SupplierTransport::Staged;
    goods.supplier_routes.push(supply);
    goods.route_stages.push(RouteStage {
        route_id: route,
        stage_index: 0,
        from_node_id: node_of(farm),
        to_node_id: node_of(shop),
        travel_periods: 1,
        loss_ppm: 0,
    });
    state.route_stage_capacities.push(RouteStageCapacity {
        route_id: route,
        stage_index: 0,
        corridor_id: lane,
    });
    state.corridor_capacities.push(CorridorCapacity {
        corridor_id: lane,
        period: 1,
        available_grams: 1_000_000_000,
    });
    open_again_every_period(goods, state);

    let abroad = EconomicLocation::Foreign(region);
    for merchant in &mut goods.merchants {
        if merchant.site_id == at(Place::B, Kind::Shop) {
            merchant.location = abroad;
        }
    }
    for row in &mut state.final_demand_principals {
        let household = Household::from_principal(row.id).expect("a household of the country");
        if household.place() == Place::B {
            row.location = abroad;
        }
    }
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the country holds money");
    };
    company_farm(goods, economy);
    count_people(goods, economy);
    let orders = &mut economy
        .recurring
        .as_mut()
        .expect("the country restocks")
        .replenishment;
    // Each of the two farms sends half of what the shop needs.
    let mut order = orders
        .iter_mut()
        .find(|row| row.buyer_site_id == shop)
        .map(|row| {
            row.maximum_purchase /= 2;
            row.clone()
        })
        .expect("the shop restocks");
    order.supplier_site_id = farm;
    orders.push(order);
    orders.sort_unstable_by_key(|row| {
        (
            row.buyer_site_id,
            row.supplier_site_id,
            row.good_id,
            row.unit_id,
        )
    });
}

/// `accounts` opened empty beside the country's own, each with its place, and the cost book opened again.
fn open_accounts(state: &mut MaterialCircuitState, accounts: &[AccountId]) {
    let location = state.final_demand_principals[0].location;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the country holds money");
    };
    let mut cash = economy.book.snapshot().accounts;
    for account in accounts {
        cash.push(CashAccount {
            id: *account,
            cash: fixture::money(0),
        });
        // A company lies nowhere: its workplaces do.
        if !matches!(account, AccountId::Company(_)) {
            economy.financial.locations.push(InstitutionLocation {
                account: *account,
                location,
            });
        }
    }
    economy
        .financial
        .locations
        .sort_unstable_by_key(|row| row.account);
    economy.book = MonetaryBook::open(cash).expect("the accounts are distinct");
    let mut costs = economy.costs.snapshot();
    for share in &mut costs.equity {
        let owner = economy
            .financial
            .ownership
            .iter()
            .find(|row| row.issuer_site_id == share.issuer_site_id);
        share.owner = owner.expect("every workplace has an owner").beneficiary;
    }
    economy.costs = HistoricalCostBook::open(
        &economy.book,
        costs.stocks,
        costs.freight,
        costs.equity,
        costs.equipment,
    )
    .expect("the stocks keep their cost");
}

/// The organizer of the aid fixture with its own time and no aid.
pub(crate) fn organizer() -> OrganizerConfig {
    let mut config = fixture::config();
    config.aid_bindings.clear();
    config.participants.pop();
    config.time_binding = OrganizerTimeBindingMode::FixedTimeControl;
    let maker = Workplace::ALL[1].process_id().expect("a farm's process");
    config.workplace_process_id = maker.as_bytes();
    config
}
