//! The parts a picture of the two maps is made of, and their spawning.

use std::collections::HashMap;

use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use bevy::render::render_resource::Face;

use crate::decision_surface::{DeclaredSurface, SurfaceId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Shape {
    Ball,
    Rod,
    Ring,
    Disc,
    Block,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Paint {
    /// Takes light and casts a shadow.
    Solid(Color),
    /// Flat, as printed.
    Flat(Color),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Part {
    pub(super) shape: Shape,
    pub(super) paint: Paint,
    pub(super) at: Transform,
}

/// Draws parts into a list.
#[derive(Debug, Default)]
pub(super) struct Pen(pub(super) Vec<Part>);

impl Pen {
    pub(super) fn put(&mut self, shape: Shape, paint: Paint, at: Transform) {
        self.0.push(Part { shape, paint, at });
    }

    pub(super) fn ball(&mut self, at: Vec3, radius: f32, paint: Paint) {
        let at = Transform::from_translation(at).with_scale(Vec3::splat(radius));
        self.put(Shape::Ball, paint, at);
    }

    pub(super) fn rod(&mut self, a: Vec3, b: Vec3, radius: f32, paint: Paint) {
        let span = b - a;
        if let Ok(way) = Dir3::new(span) {
            let at = Transform {
                translation: a.midpoint(b),
                rotation: Quat::from_rotation_arc(Vec3::Y, *way),
                scale: Vec3::new(radius, span.length(), radius),
            };
            self.put(Shape::Rod, paint, at);
        }
    }

    /// A ring or a disc that lies flat.
    pub(super) fn flat(&mut self, shape: Shape, at: Vec3, radius: f32, paint: Paint) {
        let at = Transform::from_translation(at).with_scale(Vec3::splat(radius));
        self.put(shape, paint, at);
    }

    pub(super) fn block(&mut self, foot: Vec3, size: Vec3, paint: Paint) {
        let at = Transform::from_translation(foot + Vec3::Y * size.y * 0.5).with_scale(size);
        self.put(Shape::Block, paint, at);
    }
}

/// The meshes and materials that parts share.
#[derive(Resource, Debug, Default)]
pub(super) struct Inks {
    shapes: HashMap<Shape, Handle<Mesh>>,
    paints: HashMap<(u8, [u8; 4]), Handle<StandardMaterial>>,
}

impl Inks {
    fn shape(&mut self, meshes: &mut Assets<Mesh>, shape: Shape) -> Handle<Mesh> {
        self.shapes
            .entry(shape)
            .or_insert_with(|| {
                meshes.add(match shape {
                    Shape::Ball => Sphere::new(1.0).mesh().uv(24, 14),
                    Shape::Rod => Cylinder::new(1.0, 1.0).mesh().resolution(12).build(),
                    Shape::Ring => Torus {
                        minor_radius: 0.024,
                        major_radius: 1.0,
                    }
                    .mesh()
                    .major_resolution(72)
                    .minor_resolution(10)
                    .build(),
                    Shape::Disc => Cylinder::new(1.0, 0.004).mesh().resolution(72).build(),
                    Shape::Block => Cuboid::from_length(1.0).into(),
                })
            })
            .clone()
    }

    fn paint(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
        paint: Paint,
    ) -> Handle<StandardMaterial> {
        let (light, color) = match paint {
            Paint::Solid(color) => (1, color),
            Paint::Flat(color) => (0, color),
        };
        let bytes = color.to_srgba().to_u8_array();
        let seen_through = bytes[3] < u8::MAX;
        self.paints
            .entry((light, bytes))
            .or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: color,
                    unlit: light == 0,
                    perceptual_roughness: 0.55,
                    alpha_mode: if seen_through {
                        AlphaMode::Blend
                    } else {
                        AlphaMode::Opaque
                    },
                    cull_mode: (!seen_through).then_some(Face::Back),
                    ..default()
                })
            })
            .clone()
    }

    /// The bundle of one part on a layer of the renderer.
    pub(super) fn part(
        &mut self,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
        part: &Part,
        layer: usize,
    ) -> impl Bundle {
        (
            Mesh3d(self.shape(meshes, part.shape)),
            MeshMaterial3d(self.paint(materials, part.paint)),
            part.at,
            RenderLayers::layer(layer),
            DeclaredSurface::new(SurfaceId::Circulation),
        )
    }
}

/// Whether a part throws no shadow: what is printed flat doesn't.
pub(super) fn shadowless(part: &Part) -> Option<NotShadowCaster> {
    matches!(part.paint, Paint::Flat(_)).then_some(NotShadowCaster)
}
