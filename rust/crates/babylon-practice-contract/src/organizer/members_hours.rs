//! How many hours a turn a member household gives, and what they weigh on it.
//!
//! The Director's ruling of 2026-12-31 (R261231): "Up to 3 hours". The organization sets the hours, from none to the
//! game's most, at any meeting, and they stand until it sets others. A household weighs them with its dues: an hour
//! given is an hour of its own pay after tax (`OrganizationDues::year_owed_by`). Common land and care take more hours than
//! everybody is asked for: each crew takes on as many of them as it still comes out ahead with.

use serde::{Deserialize, Serialize};

use super::{
    nonnegative_decimal_i128, OrganizerConfig, OrganizerError, OrganizerMeetingOrder,
    OrganizerMeetingReceipt, OrganizerMemberHours, OrganizerMembershipRow,
    OrganizerOrganizationTerms, OrganizerPeriodJournal, OrganizerRefusal, OrganizerState,
};
use crate::{MemberRole, MemberSlice, MembershipDecision, OrganizationDues, OrganizationMemberId};
use babylon_kernel::clock::TICKS_PER_YEAR;

/// The hours a period each member household gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMembersGive {
    /// The one place these hours are for, where the members' hours are split. Today they all go where the standing
    /// order sends them, so no row names one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<OrganizerMemberHours>,
    pub hours: u64,
    /// Whether members who are sent to talk at work go to doors with the hours they have left once everybody there was
    /// talked with. City PD can see who stands at doors, so they do only where the organization says so. Not written
    /// where they keep them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub left_over_to_doors: bool,
}

/// What the organizer sees of the hours its members give.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerMembersHours {
    /// The hours a period each member household gives now, and the most it can be asked for.
    pub gives: u64,
    pub most: u64,
    /// The hours the members had left at the last meeting once everybody where they work was talked with, and whether
    /// those go to doors.
    pub left_over: u64,
    pub left_over_to_doors: bool,
    /// What each crew weighed at its last weighing, in member order. An empty list is not written.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub crews: Vec<OrganizerCrewWeighs>,
}

/// What one member slice put on the scales when it last weighed its dues, all of it for a year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizerCrewWeighs {
    pub member: OrganizationMemberId,
    #[serde(with = "nonnegative_decimal_i128")]
    pub dues_micros: i128,
    /// What one hour a period more from each of its households costs it.
    #[serde(with = "nonnegative_decimal_i128")]
    pub hour_micros: i128,
    /// What the organization brought it within the last year, and what membership would bring it within the next.
    #[serde(with = "nonnegative_decimal_i128")]
    pub brings_micros: i128,
}

impl OrganizerCrewWeighs {
    /// The most hours a period, up to `most`, at which it stays; none where its dues alone are more than it gets.
    #[must_use]
    pub fn stays_at(&self, most: u64) -> Option<u64> {
        let left = self.brings_micros.checked_sub(self.dues_micros)?;
        if left < 0 {
            return None;
        }
        Some(paid_for(left, self.hour_micros, most))
    }
}

/// The hours a period each member household gives, wherever the members are sent but to a program with hours of its own.
pub(super) fn gives(terms: &OrganizerOrganizationTerms, state: &OrganizerState) -> u64 {
    state
        .members_give
        .first()
        .map_or(terms.member_contact_hours, |row| row.hours)
}

/// Whether the members go to doors with the hours they have left once everybody where they work was talked with.
pub(super) fn left_over_to_doors(state: &OrganizerState) -> bool {
    let row = state.members_give.first();
    row.is_some_and(|row| row.left_over_to_doors)
}

/// The hours a period that a household weighs with its dues.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HoursWeighed {
    /// None: the campaign's members can't be asked for other hours than its terms write.
    None,
    /// Those the organization asks every member household for.
    Asked(u64),
    /// A program's: a crew takes on as many as it still comes out ahead with, up to these.
    TakenOn(u64),
}

/// What every member household weighs beside its dues, by where the members are sent.
pub(super) fn weighed(config: &OrganizerConfig, state: &OrganizerState) -> HoursWeighed {
    let Some(terms) = config
        .organization
        .as_ref()
        .filter(|terms| terms.member_hours_most > 0)
    else {
        return HoursWeighed::None;
    };
    match program_hours(terms, super::campaign::members_go(config, state)) {
        Some(hours) => HoursWeighed::TakenOn(hours),
        None => HoursWeighed::Asked(gives(terms, state)),
    }
}

/// The hours a period a household can give the program the members are sent to; none where they go to no program.
pub(super) fn program_hours(
    terms: &OrganizerOrganizationTerms,
    to: OrganizerMemberHours,
) -> Option<u64> {
    match to {
        OrganizerMemberHours::CommonLand => Some(terms.common_land_hours),
        OrganizerMemberHours::Care => Some(terms.care.map_or(0, |care| care.hours_per_household)),
        OrganizerMemberHours::Workplaces
        | OrganizerMemberHours::Doors
        | OrganizerMemberHours::Strike(_) => None,
    }
}

/// The most hours a period, up to `most`, that `left` pays for: what a crew gets in a year beyond its dues, against what
/// an hour a period costs it in a year.
pub(super) fn paid_for(left: i128, hour_a_year: i128, most: u64) -> u64 {
    let hours = left.max(0).checked_div(hour_a_year).unwrap_or(i128::MAX);
    u64::try_from(hours).map_or(most, |hours| hours.min(most))
}

/// Whether `rows` is an order or a standing one: nothing, or one row of at most the most hours, for every place.
fn is_canonical(most: u64, rows: &[OrganizerMembersGive]) -> bool {
    match rows {
        [] => true,
        [row] => most > 0 && row.to.is_none() && row.hours <= most,
        _ => false,
    }
}

fn most(config: &OrganizerConfig) -> u64 {
    config
        .organization
        .as_ref()
        .map_or(0, |terms| terms.member_hours_most)
}

/// Whether a meeting's receipt keeps hours its members can be asked for, and no crew weighed more.
pub(super) fn receipt_is_valid(
    terms: &OrganizerOrganizationTerms,
    receipt: &OrganizerMeetingReceipt,
) -> bool {
    let most = terms.member_hours_most;
    let at_a_program = [OrganizerMemberHours::CommonLand, OrganizerMemberHours::Care]
        .into_iter()
        .filter_map(|to| program_hours(terms, to));
    let can_give = at_a_program.fold(most, u64::max);
    is_canonical(most, &receipt.members_give)
        && (most > 0 || receipt.hours_left_over == 0)
        && receipt.membership.iter().all(|row| {
            let weighs_hours = most > 0 && row.slice.is_some();
            row.hours_given <= can_give
                && (weighs_hours || (row.hour_micros == 0 && row.hours_given == 0))
        })
}

/// The refusal of an order for hours nobody can be asked for.
pub(super) fn order_refusal(
    config: &OrganizerConfig,
    order: &OrganizerMeetingOrder,
) -> Option<OrganizerRefusal> {
    (!is_canonical(most(config), &order.members_give)).then_some(OrganizerRefusal::InvalidCommand)
}

/// Check the hours the members stand to give.
pub(super) fn validate_state(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> Result<(), OrganizerError> {
    let opened = state.period > 0 || state.members_give.is_empty();
    if opened && is_canonical(most(config), &state.members_give) {
        Ok(())
    } else {
        Err(OrganizerError::InvalidState)
    }
}

/// What the organizer sees of the hours: none where its members can't be asked for others.
pub(super) fn notice(
    config: &OrganizerConfig,
    state: &OrganizerState,
    journal: &OrganizerPeriodJournal,
) -> Result<Option<OrganizerMembersHours>, OrganizerError> {
    let (Some(terms), Some(book)) = (&config.organization, &state.organization) else {
        return Ok(None);
    };
    if terms.member_hours_most == 0 {
        return Ok(None);
    }
    let dues = OrganizationDues::try_new(config.dues.map_or(0, |dues| dues.share_bps))
        .map_err(|_| OrganizerError::InvalidConfig)?;
    let mut crews = Vec::new();
    for member in book.roster.members() {
        let Some(slice) = member
            .slice
            .filter(|_| member.role == MemberRole::Supporter && !member.is_assigned())
        else {
            continue;
        };
        let last = journal
            .periods
            .iter()
            .rev()
            .filter_map(|entries| entries.meeting.as_ref())
            .flat_map(|meeting| &meeting.membership)
            .find(|row| {
                // A crew keeps its identity when homes of it leave.
                row.slice.is_some_and(|row| {
                    MemberSlice {
                        households: slice.households,
                        ..row
                    } == slice
                }) && row.household == member.household
                    && row.decision != MembershipDecision::Leave
            });
        if let Some(row) = last {
            crews.push(weighs(member.id, dues, row)?);
        }
    }
    let met = journal
        .latest()
        .and_then(|entries| entries.meeting.as_ref());
    Ok(Some(OrganizerMembersHours {
        gives: gives(terms, state),
        most: terms.member_hours_most,
        left_over: met.map_or(0, |meeting| meeting.hours_left_over),
        left_over_to_doors: left_over_to_doors(state),
        crews,
    }))
}

fn weighs(
    member: OrganizationMemberId,
    dues: OrganizationDues,
    row: &OrganizerMembershipRow,
) -> Result<OrganizerCrewWeighs, OrganizerError> {
    let year = |micros: i128| {
        micros
            .checked_mul(i128::from(TICKS_PER_YEAR))
            .ok_or(OrganizerError::Arithmetic)
    };
    Ok(OrganizerCrewWeighs {
        member,
        dues_micros: year(
            dues.owed_on(row.pay_per_period_micros)
                .map_err(|_| OrganizerError::Arithmetic)?,
        )?,
        hour_micros: year(row.hour_micros)?,
        brings_micros: row
            .brought_micros
            .checked_add(row.would_bring_micros)
            .ok_or(OrganizerError::Arithmetic)?,
    })
}
