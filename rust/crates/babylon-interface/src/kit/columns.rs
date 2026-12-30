//! A figure over time, as columns that stand on one line.

use bevy::picking::Pickable;
use bevy::prelude::{
    AlignItems, Bundle, Commands, Component, Entity, JustifyContent, Node, PositionType, UiRect,
    Val,
};

use crate::theme::{themed, ColorToken, Theme, ThemedBorder, STROKE_HAIR};

/// The marker of a chart of columns.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Columns;

/// One column.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    /// How high it stands, as a part of the chart's height.
    pub height: f32,
    /// Its colour.
    pub ink: ColorToken,
}

/// From this many columns on, they stand side by side with no gap.
const DENSE: usize = 90;

/// Spawns `columns` from left to right in `frame`, over a line at the foot. A chart is redrawn whole: the caller
/// despawns the old one.
///
/// A chart with few columns leaves room at its right for those to come, `room` columns in all, so a figure's first
/// closes do not stand as wide as walls.
pub fn columns(commands: &mut Commands, theme: &Theme, room: usize, columns: &[Column]) -> Entity {
    let slots = room.max(columns.len()).max(1);
    #[expect(
        clippy::cast_precision_loss,
        reason = "a chart holds a few hundred columns"
    )]
    let width = 100.0 / slots as f32;
    let gap = if slots < DENSE { STROKE_HAIR } else { 0.0 };
    let bars: Vec<Entity> = columns
        .iter()
        .map(|column| {
            commands
                .spawn((
                    Node {
                        width: Val::Percent(width),
                        height: Val::Percent(100.0),
                        padding: UiRect::right(Val::Px(gap)),
                        align_items: AlignItems::FlexEnd,
                        ..Node::default()
                    },
                    Pickable::IGNORE,
                ))
                .with_child((
                    Node {
                        width: Val::Percent(100.0),
                        height: Val::Percent(100.0 * column.height.clamp(0.0, 1.0)),
                        ..Node::default()
                    },
                    themed::background(theme, column.ink),
                    Pickable::IGNORE,
                ))
                .id()
        })
        .collect();
    commands
        .spawn((
            Columns,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                border: UiRect::bottom(Val::Px(STROKE_HAIR)),
                justify_content: JustifyContent::FlexStart,
                align_items: AlignItems::FlexEnd,
                ..Node::default()
            },
            themed::border(theme, ThemedBorder::all(ColorToken::Chrome3)),
            Pickable::IGNORE,
        ))
        .add_children(&bars)
        .id()
}

/// The entities of a [`bar`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BarSlots {
    /// The bar's whole length, which takes the room its rank leaves.
    pub root: Entity,
    /// The inked part. The caller sets the width of its `Node`, as a percentage.
    pub inked: Entity,
}

/// The height of a [`bar`].
const BAR: f32 = 12.0;

/// Spawns a bar with no length yet, to lay sums under one another that are measured by one scale.
pub fn bar(commands: &mut Commands, theme: &Theme, ink: ColorToken) -> BarSlots {
    let inked = commands
        .spawn((
            Node {
                width: Val::Percent(0.0),
                height: Val::Percent(100.0),
                ..Node::default()
            },
            themed::background(theme, ink),
            Pickable::IGNORE,
        ))
        .id();
    let root = commands
        .spawn((
            Node {
                height: Val::Px(BAR),
                flex_grow: 1.0,
                flex_basis: Val::Px(0.0),
                ..Node::default()
            },
            themed::background(theme, ColorToken::Well),
            Pickable::IGNORE,
        ))
        .add_child(inked)
        .id();
    BarSlots { root, inked }
}

/// A hair line across a chart, `height` parts of the way up, for the figure that is written beside it.
#[must_use]
pub fn mark(theme: &Theme, height: f32) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            left: Val::Px(0.0),
            right: Val::Px(0.0),
            bottom: Val::Percent(100.0 * height.clamp(0.0, 1.0)),
            height: Val::Px(STROKE_HAIR),
            ..Node::default()
        },
        themed::background(theme, ColorToken::Chrome4),
        Pickable::IGNORE,
    )
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{Children, Val};

    use super::{bar, columns, Column};
    use crate::kit::test_support;
    use crate::theme::{ColorToken, ThemedBackground};

    fn heights(count: usize, room: usize) -> Vec<(Val, Val)> {
        let mut app = test_support::kit_app();
        let drawn: Vec<Column> = [0.25, 0.5, 2.0]
            .into_iter()
            .cycle()
            .take(count)
            .map(|height| Column {
                height,
                ink: ColorToken::Chrome2,
            })
            .collect();
        let chart = test_support::spawn_with(&mut app, |commands, theme, _| {
            columns(commands, theme, room, &drawn)
        });
        let world = app.world();
        world
            .entity(chart)
            .get::<Children>()
            .into_iter()
            .flat_map(|children| children.iter().copied())
            .map(|slot| {
                let bar = world.entity(slot).get::<Children>().expect("a bar")[0];
                assert_eq!(
                    world.entity(bar).get::<ThemedBackground>(),
                    Some(&ThemedBackground(ColorToken::Chrome2))
                );
                (
                    test_support::node_of(world, slot).width,
                    test_support::node_of(world, bar).height,
                )
            })
            .collect()
    }

    #[test]
    fn a_column_stands_as_high_as_its_part_and_never_over_the_chart() {
        let heights = heights(3, 1);
        assert_eq!(
            heights
                .iter()
                .map(|(_, height)| *height)
                .collect::<Vec<_>>(),
            [Val::Percent(25.0), Val::Percent(50.0), Val::Percent(100.0)]
        );
    }

    #[test]
    fn a_bar_starts_with_no_length_and_takes_the_room_of_its_rank() {
        let mut app = test_support::kit_app();
        let slots = test_support::spawn_with(&mut app, |commands, theme, _| {
            bar(commands, theme, ColorToken::Gold)
        });
        let world = app.world();
        assert_eq!(
            test_support::node_of(world, slots.inked).width,
            Val::Percent(0.0)
        );
        assert!((test_support::node_of(world, slots.root).flex_grow - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_young_figure_leaves_room_for_the_closes_to_come() {
        assert!(heights(2, 50)
            .iter()
            .all(|(width, _)| *width == Val::Percent(2.0)));
        assert!(heights(4, 1)
            .iter()
            .all(|(width, _)| *width == Val::Percent(25.0)));
        assert_eq!(heights(0, 0), []);
    }
}
