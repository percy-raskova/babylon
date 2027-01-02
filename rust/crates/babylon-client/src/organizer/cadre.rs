//! What the organizer reads about cadre (ADR503): who is one, who is learning, and what each learner still needs; and
//! which cadre work for the organization full time, and what that costs (ADR505).

use crate::human_numbers;
use babylon_practice_contract::{
    OffTheJob, OrganizationMemberId, OrganizerFullTimeNotice, OrganizerFullTimeTurn,
    OrganizerLearnerNotice, OrganizerLearnerTurn, OrganizerMeetingNotice, OrganizerView,
    CADRE_TRAINING_TURNS,
};

/// The label of the control that names a member to learn.
pub(super) const NAME: &str = "Bring up as cadre";

fn counted(count: u64, one: &str) -> String {
    if count == 1 {
        format!("1 {one}")
    } else {
        format!("{count} {one}s")
    }
}

/// How many cadre we have and how many more can learn at once.
pub(super) fn standing(notice: &OrganizerMeetingNotice) -> String {
    let cadre = notice.cadre.len();
    let have = match cadre {
        0 => "We have no cadre yet.".into(),
        1 => "We have 1 cadre.".into(),
        cadre => format!("We have {cadre} cadre."),
    };
    let free = babylon_practice_contract::cadre_places(cadre).saturating_sub(notice.learners.len());
    let room = match free {
        0 => "Everyone who can teach is bringing somebody up.".into(),
        1 => "There is room for 1 more to learn.".into(),
        free => format!("There is room for {free} more to learn."),
    };
    format!("{have} {room}")
}

/// Why a learner is not cadre yet: what is done, what is missing, and what held the last period up.
pub(super) fn missing(row: &OrganizerLearnerNotice) -> Vec<String> {
    let left = row.turns_left();
    let done = format!(
        "{} of {CADRE_TRAINING_TURNS} periods of work done.",
        row.turns
    );
    let needs = match (left, row.struggle) {
        (0, _) => "Needs one strike or street fight to be cadre.".into(),
        (left, None) => format!(
            "Needs {} more, and one strike or street fight.",
            counted(left, "period")
        ),
        (left, Some(fought)) => format!(
            "Needs {} more. The strike or fight of period {fought} counts.",
            counted(left, "period")
        ),
    };
    let held_up = match row.last_turn {
        Some(OrganizerLearnerTurn::Skipped) => {
            Some("The household had no hours last period. Struggle over it and that period counts.")
        }
        Some(OrganizerLearnerTurn::Held) => Some("Held last period, so the year waited."),
        Some(OrganizerLearnerTurn::NoTeacher) => {
            Some("Nobody was free to teach last period, so the year waited.")
        }
        Some(OrganizerLearnerTurn::Worked) | None => None,
    };
    [done, needs]
        .into_iter()
        .chain(held_up.map(str::to_owned))
        .collect()
}

/// The news of the members who became cadre in `period`. None where nobody did.
pub(super) fn news(notice: &OrganizerMeetingNotice, period: u64) -> Option<String> {
    let names: Vec<String> = notice
        .cadre
        .iter()
        .filter(|row| row.since == Some(period))
        .map(|row| row.member.party_name())
        .collect();
    (!names.is_empty()).then(|| {
        format!(
            "{} BECAME CADRE. {} can go to a fight, and each can bring somebody else up.",
            counted(names.len().try_into().unwrap_or(u64::MAX), "member").to_uppercase(),
            names.join(" and ")
        )
    })
}

/// The labels of the control that changes a cadre's job.
const TAKE_OFF: &str = "Take off the job";
const SEND_BACK: &str = "Send back to work";

fn full_time(
    notice: &OrganizerMeetingNotice,
    member: OrganizationMemberId,
) -> Option<&OrganizerFullTimeNotice> {
    notice.full_time.iter().find(|row| row.member == member)
}

/// Whether the cadre works for the organization full time in the period that opens.
pub(super) fn works_full_time(
    notice: &OrganizerMeetingNotice,
    member: OrganizationMemberId,
) -> bool {
    full_time(notice, member).is_some_and(|row| matches!(row.now, Some(OffTheJob::FullTime { .. })))
}

/// The label of the control that changes the cadre's job; none for anyone whose job we can't change now.
pub(super) fn job_control(
    notice: &OrganizerMeetingNotice,
    member: OrganizationMemberId,
) -> Option<&'static str> {
    if works_full_time(notice, member) {
        Some(SEND_BACK)
    } else if notice.can_go_full_time.contains(&member) {
        Some(TAKE_OFF)
    } else {
        None
    }
}

fn earns(view: &OrganizerView, member: OrganizationMemberId) -> Option<(u64, i128)> {
    view.cadre_jobs
        .iter()
        .find(|job| job.member == member)
        .map(|job| (job.hours, job.earns_micros))
}

/// What a cadre's card says of their job and of what we pay them.
pub(super) fn job_lines(
    view: &OrganizerView,
    notice: &OrganizerMeetingNotice,
    member: OrganizationMemberId,
) -> Vec<String> {
    let job = earns(view, member);
    match full_time(notice, member).and_then(|row| row.now) {
        Some(OffTheJob::FullTime { since }) => {
            let first = if since > view.period {
                format!("Works for us full time from period {since}.")
            } else {
                format!("Works for us full time since period {since}.")
            };
            let pay = job
                .map(|(_, earns)| format!("We pay them {} a period.", human_numbers::money(earns)));
            [first].into_iter().chain(pay).collect()
        }
        Some(OffTheJob::Looking { since }) => vec![format!(
            "Looks for work in period {since}, then is on the job again."
        )],
        None => job
            .map(|(hours, earns)| {
                format!(
                    "Full time they'd give us {hours} hours a period, not 2, for {}.",
                    human_numbers::money(earns)
                )
            })
            .into_iter()
            .collect(),
    }
}

/// What our full-time cadre will cost a period beside the money we have, once the changes that `changes` names are made.
/// None where nobody works for us full time.
pub(super) fn upkeep(
    view: &OrganizerView,
    notice: &OrganizerMeetingNotice,
    changes: impl Fn(OrganizationMemberId) -> bool,
) -> Option<String> {
    let paid: Vec<i128> = view
        .cadre_jobs
        .iter()
        .filter(|job| works_full_time(notice, job.member) != changes(job.member))
        .map(|job| job.earns_micros)
        .collect();
    if paid.is_empty() {
        return None;
    }
    let sum = paid
        .iter()
        .fold(0_i128, |sum, keep| sum.saturating_add(*keep));
    let cash = view
        .strike
        .as_ref()
        .and_then(|strike| strike.fund)
        .and_then(|fund| fund.flows)
        .map_or_else(String::new, |flows| {
            format!(" We have {}.", human_numbers::money(flows.cash_micros))
        });
    Some(format!(
        "{} full time will cost us {} a period.{cash}",
        counted(paid.len().try_into().unwrap_or(u64::MAX), "cadre").replace("cadres", "cadre"),
        human_numbers::money(sum)
    ))
}

/// The news of cadre who left the job, ran out of our money or went back to work at the meeting of the period that
/// closed. None where nothing changed.
pub(super) fn job_news(notice: &OrganizerMeetingNotice) -> Option<String> {
    let told: Vec<String> = notice
        .full_time
        .iter()
        .filter_map(|row| {
            let name = row.member.party_name();
            match (row.last.map(|last| last.turn), row.now) {
                (Some(OrganizerFullTimeTurn::MoneyRanOut), _) => Some(format!(
                    "WE COULDN'T PAY {}. They spent the period looking for work and are back on the job. They are still cadre.",
                    name.to_uppercase()
                )),
                (Some(OrganizerFullTimeTurn::NoPlace), None) => Some(format!(
                    "{} LOST THEIR PLACE. Nobody of their group is on the rolls where they worked, so we can't have them full time.",
                    name.to_uppercase()
                )),
                (Some(OrganizerFullTimeTurn::LookedForWork), None) => {
                    Some(format!("{name} found work and is back on the job."))
                }
                (None, Some(OffTheJob::FullTime { .. })) => {
                    Some(format!("{name} is off the job and works for us full time now."))
                }
                _ => None,
            }
        })
        .collect();
    (!told.is_empty()).then(|| told.join(" "))
}

#[cfg(test)]
mod tests {
    use super::missing;
    use babylon_practice_contract::{
        OrganizationMemberId, OrganizerLearnerNotice, OrganizerLearnerTurn,
    };

    fn row(
        turns: u64,
        struggle: Option<u64>,
        last_turn: OrganizerLearnerTurn,
    ) -> OrganizerLearnerNotice {
        OrganizerLearnerNotice {
            member: OrganizationMemberId::from_bytes([1; 32]),
            began: 6,
            turns,
            struggle,
            last_turn: Some(last_turn),
        }
    }

    /// Each reason someone is not cadre yet has its own plain sentence, and a reason that is gone is not named.
    #[test]
    fn a_learner_reads_what_is_still_missing() {
        let said = |turns, struggle, last| missing(&row(turns, struggle, last)).join(" ");
        assert_eq!(
            said(5, None, OrganizerLearnerTurn::Worked),
            "5 of 13 periods of work done. Needs 8 periods more, and one strike or street fight."
        );
        assert_eq!(
            said(12, Some(9), OrganizerLearnerTurn::Worked),
            "12 of 13 periods of work done. Needs 1 period more. The strike or fight of period 9 counts."
        );
        assert_eq!(
            said(13, None, OrganizerLearnerTurn::Worked),
            "13 of 13 periods of work done. Needs one strike or street fight to be cadre."
        );
        assert!(said(3, None, OrganizerLearnerTurn::Skipped).ends_with("that period counts."));
        assert!(said(3, None, OrganizerLearnerTurn::Held).contains("Held last period"));
        assert!(said(3, None, OrganizerLearnerTurn::NoTeacher).contains("Nobody was free to teach"));
    }
}
