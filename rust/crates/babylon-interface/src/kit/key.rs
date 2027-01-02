//! The key.

use bevy::ecs::system::SystemParam;
use bevy::input_focus::tab_navigation::TabIndex;
use bevy::input_focus::{InputFocus, InputFocusVisible};
use bevy::picking::hover::Hovered;
use bevy::picking::Pickable;
use bevy::prelude::{
    AlignItems, Commands, Component, Entity, EntityCommands, Has, JustifyContent, Node, Outline,
    Query, Res, UiRect, Val, Visibility, With,
};
use bevy::ui::{FocusPolicy, InteractionDisabled, Pressed, UiTransform, Val2};
use bevy::ui_widgets::Button;

use super::cut_part;
use crate::theme::{
    cut_images, text, themed, ColorToken, CutFace, CutFrameSpec, InterfaceFonts, Theme,
    ThemedCutFrame, ThemedOutline, ThemedText, TypeStyle, CUT_SM, SHADOW_KEY, SIZE_KEY, SPACE_16,
    SPACE_2, STROKE_FRAME, STROKE_HEAVY,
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

/// Everything about a key's look that its state changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    frame: CutFrameSpec,
    label: ColorToken,
    shadow: bool,
    outline: bool,
    pushed: bool,
}

/// The look a key currently wears. The state system compares against it so a
/// key is repainted only when its look changes.
#[derive(Clone, Copy, Component, Debug, PartialEq, Eq)]
pub(super) struct WornLook(Look);

/// The entities a key's look system changes, kept on the key's root.
#[derive(Clone, Copy, Component, Debug)]
pub(super) struct KeyParts {
    /// The cut shadow behind the frame: hidden while the key is pressed or disabled.
    shadow: Entity,
    /// The node that carries the cut frame and holds the label.
    frame: Entity,
    /// The label.
    label: Entity,
}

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
    let frame = |first, second, face| CutFrameSpec::new(CUT_SM, STROKE_FRAME, first, second, face);
    if state.engagement == Engagement::Disabled {
        return Look {
            frame: frame(
                ColorToken::Chrome4,
                ColorToken::Chrome4,
                CutFace::Fill(ColorToken::Field),
            ),
            label: ColorToken::InkFaint,
            shadow: false,
            outline: state.focused,
            pushed: false,
        };
    }
    let (face, label) = match kind {
        KeyKind::Plain => (CutFace::Fill(ColorToken::PlateRaised), ColorToken::Ink),
        KeyKind::Primary => (CutFace::Fill(ColorToken::Gold), ColorToken::OnGold),
        KeyKind::Chrome => (CutFace::Chrome, ColorToken::OnChrome),
    };
    let pressed = state.engagement == Engagement::Pressed;
    let framed = pressed || state.engagement == Engagement::Hovered;
    // A gold frame would vanish into the gold face, so the primary key frames in ink.
    let engaged = if kind == KeyKind::Primary {
        ColorToken::Ink
    } else {
        ColorToken::Gold
    };
    let (first, second) = if framed {
        (engaged, engaged)
    } else {
        (ColorToken::Chrome1, ColorToken::Chrome3)
    };
    Look {
        frame: frame(first, second, face),
        label,
        shadow: !pressed,
        outline: state.focused,
        pushed: pressed,
    }
}

/// Replaces the focus ring and the pressed move of a key with those of `look`. A page may lay itself anew in the same
/// frame, so the key can be gone by the time that they come.
fn wear_ring_and_move(key: &mut EntityCommands, theme: Theme, look: Look) {
    key.try_remove::<(ThemedOutline, Outline)>();
    key.try_insert((
        WornLook(look),
        UiTransform::from_translation(if look.pushed {
            Val2::px(SPACE_2, SPACE_2)
        } else {
            Val2::ZERO
        }),
    ));
    if look.outline {
        key.try_insert(themed::outline(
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
/// activates.
///
/// The returned entity is the root: it lays out the key, `SIZE_KEY` high, and
/// has no paint of its own. Its children are the cut shadow, then the frame
/// node that carries the cut frame and the label. The pointer ignores both
/// children and the label, so the root takes every hover and press over the
/// whole key. The shadow shows at rest and while hovered; it is hidden while the
/// key is pressed or disabled. A hovered or pressed key wears a gold frame,
/// except the primary key, whose gold face would hide it: that frame is ink. A
/// pressed key moves by a visual translation, so the layout around it never
/// shifts.
pub fn key(
    commands: &mut Commands,
    theme: &Theme,
    fonts: &InterfaceFonts,
    kind: KeyKind,
    label: &str,
) -> Entity {
    let look = look_for(kind, KeyState::default());
    let shadow = cut_part::spawn_shadow(commands, CUT_SM, SHADOW_KEY);
    let label_entity = commands
        .spawn((
            text::text(theme, fonts, TypeStyle::Nameplate, look.label, label),
            Pickable::IGNORE,
            FocusPolicy::Pass,
        ))
        .id();
    let frame = commands
        .spawn((
            Node {
                flex_grow: 1.0,
                padding: UiRect::horizontal(Val::Px(SPACE_16)),
                border: UiRect::all(Val::Px(STROKE_FRAME)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..Node::default()
            },
            cut_images::frame(look.frame),
            Pickable::IGNORE,
            FocusPolicy::Pass,
        ))
        .add_child(label_entity)
        .id();
    let mut root = commands.spawn((
        Key,
        kind,
        Button,
        Hovered::default(),
        TabIndex(0),
        KeyParts {
            shadow,
            frame,
            label: label_entity,
        },
        Node {
            height: Val::Px(SIZE_KEY),
            ..Node::default()
        },
    ));
    wear_ring_and_move(&mut root, *theme, look);
    root.add_children(&[shadow, frame]).id()
}

/// What the state system reads from a key.
type KeyItem = (
    Entity,
    &'static KeyKind,
    &'static Hovered,
    Has<Pressed>,
    Has<InteractionDisabled>,
    &'static WornLook,
    &'static KeyParts,
);

/// What the look system changes on a key's parts.
#[derive(SystemParam)]
pub(super) struct KeyPaint<'w, 's> {
    frames: Query<'w, 's, &'static mut ThemedCutFrame>,
    shadows: Query<'w, 's, &'static mut Visibility>,
    labels: Query<'w, 's, &'static mut ThemedText>,
}

/// Sets every key's look from its hover, press, focus and disabled state in
/// one frame. A key is repainted only when its look changes.
///
/// # Panics
///
/// Panics when a key lost its frame, shadow or label entity: they live as long
/// as the root, so a caller despawned one of them by hand.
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
    mut paint: KeyPaint,
) {
    for (entity, kind, hovered, pressed, disabled, worn, parts) in &keys {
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
        wear_ring_and_move(&mut commands.entity(entity), *theme, look);
        let mut frame = paint
            .frames
            .get_mut(parts.frame)
            .expect("a key's frame lives as long as its root");
        if frame.0 != look.frame {
            frame.0 = look.frame;
        }
        let mut shadow = paint
            .shadows
            .get_mut(parts.shadow)
            .expect("a key's shadow lives as long as its root");
        let shown = if look.shadow {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        };
        if *shadow != shown {
            *shadow = shown;
        }
        let mut label = paint
            .labels
            .get_mut(parts.label)
            .expect("a key's label lives as long as its root");
        if label.0 != look.label {
            label.0 = look.label;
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
    use bevy::picking::Pickable;
    use bevy::prelude::{
        App, Assets, Bundle, Children, Color, Entity, Image, ImageNode, InheritedVisibility, Node,
        On, Outline, PositionType, ResMut, Resource, TextColor, UiRect, Val, Visibility, With,
    };
    use bevy::ui::{InteractionDisabled, Pressed, UiTransform, Val2};
    use bevy::ui_widgets::{Activate, Button, ButtonPlugin};
    use bevy::window::{PrimaryWindow, Window};

    use crate::kit::key;
    use crate::kit::test_support;
    use crate::kit::{Key as KeyMarker, KeyKind, KitPlugin};
    use crate::theme::{
        ColorToken, CutFace, CutFrameSpec, CutShadowSpec, Theme, ThemedCutFrame, ThemedCutShadow,
        ThemedOutline, ThemedText, TypeStyle, CUT_SM, SHADOW_KEY, SIZE_KEY, SPACE_16, SPACE_2,
        STROKE_FRAME, STROKE_HEAVY,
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

    /// A key's cut frame: `CUT_SM`, `STROKE_FRAME`, the given colours and face.
    fn frame(first: ColorToken, second: ColorToken, face: CutFace) -> CutFrameSpec {
        CutFrameSpec::new(CUT_SM, STROKE_FRAME, first, second, face)
    }

    /// The face of a key of `kind` at rest, hovered or pressed.
    fn face_of_kind(kind: KeyKind) -> CutFace {
        match kind {
            KeyKind::Plain => CutFace::Fill(ColorToken::PlateRaised),
            KeyKind::Primary => CutFace::Fill(ColorToken::Gold),
            KeyKind::Chrome => CutFace::Chrome,
        }
    }

    fn rest_frame(kind: KeyKind) -> CutFrameSpec {
        frame(ColorToken::Chrome1, ColorToken::Chrome3, face_of_kind(kind))
    }

    fn engaged_frame(kind: KeyKind) -> CutFrameSpec {
        let colour = if kind == KeyKind::Primary {
            ColorToken::Ink
        } else {
            ColorToken::Gold
        };
        frame(colour, colour, face_of_kind(kind))
    }

    fn disabled_frame() -> CutFrameSpec {
        frame(
            ColorToken::Chrome4,
            ColorToken::Chrome4,
            CutFace::Fill(ColorToken::Field),
        )
    }

    /// The key's two children: the shadow, then the frame node.
    fn shadow_and_frame(app: &App, key: Entity) -> (Entity, Entity) {
        let children = app
            .world()
            .entity(key)
            .get::<Children>()
            .expect("a key holds its shadow and its frame");
        assert_eq!(children.len(), 2, "a key holds the shadow, then the frame");
        (children[0], children[1])
    }

    fn frame_entity(app: &App, key: Entity) -> Entity {
        shadow_and_frame(app, key).1
    }

    fn frame_of(app: &App, key: Entity) -> Option<CutFrameSpec> {
        app.world()
            .entity(frame_entity(app, key))
            .get::<ThemedCutFrame>()
            .map(|themed| themed.0)
    }

    fn shadow_shown(app: &App, key: Entity) -> bool {
        let shadow = app.world().entity(shadow_and_frame(app, key).0);
        assert!(shadow.contains::<ThemedCutShadow>());
        shadow.get::<Visibility>() != Some(&Visibility::Hidden)
    }

    /// The pixel `(x, y)` of the image the key's frame node shows.
    fn frame_pixel(app: &App, key: Entity, x: usize, y: usize) -> [u8; 4] {
        let node = app
            .world()
            .entity(frame_entity(app, key))
            .get::<ImageNode>()
            .expect("the frame node has an image node");
        let image = app
            .world()
            .resource::<Assets<Image>>()
            .get(&node.image)
            .expect("the frame image is painted");
        let width = image.width() as usize;
        let data = image.data.as_ref().expect("the frame image has pixels");
        let at = (y * width + x) * 4;
        [data[at], data[at + 1], data[at + 2], data[at + 3]]
    }

    /// The top-edge pixel of a frame image, in the middle of the stretch band.
    fn top_edge(app: &App, key: Entity) -> [u8; 4] {
        frame_pixel(app, key, 10, 0)
    }

    /// A pixel inside the face of a frame image.
    fn face_pixel(app: &App, key: Entity) -> [u8; 4] {
        frame_pixel(app, key, 10, 10)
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
        test_support::assert_no_paint_of_its_own(app.world(), key);
        test_support::assert_every_node_square(&mut app);
    }

    #[test]
    fn a_key_is_a_shadow_then_a_frame_holding_the_label_and_the_pointer_sees_only_the_root() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        let (shadow, frame_node) = shadow_and_frame(&app, key);
        let world = app.world();
        let shadow = world.entity(shadow);
        assert_eq!(
            shadow.get::<ThemedCutShadow>(),
            Some(&ThemedCutShadow(CutShadowSpec::new(CUT_SM)))
        );
        let node = shadow.get::<Node>().expect("a shadow node");
        assert_eq!(node.position_type, PositionType::Absolute);
        assert_eq!(node.left, Val::Px(SHADOW_KEY));
        assert_eq!(node.top, Val::Px(SHADOW_KEY));
        assert_eq!(node.width, Val::Percent(100.0));
        assert_eq!(node.height, Val::Percent(100.0));
        assert_eq!(shadow.get::<Pickable>(), Some(&Pickable::IGNORE));
        let frame_entity = world.entity(frame_node);
        assert_eq!(frame_entity.get::<Pickable>(), Some(&Pickable::IGNORE));
        let label = test_support::descendants(world, frame_node)
            .into_iter()
            .find(|e| world.entity(*e).contains::<ThemedText>())
            .expect("the label is inside the frame node");
        assert_eq!(
            world.entity(label).get::<Pickable>(),
            Some(&Pickable::IGNORE)
        );
        assert_eq!(
            test_support::node_of(world, frame_node).border,
            UiRect::all(Val::Px(STROKE_FRAME))
        );
    }

    #[test]
    fn a_plain_key_at_rest_is_a_raised_plate_with_an_ink_nameplate() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        assert_eq!(frame_of(&app, key), Some(rest_frame(KeyKind::Plain)));
        assert!(shadow_shown(&app, key));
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
        assert_eq!(frame_of(&app, key), Some(rest_frame(KeyKind::Primary)));
        assert!(shadow_shown(&app, key));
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
        assert_eq!(frame_of(&app, key), Some(rest_frame(KeyKind::Chrome)));
        assert!(shadow_shown(&app, key));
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
            let inner = test_support::node_of(app.world(), frame_entity(&app, key));
            assert_eq!(inner.border, UiRect::all(Val::Px(STROKE_FRAME)), "{kind:?}");
            assert_eq!(inner.padding.left, Val::Px(SPACE_16), "{kind:?}");
        }
    }
    #[test]
    fn hover_draws_a_gold_frame_and_changes_nothing_else() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        let rest_node = test_support::node_of(app.world(), key);
        set_hover(&mut app, key, Hovered(true));
        assert_eq!(frame_of(&app, key), Some(engaged_frame(KeyKind::Plain)));
        assert!(shadow_shown(&app, key));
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
        assert_eq!(frame_of(&app, key), Some(rest_frame(KeyKind::Plain)));
    }
    #[test]
    fn hover_gives_the_gold_key_an_ink_frame_and_the_other_kinds_a_gold_one() {
        let mut app = key_app();
        for kind in [KeyKind::Primary, KeyKind::Plain, KeyKind::Chrome] {
            let key = spawn_key(&mut app, kind);
            set_hover(&mut app, key, Hovered(true));
            assert_eq!(frame_of(&app, key), Some(engaged_frame(kind)), "{kind:?}");
            set_hover(&mut app, key, Hovered(false));
            assert_eq!(frame_of(&app, key), Some(rest_frame(kind)), "{kind:?}");
        }
    }
    #[test]
    fn the_painted_ink_frame_of_a_hovered_gold_key_is_the_themes_ink_in_both_themes() {
        for theme in [Theme::play(), Theme::observer()] {
            let mut app = key_app();
            *app.world_mut().resource_mut::<Theme>() = theme;
            let key = spawn_key(&mut app, KeyKind::Primary);
            set_hover(&mut app, key, Hovered(true));
            let ink = ColorToken::Ink.rgba(theme.id());
            assert_eq!(top_edge(&app, key), ink);
            assert_eq!(face_pixel(&app, key), ColorToken::Gold.rgba(theme.id()));
        }
    }
    #[test]
    fn one_update_after_hover_paints_the_new_frame_image() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Plain);
        let id = app.world().resource::<Theme>().id();
        assert_eq!(top_edge(&app, key), ColorToken::Chrome1.rgba(id));
        set_hover(&mut app, key, Hovered(true));
        assert_eq!(top_edge(&app, key), ColorToken::Gold.rgba(id));
        assert_eq!(face_pixel(&app, key), ColorToken::PlateRaised.rgba(id));
        set_hover(&mut app, key, Hovered(false));
        assert_eq!(top_edge(&app, key), ColorToken::Chrome1.rgba(id));
    }
    #[test]
    fn pressed_has_the_hover_frame_no_shadow_and_sits_down_and_right() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Primary);
        let rest_node = test_support::node_of(app.world(), key);
        app.world_mut().entity_mut(key).insert(Pressed);
        app.update();
        assert_eq!(frame_of(&app, key), Some(engaged_frame(KeyKind::Primary)));
        assert!(!shadow_shown(&app, key));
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
        assert_eq!(frame_of(&app, key), Some(rest_frame(KeyKind::Primary)));
        assert!(shadow_shown(&app, key));
        assert_eq!(
            app.world()
                .entity(key)
                .get::<UiTransform>()
                .map(|t| t.translation),
            Some(Val2::ZERO)
        );
    }

    #[test]
    fn a_pressed_key_of_every_kind_has_the_engaged_frame_and_no_shadow() {
        let mut app = key_app();
        for kind in [KeyKind::Plain, KeyKind::Primary, KeyKind::Chrome] {
            let key = spawn_key(&mut app, kind);
            app.world_mut().entity_mut(key).insert(Pressed);
            app.update();
            assert_eq!(frame_of(&app, key), Some(engaged_frame(kind)), "{kind:?}");
            assert!(!shadow_shown(&app, key), "{kind:?}");
        }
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
        assert_eq!(frame_of(&app, key), Some(rest_frame(KeyKind::Plain)));
        assert!(shadow_shown(&app, key));
        app.world_mut().insert_resource(InputFocus::default());
        app.update();
        assert!(!app.world().entity(key).contains::<Outline>());
        assert!(!app.world().entity(key).contains::<ThemedOutline>());
    }

    #[test]
    fn a_focused_and_hovered_primary_key_shows_the_ink_frame_and_the_gold_ring_together() {
        let mut app = key_app();
        let key = spawn_key(&mut app, KeyKind::Primary);
        app.world_mut()
            .insert_resource(InputFocus::from_entity(key));
        app.world_mut().insert_resource(InputFocusVisible(true));
        set_hover(&mut app, key, Hovered(true));
        assert_eq!(frame_of(&app, key), Some(engaged_frame(KeyKind::Primary)));
        let id = app.world().resource::<Theme>().id();
        assert_eq!(top_edge(&app, key), ColorToken::Ink.rgba(id));
        assert_eq!(
            app.world().entity(key).get::<ThemedOutline>(),
            Some(&ThemedOutline(ColorToken::Gold))
        );
        let gold = app.world().resource::<Theme>().color(ColorToken::Gold);
        let ring = app.world().entity(key).get::<Outline>();
        assert_eq!(ring.map(|o| o.color), Some(gold));
        assert_eq!(ring.map(|o| o.width), Some(Val::Px(STROKE_HEAVY)));
        assert_eq!(ring.map(|o| o.offset), Some(Val::Px(SPACE_2)));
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
            assert_eq!(frame_of(&app, key), Some(disabled_frame()), "{kind:?}");
            assert!(!shadow_shown(&app, key), "{kind:?}");
            let id = app.world().resource::<Theme>().id();
            assert_eq!(
                top_edge(&app, key),
                ColorToken::Chrome4.rgba(id),
                "{kind:?}"
            );
            assert_eq!(
                face_pixel(&app, key),
                ColorToken::Field.rgba(id),
                "{kind:?}"
            );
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
            assert_eq!(frame_of(&app, key), Some(rest_frame(kind)), "{kind:?}");
            assert!(shadow_shown(&app, key), "{kind:?}");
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
        assert_eq!(frame_of(&app, key), Some(disabled_frame()));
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
        assert_eq!(frame_of(&app, first), Some(disabled_frame()));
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
        assert_eq!(frame_of(&app, key), Some(engaged_frame(KeyKind::Plain)));
        assert_eq!(top_edge(&app, key), ColorToken::Gold.rgba(observer.id()));
        assert_eq!(
            face_pixel(&app, key),
            ColorToken::PlateRaised.rgba(observer.id())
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
