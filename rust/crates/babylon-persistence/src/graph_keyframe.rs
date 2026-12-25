//! The stored form of a period's stable graph (`committed_material_tick_v4`).
//!
//! Every committed period keeps nine component digests: for each of the nine kinds of v1 graph
//! row, the row count, the body bytes and the SHA-256 of the row frames that kind would emit in
//! the graph family of `committed_material_tick_v3`. The digests bind the period's envelope
//! without the rows. Only the tail and the period before it keep the whole graph, as one zstd
//! keyframe of the stable graph state's stored bytes; every period keeps its node rows.
use std::cmp::Ordering;
use std::collections::TryReserveError;

use babylon_graph::stable_state::{
    StableGraphNodeCurrencyRow, StableGraphNodeF64Row, StableGraphNodeRow, StableGraphState,
    StableGraphStateRows, MAX_STABLE_GRAPH_STATE_BYTES,
};
use babylon_kernel::content_digest;
use sha2::{Digest as _, Sha256};

use crate::committed_tick_envelope::CommittedTickRow;
use crate::semantic_batches::{SemanticBatchError, StableGraphRowRef};
use crate::semantic_codec::{self, SemanticCodecError, SemanticRefusalCode};
use crate::storage_compression::{self, StorageCompressionError};

/// The nine kinds of v1 graph row, in tag order.
pub(crate) const GRAPH_COMPONENT_COUNT: usize = 9;

/// The one keyframe codec: a single zstd frame of the stable graph state's stored form. Codec 1,
/// a frame of the identity's canonical bytes, went with the layout that wrote it (ADR467).
pub(crate) const KEYFRAME_CODEC_ZSTD: i16 = 2;

/// Designed (Amendment AO): level 3 keeps a class-game keyframe near a second of compression
/// work; level 9 bought a few percent more for several times the time.
const KEYFRAME_LEVEL: i32 = 3;

/// One component's v1 row frames, summarized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GraphComponentDigest {
    pub(crate) row_count: u64,
    pub(crate) body_bytes: u64,
    pub(crate) sha256: [u8; 32],
}

/// The nine component digests of one period's stable graph, in tag order (tag = index + 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GraphComponentDigests([GraphComponentDigest; GRAPH_COMPONENT_COUNT]);

impl GraphComponentDigests {
    pub(crate) const fn from_components(
        components: &[GraphComponentDigest; GRAPH_COMPONENT_COUNT],
    ) -> Self {
        Self(*components)
    }

    pub(crate) const fn components(&self) -> &[GraphComponentDigest; GRAPH_COMPONENT_COUNT] {
        &self.0
    }

    /// Digest every component of `rows`, hashing one row frame at a time.
    pub(crate) fn compose(rows: &StableGraphStateRows) -> Result<Self, SemanticBatchError> {
        let [nodes, node_f64] = node_digests(rows.nodes(), rows.node_f64())?;
        Ok(Self([
            nodes,
            node_f64,
            digest_component(
                rows.edges(),
                |a, b| fields(&[&a.0, &a.1, &a.2], &[&b.0, &b.1, &b.2]),
                |row| {
                    StableGraphRowRef::Edge(&row.0, &row.1, &row.2, f64::from_bits(row.3)).encode()
                },
            )?,
            digest_component(
                rows.hyperedges(),
                |a, b| fields(&[&a.0], &[&b.0]),
                |row| StableGraphRowRef::Hyperedge(&row.0, &row.1, &row.2).encode(),
            )?,
            digest_component(
                rows.edge_f64(),
                |a, b| fields(&[&a.0, &a.1, &a.2, &a.3], &[&b.0, &b.1, &b.2, &b.3]),
                |row| {
                    StableGraphRowRef::EdgeF64(
                        &row.0,
                        &row.1,
                        &row.2,
                        &row.3,
                        f64::from_bits(row.4),
                    )
                    .encode()
                },
            )?,
            digest_component(
                rows.node_currency(),
                |a, b| fields(&[&a.0, &a.1], &[&b.0, &b.1]),
                |row| StableGraphRowRef::NodeCurrency(&row.0, &row.1, row.2).encode(),
            )?,
            digest_component(
                rows.hyperedge_f64(),
                |a, b| fields(&[&a.0, &a.1], &[&b.0, &b.1]),
                |row| {
                    StableGraphRowRef::HyperedgeF64(&row.0, &row.1, f64::from_bits(row.2)).encode()
                },
            )?,
            digest_component(
                rows.membership_f64(),
                |a, b| fields(&[&a.0, &a.1, &a.2], &[&b.0, &b.1, &b.2]),
                |row| {
                    StableGraphRowRef::MembershipF64(&row.0, &row.1, &row.2, f64::from_bits(row.3))
                        .encode()
                },
            )?,
            digest_component(
                rows.membership_currency(),
                |a, b| fields(&[&a.0, &a.1, &a.2], &[&b.0, &b.1, &b.2]),
                |row| StableGraphRowRef::MembershipCurrency(&row.0, &row.1, &row.2, row.3).encode(),
            )?,
        ]))
    }

    /// The nine digest rows of the graph family, and their body bytes.
    pub(crate) fn rows(&self) -> Result<(Vec<CommittedTickRow>, usize), SemanticBatchError> {
        let mut rows = Vec::new();
        rows.try_reserve_exact(GRAPH_COMPONENT_COUNT)
            .map_err(|_: TryReserveError| SemanticBatchError::Allocation {
                field: "graph component digest rows",
                requested: GRAPH_COMPONENT_COUNT,
            })?;
        let mut body_bytes = 0_usize;
        for (tag, component) in (1_u8..).zip(&self.0) {
            let row = semantic_codec::encode_graph_component_digest_row(
                tag,
                component.row_count,
                component.body_bytes,
                &component.sha256,
            )?;
            body_bytes = body_bytes
                .checked_add(8 + row.key().len() + row.payload().len())
                .ok_or(SemanticBatchError::CapacityOverflow {
                    field: "graph component digest rows",
                })?;
            rows.push(row);
        }
        Ok((rows, body_bytes))
    }

    /// The graph rows the nine components count together: the stable graph section's row
    /// count in the full checkpoint manifest.
    pub(crate) fn row_count(&self) -> Option<u32> {
        self.0
            .iter()
            .try_fold(0_u64, |total, component| {
                total.checked_add(component.row_count)
            })
            .and_then(|total| u32::try_from(total).ok())
    }
}

/// The digests of components 1 and 2, the node rows every period keeps.
pub(crate) fn node_digests(
    nodes: &[StableGraphNodeRow],
    node_f64: &[StableGraphNodeF64Row],
) -> Result<[GraphComponentDigest; 2], SemanticBatchError> {
    Ok([
        digest_component(
            nodes,
            |a, b| fields(&[&a.0], &[&b.0]),
            |row| StableGraphRowRef::Node(&row.0, &row.1).encode(),
        )?,
        digest_component(
            node_f64,
            |a, b| fields(&[&a.0, &a.1], &[&b.0, &b.1]),
            |row| StableGraphRowRef::NodeF64(&row.0, &row.1, f64::from_bits(row.2)).encode(),
        )?,
    ])
}

/// The order of two v1 row keys of one component. A key is its fields, each a big-endian
/// `u32` length before its bytes, so a shorter field sorts first and equal lengths compare
/// their bytes.
fn fields(left: &[&String], right: &[&String]) -> Ordering {
    left.iter()
        .map(|field| (field.len(), field.as_bytes()))
        .cmp(right.iter().map(|field| (field.len(), field.as_bytes())))
}

/// The digest of one component's row frames in strict key order. Rows are encoded and hashed
/// one at a time; the order is checked on the encoded keys themselves.
fn digest_component<T>(
    rows: &[T],
    order: impl Fn(&T, &T) -> Ordering,
    encode: impl Fn(&T) -> Result<CommittedTickRow, SemanticCodecError>,
) -> Result<GraphComponentDigest, SemanticBatchError> {
    let mut indices = Vec::new();
    indices
        .try_reserve_exact(rows.len())
        .map_err(|_: TryReserveError| SemanticBatchError::Allocation {
            field: "graph component row order",
            requested: rows.len(),
        })?;
    indices.extend(0..rows.len());
    indices.sort_unstable_by(|&left, &right| order(&rows[left], &rows[right]));
    let mut hash = Sha256::new();
    let mut body_bytes = 0_u64;
    let mut previous: Vec<u8> = Vec::new();
    for (position, index) in indices.into_iter().enumerate() {
        let row = encode(&rows[index])?;
        if position > 0 && previous.as_slice() >= row.key() {
            return Err(SemanticBatchError::Codec(SemanticCodecError::Refusal(
                SemanticRefusalCode::DuplicateRowKey,
            )));
        }
        previous.clear();
        previous.extend_from_slice(row.key());
        for part in [row.key(), row.payload()] {
            let length =
                u32::try_from(part.len()).map_err(|_| SemanticBatchError::IntegerConversion {
                    field: "graph component row frame",
                    value: part.len(),
                })?;
            hash.update(length.to_be_bytes());
            hash.update(part);
            body_bytes = body_bytes.checked_add(4 + u64::from(length)).ok_or(
                SemanticBatchError::CapacityOverflow {
                    field: "graph component body bytes",
                },
            )?;
        }
    }
    Ok(GraphComponentDigest {
        row_count: u64::try_from(rows.len()).map_err(|_| {
            SemanticBatchError::IntegerConversion {
                field: "graph component rows",
                value: rows.len(),
            }
        })?,
        body_bytes,
        sha256: hash.finalize().into(),
    })
}

/// Why a stored keyframe was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum KeyframeRefusal {
    /// The codec is not the one codec.
    Codec,
    /// The decoded length is negative or past the stable graph state's bound.
    Length,
    /// The frame does not decompress to the stored length and SHA-256.
    Frame,
    /// The keyframe does not name the bytes the period's checkpoint names.
    Reference,
    /// The bytes are not a stored stable graph state of the campaign's scope.
    Graph,
    /// The decoded graph's component digests differ from the period's stored digests.
    Digests,
}

/// One period's whole stable graph, compressed for storage.
#[derive(Debug)]
pub(crate) struct GraphKeyframe {
    pub(crate) decoded_length: i64,
    pub(crate) decoded_sha256: [u8; 32],
    pub(crate) frame: Vec<u8>,
}

impl GraphKeyframe {
    pub(crate) fn compose(graph: &StableGraphState) -> Result<Self, StorageCompressionError> {
        let bytes = graph.stored_bytes();
        let frame = storage_compression::compress_exact_at(
            bytes,
            MAX_STABLE_GRAPH_STATE_BYTES,
            KEYFRAME_LEVEL,
        )?;
        Ok(Self {
            decoded_length: i64::try_from(bytes.len())
                .map_err(|_| storage_compression::StorageCompressionError::LengthLimit)?,
            decoded_sha256: content_digest::sha256_of(bytes),
            frame,
        })
    }
}

/// The stable graph section a period's full checkpoint names: its decoded length and SHA-256.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GraphSectionReference {
    pub(crate) decoded_length: usize,
    pub(crate) sha256: [u8; 32],
}

/// The stored keyframe columns of one period.
pub(crate) struct StoredKeyframe {
    pub(crate) codec: i16,
    pub(crate) decoded_length: i64,
    pub(crate) decoded_sha256: [u8; 32],
    pub(crate) frame: Vec<u8>,
}

impl StoredKeyframe {
    /// Decompress, decode and authenticate one keyframe against the bytes the period's
    /// checkpoint names and the period's stored component digests.
    pub(crate) fn admit(
        self,
        scope: &str,
        reference: GraphSectionReference,
        digests: &GraphComponentDigests,
    ) -> Result<StableGraphState, KeyframeRefusal> {
        let graph = self.decode(scope, reference)?;
        let decoded =
            GraphComponentDigests::compose(graph.rows()).map_err(|_| KeyframeRefusal::Graph)?;
        if &decoded != digests {
            return Err(KeyframeRefusal::Digests);
        }
        Ok(graph)
    }

    /// Decompress and decode one keyframe against the bytes the period's checkpoint names.
    pub(crate) fn decode(
        self,
        scope: &str,
        reference: GraphSectionReference,
    ) -> Result<StableGraphState, KeyframeRefusal> {
        if self.codec != KEYFRAME_CODEC_ZSTD {
            return Err(KeyframeRefusal::Codec);
        }
        let length = usize::try_from(self.decoded_length)
            .ok()
            .filter(|length| *length <= MAX_STABLE_GRAPH_STATE_BYTES)
            .ok_or(KeyframeRefusal::Length)?;
        if length != reference.decoded_length || self.decoded_sha256 != reference.sha256 {
            return Err(KeyframeRefusal::Reference);
        }
        let bytes = storage_compression::decompress_exact(
            &self.frame,
            length,
            self.decoded_sha256,
            MAX_STABLE_GRAPH_STATE_BYTES,
        )
        .map_err(|_| KeyframeRefusal::Frame)?;
        drop(self.frame);
        let graph = StableGraphState::decode(&bytes).map_err(|_| KeyframeRefusal::Graph)?;
        if graph.scenario_scope() != scope {
            return Err(KeyframeRefusal::Graph);
        }
        Ok(graph)
    }
}

/// The node rows of one stable graph, as staffing reads them. The Currency node rows are
/// present only where the whole graph is.
#[derive(Debug, Clone, Copy)]
pub(crate) struct GraphNodeView<'a> {
    pub(crate) scope: &'a str,
    pub(crate) nodes: &'a [StableGraphNodeRow],
    pub(crate) node_f64: &'a [StableGraphNodeF64Row],
    pub(crate) node_currency: Option<&'a [StableGraphNodeCurrencyRow]>,
}

impl<'a> From<&'a StableGraphState> for GraphNodeView<'a> {
    fn from(graph: &'a StableGraphState) -> Self {
        Self {
            scope: graph.scenario_scope(),
            nodes: graph.rows().nodes(),
            node_f64: graph.rows().node_f64(),
            node_currency: Some(graph.rows().node_currency()),
        }
    }
}

/// What one stored period holds of its graph.
#[derive(Debug)]
enum AdmittedGraphRows {
    /// The whole graph, from the period's keyframe.
    Full(Box<StableGraphState>),
    /// The node rows alone, from the period's node chunks.
    Nodes {
        nodes: Vec<StableGraphNodeRow>,
        node_f64: Vec<StableGraphNodeF64Row>,
    },
}

/// One stored period's graph after admission: its component digests authenticated, and the
/// whole graph where the period keeps its keyframe.
#[derive(Debug)]
pub(crate) struct AdmittedGraph {
    scope: String,
    digests: GraphComponentDigests,
    rows: AdmittedGraphRows,
}

impl AdmittedGraph {
    pub(crate) fn full(
        scope: &str,
        digests: &GraphComponentDigests,
        graph: StableGraphState,
    ) -> Result<Self, KeyframeRefusal> {
        if graph.scenario_scope() != scope {
            return Err(KeyframeRefusal::Graph);
        }
        Ok(Self {
            scope: scope.to_owned(),
            digests: *digests,
            rows: AdmittedGraphRows::Full(Box::new(graph)),
        })
    }

    /// Admit a period's node rows against components 1 and 2 of its stored digests.
    pub(crate) fn nodes(
        scope: &str,
        digests: &GraphComponentDigests,
        nodes: Vec<StableGraphNodeRow>,
        node_f64: Vec<StableGraphNodeF64Row>,
    ) -> Result<Self, KeyframeRefusal> {
        let [stored_nodes, stored_node_f64, ..] = *digests.components();
        if node_digests(&nodes, &node_f64).map_err(|_| KeyframeRefusal::Graph)?
            != [stored_nodes, stored_node_f64]
        {
            return Err(KeyframeRefusal::Digests);
        }
        Ok(Self {
            scope: scope.to_owned(),
            digests: *digests,
            rows: AdmittedGraphRows::Nodes { nodes, node_f64 },
        })
    }

    pub(crate) fn scenario_scope(&self) -> &str {
        &self.scope
    }

    pub(crate) const fn digests(&self) -> &GraphComponentDigests {
        &self.digests
    }

    /// The whole graph, where the period keeps its keyframe.
    pub(crate) const fn whole(&self) -> Option<&StableGraphState> {
        match &self.rows {
            AdmittedGraphRows::Full(graph) => Some(graph),
            AdmittedGraphRows::Nodes { .. } => None,
        }
    }

    pub(crate) fn node_view(&self) -> GraphNodeView<'_> {
        match &self.rows {
            AdmittedGraphRows::Full(graph) => graph.as_ref().into(),
            AdmittedGraphRows::Nodes { nodes, node_f64 } => GraphNodeView {
                scope: &self.scope,
                nodes,
                node_f64,
                node_currency: None,
            },
        }
    }
}

#[cfg(test)]
#[path = "graph_keyframe_tests.rs"]
mod tests;
