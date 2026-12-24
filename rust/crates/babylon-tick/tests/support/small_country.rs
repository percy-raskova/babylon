//! A country small enough to play on every pull request: the two places of the doubled world, eight workplaces
//! whose people look for work in their own place, stepped by the real tick as a campaign is.
//!
//! The real country takes about a minute a period, so its rules are played at night. What a rule does to people,
//! money and homes shows as well on forty-eight workers.

use crate::michigan_dynamic_hex_foundation;
use crate::organizer_aid_fixture as fixture;
use babylon_bsl::canonical_ast;
use babylon_bsl::rule_pipeline;
use babylon_circuit_worlds::{doubled, Household, Workplace, World};
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::clock::CampaignDuration;
use babylon_kernel::content_digest::{self, ContentDigest};
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_kernel::tick_content_hash::RefDigest;
use babylon_material_circuit::{
    AccountId, CashAccount, CircuitAccounting, CommodityKind, HistoricalCostBook,
    InstitutionLocation, MaterialCatalog, MaterialCircuitState, MonetaryBook,
    OrganizationAccountId, StaffingMemberBinding, StaffingPoolBinding,
};
use babylon_practice_contract::{
    OrganizerConfig, OrganizerPeriodJournal, OrganizerTimeBindingMode,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_staffing::{
    HouseholdNodeBinding, StaffingComposition, StaffingMemberNodeBinding, StaffingNodeBinding,
};
use babylon_tick::material_state::MaterialState;
use babylon_tick::material_world::MaterialWorldRegister;
use babylon_tick::replay_session::ReplayTickSession;
use std::fmt::Write as _;

pub(crate) type Session = MaterialReplaySession<HypergraphStore>;

/// The scenario every node of the country belongs to.
pub(crate) const SCOPE: &str = "small/country";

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
}

/// A household's node.
pub(crate) fn household_name(household: Household) -> String {
    format!("household-{}", household.principal().as_bytes()[0])
}

fn workplace_name(workplace: Workplace) -> String {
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
            *grams_per_unit = 1_000;
        }
    }
    let catalog = MaterialCatalog::try_new(goods).expect("the goods weigh a kilogram a unit");
    let mut state = doubled::opening_state_of(&world).expect("the country's opening");
    open_accounts(&mut state, &added.accounts);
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

fn composition(world: &World, added: &Additions<'_>) -> StaffingComposition {
    let (bindings, _) = doubled::staffing_of(world).expect("the country's staffing");
    let location = babylon_circuit_worlds::location().expect("the country's county");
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
                            location,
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

/// `accounts` opened empty beside the country's own, each with its place, and the cost book opened again.
fn open_accounts(state: &mut MaterialCircuitState, accounts: &[OrganizationAccountId]) {
    let location = state.final_demand_principals[0].location;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the country holds money");
    };
    let mut cash = economy.book.snapshot().accounts;
    for account in accounts {
        let account = AccountId::Organization(*account);
        cash.push(CashAccount {
            id: account,
            cash: fixture::money(0),
        });
        economy
            .financial
            .locations
            .push(InstitutionLocation { account, location });
    }
    economy
        .financial
        .locations
        .sort_unstable_by_key(|row| row.account);
    economy.book = MonetaryBook::open(cash).expect("the accounts are distinct");
    let costs = economy.costs.snapshot();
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
