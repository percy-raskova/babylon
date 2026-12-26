use super::{
    AdmittedGraph, GraphComponentDigest, GraphComponentDigests, GraphKeyframe,
    GraphSectionReference, KeyframeRefusal, StoredKeyframe, GRAPH_COMPONENT_COUNT,
    KEYFRAME_CODEC_ZSTD,
};
use crate::semantic_batches::{self, StableGraphRowRef};
use crate::storage_compression;
use babylon_graph::stable_state::{self, StableGraphState, StableGraphStateRowsInput};
use babylon_kernel::content_digest;
use sha2::{Digest as _, Sha256};

const SCOPE: &str = "demo/keyframe";

fn bits(value: f64) -> u64 {
    value.to_bits()
}

/// A graph with every kind of row, whose names differ in length so that key order is not the
/// order of the names alone.
fn graph() -> StableGraphState {
    let names = ["b", "aa", "ccc", "household-2", "household-10"];
    stable_state::compose_stable_graph_state_from_rows(
        SCOPE,
        StableGraphStateRowsInput {
            nodes: names
                .iter()
                .map(|name| ((*name).to_owned(), "SOCIAL_CLASS".to_owned()))
                .collect(),
            node_f64: names
                .iter()
                .flat_map(|name| {
                    [
                        ((*name).to_owned(), "z/x".to_owned(), bits(1.5)),
                        ((*name).to_owned(), "a/longer".to_owned(), bits(2.0)),
                    ]
                })
                .collect(),
            edges: vec![
                ("TIES".into(), "b".into(), "aa".into(), bits(0.5)),
                ("TIES".into(), "aa".into(), "b".into(), bits(0.25)),
            ],
            hyperedges: vec![
                (
                    "workforce-b".into(),
                    "WORKFORCE".into(),
                    vec!["b".into(), "household-10".into(), "household-2".into()],
                ),
                ("class-1".into(), "CLASS".into(), vec!["household-2".into()]),
            ],
            edge_f64: vec![(
                "TIES".into(),
                "b".into(),
                "aa".into(),
                "ties/weight".into(),
                bits(3.0),
            )],
            node_currency: vec![("ccc".into(), "cash/balance".into(), -7)],
            hyperedge_f64: vec![("class-1".into(), "class/relation".into(), bits(0.0))],
            membership_f64: vec![
                (
                    "workforce-b".into(),
                    "household-2".into(),
                    "workforce/employed".into(),
                    bits(4.0),
                ),
                (
                    "workforce-b".into(),
                    "household-10".into(),
                    "workforce/employed".into(),
                    bits(5.0),
                ),
            ],
            cursors: None,
            membership_currency: vec![(
                "workforce-b".into(),
                "household-2".into(),
                "workforce/wages".into(),
                12,
            )],
        },
    )
    .expect("the fixture rows compose a stable graph")
}

fn keyframe(graph: &StableGraphState) -> StoredKeyframe {
    let composed = GraphKeyframe::compose(graph).expect("the fixture graph compresses");
    StoredKeyframe {
        codec: KEYFRAME_CODEC_ZSTD,
        decoded_length: composed.decoded_length,
        decoded_sha256: composed.decoded_sha256,
        frame: composed.frame,
    }
}

fn reference(graph: &StableGraphState) -> GraphSectionReference {
    GraphSectionReference {
        decoded_length: graph.stored_bytes().len(),
        sha256: content_digest::sha256_of(graph.stored_bytes()),
    }
}

/// Each digest summarizes exactly the v1 rows of its tag, in the order and frames the whole
/// graph family of `committed_material_tick_v3` held them.
#[test]
fn each_digest_hashes_the_v1_row_frames_of_its_component() {
    let graph = graph();
    let digests = GraphComponentDigests::compose(graph.rows()).expect("the graph digests");
    let (rows, _) = semantic_batches::compose_graph_rows_with_encoder(
        graph.rows(),
        &mut |row: StableGraphRowRef<'_>| row.encode(),
    )
    .expect("the v1 rows compose");
    for (tag, component) in (1_u8..).zip(digests.components()) {
        let mut hash = Sha256::new();
        let mut count = 0_u64;
        let mut body = 0_u64;
        // The tag is the last byte of the key prefix: domain, layout, family and producer.
        let prefix = b"babylon.committed-tick-row-key.v1\0".len() + 4 + 2;
        for row in rows.iter().filter(|row| row.key()[prefix] == tag) {
            for part in [row.key(), row.payload()] {
                hash.update(u32::try_from(part.len()).expect("small").to_be_bytes());
                hash.update(part);
            }
            count += 1;
            body += 8 + u64::try_from(row.key().len() + row.payload().len()).expect("small");
        }
        assert_ne!(count, 0, "the fixture holds rows of component {tag}");
        assert_eq!(
            *component,
            GraphComponentDigest {
                row_count: count,
                body_bytes: body,
                sha256: hash.finalize().into(),
            },
            "component {tag}"
        );
    }
    assert_eq!(
        digests.row_count(),
        Some(u32::try_from(rows.len()).expect("small"))
    );
    let (digest_rows, body) = digests.rows().expect("nine digest rows");
    assert_eq!(digest_rows.len(), GRAPH_COMPONENT_COUNT);
    assert!(digest_rows
        .windows(2)
        .all(|pair| pair[0].key() < pair[1].key()));
    assert_eq!(
        body,
        digest_rows
            .iter()
            .map(|row| 8 + row.key().len() + row.payload().len())
            .sum::<usize>()
    );
}

#[test]
fn the_tail_authenticates_its_keyframe_against_the_checkpoint_and_the_digests() {
    let graph = graph();
    let digests = GraphComponentDigests::compose(graph.rows()).expect("the graph digests");
    let admitted = keyframe(&graph)
        .admit(SCOPE, reference(&graph), &digests)
        .expect("the tail's keyframe authenticates");
    assert_eq!(admitted, graph);
    let full = AdmittedGraph::full(SCOPE, &digests, admitted).expect("the graph is admitted");
    assert_eq!(full.whole(), Some(&graph));
    let view = full.node_view();
    assert_eq!(view.nodes, graph.rows().nodes());
    assert_eq!(view.node_currency, Some(graph.rows().node_currency()));
}

#[test]
fn a_past_period_without_its_keyframe_authenticates_its_node_rows() {
    let graph = graph();
    let digests = GraphComponentDigests::compose(graph.rows()).expect("the graph digests");
    // The node chunks return the rows in name order, not key order.
    let mut nodes = graph.rows().nodes().to_vec();
    nodes.sort();
    let mut node_f64 = graph.rows().node_f64().to_vec();
    node_f64.sort();
    let admitted =
        AdmittedGraph::nodes(SCOPE, &digests, nodes, node_f64).expect("the node rows authenticate");
    assert_eq!(admitted.whole(), None);
    assert_eq!(admitted.scenario_scope(), SCOPE);
    assert_eq!(admitted.digests(), &digests);
    let view = admitted.node_view();
    assert_eq!(view.nodes.len(), graph.rows().nodes().len());
    assert_eq!(view.node_currency, None);
}

#[test]
fn a_tampered_digest_row_is_refused() {
    let graph = graph();
    let digests = GraphComponentDigests::compose(graph.rows()).expect("the graph digests");
    for component in 0..GRAPH_COMPONENT_COUNT {
        let mut tampered = *digests.components();
        tampered[component].sha256[0] ^= 1;
        let tampered = GraphComponentDigests::from_components(&tampered);
        assert_eq!(
            keyframe(&graph).admit(SCOPE, reference(&graph), &tampered),
            Err(KeyframeRefusal::Digests),
            "component {}",
            component + 1
        );
        let past = AdmittedGraph::nodes(
            SCOPE,
            &tampered,
            graph.rows().nodes().to_vec(),
            graph.rows().node_f64().to_vec(),
        );
        assert_eq!(
            past.map(|_| ()),
            if component < 2 {
                Err(KeyframeRefusal::Digests)
            } else {
                Ok(())
            },
            "a past period proves only its node components, 1 and 2"
        );
    }
    let mut counted = *digests.components();
    counted[0].row_count += 1;
    assert_eq!(
        AdmittedGraph::nodes(
            SCOPE,
            &GraphComponentDigests::from_components(&counted),
            graph.rows().nodes().to_vec(),
            graph.rows().node_f64().to_vec(),
        )
        .map(|_| ()),
        Err(KeyframeRefusal::Digests)
    );
}

#[test]
fn a_keyframe_that_names_other_bytes_than_the_checkpoint_is_refused() {
    let graph = graph();
    let digests = GraphComponentDigests::compose(graph.rows()).expect("the graph digests");
    let mut other = reference(&graph);
    other.sha256[31] ^= 1;
    assert_eq!(
        keyframe(&graph).admit(SCOPE, other, &digests),
        Err(KeyframeRefusal::Reference)
    );
    let mut longer = reference(&graph);
    longer.decoded_length += 1;
    assert_eq!(
        keyframe(&graph).admit(SCOPE, longer, &digests),
        Err(KeyframeRefusal::Reference)
    );
    // A keyframe row that claims the checkpoint's digest over other bytes fails its frame.
    let mut forged = keyframe(&graph);
    forged.frame = storage_compression::compress_exact_at(b"other bytes", 64, 3).expect("small");
    assert_eq!(
        forged.admit(SCOPE, reference(&graph), &digests),
        Err(KeyframeRefusal::Frame)
    );
    let mut codec = keyframe(&graph);
    codec.codec = 1;
    assert_eq!(
        codec.admit(SCOPE, reference(&graph), &digests),
        Err(KeyframeRefusal::Codec)
    );
    let mut negative = keyframe(&graph);
    negative.decoded_length = -1;
    assert_eq!(
        negative.admit(SCOPE, reference(&graph), &digests),
        Err(KeyframeRefusal::Length)
    );
    assert_eq!(
        keyframe(&graph).admit("demo/other", reference(&graph), &digests),
        Err(KeyframeRefusal::Graph)
    );
}

#[test]
fn a_keyframe_whose_graph_differs_from_the_stored_digests_is_refused() {
    let graph = graph();
    let mut changed_rows = graph.rows().clone();
    let other = stable_state::compose_stable_graph_state_from_rows(
        SCOPE,
        StableGraphStateRowsInput {
            nodes: changed_rows.nodes().to_vec(),
            node_f64: changed_rows.node_f64().to_vec(),
            edges: changed_rows.edges().to_vec(),
            hyperedges: changed_rows.hyperedges().to_vec(),
            edge_f64: changed_rows.edge_f64().to_vec(),
            node_currency: changed_rows.node_currency().to_vec(),
            hyperedge_f64: changed_rows.hyperedge_f64().to_vec(),
            membership_f64: changed_rows.membership_f64().to_vec(),
            cursors: None,
            membership_currency: vec![(
                "workforce-b".into(),
                "household-2".into(),
                "workforce/wages".into(),
                13,
            )],
        },
    )
    .expect("the changed rows compose");
    changed_rows = other.rows().clone();
    assert_ne!(&changed_rows, graph.rows());
    // The period stored the digests of `graph`, but its keyframe and checkpoint name `other`.
    let stored = GraphComponentDigests::compose(graph.rows()).expect("the graph digests");
    assert_eq!(
        keyframe(&other).admit(SCOPE, reference(&other), &stored),
        Err(KeyframeRefusal::Digests)
    );
    let decoded = GraphComponentDigests::compose(other.rows()).expect("the other digests");
    assert_eq!(
        stored.components()[..8],
        decoded.components()[..8],
        "only the membership money component differs"
    );
}

/// Committing period T keeps the keyframes of T and T-1: the prune statement deletes below
/// `T - 1`, and the schema refuses deleting the committed tail's keyframe.
#[test]
fn committing_a_period_deletes_only_the_keyframes_before_the_one_before_it() {
    let prune = crate::runtime::PRUNE_GRAPH_KEYFRAMES;
    assert!(prune.starts_with("DELETE FROM babylon_state.graph_keyframe_v1 "));
    assert!(prune.ends_with("WHERE campaign_id = $1::uuid AND resolve_tick < $2::bigint - 1"));
    let kept = |committing: i64| -> Vec<i64> {
        (1..=committing)
            .filter(|keyframe| *keyframe >= committing - 1)
            .collect()
    };
    assert_eq!(kept(1), vec![1]);
    assert_eq!(kept(2), vec![1, 2]);
    assert_eq!(kept(3), vec![2, 3]);
    assert_eq!(kept(9), vec![8, 9]);
    let schema = include_str!("../migrations/current_schema.sql");
    assert!(schema.contains("CREATE TABLE babylon_state.graph_keyframe_v1 ("));
    assert!(schema.contains("CREATE TABLE babylon_state.graph_component_digest_v1 ("));
    assert!(schema.contains("MESSAGE='graph_keyframe_tail_delete'"));
    assert!(schema.contains("MESSAGE='graph_component_digest_missing'"));
    assert!(schema.contains("MESSAGE='graph_keyframe_missing'"));
    assert!(schema.contains(
        "CONSTRAINT tick_commit_envelope_layout_v4 CHECK ((envelope_layout_version = 4))"
    ));
}
