//! Upkeep and decay: a node whose upkeep goes unpaid lapses.

use std::collections::{BTreeMap, BTreeSet};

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

/// The result of one upkeep settlement in which each node has its own payer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayerUpkeepSettlement<P> {
    /// The holding after the lapsed nodes are dropped.
    pub holding: TreeHolding,
    /// The upkeep each payer paid; a payer that paid nothing is absent.
    pub paid: BTreeMap<P, EventCost>,
    /// What each payer has left, for every payer given.
    pub remaining: BTreeMap<P, EventCost>,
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
///
/// This is [`settle_upkeep_by_payer`] with one payer for every node.
#[must_use]
pub fn settle_upkeep(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    available: EventCost,
) -> UpkeepSettlement {
    let settled = settle_upkeep_by_payer(
        catalog,
        holding,
        |_| Some(()),
        &BTreeMap::from([((), available)]),
    );
    UpkeepSettlement {
        holding: settled.holding,
        paid: settled.paid.get(&()).copied().unwrap_or_default(),
        lapsed: settled.lapsed,
    }
}

/// Pay each held node's upkeep from what its own payer has, or let it lapse
/// (ADR347 C.2).
///
/// `payer_of` names the payer of each node, and `available` what each payer
/// has. The order and the rules are those of [`settle_upkeep`], with each
/// node charged to its payer's remaining time: a node lapses when one of its
/// requirements has lapsed, whoever pays for that requirement, or when its
/// payer is unnamed, has nothing given, or cannot pay the whole upkeep.
#[must_use]
pub fn settle_upkeep_by_payer<P: Ord + Copy>(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    payer_of: impl Fn(&TreeNodeId) -> Option<P>,
    available: &BTreeMap<P, EventCost>,
) -> PayerUpkeepSettlement<P> {
    let mut order: Vec<(usize, &TreeNodeId)> = holding
        .iter()
        .map(|id| (catalog.depth(id).unwrap_or(usize::MAX), id))
        .collect();
    order.sort_unstable();
    let mut remaining = available.clone();
    let mut paid: BTreeMap<P, EventCost> = BTreeMap::new();
    let mut lapsed = Vec::new();
    let mut dropped = BTreeSet::new();
    for (_, id) in order {
        let payable = catalog.get(id).and_then(|node| {
            let requirement_lapsed = node.requires.iter().any(|req| dropped.contains(req));
            let payer = payer_of(id)?;
            let left = remaining.get(&payer)?;
            (!requirement_lapsed && adoption::affords(*left, node.upkeep))
                .then_some((payer, node.upkeep))
        });
        if let Some((payer, upkeep)) = payable {
            // `affords` bounds the upkeep by what the payer has left, and upkeep
            // money is never negative in a catalog, so neither side can overflow.
            if let Some(left) = remaining.get_mut(&payer) {
                left.hours -= upkeep.hours;
                left.money_micros -= upkeep.money_micros;
            }
            let total = paid.entry(payer).or_default();
            total.hours += upkeep.hours;
            total.money_micros += upkeep.money_micros;
        } else {
            dropped.insert(id.clone());
            lapsed.push(id.clone());
        }
    }
    PayerUpkeepSettlement {
        holding: holding.without(&dropped),
        paid,
        remaining,
        lapsed,
    }
}
