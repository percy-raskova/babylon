//! What the gallery's pages share.

use bevy::prelude::{Commands, Entity, FlexDirection, Node, Val};

/// A node that lays its children out in a row with `gap` pixels between them.
pub(super) fn row(commands: &mut Commands, gap: f32) -> Entity {
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(gap),
            ..Node::default()
        })
        .id()
}
