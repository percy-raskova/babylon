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
    EngagementFaction, EngagementOutcome, EngagementResult, FactionAttackEnd, FactionAttackRecord,
    FactionChance, FactionTarget, OrganizerEngagement, OrganizerFactionCrewNotice,
    OrganizerFactionNotice, OrganizerRefusal, OrganizerStrikeTerms,
};
use std::fmt::Write as _;

/// Who polices a fight that the militia brings: nobody (the Director, 25 December 2026: "Take all three").
const POLICE: &str = "City PD has them on file and stays away.";

fn grouped(count: u64) -> String {
    human_numbers::grouped(u128::from(count))
}

/// What it comes for, as we call it.
const fn ours(target: FactionTarget) -> &'static str {
    match target {
        FactionTarget::Program(OrganizerAidKind::Local) => "our local aid",
        FactionTarget::Program(OrganizerAidKind::Remote) => "the aid we send",
        FactionTarget::Organizer => "our organizer",
        FactionTarget::Sought => "nobody",
    }
}

/// What it comes for in the period ahead.
pub(super) fn coming(view: &OrganizerView) -> Option<FactionTarget> {
    view.faction.as_ref()?.coming
}

/// Whom `engagement` is against in the period ahead: the militia where it comes for us or we go to it.
pub(super) fn who_is_met(view: &OrganizerView, engagement: &OrganizerEngagement) -> &'static str {
    if engagement.seeks_faction || coming(view).is_some() {
        Them::Militia.faced()
    } else {
        Them::State.faced()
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
        FactionTarget::Sought => return None,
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
        FactionTarget::Sought => None,
    }
}

/// Why an act that its last attack closed is refused.
pub(super) const fn refusal_words(value: OrganizerRefusal) -> &'static str {
    match value {
        OrganizerRefusal::OrganizerHurt => "Our organizer is hurt and laid up for a period.",
        OrganizerRefusal::FactionOffTheStreet => {
            "The militia is off the street. We would find nobody."
        }
        _ => "The militia broke this up. People stay away from it for a period.",
    }
}

/// What a win on the street took from it: who left for good, and who sits out. Nothing where it broke up: all of it is
/// gone then.
fn losses(attack: &FactionAttackRecord, broke_up: bool) -> String {
    let mut words = String::new();
    if broke_up {
        return words;
    }
    if attack.left > 0 {
        let _ = write!(
            words,
            " {} left it for good.",
            human_numbers::people(attack.left)
        );
    }
    if attack.out > 0 {
        let are = if attack.out == 1 { "is" } else { "are" };
        let _ = write!(
            words,
            " {} {are} off the street for now.",
            human_numbers::people(attack.out)
        );
    }
    words
}

/// That it broke up, or that one more win breaks it up and by when (ADR507).
fn breaking_up(notice: &OrganizerFactionNotice) -> String {
    if let (Some(_), Some(until)) = (notice.last.filter(|last| last.folded), notice.gone_until) {
        return format!(" THE MILITIA BROKE UP. No other forms before period {until}.");
    }
    notice.close.map_or_else(String::new, |close| {
        format!(
            " It is close to breaking up: beat it once more by period {}, with fewer than {} of its people left, and \
             it does.",
            close.by,
            grouped(close.under)
        )
    })
}

/// How it ended where we went to them (ADR507).
fn sought_news(attack: &FactionAttackRecord, broke_up: bool) -> String {
    let there = human_numbers::people(attack.came);
    match attack.end {
        FactionAttackEnd::FoundNobody => "WE WENT TO THE MILITIA AND FOUND NOBODY.".into(),
        FactionAttackEnd::Held => {
            format!("We went to the militia and met {there}. Neither side won, and it lost nobody.")
        }
        FactionAttackEnd::Beaten => {
            format!(
                "WE BEAT THE MILITIA. We went to it and met {there}.{} It proves nothing about what we provide, because we picked it.",
                losses(attack, broke_up)
            )
        }
        FactionAttackEnd::BrokeUp => {
            format!("THE MILITIA BEAT US. We went to it and met {there}. It lost nobody.")
        }
    }
}

fn attack_news(notice: &OrganizerFactionNotice) -> Option<String> {
    let attack = notice.last?.attack?;
    let broke_up = notice.last.is_some_and(|last| last.folded);
    if attack.target == FactionTarget::Sought {
        return Some(sought_news(&attack, broke_up) + &breaking_up(notice));
    }
    let ours = ours(attack.target);
    let came = human_numbers::people(attack.came);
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
            let lost = losses(&attack, broke_up);
            format!("WE BEAT THE MILITIA. It came for {ours} with {came}.{lost}")
        }
        FactionAttackEnd::BrokeUp => {
            let closed = match attack.target {
                FactionTarget::Program(_) => "People stay away from it for a period.",
                FactionTarget::Organizer => "They are hurt and laid up for a period.",
                FactionTarget::Sought => "",
            };
            format!(
                "THE MILITIA BROKE UP {}. It came with {came}. {closed}",
                match attack.target {
                    FactionTarget::Program(_) | FactionTarget::Sought => ours.to_uppercase(),
                    FactionTarget::Organizer => "OUR ORGANIZER'S WORK".to_owned(),
                }
            )
        }
    };
    let again = notice.back_from.map_or_else(String::new, |period| {
        format!(" It won't come again before period {period}.")
    });
    Some(told + proved + &again + &breaking_up(notice))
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
            let waits = if notice.comes_from_people > 1 {
                format!(
                    " It comes for us once it has {}.",
                    grouped(notice.comes_from_people)
                )
            } else {
                String::new()
            };
            news.push(format!(
                "A MILITIA HAS FORMED. It signs up people who took the settler program's offer.{waits}"
            ));
        }
        if last.turned_back > 0 {
            news.push(format!(
                "The militia turned {} against us, whom we had met at work.",
                human_numbers::people(last.turned_back)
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
        Some(count) => format!("The militia has {} there.", human_numbers::people(count)),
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
    let sought = faction.target == FactionTarget::Sought;
    let mut text = format!(
        "{}: {} from {} {}. {POLICE}",
        if sought {
            "We go to the militia".to_owned()
        } else {
            format!("The militia comes for {}", ours(faction.target))
        },
        human_numbers::people(count),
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
    if sought {
        text.push_str("\nThe county hears that we picked this fight. Winning thins the militia and proves nothing.");
    }
    if let Some(chance) = chance(faction.chance) {
        text.push('\n');
        text.push_str(&chance);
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

/// What a win does to the militia as a whole, where it can do more than thin it.
fn chance(chance: FactionChance) -> Option<String> {
    match chance {
        FactionChance::Thins => None,
        FactionChance::MayBreakUp { under } => Some(format!(
            "The militia is close to breaking up: a win does it if fewer than {} of its people are left.",
            grouped(under)
        )),
        FactionChance::BreaksUp => {
            Some("The militia is close to breaking up: a win does it.".into())
        }
    }
}

/// What we'd find if we went to the militia, for the table that faces the State.
pub(super) fn to_be_found(faction: &EngagementFaction) -> String {
    let count = faction
        .crews
        .iter()
        .fold(0, |sum, crew| u64::saturating_add(sum, crew.people));
    let mut text = format!(
        "Or go to the militia: {} are on the street.",
        human_numbers::people(count)
    );
    if let Some(chance) = chance(faction.chance) {
        text.push(' ');
        text.push_str(&chance);
    }
    text
}

/// What the fight proves: something only where the militia came for a program and the program stood.
pub(super) fn proof_line(result: &EngagementResult, target: FactionTarget) -> &'static str {
    match (result.outcome, target) {
        (EngagementOutcome::Aborted, FactionTarget::Sought) => "We turned back, and nothing was settled.",
        (EngagementOutcome::Blown, FactionTarget::Sought) => {
            "The militia held the street. It lost nobody, and nothing of ours is closed."
        }
        (_, FactionTarget::Sought) => {
            "We held the street. We picked this fight, so it proves nothing about what we provide."
        }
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
