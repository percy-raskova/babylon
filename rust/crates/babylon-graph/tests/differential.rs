//! The differential harness — Phase C Task 8. A fixed operation script
//! applied to a [`MemoryGraph`] and a [`HypergraphStore`] IN LOCKSTEP,
//! asserting `encode_state().as_bytes()` equality after EVERY SINGLE
//! operation, not only at the end.
//!
//! Bytes rather than hashes on purpose (`StateEncoder::as_bytes` exists for
//! exactly this): a hash says the two states differ; the bytes say WHERE —
//! which section, which entry. A one-encoder design (`CanonicalState`,
//! Phase A Task 1) means a divergence here can only be the two stores
//! REPORTING different facts through `all_nodes`/`all_attributes`/
//! `all_edges`/`all_hyperedges`/`all_edge_attributes` — never a difference
//! in how the bytes get written, because both stores share the identical
//! `encode_state` body.

use babylon_graph::allocator_state::AllocatorState;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::memory::MemoryGraph;
use babylon_graph::state_hash::CanonicalState;
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_kernel::currency::Currency;

/// Drives one `GraphSubstrate + CanonicalState` operation against both
/// stores at once and asserts their canonical bytes agree immediately
/// after — a divergence fails at the FIRST operation that caused it, never
/// only at the end.
struct Twin {
    memory: MemoryGraph,
    hyper: HypergraphStore,
    step: usize,
}

impl Twin {
    fn new() -> Self {
        Self {
            memory: MemoryGraph::new(),
            hyper: HypergraphStore::new(),
            step: 0,
        }
    }

    fn assert_synced(&mut self, label: &str) {
        self.step += 1;
        let memory_bytes = self
            .memory
            .encode_state()
            .expect("the graph encodes its canonical state");
        let hyper_bytes = self
            .hyper
            .encode_state()
            .expect("the graph encodes its canonical state");
        assert_eq!(
            memory_bytes.as_bytes(),
            hyper_bytes.as_bytes(),
            "canonical bytes diverged at step {} ({label}) — MemoryGraph and \
             HypergraphStore reported different facts",
            self.step
        );
    }

    fn add_node(&mut self, node_type: &str) -> NodeId {
        let m = self
            .memory
            .add_node(node_type)
            .expect("the fixture adds a node with a registered kind");
        let h = self
            .hyper
            .add_node(node_type)
            .expect("the fixture adds a node with a registered kind");
        assert_eq!(m, h, "identity minting diverged at step {}", self.step + 1);
        self.assert_synced("add_node");
        m
    }

    fn update_node(&mut self, id: NodeId, attribute: &str, value: f64) {
        self.memory
            .update_node(id, attribute, value)
            .expect("the fixture node carries the authored attribute");
        self.hyper
            .update_node(id, attribute, value)
            .expect("the fixture node carries the authored attribute");
        self.assert_synced("update_node");
    }

    fn add_edge(&mut self, edge_type: &str, from: NodeId, to: NodeId, strength: f64) {
        self.memory
            .add_edge(edge_type, from, to, strength)
            .expect("the fixture graph admits the authored edge");
        self.hyper
            .add_edge(edge_type, from, to, strength)
            .expect("the fixture graph admits the authored edge");
        self.assert_synced("add_edge");
    }

    /// T3 (ADR198 R1-R3, issue #560): the edge-attribute write op. Riding the
    /// same per-operation byte-equality assertion as every other op is what
    /// proves the two stores' FIFTH-section facts agree — including the
    /// strength fork (a `/strength` write must move section `0x03` on both,
    /// never mint a `0x05` row on either).
    fn update_edge(
        &mut self,
        edge_type: &str,
        from: NodeId,
        to: NodeId,
        attribute: &str,
        value: f64,
    ) {
        self.memory
            .update_edge(edge_type, from, to, attribute, value)
            .expect("the fixture edge carries the authored attribute");
        self.hyper
            .update_edge(edge_type, from, to, attribute, value)
            .expect("the fixture edge carries the authored attribute");
        self.assert_synced("update_edge");
    }

    fn remove_edge(&mut self, edge_type: &str, from: NodeId, to: NodeId) {
        self.memory
            .remove_edge(edge_type, from, to)
            .expect("the fixture edge exists before removal");
        self.hyper
            .remove_edge(edge_type, from, to)
            .expect("the fixture edge exists before removal");
        self.assert_synced("remove_edge");
    }

    fn add_hyperedge(&mut self, hyperedge_type: &str, members: &[NodeId]) -> HyperedgeId {
        let m = self
            .memory
            .add_hyperedge(hyperedge_type, members)
            .expect("the fixture graph admits the authored hyperedge");
        let h = self
            .hyper
            .add_hyperedge(hyperedge_type, members)
            .expect("the fixture graph admits the authored hyperedge");
        assert_eq!(
            m,
            h,
            "hyperedge identity minting diverged at step {}",
            self.step + 1
        );
        self.assert_synced("add_hyperedge");
        m
    }

    /// Amendment AG (i): a membership write, applied to both stores; the
    /// two must read back the same value as well as agree on every byte.
    fn update_membership_attribute(
        &mut self,
        id: HyperedgeId,
        member: NodeId,
        attribute: &str,
        value: f64,
    ) {
        self.memory
            .update_membership_attribute(id, member, attribute, value)
            .expect("the fixture membership carries the authored field");
        self.hyper
            .update_membership_attribute(id, member, attribute, value)
            .expect("the fixture membership carries the authored field");
        assert_eq!(
            self.memory.membership_attribute(id, member, attribute),
            self.hyper.membership_attribute(id, member, attribute),
            "the two stores read a membership value differently"
        );
        self.assert_synced("update_membership_attribute");
    }

    /// D2 (PR #494 adversarial review): the ONE mutating `GraphSubstrate`
    /// method the original script never drove — and the one touching all
    /// three structures `add_hyperedge` also touches but `remove_node`'s
    /// cascade exercises only indirectly (the Levi store, the
    /// `hyperedge_keys` reverse map, and the `hyperedge_type_index`).
    fn remove_hyperedge(&mut self, id: HyperedgeId) {
        self.memory
            .remove_hyperedge(id)
            .expect("the fixture hyperedge exists before removal");
        self.hyper
            .remove_hyperedge(id)
            .expect("the fixture hyperedge exists before removal");
        self.assert_synced("remove_hyperedge");
    }

    fn remove_node(&mut self, id: NodeId) {
        self.memory
            .remove_node(id)
            .expect("the fixture node exists before removal");
        self.hyper
            .remove_node(id)
            .expect("the fixture node exists before removal");
        self.assert_synced("remove_node");
    }
}

#[test]
fn canonical_bytes_agree_after_every_operation_in_a_mixed_script() {
    let mut twin = Twin::new();

    // Node adds across a decade boundary (delta §4 CD5's numeric-vs-
    // lexicographic hazard) — 13 nodes, so NodeId(10) exists.
    let mut nodes = Vec::with_capacity(13);
    for i in 0..13 {
        let ty = if i % 3 == 0 {
            "territory"
        } else {
            "social_class"
        };
        nodes.push(twin.add_node(ty));
    }

    // Attribute writes including -0.0 and a value that ROUNDS to it
    // (upstream arithmetic producing a signed zero), plus ordinary values.
    twin.update_node(nodes[0], "wealth", -0.0);
    twin.update_node(nodes[1], "wealth", -(0.0_f64)); // computed negation, rounds to -0.0
    twin.update_node(nodes[2], "wealth", 0.0);
    twin.update_node(nodes[10], "wealth", 42.5);
    twin.update_node(nodes[10], "value_produced", 1_000_000.25);

    // Typed edges across THREE types, declared in an order that fights
    // ascending (source, target) — high source id first, mixed types.
    twin.add_edge("wages", nodes[12], nodes[0], 1.0);
    twin.add_edge("solidarity", nodes[5], nodes[1], 0.5);
    twin.add_edge("tribute", nodes[9], nodes[2], 0.25);
    twin.add_edge("wages", nodes[3], nodes[0], 0.75);
    twin.add_edge("solidarity", nodes[1], nodes[5], 0.9); // reverse of the pair above

    // T3 (ADR198 R1-R3): edge-attribute writes — a deffield-declared field
    // on two different edge types, a `-0.0` (the fifth section inherits the
    // sign-bit canonicalization), and a STRENGTH-fork write proving both
    // stores route it to section 0x03, never a shadow 0x05 row. The
    // removals below then exercise the cascade: remove_edge and remove_node
    // must shrink the two stores' fifth sections in lockstep.
    twin.update_edge("solidarity", nodes[5], nodes[1], "solidarity/tension", 0.7);
    twin.update_edge("wages", nodes[12], nodes[0], "wages/value-flow", 1_234.5);
    twin.update_edge("tribute", nodes[9], nodes[2], "tribute/rate", -0.0);
    twin.update_edge(
        "solidarity",
        nodes[1],
        nodes[5],
        "solidarity/strength",
        0.95,
    );

    // Hyperedges: one of a SINGLE member, one of MANY with declared order
    // reversed against id order.
    twin.add_hyperedge("household", &[nodes[7]]);
    twin.add_hyperedge(
        "economic_sector",
        &[nodes[12], nodes[9], nodes[5], nodes[1]],
    );
    twin.add_hyperedge("economic_sector", &[nodes[2], nodes[0]]);
    // Amendment AG (i): membership values on a hyperedge whose members none of
    // the removals below touch, so both stores must keep them through the
    // cascades and the direct removal (they are compared in section 0x08).
    let sector = twin.add_hyperedge("economic_sector", &[nodes[8], nodes[10]]);
    twin.update_membership_attribute(sector, nodes[8], "sector/weight", 0.5);
    twin.update_membership_attribute(sector, nodes[10], "sector/weight", 0.25);
    // D2: a hyperedge over members NONE of which the removals below touch,
    // so its own explicit removal (not a remove_node cascade) is what
    // exercises the direct path.
    let directly_removed = twin.add_hyperedge("economic_sector", &[nodes[3], nodes[4], nodes[6]]);

    // Removals exercising the CASCADE (a multi-member hyperedge shrinks,
    // dyadic edges and attributes go with the node), the LAST-MEMBER case
    // (the single-member "household" hyperedge disappears whole), and the
    // DIRECT removal path (remove_hyperedge itself, not a remove_node
    // side effect) — the only mutating GraphSubstrate method touching all
    // three novel structures (the Levi store, the hyperedge_keys reverse
    // map, the hyperedge_type_index) that a cascade-only script would
    // never drive.
    twin.remove_edge("wages", nodes[12], nodes[0]);
    twin.remove_node(nodes[1]); // in "economic_sector" (multi) + two edges + an attribute
    twin.remove_node(nodes[7]); // sole member of "household" — last-member removal
    twin.remove_hyperedge(directly_removed);

    // One more add after the cascade, to prove minting still agrees post-removal.
    let extra = twin.add_node("organization");
    twin.add_edge("membership", extra, nodes[10], 1.0);
    // …and an edge-attribute write on the freshly minted edge, so the fifth
    // section's post-cascade growth is compared too (the cascade legs above
    // already shrank it: nodes[1]'s removal took solidarity/tension, the
    // wages removal took wages/value-flow).
    twin.update_edge("membership", extra, nodes[10], "membership/accrual", 0.1);
}

/// Both stores close the gaps that cut hyperedges leave, in the same order, and keep all that the
/// standing ones carry (ADR501 S8). A second time changes nothing.
#[test]
fn both_stores_number_the_standing_hyperedges_alike() {
    fn build<G: GraphSubstrate>(graph: &mut G) -> Vec<HyperedgeId> {
        let groups: Vec<NodeId> = (0..4)
            .map(|_| graph.add_node("SOCIAL_CLASS").expect("room for a group"))
            .collect();
        let ties: Vec<HyperedgeId> = (1..=4)
            .map(|size| {
                graph
                    .add_hyperedge("KITCHEN", &groups[..size])
                    .expect("the members stand")
            })
            .collect();
        for (tie, hours) in ties.iter().zip([1.0, 2.0, 3.0, 4.0]) {
            graph
                .update_hyperedge_attribute(*tie, "kitchen/hours", hours)
                .expect("the tie stands");
            graph
                .update_membership_attribute(*tie, groups[0], "kitchen/share", -hours)
                .expect("the first group is in every tie");
            graph
                .update_membership_currency(
                    *tie,
                    groups[0],
                    "kitchen/paid",
                    Currency::from_micro_units(7),
                )
                .expect("the first group is in every tie");
        }
        graph.remove_hyperedge(ties[0]).expect("the tie stands");
        graph.remove_hyperedge(ties[2]).expect("the tie stands");
        ties
    }

    let (mut memory, mut hyper) = (MemoryGraph::new(), HypergraphStore::new());
    let ties = build(&mut memory);
    assert_eq!(build(&mut hyper), ties);
    for former in [vec![ties[1], ties[3]], vec![HyperedgeId(0), HyperedgeId(1)]] {
        assert_eq!(memory.renumber_hyperedges(), Ok(former.clone()));
        assert_eq!(hyper.renumber_hyperedges(), Ok(former));
        assert_eq!(
            memory.encode_state().expect("a sound graph").as_bytes(),
            hyper.encode_state().expect("a sound graph").as_bytes()
        );
        assert_eq!(memory.allocator_cursors(), hyper.allocator_cursors());
        assert_eq!(hyper.allocator_cursors().next_hyperedge, 2);
        assert_eq!(
            hyper.hyperedges("KITCHEN"),
            [HyperedgeId(0), HyperedgeId(1)]
        );
        assert_eq!(
            hyper.hyperedge_attribute(HyperedgeId(1), "kitchen/hours"),
            Ok(4.0)
        );
        assert_eq!(
            hyper.membership_attribute(HyperedgeId(0), NodeId(0), "kitchen/share"),
            Ok(-2.0)
        );
    }
}
