//! How many homes must hold back rent before a landlord gives way (ADR434): the strike is played out on a copy of
//! the homes' book by the steps of the close, and at each period's end the scenario's own landlord rules decide,
//! the same loaded rules that decide on the campaign's graph. The landlords stand on a graph of their own for it.

use crate::homes::{self, Homes, HomesError, LANDLORD};
use crate::tick_runner::PreparedRules;
use babylon_bsl::intrinsic_host::KernelIntrinsicHost;
use babylon_bsl::rule_pipeline::{LoadedRule, RuleExecution};
use babylon_bsl::structural_verbs::{CollectingSink, EffectExecutor};
use babylon_bsl::tick;
use babylon_graph::memory::MemoryGraph;
use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::replay::RngSeedContext;
use babylon_material_circuit::{HomesBook as Book, MaterialCircuitError};
use babylon_practice_contract::OrganizerConfig;
use std::collections::{BTreeMap, HashMap};
use std::result::Result as StdResult;

/// Why a count was refused, in words.
#[derive(Debug)]
struct Refused(String);

impl From<MaterialCircuitError> for Refused {
    fn from(error: MaterialCircuitError) -> Self {
        Self(format!("{error:?}"))
    }
}

impl From<HomesError> for Refused {
    fn from(error: HomesError) -> Self {
        Self(error.to_string())
    }
}

fn refused(error: impl std::fmt::Debug) -> Refused {
    Refused(format!("{error:?}"))
}

/// The rules that decide for the landlords, in the order the period runs them.
fn landlord_rules(prepared: &PreparedRules) -> Vec<&LoadedRule> {
    prepared
        .rules
        .iter()
        .map(|(_, rule)| rule)
        .filter(|rule| {
            matches!(rule.execution, RuleExecution::Graph)
                && tick::subject_type_of_rule(rule, prepared.vocabulary.as_ref())
                    .is_ok_and(|subject| subject == LANDLORD)
        })
        .collect()
}

/// The landlords on a graph of their own, with the rules that decide for them.
struct Landlords<'a> {
    prepared: &'a PreparedRules,
    rules: Vec<&'a LoadedRule>,
    homes: &'a Homes,
    graph: MemoryGraph,
    /// Each landlord's node, in the book's order.
    nodes: Vec<NodeId>,
    resolver: StableElementResolver,
    seed: RngSeedContext<'a>,
    tick: i64,
}

impl<'a> Landlords<'a> {
    fn new(
        prepared: &'a PreparedRules,
        resolver: &StableElementResolver,
        seed: RngSeedContext<'a>,
        tick: i64,
        homes: &'a Homes,
    ) -> StdResult<Self, Refused> {
        let mut graph = MemoryGraph::new();
        let mut nodes = Vec::with_capacity(homes.places.len());
        let mut names = HashMap::with_capacity(homes.places.len());
        for place in &homes.places {
            let key = resolver.node_key(place.node).map_err(refused)?;
            let StableElementKey::Node { local_name, .. } = key else {
                return Err(Refused("a landlord without a name".to_owned()));
            };
            let node = graph.add_node(LANDLORD).map_err(refused)?;
            names.insert(node, local_name.clone());
            nodes.push(node);
        }
        let scope = resolver.scenario_scope();
        let resolver =
            StableElementResolver::seal(&graph, scope, &names, &HashMap::new()).map_err(refused)?;
        Ok(Self {
            prepared,
            rules: landlord_rules(prepared),
            homes,
            graph,
            nodes,
            resolver,
            seed,
            tick,
        })
    }

    /// The landlords' rules decide on their books as they stand at the period's end.
    fn decide(&mut self, book: &mut Book) -> StdResult<(), Refused> {
        let mut executor = EffectExecutor::new(&self.prepared.types, &self.prepared.enums);
        let rows = book.landlords.iter().zip(&self.homes.places);
        for ((landlord, place), node) in rows.zip(&self.nodes) {
            for write in place.writes(landlord, self.homes.offer(landlord)?, *node)? {
                executor
                    .apply_pending_write(&write, &mut self.graph)
                    .map_err(refused)?;
            }
        }
        for rule in &self.rules {
            tick::run_tick(
                rule,
                &self.prepared.types,
                &self.prepared.enums,
                &KernelIntrinsicHost,
                &mut self.graph,
                &mut CollectingSink::default(),
                &self.prepared.intrinsics,
                &self.prepared.consts,
                self.tick,
                self.seed,
                &self.resolver,
                self.prepared.vocabulary.as_ref(),
            )
            .map_err(refused)?;
        }
        for (landlord, node) in book.landlords.iter_mut().zip(&self.nodes) {
            homes::read_books(&self.graph, *node, landlord)?;
        }
        Ok(())
    }
}

/// For each landlord whose tenants the organization can meet and a strike would beat as things stand, how many
/// homes it takes, by the landlord's identity. A landlord whose tenants are on strike already has no count: theirs
/// is under way.
///
/// # Errors
/// A rule or a book that refuses, in words.
pub(crate) fn homes_to_win(
    prepared: &PreparedRules,
    resolver: &StableElementResolver,
    seed: RngSeedContext<'_>,
    tick: i64,
    homes: &Homes,
    config: &OrganizerConfig,
) -> StdResult<BTreeMap<u64, u64>, String> {
    Landlords::new(prepared, resolver, seed, tick, homes)
        .and_then(|landlords| counts(landlords, config))
        .map_err(|Refused(why)| format!("the count of a rent strike refused: {why}"))
}

fn counts(
    mut landlords: Landlords<'_>,
    config: &OrganizerConfig,
) -> StdResult<BTreeMap<u64, u64>, Refused> {
    let homes = landlords.homes;
    let mut counts = BTreeMap::new();
    for (at, (landlord, place)) in homes.book.landlords.iter().zip(&homes.places).enumerate() {
        let met = config
            .county_landlords
            .iter()
            .any(|known| known.landlord == place.actor && !known.many);
        if !met || landlord.striking() > 0 {
            continue;
        }
        let needed = homes
            .book
            .committee_that_wins(at, &mut |book: &mut Book| landlords.decide(book))?;
        if let Some(needed) = needed {
            counts.insert(place.actor, needed);
        }
    }
    Ok(counts)
}
