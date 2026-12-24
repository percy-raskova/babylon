//! The hand, and the slabs of wood the panels lie on.

use std::collections::BTreeMap;

use babylon_card_table::{CardId, Cost};
use babylon_interface::kit::card_face::print_face;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{CardMotion, Gait, Pose, CARD_WIDTH};
use babylon_interface::theme::{ColorToken, ThemedBackground, TypeStyle};
use bevy::prelude::*;
use bevy::ui::FocusPolicy;
use bevy::window::PrimaryWindow;

use super::panels::{self, LookedAt};
use super::play::{Ask, Table};
use super::press::{load_prints, small, Printer};
use super::{TableSet, FOOT, LEFT, RIGHT};
use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;

/// The widest step from one card of the hand to the next, in pixels.
const CARD_STEP: f32 = 160.0;
/// How wide the news of what just happened is.
const NEWS: f32 = 330.0;
/// The room at the sides of the hand.
const HAND_SIDE: f32 = 26.0;
/// How dark a card lies while it can't be played.
const DARK: f32 = 0.5;
/// The seconds between two cards of a deal.
const DEAL_BEAT: f32 = 0.05;

/// A part of the window that is printed again when what it says changes.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Part {
    /// The turn, and what we have.
    Turn,
    /// The situation, or the card that is looked at.
    Reading,
    /// The next steps of the other side.
    Steps,
    /// The story so far.
    Story,
    /// The hand.
    Hand,
    /// What just happened, over the foot of the board.
    Now,
    /// The offer of a card, or the end of the game.
    Middle,
}

/// A slab of the table's wood: the boards run on under all three of them.
#[derive(Component)]
struct Boards;

/// A card of the hand, on its place.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct HandCard {
    number: u16,
    rest: Pose,
    drawing: Entity,
}

impl HandCard {
    pub(super) const fn is(&self, number: u16) -> bool {
        self.number == number
    }
}

fn setup(mut commands: Commands, printer: Printer, windows: Query<&Window, With<PrimaryWindow>>) {
    let size = windows
        .single()
        .map_or(Vec2::new(1366.0, 768.0), Window::size);
    let slab = |commands: &mut Commands, node: Node, parts: &[(Part, Node)]| {
        let slab = commands
            .spawn((
                {
                    let mut node = node;
                    node.overflow = Overflow::clip();
                    node
                },
                KitSurface(SurfaceId::CardTable),
            ))
            .id();
        let mut wood = ImageNode::new(printer.prints.table().clone());
        wood.image_mode = NodeImageMode::Stretch;
        commands.spawn((
            Boards,
            wood,
            lay_out::high(
                lay_out::wide(lay_out::headed(Node::default(), 0.0), size.x),
                size.y,
            ),
            Pickable::IGNORE,
            ZIndex(-1),
            ChildOf(slab),
        ));
        for (part, node) in parts {
            commands.spawn((*part, node.clone(), ChildOf(slab)));
        }
    };
    let column = |width: f32, right: bool| {
        let mut node = lay_out::wide(lay_out::file(10.0), width);
        node.position_type = PositionType::Absolute;
        node.top = px(0.0);
        node.bottom = px(FOOT);
        node.padding = UiRect::all(px(12.0));
        if right {
            node.right = px(0.0);
        } else {
            node.left = px(0.0);
        }
        node
    };
    slab(
        &mut commands,
        column(LEFT, false),
        &[
            (Part::Turn, lay_out::file(3.0)),
            (Part::Reading, lay_out::filling(lay_out::file(6.0))),
        ],
    );
    slab(
        &mut commands,
        column(RIGHT, true),
        &[
            (Part::Steps, lay_out::file(8.0)),
            (Part::Story, lay_out::filling(lay_out::file(5.0))),
        ],
    );
    let mut foot = lay_out::high(lay_out::cornered(Node::default(), 0.0), FOOT);
    foot.right = px(0.0);
    let mut hand = lay_out::centred(lay_out::filling(lay_out::rank(0.0)));
    hand.align_items = AlignItems::FlexStart;
    hand.padding = UiRect::new(px(HAND_SIDE), px(HAND_SIDE), px(16.0), px(0.0));
    slab(&mut commands, foot, &[(Part::Hand, hand)]);

    // In the corner where nobody stands: people who are with the player stand at the middle.
    let mut now = lay_out::wide(lay_out::rank(0.0), NEWS);
    now.position_type = PositionType::Absolute;
    now.left = px(LEFT + 26.0);
    now.bottom = px(FOOT + 26.0);
    commands.spawn((
        Part::Now,
        KitSurface(SurfaceId::CardTable),
        now,
        Pickable::IGNORE,
        ZIndex(3),
    ));
    let mut middle = lay_out::centred(lay_out::rank(0.0));
    middle.position_type = PositionType::Absolute;
    middle.left = px(LEFT);
    middle.right = px(RIGHT);
    middle.top = px(0.0);
    middle.bottom = px(FOOT);
    commands.spawn((
        Part::Middle,
        KitSurface(SurfaceId::CardTable),
        middle,
        Pickable::IGNORE,
        ZIndex(8),
    ));
}

/// Keeps the wood as large as the window, each slab showing its own part of it.
fn boards(
    windows: Query<&Window, With<PrimaryWindow>>,
    mut found: Query<(&mut Node, &ChildOf), With<Boards>>,
    slabs: Query<(&ComputedNode, &UiGlobalTransform)>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    for (mut node, slab) in &mut found {
        let Ok((computed, at)) = slabs.get(slab.parent()) else {
            continue;
        };
        let scale = computed.inverse_scale_factor();
        let corner = (at.translation - computed.size() * 0.5) * scale;
        let next = (
            px(window.width()),
            px(window.height()),
            px(-corner.x),
            px(-corner.y),
        );
        if (node.width, node.height, node.left, node.top) != next {
            (node.width, node.height, node.left, node.top) = next;
        }
    }
}

/// How a card lies in a fanned hand of `count`, `at` from the left.
fn fanned(at: usize, count: usize) -> Pose {
    let from_middle = small(at) - (small(count) - 1.0) / 2.0;
    Pose::FLAT
        .at(0.0, from_middle * from_middle)
        .turned(from_middle * 1.2)
}

/// What the hand was laid with: each card, its price and whether it can be played now.
type LaidHand = Vec<(u16, CardId, Cost, bool)>;

fn hand_now(table: &Table) -> LaidHand {
    table
        .game
        .hand
        .iter()
        .map(|card| {
            let cost = card.id.printed_cost();
            let playable = table.game.takes_moves() && !table.game.targets(card.id).is_empty();
            (card.number, card.id, cost, playable)
        })
        .collect()
}

/// Lays the hand again when it changed. A new card is dealt, and the others slide over.
fn lay_the_hand(
    mut commands: Commands,
    table: Res<Table>,
    printer: Printer,
    windows: Query<&Window, With<PrimaryWindow>>,
    parts: Query<(Entity, &Part)>,
    mut laid: Local<(LaidHand, f32)>,
    mut places: Local<BTreeMap<u16, f32>>,
) {
    let Ok(window) = windows.single() else {
        return;
    };
    let hand = hand_now(&table);
    let width = window.width() - HAND_SIDE * 2.0;
    if laid.0 == hand && (laid.1 - width).abs() < 0.5 {
        return;
    }
    let Some((root, _)) = parts.iter().find(|(_, part)| **part == Part::Hand) else {
        return;
    };
    let step = CARD_STEP.min((width - CARD_WIDTH) / (small(hand.len()) - 1.0).max(1.0));
    let mut was = std::mem::take(&mut *places);
    commands.entity(root).despawn_related::<Children>();
    let mut dealt = 0;
    for (at, (number, id, cost, playable)) in hand.iter().copied().enumerate() {
        let from_middle = small(at) - (small(hand.len()) - 1.0) / 2.0;
        let place = from_middle * step;
        places.insert(number, place);
        let rest = fanned(at, hand.len());
        let motion = if let Some(was) = was.remove(&number) {
            // It slides over, and only a dealt card is heard to land.
            let mut slides = CardMotion::lying(rest.at(was - place, rest.shift.y));
            slides.send(rest);
            slides
        } else {
            dealt += 1;
            CardMotion::dealt(
                Pose::FLAT
                    .at(width * 0.5 - place + 200.0, 160.0)
                    .turned(24.0),
                rest,
                Gait::Thrown,
                small(dealt) * DEAL_BEAT,
            )
        };
        let last = at + 1 == hand.len();
        let place = commands
            .spawn((
                lay_out::wide(
                    lay_out::card_place(),
                    if last {
                        CARD_WIDTH
                    } else {
                        step.min(CARD_STEP)
                    },
                ),
                Name::new(id.name()),
                ChildOf(root),
            ))
            .id();
        let press = printer.press();
        let spec = printer.face(id, cost);
        let mut drawing = place;
        commands.entity(place).with_children(|on| {
            drawing = print_face(on, press, &spec, motion);
        });
        if !playable {
            shade(&mut commands, &printer, drawing);
        }
        let cap = commands
            .spawn((
                {
                    let mut node = lay_out::headed(lay_out::rank(0.0), -7.0);
                    node.padding = UiRect::axes(px(7.0), px(0.0));
                    node
                },
                BackgroundColor(printer.theme.color(ColorToken::Gold)),
                ThemedBackground(ColorToken::Gold),
                Pickable::IGNORE,
                FocusPolicy::Pass,
                ChildOf(drawing),
            ))
            .id();
        commands.entity(cap).with_children(|on| {
            let label = ((at + 1) % 10).to_string();
            printer.line(on, TypeStyle::BodySmStrong, ColorToken::OnGold, &label);
        });
        commands
            .entity(place)
            .insert(HandCard {
                number,
                rest,
                drawing,
            })
            .observe(move |_: On<PointerClick>, mut asks: MessageWriter<Ask>| {
                asks.write(Ask::Hold(at));
            })
            .observe(move |_: On<PointerOver>, mut looked: ResMut<LookedAt>| {
                looked.card = Some(number);
            })
            .observe(move |_: On<PointerOut>, mut looked: ResMut<LookedAt>| {
                if looked.card == Some(number) {
                    looked.card = None;
                }
            });
    }
    *laid = (hand, width);
}

/// Darkens a card that can't be played now.
fn shade(commands: &mut Commands, printer: &Printer, drawing: Entity) {
    let dark = printer.theme.color(ColorToken::Shadow).with_alpha(DARK);
    commands.spawn((
        lay_out::backdrop(3.0),
        BackgroundColor(dark),
        Pickable::IGNORE,
        FocusPolicy::Pass,
        ChildOf(drawing),
    ));
}

/// Lifts the card that is held and the one that is looked at.
fn lift(
    table: Res<Table>,
    looked: Res<LookedAt>,
    cards: Query<(Entity, &HandCard)>,
    mut motions: Query<&mut CardMotion>,
    mut commands: Commands,
) {
    for (entity, card) in &cards {
        let held = table.held.is_some_and(|held| held.number == card.number);
        let seen = looked.card == Some(card.number);
        let pose = if held {
            Pose::FLAT.at(0.0, -8.0).scaled(1.04)
        } else if seen {
            Pose::FLAT.at(0.0, -5.0).scaled(1.02)
        } else {
            card.rest
        };
        let Ok(mut motion) = motions.get_mut(card.drawing) else {
            continue;
        };
        if motion.destination() != pose {
            motion.send(pose);
            commands.entity(entity).insert(ZIndex(if held {
                40
            } else if seen {
                30
            } else {
                0
            }));
        }
    }
}

pub(super) fn install(app: &mut App) {
    load_prints(app);
    app.init_resource::<LookedAt>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            (boards, lay_the_hand, lift, panels::print)
                .chain()
                .in_set(TableSet::Lay),
        );
}
