//! Presentation descriptors restored against the current organizer disclosure.

use super::ui::ActionButton;
use crate::observer::ObserverSession;
use crate::visit_history::position::NavigationFocus;
use bevy::input_focus::FocusCause;
use bevy::input_focus::InputFocus;
use bevy::prelude::*;

use super::evidence::EvidenceMode;
use super::scene::{OrganizerSceneMode, OrganizerSubject};
use super::ui::OrganizerAction;
use super::workspace::DispatchDestination;
use super::workspace_copy::Destination;
use super::{OrganizerClient, OrganizerInspector};
use crate::navigation::Reach;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EvidenceRoute {
    Reports,
    Subject(u64),
    Saved,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FocusControl {
    Action(OrganizerAction),
    Detail(DispatchDestination),
    Subject(OrganizerSubject),
}

/// Dated links contribute their destination only, never their captured admission context.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OrganizerFocus(FocusControl);

impl OrganizerFocus {
    pub(crate) fn from_action(action: OrganizerAction) -> Self {
        Self(match action {
            OrganizerAction::Follow(link) => match link.destination {
                Destination::Detail(detail) => FocusControl::Detail(detail),
                Destination::Subject(subject) => FocusControl::Subject(subject),
            },
            action => FocusControl::Action(action),
        })
    }
}

pub(super) fn sync_focus_keys(
    buttons: Query<(Entity, &ActionButton, Option<&NavigationFocus>)>,
    mut commands: Commands,
) {
    for (entity, action, current) in &buttons {
        let next = NavigationFocus::Organizer(OrganizerFocus::from_action(action.0));
        if current != Some(&next) {
            commands.entity(entity).insert(next);
        }
    }
}

/// Contains identities and presentation choices, never a retained organizer view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OrganizerRoute {
    scene: OrganizerSceneMode,
    subject: Option<OrganizerSubject>,
    inspector: OrganizerInspector,
    evidence: EvidenceRoute,
    report: Option<[u8; 32]>,
}

impl OrganizerClient {
    pub(crate) fn navigation_route(
        &self,
        period: u64,
        inspector: OrganizerInspector,
    ) -> OrganizerRoute {
        OrganizerRoute {
            scene: self.scene_mode,
            subject: self.selected_subject,
            inspector,
            evidence: match self.evidence.mode {
                EvidenceMode::Reports => EvidenceRoute::Reports,
                EvidenceMode::Subject(id) => EvidenceRoute::Subject(id),
                EvidenceMode::Saved => EvidenceRoute::Saved,
            },
            report: (inspector == OrganizerInspector::Evidence)
                .then(|| self.selected_evidence_id(period))
                .flatten(),
        }
    }

    /// Context changes invalidate reviews while preserving the draft and accepted ruling.
    pub(crate) fn navigation_context_changed(&mut self, reach: &mut Reach) {
        self.clear_review();
        self.return_focus = None;
        if reach.inspector() == OrganizerInspector::Review {
            reach.inspect(OrganizerInspector::Closed);
        }
    }

    pub(crate) fn organizing_home(&mut self, reach: &mut Reach) {
        reach.inspect(OrganizerInspector::Closed);
        self.return_focus = None;
    }

    pub(crate) fn close_navigation_detail(&mut self, reach: &mut Reach, focus: &mut InputFocus) {
        reach.inspect(OrganizerInspector::Closed);
        if let Some(entity) = self.return_focus.take() {
            focus.set(entity, FocusCause::Navigated);
        }
    }

    /// A missing identity returns to its parent, without selecting a replacement subject.
    pub(crate) fn restore_navigation(
        &mut self,
        route: &OrganizerRoute,
        session: &ObserverSession,
        reach: &mut Reach,
    ) {
        self.scene_mode = route.scene;
        self.return_focus = None;
        reach.inspect(route.inspector);
        self.selected_subject = route.subject.filter(|subject| {
            self.scene_for(session)
                .is_some_and(|scene| scene.nodes.iter().any(|node| node.subject == *subject))
        });
        if route.subject.is_some() && self.selected_subject.is_none() {
            reach.inspect(OrganizerInspector::Closed);
            self.message =
                "That subject is unavailable in this observation. Returned to organizing.".into();
        }
        if route.inspector == OrganizerInspector::Review {
            self.clear_review();
            reach.inspect(OrganizerInspector::Closed);
            self.message = "Review this approach again against the current situation.".into();
        }
        if reach.inspector() != OrganizerInspector::Evidence {
            return;
        }
        // A saved reference remains part of the current draft. Navigation cannot replace it
        // with an older draft selection, nor make an unavailable report into disclosure.
        if route.evidence == EvidenceRoute::Saved {
            self.open_saved_references();
            return;
        }
        self.open_evidence_reports(session.viewed_tick);
        if let Some(id) = route.report {
            if self.body_for(session).is_none()
                || !self.open_evidence_report(id, session.viewed_tick)
            {
                self.message =
                    "That report is unavailable in this observation. Returned to reports.".into();
                return;
            }
        }
        if let EvidenceRoute::Subject(id) = route.evidence {
            if self.selected_report_subject() == Some(id) {
                self.evidence.mode = EvidenceMode::Subject(id);
            } else {
                self.message =
                    "That subject is unavailable in this observation. Returned to reports.".into();
            }
        }
    }
}

#[cfg(test)]
#[path = "navigation_tests.rs"]
mod tests;
