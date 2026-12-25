//! Doctrine as a table of pamphlets: the four lines we can declare, laid out from their first node to
//! their last, and across from us the State's own tree, face down until a node of it is used against us.
//!
//! A pamphlet says how its node stands for us, what it takes and what it opens. A press on one we can
//! declare or study drafts the declaration, which is then reviewed and confirmed like every other ruling.

use super::doctrine::{self, Standing, Trunk, QUESTION, TITLE};
use super::doctrine_tips::Told;
use super::table_room::{self, TableRoom};
use super::ui::{self, ActionButton, DetailControls, OrganizerAction, TextPart};
use super::{board, OrganizerClient, OrganizerInspector};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::kit_surface::KitSurface;
use crate::navigation::{GodMode, Navigation, Perspective};
use crate::observer::ObserverSession;
use crate::observer_focus::ObserverFocusTarget;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::ui as widgets;
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::kit::{CardCue, CardMotion, Pose};
use babylon_interface::theme::{
    CardBack, CardPrints, CardStock, ColorToken, Glyph, PrintedGlyph, PrintedStock, SheetLight,
};
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    self as practice_contract, OrganizerStateNodeUse, TreeNode, BINDING_MEETINGS,
    LABOUR_ARISTOCRACY_THESIS, SOCIAL_INVESTIGATION,
};
use bevy::picking::hover::Hovered;
use bevy::prelude::*;

/// A node of our tree, as a pamphlet that can be pressed.
#[derive(Component)]
#[require(PrintedStock = PrintedStock { stock: CardStock::Pamphlet, light: SheetLight::Shaded }, CardMotion = CardMotion::lying(Pose::FLAT))]
pub(super) struct Pamphlet(TreeNode);

/// The line of a pamphlet that says how its node stands.
#[derive(Component)]
pub(super) struct StandingLine(TreeNode);

/// The mark of a pamphlet: its trunk's, or a lock while the node is blocked.
#[derive(Component)]
struct Mark {
    node: TreeNode,
    trunk: Glyph,
}

/// The stamp over a pamphlet we hold.
#[derive(Component)]
struct HeldStamp(TreeNode);

/// What we hold, study and pay, in words.
#[derive(Component)]
pub(super) struct LineNow;

/// The State's side of the table, laid again when a node of its tree is used against us.
#[derive(Component, Default)]
pub(super) struct StateSide {
    laid: Option<Vec<OrganizerStateNodeUse>>,
}

/// What the full view adds about the State's tree.
#[derive(Component)]
struct FullViewLine;

/// The State's files are shown at this share of a card's size.
const FILE_SCALE: f32 = 0.26;

/// The glyph of the trunk that starts at `root`.
fn trunk_glyph(root: &str) -> Glyph {
    match root {
        SOCIAL_INVESTIGATION => Glyph::People,
        BINDING_MEETINGS => Glyph::Speech,
        LABOUR_ARISTOCRACY_THESIS => Glyph::Flag,
        _ => Glyph::Factory,
    }
}

/// Spawns the table beside the reading, once.
pub(super) fn spawn(panel: &mut ChildSpawnerCommands) {
    table_room::boards(panel, OrganizerInspector::Doctrine);
    panel
        .spawn((
            lay_out::filling(lay_out::file(6.0)),
            DetailControls(OrganizerInspector::Doctrine),
            KitSurface(SurfaceId::OrganizerWorkspace),
            Name::new(TITLE),
        ))
        .with_children(|table| {
            table.spawn((lay_out::rank(12.0), StateSide::default()));
            table.spawn((ui::text("", 12.0, theme::GRAY), FullViewLine));
            table
                .spawn(ui::text(QUESTION, 21.0, theme::PAPER))
                .insert(ObserverFontRole::Display);
            table.spawn(lay_out::rank(18.0)).with_children(|row| {
                row.spawn((ui::text("", 14.0, theme::PAPER), LineNow));
                for told in [Told::Declaring, Told::Holding, Told::Paying] {
                    row.spawn((ui::text(told.heading(), 14.0, theme::YELLOW), told.anchor()));
                }
            });
            let catalog = practice_contract::doctrine_tree_catalog();
            table
                .spawn(lay_out::scrolling(lay_out::filling(lay_out::stretched(
                    lay_out::rank(12.0),
                ))))
                .with_children(|trunks| {
                    for trunk in doctrine::TRUNKS {
                        trunks
                            .spawn(lay_out::filling(lay_out::file(8.0)))
                            .with_children(|file| {
                                head(file, &trunk);
                                for node in doctrine::trunk(&catalog, trunk.root) {
                                    pamphlet(file, node, trunk_glyph(trunk.root));
                                }
                            });
                    }
                });
            table.spawn((ui::text("", 13.0, theme::YELLOW), TextPart::Message));
        });
}

/// The name of a trunk, and the trunk it closes.
fn head(file: &mut ChildSpawnerCommands, trunk: &Trunk) {
    file.spawn(lay_out::upright(lay_out::file(0.0), 38.0))
        .with_children(|head| {
            head.spawn(ui::text(trunk.name, 18.0, theme::PAPER))
                .insert(ObserverFontRole::Display);
            head.spawn(ui::text(
                trunk.excludes.unwrap_or_default(),
                12.0,
                theme::GRAY,
            ));
        });
}

fn pamphlet(file: &mut ChildSpawnerCommands, node: &TreeNode, trunk: Glyph) {
    file.spawn((
        widgets::pressable(),
        Pamphlet(node.clone()),
        ActionButton(OrganizerAction::Choose(doctrine::declaration(node))),
        ObserverFocusTarget::action(None),
        lay_out::printed(lay_out::file(1.0), CardStock::Pamphlet),
        Told::Node(node.id.clone()).anchor(),
        DeclaredSurface::new(SurfaceId::OrganizerWorkspace),
    ))
    .with_children(|card| {
        card.spawn(lay_out::rank(8.0)).with_children(|top| {
            top.spawn((
                board::glyph(trunk, 24.0),
                Mark {
                    node: node.clone(),
                    trunk,
                },
            ));
            top.spawn(ui::text(doctrine::node_name(&node.id), 18.0, theme::PRINT))
                .insert(ObserverFontRole::Display);
        });
        card.spawn((ui::text("", 14.0, theme::PRINT), StandingLine(node.clone())))
            .insert(ObserverFontRole::Display);
        card.spawn(ui::text(doctrine::price(node), 13.0, theme::PRINT));
        card.spawn(ui::text(doctrine::lets_us(node), 12.0, theme::PRINT));
        card.spawn((
            // Under the name, which may run the whole width of the pamphlet.
            Node {
                top: px(40.0),
                ..lay_out::pinned(lay_out::file(0.0), 16.0)
            },
            CardMotion::lying(Pose::FLAT.turned(-8.0)),
            Pickable::IGNORE,
        ))
        .with_children(|stamp| {
            stamp
                .spawn((
                    ui::text("", 22.0, theme::play(ColorToken::PrintRed)),
                    HeldStamp(node.clone()),
                ))
                .insert(ObserverFontRole::Display);
        });
    });
}

/// The view the table is of, while the table is open.
fn shown<'a>(
    position: &Navigation,
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<&'a OrganizerView> {
    (position.inspector() == OrganizerInspector::Doctrine)
        .then(|| doctrine::live_view(client, session))
        .flatten()
}

type Words = (
    With<LineNow>,
    Without<StandingLine>,
    Without<FullViewLine>,
    Without<HeldStamp>,
);
type Extra = (
    With<FullViewLine>,
    Without<StandingLine>,
    Without<LineNow>,
    Without<HeldStamp>,
);

/// Writes how each node stands and what we hold.
fn write_line(
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    position: Navigation,
    mut standing: Query<(&StandingLine, &mut Text), Without<HeldStamp>>,
    mut now: Query<&mut Text, Words>,
    mut extra: Query<&mut Text, Extra>,
    mut marks: Query<(&Mark, &mut PrintedGlyph)>,
    mut stamps: Query<(&HeldStamp, &mut Text)>,
) {
    if position.inspector() != OrganizerInspector::Doctrine {
        return;
    }
    let view = shown(&position, &client, &session);
    for (line, mut text) in &mut standing {
        let words = view.map_or_else(String::new, |view| doctrine::standing_words(view, &line.0));
        text.set_if_neq(Text::new(capitalised(&words)));
    }
    for (mark, mut printed) in &mut marks {
        let shut = view.is_some_and(|view| {
            matches!(doctrine::standing(view, &mark.node), Standing::Blocked(_))
        });
        printed.set_if_neq(PrintedGlyph {
            glyph: if shut { Glyph::Lock } else { mark.trunk },
            ink: ColorToken::Print,
        });
    }
    for (stamp, mut text) in &mut stamps {
        let held = view
            .is_some_and(|view| matches!(doctrine::standing(view, &stamp.0), Standing::Held(_)));
        text.set_if_neq(Text::new(if held { "HELD" } else { "" }));
    }
    let words = view.map_or_else(
        || "The doctrine and State trees are read at the live period.".to_owned(),
        doctrine::line_words,
    );
    for mut line in &mut now {
        line.set_if_neq(Text::new(&words));
    }
    let full =
        position.god_mode() == GodMode::On && position.perspective() == Perspective::FullObserver;
    for mut line in &mut extra {
        line.set_if_neq(Text::new(if full { doctrine::FULL_VIEW_NOTE } else { "" }));
    }
}

/// The first letter of `words` as a capital.
fn capitalised(words: &str) -> String {
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// Lays each pamphlet as its node stands: one we hold or can take up lies in the light, and the one
/// that is drafted, or under the pointer, stands out from the others.
fn lay_pamphlets(
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    position: Navigation,
    mut pamphlets: Query<(
        &Hovered,
        &Pamphlet,
        &ActionButton,
        &mut PrintedStock,
        &mut CardMotion,
    )>,
    mut commands: Commands,
) {
    let Some(view) = shown(&position, &client, &session) else {
        return;
    };
    for (under, pamphlet, button, mut printed, mut motion) in &mut pamphlets {
        let held = matches!(doctrine::standing(view, &pamphlet.0), Standing::Held(_));
        let open = !held && ui::enabled(button.0, &client, &session);
        let drafted = button.0 == OrganizerAction::Choose(client.choice());
        let light = if held || open {
            SheetLight::Lit
        } else {
            SheetLight::Shaded
        };
        printed.set_if_neq(PrintedStock {
            stock: CardStock::Pamphlet,
            light,
        });
        let lifted = Pose::FLAT.at(0.0, -4.0);
        let pose = if open && under.0 {
            lifted
        } else if open && drafted {
            Pose::FLAT.at(0.0, -2.0)
        } else {
            Pose::FLAT
        };
        if motion.destination() == pose {
            continue;
        }
        if pose == lifted {
            commands.trigger(CardCue::Lifted);
        }
        motion.send(pose);
    }
}

/// Lays the State's files: a back for a node we do not know, and an open file for one it used on us.
fn lay_state(
    (client, session): (Res<OrganizerClient>, Res<ObserverSession>),
    position: Navigation,
    prints: Res<CardPrints>,
    mut sides: Query<(Entity, &mut StateSide)>,
    mut commands: Commands,
) {
    let used = shown(&position, &client, &session).map(|view| view.state_nodes_used.clone());
    for (entity, mut side) in &mut sides {
        if side.laid == used {
            continue;
        }
        side.laid.clone_from(&used);
        commands.entity(entity).despawn_related::<Children>();
        let Some(used) = &used else {
            continue;
        };
        commands.entity(entity).with_children(|row| {
            row.spawn(lay_out::file(2.0)).with_children(|words| {
                words
                    .spawn(ui::text("THE STATE · CITY PD", 18.0, theme::PAPER))
                    .insert(ObserverFontRole::Display);
                words.spawn((
                    ui::text(Told::State.heading(), 14.0, theme::YELLOW),
                    Told::State.anchor(),
                ));
            });
            for (at, id) in doctrine::state_line().iter().enumerate() {
                let known = used.iter().find(|used| used.node == *id);
                row.spawn(lay_out::filling(lay_out::rank(8.0)))
                    .with_children(|place| file(place, &prints, at + 1, known));
            }
        });
    }
}

fn file(
    place: &mut ChildSpawnerCommands,
    prints: &CardPrints,
    at: usize,
    known: Option<&OrganizerStateNodeUse>,
) {
    let (sheet, words) = known.map_or_else(
        || {
            (
                prints.back(CardBack::Steel),
                format!("{at} · Not known to us"),
            )
        },
        |used| {
            (
                prints.stock(CardStock::Form),
                format!(
                    "{at} · {}\nUsed on us since period {}",
                    doctrine::node_name(&used.node),
                    used.first_period
                ),
            )
        },
    );
    place
        .spawn((
            lay_out::centred(lay_out::small_place(FILE_SCALE)),
            sheet,
            Pickable::IGNORE,
        ))
        .with_children(|sheet| {
            if known.is_some() {
                sheet.spawn(board::glyph(Glyph::Eye, 30.0));
            }
        });
    place
        .spawn(lay_out::filling(lay_out::file(0.0)))
        .with_child(ui::text(words, 13.0, theme::PAPER));
}

pub(super) fn install(app: &mut App) {
    app.add_systems(
        Update,
        (
            lay_state.run_if(resource_exists::<CardPrints>),
            write_line,
            lay_pamphlets,
        )
            .chain()
            .in_set(ObserverSet::Paint)
            .after(TableRoom),
    );
}
