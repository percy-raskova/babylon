//! Members of other workplaces giving their hours to a strike (ADR506 R7).
//!
//! The organization sends its members' contact hours to one workplace where its strike stands. The members who work
//! where the strike doesn't stand give their hours there: they talk with the strikers, as a member talks with their
//! own fellow workers, and invite those who haven't joined. The employer weighs none of it, since only the walkout
//! costs them anything. The order ends with the strike at that workplace.

use serde::{Deserialize, Serialize};

use super::strike_workplace;
use super::{
    OrganizerConfig, OrganizerError, OrganizerRefusal, OrganizerState, OrganizerStrikeTerms,
};

/// What the organizer sees of its members' hours for a standing strike.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerStrikeHelp {
    /// Every workplace the strike stands at, in the order the calls were put.
    pub stands_at: Vec<OrganizerStrikeTerms>,
    /// Whether a member works where the strike doesn't stand, and so could give their hours to it.
    pub someone_to_send: bool,
    /// Where the members' hours go now, while the order stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sent_to: Option<OrganizerStrikeTerms>,
}

/// The standing strike as the members' hours see it: none where no strike stands.
pub(super) fn notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Option<OrganizerStrikeHelp> {
    let stands_at = strike_workplace::strike_stands_at(config, state);
    (!stands_at.is_empty()).then(|| OrganizerStrikeHelp {
        someone_to_send: someone_to_send(config, state, &stands_at),
        stands_at,
        sent_to: state.members_at_strike,
    })
}

/// Whether a member slice works at a workplace that isn't `struck`.
fn someone_to_send(
    config: &OrganizerConfig,
    state: &OrganizerState,
    struck: &[OrganizerStrikeTerms],
) -> bool {
    super::campaign::has_members_to_send(config, state)
        && state.organization.as_ref().is_some_and(|book| {
            book.roster
                .members()
                .filter_map(|member| member.slice)
                .any(|slice| {
                    let own = (slice.site_id, slice.unit_id);
                    struck.iter().all(|at| (at.site_id, at.unit_id) != own)
                })
        })
}

/// The refusal of an order that sends the members to the strike at `place`: no strike stands there, or no member
/// slice works where the strike doesn't stand.
pub(super) fn refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    place: OrganizerStrikeTerms,
) -> Option<OrganizerRefusal> {
    let struck = strike_workplace::strike_stands_at(config, state);
    if !struck.contains(&place) {
        return Some(OrganizerRefusal::NoStrikeCalled);
    }
    (!someone_to_send(config, state, &struck)).then_some(OrganizerRefusal::NoMemberToName)
}

/// Check that a standing order names a workplace where the strike stands, and that the members are sent one way.
pub(super) fn validate_state(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    if state.members_on_common_land && state.members_giving_care {
        return Err(OrganizerError::InvalidState);
    }
    match state.members_at_strike {
        Some(place)
            if !strike_workplace::strike_stands_at(config, state).contains(&place)
                || state.members_on_common_land
                || state.members_giving_care
                || state.prison_work.is_some() =>
        {
            Err(OrganizerError::InvalidState)
        }
        _ => Ok(()),
    }
}
