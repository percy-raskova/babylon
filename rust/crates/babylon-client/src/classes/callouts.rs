//! The names of the middle of the plate, set out at its sides.
//!
//! The workforce groups and the owners stand close together in the middle of the scene, so
//! names hung under them would lie on one another. An anatomy plate sets such names in a
//! column at each side and rules a thin line from each to its part. [`columns`] places the
//! names, and [`Leader`] is the line.

use bevy::math::Rot2;
use bevy::prelude::*;
use bevy::ui::UiTransform;

use babylon_interface::kit::card_table;
use babylon_interface::theme::{ColorToken, Theme, ThemedBackground};

/// Where the left column ends and the right column begins, in parts of the scene's width.
const LEFT_COLUMN: f32 = 0.24;
const RIGHT_COLUMN: f32 = 0.79;
/// Where the columns begin and end, in parts of the scene's height: under the key, over the note.
const COLUMN_TOP: f32 = 0.27;
const COLUMN_FOOT: f32 = 0.82;
/// The most one name stands under the one before it, from top to top, in window pixels.
const WIDEST_PITCH: f32 = 58.0;
/// The least gap between two names of a column, in window pixels.
const NAME_GAP: f32 = 4.0;
/// How far a long name keeps in from the side of the scene, inside the plate's printed frame, in window pixels.
const FRAME: f32 = 28.0;
/// The thickness of a leader.
const LEADER: f32 = 1.0;

/// The ruled line from a name at the side of the plate to its node.
#[derive(Component, Debug, PartialEq, Eq)]
pub(super) struct Leader {
    /// The id of the node.
    pub(super) node: String,
}

/// A name of the middle of the plate: where the camera sees its node, and the size of its label.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Name {
    pub(super) anchor: Vec2,
    pub(super) size: Vec2,
}

/// The rectangle of each name in a scene of `bounds`, in the order given.
///
/// The names whose nodes stand further left take the left column, and the others the right, half
/// and half. In a column the names stand in the order of their nodes from the top, so no two
/// leaders of a column begin in one order and end in another. A name that would cover a rectangle
/// of `taken` stands under it instead.
pub(super) fn columns(names: &[Name], taken: &[Rect], bounds: Vec2) -> Vec<Rect> {
    let mut across: Vec<usize> = (0..names.len()).collect();
    across.sort_by(|&a, &b| names[a].anchor.x.total_cmp(&names[b].anchor.x));
    let (left, right) = across.split_at(names.len() / 2);
    let mut placed = vec![Rect::default(); names.len()];
    for (column, edge) in [
        (left, Edge::Left(LEFT_COLUMN)),
        (right, Edge::Right(RIGHT_COLUMN)),
    ] {
        for (index, rect) in stacked(column, names, taken, bounds, edge) {
            placed[index] = rect;
        }
    }
    placed
}

/// Where a column of names stands, in parts of the scene's width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Edge {
    /// The names end here, and their nodes lie to the right.
    Left(f32),
    /// The names begin here, and their nodes lie to the left.
    Right(f32),
}

/// One column of names, from the top, in the order of their nodes.
pub(super) fn stacked(
    column: &[usize],
    names: &[Name],
    taken: &[Rect],
    bounds: Vec2,
    edge: Edge,
) -> Vec<(usize, Rect)> {
    let mut order = column.to_vec();
    order.sort_by(|&a, &b| names[a].anchor.y.total_cmp(&names[b].anchor.y));
    let (head, foot) = (bounds.y * COLUMN_TOP, bounds.y * COLUMN_FOOT);
    let standing = count(order.len()).max(1.0);
    let pitch = WIDEST_PITCH.min((foot - head) / standing);
    let middle = order
        .iter()
        .map(|&index| names[index].anchor.y)
        .sum::<f32>()
        / standing;
    let height = pitch * standing;
    let top = (middle - height * 0.5).min(foot - height).max(head);
    let stand = |mut top: f32, pitch: f32| {
        let mut stood = Vec::with_capacity(order.len());
        for &index in &order {
            let size = names[index].size;
            let x = match edge {
                Edge::Left(end) => (bounds.x * end - size.x).max(FRAME),
                Edge::Right(start) => (bounds.x * start).min((bounds.x - FRAME - size.x).max(0.0)),
            };
            let at = |top: f32| Rect::from_corners(Vec2::new(x, top), Vec2::new(x, top) + size);
            let mut rect = at(top);
            while let Some(under) = taken
                .iter()
                .filter(|other| !other.intersect(rect).is_empty())
                .map(|other| other.max.y)
                .reduce(f32::max)
            {
                rect = at(under + NAME_GAP);
            }
            top = (rect.min.y + pitch).max(rect.max.y + NAME_GAP);
            stood.push((index, rect));
        }
        stood
    };
    let stood = stand(top, pitch);
    // Something that is taken can push the last names under the foot. Then they stand as close as names can.
    if stood.last().is_some_and(|(_, last)| last.max.y > foot) {
        return stand(head, 0.0);
    }
    stood
}

/// A count of names as a length of the column. A plate holds a few dozen at most.
fn count(names: usize) -> f32 {
    u16::try_from(names).map_or(f32::from(u16::MAX), f32::from)
}

/// The two ends of the leader of a name in `rect`: the side of the name that faces the node, and
/// the node.
pub(super) fn ends(rect: Rect, anchor: Vec2) -> (Vec2, Vec2) {
    let side = if rect.center().x < anchor.x {
        rect.max.x
    } else {
        rect.min.x
    };
    (Vec2::new(side, rect.center().y), anchor)
}

/// The leader of the node `id` in `ink`, unruled and hidden. It lies under every name.
pub(super) fn leader(theme: Theme, id: &str, ink: ColorToken) -> impl Bundle {
    (
        Leader {
            node: id.to_owned(),
        },
        card_table::headed(card_table::high(Node::default(), LEADER), 0.0),
        UiTransform::IDENTITY,
        BackgroundColor(theme.color(ink)),
        ThemedBackground(ink),
        ZIndex(-1),
        Visibility::Hidden,
        Pickable::IGNORE,
    )
}

/// Rules a leader between two points of the overlay, in its own pixels.
pub(super) fn rule(node: &mut Mut<Node>, turn: &mut Mut<UiTransform>, from: Vec2, to: Vec2) {
    let along = to - from;
    let middle = from.midpoint(to);
    let (left, top) = (
        px(middle.x - along.length() * 0.5),
        px(middle.y - LEADER * 0.5),
    );
    let width = px(along.length());
    if node.left != left || node.top != top || node.width != width {
        node.left = left;
        node.top = top;
        node.width = width;
    }
    let turned = UiTransform::from_rotation(Rot2::radians(along.to_angle()));
    turn.set_if_neq(turned);
}

#[cfg(test)]
mod tests {
    use bevy::prelude::*;

    use super::{columns, ends, Name, COLUMN_FOOT, COLUMN_TOP, FRAME, RIGHT_COLUMN};

    const BOUNDS: Vec2 = Vec2::new(1300.0, 580.0);

    fn crowd(count: u16) -> Vec<Name> {
        (0..count)
            .map(|index| Name {
                anchor: Vec2::new(
                    600.0 + f32::from(index * 37 % 90),
                    250.0 + f32::from(index * 53 % 110),
                ),
                size: Vec2::new(110.0 + f32::from(index % 3) * 30.0, 16.0),
            })
            .collect()
    }

    #[test]
    fn names_of_a_crowded_middle_stand_clear_of_one_another() {
        for count in [1, 2, 6, 13, 24] {
            let names = crowd(count);
            let placed = columns(&names, &[], BOUNDS);
            assert_eq!(placed.len(), names.len(), "each name has a place");
            for (index, rect) in placed.iter().enumerate() {
                assert!(
                    rect.min.y >= BOUNDS.y * COLUMN_TOP - 0.01
                        && rect.max.y <= BOUNDS.y * COLUMN_FOOT + 20.0,
                    "name {index} of {count} stands under the key and over the note: {rect:?}"
                );
                for other in &placed[index + 1..] {
                    assert!(
                        rect.intersect(*other).is_empty(),
                        "two names of {count} overlap"
                    );
                }
            }
        }
    }

    #[test]
    fn a_name_as_wide_as_its_column_keeps_inside_the_printed_frame() {
        let wide = |x: f32| Name {
            anchor: Vec2::new(x, 300.0),
            size: Vec2::new(BOUNDS.x * RIGHT_COLUMN.mul_add(-1.0, 1.0) + 20.0, 16.0),
        };
        for rect in columns(&[wide(500.0), wide(800.0)], &[], BOUNDS) {
            assert!(
                rect.min.x >= FRAME && rect.max.x <= BOUNDS.x - FRAME,
                "{rect:?}"
            );
        }
    }

    #[test]
    fn leaders_of_a_column_do_not_change_their_order() {
        let names = crowd(12);
        let placed = columns(&names, &[], BOUNDS);
        for (one, rect) in names.iter().zip(&placed) {
            for (other, beside) in names.iter().zip(&placed) {
                let one_column =
                    (rect.center().x < BOUNDS.x * 0.5) == (beside.center().x < BOUNDS.x * 0.5);
                if one_column && rect.min.y < beside.min.y {
                    assert!(
                        one.anchor.y <= other.anchor.y,
                        "the higher name is of the higher node"
                    );
                }
            }
        }
    }

    #[test]
    fn a_name_stands_under_a_class_that_is_in_its_place() {
        let names = crowd(1);
        let free = columns(&names, &[], BOUNDS)[0];
        let moved = columns(&names, &[free], BOUNDS)[0];
        assert!(
            moved.min.y > free.max.y,
            "the class keeps its place and the name moves under it"
        );
    }

    #[test]
    fn a_leader_runs_from_the_near_side_of_the_name_to_the_node() {
        let anchor = Vec2::new(600.0, 300.0);
        let left = Rect::new(100.0, 200.0, 200.0, 216.0);
        assert_eq!(ends(left, anchor), (Vec2::new(200.0, 208.0), anchor));
        let right = Rect::new(900.0, 200.0, 1000.0, 216.0);
        assert_eq!(ends(right, anchor), (Vec2::new(900.0, 208.0), anchor));
    }
}
