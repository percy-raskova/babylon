//! The dialog: one plate that must be answered.

use bevy::input::keyboard::{KeyCode, KeyboardInput};
use bevy::input::{ButtonInput, ButtonState};
use bevy::input_focus::tab_navigation::TabGroup;
use bevy::input_focus::{AcquireFocus, FocusCause, FocusedInput, InputFocus, InputFocusVisible};
use bevy::picking::Pickable;
use bevy::prelude::{
    AlignItems, Changed, ChildOf, Commands, Component, Display, Entity, EntityEvent, FlexDirection,
    Has, JustifyContent, Node, On, Query, ResMut, Text, UiRect, Val, With,
};
use bevy::ui::GlobalZIndex;
use bevy::ui_widgets::{Activate, RequestClose};

use super::cut_part::PartState;
use super::first_focus::FirstFocus;
use super::key::{self, KeyKind};
use super::key_hints;
use super::menu_list::{self, MenuListSlots, MenuListSpec};
use super::plate::{self, BodyPadding, PlateSlots, PlateSpec};
use crate::theme::{
    text, themed, ColorToken, InterfaceFonts, Theme, TypeStyle, SPACE_12, SPACE_16, SPACE_8,
};

/// The stacking order of a dialog's backdrop. A `GlobalZIndex` is taken
/// against every node of the window whatever its parent, so the backdrop
/// draws above, and is picked before, every page node that has none or a lower one.
const DIALOG_Z: i32 = 1000;

/// The marker of a dialog's root, the backdrop that covers the window.
///
/// One dialog at a time: the kit panics when more than one `DialogRoot` exists.
/// The root is a UI root and never has a parent; the kit panics when it does.
/// A caller ties the dialog's lifetime with a component on the root itself (for
/// instance a state-scoped despawn marker), picks its camera with a component on
/// the root itself, and never parents it.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct DialogRoot;

/// What a dialog's backdrop is painted with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogBackdrop {
    /// `field`: before a campaign, where no world is live.
    Field,
    /// `scrim`: in a game, over the live world.
    Scrim,
}

/// Whether a statement is critical.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DialogSeverity {
    /// An ordinary plate.
    Ordinary,
    /// A critical plate.
    Critical,
}

/// A menu dialog, as a caller describes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MenuDialogSpec<'a> {
    /// The plate's title.
    pub title: &'a str,
    /// What the backdrop is painted with.
    pub backdrop: DialogBackdrop,
    /// The plate's width in pixels, from a generated constant.
    pub width: f32,
    /// The menu list.
    pub list: &'a MenuListSpec,
    /// The key hints, as `(key, caption)` pairs.
    pub hints: &'a [(&'a str, &'a str)],
}

/// A statement dialog, as a caller describes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StatementDialogSpec<'a> {
    /// The plate's title.
    pub title: &'a str,
    /// What the backdrop is painted with.
    pub backdrop: DialogBackdrop,
    /// The plate's width in pixels, from a generated constant.
    pub width: f32,
    /// The heading.
    pub heading: &'a str,
    /// The body text.
    pub body: &'a str,
    /// The safe key's label.
    pub safe_label: &'a str,
    /// The wanted key's label.
    pub wanted_label: &'a str,
    /// Whether the plate is critical.
    pub severity: DialogSeverity,
    /// The key hints, as `(key, caption)` pairs.
    pub hints: &'a [(&'a str, &'a str)],
}

/// The entities of a spawned menu dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuDialogSlots {
    /// The backdrop, the dialog's root.
    pub root: Entity,
    /// The plate's root.
    pub plate: Entity,
    /// The right end of the plate's header row.
    pub header_note: Entity,
    /// The menu list.
    pub list: MenuListSlots,
    /// The status line under the list: a text entity a caller writes its `Text` on.
    /// While the text is empty its wrapper takes no room.
    pub status: Entity,
    /// The key hints row.
    pub hints: Entity,
}

/// The marker of a menu dialog's status line, the text under the list.
///
/// A caller writes the line's `Text`. While it is empty the line's wrapper is
/// `Display::None`; the kit follows the text in `InterfaceSystems::Follow`.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct DialogStatus;

/// The entities of a spawned statement dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StatementDialogSlots {
    /// The backdrop, the dialog's root.
    pub root: Entity,
    /// The plate's root.
    pub plate: Entity,
    /// The right end of the plate's header row.
    pub header_note: Entity,
    /// The safe key.
    pub safe_key: Entity,
    /// The wanted key.
    pub wanted_key: Entity,
    /// The key hints row.
    pub hints: Entity,
}

/// The safe key of a statement dialog, kept on its root so Escape can activate it.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(super) struct SafeKey(Entity);

impl DialogBackdrop {
    /// The token the backdrop is painted with.
    const fn token(self) -> ColorToken {
        match self {
            Self::Field => ColorToken::Field,
            Self::Scrim => ColorToken::Scrim,
        }
    }
}

/// The backdrop and its plate, before the body is filled.
struct Shell {
    root: Entity,
    plate: PlateSlots,
    header_note: Entity,
    footer: Entity,
}

/// Spawns the backdrop with one plate in its centre.
///
/// The backdrop is a UI root with no parent. Bevy lays a root out in an
/// implicit viewport node that is 100% by 100% of the camera's target, with the
/// root at its start corner, so a root of `Percent(100)` by `Percent(100)`
/// covers the whole area UI is laid out in, with no absolute position. Its
/// `GlobalZIndex` draws it, and picks it, above every other root. It keeps the
/// default `Pickable`, so it takes the pointer.
///
/// The plate's root owns a modal `TabGroup`: keyboard focus cannot leave it. The
/// plate has a footer, which holds the key hints.
#[expect(
    clippy::too_many_arguments,
    reason = "the shell is built from the dialog's look, its size and its body"
)]
fn shell(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    title: &str,
    backdrop: DialogBackdrop,
    width: f32,
    state: PartState,
    body: BodyPadding,
) -> Shell {
    let plate = plate::plate(
        commands,
        &theme,
        fonts,
        PlateSpec {
            title: Some(title),
            state,
            body,
            footer: true,
        },
    );
    let header_note = plate
        .header_end
        .expect("a dialog's plate is titled, so it has a header end");
    let footer = plate
        .footer
        .expect("a dialog's plate asks for a footer, so it has one");
    commands
        .entity(plate.root)
        .insert(TabGroup::modal())
        .entry::<Node>()
        .and_modify(move |mut node| {
            node.width = Val::Px(width);
        });
    commands
        .entity(plate.body)
        .entry::<Node>()
        .and_modify(|mut node| {
            node.row_gap = Val::Px(SPACE_12);
        });
    let root = commands
        .spawn((
            DialogRoot,
            Node {
                width: Val::Percent(100.0),
                height: Val::Percent(100.0),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..Node::default()
            },
            themed::background(&theme, backdrop.token()),
            GlobalZIndex(DIALOG_Z),
            Pickable::default(),
        ))
        .add_child(plate.root)
        .id();
    Shell {
        root,
        plate,
        header_note,
        footer,
    }
}

/// Puts the key hints in the plate's footer and returns the hints row.
fn hints_in_footer(
    commands: &mut Commands,
    theme: Theme,
    fonts: &InterfaceFonts,
    footer: Entity,
    pairs: &[(&str, &str)],
) -> Entity {
    let hints = key_hints::key_hints(commands, &theme, fonts, pairs);
    commands.entity(footer).add_child(hints);
    hints
}

/// Spawns a menu dialog: a backdrop over the window and, in its centre, a plate
/// with a menu list and key hints. One dialog at a time.
///
/// The root is a UI root: never parent it. The caller owns its lifetime: the kit
/// never despawns a dialog, and a despawn of the root removes the backdrop, the
/// plate and every child. The caller ties the lifetime with a component on the
/// root itself (a state-scoped despawn marker, say), and picks its camera the
/// same way.
///
/// The menu list has keyboard focus, shown, from the moment of spawning (it
/// carries `FirstFocus`). Escape, with keyboard focus anywhere in the dialog,
/// triggers Bevy's `RequestClose` on the root, with the root as its source; the
/// caller observes it and decides, and despawns the root when it closes the
/// dialog. Which row was activated: see `menu_list::menu_list`.
pub fn menu_dialog(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    spec: &MenuDialogSpec<'_>,
) -> MenuDialogSlots {
    let made = shell(
        commands,
        *theme,
        fonts,
        spec.title,
        spec.backdrop,
        spec.width,
        PartState::Neutral,
        BodyPadding::Flush,
    );
    let list = menu_list::menu_list(commands, theme, fonts, spec.list);
    commands.entity(list.root).insert(FirstFocus);
    // The body is flush, so the list meets the plate's inner edge at the sides;
    // this wrapper gives it `SPACE_8` above and below.
    let around = commands
        .spawn(Node {
            padding: UiRect::vertical(Val::Px(SPACE_8)),
            ..Node::default()
        })
        .add_child(list.root)
        .id();
    // The status line: empty at first, so its wrapper takes no room until a
    // caller writes words (see `follow_dialog_status`).
    let status = commands
        .spawn((
            DialogStatus,
            text::text(theme, fonts, TypeStyle::BodySm, ColorToken::InkMuted, ""),
        ))
        .id();
    let under = commands
        .spawn(Node {
            display: Display::None,
            padding: UiRect {
                left: Val::Px(SPACE_16),
                right: Val::Px(SPACE_16),
                bottom: Val::Px(SPACE_8),
                ..UiRect::ZERO
            },
            ..Node::default()
        })
        .add_child(status)
        .id();
    commands
        .entity(made.plate.body)
        .add_children(&[around, under]);
    let hints = hints_in_footer(commands, *theme, fonts, made.footer, spec.hints);
    MenuDialogSlots {
        root: made.root,
        plate: made.plate.root,
        header_note: made.header_note,
        list,
        status,
        hints,
    }
}

/// Spawns a statement dialog: a backdrop over the window and, in its centre, a
/// plate with a heading, body text, a safe key and a wanted key, and key hints.
/// One dialog at a time.
///
/// The root is a UI root: never parent it. The caller owns its lifetime: the kit
/// never despawns a dialog, and a despawn of the root removes the backdrop, the
/// plate and every child. The caller ties the lifetime with a component on the
/// root itself (a state-scoped despawn marker, say), and picks its camera the
/// same way.
///
/// The wanted key has keyboard focus, shown, from the moment of spawning (it
/// carries `FirstFocus`). Escape, with keyboard focus anywhere in the dialog,
/// activates the safe key exactly as a press on it would. The caller observes
/// `Activate` on `safe_key` and `wanted_key` and despawns the root when the
/// dialog is answered. A critical statement has a critical plate.
pub fn statement_dialog(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    spec: &StatementDialogSpec<'_>,
) -> StatementDialogSlots {
    let state = match spec.severity {
        DialogSeverity::Ordinary => PartState::Neutral,
        DialogSeverity::Critical => PartState::Critical,
    };
    let made = shell(
        commands,
        *theme,
        fonts,
        spec.title,
        spec.backdrop,
        spec.width,
        state,
        BodyPadding::Padded,
    );
    let heading = commands
        .spawn(text::text(
            theme,
            fonts,
            TypeStyle::CardHeading,
            ColorToken::Ink,
            spec.heading,
        ))
        .id();
    let words = commands
        .spawn(text::text(
            theme,
            fonts,
            TypeStyle::Body,
            ColorToken::Ink,
            spec.body,
        ))
        .id();
    let safe_key = key::key(commands, theme, fonts, KeyKind::Plain, spec.safe_label);
    let wanted_key = key::key(commands, theme, fonts, KeyKind::Primary, spec.wanted_label);
    commands.entity(wanted_key).insert(FirstFocus);
    let keys = commands
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            justify_content: JustifyContent::FlexEnd,
            align_items: AlignItems::Center,
            column_gap: Val::Px(SPACE_16),
            ..Node::default()
        })
        .add_children(&[safe_key, wanted_key])
        .id();
    commands
        .entity(made.plate.body)
        .add_children(&[heading, words, keys]);
    let hints = hints_in_footer(commands, *theme, fonts, made.footer, spec.hints);
    commands.entity(made.root).insert(SafeKey(safe_key));
    StatementDialogSlots {
        root: made.root,
        plate: made.plate.root,
        header_note: made.header_note,
        safe_key,
        wanted_key,
        hints,
    }
}

/// The filter of a status line whose words were written.
type WrittenStatus = (With<DialogStatus>, Changed<Text>);

/// Shows a status line's wrapper while the line has words and hides it, taking
/// no room, while it is empty.
pub(super) fn follow_dialog_status(
    statuses: Query<(&Text, &ChildOf), WrittenStatus>,
    mut wrappers: Query<&mut Node>,
) {
    for (words, parent) in &statuses {
        let Ok(mut node) = wrappers.get_mut(parent.parent()) else {
            continue;
        };
        let wanted = if words.0.is_empty() {
            Display::None
        } else {
            Display::Flex
        };
        if node.display != wanted {
            node.display = wanted;
        }
    }
}

/// Handles Escape once, at the dialog's root, when keyboard focus is anywhere
/// inside it: a statement activates its safe key, a menu dialog triggers
/// `RequestClose` on its root.
///
/// The Escape stops bubbling at the root, so no observer above the dialog sees
/// it, and on a press its `just_pressed` state in `ButtonInput<KeyCode>` is
/// cleared, so a system that reads `ButtonInput` in `Update` does not see it in
/// that frame. This is possible because Bevy dispatches a focused input in
/// `PreUpdate`, after the input systems that fill `ButtonInput`. Not stopped:
/// `ButtonInput::pressed` for Escape, `ButtonInput<Key>` (the logical key), and
/// a reader of the raw `KeyboardInput` messages.
pub(super) fn answer_escape(
    mut event: On<FocusedInput<KeyboardInput>>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    roots: Query<Option<&SafeKey>, With<DialogRoot>>,
    mut commands: Commands,
) {
    let root = event.event_target();
    let Ok(safe) = roots.get(root) else {
        return;
    };
    if event.input.key_code != KeyCode::Escape {
        return;
    }
    let pressed = event.input.state == ButtonState::Pressed && !event.input.repeat;
    event.propagate(false);
    if event.input.state == ButtonState::Pressed {
        keys.clear_just_pressed(KeyCode::Escape);
    }
    if !pressed {
        return;
    }
    match safe {
        Some(SafeKey(key)) => commands.trigger(Activate { entity: *key }),
        None => commands.trigger(RequestClose { source: root }),
    }
}

/// Keeps a click inside the dialog from clearing keyboard focus.
///
/// A click on a part that cannot take focus triggers `AcquireFocus`, which
/// bubbles to the window and clears `InputFocus` there. The dialog's root stops
/// the request when it reaches it, so the focus stays where it was. A click on
/// a key or the list is stopped earlier, by the node's `TabIndex`.
pub(super) fn stop_acquire_focus_at_dialog(
    mut event: On<AcquireFocus>,
    roots: Query<(), With<DialogRoot>>,
) {
    if roots.contains(event.event_target()) {
        event.propagate(false);
    }
}

/// Holds the dialog's rules while one is open, and keeps keyboard focus in it.
///
/// With no dialog it does nothing. With one, whenever `InputFocus` is none or an
/// entity outside the dialog, it puts the focus back on the dialog's
/// first-focus entity and shows it. It checks the settled world, so a caller
/// may despawn one dialog and spawn another in one command batch.
///
/// # Panics
///
/// Panics when more than one `DialogRoot` exists (one dialog at a time), when a
/// root has a parent (it is a UI root), or when a dialog holds no
/// first-focus entity.
pub(super) fn keep_focus_in_dialog(
    roots: Query<(Entity, Has<ChildOf>), With<DialogRoot>>,
    openers: Query<Entity, With<FirstFocus>>,
    parents: Query<&ChildOf>,
    mut focus: ResMut<InputFocus>,
    mut visible: ResMut<InputFocusVisible>,
) {
    let mut found = roots.iter();
    let Some((root, parented)) = found.next() else {
        return;
    };
    assert!(
        found.next().is_none(),
        "one dialog at a time: more than one DialogRoot exists"
    );
    assert!(
        !parented,
        "a dialog's root is a UI root and must not have a parent: {root:?} has one"
    );
    let inside = |entity: Entity| {
        entity == root || parents.iter_ancestors(entity).any(|parent| parent == root)
    };
    if focus.get().is_some_and(inside) {
        return;
    }
    let opener = openers
        .iter()
        .find(|entity| inside(*entity))
        .expect("a dialog holds one entity that carries FirstFocus");
    focus.set(opener, FocusCause::Navigated);
    visible.0 = true;
}

#[cfg(test)]
mod tests {
    use bevy::camera::NormalizedRenderTarget;
    use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
    use bevy::input::ButtonState;
    use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
    use bevy::input_focus::{
        AcquireFocus, FocusCause, FocusedInput, InputFocus, InputFocusVisible,
    };
    use bevy::math::Vec2;
    use bevy::picking::backend::HitData;
    use bevy::picking::events::{Pointer, PointerPress};
    use bevy::picking::pointer::{Location, PointerButton, PointerId};
    use bevy::picking::Pickable;
    use bevy::prelude::{
        AlignItems, App, BackgroundColor, ChildOf, Children, Display, Entity, InheritedVisibility,
        JustifyContent, Node, On, Outline, ResMut, Resource, Text, TextFont, UiRect, Update, Val,
        With,
    };
    use bevy::text::FontSize;
    use bevy::ui::GlobalZIndex;
    use bevy::ui_widgets::{Activate, RequestClose};
    use bevy::window::{PrimaryWindow, Window};

    use super::{
        DialogBackdrop, DialogRoot, DialogSeverity, DialogStatus, MenuDialogSlots, MenuDialogSpec,
        StatementDialogSlots, StatementDialogSpec,
    };
    use crate::kit::key;
    use crate::kit::menu_list::{MenuListSelection, MenuListSpec, MenuRowSpec};
    use crate::kit::test_support;
    use crate::kit::test_support::JustPressedInUpdate;
    use crate::kit::{KeyHints, KeyKind, PartState};
    use crate::theme::{
        ColorToken, Theme, ThemedBackground, ThemedText, TypeStyle, SIZE_DIALOG, SPACE_12,
        SPACE_16, SPACE_8, STROKE_HAIR,
    };

    #[derive(Resource, Default)]
    struct Activations(Vec<Entity>);

    #[derive(Resource, Default)]
    struct Closes(Vec<Entity>);

    #[derive(Resource, Default)]
    struct EscapesAtWindow(u32);

    #[expect(
        clippy::needless_pass_by_value,
        reason = "Bevy observer parameters are taken by value"
    )]
    fn record_activate(activate: On<Activate>, mut seen: ResMut<Activations>) {
        seen.0.push(activate.entity);
    }

    #[expect(
        clippy::needless_pass_by_value,
        reason = "Bevy observer parameters are taken by value"
    )]
    fn record_close(close: On<RequestClose>, mut seen: ResMut<Closes>) {
        seen.0.push(close.source);
    }

    /// An app with the kit, a primary window, and a page holding one key
    /// outside every dialog. Returns the app and that key.
    fn dialog_app() -> (App, Entity) {
        let mut app = test_support::kit_plugin_app();
        let window = app
            .world_mut()
            .spawn((Window::default(), PrimaryWindow))
            .id();
        app.init_resource::<Activations>()
            .init_resource::<Closes>()
            .init_resource::<EscapesAtWindow>()
            .init_resource::<JustPressedInUpdate>();
        app.add_systems(Update, test_support::record_just_pressed);
        app.add_observer(record_activate);
        app.add_observer(record_close);
        app.world_mut().entity_mut(window).observe(
            |event: On<FocusedInput<KeyboardInput>>, mut count: ResMut<EscapesAtWindow>| {
                if event.input.key_code == KeyCode::Escape {
                    count.0 += 1;
                }
            },
        );
        let page = app.world_mut().spawn(TabGroup::new(0)).id();
        let outside = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            key::key(commands, theme, fonts, KeyKind::Plain, "Outside")
        });
        app.world_mut().entity_mut(page).add_child(outside);
        app.world_mut()
            .entity_mut(outside)
            .insert(InheritedVisibility::VISIBLE);
        (app, outside)
    }

    /// No visibility system runs in a headless app, and tab navigation skips a
    /// hidden node, so mark every node of the dialog visible by hand.
    fn show_all(app: &mut App, root: Entity) {
        let mut all = test_support::descendants(app.world(), root);
        all.push(root);
        for entity in all {
            app.world_mut()
                .entity_mut(entity)
                .insert(InheritedVisibility::VISIBLE);
        }
    }

    const HINTS: [(&str, &str); 2] = [("Esc", "Back"), ("Enter", "Choose")];

    fn menu_spec(list: &MenuListSpec, backdrop: DialogBackdrop) -> MenuDialogSpec<'_> {
        MenuDialogSpec {
            title: "Pause",
            backdrop,
            width: SIZE_DIALOG,
            list,
            hints: &HINTS,
        }
    }

    fn list_spec() -> MenuListSpec {
        MenuListSpec::new(vec![
            MenuRowSpec::new("Resume"),
            MenuRowSpec::new("Settings"),
            MenuRowSpec::new("Quit"),
        ])
    }

    fn open_menu(app: &mut App, backdrop: DialogBackdrop) -> MenuDialogSlots {
        let list = list_spec();
        let slots = test_support::spawn_with(app, |commands, theme, fonts| {
            super::menu_dialog(commands, theme, fonts, &menu_spec(&list, backdrop))
        });
        show_all(app, slots.root);
        app.update();
        slots
    }

    fn statement_spec(
        backdrop: DialogBackdrop,
        severity: DialogSeverity,
    ) -> StatementDialogSpec<'static> {
        StatementDialogSpec {
            title: "Notice",
            backdrop,
            width: SIZE_DIALOG,
            heading: "Leave the game?",
            body: "Progress since the last save is lost.",
            safe_label: "Stay",
            wanted_label: "Leave",
            severity,
            hints: &HINTS,
        }
    }

    fn open_statement(
        app: &mut App,
        backdrop: DialogBackdrop,
        severity: DialogSeverity,
    ) -> StatementDialogSlots {
        let slots = test_support::spawn_with(app, |commands, theme, fonts| {
            super::statement_dialog(commands, theme, fonts, &statement_spec(backdrop, severity))
        });
        show_all(app, slots.root);
        app.update();
        slots
    }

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

    fn focus(app: &App) -> Option<Entity> {
        app.world().resource::<InputFocus>().get()
    }

    fn is_inside(app: &App, entity: Entity, root: Entity) -> bool {
        entity == root
            || app
                .world()
                .entity(entity)
                .get::<ChildOf>()
                .is_some_and(|parent| is_inside(app, parent.parent(), root))
    }

    fn has_ring(app: &App, key: Entity) -> bool {
        app.world().entity(key).contains::<Outline>()
    }

    #[test]
    fn the_backdrop_is_the_token_of_its_kind_above_the_page_and_takes_the_pointer() {
        for (backdrop, token) in [
            (DialogBackdrop::Field, ColorToken::Field),
            (DialogBackdrop::Scrim, ColorToken::Scrim),
        ] {
            let (mut app, _) = dialog_app();
            let slots = open_menu(&mut app, backdrop);
            let world = app.world();
            let root = world.entity(slots.root);
            assert!(root.contains::<DialogRoot>());
            assert_eq!(
                root.get::<ThemedBackground>(),
                Some(&ThemedBackground(token))
            );
            assert_eq!(
                root.get::<BackgroundColor>().map(|c| c.0),
                Some(world.resource::<Theme>().color(token))
            );
            assert!(root.get::<GlobalZIndex>().is_some_and(|z| z.0 > 0));
            let pickable = root.get::<Pickable>().copied().unwrap_or_default();
            assert!(pickable.should_block_lower && pickable.is_hoverable);
        }
    }

    #[test]
    fn the_root_of_each_dialog_is_a_ui_root_with_no_parent() {
        let (mut app, _) = dialog_app();
        let menu = open_menu(&mut app, DialogBackdrop::Scrim);
        assert!(!app.world().entity(menu.root).contains::<ChildOf>());
        let (mut app, _) = dialog_app();
        let statement = open_statement(&mut app, DialogBackdrop::Field, DialogSeverity::Ordinary);
        assert!(!app.world().entity(statement.root).contains::<ChildOf>());
    }

    #[test]
    #[should_panic(expected = "must not have a parent")]
    fn a_root_given_a_parent_makes_the_update_panic() {
        let (mut app, outside) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        app.world_mut().entity_mut(outside).add_child(slots.root);
        app.update();
    }

    #[test]
    #[should_panic(expected = "one dialog at a time")]
    fn two_dialogs_make_the_update_panic() {
        let (mut app, _) = dialog_app();
        open_menu(&mut app, DialogBackdrop::Scrim);
        open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
    }

    #[test]
    fn a_dialog_spawned_in_the_batch_that_despawns_another_is_not_two_dialogs() {
        let (mut app, _) = dialog_app();
        let first = open_menu(&mut app, DialogBackdrop::Scrim);
        app.world_mut().entity_mut(first.root).despawn();
        let second = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        assert_eq!(focus(&app), Some(second.wanted_key));
    }

    fn primary_window(app: &mut App) -> Entity {
        app.world_mut()
            .query_filtered::<Entity, With<PrimaryWindow>>()
            .single(app.world())
            .expect("the test app has one primary window")
    }

    /// Asks for focus on `entity`, as a click on it does. It runs the observers
    /// and no system: the caller reads the focus before any update.
    fn acquire(app: &mut App, entity: Entity) {
        let window = primary_window(app);
        app.world_mut().trigger(AcquireFocus {
            focused_entity: entity,
            window,
        });
    }

    /// Presses the primary pointer button over `entity`: the kit's real
    /// pointer-focus observer then asks for focus. No picking runs headless, so
    /// the hit itself is given. It runs the observers and no system: the caller
    /// reads the focus before any update.
    fn press_pointer(app: &mut App, entity: Entity) {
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
        // The press observer asks for focus through a command: apply it, and run no system.
        app.world_mut().flush();
    }

    fn text_entity(app: &App, root: Entity, shown: &str) -> Entity {
        test_support::descendants(app.world(), root)
            .into_iter()
            .find(|entity| {
                app.world()
                    .entity(*entity)
                    .get::<Text>()
                    .is_some_and(|text| text.0 == shown)
            })
            .expect("the dialog shows the text")
    }

    fn frame_of(app: &App, plate: Entity) -> Entity {
        app.world()
            .entity(plate)
            .get::<Children>()
            .expect("the plate holds its shadow and frame")[1]
    }

    /// Clicks that reach no focusable part, by each way of making them. The
    /// focus is read right after each trigger, before any system runs, so the
    /// dialog's focus keeper cannot hide a click that cleared it, and again after
    /// an update.
    fn click_each_way(app: &mut App, parts: [Entity; 3], before: Option<Entity>) {
        for part in parts {
            acquire(app, part);
            assert_eq!(
                focus(app),
                before,
                "AcquireFocus on {part:?}, before any update"
            );
            app.update();
            assert_eq!(
                focus(app),
                before,
                "AcquireFocus on {part:?}, after an update"
            );
            press_pointer(app, part);
            assert_eq!(focus(app), before, "a press on {part:?}, before any update");
            app.update();
            assert_eq!(focus(app), before, "a press on {part:?}, after an update");
        }
    }

    #[test]
    fn a_click_on_a_plain_part_of_a_menu_dialog_keeps_focus_and_escape_is_still_answered() {
        let (mut app, outside) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        let frame = frame_of(&app, slots.plate);
        let title = text_entity(&app, slots.plate, "PAUSE");
        click_each_way(&mut app, [title, frame, slots.root], Some(slots.list.root));
        press_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(app.world().resource::<Closes>().0, vec![slots.root]);
        assert_eq!(app.world().resource::<EscapesAtWindow>().0, 0);
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        let at = focus(&app).expect("focus stays on something");
        assert_ne!(at, outside);
        assert!(is_inside(&app, at, slots.root));
    }

    #[test]
    fn a_click_on_a_plain_part_of_a_statement_keeps_focus_and_escape_is_still_answered() {
        let (mut app, outside) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        let frame = frame_of(&app, slots.plate);
        let heading = text_entity(&app, slots.plate, "Leave the game?");
        // The wanted key is the opener the keeper would put focus back on, so
        // start from the safe key: only the click's own handling can keep it there.
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        assert_eq!(focus(&app), Some(slots.safe_key));
        click_each_way(&mut app, [heading, frame, slots.root], Some(slots.safe_key));
        press_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(
            app.world().resource::<Activations>().0,
            vec![slots.safe_key]
        );
        assert_eq!(app.world().resource::<EscapesAtWindow>().0, 0);
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        let at = focus(&app).expect("focus stays on something");
        assert_ne!(at, outside);
        assert!(is_inside(&app, at, slots.root));
    }

    #[test]
    fn a_click_on_a_key_still_focuses_that_key() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        press_pointer(&mut app, slots.safe_key);
        assert_eq!(focus(&app), Some(slots.safe_key));
    }

    #[test]
    fn focus_cleared_while_a_dialog_is_open_returns_to_the_opening_entity_and_is_shown() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.world_mut().resource_mut::<InputFocusVisible>().0 = false;
        app.update();
        assert_eq!(focus(&app), Some(slots.wanted_key));
        assert!(app.world().resource::<InputFocusVisible>().0);
        let menu_app = dialog_app();
        let (mut app, _) = menu_app;
        let menu = open_menu(&mut app, DialogBackdrop::Scrim);
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.update();
        assert_eq!(focus(&app), Some(menu.list.root));
    }

    #[test]
    fn a_focus_restored_to_a_key_shows_its_ring_in_the_same_update() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        assert!(has_ring(&app, slots.wanted_key));
        app.world_mut().resource_mut::<InputFocus>().clear();
        app.world_mut().resource_mut::<InputFocusVisible>().0 = false;
        app.update();
        assert_eq!(focus(&app), Some(slots.wanted_key));
        assert!(
            has_ring(&app, slots.wanted_key),
            "the keeper restored the focus, and the key looks must read it in the same update"
        );
    }

    #[test]
    fn focus_set_outside_while_a_dialog_is_open_returns_inside() {
        let (mut app, outside) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        app.world_mut()
            .resource_mut::<InputFocus>()
            .set(outside, FocusCause::Navigated);
        app.update();
        assert_eq!(focus(&app), Some(slots.wanted_key));
    }

    #[test]
    fn the_plate_is_centred_in_the_backdrop_with_a_modal_tab_group_and_the_given_width() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        let world = app.world();
        let backdrop = test_support::node_of(world, slots.root);
        assert_eq!(backdrop.justify_content, JustifyContent::Center);
        assert_eq!(backdrop.align_items, AlignItems::Center);
        assert_eq!(
            world
                .entity(slots.plate)
                .get::<ChildOf>()
                .map(ChildOf::parent),
            Some(slots.root)
        );
        assert!(world
            .entity(slots.plate)
            .get::<TabGroup>()
            .is_some_and(|group| group.modal));
        assert_eq!(
            test_support::node_of(world, slots.plate).width,
            Val::Px(SIZE_DIALOG)
        );
        test_support::assert_text(
            world,
            slots.plate,
            "PAUSE",
            TypeStyle::Nameplate,
            ColorToken::OnChrome,
        );
        assert!(world.entity(slots.header_note).contains::<Node>());
    }

    #[test]
    fn the_menu_list_has_keyboard_focus_shown_after_the_first_update() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        assert_eq!(focus(&app), Some(slots.list.root));
        assert!(app.world().resource::<InputFocusVisible>().0);
        assert_eq!(
            app.world()
                .entity(slots.list.root)
                .get::<MenuListSelection>(),
            Some(&MenuListSelection(Some(slots.list.rows[0])))
        );
    }

    #[test]
    fn the_wanted_key_has_keyboard_focus_and_its_ring_after_the_first_update() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Field, DialogSeverity::Ordinary);
        assert_eq!(focus(&app), Some(slots.wanted_key));
        assert!(has_ring(&app, slots.wanted_key));
        assert!(!has_ring(&app, slots.safe_key));
    }

    #[test]
    fn tab_never_leaves_a_menu_dialog() {
        let (mut app, outside) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        for _ in 0..4 {
            press_key(&mut app, KeyCode::Tab, Key::Tab);
            let at = focus(&app).expect("focus stays on something");
            assert_ne!(at, outside);
            assert!(is_inside(&app, at, slots.root));
        }
    }

    #[test]
    fn tab_cycles_the_two_keys_of_a_statement_and_never_reaches_the_outside() {
        let (mut app, outside) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        let mut seen = Vec::new();
        for _ in 0..4 {
            press_key(&mut app, KeyCode::Tab, Key::Tab);
            let at = focus(&app).expect("focus stays on something");
            assert_ne!(at, outside);
            seen.push(at);
        }
        assert_eq!(
            seen,
            vec![
                slots.safe_key,
                slots.wanted_key,
                slots.safe_key,
                slots.wanted_key
            ]
        );
    }

    #[test]
    fn escape_in_a_menu_dialog_asks_to_close_once_and_goes_no_further() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        press_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(app.world().resource::<Closes>().0, vec![slots.root]);
        assert_eq!(
            app.world().resource::<Activations>().0,
            Vec::<Entity>::new()
        );
        assert_eq!(app.world().resource::<EscapesAtWindow>().0, 0);
        assert!(app.world().entities().contains(slots.root));
    }

    #[test]
    fn escape_in_a_statement_activates_the_safe_key_like_a_press_and_goes_no_further() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Critical);
        press_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(
            app.world().resource::<Activations>().0,
            vec![slots.safe_key]
        );
        assert_eq!(app.world().resource::<Closes>().0, Vec::<Entity>::new());
        assert_eq!(app.world().resource::<EscapesAtWindow>().0, 0);
    }

    #[test]
    fn an_escape_the_dialog_answers_is_not_just_pressed_in_update() {
        let (mut app, _) = dialog_app();
        open_menu(&mut app, DialogBackdrop::Scrim);
        press_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(
            app.world().resource::<JustPressedInUpdate>().0,
            Vec::<KeyCode>::new()
        );
        let (mut app, _) = dialog_app();
        open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        press_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(
            app.world().resource::<JustPressedInUpdate>().0,
            Vec::<KeyCode>::new()
        );
    }

    #[test]
    fn a_key_the_dialog_does_not_answer_is_still_just_pressed_in_update() {
        let (mut app, _) = dialog_app();
        open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        assert_eq!(
            app.world().resource::<JustPressedInUpdate>().0,
            vec![KeyCode::Tab]
        );
    }

    #[test]
    fn escape_from_the_safe_key_is_handled_once_too() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        assert_eq!(focus(&app), Some(slots.safe_key));
        press_key(&mut app, KeyCode::Escape, Key::Escape);
        assert_eq!(
            app.world().resource::<Activations>().0,
            vec![slots.safe_key]
        );
    }

    #[test]
    fn enter_on_the_wanted_key_activates_it_and_nothing_else() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        press_key(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(
            app.world().resource::<Activations>().0,
            vec![slots.wanted_key]
        );
        assert_eq!(app.world().resource::<Closes>().0, Vec::<Entity>::new());
    }

    #[test]
    fn enter_in_a_menu_dialog_activates_the_selected_row() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        press_key(&mut app, KeyCode::Enter, Key::Enter);
        assert_eq!(
            app.world().resource::<Activations>().0,
            vec![slots.list.rows[0]]
        );
    }

    #[test]
    fn a_critical_statement_has_a_critical_plate_and_an_ordinary_one_does_not() {
        for (severity, state) in [
            (DialogSeverity::Critical, PartState::Critical),
            (DialogSeverity::Ordinary, PartState::Neutral),
        ] {
            let (mut app, _) = dialog_app();
            let slots = open_statement(&mut app, DialogBackdrop::Scrim, severity);
            assert_eq!(
                app.world().entity(slots.plate).get::<PartState>(),
                Some(&state)
            );
        }
    }

    #[test]
    fn a_menu_dialog_plate_is_neutral() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        assert_eq!(
            app.world().entity(slots.plate).get::<PartState>(),
            Some(&PartState::Neutral)
        );
    }

    /// What a plate's frame holds, in drawing order: the header row, its rule,
    /// the body, the rule over the footer and the footer.
    struct Inside {
        body: Entity,
        footer_rule: Entity,
        footer: Entity,
    }

    fn inside_of(app: &App, plate: Entity) -> Inside {
        let world = app.world();
        let frame = frame_of(app, plate);
        let inside = world
            .entity(frame)
            .get::<Children>()
            .expect("the frame holds the header, the rule, the body and the footer")
            .to_vec();
        assert_eq!(inside.len(), 5, "header, rule, body, rule, footer");
        Inside {
            body: inside[2],
            footer_rule: inside[3],
            footer: inside[4],
        }
    }

    fn children_of(app: &App, entity: Entity) -> Vec<Entity> {
        app.world()
            .entity(entity)
            .get::<Children>()
            .expect("the entity has children")
            .to_vec()
    }

    /// Asserts that the plate's footer is a hair rule in chrome-4 over a footer
    /// that holds the key hints.
    fn assert_hints_in_the_footer(app: &App, plate: Entity, hints: Entity) {
        let inside = inside_of(app, plate);
        assert!(app.world().entity(hints).contains::<KeyHints>());
        assert_eq!(children_of(app, inside.footer), vec![hints]);
        let rule = app.world().entity(inside.footer_rule);
        assert_eq!(
            rule.get::<ThemedBackground>(),
            Some(&ThemedBackground(ColorToken::Chrome4))
        );
        assert_eq!(
            rule.get::<Node>().map(|node| node.height),
            Some(Val::Px(STROKE_HAIR))
        );
    }

    #[test]
    fn a_menu_dialog_is_a_flush_body_holding_the_list_in_a_wrapper_and_the_hints_in_the_footer() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        let inside = inside_of(&app, slots.plate);
        assert_eq!(
            test_support::node_of(app.world(), inside.body).padding,
            UiRect::ZERO,
            "the body is flush"
        );
        let content = children_of(&app, inside.body);
        assert_eq!(
            content.len(),
            2,
            "the list's wrapper, then the status line's"
        );
        assert_eq!(
            test_support::node_of(app.world(), content[0]).padding,
            UiRect::vertical(Val::Px(SPACE_8)),
            "the list sits in a wrapper with SPACE_8 above and below"
        );
        assert_eq!(children_of(&app, content[0]), vec![slots.list.root]);
        assert_hints_in_the_footer(&app, slots.plate, slots.hints);
    }

    /// The wrapper of the status line of `slots`.
    fn status_wrapper(app: &App, slots: &MenuDialogSlots) -> Entity {
        app.world()
            .entity(slots.status)
            .get::<ChildOf>()
            .expect("the status text sits in a wrapper")
            .parent()
    }

    fn write_status(app: &mut App, slots: &MenuDialogSlots, words: &str) {
        app.world_mut()
            .entity_mut(slots.status)
            .insert(Text::new(words));
        app.update();
    }

    #[test]
    fn a_menu_dialog_has_an_empty_status_line_that_takes_no_room() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        let wrapper = status_wrapper(&app, &slots);
        assert_eq!(
            test_support::node_of(app.world(), wrapper).display,
            Display::None
        );
        let status = app.world().entity(slots.status);
        assert!(status.contains::<DialogStatus>());
        assert_eq!(status.get::<Text>().map(|text| text.0.as_str()), Some(""));
        assert_eq!(
            status.get::<TextFont>().map(|font| font.font_size),
            Some(FontSize::Px(TypeStyle::BodySm.spec().size))
        );
        assert_eq!(
            status.get::<ThemedText>(),
            Some(&ThemedText(ColorToken::InkMuted))
        );
    }

    #[test]
    fn a_status_line_with_words_shows_under_the_list() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        write_status(&mut app, &slots, "Finishing the current period…");
        let wrapper = status_wrapper(&app, &slots);
        let node = test_support::node_of(app.world(), wrapper);
        assert_eq!(node.display, Display::Flex);
        assert_eq!(node.padding.left, Val::Px(SPACE_16));
        assert_eq!(node.padding.right, Val::Px(SPACE_16));
        assert_eq!(node.padding.bottom, Val::Px(SPACE_8));
        let inside = inside_of(&app, slots.plate);
        let content = children_of(&app, inside.body);
        assert_eq!(content.len(), 2);
        assert_eq!(content[1], wrapper, "after the list's wrapper");
    }

    #[test]
    fn a_status_line_that_is_emptied_takes_no_room_again() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        write_status(&mut app, &slots, "Finishing the current period…");
        write_status(&mut app, &slots, "");
        let wrapper = status_wrapper(&app, &slots);
        assert_eq!(
            test_support::node_of(app.world(), wrapper).display,
            Display::None
        );
    }

    #[test]
    fn a_menu_dialog_has_no_negative_margin_anywhere() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Scrim);
        let mut all = test_support::descendants(app.world(), slots.root);
        all.push(slots.root);
        for entity in all {
            if let Some(node) = app.world().entity(entity).get::<Node>() {
                for side in [
                    node.margin.left,
                    node.margin.right,
                    node.margin.top,
                    node.margin.bottom,
                ] {
                    assert!(
                        !matches!(side, Val::Px(pixels) if pixels < 0.0),
                        "{entity:?} has a negative margin"
                    );
                }
            }
        }
    }

    #[test]
    fn a_statement_is_a_heading_text_and_two_keys_at_the_right_over_a_footer_of_hints() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        let world = app.world();
        let inside = inside_of(&app, slots.plate);
        let content = children_of(&app, inside.body);
        assert_eq!(content.len(), 3, "the heading, the text and the keys row");
        test_support::assert_text(
            world,
            inside.body,
            "Leave the game?",
            TypeStyle::CardHeading,
            ColorToken::Ink,
        );
        test_support::assert_text(
            world,
            inside.body,
            "Progress since the last save is lost.",
            TypeStyle::Body,
            ColorToken::Ink,
        );
        let keys = test_support::node_of(world, content[2]);
        assert_eq!(keys.justify_content, JustifyContent::FlexEnd);
        assert_eq!(keys.column_gap, Val::Px(SPACE_16));
        assert_eq!(
            children_of(&app, content[2]),
            vec![slots.safe_key, slots.wanted_key]
        );
        assert_eq!(
            world.entity(slots.safe_key).get::<KeyKind>(),
            Some(&KeyKind::Plain)
        );
        assert_eq!(
            world.entity(slots.wanted_key).get::<KeyKind>(),
            Some(&KeyKind::Primary)
        );
        test_support::assert_text(
            world,
            slots.safe_key,
            "STAY",
            TypeStyle::Nameplate,
            ColorToken::Ink,
        );
        let body = test_support::node_of(world, inside.body);
        assert_eq!(body.row_gap, Val::Px(SPACE_12));
        assert_eq!(
            body.padding,
            UiRect {
                left: Val::Px(SPACE_16),
                right: Val::Px(SPACE_16),
                top: Val::Px(SPACE_12),
                bottom: Val::Px(SPACE_16),
            },
            "the body is padded 12 above and 16 at the sides and below"
        );
        assert_hints_in_the_footer(&app, slots.plate, slots.hints);
    }

    #[test]
    fn the_dialog_keys_carry_a_tab_index_and_no_tab_group_of_their_own() {
        let (mut app, _) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        for entity in [slots.safe_key, slots.wanted_key] {
            let key = app.world().entity(entity);
            assert!(key.contains::<TabIndex>());
            assert!(!key.contains::<TabGroup>());
        }
    }

    #[test]
    fn despawning_the_root_removes_every_entity_and_tab_goes_back_to_the_page() {
        let (mut app, outside) = dialog_app();
        let slots = open_statement(&mut app, DialogBackdrop::Scrim, DialogSeverity::Ordinary);
        let mut all = test_support::descendants(app.world(), slots.root);
        all.push(slots.root);
        assert!(all.len() > 10);
        app.world_mut().entity_mut(slots.root).despawn();
        app.update();
        for entity in &all {
            assert!(!app.world().entities().contains(*entity), "{entity:?}");
        }
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        assert_eq!(focus(&app), Some(outside));
    }

    #[test]
    fn despawning_a_menu_dialog_removes_every_entity() {
        let (mut app, _) = dialog_app();
        let slots = open_menu(&mut app, DialogBackdrop::Field);
        let mut all = test_support::descendants(app.world(), slots.root);
        all.push(slots.root);
        app.world_mut().entity_mut(slots.root).despawn();
        app.update();
        for entity in &all {
            assert!(!app.world().entities().contains(*entity), "{entity:?}");
        }
    }
}
