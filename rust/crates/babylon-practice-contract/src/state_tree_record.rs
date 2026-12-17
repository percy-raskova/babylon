//! The State tree's saved record: what City PD's State holds and remembers.
//!
//! The canonical bytes are the domain, a zero separator, a big-endian `u16`
//! version, the held node count as a `u32`, each held slug as a one-byte
//! length and its bytes in adoption order (catalog depth, then slug), then the
//! memory: the three remembered threat counts as `u64` (open cases, known
//! members, documented public acts in the last 13 periods), a presence byte and
//! the last adoption period (zero when absent). Decoding replays the held
//! nodes through `adopt`, so a decoded holding always satisfies the catalog.

use std::fmt::{Display, Formatter, Result as FormatResult};

use crate::{PerceivedThreat, StateTreeMemory, TreeCatalog, TreeHolding, TreeNodeId};

/// Domain of the State tree record's canonical bytes.
pub const STATE_TREE_RECORD_DOMAIN_BYTES: &[u8] = b"babylon.state-tree-record.v1";
/// Version of the State tree record's canonical bytes. Version 2: the third remembered count
/// is the public acts City PD had documented (ADR344 R4), no longer the strikes its cases
/// recorded; a version 1 record is refused, not read as the other count.
pub const STATE_TREE_RECORD_VERSION: u16 = 2;

/// What the State holds of its tree and remembers of its last adoption.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateTreeRecord {
    pub holding: TreeHolding,
    pub memory: StateTreeMemory,
}

/// Why saved State tree bytes cannot be read back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateTreeRecordError {
    /// The bytes do not start with the record's domain.
    Domain,
    /// The version is not one this build reads.
    Version,
    /// The bytes end early or run on past the record.
    Framing,
    /// A held slug is not a node of the catalog, or is held twice.
    UnknownNode,
    /// The held nodes are not in adoption order, or one's requirements are not held.
    Order,
    /// A slug is longer than one length byte can name.
    SlugTooLong,
}

impl Display for StateTreeRecordError {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "State tree record: {self:?}")
    }
}

impl std::error::Error for StateTreeRecordError {}

fn adoption_order<'record>(
    catalog: &TreeCatalog,
    holding: &'record TreeHolding,
) -> Result<Vec<&'record TreeNodeId>, StateTreeRecordError> {
    let mut held = holding
        .iter()
        .map(|id| {
            catalog
                .depth(id)
                .map(|depth| (depth, id))
                .ok_or(StateTreeRecordError::UnknownNode)
        })
        .collect::<Result<Vec<_>, _>>()?;
    held.sort();
    Ok(held.into_iter().map(|(_, id)| id).collect())
}

/// The record's canonical bytes.
///
/// # Errors
///
/// Returns [`StateTreeRecordError::UnknownNode`] when the holding names a node
/// outside `catalog`, or [`StateTreeRecordError::SlugTooLong`] for a slug of
/// more than 255 bytes.
pub fn encode_state_tree_record(
    catalog: &TreeCatalog,
    record: &StateTreeRecord,
) -> Result<Vec<u8>, StateTreeRecordError> {
    let order = adoption_order(catalog, &record.holding)?;
    let mut bytes = Vec::from(STATE_TREE_RECORD_DOMAIN_BYTES);
    bytes.push(0);
    bytes.extend_from_slice(&STATE_TREE_RECORD_VERSION.to_be_bytes());
    let count = u32::try_from(order.len()).map_err(|_| StateTreeRecordError::Framing)?;
    bytes.extend_from_slice(&count.to_be_bytes());
    for id in order {
        let slug = id.as_str().as_bytes();
        let length = u8::try_from(slug.len()).map_err(|_| StateTreeRecordError::SlugTooLong)?;
        bytes.push(length);
        bytes.extend_from_slice(slug);
    }
    let remembered = record.memory.threat_at_last_adoption;
    for count in [
        remembered.open_cases,
        remembered.known_members,
        remembered.public_acts_last_13,
    ] {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    bytes.push(u8::from(record.memory.last_adoption_period.is_some()));
    bytes.extend_from_slice(
        &record
            .memory
            .last_adoption_period
            .unwrap_or(0)
            .to_be_bytes(),
    );
    Ok(bytes)
}

struct Reader<'bytes> {
    bytes: &'bytes [u8],
}

impl<'bytes> Reader<'bytes> {
    fn take(&mut self, length: usize) -> Result<&'bytes [u8], StateTreeRecordError> {
        if self.bytes.len() < length {
            return Err(StateTreeRecordError::Framing);
        }
        let (head, rest) = self.bytes.split_at(length);
        self.bytes = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], StateTreeRecordError> {
        self.take(N)?
            .try_into()
            .map_err(|_| StateTreeRecordError::Framing)
    }

    fn u64(&mut self) -> Result<u64, StateTreeRecordError> {
        Ok(u64::from_be_bytes(self.array()?))
    }
}

/// Read a record back from its canonical bytes.
///
/// # Errors
///
/// Returns the [`StateTreeRecordError`] that names what is wrong.
pub fn decode_state_tree_record(
    catalog: &TreeCatalog,
    bytes: &[u8],
) -> Result<StateTreeRecord, StateTreeRecordError> {
    let mut reader = Reader { bytes };
    if reader.take(STATE_TREE_RECORD_DOMAIN_BYTES.len())? != STATE_TREE_RECORD_DOMAIN_BYTES
        || reader.take(1)? != [0]
    {
        return Err(StateTreeRecordError::Domain);
    }
    if u16::from_be_bytes(reader.array()?) != STATE_TREE_RECORD_VERSION {
        return Err(StateTreeRecordError::Version);
    }
    let count = u32::from_be_bytes(reader.array()?);
    let mut holding = TreeHolding::new();
    for _ in 0..count {
        let length = usize::from(reader.take(1)?[0]);
        let slug = std::str::from_utf8(reader.take(length)?)
            .map_err(|_| StateTreeRecordError::UnknownNode)?;
        let id = TreeNodeId::new(slug).map_err(|_| StateTreeRecordError::UnknownNode)?;
        let node = catalog.get(&id).ok_or(StateTreeRecordError::UnknownNode)?;
        if holding.contains(&id) {
            return Err(StateTreeRecordError::UnknownNode);
        }
        holding = crate::adopt(catalog, &holding, &id, node.cost)
            .map_err(|_| StateTreeRecordError::Order)?;
    }
    let threat_at_last_adoption = PerceivedThreat {
        open_cases: reader.u64()?,
        known_members: reader.u64()?,
        public_acts_last_13: reader.u64()?,
    };
    let last_adoption_period = match reader.take(1)? {
        [0] => {
            if reader.u64()? != 0 {
                return Err(StateTreeRecordError::Framing);
            }
            None
        }
        [1] => Some(reader.u64()?),
        _ => return Err(StateTreeRecordError::Framing),
    };
    if !reader.bytes.is_empty() {
        return Err(StateTreeRecordError::Framing);
    }
    let record = StateTreeRecord {
        holding,
        memory: StateTreeMemory {
            threat_at_last_adoption,
            last_adoption_period,
        },
    };
    if encode_state_tree_record(catalog, &record)? != bytes {
        return Err(StateTreeRecordError::Order);
    }
    Ok(record)
}
