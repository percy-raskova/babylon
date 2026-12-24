//! Our members at the scale of a workplace (ADR348 R8).
//!
//! A member of the roster is either a household group taken whole, as the organizer's own is,
//! or a slice of a workplace's household group: a handful of its households, each one worker
//! there. The meeting's notice carries both, so a reading that counts our members says how many
//! households the slices hold, and never counts a slice of thirty households as one.
use super::strike_sites;
use crate::human_numbers;
use babylon_persistence::runtime_session::{OrganizationLocal, OrganizerView};
use babylon_practice_contract::{
    OrganizerMeetingNotice, OrganizerSliceNotice, OrganizerStrikeTerms,
};
use std::fmt::Write as _;

fn plural(count: u128, one: &str, many: &str) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(count),
        if count == 1 { one } else { many }
    )
}

/// The households the notice's slices hold, summed.
pub(super) fn slice_households(notice: &OrganizerMeetingNotice) -> u128 {
    notice
        .slices
        .iter()
        .map(|row| u128::from(row.households))
        .sum()
}

/// What the line "Members ·" says: the roster's count and, where it holds slices, the groups it
/// holds whole and the households its slices hold.
pub(super) fn members(notice: &OrganizerMeetingNotice) -> String {
    let count = u128::from(notice.member_count);
    if notice.slices.is_empty() {
        return human_numbers::grouped(count);
    }
    let slices = u128::try_from(notice.slices.len()).unwrap_or(u128::MAX);
    let whole = count.saturating_sub(slices);
    format!(
        "{} on the roster: {}, and {} who joined at work with {}, one worker each",
        human_numbers::grouped(count),
        plural(whole, "whole household group", "whole household groups"),
        plural(slices, "member", "members"),
        plural(slice_households(notice), "household", "households"),
    )
}

/// The organization in one sentence, for a board that shows the members at work as cards.
pub(super) fn strength(notice: &OrganizerMeetingNotice) -> String {
    let slices = u128::try_from(notice.slices.len()).unwrap_or(u128::MAX);
    let whole = plural(
        u128::from(notice.member_count).saturating_sub(slices),
        "whole household group",
        "whole household groups",
    );
    if notice.slices.is_empty() {
        return format!("With us: {whole}.");
    }
    format!(
        "With us: {whole}, and {} who joined at work.",
        plural(slice_households(notice), "household", "households")
    )
}

/// The members who are a handful of a workplace's households, in the order they joined.
pub(super) fn by_joining(notice: &OrganizerMeetingNotice) -> Vec<&OrganizerSliceNotice> {
    let mut rows: Vec<_> = notice.slices.iter().collect();
    rows.sort_by_key(|row| (row.joined_period, row.member));
    rows
}

/// Where a member at work is employed.
pub(super) const fn workplace(row: &OrganizerSliceNotice) -> OrganizerStrikeTerms {
    OrganizerStrikeTerms {
        site_id: row.site_id,
        unit_id: row.unit_id,
    }
}

/// How many households came with the one a member is named for, or `None` where none did.
pub(super) fn brought(row: &OrganizerSliceNotice) -> Option<String> {
    let more = row.households.checked_sub(1).filter(|&more| more > 0)?;
    Some(format!(
        "With {}, one worker each.",
        plural(u128::from(more), "more household", "more households")
    ))
}

/// How many of those who joined at one workplace the news calls by name.
const NAMED: usize = 3;

/// Who a member is in the news: the name, and how many households came with it.
fn newcomer(row: &OrganizerSliceNotice) -> String {
    let name = row.member.party_name();
    match row.households {
        0 | 1 => name,
        households => format!(
            "{name} with {} more",
            human_numbers::grouped(u128::from(households - 1))
        ),
    }
}

/// Names in a sentence: "A", "A and B", "A, B and C".
fn listed(names: &[String]) -> String {
    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
        None => String::new(),
    }
}

/// The news of the households that joined at the meeting of `period`: how many, and who, by
/// workplace in the order the notice lists them. None in a period nobody joined.
pub(super) fn joined_news(
    notice: &OrganizerMeetingNotice,
    period: u64,
    workplace_name: impl Fn(OrganizerStrikeTerms) -> String,
) -> Option<String> {
    let mut places: Vec<(OrganizerStrikeTerms, Vec<&OrganizerSliceNotice>)> = Vec::new();
    let mut households = 0_u128;
    for row in notice
        .slices
        .iter()
        .filter(|row| row.joined_period == period)
    {
        households += u128::from(row.households);
        let workplace = workplace(row);
        match places.iter_mut().find(|(place, _)| *place == workplace) {
            Some((_, rows)) => rows.push(row),
            None => places.push((workplace, vec![row])),
        }
    }
    if places.is_empty() {
        return None;
    }
    let mut news = format!(
        "{} JOINED US.",
        plural(households, "household", "households").to_uppercase()
    );
    for (workplace, rows) in places {
        let mut names: Vec<String> = rows.iter().take(NAMED).map(|row| newcomer(row)).collect();
        if rows.len() > NAMED {
            names.push(plural(
                u128::try_from(rows.len() - NAMED).unwrap_or(u128::MAX),
                "other",
                "others",
            ));
        }
        let _ = write!(
            news,
            " {} at {}.",
            listed(&names),
            workplace_name(workplace)
        );
    }
    Some(news)
}

/// What the line "Locals ·" says: the locals the organization holds, each by its workplace with the members who
/// worked there as the period opened (ADR423).
pub(super) fn locals(view: &OrganizerView, locals: &[OrganizationLocal]) -> String {
    if locals.is_empty() {
        return "Locals · none yet. One stands at a workplace once three members work there".into();
    }
    let mut text = format!("Locals · {}", locals.len());
    for local in locals {
        let _ = write!(
            text,
            "\n- {} · {}",
            strike_sites::place(view, local.workplace),
            plural(local.members.into(), "member", "members")
        );
    }
    text
}

/// What the line "Coalition ·" says: the partners that stand in one group with the organization while their agreements
/// hold (ADR423).
pub(super) fn coalition(view: &OrganizerView, allies: &[u64]) -> String {
    if allies.is_empty() {
        return "Coalition · none. A partner stands with us while its agreement holds".into();
    }
    let names: Vec<_> = allies
        .iter()
        .map(|ally| super::presentation::partner(view, *ally))
        .collect();
    format!("Coalition · with {}", names.join(" and "))
}

#[cfg(test)]
mod tests {
    use super::{brought, by_joining, joined_news, members, slice_households, strength};
    use babylon_practice_contract::{
        OrganizationMemberId, OrganizerMeetingNotice, OrganizerSliceNotice,
    };

    fn notice(member_count: u32, slices: &[u64]) -> OrganizerMeetingNotice {
        OrganizerMeetingNotice {
            items: Vec::new(),
            struggle_hours_per_item: 2,
            hours_available: 16,
            slides: Vec::new(),
            split_threshold: 3,
            member_count,
            detentions: Vec::new(),
            cold: Vec::new(),
            slices: slices
                .iter()
                .zip(1_u8..)
                .map(|(&households, byte)| OrganizerSliceNotice {
                    member: OrganizationMemberId::from_bytes([byte; 32]),
                    household: [0xa1; 32],
                    site_id: [21; 32],
                    unit_id: [22; 32],
                    households,
                    joined_period: 4,
                })
                .collect(),
        }
    }

    #[test]
    fn a_roster_of_whole_groups_is_counted_as_before() {
        assert_eq!(members(&notice(4, &[])), "4");
    }

    #[test]
    fn a_roster_with_slices_counts_their_households() {
        let three = notice(4, &[2, 1_250, 7]);
        assert_eq!(slice_households(&three), 1_259);
        assert_eq!(
            members(&three),
            "4 on the roster: 1 whole household group, and 3 members who joined at work with 1,259 households, one worker each"
        );
        assert_eq!(
            members(&notice(2, &[1])),
            "2 on the roster: 1 whole household group, and 1 member who joined at work with 1 household, one worker each"
        );
    }

    #[test]
    fn a_board_says_our_strength_in_one_sentence_and_lists_members_as_they_joined() {
        assert_eq!(
            strength(&notice(1, &[])),
            "With us: 1 whole household group."
        );
        let mut two = notice(3, &[2, 1]);
        assert_eq!(
            strength(&two),
            "With us: 1 whole household group, and 3 households who joined at work."
        );
        two.slices[0].joined_period = 5;
        let rows = by_joining(&two);
        assert_eq!(rows, [&two.slices[1], &two.slices[0]]);
        assert_eq!(brought(rows[0]), None);
        assert_eq!(
            brought(rows[1]).as_deref(),
            Some("With 1 more household, one worker each.")
        );
    }

    #[test]
    fn the_news_says_who_joined_at_this_meeting_and_nobody_else() {
        let mut roster = notice(5, &[30, 1, 1, 1, 2]);
        roster.slices[4].joined_period = 3;
        let name = |_| "Wayne County: Food".to_owned();
        let who = |index: usize| roster.slices[index].member.party_name();
        assert_eq!(
            joined_news(&roster, 4, name),
            Some(format!(
                "33 HOUSEHOLDS JOINED US. {} with 29 more, {}, {} and 1 other at Wayne County: Food.",
                who(0),
                who(1),
                who(2)
            ))
        );
        assert_eq!(
            joined_news(&roster, 3, name),
            Some(format!(
                "2 HOUSEHOLDS JOINED US. {} with 1 more at Wayne County: Food.",
                who(4)
            ))
        );
        assert_eq!(joined_news(&roster, 5, name), None);
    }
}
