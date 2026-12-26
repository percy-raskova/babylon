use std::collections::HashMap;

use babylon_graph::allocator_state::{AllocatorCursors, AllocatorState};
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::memory::MemoryGraph;
use babylon_graph::stable_element::{
    StableElementKey, StableElementResolver, StableIdentityError,
    MAX_STABLE_CARRIER_ACTIVE_ELEMENTS, MAX_STABLE_CARRIER_BYTES,
    MAX_STABLE_RESOLVER_MANIFEST_BYTES, MAX_STABLE_RESOLVER_ROWS,
};
use babylon_graph::stable_state;
use babylon_graph::stable_state::StableGraphState;
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::currency::Currency;

struct StableFixture {
    graph: MemoryGraph,
    owners: NodeId,
    workers: NodeId,
    coalition_a: HyperedgeId,
    coalition_b: HyperedgeId,
    node_names: HashMap<NodeId, String>,
    hyperedge_names: HashMap<HyperedgeId, String>,
}

fn fixture() -> StableFixture {
    let mut graph = MemoryGraph::new();
    let owners = graph
        .add_node("class")
        .expect("the fixture adds a node with a registered kind");
    let workers = graph
        .add_node("class")
        .expect("the fixture adds a node with a registered kind");
    graph
        .add_edge("solidarity", workers, owners, 0.75)
        .expect("the fixture graph admits the authored edge");
    let coalition_a = graph
        .add_hyperedge("coalition", &[workers, owners])
        .expect("the fixture graph admits the authored hyperedge");
    let coalition_b = graph
        .add_hyperedge("coalition", &[owners, workers])
        .expect("the fixture graph admits the authored hyperedge");
    let node_names = HashMap::from([
        (workers, "workers".to_owned()),
        (owners, "owners".to_owned()),
    ]);
    let hyperedge_names = HashMap::from([
        (coalition_b, "coalition-b".to_owned()),
        (coalition_a, "coalition-a".to_owned()),
    ]);
    StableFixture {
        graph,
        owners,
        workers,
        coalition_a,
        coalition_b,
        node_names,
        hyperedge_names,
    }
}

fn resolver(value: &StableFixture) -> StableElementResolver {
    StableElementResolver::seal(
        &value.graph,
        "demo/world",
        &value.node_names,
        &value.hyperedge_names,
    )
    .expect("the fixture seals the prepared period")
}

fn str32(value: &str) -> Vec<u8> {
    let mut output = Vec::new();
    output.extend_from_slice(
        &u32::try_from(value.len())
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    output.extend_from_slice(value.as_bytes());
    output
}

#[test]
fn stable_element_binary_keys_and_ascii_segments_are_exact() {
    let value = fixture();
    let resolver = resolver(&value);
    let node = resolver
        .node_key(value.workers)
        .expect("the fixture node has a key");
    let edge = resolver
        .edge_key("solidarity", value.workers, value.owners)
        .expect("the fixture edge has a key");
    let hyperedge = resolver
        .hyperedge_key(value.coalition_a)
        .expect("the fixture hyperedge has a key");

    let expected_node = [
        b"babylon.stable-element\0".as_slice(),
        &1_u32.to_be_bytes(),
        &[0x01],
        &str32("demo/world"),
        &str32("workers"),
    ]
    .concat();
    let expected_edge = [
        b"babylon.stable-element\0".as_slice(),
        &1_u32.to_be_bytes(),
        &[0x02],
        &str32("demo/world"),
        &str32("solidarity"),
        &str32("workers"),
        &str32("owners"),
    ]
    .concat();
    let expected_hyperedge = [
        b"babylon.stable-element\0".as_slice(),
        &1_u32.to_be_bytes(),
        &[0x03],
        &str32("demo/world"),
        &str32("coalition-a"),
    ]
    .concat();

    assert_eq!(
        node.canonical_bytes()
            .expect("the graph value exposes canonical bytes"),
        expected_node
    );
    assert_eq!(
        edge.canonical_bytes()
            .expect("the graph value exposes canonical bytes"),
        expected_edge
    );
    assert_eq!(
        hyperedge
            .canonical_bytes()
            .expect("the graph value exposes canonical bytes"),
        expected_hyperedge
    );
    assert_eq!(
        node.carrier_segment()
            .expect("the fixture call `carrier_segment` succeeds for the authored inputs")
            .as_str(),
        "4:node|10:demo/world|7:workers"
    );
    assert_eq!(
        edge.carrier_segment()
            .expect("the fixture call `carrier_segment` succeeds for the authored inputs")
            .as_str(),
        "4:edge|10:demo/world|10:solidarity|7:workers|6:owners"
    );
    assert_eq!(
        hyperedge
            .carrier_segment()
            .expect("the fixture call `carrier_segment` succeeds for the authored inputs")
            .as_str(),
        "9:hyperedge|10:demo/world|11:coalition-a"
    );
}

#[test]
fn carrier_reframes_resolved_elements_in_outermost_to_innermost_order() {
    let value = fixture();
    let resolver = resolver(&value);
    let subject = resolver
        .node_key(value.workers)
        .expect("the fixture node has a key")
        .clone();
    let edge = resolver
        .edge_key("solidarity", value.workers, value.owners)
        .expect("the fixture edge has a key");
    let hyperedge = resolver
        .hyperedge_key(value.coalition_a)
        .expect("the fixture hyperedge has a key")
        .clone();
    let mixed = resolver
        .carrier_key(&subject, &[edge, hyperedge], -7)
        .expect("the fixture call `carrier_key` succeeds for the authored inputs");
    assert_eq!(
        mixed.validated_bytes(),
        b"30:4:node|10:demo/world|7:workers|53:4:edge|10:demo/world|10:solidarity|7:workers|6:owners|40:9:hyperedge|10:demo/world|11:coalition-a|2:-7"
    );

    let zero_active = resolver
        .carrier_key(&subject, &[], 0)
        .expect("the fixture call `carrier_key` succeeds for the authored inputs");
    assert_eq!(
        zero_active.validated_bytes(),
        b"30:4:node|10:demo/world|7:workers|1:0"
    );
    let minimum_slot = resolver
        .carrier_key(&subject, &[], i64::MIN)
        .expect("the fixture call `carrier_key` succeeds for the authored inputs");
    assert!(minimum_slot
        .validated_bytes()
        .ends_with(b"|20:-9223372036854775808"));
}

#[test]
fn carrier_accepts_256_active_elements_and_refuses_257_before_allocation() {
    let value = fixture();
    let resolver = resolver(&value);
    let subject = resolver
        .node_key(value.workers)
        .expect("the fixture node has a key")
        .clone();
    let active = vec![subject.clone(); MAX_STABLE_CARRIER_ACTIVE_ELEMENTS];
    let maximum = resolver
        .carrier_key(&subject, &active, i64::MAX)
        .expect("the fixture call `carrier_key` succeeds for the authored inputs");
    assert!(maximum.validated_bytes().len() <= MAX_STABLE_CARRIER_BYTES);

    let too_many = vec![subject.clone(); MAX_STABLE_CARRIER_ACTIVE_ELEMENTS + 1];
    assert_eq!(
        resolver.carrier_key(&subject, &too_many, 0),
        Err(StableIdentityError::ActiveElementLimit {
            actual: MAX_STABLE_CARRIER_ACTIVE_ELEMENTS + 1,
            maximum: MAX_STABLE_CARRIER_ACTIVE_ELEMENTS,
        })
    );
}

#[test]
fn resolver_manifest_is_exact_sorted_and_parallel_hyperedges_stay_distinct() {
    let value = fixture();
    let resolver = resolver(&value);
    let expected = [
        b"babylon.stable-element-resolver\0".as_slice(),
        &1_u32.to_be_bytes(),
        &[0x01],
        &str32("demo/world"),
        &[0x02],
        &2_u32.to_be_bytes(),
        &str32("owners"),
        &str32("class"),
        &str32("workers"),
        &str32("class"),
        &[0x03],
        &2_u32.to_be_bytes(),
        &str32("coalition-a"),
        &str32("coalition"),
        &str32("coalition-b"),
        &str32("coalition"),
    ]
    .concat();

    assert_eq!(resolver.manifest().canonical_bytes(), expected);
    assert_eq!(
        resolver.manifest().digest(),
        [
            0x93, 0xbe, 0xce, 0x63, 0xe9, 0x36, 0xcb, 0x85, 0xa9, 0x85, 0xed, 0x5e, 0xfa, 0x4f,
            0xe7, 0x94, 0x5d, 0x94, 0x60, 0xba, 0x92, 0xf9, 0xbe, 0x2c, 0x87, 0x31, 0x98, 0x11,
            0xa4, 0x39, 0xf6, 0x11,
        ]
    );
    assert_ne!(
        resolver
            .hyperedge_key(value.coalition_a)
            .expect("the fixture hyperedge has a key"),
        resolver
            .hyperedge_key(value.coalition_b)
            .expect("the fixture hyperedge has a key")
    );
    assert!(resolver.manifest().canonical_bytes().len() <= MAX_STABLE_RESOLVER_MANIFEST_BYTES);
}

#[test]
fn resolver_seal_requires_exact_bijections_and_strict_ascii_names() {
    let value = fixture();
    let mut missing = value.node_names.clone();
    missing.remove(&value.workers);
    assert_eq!(
        StableElementResolver::seal(&value.graph, "demo/world", &missing, &value.hyperedge_names,),
        Err(StableIdentityError::MissingNodeName {
            node: value.workers,
        })
    );

    let mut duplicate = value.node_names.clone();
    duplicate.insert(value.workers, "owners".to_owned());
    assert_eq!(
        StableElementResolver::seal(
            &value.graph,
            "demo/world",
            &duplicate,
            &value.hyperedge_names,
        ),
        Err(StableIdentityError::DuplicateNodeName {
            local_name: "owners".to_owned(),
        })
    );

    let mut extra = value.node_names.clone();
    extra.insert(NodeId(999), "ghost".to_owned());
    assert_eq!(
        StableElementResolver::seal(&value.graph, "demo/world", &extra, &value.hyperedge_names,),
        Err(StableIdentityError::ExtraNodeName { node: NodeId(999) })
    );

    let mut non_ascii = value.node_names.clone();
    non_ascii.insert(value.workers, "wörkers".to_owned());
    assert!(matches!(
        StableElementResolver::seal(
            &value.graph,
            "demo/world",
            &non_ascii,
            &value.hyperedge_names,
        ),
        Err(StableIdentityError::InvalidString {
            field: "node local name",
            ..
        })
    ));

    let mut missing_hyperedge = value.hyperedge_names.clone();
    missing_hyperedge.remove(&value.coalition_a);
    assert_eq!(
        StableElementResolver::seal(
            &value.graph,
            "demo/world",
            &value.node_names,
            &missing_hyperedge,
        ),
        Err(StableIdentityError::MissingHyperedgeName {
            hyperedge: value.coalition_a,
        })
    );

    let mut duplicate_hyperedge = value.hyperedge_names.clone();
    duplicate_hyperedge.insert(value.coalition_b, "coalition-a".to_owned());
    assert_eq!(
        StableElementResolver::seal(
            &value.graph,
            "demo/world",
            &value.node_names,
            &duplicate_hyperedge,
        ),
        Err(StableIdentityError::DuplicateHyperedgeName {
            local_name: "coalition-a".to_owned(),
        })
    );

    let mut extra_hyperedge = value.hyperedge_names.clone();
    extra_hyperedge.insert(HyperedgeId(999), "ghost-group".to_owned());
    assert_eq!(
        StableElementResolver::seal(
            &value.graph,
            "demo/world",
            &value.node_names,
            &extra_hyperedge,
        ),
        Err(StableIdentityError::ExtraHyperedgeName {
            hyperedge: HyperedgeId(999),
        })
    );
}

#[test]
fn resolver_refuses_dangling_edges_and_never_falls_back_to_runtime_ids() {
    let value = fixture();
    let resolver = resolver(&value);
    assert_eq!(
        resolver.node_key(NodeId(999)),
        Err(StableIdentityError::UnknownNode { node: NodeId(999) })
    );
    assert_eq!(
        resolver.edge_key("solidarity", value.owners, value.workers),
        Err(StableIdentityError::UnknownEdge {
            edge_type: "solidarity".to_owned(),
            source: value.owners,
            target: value.workers,
        })
    );

    let mut dangling_names = value.node_names.clone();
    dangling_names.remove(&value.owners);
    dangling_names.insert(NodeId(999), "owners".to_owned());
    assert_eq!(
        StableElementResolver::seal(
            &value.graph,
            "demo/world",
            &dangling_names,
            &value.hyperedge_names,
        ),
        Err(StableIdentityError::MissingNodeName { node: value.owners })
    );
}

#[test]
fn sealed_resolver_detects_every_topology_mutation() {
    let value = fixture();
    let resolver = resolver(&value);
    resolver
        .validate_topology(&value.graph)
        .expect("the authored fixture satisfies the rule");

    let mut added = value.graph.clone();
    added
        .add_node("class")
        .expect("the fixture adds a node with a registered kind");
    assert_eq!(
        resolver.validate_topology(&added),
        Err(StableIdentityError::TopologyChanged)
    );

    let mut removed = value.graph.clone();
    removed
        .remove_node(value.owners)
        .expect("the fixture node exists before removal");
    assert_eq!(
        resolver.validate_topology(&removed),
        Err(StableIdentityError::TopologyChanged)
    );

    let mut edge_removed = value.graph.clone();
    edge_removed
        .remove_edge("solidarity", value.workers, value.owners)
        .expect("the fixture edge exists before removal");
    assert_eq!(
        resolver.validate_topology(&edge_removed),
        Err(StableIdentityError::TopologyChanged)
    );

    let mut membership_changed = value.graph.clone();
    membership_changed
        .remove_hyperedge(value.coalition_a)
        .expect("the fixture hyperedge exists before removal");
    membership_changed
        .add_hyperedge("coalition", &[value.workers])
        .expect("the fixture graph admits the authored hyperedge");
    assert_eq!(
        resolver.validate_topology(&membership_changed),
        Err(StableIdentityError::TopologyChanged)
    );
}

#[test]
fn resolver_accepts_the_current_row_ceiling_and_refuses_the_next_before_allocation() {
    let mut graph = MemoryGraph::new();
    let mut names = HashMap::new();
    for index in 0..MAX_STABLE_RESOLVER_ROWS {
        let node = graph
            .add_node("class")
            .expect("the fixture adds a node with a registered kind");
        names.insert(node, format!("n{index}"));
    }
    let maximum = StableElementResolver::seal(&graph, "demo/world", &names, &HashMap::new())
        .expect("the fixture seals the prepared period");
    assert!(maximum.manifest().canonical_bytes().len() <= MAX_STABLE_RESOLVER_MANIFEST_BYTES);

    let extra = graph
        .add_node("class")
        .expect("the fixture adds a node with a registered kind");
    names.insert(extra, "overflow".to_owned());
    assert_eq!(
        StableElementResolver::seal(&graph, "demo/world", &names, &HashMap::new(),),
        Err(StableIdentityError::ResolverRowLimit {
            actual: MAX_STABLE_RESOLVER_ROWS + 1,
            maximum: MAX_STABLE_RESOLVER_ROWS,
        })
    );
}

#[test]
fn forged_stable_element_cannot_enter_a_resolver_owned_carrier() {
    let value = fixture();
    let resolver = resolver(&value);
    let forged = StableElementKey::Node {
        scenario: "demo/world".to_owned(),
        local_name: "ghost".to_owned(),
    };
    assert_eq!(
        resolver.carrier_key(&forged, &[], 0),
        Err(StableIdentityError::ElementNotSealed)
    );
}

struct StateFixture<G> {
    graph: G,
    node_names: HashMap<NodeId, String>,
    hyperedge_names: HashMap<HyperedgeId, String>,
}

#[derive(Clone)]
struct StateFacts {
    nodes: Vec<(NodeId, String)>,
    node_f64: Vec<(NodeId, String, f64)>,
    edges: Vec<(String, NodeId, NodeId, f64)>,
    hyperedges: Vec<(HyperedgeId, String, Vec<NodeId>)>,
    edge_f64: Vec<(String, NodeId, NodeId, String, f64)>,
    node_currency: Vec<(NodeId, String, Currency)>,
    hyperedge_f64: Vec<(HyperedgeId, String, f64)>,
    membership_f64: Vec<(HyperedgeId, NodeId, String, f64)>,
    membership_currency: Vec<(HyperedgeId, NodeId, String, Currency)>,
}

impl StateFacts {
    fn from_graph(graph: &MemoryGraph) -> Self {
        Self {
            nodes: graph.all_nodes(),
            node_f64: graph.all_attributes(),
            edges: graph.all_edges(),
            hyperedges: graph.all_hyperedges(),
            edge_f64: graph.all_edge_attributes(),
            node_currency: graph.all_currency_attributes(),
            hyperedge_f64: graph.all_hyperedge_attributes(),
            membership_f64: graph.all_membership_attributes(),
            membership_currency: graph.all_membership_currency_attributes(),
        }
    }
}

impl AllocatorState for StateFacts {
    fn allocator_cursors(&self) -> AllocatorCursors {
        AllocatorCursors::after(&self.all_nodes(), &self.all_hyperedges())
    }
}

impl CanonicalState for StateFacts {
    fn all_nodes(&self) -> Vec<(NodeId, String)> {
        self.nodes.clone()
    }
    fn all_attributes(&self) -> Vec<(NodeId, String, f64)> {
        self.node_f64.clone()
    }
    fn all_edges(&self) -> Vec<(String, NodeId, NodeId, f64)> {
        self.edges.clone()
    }
    fn all_hyperedges(&self) -> Vec<(HyperedgeId, String, Vec<NodeId>)> {
        self.hyperedges.clone()
    }
    fn all_edge_attributes(&self) -> Vec<(String, NodeId, NodeId, String, f64)> {
        self.edge_f64.clone()
    }
    fn all_currency_attributes(&self) -> Vec<(NodeId, String, Currency)> {
        self.node_currency.clone()
    }
    fn all_hyperedge_attributes(&self) -> Vec<(HyperedgeId, String, f64)> {
        self.hyperedge_f64.clone()
    }
    fn all_membership_attributes(&self) -> Vec<(HyperedgeId, NodeId, String, f64)> {
        self.membership_f64.clone()
    }
    fn all_membership_currency_attributes(&self) -> Vec<(HyperedgeId, NodeId, String, Currency)> {
        self.membership_currency.clone()
    }
}

fn state_fixture<G: GraphSubstrate + Default>(shift_handles: bool) -> StateFixture<G> {
    let mut graph = G::default();
    if shift_handles {
        let discarded = graph
            .add_node("discarded")
            .expect("the fixture adds a node with a registered kind");
        graph
            .remove_node(discarded)
            .expect("the fixture node exists before removal");
    }
    let (owners, workers) = if shift_handles {
        let workers = graph
            .add_node("class")
            .expect("the fixture adds a node with a registered kind");
        let owners = graph
            .add_node("class")
            .expect("the fixture adds a node with a registered kind");
        (owners, workers)
    } else {
        let owners = graph
            .add_node("class")
            .expect("the fixture adds a node with a registered kind");
        let workers = graph
            .add_node("class")
            .expect("the fixture adds a node with a registered kind");
        (owners, workers)
    };
    graph
        .add_edge("solidarity", workers, owners, 0.75)
        .expect("the fixture graph admits the authored edge");
    if shift_handles {
        let discarded = graph
            .add_hyperedge("discarded", &[owners, workers])
            .expect("the fixture graph admits the authored hyperedge");
        graph
            .remove_hyperedge(discarded)
            .expect("the fixture hyperedge exists before removal");
    }
    let coalition = graph
        .add_hyperedge("coalition", &[workers, owners])
        .expect("the fixture graph admits the authored hyperedge");
    graph
        .update_node(owners, "class/power", -0.0)
        .expect("the fixture node carries the authored attribute");
    graph
        .update_node(workers, "class/wage", 1.5)
        .expect("the fixture node carries the authored attribute");
    graph
        .update_node_currency(
            owners,
            "class/wealth",
            Currency::from_micro_units(-123_456_789),
        )
        .expect("the fixture node carries the authored currency");
    graph
        .update_edge("solidarity", workers, owners, "solidarity/tension", -2.5)
        .expect("the fixture edge carries the authored attribute");
    graph
        .update_hyperedge_attribute(coalition, "coalition/cohesion", 0.25)
        .expect("the fixture hyperedge carries the authored attribute");
    StateFixture {
        graph,
        node_names: HashMap::from([
            (workers, "workers".to_owned()),
            (owners, "owners".to_owned()),
        ]),
        hyperedge_names: HashMap::from([(coalition, "coalition-a".to_owned())]),
    }
}

fn stable_state<G: GraphSubstrate + CanonicalState>(value: &StateFixture<G>) -> StableGraphState {
    let resolver = StableElementResolver::seal(
        &value.graph,
        "demo/world",
        &value.node_names,
        &value.hyperedge_names,
    )
    .expect("the fixture seals the prepared period");
    stable_state::encode_stable_graph_state(&value.graph, &resolver)
        .expect("the fixture graph encodes its stable state")
}

/// The bytes the state's digest covers, checked against the digest.
fn identity(state: &StableGraphState) -> Vec<u8> {
    let bytes = state.identity_bytes().expect("the identity is written out");
    assert_eq!(
        state.digest().into_bytes(),
        babylon_kernel::content_digest::sha256_of(&bytes),
        "the digest is the SHA-256 of the identity's bytes"
    );
    bytes
}

/// The eight-section fixture's pinned bytes, shared by the two tests that pin them.
fn eight_section_pinned_bytes() -> Vec<u8> {
    [
        b"babylon.stable-graph\0".as_slice(),
        &1_u32.to_be_bytes(),
        &[0x01],
        &str32("demo/world"),
        &[0x02],
        &2_u32.to_be_bytes(),
        &str32("owners"),
        &str32("class"),
        &str32("workers"),
        &str32("class"),
        &[0x03],
        &2_u32.to_be_bytes(),
        &str32("owners"),
        &str32("class/power"),
        &0_u64.to_be_bytes(),
        &str32("workers"),
        &str32("class/wage"),
        &1.5_f64.to_bits().to_be_bytes(),
        &[0x04],
        &1_u32.to_be_bytes(),
        &str32("solidarity"),
        &str32("workers"),
        &str32("owners"),
        &0.75_f64.to_bits().to_be_bytes(),
        &[0x05],
        &1_u32.to_be_bytes(),
        &str32("coalition-a"),
        &str32("coalition"),
        &2_u32.to_be_bytes(),
        &str32("owners"),
        &str32("workers"),
        &[0x06],
        &1_u32.to_be_bytes(),
        &str32("solidarity"),
        &str32("workers"),
        &str32("owners"),
        &str32("solidarity/tension"),
        &(-2.5_f64).to_bits().to_be_bytes(),
        &[0x07],
        &1_u32.to_be_bytes(),
        &str32("owners"),
        &str32("class/wealth"),
        &(-123_456_789_i128).to_be_bytes(),
        &[0x08],
        &1_u32.to_be_bytes(),
        &str32("coalition-a"),
        &str32("coalition/cohesion"),
        &0.25_f64.to_bits().to_be_bytes(),
    ]
    .concat()
}

#[test]
fn stable_graph_state_eight_sections_and_scalar_bytes_are_exact() {
    let value = state_fixture::<MemoryGraph>(false);
    let expected = eight_section_pinned_bytes();

    assert_eq!(identity(&stable_state(&value)), expected);
}

#[test]
fn stable_graph_state_writes_every_empty_section() {
    let mut graph = MemoryGraph::new();
    let node = graph
        .add_node("class")
        .expect("the fixture adds a node with a registered kind");
    let resolver = StableElementResolver::seal(
        &graph,
        "demo/world",
        &HashMap::from([(node, "workers".to_owned())]),
        &HashMap::new(),
    )
    .expect("the fixture seals the prepared period");
    let state = stable_state::encode_stable_graph_state(&graph, &resolver)
        .expect("the fixture graph encodes its stable state");
    let expected = [
        b"babylon.stable-graph\0".as_slice(),
        &1_u32.to_be_bytes(),
        &[0x01],
        &str32("demo/world"),
        &[0x02],
        &1_u32.to_be_bytes(),
        &str32("workers"),
        &str32("class"),
        &[0x03],
        &0_u32.to_be_bytes(),
        &[0x04],
        &0_u32.to_be_bytes(),
        &[0x05],
        &0_u32.to_be_bytes(),
        &[0x06],
        &0_u32.to_be_bytes(),
        &[0x07],
        &0_u32.to_be_bytes(),
        &[0x08],
        &0_u32.to_be_bytes(),
    ]
    .concat();
    assert_eq!(identity(&state), expected);
}

#[test]
fn stable_graph_state_ignores_substrate_and_runtime_handle_allocation() {
    let memory = state_fixture::<MemoryGraph>(false);
    let hypergraph = state_fixture::<HypergraphStore>(true);
    assert_ne!(
        memory
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state"),
        hypergraph
            .graph
            .state_hash()
            .expect("the fixture graph hashes its state"),
        "the fixture must actually exercise different runtime handles"
    );
    let memory_state = stable_state(&memory);
    let hypergraph_state = stable_state(&hypergraph);
    assert_eq!(identity(&memory_state), identity(&hypergraph_state));
    assert_eq!(memory_state.digest(), hypergraph_state.digest());
}

#[test]
fn stable_graph_state_refuses_topology_and_fact_ambiguity() {
    let value = state_fixture::<MemoryGraph>(false);
    let resolver = StableElementResolver::seal(
        &value.graph,
        "demo/world",
        &value.node_names,
        &value.hyperedge_names,
    )
    .expect("the fixture seals the prepared period");
    let owners = *value
        .node_names
        .iter()
        .find_map(|(node, name)| (name == "owners").then_some(node))
        .expect("the fixture yields the searched value");

    let mut changed = value.graph.clone();
    changed
        .add_node("class")
        .expect("the fixture adds a node with a registered kind");
    assert_eq!(
        stable_state::encode_stable_graph_state(&changed, &resolver),
        Err(StableIdentityError::TopologyChanged)
    );

    let mut collision = value.graph.clone();
    collision
        .update_node_currency(owners, "class/power", Currency::from_micro_units(1))
        .expect("the fixture node carries the authored currency");
    assert!(matches!(
        stable_state::encode_stable_graph_state(&collision, &resolver),
        Err(StableIdentityError::NumericLaneCollision { .. })
    ));

    let mut duplicate = StateFacts::from_graph(&value.graph);
    duplicate.node_f64.push(duplicate.node_f64[0].clone());
    assert_eq!(
        stable_state::encode_stable_graph_state(&duplicate, &resolver),
        Err(StableIdentityError::DuplicateFact {
            section: "node f64 attributes",
        })
    );

    let mut unknown_owner = StateFacts::from_graph(&value.graph);
    unknown_owner
        .node_f64
        .push((NodeId(999), "class/ghost".to_owned(), 1.0));
    assert_eq!(
        stable_state::encode_stable_graph_state(&unknown_owner, &resolver),
        Err(StableIdentityError::UnknownNode { node: NodeId(999) })
    );

    let mut absent_edge = StateFacts::from_graph(&value.graph);
    absent_edge.edge_f64.push((
        "solidarity".to_owned(),
        owners,
        owners,
        "solidarity/tension".to_owned(),
        1.0,
    ));
    assert!(matches!(
        stable_state::encode_stable_graph_state(&absent_edge, &resolver),
        Err(StableIdentityError::UnknownEdge { .. })
    ));

    let mut duplicate_member = StateFacts::from_graph(&value.graph);
    duplicate_member.hyperedges[0].2.push(owners);
    assert_eq!(
        stable_state::encode_stable_graph_state(&duplicate_member, &resolver),
        Err(StableIdentityError::InvalidHyperedge {
            hyperedge: duplicate_member.hyperedges[0].0,
        })
    );

    let mut empty_hyperedge = StateFacts::from_graph(&value.graph);
    empty_hyperedge.hyperedges[0].2.clear();
    assert!(matches!(
        stable_state::encode_stable_graph_state(&empty_hyperedge, &resolver),
        Err(StableIdentityError::InvalidHyperedge { .. })
    ));

    let mut unknown_member = StateFacts::from_graph(&value.graph);
    unknown_member.hyperedges[0].2[0] = NodeId(999);
    assert!(matches!(
        stable_state::encode_stable_graph_state(&unknown_member, &resolver),
        Err(StableIdentityError::InvalidHyperedge { .. })
    ));
}

#[test]
fn stable_graph_state_refuses_non_finite_values_and_strength_aliases() {
    let value = state_fixture::<MemoryGraph>(false);
    let resolver = StableElementResolver::seal(
        &value.graph,
        "demo/world",
        &value.node_names,
        &value.hyperedge_names,
    )
    .expect("the fixture seals the prepared period");
    let workers = *value
        .node_names
        .iter()
        .find_map(|(node, name)| (name == "workers").then_some(node))
        .expect("the fixture yields the searched value");
    let owners = *value
        .node_names
        .iter()
        .find_map(|(node, name)| (name == "owners").then_some(node))
        .expect("the fixture yields the searched value");

    let mut non_finite = value.graph.clone();
    non_finite
        .update_node(workers, "class/wage", f64::INFINITY)
        .expect("the fixture node carries the authored attribute");
    assert_eq!(
        stable_state::encode_stable_graph_state(&non_finite, &resolver),
        Err(StableIdentityError::NonFiniteValue {
            section: "node f64 attributes",
        })
    );

    let mut nan = StateFacts::from_graph(&value.graph);
    nan.hyperedge_f64[0].2 = f64::NAN;
    assert_eq!(
        stable_state::encode_stable_graph_state(&nan, &resolver),
        Err(StableIdentityError::NonFiniteValue {
            section: "hyperedge f64 attributes",
        })
    );

    let mut invalid = StateFacts::from_graph(&value.graph);
    invalid.edge_f64 = vec![(
        "solidarity".to_owned(),
        workers,
        owners,
        "solidarity/strength".to_owned(),
        1.0,
    )];
    assert_eq!(
        stable_state::encode_stable_graph_state(&invalid, &resolver),
        Err(StableIdentityError::StrengthAttribute)
    );
}

/// Two nations over the same two groups, with a value on three memberships.
fn membership_store(valued: bool) -> StateFixture<HypergraphStore> {
    let mut graph = HypergraphStore::default();
    let a = graph
        .add_node("group")
        .expect("the fixture adds a node with a registered kind");
    let b = graph
        .add_node("group")
        .expect("the fixture adds a node with a registered kind");
    let first = graph
        .add_hyperedge("nation", &[a, b])
        .expect("the fixture graph admits the authored hyperedge");
    let second = graph
        .add_hyperedge("nation", &[a, b])
        .expect("the fixture graph admits the authored hyperedge");
    if valued {
        for (hyperedge, member, value) in [(first, a, 3.0), (second, a, 7.0), (first, b, -0.5)] {
            graph
                .update_membership_attribute(hyperedge, member, "nation/households", value)
                .expect("the fixture membership carries the authored value");
        }
    }
    StateFixture {
        graph,
        node_names: HashMap::from([(a, "group-a".to_owned()), (b, "group-b".to_owned())]),
        hyperedge_names: HashMap::from([
            (first, "nation-1".to_owned()),
            (second, "nation-2".to_owned()),
        ]),
    }
}

fn membership_state(
    value: &StateFixture<HypergraphStore>,
) -> (StableElementResolver, StableGraphState) {
    let resolver = StableElementResolver::seal(
        &value.graph,
        "demo/world",
        &value.node_names,
        &value.hyperedge_names,
    )
    .expect("the fixture seals the prepared period");
    let state = stable_state::encode_stable_graph_state(&value.graph, &resolver)
        .expect("the fixture graph encodes its stable state");
    (resolver, state)
}

#[test]
fn a_membership_free_stable_graph_keeps_its_bytes() {
    let value = state_fixture::<MemoryGraph>(false);
    let state = stable_state(&value);
    assert_eq!(state.rows().membership_f64().len(), 0);
    // Section 0x08 is the last: no ninth section, not even a zero count.
    let tail = [
        &[0x08_u8][..],
        &1_u32.to_be_bytes(),
        &str32("coalition-a"),
        &str32("coalition/cohesion"),
        &0.25_f64.to_bits().to_be_bytes(),
    ]
    .concat();
    assert!(identity(&state).ends_with(&tail));
    // And the bytes are the pinned array of the eight-section test, whole.
    assert_eq!(identity(&state), eight_section_pinned_bytes());
    let decoded =
        StableGraphState::decode(state.stored_bytes()).expect("a membership-free state decodes");
    assert_eq!(decoded, state);
}

#[test]
fn the_ninth_section_is_pinned_byte_for_byte() {
    let mut value = state_fixture::<MemoryGraph>(false);
    let (coalition, workers) = (
        *value
            .hyperedge_names
            .keys()
            .next()
            .expect("the fixture has one hyperedge"),
        *value
            .node_names
            .iter()
            .find(|(_, name)| name.as_str() == "workers")
            .expect("the fixture has workers")
            .0,
    );
    value
        .graph
        .update_membership_attribute(coalition, workers, "coalition/households", 2.5)
        .expect("the fixture membership carries the authored value");
    let state = stable_state(&value);
    let tail = [
        &[0x09_u8][..],
        &1_u32.to_be_bytes(),
        &str32("coalition-a"),
        &str32("workers"),
        &str32("coalition/households"),
        &2.5_f64.to_bits().to_be_bytes(),
    ]
    .concat();
    assert!(identity(&state).ends_with(&tail));
    assert_eq!(
        state.rows().membership_f64(),
        &[(
            "coalition-a".to_owned(),
            "workers".to_owned(),
            "coalition/households".to_owned(),
            2.5_f64.to_bits()
        )]
    );
}

#[test]
fn membership_values_round_trip_through_stable_bytes_and_restore() {
    let source = membership_store(true);
    let (_, state) = membership_state(&source);
    assert_eq!(state.rows().membership_f64().len(), 3);
    let decoded =
        StableGraphState::decode(state.stored_bytes()).expect("the encoded state decodes");
    assert_eq!(decoded, state);

    let mut target = membership_store(false);
    let (resolver, bare) = membership_state(&target);
    assert_eq!(bare.rows().membership_f64().len(), 0);
    target
        .graph
        .restore_stable_state(&resolver, &decoded)
        .expect("the same topology accepts the checkpoint");
    assert_eq!(
        target
            .graph
            .state_hash()
            .expect("the restored store hashes"),
        source.graph.state_hash().expect("the source store hashes"),
    );
    let (_, again) = membership_state(&target);
    assert_eq!(identity(&again), identity(&state));
}

#[test]
fn membership_amounts_round_trip_through_stable_bytes_and_restore_and_clear() {
    let mut source = membership_store(true);
    let named = |value: &StateFixture<HypergraphStore>, nation: &str, group: &str| {
        let id = *value
            .hyperedge_names
            .iter()
            .find(|(_, name)| name.as_str() == nation)
            .expect("the fixture names the nation")
            .0;
        let node = *value
            .node_names
            .iter()
            .find(|(_, name)| name.as_str() == group)
            .expect("the fixture names the group")
            .0;
        (id, node)
    };
    // An odd amount over 2^53 micro-units, and one on a membership with no binary64 value.
    let wages = Currency::from_micro_units(319_502_463_680_743_201);
    for (nation, group, amount) in [
        ("nation-1", "group-a", wages),
        ("nation-2", "group-b", Currency::from_micro_units(9)),
    ] {
        let (hyperedge, member) = named(&source, nation, group);
        source
            .graph
            .update_membership_currency(hyperedge, member, "nation/wages", amount)
            .expect("the fixture membership carries the authored amount");
    }
    let (_, state) = membership_state(&source);
    assert_eq!(state.rows().membership_f64().len(), 3);
    assert_eq!(
        state.rows().membership_currency(),
        [
            (
                "nation-1".to_owned(),
                "group-a".to_owned(),
                "nation/wages".to_owned(),
                319_502_463_680_743_201
            ),
            (
                "nation-2".to_owned(),
                "group-b".to_owned(),
                "nation/wages".to_owned(),
                9
            ),
        ]
    );
    let tail = [
        &str32("nation-2")[..],
        &str32("group-b"),
        &str32("nation/wages"),
        &9_i128.to_be_bytes(),
    ]
    .concat();
    assert!(identity(&state).ends_with(&tail));
    let decoded =
        StableGraphState::decode(state.stored_bytes()).expect("the encoded state decodes");
    assert_eq!(decoded, state);

    let mut target = membership_store(false);
    let (resolver, bare) = membership_state(&target);
    target
        .graph
        .restore_stable_state(&resolver, &decoded)
        .expect("the same topology accepts the checkpoint");
    assert_eq!(
        target
            .graph
            .state_hash()
            .expect("the restored store hashes"),
        source.graph.state_hash().expect("the source store hashes"),
    );
    let (hyperedge, member) = named(&target, "nation-1", "group-a");
    assert_eq!(
        target
            .graph
            .membership_attribute_currency(hyperedge, member, "nation/wages"),
        Ok(wages)
    );
    let (_, again) = membership_state(&target);
    assert_eq!(identity(&again), identity(&state));

    // A restore from a source with no amount leaves none in the live store.
    target
        .graph
        .restore_stable_state(&resolver, &bare)
        .expect("the same topology accepts the checkpoint");
    assert_eq!(target.graph.all_membership_currency_attributes().len(), 0);
    assert_eq!(target.graph.all_membership_attributes().len(), 0);
}

#[test]
fn a_restore_clears_values_the_source_does_not_carry() {
    let source = membership_store(false);
    let (_, bare) = membership_state(&source);
    let mut live = membership_store(true);
    let (resolver, _) = membership_state(&live);
    let (hyperedge, member) = {
        let id = *live
            .hyperedge_names
            .iter()
            .find(|(_, name)| name.as_str() == "nation-1")
            .expect("nation-1")
            .0;
        let node = *live
            .node_names
            .iter()
            .find(|(_, name)| name.as_str() == "group-a")
            .expect("group-a")
            .0;
        (id, node)
    };
    assert_eq!(
        live.graph
            .membership_attribute(hyperedge, member, "nation/households"),
        Ok(3.0)
    );
    live.graph
        .restore_stable_state(&resolver, &bare)
        .expect("the same topology accepts the checkpoint");
    let error = live
        .graph
        .membership_attribute(hyperedge, member, "nation/households")
        .expect_err("no value of the live store survives a restore");
    assert!(error.message.contains("never written"), "{}", error.message);
    assert_eq!(live.graph.all_membership_attributes().len(), 0);
}

#[test]
fn a_refused_restore_changes_nothing_in_the_store() {
    // The source has the same two nations but a third group, so the topology
    // differs and the restore is refused. The live store carries values and
    // the source carries other values: after the refusal nothing moved.
    let mut source = membership_store(true);
    let extra = source
        .graph
        .add_node("group")
        .expect("the fixture adds a node with a registered kind");
    source.node_names.insert(extra, "group-c".to_owned());
    let (_, foreign) = membership_state(&source);

    let mut live = membership_store(false);
    let nation = *live
        .hyperedge_names
        .iter()
        .find(|(_, name)| name.as_str() == "nation-1")
        .expect("nation-1")
        .0;
    let group = *live
        .node_names
        .iter()
        .find(|(_, name)| name.as_str() == "group-a")
        .expect("group-a")
        .0;
    live.graph
        .update_membership_attribute(nation, group, "nation/households", 11.0)
        .expect("the fixture membership carries the authored value");
    let (resolver, _) = membership_state(&live);
    let before = live.graph.state_hash().expect("the live store hashes");

    assert_eq!(
        live.graph.restore_stable_state(&resolver, &foreign),
        Err(StableIdentityError::TopologyChanged)
    );
    assert_eq!(
        live.graph.state_hash().expect("the live store hashes"),
        before
    );
    assert_eq!(
        live.graph
            .membership_attribute(nation, group, "nation/households"),
        Ok(11.0)
    );
}
