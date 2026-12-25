//! The organization at a landlord's homes (ADR430): it meets the tenants, calls a rent strike and ends one.
//!
//! A campaign whose county keeps homes captures the county's landlords when it opens. Every act names one of
//! them by its actor identity, since a landlord is an organization (ADR420), so the act says who did what to whom. A meeting brings homes into the
//! tenants' committee; a strike is the committee withholding its rent together, and it stands until the landlord
//! gives way, the court rules or the organization ends it. How many homes a meeting brings in, what a strike
//! costs and how it ends are the world's to say: the tick reads the act of the period before
//! ([`OrganizerTenantAct`]) as the next period's rent is collected, and it writes what the public can see of each
//! landlord back here ([`OrganizerLandlord`]).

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

/// What the organization did at a landlord's homes in the period that closed. The next period's rent is
/// collected with it done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerTenantAct {
    pub landlord: u64,
    pub kind: OrganizerTenantActKind,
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

/// The landlord an act names and what the act does there; none for every other choice.
#[must_use]
pub const fn tenant_act(choice: OrganizerChoice) -> Option<OrganizerTenantAct> {
    let (landlord, kind) = match choice {
        OrganizerChoice::MeetTenants { landlord } => (landlord, OrganizerTenantActKind::Met),
        OrganizerChoice::CallRentStrike { landlord } => (landlord, OrganizerTenantActKind::Called),
        OrganizerChoice::EndRentStrike { landlord } => (landlord, OrganizerTenantActKind::Ended),
        _ => return None,
    };
    Some(OrganizerTenantAct { landlord, kind })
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
    if config.county_landlords.is_empty() {
        return Some(OrganizerRefusal::TenantsUnavailable);
    }
    if !config
        .county_landlords
        .iter()
        .any(|row| row.landlord == act.landlord && !row.many)
    {
        return Some(OrganizerRefusal::NotACountyLandlord);
    }
    let known = state
        .landlords
        .iter()
        .find(|row| row.landlord == act.landlord);
    tenant_refusal(known, act.kind)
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
        OrganizerTenantActKind::Called if striking => Some(OrganizerRefusal::RentStrikeStands),
        OrganizerTenantActKind::Called => known
            .is_none_or(|row| row.organized == 0)
            .then_some(OrganizerRefusal::NoOrganizedTenants),
        OrganizerTenantActKind::Ended => (!striking).then_some(OrganizerRefusal::NoRentStrike),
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
    (sorted && named)
        .then_some(())
        .ok_or(OrganizerError::InvalidConfig)
}

/// The landlords and the act a state holds are the config's, the landlords in its order.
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
    let act = state.tenant_act.is_none_or(|act| captured(act.landlord));
    (landlords && act)
        .then_some(())
        .ok_or(OrganizerError::InvalidState)
}
