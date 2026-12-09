//! Upkeep and decay: a node whose upkeep goes unpaid lapses.

use std::collections::BTreeSet;

use super::adoption;
use super::{TreeCatalog, TreeHolding, TreeNodeId};
use crate::EventCost;

/// The result of one upkeep settlement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpkeepSettlement {
    /// The holding after the lapsed nodes are dropped.
    pub holding: TreeHolding,
    /// The sum of the upkeep paid.
    pub paid: EventCost,
    /// The lapsed nodes, in settlement order.
    pub lapsed: Vec<TreeNodeId>,
}

/// Pay each held node's upkeep from `available`, or let it lapse.
///
/// Held nodes settle in a fixed order: shallowest requirement depth first,
/// then id. Because every requirement is strictly shallower than the node
/// that needs it, a node settles after all of its requirements. A node lapses
/// when one of its requirements has lapsed, or when what is left cannot pay
/// its whole upkeep in both hours and money; nothing is paid in part. A lapse
/// decays the holder toward the parent: the node is dropped, its parent stays,
/// and every held node that requires a lapsed node lapses too. A held node the
/// catalog does not know cannot be paid; it settles last and lapses.
#[must_use]
pub fn settle_upkeep(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    available: EventCost,
) -> UpkeepSettlement {
    let mut order: Vec<(usize, &TreeNodeId)> = holding
        .iter()
        .map(|id| (catalog.depth(id).unwrap_or(usize::MAX), id))
        .collect();
    order.sort_unstable();
    let mut remaining = available;
    let mut paid = EventCost::default();
    let mut lapsed = Vec::new();
    let mut dropped = BTreeSet::new();
    for (_, id) in order {
        let payable = catalog.get(id).and_then(|node| {
            let requirement_lapsed = node.requires.iter().any(|req| dropped.contains(req));
            (!requirement_lapsed && adoption::affords(remaining, node.upkeep))
                .then_some(node.upkeep)
        });
        if let Some(upkeep) = payable {
            // `affords` bounds the upkeep by what remains, and upkeep money is
            // never negative in a catalog, so neither side can overflow.
            remaining.hours -= upkeep.hours;
            remaining.money_micros -= upkeep.money_micros;
            paid.hours += upkeep.hours;
            paid.money_micros += upkeep.money_micros;
        } else {
            dropped.insert(id.clone());
            lapsed.push(id.clone());
        }
    }
    UpkeepSettlement {
        holding: holding.without(&dropped),
        paid,
        lapsed,
    }
}
