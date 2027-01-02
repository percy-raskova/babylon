//! The organization at a landlord's homes (ADR430): it meets the tenants, calls a rent strike and ends one.
//!
//! A campaign whose county keeps homes captures the county's landlords when it opens. Every act names one of
//! them by its actor identity, since a landlord is an organization (ADR420), so the act says who did what to whom. A meeting brings homes into the
//! tenants' committee; a strike is the committee withholding its rent together, and it stands until the landlord
//! gives way, the court rules or the organization ends it. How many homes a meeting brings in, what a strike
//! costs and how it ends are the world's to say: the tick reads the act of the period before
//! ([`OrganizerTenantAct`]) as the next period's rent is collected, and it writes what the public can see of each
//! landlord back here ([`OrganizerLandlord`]).
//!
//! The county's home lenders are one more such actor (ADR431): the organization meets the owners who are behind on
//! their loans, and stands at the doors the court's officers come to, a landlord's or a lender's.

use super::{OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerRefusal, OrganizerState};
use serde::{Deserialize, Serialize};

/// One landlord of the organization's county: its actor identity and its name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCountyLandlord {
    pub landlord: u64,
    pub label: String,
    /// Whether the row stands for many small holdings of one kind: they have rents and evictions together, and no
    /// one door to knock at or one landlord to strike against.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub many: bool,
}

/// The lenders the county's owners owe their home loans to, together one actor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCountyLender {
    pub lender: u64,
    pub label: String,
}

/// What it takes to hold a door in the county (ADR431): the hours the court's officers can give one removal, and the
/// hours each home of a committee gives when people stand at a door there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerDoorTerms {
    pub officer_hours: u64,
    pub neighbor_hours: u64,
    /// The hours it takes to take in one household without a home (ADR432); none where nobody can be.
    #[serde(default, skip_serializing_if = "none")]
    pub host_hours: u64,
}

impl OrganizerDoorTerms {
    /// The doors that `hours` and a committee of `organized` homes hold: each takes more hours than the officers have.
    #[must_use]
    pub const fn held(self, hours: u64, organized: u64) -> u64 {
        hours.saturating_add(organized.saturating_mul(self.neighbor_hours))
            / self.officer_hours.saturating_add(1)
    }

    /// The households that `hours` take in.
    #[must_use]
    pub const fn taken_in(self, hours: u64) -> u64 {
        match hours.checked_div(self.host_hours) {
            Some(households) => households,
            None => 0,
        }
    }
}

/// What the organization did at a landlord's homes in the period that closed. The next period's rent is
/// collected with it done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerTenantAct {
    /// The landlord, or the lenders where the act is with owners; zero where members take people in, which is
    /// nobody's homes.
    pub landlord: u64,
    pub kind: OrganizerTenantActKind,
    /// The hours the organizer and the members gave at the doors or to take people in; none for another act, and not written.
    #[serde(default, skip_serializing_if = "none")]
    pub hours: u64,
}

#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls a skip predicate with a reference"
)]
const fn none(count: &u64) -> bool {
    *count == 0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerTenantActKind {
    /// The organizer met the tenants.
    Met,
    /// The organization called a rent strike.
    Called,
    /// The organization ended the rent strike.
    Ended,
    /// The organizer and the members stood at the doors the court's officers came to.
    Doors,
    /// The members took in households without a home (ADR432).
    TakenIn,
}

impl OrganizerTenantActKind {
    /// Whether the members give their contact hours to the act.
    #[must_use]
    pub const fn takes_members(self) -> bool {
        matches!(self, Self::Doors | Self::TakenIn)
    }
}

/// How a rent strike ended in the period that closed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerRentStrikeEnd {
    /// The landlord gave way: the rent is cut.
    Won,
    /// The court ruled for the landlord.
    Lost,
    /// The tenants ended it.
    Ended,
}

/// What the public can see of a landlord as a period closed: its homes and rents, the court's docket, and the
/// tenants' own count of their committee.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerLandlord {
    pub landlord: u64,
    pub homes: u64,
    pub let_homes: u64,
    /// Homes behind on rent, at whatever step of the law.
    pub behind: u64,
    /// Homes the landlord filed on, and homes a judge ordered out, in the period.
    pub filed: u64,
    pub ordered: u64,
    /// Homes the court's officers emptied in the period.
    pub evicted: u64,
    /// Homes the officers left because people stood at the doors (ADR431); not written where there are none.
    #[serde(default, skip_serializing_if = "none")]
    pub stopped: u64,
    /// Of its homes, those it lets to nobody with a record of a removal (ADR432); not written where there are none.
    #[serde(default, skip_serializing_if = "none")]
    pub closed_to_a_record: u64,
    /// Homes in the tenants' committee, and homes withholding their rent.
    pub organized: u64,
    pub striking: u64,
    /// Periods the strike has stood, while one stands.
    pub strike_periods: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub strike_end: Option<OrganizerRentStrikeEnd>,
    /// The rent of a sitting tenant and the rent asked for an empty home, a period.
    #[serde(with = "crate::state_opponent_decimal")]
    pub sitting_rent_micros: i128,
    #[serde(with = "crate::state_opponent_decimal")]
    pub asking_rent_micros: i128,
    /// What the landlord owes its lender a period; mortgages are on the county's public register.
    #[serde(with = "crate::state_opponent_decimal")]
    pub mortgage_due_micros: i128,
    /// How many homes must hold back their rent before the landlord gives way, as things stand: the strike
    /// played out by its own rules. None where no strike would beat it, and while one stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub homes_to_win: Option<u64>,
    /// The rent strikers have put aside.
    #[serde(with = "crate::state_opponent_decimal")]
    pub withheld_micros: i128,
    /// Whether the lender has taken the rents.
    pub receiver: bool,
}

/// What the public can see of the county's home loans as a period closed (ADR431): the register of deeds, the
/// notices of sale, the court's docket, and the owners' own count of their committee.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerLender {
    pub lender: u64,
    /// Homes with a loan, and those of them behind on it and not yet sold.
    pub loans: u64,
    pub behind: u64,
    /// Homes given notice of a sale, homes sold in the period, and homes sold whose owners still live in them.
    pub noticed: u64,
    pub foreclosed: u64,
    pub leaving: u64,
    /// Homes the court's officers emptied in the period, and homes they left because people stood at the doors.
    pub put_out: u64,
    pub stopped: u64,
    /// Homes in the owners' committee.
    pub organized: u64,
    /// Homes that owe more than their price, and homes the lenders hold for sale.
    pub under_water: u64,
    pub unsold: u64,
    /// The price of a home.
    #[serde(with = "crate::state_opponent_decimal")]
    pub price_micros: i128,
    /// What the homes with a loan owe in all.
    #[serde(with = "crate::state_opponent_decimal")]
    pub owed_micros: i128,
}

/// What the public can count of the county's households without a home of their own as a period closed (ADR432):
/// those who found one or were put out of one in it, where the rest stay, and how long they have waited.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerWithoutHomes {
    /// Staying with family and friends, with members who took them in, in shelters and outside.
    pub with_others: u64,
    pub with_members: u64,
    pub in_shelters: u64,
    pub outside: u64,
    /// Of all of them, those without a home for a year or more, and those whose pay carries no rent asked.
    pub a_year: u64,
    pub priced_out: u64,
    /// Put out in the period, housed in it, and refused every empty home they had the money for.
    pub put_out: u64,
    pub housed: u64,
    pub refused: u64,
    /// The county's households with a record of a removal, with a home now or without.
    pub on_record: u64,
}

impl OrganizerWithoutHomes {
    /// All of them.
    #[must_use]
    pub const fn all(self) -> u64 {
        self.with_others
            .saturating_add(self.with_members)
            .saturating_add(self.in_shelters)
            .saturating_add(self.outside)
    }
}

/// The landlord an act names and what the act does there; none for every other choice.
#[must_use]
pub const fn tenant_act(choice: OrganizerChoice) -> Option<OrganizerTenantAct> {
    let (landlord, kind) = match choice {
        OrganizerChoice::MeetOwners { lender } => (lender, OrganizerTenantActKind::Met),
        OrganizerChoice::StandAtDoors { at } => (at, OrganizerTenantActKind::Doors),
        OrganizerChoice::TakeIn => (0, OrganizerTenantActKind::TakenIn),
        OrganizerChoice::MeetTenants { landlord } => (landlord, OrganizerTenantActKind::Met),
        OrganizerChoice::CallRentStrike { landlord } => (landlord, OrganizerTenantActKind::Called),
        OrganizerChoice::EndRentStrike { landlord } => (landlord, OrganizerTenantActKind::Ended),
        _ => return None,
    };
    Some(OrganizerTenantAct {
        landlord,
        kind,
        hours: 0,
    })
}

/// The practice target of an act at a landlord's homes, under the act's own domain.
pub(super) fn target(domain: &[u8], landlord: u64) -> [u8; 32] {
    let mut bytes = domain.to_vec();
    bytes.push(0);
    bytes.extend_from_slice(&landlord.to_be_bytes());
    babylon_kernel::content_digest::sha256_of(&bytes)
}

/// The refusal of an act at a landlord's homes: none where the choice is another. The campaign must have captured
/// its county's landlords, and the act names one. A strike needs homes in the committee and no strike standing;
/// an end needs one standing.
pub(super) fn refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    let act = tenant_act(choice)?;
    if act.kind == OrganizerTenantActKind::TakenIn {
        return host_refusal(config.county_doors, state.without_homes);
    }
    if let Some(row) = &config.county_lender {
        if row.lender == act.landlord {
            return lender_refusal(state.lender.as_ref(), act.kind);
        }
    }
    if config.county_landlords.is_empty() {
        return Some(OrganizerRefusal::TenantsUnavailable);
    }
    if !config.county_landlords.iter().any(|row| {
        row.landlord == act.landlord && (!row.many || act.kind == OrganizerTenantActKind::Doors)
    }) {
        return Some(OrganizerRefusal::NotACountyLandlord);
    }
    let known = state
        .landlords
        .iter()
        .find(|row| row.landlord == act.landlord);
    tenant_refusal(known, act.kind)
}

/// The refusal of taking people in, from what it takes in the county and what is known of its households without a
/// home: none are told of before the first period closes.
#[must_use]
pub fn host_refusal(
    terms: Option<OrganizerDoorTerms>,
    known: Option<OrganizerWithoutHomes>,
) -> Option<OrganizerRefusal> {
    if terms.is_none_or(|terms| terms.host_hours == 0) {
        return Some(OrganizerRefusal::TenantsUnavailable);
    }
    known
        .is_none_or(|row| row.in_shelters == 0 && row.outside == 0)
        .then_some(OrganizerRefusal::NobodyToTakeIn)
}

/// The refusal of an act with owners from what is known of the county's home loans: a meeting needs owners who are
/// behind, and the doors need homes that wait for the officers or will while the act stands.
#[must_use]
pub fn lender_refusal(
    known: Option<&OrganizerLender>,
    kind: OrganizerTenantActKind,
) -> Option<OrganizerRefusal> {
    let any = |homes: fn(&OrganizerLender) -> u64| known.is_some_and(|row| homes(row) > 0);
    match kind {
        OrganizerTenantActKind::Met => {
            (!any(|row| row.behind + row.leaving)).then_some(OrganizerRefusal::NobodyBehind)
        }
        OrganizerTenantActKind::Doors => {
            (!any(|row| row.leaving)).then_some(OrganizerRefusal::NoDoorsToHold)
        }
        OrganizerTenantActKind::Called
        | OrganizerTenantActKind::Ended
        | OrganizerTenantActKind::TakenIn => Some(OrganizerRefusal::NotACountyLandlord),
    }
}

/// The refusal of an act from what is known of the landlord it names.
#[must_use]
pub fn tenant_refusal(
    known: Option<&OrganizerLandlord>,
    kind: OrganizerTenantActKind,
) -> Option<OrganizerRefusal> {
    let striking = known.is_some_and(|row| row.striking > 0);
    match kind {
        OrganizerTenantActKind::Met => None,
        OrganizerTenantActKind::TakenIn => Some(OrganizerRefusal::NotACountyLandlord),
        OrganizerTenantActKind::Called if striking => Some(OrganizerRefusal::RentStrikeStands),
        OrganizerTenantActKind::Called => known
            .is_none_or(|row| row.organized == 0)
            .then_some(OrganizerRefusal::NoOrganizedTenants),
        OrganizerTenantActKind::Ended => (!striking).then_some(OrganizerRefusal::NoRentStrike),
        OrganizerTenantActKind::Doors => known
            .is_none_or(|row| row.behind == 0)
            .then_some(OrganizerRefusal::NoDoorsToHold),
    }
}

/// The landlords a config captured each have an identity and a label, in strictly increasing order.
///
/// # Errors
/// `InvalidConfig` for a list that breaks one of these, `SizeLimit` past the row bound.
pub(super) fn validate_landlords(config: &OrganizerConfig) -> Result<(), OrganizerError> {
    let rows = &config.county_landlords;
    if rows.len() > super::contract::MAX_ORGANIZER_ROWS {
        return Err(OrganizerError::SizeLimit);
    }
    let sorted = rows
        .windows(2)
        .all(|pair| pair[0].landlord < pair[1].landlord);
    let named = rows
        .iter()
        .all(|row| row.landlord != 0 && super::contract::label_valid(&row.label));
    let lender = config.county_lender.as_ref().is_none_or(|row| {
        row.lender != 0
            && super::contract::label_valid(&row.label)
            && !rows.iter().any(|known| known.landlord == row.lender)
    });
    (sorted && named && lender)
        .then_some(())
        .ok_or(OrganizerError::InvalidConfig)
}

/// The landlords, the lenders and the act a state holds are the config's, the landlords in its order.
///
/// # Errors
/// `InvalidState` for any other.
pub(super) fn validate_pair(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    let captured = |landlord: u64| {
        config
            .county_landlords
            .iter()
            .any(|row| row.landlord == landlord)
    };
    let lends = |lender: u64| {
        config
            .county_lender
            .as_ref()
            .is_some_and(|row| row.lender == lender)
    };
    let landlords = state
        .landlords
        .windows(2)
        .all(|pair| pair[0].landlord < pair[1].landlord)
        && state.landlords.iter().all(|row| {
            captured(row.landlord)
                && row.let_homes <= row.homes
                && row.striking <= row.organized
                && row.organized <= row.let_homes
                && row
                    .homes_to_win
                    .is_none_or(|needed| (1..=row.let_homes).contains(&needed))
        });
    let act = state.tenant_act.is_none_or(|act| {
        let at = if act.kind == OrganizerTenantActKind::TakenIn {
            act.landlord == 0
        } else {
            captured(act.landlord) || lends(act.landlord)
        };
        at && (act.hours == 0 || act.kind.takes_members())
    });
    let lender = state
        .lender
        .as_ref()
        .is_none_or(|row| lends(row.lender) && row.behind <= row.loans);
    (landlords && lender && act)
        .then_some(())
        .ok_or(OrganizerError::InvalidState)
}
