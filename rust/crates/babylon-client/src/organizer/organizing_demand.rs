//! The organizing demand (ADR363 R1, the Director's ruling of 2026-12-15): what the organization is organizing
//! for at a workplace of its county, as Where to organize states it under each workplace, and what the members
//! there do about it (R2). The words read only the committed organizer view.
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{OrganizerStrikeTerms, ORGANIZING_DEMAND_STEPS};

/// What members do at their own workplace, as the reading states it under the list (R2).
pub(super) const MEMBERS: &str = "Our members there give contact hours at their own workplace each period: their contacts reach more of the people they work beside, who weigh joining as any invited household does. The contacts are made in the open, so City PD may record them as one public act a period.";

/// The last period whose meeting weighs a demand the contact of `period` declared: the thirteenth after it (R1.3).
fn last_period(period: u64) -> u64 {
    period.saturating_add(babylon_kernel::clock::TICKS_PER_YEAR)
}

/// The demand that counts at `workplace` now, in one sentence, for its card.
pub(super) fn card_line(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> Option<String> {
    view.organizing_demands
        .iter()
        .any(|row| row.workplace == workplace && view.period <= last_period(row.period))
        .then(|| {
            format!(
                "We're asking for {} more pay there.",
                super::presentation::asked_percent(ORGANIZING_DEMAND_STEPS)
            )
        })
}

/// The line that says where our demand stands at `workplace`: what it asks, the contact that declared it and
/// the last period it counts, or what would declare one.
pub(super) fn line(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> String {
    let demand = view
        .organizing_demands
        .iter()
        .find(|row| row.workplace == workplace);
    match demand {
        Some(row) if view.period <= last_period(row.period) => format!(
            "Our demand there · a rise of {} for those who join, since our contact of period {}. It counts in a household's weighing of joining through period {}, or until we put a call there; a new contact there renews it.",
            super::strike_sites::ask_words(ORGANIZING_DEMAND_STEPS)
                .trim_start_matches("Ask "),
            row.period,
            last_period(row.period)
        ),
        Some(row) => format!(
            "Our demand there · none now: the one our contact of period {} declared counted through period {}. A contact there declares it again.",
            row.period,
            last_period(row.period)
        ),
        None if view
            .investigated_workplaces
            .iter()
            .any(|row| row.workplace == workplace && row.period < view.period) =>
        {
            "Our demand there · none yet. A contact there declares one: a rise of one step for those who join.".into()
        }
        None => "Our demand there · none. A contact declares one only at a workplace we have investigated in an earlier period.".into(),
    }
}
