//! The organizing demand (ADR363 R1, the Director's ruling of 2026-12-15): what the organization is organizing
//! for at a workplace of its county, as Where to organize states it under each workplace, and what the members
//! there do about it (R2). The words read only the committed organizer view.
use super::{membership, pay_cuts, strike_sites};
use crate::human_numbers;
use babylon_persistence::runtime_session::{OrganizerChoice, OrganizerView};
use babylon_practice_contract::{
    OrganizationContract, OrganizerStrikeCall, OrganizerStrikeTerms, ORGANIZING_DEMAND_STEPS,
};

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

/// How many periods ahead the home screen says that a crew is about to leave.
///
/// Designed (Amendment AO): three. (1) Gameplay: the organizer makes one contact a period, so three are enough to go back
/// and still finish what the plan holds, and the warning isn't there all year. (2) Realism: people say that they are
/// thinking of leaving some weeks before they do. (3) Effort to principle: no source says how long before.
const WARNS_AHEAD: u64 = 3;

/// A crew of ours whose dues will have brought it nothing (PF8, ADR363 R1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct RunsOut {
    pub(super) words: String,
    /// Whether only the period ahead is left to go back in.
    pub(super) last_chance: bool,
}

/// The crew that leaves next unless the organizer goes back to its workplace: its members weigh a year of dues against the
/// raise we organize for there, which counts for a year after our last contact. None where a raise is won or a strike
/// stands there, since those count instead, or where `planned` goes back there already.
pub(super) fn runs_out(view: &OrganizerView, planned: OrganizerChoice) -> Option<RunsOut> {
    let notice = view.meeting.as_ref()?;
    let next = view.period.checked_add(1)?;
    view.organizing_demands
        .iter()
        .filter(|demand| (next..next + WARNS_AHEAD).contains(&last_period(demand.period)))
        .filter(|demand| {
            let at = demand.workplace;
            let won = |contract: &_| OrganizationContract::workplace(contract) == at;
            let struck = |call: OrganizerStrikeCall| {
                call.workplace
                    .map_or_else(|| pay_cuts::is_own(view, at), |there| there == at)
            };
            planned != OrganizerChoice::OrganizeAt { workplace: at }
                && !view.won_contracts.iter().any(won)
                && !strike_sites::standing_calls(view).any(struck)
        })
        .filter_map(|demand| {
            let crew: Vec<_> = notice
                .slices
                .iter()
                .filter(|row| membership::workplace(row) == demand.workplace)
                // The organization keeps its cadre whatever their dues brought them (ADR503 R7).
                .filter(|row| !notice.cadre.iter().any(|cadre| cadre.member == row.member))
                .collect();
            let households: u128 = crew.iter().map(|row| u128::from(row.households)).sum();
            (households > 0).then_some((last_period(demand.period), demand, crew, households))
        })
        .min_by_key(|(last, demand, ..)| (*last, demand.workplace.site_id, demand.workplace.unit_id))
        .map(|(last, demand, crew, households)| {
            let (who, leave) = match households {
                1 => ("Our one member".to_owned(), "leaves"),
                2 => ("Both our members".to_owned(), "leave"),
                all => (format!("All {} of our members", human_numbers::grouped(all)), "leave"),
            };
            let learning = notice
                .learners
                .iter()
                .any(|learner| crew.iter().any(|row| row.member == learner.member));
            let learner = if learning {
                " One of them is learning to be cadre."
            } else {
                ""
            };
            let when = if last == next {
                "this period is the last to go back in".to_owned()
            } else {
                format!("go back by period {last}")
            };
            RunsOut {
                words: format!(
                    "{who} at {} {leave} in period {} unless we go back to talk there: {when}. We were last there in period {}, and we haven't won them anything yet.{learner}",
                    strike_sites::workplace_name(view, Some(demand.workplace)),
                    last.saturating_add(1),
                    demand.period,
                ),
                last_chance: last == next,
            }
        })
}
