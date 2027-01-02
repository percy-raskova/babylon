//! The hours that our members give, for the sheet of everybody's day (ADR573, R261231): what the organization asks of
//! each member household, what every other number would bring, and what they do with the hours they have left.
//!
//! The rule reads the order at the next meeting, so a press only changes the draft, and it goes with whatever the player
//! confirms. Every count here is of the view: what each crew weighed at the last meeting says at how many hours it stays.
//! A crew is counted and never named, because the sheet is no page of the roster.

use super::ui::OrganizerAction;
use super::{client, meeting, strike_fund, OrganizerClient};
use crate::human_numbers;
use crate::observer::ObserverSession;
use crate::tooltip;
use babylon_persistence::runtime_session::{OrganizationMemberId, OrganizerView};
use babylon_practice_contract::{OrganizerMembersGive, OrganizerMembersHours};
use std::collections::BTreeMap;

/// What one number of hours would bring.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Stop {
    /// The hours a turn that each member household gives.
    pub(crate) hours: u64,
    /// The hours a turn that those who stay give together.
    pub(crate) brings: u64,
    /// The crews that would leave over it, and the households in them.
    pub(crate) crews: u64,
    pub(crate) households: u64,
}

impl Stop {
    pub(crate) fn name(self) -> String {
        tooltip::counted(self.hours.into(), "hour", "hours")
    }

    pub(crate) fn brings_words(self) -> String {
        format!(
            "{} a turn",
            tooltip::counted(self.brings.into(), "hour comes in", "hours come in")
        )
    }

    pub(crate) fn leaves_words(self) -> String {
        if self.crews == 0 {
            return "Nobody leaves".to_owned();
        }
        format!(
            "{} with {}",
            tooltip::counted(self.crews.into(), "crew leaves", "crews leave"),
            tooltip::counted(self.households.into(), "household", "households")
        )
    }
}

/// What the control shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MembersHours {
    /// From none to the most that the game lets anybody ask.
    pub(crate) stops: Vec<Stop>,
    /// What stands: the plan's or the draft's where they change it, and the last meeting's until then.
    pub(crate) asked: OrganizerMembersGive,
    /// Whether what stands is new, and goes with the plan.
    pub(crate) drafted: bool,
    /// Whether it can be changed now.
    pub(crate) changeable: bool,
    /// The program that all members are sent to, which has hours of its own.
    pub(crate) program: Option<&'static str>,
    /// The hours they had left at the last meeting.
    pub(crate) left_over: u64,
    /// What everybody gave in the turn that closed, and how much of it counts for holding the county.
    pub(crate) gave: Option<(u64, i128)>,
}

impl MembersHours {
    /// The order that this number of hours is, with the rest as it stands.
    pub(crate) const fn give(&self, hours: u64) -> OrganizerMembersGive {
        OrganizerMembersGive {
            hours,
            ..self.asked
        }
    }

    /// The order that sends the hours left over to doors, or leaves them with the members.
    pub(crate) const fn left_to(&self, doors: bool) -> OrganizerMembersGive {
        OrganizerMembersGive {
            left_over_to_doors: doors,
            ..self.asked
        }
    }

    /// Where the order stands, in one sentence.
    pub(crate) fn standing(&self) -> String {
        let asked = standing_words(self.asked);
        match (self.drafted, self.changeable) {
            (true, true) => {
                format!("In your plan: {asked} It goes with the next act you confirm.")
            }
            (true, false) => format!("Set for the next meeting: {asked}"),
            (false, true) => format!("Now {asked}"),
            (false, false) => {
                format!("Now {asked} Your plan for this turn is set. Take it back to change this.")
            }
        }
    }

    pub(crate) fn left_over_words(&self) -> String {
        format!(
            "Once everybody where they work has been talked with, members have hours left. It was {} last turn.",
            tooltip::counted(self.left_over.into(), "hour", "hours")
        )
    }

    /// What the last turn's hours came to, and which of them hold the county.
    pub(crate) fn gave_words(&self) -> Option<String> {
        let (all, counts) = self.gave?;
        Some(format!(
            "Last turn our members gave {} to talks at work, tasks from our meetings and anti-imperialist strikes. {} of \
             them count for holding Wayne County: those of members who are with the movement.",
            tooltip::counted(all.into(), "hour", "hours"),
            human_numbers::grouped(counts.unsigned_abs())
        ))
    }
}

/// What City PD makes of whoever stands at doors (ADR361 R1.1).
pub(crate) const DOORS: &str = "City PD sees who stands at doors. It lets a member go on while they lead it to people it \
                                hasn't seen, and takes them once their acts of three turns outnumber the new faces. So a \
                                movement that keeps growing is safer than one that stands still.";

fn standing_words(asked: OrganizerMembersGive) -> String {
    let left = if asked.left_over_to_doors {
        "Hours left over go to doors."
    } else {
        "They keep the hours left over."
    };
    format!(
        "each member household gives {} a turn. {left}",
        tooltip::counted(asked.hours.into(), "hour", "hours")
    )
}

const fn stands(hours: &OrganizerMembersHours) -> OrganizerMembersGive {
    OrganizerMembersGive {
        to: None,
        hours: hours.gives,
        left_over_to_doors: hours.left_over_to_doors,
    }
}

/// The order of the draft, where it asks for something else than what stands and the game allows it.
pub(super) fn order(
    client: &OrganizerClient,
    view: &OrganizerView,
) -> Option<OrganizerMembersGive> {
    let hours = view.members_hours.as_ref()?;
    let asked = client.draft.as_ref()?.meeting_members_give?;
    (asked != stands(hours) && asked.hours <= hours.most).then_some(asked)
}

/// What changes at the next meeting: the accepted plan's while one is accepted for the period, the draft's until then.
fn changes(client: &OrganizerClient, view: &OrganizerView) -> Option<OrganizerMembersGive> {
    client.commitment.as_ref().map_or_else(
        || order(client, view),
        |plan| plan.command.meeting.members_give.first().copied(),
    )
}

/// What the plan says of it, for the page where the player looks the plan over.
pub(super) fn plan_line(client: &OrganizerClient) -> Option<String> {
    let asked = changes(client, client.view.as_ref()?)?;
    Some(format!("At the next meeting: {}", standing_words(asked)))
}

fn stops(view: &OrganizerView, hours: &OrganizerMembersHours) -> Vec<Stop> {
    let slices = view.meeting.iter().flat_map(|meeting| &meeting.slices);
    let households: BTreeMap<OrganizationMemberId, u64> = slices
        .map(|slice| (slice.member, slice.households))
        .collect();
    let crews: Vec<(Option<u64>, u64)> = hours
        .crews
        .iter()
        .map(|crew| {
            let households = households.get(&crew.member).copied().unwrap_or(0);
            (crew.stays_at(hours.most), households)
        })
        .collect();
    let sum = |stay: bool, at: u64| -> (u64, u64) {
        let these = crews
            .iter()
            .filter(|(stays, _)| stays.is_some_and(|most| most >= at) == stay);
        these.fold((0, 0), |(crews, all), (_, households)| {
            (crews + 1, all + households)
        })
    };
    (0..=hours.most)
        .map(|at| {
            let (crews, households) = sum(false, at);
            Stop {
                hours: at,
                brings: sum(true, at).1.saturating_mul(at),
                crews,
                households,
            }
        })
        .collect()
}

/// The control as it stands; `None` outside the live period and in a game without the rule.
pub(crate) fn members_hours(
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<MembersHours> {
    let view = strike_fund::live_view(client, session)?;
    let hours = view.members_hours.as_ref()?;
    let changed = changes(client, view);
    let sent = |ordered: Option<bool>| ordered == Some(true);
    Some(MembersHours {
        stops: stops(view, hours),
        asked: changed.unwrap_or_else(|| stands(hours)),
        drafted: changed.is_some(),
        changeable: changeable(client, session),
        program: if sent(view.common_land.as_ref().map(|land| land.ordered)) {
            Some("Your members are on common land. Each household takes on as many hours there as it still comes out ahead with, and nobody leaves over it. What you ask here counts once they're back.")
        } else if sent(view.care.as_ref().map(|care| care.ordered)) {
            Some("Your members look after people who go without care. Each household takes on as many hours there as it still comes out ahead with, and nobody leaves over it. What you ask here counts once they're back.")
        } else {
            None
        },
        left_over: hours.left_over,
        gave: client::holding_page(client, session)
            .and_then(|page| Some((page.all_hours?, page.hours.movement))),
    })
}

/// Whether the next meeting's order can be changed now.
fn changeable(client: &OrganizerClient, session: &ObserverSession) -> bool {
    client.available(session)
        && client.draft.is_some()
        && meeting::notice(client, session).is_some()
}

/// Whether the organizer can ask this of the members now.
pub(super) fn enabled(
    client: &OrganizerClient,
    session: &ObserverSession,
    asked: OrganizerMembersGive,
) -> bool {
    let most = client
        .view
        .as_ref()
        .and_then(|view| view.members_hours.as_ref());
    changeable(client, session)
        && asked.to.is_none()
        && most.is_some_and(|hours| asked.hours <= hours.most)
}

/// Puts it in the draft. The reviewed plan, if any, no longer matches the draft and is cleared.
pub(super) fn perform(
    client: &mut OrganizerClient,
    session: &ObserverSession,
    asked: OrganizerMembersGive,
) -> bool {
    if !enabled(client, session, asked) {
        return false;
    }
    let Some(draft) = &mut client.draft else {
        return false;
    };
    draft.meeting_members_give = Some(asked);
    client.clear_review();
    client.message = plan_line(client).map_or_else(
        || "Your members' hours stay as they are.".to_owned(),
        |line| format!("{line} It goes with the next act you confirm."),
    );
    true
}

/// The action that asks this of the members.
pub(crate) const fn ask(asked: OrganizerMembersGive) -> OrganizerAction {
    OrganizerAction::MembersGive(asked)
}

#[cfg(test)]
#[path = "members_hours_tests.rs"]
pub(crate) mod tests;
