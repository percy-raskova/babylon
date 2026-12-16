//! Our members at the scale of a workplace (ADR348 R8).
//!
//! A member of the roster is either a household group taken whole, as the organizer's own is,
//! or a slice of a workplace's household group: a handful of its households, each one worker
//! there. The meeting's notice carries both, so a reading that counts our members says how many
//! households the slices hold, and never counts a slice of thirty households as one.
use crate::human_numbers;
use babylon_practice_contract::OrganizerMeetingNotice;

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
}
