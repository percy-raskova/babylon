//! What the wiki takes from the organizer's view: the page of a live subject, and what the view
//! holds of it as an owned snapshot for the page request (ADR354).
//!
//! A wiki card is a pure function of its request and reads no resource. The page asks this
//! module once for what the organization's view of the committed period holds of its subject,
//! and carries the answer in the request. The facts are the ones the organizer's tooltips and
//! readings show: what the organization knows. Nothing here reads City PD's file, the State's
//! holding, or a forecast of a workplace where the organization may not call.

use babylon_material_circuit::SiteId;
use babylon_persistence::runtime_session::{CityPdEncounter, OrganizerStrikeCall, OrganizerView};
use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};

use super::{
    detention, doctrine, part_walkout, presentation, strike_sites, workspace, OrganizerClient,
};
use crate::observer::ObserverSession;
use crate::ui::dossier_compose::Named;
use crate::wiki::card::{
    AgencyFacts, AgencyVisit, AskForecast, MethodUse, OrganizerKnowledge, StoppageFacts,
    StoppageForecast,
};
use crate::wiki::nav::WikiPageTarget;

/// The name the organizer's screens give the agency that visits and detains.
pub(crate) const AGENCY_NAME: &str = "City PD";

/// The visits the view discloses, in the order the client holds them.
pub(super) fn visits<'a>(
    client: &'a OrganizerClient,
    view: &'a OrganizerView,
) -> impl Iterator<Item = &'a CityPdEncounter> {
    client.city_pd_encounters.iter().filter(move |encounter| {
        workspace::disclosed_encounter(client, view, encounter)
            && encounter.resolve_period <= view.period
    })
}

/// The wiki page of the agency the organization has met.
///
/// `None` until a visit discloses the agency's identity: no other fact of the view carries it,
/// so a method used or a detention alone names no page.
pub(crate) fn agency_page(
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<WikiPageTarget> {
    let view = client.view_in(session)?;
    let visitor = visits(client, view)
        .max_by_key(|encounter| encounter.resolve_period)?
        .visitor_actor_id;
    WikiPageTarget::new(
        ArchiveSubjectKind::Agency,
        visitor.to_string(),
        Some(AGENCY_NAME.to_owned()),
    )
}

/// The title of the page of a stoppage: where its call stands.
fn stoppage_title(view: &OrganizerView, call: OrganizerStrikeCall) -> String {
    format!(
        "Stoppage at {}",
        strike_sites::workplace_name(view, call.workplace)
    )
}

/// The wiki page of the stoppage whose call stands; `None` while the view holds no call.
pub(crate) fn stoppage_page(
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<WikiPageTarget> {
    let view = client.view_in(session)?;
    let call = view.strike?.call?;
    let subject = ArchivePageRef::stoppage(view.actor_id, call.called_period).ok()?;
    Some(WikiPageTarget::of(
        subject,
        Some(stoppage_title(view, call)),
    ))
}

/// The wiki page of the organization's own workplace, the business it organizes at.
pub(crate) fn workplace_page(
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<WikiPageTarget> {
    let view = client.view_in(session)?;
    WikiPageTarget::new(
        ArchiveSubjectKind::Workplace,
        view.workplace_id.to_string(),
        Some(view.workplace_label.clone()),
    )
}

/// The wiki page of the county whose review the campaign holds, under `label`; `None` in a
/// campaign with no county review.
pub(crate) fn county_page(
    client: &OrganizerClient,
    session: &ObserverSession,
    label: Option<String>,
) -> Option<WikiPageTarget> {
    client.view_in(session)?;
    let review = client.county_review.as_ref()?;
    let fips = std::str::from_utf8(&review.county).ok()?;
    WikiPageTarget::new(ArchiveSubjectKind::County, fips, label)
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
    let call = strike_sites::standing_calls(view)
        .find(|call| organization == view.actor_id && call.called_period == called_period)?;
    let forecast = strike_sites::forecast_at(view, call.workplace).map(|row| StoppageForecast {
        strikers_pay_micros: row.strikers_pay_micros,
        lost_profit_micros: row.lost_profit_micros,
        ask: row
            .asks
            .iter()
            .find(|ask| ask.asked_steps == call.asked_steps)
            .map(|ask| AskForecast {
                year_of_ask_micros: ask.year_of_ask_micros,
                outcome: part_walkout::outcome(ask),
            }),
    });
    Some(StoppageFacts {
        workplace: strike_sites::workplace_name(view, call.workplace),
        at: call.workplace.map_or(Named::OurWorkplace, |terms| {
            Named::Workplace(SiteId::from_bytes(terms.site_id))
        }),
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
