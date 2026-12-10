//! `OrbitRig`: a camera that looks at a target from a yaw, a pitch and a distance.
//!
//! The rig is plain arithmetic. It reads no input and knows no scene: the owner of a camera
//! turns the pointer and the keys into the calls below, and bounds the result to its scene.
//! Motion is direct, with no inertia and no drift.

use bevy::prelude::*;

/// The lowest pitch, in radians above the ground plane.
pub(crate) const MIN_PITCH: f32 = 0.25;
/// The highest pitch, in radians above the ground plane: short of straight down.
pub(crate) const MAX_PITCH: f32 = 1.45;
/// Radians of turn for one pixel of a pointer drag.
const DRAG_RATE: f32 = 0.004;
/// Scene units of pan for one pixel of a pointer drag, at a distance of one unit.
const PAN_RATE: f32 = 0.0008;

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
