//! The hand on a scene's camera, and the part of the window the camera draws to (ADR576).
//!
//! Every scene that turns takes its pose from here: right-drag turns, middle-drag pans, the
//! wheel and the equals and minus keys zoom, W, A, S and D turn, and Home asks for the pose
//! the scene opens in. A scene says when its camera may move and how far.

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
    keys: Res<'w, ButtonInput<KeyCode>>,
    claim: Option<Res<'w, ObserverKeyboardClaim>>,
    time: Res<'w, Time>,
}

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
        let cursor = self.windows.single().ok()?.cursor_position()?;
        self.viewport.0?.contains(cursor).then(|| PointerGesture {
            drag: PointerDrag {
                turns: self.mouse.pressed(MouseButton::Right),
                pans: self.mouse.pressed(MouseButton::Middle),
            },
            motion: self.motion.delta,
            wheel: rig::wheel_zoom(&self.scroll),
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
