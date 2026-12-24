//! Our members at the scale of a workplace (ADR348 R8).
//!
//! A member of the roster is either a household group taken whole, as the organizer's own is,
//! or a slice of a workplace's household group: a handful of its households, each one worker
//! there. The meeting's notice carries both, so a reading that counts our members says how many
//! households the slices hold, and never counts a slice of thirty households as one.
use crate::human_numbers;
use babylon_practice_contract::{OrganizerMeetingNotice, OrganizerStrikeTerms};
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
        "{} on the roster: {} taken whole, and {} in {} of the workplace's groups, one worker each",
        human_numbers::grouped(count),
        plural(whole, "household group", "household groups"),
        plural(slice_households(notice), "household", "households"),
        plural(slices, "slice", "slices"),
    )
}

/// Names each member who is a handful of a workplace's households, how many they are, where they
/// work and since when, in the order they joined. The notice names no member that is a whole
/// group, so the list says nothing of those.
pub(super) fn append_roster(
    text: &mut String,
    notice: &OrganizerMeetingNotice,
    workplace_name: impl Fn(OrganizerStrikeTerms) -> String,
) {
    if notice.slices.is_empty() {
        return;
    }
    let mut rows: Vec<_> = notice.slices.iter().collect();
    rows.sort_by_key(|row| (row.joined_period, row.member));
    text.push_str("\n\nOur people at work");
    for row in rows {
        let workplace = OrganizerStrikeTerms {
            site_id: row.site_id,
            unit_id: row.unit_id,
        };
        let _ = write!(
            text,
            "\n{} · {} at {} · with us since period {}",
            row.member.party_name(),
            plural(u128::from(row.households), "household", "households"),
            workplace_name(workplace),
            row.joined_period
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{members, slice_households};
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
            "4 on the roster: 1 household group taken whole, and 1,259 households in 3 slices \
             of the workplace's groups, one worker each"
        );
        assert_eq!(
            members(&notice(2, &[1])),
            "2 on the roster: 1 household group taken whole, and 1 household in 1 slice of the \
             workplace's groups, one worker each"
        );
    }

    #[test]
    fn the_roster_calls_each_of_our_people_by_name_in_the_order_they_joined() {
        let mut two = notice(3, &[30, 1]);
        two.slices[0].joined_period = 5;
        let name = |_| "Wayne County: Food".to_owned();
        let mut text = String::new();
        super::append_roster(&mut text, &two, name);
        let lines: Vec<_> = text.trim().lines().collect();
        let [first, second] = [&two.slices[1], &two.slices[0]].map(|row| row.member.party_name());
        assert_eq!(lines[0], "Our people at work");
        assert_eq!(
            lines[1],
            format!("{first} · 1 household at Wayne County: Food · with us since period 4")
        );
        assert_eq!(
            lines[2],
            format!("{second} · 30 households at Wayne County: Food · with us since period 5")
        );

        text.clear();
        super::append_roster(&mut text, &notice(1, &[]), name);
        assert_eq!(text, "");
    }
}
