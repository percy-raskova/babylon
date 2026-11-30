//! The card.

use bevy::prelude::{AlignItems, Commands, Component, Entity, FlexDirection, Node, UiRect, Val};

use super::plate;
use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SHADOW_CARD, SIZE_CARD_MIN,
    SIZE_NAMEPLATE, SPACE_12, SPACE_16, STROKE_FRAME,
};

/// A framed card: a nameplate bar over a padded body.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Card;

/// The chrome bar at the top of a card, which carries its title.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct CardNameplate;

/// The padded body of a card; put content in it as children.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct CardBody;

/// The entities of a spawned card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CardSlots {
    /// The card itself.
    pub root: Entity,
    /// The nameplate bar.
    pub nameplate: Entity,
    /// The body, where the caller adds content after the optional question.
    pub body: Entity,
}

/// Spawns a card titled `title`. A `question` becomes the first line of the
/// body, in the caption style and gold. A card is at least `SIZE_CARD_MIN` wide.
pub fn card(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    title: &str,
    question: Option<&str>,
) -> CardSlots {
    let root = commands
        .spawn((
            Card,
            Node {
                flex_direction: FlexDirection::Column,
                min_width: Val::Px(SIZE_CARD_MIN),
                border: UiRect::all(Val::Px(STROKE_FRAME)),
                ..Node::default()
            },
            plate::plate_frame(*theme, SHADOW_CARD),
        ))
        .id();
    let nameplate = commands
        .spawn((
            CardNameplate,
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(SIZE_NAMEPLATE),
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(Val::Px(SPACE_12)),
                ..Node::default()
            },
            themed::chrome_bar(theme, SIZE_NAMEPLATE, 0.0),
        ))
        .with_child(text::text(
            theme,
            fonts,
            TypeStyle::Nameplate,
            ColorToken::OnChrome,
            title,
        ))
        .id();
    let body = commands
        .spawn((
            CardBody,
            Node {
                flex_direction: FlexDirection::Column,
                row_gap: Val::Px(SPACE_12),
                padding: UiRect::all(Val::Px(SPACE_16)),
                ..Node::default()
            },
        ))
        .id();
    if let Some(question) = question {
        commands.entity(body).with_child(text::text(
            theme,
            fonts,
            TypeStyle::Caption,
            ColorToken::Gold,
            question,
        ));
    }
    commands.entity(root).add_children(&[nameplate, body]);
    CardSlots {
        root,
        nameplate,
        body,
    }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Entity;

    use super::{Card, CardBody, CardNameplate};
    use crate::kit::card;
    use crate::kit::test_support;
    use crate::theme::{
        ChromeBar, ColorToken, Theme, ThemedBackground, ThemedBorder, ThemedShadow, SHADOW_CARD,
        SIZE_NAMEPLATE,
    };

    #[test]
    fn a_card_has_a_nameplate_bar_a_body_and_an_optional_question() {
        let mut app = test_support::kit_app();
        let slots = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            card::card(commands, theme, fonts, "Signals", Some("Who pays?"))
        });
        let bare = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            card::card(commands, theme, fonts, "Signals", None)
        });
        let world = app.world();
        let root = world.entity(slots.root);
        assert!(root.contains::<Card>());
        assert_eq!(
            root.get::<ThemedBackground>(),
            Some(&ThemedBackground(ColorToken::Plate))
        );
        assert_eq!(
            root.get::<ThemedBorder>(),
            Some(&ThemedBorder::bevel(
                ColorToken::Chrome2,
                ColorToken::Chrome4
            ))
        );
        assert_eq!(
            root.get::<ThemedShadow>().map(|s| s.offset),
            Some(SHADOW_CARD)
        );
        assert_eq!(test_support::child_count(world, slots.root), 2);
        assert!(world.entity(slots.body).contains::<CardBody>());
        assert_eq!(test_support::child_count(world, slots.body), 1);
        assert_eq!(test_support::child_count(world, bare.body), 0);
        let bar: Entity = slots.nameplate;
        assert!(world.entity(bar).contains::<CardNameplate>());
        assert_eq!(
            world.entity(bar).get::<ChromeBar>(),
            Some(&ChromeBar::new(SIZE_NAMEPLATE, 0.0))
        );
        assert_eq!(test_support::child_count(world, bar), 1);
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_theme_switch_repaints_the_nameplate_label() {
        let mut app = test_support::kit_app();
        test_support::spawn_with(&mut app, |commands, theme, fonts| {
            card::card(commands, theme, fonts, "Signals", None)
        });
        app.update();
        let play = Theme::play().color(ColorToken::OnChrome);
        assert_eq!(test_support::text_color_of(&mut app, "SIGNALS"), Some(play));
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        assert_eq!(
            test_support::text_color_of(&mut app, "SIGNALS"),
            Some(Theme::observer().color(ColorToken::OnChrome))
        );
    }

    #[test]
    fn a_card_sets_its_text_and_spacing_as_specified() {
        use bevy::prelude::{FlexDirection, UiRect, Val};

        use crate::theme::{TypeStyle, SIZE_CARD_MIN, SPACE_12, SPACE_16, STROKE_FRAME};

        let mut app = test_support::kit_app();
        let slots = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            card::card(commands, theme, fonts, "Signals", Some("Who pays?"))
        });
        let world = app.world();
        test_support::assert_text(
            world,
            slots.nameplate,
            "SIGNALS",
            TypeStyle::Nameplate,
            ColorToken::OnChrome,
        );
        test_support::assert_text(
            world,
            slots.body,
            "Who pays?",
            TypeStyle::Caption,
            ColorToken::Gold,
        );
        let root = test_support::node_of(world, slots.root);
        assert_eq!(root.border, UiRect::all(Val::Px(STROKE_FRAME)));
        assert_eq!(root.flex_direction, FlexDirection::Column);
        let body = test_support::node_of(world, slots.body);
        assert_eq!(body.padding, UiRect::all(Val::Px(SPACE_16)));
        assert_eq!(body.row_gap, Val::Px(SPACE_12));
        assert_eq!(body.flex_direction, FlexDirection::Column);
        assert_eq!(root.min_width, Val::Px(SIZE_CARD_MIN));
        let bar = test_support::node_of(world, slots.nameplate);
        assert_eq!(bar.height, Val::Px(SIZE_NAMEPLATE));
        assert_eq!(bar.width, Val::Percent(100.0));
    }
}
