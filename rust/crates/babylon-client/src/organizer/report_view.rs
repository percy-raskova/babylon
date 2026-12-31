//! One focused inspector with answers first and stable return navigation.
use super::{
    board, presentation, theme, DeclaredSurface, DetailControls, ObserverFocusTarget, ObserverSet,
    OrganizerAction, OrganizerChoice, OrganizerInspector, OrganizerInspectorRoot, Overlay, Scope,
    SurfaceId, TextPart,
};
use crate::observer::ObservationContext;
use crate::observer_ui::ObserverFontRole;
use crate::organizer::{action_style, ui};
use crate::visit_history::position::ReadingRegion;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::theme::{CardStock, ColorToken, PrintedStock, SheetLight};
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (reset_reading, paint_neighbors, lay_reading).in_set(ObserverSet::Paint),
    );
}

/// The empty boards of the readings laid as cards, each shown while its reading is open.
fn spawn_boards(body: &mut ChildSpawnerCommands) {
    crate::organizer::strike_cards::spawn(body);
    crate::organizer::organize_cards::spawn(body);
    crate::organizer::abroad_cards::spawn(body);
    crate::organizer::region_names::spawn(body);
    crate::organizer::prisons::spawn(body);
    crate::organizer::tenant_cards::spawn(body);
    crate::organizer::land_cards::spawn(body);
    crate::organizer::meeting_cards::spawn(body);
    crate::organizer::campaign_cards::spawn(body);
    crate::organizer::government_cards::spawn(body);
    crate::organizer::fund_cards::spawn(body);
    crate::organizer::ending::spawn(body);
}

pub(super) fn spawn(commands: &mut Commands) {
    commands
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: percent(14),
                right: percent(14),
                top: px(106),
                bottom: px(16.0 + crate::glance::RISE),
                padding: UiRect::all(px(20)),
                display: Display::None,
                ..ui::column()
            },
            crate::ui::plate(),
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
                    ui::text("Evidence", 26.0, theme::YELLOW),
                    TextPart::InspectorTitle,
                ))
                .insert(ObserverFontRole::Display);
            });
            panel
                .spawn((ui::row(), DetailControls(OrganizerInspector::Review)))
                .with_children(|controls| {
                    ui::button(controls, "Confirm the plan", OrganizerAction::Confirm);
                });
            crate::organizer::contact_table::spawn(panel);
            crate::organizer::doctrine_table::spawn(panel);
            crate::organizer::empire::spawn(panel);
            ui::spawn_scrolling_reading(panel, ReadingRegion::OrganizerInspector, |body| {
                board::all_practices(body);
                crate::organizer::aid_cards::spawn(body);
                body.spawn((ui::column(), DetailControls(OrganizerInspector::Review)))
                    .with_children(|review| {
                        ruling_sheet(review);
                    });
                direction(body);
                body.spawn((ui::column(), DetailControls(OrganizerInspector::Receipts)))
                    .with_children(board::history_links);
                ui::spawn_notes(body);
                crate::organizer::closing_report::spawn_head(body);
                spawn_boards(body);
                body.spawn((
                    lay_out::upright(lay_out::file(0.0), 0.0),
                    ImageNode::default(),
                    ReadingSheet::Board,
                    DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
                ))
                .with_child((
                    ui::text("", 17.0, theme::PAPER),
                    TextPart::InspectorBody,
                    ObserverFocusTarget::reading(None),
                ));
                crate::organizer::hearing::spawn_choices(body);
                crate::organizer::county::spawn_roster(body);
                body.spawn((ui::column(), DetailControls(OrganizerInspector::Evidence)))
                    .with_children(|controls| {
                        controls.spawn(ui::row()).with_children(|sides| {
                            neighbor(sides, ReportDirection::Previous);
                            neighbor(sides, ReportDirection::Next);
                        });
                        controls.spawn(ui::row()).with_children(|buttons| {
                            ui::button(
                                buttons,
                                "Plan help from this report",
                                OrganizerAction::DraftFromReport,
                            );
                            ui::button(buttons, "Report Archive", OrganizerAction::ArchiveReport);
                            ui::button(
                                buttons,
                                "Keep it in my notes",
                                OrganizerAction::KeepEvidence,
                            );
                            ui::button(
                                buttons,
                                "Take it out of my notes",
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
                    "Start our routine again",
                    OrganizerAction::Choose(OrganizerChoice::ResumeStanding),
                );
                ui::button(
                    controls,
                    "Read where we stand again",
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
    texts: Query<(Entity, &TextPart)>,
    ancestors: Query<&ChildOf>,
    regions: Query<(), With<ReadingRegion>>,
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
    for (entity, part) in &texts {
        if matches!(part, TextPart::InspectorBody) {
            let reading = ancestors
                .iter_ancestors(entity)
                .find(|above| regions.contains(*above));
            if let Some(mut position) = reading.and_then(|above| positions.get_mut(above).ok()) {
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

/// What a reading is printed on.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
enum ReadingSheet {
    /// The reading of the open board.
    Board,
    /// The ruling under review, on the paper of its own practice.
    Order,
}

/// The paper a board's reading comes on: a report that reached us is a cutting, and what the State and
/// the county keep is on their own forms. Every other reading is written on the plate itself.
const fn stock(board: OrganizerInspector) -> Option<CardStock> {
    match board {
        OrganizerInspector::Evidence => Some(CardStock::Clipping),
        OrganizerInspector::Hearing
        | OrganizerInspector::CountyLedger
        | OrganizerInspector::CountyRoster
        | OrganizerInspector::CountySession
        | OrganizerInspector::Detention
        | OrganizerInspector::Government
        | OrganizerInspector::Election => Some(CardStock::Form),
        _ => None,
    }
}

fn lay_reading(
    scope: Scope,
    mut commands: Commands,
    mut sheets: Query<(
        Entity,
        &ReadingSheet,
        &Children,
        Option<&PrintedStock>,
        &mut Node,
    )>,
    mut inks: Query<&mut TextColor>,
) {
    for (sheet, of, children, printed, mut node) in &mut sheets {
        let wanted = match of {
            ReadingSheet::Board => stock(scope.position.inspector()),
            ReadingSheet::Order => Some(action_style::stock(scope.client.choice())),
        };
        if printed.map(|printed| printed.stock) == wanted {
            continue;
        }
        let (margins, ink) = if let Some(stock) = wanted {
            commands.entity(sheet).insert(PrintedStock {
                stock,
                light: SheetLight::Lit,
            });
            let ink = if stock == CardStock::Form {
                ColorToken::FormInk
            } else {
                ColorToken::Print
            };
            (stock.panel_margins(), theme::play(ink))
        } else {
            commands
                .entity(sheet)
                .remove::<PrintedStock>()
                .insert(ImageNode::default());
            (UiRect::ZERO, theme::PAPER)
        };
        node.padding = margins;
        for child in children {
            if let Ok(mut color) = inks.get_mut(*child) {
                color.set_if_neq(TextColor(ink));
            }
        }
    }
}

/// The ruling under review, as a card of its own practice.
fn ruling_sheet(review: &mut ChildSpawnerCommands) {
    review
        .spawn((
            lay_out::upright(lay_out::file(0.0), 0.0),
            ImageNode::default(),
            ReadingSheet::Order,
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_child((
            ui::text("", 19.0, theme::PAPER),
            TextPart::Review,
            ObserverFocusTarget::reading(None),
        ));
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
            width: percent(48),
            flex_shrink: 0.0,
            row_gap: px(3),
            align_items: AlignItems::Start,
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
            || "There's no other report this way.".into(),
            presentation::report_caption,
        )));
    }
}
