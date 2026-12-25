//! The settler militia as the organizer sees it (ADR481): the warning of what it comes for next, the news of what it
//! did, what we know of it at a workplace, and who sits across the table when it comes.
//!
//! Whatever it does next has stood here for a whole period first: the rules let it carry out only an act the view has
//! already named.
use super::contact::Them;
use super::next_move::{NextMove, Step};
use super::workspace;
use crate::human_numbers;
use babylon_persistence::runtime_session::{OrganizerAidKind, OrganizerChoice, OrganizerView};
use babylon_practice_contract::{
    EngagementFaction, EngagementOutcome, EngagementResult, FactionAttackEnd, FactionTarget,
    OrganizerFactionCrewNotice, OrganizerFactionNotice, OrganizerRefusal, OrganizerStrikeTerms,
};

/// Who polices a fight that the militia brings: nobody (the Director, 25 December 2026: "Take all three").
const POLICE: &str = "City PD has them on file and stays away.";

fn grouped(count: u64) -> String {
    human_numbers::grouped(u128::from(count))
}

fn people(count: u64) -> String {
    let noun = if count == 1 { "person" } else { "people" };
    format!("{} {noun}", grouped(count))
}

/// What it comes for, as we call it.
const fn ours(target: FactionTarget) -> &'static str {
    match target {
        FactionTarget::Program(OrganizerAidKind::Local) => "our local aid",
        FactionTarget::Program(OrganizerAidKind::Remote) => "the aid we send",
        FactionTarget::Organizer => "our organizer",
    }
}

/// What it comes for in the period ahead.
pub(super) fn coming(view: &OrganizerView) -> Option<FactionTarget> {
    view.faction.as_ref()?.coming
}

/// Whom a fight of the period ahead is against.
pub(super) fn who_comes(view: &OrganizerView) -> &'static str {
    if coming(view).is_some() {
        Them::Militia.name()
    } else {
        "City PD"
    }
}

/// The warning the home screen leads with, and the choices it leaves.
pub(super) fn next_move(view: &OrganizerView) -> Option<NextMove> {
    let target = coming(view)?;
    let choices = match target {
        FactionTarget::Program(_) => "Meet them, hold the aid back, or go ahead and risk it.",
        FactionTarget::Organizer => {
            "Meet them, keep to the routine so they find nobody, or go ahead and risk it."
        }
    };
    Some(NextMove {
        words: format!(
            "The militia is coming for {} in period {}. {choices}",
            ours(target),
            view.period.saturating_add(1)
        ),
        step: Some(Step::Meet),
    })
}

/// The refusal of an act that its last attack closed for a period.
pub(super) fn refusal(view: &OrganizerView, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
    match view.faction.as_ref()?.broke_up? {
        FactionTarget::Program(kind) => {
            (workspace::aid_kind(choice) == Some(kind)).then_some(OrganizerRefusal::AidBrokenUp)
        }
        FactionTarget::Organizer => (!matches!(
            choice,
            OrganizerChoice::Hold | OrganizerChoice::PauseStanding
        ))
        .then_some(OrganizerRefusal::OrganizerHurt),
    }
}

/// Why an act that its last attack closed is refused.
pub(super) const fn refusal_words(value: OrganizerRefusal) -> &'static str {
    if matches!(value, OrganizerRefusal::OrganizerHurt) {
        "Our organizer is hurt and laid up for a period."
    } else {
        "The militia broke this up. People stay away from it for a period."
    }
}

fn attack_news(notice: &OrganizerFactionNotice) -> Option<String> {
    let attack = notice.last?.attack?;
    let ours = ours(attack.target);
    let came = people(attack.came);
    let proved = if attack.proved {
        " Our members' households can count on what we provide."
    } else {
        ""
    };
    let told = match attack.end {
        FactionAttackEnd::FoundNobody => {
            format!(
                "THE MILITIA CAME FOR {} AND FOUND NOBODY.",
                ours.to_uppercase()
            )
        }
        FactionAttackEnd::Held => {
            format!("The militia came for {ours} with {came}. We stood our ground, and neither side won.")
        }
        FactionAttackEnd::Beaten => {
            let quit = if attack.left > 0 {
                format!(" {} left it for good.", people(attack.left))
            } else {
                String::new()
            };
            let out = if attack.out > 0 {
                format!(" {} sit out the next period.", people(attack.out))
            } else {
                String::new()
            };
            format!("WE BEAT THE MILITIA. It came for {ours} with {came}.{quit}{out}")
        }
        FactionAttackEnd::BrokeUp => {
            let closed = match attack.target {
                FactionTarget::Program(_) => "People stay away from it for a period.",
                FactionTarget::Organizer => "They are hurt and laid up for a period.",
            };
            format!(
                "THE MILITIA BROKE UP {}. It came with {came}. {closed}",
                match attack.target {
                    FactionTarget::Program(_) => ours.to_uppercase(),
                    FactionTarget::Organizer => "OUR ORGANIZER'S WORK".to_owned(),
                }
            )
        }
    };
    let again = notice.back_from.map_or_else(String::new, |period| {
        format!(" It won't come again before period {period}.")
    });
    Some(told + proved + &again)
}

/// The news of the militia at the close the view is of: what it did, whom of ours it hurt, and what it comes for next.
pub(super) fn news(view: &OrganizerView) -> Vec<String> {
    let Some(notice) = view.faction.as_ref() else {
        return Vec::new();
    };
    let mut news = Vec::new();
    news.extend(attack_news(notice));
    if let Some(next) = next_move(view) {
        news.push(format!("{} {POLICE}", next.words));
    }
    if !notice.hurt.is_empty() {
        let names: Vec<String> = notice
            .hurt
            .iter()
            .map(|member| member.party_name())
            .collect();
        news.push(format!(
            "Hurt by the militia, and out of fights for now: {}.",
            names.join(", ")
        ));
    }
    if let Some(last) = notice.last {
        if last.formed {
            news.push(
                "A MILITIA HAS FORMED. It signs up people who took the settler program's offer."
                    .into(),
            );
        }
        if last.turned_back > 0 {
            news.push(format!(
                "The militia turned {} against us, whom we had met at work.",
                people(last.turned_back)
            ));
        }
    }
    news
}

fn crew_at(
    view: &OrganizerView,
    workplace: OrganizerStrikeTerms,
) -> Option<&OrganizerFactionCrewNotice> {
    let crews = &view.faction.as_ref()?.crews;
    crews.iter().find(|crew| crew.site == workplace.site_id)
}

/// What we know of the militia at a workplace of the county: that it is there, and how many where we have looked.
pub(super) fn line(view: &OrganizerView, workplace: OrganizerStrikeTerms) -> Option<String> {
    Some(match crew_at(view, workplace)?.people {
        Some(count) => format!("The militia has {} there.", people(count)),
        None => "The militia has people there. Investigate to learn how many.".into(),
    })
}

/// Who is across the table: its people and where they come from.
pub(super) fn who_is_there(faction: &EngagementFaction) -> String {
    let count = faction
        .crews
        .iter()
        .fold(0, |sum, crew| u64::saturating_add(sum, crew.people));
    let beside = faction.crews.iter().filter(|crew| crew.beside_ours).count();
    let mut text = format!(
        "The militia comes for {}: {} from {} {}. {POLICE}",
        ours(faction.target),
        people(count),
        faction.crews.len(),
        if faction.crews.len() == 1 {
            "workplace"
        } else {
            "workplaces"
        },
    );
    if beside > 0 {
        text.push_str("\nSome of them work beside our members and know our faces.");
    }
    if matches!(faction.target, FactionTarget::Program(_)) {
        // Found in play: three wins on the street proved nothing, because no card of the hand spoke to the county.
        text.push_str(
            "\nBring Readiness or Supporters, who tell the county what happened. Without them we can beat the militia \
             and still prove nothing.",
        );
    }
    text
}

/// What the fight proves: something only where the militia came for a program and the program stood.
pub(super) fn proof_line(result: &EngagementResult, target: FactionTarget) -> &'static str {
    match (result.outcome, target) {
        (EngagementOutcome::Aborted, _) => "We refused battle, and nobody was there to stop them.",
        (EngagementOutcome::Blown, _) => "The militia held the street: it did what it came for.",
        (_, FactionTarget::Program(_)) if result.came_through() => {
            "The militia failed here and the program stood: this proves what we provide, so our members' households can count on it."
        }
        (_, FactionTarget::Program(_)) => {
            "We held the street, but the county reads it the militia's way: it proves nothing about what we provide."
        }
        (_, FactionTarget::Organizer) => {
            "We held the street. It came for our organizer and not for a program, so it proves nothing about what we provide."
        }
    }
}

#[cfg(test)]
#[path = "militia_tests.rs"]
mod tests;
