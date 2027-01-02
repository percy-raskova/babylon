//! The members' hours sent to a prison (ADR452): a standing order.
//!
//! The members' contact hours (ADR363 R2) go to their workplaces, to doors for a campaign, or to one jail or prison:
//! to study with the people held there, or to their families outside. They go one way at a time. The order costs the
//! organizer no hours and stands until it is changed. What the hours do there is the prison's rule to say
//! (`content/scenarios/national/prisons.bsl`): the contract keeps the order and the hours given.

use serde::{Deserialize, Serialize};

use super::{
    contract, OrganizerChoice, OrganizerConfig, OrganizerError, OrganizerRefusal, OrganizerState,
    OrganizerStrikeTerms,
};

/// The jails and prisons of the campaign's world, by name: an order names one by its place, from 1. Present only in a
/// campaign whose world holds any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPrisonTerms {
    pub names: Vec<String>,
}

impl OrganizerPrisonTerms {
    /// Each jail and prison as the workplace an act can be done to (ADR420 K2, ADR450), with its name. A public agency
    /// holds it and its officers work there, so it is a workplace and never an actor. The campaign's world gives it no
    /// site of the economy, so its number names it.
    pub fn workplaces(&self) -> impl Iterator<Item = (OrganizerStrikeTerms, &str)> {
        (1..)
            .zip(&self.names)
            .map(|(prison, name)| (prison_workplace(prison), name.as_str()))
    }
}

/// The prison of the number `prison` as a workplace: its site and its officers' unit of hours.
#[must_use]
pub fn prison_workplace(prison: u16) -> OrganizerStrikeTerms {
    let identity = |domain| super::transition::target_identity(domain, prison.into());
    OrganizerStrikeTerms {
        site_id: identity(b"babylon.prison-site.v1"),
        unit_id: identity(b"babylon.prison-officers.v1"),
    }
}

/// Whom the members give their hours at a prison.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrganizerPrisonHours {
    /// The people held: letters, books and study, which carry the organizing inside.
    Study,
    /// The families outside: rides, visits and meetings, which bring them together.
    Families,
}

/// The prison the members' hours go to, by its number, and whom they give them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPrisonWork {
    pub prison: u16,
    pub to: OrganizerPrisonHours,
}

/// What the organizer sees of the order, present exactly where the campaign's world holds a prison.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerPrisonNotice {
    /// The jails and prisons an order may name, each by its place, from 1.
    pub names: Vec<String>,
    /// The order that stands.
    pub work: Option<OrganizerPrisonWork>,
    /// Whether the roster holds a member slice that can give contact hours.
    pub has_members_to_send: bool,
}

/// Whether `work` names a prison of the campaign's world.
fn names_a_prison(config: &OrganizerConfig, work: OrganizerPrisonWork) -> bool {
    config
        .prisons
        .as_ref()
        .is_some_and(|terms| (1..=terms.names.len()).contains(&work.prison.into()))
}

/// Check the terms: a campaign that has them holds at least one prison, and each has a name.
pub(super) fn validate_terms(config: &OrganizerConfig) -> Result<(), OrganizerError> {
    match &config.prisons {
        Some(terms)
            if terms.names.is_empty()
                || u16::try_from(terms.names.len()).is_err()
                || !terms.names.iter().all(|name| contract::label_valid(name)) =>
        {
            Err(OrganizerError::InvalidConfig)
        }
        _ => Ok(()),
    }
}

/// Check that a standing order names a prison of this campaign's world.
pub(super) fn validate_state(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    match state.prison_work {
        Some(work)
            if !names_a_prison(config, work)
                || state.period == 0
                || state.members_on_common_land
                || state.members_giving_care =>
        {
            Err(OrganizerError::InvalidState)
        }
        _ => Ok(()),
    }
}

/// The refusal of the order: none for another choice.
pub(super) fn refusal(
    config: &OrganizerConfig,
    state: &OrganizerState,
    choice: OrganizerChoice,
) -> Option<OrganizerRefusal> {
    let OrganizerChoice::SendToPrison { work } = choice else {
        return None;
    };
    if config.prisons.is_none() {
        return Some(OrganizerRefusal::PrisonWorkUnavailable);
    }
    match work {
        None if state.prison_work.is_none() => Some(OrganizerRefusal::InvalidCommand),
        None => None,
        Some(work) if !names_a_prison(config, work) => Some(OrganizerRefusal::InvalidCommand),
        Some(_) => (!super::campaign::has_members_to_send(config, state))
            .then_some(OrganizerRefusal::NoMemberToName),
    }
}

/// What the organizer sees of the order. Absent where the campaign's world holds no prison.
pub(super) fn notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Option<OrganizerPrisonNotice> {
    config.prisons.as_ref().map(|terms| OrganizerPrisonNotice {
        names: terms.names.clone(),
        work: state.prison_work,
        has_members_to_send: super::campaign::has_members_to_send(config, state),
    })
}
