//! The ties between the groups while the groups move.
//!
//! The board lays a tie once for a reading. Here it is laid again on every step of a move, and in
//! the ink of what somebody has made of it.

use babylon_card_table::{TieId, TieKind};
use bevy::prelude::*;

use super::aim::{group_index, Glide};
use super::ground::Inks;
use super::play::Table;
use crate::classes::ropes;
use crate::classes::wells::TieLine;

/// How thick a tie is that nobody has made.
const THICK: f32 = 0.055;
/// How much thicker a tie is that somebody has made or broken.
const MADE: f32 = 1.5;
/// A tie the table has laid: what it is, and between which places.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(super) struct Laid {
    kind: TieKind,
    ends: [Vec3; 2],
}

/// What the query of [`lay_the_ties`] reads of each tie.
type Tie<'a> = (
    Entity,
    &'a TieLine,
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
    for (entity, tie, mut mesh, mut ink, laid) in &mut ties {
        let id = TieId::ALL[tie.0];
        let (first, second) = id.ends();
        let Some((first, second)) = glide
            .at(group_index(first))
            .zip(glide.at(group_index(second)))
        else {
            continue;
        };
        let next = Laid {
            kind: table.board.tie(id),
            ends: [first, second],
        };
        if laid == Some(&next) {
            continue;
        }
        let made = match next.kind {
            TieKind::Solidarity => Some(&inks.us),
            TieKind::SetAgainst => Some(&inks.fash),
            _ => None,
        };
        if let Some(made) = made {
            ink.0 = made.clone();
        }
        let thick = THICK * if made.is_some() { MADE } else { 1.0 };
        if let Some(rope) = ropes::rope(glide.depths, (first, second), thick) {
            mesh.0 = meshes.add(rope);
            commands.entity(entity).insert(next);
        }
    }
}
