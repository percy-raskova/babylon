//! The `menus` page: a plate and a card in each state, a menu list and a settings list.

use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::{Commands, Entity, FlexDirection, Node, UiRect, Val};

use super::shared;
use crate::kit::{
    card, key_hints, menu_list, plate, setting_row, BodyPadding, CardSpec, FirstFocus,
    MenuListSpec, MenuRowSpec, PartState, PlateSpec,
};
use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SIZE_INSPECTOR, SPACE_12, SPACE_24,
    SPACE_4,
};

/// The name of a state, as the page shows it.
const fn state_name(state: PartState) -> &'static str {
    match state {
        PartState::Neutral => "Neutral",
        PartState::Selected => "Selected",
        PartState::Critical => "Critical",
    }
}

/// A plate in `state` that holds a card in the same state, with a footer.
fn state_plate(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    state: PartState,
) -> Entity {
    let slots = plate::plate(
        commands,
        &theme,
        fonts,
        PlateSpec {
            title: Some(state_name(state)),
            state,
            body: BodyPadding::Padded,
            footer: false,
        },
    );
    let card_slots = card::card(
        commands,
        &theme,
        fonts,
        CardSpec {
            title: state_name(state),
            question: None,
            state,
            footer: true,
        },
    );
    let line = commands
        .spawn(text::text(
            &theme,
            fonts,
            TypeStyle::BodySm,
            ColorToken::InkMuted,
            "The frame and the tab follow the state.",
        ))
        .id();
    commands.entity(card_slots.body).add_child(line);
    let foot = commands
        .spawn(text::text(
            &theme,
            fonts,
            TypeStyle::Micro,
            ColorToken::InkFaint,
            "Read at period 8",
        ))
        .id();
    commands
        .entity(card_slots.footer.expect("the card asked for a footer"))
        .add_child(foot);
    commands.entity(slots.body).add_child(card_slots.root);
    commands
        .entity(slots.root)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.flex_grow = 1.0;
            node.flex_basis = Val::Px(0.0);
        });
    slots.root
}

/// A row of three plates, one in each state.
fn states_row(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let states = shared::row(commands, SPACE_24);
    for state in [PartState::Neutral, PartState::Selected, PartState::Critical] {
        let one = state_plate(commands, theme, fonts, state);
        commands.entity(states).add_child(one);
    }
    states
}

/// The menu: four rows an available player can choose, two that are not.
fn menu_spec() -> MenuListSpec {
    MenuListSpec::new(vec![
        MenuRowSpec::new("Continue").with_count(1),
        MenuRowSpec::new("New campaign"),
        MenuRowSpec::new("Load a saved game")
            .with_count(0)
            .unavailable("No saved game yet"),
        MenuRowSpec::new("Settings"),
        MenuRowSpec::new("Scenario packs").unavailable("None installed"),
        MenuRowSpec::new("Quit"),
    ])
    .with_group("Main menu")
}

/// A titled plate that holds the menu list.
fn menu_plate(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let slots = plate::plate(
        commands,
        &theme,
        fonts,
        PlateSpec {
            title: Some("Menu"),
            state: PartState::Neutral,
            body: BodyPadding::Flush,
            footer: false,
        },
    );
    let list = menu_list::menu_list(commands, &theme, fonts, &menu_spec());
    commands.entity(list.root).insert(FirstFocus);
    // A flush body: the list meets the plate's edge at the sides and the top, with
    // `SPACE_12` of room below it.
    let below = commands
        .spawn(Node {
            padding: UiRect::bottom(Val::Px(SPACE_12)),
            ..Node::default()
        })
        .add_child(list.root)
        .id();
    commands.entity(slots.body).add_child(below);
    commands
        .entity(slots.root)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.width = Val::Px(SIZE_INSPECTOR);
        });
    slots.root
}

/// A titled plate that holds a settings list: a section heading and two setting rows.
fn settings_plate(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let slots = plate::plate(
        commands,
        &theme,
        fonts,
        PlateSpec {
            title: Some("Settings"),
            state: PartState::Neutral,
            body: BodyPadding::Padded,
            footer: false,
        },
    );
    let list = commands.spawn(setting_row::setting_list()).id();
    setting_row::setting_heading(commands, &theme, fonts, list, "Sound");
    setting_row::setting_row(commands, &theme, fonts, list, "Music volume", "25%");
    setting_row::setting_heading(commands, &theme, fonts, list, "Decision model");
    setting_row::setting_row(commands, &theme, fonts, list, "Run the model on", "CPU");
    commands.entity(slots.body).add_child(list);
    commands
        .entity(slots.root)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.width = Val::Px(SIZE_INSPECTOR);
        });
    slots.root
}

/// The key hints of the page: what the keyboard does in the list.
fn hints(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let row = key_hints::key_hints(
        commands,
        &theme,
        fonts,
        &[
            ("Up Down", "Choose"),
            ("Enter", "Open"),
            ("1 2 3", "Switch page"),
        ],
    );
    commands
        .spawn(Node {
            margin: UiRect::top(Val::Px(SPACE_4)),
            ..Node::default()
        })
        .add_child(row)
        .id()
}

/// Spawns the `menus` page and returns its root, the full-window ground. The
/// ground owns the page's `TabGroup`, so the menu list, which carries `FirstFocus`,
/// holds keyboard focus when the page opens.
pub fn spawn(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let ground = commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                padding: UiRect::all(Val::Px(SPACE_24)),
                row_gap: Val::Px(SPACE_24),
                ..Node::default()
            },
            TabGroup::new(0),
            themed::background(&theme, ColorToken::Field),
        ))
        .id();
    let states = states_row(commands, theme, fonts);
    let menus = shared::row(commands, SPACE_24);
    let menu = menu_plate(commands, theme, fonts);
    let settings = settings_plate(commands, theme, fonts);
    commands.entity(menus).add_children(&[menu, settings]);
    let keys = hints(commands, theme, fonts);
    commands.entity(ground).add_children(&[states, menus, keys]);
    ground
}

#[cfg(test)]
mod tests {
    use bevy::input_focus::tab_navigation::TabGroup;
    use bevy::input_focus::{InputFocus, InputFocusVisible};
    use bevy::prelude::{ChildOf, Entity, Text, UiRect, Val, With};

    use crate::gallery::test_support as gallery_support;
    use crate::gallery::{GalleryPage, PageRoot};
    use crate::kit::setting_row::{SettingHeading, SettingList, SettingRow};
    use crate::kit::test_support;
    use crate::kit::{
        Card, KeyHints, MenuList, MenuListSelection, MenuRow, PartState, Plate, PlateBody,
        RowUnavailable,
    };
    use crate::theme::{Theme, SPACE_12};

    #[test]
    fn the_page_holds_a_plate_and_a_card_in_each_state_the_menu_and_settings_in_both_themes() {
        for theme in [Theme::play(), Theme::observer()] {
            let mut app = gallery_support::page_app(theme, GalleryPage::Menus);
            assert_eq!(gallery_support::count::<PageRoot>(&mut app), 1);
            assert_eq!(gallery_support::count::<Plate>(&mut app), 5);
            assert_eq!(gallery_support::count::<Card>(&mut app), 3);
            assert_eq!(gallery_support::count::<MenuList>(&mut app), 1);
            assert_eq!(gallery_support::count::<MenuRow>(&mut app), 6);
            assert_eq!(gallery_support::count::<RowUnavailable>(&mut app), 2);
            assert_eq!(gallery_support::count::<KeyHints>(&mut app), 1);
            assert_eq!(gallery_support::count::<SettingList>(&mut app), 1);
            assert_eq!(gallery_support::count::<SettingHeading>(&mut app), 2);
            assert_eq!(gallery_support::count::<SettingRow>(&mut app), 2);
            for state in [PartState::Neutral, PartState::Selected, PartState::Critical] {
                let mut query = app.world_mut().query_filtered::<&PartState, With<Plate>>();
                let found = query
                    .iter(app.world())
                    .filter(|found| **found == state)
                    .count();
                assert_eq!(found, if state == PartState::Neutral { 3 } else { 1 });
                let mut query = app.world_mut().query_filtered::<&PartState, With<Card>>();
                let found = query
                    .iter(app.world())
                    .filter(|found| **found == state)
                    .count();
                assert_eq!(found, 1);
            }
            test_support::assert_every_node_square(&mut app);
        }
    }

    #[test]
    fn the_first_available_row_is_selected_and_the_unavailable_rows_say_why() {
        let mut app = gallery_support::page_app(Theme::play(), GalleryPage::Menus);
        let mut lists = app.world_mut().query::<&MenuListSelection>();
        let selection = lists
            .iter(app.world())
            .next()
            .expect("the page holds a menu list")
            .0
            .expect("an available row is selected");
        let world = app.world();
        let label = test_support::descendants(world, selection)
            .into_iter()
            .find_map(|entity| {
                world
                    .entity(entity)
                    .get::<Text>()
                    .map(|text| text.0.clone())
            });
        assert_eq!(label.as_deref(), Some("Continue"));
        let mut reasons = app.world_mut().query::<&RowUnavailable>();
        let mut found: Vec<String> = reasons
            .iter(app.world())
            .map(|reason| reason.0.clone())
            .collect();
        found.sort();
        assert_eq!(found, vec!["No saved game yet", "None installed"]);
    }

    #[test]
    fn the_menu_list_holds_keyboard_focus_when_the_page_opens() {
        let mut app = gallery_support::page_app(Theme::play(), GalleryPage::Menus);
        let mut lists = app.world_mut().query_filtered::<Entity, With<MenuList>>();
        let list = lists
            .iter(app.world())
            .next()
            .expect("the page holds a menu list");
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(list));
        assert!(app.world().resource::<InputFocusVisible>().0);
    }

    #[test]
    fn the_menu_plate_is_flush_with_the_list_in_a_wrapper_with_twelve_below() {
        let mut app = gallery_support::page_app(Theme::play(), GalleryPage::Menus);
        let mut lists = app.world_mut().query_filtered::<Entity, With<MenuList>>();
        let list = lists
            .iter(app.world())
            .next()
            .expect("the page holds a menu list");
        let world = app.world();
        let wrapper = world
            .entity(list)
            .get::<ChildOf>()
            .expect("the list is in a wrapper")
            .parent();
        assert_eq!(
            test_support::node_of(world, wrapper).padding,
            UiRect::bottom(Val::Px(SPACE_12))
        );
        let body = world
            .entity(wrapper)
            .get::<ChildOf>()
            .expect("the wrapper is in the body")
            .parent();
        assert!(world.entity(body).contains::<PlateBody>());
        assert_eq!(test_support::node_of(world, body).padding, UiRect::ZERO);
    }

    #[test]
    fn the_page_root_owns_the_only_tab_group() {
        let mut app = gallery_support::page_app(Theme::play(), GalleryPage::Menus);
        assert_eq!(gallery_support::count::<TabGroup>(&mut app), 1);
    }
}
