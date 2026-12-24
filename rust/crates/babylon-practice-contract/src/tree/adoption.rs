//! Adopting a node: the checks, the new holding and the adoption act.

use std::fmt::{Display, Formatter, Result as FormatResult};

use super::{TreeCatalog, TreeHolding, TreeNode, TreeNodeId};
use crate::event;
use crate::{
    CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind, EventPractice,
    EventTarget, GridCell,
};

/// Why an actor cannot adopt a node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AdoptionRefusal {
    /// The catalog has no node with this id.
    UnknownNode(TreeNodeId),
    /// The actor already holds the node.
    AlreadyHeld,
    /// The actor does not hold this requirement.
    MissingRequirement(TreeNodeId),
    /// The actor holds this node, which excludes the one asked for.
    Excluded(TreeNodeId),
    /// The available hours or money do not cover the adoption cost.
    Unaffordable,
}

impl Display for AdoptionRefusal {
    fn fmt(&self, f: &mut Formatter<'_>) -> FormatResult {
        write!(f, "tree adoption: {self:?}")
    }
}

impl std::error::Error for AdoptionRefusal {}

/// Whether the cost fits inside what is available, in hours and in money.
pub(super) fn affords(available: EventCost, cost: EventCost) -> bool {
    cost.hours <= available.hours && cost.money_micros <= available.money_micros
}

/// Check that the actor holding `holding` may adopt `node` with `available`.
///
/// # Errors
///
/// The checks run in this fixed order and the first that fails is returned:
///
/// 1. [`AdoptionRefusal::UnknownNode`]: the catalog has no such node.
/// 2. [`AdoptionRefusal::AlreadyHeld`]: the node is already held.
/// 3. [`AdoptionRefusal::MissingRequirement`]: the first unheld requirement
///    in id order.
/// 4. [`AdoptionRefusal::Excluded`]: the first held node in id order that
///    excludes this one.
/// 5. [`AdoptionRefusal::Unaffordable`]: the cost's hours or money exceed
///    what is available.
pub fn check_adoption(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    node: &TreeNodeId,
    available: EventCost,
) -> Result<(), AdoptionRefusal> {
    let Some(candidate) = catalog.get(node) else {
        return Err(AdoptionRefusal::UnknownNode(node.clone()));
    };
    if holding.contains(node) {
        return Err(AdoptionRefusal::AlreadyHeld);
    }
    if let Some(missing) = candidate
        .requires
        .iter()
        .find(|requirement| !holding.contains(requirement))
    {
        return Err(AdoptionRefusal::MissingRequirement(missing.clone()));
    }
    if let Some(excluder) = holding.iter().find(|held| {
        catalog
            .get(held)
            .is_some_and(|held| held.excludes.contains(node))
    }) {
        return Err(AdoptionRefusal::Excluded(excluder.clone()));
    }
    if !affords(available, candidate.cost) {
        return Err(AdoptionRefusal::Unaffordable);
    }
    Ok(())
}

/// The holding after adopting `node`. The given holding is unchanged.
///
/// # Errors
///
/// Returns the refusal of [`check_adoption`].
pub fn adopt(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    node: &TreeNodeId,
    available: EventCost,
) -> Result<TreeHolding, AdoptionRefusal> {
    check_adoption(catalog, holding, node, available)?;
    Ok(holding.with(node.clone()))
}

/// The cell of the player's 3x3 a doctrine adoption files in: Build
/// organization, Organization.
pub const DOCTRINE_ADOPTION_CELL: GridCell = GridCell {
    row: GridCell::ROW_BUILD_ORGANIZATION,
    column: GridCell::COLUMN_ORGANIZATION,
};

/// The act that records an adoption of `node`.
///
/// The act names the node by [`TreeNode::identity`] and files in `cell`. A
/// doctrine adoption passes [`DOCTRINE_ADOPTION_CELL`]; the State and
/// businesses act outside the player's 3x3 and pass `None`. Its target is the
/// actor itself. It has no site, no draw and no write: what the node grants is
/// read from the holding.
///
/// # Errors
///
/// Returns the [`EventError`] the event record would give the act's shape:
/// [`EventError::ActWithoutCause`] when `causes` is empty (an adoption names
/// at least its decision), [`EventError::DuplicateCause`] or
/// [`EventError::NegativeCost`].
pub fn adoption_event(
    node: &TreeNode,
    actor: EventActor,
    cell: Option<GridCell>,
    period: u64,
    ordinal: u32,
    causes: Vec<EventCause>,
    cost: EventCost,
) -> Result<CausalEvent, EventError> {
    let act = CausalEvent {
        kind: EventKind::Act,
        actor: Some(actor),
        cell,
        practice: Some(EventPractice::TreeNode(node.identity())),
        target: Some(EventTarget::Actor(actor)),
        site: None,
        causes,
        draws: vec![],
        writes: vec![],
        cost,
        period,
        ordinal,
    };
    event::validate_shape(&act)?;
    Ok(act)
}
