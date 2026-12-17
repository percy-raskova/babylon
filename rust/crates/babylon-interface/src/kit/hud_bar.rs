//! The HUD bar.

use bevy::prelude::{AlignItems, Commands, Component, Entity, FlexDirection, Node, UiRect, Val};

use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SIZE_HUD, SPACE_16,
};

/// The bar across the top of the screen.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct HudBar;

/// The slot at the right end of a HUD bar that holds the view badge.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct ViewBadgeSlot;

/// The entities of a spawned HUD bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HudBarSlots {
    /// The bar itself.
    pub root: Entity,
    /// The empty view badge slot, last in the row.
    pub badge: Entity,
}

/// Spawns a HUD bar with one label for each of `labels`, then the badge slot.
pub fn hud_bar(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    labels: &[&str],
) -> HudBarSlots {
    let root = commands
        .spawn((
            HudBar,
            Node {
                width: Val::Percent(100.0),
                height: Val::Px(SIZE_HUD),
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: Val::Px(SPACE_16),
                padding: UiRect::horizontal(Val::Px(SPACE_16)),
                ..Node::default()
            },
            themed::chrome_bar(theme, SIZE_HUD, 0.0),
        ))
        .id();
    for label in labels {
        commands.entity(root).with_child(text::text(
            theme,
            fonts,
            TypeStyle::HudLabel,
            ColorToken::OnChrome,
            label,
        ));
    }
    let badge = commands
        .spawn((
            ViewBadgeSlot,
            Node {
                margin: UiRect::left(Val::Auto),
                ..Node::default()
            },
        ))
        .id();
    commands.entity(root).add_child(badge);
    HudBarSlots { root, badge }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::Node;
    use bevy::prelude::Val;

    use super::{HudBar, ViewBadgeSlot};
    use crate::kit::hud_bar;
    use crate::kit::test_support;
    use crate::theme::{ChromeBar, SIZE_HUD};

    #[test]
    fn a_hud_bar_is_a_chrome_bar_with_labels_and_a_badge_slot() {
        let mut app = test_support::kit_app();
        let slots = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            hud_bar::hud_bar(commands, theme, fonts, &["Period 4", "Michigan"])
        });
        let world = app.world();
        let root = world.entity(slots.root);
        assert!(root.contains::<HudBar>());
        assert_eq!(
            root.get::<ChromeBar>(),
            Some(&ChromeBar::new(SIZE_HUD, 0.0))
        );
        assert_eq!(
            root.get::<Node>().map(|n| n.height),
            Some(Val::Px(SIZE_HUD))
        );
        assert_eq!(test_support::child_count(world, slots.root), 3);
        assert!(world.entity(slots.badge).contains::<ViewBadgeSlot>());
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_hud_bar_sets_its_labels_and_spacing_as_specified() {
        use bevy::prelude::{FlexDirection, UiRect, Val};

        use crate::theme::{ColorToken, TypeStyle, SPACE_16};

        let mut app = test_support::kit_app();
        let slots = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            hud_bar::hud_bar(commands, theme, fonts, &["Period 4", "Michigan"])
        });
        let world = app.world();
        for shown in ["PERIOD 4", "MICHIGAN"] {
            test_support::assert_text(
                world,
                slots.root,
                shown,
                TypeStyle::HudLabel,
                ColorToken::OnChrome,
            );
        }
        let node = test_support::node_of(world, slots.root);
        assert_eq!(node.padding, UiRect::horizontal(Val::Px(SPACE_16)));
        assert_eq!(node.column_gap, Val::Px(SPACE_16));
        assert_eq!(node.width, Val::Percent(100.0));
        assert_eq!(node.flex_direction, FlexDirection::Row);
        let badge = test_support::node_of(world, slots.badge);
        assert_eq!(badge.margin, UiRect::left(Val::Auto));
    }
}
