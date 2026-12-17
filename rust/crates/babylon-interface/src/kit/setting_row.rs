//! The setting row: one preference of a settings page, with its label at the left and its
//! current value at the right, and the list and the section heading that hold such rows.
//!
//! The kit draws the parts only. The caller makes a row a control: it adds its own component,
//! the press and key handling and the keyboard focus, and it writes the `Text` of the value
//! slot when the value changes.

use bevy::prelude::{
    AlignItems, Bundle, ChildOf, Commands, Component, Entity, FlexDirection, JustifyContent, Node,
    UiRect, Val,
};

use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemedBorder, TypeStyle, SIZE_CONTROL,
    SPACE_12, SPACE_16, SPACE_4, SPACE_6, STROKE_HAIR,
};

/// The column that holds the headings, rows and notes of a settings page.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct SettingList;

/// The heading of one section of a settings page.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct SettingHeading;

/// One row of a settings page: a label and the current value.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct SettingRow;

/// The value text of a setting row.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct SettingValue;

/// The entities of one setting row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingRowSlots {
    /// The row. The caller adds its control components here.
    pub root: Entity,
    /// The label text.
    pub label: Entity,
    /// The value text, which the caller rewrites when the value changes.
    pub value: Entity,
}

/// The list column as a bundle, so a caller can make an existing child slot the list.
///
/// It fills the width of its parent and keeps its height: a list in a scrolling column scrolls
/// with the column.
#[must_use]
pub fn setting_list() -> impl Bundle {
    (
        SettingList,
        Node {
            flex_direction: FlexDirection::Column,
            row_gap: Val::Px(SPACE_4),
            width: Val::Percent(100.0),
            min_width: Val::Px(0.0),
            flex_shrink: 0.0,
            ..Node::default()
        },
    )
}

/// Spawns a section heading under `parent`: upper-case gold, with room above it.
pub fn setting_heading(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    parent: Entity,
    title: &str,
) -> Entity {
    commands
        .spawn((
            SettingHeading,
            text::text(theme, fonts, TypeStyle::HudLabel, ColorToken::Gold, title),
            Node {
                margin: UiRect::top(Val::Px(SPACE_12)),
                ..Node::default()
            },
            ChildOf(parent),
        ))
        .id()
}

/// Spawns a setting row under `parent`. The label sits at the left and the value at the right
/// of a row of the control height, over a hairline rule.
pub fn setting_row(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    parent: Entity,
    label: &str,
    value: &str,
) -> SettingRowSlots {
    let root = commands
        .spawn((
            SettingRow,
            Node {
                flex_direction: FlexDirection::Row,
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::Center,
                column_gap: Val::Px(SPACE_16),
                min_height: Val::Px(SIZE_CONTROL),
                padding: UiRect::axes(Val::Px(SPACE_12), Val::Px(SPACE_6)),
                border: UiRect::bottom(Val::Px(STROKE_HAIR)),
                flex_shrink: 0.0,
                ..Node::default()
            },
            themed::border(theme, ThemedBorder::all(ColorToken::Chrome3)),
            ChildOf(parent),
        ))
        .id();
    let label = commands
        .spawn((
            text::text(theme, fonts, TypeStyle::BodySm, ColorToken::Ink, label),
            ChildOf(root),
        ))
        .id();
    let value = commands
        .spawn((
            SettingValue,
            text::text(
                theme,
                fonts,
                TypeStyle::BodySmStrong,
                ColorToken::Gold,
                value,
            ),
            ChildOf(root),
        ))
        .id();
    SettingRowSlots { root, label, value }
}

#[cfg(test)]
mod tests {
    use bevy::prelude::{ChildOf, FlexDirection, JustifyContent, UiRect, Val};

    use super::{SettingList, SettingRow, SettingValue};
    use crate::kit::test_support;
    use crate::theme::{
        ColorToken, ThemedBorder, TypeStyle, SIZE_CONTROL, SPACE_12, SPACE_4, STROKE_HAIR,
    };

    #[test]
    fn a_setting_row_puts_its_label_at_the_left_and_its_value_at_the_right() {
        let mut app = test_support::kit_app();
        let list = app.world_mut().spawn(super::setting_list()).id();
        let slots = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            super::setting_row(commands, theme, fonts, list, "Interface size", "Automatic")
        });
        let world = app.world();
        assert!(world.entity(list).contains::<SettingList>());
        assert_eq!(
            test_support::node_of(world, list).flex_direction,
            FlexDirection::Column,
            "the list stacks its rows"
        );
        assert_eq!(test_support::node_of(world, list).row_gap, Val::Px(SPACE_4));
        let row = world.entity(slots.root);
        assert!(row.contains::<SettingRow>());
        assert_eq!(row.get::<ChildOf>().map(ChildOf::parent), Some(list));
        let node = test_support::node_of(world, slots.root);
        assert_eq!(
            node.justify_content,
            JustifyContent::SpaceBetween,
            "the value sits at the far edge from the label"
        );
        assert_eq!(node.min_height, Val::Px(SIZE_CONTROL));
        assert_eq!(node.border, UiRect::bottom(Val::Px(STROKE_HAIR)));
        assert_eq!(
            row.get::<ThemedBorder>(),
            Some(&ThemedBorder::all(ColorToken::Chrome3))
        );
        assert_eq!(test_support::child_count(world, slots.root), 2);
        test_support::assert_text(
            world,
            slots.root,
            "Interface size",
            TypeStyle::BodySm,
            ColorToken::Ink,
        );
        test_support::assert_text(
            world,
            slots.root,
            "Automatic",
            TypeStyle::BodySmStrong,
            ColorToken::Gold,
        );
        assert!(world.entity(slots.value).contains::<SettingValue>());
        assert!(!world.entity(slots.label).contains::<SettingValue>());
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_setting_heading_is_an_upper_case_gold_label_with_room_above() {
        let mut app = test_support::kit_app();
        let list = app.world_mut().spawn(super::setting_list()).id();
        let heading = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            super::setting_heading(commands, theme, fonts, list, "Sound")
        });
        let world = app.world();
        test_support::assert_text(world, list, "SOUND", TypeStyle::HudLabel, ColorToken::Gold);
        assert_eq!(
            test_support::node_of(world, heading).margin,
            UiRect::top(Val::Px(SPACE_12))
        );
    }
}
