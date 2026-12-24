//! Runtime-handle-free graph-state bytes and digest.

use std::collections::BTreeSet;
use std::collections::TryReserveError;

use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;

use crate::allocator_state::AllocatorCursors;
use crate::stable_element::StableIdentityError;
use crate::stable_element::{StableElementKey, StableElementResolver};
use crate::state_hash::CanonicalState;
use crate::substrate::{HyperedgeId, NodeId};

/// Stable graph-state layout version.
pub const STABLE_GRAPH_STATE_LAYOUT_VERSION: u32 = 1;
/// Maximum rows in each edge or hyperedge section of stable graph state.
pub const MAX_STABLE_GRAPH_ELEMENTS: usize = 65_536;
/// Maximum aggregate actor and territory nodes in a current national graph.
pub const MAX_STABLE_GRAPH_NODES: usize = 262_144;
/// Maximum rows in one stable graph attribute section.
pub const MAX_STABLE_GRAPH_ATTRIBUTES: usize = 524_288;
/// Maximum members in one stable hyperedge.
pub const MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS: usize = 65_534;
/// Maximum rows plus nested member references in stable graph state.
pub const MAX_STABLE_GRAPH_FACT_UNITS: usize = 1_048_576;
/// Maximum complete stable graph-state canonical byte length: 128 MiB. Raised from 64 MiB by the
/// ceremony of 2026-12-11 (the Director's ruling); the class game's graph measures 111 MB.
pub const MAX_STABLE_GRAPH_STATE_BYTES: usize = 134_217_728;

const STABLE_GRAPH_DOMAIN: &[u8] = b"babylon.stable-graph";

/// One stable graph node row: `(local_name, node_type)`.
pub type StableGraphNodeRow = (String, String);
/// One stable graph binary64 node-attribute row: `(local_name, qname, bits)`.
pub type StableGraphNodeF64Row = (String, String, u64);
/// One stable graph edge row: `(edge_type, source, target, strength_bits)`.
pub type StableGraphEdgeRow = (String, String, String, u64);
/// One stable graph hyperedge row: `(local_name, type, ordered_members)`.
pub type StableGraphHyperedgeRow = (String, String, Vec<String>);
/// One stable graph binary64 edge-attribute row.
pub type StableGraphEdgeF64Row = (String, String, String, String, u64);
/// One stable graph Currency node-attribute row in micro-units.
pub type StableGraphNodeCurrencyRow = (String, String, i128);
/// One stable graph binary64 hyperedge-attribute row.
pub type StableGraphHyperedgeF64Row = (String, String, u64);
/// One stable graph binary64 membership-value row:
/// `(hyperedge local name, member local name, qname, bits)`.
pub type StableMembershipF64Row = (String, String, String, u64);
/// One stable graph Currency membership-value row:
/// `(hyperedge local name, member local name, qname, micro-units)`.
pub type StableMembershipCurrencyRow = (String, String, String, i128);

struct Listings {
    nodes: Vec<(NodeId, String)>,
    node_f64: Vec<(NodeId, String, f64)>,
    edges: Vec<(String, NodeId, NodeId, f64)>,
    hyperedges: Vec<(HyperedgeId, String, Vec<NodeId>)>,
    edge_f64: Vec<(String, NodeId, NodeId, String, f64)>,
    node_currency: Vec<(NodeId, String, Currency)>,
    hyperedge_f64: Vec<(HyperedgeId, String, f64)>,
    membership_f64: Vec<(HyperedgeId, NodeId, String, f64)>,
    membership_currency: Vec<(HyperedgeId, NodeId, String, Currency)>,
    cursors: Option<AllocatorCursors>,
}

/// Typed stable graph rows in the same canonical order as the identity bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StableGraphStateRows {
    nodes: Vec<StableGraphNodeRow>,
    node_f64: Vec<StableGraphNodeF64Row>,
    edges: Vec<StableGraphEdgeRow>,
    hyperedges: Vec<StableGraphHyperedgeRow>,
    edge_f64: Vec<StableGraphEdgeF64Row>,
    node_currency: Vec<StableGraphNodeCurrencyRow>,
    hyperedge_f64: Vec<StableGraphHyperedgeF64Row>,
    membership_f64: Vec<StableMembershipF64Row>,
    membership_currency: Vec<StableMembershipCurrencyRow>,
    cursors: Option<AllocatorCursors>,
}

/// Owned stable graph rows loaded from an external typed store.
///
/// The constructor that consumes this value applies the same bounds,
/// ordering, numeric, and canonical-byte rules as the live graph encoder.
#[derive(Debug)]
pub struct StableGraphStateRowsInput {
    /// Stable node rows.
    pub nodes: Vec<StableGraphNodeRow>,
    /// Stable binary64 node-attribute rows.
    pub node_f64: Vec<StableGraphNodeF64Row>,
    /// Stable dyadic-edge rows.
    pub edges: Vec<StableGraphEdgeRow>,
    /// Stable hyperedge rows.
    pub hyperedges: Vec<StableGraphHyperedgeRow>,
    /// Stable binary64 edge-attribute rows.
    pub edge_f64: Vec<StableGraphEdgeF64Row>,
    /// Stable Currency node-attribute rows.
    pub node_currency: Vec<StableGraphNodeCurrencyRow>,
    /// Stable binary64 hyperedge-attribute rows.
    pub hyperedge_f64: Vec<StableGraphHyperedgeF64Row>,
    /// Stable binary64 membership-value rows, written as section 0x09 only
    /// when there is at least one.
    pub membership_f64: Vec<StableMembershipF64Row>,
    /// Stable Currency membership-value rows, written as section 0x0A only
    /// when there is at least one.
    pub membership_currency: Vec<StableMembershipCurrencyRow>,
    /// The next identities of the graph's allocators, written as section 0x0B only when they are past the highest
    /// live element: something minted in play is gone again, and its identity is not given twice.
    pub cursors: Option<AllocatorCursors>,
}

impl StableGraphStateRows {
    /// Borrow stable node rows in canonical order.
    #[must_use]
    pub fn nodes(&self) -> &[StableGraphNodeRow] {
        &self.nodes
    }

    /// Borrow stable binary64 node-attribute rows in canonical order.
    #[must_use]
    pub fn node_f64(&self) -> &[StableGraphNodeF64Row] {
        &self.node_f64
    }

    /// Borrow stable edge rows in canonical order.
    #[must_use]
    pub fn edges(&self) -> &[StableGraphEdgeRow] {
        &self.edges
    }

    /// Borrow stable hyperedge rows in canonical order.
    #[must_use]
    pub fn hyperedges(&self) -> &[StableGraphHyperedgeRow] {
        &self.hyperedges
    }

    /// Borrow stable binary64 edge-attribute rows in canonical order.
    #[must_use]
    pub fn edge_f64(&self) -> &[StableGraphEdgeF64Row] {
        &self.edge_f64
    }

    /// Borrow stable Currency node-attribute rows in canonical order.
    #[must_use]
    pub fn node_currency(&self) -> &[StableGraphNodeCurrencyRow] {
        &self.node_currency
    }

    /// Borrow stable binary64 hyperedge-attribute rows in canonical order.
    #[must_use]
    pub fn hyperedge_f64(&self) -> &[StableGraphHyperedgeF64Row] {
        &self.hyperedge_f64
    }

    /// Borrow stable binary64 membership-value rows in canonical order.
    #[must_use]
    pub fn membership_f64(&self) -> &[StableMembershipF64Row] {
        &self.membership_f64
    }

    /// Borrow stable Currency membership-value rows in canonical order.
    #[must_use]
    pub fn membership_currency(&self) -> &[StableMembershipCurrencyRow] {
        &self.membership_currency
    }

    /// The allocators' next identities, where they are past the highest live element.
    #[must_use]
    pub const fn cursors(&self) -> Option<AllocatorCursors> {
        self.cursors
    }
}

/// SHA-256 identity of exact stable graph-state bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct StableGraphStateHash([u8; 32]);

impl StableGraphStateHash {
    /// Borrow the exact digest bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Return the exact digest bytes.
    #[must_use]
    pub const fn into_bytes(self) -> [u8; 32] {
        self.0
    }
}

/// Exact canonical stable graph-state identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StableGraphState {
    scenario_scope: String,
    canonical_bytes: Vec<u8>,
    digest: StableGraphStateHash,
    rows: StableGraphStateRows,
}

impl StableGraphState {
    /// Borrow the exact authored scenario scope encoded into this state.
    #[must_use]
    pub fn scenario_scope(&self) -> &str {
        &self.scenario_scope
    }

    /// Borrow the exact canonical bytes.
    #[must_use]
    pub fn canonical_bytes(&self) -> &[u8] {
        &self.canonical_bytes
    }

    /// Return SHA-256 of the exact canonical bytes.
    #[must_use]
    pub const fn digest(&self) -> StableGraphStateHash {
        self.digest
    }

    /// Borrow the typed rows whose canonical encoding produced this state.
    #[must_use]
    pub const fn rows(&self) -> &StableGraphStateRows {
        &self.rows
    }
}

/// Encode one graph using authored stable identities rather than runtime handles.
///
/// # Errors
/// Returns the first topology, semantic, numeric, bound, arithmetic, or
/// allocation failure before exposing any partial canonical bytes.
pub fn encode_stable_graph_state<G: CanonicalState>(
    graph: &G,
    resolver: &StableElementResolver,
) -> Result<StableGraphState, StableIdentityError> {
    let listings = collect_listings(graph);
    validate_listing_bounds(&listings)?;
    resolver.validate_topology(graph)?;
    let rows = resolve_rows(&listings, resolver)?;
    let scenario_scope = copy_stable_string("stable graph scenario", resolver.scenario_scope())?;
    let capacity = stable_state_capacity(&scenario_scope, &rows)?;
    validate_state_byte_size(capacity)?;
    let canonical_bytes = encode_rows(&scenario_scope, &rows, capacity)?;
    let digest = StableGraphStateHash(content_digest::sha256_of(&canonical_bytes));
    Ok(StableGraphState {
        scenario_scope,
        canonical_bytes,
        digest,
        rows,
    })
}

/// Compose canonical stable graph state from typed, externally loaded rows.
///
/// This is the inverse boundary used by durable checkpoint readers. It does
/// not trust database ordering: rows are sorted and duplicate semantic keys
/// are refused before canonical bytes are exposed. A caller must still bind
/// the resulting state to a sealed live topology before using it as runtime
/// state.
///
/// # Errors
/// Returns the first scenario, qname, numeric, ordering, bound, arithmetic,
/// or allocation refusal.
pub fn compose_stable_graph_state_from_rows(
    scenario: &str,
    input: StableGraphStateRowsInput,
) -> Result<StableGraphState, StableIdentityError> {
    crate::stable_element::validate_qname("stable graph scenario", scenario)?;
    let mut rows = StableGraphStateRows {
        nodes: input.nodes,
        node_f64: input.node_f64,
        edges: input.edges,
        hyperedges: input.hyperedges,
        edge_f64: input.edge_f64,
        node_currency: input.node_currency,
        hyperedge_f64: input.hyperedge_f64,
        membership_f64: input.membership_f64,
        membership_currency: input.membership_currency,
        cursors: input.cursors,
    };
    validate_loaded_rows(&mut rows)?;
    let capacity = stable_state_capacity(scenario, &rows)?;
    validate_state_byte_size(capacity)?;
    let canonical_bytes = encode_rows(scenario, &rows, capacity)?;
    let digest = StableGraphStateHash(content_digest::sha256_of(&canonical_bytes));
    Ok(StableGraphState {
        scenario_scope: copy_stable_string("stable graph scenario", scenario)?,
        canonical_bytes,
        digest,
        rows,
    })
}

impl StableGraphState {
    /// Decode one exact canonical stable graph-state frame.
    ///
    /// This is the strict inverse of [`encode_stable_graph_state`] and
    /// [`compose_stable_graph_state_from_rows`]: the decoded rows re-encode to
    /// the exact input bytes, and every frame the encoder could not produce is
    /// refused rather than normalized.
    ///
    /// # Errors
    /// Returns the first framing, scenario, numeric, ordering, bound,
    /// arithmetic, or allocation refusal.
    pub fn decode(bytes: &[u8]) -> Result<Self, StableIdentityError> {
        let mut cursor = GraphStateCursor { bytes, position: 0 };
        if cursor.take(STABLE_GRAPH_DOMAIN.len())? != STABLE_GRAPH_DOMAIN {
            return Err(canonical_refusal("stable graph domain"));
        }
        if cursor.byte()? != 0 {
            return Err(canonical_refusal("stable graph header flag"));
        }
        if cursor.u32()? != STABLE_GRAPH_STATE_LAYOUT_VERSION {
            return Err(canonical_refusal("stable graph layout version"));
        }
        if cursor.byte()? != 0x01 {
            return Err(canonical_refusal("stable graph scenario tag"));
        }
        let scenario = cursor.string("stable graph scenario")?;
        let input = decode_state_rows(&mut cursor)?;
        if cursor.position != bytes.len() {
            return Err(canonical_refusal("stable graph trailing bytes"));
        }
        let state = compose_stable_graph_state_from_rows(&scenario, input)?;
        if state.canonical_bytes.as_slice() != bytes {
            return Err(canonical_refusal("stable graph canonical order"));
        }
        Ok(state)
    }
}

fn decode_state_rows(
    cursor: &mut GraphStateCursor<'_>,
) -> Result<StableGraphStateRowsInput, StableIdentityError> {
    let nodes = cursor.section("nodes", 0x02, MAX_STABLE_GRAPH_NODES, |cursor| {
        Ok((
            cursor.string("stable node name")?,
            cursor.string("stable node type")?,
        ))
    })?;
    let node_f64 = cursor.section(
        "node f64 attributes",
        0x03,
        MAX_STABLE_GRAPH_ATTRIBUTES,
        |cursor| {
            Ok((
                cursor.string("stable node name")?,
                cursor.string("stable node attribute")?,
                cursor.u64()?,
            ))
        },
    )?;
    let edges = cursor.section("edges", 0x04, MAX_STABLE_GRAPH_ELEMENTS, |cursor| {
        Ok((
            cursor.string("stable edge type")?,
            cursor.string("stable edge source")?,
            cursor.string("stable edge target")?,
            cursor.u64()?,
        ))
    })?;
    let hyperedges = cursor.section("hyperedges", 0x05, MAX_STABLE_GRAPH_ELEMENTS, |cursor| {
        let local_name = cursor.string("stable hyperedge name")?;
        let hyperedge_type = cursor.string("stable hyperedge type")?;
        let members = cursor.section_rows(
            "hyperedge members",
            MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS,
            |cursor| cursor.string("stable hyperedge member"),
        )?;
        Ok((local_name, hyperedge_type, members))
    })?;
    let edge_f64 = cursor.section(
        "edge f64 attributes",
        0x06,
        MAX_STABLE_GRAPH_ATTRIBUTES,
        |cursor| {
            Ok((
                cursor.string("stable edge type")?,
                cursor.string("stable edge source")?,
                cursor.string("stable edge target")?,
                cursor.string("stable edge attribute")?,
                cursor.u64()?,
            ))
        },
    )?;
    let node_currency = cursor.section(
        "node Currency attributes",
        0x07,
        MAX_STABLE_GRAPH_ATTRIBUTES,
        |cursor| {
            Ok((
                cursor.string("stable node name")?,
                cursor.string("stable Currency attribute")?,
                cursor.i128()?,
            ))
        },
    )?;
    let hyperedge_f64 = cursor.section(
        "hyperedge f64 attributes",
        0x08,
        MAX_STABLE_GRAPH_ATTRIBUTES,
        |cursor| {
            Ok((
                cursor.string("stable hyperedge name")?,
                cursor.string("stable hyperedge attribute")?,
                cursor.u64()?,
            ))
        },
    )?;
    let membership_f64 = decode_membership_f64(cursor)?;
    let membership_currency = decode_membership_currency(cursor)?;
    let cursors = decode_cursors(cursor)?;
    Ok(StableGraphStateRowsInput {
        nodes,
        node_f64,
        edges,
        hyperedges,
        edge_f64,
        node_currency,
        hyperedge_f64,
        membership_f64,
        membership_currency,
        cursors,
    })
}

/// Section 0x09 exists only when it has rows: a field-free world's bytes end
/// at section 0x08 and keep every digest bound to them.
fn decode_membership_f64(
    cursor: &mut GraphStateCursor<'_>,
) -> Result<Vec<StableMembershipF64Row>, StableIdentityError> {
    match cursor.bytes.get(cursor.position) {
        // A later section can follow section 0x08 directly: each is left out when empty.
        None | Some(0x0a | 0x0b) => return Ok(Vec::new()),
        Some(0x09) => {}
        Some(_) => return Err(canonical_refusal("stable graph trailing bytes")),
    }
    let rows = cursor.section(
        "membership f64 attributes",
        0x09,
        MAX_STABLE_GRAPH_ATTRIBUTES,
        |cursor| {
            Ok((
                cursor.string("stable hyperedge name")?,
                cursor.string("stable hyperedge member")?,
                cursor.string("stable membership attribute")?,
                cursor.u64()?,
            ))
        },
    )?;
    if rows.is_empty() {
        return Err(canonical_refusal("stable graph empty membership section"));
    }
    Ok(rows)
}

/// Section 0x0A exists only when it has rows, as section 0x09 does.
fn decode_membership_currency(
    cursor: &mut GraphStateCursor<'_>,
) -> Result<Vec<StableMembershipCurrencyRow>, StableIdentityError> {
    match cursor.bytes.get(cursor.position) {
        None | Some(0x0b) => return Ok(Vec::new()),
        Some(0x0a) => {}
        Some(_) => return Err(canonical_refusal("stable graph trailing bytes")),
    }
    let rows = cursor.section(
        "membership Currency attributes",
        0x0a,
        MAX_STABLE_GRAPH_ATTRIBUTES,
        |cursor| {
            Ok((
                cursor.string("stable hyperedge name")?,
                cursor.string("stable hyperedge member")?,
                cursor.string("stable membership Currency attribute")?,
                cursor.i128()?,
            ))
        },
    )?;
    if rows.is_empty() {
        return Err(canonical_refusal(
            "stable graph empty membership Currency section",
        ));
    }
    Ok(rows)
}

fn canonical_refusal(field: &'static str) -> StableIdentityError {
    StableIdentityError::CanonicalBytes { field }
}

struct GraphStateCursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl GraphStateCursor<'_> {
    fn take(&mut self, count: usize) -> Result<&[u8], StableIdentityError> {
        let end =
            self.position
                .checked_add(count)
                .ok_or(StableIdentityError::CapacityOverflow {
                    field: "stable graph offset",
                })?;
        let slice = self
            .bytes
            .get(self.position..end)
            .ok_or_else(|| canonical_refusal("stable graph truncated"))?;
        self.position = end;
        Ok(slice)
    }

    fn byte(&mut self) -> Result<u8, StableIdentityError> {
        let mut value = [0_u8; 1];
        value.copy_from_slice(self.take(1)?);
        Ok(value[0])
    }

    fn u32(&mut self) -> Result<u32, StableIdentityError> {
        let mut value = [0_u8; 4];
        value.copy_from_slice(self.take(4)?);
        Ok(u32::from_be_bytes(value))
    }

    fn u64(&mut self) -> Result<u64, StableIdentityError> {
        let mut value = [0_u8; 8];
        value.copy_from_slice(self.take(8)?);
        Ok(u64::from_be_bytes(value))
    }

    fn i128(&mut self) -> Result<i128, StableIdentityError> {
        let mut value = [0_u8; 16];
        value.copy_from_slice(self.take(16)?);
        Ok(i128::from_be_bytes(value))
    }

    fn string(&mut self, field: &'static str) -> Result<String, StableIdentityError> {
        let length = usize::try_from(self.u32()?).unwrap_or(usize::MAX);
        let text = std::str::from_utf8(self.take(length)?).map_err(|_| canonical_refusal(field))?;
        copy_stable_string(field, text)
    }

    fn section<T, F>(
        &mut self,
        section: &'static str,
        tag: u8,
        maximum: usize,
        row: F,
    ) -> Result<Vec<T>, StableIdentityError>
    where
        F: Fn(&mut Self) -> Result<T, StableIdentityError>,
    {
        if self.byte()? != tag {
            return Err(canonical_refusal("stable graph section tag"));
        }
        self.section_rows(section, maximum, row)
    }

    fn section_rows<T, F>(
        &mut self,
        section: &'static str,
        maximum: usize,
        row: F,
    ) -> Result<Vec<T>, StableIdentityError>
    where
        F: Fn(&mut Self) -> Result<T, StableIdentityError>,
    {
        let actual = usize::try_from(self.u32()?).unwrap_or(usize::MAX);
        if actual > maximum {
            return Err(StableIdentityError::StateSectionLimit {
                section,
                actual,
                maximum,
            });
        }
        if actual > self.bytes.len() {
            return Err(canonical_refusal("stable graph section count"));
        }
        let mut rows = reserve_rows(section, actual)?;
        for _ in 0..actual {
            rows.push(row(self)?);
        }
        Ok(rows)
    }
}

fn copy_stable_string(field: &'static str, source: &str) -> Result<String, StableIdentityError> {
    let mut output = String::new();
    output
        .try_reserve_exact(source.len())
        .map_err(|_: TryReserveError| StableIdentityError::Allocation {
            field,
            requested: source.len(),
        })?;
    output.push_str(source);
    Ok(output)
}

fn validate_loaded_rows(rows: &mut StableGraphStateRows) -> Result<(), StableIdentityError> {
    validate_section("nodes", rows.nodes.len(), MAX_STABLE_GRAPH_NODES)?;
    validate_section(
        "node f64 attributes",
        rows.node_f64.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section("edges", rows.edges.len(), MAX_STABLE_GRAPH_ELEMENTS)?;
    validate_section(
        "hyperedges",
        rows.hyperedges.len(),
        MAX_STABLE_GRAPH_ELEMENTS,
    )?;
    validate_section(
        "edge f64 attributes",
        rows.edge_f64.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section(
        "node Currency attributes",
        rows.node_currency.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section(
        "hyperedge f64 attributes",
        rows.hyperedge_f64.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section(
        "membership f64 attributes",
        rows.membership_f64.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section(
        "membership Currency attributes",
        rows.membership_currency.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    let mut fact_units = [
        rows.nodes.len(),
        rows.node_f64.len(),
        rows.edges.len(),
        rows.hyperedges.len(),
        rows.edge_f64.len(),
        rows.node_currency.len(),
        rows.hyperedge_f64.len(),
        rows.membership_f64.len(),
        rows.membership_currency.len(),
    ]
    .into_iter()
    .try_fold(0_usize, |total, count| {
        checked_add("stable graph fact units", total, count)
    })?;
    for (_, _, members) in &rows.hyperedges {
        validate_section(
            "hyperedge members",
            members.len(),
            MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS,
        )?;
        fact_units = checked_add("stable graph fact units", fact_units, members.len())?;
    }
    validate_fact_units(fact_units)?;
    for (_, qname, bits) in &mut rows.node_f64 {
        crate::stable_element::validate_qname("node attribute qname", qname)?;
        *bits = finite_bits(f64::from_bits(*bits), "node f64 attributes")?;
    }
    for (_, _, _, bits) in &mut rows.edges {
        *bits = finite_bits(f64::from_bits(*bits), "edges")?;
    }
    for (_, _, _, qname, bits) in &mut rows.edge_f64 {
        crate::stable_element::validate_qname("edge attribute qname", qname)?;
        if qname.ends_with("/strength") {
            return Err(StableIdentityError::StrengthAttribute);
        }
        *bits = finite_bits(f64::from_bits(*bits), "edge f64 attributes")?;
    }
    for (_, qname, _) in &rows.node_currency {
        crate::stable_element::validate_qname("Currency attribute qname", qname)?;
    }
    for (_, qname, bits) in &mut rows.hyperedge_f64 {
        crate::stable_element::validate_qname("hyperedge attribute qname", qname)?;
        *bits = finite_bits(f64::from_bits(*bits), "hyperedge f64 attributes")?;
    }
    for (_, _, qname, bits) in &mut rows.membership_f64 {
        crate::stable_element::validate_qname("membership attribute qname", qname)?;
        *bits = finite_bits(f64::from_bits(*bits), "membership f64 attributes")?;
    }
    for (_, _, qname, _) in &rows.membership_currency {
        crate::stable_element::validate_qname("membership Currency attribute qname", qname)?;
    }
    for (_, _, members) in &mut rows.hyperedges {
        members.sort_unstable();
        ensure_unique("hyperedge members", members, |left, right| left == right)?;
    }
    sort_and_validate(rows)
}

fn collect_listings<G: CanonicalState>(graph: &G) -> Listings {
    let cursors = graph.allocator_cursors();
    let mut listings = Listings {
        nodes: graph.all_nodes(),
        node_f64: graph.all_attributes(),
        edges: graph.all_edges(),
        hyperedges: graph.all_hyperedges(),
        edge_f64: graph.all_edge_attributes(),
        node_currency: graph.all_currency_attributes(),
        hyperedge_f64: graph.all_hyperedge_attributes(),
        membership_f64: graph.all_membership_attributes(),
        membership_currency: graph.all_membership_currency_attributes(),
        cursors: None,
    };
    if cursors != AllocatorCursors::after(&listings.nodes, &listings.hyperedges) {
        listings.cursors = Some(cursors);
    }
    listings
}

fn validate_listing_bounds(value: &Listings) -> Result<(), StableIdentityError> {
    validate_section("nodes", value.nodes.len(), MAX_STABLE_GRAPH_NODES)?;
    validate_section(
        "node f64 attributes",
        value.node_f64.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section("edges", value.edges.len(), MAX_STABLE_GRAPH_ELEMENTS)?;
    validate_section(
        "hyperedges",
        value.hyperedges.len(),
        MAX_STABLE_GRAPH_ELEMENTS,
    )?;
    validate_section(
        "edge f64 attributes",
        value.edge_f64.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section(
        "node Currency attributes",
        value.node_currency.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section(
        "hyperedge f64 attributes",
        value.hyperedge_f64.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section(
        "membership f64 attributes",
        value.membership_f64.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    validate_section(
        "membership Currency attributes",
        value.membership_currency.len(),
        MAX_STABLE_GRAPH_ATTRIBUTES,
    )?;
    let mut fact_units = listing_row_count(value)?;
    for (_, _, members) in value.hyperedges.iter().take(MAX_STABLE_GRAPH_ELEMENTS + 1) {
        validate_section(
            "hyperedge members",
            members.len(),
            MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS,
        )?;
        fact_units = checked_add("stable graph fact units", fact_units, members.len())?;
    }
    validate_fact_units(fact_units)
}

fn validate_fact_units(fact_units: usize) -> Result<(), StableIdentityError> {
    if fact_units > MAX_STABLE_GRAPH_FACT_UNITS {
        return Err(StableIdentityError::FactUnitLimit {
            actual: fact_units,
            maximum: MAX_STABLE_GRAPH_FACT_UNITS,
        });
    }
    Ok(())
}

fn listing_row_count(value: &Listings) -> Result<usize, StableIdentityError> {
    let counts = [
        value.nodes.len(),
        value.node_f64.len(),
        value.edges.len(),
        value.hyperedges.len(),
        value.edge_f64.len(),
        value.node_currency.len(),
        value.hyperedge_f64.len(),
        value.membership_f64.len(),
        value.membership_currency.len(),
    ];
    let mut total = 0usize;
    for count in counts {
        total = checked_add("stable graph fact units", total, count)?;
    }
    Ok(total)
}

fn validate_section(
    section: &'static str,
    actual: usize,
    maximum: usize,
) -> Result<(), StableIdentityError> {
    if actual <= maximum {
        Ok(())
    } else {
        Err(StableIdentityError::StateSectionLimit {
            section,
            actual,
            maximum,
        })
    }
}

fn validate_state_byte_size(actual: usize) -> Result<(), StableIdentityError> {
    if actual <= MAX_STABLE_GRAPH_STATE_BYTES {
        Ok(())
    } else {
        Err(StableIdentityError::ByteLimit {
            field: "stable graph state",
            actual,
            maximum: MAX_STABLE_GRAPH_STATE_BYTES,
        })
    }
}

fn resolve_rows(
    value: &Listings,
    resolver: &StableElementResolver,
) -> Result<StableGraphStateRows, StableIdentityError> {
    let mut rows = StableGraphStateRows {
        nodes: resolve_nodes(&value.nodes, resolver)?,
        node_f64: resolve_node_f64(&value.node_f64, resolver)?,
        edges: resolve_edges(&value.edges, resolver)?,
        hyperedges: resolve_hyperedges(&value.hyperedges, resolver)?,
        edge_f64: resolve_edge_f64(&value.edge_f64, resolver)?,
        node_currency: resolve_node_currency(&value.node_currency, resolver)?,
        hyperedge_f64: resolve_hyperedge_f64(&value.hyperedge_f64, resolver)?,
        membership_f64: resolve_membership_f64(&value.membership_f64, resolver)?,
        membership_currency: resolve_membership_currency(&value.membership_currency, resolver)?,
        cursors: value.cursors,
    };
    sort_and_validate(&mut rows)?;
    Ok(rows)
}

fn resolve_nodes(
    source: &[(NodeId, String)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableGraphNodeRow>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph nodes", source.len())?;
    for (node, node_type) in source.iter().take(MAX_STABLE_GRAPH_NODES + 1) {
        rows.push((
            resolver.node_local_name(*node)?.to_owned(),
            node_type.clone(),
        ));
    }
    Ok(rows)
}

fn resolve_node_f64(
    source: &[(NodeId, String, f64)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableGraphNodeF64Row>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph node attributes", source.len())?;
    for (node, qname, value) in source.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        crate::stable_element::validate_qname("node attribute qname", qname)?;
        rows.push((
            resolver.node_local_name(*node)?.to_owned(),
            qname.clone(),
            finite_bits(*value, "node f64 attributes")?,
        ));
    }
    Ok(rows)
}

fn resolve_edges(
    source: &[(String, NodeId, NodeId, f64)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableGraphEdgeRow>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph edges", source.len())?;
    for (edge_type, from, to, strength) in source.iter().take(MAX_STABLE_GRAPH_ELEMENTS + 1) {
        let key = resolver.edge_key(edge_type, *from, *to)?;
        let StableElementKey::Edge {
            edge_type,
            source_local_name,
            target_local_name,
            ..
        } = key
        else {
            return Err(StableIdentityError::ElementNotSealed);
        };
        rows.push((
            edge_type,
            source_local_name,
            target_local_name,
            finite_bits(*strength, "edges")?,
        ));
    }
    Ok(rows)
}

fn resolve_hyperedges(
    source: &[(HyperedgeId, String, Vec<NodeId>)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableGraphHyperedgeRow>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph hyperedges", source.len())?;
    for (hyperedge, hyperedge_type, members) in source.iter().take(MAX_STABLE_GRAPH_ELEMENTS + 1) {
        let StableElementKey::Hyperedge { local_name, .. } = resolver.hyperedge_key(*hyperedge)?
        else {
            return Err(StableIdentityError::ElementNotSealed);
        };
        let mut member_names = reserve_rows("stable graph hyperedge members", members.len())?;
        for member in members.iter().take(MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS + 1) {
            member_names.push(resolver.node_local_name(*member)?.to_owned());
        }
        member_names.sort_unstable();
        ensure_unique("hyperedge members", &member_names, |left, right| {
            left == right
        })?;
        rows.push((local_name.clone(), hyperedge_type.clone(), member_names));
    }
    Ok(rows)
}

fn resolve_edge_f64(
    source: &[(String, NodeId, NodeId, String, f64)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableGraphEdgeF64Row>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph edge attributes", source.len())?;
    for (edge_type, from, to, qname, value) in source.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        crate::stable_element::validate_qname("edge attribute qname", qname)?;
        if qname.ends_with("/strength") {
            return Err(StableIdentityError::StrengthAttribute);
        }
        let key = resolver.edge_key(edge_type, *from, *to)?;
        let StableElementKey::Edge {
            edge_type,
            source_local_name,
            target_local_name,
            ..
        } = key
        else {
            return Err(StableIdentityError::ElementNotSealed);
        };
        rows.push((
            edge_type,
            source_local_name,
            target_local_name,
            qname.clone(),
            finite_bits(*value, "edge f64 attributes")?,
        ));
    }
    Ok(rows)
}

fn resolve_node_currency(
    source: &[(NodeId, String, Currency)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableGraphNodeCurrencyRow>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph Currency attributes", source.len())?;
    for (node, qname, value) in source.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        crate::stable_element::validate_qname("Currency attribute qname", qname)?;
        rows.push((
            resolver.node_local_name(*node)?.to_owned(),
            qname.clone(),
            value.micro_units(),
        ));
    }
    Ok(rows)
}

fn resolve_hyperedge_f64(
    source: &[(HyperedgeId, String, f64)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableGraphHyperedgeF64Row>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph hyperedge attributes", source.len())?;
    for (hyperedge, qname, value) in source.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        crate::stable_element::validate_qname("hyperedge attribute qname", qname)?;
        let StableElementKey::Hyperedge { local_name, .. } = resolver.hyperedge_key(*hyperedge)?
        else {
            return Err(StableIdentityError::ElementNotSealed);
        };
        rows.push((
            local_name.clone(),
            qname.clone(),
            finite_bits(*value, "hyperedge f64 attributes")?,
        ));
    }
    Ok(rows)
}

fn resolve_membership_f64(
    source: &[(HyperedgeId, NodeId, String, f64)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableMembershipF64Row>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph membership attributes", source.len())?;
    for (hyperedge, member, qname, value) in source.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        crate::stable_element::validate_qname("membership attribute qname", qname)?;
        let StableElementKey::Hyperedge { local_name, .. } = resolver.hyperedge_key(*hyperedge)?
        else {
            return Err(StableIdentityError::ElementNotSealed);
        };
        rows.push((
            local_name.clone(),
            resolver.node_local_name(*member)?.to_owned(),
            qname.clone(),
            finite_bits(*value, "membership f64 attributes")?,
        ));
    }
    Ok(rows)
}

fn resolve_membership_currency(
    source: &[(HyperedgeId, NodeId, String, Currency)],
    resolver: &StableElementResolver,
) -> Result<Vec<StableMembershipCurrencyRow>, StableIdentityError> {
    let mut rows = reserve_rows("stable graph membership Currency attributes", source.len())?;
    for (hyperedge, member, qname, value) in source.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        crate::stable_element::validate_qname("membership Currency attribute qname", qname)?;
        let StableElementKey::Hyperedge { local_name, .. } = resolver.hyperedge_key(*hyperedge)?
        else {
            return Err(StableIdentityError::ElementNotSealed);
        };
        rows.push((
            local_name.clone(),
            resolver.node_local_name(*member)?.to_owned(),
            qname.clone(),
            value.micro_units(),
        ));
    }
    Ok(rows)
}

fn sort_and_validate(rows: &mut StableGraphStateRows) -> Result<(), StableIdentityError> {
    rows.nodes.sort_unstable();
    ensure_unique("nodes", &rows.nodes, |left, right| left.0 == right.0)?;
    rows.node_f64
        .sort_unstable_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    ensure_unique("node f64 attributes", &rows.node_f64, |left, right| {
        left.0 == right.0 && left.1 == right.1
    })?;
    rows.edges
        .sort_unstable_by(|a, b| (&a.0, &a.1, &a.2).cmp(&(&b.0, &b.1, &b.2)));
    ensure_unique("edges", &rows.edges, |left, right| {
        left.0 == right.0 && left.1 == right.1 && left.2 == right.2
    })?;
    rows.hyperedges.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    ensure_unique("hyperedges", &rows.hyperedges, |left, right| {
        left.0 == right.0
    })?;
    rows.edge_f64
        .sort_unstable_by(|a, b| (&a.0, &a.1, &a.2, &a.3).cmp(&(&b.0, &b.1, &b.2, &b.3)));
    ensure_unique("edge f64 attributes", &rows.edge_f64, |left, right| {
        left.0 == right.0 && left.1 == right.1 && left.2 == right.2 && left.3 == right.3
    })?;
    rows.node_currency
        .sort_unstable_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    ensure_unique(
        "node Currency attributes",
        &rows.node_currency,
        |left, right| left.0 == right.0 && left.1 == right.1,
    )?;
    rows.hyperedge_f64
        .sort_unstable_by(|a, b| (&a.0, &a.1).cmp(&(&b.0, &b.1)));
    ensure_unique(
        "hyperedge f64 attributes",
        &rows.hyperedge_f64,
        |left, right| left.0 == right.0 && left.1 == right.1,
    )?;
    rows.membership_f64
        .sort_unstable_by(|a, b| (&a.0, &a.1, &a.2).cmp(&(&b.0, &b.1, &b.2)));
    ensure_unique(
        "membership f64 attributes",
        &rows.membership_f64,
        |left, right| left.0 == right.0 && left.1 == right.1 && left.2 == right.2,
    )?;
    rows.membership_currency
        .sort_unstable_by(|a, b| (&a.0, &a.1, &a.2).cmp(&(&b.0, &b.1, &b.2)));
    ensure_unique(
        "membership Currency attributes",
        &rows.membership_currency,
        |left, right| left.0 == right.0 && left.1 == right.1 && left.2 == right.2,
    )?;
    validate_membership_rows(rows)?;
    validate_numeric_lanes(rows)?;
    validate_membership_lanes(rows)
}

/// Every membership value must hang on a (hyperedge, member) pair the member
/// lists carry. The hyperedge rows are sorted by name and each member list is
/// sorted before this runs, so both lookups are binary searches.
fn validate_membership_rows(rows: &StableGraphStateRows) -> Result<(), StableIdentityError> {
    let f64_keys = rows
        .membership_f64
        .iter()
        .take(MAX_STABLE_GRAPH_ATTRIBUTES + 1)
        .map(|row| (&row.0, &row.1));
    let currency_keys = rows
        .membership_currency
        .iter()
        .take(MAX_STABLE_GRAPH_ATTRIBUTES + 1)
        .map(|row| (&row.0, &row.1));
    for (hyperedge, member) in f64_keys.chain(currency_keys) {
        let carried = rows
            .hyperedges
            .binary_search_by(|row| row.0.as_str().cmp(hyperedge.as_str()))
            .is_ok_and(|index| {
                rows.hyperedges[index]
                    .2
                    .binary_search_by(|name| name.as_str().cmp(member.as_str()))
                    .is_ok()
            });
        if !carried {
            return Err(StableIdentityError::MembershipNotInHyperedge {
                hyperedge_local_name: hyperedge.clone(),
                member_local_name: member.clone(),
            });
        }
    }
    Ok(())
}

fn ensure_unique<T, F: Fn(&T, &T) -> bool>(
    section: &'static str,
    rows: &[T],
    equal_key: F,
) -> Result<(), StableIdentityError> {
    for pair in rows.windows(2).take(rows.len()) {
        if equal_key(&pair[0], &pair[1]) {
            return Err(StableIdentityError::DuplicateFact { section });
        }
    }
    Ok(())
}

fn validate_numeric_lanes(rows: &StableGraphStateRows) -> Result<(), StableIdentityError> {
    let mut f64_keys = BTreeSet::new();
    for (node, qname, _) in rows.node_f64.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        f64_keys.insert((node.as_str(), qname.as_str()));
    }
    for (node, qname, _) in rows
        .node_currency
        .iter()
        .take(MAX_STABLE_GRAPH_ATTRIBUTES + 1)
    {
        if f64_keys.contains(&(node.as_str(), qname.as_str())) {
            return Err(StableIdentityError::NumericLaneCollision {
                node_local_name: node.clone(),
                qname: qname.clone(),
            });
        }
    }
    Ok(())
}

/// One membership field stands in one lane. Both lanes are sorted on the same key before
/// this runs, so each lookup is a binary search.
fn validate_membership_lanes(rows: &StableGraphStateRows) -> Result<(), StableIdentityError> {
    for (hyperedge, member, qname, _) in rows
        .membership_currency
        .iter()
        .take(MAX_STABLE_GRAPH_ATTRIBUTES + 1)
    {
        if rows
            .membership_f64
            .binary_search_by(|row| (&row.0, &row.1, &row.2).cmp(&(hyperedge, member, qname)))
            .is_ok()
        {
            return Err(StableIdentityError::MembershipLaneCollision {
                hyperedge_local_name: hyperedge.clone(),
                member_local_name: member.clone(),
                qname: qname.clone(),
            });
        }
    }
    Ok(())
}

fn finite_bits(value: f64, section: &'static str) -> Result<u64, StableIdentityError> {
    if !value.is_finite() {
        return Err(StableIdentityError::NonFiniteValue { section });
    }
    Ok(if value == 0.0 { 0 } else { value.to_bits() })
}

fn stable_state_capacity(
    scenario: &str,
    rows: &StableGraphStateRows,
) -> Result<usize, StableIdentityError> {
    let mut size = checked_add("stable graph bytes", STABLE_GRAPH_DOMAIN.len(), 1 + 4)?;
    size = add_section_header(size, scenario.len())?;
    size = add_rows_capacity(size, &rows.nodes, |row| strings_capacity(&[&row.0, &row.1]))?;
    size = add_rows_capacity(size, &rows.node_f64, |row| {
        add_fixed(strings_capacity(&[&row.0, &row.1])?, 8)
    })?;
    size = add_rows_capacity(size, &rows.edges, |row| {
        add_fixed(strings_capacity(&[&row.0, &row.1, &row.2])?, 8)
    })?;
    size = add_rows_capacity(size, &rows.hyperedges, hyperedge_capacity)?;
    size = add_rows_capacity(size, &rows.edge_f64, |row| {
        add_fixed(strings_capacity(&[&row.0, &row.1, &row.2, &row.3])?, 8)
    })?;
    size = add_rows_capacity(size, &rows.node_currency, |row| {
        add_fixed(strings_capacity(&[&row.0, &row.1])?, 16)
    })?;
    size = add_rows_capacity(size, &rows.hyperedge_f64, |row| {
        add_fixed(strings_capacity(&[&row.0, &row.1])?, 8)
    })?;
    if !rows.membership_f64.is_empty() {
        size = add_rows_capacity(size, &rows.membership_f64, |row| {
            add_fixed(strings_capacity(&[&row.0, &row.1, &row.2])?, 8)
        })?;
    }
    if !rows.membership_currency.is_empty() {
        size = add_rows_capacity(size, &rows.membership_currency, |row| {
            add_fixed(strings_capacity(&[&row.0, &row.1, &row.2])?, 16)
        })?;
    }
    if rows.cursors.is_some() {
        size = add_fixed(size, 1 + 8 + 8)?;
    }
    Ok(size)
}

fn add_section_header(size: usize, row_bytes: usize) -> Result<usize, StableIdentityError> {
    checked_add("stable graph bytes", size, 1 + 4 + row_bytes)
}

fn add_rows_capacity<T, F>(
    mut size: usize,
    rows: &[T],
    row_size: F,
) -> Result<usize, StableIdentityError>
where
    F: Fn(&T) -> Result<usize, StableIdentityError>,
{
    size = checked_add("stable graph bytes", size, 1 + 4)?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        size = checked_add("stable graph bytes", size, row_size(row)?)?;
    }
    Ok(size)
}

fn hyperedge_capacity(row: &StableGraphHyperedgeRow) -> Result<usize, StableIdentityError> {
    let mut size = add_fixed(strings_capacity(&[&row.0, &row.1])?, 4)?;
    for member in row.2.iter().take(MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS + 1) {
        size = checked_add("stable graph bytes", size, 4 + member.len())?;
    }
    Ok(size)
}

fn strings_capacity(values: &[&String]) -> Result<usize, StableIdentityError> {
    let mut size = 0usize;
    for value in values.iter().take(4) {
        size = checked_add("stable graph bytes", size, 4 + value.len())?;
    }
    Ok(size)
}

fn add_fixed(size: usize, fixed: usize) -> Result<usize, StableIdentityError> {
    checked_add("stable graph bytes", size, fixed)
}

fn encode_rows(
    scenario: &str,
    rows: &StableGraphStateRows,
    capacity: usize,
) -> Result<Vec<u8>, StableIdentityError> {
    let mut output = reserve_bytes("stable graph state", capacity)?;
    output.extend_from_slice(STABLE_GRAPH_DOMAIN);
    output.push(0);
    output.extend_from_slice(&STABLE_GRAPH_STATE_LAYOUT_VERSION.to_be_bytes());
    output.push(0x01);
    append_str32(&mut output, "stable graph scenario", scenario)?;
    append_nodes(&mut output, &rows.nodes)?;
    append_node_f64(&mut output, &rows.node_f64)?;
    append_edges(&mut output, &rows.edges)?;
    append_hyperedges(&mut output, &rows.hyperedges)?;
    append_edge_f64(&mut output, &rows.edge_f64)?;
    append_node_currency(&mut output, &rows.node_currency)?;
    append_hyperedge_f64(&mut output, &rows.hyperedge_f64)?;
    if !rows.membership_f64.is_empty() {
        append_membership_f64(&mut output, &rows.membership_f64)?;
    }
    if !rows.membership_currency.is_empty() {
        append_membership_currency(&mut output, &rows.membership_currency)?;
    }
    if let Some(cursors) = rows.cursors {
        output.push(0x0b);
        output.extend_from_slice(&cursors.next_node.to_be_bytes());
        output.extend_from_slice(&cursors.next_hyperedge.to_be_bytes());
    }
    debug_assert_eq!(output.len(), capacity);
    Ok(output)
}

/// Section 0x0B exists only when the allocators are past the highest live element.
fn decode_cursors(
    cursor: &mut GraphStateCursor<'_>,
) -> Result<Option<AllocatorCursors>, StableIdentityError> {
    match cursor.bytes.get(cursor.position) {
        None => return Ok(None),
        Some(0x0b) => cursor.position += 1,
        Some(_) => return Err(canonical_refusal("stable graph trailing bytes")),
    }
    Ok(Some(AllocatorCursors {
        next_node: cursor.u64()?,
        next_hyperedge: cursor.u64()?,
    }))
}

fn append_count(output: &mut Vec<u8>, tag: u8, count: usize) -> Result<(), StableIdentityError> {
    output.push(tag);
    output.extend_from_slice(&checked_u32("stable graph section count", count)?.to_be_bytes());
    Ok(())
}

fn append_nodes(
    output: &mut Vec<u8>,
    rows: &[StableGraphNodeRow],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x02, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_NODES + 1) {
        append_str32(output, "stable node name", &row.0)?;
        append_str32(output, "stable node type", &row.1)?;
    }
    Ok(())
}

fn append_node_f64(
    output: &mut Vec<u8>,
    rows: &[StableGraphNodeF64Row],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x03, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        append_str32(output, "stable node name", &row.0)?;
        append_str32(output, "stable node attribute", &row.1)?;
        output.extend_from_slice(&row.2.to_be_bytes());
    }
    Ok(())
}

fn append_edges(
    output: &mut Vec<u8>,
    rows: &[StableGraphEdgeRow],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x04, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ELEMENTS + 1) {
        append_str32(output, "stable edge type", &row.0)?;
        append_str32(output, "stable edge source", &row.1)?;
        append_str32(output, "stable edge target", &row.2)?;
        output.extend_from_slice(&row.3.to_be_bytes());
    }
    Ok(())
}

fn append_hyperedges(
    output: &mut Vec<u8>,
    rows: &[StableGraphHyperedgeRow],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x05, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ELEMENTS + 1) {
        append_str32(output, "stable hyperedge name", &row.0)?;
        append_str32(output, "stable hyperedge type", &row.1)?;
        output.extend_from_slice(
            &checked_u32("stable hyperedge member count", row.2.len())?.to_be_bytes(),
        );
        for member in row.2.iter().take(MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS + 1) {
            append_str32(output, "stable hyperedge member", member)?;
        }
    }
    Ok(())
}

fn append_edge_f64(
    output: &mut Vec<u8>,
    rows: &[StableGraphEdgeF64Row],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x06, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        append_str32(output, "stable edge type", &row.0)?;
        append_str32(output, "stable edge source", &row.1)?;
        append_str32(output, "stable edge target", &row.2)?;
        append_str32(output, "stable edge attribute", &row.3)?;
        output.extend_from_slice(&row.4.to_be_bytes());
    }
    Ok(())
}

fn append_node_currency(
    output: &mut Vec<u8>,
    rows: &[StableGraphNodeCurrencyRow],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x07, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        append_str32(output, "stable node name", &row.0)?;
        append_str32(output, "stable Currency attribute", &row.1)?;
        output.extend_from_slice(&row.2.to_be_bytes());
    }
    Ok(())
}

fn append_hyperedge_f64(
    output: &mut Vec<u8>,
    rows: &[StableGraphHyperedgeF64Row],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x08, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        append_str32(output, "stable hyperedge name", &row.0)?;
        append_str32(output, "stable hyperedge attribute", &row.1)?;
        output.extend_from_slice(&row.2.to_be_bytes());
    }
    Ok(())
}

fn append_membership_f64(
    output: &mut Vec<u8>,
    rows: &[StableMembershipF64Row],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x09, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        append_str32(output, "stable hyperedge name", &row.0)?;
        append_str32(output, "stable hyperedge member", &row.1)?;
        append_str32(output, "stable membership attribute", &row.2)?;
        output.extend_from_slice(&row.3.to_be_bytes());
    }
    Ok(())
}

fn append_membership_currency(
    output: &mut Vec<u8>,
    rows: &[StableMembershipCurrencyRow],
) -> Result<(), StableIdentityError> {
    append_count(output, 0x0a, rows.len())?;
    for row in rows.iter().take(MAX_STABLE_GRAPH_ATTRIBUTES + 1) {
        append_str32(output, "stable hyperedge name", &row.0)?;
        append_str32(output, "stable hyperedge member", &row.1)?;
        append_str32(output, "stable membership Currency attribute", &row.2)?;
        output.extend_from_slice(&row.3.to_be_bytes());
    }
    Ok(())
}

fn append_str32(
    output: &mut Vec<u8>,
    field: &'static str,
    value: &str,
) -> Result<(), StableIdentityError> {
    output.extend_from_slice(&checked_u32(field, value.len())?.to_be_bytes());
    output.extend_from_slice(value.as_bytes());
    Ok(())
}

fn checked_u32(field: &'static str, value: usize) -> Result<u32, StableIdentityError> {
    u32::try_from(value).map_err(|_| StableIdentityError::IntegerConversion { field, value })
}

fn checked_add(
    field: &'static str,
    left: usize,
    right: usize,
) -> Result<usize, StableIdentityError> {
    left.checked_add(right)
        .ok_or(StableIdentityError::CapacityOverflow { field })
}

fn reserve_rows<T>(field: &'static str, count: usize) -> Result<Vec<T>, StableIdentityError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(count)
        .map_err(|_: TryReserveError| StableIdentityError::Allocation {
            field,
            requested: count,
        })?;
    Ok(output)
}

fn reserve_bytes(field: &'static str, capacity: usize) -> Result<Vec<u8>, StableIdentityError> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(capacity)
        .map_err(|_: TryReserveError| StableIdentityError::Allocation {
            field,
            requested: capacity,
        })?;
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::{StableMembershipCurrencyRow, StableMembershipF64Row};
    use super::{
        MAX_STABLE_GRAPH_ATTRIBUTES, MAX_STABLE_GRAPH_ELEMENTS, MAX_STABLE_GRAPH_FACT_UNITS,
        MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS, MAX_STABLE_GRAPH_NODES, MAX_STABLE_GRAPH_STATE_BYTES,
    };
    use crate::stable_element::StableIdentityError;

    #[test]
    fn every_stable_state_ceiling_accepts_maximum_and_refuses_plus_one() {
        let section_limits = [
            ("nodes", MAX_STABLE_GRAPH_NODES),
            ("edges", MAX_STABLE_GRAPH_ELEMENTS),
            ("hyperedges", MAX_STABLE_GRAPH_ELEMENTS),
            ("node f64 attributes", MAX_STABLE_GRAPH_ATTRIBUTES),
            ("edge f64 attributes", MAX_STABLE_GRAPH_ATTRIBUTES),
            ("node Currency attributes", MAX_STABLE_GRAPH_ATTRIBUTES),
            ("hyperedge f64 attributes", MAX_STABLE_GRAPH_ATTRIBUTES),
            ("membership f64 attributes", MAX_STABLE_GRAPH_ATTRIBUTES),
            ("hyperedge members", MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS),
        ];
        for (section, maximum) in section_limits {
            assert_eq!(super::validate_section(section, maximum, maximum), Ok(()));
            assert_eq!(
                super::validate_section(section, maximum + 1, maximum),
                Err(StableIdentityError::StateSectionLimit {
                    section,
                    actual: maximum + 1,
                    maximum,
                })
            );
        }
        assert_eq!(
            super::validate_fact_units(MAX_STABLE_GRAPH_FACT_UNITS),
            Ok(())
        );
        assert_eq!(
            super::validate_fact_units(MAX_STABLE_GRAPH_FACT_UNITS + 1),
            Err(StableIdentityError::FactUnitLimit {
                actual: MAX_STABLE_GRAPH_FACT_UNITS + 1,
                maximum: MAX_STABLE_GRAPH_FACT_UNITS,
            })
        );
        assert_eq!(
            super::validate_state_byte_size(MAX_STABLE_GRAPH_STATE_BYTES),
            Ok(())
        );
        assert_eq!(
            super::validate_state_byte_size(MAX_STABLE_GRAPH_STATE_BYTES + 1),
            Err(StableIdentityError::ByteLimit {
                field: "stable graph state",
                actual: MAX_STABLE_GRAPH_STATE_BYTES + 1,
                maximum: MAX_STABLE_GRAPH_STATE_BYTES,
            })
        );
    }

    #[test]
    fn finite_bits_normalize_both_zeros_and_refuse_nan_and_infinity() {
        assert_eq!(super::finite_bits(0.0, "test"), Ok(0));
        assert_eq!(super::finite_bits(-0.0, "test"), Ok(0));
        assert_eq!(
            super::finite_bits(f64::NAN, "test"),
            Err(StableIdentityError::NonFiniteValue { section: "test" })
        );
        assert_eq!(
            super::finite_bits(f64::INFINITY, "test"),
            Err(StableIdentityError::NonFiniteValue { section: "test" })
        );
    }

    fn authored_state() -> crate::stable_state::StableGraphState {
        use crate::stable_state::{
            compose_stable_graph_state_from_rows, StableGraphStateRowsInput,
        };
        compose_stable_graph_state_from_rows(
            "test/stable-state",
            StableGraphStateRowsInput {
                nodes: vec![
                    ("node-a".to_owned(), "NodeType/TERRITORY".to_owned()),
                    ("node-b".to_owned(), "NodeType/ORGANIZATION".to_owned()),
                ],
                node_f64: vec![(
                    "node-a".to_owned(),
                    "social-class/probability".to_owned(),
                    0.5_f64.to_bits(),
                )],
                edges: vec![(
                    "PRESENCE".to_owned(),
                    "node-b".to_owned(),
                    "node-a".to_owned(),
                    1.0_f64.to_bits(),
                )],
                hyperedges: vec![(
                    "hyperedge-a".to_owned(),
                    "HyperedgeType/MARKET".to_owned(),
                    vec!["node-b".to_owned(), "node-a".to_owned()],
                )],
                edge_f64: vec![(
                    "PRESENCE".to_owned(),
                    "node-b".to_owned(),
                    "node-a".to_owned(),
                    "business/probability".to_owned(),
                    0.25_f64.to_bits(),
                )],
                node_currency: vec![(
                    "node-b".to_owned(),
                    "business/revenue".to_owned(),
                    i128::from(42_i64),
                )],
                hyperedge_f64: vec![(
                    "hyperedge-a".to_owned(),
                    "market/probability".to_owned(),
                    0.75_f64.to_bits(),
                )],
                membership_f64: Vec::new(),
                membership_currency: Vec::new(),
                cursors: None,
            },
        )
        .expect("the authored rows compose one canonical state")
    }

    fn input_with_membership(
        membership_f64: Vec<StableMembershipF64Row>,
    ) -> crate::stable_state::StableGraphStateRowsInput {
        let state = authored_state();
        let rows = state.rows();
        crate::stable_state::StableGraphStateRowsInput {
            nodes: rows.nodes().to_vec(),
            node_f64: rows.node_f64().to_vec(),
            edges: rows.edges().to_vec(),
            hyperedges: rows.hyperedges().to_vec(),
            edge_f64: rows.edge_f64().to_vec(),
            node_currency: rows.node_currency().to_vec(),
            hyperedge_f64: rows.hyperedge_f64().to_vec(),
            membership_f64,
            membership_currency: Vec::new(),
            cursors: None,
        }
    }

    fn amount_row(hyperedge: &str, member: &str, qname: &str) -> StableMembershipCurrencyRow {
        (
            hyperedge.to_owned(),
            member.to_owned(),
            qname.to_owned(),
            319_502_463_680_743_201,
        )
    }

    fn compose_with_amounts(
        membership_f64: Vec<StableMembershipF64Row>,
        membership_currency: Vec<StableMembershipCurrencyRow>,
    ) -> Result<super::StableGraphState, StableIdentityError> {
        super::compose_stable_graph_state_from_rows(
            "test/stable-state",
            crate::stable_state::StableGraphStateRowsInput {
                membership_currency,
                ..input_with_membership(membership_f64)
            },
        )
    }

    /// Section 0x0A is hand-written: tag, count, the three names, the i128 micro-units. It
    /// follows section 0x08 directly when no membership carries a binary64 value.
    #[test]
    fn the_tenth_section_is_pinned_and_decodes_with_or_without_the_ninth() {
        let bare = authored_state();
        let alone = compose_with_amounts(
            Vec::new(),
            vec![amount_row("hyperedge-a", "node-a", "market/wages")],
        )
        .expect("a membership amount composes");
        let name = |text: &str| {
            let length = u32::try_from(text.len()).expect("a short fixture name");
            [&length.to_be_bytes()[..], text.as_bytes()].concat()
        };
        let section = [
            &[0x0a_u8, 0x00, 0x00, 0x00, 0x01][..],
            &name("hyperedge-a"),
            &name("node-a"),
            &name("market/wages"),
            &[0x00; 8],
            &[0x04, 0x6f, 0x19, 0xcc, 0x44, 0x8d, 0x87, 0x21],
        ]
        .concat();
        let mut expected = bare.canonical_bytes().to_vec();
        expected.extend_from_slice(&section);
        assert_eq!(alone.canonical_bytes(), expected.as_slice());
        assert_eq!(
            super::StableGraphState::decode(&expected),
            Ok(alone.clone())
        );
        assert_eq!(
            alone.rows().membership_currency(),
            [amount_row("hyperedge-a", "node-a", "market/wages")]
        );

        let both = compose_with_amounts(
            vec![membership_row("hyperedge-a", "node-a")],
            vec![amount_row("hyperedge-a", "node-a", "market/wages")],
        )
        .expect("one membership carries a binary64 value and an amount");
        assert!(both.canonical_bytes().ends_with(&section));
        assert_eq!(
            super::StableGraphState::decode(both.canonical_bytes()),
            Ok(both)
        );
    }

    #[test]
    fn stable_graph_refuses_an_amount_off_a_membership_twice_or_in_both_lanes() {
        assert_eq!(
            compose_with_amounts(
                Vec::new(),
                vec![amount_row("hyperedge-a", "node-z", "market/wages")]
            ),
            Err(StableIdentityError::MembershipNotInHyperedge {
                hyperedge_local_name: "hyperedge-a".to_owned(),
                member_local_name: "node-z".to_owned(),
            })
        );
        assert_eq!(
            compose_with_amounts(
                Vec::new(),
                vec![
                    amount_row("hyperedge-a", "node-a", "market/wages"),
                    amount_row("hyperedge-a", "node-a", "market/wages"),
                ]
            ),
            Err(StableIdentityError::DuplicateFact {
                section: "membership Currency attributes"
            })
        );
        assert_eq!(
            compose_with_amounts(
                vec![membership_row("hyperedge-a", "node-a")],
                vec![amount_row("hyperedge-a", "node-a", "market/households")]
            ),
            Err(StableIdentityError::MembershipLaneCollision {
                hyperedge_local_name: "hyperedge-a".to_owned(),
                member_local_name: "node-a".to_owned(),
                qname: "market/households".to_owned(),
            })
        );
    }

    #[test]
    fn stable_graph_refuses_an_empty_tenth_section() {
        let state = authored_state();
        let mut bytes = state.canonical_bytes().to_vec();
        bytes.push(0x0a);
        bytes.extend_from_slice(&0_u32.to_be_bytes());
        assert_eq!(
            super::StableGraphState::decode(&bytes),
            Err(StableIdentityError::CanonicalBytes {
                field: "stable graph empty membership Currency section"
            })
        );
    }

    fn membership_row(hyperedge: &str, member: &str) -> StableMembershipF64Row {
        (
            hyperedge.to_owned(),
            member.to_owned(),
            "market/households".to_owned(),
            2.0_f64.to_bits(),
        )
    }

    #[test]
    fn stable_graph_refuses_a_value_for_a_non_member() {
        let compose = |row| {
            super::compose_stable_graph_state_from_rows(
                "test/stable-state",
                input_with_membership(vec![row]),
            )
        };
        assert!(compose(membership_row("hyperedge-a", "node-a")).is_ok());
        assert_eq!(
            compose(membership_row("hyperedge-a", "node-z")),
            Err(StableIdentityError::MembershipNotInHyperedge {
                hyperedge_local_name: "hyperedge-a".to_owned(),
                member_local_name: "node-z".to_owned(),
            })
        );
        assert_eq!(
            compose(membership_row("hyperedge-z", "node-a")),
            Err(StableIdentityError::MembershipNotInHyperedge {
                hyperedge_local_name: "hyperedge-z".to_owned(),
                member_local_name: "node-a".to_owned(),
            })
        );
        assert_eq!(
            super::compose_stable_graph_state_from_rows(
                "test/stable-state",
                input_with_membership(vec![
                    membership_row("hyperedge-a", "node-a"),
                    membership_row("hyperedge-a", "node-a"),
                ]),
            ),
            Err(StableIdentityError::DuplicateFact {
                section: "membership f64 attributes"
            })
        );
    }

    #[test]
    fn stable_graph_refuses_an_empty_ninth_section() {
        let state = authored_state();
        let mut bytes = state.canonical_bytes().to_vec();
        bytes.push(0x09);
        bytes.extend_from_slice(&0_u32.to_be_bytes());
        assert_eq!(
            super::StableGraphState::decode(&bytes),
            Err(StableIdentityError::CanonicalBytes {
                field: "stable graph empty membership section"
            })
        );
    }

    #[test]
    fn stable_graph_decoder_is_the_exact_inverse_of_the_encoder() {
        let state = authored_state();
        let decoded = super::StableGraphState::decode(state.canonical_bytes())
            .expect("every canonical graph state decodes");
        assert_eq!(decoded, state, "the decoder returns the encoded state");
        assert_eq!(
            decoded.canonical_bytes(),
            state.canonical_bytes(),
            "the decoded state preserves the exact canonical bytes"
        );
        assert_eq!(
            decoded.digest(),
            state.digest(),
            "the decoded state preserves its identity digest"
        );
    }

    #[test]
    fn stable_graph_decoder_refuses_wrong_header_trailing_and_unsorted_bytes() {
        let state = authored_state();
        let bytes = state.canonical_bytes();
        let mut wrong_domain = bytes.to_vec();
        wrong_domain[0] ^= 0xff;
        assert_eq!(
            super::StableGraphState::decode(&wrong_domain),
            Err(StableIdentityError::CanonicalBytes {
                field: "stable graph domain"
            })
        );
        let mut trailing = bytes.to_vec();
        trailing.push(0);
        assert_eq!(
            super::StableGraphState::decode(&trailing),
            Err(StableIdentityError::CanonicalBytes {
                field: "stable graph trailing bytes"
            })
        );
        let mut unsorted = bytes.to_vec();
        let position = unsorted
            .windows(9)
            .position(|window| window == b"node-a\0\0\0")
            .expect("the fixture encodes its first node name once");
        unsorted[position] = b'z';
        assert_eq!(
            super::StableGraphState::decode(&unsorted),
            Err(StableIdentityError::CanonicalBytes {
                field: "stable graph canonical order"
            })
        );
    }
}
