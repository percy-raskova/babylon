//! The cards of Contact: what a card is, where it plays and how strong it reads.

use std::fmt::{Display, Formatter, Result as FormatResult};

use babylon_kernel::content_digest;
use serde::{Deserialize, Serialize};

use crate::{ForceKind, OrganizationMemberId};

/// The three lanes a card plays to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementLane {
    /// Force and contact: cadre, force and materiel.
    Street,
    /// Legitimacy: the movement's explanation against the State's narrative.
    Word,
    /// Exposure: whoever holds Eyes sees the other side's face-down cards.
    Eyes,
}

impl EngagementLane {
    /// Every lane, in display order.
    pub const ALL: [Self; 3] = [Self::Street, Self::Word, Self::Eyes];

    /// The lane's player-facing name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Street => "Street",
            Self::Word => "Word",
            Self::Eyes => "Eyes",
        }
    }
}

/// How strong a card is. Strength is shown as a word, never as a number (briefing 34, decision 2
/// of the Contact design).
///
/// Designed (Amendment AO): three grades. They facilitate play (a hand reads at a glance), do not
/// detract from realism (no engine magnitude is printed), and a simulation-grade strength per card
/// would cost far more than a card game's reading of it returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementStrength {
    Thin,
    Solid,
    Heavy,
}

impl EngagementStrength {
    /// The weight the engine adds to a lane for the card; never shown.
    #[must_use]
    pub const fn weight(self) -> u32 {
        match self {
            Self::Thin => 1,
            Self::Solid => 2,
            Self::Heavy => 3,
        }
    }

    /// The word the player sees.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Thin => "thin",
            Self::Solid => "solid",
            Self::Heavy => "heavy",
        }
    }

    /// One grade weaker, never below thin.
    #[must_use]
    pub const fn weaker(self) -> Self {
        match self {
            Self::Heavy => Self::Solid,
            Self::Solid | Self::Thin => Self::Thin,
        }
    }
}

/// Which side a card belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementSide {
    /// The player's organization.
    Movement,
    /// The other side of the table: the State's agencies, or the militia that came (ADR481).
    State,
}

/// What a card is, and so where it comes from in the sim.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EngagementCardKind {
    /// The organizer: the one member whose standing time is the organization's own.
    Organizer,
    /// A cadre member: targeted, disciplined and scarce.
    Cadre,
    /// A supporter household that is a member whole: mass presence that explains the action.
    Supporter,
    /// A member slice at a workplace: the eyes the organization has inside it.
    Workplace,
    /// A county workplace the organization has investigated.
    Investigation,
    /// The readiness agitation left at the engagement's hex.
    Readiness,
    /// Materiel the organization captured in an earlier decisive win.
    Captured,
    /// A City PD patrol.
    Patrol,
    /// City PD's investigator.
    Investigator,
    /// An open City PD case on the organization: what the State knows of the cell.
    Dossier,
    /// A closed City PD case: the State's side of the story.
    Narrative,
    /// A force's reserve: finite each period and shared across the region's tables.
    Qrf,
    /// A household whose people stand with the movement: the doors that open to hide it.
    Sanctuary,
    /// A household City PD runs informants from: the eyes that watch the movement for the State.
    Informant,
    /// A militia crew: the people from one workplace who come for the movement (ADR481).
    Militia,
    /// What the militia says it stands for: the program that pays its people.
    MilitiaOffer,
    /// Militia members who work beside the movement's own: they know its faces.
    MilitiaLookout,
}

impl EngagementCardKind {
    /// The side the card belongs to.
    #[must_use]
    pub const fn side(self) -> EngagementSide {
        match self {
            Self::Organizer
            | Self::Cadre
            | Self::Supporter
            | Self::Workplace
            | Self::Investigation
            | Self::Readiness
            | Self::Captured
            | Self::Sanctuary => EngagementSide::Movement,
            Self::Patrol
            | Self::Investigator
            | Self::Dossier
            | Self::Narrative
            | Self::Qrf
            | Self::Informant
            | Self::Militia
            | Self::MilitiaOffer
            | Self::MilitiaLookout => EngagementSide::State,
        }
    }

    /// The lane the card plays to.
    #[must_use]
    pub const fn lane(self) -> EngagementLane {
        match self {
            Self::Organizer
            | Self::Cadre
            | Self::Captured
            | Self::Patrol
            | Self::Qrf
            | Self::Militia => EngagementLane::Street,
            Self::Supporter | Self::Readiness | Self::Narrative | Self::MilitiaOffer => {
                EngagementLane::Word
            }
            Self::Workplace
            | Self::Investigation
            | Self::Sanctuary
            | Self::Investigator
            | Self::Dossier
            | Self::Informant
            | Self::MilitiaLookout => EngagementLane::Eyes,
        }
    }

    /// The card's player-facing name.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Organizer => "Organizer",
            Self::Cadre => "Cadre",
            Self::Supporter => "Supporters",
            Self::Workplace => "Inside the workplace",
            Self::Investigation => "Investigation",
            Self::Readiness => "Readiness",
            Self::Captured => "Captured materiel",
            Self::Patrol => "Patrol",
            Self::Investigator => "Investigator",
            Self::Dossier => "Dossier",
            Self::Narrative => "Narrative",
            Self::Qrf => "Reserve",
            Self::Sanctuary => "Sanctuary",
            Self::Informant => "Informant",
            Self::Militia => "Militia crew",
            Self::MilitiaOffer => "Their offer",
            Self::MilitiaLookout => "They know our faces",
        }
    }

    const fn code(self) -> u8 {
        match self {
            Self::Organizer => 1,
            Self::Cadre => 2,
            Self::Supporter => 3,
            Self::Workplace => 4,
            Self::Investigation => 5,
            Self::Readiness => 6,
            Self::Captured => 7,
            Self::Patrol => 8,
            Self::Investigator => 9,
            Self::Dossier => 10,
            Self::Narrative => 11,
            Self::Qrf => 12,
            Self::Sanctuary => 13,
            Self::Informant => 14,
            Self::Militia => 15,
            Self::MilitiaOffer => 16,
            Self::MilitiaLookout => 17,
        }
    }
}

/// One card.
///
/// `people` is a real count (members, households, officers) and is shown as a number;
/// `strength` is shown as a word (decision 2 of the Contact design).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngagementCard {
    /// The card's identity: the digest of its kind and its source in the sim.
    pub id: [u8; 32],
    pub kind: EngagementCardKind,
    pub strength: EngagementStrength,
    /// The people the card stands for: members, households or officers. Zero for a card that is
    /// no one (a case file, an investigation, captured materiel).
    pub people: u64,
    /// The roster member the card is, for a card that is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub member: Option<OrganizationMemberId>,
    /// The force whose reserve the card spends, for a reserve card.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub force: Option<ForceKind>,
}

impl EngagementCard {
    /// A card of `kind` whose identity is derived from `source`, the bytes that name what the card
    /// is in the sim.
    #[must_use]
    pub fn derive(
        kind: EngagementCardKind,
        source: &[u8],
        strength: EngagementStrength,
        people: u64,
    ) -> Self {
        let mut bytes = Vec::with_capacity(48 + source.len());
        bytes.extend_from_slice(b"babylon.engagement-card.v1\0");
        bytes.push(kind.code());
        bytes.extend_from_slice(
            &u64::try_from(source.len())
                .unwrap_or(u64::MAX)
                .to_be_bytes(),
        );
        bytes.extend_from_slice(source);
        Self {
            id: content_digest::sha256_of(&bytes),
            kind,
            strength,
            people,
            member: None,
            force: None,
        }
    }

    /// The lane the card plays to.
    #[must_use]
    pub const fn lane(&self) -> EngagementLane {
        self.kind.lane()
    }

    /// The side the card belongs to.
    #[must_use]
    pub const fn side(&self) -> EngagementSide {
        self.kind.side()
    }
}

impl Display for EngagementCard {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FormatResult {
        if self.people > 0 {
            write!(
                formatter,
                "{} ({}, {})",
                self.kind.label(),
                self.people,
                self.strength.label()
            )
        } else {
            write!(
                formatter,
                "{} ({})",
                self.kind.label(),
                self.strength.label()
            )
        }
    }
}
