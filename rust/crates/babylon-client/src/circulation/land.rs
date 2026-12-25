//! The land of one sheet: counties of the map's own atlas, laid out flat at any size.

use std::collections::{BTreeSet, HashMap};

use bevy::asset::RenderAssetUsages;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

use crate::atlas::CountyAtlas;
use crate::county_palette;
use crate::map::UsState;
use crate::observer_theme as theme;
use crate::tessellate::Tessellation;

/// How thick a sheet is, in lengths of its land.
const THICK: f32 = 0.014;
/// How far the fills of the map step back, so that what stands on them stands out.
const STEP_BACK: f32 = 0.34;
/// The side of the grid on which two counties' shared edge is told, in metres.
const EDGE_GRID: f32 = 4.0;

/// Which counties a sheet holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Ground {
    /// The country by state. Alaska and Hawaii are insets of the map and stay out: their places
    /// stand beside the country.
    Country,
    /// These counties of the atlas, one by one.
    Counties(BTreeSet<usize>),
}

impl Ground {
    fn holds(&self, index: usize, fips: &str) -> bool {
        match self {
            Self::Country => !is_inset(fips),
            Self::Counties(chosen) => chosen.contains(&index),
        }
    }

    fn fill(&self, fips: &str) -> Color {
        let plain = match self {
            Self::Country => {
                UsState::of_county(fips).map_or(theme::LAND, county_palette::state_color)
            }
            Self::Counties(_) => county_palette::color(fips),
        };
        plain.mix(&theme::INK, STEP_BACK)
    }
}

/// Whether a county lies in an inset of the map.
pub(super) fn is_inset(fips: &str) -> bool {
    UsState::of_county(fips).is_none_or(|state| matches!(state.name(), "Alaska" | "Hawaii"))
}

/// The drawn land of a sheet, in lengths of its own width, with its middle at the origin.
#[derive(Clone, Debug)]
pub(super) struct Land {
    pub(super) body: Mesh,
    /// The lines between counties of one state.
    pub(super) seams: Mesh,
    /// The coast, and the lines between states.
    pub(super) borders: Mesh,
    outline: Outline,
}

/// Where a point of the atlas lies on a sheet.
#[derive(Clone, Debug)]
pub(super) struct Outline {
    min: Vec2,
    size: Vec2,
}

impl Outline {
    /// A point of the atlas on the sheet: x to the east, z to the south.
    pub(super) fn at(&self, point: Vec2) -> Vec3 {
        let from_middle = (point - self.min - self.size * 0.5) / self.size.x;
        Vec3::new(from_middle.x, 0.0, -from_middle.y)
    }

    /// How much smaller the land is drawn than its width allows, so that a tall one is no deeper
    /// than the country is.
    pub(super) fn fit(&self) -> f32 {
        const DEEPEST: f32 = 0.62;
        (DEEPEST * self.size.x / self.size.y.max(1.0)).min(1.0)
    }
}

impl Land {
    pub(super) const fn outline(&self) -> &Outline {
        &self.outline
    }
}

type Edge = [(i64, i64); 2];

#[allow(
    clippy::cast_possible_truncation,
    reason = "the atlas spans a few thousand kilometres, far inside the range of the grid"
)]
fn edge(a: Vec2, b: Vec2) -> Edge {
    let cell = |p: Vec2| {
        (
            (p.x / EDGE_GRID).round() as i64,
            (p.y / EDGE_GRID).round() as i64,
        )
    };
    let (a, b) = (cell(a), cell(b));
    if a < b {
        [a, b]
    } else {
        [b, a]
    }
}

#[derive(Default)]
struct Faces {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl Faces {
    fn push(&mut self, points: [Vec3; 3], color: [f32; 4]) {
        let normal = (points[1] - points[0]).cross(points[2] - points[0]);
        if let Some(normal) = normal.try_normalize() {
            self.positions.extend(points.map(|point| point.to_array()));
            self.normals.extend([normal.to_array(); 3]);
            self.colors.extend([color; 3]);
        }
    }

    fn mesh(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh
    }
}

fn lines(points: Vec<[f32; 3]>) -> Mesh {
    let mut mesh = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default());
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; points.len()]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    mesh
}

/// An edge of a county, and the states of the counties on its two sides.
struct Seam {
    ends: [Vec2; 2],
    states: Vec<Option<UsState>>,
}

/// Lays out the counties of `ground`; `None` where the atlas has none of them.
pub(super) fn lay(atlas: &CountyAtlas, triangles: &Tessellation, ground: &Ground) -> Option<Land> {
    let chosen: Vec<usize> = (0..atlas.len())
        .filter(|&index| {
            atlas
                .county(index)
                .is_some_and(|county| ground.holds(index, county.fips))
        })
        .collect();
    let bounds = chosen
        .iter()
        .filter_map(|&index| atlas.county(index))
        .map(|county| Rect::from_corners(county.bbox.min, county.bbox.max))
        .reduce(|land, county| land.union(county))?;
    let outline = Outline {
        min: bounds.min,
        size: bounds.size(),
    };
    let mut faces = Faces::default();
    let mut seams: HashMap<Edge, Seam> = HashMap::new();
    for &index in &chosen {
        let Some(county) = atlas.county(index) else {
            continue;
        };
        let color = ground.fill(county.fips).to_linear().to_f32_array();
        for mut top in tops(triangles, index) {
            top = top.map(|point| outline.at(point.xz()));
            if (top[1] - top[0]).cross(top[2] - top[0]).y < 0.0 {
                top.swap(1, 2);
            }
            faces.push(top, color);
        }
        let state = UsState::of_county(county.fips);
        for ring in county.rings {
            let start = ring.vertex_start as usize;
            let points = &atlas.vertices()[start..start + ring.vertex_count as usize];
            for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
                seams
                    .entry(edge(*a, *b))
                    .or_insert_with(|| Seam {
                        ends: [*a, *b],
                        states: vec![],
                    })
                    .states
                    .push(state);
            }
        }
    }
    let cut = theme::LAND
        .mix(&theme::INK, 0.35)
        .to_linear()
        .to_f32_array();
    let (mut inner, mut outer) = (vec![], vec![]);
    for seam in seams.values() {
        let [a, b] = seam.ends.map(|end| outline.at(end));
        let alone = seam.states.len() == 1;
        let line = if alone || seam.states.iter().any(|state| *state != seam.states[0]) {
            &mut outer
        } else {
            &mut inner
        };
        line.extend([a, b].map(|end| (end + Vec3::Y * THICK * 0.03).to_array()));
        if alone {
            let down = Vec3::NEG_Y * THICK;
            for face in [
                [a + down, b + down, b],
                [a + down, b, a],
                [a + down, b, b + down],
                [a + down, a, b],
            ] {
                faces.push(face, cut);
            }
        }
    }
    Some(Land {
        body: faces.mesh(),
        seams: lines(inner),
        borders: lines(outer),
        outline,
    })
}

/// The triangles of a county's top. A point of the atlas stands in x and z.
fn tops(triangles: &Tessellation, index: usize) -> impl Iterator<Item = [Vec3; 3]> + '_ {
    let (start, end) = triangles
        .county_vertex_range
        .get(index)
        .copied()
        .unwrap_or_default();
    let first = triangles.indices.partition_point(|vertex| *vertex < start);
    let last = triangles.indices.partition_point(|vertex| *vertex < end);
    triangles.indices[first..last]
        .as_chunks::<3>()
        .0
        .iter()
        .map(|corners| {
            corners.map(|vertex| {
                let [x, y, _] = triangles.positions[vertex as usize];
                Vec3::new(x, 0.0, y)
            })
        })
}
