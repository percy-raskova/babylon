//! The member roster of the player's organization (PER-401).
//!
//! A member is a household the organization counts as its own, keyed by a content digest of the
//! organization's actor identity and the household's principal identity. Contacts are not
//! members: a contact household is one the organization reaches (an agreement, a contact product,
//! a county review position), not one it counts. The roster records which commitments, receipts
//! and public records name each member, which is what a State file can know of that member.
//!
//! A member may also be a slice of a household group (ADR348): k households of one group that
//! work at one workplace and unit, invited and joined as a member of their own. The group stays
//! whole in the economy; the slice is its member share, named by the group's principal and the
//! slice's record.
//!
//! This module is a pure value. The organizer's saved state carries the roster in its
//! organization book.
use std::collections::btree_map::Entry;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::fmt::{Display, Formatter, Result as FmtResult};

use babylon_kernel::clock::TICKS_PER_YEAR;
use babylon_kernel::content_digest;
use serde::{Deserialize, Serialize};

use crate::organizer;
use crate::organizer::{OrganizerConfig, OrganizerError, OrganizerState, OrganizerTimeBindingMode};

/// Canonical domain of an organization member identity.
pub const ORGANIZATION_MEMBER_DOMAIN: &[u8] = b"babylon.org-member.v1";

/// Canonical domain of the identity of a slice of a household group (ADR348).
pub const ORGANIZATION_SLICE_DOMAIN: &[u8] = b"babylon.org-member-slice.v1";

/// Canonical domain of the identity of one household that came out of a slice to learn (ADR503).
pub const ORGANIZATION_APART_DOMAIN: &[u8] = b"babylon.org-member-apart.v1";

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

    /// Derive the identity of the slice `slice` of the group `household` in `organization`:
    /// SHA-256 over `ORGANIZATION_SLICE_DOMAIN || 0x00 || organization (u64 big-endian) ||
    /// household (32 bytes) || site (32 bytes) || unit (32 bytes) || invited period (u64
    /// big-endian)`. A group is invited at most once a period at one workplace and unit, so each
    /// slice has its own identity.
    ///
    /// A household that came out of a slice (ADR503) is SHA-256 over `ORGANIZATION_APART_DOMAIN || 0x00 ||
    /// organization || the slice's identity (32 bytes) || the period it came out`: an organization names at most one
    /// member a period, so no two of them share it.
    #[must_use]
    pub fn derive_slice(organization: u64, household: [u8; 32], slice: &MemberSlice) -> Self {
        if let Some(apart) = slice.apart {
            let mut input = Vec::with_capacity(ORGANIZATION_APART_DOMAIN.len() + 1 + 8 + 32 + 8);
            input.extend_from_slice(ORGANIZATION_APART_DOMAIN);
            input.push(0);
            input.extend_from_slice(&organization.to_be_bytes());
            input.extend_from_slice(&apart.from.to_bytes());
            input.extend_from_slice(&apart.period.to_be_bytes());
            return Self(content_digest::sha256_of(&input));
        }
        let mut input = Vec::with_capacity(ORGANIZATION_SLICE_DOMAIN.len() + 1 + 8 + 3 * 32 + 8);
        input.extend_from_slice(ORGANIZATION_SLICE_DOMAIN);
        input.push(0);
        input.extend_from_slice(&organization.to_be_bytes());
        input.extend_from_slice(&household);
        input.extend_from_slice(&slice.site_id);
        input.extend_from_slice(&slice.unit_id);
        input.extend_from_slice(&slice.invited_period.to_be_bytes());
        Self(content_digest::sha256_of(&input))
    }

    /// The identity of a membership of `household` in `organization`: the slice's where there
    /// is one, the whole group's otherwise.
    #[must_use]
    pub fn of(organization: u64, household: [u8; 32], slice: Option<&MemberSlice>) -> Self {
        slice.map_or_else(
            || Self::derive(organization, household),
            |slice| Self::derive_slice(organization, household, slice),
        )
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

/// Where one household came out of its crew to learn an organizer's work (ADR503).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SliceApart {
    /// The slice the household was one of.
    pub from: OrganizationMemberId,
    /// The period the organization named it.
    pub period: u64,
}

/// The turns of work beside someone who already is cadre that make a member cadre (ADR503 R1): a year, the Director's
/// pick of 2026-12-25.
pub const CADRE_TRAINING_TURNS: u64 = TICKS_PER_YEAR;

/// The members one teacher brings up at a time (ADR503 R2).
pub const CADRE_LEARNERS_PER_TEACHER: usize = 1;

/// The places to learn beside `cadre` cadre and the organizer, who teaches too.
#[must_use]
pub const fn cadre_places(cadre: usize) -> usize {
    (cadre + 1) * CADRE_LEARNERS_PER_TEACHER
}

/// A member's year of work toward cadre (ADR503).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CadreTraining {
    /// The period the organization named the member.
    pub began: u64,
    /// The turns that count: the work was done, or its absence struggled over, with a place beside a teacher.
    pub turns: u64,
    /// The last period since then in which a strike or a street fight had the member in it; none so far.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub struggle: Option<u64>,
}

impl CadreTraining {
    /// The turns still to work.
    #[must_use]
    pub const fn turns_left(&self) -> u64 {
        CADRE_TRAINING_TURNS.saturating_sub(self.turns)
    }

    /// Whether the year is worked and a strike or fight was in it.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.turns_left() == 0 && self.struggle.is_some()
    }
}

/// A cadre who is off the job (ADR505), and the first period of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum OffTheJob {
    /// They work for the organization, which feeds their household.
    FullTime { since: u64 },
    /// They look for work, for one period, and nobody pays them.
    Looking { since: u64 },
}

impl OffTheJob {
    /// The first period of it.
    #[must_use]
    pub const fn since(self) -> u64 {
        match self {
            Self::FullTime { since } | Self::Looking { since } => since,
        }
    }
}

/// The households of a household group that one invitation reached at one workplace and unit,
/// and that joined as a member of their own (ADR348 R1).
///
/// Designed (ADR348, Amendment AO): each household of a slice is one worker at the workplace.
///
/// Homes where nobody is paid join where they live, through a program of the members (ADR190): such a slice names no
/// workplace and no unit, both are zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemberSlice {
    /// The workplace (`SiteId` bytes).
    pub site_id: [u8; 32],
    /// Its unit of hours (`UnitId` bytes).
    pub unit_id: [u8; 32],
    /// The households of the slice, at least one; one worker each at the workplace.
    pub households: u64,
    /// The period the organization invited the slice.
    pub invited_period: u64,
    /// Where this is one household that came out of a slice to learn (ADR503). Not written for any other slice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub apart: Option<SliceApart>,
}

impl MemberSlice {
    /// `households` homes where nobody is paid, invited in `invited_period` where they live.
    #[must_use]
    pub const fn at_home(households: u64, invited_period: u64) -> Self {
        Self {
            site_id: [0; 32],
            unit_id: [0; 32],
            households,
            invited_period,
            apart: None,
        }
    }

    /// Whether these homes joined where they live and stand at no workplace.
    #[must_use]
    pub fn is_at_home(&self) -> bool {
        self.site_id == [0; 32] && self.unit_id == [0; 32]
    }

    /// Whether the slice names a workplace and a unit, or neither, and holds a household, and one alone where it came out of another
    /// slice.
    #[must_use]
    pub fn is_well_formed(&self) -> bool {
        (self.site_id == [0; 32]) == (self.unit_id == [0; 32])
            && self.households > 0
            && self
                .apart
                .is_none_or(|apart| self.households == 1 && apart.period > self.invited_period)
    }
}

/// A household group at a workplace and unit: its principal, `SiteId` and `UnitId` bytes.
pub type GroupAtWorkplace = ([u8; 32], [u8; 32], [u8; 32]);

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
    /// The slice of its group this member is, where it is one (ADR348). A member that is a
    /// whole group has none, and its record is written as it was before slices existed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slice: Option<MemberSlice>,
    /// The member's year of work toward cadre, while it lasts (ADR503). Not written for anyone else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub training: Option<CadreTraining>,
    /// The period a year of work made the member cadre (ADR503). Not written for anyone else.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadre_since: Option<u64>,
    /// Whether the member is off the job: a cadre only (ADR505). Not written for anyone on it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off_the_job: Option<OffTheJob>,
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
            slice: None,
            training: None,
            cadre_since: None,
            off_the_job: None,
        }
    }

    /// A supporter of `organization` that is the slice `slice` of the group `household`, with
    /// its derived identity and no record naming it yet.
    ///
    /// A slice's households give their hours at the workplace, where its pay and its strike are,
    /// and none to the organization's practice (ADR348 R7).
    #[must_use]
    pub fn slice_of(
        organization: u64,
        household: [u8; 32],
        slice: MemberSlice,
        joined_period: u64,
    ) -> Self {
        Self {
            id: OrganizationMemberId::derive_slice(organization, household, &slice),
            household,
            joined_period,
            role: MemberRole::Supporter,
            available_hours: 0,
            named_by: BTreeSet::new(),
            slice: Some(slice),
            training: None,
            cadre_since: None,
            off_the_job: None,
        }
    }

    /// Whether the organization assigns this member hours of its own work: every cadre and every supporter that is a
    /// whole group or learning (ADR503). A crew gives its hours at its workplace.
    #[must_use]
    pub const fn is_assigned(&self) -> bool {
        match self.role {
            MemberRole::Organizer => false,
            MemberRole::Cadre => true,
            MemberRole::Supporter => self.slice.is_none() || self.training.is_some(),
        }
    }

    /// The workplace where this member currently works (ADR505). A cadre keeps the slice for
    /// membership and the return to work, even while organizing full time or looking for work.
    #[must_use]
    pub fn working_slice(&self) -> Option<MemberSlice> {
        self.slice
            .filter(|slice| self.off_the_job.is_none() && !slice.is_at_home())
    }

    /// The households this member counts: a slice's own; `None` for a whole group, whose count
    /// its receipts hold.
    #[must_use]
    pub fn slice_households(&self) -> Option<u64> {
        self.slice.map(|slice| slice.households)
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
    /// Two members live in one household, or a group that is a member whole also has a slice on
    /// the roster.
    DuplicateHousehold,
    /// A slice names no workplace or unit, holds no household, is the organizer, is cadre while it holds several
    /// households, or offers the organization practice hours.
    MalformedSlice,
    /// A member learns who is not a supporter or is a crew of several households, began before it joined, has more
    /// turns than the year, or had its strike or fight before it began; or a member has a period it became cadre and
    /// is not one.
    MalformedTraining,
    /// A member is off the job who is not a cadre out of a crew.
    MalformedOffTheJob,
    /// The member named to learn is not a supporter, or is learning already.
    CannotLearn,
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
/// Every value satisfies the constructor's invariants: distinct households among the members that
/// are whole groups, slices only of groups that are not, ids that equal the digest of
/// (organization, household) or of the slice, exactly one organizer, and hours within the cap.
/// Changes return a new roster and leave the original as it was.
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
    /// `DuplicateHousehold`, `MalformedSlice`, `MalformedTraining`, `MalformedOffTheJob`, `MemberIdMismatch`, `HoursOverCap`
    /// and `SecondOrganizer`; then `MissingOrganizer`; last `DuplicateHousehold` for a group that is
    /// a member whole and through a slice.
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
        let mut sliced = BTreeSet::new();
        let mut organizer = false;
        for (key, member) in &members {
            if member.household == [0; 32] {
                return Err(OrganizationRosterError::ZeroHousehold);
            }
            match &member.slice {
                None => {
                    if !households.insert(member.household) {
                        return Err(OrganizationRosterError::DuplicateHousehold);
                    }
                }
                Some(slice) => {
                    if !slice.is_well_formed()
                        || member.role == MemberRole::Organizer
                        || (member.role == MemberRole::Cadre && slice.households != 1)
                        || member.available_hours != 0
                    {
                        return Err(OrganizationRosterError::MalformedSlice);
                    }
                    sliced.insert(member.household);
                }
            }
            if let Some(training) = &member.training {
                if member.role != MemberRole::Supporter
                    || member.slice_households().is_some_and(|crew| crew != 1)
                    || training.began < member.joined_period
                    || training.turns > CADRE_TRAINING_TURNS
                    || training
                        .struggle
                        .is_some_and(|period| period < training.began)
                {
                    return Err(OrganizationRosterError::MalformedTraining);
                }
            }
            if member.cadre_since.is_some_and(|since| {
                member.role != MemberRole::Cadre || since < member.joined_period
            }) {
                return Err(OrganizationRosterError::MalformedTraining);
            }
            if member.off_the_job.is_some()
                && (member.role != MemberRole::Cadre || member.slice.is_none())
            {
                return Err(OrganizationRosterError::MalformedOffTheJob);
            }
            if *key != member.id
                || member.id
                    != OrganizationMemberId::of(
                        organization,
                        member.household,
                        member.slice.as_ref(),
                    )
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
        // A group is a member whole or through its slices, never both.
        if !households.is_disjoint(&sliced) {
            return Err(OrganizationRosterError::DuplicateHousehold);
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

    /// Each group's member share at each workplace and unit (ADR348 R6): the households of its
    /// slices there, summed, keyed by (group, site, unit). `None` when a sum leaves `u64`.
    #[must_use]
    pub fn shares(&self) -> Option<BTreeMap<GroupAtWorkplace, u64>> {
        let mut shares = BTreeMap::new();
        for member in self.members.values() {
            if let Some(slice) = &member.slice {
                let total = shares
                    .entry((member.household, slice.site_id, slice.unit_id))
                    .or_insert(0_u64);
                *total = total.checked_add(slice.households)?;
            }
        }
        Some(shares)
    }

    /// The slices of `household`'s group at `site` and `unit`, in member order.
    pub fn slices_of(
        &self,
        household: [u8; 32],
        site: [u8; 32],
        unit: [u8; 32],
    ) -> impl Iterator<Item = (&OrganizationMember, &MemberSlice)> {
        self.members.values().filter_map(move |member| {
            member
                .slice
                .as_ref()
                .filter(|slice| {
                    member.household == household && slice.site_id == site && slice.unit_id == unit
                })
                .map(|slice| (member, slice))
        })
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

    /// The members learning, the longest first (by the period each was named, then identity).
    #[must_use]
    pub fn learning(&self) -> Vec<(&OrganizationMember, CadreTraining)> {
        let mut rows: Vec<_> = self
            .members
            .values()
            .filter_map(|member| member.training.map(|training| (member, training)))
            .collect();
        rows.sort_by_key(|(member, training)| (training.began, member.id));
        rows
    }

    /// The places beside someone who can teach: the organizer's, and one beside each cadre `teaches` lets through
    /// (ADR503 R2). Each brings up one member at a time.
    #[must_use]
    pub fn places_to_learn(&self, teaches: impl Fn(OrganizationMemberId) -> bool) -> usize {
        cadre_places(
            self.members
                .values()
                .filter(|member| member.role == MemberRole::Cadre && teaches(member.id))
                .count(),
        )
    }

    /// A roster on which each slice of `leaving` counts that many households fewer. A slice keeps at least one: one
    /// that goes whole leaves by its own decision.
    ///
    /// # Errors
    ///
    /// `UnknownMember` when no slice has the id, or it would keep no household; then the constructor's refusals.
    pub fn with_fewer(
        &self,
        leaving: &BTreeMap<OrganizationMemberId, u64>,
    ) -> Result<Self, OrganizationRosterError> {
        if leaving.is_empty() {
            return Ok(self.clone());
        }
        let mut members = self.members.clone();
        for (id, households) in leaving {
            let slice = members
                .get_mut(id)
                .and_then(|member| member.slice.as_mut())
                .filter(|slice| slice.households > *households)
                .ok_or(OrganizationRosterError::UnknownMember)?;
            slice.households -= households;
        }
        Self::new(self.organization, self.hours_cap, members)
    }

    /// A roster on which the supporter `id` begins its year of work toward cadre in `period`, and who learns: the member
    /// itself, or one household that comes out of it where it is a crew of several (ADR503 R3).
    ///
    /// The household that comes out starts with no record naming it: a record that names a crew names no one in it.
    ///
    /// # Errors
    ///
    /// `UnknownMember` when no member has `id`; `CannotLearn` for the organizer, a cadre or someone who is learning; then
    /// the constructor's refusals.
    pub fn with_learner(
        &self,
        id: OrganizationMemberId,
        period: u64,
    ) -> Result<(Self, OrganizationMemberId), OrganizationRosterError> {
        let training = Some(CadreTraining {
            began: period,
            turns: 0,
            struggle: None,
        });
        let mut members = self.members.clone();
        let member = members
            .get_mut(&id)
            .ok_or(OrganizationRosterError::UnknownMember)?;
        if member.role != MemberRole::Supporter || member.training.is_some() {
            return Err(OrganizationRosterError::CannotLearn);
        }
        let learner = match &mut member.slice {
            Some(crew) if crew.households > 1 => {
                crew.households -= 1;
                let apart = MemberSlice {
                    households: 1,
                    apart: Some(SliceApart { from: id, period }),
                    ..*crew
                };
                let learner = OrganizationMember {
                    training,
                    ..OrganizationMember::slice_of(
                        self.organization,
                        member.household,
                        apart,
                        member.joined_period,
                    )
                };
                let learner_id = learner.id;
                if members.insert(learner_id, learner).is_some() {
                    return Err(OrganizationRosterError::DuplicateHousehold);
                }
                learner_id
            }
            _ => {
                member.training = training;
                id
            }
        };
        Ok((
            Self::new(self.organization, self.hours_cap, members)?,
            learner,
        ))
    }

    /// A roster with `change` made to the year of work of each member in `learners`, then every member whose year is
    /// complete made cadre from `period` (ADR503 R1). A member who is not learning is left as it was.
    ///
    /// # Errors
    ///
    /// The constructor's refusals.
    pub fn with_training(
        &self,
        learners: &BTreeSet<OrganizationMemberId>,
        period: u64,
        change: impl Fn(&mut CadreTraining),
    ) -> Result<Self, OrganizationRosterError> {
        let mut members = self.members.clone();
        for member in members.values_mut() {
            if learners.contains(&member.id) {
                if let Some(training) = &mut member.training {
                    change(training);
                }
            }
            if member
                .training
                .is_some_and(|training| training.is_complete())
            {
                member.role = MemberRole::Cadre;
                member.training = None;
                member.cadre_since = Some(period);
            }
        }
        Self::new(self.organization, self.hours_cap, members)
    }

    /// A roster on which each member `changes` names is on or off the job as it says (ADR505). A member who is not on
    /// the roster, and one who is not a cadre out of a crew, is left as it was.
    #[must_use]
    pub fn with_off_the_job(
        &self,
        changes: &BTreeMap<OrganizationMemberId, Option<OffTheJob>>,
    ) -> Self {
        let mut next = self.clone();
        for (id, now) in changes {
            if let Some(member) = next
                .members
                .get_mut(id)
                .filter(|member| member.role == MemberRole::Cadre && member.slice.is_some())
            {
                member.off_the_job = *now;
            }
        }
        next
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
/// supporter. Recruitment adds supporters through [`OrganizationRoster::with_member`], and a year of work beside someone
/// who already is cadre makes one of them cadre (ADR503).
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
