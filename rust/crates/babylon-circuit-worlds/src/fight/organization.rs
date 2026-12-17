//! The organizations of a world that asks for the fight: who they are, whose they are, and whether they live.

use crate::Household;
use babylon_material_circuit::OrganizationAccountId;

/// The slot of an organization's account; the ids order the decisions of a step.
/// Designed (ADR323, PF18): the slot the world opened it in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OrganizationId(pub u8);

/// Whose line an organization follows. Designed (ADR323, F2): the four that may start a fight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    /// The player's.
    Yours,
    /// A union that moves in.
    Union,
    /// Founded by workers (an account kept for it until then).
    Founded,
    /// Any other organization.
    Other,
}

/// Whether an organization lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OrganizationStanding {
    /// An account kept for founding; nobody has founded it.
    Kept,
    /// Alive since the period.
    Alive {
        /// The first period it lived.
        since: u64,
    },
    /// Dead since the period.
    Dead {
        /// The period it died.
        since: u64,
    },
}

/// One organization of the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Organization {
    /// Its slot.
    pub id: OrganizationId,
    /// Its account in the engine's book.
    pub account: OrganizationAccountId,
    /// Whose line it follows.
    pub line: Line,
    /// The households that belong to it.
    pub members: Vec<Household>,
    /// Whether it lives.
    pub standing: OrganizationStanding,
}

/// A household's membership of an organization. Part Two uses it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Membership {
    /// The household.
    pub household: Household,
    /// The organization.
    pub organization: OrganizationId,
    /// The period it joined.
    pub since: u64,
}
