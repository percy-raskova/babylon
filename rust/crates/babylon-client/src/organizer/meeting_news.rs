//! What our last meeting did, as the period's news tells it: whom we invited, who said no, and whether the support we
//! ordered was paid (ADR344 R1, ADR360 R3).
//!
//! Before this, organizing where nobody was ready and support we couldn't pay for both passed in silence.

use super::{organize_sites, OrganizerClient};
use crate::human_numbers;
use babylon_persistence::runtime_session::{MeetingDone, OrganizerView};
use babylon_practice_contract::{OrganizerDetentionAnswerBasis, OrganizerStrikeTerms};

/// The meeting of the view's own period, where the snapshot carries it.
pub(super) fn done(client: &OrganizerClient, period: u64) -> Option<&MeetingDone> {
    client
        .meeting_done
        .as_ref()
        .filter(|done| done.period == period)
}

/// The households our organizer's contact at `workplace` invited: zero where nobody was ready.
pub(super) fn invited_by_contact(done: &MeetingDone, workplace: OrganizerStrikeTerms) -> u64 {
    done.invited
        .iter()
        .find(|row| row.workplace == workplace)
        .map_or(0, |row| row.by_contact)
}

fn households(count: u64) -> String {
    let unit = if count == 1 {
        "household"
    } else {
        "households"
    };
    format!("{} {unit}", human_numbers::grouped(count.into()))
}

fn homes(count: u64) -> String {
    let unit = if count == 1 { "home" } else { "homes" };
    format!("{} {unit}", human_numbers::grouped(count.into()))
}

/// What organizing at a workplace brought: how many we invited, or that nobody was ready and what changes that.
pub(super) fn organized(invited: u64) -> String {
    if invited == 0 {
        return "Nobody was ready to join us, so we invited no one. Agitate first, then organize: agitation makes people ready."
            .into();
    }
    format!(
        "We invited {}, as many as were ready. They answer next period.",
        households(invited)
    )
}

/// The rest of the meeting's news: invitations our members made at their work, those who said no, and support.
pub(super) fn news(done: &MeetingDone, view: &OrganizerView) -> Vec<String> {
    let mut news = Vec::new();
    for row in done.invited.iter().filter(|row| row.by_members > 0) {
        news.push(format!(
            "Our members invited {} at {}. They answer next period.",
            households(row.by_members),
            organize_sites::workplace_name(view, row.workplace)
        ));
    }
    if done.asked_at_home > 0 {
        news.push(format!(
            "Our care program asked {} where nobody is paid to join us. They answer next period.",
            homes(done.asked_at_home)
        ));
    }
    if done.asked_for_care > 0 {
        news.push(format!(
            "Our care program looked after {} with a paid worker, and asked each worker to join us where they work. They \
             answer next period.",
            homes(done.asked_for_care)
        ));
    }
    if done.declined > 0 {
        news.push(format!("{} we invited said no.", households(done.declined)));
    }
    news.extend(done.held.iter().filter_map(|row| {
        let name = row.member.party_name();
        let price = human_numbers::money(row.support_micros);
        match row.basis {
            OrganizerDetentionAnswerBasis::Ordered => Some(format!(
                "We paid {price} of support for {name}, who is free one period sooner."
            )),
            OrganizerDetentionAnswerBasis::FundsShort => Some(format!(
                "We didn't pay support for {name}. It cost {price}, and we didn't have it."
            )),
            OrganizerDetentionAnswerBasis::NotHeld => Some(format!(
                "We paid no support for {name}, who was free by the meeting."
            )),
            OrganizerDetentionAnswerBasis::NoSupport
            | OrganizerDetentionAnswerBasis::NotOrdered => None,
        }
    }));
    news
}
