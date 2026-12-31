//! The hand on a scene's camera, and the part of the window the camera draws to (ADR576).
//!
//! Every scene that turns takes its pose from here: right-drag turns, middle-drag pans, the
//! wheel and the equals and minus keys zoom, W, A, S and D turn, and Home asks for the pose
//! the scene opens in. A scene says when its camera may move and how far. Over a panel that scrolls, the wheel is
//! the panel's.

use bevy::camera::Viewport;
use bevy::ecs::change_detection::Mut;
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::rig::{self, OrbitRig, PointerDrag, PointerGesture};
use crate::navigation::{Navigation, Workspace};
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_ui::ObserverViewport;

/// The longest step the held keys take, in seconds: a slow frame doesn't throw the camera.
const LONGEST_STEP: f32 = 0.1;

/// The hand on the camera of a workspace: the pointer over its scene, and the keys.
#[derive(SystemParam)]
pub(crate) struct Hand<'w, 's> {
    position: Navigation<'w>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    viewport: Res<'w, ObserverViewport>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    panels: Query<'w, 's, ScrollingPanel, With<ScrollPosition>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    claim: Option<Res<'w, ObserverKeyboardClaim>>,
    time: Res<'w, Time>,
}

/// What tells whether the wheel moves a panel.
type ScrollingPanel = (
    &'static Node,
    &'static ComputedNode,
    &'static UiGlobalTransform,
    &'static InheritedVisibility,
);

impl Hand<'_, '_> {
    /// Whether the camera of this workspace may move: it is on screen, and nothing lies over it.
    pub(crate) fn holds(&self, workspace: Workspace) -> bool {
        self.position.workspace() == Some(workspace) && self.position.world_clear()
    }

    /// Whether the player asks for the pose the scene opens in.
    pub(crate) fn asks_home(&self) -> bool {
        self.has_keys() && self.keys.just_pressed(KeyCode::Home)
    }

    /// The rig after what the keys and the pointer do in this frame. One that nothing moves
    /// comes back as it is, so the owner can write it only when it moved.
    #[must_use]
    pub(crate) fn moved(&self, mut rig: OrbitRig) -> OrbitRig {
        if self.has_keys() {
            rig = rig.with_keys(&self.keys, self.time.delta_secs().min(LONGEST_STEP));
        }
        if let Some(gesture) = self.gesture() {
            rig = rig.with_pointer(gesture);
        }
        rig
    }

    /// Whether the keys are the scene's, and not a button's or a text field's.
    fn has_keys(&self) -> bool {
        !self
            .claim
            .as_ref()
            .is_some_and(|claim| claim.blocks_world_shortcuts())
    }

    /// What the pointer asks of the camera; `None` while it is outside the scene.
    fn gesture(&self) -> Option<PointerGesture> {
        let window = self.windows.single().ok()?;
        let cursor = window.cursor_position()?;
        let wheel = if self.is_over_a_panel(cursor * window.scale_factor()) {
            0.0
        } else {
            rig::wheel_zoom(&self.scroll)
        };
        self.viewport.0?.contains(cursor).then(|| PointerGesture {
            drag: PointerDrag {
                turns: self.mouse.pressed(MouseButton::Right),
                pans: self.mouse.pressed(MouseButton::Middle),
            },
            motion: self.motion.delta,
            wheel,
        })
    }

    /// Whether a panel lies under `point` that has more to it than it shows.
    fn is_over_a_panel(&self, point: Vec2) -> bool {
        self.panels.iter().any(|(node, computed, place, seen)| {
            node.overflow.y == OverflowAxis::Scroll
                && seen.get()
                && computed.content_size().y > computed.size().y
                && computed.contains_point(*place, point)
        })
    }
}

/// What the hand reads. Every plugin with a camera of its own calls this.
pub(crate) fn install(app: &mut App) {
    app.init_resource::<ObserverViewport>()
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .init_resource::<AccumulatedMouseMotion>()
        .init_resource::<AccumulatedMouseScroll>();
}

/// Has the camera draw to this part of the window, in logical pixels. One that does already
/// isn't written, since a write marks it changed.
pub(crate) fn draw_to(camera: &mut Mut<Camera>, rect: Rect, window: &Window) {
    let scale = window.scale_factor();
    let next = Viewport {
        physical_position: (rect.min * scale).as_uvec2(),
        physical_size: (rect.size() * scale).as_uvec2(),
        ..default()
    };
    if camera.viewport.as_ref().is_none_or(|old| {
        old.physical_position != next.physical_position || old.physical_size != next.physical_size
    }) {
        camera.viewport = Some(next);
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce as _;
    use bevy::math::Affine2;

    use super::*;
    use crate::navigation::support as navigation;

    const PANEL: Vec2 = Vec2::new(100.0, 100.0);

    fn rig() -> OrbitRig {
        OrbitRig::new(Vec3::ZERO, 0.0, 0.6, 20.0)
    }

    fn rolled(app: &mut App, pointer: Vec2) -> OrbitRig {
        let world = app.world_mut();
        let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
        let mut window = windows.single_mut(world).expect("the window");
        window.set_cursor_position(Some(pointer));
        world
            .run_system_once(|hand: Hand| hand.moved(rig()))
            .expect("the hand reads")
    }

    /// The window with a panel of 40 by 40 that has `content` of height.
    fn app_with_a_panel(content: f32) -> App {
        let mut app = navigation::navigation_app();
        install(&mut app);
        app.init_resource::<Time>()
            .insert_resource(ObserverViewport(Some(Rect::new(0.0, 0.0, 800.0, 600.0))))
            .insert_resource(AccumulatedMouseScroll {
                delta: Vec2::Y,
                ..default()
            });
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let place = Affine2::from_translation(PANEL);
        app.world_mut().spawn((
            Node {
                overflow: Overflow::scroll_y(),
                ..default()
            },
            ScrollPosition::default(),
            InheritedVisibility::VISIBLE,
            UiGlobalTransform::from(place),
            ComputedNode {
                size: Vec2::splat(40.0),
                content_size: Vec2::new(40.0, content),
                ..default()
            },
        ));
        app
    }

    #[test]
    fn the_wheel_moves_the_panel_under_the_pointer_and_not_the_camera_behind_it() {
        let still = rig();
        let mut app = app_with_a_panel(90.0);
        assert_eq!(rolled(&mut app, PANEL), still);
        let beside = PANEL + Vec2::new(30.0, 0.0);
        assert!(rolled(&mut app, beside).distance < still.distance);
        let mut app = app_with_a_panel(40.0);
        assert!(
            rolled(&mut app, PANEL).distance < still.distance,
            "a panel that shows all it has takes no wheel"
        );
    }
}
