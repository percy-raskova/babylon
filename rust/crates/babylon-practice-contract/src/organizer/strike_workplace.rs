//! Where the organization may call a stoppage (ADR349 R1, R2).
//!
//! The organization may call at its own workplace, the strike terms the campaign captured where
//! the organizer's own household works, and at each other workplace and unit where it has
//! members: where a member slice works, and where a household group on its roster
//! whole is paid a wage with hours on the rolls as the period opens, which the book keeps from
//! each close (ADR349 R10). A call names another workplace explicitly and its own by naming none,
//! so a call at its own workplace keeps its bytes.

use std::collections::BTreeSet;

use babylon_kernel::content_digest;

use super::{
    OrganizerChoice, OrganizerConfig, OrganizerCountyWorkplace, OrganizerError, OrganizerInquiry,
    OrganizerRefusal, OrganizerState, OrganizerStrikeCall, OrganizerStrikeTerms,
};

/// The workplaces besides its own where the organization may call: each workplace and unit where
/// a member slice works or a whole member group is paid a wage as the period opens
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
        .filter_map(|member| {
            member
                .working_slice()
                .map(|slice| (slice.site_id, slice.unit_id))
        })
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

/// Every workplace the standing strike is at, the first call's first (ADR506).
#[must_use]
pub fn strike_stands_at(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Vec<OrganizerStrikeTerms> {
    state
        .standing_calls()
        .filter_map(|call| workplace_of(config, call.workplace))
        .collect()
}

impl OrganizerState {
    /// The calls of the standing strike: the first, then each workplace it spread to in the order they were put
    /// (ADR506).
    pub fn standing_calls(&self) -> impl Iterator<Item = OrganizerStrikeCall> + '_ {
        self.strike_call
            .into_iter()
            .chain(self.strike_spread.iter().copied())
    }

    /// The period the standing strike began: that of its first call, though that call was won since (ADR506).
    #[must_use]
    pub fn standing_strike_began(&self) -> Option<u64> {
        self.strike_began
            .or_else(|| self.strike_call.map(|call| call.called_period))
    }

    /// `call` begins a strike, or takes the standing one to its workplace (ADR506).
    pub fn put_call(&mut self, call: OrganizerStrikeCall) {
        if self.strike_call.is_none() {
            self.strike_call = Some(call);
        } else {
            self.strike_spread.push(call);
        }
    }

    /// The call at `workplace` ends, and the strike goes on wherever else it stands (ADR506). Members whose hours went
    /// to the strike there go back to their own workplaces. Returns the call.
    pub fn end_call(
        &mut self,
        config: &OrganizerConfig,
        workplace: Option<OrganizerStrikeTerms>,
    ) -> Option<OrganizerStrikeCall> {
        let began = self.standing_strike_began();
        let mut standing: Vec<OrganizerStrikeCall> = self.standing_calls().collect();
        let index = standing
            .iter()
            .position(|call| call.workplace == workplace)?;
        let ended = standing.remove(index);
        let sent_to = self
            .members_at_strike
            .filter(|place| Some(*place) != workplace_of(config, workplace));
        self.end_strike();
        self.members_at_strike = sent_to;
        for call in standing {
            self.put_call(call);
        }
        self.strike_began = began.filter(|began| {
            self.strike_call
                .is_some_and(|call| call.called_period != *began)
        });
        Some(ended)
    }

    /// Every call of the strike ends.
    pub fn end_strike(&mut self) {
        self.strike_call = None;
        self.strike_spread.clear();
        self.strike_began = None;
        self.members_at_strike = None;
    }
}

/// Whether the standing calls are one strike: it spreads only from a first call, its calls are in the order they were
/// put and at different workplaces, and a beginning is kept only for one older than its first call (ADR506).
pub(super) fn strike_is_one(state: &OrganizerState) -> bool {
    let calls: Vec<OrganizerStrikeCall> = state.standing_calls().collect();
    let places: BTreeSet<_> = calls
        .iter()
        .map(|call| call.workplace.map(|terms| (terms.site_id, terms.unit_id)))
        .collect();
    (state.strike_call.is_some() || state.strike_spread.is_empty())
        && places.len() == calls.len()
        && calls
            .windows(2)
            .all(|pair| pair[0].called_period < pair[1].called_period)
        && state.strike_began.is_none_or(|began| {
            began > 0
                && calls
                    .first()
                    .is_some_and(|first| began < first.called_period)
        })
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

/// The workplace of the organization's county the campaign captured at `workplace` (ADR360 R2),
/// where it captured one.
#[must_use]
pub fn county_workplace(
    config: &OrganizerConfig,
    workplace: OrganizerStrikeTerms,
) -> Option<&OrganizerCountyWorkplace> {
    config
        .county_workplaces
        .binary_search_by_key(&(workplace.site_id, workplace.unit_id), |row| {
            (row.workplace.site_id, row.workplace.unit_id)
        })
        .ok()
        .and_then(|index| config.county_workplaces.get(index))
}

/// The county workplace an act names: the workplace of an organize-at, or of the question about a
/// workplace (ADR360 R1, R7). None for every other choice.
#[must_use]
pub const fn county_act_workplace(choice: OrganizerChoice) -> Option<OrganizerStrikeTerms> {
    match choice {
        OrganizerChoice::OrganizeAt { workplace }
        | OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace)) => Some(workplace),
        _ => None,
    }
}

/// The refusal of an act at a county workplace (ADR360 R2, R7): none where the act names none.
/// The act needs a campaign that invites slices (it offers a call, keeps a book and takes dues,
/// ADR348 R4) and captured its county's workplaces; it names one of them, never the
/// organization's own, which the workplace contact and the organization's own questions reach.
pub(super) fn county_refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    let workplace = county_act_workplace(choice)?;
    if config.strike.is_none()
        || config.dues.is_none()
        || state.organization.is_none()
        || config.county_workplaces.is_empty()
    {
        return Some(OrganizerRefusal::OrganizeAtUnavailable);
    }
    if Some(workplace) == config.strike {
        return Some(OrganizerRefusal::InvalidCommand);
    }
    county_workplace(config, workplace)
        .is_none()
        .then_some(OrganizerRefusal::NotACountyWorkplace)
}

/// The county's workplaces a config captured each name a site and a unit with a label, never the
/// organization's own workplace, in strictly increasing site and unit order; a campaign that
/// offers no call captures none (ADR360 R2).
///
/// # Errors
/// `InvalidConfig` for a list that breaks one of these, `SizeLimit` past the row bound.
pub(super) fn validate_county_workplaces(config: &OrganizerConfig) -> Result<(), OrganizerError> {
    if config.county_workplaces.len() > super::contract::MAX_ORGANIZER_ROWS {
        return Err(OrganizerError::SizeLimit);
    }
    let Some(own) = config.strike else {
        return if config.county_workplaces.is_empty() {
            Ok(())
        } else {
            Err(OrganizerError::InvalidConfig)
        };
    };
    let mut last = None;
    for row in &config.county_workplaces {
        let key = (row.workplace.site_id, row.workplace.unit_id);
        if row.workplace.site_id == [0; 32]
            || row.workplace.unit_id == [0; 32]
            || row.workplace == own
            || !super::contract::label_valid(&row.label)
            || last.is_some_and(|last| last >= key)
        {
            return Err(OrganizerError::InvalidConfig);
        }
        last = Some(key);
    }
    Ok(())
}

/// The practice target of an act at a county workplace: its site and unit under the act's own
/// `domain`, so a contact there and a question about it name different targets.
pub(super) fn county_target(domain: &[u8], workplace: &OrganizerStrikeTerms) -> [u8; 32] {
    let mut bytes = Vec::from(domain);
    bytes.push(0);
    bytes.extend_from_slice(&workplace.site_id);
    bytes.extend_from_slice(&workplace.unit_id);
    content_digest::sha256_of(&bytes)
}
