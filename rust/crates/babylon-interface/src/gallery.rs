//! The gallery: one page that shows every kit widget.

use bevy::ecs::change_detection::DetectChanges;
use bevy::prelude::{
    App, Commands, Component, Entity, FlexDirection, Node, Plugin, Query, Res, Text, UiRect,
    Update, Val, With,
};
use bevy::ui::InteractionDisabled;

use crate::kit::KeyKind;
use crate::kit::{card, chip, hud_bar, key, key_hints, missing_state, plate, ramp_rule, well};
use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemeId, ThemedBorder, TypeStyle, SPACE_12,
    SPACE_16, SPACE_24, SPACE_4, SPACE_6, SPACE_8, STROKE_HAIR,
};

/// The least width of one card on the page, in pixels.
const CARD_MIN_WIDTH: f32 = 320.0;

/// The marker of the text inside the view badge.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct ViewBadgeText;

/// Installs the system that keeps the view badge text in step with the theme.
#[derive(Clone, Copy, Debug, Default)]
pub struct GalleryPlugin;

impl Plugin for GalleryPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, follow_theme_in_badge);
    }
}

/// What the view badge reads in `theme`.
const fn badge_label(theme: Theme) -> &'static str {
    match theme.id() {
        ThemeId::Play => "Known only",
        ThemeId::Observer => "Full view",
    }
}

/// Sets the badge text from the theme whenever the `Theme` resource changes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
fn follow_theme_in_badge(theme: Res<Theme>, mut badges: Query<&mut Text, With<ViewBadgeText>>) {
    if !theme.is_changed() {
        return;
    }
    for mut badge in &mut badges {
        badge.0 = badge_label(*theme).to_uppercase();
    }
}

/// A node that lays its children out in a row with `gap` pixels between them.
fn row(commands: &mut Commands, gap: f32) -> Entity {
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            column_gap: Val::Px(gap),
            ..Node::default()
        })
        .id()
}

/// Adds the view badge to the badge slot of the HUD bar.
fn spawn_badge(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts, slot: Entity) {
    let badge = commands
        .spawn((
            Node {
                padding: UiRect::axes(Val::Px(SPACE_8), Val::Px(SPACE_4)),
                border: UiRect::all(Val::Px(STROKE_HAIR)),
                ..Node::default()
            },
            themed::border(&theme, ThemedBorder::all(ColorToken::Gold)),
        ))
        .with_child((
            ViewBadgeText,
            text::text(
                &theme,
                fonts,
                TypeStyle::Micro,
                ColorToken::Gold,
                badge_label(theme),
            ),
        ))
        .id();
    commands.entity(slot).add_child(badge);
}

/// A wrapper that gives a card an even share of its row, at least 320 pixels.
fn card_cell(commands: &mut Commands, card_root: Entity) -> Entity {
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
            min_width: Val::Px(CARD_MIN_WIDTH),
            ..Node::default()
        })
        .add_child(card_root)
        .id()
}

/// The first card: a county, its readouts and the evidence classes.
fn organizing_card(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let slots = card::card(
        commands,
        &theme,
        fonts,
        "Wayne Organizing Collective",
        Some("Who knows this county?"),
    );
    let line = commands
        .spawn(text::text(
            &theme,
            fonts,
            TypeStyle::Body,
            ColorToken::Ink,
            "The committee meets at the gate before the morning shift.",
        ))
        .id();
    let readouts = row(commands, SPACE_16);
    for (shown, token) in [("1,284 h", ColorToken::Ink), ("$48,200", ColorToken::Gold)] {
        let readout = commands
            .spawn(text::text(&theme, fonts, TypeStyle::Readout, token, shown))
            .id();
        commands.entity(readouts).add_child(readout);
    }
    let chips = row(commands, SPACE_6);
    for label in ["OB Observed", "DR Derived", "CA Calibrated"] {
        let one = chip::chip(commands, &theme, fonts, label);
        commands.entity(chips).add_child(one);
    }
    let read_at = commands
        .spawn(text::text(
            &theme,
            fonts,
            TypeStyle::Micro,
            ColorToken::InkFaint,
            "Read at period 8",
        ))
        .id();
    for child in [line, readouts, chips, read_at] {
        commands.entity(slots.body).add_child(child);
    }
    card_cell(commands, slots.root)
}

/// The second card: a well of modelling limits over a missing state.
fn committee_card(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let slots = card::card(
        commands,
        &theme,
        fonts,
        "Workplace Committee",
        Some("What is true here?"),
    );
    let limits = well::well(commands, &theme);
    for shown in [
        "Shift schedules are not modelled.",
        "Wage losses are not calculated.",
    ] {
        let line = commands
            .spawn(text::text(
                &theme,
                fonts,
                TypeStyle::BodySm,
                ColorToken::InkMuted,
                shown,
            ))
            .id();
        commands.entity(limits).add_child(line);
    }
    let missing = missing_state::missing_state(
        commands,
        &theme,
        fonts,
        "Not computed",
        "This does not establish that nothing changed.",
    );
    commands.entity(slots.body).add_child(limits);
    commands.entity(slots.body).add_child(missing);
    card_cell(commands, slots.root)
}

/// Row 1: a plate that holds the two cards.
fn card_plate(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let plate_root = plate::plate(commands, &theme);
    let cards = row(commands, SPACE_24);
    let first = organizing_card(commands, theme, fonts);
    let second = committee_card(commands, theme, fonts);
    commands.entity(cards).add_children(&[first, second]);
    commands.entity(plate_root).add_child(cards);
    plate_root
}

/// Row 3: the three key kinds at rest, then the same three disabled.
fn key_row(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let keys = row(commands, SPACE_12);
    for disabled in [false, true] {
        for (kind, label) in [
            (KeyKind::Plain, "Inspect"),
            (KeyKind::Primary, "Advance"),
            (KeyKind::Chrome, "Menu"),
        ] {
            let one = key::key(commands, &theme, fonts, kind, label);
            if disabled {
                commands.entity(one).insert(InteractionDisabled);
            }
            commands.entity(keys).add_child(one);
        }
    }
    keys
}

/// The footer of key hints, pushed to the bottom of the body.
fn footer(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let hints = key_hints::key_hints(
        commands,
        &theme,
        fonts,
        &[
            ("Tab", "Next"),
            ("Enter", "Open"),
            ("T", "Switch view"),
            ("Esc", "Quit"),
        ],
    );
    commands
        .spawn(Node {
            margin: UiRect::top(Val::Auto),
            ..Node::default()
        })
        .add_child(hints)
        .id()
}

/// Spawns the whole gallery page and returns its root, the full-window ground.
pub fn spawn(commands: &mut Commands, theme: &Theme, fonts: &InterfaceFonts) -> Entity {
    let ground = commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                ..Node::default()
            },
            themed::background(theme, ColorToken::Field),
        ))
        .id();
    let bar = hud_bar::hud_bar(
        commands,
        theme,
        fonts,
        &["Babylon", "World", "Circuit", "Organize", "Archive"],
    );
    spawn_badge(commands, *theme, fonts, bar.badge);
    let body = commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            padding: UiRect::all(Val::Px(SPACE_24)),
            row_gap: Val::Px(SPACE_24),
            ..Node::default()
        })
        .id();
    let cards = card_plate(commands, *theme, fonts);
    let rule = ramp_rule::ramp_rule(commands, theme);
    let keys = key_row(commands, *theme, fonts);
    let hints = footer(commands, *theme, fonts);
    commands
        .entity(body)
        .add_children(&[cards, rule, keys, hints]);
    commands.entity(ground).add_children(&[bar.root, body]);
    ground
}

#[cfg(test)]
mod tests {
    use bevy::input::InputPlugin;
    use bevy::prelude::{App, Component, Entity, Text, With};
    use bevy::ui::InteractionDisabled;

    use super::{spawn, GalleryPlugin};
    use crate::kit::test_support;
    use crate::kit::{
        Card, Chip, HudBar, Key, KeyHints, KitPlugin, MissingState, Plate, RampRule, Well,
    };
    use crate::theme::{InterfaceThemePlugin, Theme};

    fn gallery_app(theme: Theme) -> App {
        let mut app = App::new();
        app.insert_resource(theme);
        app.add_plugins((
            InputPlugin,
            InterfaceThemePlugin::headless(),
            KitPlugin,
            GalleryPlugin,
        ));
        test_support::spawn_with(&mut app, |commands, theme, fonts| {
            spawn(commands, theme, fonts)
        });
        app.update();
        app
    }

    fn count<C: Component>(app: &mut App) -> usize {
        app.world_mut()
            .query_filtered::<Entity, With<C>>()
            .iter(app.world())
            .count()
    }

    fn shown(app: &mut App) -> Vec<String> {
        let mut query = app.world_mut().query::<&Text>();
        query.iter(app.world()).map(|text| text.0.clone()).collect()
    }

    #[test]
    fn the_page_holds_every_widget_in_both_themes() {
        for theme in [Theme::play(), Theme::observer()] {
            let mut app = gallery_app(theme);
            assert_eq!(count::<HudBar>(&mut app), 1);
            assert_eq!(count::<Plate>(&mut app), 1);
            assert_eq!(count::<Card>(&mut app), 2);
            assert_eq!(count::<Well>(&mut app), 1);
            assert_eq!(count::<Chip>(&mut app), 3);
            assert_eq!(count::<MissingState>(&mut app), 1);
            assert_eq!(count::<RampRule>(&mut app), 1);
            assert_eq!(count::<KeyHints>(&mut app), 1);
            assert_eq!(count::<Key>(&mut app), 6);
            assert_eq!(count::<InteractionDisabled>(&mut app), 3);
            test_support::assert_every_node_square(&mut app);
        }
    }

    #[test]
    fn the_badge_follows_the_theme() {
        let mut app = gallery_app(Theme::play());
        assert!(shown(&mut app).contains(&"KNOWN ONLY".to_owned()));
        app.insert_resource(Theme::observer());
        app.update();
        let texts = shown(&mut app);
        assert!(texts.contains(&"FULL VIEW".to_owned()));
        assert!(!texts.contains(&"KNOWN ONLY".to_owned()));
    }

    #[test]
    fn both_cards_show_their_titles_and_questions() {
        let mut app = gallery_app(Theme::play());
        let texts = shown(&mut app);
        for expected in [
            "WAYNE ORGANIZING COLLECTIVE",
            "Who knows this county?",
            "WORKPLACE COMMITTEE",
            "What is true here?",
        ] {
            assert!(
                texts.iter().any(|text| text.eq_ignore_ascii_case(expected)),
                "missing {expected}"
            );
        }
    }
}
