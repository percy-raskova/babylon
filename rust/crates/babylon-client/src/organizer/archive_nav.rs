//! The organizer's archive destinations and the organization wiki way-in.
//!
//! Every destination lands in the archive context the wiki panel already
//! shows in: the dossier opens on the map view with the archive state, so a
//! wiki page opened beside it is never a second, mixed context.

use super::evidence::EvidenceMode;
use super::scene::OrganizerSubject;
use super::ui::{ActionState, OrganizerAction, OrganizerArchiveRequested, OrganizerArchiveTarget};
use super::{OrganizerClient, OrganizerInspector};
use crate::navigation::{Navigate, Place};
use crate::wiki::nav::{WikiPageRequested, WikiPageTarget};
use babylon_persistence::ArchiveSubjectKind;
use bevy::prelude::*;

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
    commands: &mut Commands,
) -> bool {
    let ActionState {
        client,
        session,
        ui,
        navigate,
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
    if client.inspector == OrganizerInspector::Closed {
        client.return_focus = focus.get();
    }
    selected.0 = atlas.index_of_fips("26163");
    commands.trigger(OrganizerArchiveRequested { target });
    client.inspector = OrganizerInspector::Closed;
    navigate.write(Navigate::Show(Place::MAP));
    ui.archive_open = true;
    ui.history_open = false;
    true
}

/// Open the organizer's own organization wiki page through the archive
/// context the wiki panel already shows in: the collective's dossier lands
/// behind the panel, the map view carries the archive state, and the page
/// request names the organization subject exactly. Without the wiki surface
/// the way-in refuses rather than half-opening.
pub(super) fn open_organization_wiki(
    state: &mut ActionState,
    commands: &mut Commands,
    wiki: &mut Option<MessageWriter<WikiPageRequested>>,
) -> bool {
    let ActionState {
        client,
        ui,
        navigate,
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
    if client.inspector == OrganizerInspector::Closed {
        client.return_focus = focus.get();
    }
    selected.0 = atlas.index_of_fips("26163");
    commands.trigger(OrganizerArchiveRequested {
        target: OrganizerArchiveTarget::Collective,
    });
    wiki.write(WikiPageRequested { target });
    client.inspector = OrganizerInspector::Closed;
    navigate.write(Navigate::Show(Place::MAP));
    ui.archive_open = true;
    ui.history_open = false;
    true
}
