//! The tree node schema and what a node grants.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::wire;
use super::{NodeTag, TreeKind, TreeNodeId};
use crate::{EventCost, PracticeId, PracticeTargetTag};

/// What holding a node changes: the act schema and the holder's tags.
///
/// A grant NEVER carries a number. It opens a practice, opens a target for a
/// practice, or sets a tag; it does not set a coefficient, a weight, a rate or
/// a threshold. No functional form may be imposed on mechanics (Constitution,
/// Amendment AM), so a node changes what an actor may do, and the response to
/// what it does must emerge. Practices and target tags serialize as words, so
/// a serialized grant holds no number either. `tests/tree.rs` pins this rule
/// with an exhaustive match and a scan of every variant's serialized form.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum NodeGrant {
    /// The holder may take this practice.
    OpensPractice(#[serde(with = "wire::practice_name")] PracticeId),
    /// The holder may aim this practice at this kind of target.
    ValidTarget {
        #[serde(with = "wire::practice_name")]
        practice: PracticeId,
        #[serde(with = "wire::target_tag_name")]
        target: PracticeTargetTag,
    },
    /// The holder carries this tag.
    SetsTag(NodeTag),
}

/// One node of the doctrine or State tree.
///
/// A node's only numbers are its adoption cost and its upkeep, in organizer
/// hours and money: Designed costs of an act, not response shapes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreeNode {
    pub id: TreeNodeId,
    pub tree: TreeKind,
    /// The node this one hangs from. Losing this node decays the holder back
    /// toward the parent. The parent is always among `requires`.
    pub parent: Option<TreeNodeId>,
    /// Nodes the holder must hold before adopting this one.
    pub requires: BTreeSet<TreeNodeId>,
    /// Nodes that cannot be held with this one. Exclusion is symmetric.
    pub excludes: BTreeSet<TreeNodeId>,
    /// What the adoption act spends.
    pub cost: EventCost,
    /// What holding the node spends each settlement.
    pub upkeep: EventCost,
    /// What holding the node changes. Never empty.
    pub grants: Vec<NodeGrant>,
}

impl TreeNode {
    /// The node's 32-byte identity, which `EventPractice::TreeNode` carries.
    #[must_use]
    pub fn identity(&self) -> [u8; 32] {
        self.id.identity(self.tree)
    }
}
