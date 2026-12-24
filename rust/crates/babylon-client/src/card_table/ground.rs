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
use super::fit;
use super::lay::NEWS;
use super::play::Table;
use super::press::Printer;
use super::TableSet;
use crate::classes::scene;
use crate::classes::standing::{BodyKind, Standing, WellKind, FRONT};
use crate::classes::wells::{ParticleBall, StandingModel};
use crate::decision_surface::SurfaceId;
use crate::kit_surface::KitSurface;
use crate::observer_theme as theme;

/// The pull of nobody, which keeps a group with a weak pull on it near the middle.
const NOBODY: f32 = 0.4;
/// The least room between the middles of two balls, so that a slip fits between them.
const ROOM: f32 = 2.8;
/// How much shorter a step away from the player looks than a step aside, from where they sit.
const LOOKS_SHORT: f32 = 0.8;
/// The times every pair makes room for each other.
const PUSHES: u8 = 80;
/// How far each group leans to a side before they make room, so that groups that the same side
/// pulls don't stand in one line through its well and off the plate.
const LEANS: [f32; 6] = [-0.5, 0.4, -0.3, 0.3, -0.4, 0.5];
/// How far from the middle people stand: toward the player, away from the player, and to each
/// side. The window shows no more of the plate.
const NEAR: f32 = 4.2;
const FAR: f32 = 3.4;
const ASIDE: f32 = 6.6;
/// How far away they stand under Φ's sign, and how wide of the middle that is.
const UNDER_PHI: f32 = 2.0;
const PHI_WIDE: f32 = 1.6;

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
        .zip(LEANS)
        .map(|(at, lean)| in_view(at + Vec2::from_angle(FRONT).perp() * lean))
        .collect();
    let toward = Vec2::from_angle(FRONT);
    for _ in 0..PUSHES {
        for first in 0..places.len() {
            for second in first + 1..places.len() {
                let gap = places[second] - places[first];
                let gap = Vec2::new(gap.dot(toward) * LOOKS_SHORT, gap.dot(toward.perp()));
                if gap.length() < ROOM {
                    let push = gap.normalize_or(Vec2::Y) * (ROOM - gap.length()) * 0.5;
                    let push = toward * push.x / LOOKS_SHORT + toward.perp() * push.y;
                    places[first] -= push;
                    places[second] += push;
                }
            }
        }
        for place in &mut places {
            *place = in_view(*place);
        }
    }
    places
}

/// The nearest place to `at` that the window shows and Φ's sign doesn't cover.
fn in_view(at: Vec2) -> Vec2 {
    let toward = Vec2::from_angle(FRONT);
    let aside = at.dot(toward.perp()).clamp(-ASIDE, ASIDE);
    let far = if aside.abs() < PHI_WIDE {
        UNDER_PHI
    } else {
        FAR
    };
    toward * at.dot(toward).clamp(-far, NEAR) + toward.perp() * aside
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

/// Keeps each sign at its place: Φ's over the point its lines run from, and a well's beyond its
/// far side from the middle, where it covers nobody.
pub(super) fn hold_the_signs(
    sight: Sight,
    model: Res<StandingModel>,
    mut signs: Query<(&Sign, &ComputedNode, &mut Node, &mut Visibility)>,
) {
    let (Some(standing), Some(room)) = (model.standing(), sight.room()) else {
        return;
    };
    let Some(balls) = sight.balls(standing, true) else {
        return;
    };
    let depths = standing.depths();
    let mut kept: Vec<Rect> = kept(room).into_iter().chain(balls).collect();
    let mut found: Vec<_> = signs.iter_mut().collect();
    // Φ's sign stays where it is, and the others make way for it.
    found.sort_by_key(|(sign, ..)| match sign {
        Sign::Phi => 0,
        Sign::Well(WellKind::GoingAlong) => 1,
        Sign::Well(WellKind::Fascism) => 2,
        Sign::Well(WellKind::Movement) => 3,
    });
    for (sign, computed, node, shown) in &mut found {
        let size = computed.size() * computed.inverse_scale_factor();
        let places: Option<Vec<Rect>> = sign_places(**sign)
            .into_iter()
            .map(|at| match sign {
                Sign::Phi => {
                    let at = sight.of(at)? - Vec2::Y * size.y * 0.42;
                    Some(within(at, size, room))
                }
                Sign::Well(_) => {
                    let at = Vec3::new(at.x, Standing::height(depths, at.xz()), at.z);
                    Some(within(sight.of(at)?, size, room))
                }
            })
            .collect();
        let place = places.and_then(|places| fit::clearest(&places, &kept));
        let Some(place) = place.filter(|_| size.min_element() > 0.0) else {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        };
        kept.push(place);
        let next = (px(place.min.x), px(place.min.y));
        if (node.left, node.top) != next {
            (node.left, node.top) = next;
        }
        shown.set_if_neq(Visibility::Inherited);
    }
}

/// The box of a sign round `middle`, inside the board.
pub(super) fn within(middle: Vec2, size: Vec2, room: Rect) -> Rect {
    let least = room.min + EDGE;
    let corner = (middle - size * 0.5).clamp(least, (room.max - size - EDGE).max(least));
    Rect::from_corners(corner, corner + size)
}

/// Where on the plate a sign can stand, the best place first. A well's sign stands round the
/// plate from its well: the far wells' nearer to the player, clear of the key.
pub(super) fn sign_places(sign: Sign) -> Vec<Vec3> {
    let round = |kind: WellKind, places: &[(f32, f32)]| {
        places
            .iter()
            .map(|(turn, far)| Vec2::from_angle(*turn).rotate(kind.centre()) * *far)
            .map(|at| Vec3::new(at.x, 0.0, at.y))
            .collect()
    };
    let far = [
        (0.55, 1.42),
        (0.75, 1.42),
        (0.35, 1.42),
        (0.95, 1.42),
        (0.55, 1.8),
        (0.8, 1.8),
    ];
    match sign {
        Sign::Phi => vec![BodyKind::Phi.place()],
        Sign::Well(WellKind::GoingAlong) => {
            round(WellKind::GoingAlong, &far.map(|(turn, far)| (-turn, far)))
        }
        Sign::Well(WellKind::Fascism) => round(WellKind::Fascism, &far),
        Sign::Well(WellKind::Movement) => round(
            WellKind::Movement,
            &[
                (0.0, 1.42),
                (0.45, 1.42),
                (-0.45, 1.42),
                (0.8, 1.42),
                (-0.8, 1.42),
            ],
        ),
    }
}

/// The boxes of the board that other words fill: its name and its key in the upper left corner,
/// and the news in the lower left one.
pub(super) fn kept(room: Rect) -> [Rect; 2] {
    let key = room.min + KEY_AT;
    let news = Vec2::new(room.min.x, room.max.y) + Vec2::new(EDGE.x, -EDGE.y);
    [
        Rect::from_corners(key, key + KEY_SIZE),
        Rect::from_corners(news, news + Vec2::new(NEWS, -NEWS_HEIGHT)),
    ]
}

const KEY_AT: Vec2 = Vec2::new(24.0, 30.0);
const KEY_SIZE: Vec2 = Vec2::new(210.0, 150.0);
const NEWS_HEIGHT: f32 = 80.0;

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
            ink_the_balls.before(bevy::transform::TransformSystems::Propagate),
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
