//! The stored form of a stable graph state: every name once.
//!
//! The identity of a stable graph state is SHA-256 over canonical bytes that repeat the names of a
//! row in every row. In the national game those names are nearly all of its 121 MB, so the state is
//! stored in this form instead. A node, a hyperedge and a field are each written once, and a row
//! names them by their place. Nothing is left out: the rows read back are the rows written.
//!
//! All integers are big-endian. The form is, in order:
//!
//! 1. the domain, a zero byte and the layout version (`u32`);
//! 2. the scenario;
//! 3. the node types, then each node: its name and the place of its type;
//! 4. the edge types, then each edge: the places of its type, source and target, and its strength;
//! 5. the hyperedge types, then each hyperedge: its name, the place of its type, and the places of
//!    its members;
//! 6. six value sections: node f64, edge f64, node Currency, hyperedge f64, membership f64 and
//!    membership Currency. A section lists its fields, and for each field its values: the place of
//!    the owner, then the value;
//! 7. the two allocators' next ids (`u64` each), and only in a world where they are past the highest
//!    live element, because a rule took one out (ADR423). Any other world ends with the values.
//!
//! A name is its length (`u32`) and its bytes, a place is a `u32`, and a list starts with its count
//! (`u32`). A membership's place counts the members of every hyperedge in order.
use std::collections::BTreeSet;

use crate::allocator_state::AllocatorCursors;
use crate::stable_element::StableIdentityError;
use crate::stable_state::{
    self, StableGraphStateRows, StableGraphStateRowsInput, MAX_STABLE_GRAPH_ATTRIBUTES,
    MAX_STABLE_GRAPH_ELEMENTS, MAX_STABLE_GRAPH_FACT_UNITS, MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS,
    MAX_STABLE_GRAPH_NODES, MAX_STABLE_GRAPH_STATE_BYTES,
};

const STORED_GRAPH_DOMAIN: &[u8] = b"babylon.stored-stable-graph";
const STORED_GRAPH_LAYOUT_VERSION: u32 = 1;

fn refusal(field: &'static str) -> StableIdentityError {
    StableIdentityError::CanonicalBytes { field }
}

/// Write the stored form of sorted, validated rows.
pub(crate) fn encode(
    scenario: &str,
    rows: &StableGraphStateRows,
) -> Result<Vec<u8>, StableIdentityError> {
    let mut output = Writer::default();
    output.put(STORED_GRAPH_DOMAIN)?;
    output.put(&[0])?;
    output.put(&STORED_GRAPH_LAYOUT_VERSION.to_be_bytes())?;
    output.name(scenario)?;

    let node_types = output.table(rows.nodes().iter().map(|row| row.1.as_str()))?;
    output.count(rows.nodes().len())?;
    for (name, node_type) in rows.nodes() {
        output.name(name)?;
        output.place(place(&node_types, node_type)?)?;
    }

    let edge_types = output.table(rows.edges().iter().map(|row| row.0.as_str()))?;
    output.count(rows.edges().len())?;
    for (edge_type, source, target, strength) in rows.edges() {
        output.place(place(&edge_types, edge_type)?)?;
        output.place(node_place(rows, source)?)?;
        output.place(node_place(rows, target)?)?;
        output.put(&strength.to_be_bytes())?;
    }

    let hyperedge_types = output.table(rows.hyperedges().iter().map(|row| row.1.as_str()))?;
    output.count(rows.hyperedges().len())?;
    for (name, hyperedge_type, members) in rows.hyperedges() {
        output.name(name)?;
        output.place(place(&hyperedge_types, hyperedge_type)?)?;
        output.count(members.len())?;
        for member in members {
            output.place(node_place(rows, member)?)?;
        }
    }

    let nodes = || rows.nodes().iter().map(|row| row.0.as_str());
    let edges = || {
        rows.edges()
            .iter()
            .map(|row| (row.0.as_str(), row.1.as_str(), row.2.as_str()))
    };
    let hyperedges = || rows.hyperedges().iter().map(|row| row.0.as_str());
    let memberships = || {
        rows.hyperedges().iter().flat_map(|row| {
            let name = row.0.as_str();
            row.2.iter().map(move |member| (name, member.as_str()))
        })
    };
    output.values(
        nodes(),
        rows.node_f64()
            .iter()
            .map(|row| (row.0.as_str(), row.1.as_str(), row.2.to_be_bytes())),
    )?;
    output.values(
        edges(),
        rows.edge_f64().iter().map(|row| {
            (
                (row.0.as_str(), row.1.as_str(), row.2.as_str()),
                row.3.as_str(),
                row.4.to_be_bytes(),
            )
        }),
    )?;
    output.values(
        nodes(),
        rows.node_currency()
            .iter()
            .map(|row| (row.0.as_str(), row.1.as_str(), row.2.to_be_bytes())),
    )?;
    output.values(
        hyperedges(),
        rows.hyperedge_f64()
            .iter()
            .map(|row| (row.0.as_str(), row.1.as_str(), row.2.to_be_bytes())),
    )?;
    output.values(
        memberships(),
        rows.membership_f64().iter().map(|row| {
            (
                (row.0.as_str(), row.1.as_str()),
                row.2.as_str(),
                row.3.to_be_bytes(),
            )
        }),
    )?;
    output.values(
        memberships(),
        rows.membership_currency().iter().map(|row| {
            (
                (row.0.as_str(), row.1.as_str()),
                row.2.as_str(),
                row.3.to_be_bytes(),
            )
        }),
    )?;
    if let Some(cursors) = rows.cursors() {
        output.put(&cursors.next_node.to_be_bytes())?;
        output.put(&cursors.next_hyperedge.to_be_bytes())?;
    }
    Ok(output.0)
}

/// The place of `name` in a sorted table.
fn place(table: &[&str], name: &str) -> Result<usize, StableIdentityError> {
    table
        .binary_search(&name)
        .map_err(|_| refusal("stored graph name"))
}

fn node_place(rows: &StableGraphStateRows, name: &str) -> Result<usize, StableIdentityError> {
    rows.nodes()
        .binary_search_by(|row| row.0.as_str().cmp(name))
        .map_err(|_| refusal("stored graph node"))
}

/// The stored bytes so far. Every append is refused once it would pass the state's bound.
#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn put(&mut self, bytes: &[u8]) -> Result<(), StableIdentityError> {
        stable_state::validate_state_byte_size(self.0.len().saturating_add(bytes.len()))?;
        self.0
            .try_reserve(bytes.len())
            .map_err(|_| StableIdentityError::Allocation {
                field: "stored graph",
                requested: bytes.len(),
            })?;
        self.0.extend_from_slice(bytes);
        Ok(())
    }

    fn count(&mut self, count: usize) -> Result<(), StableIdentityError> {
        self.put(&stable_state::checked_u32("stored graph count", count)?.to_be_bytes())
    }

    fn place(&mut self, place: usize) -> Result<(), StableIdentityError> {
        self.put(&stable_state::checked_u32("stored graph place", place)?.to_be_bytes())
    }

    fn name(&mut self, name: &str) -> Result<(), StableIdentityError> {
        self.count(name.len())?;
        self.put(name.as_bytes())
    }

    /// Write the distinct names, sorted, and return them.
    fn table<'a>(
        &mut self,
        names: impl Iterator<Item = &'a str>,
    ) -> Result<Vec<&'a str>, StableIdentityError> {
        let table: Vec<&str> = names.collect::<BTreeSet<_>>().into_iter().collect();
        self.count(table.len())?;
        for name in &table {
            self.name(name)?;
        }
        Ok(table)
    }

    /// Write one value section. The owners and the values are sorted by the same key, so one pass
    /// finds the place of every value's owner.
    fn values<'a, O: Ord, const WIDTH: usize>(
        &mut self,
        owners: impl Iterator<Item = O>,
        values: impl Iterator<Item = (O, &'a str, [u8; WIDTH])> + Clone,
    ) -> Result<(), StableIdentityError> {
        let fields = self.table(values.clone().map(|value| value.1))?;
        let mut owners = owners.enumerate().peekable();
        let mut placed: Vec<Vec<(usize, [u8; WIDTH])>> = vec![Vec::new(); fields.len()];
        for (owner, field, value) in values {
            while owners.next_if(|(_, next)| *next < owner).is_some() {}
            let (at, _) = owners
                .peek()
                .filter(|(_, next)| *next == owner)
                .ok_or_else(|| refusal("stored graph owner"))?;
            placed[place(&fields, field)?].push((*at, value));
        }
        for rows in placed {
            self.count(rows.len())?;
            for (at, value) in rows {
                self.place(at)?;
                self.put(&value)?;
            }
        }
        Ok(())
    }
}

/// Read a stored form back into rows. The caller sorts them and refuses bytes they do not encode to.
pub(crate) fn decode(
    bytes: &[u8],
) -> Result<(String, StableGraphStateRowsInput), StableIdentityError> {
    if bytes.len() > MAX_STABLE_GRAPH_STATE_BYTES {
        stable_state::validate_state_byte_size(bytes.len())?;
    }
    let mut input = Reader(bytes);
    input.header()?;
    let scenario = input.name()?;

    let node_types = input.table()?;
    let nodes = input.rows("nodes", MAX_STABLE_GRAPH_NODES, |input| {
        Ok((input.name()?, input.named(&node_types)?))
    })?;
    let node = |input: &mut Reader<'_>| input.at(&nodes).map(|row| row.0.clone());

    let edge_types = input.table()?;
    let edges = input.rows("edges", MAX_STABLE_GRAPH_ELEMENTS, |input| {
        Ok((
            input.named(&edge_types)?,
            node(input)?,
            node(input)?,
            u64::from_be_bytes(input.array()?),
        ))
    })?;

    let hyperedge_types = input.table()?;
    let hyperedges = input.rows("hyperedges", MAX_STABLE_GRAPH_ELEMENTS, |input| {
        Ok((
            input.name()?,
            input.named(&hyperedge_types)?,
            input.rows(
                "hyperedge members",
                MAX_STABLE_GRAPH_HYPEREDGE_MEMBERS,
                node,
            )?,
        ))
    })?;
    let members = fact_units(&hyperedges)?;
    let mut memberships = stable_state::reserve_rows("stored graph memberships", members)?;
    for (name, _, members) in &hyperedges {
        memberships.extend(members.iter().map(|member| (name, member)));
    }

    let node_f64 = input.values("node f64 attributes", &nodes, |row, field, value| {
        (row.0.clone(), field, u64::from_be_bytes(value))
    })?;
    let edge_f64 = input.values("edge f64 attributes", &edges, |row, field, value| {
        let (edge_type, source, target, _) = row.clone();
        (edge_type, source, target, field, u64::from_be_bytes(value))
    })?;
    let node_currency = input.values("node Currency attributes", &nodes, |row, field, value| {
        (row.0.clone(), field, i128::from_be_bytes(value))
    })?;
    let hyperedge_f64 = input.values(
        "hyperedge f64 attributes",
        &hyperedges,
        |row, field, value| (row.0.clone(), field, u64::from_be_bytes(value)),
    )?;
    let membership_f64 = input.values(
        "membership f64 attributes",
        &memberships,
        |(hyperedge, member), field, value| {
            (
                (*hyperedge).clone(),
                (*member).clone(),
                field,
                u64::from_be_bytes(value),
            )
        },
    )?;
    let membership_currency = input.values(
        "membership Currency attributes",
        &memberships,
        |(hyperedge, member), field, value| {
            (
                (*hyperedge).clone(),
                (*member).clone(),
                field,
                i128::from_be_bytes(value),
            )
        },
    )?;
    let cursors = input.cursors()?;
    if !input.0.is_empty() {
        return Err(refusal("stored graph trailing bytes"));
    }
    drop(memberships);
    Ok((
        scenario,
        StableGraphStateRowsInput {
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
        },
    ))
}

/// The number of memberships in `hyperedges`, within the state's bound.
fn fact_units(hyperedges: &[(String, String, Vec<String>)]) -> Result<usize, StableIdentityError> {
    let members = hyperedges.iter().map(|row| row.2.len()).sum();
    if members > MAX_STABLE_GRAPH_FACT_UNITS {
        return Err(StableIdentityError::FactUnitLimit {
            actual: members,
            maximum: MAX_STABLE_GRAPH_FACT_UNITS,
        });
    }
    Ok(members)
}

/// The stored bytes not yet read.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], StableIdentityError> {
        let (taken, rest) = self
            .0
            .split_at_checked(count)
            .ok_or_else(|| refusal("stored graph truncated"))?;
        self.0 = rest;
        Ok(taken)
    }

    fn header(&mut self) -> Result<(), StableIdentityError> {
        if self.take(STORED_GRAPH_DOMAIN.len())? != STORED_GRAPH_DOMAIN {
            return Err(refusal("stored graph domain"));
        }
        if self.take(1)? != [0] {
            return Err(refusal("stored graph header flag"));
        }
        if self.u32()? != STORED_GRAPH_LAYOUT_VERSION {
            return Err(refusal("stored graph layout version"));
        }
        Ok(())
    }

    fn array<const WIDTH: usize>(&mut self) -> Result<[u8; WIDTH], StableIdentityError> {
        let mut value = [0; WIDTH];
        value.copy_from_slice(self.take(WIDTH)?);
        Ok(value)
    }

    fn u32(&mut self) -> Result<u32, StableIdentityError> {
        Ok(u32::from_be_bytes(self.array()?))
    }

    fn index(&mut self) -> Result<usize, StableIdentityError> {
        Ok(usize::try_from(self.u32()?).unwrap_or(usize::MAX))
    }

    fn name(&mut self) -> Result<String, StableIdentityError> {
        let length = self.index()?;
        let text = std::str::from_utf8(self.take(length)?)
            .map_err(|_| refusal("stored graph name bytes"))?;
        stable_state::copy_stable_string("stored graph name", text)
    }

    /// The allocators' next ids, or none where the bytes end with the values.
    fn cursors(&mut self) -> Result<Option<AllocatorCursors>, StableIdentityError> {
        if self.0.is_empty() {
            return Ok(None);
        }
        Ok(Some(AllocatorCursors {
            next_node: u64::from_be_bytes(self.array()?),
            next_hyperedge: u64::from_be_bytes(self.array()?),
        }))
    }

    /// Read a place and return what stands there.
    fn at<'t, T>(&mut self, table: &'t [T]) -> Result<&'t T, StableIdentityError> {
        table
            .get(self.index()?)
            .ok_or_else(|| refusal("stored graph place"))
    }

    fn named(&mut self, table: &[String]) -> Result<String, StableIdentityError> {
        self.at(table).cloned()
    }

    fn table(&mut self) -> Result<Vec<String>, StableIdentityError> {
        self.rows(
            "stored graph names",
            MAX_STABLE_GRAPH_ATTRIBUTES,
            Self::name,
        )
    }

    /// Read a list: its count, then each row.
    fn rows<T>(
        &mut self,
        section: &'static str,
        maximum: usize,
        mut row: impl FnMut(&mut Self) -> Result<T, StableIdentityError>,
    ) -> Result<Vec<T>, StableIdentityError> {
        let actual = self.index()?;
        if actual > maximum {
            return Err(StableIdentityError::StateSectionLimit {
                section,
                actual,
                maximum,
            });
        }
        // Every row takes a byte or more, so a count past the bytes left is false.
        if actual > self.0.len() {
            return Err(refusal("stored graph count"));
        }
        let mut rows = stable_state::reserve_rows(section, actual)?;
        for _ in 0..actual {
            rows.push(row(self)?);
        }
        Ok(rows)
    }

    /// Read one value section.
    fn values<O, T, const WIDTH: usize>(
        &mut self,
        section: &'static str,
        owners: &[O],
        row: impl Fn(&O, String, [u8; WIDTH]) -> T,
    ) -> Result<Vec<T>, StableIdentityError> {
        let fields = self.table()?;
        let mut values = Vec::new();
        for field in fields {
            let mut read = self.rows(section, MAX_STABLE_GRAPH_ATTRIBUTES, |input| {
                let owner = input.at(owners)?;
                Ok(row(owner, field.clone(), input.array()?))
            })?;
            values.append(&mut read);
        }
        Ok(values)
    }
}

#[cfg(test)]
#[path = "stable_stored_form_tests.rs"]
mod tests;
