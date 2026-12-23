//! Contact as a table of cards: the hand we load, the lanes both sides play to, and the State across from us.
//!
//! Every card here is one the table holds; the pictures and the motion say nothing the reading does not.
//! A press on a card in the deck loads it or takes it out of the hand, and a press on a card in a sealed
//! hand plays it.

use super::contact::{self, ContactControl, ContactStage, ContactTable, QUESTION};
use super::contact_tips::Rule;
use super::ui::{
    self, ActionButton, DetailControls, OrganizerAction, OrganizerInspectorRoot, ScrollHint,
    TextPart,
};
use super::{OrganizerClient, OrganizerInspector};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::kit_surface::KitSurface;
use crate::navigation::Navigation;
use crate::observer::ObserverSession;
use crate::observer_focus::ObserverFocusTarget;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::{ObserverFontRole, ObserverUiState};
use crate::ui::{self as widgets, Interaction};
use crate::visit_history::position::ReadingRegion;
use babylon_interface::kit::card_face;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{
    CardCue, CardDrawing, CardFaceSpec, CardMotion, Gait, Motion, Pose, Press, Stroke, CARD_HEIGHT,
};
use babylon_interface::theme::{CardBack, CardPrints, CardStock, Glyph, InterfaceFonts, Theme};
use babylon_persistence::runtime_session::OrganizerEngagementOffer;
use babylon_practice_contract::EngagementResult;
use babylon_practice_contract::{
    EngagementAct, EngagementCard, EngagementCardKind, EngagementLane, EngagementOutcome,
    EngagementProgress, EngagementRound, EngagementSide, EngagementStatus, EngagementStrength,
    EngagementTurn, ENGAGEMENT_HAND_MAX,
};
use bevy::asset::io::embedded::EmbeddedAssetRegistry;
use bevy::ecs::system::SystemParam;
use bevy::input_focus::{FocusCause, InputFocus};
use bevy::prelude::*;
use std::path::Path;

/// The pictures of the cards, on one sheet.
#[derive(Default, Resource)]
struct ContactPrints(Handle<Image>);

const PRINTS: &[u8] = include_bytes!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/cards/prints.png"
));

fn load_prints(app: &mut App) {
    let registry = app
        .world()
        .get_resource::<EmbeddedAssetRegistry>()
        .filter(|_| app.world().contains_resource::<Assets<Image>>());
    if let Some(registry) = registry {
        let name = Path::new("cards/prints.png");
        registry.insert_asset(name.to_path_buf(), name, PRINTS);
        let prints = app
            .world()
            .resource::<AssetServer>()
            .load("embedded://cards/prints.png");
        app.insert_resource(ContactPrints(prints));
    } else {
        app.init_resource::<ContactPrints>();
    }
}

/// The part of the table that is laid again when a card is loaded or played: what it shows now.
#[derive(Component, Default)]
pub(super) struct Felt {
    laid: Option<ContactTable>,
}

/// A card the player can press, by its position in the deck or in the hand.
#[derive(Clone, Copy, Component, Debug, PartialEq)]
pub(super) struct PlayCard {
    position: u8,
    rest: Pose,
    lift: Pose,
}

/// The boards of the table, under everything on it.
#[derive(Component)]
pub(super) struct Boards;

fn lay_boards(prints: Option<Res<CardPrints>>, mut boards: Query<&mut ImageNode, With<Boards>>) {
    let Some(prints) = prints.filter(DetectChanges::is_changed) else {
        return;
    };
    for mut image in &mut boards {
        // The felt is wider than it is high, so it takes a wide cut of the boards and their grain stays
        // the length it was printed.
        *image = ImageNode::new(prints.table().clone())
            .with_rect(Rect::new(0.0, 0.0, 1024.0, 560.0))
            .with_mode(NodeImageMode::Stretch);
    }
}

/// The line of the rail that says where the fight stands.
#[derive(Component)]
pub(super) struct RailLine;

/// The picture of a card, cut from the sheet of prints: five wide, three high.
fn picture(prints: &ContactPrints, kind: EngagementCardKind) -> ImageNode {
    const PRINT: Vec2 = Vec2::new(256.0, 176.0);
    let (column, row) = match kind {
        EngagementCardKind::Organizer => (0.0, 0.0),
        EngagementCardKind::Cadre => (1.0, 0.0),
        EngagementCardKind::Supporter => (2.0, 0.0),
        EngagementCardKind::Workplace => (3.0, 0.0),
        EngagementCardKind::Investigation => (4.0, 0.0),
        EngagementCardKind::Readiness => (0.0, 1.0),
        EngagementCardKind::Captured => (1.0, 1.0),
        EngagementCardKind::Sanctuary => (2.0, 1.0),
        EngagementCardKind::Patrol => (3.0, 1.0),
        EngagementCardKind::Investigator => (4.0, 1.0),
        EngagementCardKind::Dossier => (0.0, 2.0),
        EngagementCardKind::Narrative => (1.0, 2.0),
        EngagementCardKind::Qrf => (2.0, 2.0),
        EngagementCardKind::Informant => (3.0, 2.0),
    };
    let corner = Vec2::new(column, row) * PRINT;
    let mut image = ImageNode::new(prints.0.clone());
    image.rect = Some(Rect::from_corners(corner, corner + PRINT));
    image
}

const fn suit(lane: EngagementLane) -> Glyph {
    match lane {
        EngagementLane::Street => Glyph::Barricade,
        EngagementLane::Word => Glyph::Speech,
        EngagementLane::Eyes => Glyph::Eye,
    }
}

/// What a lane is about, in the words of the table's rules.
const fn lane_is(lane: EngagementLane) -> &'static str {
    match lane {
        EngagementLane::Street => "force",
        EngagementLane::Word => "how the county reads it",
        EngagementLane::Eyes => "who sees whom",
    }
}

/// The face of a card, as the table prints it.
fn face(card: &EngagementCard, prints: &ContactPrints) -> CardFaceSpec {
    let strength = match card.strength {
        EngagementStrength::Thin => Stroke::Thin,
        EngagementStrength::Solid => Stroke::Solid,
        EngagementStrength::Heavy => Stroke::Heavy,
    };
    CardFaceSpec {
        stock: match card.side() {
            EngagementSide::Movement => CardStock::Handbill,
            EngagementSide::State => CardStock::Form,
        },
        name: card.kind.label().to_owned(),
        picture: Some(picture(prints, card.kind)),
        suit: Some((suit(card.lane()), card.lane().label().to_owned())),
        strength: Some((strength, card.strength.label().to_owned())),
        small_print: match card.people {
            0 => lane_is(card.lane()).to_owned(),
            1 => "1 person".to_owned(),
            count => format!("{count} people"),
        },
    }
}

/// Spawns the table beside the reading, once.
pub(super) fn spawn(panel: &mut ChildSpawnerCommands) {
    panel.spawn((
        lay_out::backdrop(14.0),
        ImageNode::default(),
        Boards,
        // The page's own head is spawned before the boards, so their place in its order would lay them
        // over it.
        ZIndex(-1),
        DetailControls(OrganizerInspector::Contact),
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
        Pickable::IGNORE,
    ));
    panel
        .spawn((
            lay_out::filling(lay_out::rank(18.0)),
            DetailControls(OrganizerInspector::Contact),
            KitSurface(SurfaceId::OrganizerWorkspace),
        ))
        .with_children(|table| {
            table.spawn((
                lay_out::standing_full(lay_out::filling(lay_out::file(10.0))),
                Felt::default(),
            ));
            table
                .spawn(lay_out::standing_full(lay_out::wide(
                    lay_out::file(10.0),
                    250.0,
                )))
                .with_children(rail);
        });
}

fn rail(rail: &mut ChildSpawnerCommands) {
    rail.spawn((ui::text("", 15.0, theme::PAPER), RailLine));
    rail.spawn((
        ui::text("How a fight goes", 15.0, theme::YELLOW),
        Rule::Fight.anchor(),
    ));
    rail.spawn(lay_out::filling(lay_out::file(0.0)));
    for (label, control) in [
        ("Seal the hand", ContactControl::Seal),
        ("Leave it to the engine", ContactControl::Engine),
        ("Start over", ContactControl::Reset),
        ("Pass", ContactControl::Pass),
        ("Draft the engagement", ContactControl::Draft),
    ] {
        ui::button(rail, label, OrganizerAction::Contact(control));
    }
    rail.spawn((ui::text("", 13.0, theme::YELLOW), TextPart::Message));
}

/// What the table is printed with.
#[derive(SystemParam)]
pub(super) struct Printer<'w> {
    theme: Res<'w, Theme>,
    fonts: Res<'w, InterfaceFonts>,
    prints: Res<'w, CardPrints>,
    pictures: Res<'w, ContactPrints>,
}

impl Printer<'_> {
    fn press(&self) -> Press<'_> {
        Press {
            theme: &self.theme,
            fonts: &self.fonts,
            prints: &self.prints,
        }
    }
}

/// Lays the felt again when a card was loaded or played, and moves the cards that changed place.
pub(super) fn lay(
    mut commands: Commands,
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    position: Navigation,
    printer: Printer,
    mut felts: Query<(Entity, &mut Felt)>,
    cards: Query<&PlayCard>,
    mut focus: ResMut<InputFocus>,
) {
    let open = position.inspector() == OrganizerInspector::Contact;
    let offer = contact::live_offer(&client, &session).filter(|_| open);
    for (entity, mut felt) in &mut felts {
        let next = offer.map(|_| client.contact.clone());
        if felt.laid == next {
            continue;
        }
        let before = felt.laid.take();
        felt.laid.clone_from(&next);
        let held = focus.get().and_then(|held| cards.get(held).ok()).copied();
        commands.entity(entity).despawn_related::<Children>();
        let Some(offer) = offer else {
            continue;
        };
        let mut hand = Vec::new();
        commands.entity(entity).with_children(|felt| {
            let place = client
                .view
                .as_ref()
                .map_or("", |view| contact::site_name(view, offer.site));
            let mut deal = Deal {
                printer: &printer,
                offer,
                table: &client.contact,
                before: before.as_ref(),
                hand: &mut hand,
            };
            match (deal.table.stage, deal.table.progress(offer, false)) {
                (ContactStage::Fighting, Some(progress)) => deal.fight(felt, &progress),
                _ => deal.loading(felt, place),
            }
        });
        // The card that held the keyboard was laid again with the rest: hand the keyboard to it, or to the
        // one that stands where it stood.
        if let Some(held) = held {
            let next = hand
                .iter()
                .find(|(position, _)| *position >= held.position)
                .or(hand.last());
            if let Some((_, entity)) = next {
                focus.set(*entity, FocusCause::Navigated);
            }
        }
    }
}

/// One laying of the felt.
struct Deal<'a> {
    printer: &'a Printer<'a>,
    offer: &'a OrganizerEngagementOffer,
    table: &'a ContactTable,
    /// The table as it was laid last, for what has moved since.
    before: Option<&'a ContactTable>,
    /// The cards laid that take the keyboard, in order.
    hand: &'a mut Vec<(u8, Entity)>,
}

/// The seconds between two cards of a deal.
const DEAL_BEAT: f32 = 0.045;

fn heading(parent: &mut ChildSpawnerCommands, words: impl Into<String>, size: f32) {
    heading_in(parent, words, size, theme::PAPER);
}

/// Words in the poster face. The text's own face is replaced, since a bundle holds one.
fn heading_in(
    parent: &mut ChildSpawnerCommands,
    words: impl Into<String>,
    size: f32,
    color: Color,
) {
    parent
        .spawn(ui::text(words, size, color))
        .insert(ObserverFontRole::Display);
}

/// How a card lies in a fanned hand of `count`, `at` from the left.
fn fanned(at: usize, count: usize) -> Pose {
    let middle = (small(count) - 1.0) / 2.0;
    let from_middle = small(at) - middle;
    Pose::FLAT
        .at(0.0, from_middle * from_middle * 2.5)
        .turned(from_middle * 2.2)
}

/// A count of cards as a length. No hand or deck comes near the bound.
fn small(count: usize) -> f32 {
    f32::from(u8::try_from(count).unwrap_or(u8::MAX))
}

impl Deal<'_> {
    fn face(&self, card: &EngagementCard) -> CardFaceSpec {
        face(card, &self.printer.pictures)
    }

    /// A card that can be pressed, in a place of its own.
    fn card(
        &mut self,
        parent: &mut ChildSpawnerCommands,
        position: u8,
        card: &EngagementCard,
        (rest, lift): (Pose, Pose),
        motion: CardMotion,
    ) {
        let spec = self.face(card);
        let press = self.printer.press();
        let entity = parent
            .spawn((
                widgets::pressable(),
                ActionButton(OrganizerAction::Contact(ContactControl::Pick(position))),
                PlayCard {
                    position,
                    rest,
                    lift,
                },
                ObserverFocusTarget::action(None),
                lay_out::card_place(),
                Name::new(contact::card_words(card)),
                DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
            ))
            .with_children(|place| {
                card_face::print_face(place, press, &spec, motion);
            })
            .id();
        self.hand.push((position, entity));
    }

    fn loading(&mut self, felt: &mut ChildSpawnerCommands, place: &str) {
        heading(felt, QUESTION, 22.0);
        felt.spawn(ui::text(
            format!(
                "{place} · period {} · against City PD. Press a card to load it. Press it again to take it out.",
                self.offer.period
            ),
            14.0,
            theme::GRAY,
        ));
        felt.spawn(lay_out::scrolling(lay_out::filling(lay_out::spread(12.0))))
            .with_children(|deck| {
                for (at, card) in self.offer.deck.iter().enumerate() {
                    let Ok(position) = u8::try_from(at) else {
                        break;
                    };
                    if self.table.hand.contains(&position) {
                        deck.spawn(lay_out::empty_place(&self.printer.theme));
                        continue;
                    }
                    let motion = match self.before {
                        // It has just come back from the hand.
                        Some(before) if before.hand.contains(&position) => CardMotion::dealt(
                            Pose::FLAT.at(0.0, 180.0).turned(-6.0),
                            Pose::FLAT,
                            Gait::Thrown,
                            0.0,
                        ),
                        Some(_) => CardMotion::lying(Pose::FLAT),
                        None => CardMotion::dealt(
                            Pose::FLAT.at(-420.0, 260.0).turned(-24.0),
                            Pose::FLAT,
                            Gait::Thrown,
                            small(at) * DEAL_BEAT,
                        ),
                    };
                    let lift = Pose::FLAT.at(0.0, -10.0).turned(-1.5).scaled(1.05);
                    self.card(deck, position, card, (Pose::FLAT, lift), motion);
                }
            });
        heading(
            felt,
            format!(
                "Our hand · {} of {ENGAGEMENT_HAND_MAX}",
                self.table.hand.len()
            ),
            18.0,
        );
        felt.spawn(lay_out::high(lay_out::rank(12.0), CARD_HEIGHT))
            .with_children(|tray| {
                let held = self.table.hand.clone();
                for slot in 0..ENGAGEMENT_HAND_MAX {
                    let Some(position) = held.get(slot).copied() else {
                        tray.spawn(lay_out::empty_place(&self.printer.theme));
                        continue;
                    };
                    let Some(card) = self.offer.deck.get(usize::from(position)).copied() else {
                        continue;
                    };
                    let rest = Pose::FLAT.turned(if slot % 2 == 0 { -1.2 } else { 1.0 });
                    let fresh = self
                        .before
                        .is_some_and(|before| !before.hand.contains(&position));
                    let motion = if fresh {
                        CardMotion::dealt(
                            Pose::FLAT.at(0.0, -200.0).turned(9.0).scaled(1.1),
                            rest,
                            Gait::Thrown,
                            0.0,
                        )
                    } else {
                        CardMotion::lying(rest)
                    };
                    let lift = rest.at(0.0, -12.0).scaled(1.05);
                    self.card(tray, position, &card, (rest, lift), motion);
                }
            });
    }

    fn fight(&mut self, felt: &mut ChildSpawnerCommands, progress: &EngagementProgress) {
        let turns_before = self
            .before
            .filter(|before| before.stage == ContactStage::Fighting)
            .and_then(|before| before.progress(self.offer, false))
            .map_or(0, |progress| progress.turns.len());
        self.across(felt, progress);
        let deciding: &[EngagementLane] = match &progress.status {
            EngagementStatus::AwaitingMovement { round, .. } => round.deciding_lanes(),
            EngagementStatus::Finished(_) => &[],
        };
        felt.spawn(lay_out::stretched(lay_out::filling(lay_out::rank(10.0))))
            .with_children(|lanes| {
                for lane in EngagementLane::ALL {
                    self.lane(
                        lanes,
                        progress,
                        lane,
                        deciding.contains(&lane),
                        turns_before,
                    );
                }
            });
        match &progress.status {
            EngagementStatus::AwaitingMovement { open, .. } => self.own_hand(felt, open),
            EngagementStatus::Finished(result) => outcome(felt, result),
        }
    }

    /// The State's side of the table: its hand, face down until we hold Eyes.
    fn across(&self, felt: &mut ChildSpawnerCommands, progress: &EngagementProgress) {
        let played: Vec<u8> = progress
            .turns
            .iter()
            .filter(|turn| turn.side == EngagementSide::State)
            .filter_map(|turn| match turn.act {
                EngagementAct::Play(position) => Some(position),
                EngagementAct::Pass => None,
            })
            .collect();
        let seen = progress.state_hand_visible();
        felt.spawn(lay_out::high(lay_out::rank(8.0), CARD_HEIGHT * BACK_SCALE))
            .with_children(|hand| {
                hand.spawn(ui::text(
                    if seen {
                        "We hold Eyes:\nthe State's hand"
                    } else {
                        "The State's hand,\nface down"
                    },
                    14.0,
                    theme::GRAY,
                ));
                for (at, card) in progress.state_hand.iter().enumerate() {
                    if u8::try_from(at).is_ok_and(|at| played.contains(&at)) {
                        continue;
                    }
                    let press = self.printer.press();
                    if seen {
                        let spec = self.face(card);
                        hand.spawn(lay_out::strip_place()).with_children(|place| {
                            card_face::print_strip(
                                place,
                                press,
                                &spec,
                                CardMotion::lying(Pose::FLAT),
                            );
                        });
                    } else {
                        hand.spawn(lay_out::small_place(BACK_SCALE))
                            .with_children(|place| {
                                card_face::print_back(
                                    place,
                                    press,
                                    CardBack::Steel,
                                    BACK_SCALE,
                                    CardMotion::lying(Pose::FLAT),
                                );
                            });
                    }
                }
            });
    }

    fn lane(
        &self,
        lanes: &mut ChildSpawnerCommands,
        progress: &EngagementProgress,
        lane: EngagementLane,
        decides: bool,
        turns_before: usize,
    ) {
        let press = self.printer.press();
        lanes
            .spawn(lay_out::lane(&self.printer.theme, decides))
            .with_children(|column| {
                self.lane_side(
                    column,
                    progress,
                    (EngagementSide::State, lane),
                    turns_before,
                );
                column
                    .spawn((lay_out::rank(8.0), Rule::Lane(lane).anchor()))
                    .with_children(|head| {
                        let mut mark = press.prints.glyph(suit(lane));
                        mark.color = if decides { theme::YELLOW } else { theme::GRAY };
                        head.spawn((lay_out::glyph_place(26.0), mark));
                        heading_in(
                            head,
                            lane.label().to_uppercase(),
                            22.0,
                            if decides { theme::YELLOW } else { theme::PAPER },
                        );
                        head.spawn(ui::text(
                            if decides {
                                "decides this round"
                            } else {
                                lane_is(lane)
                            },
                            13.0,
                            theme::GRAY,
                        ));
                    });
                self.lane_side(
                    column,
                    progress,
                    (EngagementSide::Movement, lane),
                    turns_before,
                );
            });
    }

    /// One side's cards in a lane, in the order they were played. The ones played since the table was laid
    /// last come in: ours thrown down by hand, the State's fed in.
    fn lane_side(
        &self,
        column: &mut ChildSpawnerCommands,
        progress: &EngagementProgress,
        (side, lane): (EngagementSide, EngagementLane),
        turns_before: usize,
    ) {
        let press = self.printer.press();
        column
            .spawn(if side == EngagementSide::State {
                lay_out::footed(lay_out::filling(lay_out::spread(5.0)))
            } else {
                lay_out::filling(lay_out::spread(5.0))
            })
            .with_children(|cards| {
                let played = |turn: &EngagementTurn| {
                    turn.side == side && turn.card.as_ref().is_some_and(|card| card.lane() == lane)
                };
                if !progress.turns.iter().any(played) {
                    cards.spawn(ui::text(
                        match side {
                            EngagementSide::State => "The State",
                            EngagementSide::Movement => "Ours",
                        },
                        13.0,
                        theme::FAINT,
                    ));
                }
                let mut beat = 0.0;
                for (at, turn) in progress.turns.iter().enumerate() {
                    let fresh = at >= turns_before;
                    if fresh && turn.card.is_some() {
                        beat += 0.12;
                    }
                    let Some(card) = turn
                        .card
                        .as_ref()
                        .filter(|card| turn.side == side && card.lane() == lane)
                    else {
                        continue;
                    };
                    let motion = match (fresh, side) {
                        (false, _) => CardMotion::lying(Pose::FLAT),
                        (true, EngagementSide::Movement) => CardMotion::dealt(
                            Pose::FLAT.at(0.0, 240.0).turned(10.0).scaled(1.25),
                            Pose::FLAT,
                            Gait::Thrown,
                            beat - 0.12,
                        ),
                        (true, EngagementSide::State) => CardMotion::dealt(
                            Pose::FLAT.at(0.0, -200.0),
                            Pose::FLAT,
                            Gait::Fed,
                            beat + 0.1,
                        ),
                    };
                    let spec = self.face(card);
                    cards.spawn(lay_out::strip_place()).with_children(|place| {
                        card_face::print_strip(place, press, &spec, motion);
                    });
                }
            });
    }

    /// Our hand, fanned: a card that can be played stands up, and a card that can't is tucked away.
    fn own_hand(&mut self, felt: &mut ChildSpawnerCommands, open: &[u8]) {
        let held: Vec<(u8, EngagementCard)> = open
            .iter()
            .filter_map(|position| {
                let deck = self.table.hand.get(usize::from(*position))?;
                Some((*position, *self.offer.deck.get(usize::from(*deck))?))
            })
            .collect();
        let sealed_now = self
            .before
            .is_none_or(|before| before.stage == ContactStage::Loading);
        felt.spawn(lay_out::high(
            lay_out::centred(lay_out::rank(4.0)),
            CARD_HEIGHT - 26.0,
        ))
        .with_children(|hand| {
            for (at, (position, card)) in held.iter().enumerate() {
                let rest = fanned(at, held.len());
                let lift = Pose::FLAT.at(0.0, -30.0).scaled(1.1);
                let motion = if sealed_now {
                    CardMotion::dealt(
                        Pose::FLAT.at(0.0, 240.0),
                        rest,
                        Gait::Thrown,
                        small(at) * DEAL_BEAT,
                    )
                } else {
                    CardMotion::lying(rest)
                };
                self.card(hand, *position, card, (rest, lift), motion);
            }
        });
    }
}

/// The State's cards face down are shown at this share of a card's size.
const BACK_SCALE: f32 = 0.3;

/// How the fight came out: a stamp, and what it means in words.
fn outcome(felt: &mut ChildSpawnerCommands, result: &EngagementResult) {
    let color = match result.outcome {
        EngagementOutcome::Clean => theme::GREEN,
        EngagementOutcome::Costly => theme::YELLOW,
        EngagementOutcome::Blown => theme::RED,
        EngagementOutcome::Aborted => theme::GRAY,
    };
    felt.spawn(lay_out::high(lay_out::rank(28.0), 170.0))
        .with_children(|row| {
            row.spawn((
                lay_out::stamp_box(),
                BorderColor::all(color),
                CardMotion::dealt(
                    Pose::FLAT.turned(-14.0).scaled(2.4),
                    Pose::FLAT.turned(-6.0),
                    Gait::Stamped,
                    0.35,
                ),
            ))
            .with_children(|stamp| {
                heading_in(stamp, result.outcome.label().to_uppercase(), 46.0, color);
            });
            row.spawn(lay_out::filling(lay_out::file(6.0)))
                .with_children(|words| {
                    words.spawn(ui::text(contact::proof_line(result), 16.0, theme::PAPER));
                    words.spawn(ui::text(contact::outcome_lines(result), 14.0, theme::GRAY));
                });
        });
}

/// The rail's words: who we face while we load, and where the fight stands once it is joined.
pub(super) fn paint_rail(
    client: Res<OrganizerClient>,
    session: Res<ObserverSession>,
    position: Navigation,
    mut lines: Query<&mut Text, With<RailLine>>,
) {
    if position.inspector() != OrganizerInspector::Contact {
        return;
    }
    let words = contact::live_offer(&client, &session).map_or_else(
        || {
            "No engagement is dealt at the live period. Return Live, in a campaign that plays agitation."
                .to_owned()
        },
        |offer| {
            let table = &client.contact;
            match (table.stage, table.progress(offer, false)) {
                (ContactStage::Fighting, Some(progress)) => standing(&progress),
                _ => format!(
                    "{}\n\nA sealed hand is final, with no starting over.",
                    contact::state_words(offer)
                ),
            }
        },
    );
    for mut line in &mut lines {
        line.set_if_neq(Text::new(&words));
    }
}

/// The three rounds with whose each was, whose move it is, and the odds the State last drew from.
fn standing(progress: &EngagementProgress) -> String {
    let now = match &progress.status {
        EngagementStatus::AwaitingMovement { round, .. } => Some(*round),
        EngagementStatus::Finished(_) => None,
    };
    let mut words = String::new();
    for round in EngagementRound::ALL {
        let won = progress
            .rounds
            .iter()
            .find_map(|(decided, won)| (*decided == round).then_some(*won));
        let stands = match won {
            Some(true) => "ours",
            Some(false) => "the State's",
            None if now == Some(round) => "our move",
            None => "to come",
        };
        words.push_str(round.label());
        words.push_str(" · ");
        words.push_str(stands);
        words.push('\n');
    }
    words.push('\n');
    contact::append_last_draw(&mut words, progress);
    if now.is_some() {
        words.push_str(
            "\nPress a card to play it. Pass to wait out the round. A pass in Approach refuses battle.",
        );
    }
    words
}

/// Lifts the card under the pointer, and lays it back.
pub(super) fn lift(
    mut cards: Query<
        (Entity, &Interaction, &PlayCard, &Children, &mut ZIndex),
        Changed<Interaction>,
    >,
    mut drawings: Query<&mut CardMotion, With<CardDrawing>>,
    mut commands: Commands,
) {
    for (_, interaction, card, children, mut order) in &mut cards {
        if *interaction == Interaction::Hovered && order.0 == 0 {
            commands.trigger(CardCue::Lifted);
        }
        let (pose, height) = match interaction {
            Interaction::None => (card.rest, 0),
            Interaction::Hovered => (card.lift, 5),
            Interaction::Pressed => (card.lift.scaled(0.98), 5),
        };
        order.set_if_neq(ZIndex(height));
        for child in children {
            if let Ok(mut drawing) = drawings.get_mut(*child) {
                if drawing.destination() != pose {
                    drawing.send(pose);
                }
            }
        }
    }
}

type Inspector = (With<OrganizerInspectorRoot>, Without<ReadingRegion>);
type Hint = (Without<OrganizerInspectorRoot>, Without<ReadingRegion>);

/// The table takes the whole window under the masthead, and stands where the reading of the other boards does.
fn make_room(
    position: Navigation,
    mut inspectors: Query<&mut Node, Inspector>,
    mut readings: Query<(Entity, &ReadingRegion, &mut Node), Without<OrganizerInspectorRoot>>,
    mut hints: Query<(&ScrollHint, &mut Node), Hint>,
) {
    let at_table = position.inspector() == OrganizerInspector::Contact;
    let (side, foot) = if at_table {
        (percent(1.5), px(12))
    } else {
        (percent(14), px(48))
    };
    for mut node in &mut inspectors {
        if node.left != side {
            node.left = side;
            node.right = side;
            node.bottom = foot;
        }
    }
    let display = if at_table {
        Display::None
    } else {
        Display::Flex
    };
    for (reading, region, mut node) in &mut readings {
        if *region != ReadingRegion::OrganizerInspector || node.display == display {
            continue;
        }
        node.display = display;
        for (hint, mut node) in &mut hints {
            if hint.0 == reading {
                node.display = display;
            }
        }
    }
}

/// The kit moves things as the player set it.
fn follow_motion(ui: Option<Res<ObserverUiState>>, mut motion: ResMut<Motion>) {
    let next = if ui.is_some_and(|ui| ui.reduced_motion) {
        Motion::Reduced
    } else {
        Motion::Full
    };
    motion.set_if_neq(next);
}

pub(super) fn install(app: &mut App) {
    load_prints(app);
    app.init_resource::<Motion>().add_systems(
        Update,
        (
            follow_motion,
            lay_boards,
            make_room,
            lay.run_if(resource_exists::<CardPrints>),
            paint_rail,
            lift,
        )
            .chain()
            .in_set(ObserverSet::Paint),
    );
}
