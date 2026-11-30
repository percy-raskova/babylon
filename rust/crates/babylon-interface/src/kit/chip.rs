//! The chip.

use bevy::prelude::{Commands, Component, Entity, Node, UiRect, Val};

use crate::theme::{
    cut_images, text, ColorToken, CutFace, CutFrameSpec, InterfaceFonts, Theme, TypeStyle, CUT_SM,
    SPACE_4, SPACE_8, STROKE_HAIR,
};

/// A small raised label.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Chip;

/// Spawns a chip showing `label` and returns its entity.
///
/// The chip is a cut part with a `STROKE_HAIR` frame in `chrome-4` and no
/// shadow; the frame is on the chip's own node. A nine-sliced frame cannot be
/// smaller than twice its border plus one pixel on a side. The chip's height is
/// its text line, its padding and its frame, 24 pixels, so it always holds the
/// frame; its least width does the same for a very short label.
pub fn chip(commands: &mut Commands, theme: &Theme, fonts: &InterfaceFonts, label: &str) -> Entity {
    let frame = CutFrameSpec::new(
        CUT_SM,
        STROKE_HAIR,
        ColorToken::Chrome4,
        ColorToken::Chrome4,
        CutFace::Fill(ColorToken::PlateRaised),
    );
    commands
        .spawn((
            Chip,
            Node {
                padding: UiRect::axes(Val::Px(SPACE_8), Val::Px(SPACE_4)),
                border: UiRect::all(Val::Px(STROKE_HAIR)),
                min_width: Val::Px(f32::from(frame.border()) * 2.0 + 1.0),
                ..Node::default()
            },
            cut_images::frame(frame),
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
    use bevy::prelude::{App, Entity, UiRect, Val};

    use super::Chip;
    use crate::kit::chip;
    use crate::kit::test_support;
    use crate::theme::{
        ColorToken, CutFace, CutFrameSpec, ThemedCutFrame, TypeStyle, CUT_SM, SPACE_4, SPACE_8,
        STROKE_HAIR, STROKE_HEAVY,
    };

    fn spawn(app: &mut App) -> Entity {
        test_support::spawn_with(app, |commands, theme, fonts| {
            chip::chip(commands, theme, fonts, "sealed")
        })
    }

    #[test]
    fn a_chip_is_a_raised_cut_label_with_a_hair_frame_and_no_shadow() {
        let mut app = test_support::kit_app();
        let entity = spawn(&mut app);
        let node = app.world().entity(entity);
        assert!(node.contains::<Chip>());
        assert_eq!(
            node.get::<ThemedCutFrame>(),
            Some(&ThemedCutFrame(CutFrameSpec::new(
                CUT_SM,
                STROKE_HAIR,
                ColorToken::Chrome4,
                ColorToken::Chrome4,
                CutFace::Fill(ColorToken::PlateRaised)
            )))
        );
        test_support::assert_no_paint_of_its_own(app.world(), entity);
        assert_eq!(test_support::child_count(app.world(), entity), 1);
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_chip_sets_its_label_and_spacing_as_specified() {
        let mut app = test_support::kit_app();
        let entity = spawn(&mut app);
        let world = app.world();
        test_support::assert_text(world, entity, "SEALED", TypeStyle::Micro, ColorToken::Ink);
        let node = test_support::node_of(world, entity);
        assert_eq!(
            node.padding,
            UiRect::axes(Val::Px(SPACE_8), Val::Px(SPACE_4))
        );
        assert_eq!(node.border, UiRect::all(Val::Px(STROKE_HAIR)));
    }

    #[test]
    fn a_chip_is_never_smaller_than_its_frame_image_needs() {
        let mut app = test_support::kit_app();
        let entity = spawn(&mut app);
        let node = test_support::node_of(app.world(), entity);
        // A nine-sliced frame cannot be smaller than twice its border plus one.
        let least = 2.0 * (CUT_SM + STROKE_HEAVY) + 1.0;
        assert_eq!(node.min_width, Val::Px(least));
        // The height is the text line, the vertical padding and the frame:
        // 14 + 2 * 4 + 2 * 1 = 24 pixels, which is already above the least.
        let micro = TypeStyle::Micro.spec().line_height;
        assert!(micro + 2.0 * SPACE_4 + 2.0 * STROKE_HAIR >= least);
    }
}
