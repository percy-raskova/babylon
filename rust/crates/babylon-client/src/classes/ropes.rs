//! A round line that lies over the plate of wells.
//!
//! Between two wells the plate is a hill. A straight line from a ball in one well to a ball in the
//! next runs through that hill, and the plate hides its middle. A rope goes straight where it is
//! clear of the plate and rests on the plate where it is not, so all of it shows.

use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use std::f32::consts::TAU;

use super::standing::Standing;

/// The straight pieces a rope is made of.
const PIECES: u16 = 28;
/// The sides of a rope, seen from its end.
const SIDES: u16 = 8;
/// How far over the plate the middle of a rope rests.
const CLEAR: f32 = 0.07;

/// The place `share` of the way from `first` to `second`, over the plate.
pub(crate) fn over(depths: [f32; 3], first: Vec3, second: Vec3, share: f32) -> Vec3 {
    let straight = first.lerp(second, share);
    let rest = Standing::height(depths, straight.xz()) + CLEAR;
    Vec3::new(straight.x, straight.y.max(rest), straight.z)
}

/// A rope of this radius between two places; `None` where they are one place.
pub(crate) fn rope(depths: [f32; 3], (first, second): (Vec3, Vec3), radius: f32) -> Option<Mesh> {
    let length = first.distance(second);
    if length <= f32::EPSILON || !length.is_finite() {
        return None;
    }
    let line: Vec<Vec3> = (0..=PIECES)
        .map(|piece| f32::from(piece) / f32::from(PIECES))
        .map(|share| over(depths, first, second, share))
        .collect();
    let mut points = Vec::new();
    let mut normals = Vec::new();
    // The sides turn with the line from one frame, so the rope is not twisted at a bend.
    let across = (second - first).cross(Vec3::Y).normalize_or(Vec3::X);
    for (index, point) in line.iter().enumerate() {
        let before = line[index.saturating_sub(1)];
        let after = line[(index + 1).min(line.len() - 1)];
        let up = across.cross(after - before).normalize_or(Vec3::Y);
        for side in 0..SIDES {
            let turn = TAU * f32::from(side) / f32::from(SIDES);
            let out = up * turn.cos() + across * turn.sin();
            points.push((*point + out * radius).to_array());
            normals.push(out.to_array());
        }
    }
    let at = |ring: u16, side: u16| u32::from(ring * SIDES + side % SIDES);
    let mut indices = Vec::new();
    for ring in 0..PIECES {
        for side in 0..SIDES {
            let (a, b) = (at(ring, side), at(ring, side + 1));
            let (c, d) = (at(ring + 1, side), at(ring + 1, side + 1));
            indices.extend([a, b, c, b, d, c]);
        }
    }
    Some(
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
        .with_inserted_indices(Indices::U32(indices)),
    )
}

#[cfg(test)]
mod tests {
    use bevy::mesh::VertexAttributeValues;
    use bevy::prelude::*;

    use super::{rope, PIECES};
    use crate::classes::standing::{Standing, WellKind, DEEPEST};

    const DEPTHS: [f32; 3] = [DEEPEST; 3];
    const RADIUS: f32 = 0.06;

    /// The middle of a ball of radius 0.4 at the bottom of a well.
    fn in_well(kind: WellKind) -> Vec3 {
        let at = kind.centre();
        Vec3::new(at.x, Standing::height(DEPTHS, at) + 0.4, at.y)
    }

    #[test]
    fn a_rope_between_two_wells_never_runs_under_the_plate() {
        let [first, second, _] = WellKind::ALL.map(in_well);
        let middle = first.midpoint(second);
        assert!(
            middle.y < Standing::height(DEPTHS, middle.xz()),
            "a straight line runs under the plate here, or this test shows nothing"
        );
        let mesh = rope(DEPTHS, (first, second), RADIUS).expect("two places");
        let Some(VertexAttributeValues::Float32x3(points)) =
            mesh.attribute(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("a rope has points");
        };
        for point in points {
            let point = Vec3::from_array(*point);
            assert!(
                point.y > Standing::height(DEPTHS, point.xz()) - 0.01,
                "{point} lies under the plate"
            );
        }
    }

    #[test]
    fn a_rope_faces_outward() {
        let ends = (Vec3::new(-3.0, 1.0, 0.0), Vec3::new(3.0, 1.0, 1.0));
        let mesh = rope([0.0; 3], ends, RADIUS).expect("two places");
        let normals = mesh
            .attribute(Mesh::ATTRIBUTE_NORMAL)
            .and_then(VertexAttributeValues::as_float3)
            .expect("a rope has normals");
        let points = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(VertexAttributeValues::as_float3)
            .expect("a rope has points");
        let indices: Vec<usize> = mesh.indices().expect("a rope has faces").iter().collect();
        assert_eq!(indices.len(), usize::from(PIECES) * 8 * 6);
        for face in indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|at| Vec3::from_array(points[face[at]]));
            let out = (b - a).cross(c - a);
            assert!(
                out.dot(Vec3::from_array(normals[face[0]])) > 0.0,
                "a face turns its back"
            );
        }
    }

    #[test]
    fn one_place_has_no_rope() {
        assert!(rope(DEPTHS, (Vec3::ONE, Vec3::ONE), RADIUS).is_none());
    }
}
