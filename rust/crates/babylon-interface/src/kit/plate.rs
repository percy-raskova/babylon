//! The plate.

use bevy::prelude::{Bundle, Commands, Component, Entity, FlexDirection, Node, UiRect, Val};

use crate::theme::{themed, ColorToken, Theme, ThemedBorder, SHADOW_PLATE, SPACE_16, STROKE_FRAME};

/// A framed panel: plate fill, steel bevel and a hard shadow. Put content in
/// it as children of the returned entity.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Plate;

/// The plate look without layout: plate fill, bevel `Chrome2` over `Chrome4`
/// and a hard shadow of `shadow_offset` pixels.
pub(super) fn plate_frame(theme: Theme, shadow_offset: f32) -> impl Bundle {
    (
        themed::background(&theme, ColorToken::Plate),
        themed::border(
            &theme,
            ThemedBorder::bevel(ColorToken::Chrome2, ColorToken::Chrome4),
        ),
        themed::shadow(&theme, ColorToken::Shadow, shadow_offset),
    )
}

/// Spawns an empty plate and returns its entity; the caller adds children.
pub fn plate(commands: &mut Commands, theme: &Theme) -> Entity {
    commands
        .spawn((
            Plate,
            Node {
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(SPACE_16)),
                border: UiRect::all(Val::Px(STROKE_FRAME)),
                ..Node::default()
            },
            plate_frame(*theme, SHADOW_PLATE),
        ))
        .id()
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{BackgroundColor, BoxShadow};

    use super::Plate;
    use crate::kit::plate;
    use crate::kit::test_support;
    use crate::theme::{
        ColorToken, Theme, ThemedBackground, ThemedBorder, ThemedShadow, SHADOW_PLATE,
    };

    #[test]
    fn a_plate_carries_its_marker_fill_bevel_and_hard_shadow() {
        let mut app = test_support::kit_app();
        let entity =
            test_support::spawn_with(&mut app, |commands, theme, _| plate::plate(commands, theme));
        let node = app.world().entity(entity);
        assert!(node.contains::<Plate>());
        assert_eq!(
            node.get::<ThemedBackground>(),
            Some(&ThemedBackground(ColorToken::Plate))
        );
        assert_eq!(
            node.get::<BackgroundColor>().map(|c| c.0),
            Some(Theme::play().color(ColorToken::Plate))
        );
        assert_eq!(
            node.get::<ThemedBorder>(),
            Some(&ThemedBorder::bevel(
                ColorToken::Chrome2,
                ColorToken::Chrome4
            ))
        );
        let shadow = node.get::<ThemedShadow>().copied();
        assert_eq!(
            shadow,
            Some(ThemedShadow {
                token: ColorToken::Shadow,
                offset: SHADOW_PLATE
            })
        );
        assert!(node.contains::<BoxShadow>());
        assert_eq!(test_support::child_count(app.world(), entity), 0);
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_plate_pads_sixteen_borders_two_and_lays_out_in_a_column() {
        use bevy::prelude::{FlexDirection, UiRect, Val};

        use crate::theme::{SPACE_16, STROKE_FRAME};

        let mut app = test_support::kit_app();
        let entity =
            test_support::spawn_with(&mut app, |commands, theme, _| plate::plate(commands, theme));
        let node = test_support::node_of(app.world(), entity);
        assert_eq!(node.padding, UiRect::all(Val::Px(SPACE_16)));
        assert_eq!(node.border, UiRect::all(Val::Px(STROKE_FRAME)));
        assert_eq!(node.flex_direction, FlexDirection::Column);
    }
}
