//! The key hints.

use bevy::prelude::{
    AlignItems, ChildOf, Commands, Component, Entity, FlexDirection, Node, UiRect, Val,
};

use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemedBorder, TypeStyle, SPACE_16, SPACE_2,
    SPACE_6, SPACE_8, STROKE_FRAME,
};

/// A row of key hints.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct KeyHints;

/// One pair in a row of key hints: a key cap and its caption.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct KeyHint;

/// The key cap of one key hint.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct KeyCap;

/// Spawns a row of `(key, caption)` pairs and returns its entity.
pub fn key_hints(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    pairs: &[(&str, &str)],
) -> Entity {
    let row = commands
        .spawn((
            KeyHints,
            Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(SPACE_16),
                ..Node::default()
            },
        ))
        .id();
    for (key, caption) in pairs {
        let pair = commands
            .spawn((
                KeyHint,
                Node {
                    flex_direction: FlexDirection::Row,
                    align_items: AlignItems::Center,
                    column_gap: Val::Px(SPACE_8),
                    ..Node::default()
                },
            ))
            .id();
        commands
            .spawn((
                KeyCap,
                Node {
                    padding: UiRect::axes(Val::Px(SPACE_6), Val::Px(SPACE_2)),
                    border: UiRect::all(Val::Px(STROKE_FRAME)),
                    ..Node::default()
                },
                themed::background(theme, ColorToken::PlateRaised),
                themed::border(
                    theme,
                    ThemedBorder::bevel(ColorToken::Chrome1, ColorToken::Chrome3),
                ),
                ChildOf(pair),
            ))
            .with_child(text::text(
                theme,
                fonts,
                TypeStyle::Micro,
                ColorToken::Ink,
                key,
            ));
        commands.entity(pair).with_child(text::text(
            theme,
            fonts,
            TypeStyle::Caption,
            ColorToken::InkMuted,
            caption,
        ));
        commands.entity(row).add_child(pair);
    }
    row
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Entity;

    use super::{KeyCap, KeyHint, KeyHints};
    use crate::kit::key_hints;
    use crate::kit::test_support;
    use crate::theme::{ColorToken, ThemedBackground, ThemedBorder};

    #[test]
    fn each_pair_is_a_key_cap_and_a_caption() {
        let mut app = test_support::kit_app();
        let entity = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            key_hints::key_hints(commands, theme, fonts, &[("Esc", "Close"), ("Tab", "Next")])
        });
        let world = app.world_mut();
        assert!(world.entity(entity).contains::<KeyHints>());
        assert_eq!(test_support::child_count(world, entity), 2);
        let mut hints = world.query::<(&KeyHint, Entity)>();
        let pairs: Vec<_> = hints.iter(world).map(|(_, e)| e).collect();
        assert_eq!(pairs.len(), 2);
        for pair in pairs {
            assert_eq!(test_support::child_count(world, pair), 2);
        }
        let mut caps = world.query::<(&KeyCap, &ThemedBackground, &ThemedBorder)>();
        assert_eq!(caps.iter(world).count(), 2);
        for (_, fill, border) in caps.iter(world) {
            assert_eq!(fill.0, ColorToken::PlateRaised);
            assert_eq!(
                *border,
                ThemedBorder::bevel(ColorToken::Chrome1, ColorToken::Chrome3)
            );
        }
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn key_hints_set_their_labels_and_spacing_as_specified() {
        use bevy::prelude::{UiRect, Val};

        use crate::theme::{TypeStyle, SPACE_16, SPACE_2, SPACE_6, STROKE_FRAME};

        let mut app = test_support::kit_app();
        let row = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            key_hints::key_hints(commands, theme, fonts, &[("Esc", "Close")])
        });
        let world = app.world_mut();
        test_support::assert_text(world, row, "ESC", TypeStyle::Micro, ColorToken::Ink);
        test_support::assert_text(
            world,
            row,
            "Close",
            TypeStyle::Caption,
            ColorToken::InkMuted,
        );
        assert_eq!(
            test_support::node_of(world, row).column_gap,
            Val::Px(SPACE_16)
        );
        let mut caps = world.query::<(Entity, &KeyCap)>();
        let cap = caps.iter(world).map(|(entity, _)| entity).next();
        let cap = cap.map(|entity| test_support::node_of(world, entity));
        assert_eq!(
            cap.as_ref().map(|node| node.padding),
            Some(UiRect::axes(Val::Px(SPACE_6), Val::Px(SPACE_2)))
        );
        assert_eq!(
            cap.as_ref().map(|node| node.border),
            Some(UiRect::all(Val::Px(STROKE_FRAME)))
        );
    }
}
