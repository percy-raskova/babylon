//! The organizer's archive destinations and the organization wiki way-in.
//!
//! Every destination lands in the archive context the wiki panel already
//! shows in: the dossier opens on the map view with the archive state, so a
//! wiki page opened beside it is never a second, mixed context.

use super::evidence::EvidenceMode;
use super::scene::OrganizerSubject;
use super::ui::{ActionState, OrganizerAction, OrganizerArchiveRequested, OrganizerArchiveTarget};
use super::{wiki_facts, OrganizerClient};
use crate::navigation::{MapRail, Place, Reach};
use crate::observer::{ObserverSession, SessionPhase};
use crate::wiki::nav::{WikiPageRequested, WikiPageTarget};
use babylon_persistence::ArchiveSubjectKind;
use bevy::prelude::*;

/// The wiki page a link of the organizer's screen opens. The page's subject identity is made
/// from the organizer's view when the link is followed ([`wiki_page`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WikiWayIn {
    /// The agency the organization has met: City PD.
    Agency,
    /// The stoppage whose call stands.
    Stoppage,
    /// The county whose review the campaign holds.
    County,
    /// The organization's own workplace, a business.
    Workplace,
}

impl WikiWayIn {
    /// Every way-in.
    pub(crate) const ALL: [Self; 4] = [Self::Agency, Self::Stoppage, Self::County, Self::Workplace];
}

/// Whether the archive and the wiki can be opened now: the view holds a period, and the session
/// is at rest, or is advancing from the very period the view shows.
pub(super) fn reachable(client: &OrganizerClient, session: &ObserverSession) -> bool {
    client.view.is_some()
        && (matches!(session.phase, SessionPhase::Ready | SessionPhase::Complete)
            || (session.phase == SessionPhase::Advancing
                && session.advance_pending()
                && client
                    .view
                    .as_ref()
                    .is_some_and(|view| view.period == session.viewed_tick)))
}

/// The archive subject a cited report refers to, when the evidence names one.
pub(super) fn report_archive_target(
    client: &OrganizerClient,
    period: u64,
) -> Option<OrganizerArchiveTarget> {
    use babylon_persistence::runtime_session::OrganizerReport;

    let id = client.selected_evidence_id(period)?;
    if let Some(observation) = client.lawful_evidence(id, period) {
        return Some(match observation.report {
            OrganizerReport::Partner { .. } => {
                OrganizerArchiveTarget::PartnerOrganization(observation.subject_id)
            }
            _ => OrganizerArchiveTarget::Workplace,
        });
    }
    (client.evidence.mode == EvidenceMode::Saved && client.draft.as_ref()?.references.contains(&id))
        .then_some(OrganizerArchiveTarget::Browse)
}

/// Open the archive dossier for the action's destination in the map view the
/// wiki panel already shows in.
pub(super) fn open_archive(
    action: OrganizerAction,
    state: &mut ActionState,
    reach: &mut Reach,
    commands: &mut Commands,
) -> bool {
    let ActionState {
        client,
        session,
        focus,
        atlas,
        selected,
        ..
    } = state;
    let target = match action {
        OrganizerAction::ArchiveOrganization => OrganizerArchiveTarget::Collective,
        OrganizerAction::ArchiveSelection => match client.selected_subject {
            Some(
                OrganizerSubject::AidPartner(id)
                | OrganizerSubject::WorkplaceCommittee(id)
                | OrganizerSubject::NeighborhoodGroup(id),
            ) => OrganizerArchiveTarget::PartnerOrganization(id),
            Some(OrganizerSubject::Collective(_)) => OrganizerArchiveTarget::Collective,
            _ => OrganizerArchiveTarget::Workplace,
        },
        OrganizerAction::ArchiveReport => {
            let Some(target) = report_archive_target(client, session.viewed_tick) else {
                return false;
            };
            target
        }
        _ => OrganizerArchiveTarget::Workplace,
    };
    if !reach.inspector().is_reading() {
        client.return_focus = focus.get();
    }
    selected.0 = atlas.index_of_fips("26163");
    commands.trigger(OrganizerArchiveRequested { target });
    reach.show(Place::Map(MapRail::Dossier));
    true
}

/// Open the organizer's own organization wiki page through the archive
/// context the wiki panel already shows in: the collective's dossier lands
/// behind the panel, the map view carries the archive state, and the page
/// request names the organization subject exactly. Without the wiki surface
/// the way-in refuses rather than half-opening.
pub(super) fn open_organization_wiki(
    state: &mut ActionState,
    reach: &mut Reach,
    commands: &mut Commands,
    wiki: &mut Option<MessageWriter<WikiPageRequested>>,
) -> bool {
    let ActionState {
        client,
        focus,
        atlas,
        selected,
        ..
    } = state;
    let Some(organizer_view) = client.view.as_ref() else {
        return false;
    };
    let Some(target) = WikiPageTarget::new(
        ArchiveSubjectKind::Organization,
        organizer_view.actor_id.to_string(),
        Some(organizer_view.organization_label.clone()),
    ) else {
        return false;
    };
    let Some(wiki) = wiki.as_mut() else {
        return false;
    };
    if !reach.inspector().is_reading() {
        client.return_focus = focus.get();
    }
    selected.0 = atlas.index_of_fips("26163");
    commands.trigger(OrganizerArchiveRequested {
        target: OrganizerArchiveTarget::Collective,
    });
    wiki.write(WikiPageRequested { target });
    reach.show(Place::Map(MapRail::Dossier));
    true
}

/// The wiki page a way-in names, where the organizer's view names its subject: the agency of
/// a disclosed visit, the stoppage whose call stands, the county of the county review, or the
/// organization's own workplace.
pub(super) fn wiki_page(
    way_in: WikiWayIn,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> Option<WikiPageTarget> {
    match way_in {
        WikiWayIn::Agency => wiki_facts::agency_page(client, session),
        WikiWayIn::Stoppage => wiki_facts::stoppage_page(client, session),
        WikiWayIn::County => wiki_facts::county_page(client, session, None),
        WikiWayIn::Workplace => wiki_facts::workplace_page(client, session),
    }
}

/// Open the wiki page a way-in names, as [`open_organization_wiki`] opens the organization's:
/// a dossier lands behind the panel, the map view carries the archive state, and the page
/// request names the subject exactly. The workplace's own dossier lands behind its page, and
/// the county's behind any other. A way-in whose subject the view does not name opens
/// nothing, and neither does one without the wiki surface.
pub(super) fn open_wiki_page(
    way_in: WikiWayIn,
    state: &mut ActionState,
    reach: &mut Reach,
    commands: &mut Commands,
    wiki: &mut Option<MessageWriter<WikiPageRequested>>,
) -> bool {
    let ActionState {
        client,
        session,
        focus,
        atlas,
        selected,
        ..
    } = state;
    let target = if way_in == WikiWayIn::County {
        // The county's page is named as the map names the county, not as its administration.
        let name = client
            .county_review
            .as_ref()
            .and_then(|review| std::str::from_utf8(&review.county).ok())
            .and_then(|fips| atlas.index_of_fips(fips))
            .and_then(|index| atlas.county(index))
            .map(|county| county.name.to_owned());
        wiki_facts::county_page(client, session, name)
    } else {
        wiki_page(way_in, client, session)
    };
    let Some(target) = target else {
        return false;
    };
    let Some(wiki) = wiki.as_mut() else {
        return false;
    };
    if !reach.inspector().is_reading() {
        client.return_focus = focus.get();
    }
    selected.0 = atlas.index_of_fips("26163");
    commands.trigger(OrganizerArchiveRequested {
        target: if way_in == WikiWayIn::Workplace {
            OrganizerArchiveTarget::Workplace
        } else {
            OrganizerArchiveTarget::Browse
        },
    });
    wiki.write(WikiPageRequested { target });
    reach.show(Place::Map(MapRail::Dossier));
    true
}
