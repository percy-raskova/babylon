//! Allocator state that is real world state but not graph content.
//!
//! [`crate::state_hash::CanonicalState`] deliberately hashes live graph
//! facts only. Monotonic identity cursors are different: removing an object
//! does not rewind them, and the next minted identity affects every later
//! reference. Tick-level world hashing therefore consumes this sibling
//! contract without changing the established graph-state byte layout.

use crate::substrate::{HyperedgeId, NodeId};

/// The cursor state of each monotonic graph identity allocator.
///
/// `u64::MAX` is the reserved exhausted-cursor sentinel for either lane. It
/// is never a mintable identity. The last mintable identity is therefore
/// `u64::MAX - 1`; a successful mint there advances its cursor to the
/// sentinel, and every later mint refuses without mutation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllocatorCursors {
    /// The next [`crate::substrate::NodeId`] value, or `u64::MAX` when the
    /// node allocator is exhausted.
    pub next_node: u64,
    /// The next [`crate::substrate::HyperedgeId`] value, or `u64::MAX` when
    /// the hyperedge allocator is exhausted.
    pub next_hyperedge: u64,
}

impl AllocatorCursors {
    /// The cursors of allocators that gave exactly the live elements and no later one: one past the highest live
    /// identity in each lane. An opening's cursors are these, and so are those of a world that lost nothing it
    /// minted last.
    #[must_use]
    pub fn after(
        nodes: &[(NodeId, String)],
        hyperedges: &[(HyperedgeId, String, Vec<NodeId>)],
    ) -> Self {
        Self {
            next_node: nodes
                .iter()
                .map(|(node, _)| node.0.saturating_add(1))
                .max()
                .unwrap_or(0),
            next_hyperedge: hyperedges
                .iter()
                .map(|(hyperedge, _, _)| hyperedge.0.saturating_add(1))
                .max()
                .unwrap_or(0),
        }
    }
}

/// Read-only access to identity allocator state for transaction and hash
/// boundaries.
pub trait AllocatorState {
    /// Return both next-id cursors without advancing either allocator.
    fn allocator_cursors(&self) -> AllocatorCursors;
}

/// Narrow test-only control for proving allocator exhaustion behavior. No
/// production caller may set monotonic identity cursors.
#[cfg(test)]
pub(crate) trait AllocatorTestControl {
    /// Set both cursors to an otherwise unreachable boundary fixture.
    fn set_allocator_cursors_for_test(&mut self, cursors: AllocatorCursors);
}
