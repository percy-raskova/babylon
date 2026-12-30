//! `OrbitRig`: a camera that looks at a target from a yaw, a pitch and a distance.
//!
//! The rig is plain arithmetic. It knows no scene: the owner of a camera decides when the
//! pointer and the keys may move it, and bounds the result to its scene. The gestures that
//! every orbit camera of the client shares are here too, so every scene turns, pans and zooms
//! alike: [`OrbitRig::with_pointer`] and [`OrbitRig::with_keys`]. [`Hand`] reads both.
//! Motion is direct, with no inertia and no drift.

mod hand;

use bevy::input::mouse::{AccumulatedMouseScroll, MouseScrollUnit};
use bevy::prelude::*;

pub(crate) use hand::{draw_to, install, Hand};

/// The lowest pitch, in radians above the ground plane.
pub(crate) const MIN_PITCH: f32 = 0.25;
/// The highest pitch, in radians above the ground plane: short of straight down.
pub(crate) const MAX_PITCH: f32 = 1.45;
/// Radians of turn for one pixel of a pointer drag.
const DRAG_RATE: f32 = 0.004;
/// Scene units of pan for one pixel of a pointer drag, at a distance of one unit.
const PAN_RATE: f32 = 0.0008;

/// The zoom amount of one line of the wheel.
const WHEEL_LINE_RATE: f32 = 0.12;
/// The zoom amount of one pixel of a wheel that reports pixels.
const WHEEL_PIXEL_RATE: f32 = 0.002;

/// What the pointer asks of a rig in one frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PointerGesture {
    /// What the pointer's movement does.
    pub(crate) drag: PointerDrag,
    /// The pointer's movement in pixels.
    pub(crate) motion: Vec2,
    /// The zoom amount of the wheel, from [`wheel_zoom`].
    pub(crate) wheel: f32,
}

/// What a movement of the pointer does to a rig.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct PointerDrag {
    /// The movement turns the camera: the right button is held and the owner allows it.
    pub(crate) turns: bool,
    /// The movement pans the target: the middle button is held and the owner allows it.
    pub(crate) pans: bool,
}

/// The zoom amount of this frame's wheel movement, for [`OrbitRig::zoom`].
pub(crate) fn wheel_zoom(scroll: &AccumulatedMouseScroll) -> f32 {
    let rate = if scroll.unit == MouseScrollUnit::Line {
        WHEEL_LINE_RATE
    } else {
        WHEEL_PIXEL_RATE
    };
    scroll.delta.y * rate
}

/// A camera on a sphere around the point it looks at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct OrbitRig {
    /// The point the camera looks at.
    pub(crate) target: Vec3,
    /// The turn around the vertical axis, in radians. Zero looks from +Z.
    pub(crate) yaw: f32,
    /// The height above the ground plane, in radians.
    pub(crate) pitch: f32,
    /// The distance from the target, in scene units.
    pub(crate) distance: f32,
}

impl OrbitRig {
    /// A rig at this pose.
    pub(crate) const fn new(target: Vec3, yaw: f32, pitch: f32, distance: f32) -> Self {
        Self {
            target,
            yaw,
            pitch,
            distance,
        }
    }

    /// The camera transform of this pose: on the sphere, looking at the target, with +Y up.
    pub(crate) fn transform(&self) -> Transform {
        let offset = Vec3::new(
            self.yaw.sin() * self.pitch.cos(),
            self.pitch.sin(),
            self.yaw.cos() * self.pitch.cos(),
        ) * self.distance;
        Transform::from_translation(self.target + offset).looking_at(self.target, Vec3::Y)
    }

    /// Turns by these radians. The pitch stays between [`MIN_PITCH`] and [`MAX_PITCH`].
    pub(crate) fn turn(&mut self, yaw: f32, pitch: f32) {
        self.yaw += yaw;
        self.pitch = (self.pitch + pitch).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Turns with a pointer drag of this many pixels: the scene follows the pointer.
    pub(crate) fn drag(&mut self, delta: Vec2) {
        self.yaw -= delta.x * DRAG_RATE;
        self.pitch = (self.pitch + delta.y * DRAG_RATE).clamp(MIN_PITCH, MAX_PITCH);
    }

    /// Moves the target on the ground plane with a pointer drag of this many pixels. The
    /// scene follows the pointer, and a far camera moves further for the same drag.
    pub(crate) fn pan(&mut self, delta: Vec2) {
        let right = Vec3::new(self.yaw.cos(), 0.0, -self.yaw.sin());
        let north = Vec3::new(-self.yaw.sin(), 0.0, -self.yaw.cos());
        let movement = (right * -delta.x + north * delta.y) * self.distance * PAN_RATE;
        self.target += movement;
    }

    /// Zooms by this amount on a logarithmic scale: a positive amount moves the camera in,
    /// and equal amounts in and out return to the same distance.
    pub(crate) fn zoom(&mut self, amount: f32) {
        self.distance *= (-amount).exp();
    }

    /// The rig after this frame's pointer gesture. A gesture that asks nothing returns the
    /// rig as it is, so the owner can write it only when it moved.
    #[must_use]
    pub(crate) fn with_pointer(mut self, gesture: PointerGesture) -> Self {
        if gesture.motion != Vec2::ZERO {
            if gesture.drag.turns {
                self.drag(gesture.motion);
            }
            if gesture.drag.pans {
                self.pan(gesture.motion);
            }
        }
        if gesture.wheel != 0.0 {
            self.zoom(gesture.wheel);
        }
        self
    }

    /// The rig after `dt` seconds of the held keys: A and D turn it around, W and S raise
    /// and lower it, and the equals and minus keys zoom in and out.
    #[must_use]
    pub(crate) fn with_keys(mut self, keys: &ButtonInput<KeyCode>, dt: f32) -> Self {
        let held = |key| if keys.pressed(key) { 1.0 } else { 0.0 };
        let yaw = held(KeyCode::KeyD) - held(KeyCode::KeyA);
        let pitch = held(KeyCode::KeyW) - held(KeyCode::KeyS);
        if yaw != 0.0 || pitch != 0.0 {
            self.turn(yaw * dt, pitch * dt);
        }
        if keys.pressed(KeyCode::Equal) {
            self.zoom(dt);
        }
        if keys.pressed(KeyCode::Minus) {
            self.zoom(-dt);
        }
        self
    }

    /// Keeps the distance between these two bounds.
    pub(crate) fn clamp_distance(&mut self, nearest: f32, farthest: f32) {
        self.distance = self.distance.clamp(nearest, farthest);
    }

    /// Keeps the target inside the box of this half-extent around the origin of the ground
    /// plane. The x of the extent bounds x, and its y bounds z. The height stays.
    pub(crate) fn clamp_target(&mut self, extent: Vec2) {
        self.target = Vec3::new(
            self.target.x.clamp(-extent.x, extent.x),
            self.target.y,
            self.target.z.clamp(-extent.y, extent.y),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rig() -> OrbitRig {
        OrbitRig::new(Vec3::new(10.0, 5.0, -4.0), -0.2, 0.88, 100.0)
    }

    #[test]
    fn the_camera_sits_on_the_sphere_above_the_target_and_looks_at_it() {
        let rig = rig();
        let camera = rig.transform();
        let offset = camera.translation - rig.target;
        assert!((offset.length() - rig.distance).abs() < 1e-3);
        assert!(camera.translation.y > rig.target.y);
        assert!(camera.forward().dot(-offset.normalize()) > 0.9999);
        assert!(camera.up().y > 0.0, "+Y stays up");
    }

    #[test]
    fn zero_yaw_looks_from_positive_z_and_a_turn_moves_the_camera_toward_positive_x() {
        let mut rig = OrbitRig::new(Vec3::ZERO, 0.0, MIN_PITCH, 10.0);
        let camera = rig.transform().translation;
        assert_eq!(camera.x.to_bits(), 0.0_f32.to_bits());
        assert!(camera.z > 0.0);
        rig.turn(0.5, 0.0);
        assert!(rig.transform().translation.x > 0.0);
    }

    #[test]
    fn a_turn_adds_radians_and_holds_the_pitch_between_its_limits() {
        let mut rig = rig();
        rig.turn(0.3, 0.1);
        assert_eq!(rig.yaw.to_bits(), (-0.2_f32 + 0.3).to_bits());
        assert_eq!(rig.pitch.to_bits(), (0.88_f32 + 0.1).to_bits());
        rig.turn(0.0, 9.0);
        assert_eq!(rig.pitch.to_bits(), MAX_PITCH.to_bits());
        rig.turn(0.0, -9.0);
        assert_eq!(rig.pitch.to_bits(), MIN_PITCH.to_bits());
        // The yaw has no limit: the camera goes around.
        rig.turn(100.0, 0.0);
        assert!(rig.yaw > 99.0);
    }

    #[test]
    fn a_drag_turns_against_the_pointer_at_the_drag_rate_and_holds_the_pitch_limits() {
        let mut rig = rig();
        rig.drag(Vec2::new(10.0, 5.0));
        assert_eq!(rig.yaw.to_bits(), (-0.2_f32 - 10.0 * 0.004).to_bits());
        assert_eq!(rig.pitch.to_bits(), (0.88_f32 + 5.0 * 0.004).to_bits());
        rig.drag(Vec2::new(0.0, 10_000.0));
        assert_eq!(rig.pitch.to_bits(), MAX_PITCH.to_bits());
        rig.drag(Vec2::new(0.0, -10_000.0));
        assert_eq!(rig.pitch.to_bits(), MIN_PITCH.to_bits());
        assert_eq!(rig.target, self::rig().target, "a drag keeps the target");
        assert_eq!(rig.distance.to_bits(), 100.0_f32.to_bits());
    }

    #[test]
    fn a_pan_moves_only_the_target_on_the_ground_plane_and_further_from_far_away() {
        let mut near = OrbitRig::new(Vec3::new(0.0, 5.0, 0.0), 0.0, 0.88, 100.0);
        near.pan(Vec2::new(10.0, 5.0));
        // At zero yaw the pointer's right is +X and its up is -Z; the scene follows it.
        assert!((near.target - Vec3::new(-0.8, 5.0, -0.4)).length() < 1e-5);
        assert_eq!(near.target.y.to_bits(), 5.0_f32.to_bits());
        assert_eq!(
            (
                near.yaw.to_bits(),
                near.pitch.to_bits(),
                near.distance.to_bits()
            ),
            (0.0_f32.to_bits(), 0.88_f32.to_bits(), 100.0_f32.to_bits())
        );
        let mut far = OrbitRig::new(Vec3::new(0.0, 5.0, 0.0), 0.0, 0.88, 200.0);
        far.pan(Vec2::new(10.0, 5.0));
        assert!((far.target.x - 2.0 * near.target.x).abs() < 1e-5);
        assert!((far.target.z - 2.0 * near.target.z).abs() < 1e-5);
    }

    #[test]
    fn a_pan_follows_the_yaw_of_the_camera() {
        let mut rig = OrbitRig::new(Vec3::ZERO, std::f32::consts::FRAC_PI_2, 0.88, 1000.0);
        rig.pan(Vec2::new(0.0, 10.0));
        // A quarter turn puts the camera on +X, so the pointer's up is -X.
        assert!((rig.target - Vec3::new(-8.0, 0.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn a_zoom_scales_the_distance_and_equal_steps_in_and_out_cancel() {
        let mut rig = rig();
        rig.zoom(0.12);
        assert_eq!(
            rig.distance.to_bits(),
            (100.0_f32 * (-0.12_f32).exp()).to_bits()
        );
        assert!(rig.distance < 100.0, "a positive amount moves in");
        rig.zoom(-0.12);
        assert!((rig.distance - 100.0).abs() < 1e-3);
        rig.zoom(0.0);
        assert!((rig.distance - 100.0).abs() < 1e-3);
    }

    #[test]
    fn a_pointer_gesture_turns_pans_and_zooms_only_as_it_asks() {
        let still = PointerGesture {
            drag: PointerDrag::default(),
            motion: Vec2::new(10.0, 5.0),
            wheel: 0.0,
        };
        assert_eq!(rig().with_pointer(still), rig(), "no button, no wheel");

        let mut turned = rig();
        turned.drag(Vec2::new(10.0, 5.0));
        let turn = PointerDrag {
            turns: true,
            pans: false,
        };
        assert_eq!(
            rig().with_pointer(PointerGesture {
                drag: turn,
                ..still
            }),
            turned
        );

        let mut panned = rig();
        panned.pan(Vec2::new(10.0, 5.0));
        let pan = PointerDrag {
            turns: false,
            pans: true,
        };
        assert_eq!(
            rig().with_pointer(PointerGesture { drag: pan, ..still }),
            panned
        );

        let mut zoomed = rig();
        zoomed.zoom(0.24);
        assert_eq!(
            rig().with_pointer(PointerGesture {
                wheel: 0.24,
                ..still
            }),
            zoomed
        );
        let held_still = PointerGesture {
            drag: turn,
            motion: Vec2::ZERO,
            wheel: 0.0,
        };
        assert_eq!(rig().with_pointer(held_still), rig(), "a held button alone");
    }

    #[test]
    fn the_wheel_zooms_by_lines_or_by_pixels() {
        let lines = AccumulatedMouseScroll {
            unit: MouseScrollUnit::Line,
            delta: Vec2::new(0.0, 2.0),
        };
        assert_eq!(wheel_zoom(&lines).to_bits(), (2.0_f32 * 0.12).to_bits());
        let pixels = AccumulatedMouseScroll {
            unit: MouseScrollUnit::Pixel,
            delta: Vec2::new(0.0, -50.0),
        };
        assert_eq!(wheel_zoom(&pixels).to_bits(), (-50.0_f32 * 0.002).to_bits());
    }

    #[test]
    fn the_held_keys_turn_and_zoom_for_the_seconds_of_the_frame() {
        let mut keys = ButtonInput::<KeyCode>::default();
        assert_eq!(rig().with_keys(&keys, 0.1), rig(), "no key");
        keys.press(KeyCode::KeyD);
        keys.press(KeyCode::KeyW);
        keys.press(KeyCode::Equal);
        let mut expected = rig();
        expected.turn(0.1, 0.1);
        expected.zoom(0.1);
        assert_eq!(rig().with_keys(&keys, 0.1), expected);

        let mut back = ButtonInput::<KeyCode>::default();
        back.press(KeyCode::KeyA);
        back.press(KeyCode::KeyS);
        back.press(KeyCode::Minus);
        let mut expected = rig();
        expected.turn(-0.1, -0.1);
        expected.zoom(-0.1);
        assert_eq!(rig().with_keys(&back, 0.1), expected);

        let mut both = ButtonInput::<KeyCode>::default();
        both.press(KeyCode::KeyA);
        both.press(KeyCode::KeyD);
        assert_eq!(rig().with_keys(&both, 0.1), rig(), "opposite keys cancel");
    }

    #[test]
    fn the_clamps_bound_the_distance_and_the_target_and_keep_the_height() {
        let mut rig = rig();
        rig.clamp_distance(8.0, 50.0);
        assert_eq!(rig.distance.to_bits(), 50.0_f32.to_bits());
        rig.clamp_distance(60.0, 300.0);
        assert_eq!(rig.distance.to_bits(), 60.0_f32.to_bits());
        rig.clamp_target(Vec2::new(3.0, 2.0));
        assert_eq!(rig.target, Vec3::new(3.0, 5.0, -2.0));
        let inside = rig;
        rig.clamp_target(Vec2::new(30.0, 20.0));
        rig.clamp_distance(1.0, 300.0);
        assert_eq!(rig, inside, "a pose inside its bounds stays");
    }
}
