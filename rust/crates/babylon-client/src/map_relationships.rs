//! Selected-county supply relationships and captured physical road geometry.
//! County anchors locate aggregate owners; they never locate factories.

use babylon_kernel::geography::CountyGeoid;
use std::collections::{BTreeMap, BTreeSet};

use babylon_persistence::production_observation::{ProductionPhysicalEdge, ProductionSnapshot};

use bevy::asset::RenderAssetUsages;
use bevy::ecs::system::SystemParam;
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;

use super::{ObserverMapCamera, BASE_HEIGHT, DATA_HEIGHT, MAP_LAYER};
use crate::atlas::CountyAtlas;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::map_economy_lens::MaterialGoodKey;
use crate::navigation::Navigation;
use crate::navigation::Workspace;
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_controls::ControlAvailability;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::observer_ui::{ObserverFrame, ObserverUiState, ObserverViewport, RoadLayer};
use crate::production_layout;
use crate::selection::Selection;
use crate::ui;
use crate::ui::Interaction;
use babylon_persistence::production_observation::PhysicalRouteIndex;
use babylon_persistence::production_observation::SharedText;
use bevy::camera::visibility::RenderLayers;
use bevy::window::PrimaryWindow;

#[path = "map_network.rs"]
mod network;

const MAX_RELATIONSHIPS: usize = 6;
const ROAD_CREDIT: &str = "© OpenStreetMap contributors\nODbL · openstreetmap.org/copyright";
const CONNECTION_HEIGHT: f32 = BASE_HEIGHT + DATA_HEIGHT + 22.0;

/// Display-only ellipsoidal Albers conversion for the atlas's EPSG:5070.
/// Parameters match its pinned PROJ definition (GRS80, parallels 29.5/45.5,
/// origin 23/-96). No routing distance or material quantity is derived here.
/// Formula: <https://pubs.usgs.gov/pp/1395/report.pdf>, section 14.
#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "the cast feeds display geometry, where f64 approximation is invisible; the display value is range-checked before the f32 narrowing"
)]
fn geographic_map_point([longitude, latitude]: [i64; 2]) -> Option<Vec2> {
    if !(-1_800_000_000..=1_800_000_000).contains(&longitude)
        || !(-900_000_000..=900_000_000).contains(&latitude)
    {
        return None;
    }
    continental_point(
        longitude as f64 / 10_000_000.0,
        latitude as f64 / 10_000_000.0,
    )
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "Finite projected display coordinates are stored in the atlas's f32 scene units."
)]
fn continental_point(longitude: f64, latitude: f64) -> Option<Vec2> {
    if !(-180.0..=180.0).contains(&longitude) || !(-90.0..=90.0).contains(&latitude) {
        return None;
    }
    let longitude = longitude.to_radians();
    let latitude = latitude.to_radians();
    let flattening = 1.0 / 298.257_222_101;
    let eccentricity: f64 = (flattening * (2.0_f64 - flattening)).sqrt();
    let e2 = eccentricity * eccentricity;
    let q = |phi: f64| {
        let sin = phi.sin();
        (1.0 - e2)
            * (sin / (1.0 - e2 * sin * sin)
                - babylon_kernel::transcendental::ln(
                    (1.0 - eccentricity * sin) / (1.0 + eccentricity * sin),
                ) / (2.0 * eccentricity))
    };
    let m2 = |phi: f64| phi.cos().powi(2) / (1.0 - e2 * phi.sin().powi(2));
    let p1 = 29.5_f64.to_radians();
    let p2 = 45.5_f64.to_radians();
    let n = (m2(p1) - m2(p2)) / (q(p2) - q(p1));
    let c = m2(p1) + n * q(p1);
    let rho = |phi: f64| 6_378_137.0 * (c - n * q(phi)).sqrt() / n;
    let theta = n * (longitude - (-96.0_f64).to_radians());
    let radius = rho(latitude);
    let point = Vec2::new(
        (radius * theta.sin()) as f32,
        (rho(23.0_f64.to_radians()) - radius * theta.cos()) as f32,
    );
    point.is_finite().then_some(point)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct RoadSegment([[i64; 2]; 2]);

type RoadSegments = BTreeMap<RoadSegment, [Vec3; 2]>;

fn projected_segments<'a>(
    edges: impl IntoIterator<Item = &'a ProductionPhysicalEdge>,
    origin: Vec2,
) -> Option<RoadSegments> {
    let mut segments = BTreeSet::new();
    for edge in edges {
        if edge.shape_e7.len() < 2 || edge.shape_e7.windows(2).all(|pair| pair[0] == pair[1]) {
            return None;
        }
        for pair in edge.shape_e7.windows(2).filter(|pair| pair[0] != pair[1]) {
            let mut ends = [pair[0], pair[1]];
            ends.sort_unstable();
            segments.insert(RoadSegment(ends));
        }
    }
    // Opposite directed edges and overlapping paths have one exact geometry
    // key before any lossy display conversion. This never changes routing.
    segments
        .into_iter()
        .map(|segment| {
            let from = geographic_map_point(segment.0[0])?;
            let to = geographic_map_point(segment.0[1])?;
            Some((
                segment,
                [
                    super::scene_point(from, origin, CONNECTION_HEIGHT),
                    super::scene_point(to, origin, CONNECTION_HEIGHT),
                ],
            ))
        })
        .collect()
}

fn disclosed_snapshot<'a>(
    frame: &'a ObserverFrame,
    session: &ObserverSession,
) -> Option<&'a ProductionSnapshot> {
    if crate::observer_controls::inspection_availability(session) != ControlAvailability::Enabled {
        return None;
    }
    frame
        .for_session(session)
        .filter(|frame| {
            frame.visibility
                == babylon_persistence::observer_reader::ObserverVisibility::FullObserver
        })?
        .production
        .as_ref()
}

fn physical_index(
    snapshot: &ProductionSnapshot,
) -> Option<BTreeMap<&str, &ProductionPhysicalEdge>> {
    let mut edges = BTreeMap::new();
    for edge in &snapshot.physical_edges {
        if edges.insert(edge.id.as_str(), edge).is_some() {
            return None;
        }
    }
    Some(edges)
}

#[derive(Clone)]
struct CountyAnchor {
    name: String,
    position: Vec3,
}

#[derive(Resource, Default)]
pub(crate) struct CountyAnchors(BTreeMap<String, CountyAnchor>, Vec2);

impl CountyAnchors {
    pub(super) fn from_atlas(atlas: &CountyAtlas, indices: &[usize], origin: Vec2) -> Self {
        Self(
            indices
                .iter()
                .filter_map(|&index| {
                    let county = atlas.county(index)?;
                    Some((
                        county.fips.to_owned(),
                        CountyAnchor {
                            name: county.name.to_owned(),
                            position: super::scene_point(
                                county.centroid,
                                origin,
                                CONNECTION_HEIGHT,
                            ),
                        },
                    ))
                })
                .collect(),
            origin,
        )
    }

    pub(crate) fn county_position(&self, geoid: &str) -> Option<Vec3> {
        self.0
            .get(geoid)
            .map(|anchor| Vec3::new(anchor.position.x, BASE_HEIGHT + 5.0, anchor.position.z))
    }

    pub(super) fn facility_position(
        &self,
        county: &str,
        longitude: &str,
        latitude: &str,
    ) -> Option<Vec3> {
        // The inset regions use different projections and relocation transforms.
        if county.starts_with("02") || county.starts_with("15") || !self.0.contains_key(county) {
            return None;
        }
        let point = continental_point(longitude.parse().ok()?, latitude.parse().ok()?)?;
        Some(super::scene_point(point, self.1, BASE_HEIGHT + 5.0))
    }

    /// The name of `county`, where the game draws it.
    fn drawn(&self, county: CountyGeoid) -> Option<&str> {
        self.0
            .get_key_value(county.as_str())
            .map(|(geoid, _)| geoid.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct RelationKey {
    supplier: String,
    buyer: String,
    good: String,
    unit: String,
}

#[derive(Clone)]
struct CountyRelationship {
    key: RelationKey,
    from: Vec3,
    to: Vec3,
    caption: String,
    outbound: bool,
    internal: bool,
    physical: Vec<(RoadSegment, [Vec3; 2])>,
    physical_missing: bool,
}

struct RelationshipProjection {
    rows: Vec<CountyRelationship>,
    total: usize,
    available: bool,
}

fn declared_relations(
    snapshot: &ProductionSnapshot,
    selected_site: &str,
    material: Option<&MaterialGoodKey>,
) -> BTreeMap<RelationKey, (String, String)> {
    crate::material_relations::declared_material_relations(snapshot)
        .filter(|relation| {
            (relation.supplier == selected_site || relation.buyer == selected_site)
                && material.is_none_or(|good| {
                    relation.good_id == good.good_id && relation.unit_id == good.unit_id
                })
        })
        .map(|relation| {
            (
                RelationKey {
                    supplier: relation.supplier.to_owned(),
                    buyer: relation.buyer.to_owned(),
                    good: relation.good_id.to_owned(),
                    unit: relation.unit_id.to_owned(),
                },
                (relation.good.to_owned(), relation.unit.to_owned()),
            )
        })
        .collect()
}

fn county_label(name: &str) -> &str {
    // Keep the public atlas name; omit only its known Michigan county suffix.
    name.strip_suffix(" County, MI").unwrap_or(name)
}

fn relation_roads(
    snapshot: &ProductionSnapshot,
    definitions: &PhysicalRouteIndex<'_>,
    key: &RelationKey,
    edges: Option<&BTreeMap<&str, &ProductionPhysicalEdge>>,
    origin: Vec2,
) -> Option<RoadSegments> {
    let ids: BTreeSet<_> = snapshot
        .routes
        .iter()
        .filter(|route| {
            route.supplier_site_id == key.supplier
                && route.buyer_site_id == key.buyer
                && route.good_id == key.good
                && route.unit_id == key.unit
        })
        .filter_map(|route| definitions.get(route))
        .flat_map(|route| route.physical_edge_ids.iter().map(SharedText::as_str))
        .collect();
    if ids.is_empty() {
        return Some(BTreeMap::new());
    }
    let edges = edges?;
    let selected: Option<Vec<_>> = ids.into_iter().map(|id| edges.get(id).copied()).collect();
    projected_segments(selected?, origin)
}

fn project(
    frame: &ObserverFrame,
    session: &ObserverSession,
    selected: Option<CountyGeoid>,
    anchors: &CountyAnchors,
    selected_site: Option<&str>,
    material: Option<&MaterialGoodKey>,
) -> RelationshipProjection {
    let snapshot = disclosed_snapshot(frame, session);
    let mut result = RelationshipProjection {
        rows: Vec::new(),
        total: 0,
        available: snapshot.is_some(),
    };
    let (Some(snapshot), Some(county), Some(selected_site)) = (
        snapshot,
        selected.and_then(|county| anchors.drawn(county)),
        selected_site,
    ) else {
        return result;
    };
    let Ok(definitions) = PhysicalRouteIndex::try_new(snapshot) else {
        result.available = false;
        return result;
    };
    let sites: BTreeMap<_, _> = snapshot
        .sites
        .iter()
        .map(|site| (site.id.as_str(), site))
        .collect();
    if sites
        .get(selected_site)
        .is_none_or(|site| !site.is_in_county(county))
    {
        return result;
    }
    let edges = physical_index(snapshot);
    for (key, (good, unit)) in declared_relations(snapshot, selected_site, material) {
        let (Some(supplier), Some(buyer)) = (
            sites.get(key.supplier.as_str()),
            sites.get(key.buyer.as_str()),
        ) else {
            continue;
        };
        if !supplier.is_in_county(county) && !buyer.is_in_county(county) {
            continue;
        }
        let (Some(supplier_county), Some(buyer_county)) =
            (supplier.county_geoid(), buyer.county_geoid())
        else {
            continue;
        };
        let (Some(from), Some(to)) = (
            anchors.0.get(&supplier_county),
            anchors.0.get(&buyer_county),
        ) else {
            continue;
        };
        result.total += 1;
        if result.rows.len() == MAX_RELATIONSHIPS {
            continue;
        }
        let outbound = supplier.is_in_county(county);
        let physical = relation_roads(snapshot, &definitions, &key, edges.as_ref(), anchors.1);
        let physical_missing = physical.is_none();
        result.rows.push(CountyRelationship {
            key,
            from: from.position,
            to: to.position,
            caption: format!(
                "{} -> {}\n{} | {}",
                county_label(&from.name),
                county_label(&to.name),
                good,
                unit
            ),
            outbound,
            internal: supplier.location == buyer.location,
            physical: physical.unwrap_or_default().into_iter().collect(),
            physical_missing,
        });
    }
    result
}

#[derive(Component)]
struct RelationshipEntity;

#[derive(Component)]
struct RelationshipLabel {
    anchor: Option<Vec3>,
    order: usize,
    credit: bool,
}

#[derive(Component)]
struct RelationshipJump {
    context: ObservationContext,
    selected_county: CountyGeoid,
    key: RelationKey,
}

#[derive(Resource, Default)]
struct RelationshipScope(Option<(ObservationContext, Option<CountyGeoid>)>);

#[derive(Resource)]
struct RelationshipAssets {
    segment: Handle<Mesh>,
    inbound: Handle<StandardMaterial>,
    outbound: Handle<StandardMaterial>,
    captured: Handle<StandardMaterial>,
}

fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.insert_resource(RelationshipAssets {
        segment: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        inbound: materials.add(StandardMaterial {
            base_color: theme::BLUE,
            unlit: true,
            ..default()
        }),
        outbound: materials.add(StandardMaterial {
            base_color: theme::COPPER,
            unlit: true,
            ..default()
        }),
        captured: materials.add(StandardMaterial {
            base_color: theme::GRAY.with_alpha(0.45),
            alpha_mode: AlphaMode::Blend,
            unlit: true,
            ..default()
        }),
    });
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
enum RoadBatch {
    Selected,
    Captured,
}

fn road_mesh(segments: &RoadSegments, width: f32) -> Option<Mesh> {
    let mut positions = Vec::new();
    for [from, to] in segments.values() {
        let delta = *to - *from;
        if delta.length_squared() <= f32::EPSILON {
            continue;
        }
        let side = delta.cross(Vec3::Y).normalize_or_zero() * (width * 0.5);
        positions.extend(
            [
                *from - side,
                *from + side,
                *to + side,
                *from - side,
                *to + side,
                *to - side,
            ]
            .map(|point| point.to_array()),
        );
    }
    if positions.is_empty() {
        return None;
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(
        Mesh::ATTRIBUTE_NORMAL,
        vec![[0.0, 1.0, 0.0]; positions.len()],
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    Some(mesh)
}

fn spawn_road_batch(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    material: &Handle<StandardMaterial>,
    segments: &RoadSegments,
    batch: RoadBatch,
) -> bool {
    let Some(mesh) = road_mesh(
        segments,
        if batch == RoadBatch::Selected {
            1.8
        } else {
            0.6
        },
    ) else {
        return false;
    };
    commands.spawn((
        Mesh3d(meshes.add(mesh)),
        MeshMaterial3d(material.clone()),
        Transform::from_translation(if batch == RoadBatch::Captured {
            Vec3::NEG_Y * 2.0
        } else {
            Vec3::ZERO
        }),
        RenderLayers::layer(MAP_LAYER),
        Pickable::IGNORE,
        RelationshipEntity,
        batch,
        DeclaredSurface::new(SurfaceId::ObserverProduction),
    ));
    true
}

fn spawn_road_credit(commands: &mut Commands) {
    commands
        .spawn(label_bundle(ROAD_CREDIT.to_owned(), None, 0, theme::GRAY))
        .insert((
            RelationshipLabel {
                anchor: None,
                order: 0,
                credit: true,
            },
            TextFont {
                font_size: FontSize::Px(13.0),
                ..default()
            },
            ZIndex(13),
            Pickable::IGNORE,
        ));
}

fn connection_points(from: Vec3, to: Vec3) -> [Vec3; 5] {
    if from == to {
        return [
            from,
            from + Vec3::new(18.0, 12.0, 0.0),
            from + Vec3::new(18.0, 18.0, 18.0),
            from + Vec3::new(0.0, 12.0, 18.0),
            to,
        ];
    }
    // Opposite-direction declarations lie on opposite sides of the centroid
    // chord. The bend is a legibility device, not transport geography.
    let side = (to - from).cross(Vec3::Y).normalize_or_zero() * 14.0;
    [
        from,
        from.lerp(to, 0.25) + side + Vec3::Y * 12.0,
        from.lerp(to, 0.5) + side + Vec3::Y * 18.0,
        from.lerp(to, 0.75) + side + Vec3::Y * 12.0,
        to,
    ]
}

pub(super) fn payment_ribbon(from: Vec3, to: Vec3, width: f32) -> Option<Mesh> {
    freight_ribbon(from, to, width, false)
}

pub(super) fn freight_ribbon(from: Vec3, to: Vec3, width: f32, dashed: bool) -> Option<Mesh> {
    let points = connection_points(from, to);
    let mut pieces = RoadSegments::new();
    for (i, pair) in (0_i64..).zip(points.windows(2)) {
        if dashed {
            for (j, (from, to)) in (0_i64..).zip(dashed_segments(pair[0], pair[1])) {
                pieces.insert(RoadSegment([[i, j], [i, j + 1]]), [from, to]);
            }
        } else {
            pieces.insert(RoadSegment([[i, 0], [i, 1]]), [pair[0], pair[1]]);
        }
    }
    let forward = (points[4] - points[3]).normalize_or_zero();
    let tip = points[3].lerp(points[4], 0.7);
    let side = forward.cross(Vec3::Y).normalize_or_zero() * (3.0 + width);
    for (i, wing) in [(4, side), (5, -side)] {
        pieces.insert(
            RoadSegment([[i, 0], [i, 1]]),
            [tip - forward * (6.0 + 2.0 * width) + wing, tip],
        );
    }
    road_mesh(&pieces, width)
}

fn segment(
    commands: &mut Commands,
    assets: &RelationshipAssets,
    material: &Handle<StandardMaterial>,
    from: Vec3,
    to: Vec3,
) {
    let delta = to - from;
    if delta.length_squared() <= f32::EPSILON {
        return;
    }
    commands.spawn((
        Mesh3d(assets.segment.clone()),
        MeshMaterial3d(material.clone()),
        Transform::from_translation((from + to) * 0.5)
            .looking_to(delta, Vec3::Y)
            .with_scale(Vec3::new(1.8, 1.8, delta.length())),
        RenderLayers::layer(MAP_LAYER),
        Pickable::IGNORE,
        RelationshipEntity,
        DeclaredSurface::new(SurfaceId::ObserverProduction),
    ));
}

fn dashed_segments(from: Vec3, to: Vec3) -> [(Vec3, Vec3); 3] {
    [0.0, 1.0 / 3.0, 2.0 / 3.0].map(|start| (from.lerp(to, start), from.lerp(to, start + 0.23)))
}

fn spawn_connection(
    commands: &mut Commands,
    assets: &RelationshipAssets,
    relation: &CountyRelationship,
) -> Vec3 {
    if relation.physical_missing {
        return relation.from;
    }
    if !relation.physical.is_empty() {
        let points = &relation.physical[relation.physical.len() / 2].1;
        return points[0].lerp(points[1], 0.5);
    }
    let points = connection_points(relation.from, relation.to);
    let material = if relation.outbound {
        &assets.outbound
    } else {
        &assets.inbound
    };
    for pair in points.windows(2) {
        for (from, to) in dashed_segments(pair[0], pair[1]) {
            segment(commands, assets, material, from, to);
        }
    }
    let direction = (points[4] - points[3]).normalize_or_zero();
    let tip = points[3].lerp(points[4], 0.7);
    let side = direction.cross(Vec3::Y).normalize_or_zero() * 4.0;
    for wing in [side, -side] {
        segment(
            commands,
            assets,
            material,
            tip - direction * 8.0 + wing,
            tip,
        );
    }
    points[2]
}

fn label_bundle(caption: String, anchor: Option<Vec3>, order: usize, color: Color) -> impl Bundle {
    (
        Node {
            position_type: PositionType::Absolute,
            max_width: px(270),
            padding: UiRect::axes(px(10), px(5)),
            border: UiRect::left(px(4)),
            ..default()
        },
        BackgroundColor(theme::INK.with_alpha(0.92)),
        BorderColor::all(color),
        ZIndex(5),
        Visibility::Hidden,
        RelationshipEntity,
        RelationshipLabel {
            anchor,
            order,
            credit: false,
        },
        DeclaredSurface::new(SurfaceId::ObserverProduction),
        Text::new(caption),
        TextFont {
            font_size: FontSize::Px(15.0),
            ..default()
        },
        TextColor(theme::PAPER),
        ObserverFontRole::Body,
    )
}

#[derive(SystemParam)]
struct RelationshipObservation<'w> {
    atlas: Option<Res<'w, CountyAtlas>>,
    frame: Res<'w, ObserverFrame>,
    session: Res<'w, ObserverSession>,
    selected: Res<'w, Selection>,
    anchors: Res<'w, CountyAnchors>,
    ui: Res<'w, ObserverUiState>,
    position: Navigation<'w>,
}

impl RelationshipObservation<'_> {
    fn selected_place(&self) -> Option<(&str, &str)> {
        self.atlas
            .as_ref()
            .and_then(|atlas| self.selected.drawn(atlas))
            .map(|county| (county.fips, county.name))
            .or_else(|| {
                self.anchors
                    .0
                    .get_key_value(self.selected.county()?.as_str())
                    .map(|(geoid, anchor)| (geoid.as_str(), anchor.name.as_str()))
            })
    }
    fn changed(&self) -> bool {
        self.anchors.is_changed()
            || self.frame.is_changed()
            || self.ui.is_changed()
            || self.position.is_changed()
            || self.session.is_changed()
            || self.position.is_changed()
            || self.selected.is_changed()
    }
}

fn rebuild(
    mut commands: Commands,
    observation: RelationshipObservation,
    assets: Res<RelationshipAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut scope: ResMut<RelationshipScope>,
    old: Query<Entity, With<RelationshipEntity>>,
) {
    let current = (observation.session.context(), observation.selected.county());
    if scope.0.as_ref() == Some(&current) && !observation.changed() {
        return;
    }
    scope.0 = Some(current.clone());
    for entity in &old {
        commands.entity(entity).despawn();
    }
    if observation
        .position
        .scene(observation.session.organizer_enabled)
        != Workspace::Map
        || matches!(observation.ui.lens, crate::map_economy_lens::MapLens::Money)
        || observation.ui.road_layer == RoadLayer::EconomyNetwork
    {
        return;
    }
    let projection = project(
        &observation.frame,
        &observation.session,
        observation.selected.county(),
        &observation.anchors,
        observation.selected.site().filter(|id| {
            observation
                .frame
                .for_session(&observation.session)
                .and_then(|frame| frame.production.as_ref())
                .is_some_and(|snapshot| {
                    snapshot.sites.iter().any(|site| {
                        site.id == *id
                            && observation.selected.county().is_some_and(|county| {
                                observation.anchors.drawn(county).is_some()
                                    && site.is_in_county(county.as_str())
                            })
                    })
                })
        }),
        match &observation.ui.lens {
            crate::map_economy_lens::MapLens::Material { good, .. } => good.as_ref(),
            _ => None,
        },
    );
    let selected_roads: RoadSegments = projection
        .rows
        .iter()
        .flat_map(|relation| relation.physical.iter().copied())
        .collect();
    let network = if observation.ui.road_layer == RoadLayer::CapturedRoads {
        disclosed_snapshot(&observation.frame, &observation.session)
            .and_then(physical_index)
            .and_then(|edges| projected_segments(edges.into_values(), observation.anchors.1))
    } else {
        Some(RoadSegments::new())
    };
    let mut physical_drawn = spawn_road_batch(
        &mut commands,
        &mut meshes,
        &assets.inbound,
        &selected_roads,
        RoadBatch::Selected,
    );
    if let Some(network) = &network {
        let remaining = network
            .iter()
            .filter(|(key, _)| !selected_roads.contains_key(*key))
            .map(|(key, value)| (*key, *value))
            .collect();
        physical_drawn |= spawn_road_batch(
            &mut commands,
            &mut meshes,
            &assets.captured,
            &remaining,
            RoadBatch::Captured,
        );
    }
    if physical_drawn {
        spawn_road_credit(&mut commands);
    }
    let heading = relationship_heading(
        &projection,
        observation.selected.county(),
        observation.selected.site().is_some(),
        observation.ui.road_layer,
        network.as_ref(),
    );
    commands.spawn((
        label_bundle(heading, None, 1, theme::PAPER),
        Pickable::IGNORE,
    ));
    spawn_relationships(
        &mut commands,
        &assets,
        &projection,
        &current.0,
        observation.selected.county(),
    );
}

fn relationship_heading(
    projection: &RelationshipProjection,
    selected: Option<CountyGeoid>,
    cohort_selected: bool,
    layer: RoadLayer,
    network: Option<&RoadSegments>,
) -> String {
    let heading = if !projection.available {
        "Supply links unavailable in this observation.".to_owned()
    } else if selected.is_none() {
        "Select a county to trace its supply relationships.".to_owned()
    } else if !cohort_selected {
        "Choose a county cohort, then return to World to trace its shipment paths.".to_owned()
    } else if projection.total == 0 {
        "No disclosed supply links for this cohort and commodity selection.".to_owned()
    } else {
        format!(
            "Selected relationships: {} of {}\nSolid: captured roads · dashed: schematic",
            projection.rows.len(),
            projection.total
        )
    };
    match layer {
        RoadLayer::EconomyNetwork => "Economy network".into(),
        RoadLayer::SelectedPaths => format!("Selected paths\n{heading}"),
        RoadLayer::CapturedRoads if network.is_none_or(BTreeMap::is_empty) => format!("Captured roads unavailable in this observation.\n{heading}"),
        RoadLayer::CapturedRoads => format!("Captured roads / campaign physical route network\nSelected shipment paths highlighted\n{heading}"),
    }
}

fn spawn_relationships(
    commands: &mut Commands,
    assets: &RelationshipAssets,
    projection: &RelationshipProjection,
    context: &ObservationContext,
    selected: Option<CountyGeoid>,
) {
    for (index, relation) in projection.rows.iter().enumerate() {
        let anchor = spawn_connection(commands, assets, relation);
        let caption = if relation.physical_missing {
            format!(
                "{}\nCaptured physical geometry unavailable",
                relation.caption
            )
        } else if relation.internal {
            format!("{}\nWithin this county | P for Work", relation.caption)
        } else {
            format!(
                "{}\n{}",
                if relation.outbound {
                    "OUT / SUPPLIES"
                } else {
                    "IN / DEPENDS ON"
                },
                relation.caption
            )
        };
        let mut label = commands.spawn(label_bundle(
            caption,
            Some(anchor),
            index + 2,
            if relation.outbound {
                theme::COPPER
            } else {
                theme::BLUE
            },
        ));
        if relation.internal {
            label.insert(Pickable::IGNORE);
        } else if let Some(selected_county) = selected {
            label.insert((
                ui::pressable(),
                RelationshipJump {
                    context: context.clone(),
                    selected_county,
                    key: relation.key.clone(),
                },
            ));
        }
    }
}

fn jump_target(
    jump: &RelationshipJump,
    frame: &ObserverFrame,
    session: &ObserverSession,
    selected: Option<CountyGeoid>,
    anchors: &CountyAnchors,
) -> Option<CountyGeoid> {
    if !session.accepts(&jump.context) || selected != Some(jump.selected_county) {
        return None;
    }
    // Revalidate the exact disclosed relation, independently of which six
    // labels another material filter would have placed on its first page.
    let snapshot = disclosed_snapshot(frame, session)?;
    if !crate::material_relations::declared_material_relations(snapshot).any(|relation| {
        relation.supplier == jump.key.supplier
            && relation.buyer == jump.key.buyer
            && relation.good_id == jump.key.good
            && relation.unit_id == jump.key.unit
    }) {
        return None;
    }
    let supplier = snapshot
        .sites
        .iter()
        .find(|site| site.id == jump.key.supplier)?;
    let buyer = snapshot
        .sites
        .iter()
        .find(|site| site.id == jump.key.buyer)?;
    if supplier.location == buyer.location {
        return None;
    }
    let county = anchors.drawn(selected?)?;
    let destination = if supplier.is_in_county(county) {
        buyer.county_geoid()?
    } else if buyer.is_in_county(county) {
        supplier.county_geoid()?
    } else {
        return None;
    };
    anchors.drawn(destination.parse().ok()?)?.parse().ok()
}

fn input(
    buttons: Query<(&Interaction, &RelationshipJump), Changed<Interaction>>,
    frame: Res<ObserverFrame>,
    session: Res<ObserverSession>,
    anchors: Res<CountyAnchors>,
    navigation: Navigation,
    view: Navigation,
    mut selected: ResMut<Selection>,
) {
    if view.workspace() != Some(Workspace::Map) || !navigation.world_clear() {
        return;
    }
    for (interaction, jump) in &buttons {
        if *interaction != Interaction::Pressed {
            continue;
        }
        if let Some(target) = jump_target(jump, &frame, &session, selected.county(), &anchors) {
            selected.stand_in(Some(target));
        }
    }
}

type RelationshipLabels<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static RelationshipLabel,
        &'static ComputedNode,
        &'static mut Node,
        &'static mut Visibility,
    ),
>;

#[derive(SystemParam)]
struct LabelPlacement<'w, 's> {
    position: Navigation<'w>,
    viewport: Res<'w, ObserverViewport>,
    scale: Res<'w, UiScale>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera: Query<'w, 's, (&'static Camera, &'static Transform), With<ObserverMapCamera>>,
    labels: RelationshipLabels<'w, 's>,
}

fn place_labels(mut placement: LabelPlacement) {
    let active =
        placement.position.workspace() == Some(Workspace::Map) && placement.position.world_live();
    let mut order: Vec<_> = placement
        .labels
        .iter()
        .map(|(entity, label, ..)| (label.order, entity))
        .collect();
    order.sort_by_key(|(order, _)| *order);
    let mut occupied = Vec::new();
    for (_, entity) in order {
        let Ok((_, label, computed, mut node, mut visibility)) = placement.labels.get_mut(entity)
        else {
            continue;
        };
        let rect = if active && (label.credit || placement.position.world_clear()) {
            match (
                placement.viewport.0,
                placement.camera.single(),
                placement.windows.single(),
            ) {
                (Some(bounds), Ok((camera, transform)), Ok(window)) => {
                    let size = computed.size() / window.scale_factor();
                    if size.x <= 0.0 || size.y <= 0.0 {
                        None
                    } else if label.credit {
                        Some(Rect::from_corners(
                            bounds.max - size - Vec2::splat(8.0),
                            bounds.max - Vec2::splat(8.0),
                        ))
                    } else if let Some(anchor) = label.anchor {
                        camera
                            .world_to_viewport(&GlobalTransform::from(*transform), anchor)
                            .ok()
                            .and_then(|anchor| {
                                production_layout::place_label(anchor, bounds, size, &occupied)
                            })
                    } else {
                        Some(Rect::from_corners(
                            Vec2::new(bounds.max.x - size.x - 8.0, bounds.min.y + 8.0),
                            Vec2::new(bounds.max.x - 8.0, bounds.min.y + size.y + 8.0),
                        ))
                    }
                }
                _ => None,
            }
        } else {
            None
        };
        visibility.set_if_neq(if rect.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if let Some(rect) = rect {
            let (left, top) = (
                px(rect.min.x / placement.scale.0),
                px(rect.min.y / placement.scale.0),
            );
            if node.left != left || node.top != top {
                node.left = left;
                node.top = top;
            }
            occupied.push(rect);
        }
    }
}

pub(super) fn install(app: &mut App) {
    network::install(app);
    app.init_resource::<RelationshipScope>()
        .add_systems(Startup, setup)
        .add_systems(Update, input.in_set(ObserverSet::Input))
        .add_systems(Update, rebuild.in_set(ObserverSet::Paint))
        .add_systems(Update, place_labels.after(super::sync_camera));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::class_graph::read;
    use crate::map_economy_lens::MaterialGoodKey;
    use crate::map_economy_lens::MaterialLensKind;
    use crate::navigation::Place;
    use crate::navigation::{support, NavigationPlugin, NavigationSnapshot, PopoverKind};
    use crate::observer::Perspective;
    use crate::observer::SessionPhase;
    use crate::observer_map3d::scene::projection_fixture;
    use crate::observer_map3d::MapOrbit;
    use crate::selection;
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};
    use babylon_persistence::production_observation::{ProductionInput, ProductionSite};
    use serde_json::Value;
    use uuid::Uuid;

    #[test]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "Probe degrees are range-checked before E7 rounding; expected projected coordinates use the renderer's f32 display precision."
    )]
    fn captured_geographic_shapes_use_the_atlas_projection_and_reject_invalid_coordinates() {
        let fixture: Value = serde_json::from_str(include_str!(
            "../tests/fixtures/michigan_atlas_land_probes.json"
        ))
        .expect("the authored JSON matches the declared schema");
        for probe in fixture["probes"]
            .as_array()
            .expect("the JSON fixture field is an array")
        {
            let longitude_degrees = probe["epsg4269"][0]
                .as_f64()
                .expect("the JSON fixture field is a number");
            let latitude_degrees = probe["epsg4269"][1]
                .as_f64()
                .expect("the JSON fixture field is a number");
            assert!((-180.0..=180.0).contains(&longitude_degrees));
            assert!((-90.0..=90.0).contains(&latitude_degrees));
            let projected = [
                probe["epsg5070"][0]
                    .as_f64()
                    .expect("the JSON fixture field is a number"),
                probe["epsg5070"][1]
                    .as_f64()
                    .expect("the JSON fixture field is a number"),
            ];
            assert!(projected
                .iter()
                .all(|value| value.is_finite() && value.abs() <= f64::from(f32::MAX)));
            let longitude = (longitude_degrees * 10_000_000.0).round() as i64;
            let latitude = (latitude_degrees * 10_000_000.0).round() as i64;
            let expected = Vec2::new(projected[0] as f32, projected[1] as f32);
            assert!(
                geographic_map_point([longitude, latitude])
                    .expect(
                        "the fixture call `geographic_map_point` succeeds for the authored inputs"
                    )
                    .distance(expected)
                    < 1.0,
                "atlas probe {}",
                probe["label"]
            );
        }
        assert!(geographic_map_point([i64::MAX, 0]).is_none());
        assert!(geographic_map_point([0, 900_000_001]).is_none());
    }

    #[test]
    fn schematic_segments_have_visible_gaps_and_preserve_direction() {
        let segments = dashed_segments(Vec3::ZERO, Vec3::X * 90.0);
        for pair in segments.windows(2) {
            assert!(pair[0].0.x < pair[0].1.x);
            assert!(pair[0].1.x < pair[1].0.x);
        }
        assert!(segments[2].1.x < 90.0);
        let reversed = dashed_segments(Vec3::X * 90.0, Vec3::ZERO);
        assert!(reversed.iter().all(|(from, to)| from.x > to.x));
    }

    fn site(id: &str, county: &str) -> ProductionSite {
        ProductionSite {
            function: "manufacturing".into(),
            id: id.into(),
            location: format!("county:{county}")
                .parse()
                .expect("the authored literal parses as the declared type"),
            name: format!("{id} county cohort"),
            industry_code: Some("331".into()),
            observed_employment: None,
            inventory: Vec::new(),
            roles: vec![
                babylon_persistence::production_observation::ProductionSiteRole::Production,
            ],
            sector_code: Some("31-33".into()),
            processes: vec![
                babylon_persistence::production_observation::ProductionProcess {
                    id: "fixture-process".into(),
                    name: "Fixture process".into(),
                    output_good_id: "steel".into(),
                    output_unit_id: "kg".into(),
                    output_good: "steel".into(),
                    output_unit: "kg".into(),
                    output_per_batch: 1,
                    available_batches: 0,
                    planned_batches: None,
                    produced_batches: None,
                    inputs: Vec::new(),
                    labor: Vec::new(),
                },
            ],
        }
    }

    pub(super) fn fixture() -> (ObserverSession, ObserverFrame, CountyAnchors) {
        let mut session = ObserverSession::new(CampaignId::from_uuid(Uuid::from_u128(1)));
        session.ready(3, Some("committed".into()));
        assert!(session.installed(&session.context()));
        let supplier = site("a", "26163");
        let mut buyer = site("b", "26099");
        for (good, unit) in [("steel", "kg"), ("ore", "tonne")] {
            buyer.processes[0].inputs.push(ProductionInput {
                good_id: good.into(),
                unit_id: unit.into(),
                good: good.into(),
                unit: unit.into(),
                quantity_per_batch: 7,
                on_hand: Some(2),
                supplier_site_ids: vec![supplier.id.clone()],
            });
        }
        let frame = ObserverFrame(
            Some(ObserverEconomySnapshot {
                campaign_id: session.campaign.as_uuid().to_string(),
                resolve_tick: 3,
                foundation_digest: "foundation".into(),
                nominal_world_hash: None,
                tick_content_hash: Some("committed".into()),
                envelope_digest: None,
                visibility: ObserverVisibility::FullObserver,
                counties: Vec::new(),
                production: Some(ProductionSnapshot {
                    physical_routes: vec![],

                    household_accounts: Vec::new(),
                    household_service_accounts: Vec::new(),
                    goods_price_accounts: Vec::new(),
                    maintenance_account: None,
                    content_authority_sha256: "a".repeat(64),
                    road_source: None,
                    physical_edges: Vec::new(),
                    merchant_handling_accounts: Vec::new(),
                    final_demand_accounts: Vec::new(),
                    freight_capacity_accounts: Vec::new(),
                    freight_order_definitions: Vec::new(),
                    material_balance: None,
                    labor_accounts: Vec::new(),
                    staffing_accounts: Vec::new(),
                    scenario_label: "fixture".into(),
                    duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 },
                    sites: vec![supplier, buyer, site("unrelated", "26161")],
                    routes: Vec::new(),
                    freight: Vec::new(),
                    events: Vec::new(),
                    observed_contexts: Vec::new(),
                    national_observed_contexts: Vec::new(),
                    process_attributions: Vec::new(),
                    workplace_causes: Vec::new(),
                    value_against_price: None,
                    provenance: Vec::new(),
                }),
            }),
            None,
        );
        let anchors = CountyAnchors(
            [
                (
                    "26163".into(),
                    CountyAnchor {
                        name: "Wayne County, MI".into(),
                        position: Vec3::new(0.0, CONNECTION_HEIGHT, 0.0),
                    },
                ),
                (
                    "26099".into(),
                    CountyAnchor {
                        name: "Macomb County, MI".into(),
                        position: Vec3::new(40.0, CONNECTION_HEIGHT, 10.0),
                    },
                ),
                (
                    "26161".into(),
                    CountyAnchor {
                        name: "Washtenaw County, MI".into(),
                        position: Vec3::new(-40.0, CONNECTION_HEIGHT, 5.0),
                    },
                ),
            ]
            .into(),
            Vec2::ZERO,
        );
        (session, frame, anchors)
    }

    #[test]
    fn county_overview_waits_for_an_explicit_cohort_before_drawing_shipments() {
        let wayne = Some(read::wayne());
        let (session, frame, anchors) = fixture();
        let overview = project(&frame, &session, wayne, &anchors, None, None);
        assert!(overview.available);
        assert!(overview.rows.is_empty());
        assert_eq!(overview.total, 0);
        let selected = project(&frame, &session, wayne, &anchors, Some("a"), None);
        assert_eq!(selected.total, 2);
        assert!(
            project(
                &frame,
                &session,
                Some(selection::support::macomb()),
                &anchors,
                Some("a"),
                None
            )
            .rows
            .is_empty(),
            "moving to another county clears the previous cohort's paths"
        );
    }

    #[test]
    fn selected_incident_dependencies_keep_goods_units_and_direction_separate() {
        let wayne = Some(read::wayne());
        let (session, mut frame, anchors) = fixture();
        let rows = project(&frame, &session, wayne, &anchors, Some("a"), None);
        assert_eq!(rows.total, 2);
        assert!(rows.rows.iter().all(|row| row.outbound));
        assert_eq!(rows.rows[0].caption, "Wayne -> Macomb\nore | tonne");
        assert_eq!(rows.rows[1].caption, "Wayne -> Macomb\nsteel | kg");
        assert!(rows.rows.iter().all(|row| row.caption.lines().count() == 2));
        let keys: Vec<_> = rows.rows.iter().map(|row| row.key.clone()).collect();
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites
            .reverse();
        assert_eq!(
            project(&frame, &session, wayne, &anchors, Some("a"), None)
                .rows
                .iter()
                .map(|row| row.key.clone())
                .collect::<Vec<_>>(),
            keys
        );
        let inbound = project(
            &frame,
            &session,
            Some(selection::support::macomb()),
            &anchors,
            Some("b"),
            None,
        );
        assert!(inbound.rows.iter().all(|row| !row.outbound));
        assert_eq!(
            project(
                &frame,
                &session,
                Some(selection::support::washtenaw()),
                &anchors,
                None,
                None
            )
            .total,
            0
        );
    }

    fn set_captured_shared_path(snapshot: &mut ProductionSnapshot) {
        use babylon_persistence::production_observation::{
            ProductionPhysicalEdge, ProductionRoute, ProductionRouteTransport,
        };

        snapshot.physical_edges = vec![ProductionPhysicalEdge {
            id: "road".into(),
            shape_e7: vec![[-830_000_000, 423_000_000], [-829_900_000, 423_100_000]],
            distance_mm: 1_500_000,
        }];
        snapshot.physical_routes = vec![
            babylon_persistence::production_observation::PhysicalRouteDefinition {
                id: "supply-road".into(),
                travel_periods: 1,
                stages: vec![
                    babylon_persistence::production_observation::ProductionRouteStage {
                        stage_index: 0,
                        travel_periods: 1,
                        capacity_ids: vec!["fixture-capacity".into()],
                    },
                ],
                transport_kind: ProductionRouteTransport::Staged,
                physical_edge_ids: vec!["road".into(), "road".into()],
                distance_mm: Some(3_000_000),
            },
        ];
        snapshot.routes = vec![ProductionRoute {
            physical_route_id: "supply-road".into(),
            id: "supply-road".into(),
            supplier_site_id: "a".into(),
            buyer_site_id: "b".into(),
            good_id: "steel".into(),
            unit_id: "kg".into(),
            good: "steel".into(),
            unit: "kg".into(),
            grams_per_unit: 1000,
            ordered: 10,
            shipped: 5,
            delivered: 0,
            lost: 0,
            realized: 0,
            backlog: 10,
        }];
        let mut reversed = snapshot.physical_edges[0].clone();
        reversed.id = "road-reversed".into();
        reversed.shape_e7.reverse();
        snapshot.physical_edges.push(reversed);
        snapshot.physical_routes[0]
            .physical_edge_ids
            .push("road-reversed".into());
    }

    #[test]
    fn selected_physical_path_uses_captured_edges_and_exact_material_identity() {
        let wayne = Some(read::wayne());
        let (session, mut frame, anchors) = fixture();
        let snapshot = frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        set_captured_shared_path(snapshot);
        let filter = MaterialGoodKey {
            good_id: "steel".into(),
            unit_id: "kg".into(),
        };
        let projected = project(&frame, &session, wayne, &anchors, Some("a"), Some(&filter));
        assert_eq!(projected.rows.len(), 1);
        assert_eq!(
            projected.rows[0].physical.len(),
            1,
            "shared or reversed captured geometry is drawn once, independent of edge IDs"
        );
        assert!(!projected.rows[0].physical_missing);
        assert_eq!(
            projected.rows[0].physical[0].0,
            RoadSegment([[-830_000_000, 423_000_000], [-829_900_000, 423_100_000]])
        );
        let other_unit = MaterialGoodKey {
            unit_id: "tonne".into(),
            ..filter.clone()
        };
        assert!(project(
            &frame,
            &session,
            wayne,
            &anchors,
            Some("a"),
            Some(&other_unit)
        )
        .rows
        .is_empty());
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .physical_edges
            .clear();
        let missing = project(&frame, &session, wayne, &anchors, Some("a"), Some(&filter));
        assert!(missing.rows[0].physical_missing);
        assert!(
            missing.rows[0].physical.is_empty(),
            "missing captured geometry cannot become an invented road"
        );
    }

    pub(super) fn road_layer_app() -> App {
        let (session, mut frame, anchors) = fixture();
        let snapshot = frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        let points = [
            [-830_000_000, 423_000_000],
            [-829_900_000, 423_100_000],
            [-829_800_000, 423_200_000],
            [-829_700_000, 423_300_000],
        ];
        for (id, shape) in [
            ("road", points.to_vec()),
            ("reverse", points.into_iter().rev().collect()),
            ("overlap", points[1..3].to_vec()),
            ("branch", vec![points[2], [-829_500_000, 423_200_000]]),
        ] {
            snapshot.physical_edges.push(ProductionPhysicalEdge {
                id: id.into(),
                shape_e7: shape,
                distance_mm: 1_000_000,
            });
        }
        let mut shared = crate::production_freight::tests::fixture();
        let mut route = shared.routes.remove(0);
        let mut physical = shared.physical_routes.remove(0);
        route.id = "road-route".into();
        route.supplier_site_id = "a".into();
        route.buyer_site_id = "b".into();
        route.good_id = "steel".into();
        route.good = "Steel".into();
        physical.physical_edge_ids = vec!["road".into(), "reverse".into(), "overlap".into()];
        let mut other = route.clone();
        other.id = "other-route".into();
        other.buyer_site_id = "unrelated".into();
        other.good_id = "ore".into();
        other.unit_id = "tonne".into();
        let mut other_physical = physical.clone();
        other_physical.id = "other-physical".into();
        other.physical_route_id = other_physical.id.clone();
        other_physical.physical_edge_ids = vec!["branch".into()];
        snapshot.physical_routes = vec![physical, other_physical];
        snapshot.routes = vec![route, other];
        let mut app = App::new();
        crate::visual_assets::install_test_assets(&mut app);
        app.insert_resource(session)
            .insert_resource(frame)
            .insert_resource(anchors)
            .insert_resource(Selection::of_county(Some(read::wayne())))
            .add_plugins(NavigationPlugin)
            .insert_resource(ObserverUiState {
                road_layer: RoadLayer::SelectedPaths,
                lens: crate::map_economy_lens::MapLens::Material {
                    kind: MaterialLensKind::OnHand,
                    good: Some(MaterialGoodKey {
                        good_id: "steel".into(),
                        unit_id: "kg".into(),
                    }),
                },
                ..default()
            })
            .init_resource::<RelationshipScope>()
            .init_resource::<Assets<Mesh>>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_systems(Startup, setup)
            .add_systems(Update, rebuild);
        app.world_mut().resource_mut::<Selection>().pick_here("a");
        support::put_at(&mut app, NavigationSnapshot::in_game());
        network::install(&mut app);
        app.init_resource::<MapOrbit>()
            .init_resource::<ObserverViewport>()
            .init_resource::<UiScale>();
        app.finish();
        app.cleanup();
        app
    }

    fn road_batch_vertices(app: &mut App) -> Vec<(RoadBatch, usize)> {
        let handles: Vec<_> = app
            .world_mut()
            .query::<(&RoadBatch, &Mesh3d)>()
            .iter(app.world())
            .map(|(batch, mesh)| (*batch, mesh.0.clone()))
            .collect();
        let meshes = app.world().resource::<Assets<Mesh>>();
        handles
            .into_iter()
            .map(|(batch, handle)| {
                (
                    batch,
                    meshes
                        .get(&handle)
                        .expect("the fixture holds the addressed entry")
                        .count_vertices(),
                )
            })
            .collect()
    }

    #[test]
    fn world_waits_for_county_then_shows_direct_economy_without_a_cohort_selection() {
        let mut app = road_layer_app();
        *app.world_mut().resource_mut::<ObserverUiState>() = ObserverUiState::default();
        app.world_mut().resource_mut::<Selection>().stand_in(None);
        app.world_mut().resource_mut::<Selection>().let_go();
        app.update();
        assert!(
            app.world_mut()
                .query::<&Text>()
                .iter(app.world())
                .any(|text| text
                    .0
                    .contains("Select a county to inspect its direct suppliers and buyers")),
            "No county selection must not create an unbounded all-actor scene"
        );
        app.world_mut()
            .resource_mut::<Selection>()
            .stand_in(Some(read::wayne()));
        app.update();
        assert!(app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| {
                text.0.contains("Wayne County, MI + direct counterparts")
                    && text.0.contains("3 / 3 disclosed cohorts")
            }));
        assert!(app.world().resource::<Selection>().site().is_none());
    }

    #[test]
    fn road_layer_batches_deduplicated_network_and_keeps_selected_paths_highlighted() {
        let mut app = road_layer_app();
        app.world_mut().resource_mut::<Selection>().let_go();
        app.update();
        assert_eq!(road_batch_vertices(&mut app).len(), 0);
        app.world_mut().resource_mut::<ObserverUiState>().road_layer = RoadLayer::CapturedRoads;
        app.update();
        assert_eq!(road_batch_vertices(&mut app), [(RoadBatch::Captured, 24)]);
        app.world_mut().resource_mut::<ObserverUiState>().road_layer = RoadLayer::SelectedPaths;
        app.world_mut().resource_mut::<Selection>().pick_here("a");
        app.update();
        assert_eq!(road_batch_vertices(&mut app), [(RoadBatch::Selected, 18)]);
        app.world_mut().resource_mut::<ObserverUiState>().road_layer = RoadLayer::CapturedRoads;
        app.update();
        let batches = road_batch_vertices(&mut app);
        assert_eq!(
            batches.len(),
            2,
            "road segments share two batched mesh entities"
        );
        assert!(batches.contains(&(RoadBatch::Selected, 18)));
        assert!(
            batches.contains(&(RoadBatch::Captured, 6)),
            "selected segments are excluded from the muted network batch"
        );
        assert!(app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text
                .0
                .contains("Captured roads / campaign physical route network")
                && text.0.contains("Selected shipment paths highlighted")));
        app.world_mut()
            .resource_mut::<ObserverFrame>()
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .physical_edges
            .reverse();
        app.update();
        assert_eq!(road_batch_vertices(&mut app).len(), 2);
        support::show(&mut app, Place::entering(Workspace::Production));
        app.update();
        assert_eq!(road_batch_vertices(&mut app).len(), 0);
    }

    #[test]
    fn road_layer_removes_geometry_for_loading_error_preview_or_stale_observations() {
        for invalid in [
            "loading",
            "failed",
            "preview",
            "period",
            "campaign",
            "missing",
            "empty geometry",
        ] {
            let mut app = road_layer_app();
            app.world_mut().resource_mut::<ObserverUiState>().road_layer = RoadLayer::CapturedRoads;
            app.update();
            assert_eq!(road_batch_vertices(&mut app).len(), 2);
            assert_eq!(
                app.world_mut()
                    .query::<&Text>()
                    .iter(app.world())
                    .filter(|text| text.0
                        == "© OpenStreetMap contributors\nODbL · openstreetmap.org/copyright")
                    .count(),
                1
            );
            match invalid {
                "loading" => {
                    app.world_mut().resource_mut::<ObserverSession>().phase = SessionPhase::Loading;
                }
                "failed" => {
                    app.world_mut().resource_mut::<ObserverSession>().phase = SessionPhase::Failed;
                }
                "preview" => {
                    app.world_mut()
                        .resource_mut::<ObserverSession>()
                        .set_perspective(Perspective::PlayerKnowledge);
                    app.world_mut().resource_mut::<ObserverSession>().phase = SessionPhase::Ready;
                    app.world_mut()
                        .resource_mut::<ObserverFrame>()
                        .0
                        .as_mut()
                        .expect("the fixture set the optional field before this borrow")
                        .visibility = ObserverVisibility::KnownPreview;
                }
                "period" => {
                    app.world_mut()
                        .resource_mut::<ObserverFrame>()
                        .0
                        .as_mut()
                        .expect("the fixture set the optional field before this borrow")
                        .resolve_tick = 2;
                }
                "campaign" => {
                    app.world_mut()
                        .resource_mut::<ObserverFrame>()
                        .0
                        .as_mut()
                        .expect("the fixture set the optional field before this borrow")
                        .campaign_id = Uuid::from_u128(99).to_string();
                }
                "missing" => app.world_mut().resource_mut::<ObserverFrame>().0 = None,
                "empty geometry" => app
                    .world_mut()
                    .resource_mut::<ObserverFrame>()
                    .0
                    .as_mut()
                    .expect("the fixture set the optional field before this borrow")
                    .production
                    .as_mut()
                    .expect("the fixture set the optional field before this borrow")
                    .physical_edges
                    .clear(),
                _ => unreachable!(),
            }
            app.update();
            assert!(road_batch_vertices(&mut app).is_empty(), "{invalid}");
            assert!(
                !app.world_mut()
                    .query::<&Text>()
                    .iter(app.world())
                    .any(|text| text.0.contains("OpenStreetMap")),
                "{invalid}"
            );
        }
    }

    #[test]
    fn road_layer_uses_only_the_held_periods_captured_geometry() {
        let mut app = road_layer_app();
        app.world_mut().resource_mut::<ObserverUiState>().road_layer = RoadLayer::CapturedRoads;
        app.update();
        assert_eq!(road_batch_vertices(&mut app).len(), 2);
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .viewed_tick = 2;
        {
            let mut frame = app.world_mut().resource_mut::<ObserverFrame>();
            let snapshot = frame
                .0
                .as_mut()
                .expect("the fixture set the optional field before this borrow");
            snapshot.resolve_tick = 2;
            snapshot
                .production
                .as_mut()
                .expect("the fixture set the optional field before this borrow")
                .physical_edges
                .retain(|edge| edge.id != "branch");
        }
        app.update();
        assert_eq!(road_batch_vertices(&mut app), [(RoadBatch::Selected, 18)]);
        assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 3);
        assert_eq!(app.world().resource::<ObserverSession>().viewed_tick, 2);
    }

    #[test]
    fn road_layer_refuses_invalid_network_geometry_without_inventing_roads() {
        let mut app = road_layer_app();
        app.world_mut().resource_mut::<ObserverUiState>().road_layer = RoadLayer::CapturedRoads;
        app.world_mut()
            .resource_mut::<ObserverFrame>()
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .physical_edges
            .last_mut()
            .expect("the fixture sequence is non-empty")
            .shape_e7[0] = [i64::MAX, 0];
        app.update();
        assert_eq!(road_batch_vertices(&mut app), [(RoadBatch::Selected, 18)]);
        assert!(app
            .world_mut()
            .query::<&Text>()
            .iter(app.world())
            .any(|text| text
                .0
                .contains("Captured roads unavailable in this observation")));
    }

    #[test]
    fn compact_labels_preserve_unrecognized_public_names_without_inference() {
        let (session, frame, mut anchors) = fixture();
        anchors
            .0
            .get_mut("26163")
            .expect("the fixture holds the addressed entry")
            .name = "Disclosed district".into();
        assert_eq!(
            project(
                &frame,
                &session,
                Some(read::wayne()),
                &anchors,
                Some("a"),
                None
            )
            .rows[0]
                .caption,
            "Disclosed district -> Macomb\nore | tonne"
        );
        assert_eq!(county_label("Wayne County, NE"), "Wayne County, NE");
    }

    #[test]
    fn missing_disclosed_sites_or_county_anchors_never_create_endpoints() {
        let (session, mut frame, mut anchors) = fixture();
        anchors.0.remove("26099");
        assert_eq!(
            project(
                &frame,
                &session,
                Some(read::wayne()),
                &anchors,
                Some("a"),
                None
            )
            .total,
            0
        );
        let (_, _, anchors) = fixture();
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites
            .retain(|site| site.id != "a");
        assert_eq!(
            project(
                &frame,
                &session,
                Some(selection::support::macomb()),
                &anchors,
                Some("b"),
                None
            )
            .total,
            0
        );
    }

    #[test]
    fn scope_and_known_capability_clear_relationships_and_refuse_stale_navigation() {
        let macomb = Some(selection::support::macomb());
        let wayne = Some(read::wayne());
        let (mut session, mut frame, anchors) = fixture();
        let row = project(&frame, &session, wayne, &anchors, Some("a"), None)
            .rows
            .remove(0);
        let jump = RelationshipJump {
            context: session.context(),
            selected_county: read::wayne(),
            key: row.key,
        };
        assert_eq!(
            jump_target(&jump, &frame, &session, wayne, &anchors),
            macomb
        );
        assert_eq!(jump_target(&jump, &frame, &session, macomb, &anchors), None);
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .resolve_tick = 2;
        assert!(project(&frame, &session, wayne, &anchors, Some("a"), None)
            .rows
            .is_empty());
        assert_eq!(jump_target(&jump, &frame, &session, wayne, &anchors), None);
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .resolve_tick = 3;
        session.set_perspective(Perspective::PlayerKnowledge);
        assert!(!project(&frame, &session, wayne, &anchors, Some("a"), None).available);
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .visibility = ObserverVisibility::KnownPreview;
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production = None;
        assert!(!project(&frame, &session, wayne, &anchors, Some("a"), None).available);
        assert_eq!(jump_target(&jump, &frame, &session, wayne, &anchors), None);
        session.set_perspective(Perspective::FullObserver);
        let (_, valid, _) = fixture();
        frame = valid;
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .campaign_id = Uuid::from_u128(9).to_string();
        assert!(project(&frame, &session, wayne, &anchors, Some("a"), None)
            .rows
            .is_empty());
    }

    #[test]
    fn schematic_connections_preserve_direction_and_same_county_loops_without_motion() {
        let from = Vec3::new(0.0, CONNECTION_HEIGHT, 0.0);
        let to = Vec3::new(40.0, CONNECTION_HEIGHT, 0.0);
        let forward = connection_points(from, to);
        let reverse = connection_points(to, from);
        assert_eq!((forward[0], forward[4]), (from, to));
        assert_eq!((reverse[0], reverse[4]), (to, from));
        assert!(forward[2].z * reverse[2].z < 0.0);
        let internal = connection_points(from, from);
        assert_eq!((internal[0], internal[4]), (from, from));
        assert!(internal.windows(2).all(|pair| pair[0] != pair[1]));
        assert!(internal
            .iter()
            .chain(forward.iter())
            .all(|point| point.is_finite()));
    }

    #[test]
    fn display_bound_counts_only_valid_disclosed_relationships() {
        let (session, mut frame, anchors) = fixture();
        let input = frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .sites[1]
            .processes[0]
            .inputs[0]
            .clone();
        for index in 0..10 {
            let mut next = input.clone();
            next.good_id = format!("good-{index:02}");
            frame
                .0
                .as_mut()
                .expect("the fixture set the optional field before this borrow")
                .production
                .as_mut()
                .expect("the fixture set the optional field before this borrow")
                .sites[1]
                .processes[0]
                .inputs
                .push(next);
        }
        let projection = project(
            &frame,
            &session,
            Some(read::wayne()),
            &anchors,
            Some("a"),
            None,
        );
        assert_eq!(projection.total, 12);
        assert_eq!(projection.rows.len(), MAX_RELATIONSHIPS);
    }

    #[test]
    fn relationship_labels_follow_the_live_world_and_the_credit_survives_a_popover() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(NavigationPlugin)
            .insert_resource(ObserverViewport(Some(projection_fixture::VIEWPORT)))
            .insert_resource(UiScale(1.0))
            .add_systems(Update, place_labels);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut().spawn(projection_fixture::map_camera());
        let mut label = |anchor: Option<Vec3>, credit: bool| {
            app.world_mut()
                .spawn((
                    RelationshipLabel {
                        anchor,
                        order: usize::from(!credit),
                        credit,
                    },
                    ComputedNode {
                        size: Vec2::new(60.0, 20.0),
                        ..default()
                    },
                    Node::default(),
                    Visibility::Hidden,
                ))
                .id()
        };
        let credit = label(None, true);
        let anchored = label(Some(Vec3::ZERO), false);
        let placed = |app: &App, entity| {
            *app.world().get::<Visibility>(entity).expect("the label") == Visibility::Visible
        };
        for (position, credit_placed, anchored_placed) in [
            (NavigationSnapshot::warning(), false, false),
            (NavigationSnapshot::title_home(), false, false),
            (NavigationSnapshot::pause_menu(), false, false),
            (NavigationSnapshot::game_settings(), false, false),
            (
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
                true,
                false,
            ),
            (NavigationSnapshot::in_game(), true, true),
        ] {
            support::put_at(&mut app, position);
            app.update();
            assert_eq!(
                (placed(&app, credit), placed(&app, anchored)),
                (credit_placed, anchored_placed),
                "labels at {position:?}"
            );
        }
    }

    #[test]
    fn relationship_button_follows_county_only_in_the_visible_unblocked_map() {
        let wayne = Some(read::wayne());
        let (session, frame, anchors) = fixture();
        let key = project(&frame, &session, wayne, &anchors, Some("a"), None)
            .rows
            .remove(0)
            .key;
        let context = session.context();
        let mut app = App::new();
        app.insert_resource(session)
            .insert_resource(frame)
            .insert_resource(anchors)
            .insert_resource(Selection::of_county(wayne))
            .init_resource::<ObserverUiState>()
            .add_plugins(NavigationPlugin)
            .add_systems(Update, input);
        support::put_at(
            &mut app,
            NavigationSnapshot::in_game_at(Place::entering(Workspace::Production)),
        );
        let button = app
            .world_mut()
            .spawn((
                Interaction::Pressed,
                RelationshipJump {
                    context,
                    selected_county: read::wayne(),
                    key,
                },
            ))
            .id();
        app.update();
        assert_eq!(app.world().resource::<Selection>().county(), wayne);
        support::show(&mut app, Place::entering(Workspace::Map));
        for position in projection_fixture::covered_positions() {
            support::put_at(&mut app, position);
            app.world_mut()
                .get_mut::<Interaction>(button)
                .expect("the fixture world holds the addressed component")
                .set_changed();
            app.update();
            assert_eq!(
                app.world().resource::<Selection>().county(),
                wayne,
                "a press at {position:?} follows nothing"
            );
        }
        support::put_at(&mut app, NavigationSnapshot::in_game());
        app.world_mut()
            .get_mut::<Interaction>(button)
            .expect("the fixture world holds the addressed component")
            .set_changed();
        app.update();
        assert_eq!(
            app.world().resource::<Selection>().county(),
            Some(selection::support::macomb())
        );
        assert_eq!(support::position(&app).workspace(), Some(Workspace::Map));
        assert_eq!(app.world().resource::<ObserverSession>().durable_tick, 3);
    }
}
