//! The menu list.

use bevy::ecs::change_detection::{DetectChanges, DetectChangesMut, Ref};
use bevy::input::keyboard::{KeyCode, KeyboardInput};
use bevy::input::{ButtonInput, ButtonState};
use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::FocusedInput;
use bevy::picking::hover::Hovered;
use bevy::picking::Pickable;
use bevy::prelude::{
    Add, AlignItems, BackgroundColor, ChildOf, Children, Commands, Component, Entity,
    EntityCommands, FlexDirection, Has, JustifyContent, Node, On, Outline, Query, Remove, Res,
    ResMut, TextFont, UiRect, Val, With,
};
use bevy::text::FontWeight;
use bevy::ui::{FocusPolicy, InteractionDisabled};
use bevy::ui_widgets::{Activate, ActivateOnPress, Button};

use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, ThemedBackground, ThemedOutline, ThemedText,
    TypeStyle, SPACE_12, SPACE_4, SPACE_8, STROKE_FRAME,
};

/// The marker of a menu list's root.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct MenuList;

/// The marker of one row of a menu list. A row's availability is the presence of
/// its `RowUnavailable`; see there.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct MenuRow;

/// The selected row of a menu list: the one authoritative place of the selection.
///
/// It sits on the list's root. The kit's keyboard and pointer systems write it;
/// a caller writes it to set the selection. A follow system gives every row its
/// look from it. `None` is valid only for a list with no available row.
///
/// A caller that writes an entity that is not a row of this list, a row that was
/// not the selected one and is unavailable, or `None` over a selected available
/// row, has a bug: the follow system panics with a message that names the list
/// and the row. A change of availability is not a bug: see `RowUnavailable`.
///
/// A system that writes it runs before `InterfaceSystems::Follow`
/// (`.before(InterfaceSystems::Follow)`), or the rows are painted one frame late.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub struct MenuListSelection(pub Option<Entity>);

/// Why a row is unavailable, and the one switch of a row's availability.
///
/// A caller inserts it to make a row unavailable and removes it to make the row
/// available again. The kit keeps Bevy's `InteractionDisabled` on the row in
/// step with it (observers on its insertion and removal), so a caller never
/// writes `InteractionDisabled` on a menu row. An unavailable row stays in the
/// list, shows `ink-faint` text, and cannot be selected or activated. When the
/// selected row becomes unavailable the selection moves to the nearest available
/// row below it, else the nearest above it, else the list has no selection.
///
/// A system that inserts or removes it runs before `InterfaceSystems::Follow`
/// (`.before(InterfaceSystems::Follow)`), or the row is painted one frame late.
#[derive(Clone, Component, Debug, PartialEq, Eq)]
pub struct RowUnavailable(pub String);

/// One row of a menu list, as a caller describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuRowSpec {
    /// The row's label.
    pub label: String,
    /// The count shown at the row's right, if any.
    pub count: Option<u32>,
    /// The reason the row is unavailable; `None` for an available row.
    pub unavailable: Option<String>,
}

impl MenuRowSpec {
    /// An available row with `label` and no count.
    #[must_use]
    pub fn new(label: &str) -> Self {
        Self {
            label: label.to_owned(),
            count: None,
            unavailable: None,
        }
    }

    /// The same row showing `count` at its right.
    #[must_use]
    pub fn with_count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }

    /// The same row, unavailable for `reason`.
    #[must_use]
    pub fn unavailable(mut self, reason: &str) -> Self {
        self.unavailable = Some(reason.to_owned());
        self
    }
}

/// A menu list, as a caller describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuListSpec {
    /// The group label shown above the rows in the `HudLabel` style and `gold`.
    pub group: Option<String>,
    /// The rows, top to bottom.
    pub rows: Vec<MenuRowSpec>,
}

impl MenuListSpec {
    /// A list of `rows` with no group label.
    #[must_use]
    pub fn new(rows: Vec<MenuRowSpec>) -> Self {
        Self { group: None, rows }
    }

    /// The same list under the group label `group`.
    #[must_use]
    pub fn with_group(mut self, group: &str) -> Self {
        self.group = Some(group.to_owned());
        self
    }
}

/// The entities of a spawned menu list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuListSlots {
    /// The list's root.
    pub root: Entity,
    /// The rows, in the order of the spec.
    pub rows: Vec<Entity>,
}

/// What a row's look depends on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RowLook {
    selected: bool,
    available: bool,
    outlined: bool,
}

/// The look a row currently wears. The follow system compares against it so a
/// row is repainted only when its look changes.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(super) struct WornRowLook(RowLook);

/// The entities of a row that its look changes, and its name for messages.
#[derive(Clone, Component, Debug)]
pub(super) struct RowParts {
    label: Entity,
    count: Option<Entity>,
    name: String,
}

/// How a list names itself in a message: its group label, or its entity.
#[derive(Clone, Component, Debug)]
pub(super) struct ListName(String);

impl RowLook {
    fn label_token(self) -> ColorToken {
        if !self.available {
            ColorToken::InkFaint
        } else if self.selected {
            ColorToken::OnGold
        } else {
            ColorToken::Ink
        }
    }

    fn label_style(self) -> TypeStyle {
        if self.selected {
            TypeStyle::BodySmStrong
        } else {
            TypeStyle::BodySm
        }
    }
}

/// Replaces a row's fill and hover outline with those of `look`. The outline is
/// drawn inside the row: Bevy lays an outline out outside the node's box at
/// `offset`, and a negative offset of the stroke width moves it exactly inside,
/// so the row's size and its neighbours do not change.
fn wear(row: &mut EntityCommands, theme: Theme, look: RowLook) {
    row.try_insert(WornRowLook(look));
    if look.selected {
        row.try_insert(themed::background(&theme, ColorToken::Gold));
    } else {
        row.try_remove::<ThemedBackground>()
            .try_insert(BackgroundColor::default());
    }
    if look.outlined {
        row.try_insert(themed::outline(
            &theme,
            ColorToken::Gold,
            STROKE_FRAME,
            -STROKE_FRAME,
        ));
    } else {
        row.try_remove::<(ThemedOutline, Outline)>();
    }
}

/// Spawns a menu list and returns its root and its rows.
///
/// Which row was activated: a row sends Bevy's `Activate` on its own entity, and
/// `Activate` does not bubble, so a caller observes the rows (an observer on
/// each entity of `slots.rows`) or one global `On<Activate>` observer that
/// finds its own component on the row it reads. Read the event's entity inside
/// the observer, never `MenuListSelection`: the kit's observer that selects the
/// activated row runs in an unspecified order against the caller's. A row
/// activates on press (a pointer press, not a click), and a key activates on a
/// click.
///
/// The list is a column that spans the full width of its parent and adds no
/// padding around its rows. Its children are the group label, when there is
/// one, then the rows. The root is the one tab stop: it carries a `TabIndex`,
/// and keyboard focus reaches it only when an ancestor carries a `TabGroup`. It
/// shows no focus ring. The selected row's gold fill is the cursor, and it stays
/// when the list does not have keyboard focus.
///
/// A row is Bevy's headless `Button` that activates on press, so a press on an
/// available row triggers `Activate` on the row entity, as Enter and Space do
/// from the keyboard. A row spans the full width of the list and is padded
/// `SPACE_8` by `SPACE_12`. Its label is `BodySm`, and its count, if any, is
/// `ReadoutXs` at the right in the colour of the label. An unavailable row carries `RowUnavailable` and
/// `InteractionDisabled`, which the kit keeps in step with `RowUnavailable`: it
/// keeps its place, shows `ink-faint` text, and is
/// never selected, hovered or activated.
///
/// The first available row is selected at spawn. While the list has keyboard
/// focus, Down and Up move the selection to the next and previous available
/// row and stop at the ends. Home and End go to the first and last available
/// row. Enter and Space activate the selected row. A list with no available row
/// has no selection: the arrow keys and Enter then do nothing. The selected row
/// shows its label in the strong weight and takes `on-gold` text; hovering any
/// other available row draws a `STROKE_FRAME` gold outline inside it.
#[must_use]
pub fn menu_list(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    spec: &MenuListSpec,
) -> MenuListSlots {
    let selected = spec.rows.iter().position(|row| row.unavailable.is_none());
    let mut children: Vec<Entity> = Vec::new();
    if let Some(group) = &spec.group {
        let label = commands
            .spawn((
                text::text(theme, fonts, TypeStyle::HudLabel, ColorToken::Gold, group),
                Node {
                    padding: UiRect {
                        left: Val::Px(SPACE_12),
                        right: Val::Px(SPACE_12),
                        top: Val::Px(SPACE_12),
                        bottom: Val::Px(SPACE_4),
                    },
                    ..Node::default()
                },
                Pickable::IGNORE,
                FocusPolicy::Pass,
            ))
            .id();
        children.push(label);
    }
    let rows: Vec<Entity> = spec
        .rows
        .iter()
        .enumerate()
        .map(|(index, row)| spawn_row(commands, *theme, fonts, row, selected == Some(index)))
        .collect();
    children.extend(&rows);
    let name = spec
        .group
        .clone()
        .unwrap_or_else(|| "without a group label".to_owned());
    let root = commands
        .spawn((
            MenuList,
            ListName(name),
            MenuListSelection(selected.map(|index| rows[index])),
            TabIndex(0),
            Node {
                width: Val::Percent(100.0),
                flex_direction: FlexDirection::Column,
                ..Node::default()
            },
        ))
        .add_children(&children)
        .id();
    MenuListSlots { root, rows }
}

/// Spawns one row, wearing the look it has at spawn.
fn spawn_row(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    row: &MenuRowSpec,
    selected: bool,
) -> Entity {
    let look = RowLook {
        selected,
        available: row.unavailable.is_none(),
        outlined: false,
    };
    let label = commands
        .spawn((
            text::text(
                &theme,
                fonts,
                look.label_style(),
                look.label_token(),
                &row.label,
            ),
            Node {
                flex_grow: 1.0,
                ..Node::default()
            },
            Pickable::IGNORE,
            FocusPolicy::Pass,
        ))
        .id();
    let count = row.count.map(|count| {
        commands
            .spawn((
                text::text(
                    &theme,
                    fonts,
                    TypeStyle::ReadoutXs,
                    look.label_token(),
                    &count.to_string(),
                ),
                Pickable::IGNORE,
                FocusPolicy::Pass,
            ))
            .id()
    });
    let mut entity = commands.spawn((
        MenuRow,
        Button,
        ActivateOnPress,
        Hovered::default(),
        RowParts {
            label,
            count,
            name: row.label.clone(),
        },
        Node {
            width: Val::Percent(100.0),
            padding: UiRect::axes(Val::Px(SPACE_12), Val::Px(SPACE_8)),
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            ..Node::default()
        },
    ));
    wear(&mut entity, theme, look);
    if let Some(reason) = &row.unavailable {
        entity.insert(RowUnavailable(reason.clone()));
    }
    entity.add_child(label);
    if let Some(count) = count {
        entity.add_child(count);
    }
    entity.id()
}

/// Moves the selection of the focused menu list with the arrow keys, Home and
/// End, and activates the selected row with Enter and Space.
///
/// The list is the focused entity, so a key that arrives while another widget
/// has focus does nothing here. A list with no available row has no selection,
/// and every key leaves it alone.
///
/// A handled key (Up, Down, Home, End, Enter, Space, pressed) is stopped from
/// bubbling to the list's ancestors, and its `just_pressed` state in
/// `ButtonInput<KeyCode>` is cleared, so a system that reads `ButtonInput` in
/// `Update` does not see the key in the frame it was handled. This is possible
/// because Bevy dispatches a focused input in `PreUpdate`, after the input
/// systems that fill `ButtonInput`. Not stopped: `ButtonInput::pressed` for the
/// key, `ButtonInput<Key>` (the logical key), and a reader of the raw
/// `KeyboardInput` messages.
pub(super) fn walk_menu_list(
    mut event: On<FocusedInput<KeyboardInput>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut lists: Query<(&Children, &mut MenuListSelection), With<MenuList>>,
    rows: Query<Has<RowUnavailable>, With<MenuRow>>,
    mut commands: Commands,
) {
    let Ok((children, mut selection)) = lists.get_mut(event.focused_entity) else {
        return;
    };
    let input = &event.input;
    if input.state != ButtonState::Pressed {
        return;
    }
    let key_code = input.key_code;
    let repeat = input.repeat;
    let available: Vec<Entity> = children
        .iter()
        .copied()
        .filter(|child| matches!(rows.get(*child), Ok(false)))
        .collect();
    let Some(current) = selection
        .0
        .and_then(|row| available.iter().position(|entity| *entity == row))
    else {
        return;
    };
    let last = available.len() - 1;
    let target = match key_code {
        KeyCode::ArrowDown => (current + 1).min(last),
        KeyCode::ArrowUp => current.saturating_sub(1),
        KeyCode::Home => 0,
        KeyCode::End => last,
        KeyCode::Enter | KeyCode::Space => {
            event.propagate(false);
            keys.clear_just_pressed(key_code);
            if !repeat {
                commands.trigger(Activate {
                    entity: available[current],
                });
            }
            return;
        }
        _ => return,
    };
    event.propagate(false);
    keys.clear_just_pressed(key_code);
    selection.set_if_neq(MenuListSelection(Some(available[target])));
}

/// Selects the row an `Activate` reached, so a press selects the row it
/// activates. A keyboard activation reaches the row that is already selected.
/// An unavailable row is never selected.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(super) fn select_activated_row(
    activate: On<Activate>,
    rows: Query<(&ChildOf, Has<RowUnavailable>), With<MenuRow>>,
    mut lists: Query<&mut MenuListSelection, With<MenuList>>,
) {
    let Ok((parent, disabled)) = rows.get(activate.entity) else {
        return;
    };
    if disabled {
        return;
    }
    if let Ok(mut selection) = lists.get_mut(parent.parent()) {
        selection.set_if_neq(MenuListSelection(Some(activate.entity)));
    }
}

/// What the follow system reads from a row.
type RowItem = (
    &'static Hovered,
    Has<RowUnavailable>,
    &'static WornRowLook,
    &'static RowParts,
    Has<InteractionDisabled>,
);

/// The row nearest to `at` that is available: below it first, then above it.
fn nearest_available(ordered: &[(Entity, bool, bool)], at: usize) -> Option<Entity> {
    ordered[at + 1..]
        .iter()
        .chain(ordered[..at].iter().rev())
        .find(|(_, unavailable, _)| !unavailable)
        .map(|(row, _, _)| *row)
}

/// Resolves a list's selection against its rows and returns the row that must
/// be selected.
///
/// A row's worn look is the memory of what was true last update: the row that
/// wore the selected look is the row that was selected. A selected row that
/// became unavailable, or a list that had no available row and gained one, is an
/// ordinary change and resolves to a new selection. So does a row selected and made
/// unavailable in the same update, before it could wear the selected look: a click
/// that asks for a new campaign makes its own row unavailable at once. Anything else
/// that is not an available row of the list is a caller's bug.
///
/// # Panics
///
/// Panics when the selection names an entity that is not a row of the list,
/// names an unavailable row that was not the selected one, or is `None` over a
/// selected row that is still available. The message names the list and the row.
fn resolve_selection(
    root: Entity,
    name: &ListName,
    selection: MenuListSelection,
    children: &Children,
    rows: &Query<RowItem, With<MenuRow>>,
    unavailable: &Query<Ref<RowUnavailable>, With<MenuRow>>,
) -> Option<Entity> {
    let list = &name.0;
    let ordered: Vec<(Entity, bool, bool)> = children
        .iter()
        .copied()
        .filter_map(|child| {
            rows.get(child)
                .ok()
                .map(|(_, unavailable, worn, _, _)| (child, unavailable, worn.0.selected))
        })
        .collect();
    let previous = ordered.iter().position(|(_, _, selected)| *selected);
    let Some(row) = selection.0 else {
        let first = ordered.iter().find(|(_, unavailable, _)| !unavailable)?;
        return match previous {
            None => Some(first.0),
            Some(at) if ordered[at].1 => nearest_available(&ordered, at),
            Some(_) => {
                panic!("menu list \"{list}\" ({root:?}) has an available row but no selection")
            }
        };
    };
    let Some(at) = ordered.iter().position(|(entity, _, _)| *entity == row) else {
        panic!("{row:?} is not a row of menu list \"{list}\" ({root:?}) and cannot be selected");
    };
    if !ordered[at].1 {
        return Some(row);
    }
    let just_closed = unavailable.get(row).is_ok_and(|closed| closed.is_changed());
    assert!(
        previous == Some(at) || just_closed,
        "menu list \"{list}\" ({root:?}): row \"{}\" ({row:?}) is unavailable and cannot be selected",
        rows.get(row).map_or("", |(_, _, _, parts, _)| parts.name.as_str())
    );
    nearest_available(&ordered, at)
}

/// Marks a row that gained `RowUnavailable` as disabled for Bevy's button. An
/// entity that is not a `MenuRow` is left alone.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(super) fn disable_unavailable_row(
    added: On<Add<RowUnavailable>>,
    rows: Query<(), With<MenuRow>>,
    mut commands: Commands,
) {
    if !rows.contains(added.entity) {
        return;
    }
    commands
        .entity(added.entity)
        .try_insert(InteractionDisabled);
}

/// Lifts the disabled mark from a row that lost `RowUnavailable`. An entity that
/// is not a `MenuRow` is left alone.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy observer parameters are taken by value"
)]
pub(super) fn enable_available_row(
    removed: On<Remove<RowUnavailable>>,
    rows: Query<(), With<MenuRow>>,
    mut commands: Commands,
) {
    if !rows.contains(removed.entity) {
        return;
    }
    commands
        .entity(removed.entity)
        .try_remove::<InteractionDisabled>();
}

/// Checks that every row of a list is disabled for Bevy's button exactly when
/// it carries `RowUnavailable`: the kit keeps the two in step, so a difference
/// means a caller wrote `InteractionDisabled` on a row, or removed it.
///
/// # Panics
///
/// Panics, naming the list and the row, on the first row where the two differ.
fn check_availability_is_one_switch(
    root: Entity,
    name: &ListName,
    children: &Children,
    rows: &Query<RowItem, With<MenuRow>>,
) {
    for row in children.iter().copied() {
        let Ok((_, unavailable, _, parts, disabled)) = rows.get(row) else {
            continue;
        };
        assert!(
            unavailable == disabled,
            "menu list \"{}\" ({root:?}): row \"{}\" ({row:?}) {}: make a row unavailable \
             with RowUnavailable alone and never write InteractionDisabled on it",
            name.0,
            parts.name,
            if disabled {
                "carries InteractionDisabled without RowUnavailable"
            } else {
                "carries RowUnavailable without InteractionDisabled"
            }
        );
    }
}

/// Gives every row its look from its list's selection and its own hover and
/// availability, and checks the selection. A row is repainted only when its
/// look changes.
///
/// # Panics
///
/// Panics when a list's selection names an entity that is not an available row
/// of that list, or is `None` while the list has an available row, and when a row
/// carries `InteractionDisabled` without `RowUnavailable` or the other way round
/// (a row is made unavailable through `RowUnavailable` alone). The message names
/// the list and the row.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(super) fn follow_menu_lists(
    mut commands: Commands,
    theme: Res<Theme>,
    mut lists: Query<(Entity, &ListName, &mut MenuListSelection, &Children), With<MenuList>>,
    rows: Query<RowItem, With<MenuRow>>,
    unavailable: Query<Ref<RowUnavailable>, With<MenuRow>>,
    mut texts: Query<(&mut ThemedText, &mut TextFont)>,
) {
    for (root, name, mut selection, children) in &mut lists {
        check_availability_is_one_switch(root, name, children, &rows);
        let selected = resolve_selection(root, name, *selection, children, &rows, &unavailable);
        selection.set_if_neq(MenuListSelection(selected));
        for row in children.iter().copied() {
            let Ok((hovered, disabled, worn, parts, _)) = rows.get(row) else {
                continue;
            };
            let is_selected = selected == Some(row);
            let look = RowLook {
                selected: is_selected,
                available: !disabled,
                outlined: !disabled && !is_selected && hovered.get(),
            };
            if look == worn.0 {
                continue;
            }
            wear(&mut commands.entity(row), *theme, look);
            let (mut token, mut font) = texts
                .get_mut(parts.label)
                .expect("a row's label lives as long as its row");
            if token.0 != look.label_token() {
                token.0 = look.label_token();
            }
            let weight = FontWeight(look.label_style().spec().weight);
            if font.weight != weight {
                font.weight = weight;
            }
            if let Some(count) = parts.count {
                let (mut token, _) = texts
                    .get_mut(count)
                    .expect("a row's count lives as long as its row");
                if token.0 != look.label_token() {
                    token.0 = look.label_token();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::camera::NormalizedRenderTarget;
    use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
    use bevy::input::ButtonState;
    use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
    use bevy::input_focus::{FocusedInput, InputFocus, InputFocusVisible};
    use bevy::math::Vec2;
    use bevy::picking::backend::HitData;
    use bevy::picking::events::{Pointer, PointerPress};
    use bevy::picking::hover::Hovered;
    use bevy::picking::pointer::{Location, PointerButton, PointerId};
    use bevy::prelude::{
        App, BackgroundColor, ChildOf, Children, Entity, InheritedVisibility, Node, On, Outline,
        ResMut, Resource, TextColor, TextFont, UiRect, Update, Val, With,
    };
    use bevy::text::FontWeight;
    use bevy::ui::InteractionDisabled;
    use bevy::ui_widgets::{Activate, Button};
    use bevy::window::{PrimaryWindow, Window};

    use super::{MenuList, MenuListSelection, MenuListSlots, MenuListSpec};
    use super::{MenuRow, MenuRowSpec, RowUnavailable};
    use crate::kit::test_support;
    use crate::kit::test_support::JustPressedInUpdate;
    use crate::theme::{
        ColorToken, Theme, ThemedBackground, ThemedOutline, TypeStyle, SPACE_12, SPACE_4, SPACE_8,
        STROKE_FRAME,
    };

    #[derive(Resource, Default)]
    struct Activations(Vec<Entity>);

    #[expect(
        clippy::needless_pass_by_value,
        reason = "Bevy observer parameters are taken by value"
    )]
    fn record(activate: On<Activate>, mut seen: ResMut<Activations>) {
        seen.0.push(activate.entity);
    }

    /// How many keyboard inputs reached the page that holds the list.
    #[derive(Resource, Default)]
    struct SeenAtThePage(Vec<KeyCode>);

    /// The rows of the sample list: an unavailable first row, two available
    /// rows with counts, an unavailable row and a last available row.
    fn sample_spec() -> MenuListSpec {
        MenuListSpec::new(vec![
            MenuRowSpec::new("Closed").unavailable("Not yet open"),
            MenuRowSpec::new("Alpha").with_count(3),
            MenuRowSpec::new("Beta").with_count(12),
            MenuRowSpec::new("Locked")
                .with_count(1)
                .unavailable("Needs a key"),
            MenuRowSpec::new("Gamma"),
        ])
        .with_group("Contents")
    }

    /// An app with the kit and a primary window, holding a tab group that
    /// holds `spec`'s list; the update that follows the spawn has run.
    fn list_app(spec: &MenuListSpec) -> (App, MenuListSlots) {
        let mut app = test_support::kit_plugin_app();
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.init_resource::<Activations>();
        app.add_observer(record);
        let page = app.world_mut().spawn(TabGroup::new(0)).id();
        let slots = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            super::menu_list(commands, theme, fonts, spec)
        });
        app.world_mut().entity_mut(page).add_child(slots.root);
        // No visibility system runs in a headless app, and tab navigation skips
        // a hidden node, so mark the root visible by hand.
        app.world_mut()
            .entity_mut(slots.root)
            .insert(InheritedVisibility::VISIBLE);
        app.update();
        (app, slots)
    }

    /// Writes a key press as a window message: the real input path.
    fn press_key(app: &mut App, key_code: KeyCode, logical_key: Key) {
        let window = app
            .world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .expect("the test app has one primary window");
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        });
        app.update();
    }

    /// Tabs to the list, so it has keyboard focus.
    fn focus_list(app: &mut App, slots: &MenuListSlots) {
        press_key(app, KeyCode::Tab, Key::Tab);
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(slots.root));
    }

    fn selection(app: &App, slots: &MenuListSlots) -> Option<Entity> {
        app.world()
            .entity(slots.root)
            .get::<MenuListSelection>()
            .expect("a list has a selection component")
            .0
    }

    fn activations(app: &App) -> Vec<Entity> {
        app.world().resource::<Activations>().0.clone()
    }

    /// Presses the primary pointer button over `entity`.
    fn press_row(app: &mut App, entity: Entity) {
        let camera = app.world_mut().spawn_empty().id();
        let location = Location {
            target: NormalizedRenderTarget::None {
                width: 1,
                height: 1,
            },
            position: Vec2::ZERO,
        };
        app.world_mut().trigger(PointerPress {
            entity,
            pointer: Pointer::new(PointerId::Mouse, location),
            button: PointerButton::Primary,
            hit: HitData::new(camera, 0.0, None, None),
            count: 1,
        });
        app.update();
    }

    fn set_hover(app: &mut App, row: Entity, hovered: bool) {
        app.world_mut().entity_mut(row).insert(Hovered(hovered));
        app.update();
    }

    fn fill_of(app: &App, row: Entity) -> Option<ColorToken> {
        app.world()
            .entity(row)
            .get::<ThemedBackground>()
            .map(|background| background.0)
    }

    fn outline_of(app: &App, row: Entity) -> Option<(ColorToken, Outline)> {
        let entity = app.world().entity(row);
        entity.get::<ThemedOutline>().map(|themed| {
            (
                themed.0,
                *entity.get::<Outline>().expect("a painted outline"),
            )
        })
    }

    #[test]
    fn a_list_is_a_full_width_column_with_one_tab_stop_and_no_ring_or_padding() {
        let (mut app, slots) = list_app(&sample_spec());
        let root = app.world().entity(slots.root);
        assert!(root.contains::<MenuList>());
        assert!(root.contains::<TabIndex>());
        assert!(!root.contains::<Outline>());
        assert!(!root.contains::<ThemedOutline>());
        let node = test_support::node_of(app.world(), slots.root);
        assert_eq!(node.width, Val::Percent(100.0));
        assert_eq!(node.padding, UiRect::DEFAULT);
        assert_eq!(slots.rows.len(), 5);
        assert_eq!(
            test_support::child_count(app.world(), slots.root),
            6,
            "the group label, then the five rows"
        );
        for row in &slots.rows {
            let entity = app.world().entity(*row);
            assert!(entity.contains::<MenuRow>());
            assert!(entity.contains::<Button>());
            assert!(!entity.contains::<TabIndex>());
            let node = test_support::node_of(app.world(), *row);
            assert_eq!(node.width, Val::Percent(100.0));
            assert_eq!(
                node.padding,
                UiRect::axes(Val::Px(SPACE_12), Val::Px(SPACE_8))
            );
        }
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn the_group_label_is_hud_label_text_in_gold() {
        let (app, slots) = list_app(&sample_spec());
        test_support::assert_text(
            app.world(),
            slots.root,
            "CONTENTS",
            TypeStyle::HudLabel,
            ColorToken::Gold,
        );
        let label = app
            .world()
            .entity(slots.root)
            .get::<Children>()
            .expect("a list has children")[0];
        assert_eq!(
            test_support::node_of(app.world(), label).padding,
            UiRect {
                left: Val::Px(SPACE_12),
                right: Val::Px(SPACE_12),
                top: Val::Px(SPACE_12),
                bottom: Val::Px(SPACE_4),
            }
        );
        let list_without_group = list_app(&MenuListSpec::new(vec![MenuRowSpec::new("Only")]));
        assert_eq!(
            test_support::child_count(list_without_group.0.world(), list_without_group.1.root),
            1
        );
    }

    #[test]
    fn the_first_available_row_is_selected_at_spawn_and_painted() {
        let (app, slots) = list_app(&sample_spec());
        assert_eq!(selection(&app, &slots), Some(slots.rows[1]));
        assert_eq!(fill_of(&app, slots.rows[1]), Some(ColorToken::Gold));
        let gold = app.world().resource::<Theme>().color(ColorToken::Gold);
        assert_eq!(
            app.world()
                .entity(slots.rows[1])
                .get::<BackgroundColor>()
                .map(|fill| fill.0),
            Some(gold)
        );
        for row in [0, 2, 3, 4] {
            assert_eq!(fill_of(&app, slots.rows[row]), None);
            assert_eq!(
                app.world().entity(slots.rows[row]).get::<BackgroundColor>(),
                Some(&BackgroundColor::default())
            );
        }
    }

    #[test]
    fn a_selected_row_is_gold_with_strong_on_gold_text_and_count() {
        let (app, slots) = list_app(&sample_spec());
        let world = app.world();
        test_support::assert_text(
            world,
            slots.rows[1],
            "Alpha",
            TypeStyle::BodySmStrong,
            ColorToken::OnGold,
        );
        test_support::assert_text(
            world,
            slots.rows[1],
            "3",
            TypeStyle::ReadoutXs,
            ColorToken::OnGold,
        );
        assert!(outline_of(&app, slots.rows[1]).is_none());
    }

    #[test]
    fn a_plain_row_is_ink_body_text_with_an_ink_count_and_no_fill_or_outline() {
        let (app, slots) = list_app(&sample_spec());
        let world = app.world();
        test_support::assert_text(
            world,
            slots.rows[2],
            "Beta",
            TypeStyle::BodySm,
            ColorToken::Ink,
        );
        test_support::assert_text(
            world,
            slots.rows[2],
            "12",
            TypeStyle::ReadoutXs,
            ColorToken::Ink,
        );
        assert!(outline_of(&app, slots.rows[2]).is_none());
        assert_eq!(fill_of(&app, slots.rows[2]), None);
    }

    #[test]
    fn a_hovered_available_row_gets_a_gold_outline_inside_it_and_keeps_its_fill() {
        let (mut app, slots) = list_app(&sample_spec());
        let size_before = test_support::node_of(app.world(), slots.rows[2]);
        set_hover(&mut app, slots.rows[2], true);
        let (token, outline) = outline_of(&app, slots.rows[2]).expect("a hover outline");
        assert_eq!(token, ColorToken::Gold);
        assert_eq!(outline.width, Val::Px(STROKE_FRAME));
        assert_eq!(outline.offset, Val::Px(-STROKE_FRAME));
        assert_eq!(
            outline.color,
            app.world().resource::<Theme>().color(ColorToken::Gold)
        );
        assert_eq!(fill_of(&app, slots.rows[2]), None);
        assert_eq!(
            test_support::node_of(app.world(), slots.rows[2]),
            size_before
        );
        test_support::assert_text(
            app.world(),
            slots.rows[2],
            "Beta",
            TypeStyle::BodySm,
            ColorToken::Ink,
        );
        set_hover(&mut app, slots.rows[2], false);
        assert!(outline_of(&app, slots.rows[2]).is_none());
    }

    #[test]
    fn hovering_the_selected_row_changes_nothing() {
        let (mut app, slots) = list_app(&sample_spec());
        set_hover(&mut app, slots.rows[1], true);
        assert!(outline_of(&app, slots.rows[1]).is_none());
        assert_eq!(fill_of(&app, slots.rows[1]), Some(ColorToken::Gold));
        test_support::assert_text(
            app.world(),
            slots.rows[1],
            "Alpha",
            TypeStyle::BodySmStrong,
            ColorToken::OnGold,
        );
    }

    #[test]
    fn an_unavailable_row_is_faint_keeps_its_place_and_carries_its_reason() {
        let (mut app, slots) = list_app(&sample_spec());
        let world = app.world();
        let row = world.entity(slots.rows[3]);
        assert!(row.contains::<InteractionDisabled>());
        assert_eq!(
            row.get::<RowUnavailable>(),
            Some(&RowUnavailable("Needs a key".to_owned()))
        );
        test_support::assert_text(
            world,
            slots.rows[3],
            "Locked",
            TypeStyle::BodySm,
            ColorToken::InkFaint,
        );
        test_support::assert_text(
            world,
            slots.rows[3],
            "1",
            TypeStyle::ReadoutXs,
            ColorToken::InkFaint,
        );
        assert!(!world.entity(slots.rows[2]).contains::<RowUnavailable>());
        set_hover(&mut app, slots.rows[3], true);
        assert!(outline_of(&app, slots.rows[3]).is_none());
        assert_eq!(fill_of(&app, slots.rows[3]), None);
    }

    #[test]
    fn down_and_up_skip_unavailable_rows_and_stop_at_the_ends() {
        let (mut app, slots) = list_app(&sample_spec());
        focus_list(&mut app, &slots);
        let available = [slots.rows[1], slots.rows[2], slots.rows[4]];
        press_key(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
        assert_eq!(
            selection(&app, &slots),
            Some(available[0]),
            "held at the top"
        );
        for expected in [available[1], available[2], available[2]] {
            press_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
            assert_eq!(selection(&app, &slots), Some(expected));
        }
        for expected in [available[1], available[0], available[0]] {
            press_key(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
            assert_eq!(selection(&app, &slots), Some(expected));
        }
    }

    #[test]
    fn home_and_end_go_to_the_first_and_last_available_rows() {
        let (mut app, slots) = list_app(&sample_spec());
        focus_list(&mut app, &slots);
        press_key(&mut app, KeyCode::End, Key::End);
        assert_eq!(selection(&app, &slots), Some(slots.rows[4]));
        press_key(&mut app, KeyCode::End, Key::End);
        assert_eq!(selection(&app, &slots), Some(slots.rows[4]));
        press_key(&mut app, KeyCode::Home, Key::Home);
        assert_eq!(selection(&app, &slots), Some(slots.rows[1]));
    }

    #[test]
    fn a_moved_selection_is_painted_after_the_same_update() {
        let (mut app, slots) = list_app(&sample_spec());
        focus_list(&mut app, &slots);
        press_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        assert_eq!(fill_of(&app, slots.rows[1]), None);
        assert_eq!(fill_of(&app, slots.rows[2]), Some(ColorToken::Gold));
        test_support::assert_text(
            app.world(),
            slots.rows[2],
            "Beta",
            TypeStyle::BodySmStrong,
            ColorToken::OnGold,
        );
        test_support::assert_text(
            app.world(),
            slots.rows[1],
            "Alpha",
            TypeStyle::BodySm,
            ColorToken::Ink,
        );
        let weight = app
            .world()
            .entity(slots.rows[1])
            .get::<Children>()
            .and_then(|children| app.world().entity(children[0]).get::<TextFont>())
            .map(|font| font.weight);
        assert_eq!(weight, Some(FontWeight(400)));
    }

    #[test]
    fn the_selected_row_keeps_its_gold_when_the_list_loses_focus() {
        let (mut app, slots) = list_app(&sample_spec());
        focus_list(&mut app, &slots);
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.world_mut().resource_mut::<InputFocusVisible>().0 = false;
        app.update();
        assert_eq!(fill_of(&app, slots.rows[1]), Some(ColorToken::Gold));
        assert!(!app.world().entity(slots.root).contains::<Outline>());
    }

    #[test]
    fn enter_and_space_activate_the_selected_row_and_no_other() {
        let (mut app, slots) = list_app(&sample_spec());
        focus_list(&mut app, &slots);
        press_key(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(activations(&app), vec![slots.rows[1]]);
        press_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        press_key(&mut app, KeyCode::Space, Key::Space);
        assert_eq!(activations(&app), vec![slots.rows[1], slots.rows[2]]);
    }

    #[test]
    fn keys_do_nothing_while_the_list_does_not_have_focus() {
        let (mut app, slots) = list_app(&sample_spec());
        press_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        press_key(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(selection(&app, &slots), Some(slots.rows[1]));
        assert_eq!(activations(&app).len(), 0);
    }

    #[test]
    fn a_press_on_an_available_row_selects_and_activates_it() {
        let (mut app, slots) = list_app(&sample_spec());
        press_row(&mut app, slots.rows[4]);
        assert_eq!(selection(&app, &slots), Some(slots.rows[4]));
        assert_eq!(activations(&app), vec![slots.rows[4]]);
        assert_eq!(fill_of(&app, slots.rows[4]), Some(ColorToken::Gold));
        assert_eq!(fill_of(&app, slots.rows[1]), None);
    }

    #[test]
    fn a_press_on_an_unavailable_row_does_nothing() {
        let (mut app, slots) = list_app(&sample_spec());
        press_row(&mut app, slots.rows[3]);
        press_row(&mut app, slots.rows[0]);
        assert_eq!(selection(&app, &slots), Some(slots.rows[1]));
        assert_eq!(activations(&app).len(), 0);
    }

    #[test]
    fn a_caller_that_sets_the_selection_has_it_painted_after_one_update() {
        let (mut app, slots) = list_app(&sample_spec());
        app.world_mut()
            .entity_mut(slots.root)
            .insert(MenuListSelection(Some(slots.rows[4])));
        app.update();
        assert_eq!(fill_of(&app, slots.rows[4]), Some(ColorToken::Gold));
        assert_eq!(fill_of(&app, slots.rows[1]), None);
        test_support::assert_text(
            app.world(),
            slots.rows[4],
            "Gamma",
            TypeStyle::BodySmStrong,
            ColorToken::OnGold,
        );
    }

    #[test]
    fn a_theme_switch_repaints_the_fill_the_outline_and_the_text() {
        let (mut app, slots) = list_app(&sample_spec());
        set_hover(&mut app, slots.rows[2], true);
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        let observer = Theme::observer();
        assert_eq!(
            app.world()
                .entity(slots.rows[1])
                .get::<BackgroundColor>()
                .map(|fill| fill.0),
            Some(observer.color(ColorToken::Gold))
        );
        assert_eq!(
            outline_of(&app, slots.rows[2]).map(|(_, outline)| outline.color),
            Some(observer.color(ColorToken::Gold))
        );
        let on_gold = app
            .world()
            .entity(slots.rows[1])
            .get::<Children>()
            .and_then(|children| app.world().entity(children[0]).get::<TextColor>())
            .map(|color| color.0);
        assert_eq!(on_gold, Some(observer.color(ColorToken::OnGold)));
    }

    #[test]
    fn a_list_with_no_available_row_has_no_selection_and_keys_do_nothing() {
        let spec = MenuListSpec::new(vec![
            MenuRowSpec::new("One").unavailable("Closed"),
            MenuRowSpec::new("Two").unavailable("Closed"),
        ]);
        let (mut app, slots) = list_app(&spec);
        assert_eq!(selection(&app, &slots), None);
        focus_list(&mut app, &slots);
        for (code, key) in [
            (KeyCode::ArrowDown, Key::ArrowDown),
            (KeyCode::ArrowUp, Key::ArrowUp),
            (KeyCode::Home, Key::Home),
            (KeyCode::End, Key::End),
            (KeyCode::Enter, Key::Enter),
            (KeyCode::Space, Key::Space),
        ] {
            press_key(&mut app, code, key);
        }
        assert_eq!(selection(&app, &slots), None);
        assert_eq!(activations(&app).len(), 0);
        for row in &slots.rows {
            assert_eq!(fill_of(&app, *row), None);
        }
    }

    #[test]
    #[should_panic(expected = "menu list \"Contents\"")]
    fn selecting_an_unavailable_row_fails_loudly_and_names_the_list_and_the_row() {
        let (mut app, slots) = list_app(&sample_spec());
        app.world_mut()
            .entity_mut(slots.root)
            .insert(MenuListSelection(Some(slots.rows[3])));
        app.update();
    }

    #[test]
    #[should_panic(expected = "row \"Locked\"")]
    fn the_failure_for_an_unavailable_row_names_the_row_label() {
        let (mut app, slots) = list_app(&sample_spec());
        app.world_mut()
            .entity_mut(slots.root)
            .insert(MenuListSelection(Some(slots.rows[3])));
        app.update();
    }

    #[test]
    #[should_panic(expected = "is not a row of menu list")]
    fn selecting_an_entity_that_is_not_a_row_of_the_list_fails_loudly() {
        let (mut app, slots) = list_app(&sample_spec());
        let stranger = app.world_mut().spawn(Node::default()).id();
        app.world_mut()
            .entity_mut(slots.root)
            .insert(MenuListSelection(Some(stranger)));
        app.update();
    }

    #[test]
    #[should_panic(expected = "has an available row but no selection")]
    fn clearing_the_selection_of_a_list_with_an_available_row_fails_loudly() {
        let (mut app, slots) = list_app(&sample_spec());
        app.world_mut()
            .entity_mut(slots.root)
            .insert(MenuListSelection(None));
        app.update();
    }

    #[test]
    fn a_hovered_unselected_row_loses_its_outline_when_it_is_selected_by_the_caller() {
        let (mut app, slots) = list_app(&sample_spec());
        set_hover(&mut app, slots.rows[2], true);
        app.world_mut()
            .entity_mut(slots.root)
            .insert(MenuListSelection(Some(slots.rows[2])));
        app.update();
        assert!(outline_of(&app, slots.rows[2]).is_none());
        assert_eq!(fill_of(&app, slots.rows[2]), Some(ColorToken::Gold));
    }

    #[test]
    fn a_row_closed_in_the_update_that_selected_it_hands_the_selection_on() {
        let (mut app, slots) = list_app(&sample_spec());
        app.world_mut()
            .entity_mut(slots.root)
            .insert(MenuListSelection(Some(slots.rows[2])));
        app.world_mut()
            .entity_mut(slots.rows[2])
            .insert(RowUnavailable("Starting".to_owned()));
        app.update();
        let now = selection(&app, &slots).expect("the list keeps a selection");
        assert_ne!(now, slots.rows[2]);
        assert!(app.world().get::<RowUnavailable>(now).is_none());
    }

    /// Makes the row at `index` unavailable through `RowUnavailable` alone.
    fn make_unavailable(app: &mut App, slots: &MenuListSlots, index: usize) {
        app.world_mut()
            .entity_mut(slots.rows[index])
            .insert(RowUnavailable("Closed".to_owned()));
        app.update();
    }

    /// Makes the row at `index` available through removing `RowUnavailable`.
    fn make_available(app: &mut App, slots: &MenuListSlots, index: usize) {
        app.world_mut()
            .entity_mut(slots.rows[index])
            .remove::<RowUnavailable>();
        app.update();
    }

    #[test]
    fn the_selected_row_becoming_unavailable_moves_the_selection_below_in_the_same_update() {
        let (mut app, slots) = list_app(&sample_spec());
        make_unavailable(&mut app, &slots, 1);
        assert_eq!(selection(&app, &slots), Some(slots.rows[2]));
        assert_eq!(fill_of(&app, slots.rows[2]), Some(ColorToken::Gold));
        assert_eq!(fill_of(&app, slots.rows[1]), None);
        test_support::assert_text(
            app.world(),
            slots.rows[1],
            "Alpha",
            TypeStyle::BodySm,
            ColorToken::InkFaint,
        );
    }

    #[test]
    fn with_nothing_below_the_selection_moves_above() {
        let (mut app, slots) = list_app(&sample_spec());
        press_row(&mut app, slots.rows[4]);
        make_unavailable(&mut app, &slots, 4);
        assert_eq!(selection(&app, &slots), Some(slots.rows[2]));
        assert_eq!(fill_of(&app, slots.rows[2]), Some(ColorToken::Gold));
    }

    #[test]
    fn with_no_row_left_there_is_no_selection_and_nothing_panics() {
        let spec = MenuListSpec::new(vec![MenuRowSpec::new("One"), MenuRowSpec::new("Two")]);
        let (mut app, slots) = list_app(&spec);
        make_unavailable(&mut app, &slots, 0);
        assert_eq!(selection(&app, &slots), Some(slots.rows[1]));
        make_unavailable(&mut app, &slots, 1);
        assert_eq!(selection(&app, &slots), None);
        assert_eq!(fill_of(&app, slots.rows[1]), None);
        app.update();
    }

    #[test]
    fn a_list_with_no_available_row_selects_the_first_one_that_becomes_available() {
        let spec = MenuListSpec::new(vec![
            MenuRowSpec::new("One").unavailable("Closed"),
            MenuRowSpec::new("Two").unavailable("Closed"),
            MenuRowSpec::new("Three").unavailable("Closed"),
        ]);
        let (mut app, slots) = list_app(&spec);
        make_available(&mut app, &slots, 1);
        assert_eq!(selection(&app, &slots), Some(slots.rows[1]));
        assert_eq!(fill_of(&app, slots.rows[1]), Some(ColorToken::Gold));
    }

    #[test]
    fn row_unavailable_alone_switches_the_disabled_state_the_look_keys_and_activation() {
        let (mut app, slots) = list_app(&sample_spec());
        make_unavailable(&mut app, &slots, 2);
        let row = app.world().entity(slots.rows[2]);
        assert!(row.contains::<InteractionDisabled>());
        test_support::assert_text(
            app.world(),
            slots.rows[2],
            "Beta",
            TypeStyle::BodySm,
            ColorToken::InkFaint,
        );
        focus_list(&mut app, &slots);
        press_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        assert_eq!(selection(&app, &slots), Some(slots.rows[4]));
        press_row(&mut app, slots.rows[2]);
        assert_eq!(selection(&app, &slots), Some(slots.rows[4]));
        assert_eq!(activations(&app).len(), 0);
        make_available(&mut app, &slots, 2);
        assert!(!app
            .world()
            .entity(slots.rows[2])
            .contains::<InteractionDisabled>());
        test_support::assert_text(
            app.world(),
            slots.rows[2],
            "Beta",
            TypeStyle::BodySm,
            ColorToken::Ink,
        );
        press_key(&mut app, KeyCode::ArrowUp, Key::ArrowUp);
        assert_eq!(selection(&app, &slots), Some(slots.rows[2]));
        press_row(&mut app, slots.rows[2]);
        assert_eq!(activations(&app), vec![slots.rows[2]]);
    }

    #[test]
    #[should_panic(expected = "row \"Beta\"")]
    fn a_row_given_interaction_disabled_by_hand_makes_the_update_panic_naming_the_row() {
        let (mut app, slots) = list_app(&sample_spec());
        app.world_mut()
            .entity_mut(slots.rows[2])
            .insert(InteractionDisabled);
        app.update();
    }

    #[test]
    #[should_panic(expected = "menu list \"Contents\"")]
    fn a_row_that_lost_interaction_disabled_under_row_unavailable_makes_the_update_panic() {
        let (mut app, slots) = list_app(&sample_spec());
        app.world_mut()
            .entity_mut(slots.rows[1])
            .insert(RowUnavailable("Closed".to_owned()));
        app.world_mut()
            .entity_mut(slots.rows[1])
            .remove::<InteractionDisabled>();
        app.update();
    }

    #[test]
    fn an_entity_that_is_not_a_row_given_row_unavailable_gets_no_interaction_disabled() {
        let (mut app, _) = list_app(&sample_spec());
        let other = app
            .world_mut()
            .spawn(RowUnavailable("Not a row".to_owned()))
            .id();
        app.update();
        assert!(!app.world().entity(other).contains::<InteractionDisabled>());
    }

    #[test]
    fn a_row_spawned_unavailable_is_disabled() {
        let (app, slots) = list_app(&sample_spec());
        assert!(app
            .world()
            .entity(slots.rows[0])
            .contains::<InteractionDisabled>());
    }

    /// Adds the readers of a handled key: a system in `Update` that records
    /// `ButtonInput`'s just-pressed codes, and an observer on the page, the
    /// list's ancestor, that records the focused input that bubbled up to it.
    fn watch_keys(app: &mut App, slots: &MenuListSlots) {
        app.init_resource::<JustPressedInUpdate>()
            .init_resource::<SeenAtThePage>();
        app.add_systems(Update, test_support::record_just_pressed);
        let page = app
            .world()
            .entity(slots.root)
            .get::<ChildOf>()
            .expect("the list is on a page")
            .parent();
        app.world_mut().entity_mut(page).observe(
            |event: On<FocusedInput<KeyboardInput>>, mut seen: ResMut<SeenAtThePage>| {
                seen.0.push(event.input.key_code);
            },
        );
    }

    fn just_pressed(app: &App) -> Vec<KeyCode> {
        app.world().resource::<JustPressedInUpdate>().0.clone()
    }

    #[test]
    fn a_key_the_list_handles_is_not_just_pressed_in_update_and_does_not_bubble() {
        let (mut app, slots) = list_app(&sample_spec());
        watch_keys(&mut app, &slots);
        focus_list(&mut app, &slots);
        assert_eq!(just_pressed(&app), vec![KeyCode::Tab]);
        for (code, logical) in [
            (KeyCode::ArrowDown, Key::ArrowDown),
            (KeyCode::ArrowUp, Key::ArrowUp),
            (KeyCode::End, Key::End),
            (KeyCode::Home, Key::Home),
            (KeyCode::Enter, Key::Enter),
            (KeyCode::Space, Key::Space),
        ] {
            press_key(&mut app, code, logical);
            assert_eq!(just_pressed(&app), Vec::<KeyCode>::new(), "{code:?}");
        }
        assert_eq!(
            app.world().resource::<SeenAtThePage>().0,
            Vec::<KeyCode>::new(),
            "no handled key reached the page above the list"
        );
    }

    #[test]
    fn a_key_the_list_does_not_handle_stays_just_pressed_in_update_and_bubbles() {
        let (mut app, slots) = list_app(&sample_spec());
        watch_keys(&mut app, &slots);
        focus_list(&mut app, &slots);
        for (code, logical) in [
            (KeyCode::Escape, Key::Escape),
            (KeyCode::KeyA, Key::Character("a".into())),
        ] {
            press_key(&mut app, code, logical);
            assert_eq!(just_pressed(&app), vec![code]);
        }
        assert_eq!(
            app.world().resource::<SeenAtThePage>().0,
            vec![KeyCode::Escape, KeyCode::KeyA]
        );
    }

    #[test]
    fn a_key_on_a_list_with_no_available_row_is_left_alone() {
        let spec = MenuListSpec::new(vec![MenuRowSpec::new("One").unavailable("Closed")]);
        let (mut app, slots) = list_app(&spec);
        watch_keys(&mut app, &slots);
        focus_list(&mut app, &slots);
        press_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        assert_eq!(just_pressed(&app), vec![KeyCode::ArrowDown]);
    }

    #[test]
    #[should_panic(expected = "has an available row but no selection")]
    fn writing_none_over_a_selected_available_row_still_fails_loudly() {
        let (mut app, slots) = list_app(&sample_spec());
        app.world_mut()
            .entity_mut(slots.root)
            .insert(MenuListSelection(None));
        app.update();
    }

    #[test]
    fn a_press_on_a_row_gives_the_list_keyboard_focus_so_the_keys_then_walk_it() {
        let (mut app, slots) = list_app(&sample_spec());
        press_row(&mut app, slots.rows[2]);
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(slots.root));
        press_key(&mut app, KeyCode::ArrowDown, Key::ArrowDown);
        assert_eq!(selection(&app, &slots), Some(slots.rows[4]));
    }
}
