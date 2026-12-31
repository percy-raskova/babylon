//! Elements minted and removed in play: their names, the bytes that hold their shape, and the graph a reopened
//! game gets back.

use std::collections::{BTreeMap, HashMap};

use babylon_graph::allocator_state::{AllocatorCursors, AllocatorState};
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::{MintedStems, StableElementResolver, StableIdentityError};
use babylon_graph::stable_state;
use babylon_graph::stable_state::StableGraphState;
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};

const SCENARIO: &str = "demo/shapes";

struct Opening {
    graph: HypergraphStore,
    resolver: StableElementResolver,
    organization: NodeId,
    plant: NodeId,
    dock: NodeId,
    coalition: HyperedgeId,
}

/// An organization, a plant and a dock, with the organization and the plant in one coalition.
fn opening() -> Opening {
    let mut graph = HypergraphStore::new();
    let organization = graph.add_node("organization").expect("a node mints");
    let plant = graph.add_node("workplace").expect("a node mints");
    let dock = graph.add_node("workplace").expect("a node mints");
    let coalition = graph
        .add_hyperedge("coalition", &[organization, plant])
        .expect("a hyperedge mints");
    let nodes = HashMap::from([
        (organization, "wayne-organizers".to_owned()),
        (plant, "plant".to_owned()),
        (dock, "dock".to_owned()),
    ]);
    let hyperedges = HashMap::from([(coalition, "front".to_owned())]);
    let resolver = StableElementResolver::seal(&graph, SCENARIO, &nodes, &hyperedges)
        .expect("the opening seals");
    Opening {
        graph,
        resolver,
        organization,
        plant,
        dock,
        coalition,
    }
}

fn stems(nodes: &[(NodeId, &str)], hyperedges: &[(HyperedgeId, &str)]) -> MintedStems {
    MintedStems {
        nodes: nodes
            .iter()
            .map(|(node, stem)| (*node, (*stem).to_owned()))
            .collect(),
        hyperedges: hyperedges
            .iter()
            .map(|(hyperedge, stem)| (*hyperedge, (*stem).to_owned()))
            .collect(),
    }
}

fn encode(graph: &HypergraphStore, resolver: &StableElementResolver) -> StableGraphState {
    stable_state::encode_stable_graph_state(graph, resolver).expect("the shape encodes")
}

/// A resolver compares a store's shape once, and again only once the shape may have changed. So each change must be seen
/// after a comparison that found none, in the store itself and in a copy of it.
#[test]
fn every_change_of_shape_is_seen_after_a_shape_that_was_compared() {
    type Change = fn(&mut HypergraphStore, &Opening);
    let changes: [(&str, Change); 6] = [
        ("a node is added", |graph, _| {
            graph.add_node("workplace").expect("a node mints");
        }),
        ("a node is removed", |graph, opening| {
            graph.remove_node(opening.dock).expect("the dock stands");
        }),
        ("an edge is added", |graph, opening| {
            graph
                .add_edge("holds", opening.organization, opening.dock, 1.0)
                .expect("both ends stand");
        }),
        ("a hyperedge is added", |graph, opening| {
            graph
                .add_hyperedge("coalition", &[opening.plant, opening.dock])
                .expect("both members stand");
        }),
        ("a hyperedge is removed", |graph, opening| {
            graph
                .remove_hyperedge(opening.coalition)
                .expect("the coalition stands");
        }),
        ("a hyperedge has other members", |graph, opening| {
            graph
                .remove_hyperedge(opening.coalition)
                .expect("the coalition stands");
            graph
                .add_hyperedge("coalition", &[opening.organization, opening.dock])
                .expect("both members stand");
        }),
    ];
    for (name, change) in changes {
        let mut world = opening();
        let mut copy = world.graph.clone();
        for _ in 0..2 {
            world
                .resolver
                .validate_topology(&world.graph)
                .expect("the opening's own shape");
        }
        change(&mut copy, &world);
        assert_eq!(
            world.resolver.validate_topology(&copy),
            Err(StableIdentityError::TopologyChanged),
            "in a copy, {name}"
        );
        let mut graph = std::mem::take(&mut world.graph);
        change(&mut graph, &world);
        assert_eq!(
            world.resolver.validate_topology(&graph),
            Err(StableIdentityError::TopologyChanged),
            "in the store itself, {name}"
        );
    }
}

#[test]
fn an_edge_that_goes_is_seen_and_a_value_that_moves_changes_no_shape() {
    let mut world = opening();
    world
        .graph
        .add_edge("holds", world.organization, world.plant, 1.0)
        .expect("both ends stand");
    let resolver = StableElementResolver::seal(
        &world.graph,
        SCENARIO,
        &HashMap::from([
            (world.organization, "wayne-organizers".to_owned()),
            (world.plant, "plant".to_owned()),
            (world.dock, "dock".to_owned()),
        ]),
        &HashMap::from([(world.coalition, "front".to_owned())]),
    )
    .expect("the opening seals");
    resolver
        .validate_topology(&world.graph)
        .expect("the sealed shape");
    let mark = world.graph.shape_mark();
    world
        .graph
        .update_node(world.plant, "wear", 0.5)
        .expect("the plant stands");
    world
        .graph
        .update_edge(
            "holds",
            world.organization,
            world.plant,
            "holds/strength",
            2.0,
        )
        .expect("the edge stands");
    assert_eq!(world.graph.shape_mark(), mark, "values have no part in it");
    assert_eq!(resolver.validate_topology(&world.graph), Ok(()));
    world
        .graph
        .remove_edge("holds", world.organization, world.plant)
        .expect("the edge stands");
    assert_eq!(
        resolver.validate_topology(&world.graph),
        Err(StableIdentityError::TopologyChanged)
    );
}

#[test]
fn a_minted_element_is_named_after_its_stem_and_its_identity() {
    let mut world = opening();
    let local = world.graph.add_node("organization").expect("a node mints");
    world
        .graph
        .add_edge("holds", world.organization, local, 1.0)
        .expect("the organization holds its local");
    assert_eq!(
        world.resolver.validate_topology(&world.graph),
        Err(StableIdentityError::TopologyChanged)
    );
    let advanced = world
        .resolver
        .advance(&world.graph, &stems(&[(local, "local-plant")], &[]))
        .expect("a named mint advances the resolver");
    assert_eq!(
        advanced.node_handle_by_local_name("local-plant-m3"),
        Ok(local)
    );
    assert_eq!(
        advanced.node_handle_by_local_name("wayne-organizers"),
        Ok(world.organization)
    );
    assert_eq!(
        advanced.manifest().digest(),
        world.resolver.manifest().digest(),
        "the manifest is the opening's"
    );
    let state = encode(&world.graph, &advanced);
    assert_eq!(
        state.rows().cursors(),
        None,
        "the last mint is live, so the elements say where the allocators stand"
    );
}

#[test]
fn each_advance_reports_only_the_opening_elements_it_removed() {
    let mut world = opening();
    world
        .graph
        .remove_hyperedge(world.coalition)
        .expect("the front ends");
    let first = world
        .resolver
        .advance(&world.graph, &MintedStems::default())
        .expect("the front left");
    assert_eq!(first.opening_element_removed(), Some("front"));
    let settled = first.settled();
    assert_eq!(settled.opening_element_removed(), None);
    assert_eq!(settled.opening_element_gone(), Some("front"));

    let local = world.graph.add_node("organization").expect("a node mints");
    let next = settled
        .advance(&world.graph, &stems(&[(local, "local")], &[]))
        .expect("a local joins");
    assert_eq!(next.opening_element_removed(), None);
    assert_eq!(next.opening_element_gone(), Some("front"));

    world
        .graph
        .remove_node(world.dock)
        .expect("the dock closes");
    let last = next
        .advance(&world.graph, &MintedStems::default())
        .expect("the dock left");
    assert_eq!(last.opening_element_removed(), Some("dock"));
}

#[test]
fn an_unnamed_mint_and_a_stem_for_a_live_element_are_refused() {
    let mut world = opening();
    let local = world.graph.add_node("organization").expect("a node mints");
    assert_eq!(
        world
            .resolver
            .advance(&world.graph, &MintedStems::default()),
        Err(StableIdentityError::MissingNodeName { node: local })
    );
    assert_eq!(
        world.resolver.advance(
            &world.graph,
            &stems(&[(local, "local"), (world.plant, "plant")], &[])
        ),
        Err(StableIdentityError::ExtraNodeName { node: world.plant })
    );
}

#[test]
fn a_mint_never_takes_a_name_the_opening_gave() {
    let mut graph = HypergraphStore::new();
    let odd = graph.add_node("workplace").expect("a node mints");
    let resolver = StableElementResolver::seal(
        &graph,
        SCENARIO,
        &HashMap::from([(odd, "local-m1".to_owned())]),
        &HashMap::new(),
    )
    .expect("the opening seals");
    let minted = graph.add_node("organization").expect("a node mints");
    graph.remove_node(odd).expect("the opening's node leaves");
    assert_eq!(
        resolver.advance(&graph, &stems(&[(minted, "local")], &[])),
        Err(StableIdentityError::DuplicateNodeName {
            local_name: "local-m1".to_owned()
        })
    );
}

/// The played graph: a local is minted and held, a second one is minted and dissolved, the dock closes, the
/// coalition loses the plant and a second coalition forms.
fn played(world: &mut Opening) -> StableElementResolver {
    let local = world.graph.add_node("organization").expect("a node mints");
    let gone = world.graph.add_node("organization").expect("a node mints");
    world
        .graph
        .add_edge("holds", world.organization, local, 0.5)
        .expect("the organization holds its local");
    world
        .graph
        .update_node(local, "organization/members", 12.0)
        .expect("a minted node takes values");
    world
        .graph
        .remove_node(gone)
        .expect("the second local dissolves");
    world
        .graph
        .remove_node(world.dock)
        .expect("the dock closes");
    world
        .graph
        .remove_hyperedge(world.coalition)
        .expect("the front dissolves");
    let front = world
        .graph
        .add_hyperedge("coalition", &[world.organization, local])
        .expect("a second front forms");
    world
        .graph
        .update_membership_attribute(front, local, "coalition/weight", 0.25)
        .expect("a minted membership takes values");
    world
        .resolver
        .advance(
            &world.graph,
            &stems(&[(local, "local-plant")], &[(front, "front")]),
        )
        .expect("the played shape advances the resolver")
        .settled()
}

#[test]
fn a_removed_mint_leaves_its_identity_spent_in_the_bytes() {
    let mut world = opening();
    let resolver = played(&mut world);
    let state = encode(&world.graph, &resolver);
    let cursors = AllocatorCursors {
        next_node: 5,
        next_hyperedge: 2,
    };
    assert_eq!(state.rows().cursors(), Some(cursors));
    let tail = [&[0x0b_u8][..], &5_u64.to_be_bytes(), &2_u64.to_be_bytes()].concat();
    assert!(state
        .identity_bytes()
        .expect("the identity writes")
        .ends_with(&tail));
    // The stored form ends with the same two numbers, and bytes that end part way through them are refused.
    assert!(state.stored_bytes().ends_with(&tail[1..]));
    let cut = &state.stored_bytes()[..state.stored_bytes().len() - 8];
    assert!(StableGraphState::decode(cut).is_err());
    assert_eq!(
        StableGraphState::decode(state.stored_bytes()).expect("the shape decodes"),
        state
    );
}

#[test]
fn a_reopened_game_gets_the_same_graph_back_under_the_same_identities() {
    let mut world = opening();
    let resolver = played(&mut world);
    let saved = encode(&world.graph, &resolver);

    let mut reopened = opening();
    let restored = reopened
        .graph
        .restore_stable_shape(&reopened.resolver, &saved)
        .expect("the saved shape is one the opening can grow into")
        .expect("the shape differs from the opening's");
    reopened
        .graph
        .restore_stable_state(&restored, &saved)
        .expect("the values fit the restored shape");
    assert_eq!(restored, resolver);
    assert_eq!(reopened.graph.state_hash(), world.graph.state_hash());
    assert_eq!(
        reopened.graph.allocator_cursors(),
        world.graph.allocator_cursors()
    );
    assert_eq!(
        reopened.graph.add_node("organization"),
        world.graph.add_node("organization"),
        "the next mint agrees"
    );
}

#[test]
fn an_element_that_left_keeps_its_name_until_its_period_settles() {
    let mut world = opening();
    world
        .graph
        .remove_node(world.dock)
        .expect("the dock closes");
    let open = world
        .resolver
        .advance(&world.graph, &MintedStems::default())
        .expect("a removal advances the resolver");
    assert_eq!(
        open.node_key(world.dock),
        world.resolver.node_key(world.dock)
    );
    assert!(open.node_handle_by_local_name("dock").is_err());
    assert_eq!(
        open.settled().node_key(world.dock),
        Err(StableIdentityError::UnknownNode { node: world.dock })
    );
}

#[test]
fn an_unchanged_shape_restores_nothing() {
    let mut world = opening();
    let saved = encode(&world.graph, &world.resolver);
    assert_eq!(
        world.graph.restore_stable_shape(&world.resolver, &saved),
        Ok(None)
    );
}

#[test]
fn a_shape_no_mint_could_have_made_is_refused_and_leaves_the_graph_alone() {
    let world = opening();
    let mut stranger = HypergraphStore::new();
    let only = stranger.add_node("organization").expect("a node mints");
    let named = |name: &str| {
        let resolver = StableElementResolver::seal(
            &stranger,
            SCENARIO,
            &HashMap::from([(only, name.to_owned())]),
            &HashMap::new(),
        )
        .expect("the stranger seals");
        encode(&stranger, &resolver)
    };
    let before: BTreeMap<_, _> = world.graph.all_nodes().into_iter().collect();
    for name in ["stranger", "stranger-m0", "stranger-m07", "plant"] {
        let mut graph = world.graph.clone();
        assert_eq!(
            graph.restore_stable_shape(&world.resolver, &named(name)),
            Err(StableIdentityError::TopologyChanged),
            "{name}"
        );
        assert_eq!(
            graph.all_nodes().into_iter().collect::<BTreeMap<_, _>>(),
            before
        );
    }
}
