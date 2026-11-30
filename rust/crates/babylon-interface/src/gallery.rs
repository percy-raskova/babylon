//! The gallery: one page that shows every kit widget.

use bevy::input_focus::tab_navigation::TabGroup;
use bevy::prelude::{AlignItems, Commands, Component, Entity, FlexDirection, Node, UiRect, Val};
use bevy::ui::InteractionDisabled;

use crate::kit::{
    card, chip, hud_bar, key, key_hints, missing_state, plate, ramp_rule, view_badge, well,
};
use crate::kit::{CardSpec, KeyKind, PartState, PlateSpec};
use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SPACE_12, SPACE_16, SPACE_24,
    SPACE_6,
};

/// The row that holds the two cards of the plate.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct CardRow;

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

/// A wrapper that gives a card an even share of its row; the card keeps its own
/// least width.
fn card_cell(commands: &mut Commands, card_root: Entity) -> Entity {
    commands
        .entity(card_root)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.flex_grow = 1.0;
        });
    commands
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_grow: 1.0,
            flex_basis: Val::Px(0.0),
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
        CardSpec {
            title: "Wayne Organizing Collective",
            question: Some("Who knows this county?"),
            state: PartState::Neutral,
            footer: false,
        },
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
        CardSpec {
            title: "Workplace Committee",
            question: Some("What is true here?"),
            state: PartState::Neutral,
            footer: false,
        },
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
    let slots = plate::plate(
        commands,
        &theme,
        fonts,
        PlateSpec {
            title: None,
            state: PartState::Neutral,
        },
    );
    let cards = row(commands, SPACE_24);
    commands.entity(cards).insert(CardRow);
    commands
        .entity(cards)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.align_items = AlignItems::Stretch;
        });
    let first = organizing_card(commands, theme, fonts);
    let second = committee_card(commands, theme, fonts);
    commands.entity(cards).add_children(&[first, second]);
    commands.entity(slots.body).add_child(cards);
    slots.root
}

/// The name of a state, as the states plate shows it.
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

/// Row 2: a titled plate that shows a plate and a card in each of the three
/// states.
fn states_plate(commands: &mut Commands, theme: Theme, fonts: &InterfaceFonts) -> Entity {
    let slots = plate::plate(
        commands,
        &theme,
        fonts,
        PlateSpec {
            title: Some("States"),
            state: PartState::Neutral,
        },
    );
    let note = commands
        .spawn(text::text(
            &theme,
            fonts,
            TypeStyle::Micro,
            ColorToken::InkFaint,
            "Neutral, selected, critical",
        ))
        .id();
    commands
        .entity(slots.header_end.expect("a titled plate has a header end"))
        .add_child(note);
    let states = row(commands, SPACE_24);
    for state in [PartState::Neutral, PartState::Selected, PartState::Critical] {
        let one = state_plate(commands, theme, fonts, state);
        commands.entity(states).add_child(one);
    }
    commands.entity(slots.body).add_child(states);
    slots.root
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
/// The ground owns the page's `TabGroup`, so the keys can take keyboard focus.
pub fn spawn(commands: &mut Commands, theme: &Theme, fonts: &InterfaceFonts) -> Entity {
    let ground = commands
        .spawn((
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                ..Node::default()
            },
            TabGroup::new(0),
            themed::background(theme, ColorToken::Field),
        ))
        .id();
    let bar = hud_bar::hud_bar(
        commands,
        theme,
        fonts,
        &["Babylon", "World", "Circuit", "Organize", "Archive"],
    );
    let badge = view_badge::view_badge(commands, theme, fonts);
    commands.entity(bar.badge).add_child(badge);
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
    let states = states_plate(commands, *theme, fonts);
    let rule = ramp_rule::ramp_rule(commands, theme);
    let keys = key_row(commands, *theme, fonts);
    let hints = footer(commands, *theme, fonts);
    commands
        .entity(body)
        .add_children(&[cards, states, rule, keys, hints]);
    commands.entity(ground).add_children(&[bar.root, body]);
    ground
}

#[cfg(test)]
mod tests {
    use bevy::input::InputPlugin;
    use bevy::input_focus::tab_navigation::TabGroup;
    use bevy::prelude::{AlignItems, App, ChildOf, Component, Entity, Node, Text, With, World};
    use bevy::ui::InteractionDisabled;

    use super::{spawn, CardRow};
    use crate::kit::test_support;
    use crate::kit::{
        Card, Chip, HudBar, Key, KeyHints, KitPlugin, MissingState, Plate, RampRule, ViewBadge,
        Well,
    };
    use crate::theme::{InterfaceThemePlugin, Theme};

    fn gallery_app(theme: Theme) -> App {
        let mut app = App::new();
        app.insert_resource(theme);
        app.add_plugins((InputPlugin, InterfaceThemePlugin::headless(), KitPlugin));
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
            assert_eq!(count::<Plate>(&mut app), 5);
            assert_eq!(count::<Card>(&mut app), 5);
            assert_eq!(count::<Well>(&mut app), 1);
            assert_eq!(count::<Chip>(&mut app), 3);
            assert_eq!(count::<MissingState>(&mut app), 1);
            assert_eq!(count::<RampRule>(&mut app), 1);
            assert_eq!(count::<KeyHints>(&mut app), 1);
            assert_eq!(count::<Key>(&mut app), 6);
            assert_eq!(count::<InteractionDisabled>(&mut app), 3);
            assert_eq!(count::<ViewBadge>(&mut app), 1);
            test_support::assert_every_node_square(&mut app);
        }
    }

    /// Whether `entity` or one of its ancestors carries a tab group.
    fn under_a_tab_group(world: &World, entity: Entity) -> bool {
        world.entity(entity).contains::<TabGroup>()
            || world
                .entity(entity)
                .get::<ChildOf>()
                .is_some_and(|child_of| under_a_tab_group(world, child_of.parent()))
    }

    #[test]
    fn the_page_root_owns_one_tab_group_and_every_key_sits_under_it() {
        let mut app = gallery_app(Theme::play());
        let mut roots = app
            .world_mut()
            .query_filtered::<(Entity, Option<&ChildOf>), With<TabGroup>>();
        let found: Vec<(Entity, bool)> = roots
            .iter(app.world())
            .map(|(entity, parent)| (entity, parent.is_some()))
            .collect();
        assert_eq!(found.len(), 1);
        assert!(!found[0].1, "the tab group belongs to the page root");
        let mut keys = app.world_mut().query_filtered::<Entity, With<Key>>();
        let keys: Vec<Entity> = keys.iter(app.world()).collect();
        assert_eq!(keys.len(), 6);
        for key in keys {
            assert!(under_a_tab_group(app.world(), key));
        }
    }

    #[test]
    fn the_cards_stretch_to_one_height() {
        let mut app = gallery_app(Theme::play());
        let mut rows = app.world_mut().query_filtered::<&Node, With<CardRow>>();
        let row = rows.iter(app.world()).next().cloned().unwrap_or_default();
        assert_eq!(row.align_items, AlignItems::Stretch);
        let mut row_cards = Vec::new();
        let mut cards = app
            .world_mut()
            .query_filtered::<(Entity, &Node, &ChildOf), With<Card>>();
        for (entity, node, cell) in cards.iter(app.world()) {
            let in_the_row = app
                .world()
                .entity(cell.parent())
                .get::<ChildOf>()
                .is_some_and(|row_of| app.world().entity(row_of.parent()).contains::<CardRow>());
            if in_the_row {
                row_cards.push((entity, node.flex_grow));
            }
        }
        assert_eq!(row_cards.len(), 2);
        for (_, grow) in row_cards {
            assert!((grow - 1.0).abs() < f32::EPSILON);
        }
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
