//! A newcomer who does only what the home screen's plan says, and nothing else: no hearing, no meeting's answers.
//!
//! The order is the client's own (`organizer/next_move.rs`), read off the same view: a call that stands sends the
//! newcomer to look into the next workplace; then the line that opens agitation; where we can call and know of no strike
//! that wins, a workplace to look into; agitation itself; the line that opens the call; the workplace to organize at;
//! and the call that wins the most there. Beside it the home screen says whose tenants to meet:
//! `BABYLON_PLAYTHROUGH_POLICY=plan-tenants` does that instead, and calls the rent strike once the plan says the
//! committee is large enough.
use std::cmp::Ordering;

use babylon_practice_contract::{
    OrganizerChoice, OrganizerInquiry, OrganizerRentStrikeEnd, OrganizerStrikeForecast,
    OrganizerStrikeTerms, OrganizerTenantActKind, OrganizerView, PracticeId, PracticeTargetTag,
    TreeKind,
};

use super::wayne_playthrough_tests as playthrough;

/// The policy of the headline, and the policy of the line beside it.
pub(super) const HEADLINE: &str = "plan";
pub(super) const BESIDE: &str = "plan-tenants";

pub(super) fn plays(policy: &str) -> bool {
    matches!(policy, HEADLINE | BESIDE)
}

type Pick = (OrganizerChoice, &'static str);

/// The most an ask wins at a workplace.
fn most_won(row: &OrganizerStrikeForecast) -> Option<u16> {
    row.asks
        .iter()
        .filter(|ask| ask.wins_after.is_some())
        .map(|ask| ask.asked_steps)
        .max()
}

fn investigated(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> bool {
    view.investigated_workplaces
        .iter()
        .any(|row| row.workplace == workplace)
}

/// The employer that takes the most for each dollar of wages first, and one whose books show no wages last.
fn takes_the_most(
    view: &OrganizerView,
    a: OrganizerStrikeTerms,
    b: OrganizerStrikeTerms,
) -> Ordering {
    let books = |workplace| {
        playthrough::forecast_row(view, workplace)
            .filter(|row| row.strikers_pay_micros > 0)
            .map(|row| (row.lost_usual_profit_micros, row.strikers_pay_micros))
    };
    match (books(a), books(b)) {
        (Some((profit, pay)), Some((other_profit, other_pay))) => other_profit
            .saturating_mul(pay)
            .cmp(&profit.saturating_mul(other_pay)),
        (one, other) => other.is_some().cmp(&one.is_some()),
    }
}

/// The workplace the plan names to investigate.
fn first_to_investigate(view: &OrganizerView) -> Option<OrganizerChoice> {
    view.county_workplaces
        .iter()
        .map(|row| row.workplace)
        .filter(|workplace| !investigated(view, *workplace))
        .min_by(|a, b| takes_the_most(view, *a, *b))
        .map(|workplace| OrganizerChoice::Inquiry(OrganizerInquiry::Workplace(workplace)))
}

/// The workplace the plan names to organize at: investigated, and won by the largest ask.
fn known_win(view: &OrganizerView) -> Option<OrganizerStrikeTerms> {
    view.county_forecast
        .iter()
        .filter(|row| {
            investigated(view, row.workplace) && !playthrough::already_won(view, row.workplace)
        })
        .filter_map(|row| Some((most_won(row)?, row.workplace)))
        .max_by_key(|(steps, _)| *steps)
        .map(|(_, workplace)| workplace)
}

/// The line's next node, by its slug.
fn next_of(line: [&str; 3], view: &OrganizerView) -> Option<OrganizerChoice> {
    let held = &view.doctrine.as_ref()?.held;
    let next = line
        .iter()
        .find(|slug| !held.iter().any(|row| row.node.as_str() == **slug))?;
    let catalog = babylon_practice_contract::doctrine_tree_catalog();
    let node = catalog.nodes().find(|node| node.id.as_str() == *next)?;
    Some(OrganizerChoice::DeclareDoctrine {
        node: node.id.identity(TreeKind::Doctrine),
    })
}

/// The rent strike the plan says we can call, or the tenants it says to meet beside the next move.
fn tenants(view: &OrganizerView, meets: bool) -> Option<Pick> {
    if view.landlords.iter().any(|row| row.striking > 0) {
        return None;
    }
    let newly_met = |landlord: u64| {
        view.receipts
            .iter()
            .rev()
            .find_map(|receipt| {
                babylon_practice_contract::tenant_act(receipt.choice)
                    .filter(|act| act.landlord == landlord)
            })
            .is_some_and(|act| act.kind == OrganizerTenantActKind::Met)
    };
    let one = |landlord: u64| {
        view.county_landlords
            .iter()
            .any(|row| row.landlord == landlord && !row.many)
    };
    if let Some(row) = view.landlords.iter().find(|row| {
        one(row.landlord)
            && row.organized > 0
            && newly_met(row.landlord)
            && row
                .homes_to_win
                .is_some_and(|needed| row.organized >= needed)
    }) {
        let landlord = row.landlord;
        return Some((
            OrganizerChoice::CallRentStrike { landlord },
            "plan: the committee is large enough, call the rent strike",
        ));
    }
    if !meets {
        return None;
    }
    view.landlords
        .iter()
        .filter_map(|row| Some((row, row.homes_to_win?)))
        .filter(|(row, needed)| one(row.landlord) && row.organized < *needed)
        .min_by_key(|(row, needed)| (needed - row.organized, row.landlord))
        .map(|(row, _)| {
            let landlord = row.landlord;
            (
                OrganizerChoice::MeetTenants { landlord },
                "beside the plan: meet the tenants it names",
            )
        })
}

/// The call the newcomer reads off Where to strike: the most that wins at any place it may call and people are ready
/// to ask for.
fn call(view: &OrganizerView, ready: u16) -> Option<OrganizerChoice> {
    view.strike_forecast
        .iter()
        .filter(|row| !playthrough::already_won(view, row.workplace))
        .flat_map(|row| row.asks.iter().map(move |ask| (row.workplace, ask)))
        .filter(|(_, ask)| ask.wins_after.is_some() && ask.asked_steps <= ready)
        .max_by_key(|(_, ask)| ask.asked_steps)
        .map(|(workplace, ask)| OrganizerChoice::CallStrike {
            asked_steps: ask.asked_steps,
            workplace: view
                .other_strike_workplaces
                .contains(&workplace)
                .then_some(workplace),
        })
}

/// What the plan says to do this period, or nothing where it names no act.
pub(super) fn pick(policy: &str, line: [&str; 3], view: &OrganizerView) -> Option<Pick> {
    if view.period > 0 {
        if let Some(pick) = tenants(view, policy == BESIDE) {
            return Some(pick);
        }
    }
    headline(line, view)
}

fn headline(line: [&str; 3], view: &OrganizerView) -> Option<Pick> {
    let notice = view.doctrine.as_ref()?;
    let agitation = view.agitation?;
    let agitate = OrganizerChoice::Agitate {
        site: agitation.workplace_cell,
    };
    if view.strike.as_ref()?.call.is_some() {
        return Some((
            first_to_investigate(view)?,
            "plan: our call stands, look into the next workplace",
        ));
    }
    if !notice.opens(PracticeId::Agitate, PracticeTargetTag::SocialClass) {
        return Some((
            next_of(line, view)?,
            "plan: take up a line that opens agitation",
        ));
    }
    let calls = notice.opens(PracticeId::Strike, PracticeTargetTag::LaborProcess);
    let wins = view
        .strike_forecast
        .iter()
        .any(|row| !playthrough::already_won(view, row.workplace) && most_won(row).is_some());
    let none_wins = !view.strike_forecast.is_empty() && !wins;
    if calls && none_wins && known_win(view).is_none() {
        if let Some(look) = first_to_investigate(view) {
            return Some((
                look,
                "plan: no strike we know of wins, look into the first named",
            ));
        }
    }
    if agitation.workplace_readiness_after_fade == 0 {
        return Some((agitate, "plan: people aren't ready, agitate"));
    }
    if !calls {
        return Some((
            next_of(line, view)?,
            "plan: take up a line that opens the call",
        ));
    }
    if none_wins && !view.county_workplaces.is_empty() {
        // With every workplace looked into and none that wins, the plan says to look again later and names no act.
        let workplace = known_win(view)?;
        return Some((
            OrganizerChoice::OrganizeAt { workplace },
            "plan: a strike would win there, organize there",
        ));
    }
    let ready = u16::try_from(agitation.workplace_readiness_after_fade).unwrap_or(u16::MAX);
    Some(call(view, ready).map_or(
        (
            agitate,
            "plan: a strike would win if people were ready for more, agitate",
        ),
        |choice| {
            (
                choice,
                "plan: we can call a strike, call the most that wins",
            )
        },
    ))
}

/// The wins the last close showed: workplaces with a contract of ours, and landlords that gave way.
pub(super) fn wins(view: &OrganizerView) -> (usize, usize) {
    (
        view.won_contracts.len(),
        view.landlords
            .iter()
            .filter(|row| row.strike_end == Some(OrganizerRentStrikeEnd::Won))
            .count(),
    )
}

/// Each workplace where a call may be made, and one we looked into, with what its largest winning ask, or its largest
/// ask, costs the employer and what the employer can take: the margin that a win stands on.
pub(super) fn margins(view: &OrganizerView) -> Vec<String> {
    view.strike_forecast
        .iter()
        .chain(
            view.county_forecast
                .iter()
                .filter(|row| investigated(view, row.workplace)),
        )
        .flat_map(|row| {
            let told = most_won(row).or_else(|| row.asks.iter().map(|ask| ask.asked_steps).max());
            row.asks
                .iter()
                .filter(move |ask| Some(ask.asked_steps) == told)
                .map(move |ask| {
                    format!(
                        "{} ask {}: costs {} against {}, wins after {:?}",
                        playthrough::short(&row.workplace.site_id),
                        ask.asked_steps,
                        ask.periods
                            .iter()
                            .map(|period| period.count_micros)
                            .max()
                            .unwrap_or(0)
                            / 1_000_000,
                        ask.year_of_ask_micros / 1_000_000,
                        ask.wins_after
                    )
                })
        })
        .collect()
}
