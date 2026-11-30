//! The key.

use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::prelude::{
    AlignItems, BackgroundColor, BoxShadow, Children, Commands, Component, Entity, EntityCommands,
    Has, JustifyContent, Node, Outline, Query, Res, UiRect, Val, With,
};
use bevy::ui::{BackgroundGradient, InteractionDisabled, Pressed, UiTransform, Val2};
use bevy::ui_widgets::Button;

use crate::theme::{
    text, themed, ChromeBar, ColorToken, InterfaceFonts, Theme, ThemedBackground, ThemedBorder,
    ThemedOutline, ThemedShadow, ThemedText, TypeStyle, SHADOW_KEY, SIZE_KEY, SPACE_16, SPACE_2,
    STROKE_FRAME, STROKE_HEAVY,
};

/// The marker of a key.
#[derive(Clone, Copy, Component, Debug, Default, PartialEq, Eq)]
pub struct Key;

/// The kind of a key: how its face looks at rest.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub enum KeyKind {
    /// A raised plate with an ink label.
    Plain,
    /// A gold face with a label on gold: the one primary key of a view.
    Primary,
    /// A chrome bar face with a label on chrome.
    Chrome,
}

/// The face of a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    /// A flat fill of one token.
    Fill(ColorToken),
    /// A chrome bar as high as the key, its bands inset by the key's frame.
    Bar,
}

/// Everything about a key's look that its state changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    face: Face,
    border: ThemedBorder,
    label: ColorToken,
    shadow: bool,
    outline: bool,
    pushed: bool,
}

/// The look a key currently wears. The state system compares against it so a
/// key is repainted only when its look changes.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(super) struct WornLook(Look);

/// How the pointer and the widget engage a key. A disabled key ignores the rest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Engagement {
    #[default]
    Rest,
    Hovered,
    Pressed,
    Disabled,
}

/// The state of a key, as read from the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct KeyState {
    engagement: Engagement,
    focused: bool,
}

/// The look of a key of `kind` in `state`. Hover and press frame the key in
/// gold, or in ink on the primary key's gold face.
fn look_for(kind: KeyKind, state: KeyState) -> Look {
    if state.engagement == Engagement::Disabled {
        return Look {
            face: Face::Fill(ColorToken::Field),
            border: ThemedBorder::all(ColorToken::Chrome4),
            label: ColorToken::InkFaint,
            shadow: false,
            outline: state.focused,
            pushed: false,
        };
    }
    let (face, label) = match kind {
        KeyKind::Plain => (Face::Fill(ColorToken::PlateRaised), ColorToken::Ink),
        KeyKind::Primary => (Face::Fill(ColorToken::Gold), ColorToken::OnGold),
        KeyKind::Chrome => (Face::Bar, ColorToken::OnChrome),
    };
    let pressed = state.engagement == Engagement::Pressed;
    let framed = pressed || state.engagement == Engagement::Hovered;
    // A gold frame would vanish into the gold face, so the primary key frames in ink.
    let frame = if kind == KeyKind::Primary {
        ColorToken::Ink
    } else {
        ColorToken::Gold
    };
    Look {
        face,
        border: if framed {
            ThemedBorder::all(frame)
        } else {
            ThemedBorder::bevel(ColorToken::Chrome1, ColorToken::Chrome3)
        },
        label,
        shadow: !pressed,
        outline: state.focused,
        pushed: pressed,
    }
}

/// Replaces the look-dependent components of a key with those of `look`.
fn wear(key: &mut EntityCommands, theme: Theme, look: Look) {
    key.remove::<(
        ThemedBackground,
        BackgroundColor,
        ChromeBar,
        BackgroundGradient,
        ThemedShadow,
        BoxShadow,
        ThemedOutline,
        Outline,
    )>();
    match look.face {
        Face::Fill(token) => key.insert(themed::background(&theme, token)),
        Face::Bar => key.insert(themed::chrome_bar(&theme, SIZE_KEY, STROKE_FRAME)),
    };
    key.insert((
        themed::border(&theme, look.border),
        WornLook(look),
        UiTransform::from_translation(if look.pushed {
            Val2::px(SPACE_2, SPACE_2)
        } else {
            Val2::ZERO
        }),
    ));
    if look.shadow {
        key.insert(themed::shadow(&theme, ColorToken::Shadow, SHADOW_KEY));
    }
    if look.outline {
        key.insert(themed::outline(
            &theme,
            ColorToken::Gold,
            STROKE_HEAVY,
            SPACE_2,
        ));
    }
}

/// Spawns a key of `kind` showing `label` and returns its entity.
///
/// The key is Bevy's headless `Button`: it sends `Activate` on a pointer click
/// and on Enter or Space, and sends nothing while it is disabled. It carries
/// `Hovered` and a `TabIndex`. Keyboard focus reaches it only when an ancestor
/// carries a `TabGroup`: the page root or an overlay's plate owns the group and
/// the key never does, so a key outside a tab group cannot take keyboard focus.
/// A disabled key stays in the tab order and shows its focus ring, but never
/// activates. A hovered or pressed key wears a gold frame, except the primary
/// key, whose gold face would hide it: that frame is ink. A pressed key moves by a visual translation, so the layout around
/// it never shifts.
pub fn key(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    kind: KeyKind,
    label: &str,
) -> Entity {
    let look = look_for(kind, KeyState::default());
    let mut key = commands.spawn((
        Key,
        kind,
        Button,
        Hovered::default(),
        TabIndex(0),
        Node {
            height: Val::Px(SIZE_KEY),
            padding: UiRect::horizontal(Val::Px(SPACE_16)),
            border: UiRect::all(Val::Px(STROKE_FRAME)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            ..Node::default()
        },
    ));
    wear(&mut key, *theme, look);
    key.with_child(text::text(
        theme,
        fonts,
        TypeStyle::Nameplate,
        look.label,
        label,
    ))
    .id()
}

/// What the state system reads from a key.
type KeyItem = (
    Entity,
    &'static KeyKind,
    &'static Hovered,
    Has<Pressed>,
    Has<InteractionDisabled>,
    &'static WornLook,
    Option<&'static Children>,
);

/// Sets every key's look from its hover, press, focus and disabled state in
/// one frame. A key is repainted only when its look changes.
#[expect(
    clippy::needless_pass_by_value,
    reason = "Bevy system parameters are taken by value"
)]
pub(super) fn apply_key_looks(
    mut commands: Commands,
    theme: Res<Theme>,
    focus: Res<InputFocus>,
    focus_visible: Res<InputFocusVisible>,
    keys: Query<KeyItem, With<Key>>,
    mut labels: Query<&mut ThemedText>,
) {
    for (entity, kind, hovered, pressed, disabled, worn, children) in &keys {
        let engagement = if disabled {
            Engagement::Disabled
        } else if pressed {
            Engagement::Pressed
        } else if hovered.get() {
            Engagement::Hovered
        } else {
            Engagement::Rest
        };
        let state = KeyState {
            engagement,
            focused: focus_visible.0 && focus.get() == Some(entity),
        };
        let look = look_for(*kind, state);
        if look == worn.0 {
            continue;
        }
        wear(&mut commands.entity(entity), *theme, look);
        for &child in children.into_iter().flatten() {
            if let Ok(mut label) = labels.get_mut(child) {
                if label.0 != look.label {
                    label.0 = look.label;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::input::keyboard::{Key, KeyCode, KeyboardInput};
    use bevy::input::{ButtonState, InputPlugin};
    use bevy::input_focus::pointer_focus::PointerFocusPlugin;
    use bevy::input_focus::tab_navigation::{TabGroup, TabIndex};
    use bevy::input_focus::{
        FocusedInput, InputDispatchPlugin, InputFocus, InputFocusPlugin, InputFocusVisible,
    };
    use bevy::picking::hover::Hovered;
    use bevy::prelude::{
        App, BackgroundColor, BorderColor, BoxShadow, Bundle, Color, Entity, InheritedVisibility,
        On, Outline, ResMut, Resource, TextColor, UiRect, Val, With,
    };
    use bevy::ui::{BackgroundGradient, InteractionDisabled, Pressed, UiTransform, Val2};
    use bevy::ui_widgets::{Activate, Button, ButtonPlugin};
    use bevy::window::{PrimaryWindow, Window};

    use crate::kit::key;
    use crate::kit::test_support;
    use crate::kit::{Key as KeyMarker, KeyKind, KitPlugin};
    use crate::theme::{
        ChromeBar, ColorToken, Theme, ThemedBackground, ThemedBorder, ThemedOutline, ThemedShadow,
        ThemedText, TypeStyle, SHADOW_KEY, SIZE_KEY, SPACE_16, SPACE_2, STROKE_FRAME, STROKE_HEAVY,
    };

    fn key_app() -> App {
        let mut app = test_support::kit_app();
        app.add_plugins((InputPlugin, KitPlugin));
        app
    }

    fn spawn_key(app: &mut App, kind: KeyKind) -> Entity {
        let entity = test_support::spawn_with(app, |commands, theme, fonts| {
            key::key(commands, theme, fonts, kind, "Close")
        });
        app.update();
        entity
    }

    fn bevel() -> ThemedBorder {
        ThemedBorder::bevel(ColorToken::Chrome1, ColorToken::Chrome3)
    }

    fn gold_frame() -> ThemedBorder {
        ThemedBorder::all(ColorToken::Gold)
    }

    fn ink_frame() -> ThemedBorder {
        ThemedBorder::all(ColorToken::Ink)
    }

    fn background_of(app: &App, key: Entity) -> Option<ColorToken> {
        app.world()
            .entity(key)
            .get::<ThemedBackground>()
            .map(|b| b.0)
    }

    fn shadow_of(app: &App, key: Entity) -> Option<ThemedShadow> {
        app.world().entity(key).get::<ThemedShadow>().copied()
    }

    fn has_bar(app: &App, key: Entity) -> bool {
        let entity = app.world().entity(key);
        entity.contains::<ChromeBar>() && entity.contains::<BackgroundGradient>()
    }

    fn border_of(app: &App, key: Entity) -> Option<ThemedBorder> {
        app.world().entity(key).get::<ThemedBorder>().copied()
    }

    /// An app with a primary window, a root (a `TabGroup`, or nothing) and two
    /// keys under it.
    /// The window exists before the first update, so tab navigation's start-up
    /// system finds it.
    fn tab_app(root: impl Bundle) -> (App, Entity, [Entity; 2]) {
        let mut app = key_app();
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let root = app.world_mut().spawn(root).id();
        let first = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            key::key(commands, theme, fonts, KeyKind::Plain, "First")
        });
        let second = test_support::spawn_with(&mut app, |commands, theme, fonts| {
            key::key(commands, theme, fonts, KeyKind::Plain, "Second")
        });
        app.world_mut()
            .entity_mut(root)
            .add_children(&[first, second]);
        // No visibility system runs in a headless app, and tab navigation skips
        // a hidden node, so mark the keys visible by hand.
        for key in [first, second] {
            app.world_mut()
                .entity_mut(key)
                .insert(InheritedVisibility::VISIBLE);
        }
        app.update();
        (app, root, [first, second])
    }

    /// Writes a key press as a window message: the real input path, from the
    /// message to the focus dispatch to the window's tab observer.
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

    fn has_ring(app: &App, key: Entity) -> bool {
        let entity = app.world().entity(key);
        entity.contains::<ThemedOutline>() && entity.contains::<Outline>()
    }

    fn set_hover(app: &mut App, key: Entity, hover: Hovered) {
        app.world_mut().entity_mut(key).insert(hover);
        app.update();
    }

    #[test]
    fn a_key_is_a_headless_button_that_can_be_hovered_and_focused() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        let entity = app.world().entity(key);
        assert!(entity.contains::<KeyMarker>());
        assert!(entity.contains::<Button>());
        assert_eq!(entity.get::<Hovered>(), Some(&Hovered(false)));
        assert!(entity.contains::<TabIndex>());
        assert_eq!(entity.get::<KeyKind>(), Some(&KeyKind::Plain));
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_plain_key_at_rest_is_a_raised_plate_with_an_ink_nameplate() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        assert_eq!(background_of(&app, key), Some(ColorToken::PlateRaised));
        assert!(!has_bar(&app, key));
        assert_eq!(border_of(&app, key), Some(bevel()));
        assert_eq!(shadow_of(&app, key).map(|s| s.offset), Some(SHADOW_KEY));
        assert_eq!(
            shadow_of(&app, key).map(|s| s.token),
            Some(ColorToken::Shadow)
        );
        assert!(!app.world().entity(key).contains::<ThemedOutline>());
        test_support::assert_text(
            app.world(),
            key,
            "CLOSE",
            TypeStyle::Nameplate,
            ColorToken::Ink,
        );
    }

    #[test]
    fn a_primary_key_at_rest_is_gold_with_a_label_on_gold() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Primary);
        assert_eq!(background_of(&app, key), Some(ColorToken::Gold));
        assert_eq!(border_of(&app, key), Some(bevel()));
        assert_eq!(shadow_of(&app, key).map(|s| s.offset), Some(SHADOW_KEY));
        test_support::assert_text(
            app.world(),
            key,
            "CLOSE",
            TypeStyle::Nameplate,
            ColorToken::OnGold,
        );
    }

    #[test]
    fn a_chrome_key_at_rest_is_a_chrome_bar_with_a_label_on_chrome() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Chrome);
        assert!(has_bar(&app, key));
        assert_eq!(
            app.world().entity(key).get::<ChromeBar>(),
            Some(&ChromeBar::new(SIZE_KEY, STROKE_FRAME))
        );
        assert_eq!(background_of(&app, key), None);
        assert_eq!(border_of(&app, key), Some(bevel()));
        assert_eq!(shadow_of(&app, key).map(|s| s.offset), Some(SHADOW_KEY));
        test_support::assert_text(
            app.world(),
            key,
            "CLOSE",
            TypeStyle::Nameplate,
            ColorToken::OnChrome,
        );
    }

    #[test]
    fn every_kind_has_the_same_height_and_frame_width_so_a_row_aligns() {
        let mut app = key_app();
        for kind in [KeyKind::Plain, KeyKind::Primary, KeyKind::Chrome] {
            let key = spawn_key(&mut app, kind);
            let node = test_support::node_of(app.world(), key);
            assert_eq!(node.height, Val::Px(SIZE_KEY), "{kind:?}");
            assert_eq!(node.border, UiRect::all(Val::Px(STROKE_FRAME)), "{kind:?}");
            assert_eq!(node.padding.left, Val::Px(SPACE_16), "{kind:?}");
        }
    }

    #[test]
    fn hover_draws_a_gold_frame_and_changes_nothing_else() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        let rest_node = test_support::node_of(app.world(), key);
        set_hover(&mut app, key, Hovered(true));
        assert_eq!(border_of(&app, key), Some(gold_frame()));
        assert_eq!(background_of(&app, key), Some(ColorToken::PlateRaised));
        assert_eq!(shadow_of(&app, key).map(|s| s.offset), Some(SHADOW_KEY));
        assert!(!app.world().entity(key).contains::<ThemedOutline>());
        test_support::assert_text(
            app.world(),
            key,
            "CLOSE",
            TypeStyle::Nameplate,
            ColorToken::Ink,
        );
        assert_eq!(test_support::node_of(app.world(), key), rest_node);
        set_hover(&mut app, key, Hovered(false));
        assert_eq!(border_of(&app, key), Some(bevel()));
    }

    #[test]
    fn hover_gives_the_gold_key_an_ink_frame_and_the_other_kinds_a_gold_one() {
        let mut app = key_app();
        for (kind, frame) in [
            (KeyKind::Primary, ink_frame()),
            (KeyKind::Plain, gold_frame()),
            (KeyKind::Chrome, gold_frame()),
        ] {
            let key = spawn_key(&mut app, kind);
            set_hover(&mut app, key, Hovered(true));
            assert_eq!(border_of(&app, key), Some(frame), "{kind:?}");
            set_hover(&mut app, key, Hovered(false));
            assert_eq!(border_of(&app, key), Some(bevel()), "{kind:?}");
        }
    }

    #[test]
    fn the_painted_ink_frame_of_a_hovered_gold_key_is_the_themes_ink_in_both_themes() {
        for theme in [Theme::play(), Theme::observer()] {
            let mut app = key_app();
            *app.world_mut().resource_mut::<Theme>() = theme;
            let key = spawn_key(&mut app, KeyKind::Primary);
            set_hover(&mut app, key, Hovered(true));
            let ink = theme.color(ColorToken::Ink);
            let painted = app.world().entity(key).get::<BorderColor>().copied();
            assert_eq!(painted.map(|b| b.top), Some(ink));
            assert_eq!(painted.map(|b| b.right), Some(ink));
            assert_eq!(painted.map(|b| b.bottom), Some(ink));
            assert_eq!(painted.map(|b| b.left), Some(ink));
        }
    }

    #[test]
    fn the_painted_border_follows_the_themed_border() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        set_hover(&mut app, key, Hovered(true));
        let gold = app.world().resource::<Theme>().color(ColorToken::Gold);
        let painted = app.world().entity(key).get::<BorderColor>().copied();
        assert_eq!(painted.map(|b| b.top), Some(gold));
        assert_eq!(painted.map(|b| b.bottom), Some(gold));
    }

    #[test]
    fn pressed_has_the_hover_frame_no_shadow_and_sits_down_and_right() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Primary);
        let rest_node = test_support::node_of(app.world(), key);
        app.world_mut().entity_mut(key).insert(Pressed);
        app.update();
        assert_eq!(border_of(&app, key), Some(ink_frame()));
        assert_eq!(shadow_of(&app, key), None);
        assert!(!app.world().entity(key).contains::<BoxShadow>());
        assert_eq!(background_of(&app, key), Some(ColorToken::Gold));
        assert_eq!(
            app.world()
                .entity(key)
                .get::<UiTransform>()
                .map(|t| t.translation),
            Some(Val2::px(SPACE_2, SPACE_2))
        );
        assert_eq!(test_support::node_of(app.world(), key), rest_node);
        app.world_mut().entity_mut(key).remove::<Pressed>();
        app.update();
        assert_eq!(border_of(&app, key), Some(bevel()));
        assert_eq!(shadow_of(&app, key).map(|s| s.offset), Some(SHADOW_KEY));
        assert_eq!(
            app.world()
                .entity(key)
                .get::<UiTransform>()
                .map(|t| t.translation),
            Some(Val2::ZERO)
        );
    }

    #[test]
    fn focus_adds_a_gold_outline_outside_the_key() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        app.world_mut()
            .insert_resource(InputFocus::from_entity(key));
        app.world_mut().insert_resource(InputFocusVisible(true));
        app.update();
        assert_eq!(
            app.world().entity(key).get::<ThemedOutline>(),
            Some(&ThemedOutline(ColorToken::Gold))
        );
        let outline = app.world().entity(key).get::<Outline>();
        assert_eq!(outline.map(|o| o.width), Some(Val::Px(STROKE_HEAVY)));
        assert_eq!(outline.map(|o| o.offset), Some(Val::Px(SPACE_2)));
        assert_eq!(border_of(&app, key), Some(bevel()));
        assert_eq!(shadow_of(&app, key).map(|s| s.offset), Some(SHADOW_KEY));
        app.world_mut().insert_resource(InputFocus::default());
        app.update();
        assert!(!app.world().entity(key).contains::<Outline>());
        assert!(!app.world().entity(key).contains::<ThemedOutline>());
    }

    #[test]
    fn focus_on_another_entity_or_hidden_focus_draws_no_outline() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        let other = spawn_key(&mut app, KeyKind::Plain);
        app.world_mut()
            .insert_resource(InputFocus::from_entity(other));
        app.world_mut().insert_resource(InputFocusVisible(true));
        app.update();
        assert!(!app.world().entity(key).contains::<ThemedOutline>());
        assert!(app.world().entity(other).contains::<ThemedOutline>());
        app.world_mut()
            .insert_resource(InputFocus::from_entity(key));
        app.world_mut().insert_resource(InputFocusVisible(false));
        app.update();
        assert!(!app.world().entity(key).contains::<ThemedOutline>());
    }

    /// The label's themed token and its painted colour.
    fn label_of(app: &App, key: Entity) -> (Option<ColorToken>, Option<Color>) {
        let world = app.world();
        let label = test_support::descendants(world, key)
            .into_iter()
            .find(|e| world.entity(*e).contains::<ThemedText>());
        let entity = label.map(|e| world.entity(e));
        (
            entity.and_then(|e| e.get::<ThemedText>().map(|t| t.0)),
            entity.and_then(|e| e.get::<TextColor>().map(|c| c.0)),
        )
    }

    #[test]
    fn tab_moves_focus_to_the_first_key_then_the_second_and_paints_the_ring() {
        let (mut app, _, [first, second]) = tab_app(TabGroup::new(0));
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(first));
        assert!(app.world().resource::<InputFocusVisible>().0);
        assert!(has_ring(&app, first));
        assert!(!has_ring(&app, second));
        let gold = app.world().resource::<Theme>().color(ColorToken::Gold);
        assert_eq!(
            app.world().entity(first).get::<Outline>().map(|o| o.color),
            Some(gold)
        );
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(second));
        assert!(has_ring(&app, second));
        assert!(!has_ring(&app, first));
    }

    #[test]
    fn a_key_outside_a_tab_group_takes_no_keyboard_focus() {
        let (mut app, _, [first, second]) = tab_app(());
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        app.update();
        let focus = app.world().resource::<InputFocus>().get();
        assert_ne!(focus, Some(first));
        assert_ne!(focus, Some(second));
        assert!(!app.world().resource::<InputFocusVisible>().0);
        assert!(!has_ring(&app, first));
        assert!(!has_ring(&app, second));
    }

    #[test]
    fn one_update_after_a_state_change_paints_the_new_label_colour() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        let theme = *app.world().resource::<Theme>();
        let (rest_token, _) = label_of(&app, key);
        app.world_mut().entity_mut(key).insert(InteractionDisabled);
        app.update();
        let (token, painted) = label_of(&app, key);
        assert_ne!(token, rest_token);
        assert_eq!(painted, token.map(|t| theme.color(t)));
        app.world_mut()
            .entity_mut(key)
            .remove::<InteractionDisabled>();
        app.update();
        let (token, painted) = label_of(&app, key);
        assert_eq!(token, rest_token);
        assert_eq!(painted, token.map(|t| theme.color(t)));
    }

    #[test]
    fn a_disabled_key_is_a_field_with_a_dim_frame_faint_label_and_no_shadow() {
        let mut app = key_app();
        for kind in [KeyKind::Plain, KeyKind::Primary, KeyKind::Chrome] {
            let key = spawn_key(&mut app, kind);
            app.world_mut().entity_mut(key).insert(InteractionDisabled);
            app.update();
            assert_eq!(
                background_of(&app, key),
                Some(ColorToken::Field),
                "{kind:?}"
            );
            assert!(!has_bar(&app, key), "{kind:?}");
            assert_eq!(
                border_of(&app, key),
                Some(ThemedBorder::all(ColorToken::Chrome4)),
                "{kind:?}"
            );
            assert_eq!(shadow_of(&app, key), None, "{kind:?}");
            test_support::assert_text(
                app.world(),
                key,
                "CLOSE",
                TypeStyle::Nameplate,
                ColorToken::InkFaint,
            );
            app.world_mut()
                .entity_mut(key)
                .remove::<InteractionDisabled>();
            app.update();
            assert_eq!(border_of(&app, key), Some(bevel()), "{kind:?}");
            assert_eq!(shadow_of(&app, key).map(|s| s.offset), Some(SHADOW_KEY));
        }
    }

    #[test]
    fn a_disabled_key_ignores_hover_and_press_but_shows_keyboard_focus() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Chrome);
        app.world_mut()
            .entity_mut(key)
            .insert((InteractionDisabled, Pressed, Hovered(true)));
        app.world_mut()
            .insert_resource(InputFocus::from_entity(key));
        app.world_mut().insert_resource(InputFocusVisible(true));
        app.update();
        assert_eq!(
            border_of(&app, key),
            Some(ThemedBorder::all(ColorToken::Chrome4))
        );
        assert!(has_ring(&app, key));
        assert_eq!(
            app.world()
                .entity(key)
                .get::<UiTransform>()
                .map(|t| t.translation),
            Some(Val2::ZERO)
        );
        app.world_mut().insert_resource(InputFocus::default());
        app.update();
        assert!(!has_ring(&app, key));
    }

    #[test]
    fn a_disabled_key_stays_in_the_tab_order_and_shows_the_ring_when_tab_lands_on_it() {
        let (mut app, _, [first, second]) = tab_app(TabGroup::new(0));
        app.world_mut()
            .entity_mut(first)
            .insert(InteractionDisabled);
        press_key(&mut app, KeyCode::Tab, Key::Tab);
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(first));
        assert!(has_ring(&app, first));
        assert_eq!(
            border_of(&app, first),
            Some(ThemedBorder::all(ColorToken::Chrome4))
        );
        assert!(!has_ring(&app, second));
    }

    #[test]
    fn a_theme_switch_while_hovered_paints_the_hovered_look_in_the_new_palette() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        set_hover(&mut app, key, Hovered(true));
        *app.world_mut().resource_mut::<Theme>() = Theme::observer();
        app.update();
        let observer = Theme::observer();
        assert_eq!(border_of(&app, key), Some(gold_frame()));
        let painted = app.world().entity(key).get::<BorderColor>().copied();
        assert_eq!(
            painted.map(|b| b.top),
            Some(observer.color(ColorToken::Gold))
        );
        assert_eq!(
            painted.map(|b| b.left),
            Some(observer.color(ColorToken::Gold))
        );
        assert_eq!(
            app.world()
                .entity(key)
                .get::<BackgroundColor>()
                .map(|c| c.0),
            Some(observer.color(ColorToken::PlateRaised))
        );
        let (token, label) = label_of(&app, key);
        assert_eq!(token, Some(ColorToken::Ink));
        assert_eq!(label, Some(observer.color(ColorToken::Ink)));
    }

    #[derive(Resource, Default)]
    struct Activations(Vec<Entity>);

    #[expect(
        clippy::needless_pass_by_value,
        reason = "Bevy observer parameters are taken by value"
    )]
    fn record(activate: On<Activate>, mut seen: ResMut<Activations>) {
        seen.0.push(activate.entity);
    }

    fn press_enter(app: &mut App, key: Entity) {
        let window = app.world_mut().spawn(Window::default()).id();
        let input = KeyboardInput {
            key_code: KeyCode::Enter,
            logical_key: Key::Enter,
            state: ButtonState::Pressed,
            text: None,
            repeat: false,
            window,
        };
        app.world_mut()
            .trigger(FocusedInput::new(key, input, window));
        app.update();
    }

    fn observed_app() -> App {
        let mut app = key_app();
        app.init_resource::<Activations>();
        app.add_observer(record);
        app
    }

    #[test]
    fn enter_on_a_focused_enabled_key_activates_it() {
        let mut app = observed_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        press_enter(&mut app, key);
        assert_eq!(app.world().resource::<Activations>().0, vec![key]);
    }

    #[test]
    fn enter_on_a_disabled_key_sends_no_activate() {
        let mut app = observed_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        app.world_mut().entity_mut(key).insert(InteractionDisabled);
        app.update();
        press_enter(&mut app, key);
        assert_eq!(app.world().resource::<Activations>().0.len(), 0);
    }

    #[test]
    fn a_triggered_activate_reaches_an_observer_on_the_key() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Primary);
        app.init_resource::<Activations>();
        app.world_mut().entity_mut(key).observe(
            |activate: On<Activate>, mut seen: ResMut<Activations>| {
                seen.0.push(activate.entity);
            },
        );
        app.world_mut().trigger(Activate { entity: key });
        assert_eq!(app.world().resource::<Activations>().0, vec![key]);
    }

    #[test]
    fn the_plugin_works_when_the_widget_plugins_are_already_added() {
        let mut app = test_support::kit_app();
        app.add_plugins((
            InputPlugin,
            InputFocusPlugin,
            InputDispatchPlugin,
            PointerFocusPlugin,
            ButtonPlugin,
            KitPlugin,
        ));
        let key = spawn_key(&mut app, KeyKind::Plain);
        assert!(app.world().entity(key).contains::<KeyMarker>());
    }

    #[test]
    fn the_plugin_can_be_added_after_the_focus_plugins() {
        let mut app = test_support::kit_app();
        app.add_plugins((
            InputPlugin,
            InputFocusPlugin,
            InputDispatchPlugin,
            KitPlugin,
        ));
        let _ = spawn_key(&mut app, KeyKind::Plain);
    }
}
