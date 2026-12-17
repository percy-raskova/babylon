//! The well.

use bevy::prelude::{Commands, Component, Entity, FlexDirection, Node, UiRect, Val};

use crate::theme::{themed, ColorToken, Theme, ThemedBorder, SPACE_12, STROKE_HAIR};

/// A recessed region cut into a plate: the field shows through. It lays its
/// children out in a column, as a plate does. Put content in it as children of
/// the returned entity.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Well;

/// Spawns an empty well and returns its entity; the caller adds children.
pub fn well(commands: &mut Commands, theme: &Theme) -> Entity {
    commands
        .spawn((
            Well,
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(SPACE_12)),
                border: UiRect::all(Val::Px(STROKE_HAIR)),
                ..Node::default()
            },
            themed::background(theme, ColorToken::Well),
            themed::border(theme, ThemedBorder::all(ColorToken::Chrome4)),
        ))
        .id()
}

#[cfg(test)]
mod tests {
    use bevy::prelude::BoxShadow;

    use super::Well;
    use crate::kit::test_support;
    use crate::kit::well;
    use crate::theme::{ColorToken, ThemedBackground, ThemedBorder};

    #[test]
    fn a_well_is_a_recessed_fill_in_a_hairline_with_no_shadow() {
        let mut app = test_support::kit_app();
        let entity =
            test_support::spawn_with(&mut app, |commands, theme, _| well::well(commands, theme));
        let node = app.world().entity(entity);
        assert!(node.contains::<Well>());
        assert_eq!(
            node.get::<ThemedBackground>(),
            Some(&ThemedBackground(ColorToken::Well))
        );
        assert_eq!(
            node.get::<ThemedBorder>(),
            Some(&ThemedBorder::all(ColorToken::Chrome4))
        );
        assert!(!node.contains::<BoxShadow>());
        assert_eq!(test_support::child_count(app.world(), entity), 0);
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_well_pads_twelve_borders_one_and_lays_out_in_a_column() {
        use bevy::prelude::{FlexDirection, UiRect, Val};

        use crate::theme::{SPACE_12, STROKE_HAIR};

        let mut app = test_support::kit_app();
        let entity =
            test_support::spawn_with(&mut app, |commands, theme, _| well::well(commands, theme));
        let node = test_support::node_of(app.world(), entity);
        assert_eq!(node.padding, UiRect::all(Val::Px(SPACE_12)));
        assert_eq!(node.border, UiRect::all(Val::Px(STROKE_HAIR)));
        assert_eq!(node.flex_direction, FlexDirection::Column);
    }
}
