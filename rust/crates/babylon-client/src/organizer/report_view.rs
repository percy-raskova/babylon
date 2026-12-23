//! One focused inspector with answers first and stable return navigation.
use super::{
    board, presentation, theme, DeclaredSurface, DetailControls, ObserverFocusTarget, ObserverSet,
    OrganizerAction, OrganizerChoice, OrganizerInspector, OrganizerInspectorRoot, Overlay, Scope,
    SurfaceId, TextPart,
};
use crate::observer::ObservationContext;
use crate::organizer::ui;
use crate::visit_history::position::ReadingRegion;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (reset_reading, paint_neighbors).in_set(ObserverSet::Paint),
    );
}

pub(super) fn spawn(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(14),
                right: percent(14),
                top: px(106),
                bottom: px(48),
                padding: UiRect::all(px(20)),
                border: UiRect::all(px(2)),
                display: Display::None,
                ..ui::column()
            },
            BackgroundColor(theme::INK),
            BorderColor::all(theme::YELLOW),
            ZIndex(25),
            OrganizerInspectorRoot,
            Overlay,
            TabGroup::modal(),
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|panel| {
            panel.spawn(ui::row()).with_children(|bar| {
                crate::visit_history::spawn(bar);
                bar.spawn((
                    ui::text("Evidence", 22.0, theme::YELLOW),
                    TextPart::InspectorTitle,
                ));
            });
            panel
                .spawn((ui::row(), DetailControls(OrganizerInspector::Review)))
                .with_children(|controls| {
                    ui::button(controls, "Confirm ruling", OrganizerAction::Confirm);
                });
            ui::spawn_scrolling_reading(panel, ReadingRegion::OrganizerInspector, |body| {
                board::all_practices(body);
                body.spawn((ui::column(), DetailControls(OrganizerInspector::Review)))
                    .with_children(|review| {
                        review.spawn((
                            ui::text("", 19.0, theme::PAPER),
                            TextPart::Review,
                            ObserverFocusTarget::reading(None),
                        ));
                    });
                direction(body);
                body.spawn((ui::column(), DetailControls(OrganizerInspector::Receipts)))
                    .with_children(board::history_links);
                ui::spawn_notes(body);
                crate::organizer::closing_report::spawn_head(body);
                body.spawn((
                    ui::text("", 17.0, theme::PAPER),
                    TextPart::InspectorBody,
                    ObserverFocusTarget::reading(None),
                ));
                crate::organizer::hearing::spawn_choices(body);
                crate::organizer::meeting::spawn_rows(body);
                crate::organizer::county::spawn_roster(body);
                crate::organizer::doctrine::spawn_choices(body);
                crate::organizer::contact::spawn_controls(body);
                crate::organizer::strike_sites::spawn_rows(body);
                crate::organizer::organize_sites::spawn_rows(body);
                crate::organizer::campaign::spawn_rows(body);
                crate::organizer::government::spawn_rows(body);
                crate::organizer::prisons::spawn_rows(body);
                body.spawn((ui::column(), DetailControls(OrganizerInspector::Evidence)))
                    .with_children(|controls| {
                        ui::button(controls, "Report Archive", OrganizerAction::ArchiveReport);
                        ui::button(
                            controls,
                            "Prepare aid from this report",
                            OrganizerAction::DraftFromReport,
                        );
                        neighbor(controls, ReportDirection::Previous);
                        neighbor(controls, ReportDirection::Next);
                        controls.spawn(ui::row()).with_children(|buttons| {
                            ui::button(
                                buttons,
                                "Keep report in draft",
                                OrganizerAction::KeepEvidence,
                            );
                            ui::button(
                                buttons,
                                "Remove saved reference",
                                OrganizerAction::RemoveReference,
                            );
                        });
                    });
                archive_links(body);
                body.spawn((ui::text("", 12.0, theme::GRAY), TextPart::DraftStatus));
                body.spawn((ui::text("", 13.0, theme::YELLOW), TextPart::Message));
            });
        });
}

/// The report's archive destinations and the organization wiki way-in.
fn archive_links(body: &mut ChildSpawnerCommands) {
    body.spawn(ui::row()).with_children(|controls| {
        ui::button(
            controls,
            "Cited workplace Archive",
            OrganizerAction::ArchiveWorkplace,
        );
        ui::button(
            controls,
            "Our practice Archive",
            OrganizerAction::ArchiveOrganization,
        );
        ui::button(
            controls,
            "Our organization in the wiki",
            OrganizerAction::OpenOrganizationWiki,
        );
    });
}

fn direction(body: &mut ChildSpawnerCommands) {
    body.spawn((ui::column(), DetailControls(OrganizerInspector::Direction)))
        .with_children(|detail| {
            detail.spawn((ui::text("", 16.0, theme::PAPER), TextPart::Context));
            detail.spawn(ui::row()).with_children(|controls| {
                ui::button(
                    controls,
                    "Pause routine",
                    OrganizerAction::Choose(OrganizerChoice::PauseStanding),
                );
                ui::button(
                    controls,
                    "Authorize / resume routine",
                    OrganizerAction::Choose(OrganizerChoice::ResumeStanding),
                );
                ui::button(
                    controls,
                    "Refresh committed situation",
                    OrganizerAction::Refresh,
                );
            });
        });
}

#[derive(Default, PartialEq, Eq)]
pub(super) struct ReadingIdentity {
    context: Option<ObservationContext>,
    inspector: Option<OrganizerInspector>,
    report: Option<[u8; 32]>,
}

pub(super) fn reset_reading(
    scope: Scope,
    mut prior: Local<ReadingIdentity>,
    texts: Query<(Entity, &TextPart, &ChildOf)>,
    mut positions: Query<&mut ScrollPosition>,
    mut focus: ResMut<InputFocus>,
) {
    let next = ReadingIdentity {
        context: Some(scope.session.context()),
        inspector: Some(scope.position.inspector()),
        report: (scope.position.inspector() == OrganizerInspector::Evidence)
            .then(|| scope.client.selected_evidence_id(scope.session.viewed_tick))
            .flatten(),
    };
    if *prior == next {
        return;
    }
    let another_board = prior.inspector != next.inspector;
    *prior = next;
    let evidence = scope.position.inspector() == OrganizerInspector::Evidence;
    if !(evidence || another_board) {
        return;
    }
    for (entity, part, parent) in &texts {
        if matches!(part, TextPart::InspectorBody) {
            if let Ok(mut position) = positions.get_mut(parent.parent()) {
                // Every board opens at its first line, wherever the last one was left. Going back restores the
                // place a board was left at, after this.
                position.0 = Vec2::ZERO;
            }
            if evidence {
                focus.set(entity, FocusCause::Navigated);
            }
        }
    }
}

#[derive(Component)]
pub(super) struct NeighborCaption(ReportDirection);

#[derive(Clone, Copy, PartialEq, Eq)]
enum ReportDirection {
    Previous,
    Next,
}

fn neighbor(parent: &mut ChildSpawnerCommands, direction: ReportDirection) {
    let next = direction == ReportDirection::Next;
    parent
        .spawn(Node {
            width: percent(100),
            flex_shrink: 0.0,
            row_gap: px(3),
            ..ui::column()
        })
        .with_children(|line| {
            ui::button(
                line,
                if next {
                    "Next report"
                } else {
                    "Previous report"
                },
                if next {
                    OrganizerAction::NextEvidence
                } else {
                    OrganizerAction::PreviousEvidence
                },
            );
            line.spawn((ui::text("", 13.0, theme::GRAY), NeighborCaption(direction)));
        });
}

pub(super) fn paint_neighbors(scope: Scope, mut captions: Query<(&NeighborCaption, &mut Text)>) {
    for (caption, mut text) in &mut captions {
        let report = scope
            .client
            .evidence_neighbor(
                caption.0 == ReportDirection::Next,
                scope.session.viewed_tick,
            )
            .and_then(|id| scope.client.lawful_evidence(id, scope.session.viewed_tick));
        text.set_if_neq(Text::new(report.map_or_else(
            || "No further report in this view".into(),
            presentation::report_caption,
        )));
    }
}
