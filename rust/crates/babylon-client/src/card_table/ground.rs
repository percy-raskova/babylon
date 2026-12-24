//! The ground the groups stand on: where each group's pull puts it, and the well of each side.
//!
//! A side's well is as deep as all it pulls with (drawn by its square root, so that a weak side's
//! well still shows), and the board inks it in the side's colour, the same as its count over a
//! group. A group stands nearer to a side the more that side pulls and the less the others do. A
//! group nobody pulls on stands in the middle.

use babylon_card_table::{Board, Group, Stand};
use babylon_interface::kit::card_table as lay_out;
use babylon_interface::theme::{ColorToken, ThemedBackground, TypeStyle};
use bevy::prelude::*;

use super::aim::Sight;
use super::play::Table;
use super::press::Printer;
use super::TableSet;
use crate::classes::scene;
use crate::classes::standing::{BodyKind, Standing, WellKind};
use crate::classes::wells::{ParticleBall, StandingModel};
use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::observer_theme as theme;

/// The pull of nobody, which keeps a group with a weak pull on it near the middle.
const NOBODY: f32 = 0.4;
/// The least room between the middles of two balls, so that a slip fits between them.
const ROOM: f32 = 2.95;
/// The times every pair makes room for each other.
const PUSHES: u8 = 30;
/// The side of the table a well is.
const fn side(kind: WellKind) -> Stand {
    match kind {
        WellKind::GoingAlong => Stand::Order,
        WellKind::Fascism => Stand::Fash,
        WellKind::Movement => Stand::Us,
    }
}

/// What a side pulls with, on one group.
fn pull(board: &Board, group: Group, kind: WellKind) -> u8 {
    let pull = board.pull(group);
    match kind {
        WellKind::GoingAlong => pull.order(),
        WellKind::Fascism => pull.fash(),
        WellKind::Movement => pull.us(),
    }
}

/// All a side pulls with, on every group.
pub(super) fn whole_pull(board: &Board, kind: WellKind) -> u16 {
    Group::ALL
        .into_iter()
        .map(|group| u16::from(pull(board, group, kind)))
        .sum()
}

/// Where each group stands on the plate, in the order of [`Group::ALL`].
pub(super) fn places(board: &Board) -> Vec<Vec2> {
    let mut places: Vec<Vec2> = Group::ALL
        .into_iter()
        .map(|group| {
            let (toward, all) =
                WellKind::ALL
                    .into_iter()
                    .fold((Vec2::ZERO, NOBODY), |(toward, all), kind| {
                        let pull = f32::from(pull(board, group, kind));
                        (toward + kind.centre() * pull, all + pull)
                    });
            toward / all
        })
        .collect();
    for _ in 0..PUSHES {
        for first in 0..places.len() {
            for second in first + 1..places.len() {
                let gap = places[second] - places[first];
                if gap.length() < ROOM {
                    let push = gap.normalize_or(Vec2::X) * (ROOM - gap.length()) * 0.5;
                    places[first] -= push;
                    places[second] += push;
                }
            }
        }
    }
    places
}

/// The ink of each ball by whom its group stands with.
#[derive(Resource)]
pub(super) struct Inks {
    pub(super) us: Handle<StandardMaterial>,
    order: Handle<StandardMaterial>,
    pub(super) fash: Handle<StandardMaterial>,
    torn: Handle<StandardMaterial>,
}

fn setup(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(Inks {
        us: materials.add(scene::solid(theme::PRINT_RED)),
        order: materials.add(scene::solid(theme::CLASS_OWNER)),
        fash: materials.add(scene::solid(theme::PRINT)),
        torn: materials.add(scene::solid(theme::SHEET_SHADE)),
    });
}

/// Inks each ball by whom its group stands with, and leaves it bare while nobody has it.
fn ink_the_balls(
    table: Res<Table>,
    inks: Res<Inks>,
    mut balls: Query<(&ParticleBall, &mut MeshMaterial3d<StandardMaterial>)>,
) {
    for (ball, mut ink) in &mut balls {
        let next = match table.board.stand(Group::ALL[ball.0]) {
            Stand::Us => &inks.us,
            Stand::Order => &inks.order,
            Stand::Fash => &inks.fash,
            Stand::Torn => &inks.torn,
        };
        if ink.0 != *next {
            ink.0 = next.clone();
        }
    }
}

/// What a sign on the board stands over.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sign {
    /// The well of a side.
    Well(WellKind),
    /// The place of Φ: the sign that look and feel draws goes here.
    Phi,
}

/// Writes the signs: whose well each is and how hard it pulls, and Φ's.
fn write_the_signs(
    mut commands: Commands,
    table: Res<Table>,
    printer: Printer,
    signs: Query<(Entity, &Sign)>,
    mut written: Local<Option<[u16; 3]>>,
) {
    if signs.is_empty() {
        for sign in WellKind::ALL.map(Sign::Well).into_iter().chain([Sign::Phi]) {
            let mut node = lay_out::headed(lay_out::file(0.0), 0.0);
            node.align_items = AlignItems::Center;
            commands.spawn((
                sign,
                KitSurface(SurfaceId::CardTable),
                node,
                Visibility::Hidden,
                Pickable::IGNORE,
            ));
        }
        *written = None;
        return;
    }
    let pulls = WellKind::ALL.map(|kind| whole_pull(&table.board, kind));
    if *written == Some(pulls) {
        return;
    }
    *written = Some(pulls);
    for (entity, sign) in &signs {
        commands.entity(entity).despawn_related::<Children>();
        commands.entity(entity).with_children(|on| match sign {
            Sign::Phi => {
                printer.sign(on, PHI, ColorToken::Print, "Φ");
                on.spawn((
                    lay_out::rank(0.0),
                    BackgroundColor(printer.theme.color(ColorToken::Paper)),
                    ThemedBackground(ColorToken::Paper),
                    Pickable::IGNORE,
                ))
                .with_children(|on| {
                    let name = "Imperial rent";
                    printer.line(on, TypeStyle::BodySmStrong, ColorToken::Print, name);
                });
            }
            Sign::Well(kind) => {
                let (name, ground, ink) = match side(*kind) {
                    Stand::Us => ("You", ColorToken::PrintRed, ColorToken::Paper),
                    Stand::Fash => ("The fascists", ColorToken::Print, ColorToken::Paper),
                    Stand::Order | Stand::Torn => {
                        ("The order", ColorToken::Gold, ColorToken::OnGold)
                    }
                };
                let mut plate = lay_out::rank(8.0);
                plate.padding = UiRect::axes(px(10.0), px(3.0));
                on.spawn((
                    plate,
                    BackgroundColor(printer.theme.color(ground)),
                    ThemedBackground(ground),
                    Pickable::IGNORE,
                ))
                .with_children(|on| {
                    printer.line(on, TypeStyle::CardHeading, ink, name);
                    let count = whole_pull(&table.board, *kind).to_string();
                    printer.line(on, TypeStyle::CardHeading, ink, &count);
                });
            }
        });
    }
}

/// Keeps each sign over its place: a well's past its far side from the middle, Φ's over the
/// point its lines run from.
fn hold_the_signs(
    sight: Sight,
    model: Res<StandingModel>,
    mut signs: Query<(&Sign, &ComputedNode, &mut Node, &mut Visibility)>,
) {
    let (Some(standing), Some(room)) = (model.standing(), sight.room()) else {
        return;
    };
    let depths = standing.depths();
    for (sign, computed, mut node, mut shown) in &mut signs {
        let size = computed.size() * computed.inverse_scale_factor();
        let middle = match sign {
            Sign::Phi => sight
                .of(BodyKind::Phi.place())
                .map(|at| at - Vec2::Y * size.y * 0.42),
            Sign::Well(kind) => {
                let at = Vec2::from_angle(aside(*kind)).rotate(kind.centre()) * 1.42;
                sight.of(Vec3::new(at.x, Standing::height(depths, at), at.y))
            }
        };
        let Some(middle) = middle.filter(|_| size.min_element() > 0.0) else {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        };
        let least = room.min + EDGE;
        let corner = (middle - size * 0.5).clamp(least, (room.max - size - EDGE).max(least));
        let next = (px(corner.x), px(corner.y));
        if (node.left, node.top) != next {
            (node.left, node.top) = next;
        }
        shown.set_if_neq(Visibility::Inherited);
    }
}

/// How far round the plate a well's sign stands from it, in radians: the two far wells' signs
/// come nearer to the player, clear of the key and of the people between them.
const fn aside(kind: WellKind) -> f32 {
    match kind {
        WellKind::GoingAlong => -0.55,
        WellKind::Fascism => 0.55,
        WellKind::Movement => 0.0,
    }
}

/// The size of Φ's sign, in logical pixels.
const PHI: f32 = 104.0;

/// The room a sign keeps from the edge of the board.
const EDGE: Vec2 = Vec2::splat(26.0);

/// The depth a well is drawn with, as the hours the plate measures wells in: the square root of
/// the pull.
pub(super) fn drawn_hours(board: &Board, kind: WellKind) -> u64 {
    (u64::from(whole_pull(board, kind)) * 1_000_000).isqrt()
}

pub(super) fn install(app: &mut App) {
    app.add_systems(Startup, setup)
        .add_systems(Update, write_the_signs.in_set(TableSet::Lay))
        .add_systems(
            PostUpdate,
            (ink_the_balls, hold_the_signs)
                .before(bevy::transform::TransformSystems::Propagate)
                .before(bevy::ui::UiSystems::Layout),
        );
}

#[cfg(test)]
mod tests {
    use babylon_card_table::{Game, Group, Setup};

    use super::{places, pull, ROOM};
    use crate::classes::standing::WellKind;

    #[test]
    fn a_group_stands_nearest_the_side_that_pulls_it_hardest_and_nobody_hides_anybody() {
        for seed in 0..40 {
            let game = Game::new(&format!("ground{seed}"), &Setup::default());
            let places = places(&game.board);
            for (at, group) in Group::ALL.into_iter().enumerate() {
                let pulls = WellKind::ALL.map(|kind| (pull(&game.board, group, kind), kind));
                let (most, side) = pulls
                    .into_iter()
                    .max_by_key(|(pull, _)| *pull)
                    .expect("there are three sides");
                let rival = pulls
                    .into_iter()
                    .filter(|(_, kind)| *kind != side)
                    .map(|(pull, _)| pull)
                    .max()
                    .expect("there are three sides");
                if most >= rival + 3 {
                    let nearest = WellKind::ALL
                        .into_iter()
                        .min_by(|a, b| {
                            let far = |kind: &WellKind| places[at].distance(kind.centre());
                            far(a).total_cmp(&far(b))
                        })
                        .expect("there are three sides");
                    assert_eq!(nearest, side, "{} in ground{seed}", group.name());
                }
                for other in &places[at + 1..] {
                    assert!(places[at].distance(*other) > ROOM * 0.9, "ground{seed}");
                }
            }
        }
    }
}
