//! What the organizer reads about cadre (ADR503): who is one, who is learning, and what each learner still needs.

use babylon_practice_contract::{
    OrganizerLearnerNotice, OrganizerLearnerTurn, OrganizerMeetingNotice, CADRE_TRAINING_TURNS,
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
