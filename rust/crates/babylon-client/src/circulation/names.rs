//! The names of the picture, set over the scene where the camera sees their points.
//!
//! Each name stands beside its point on the side the picture gives it. One that would cover a
//! name before it moves up or down until it is clear, and is left out where there is no room, so
//! no two names cover each other. The corners hold what shows and the workspace's keys, and the
//! reason stands there where nothing can be shown.

use babylon_interface::kit::card_table;
use babylon_interface::kit::key::{self, KeyKind};
use babylon_interface::theme::{
    text, ColorToken, InterfaceFonts, Theme, ThemedText, TypeStyle, SPACE_4, SPACE_8,
};
use babylon_kernel::geography::CountyGeoid;
use bevy::prelude::*;
use bevy::ui_widgets::Activate;
use bevy::window::PrimaryWindow;

use super::picture::{Lean, Size};
use super::plugin::{CirculationCommand, BACK_LABEL, HOME_LABEL};
use super::scene::{self, CirculationCamera, CirculationPose, PictureNames, Showing, View};
use crate::atlas::CountyAtlas;
use crate::classes;
use crate::decision_surface::SurfaceId;
use crate::navigation::Workspace;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;

/// The gap between a point and the edge of its name, in window pixels.
const GAP: f32 = 12.0;
/// How far a name moves to get clear of another, in parts of its own height, nearest first.
const MOVES: [f32; 7] = [0.0, -0.6, 0.6, -1.2, 1.2, -1.8, 1.8];
/// The height of a line of words, in window pixels.
const LINE: f32 = 22.0;
/// How dark the plate behind a name is.
const PLATE: f32 = 0.62;
/// How far the corners' words stand in from the scene's edge.
const MARGIN: f32 = 20.0;

/// The surface over the scene. It leaves with the workspace.
#[derive(Component)]
struct Overlay;

/// The name at this place in the picture's list.
#[derive(Component)]
struct NameLabel(usize);

/// What stands in a corner. No name of the picture covers it.
#[derive(Component)]
struct Corner;

/// The names that open a place, and where they stand in the window.
#[derive(Resource, Debug, Default)]
pub(super) struct Pressable(Vec<(CountyGeoid, Rect)>);

impl Pressable {
    /// The place whose name lies under the pointer.
    pub(super) fn at(&self, pointer: Vec2) -> Option<CountyGeoid> {
        self.0
            .iter()
            .find(|(_, rect)| rect.contains(pointer))
            .map(|(id, _)| *id)
    }
}

/// A name with its size, at the point the camera sees.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slip {
    point: Vec2,
    size: Vec2,
    lean: Lean,
    line: f32,
}

impl Slip {
    /// The rectangle beside its point.
    fn beside(self) -> Rect {
        let half = self.size * 0.5;
        let middle = self.point
            + match self.lean {
                Lean::Left => Vec2::new(-GAP - half.x, 0.0),
                Lean::Right => Vec2::new(GAP + half.x, 0.0),
                Lean::Under => Vec2::new(0.0, GAP + half.y),
            }
            + Vec2::Y * self.line * LINE;
        Rect::from_center_half_size(middle, half)
    }
}

/// The rectangle, moved in from the left or right edge of the scene that it would cross.
fn inside(own: Rect, bounds: Rect) -> Rect {
    let by = (bounds.min.x - own.min.x).max(0.0) - (own.max.x - bounds.max.x).max(0.0);
    Rect::from_corners(own.min + Vec2::X * by, own.max + Vec2::X * by)
}

/// Where each name stands in a scene of `bounds`, in the order given: `None` for one with no
/// room, or with its point out of view. Nothing covers what is `taken` already.
fn settle(slips: &[Slip], bounds: Rect, mut taken: Vec<Rect>) -> Vec<Option<Rect>> {
    slips
        .iter()
        .map(|slip| {
            let clear = |rect: &Rect| {
                bounds.contains(rect.min)
                    && bounds.contains(rect.max)
                    && taken.iter().all(|other| other.intersect(*rect).is_empty())
            };
            let own = inside(slip.beside(), bounds);
            let place = MOVES
                .map(|by| {
                    let by = Vec2::Y * by * slip.size.y;
                    Rect::from_corners(own.min + by, own.max + by)
                })
                .into_iter()
                .find(clear)
                .filter(|_| bounds.contains(slip.point))?;
            taken.push(place);
            Some(place)
        })
        .collect()
}

fn open(mut commands: Commands) {
    commands.spawn((
        Overlay,
        classes::overlay(SurfaceId::Circulation, Workspace::Circulation),
    ));
}

const fn style(size: Size) -> TypeStyle {
    match size {
        Size::Small => TypeStyle::ReadoutXs,
        Size::Plain => TypeStyle::ReadoutSm,
        Size::Large => TypeStyle::CardHeading,
    }
}

/// Gives every name of the picture a label. A label left over stays, hidden, for a later name.
fn fill(
    names: Res<PictureNames>,
    look: Option<(Res<Theme>, Res<InterfaceFonts>)>,
    roots: Query<(Entity, Ref<Overlay>)>,
    mut labels: Query<(
        &NameLabel,
        &mut Text,
        &mut TextFont,
        &mut TextColor,
        &mut BackgroundColor,
    )>,
    mut commands: Commands,
) {
    let (Some((theme, fonts)), Ok((root, overlay))) = (look, roots.single()) else {
        return;
    };
    if !names.is_changed() && !overlay.is_added() {
        return;
    }
    let mut had = 0;
    for (label, mut words, mut font, mut ink, mut plate) in &mut labels {
        had = had.max(label.0 + 1);
        let Some(name) = names.names.get(label.0) else {
            continue;
        };
        words.set_if_neq(Text::new(name.words.clone()));
        let size = FontSize::Px(style(name.size).spec().size);
        if font.font_size != size {
            font.font_size = size;
        }
        ink.set_if_neq(TextColor(name.colour));
        plate.set_if_neq(BackgroundColor(theme::INK.with_alpha(PLATE)));
    }
    for (index, name) in names.names.iter().enumerate().skip(had) {
        let label = text::text(
            &theme,
            &fonts,
            style(name.size),
            ColorToken::Ink,
            &name.words,
        );
        commands
            .spawn((
                NameLabel(index),
                label,
                BackgroundColor(theme::INK.with_alpha(PLATE)),
                classes::pinned(Val::Auto, Val::Auto),
                Visibility::Hidden,
                Pickable::IGNORE,
                ChildOf(root),
            ))
            // The name has its own colour, which the theme would paint over.
            .remove::<ThemedText>()
            .insert(TextColor(name.colour));
    }
}

/// Nodes of one kind, with their size and their middle in the window.
type Placed<'w, 's, C> =
    Query<'w, 's, (&'static ComputedNode, &'static UiGlobalTransform), With<C>>;

/// Keeps the surface on the scene's rectangle and each label beside its point.
fn place(
    (names, corners): (Res<PictureNames>, Placed<Corner>),
    (viewport, scale): (Res<ObserverViewport>, Option<Res<UiScale>>),
    windows: Query<&Window, With<PrimaryWindow>>,
    cameras: Query<(&Camera, &Transform), With<CirculationCamera>>,
    mut roots: Query<&mut Node, (With<Overlay>, Without<NameLabel>)>,
    mut labels: Query<(&NameLabel, &ComputedNode, &mut Node, &mut Visibility)>,
    mut pressable: ResMut<Pressable>,
) {
    pressable.0.clear();
    let (Some(bounds), Ok(window), Ok((camera, transform)), Ok(mut root)) = (
        viewport.0,
        windows.single(),
        cameras.single(),
        roots.single_mut(),
    ) else {
        return;
    };
    let scale = scale.map_or(1.0, |scale| scale.0);
    classes::set_box(&mut root, bounds.min / scale, Some(bounds.size() / scale));
    let seen = GlobalTransform::from(*transform);
    let mut slips: Vec<(usize, Slip)> = labels
        .iter()
        .filter_map(|(label, computed, ..)| {
            let name = names.names.get(label.0)?;
            let size = computed.size() / window.scale_factor();
            let point = camera.world_to_viewport(&seen, name.at).ok()?;
            let slip = Slip {
                point,
                size,
                lean: name.lean,
                line: name.line,
            };
            (size.min_element() > 0.0).then_some((label.0, slip))
        })
        .collect();
    slips.sort_by_key(|(index, _)| *index);
    let (order, slips): (Vec<usize>, Vec<Slip>) = slips.into_iter().unzip();
    let pixels = window.scale_factor();
    let corners = corners
        .iter()
        .map(|(node, place)| {
            Rect::from_center_size(place.translation / pixels, node.size() / pixels)
        })
        .collect();
    let places = settle(&slips, bounds, corners);
    for (label, _, mut node, mut shown) in &mut labels {
        let place = order
            .iter()
            .position(|index| *index == label.0)
            .and_then(|at| places[at]);
        let Some(place) = place else {
            shown.set_if_neq(Visibility::Hidden);
            continue;
        };
        classes::set_box(&mut node, (place.min - bounds.min) / scale, None);
        shown.set_if_neq(Visibility::Inherited);
        if let Some(id) = names.names.get(label.0).and_then(|name| name.opens) {
            pressable.0.push((id, place));
        }
    }
}

/// Which words of the corners a text holds.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum Line {
    Title,
    /// How to read what shows, or why nothing does.
    Reads,
}

/// The key that leads to this view. It shows only in the other one.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum LeadsTo {
    Country,
    Place,
}

/// Puts the words and the keys into the corners when the surface opens. They stay until it
/// leaves: `corners` changes only what they say.
fn furnish(
    look: Option<(Res<Theme>, Res<InterfaceFonts>)>,
    roots: Query<Entity, Added<Overlay>>,
    mut commands: Commands,
) {
    let Some((theme, fonts)) = look else {
        return;
    };
    for root in &roots {
        let words = |line, style, token| (line, text::text(&theme, &fonts, style, token, ""));
        let plate = BackgroundColor(theme::INK.with_alpha(PLATE));
        commands
            .spawn((
                Corner,
                card_table::headed(card_table::file(SPACE_4), MARGIN),
                Pickable::IGNORE,
                plate,
                ChildOf(root),
            ))
            .with_children(|lines| {
                lines.spawn(words(Line::Title, TypeStyle::CardHeading, ColorToken::Gold));
                lines.spawn(words(Line::Reads, TypeStyle::BodySm, ColorToken::Ink));
            });
        let rank = commands
            .spawn((
                Corner,
                card_table::pinned_low(card_table::rank(SPACE_8), MARGIN),
                Pickable::IGNORE,
                ChildOf(root),
            ))
            .id();
        for (label, leads) in [(BACK_LABEL, LeadsTo::Country), (HOME_LABEL, LeadsTo::Place)] {
            let key = key::key(&mut commands, &theme, &fonts, KeyKind::Plain, label);
            commands.entity(key).insert((leads, ChildOf(rank))).observe(
                move |_: On<Activate>, mut commands: MessageWriter<CirculationCommand>| {
                    commands.write(CirculationCommand::Turn);
                },
            );
        }
    }
}

/// How to read each view.
const COUNTRY_READS: &str = "A river is as wide as the dollars that passed this period, dark where it leaves and bright where it arrives. A pool is the cash in hand as the period closed. Press a place to open it.";
const PLACE_READS: &str = "What came in is on the left, what went out on the right. Clear glass is goods sold off since the period opened, and people without work.";

/// Keeps what the corners say true.
fn corners(
    (showing, atlas): (Showing, Option<Res<CountyAtlas>>),
    mut lines: Query<(&Line, &mut Text)>,
    mut keys: Query<(&LeadsTo, &mut Node)>,
) {
    let (view, current) = (showing.view(), &showing.current);
    let period = current
        .period()
        .map(|period| format!(", period {period}"))
        .unwrap_or_default();
    let title = match (view, current.reading(), atlas) {
        (View::Place(county), Some(reading), Some(atlas)) => {
            scene::place_name(county, &reading.books, &atlas)
        }
        _ => "Money and work".to_owned(),
    };
    let reads = current.words().unwrap_or_else(|| match view {
        View::Country => COUNTRY_READS.to_owned(),
        View::Place(_) => PLACE_READS.to_owned(),
    });
    for (line, mut text) in &mut lines {
        text.set_if_neq(Text::new(match line {
            Line::Title => format!("{title}{period}"),
            Line::Reads => reads.clone(),
        }));
    }
    for (leads, mut node) in &mut keys {
        let there = match view {
            View::Country => LeadsTo::Country,
            View::Place(_) => LeadsTo::Place,
        };
        let display = if current.reading().is_none() || *leads == there {
            Display::None
        } else {
            Display::default()
        };
        if node.display != display {
            node.display = display;
        }
    }
}

/// Registers the names and the corners.
pub(super) fn install(app: &mut App) {
    app.init_resource::<Pressable>()
        .add_systems(OnEnter(Workspace::Circulation), open)
        .add_systems(Update, (furnish, fill, corners).after(ObserverSet::Paint))
        .add_systems(Update, place.after(fill).after(CirculationPose));
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Rect = Rect {
        min: Vec2::ZERO,
        max: Vec2::new(800.0, 600.0),
    };

    fn slip(x: f32, y: f32, lean: Lean) -> Slip {
        Slip {
            point: Vec2::new(x, y),
            size: Vec2::new(120.0, 24.0),
            lean,
            line: 0.0,
        }
    }

    #[test]
    fn a_name_that_would_cover_another_moves_clear_and_the_first_keeps_its_place() {
        let slips = [
            slip(400.0, 300.0, Lean::Right),
            slip(402.0, 304.0, Lean::Right),
            slip(404.0, 296.0, Lean::Right),
        ];
        let places: Vec<Rect> = settle(&slips, VIEW, vec![])
            .into_iter()
            .map(|place| place.expect("there is room for three"))
            .collect();
        assert_eq!(places[0], slips[0].beside());
        for (index, one) in places.iter().enumerate() {
            for other in &places[..index] {
                assert!(one.intersect(*other).is_empty());
            }
        }
    }

    #[test]
    fn a_name_with_no_room_or_out_of_view_is_left_out() {
        let crowd = [slip(400.0, 300.0, Lean::Under); 12];
        let places = settle(&crowd, VIEW, vec![]);
        assert!(places[0].is_some() && places.iter().any(Option::is_none));
        assert_eq!(
            settle(&[slip(-5.0, 300.0, Lean::Right)], VIEW, vec![]),
            [None]
        );
    }

    #[test]
    fn a_name_that_would_cross_the_edge_moves_in() {
        let place = settle(&[slip(760.0, 300.0, Lean::Right)], VIEW, vec![])[0];
        assert_eq!(place.map(|place| place.max.x), Some(VIEW.max.x));
    }

    #[test]
    fn a_name_keeps_clear_of_the_words_in_the_corners() {
        let corner = Rect::new(0.0, 540.0, 300.0, 600.0);
        let foot = [slip(200.0, 550.0, Lean::Right)];
        let place = settle(&foot, VIEW, vec![corner])[0];
        assert!(place.is_some_and(|place| place.intersect(corner).is_empty()));
    }
}
