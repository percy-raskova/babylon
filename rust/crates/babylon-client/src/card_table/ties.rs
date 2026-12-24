//! The ties between the groups, laid over the bent ground.
//!
//! The board draws a tie as a straight rod. Between two wells the ground is a hill, and a
//! straight rod runs through it, so half of the tie is hidden. Here a tie rests on the hill.

use std::f32::consts::TAU;

use babylon_card_table::{TieId, TieKind};
use bevy::asset::RenderAssetUsages;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;

use super::aim::{group_index, Glide};
use super::ground::Inks;
use super::play::Table;
use crate::classes::standing::Standing;
use crate::classes::wells::TieLine;

/// The straight pieces a tie is made of.
const PIECES: u16 = 28;
/// The sides of a tie, seen from its end.
const SIDES: u16 = 8;
/// How much thicker a tie is that somebody has made or broken.
const MADE: f32 = 1.5;
/// How far above the ground a tie rests.
const CLEAR: f32 = 0.07;

/// A tie the table has laid: how thick it is, what it is, and between which places.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct Laid {
    thick: f32,
    kind: TieKind,
    ends: [Vec3; 2],
}

/// A place on the way from `first` to `second`, over the ground.
pub(super) fn over(depths: [f32; 3], first: Vec3, second: Vec3, share: f32) -> Vec3 {
    let straight = first.lerp(second, share);
    let ground = Standing::height(depths, straight.xz()) + CLEAR;
    Vec3::new(straight.x, straight.y.max(ground), straight.z)
}

/// A round line through `points`.
fn rope(points: &[Vec3], thick: f32) -> Mesh {
    let mut places = Vec::new();
    let mut normals = Vec::new();
    for (index, point) in points.iter().enumerate() {
        let before = points[index.saturating_sub(1)];
        let after = points[(index + 1).min(points.len() - 1)];
        let along = (after - before).normalize_or(Vec3::X);
        let (up, side) = along.any_orthonormal_pair();
        for corner in 0..SIDES {
            let (sin, cos) = (TAU * f32::from(corner) / f32::from(SIDES)).sin_cos();
            let out = up * cos + side * sin;
            places.push((*point + out * thick).to_array());
            normals.push(out.to_array());
        }
    }
    let at = |ring: u16, corner: u16| u32::from(ring * SIDES + corner % SIDES);
    let mut indices = Vec::new();
    for ring in 0..PIECES {
        for corner in 0..SIDES {
            let (a, b) = (at(ring, corner), at(ring, corner + 1));
            let (c, d) = (at(ring + 1, corner), at(ring + 1, corner + 1));
            indices.extend([a, b, c, b, d, c]);
        }
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, places)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}

/// What the query of [`lay_the_ties`] reads of each tie.
type Tie<'a> = (
    Entity,
    &'a TieLine,
    &'a mut Transform,
    &'a mut Mesh3d,
    &'a mut MeshMaterial3d<StandardMaterial>,
    Option<&'a Laid>,
);

/// Lays each tie again while a group at one of its ends moves, or when it turns into another
/// tie. Solidarity and a grudge are what the player and the fascists make, so they are inked
/// full and thicker, and the ties that were always there stay faint.
pub(super) fn lay_the_ties(
    mut commands: Commands,
    glide: Res<Glide>,
    mut meshes: ResMut<Assets<Mesh>>,
    (table, inks): (Res<Table>, Res<Inks>),
    mut ties: Query<Tie>,
) {
    for (entity, tie, mut transform, mut mesh, mut ink, laid) in &mut ties {
        let id = TieId::ALL[tie.0];
        let (first, second) = id.ends();
        let Some((first, second)) = glide
            .at(group_index(first))
            .zip(glide.at(group_index(second)))
        else {
            continue;
        };
        let next = Laid {
            // The board says how thick a tie is in the scale of its rod.
            thick: laid.map_or(transform.scale.x, |laid| laid.thick),
            kind: table.board.tie(id),
            ends: [first, second],
        };
        if laid == Some(&next) {
            continue;
        }
        let points: Vec<Vec3> = (0..=PIECES)
            .map(|piece| f32::from(piece) / f32::from(PIECES))
            .map(|share| over(glide.depths, first, second, share))
            .collect();
        let made = match next.kind {
            TieKind::Solidarity => Some(&inks.us),
            TieKind::SetAgainst => Some(&inks.fash),
            _ => None,
        };
        if let Some(made) = made {
            ink.0 = made.clone();
        }
        let thick = next.thick * if made.is_some() { MADE } else { 1.0 };
        mesh.0 = meshes.add(rope(&points, thick));
        *transform = Transform::default();
        commands.entity(entity).insert(next);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::standing::WellKind;

    /// A tie from one well to the next must show all the way: it never runs under the hill.
    #[test]
    fn a_tie_never_runs_under_the_ground() {
        let depths = [2.0, 1.5, 1.0];
        let stands = |kind: WellKind| {
            let at = kind.centre();
            Vec3::new(at.x, Standing::height(depths, at) + 0.4, at.y)
        };
        let mut hidden_when_straight = 0;
        for (from, to) in [(0, 1), (1, 2), (0, 2)] {
            let (from, to) = (stands(WellKind::ALL[from]), stands(WellKind::ALL[to]));
            for step in 0..=PIECES {
                let share = f32::from(step) / f32::from(PIECES);
                let straight = from.lerp(to, share);
                let ground = Standing::height(depths, straight.xz());
                hidden_when_straight += u32::from(straight.y < ground);
                assert!(over(depths, from, to, share).y > ground);
            }
        }
        assert!(
            hidden_when_straight > 0,
            "the wells are deep enough to test"
        );
    }
}
