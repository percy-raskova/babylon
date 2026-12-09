//! The member roster of the player's organization (PER-401).
//!
//! A member is a household the organization counts as its own, keyed by a content digest of the
//! organization's actor identity and the household's principal identity. Contacts are not
//! members: a contact household is one the organization reaches (an agreement, a contact product,
//! a county review position), not one it counts. The roster records which commitments, receipts
//! and public records name each member, which is what a State file can know of that member.
//!
//! This module is a pure value. The organizer's saved state carries the roster in its
//! organization book.
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FmtResult};

use babylon_kernel::content_digest;
use serde::{Deserialize, Serialize};

use crate::organizer;
use crate::organizer::{OrganizerConfig, OrganizerError, OrganizerState, OrganizerTimeBindingMode};

/// Canonical domain of an organization member identity.
pub const ORGANIZATION_MEMBER_DOMAIN: &[u8] = b"babylon.org-member.v1";

/// A member's identity: SHA-256 over `domain || 0x00 || organization (u64 big-endian) ||
/// household principal (32 bytes)`.
///
/// One household holds at most one membership in one organization, so the identity is stable for
/// as long as the household stays in the organization and is the same if it rejoins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[repr(transparent)]
pub struct OrganizationMemberId([u8; 32]);

impl OrganizationMemberId {
    /// Derive the identity of the membership of `household` in `organization`.
    ///
    /// `organization` is the actor identity `EventActor::Organization` carries (the organizer
    /// config's `controlled_actor_id`). `household` is the household's principal identity, the
    /// bytes of the material circuit's `FinalDemandPrincipalId` that `OrganizerHouseholdBinding`
    /// carries as `principal_id`.
    #[must_use]
    pub fn derive(organization: u64, household: [u8; 32]) -> Self {
        let mut input = Vec::with_capacity(ORGANIZATION_MEMBER_DOMAIN.len() + 1 + 8 + 32);
        input.extend_from_slice(ORGANIZATION_MEMBER_DOMAIN);
        input.push(0);
        input.extend_from_slice(&organization.to_be_bytes());
        input.extend_from_slice(&household);
        Self(content_digest::sha256_of(&input))
    }

    /// Construct from the exact identity bytes, as a decoded record carries them.
    #[must_use]
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Return the exact identity bytes.
    #[must_use]
    pub const fn to_bytes(self) -> [u8; 32] {
        self.0
    }
}

/// What a member's labor does for the organization (porch-02 §3).
///
/// The Director ruled that cadre and supporters gate what the organization can open rather than
/// being spent by an act.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberRole {
    /// The member whose standing time is the organization's own (one per organization).
    Organizer,
    /// Cadre labor: targeted, disciplined and scarce.
    Cadre,
    /// Supporter labor: broad and volatile; it cannot be aimed at one target.
    Supporter,
}

/// One household counted as a member of the organization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationMember {
    pub id: OrganizationMemberId,
    /// The household's principal identity (`FinalDemandPrincipalId` bytes).
    pub household: [u8; 32],
    /// The period the household joined; the opening is period 0.
    pub joined_period: u64,
    pub role: MemberRole,
    /// Whole hours a period the member can give, bounded by the roster's Designed cap.
    pub available_hours: u64,
    /// Digests of the commitments, receipts and public records that name this member.
    pub named_by: BTreeSet<[u8; 32]>,
}

impl OrganizationMember {
    /// A member of `organization` with its derived identity and no record naming it yet.
    #[must_use]
    pub fn new(
        organization: u64,
        household: [u8; 32],
        joined_period: u64,
        role: MemberRole,
        available_hours: u64,
    ) -> Self {
        Self {
            id: OrganizationMemberId::derive(organization, household),
            household,
            joined_period,
            role,
            available_hours,
            named_by: BTreeSet::new(),
        }
    }
}

/// Why a roster or one of its changes is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizationRosterError {
    /// The organization's actor identity is zero.
    ZeroOrganization,
    /// The Designed per-member hours cap is zero.
    ZeroHoursCap,
    /// A member's household identity is zero.
    ZeroHousehold,
    /// Two members live in one household.
    DuplicateHousehold,
    /// A member's id is not the digest of (organization, household), or its map key differs.
    MemberIdMismatch,
    /// A member offers more hours than the per-member cap.
    HoursOverCap,
    /// The roster has no organizer.
    MissingOrganizer,
    /// The roster has a second organizer.
    SecondOrganizer,
    /// No member has the identity asked for.
    UnknownMember,
    /// A naming record's digest is zero.
    ZeroRecord,
    /// The organizer config binds no household identity (fixed time control).
    NoHouseholdIdentity,
    /// The organizer state is past the opening.
    NotOpening,
    /// More than one participant commits hours to the organization at the opening.
    AmbiguousOpeningOrganizer,
    /// The organizer config or state is invalid.
    Organizer(OrganizerError),
}

impl Display for OrganizationRosterError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        write!(formatter, "organization roster: {self:?}")
    }
}

impl std::error::Error for OrganizationRosterError {}

/// The members of one organization, in member-identity order.
///
/// Every value satisfies the constructor's invariants: distinct households, ids that equal the
/// digest of (organization, household), exactly one organizer, and hours within the cap. Changes
/// return a new roster and leave the original as it was.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "OrganizationRosterWire", into = "OrganizationRosterWire")]
pub struct OrganizationRoster {
    organization: u64,
    hours_cap: u64,
    members: BTreeMap<OrganizationMemberId, OrganizationMember>,
}

/// The serialized roster: members as a list in id order, validated on decode.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OrganizationRosterWire {
    organization: u64,
    hours_cap: u64,
    members: Vec<OrganizationMember>,
}

impl From<OrganizationRoster> for OrganizationRosterWire {
    fn from(roster: OrganizationRoster) -> Self {
        Self {
            organization: roster.organization,
            hours_cap: roster.hours_cap,
            members: roster.members.into_values().collect(),
        }
    }
}

impl TryFrom<OrganizationRosterWire> for OrganizationRoster {
    type Error = OrganizationRosterError;

    fn try_from(wire: OrganizationRosterWire) -> Result<Self, Self::Error> {
        let mut members = BTreeMap::new();
        for member in wire.members {
            match members.entry(member.id) {
                Entry::Occupied(_) => return Err(OrganizationRosterError::DuplicateHousehold),
                Entry::Vacant(slot) => {
                    slot.insert(member);
                }
            }
        }
        Self::new(wire.organization, wire.hours_cap, members)
    }
}

impl OrganizationRoster {
    /// Validate and capture a roster.
    ///
    /// `hours_cap` is the Designed most hours one member gives a period. The national scenario
    /// authors it as the organizer's `contributor_hours_cap`, which the runtime policy holds; this
    /// crate cannot read that policy, so the caller passes it.
    ///
    /// # Errors
    ///
    /// `ZeroOrganization`, `ZeroHoursCap`; then for each member in id order `ZeroHousehold`,
    /// `DuplicateHousehold`, `MemberIdMismatch`, `HoursOverCap` and `SecondOrganizer`; last
    /// `MissingOrganizer`.
    pub fn new(
        organization: u64,
        hours_cap: u64,
        members: BTreeMap<OrganizationMemberId, OrganizationMember>,
    ) -> Result<Self, OrganizationRosterError> {
        if organization == 0 {
            return Err(OrganizationRosterError::ZeroOrganization);
        }
        if hours_cap == 0 {
            return Err(OrganizationRosterError::ZeroHoursCap);
        }
        let mut households = BTreeSet::new();
        let mut organizer = false;
        for (key, member) in &members {
            if member.household == [0; 32] {
                return Err(OrganizationRosterError::ZeroHousehold);
            }
            if !households.insert(member.household) {
                return Err(OrganizationRosterError::DuplicateHousehold);
            }
            if *key != member.id
                || member.id != OrganizationMemberId::derive(organization, member.household)
            {
                return Err(OrganizationRosterError::MemberIdMismatch);
            }
            if member.available_hours > hours_cap {
                return Err(OrganizationRosterError::HoursOverCap);
            }
            if member.role == MemberRole::Organizer {
                if organizer {
                    return Err(OrganizationRosterError::SecondOrganizer);
                }
                organizer = true;
            }
        }
        if !organizer {
            return Err(OrganizationRosterError::MissingOrganizer);
        }
        Ok(Self {
            organization,
            hours_cap,
            members,
        })
    }

    /// The organization's actor identity, as `EventActor::Organization` carries it.
    #[must_use]
    pub const fn organization(&self) -> u64 {
        self.organization
    }

    /// The Designed most hours one member gives a period.
    #[must_use]
    pub const fn hours_cap(&self) -> u64 {
        self.hours_cap
    }

    /// The members in member-identity order.
    pub fn members(&self) -> impl Iterator<Item = &OrganizationMember> {
        self.members.values()
    }

    /// The member with this identity, if any.
    #[must_use]
    pub fn member(&self, id: OrganizationMemberId) -> Option<&OrganizationMember> {
        self.members.get(&id)
    }

    /// The organization's one organizer.
    ///
    /// # Panics
    ///
    /// Never: every roster holds exactly one organizer.
    #[must_use]
    pub fn organizer(&self) -> &OrganizationMember {
        self.members
            .values()
            .find(|member| member.role == MemberRole::Organizer)
            .expect("the constructor admits only a roster with exactly one organizer")
    }

    /// The number of members.
    #[must_use]
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Whether the roster has no member; never true for a valid roster.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// A roster with `member` added.
    ///
    /// # Errors
    ///
    /// `DuplicateHousehold` when the household is already a member, then the constructor's
    /// refusals.
    pub fn with_member(&self, member: OrganizationMember) -> Result<Self, OrganizationRosterError> {
        let mut members = self.members.clone();
        match members.entry(member.id) {
            Entry::Occupied(_) => return Err(OrganizationRosterError::DuplicateHousehold),
            Entry::Vacant(slot) => {
                slot.insert(member);
            }
        }
        Self::new(self.organization, self.hours_cap, members)
    }

    /// A roster without the member `id`.
    ///
    /// # Errors
    ///
    /// `UnknownMember` when no member has `id`; `MissingOrganizer` when `id` is the organizer.
    pub fn without_member(
        &self,
        id: OrganizationMemberId,
    ) -> Result<Self, OrganizationRosterError> {
        let mut members = self.members.clone();
        if members.remove(&id).is_none() {
            return Err(OrganizationRosterError::UnknownMember);
        }
        Self::new(self.organization, self.hours_cap, members)
    }

    /// A roster that records that the commitment, receipt or public record `record` names the
    /// member `id`. Naming the same record twice changes nothing.
    ///
    /// # Errors
    ///
    /// `ZeroRecord` for a zero digest; `UnknownMember` when no member has `id`.
    pub fn name(
        &self,
        id: OrganizationMemberId,
        record: [u8; 32],
    ) -> Result<Self, OrganizationRosterError> {
        if record == [0; 32] {
            return Err(OrganizationRosterError::ZeroRecord);
        }
        let mut next = self.clone();
        let member = next
            .members
            .get_mut(&id)
            .ok_or(OrganizationRosterError::UnknownMember)?;
        member.named_by.insert(record);
        Ok(next)
    }
}

/// The organization's roster at the opening, read from the organizer config and opening state.
///
/// The organization's hours at the opening are the hours its participants commit to its actor
/// (`controlled_actor_id`). Exactly one participant does so in the national Wayne config, and that
/// household is the organizer, with its `available_hours` and its bound household principal. The
/// other participants are the bodies of the partner actors (the workplace committee, the
/// neighborhood and aid partners, a hearing's claimants): they commit hours to those actors, so
/// they are households the organization reaches, not members, as are the contact households of
/// agreements, contact products and review positions. The opening therefore has no cadre and no
/// supporter. Recruitment is the seam for both: a later Organize act on a social class adds a
/// member through [`OrganizationRoster::with_member`].
///
/// # Errors
///
/// `Organizer` when the pair fails `validate_organizer_pair`; `NotOpening` past period 0;
/// `NoHouseholdIdentity` under fixed time control; `MissingOrganizer` when no participant commits
/// hours to the organization; `AmbiguousOpeningOrganizer` when several do; then the constructor's
/// refusals, such as `HoursOverCap` against `hours_cap`.
pub fn opening_organization_roster(
    config: &OrganizerConfig,
    opening: &OrganizerState,
    hours_cap: u64,
) -> Result<OrganizationRoster, OrganizationRosterError> {
    organizer::validate_organizer_pair(config, opening)
        .map_err(OrganizationRosterError::Organizer)?;
    if opening.period != 0 {
        return Err(OrganizationRosterError::NotOpening);
    }
    opening_roster_of(config, hours_cap)
}

/// The opening roster of a config, without validating the config: the config's own validation
/// and the opening state's construction read the roster through this.
pub(crate) fn opening_roster_of(
    config: &OrganizerConfig,
    hours_cap: u64,
) -> Result<OrganizationRoster, OrganizationRosterError> {
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return Err(OrganizationRosterError::NoHouseholdIdentity);
    };
    let organization = config.controlled_actor_id;
    let mut committing = config.participants.iter().filter(|participant| {
        participant
            .commitments
            .iter()
            .any(|commitment| commitment.actor_id == organization)
    });
    let organizer_body = committing
        .next()
        .ok_or(OrganizationRosterError::MissingOrganizer)?;
    if committing.next().is_some() {
        return Err(OrganizationRosterError::AmbiguousOpeningOrganizer);
    }
    let binding = bindings
        .iter()
        .find(|binding| binding.contributor_id == organizer_body.contributor_id)
        .ok_or(OrganizationRosterError::Organizer(
            OrganizerError::TimeBindingMismatch,
        ))?;
    let member = OrganizationMember::new(
        organization,
        binding.principal_id,
        0,
        MemberRole::Organizer,
        organizer_body.available_hours,
    );
    OrganizationRoster::new(
        organization,
        hours_cap,
        BTreeMap::from([(member.id, member)]),
    )
}
