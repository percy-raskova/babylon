//! The missing state.

use bevy::prelude::{Commands, Component, Entity, FlexDirection, Node, UiRect, Val};

use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemedBorder, TypeStyle, SPACE_12, SPACE_4,
    STROKE_FRAME,
};

/// The widest the frame stands: a longer reason wraps inside it.
///
/// Designed, for display only.
const READING_WIDTH: f32 = 560.0;

/// The frame that stands where a value is missing, with the reason.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct MissingState;

/// Spawns a missing-state frame: a `kind` line over a `reason` line.
pub fn missing_state(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    kind: &str,
    reason: &str,
) -> Entity {
    let root = commands
        .spawn((
            MissingState,
            Node {
                flex_direction: FlexDirection::Column,
                max_width: Val::Px(READING_WIDTH),
                row_gap: Val::Px(SPACE_4),
                padding: UiRect::all(Val::Px(SPACE_12)),
                border: UiRect::all(Val::Px(STROKE_FRAME)),
                ..Node::default()
            },
            themed::border(theme, ThemedBorder::all(ColorToken::Chrome4)),
        ))
        .id();
    commands
        .entity(root)
        .with_child(text::text(
            theme,
            fonts,
            TypeStyle::CardHeading,
            ColorToken::Ink,
            kind,
        ))
        .with_child(text::text(
            theme,
            fonts,
            TypeStyle::Body,
            ColorToken::Ink,
            reason,
        ));
    root
}

#[cfg(test)]
mod tests {
    use super::MissingState;
    use crate::kit::missing_state;
    use crate::kit::test_support;
    use crate::theme::{ColorToken, ThemedBorder};

    #[test]
    fn a_missing_state_is_a_frame_with_a_kind_and_a_reason() {
        let mut app = test_support::kit_app();
        let entity = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            missing_state::missing_state(commands, theme, fonts, "Not yet observed", "No row")
        });
        let node = app.world().entity(entity);
        assert!(node.contains::<MissingState>());
        assert_eq!(
            node.get::<ThemedBorder>(),
            Some(&ThemedBorder::all(ColorToken::Chrome4))
        );
        assert_eq!(test_support::child_count(app.world(), entity), 2);
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_missing_state_sets_both_lines_in_full_ink_with_a_two_pixel_frame() {
        use bevy::prelude::{UiRect, Val};

        use crate::theme::{TypeStyle, SPACE_12, SPACE_4, STROKE_FRAME};

        let mut app = test_support::kit_app();
        let entity = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            missing_state::missing_state(commands, theme, fonts, "Not yet observed", "No row")
        });
        let world = app.world();
        test_support::assert_text(
            world,
            entity,
            "Not yet observed",
            TypeStyle::CardHeading,
            ColorToken::Ink,
        );
        test_support::assert_text(world, entity, "No row", TypeStyle::Body, ColorToken::Ink);
        let node = test_support::node_of(world, entity);
        assert_eq!(node.border, UiRect::all(Val::Px(STROKE_FRAME)));
        assert_eq!(node.padding, UiRect::all(Val::Px(SPACE_12)));
        assert_eq!(node.row_gap, Val::Px(SPACE_4));
    }
}
