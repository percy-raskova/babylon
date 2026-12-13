//! Where the organization may call a stoppage (ADR349 R1, R2).
//!
//! The organization may call at its own workplace, the strike terms the campaign captured where
//! the organizer's own household works, and at each other workplace and unit where it has
//! members: where its roster holds a member slice, and where a household group on its roster
//! whole is paid a wage with hours on the rolls as the period opens, which the book keeps from
//! each close (ADR349 R10). A call names another workplace explicitly and its own by naming none,
//! so a call at its own workplace keeps its bytes.

use std::collections::BTreeSet;

use babylon_kernel::content_digest;

use super::{
    OrganizerChoice, OrganizerConfig, OrganizerRefusal, OrganizerState, OrganizerStrikeCall,
    OrganizerStrikeTerms,
};

/// The workplaces besides its own where the organization may call: each workplace and unit where
/// its roster holds a member slice or a whole member group is paid a wage as the period opens
/// (ADR349 R10), in site and unit order, once each. None where the campaign offers no call or
/// keeps no book.
#[must_use]
pub fn other_strike_workplaces(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Vec<OrganizerStrikeTerms> {
    let (Some(own), Some(book)) = (config.strike, state.organization.as_ref()) else {
        return Vec::new();
    };
    let places: BTreeSet<([u8; 32], [u8; 32])> = book
        .roster
        .members()
        .filter_map(|member| member.slice.map(|slice| (slice.site_id, slice.unit_id)))
        .chain(
            book.whole_member_workplaces
                .iter()
                .map(|place| (place.site_id, place.unit_id)),
        )
        .filter(|place| *place != (own.site_id, own.unit_id))
        .collect();
    places
        .into_iter()
        .map(|(site_id, unit_id)| OrganizerStrikeTerms { site_id, unit_id })
        .collect()
}

/// Every workplace where the organization may call: its own first, then the others in site and
/// unit order. None where the campaign offers no call.
#[must_use]
pub fn strike_workplaces(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Vec<OrganizerStrikeTerms> {
    let Some(own) = config.strike else {
        return Vec::new();
    };
    let mut places = vec![own];
    places.extend(other_strike_workplaces(config, state));
    places
}

/// The workplace a call names: the one it names, or the organization's own where it names none.
/// None where the campaign offers no call.
#[must_use]
pub fn workplace_of(
    config: &OrganizerConfig,
    workplace: Option<OrganizerStrikeTerms>,
) -> Option<OrganizerStrikeTerms> {
    workplace.or(config.strike)
}

/// The workplace of the call standing, if one stands.
#[must_use]
pub fn standing_call_workplace(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Option<OrganizerStrikeTerms> {
    state
        .strike_call
        .and_then(|call| workplace_of(config, call.workplace))
}

/// Whether a standing call names its workplace canonically: none for the organization's own, and
/// never the organization's own by name.
pub(super) fn call_is_canonical(config: &OrganizerConfig, call: &OrganizerStrikeCall) -> bool {
    call.workplace.is_none() || call.workplace != config.strike
}

/// The refusal of a call's workplace (ADR349 R2): a call that names the organization's own
/// workplace is not canonical, and one that names a workplace where the organization has no
/// member (no member slice and no whole member group paid there, R10) is refused. None for a call
/// at its own workplace or where members work.
pub(super) fn refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    let OrganizerChoice::CallStrike {
        workplace: Some(workplace),
        ..
    } = choice
    else {
        return None;
    };
    if Some(workplace) == config.strike {
        return Some(OrganizerRefusal::InvalidCommand);
    }
    if !other_strike_workplaces(config, state).contains(&workplace) {
        return Some(OrganizerRefusal::StrikeWorkplaceWithoutMembers);
    }
    None
}

/// The practice target of a call at another workplace: its site and unit under their own domain.
/// A call at the organization's own workplace targets the workplace's labor process, as before.
pub(super) fn target(workplace: &OrganizerStrikeTerms) -> [u8; 32] {
    let mut bytes = Vec::from(&b"babylon.organizer-strike-workplace.v1\0"[..]);
    bytes.extend_from_slice(&workplace.site_id);
    bytes.extend_from_slice(&workplace.unit_id);
    content_digest::sha256_of(&bytes)
}
