//! The six verbs that change who and what is in the graph (§2.8): `add-node`, `remove-node`, `add-edge`,
//! `remove-edge`, `add-hyperedge` and `remove-hyperedge`.
//!
//! They follow the rule's pre-state law as field writes do: every subject's operands are reduced first, against the
//! graph as the rule found it, and the changes land afterwards in the order collected. So an element a rule mints
//! has no identity while the rule is read. Its name stands for a slot instead, and a slot is good for the only two
//! places a new element is named again in the same list: an end of an edge and a member of a hyperedge.

mod changes;
mod roster;

pub use changes::{check_shape_verbs, minted_names, NamedNode, PendingEffect, ShapeChange};
pub(crate) use changes::{AppliedShape, MintScope};
