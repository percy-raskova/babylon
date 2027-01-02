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
    OrganizationMemberId, OrganizerLeaverNotice, OrganizerMeetingNotice, OrganizerSliceNotice,
    OrganizerStrikeTerms,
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
    households_of(notice, false)
}

/// The homes where nobody is paid that joined through our care program.
fn homes(notice: &OrganizerMeetingNotice) -> u128 {
    households_of(notice, true)
}

fn households_of(notice: &OrganizerMeetingNotice, at_home: bool) -> u128 {
    let rows = notice.slices.iter();
    rows.filter(|row| lives_there(workplace(row)) == at_home)
        .map(|row| u128::from(row.households))
        .sum()
}

/// Where a member lives who has no workplace, as a place reads in the news.
pub(super) const AT_HOME: &str = "home, through our care";

/// Whether a member stands at no workplace and joined where they live (ADR190).
pub(super) fn lives_there(workplace: OrganizerStrikeTerms) -> bool {
    workplace.site_id == [0; 32]
}

/// ", and 12 homes who joined through our care", where there are any.
fn and_homes(notice: &OrganizerMeetingNotice) -> String {
    match homes(notice) {
        0 => String::new(),
        homes => format!(
            ", and {} that joined through our care",
            plural(homes, "home", "homes")
        ),
    }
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
    let at_work = notice.slices.iter();
    let at_work = at_work.filter(|row| !lives_there(workplace(row))).count();
    format!(
        "{} on the roster: {}, and {} who joined at work with {}, one worker each{}",
        human_numbers::grouped(count),
        plural(whole, "whole household group", "whole household groups"),
        plural(
            u128::try_from(at_work).unwrap_or(u128::MAX),
            "member",
            "members"
        ),
        plural(slice_households(notice), "household", "households"),
        and_homes(notice),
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
        "With us: {whole}, and {} who joined at work{}.",
        plural(slice_households(notice), "household", "households"),
        and_homes(notice)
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
fn called(member: OrganizationMemberId, households: u64) -> String {
    let name = member.party_name();
    match households {
        0 | 1 => name,
        households => format!(
            "{name} with {} more",
            human_numbers::grouped(u128::from(households - 1))
        ),
    }
}

/// Everyone in `members`, by name, for a page with room for them.
pub(super) fn all_by_name(
    members: impl Iterator<Item = (OrganizationMemberId, u64)>,
) -> Option<String> {
    let names: Vec<String> = members
        .map(|(member, households)| called(member, households))
        .collect();
    (!names.is_empty()).then(|| listed(&names))
}

/// Names in a sentence: "A", "A and B", "A, B and C".
fn listed(names: &[String]) -> String {
    match names.split_last() {
        Some((last, [])) => last.clone(),
        Some((last, before)) => format!("{} and {last}", before.join(", ")),
        None => String::new(),
    }
}

/// Some households at each workplace, and who they are, in the order they are met.
#[derive(Default)]
struct Places {
    households: u128,
    rows: Vec<(OrganizerStrikeTerms, Vec<String>)>,
}

impl Places {
    fn add(&mut self, place: OrganizerStrikeTerms, member: OrganizationMemberId, households: u64) {
        self.households += u128::from(households);
        let name = called(member, households);
        match self.rows.iter_mut().find(|(known, _)| *known == place) {
            Some((_, names)) => names.push(name),
            None => self.rows.push((place, vec![name])),
        }
    }

    /// How many `did`, and who, by workplace. None where nobody did.
    fn news(
        self,
        did: &str,
        workplace_name: impl Fn(OrganizerStrikeTerms) -> String,
    ) -> Option<String> {
        if self.rows.is_empty() {
            return None;
        }
        let mut news = format!(
            "{} {did}.",
            plural(self.households, "household", "households").to_uppercase()
        );
        for (workplace, mut names) in self.rows {
            let others = names.len().saturating_sub(NAMED);
            names.truncate(NAMED);
            if others > 0 {
                names.push(plural(
                    u128::try_from(others).unwrap_or(u128::MAX),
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
}

/// The news of the households that joined at the meeting of `period`: how many, and who, by
/// workplace in the order the notice lists them. None in a period nobody joined.
pub(super) fn joined_news(
    notice: &OrganizerMeetingNotice,
    period: u64,
    workplace_name: impl Fn(OrganizerStrikeTerms) -> String,
) -> Option<String> {
    let mut places = Places::default();
    for row in &notice.slices {
        if row.joined_period == period {
            places.add(workplace(row), row.member, row.households);
        }
    }
    places.news("JOINED US", workplace_name)
}

/// The news of those who left at the period's meeting, and why where the meeting's receipt shows
/// it: a member leaves once a year of its dues is more than we bring it (PF8), and `ended` says
/// whether the contract we won at its workplace has run out. None in a period nobody left.
pub(super) fn left_news(
    notice: &OrganizerMeetingNotice,
    ended: impl Fn(OrganizerStrikeTerms) -> bool,
    workplace_name: impl Fn(OrganizerStrikeTerms) -> String,
) -> Option<String> {
    let mut places = Places::default();
    let mut groups = Vec::new();
    for row in &notice.left {
        match row.slice {
            Some(slice) => places.add(
                OrganizerStrikeTerms {
                    site_id: slice.site_id,
                    unit_id: slice.unit_id,
                },
                row.member,
                slice.households,
            ),
            None => groups.push(row.member.party_name()),
        }
    }
    let mut told: Vec<String> = places.news("LEFT US", workplace_name).into_iter().collect();
    if !groups.is_empty() {
        told.push(format!(
            "{} LEFT US. {}.",
            plural(
                u128::try_from(groups.len()).unwrap_or(u128::MAX),
                "whole household group",
                "whole household groups"
            )
            .to_uppercase(),
            listed(&groups)
        ));
    }
    if told.is_empty() {
        return None;
    }
    let at_home = |row: &&OrganizerLeaverNotice| row.slice.is_some_and(|slice| slice.is_at_home());
    if notice.left.iter().any(|row| at_home(&row)) {
        told.push("They went short of care and we didn't come.".into());
    }
    let mut at_work = notice.left.iter().filter(|row| !at_home(row)).peekable();
    if at_work.peek().is_some() && at_work.all(|row| row.brought_micros < row.year_of_dues_micros) {
        let run_out = notice.left.iter().any(|row| {
            row.slice.is_some_and(|slice| {
                ended(OrganizerStrikeTerms {
                    site_id: slice.site_id,
                    unit_id: slice.unit_id,
                })
            })
        });
        if run_out {
            told.push("The contract we won there has run out.".into());
        }
        told.push(
            "What we brought them in the last year is less than a year of their dues.".into(),
        );
    }
    Some(told.join(" "))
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
    use super::{brought, by_joining, joined_news, left_news, members, slice_households, strength};
    use babylon_practice_contract::{
        MemberSlice, OrganizationMemberId, OrganizerLeaverNotice, OrganizerMeetingNotice,
        OrganizerSliceNotice,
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
            left: Vec::new(),
            cadre: Vec::new(),
            learners: Vec::new(),
            full_time: Vec::new(),
            can_go_full_time: Vec::new(),
            can_learn: Vec::new(),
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

    /// Five of our six members left the period after a won strike, and the news never said so.
    #[test]
    fn the_news_says_who_left_and_that_we_brought_them_less_than_their_dues() {
        let leaver = |byte: u8, households: Option<u64>, brought_micros| OrganizerLeaverNotice {
            member: OrganizationMemberId::from_bytes([byte; 32]),
            slice: households.map(|households| MemberSlice {
                site_id: [21; 32],
                unit_id: [22; 32],
                households,
                invited_period: 3,
                apart: None,
            }),
            year_of_dues_micros: 500,
            brought_micros,
        };
        let name = |_| "Wayne County: Food".to_owned();
        let mut roster = notice(1, &[]);
        assert_eq!(left_news(&roster, |_| false, name), None);
        roster.left = vec![leaver(1, Some(5), 0), leaver(2, Some(1), 499)];
        let who = |byte: u8| OrganizationMemberId::from_bytes([byte; 32]).party_name();
        assert_eq!(
            left_news(&roster, |_| false, name),
            Some(format!(
                "6 HOUSEHOLDS LEFT US. {} with 4 more and {} at Wayne County: Food. What we brought them in the last year is less than a year of their dues.",
                who(1),
                who(2)
            ))
        );
        assert!(left_news(&roster, |_| true, name)
            .expect("they left")
            .contains(" The contract we won there has run out. What we brought them"));
        // One who left with its dues made good left for another reason, which the notice doesn't say.
        roster.left = vec![leaver(3, None, 500)];
        assert_eq!(
            left_news(&roster, |_| false, name),
            Some(format!("1 WHOLE HOUSEHOLD GROUP LEFT US. {}.", who(3)))
        );
    }
}
