//! The chip.

use bevy::prelude::{Commands, Component, Entity, Node, UiRect, Val};

use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemedBorder, TypeStyle, SHADOW_KEY, SPACE_4,
    SPACE_8, STROKE_HAIR,
};

/// A small raised label.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Chip;

/// Spawns a chip showing `label` and returns its entity.
pub fn chip(commands: &mut Commands, theme: &Theme, fonts: &InterfaceFonts, label: &str) -> Entity {
    commands
        .spawn((
            Chip,
            Node {
                padding: UiRect::axes(Val::Px(SPACE_8), Val::Px(SPACE_4)),
                border: UiRect::all(Val::Px(STROKE_HAIR)),
                ..Node::default()
            },
            themed::background(theme, ColorToken::PlateRaised),
            themed::border(theme, ThemedBorder::all(ColorToken::Chrome4)),
            themed::shadow(theme, ColorToken::Shadow, SHADOW_KEY),
        ))
        .with_child(text::text(
            theme,
            fonts,
            TypeStyle::Micro,
            ColorToken::Ink,
            label,
        ))
        .id()
}

#[cfg(test)]
mod tests {
    use super::Chip;
    use crate::kit::chip;
    use crate::kit::test_support;
    use crate::theme::{ColorToken, ThemedBackground, ThemedBorder, ThemedShadow, SHADOW_KEY};

    #[test]
    fn a_chip_is_a_raised_label_with_a_key_shadow() {
        let mut app = test_support::kit_app();
        let entity = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            chip::chip(commands, theme, fonts, "sealed")
        });
        let node = app.world().entity(entity);
        assert!(node.contains::<Chip>());
        assert_eq!(
            node.get::<ThemedBackground>(),
            Some(&ThemedBackground(ColorToken::PlateRaised))
        );
        assert_eq!(
            node.get::<ThemedBorder>(),
            Some(&ThemedBorder::all(ColorToken::Chrome4))
        );
        assert_eq!(
            node.get::<ThemedShadow>().map(|s| s.offset),
            Some(SHADOW_KEY)
        );
        assert_eq!(test_support::child_count(app.world(), entity), 1);
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_chip_sets_its_label_and_spacing_as_specified() {
        use bevy::prelude::{UiRect, Val};

        use crate::theme::{TypeStyle, SPACE_4, SPACE_8, STROKE_HAIR};

        let mut app = test_support::kit_app();
        let entity = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            chip::chip(commands, theme, fonts, "sealed")
        });
        let world = app.world();
        test_support::assert_text(world, entity, "SEALED", TypeStyle::Micro, ColorToken::Ink);
        let node = test_support::node_of(world, entity);
        assert_eq!(
            node.padding,
            UiRect::axes(Val::Px(SPACE_8), Val::Px(SPACE_4))
        );
        assert_eq!(node.border, UiRect::all(Val::Px(STROKE_HAIR)));
        assert_eq!(
            world.entity(entity).get::<ThemedShadow>(),
            Some(&ThemedShadow {
                token: ColorToken::Shadow,
                offset: SHADOW_KEY
            })
        );
    }
}
