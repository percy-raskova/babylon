//! What the wiki takes from the organizer's view: what the view holds of a live subject, as an
//! owned snapshot for the page request (ADR354).
//!
//! A wiki card is a pure function of its request and reads no resource. The page asks this
//! module once for what the organization's view of the committed period holds of its subject,
//! and carries the answer in the request. The facts are the ones the organizer's tooltips and
//! readings show: what the organization knows. Nothing here reads City PD's file, the State's
//! holding, or a forecast of a workplace where the organization may not call.

use babylon_persistence::runtime_session::{CityPdEncounter, OrganizerView};
use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};

use super::{detention, doctrine, presentation, strike_sites, workspace, OrganizerClient};
use crate::observer::ObserverSession;
use crate::wiki::card::{
    AgencyFacts, AgencyVisit, AskForecast, MethodUse, OrganizerKnowledge, StoppageFacts,
    StoppageForecast,
};

/// The visits the view discloses, in the order the client holds them.
fn visits<'a>(
    client: &'a OrganizerClient,
    view: &'a OrganizerView,
) -> impl Iterator<Item = &'a CityPdEncounter> {
    client.city_pd_encounters.iter().filter(move |encounter| {
        workspace::disclosed_encounter(client, view, encounter)
            && encounter.resolve_period <= view.period
    })
}

/// What the client's organizer view of `period` holds of `subject`.
///
/// Only an agency and a stoppage are asked for. Nothing grants the organization a class
/// reading yet, and a retained kind reads the Archive.
pub(crate) fn known(
    client: &OrganizerClient,
    session: &ObserverSession,
    subject: &ArchivePageRef,
    period: u64,
) -> OrganizerKnowledge {
    match subject.kind() {
        ArchiveSubjectKind::Agency | ArchiveSubjectKind::Stoppage => {}
        ArchiveSubjectKind::Class
        | ArchiveSubjectKind::County
        | ArchiveSubjectKind::Organization
        | ArchiveSubjectKind::Place
        | ArchiveSubjectKind::Workplace => return OrganizerKnowledge::NotAsked,
    }
    let Some(view) = client.view_in(session).filter(|view| view.period == period) else {
        return OrganizerKnowledge::NoView;
    };
    let held = if subject.kind() == ArchiveSubjectKind::Agency {
        agency_facts(client, view, subject).map(OrganizerKnowledge::Agency)
    } else {
        stoppage_facts(view, subject).map(|facts| OrganizerKnowledge::Stoppage(Box::new(facts)))
    };
    held.unwrap_or(OrganizerKnowledge::SubjectNotHeld)
}

/// The organization's own record of the agency `subject` names; `None` for an agency no
/// disclosed visit names.
fn agency_facts(
    client: &OrganizerClient,
    view: &OrganizerView,
    subject: &ArchivePageRef,
) -> Option<AgencyFacts> {
    let agency: u64 = subject.id().parse().ok()?;
    // A disclosed visit is at the organization's own workplace, which the view names.
    let visits: Vec<AgencyVisit> = visits(client, view)
        .filter(|encounter| encounter.visitor_actor_id == agency)
        .map(|encounter| AgencyVisit {
            period: encounter.resolve_period,
            place: view.workplace_label.clone(),
        })
        .collect();
    if visits.is_empty() {
        return None;
    }
    Some(AgencyFacts {
        methods: view
            .state_nodes_used
            .iter()
            .map(|used| MethodUse {
                name: doctrine::node_name(&used.node),
                first_period: used.first_period,
            })
            .collect(),
        visits,
        detentions: view.meeting.as_ref().map(|notice| {
            notice
                .detentions
                .iter()
                .map(|taken| detention::taken_words(taken, view.period))
                .collect()
        }),
    })
}

/// The organization's own record of the stoppage `subject` names; `None` unless the view's
/// standing call is that one.
fn stoppage_facts(view: &OrganizerView, subject: &ArchivePageRef) -> Option<StoppageFacts> {
    let (organization, called_period) = subject.stoppage_parts()?;
    let notice = view.strike?;
    let call = notice
        .call
        .filter(|call| organization == view.actor_id && call.called_period == called_period)?;
    let forecast = strike_sites::forecast_at(view, call.workplace).map(|row| StoppageForecast {
        strikers_pay_micros: row.strikers_pay_micros,
        lost_profit_micros: row.lost_profit_micros,
        ask: row
            .asks
            .iter()
            .find(|ask| ask.asked_steps == call.asked_steps)
            .map(|ask| AskForecast {
                year_of_ask_micros: ask.year_of_ask_micros,
                outcome: strike_sites::outcome_words(ask),
            }),
    });
    Some(StoppageFacts {
        workplace: strike_sites::workplace_name(view, call.workplace),
        called_period: call.called_period,
        asked_steps: call.asked_steps,
        asked_share: presentation::asked_percent(call.asked_steps),
        // The notice's pay is what our people earn at our own workplace, so it answers only a
        // call there.
        pay: notice.pay.filter(|_| call.workplace.is_none()),
        fund: notice.fund,
        forecast,
    })
}

#[cfg(test)]
#[path = "wiki_facts_tests.rs"]
mod tests;
