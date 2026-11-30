//! The view badge: which view of the world the page shows.

use bevy::ecs::change_detection::DetectChanges;
use bevy::prelude::{Commands, Component, Entity, Node, Query, Res, Text, UiRect, Val, With};

use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemeId, ThemedBackground, ThemedBorder,
    ThemedText, TypeStyle, SPACE_4, SPACE_8, STROKE_HAIR,
};

/// The badge: `KNOWN ONLY` recessed in the play theme, `FULL VIEW` as a raised
/// gold block in the observer theme.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct ViewBadge;

/// The label inside a view badge.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct ViewBadgeLabel;

/// What the badge looks like in one theme.
struct Form {
    /// The words, before the style's upper-casing.
    words: &'static str,
    /// The label colour.
    label: ColorToken,
    /// The fill.
    fill: ColorToken,
    /// The line on every side.
    line: ColorToken,
}

/// The badge's form in `theme`.
const fn form(theme: Theme) -> Form {
    match theme.id() {
        ThemeId::Play => Form {
            words: "Known only",
            label: ColorToken::Gold,
            fill: ColorToken::Field,
            line: ColorToken::Chrome4,
        },
        ThemeId::Observer => Form {
            words: "Full view",
            label: ColorToken::OnGold,
            fill: ColorToken::Gold,
            line: ColorToken::Gold,
        },
    }
}

/// Spawns a view badge in the form of `theme` and returns its entity.
pub fn view_badge(commands: &mut Commands, theme: &Theme, fonts: &InterfaceFonts) -> Entity {
    let form = form(*theme);
    commands
        .spawn((
            ViewBadge,
            Node {
                padding: UiRect::axes(Val::Px(SPACE_8), Val::Px(SPACE_4)),
                border: UiRect::all(Val::Px(STROKE_HAIR)),
                ..Node::default()
            },
            themed::background(theme, form.fill),
            themed::border(theme, ThemedBorder::all(form.line)),
        ))
        .with_child((
            ViewBadgeLabel,
            text::text(theme, fonts, TypeStyle::Micro, form.label, form.words),
        ))
        .id()
}

/// Sets every badge's words and themed tokens when the `Theme` resource
/// changes; `apply_theme` then repaints them.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(super) fn follow_theme(
    theme: Res<Theme>,
    mut badges: Query<(&mut ThemedBackground, &mut ThemedBorder), With<ViewBadge>>,
    mut labels: Query<(&mut Text, &mut ThemedText), With<ViewBadgeLabel>>,
) {
    if !theme.is_changed() {
        return;
    }
    let form = form(*theme);
    for (mut fill, mut line) in &mut badges {
        *fill = ThemedBackground(form.fill);
        *line = ThemedBorder::all(form.line);
    }
    for (mut words, mut colour) in &mut labels {
        words.0 = text::displayed(TypeStyle::Micro, form.words);
        *colour = ThemedText(form.label);
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::InputPlugin;
    use bevy::prelude::{
        App, BackgroundColor, BorderColor, Entity, Node, Text, TextColor, UiRect, Val,
    };

    use super::ViewBadge;
    use crate::kit::test_support;
    use crate::kit::{view_badge, KitPlugin};
    use crate::theme::{
        ColorToken, InterfaceThemePlugin, Theme, ThemedBackground, ThemedBorder, TypeStyle,
        SPACE_4, SPACE_8, STROKE_HAIR,
    };

    fn badge_app(theme: Theme) -> App {
        let mut app = App::new();
        app.insert_resource(theme);
        app.add_plugins((InputPlugin, InterfaceThemePlugin::headless(), KitPlugin));
        app
    }

    fn assert_form(
        app: &mut App,
        badge: bevy::prelude::Entity,
        words: &str,
        label: ColorToken,
        fill: ColorToken,
        line: ColorToken,
    ) {
        let world = app.world();
        test_support::assert_text(world, badge, words, TypeStyle::Micro, label);
        let root = world.entity(badge);
        assert!(root.contains::<ViewBadge>());
        assert_eq!(
            root.get::<ThemedBackground>(),
            Some(&ThemedBackground(fill))
        );
        assert_eq!(root.get::<ThemedBorder>(), Some(&ThemedBorder::all(line)));
        let node = root.get::<Node>().cloned().unwrap_or_default();
        assert_eq!(
            node.padding,
            UiRect::axes(Val::Px(SPACE_8), Val::Px(SPACE_4))
        );
        assert_eq!(node.border, UiRect::all(Val::Px(STROKE_HAIR)));
    }

    const PLAY: (&str, ColorToken, ColorToken, ColorToken) = (
        "KNOWN ONLY",
        ColorToken::Gold,
        ColorToken::Field,
        ColorToken::Chrome4,
    );
    const OBSERVER: (&str, ColorToken, ColorToken, ColorToken) = (
        "FULL VIEW",
        ColorToken::OnGold,
        ColorToken::Gold,
        ColorToken::Gold,
    );

    #[test]
    fn the_play_form_is_recessed() {
        let mut app = badge_app(Theme::play());
        let badge = test_support::spawn_with(&mut app, view_badge::view_badge);
        assert_form(&mut app, badge, PLAY.0, PLAY.1, PLAY.2, PLAY.3);
        app.update();
        assert_form(&mut app, badge, PLAY.0, PLAY.1, PLAY.2, PLAY.3);
    }

    #[test]
    fn the_observer_form_after_a_switch_is_the_gold_block() {
        let mut app = badge_app(Theme::play());
        let badge = test_support::spawn_with(&mut app, view_badge::view_badge);
        app.update();
        app.insert_resource(Theme::observer());
        app.update();
        assert_form(
            &mut app, badge, OBSERVER.0, OBSERVER.1, OBSERVER.2, OBSERVER.3,
        );
        assert_eq!(
            test_support::text_color_of(&mut app, "FULL VIEW"),
            Some(Theme::observer().color(ColorToken::OnGold))
        );
        app.insert_resource(Theme::play());
        app.update();
        assert_form(&mut app, badge, PLAY.0, PLAY.1, PLAY.2, PLAY.3);
        let mut texts = app.world_mut().query::<&Text>();
        assert!(texts.iter(app.world()).all(|text| text.0 != "FULL VIEW"));
    }

    #[test]
    fn a_badge_spawned_in_the_observer_theme_starts_in_that_form() {
        let mut app = badge_app(Theme::observer());
        let badge = test_support::spawn_with(&mut app, view_badge::view_badge);
        assert_form(
            &mut app, badge, OBSERVER.0, OBSERVER.1, OBSERVER.2, OBSERVER.3,
        );
        app.update();
        assert_form(
            &mut app, badge, OBSERVER.0, OBSERVER.1, OBSERVER.2, OBSERVER.3,
        );
    }

    /// Asserts the painted colours of the badge (not its themed tokens).
    fn assert_painted(
        app: &App,
        badge: Entity,
        theme: Theme,
        label: ColorToken,
        fill: ColorToken,
        line: ColorToken,
    ) {
        let world = app.world();
        let root = world.entity(badge);
        assert_eq!(
            root.get::<BackgroundColor>().map(|c| c.0),
            Some(theme.color(fill))
        );
        assert_eq!(
            root.get::<BorderColor>()
                .map(|b| (b.top, b.right, b.bottom, b.left)),
            Some((
                theme.color(line),
                theme.color(line),
                theme.color(line),
                theme.color(line)
            ))
        );
        let labels = test_support::descendants(world, badge);
        let painted = labels
            .iter()
            .find_map(|e| world.entity(*e).get::<TextColor>());
        assert_eq!(painted.map(|c| c.0), Some(theme.color(label)));
    }

    #[test]
    fn one_update_after_a_switch_paints_the_new_form_in_the_new_palette() {
        let mut app = badge_app(Theme::play());
        let badge = test_support::spawn_with(&mut app, view_badge::view_badge);
        app.update();
        app.insert_resource(Theme::observer());
        app.update();
        assert_painted(
            &app,
            badge,
            Theme::observer(),
            OBSERVER.1,
            OBSERVER.2,
            OBSERVER.3,
        );
        app.insert_resource(Theme::play());
        app.update();
        assert_painted(&app, badge, Theme::play(), PLAY.1, PLAY.2, PLAY.3);
    }
}
