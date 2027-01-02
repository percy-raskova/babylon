//! When the home screen says to look after people (D261231-the-home-screen-says-when-people-go-short-of-care).
//!
//! People who go short of care join whoever looks after them, and the homes that joined that way leave again when they
//! are let down. The home screen says so where people went short and our members have hours that nobody at work needs, or
//! where homes that joined would leave us. It also says what taking the members away from care would cost.
use crate::human_numbers;
use babylon_persistence::runtime_session::{
    HoldingPage, OrganizerChoice, OrganizerView, ShortOfCare,
};
use babylon_practice_contract::{OrganizerMemberHours, OrganizerMembersHours};

/// The order the hint makes.
pub(super) const GO: OrganizerChoice = OrganizerChoice::SendMembers {
    to: OrganizerMemberHours::Care,
};

/// The days of a period.
const DAYS: u64 = 28;

fn counted(count: u64, one: &str, many: &str) -> String {
    let noun = if count == 1 { one } else { many };
    format!("{} {noun}", human_numbers::grouped(count.into()))
}

/// What the homes that joined through care do where as much is short again and nobody comes: nothing to say where none
/// joined or none would leave.
fn would_leave(short: &ShortOfCare) -> Option<String> {
    (short.homes > 0 && short.homes_let_down > 0).then(|| {
        let homes = counted(short.homes, "home", "homes");
        let leave = human_numbers::grouped(short.homes_let_down.into());
        format!("about {leave} of the {homes} that joined us through it leave.")
    })
}

/// Whether sending everybody to care is worth it where `homes` member households have `hours` left: at least half of what
/// they give, and an hour a day for somebody. While work still needs most of them the movement grows faster there, and an
/// hour or two left of a small crew is only what didn't reach one more household.
fn most_are_free(hours: &OrganizerMembersHours, homes: u64) -> bool {
    hours.left_over >= DAYS
        && hours.left_over.saturating_mul(2) >= hours.gives.saturating_mul(homes)
}

/// The hint, for the plan picked now. None before a period has closed, where our members have no care program, and where
/// there is nothing to do about it: they give care already and stay there, or they have no hours to spare.
pub(super) fn of(
    view: &OrganizerView,
    page: Option<&HoldingPage>,
    planned: OrganizerChoice,
) -> Option<String> {
    let care = view.care.filter(|care| care.members)?;
    let short = page
        .filter(|page| page.period == view.period)?
        .short_of_care?;
    let takes_them_away = match planned {
        OrganizerChoice::SendMembers { to } => to != OrganizerMemberHours::Care,
        OrganizerChoice::SendToPrison { .. } => true,
        _ => false,
    };
    if care.ordered {
        return takes_them_away
            .then(|| match would_leave(&short) {
                Some(leave) => format!("The plan picked takes our members away from care. If people go as short of it again, {leave}"),
                None if short.homes > 0 => format!(
                    "The plan picked takes our members away from care. The {} that joined us through it stay only while nobody goes short of it.",
                    counted(short.homes, "home", "homes")
                ),
                None => String::new(),
            })
            .filter(|words| !words.is_empty());
    }
    if planned == GO || short.unmet < DAYS {
        return None;
    }
    let slices = view.meeting.iter().flat_map(|meeting| &meeting.slices);
    let members: u64 = slices.map(|slice| slice.households).sum();
    let spare = view
        .members_hours
        .as_ref()
        .filter(|hours| most_are_free(hours, members))
        .map_or(0, |hours| hours.left_over);
    let leave = would_leave(&short);
    if spare == 0 && leave.is_none() {
        return None;
    }
    let people = counted(short.unmet / DAYS, "person", "people");
    let send = if spare > 0 {
        format!(
            "Our members have {} that nobody at work needs. Send them to look after people: it proves us to whoever they carry, and they can join us.",
            counted(spare, "hour", "hours")
        )
    } else {
        "Send our members to look after them.".to_owned()
    };
    let leave = leave.map_or_else(String::new, |leave| {
        format!(" If nobody comes and as many go short again, {leave}")
    });
    Some(format!(
        "{people} here went without care this period. {send}{leave}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organizer::tests;
    use babylon_persistence::runtime_session::HoldingCount;
    use babylon_practice_contract::OrganizerCare;

    /// The hint where `people` go short, members have `spare` hours left and `leave` of 13,000 homes would leave.
    fn told(
        ordered: bool,
        people: u64,
        spare: u64,
        leave: u64,
        planned: OrganizerChoice,
    ) -> Option<String> {
        let mut view = tests::ready().0.view.expect("a view");
        view.care = Some(OrganizerCare {
            ordered,
            hours: 0,
            members: true,
        });
        view.members_hours = Some(OrganizerMembersHours {
            gives: 3,
            most: 3,
            left_over: spare,
            left_over_to_doors: false,
            crews: Vec::new(),
        });
        let none = HoldingCount {
            order: 0,
            movement: 0,
        };
        let page = HoldingPage {
            period: view.period,
            county: "26163".into(),
            hours: none,
            all_hours: None,
            food: None,
            care: None,
            short_of_care: Some(ShortOfCare {
                unmet: people * DAYS,
                given: 0,
                homes: 13_000,
                homes_let_down: leave,
            }),
            money: None,
        };
        of(&view, Some(&page), planned)
    }

    #[test]
    fn it_leads_to_care_only_where_people_go_short_and_somebody_can_come_or_would_be_let_down() {
        let hold = OrganizerChoice::Hold;
        let words = told(false, 40_052, 46_224, 1_200, hold).expect("a hint");
        assert_eq!(
            words,
            "40,052 people here went without care this period. Our members have 46,224 hours that nobody at work needs. \
             Send them to look after people: it proves us to whoever they carry, and they can join us. If nobody comes and \
             as many go short again, about 1,200 of the 13,000 homes that joined us through it leave."
        );
        assert_eq!(told(false, 0, 46_224, 0, hold), None, "nobody goes short");
        assert_eq!(
            told(false, 40_052, 0, 0, hold),
            None,
            "everybody is busy at work"
        );
        let homes_first = told(false, 40_052, 0, 1, hold).expect("homes would leave");
        assert!(
            homes_first.contains("about 1 of the 13,000 homes"),
            "{homes_first}"
        );
        assert_eq!(
            told(false, 40_052, 46_224, 1_200, GO),
            None,
            "the plan sends them"
        );
    }

    #[test]
    fn members_go_once_work_needs_less_than_half_of_their_hours() {
        let free = |gives, left_over, homes| {
            let hours = OrganizerMembersHours {
                gives,
                most: 3,
                left_over,
                left_over_to_doors: false,
                crews: Vec::new(),
            };
            most_are_free(&hours, homes)
        };
        assert!(free(2, 6_263, 6_263), "half of 12,526 hours");
        assert!(!free(2, 6_262, 6_263), "work needs most of them");
        assert!(!free(1, 1, 1), "an hour that reached nobody");
        assert!(free(1, 28, 28), "an hour a day for one person");
    }

    #[test]
    fn it_warns_before_a_plan_takes_the_members_away_from_care() {
        let away = OrganizerChoice::SendMembers {
            to: OrganizerMemberHours::Workplaces,
        };
        assert_eq!(told(true, 40_052, 0, 1_200, OrganizerChoice::Hold), None);
        assert_eq!(
            told(true, 40_052, 0, 1_200, away).as_deref(),
            Some(
                "The plan picked takes our members away from care. If people go as short of it again, about 1,200 of the \
                 13,000 homes that joined us through it leave."
            )
        );
        assert_eq!(
            told(true, 0, 0, 0, away).as_deref(),
            Some(
                "The plan picked takes our members away from care. The 13,000 homes that joined us through it stay only \
                 while nobody goes short of it."
            )
        );
    }
}
