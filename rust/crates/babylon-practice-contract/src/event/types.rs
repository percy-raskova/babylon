//! Event values: identity, kind, actor, grid cell, practice, causes, draws and cost.

use babylon_kernel::content_digest;
use serde::{Deserialize, Serialize};

use super::wire;
use crate::PracticeId;

/// Domain of the content digest that names an event.
pub const CAUSAL_EVENT_DOMAIN_BYTES: &[u8] = b"babylon.causal-event.v1";

/// Stable event identity: the content digest of the event under its own domain.
///
/// Equal content gives an equal identity, and any changed field, a cause
/// included, gives a different one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct EventId(pub [u8; 32]);

impl EventId {
    /// The identity of the event whose canonical JSON is `json`: the content
    /// digest of the domain, a zero byte and exactly these bytes.
    #[must_use]
    pub fn of_canonical_json(json: &[u8]) -> Self {
        let mut bytes = Vec::with_capacity(CAUSAL_EVENT_DOMAIN_BYTES.len() + 1 + json.len());
        bytes.extend_from_slice(CAUSAL_EVENT_DOMAIN_BYTES);
        bytes.push(0);
        bytes.extend_from_slice(json);
        Self(content_digest::sha256_of(&bytes))
    }

    /// The identity's exact digest bytes.
    #[must_use]
    pub const fn as_bytes(self) -> [u8; 32] {
        self.0
    }
}

/// Whether an event is a decision by an actor or what the engine wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    /// A decision by an actor.
    Act,
    /// What the engine wrote; it has no actor.
    Outcome,
}

/// The actor that decided an act. Organizations, businesses and the State use
/// the same act schema (ADR340 D2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventActor {
    /// An organization, by the actor identity the organizer uses.
    Organization(u64),
    /// A business, by its 32-byte identity.
    Business([u8; 32]),
    /// A State apparatus, such as City PD, by its actor identity.
    StateApparatus(u64),
}

/// To whom or what an act is done (ADR420 K2, K4). Where it happens is the event's `site`, never its
/// target (ADR317).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum EventTarget {
    /// An actor. An act an actor does to itself, such as a meeting or an adoption, names itself.
    Actor(EventActor),
    /// One member of an organization, by the identity its roster holds.
    Member { organization: u64, member: [u8; 32] },
    /// The households the act reaches: at its site, or in the county where it names no site.
    Households,
    /// A workplace, by its site and its unit of hours. A workplace never acts; its owner does.
    Workplace {
        site_id: [u8; 32],
        unit_id: [u8; 32],
    },
}

/// One cell of the player-facing 3x3 grid (ADR177, ADR187).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GridCell {
    pub row: u8,
    pub column: u8,
}

impl GridCell {
    /// Grid rows and columns are numbered from zero in the order ADR187 ratified
    /// (as ADR177 drew them): rows Build organization, Project power, Manage
    /// resources; columns Organization, Population, Other actors. A verb's
    /// column follows whose state the motion writes (ADR187 OQ-2).
    pub const ROW_BUILD_ORGANIZATION: u8 = 0;
    /// Second row of the ADR187 numbering.
    pub const ROW_PROJECT_POWER: u8 = 1;
    /// Third row of the ADR187 numbering.
    pub const ROW_MANAGE_RESOURCES: u8 = 2;
    /// First column of the ADR187 numbering.
    pub const COLUMN_ORGANIZATION: u8 = 0;
    /// Second column of the ADR187 numbering.
    pub const COLUMN_POPULATION: u8 = 1;
    /// Third column of the ADR187 numbering.
    pub const COLUMN_OTHER_ACTORS: u8 = 2;
    /// Rows and columns are each below this bound.
    pub const SIZE: u8 = 3;

    /// Whether the row and the column are both inside the 3x3.
    #[must_use]
    pub const fn is_in_range(self) -> bool {
        self.row < Self::SIZE && self.column < Self::SIZE
    }

    /// The row's player-facing name as ADR187 ratified it from ADR177's grid,
    /// or `None` for a row outside the 3x3.
    #[must_use]
    pub const fn row_label(self) -> Option<&'static str> {
        match self.row {
            Self::ROW_BUILD_ORGANIZATION => Some("Build organization"),
            Self::ROW_PROJECT_POWER => Some("Project power"),
            Self::ROW_MANAGE_RESOURCES => Some("Manage resources"),
            _ => None,
        }
    }

    /// The column's player-facing name as ADR187 ratified it from ADR177's
    /// grid, or `None` for a column outside the 3x3.
    #[must_use]
    pub const fn column_label(self) -> Option<&'static str> {
        match self.column {
            Self::COLUMN_ORGANIZATION => Some("Organization"),
            Self::COLUMN_POPULATION => Some("Population"),
            Self::COLUMN_OTHER_ACTORS => Some("Other actors"),
            _ => None,
        }
    }
}

/// The concrete practice an act files in its cell, or a tree adoption.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventPractice {
    /// One of the closed `PracticeId` practices.
    Practice(#[serde(with = "wire::practice_code")] PracticeId),
    /// Adoption of a tree node, by its 32-byte identity.
    TreeNode([u8; 32]),
}

/// One cause of an event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventCause {
    /// An earlier event in the same record.
    Event(EventId),
    /// The digest of the player's order or of a non-player actor's decision
    /// receipt. It is the root of a causal chain.
    Decision([u8; 32]),
}

/// One seed-derived draw, by its Amendment AN slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventDraw {
    pub slot: String,
    pub value: u64,
}

/// What an act spent: organizer hours and money.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventCost {
    pub hours: u64,
    /// Money in micros, the unit the organizer and City PD contracts use.
    #[serde(with = "wire::decimal_i128")]
    pub money_micros: i128,
}

/// One record with causes: an act or an outcome.
///
/// The identity is derived from this content by [`CausalEvent::event_id`]; it
/// is not stored, so it can never disagree with the content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CausalEvent {
    pub kind: EventKind,
    /// The deciding actor of an act. Always absent on an outcome.
    pub actor: Option<EventActor>,
    /// The act's 3x3 cell. Absent on an outcome and on an act outside the grid.
    pub cell: Option<GridCell>,
    /// The act's concrete practice. Absent on an outcome.
    pub practice: Option<EventPractice>,
    /// To whom or what the act is done. Every act names one; an outcome names none.
    pub target: Option<EventTarget>,
    /// The H3 resolution-7 cell index where the act happens.
    pub site: Option<u64>,
    pub causes: Vec<EventCause>,
    pub draws: Vec<EventDraw>,
    /// Names of the typed effects written.
    pub writes: Vec<String>,
    pub cost: EventCost,
    /// The period the event closed in.
    pub period: u64,
    /// The event's order within its period.
    pub ordinal: u32,
}

impl CausalEvent {
    /// Derive the event's identity from its content.
    #[must_use]
    pub fn event_id(&self) -> EventId {
        EventId::of_canonical_json(&self.canonical_json())
    }

    /// Whether an act is done to the actor itself, as a meeting or an adoption is.
    #[must_use]
    pub fn on_itself(&self) -> bool {
        self.actor.is_some() && self.target == self.actor.map(EventTarget::Actor)
    }

    /// The event's one JSON spelling: the bytes its identity digests and the
    /// bytes a period commit stores.
    ///
    /// # Panics
    ///
    /// Never in practice: every field serializes infallibly, since the event
    /// holds no map and its custom field forms cannot fail.
    #[must_use]
    pub fn canonical_json(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("an event has no map key and no fallible field form")
    }
}
