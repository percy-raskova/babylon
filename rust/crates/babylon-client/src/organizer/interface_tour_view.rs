//! Stable anchored callout layout; no animation or game action is attached.

use babylon_interface::theme::ColorToken;
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::picking::hover::Hovered;
use bevy::prelude::*;
use bevy::ui::FocusPolicy;

use super::runtime::{InterfaceTour, TourControl, TourRoot};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::Navigation;
use crate::observer::ObserverSession;
use crate::observer_focus::ObserverFocusTarget;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::organizer::{ui, OrganizerClient};
use crate::ui::{Block, Stand};

pub(super) const STEP_COUNT: usize = 7;

#[derive(Component)]
pub(super) struct Callout;
#[derive(Component)]
pub(super) struct Heading;
#[derive(Component)]
pub(super) struct Explanation;
#[derive(Component)]
pub(super) struct Highlight;

struct Step {
    heading: &'static str,
    anchor: &'static str,
    explanation: &'static str,
}

fn step(index: usize, client: &OrganizerClient) -> Step {
    match index {
        0 => Step {
            heading: "Our table",
            anchor: "wayne.workspace",
            explanation: "This is our table: who we work with, what we have, and what we do next. The tour only points things out. It changes nothing in the game.",
        },
        1 => Step {
            heading: "The map",
            anchor: "wayne.subject",
            explanation: "The map shows where the work is. Pick a place or a group to read what we know about it. World, Evidence and Archive tell you more. What we haven’t learned yet stays hidden.",
        },
        2 => Step {
            heading: "What we have to work with",
            anchor: "wayne.resources",
            explanation: "Cash and organizer-hours are what we can spend. Household time is what our members had left when the last period closed. Not known yet doesn’t mean zero. A plan you haven’t confirmed uses up nothing.",
        },
        3 => Step {
            heading: "What we can do",
            anchor: "wayne.choices",
            explanation: if client.collection_preview().is_some() || !client.aid.is_empty() {
                "Each card says what an act costs, who takes part and when it is done. Details tells you more. Where an act takes an amount, you set it here. Picking a card commits us to nothing, and our partners decide for themselves."
            } else {
                "Each card says what an act costs, who takes part and when it is done. Details tells you more. Picking a card commits us to nothing, and our partners decide for themselves."
            },
        },
        4 => Step {
            heading: "Look it over, then confirm",
            anchor: "wayne.review",
            explanation: "Look over the plan shows what it costs, when it happens and what could go wrong. Confirm the plan sets it. Until you confirm, you can still pick something else.",
        },
        5 => Step {
            heading: "Playing out a period",
            anchor: "wayne.advance",
            explanation: "Advance one period, at the far right, plays out the next four weeks for the whole world. It takes a while. The top line says what the game is working on and how long it has taken.",
        },
        _ => Step {
            heading: "Finding your way back",
            anchor: "wayne.navigation",
            explanation: "Back goes to the screen before. Organizing Home brings you to this table. Neither one undoes a move. Read what happened in the dispatch at the lower right. You can take this tour again from Settings.",
        },
    }
}

pub(super) fn control(parent: &mut ChildSpawnerCommands, label: &str, control: TourControl) {
    parent
        .spawn((
            crate::ui::block(ColorToken::EvDerived),
            Hovered::default(),
            control,
            ObserverFocusTarget::action(None),
            Node {
                padding: UiRect::axes(px(14), px(8)),
                flex_shrink: 0.0,
                flex_direction: if control == TourControl::Replay {
                    FlexDirection::Column
                } else {
                    FlexDirection::Row
                },
                ..default()
            },
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|button| {
            button.spawn(ui::text(label, 16.0, theme::PAPER));
            if control == TourControl::Replay {
                button.spawn(ui::text(
                    "Available in an open organizing campaign after any operation or refresh finishes.",
                    12.0,
                    theme::GRAY,
                ));
            }
        });
}

pub(super) fn spawn(mut commands: Commands) {
    commands
        .spawn((
            TourRoot,
            Name::new("wayne.interface-tour"),
            Node {
                display: Display::None,
                position_type: PositionType::Absolute,
                left: px(0),
                top: px(0),
                width: percent(100),
                height: percent(100),
                ..default()
            },
            BackgroundColor(theme::SHADE),
            FocusPolicy::Block,
            TabGroup::modal(),
            ZIndex(30),
            DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|root| {
            root.spawn((
                Highlight,
                Node {
                    position_type: PositionType::Absolute,
                    border: UiRect::all(px(3)),
                    ..default()
                },
                BorderColor::all(theme::YELLOW),
                Pickable::IGNORE,
            ));
            root.spawn((
                Callout,
                Node {
                    position_type: PositionType::Absolute,
                    left: px(24),
                    bottom: px(24),
                    width: px(600),
                    max_width: percent(90),
                    padding: UiRect::all(px(22)),
                    row_gap: px(10),
                    ..ui::column()
                },
                crate::ui::plate(),
                DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
                ZIndex(1),
            ))
            .with_children(|panel| {
                panel
                    .spawn((ui::text("", 24.0, theme::YELLOW), Heading))
                    .insert(ObserverFontRole::Display);
                panel.spawn((ui::text("", 16.0, theme::PAPER), Explanation));
                panel.spawn(ui::row()).with_children(|row| {
                    control(row, "Previous", TourControl::Previous);
                    control(row, "Next", TourControl::Next);
                    control(row, "Skip [Esc]", TourControl::Skip);
                });
                panel.spawn(ui::text(
                    "Play is paused. Closing the tour leaves it paused.",
                    12.0,
                    theme::GRAY,
                ));
            });
        });
}

type PaintedControl = (
    &'static TourControl,
    &'static ObserverFocusTarget,
    &'static mut Block,
    &'static mut Node,
);

pub(super) fn paint(
    tour: Res<InterfaceTour>,
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    mut headings: Query<&mut Text, (With<Heading>, Without<Explanation>)>,
    mut explanations: Query<&mut Text, (With<Explanation>, Without<Heading>)>,
    mut buttons: Query<PaintedControl>,
) {
    if let Some(index) = tour.step {
        let current = step(index, &client);
        for mut text in &mut headings {
            text.set_if_neq(Text::new(format!(
                "INTERFACE TOUR  ·  {} / {STEP_COUNT}\n{}",
                index + 1,
                current.heading
            )));
        }
        for mut text in &mut explanations {
            text.set_if_neq(Text::new(current.explanation));
        }
    }
    for (control, target, mut block, mut node) in &mut buttons {
        if *control == TourControl::Replay {
            let display = if session.organizer_enabled {
                Display::Flex
            } else {
                Display::None
            };
            if node.display != display {
                node.display = display;
            }
        }
        let next = block.standing(if target.available {
            Stand::Ready
        } else {
            Stand::Shut
        });
        block.set_if_neq(next);
    }
}

type AnchorGeometry<'w, 's> = Query<
    'w,
    's,
    (
        &'static Name,
        &'static ComputedNode,
        &'static UiGlobalTransform,
    ),
    (Without<TourRoot>, Without<Callout>, Without<Highlight>),
>;

type CalloutGeometry<'w, 's> =
    Query<'w, 's, (&'static mut Node, &'static ComputedNode), (With<Callout>, Without<Highlight>)>;

/// Geometry is measured after layout and converted from physical UI coordinates.
pub(super) fn position(
    tour: Res<InterfaceTour>,
    client: Res<OrganizerClient>,
    navigation: Navigation,
    roots: Query<&ComputedNode, With<TourRoot>>,
    anchors: AnchorGeometry,
    mut highlights: Query<&mut Node, (With<Highlight>, Without<Callout>)>,
    mut callouts: CalloutGeometry,
) {
    let (Some(index), Ok(root)) = (tour.step, roots.single()) else {
        return;
    };
    if !navigation.touring() {
        return;
    }
    let viewport = root.size() * root.inverse_scale_factor();
    if !viewport.is_finite() || viewport.min_element() <= 0.0 {
        return;
    }
    let anchor = step(index, &client).anchor;
    let target = anchors.iter().find_map(|(name, node, transform)| {
        if name.as_str() != anchor || node.size().min_element() <= 0.0 {
            return None;
        }
        let scale = root.inverse_scale_factor();
        let rect = Rect::from_center_size(transform.translation * scale, node.size() * scale);
        (rect.min.is_finite() && rect.max.is_finite())
            .then(|| rect.intersect(Rect::from_corners(Vec2::ZERO, viewport)))
    });
    for mut node in &mut highlights {
        if let Some(rect) = target {
            node.display = Display::Flex;
            node.left = px((rect.min.x - 4.0).max(0.0));
            node.top = px((rect.min.y - 4.0).max(0.0));
            node.width = px((rect.width() + 8.0).min(viewport.x));
            node.height = px((rect.height() + 8.0).min(viewport.y));
        } else {
            node.display = Display::None;
        }
    }
    for (mut node, computed) in &mut callouts {
        let size = computed.size() * computed.inverse_scale_factor();
        let x = ((viewport.x - size.x) * 0.5).max(12.0);
        let y = if target.is_some_and(|rect| rect.center().y > viewport.y * 0.5) {
            16.0
        } else {
            (viewport.y - size.y - 16.0).max(16.0)
        };
        node.left = px(x);
        node.top = px(y);
        node.bottom = Val::Auto;
    }
}
