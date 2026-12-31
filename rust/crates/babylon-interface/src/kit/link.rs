//! A name that can be pressed, where it stands in a page.

use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::prelude::{
    Bundle, Changed, Children, Commands, Component, Entity, Has, Or, Outline, Query, Res,
    Underline, With,
};
use bevy::text::TextLayoutInfo;
use bevy::ui::Pressed;
use bevy::ui_widgets::Button;

use crate::theme::{themed, ColorToken, Theme, ThemedOutline, ThemedText, SPACE_2, STROKE_FRAME};

/// A name that can be pressed, with its ink at rest and its ink when it's lit.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct Link {
    /// The ink of the text around it.
    pub rest: ColorToken,
    /// The ink under the pointer, while it's pressed, and while it names what is picked.
    pub lit: ColorToken,
}

/// Put on the link that names what is picked.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct LinkChosen;

/// What makes a text node a link. The node keeps its words, its size and its place.
///
/// The link is Bevy's headless `Button`, as the key is: it sends `Activate` on a click, on Enter and on Space. A line
/// under its words says that it can be pressed.
#[must_use]
pub fn link(rest: ColorToken, lit: ColorToken) -> impl Bundle {
    (
        Link { rest, lit },
        Button,
        Hovered::default(),
        TabIndex(0),
        ThemedText(rest),
        Underline,
    )
}

/// What the look system reads and paints of a link.
type LinkItem = (
    Entity,
    &'static Link,
    &'static Hovered,
    Has<Pressed>,
    Has<LinkChosen>,
    Has<ThemedOutline>,
    &'static mut ThemedText,
);

/// Sets every link's look from its hover, press, focus and choice in one frame. A page may lay itself anew in the same
/// frame, so a link can be gone by the time that its ring comes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(super) fn apply_link_looks(
    mut commands: Commands,
    theme: Res<Theme>,
    focus: Res<InputFocus>,
    focus_visible: Res<InputFocusVisible>,
    mut links: Query<LinkItem, With<Link>>,
) {
    for (entity, link, hovered, pressed, chosen, ringed, mut ink) in &mut links {
        let next = if pressed || chosen || hovered.get() {
            link.lit
        } else {
            link.rest
        };
        if ink.0 != next {
            ink.0 = next;
        }
        let ring = focus_visible.0 && focus.get() == Some(entity);
        if ring && !ringed {
            commands.entity(entity).try_insert(themed::outline(
                &theme,
                ColorToken::Gold,
                STROKE_FRAME,
                SPACE_2,
            ));
        } else if !ring && ringed {
            commands
                .entity(entity)
                .try_remove::<(ThemedOutline, Outline)>();
        }
    }
}

/// Keeps the line under every link at least one pixel of the screen thick.
///
/// A font asks for a line as thin as its letters are small, and one thinner than a pixel can fall between two rows of
/// pixels and not show. The layout counts in pixels of the screen, so this holds at every size of the window.
pub(super) fn keep_lines_whole(mut lines: Query<&mut TextLayoutInfo, UnderlinedAnew>) {
    for mut layout in &mut lines {
        if layout
            .run_geometry
            .iter()
            .any(|run| run.underline_thickness < 1.0)
        {
            for run in &mut layout.run_geometry {
                run.underline_thickness = run.underline_thickness.max(1.0);
            }
        }
    }
}

/// A line of text laid out since the last look, with a line under it or with parts of its own that may have one.
type UnderlinedAnew = (
    Or<(With<Underline>, With<Children>)>,
    Changed<TextLayoutInfo>,
);

#[cfg(test)]
mod tests {
    use bevy::input_focus::{InputFocus, InputFocusVisible};
    use bevy::picking::hover::Hovered;
    use bevy::prelude::{children, App, Entity, Outline, TextSpan, Underline};
    use bevy::text::{RunGeometry, TextLayoutInfo};
    use bevy::ui::Pressed;

    use super::{link, LinkChosen};
    use crate::kit::test_support;
    use crate::theme::{text, ColorToken, ThemedText, TypeStyle};

    fn name(app: &mut App) -> Entity {
        test_support::spawn_with(app, |commands, theme, fonts| {
            let words = text::text(
                theme,
                fonts,
                TypeStyle::Body,
                ColorToken::Print,
                "Steel mill",
            );
            commands
                .spawn(words)
                .insert(link(ColorToken::Print, ColorToken::PrintRed))
                .id()
        })
    }

    fn ink(app: &App, link: Entity) -> ColorToken {
        app.world()
            .entity(link)
            .get::<ThemedText>()
            .expect("the link's ink")
            .0
    }

    /// At the size of a caption in a window of 1366 by 768 the font asks for 0.65 of a pixel.
    #[test]
    fn the_line_under_a_link_is_never_thinner_than_a_pixel() {
        let mut app = test_support::kit_plugin_app();
        let link = name(&mut app);
        let run = |underline_thickness| RunGeometry {
            underline_thickness,
            ..RunGeometry::default()
        };
        app.world_mut().entity_mut(link).insert(TextLayoutInfo {
            run_geometry: vec![run(0.65), run(1.5)],
            ..TextLayoutInfo::default()
        });
        app.update();
        let layout = app.world().entity(link).get::<TextLayoutInfo>();
        let lines = layout.expect("the link is laid out").run_geometry.iter();
        assert_eq!(
            lines.map(|run| run.underline_thickness).collect::<Vec<_>>(),
            [1.0, 1.5]
        );
    }

    /// The layout of a line belongs to the line, also where the link is one part of it.
    #[test]
    fn a_link_inside_a_line_keeps_its_own_line_too() {
        let mut app = test_support::kit_plugin_app();
        let run_geometry = vec![RunGeometry {
            underline_thickness: 0.65,
            ..RunGeometry::default()
        }];
        let layout = TextLayoutInfo {
            run_geometry,
            ..TextLayoutInfo::default()
        };
        let part = (
            TextSpan::new("Steel mill"),
            link(ColorToken::Print, ColorToken::PrintRed),
        );
        let line = app.world_mut().spawn((layout, children![part])).id();
        app.update();
        let layout = app.world().entity(line).get::<TextLayoutInfo>();
        let first = &layout.expect("the line is laid out").run_geometry[0];
        assert!((first.underline_thickness - 1.0).abs() < f32::EPSILON);
    }

    #[test]
    fn a_link_lights_under_the_pointer_and_while_it_names_what_is_picked() {
        let mut app = test_support::kit_plugin_app();
        let link = name(&mut app);
        app.update();
        assert!(app.world().entity(link).contains::<Underline>());
        assert_eq!(ink(&app, link), ColorToken::Print);
        app.world_mut().entity_mut(link).insert(Hovered(true));
        app.update();
        assert_eq!(ink(&app, link), ColorToken::PrintRed);
        app.world_mut()
            .entity_mut(link)
            .insert((Hovered(false), LinkChosen));
        app.update();
        assert_eq!(ink(&app, link), ColorToken::PrintRed);
        app.world_mut().entity_mut(link).remove::<LinkChosen>();
        app.update();
        assert_eq!(ink(&app, link), ColorToken::Print);
        app.world_mut().entity_mut(link).insert(Pressed);
        app.update();
        assert_eq!(ink(&app, link), ColorToken::PrintRed);
    }

    #[test]
    fn a_link_in_focus_has_a_ring_and_loses_it_with_the_focus() {
        let mut app = test_support::kit_plugin_app();
        let link = name(&mut app);
        app.insert_resource(InputFocus::from_entity(link))
            .insert_resource(InputFocusVisible(true));
        app.update();
        app.update();
        assert!(app.world().entity(link).contains::<Outline>());
        app.insert_resource(InputFocusVisible(false));
        app.update();
        app.update();
        assert!(!app.world().entity(link).contains::<Outline>());
    }
}
