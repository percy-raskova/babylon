//! The observer's geographic scene: actual county polygons, extruded solely as
//! a visual encoding of the selected observation. Heights are not terrain or
//! simulated buildings. All economic bytes come from the installed frame.

use crate::map::{CountyMapScope, UsState};
use babylon_kernel::geography::CountyGeoid;
use bevy::asset::RenderAssetUsages;
use bevy::camera::Viewport;
use bevy::ecs::system::SystemParam;
use bevy::input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll};
use bevy::mesh::PrimitiveTopology;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use crate::atlas::CountyAtlas;
use crate::county_palette;
use crate::map::{HoveredCounty, SelectedCounty};
use crate::map_economy_lens::MapLens;
use crate::map_soil;
use crate::navigation::{Navigation, Workspace};
use crate::observer::ObserverSession;
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::{
    grouped, ObserverCommand, ObserverFrame, ObserverUiState, ObserverViewport,
};
use crate::orbit::{self, OrbitRig, PointerDrag, PointerGesture};
use crate::organizer::{OrganizerClient, OrganizerInspector, OrganizerOverlay};
use crate::wiki::page::WikiPageCover;

#[path = "money_map.rs"]
pub(crate) mod money_map;
use self::level::{Framed, SceneLevel, Stand};
use self::money_map::MoneyView;

#[path = "map_level.rs"]
mod level;
#[path = "map_readiness.rs"]
pub(crate) mod readiness;
#[path = "map_relationships.rs"]
mod relationships;
#[path = "map_scene.rs"]
mod scene;
use crate::observer::ObservationContext;
use crate::tessellate::Tessellation;
use crate::ui::Interaction;
use bevy::ui_widgets::Button;
pub(crate) use relationships::CountyAnchors;
#[path = "map_symbols.rs"]
pub(crate) mod symbols;
use symbols::MapLabelExclusions;

const MAP_LAYER: usize = 2;
/// The render layer of the class hypergraph's scene. The production view draws on layer 1,
/// the map on layer 2 and the interface on layer 31.
pub(crate) const CLASSES_LAYER: usize = 3;
/// The render layer of the money and the work of the country (`circulation`).
pub(crate) const CIRCULATION_LAYER: usize = 4;
const METRES_TO_SCENE: f32 = 0.001;
const BASE_HEIGHT: f32 = 3.0;
const DATA_HEIGHT: f32 = 125.0;

pub(crate) const MAP_VIEW_HELP: &str = "Relationships keeps county slabs level. Dashed arrows are schematic dependencies, not physical route geometry. Economic lenses compare county readings by height; gray means unavailable or not modeled, while zero is a measured account. Heights never locate terrain, buildings or factories. Atlas: Michigan 2023 land; other domestic counties 2024 boundaries. Alaska and Hawaii are relocated insets.\nRight-drag orbit | middle-drag pan | wheel / +/- zoom | Home reset";

/// Identifies the observer's perspective map camera, separate from production.
#[derive(Component)]
pub struct ObserverMapCamera;

#[derive(Component)]
struct CountySlab {
    atlas_index: usize,
    fips: String,
    outline: Handle<StandardMaterial>,
}

#[derive(Component)]
struct MapLegend;

#[derive(Resource, Default)]
struct MapGeometry {
    extent: Vec2,
    origin: Vec2,
}

/// Camera motion is direct, without inertia or automatic drift. This also
/// keeps reduced-motion mode free of incidental movement.
#[derive(Resource, Clone, PartialEq)]
pub(crate) struct MapOrbit {
    rig: OrbitRig,
    fitted_distance: f32,
    /// The part of the organizer's scene the camera is fitted to; all the land when `None`.
    framed_extent: Option<Vec2>,
    /// The land of the map's level the camera was last framed for.
    framed: Option<Framed>,
}

impl Default for MapOrbit {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl MapOrbit {
    fn new(span: f32) -> Self {
        let distance = span * 1.7;
        Self {
            rig: OrbitRig::new(
                Vec3::new(0.0, DATA_HEIGHT * 0.25, 0.0),
                -0.2,
                0.88,
                distance,
            ),
            fitted_distance: distance,
            framed_extent: None,
            framed: None,
        }
    }

    fn transform(&self) -> Transform {
        self.rig.transform()
    }

    /// Takes a new fitted distance and keeps the player's zoom against it.
    fn fit(&mut self, distance: f32) {
        let zoom = self.rig.distance / self.fitted_distance;
        if distance.is_finite()
            && distance > 0.0
            && distance.to_bits() != self.fitted_distance.to_bits()
        {
            self.fitted_distance = distance;
            self.rig.distance = distance * zoom.clamp(0.08, 3.0);
        }
    }
}

#[derive(SystemParam)]
struct MapObservation<'w> {
    frame: Res<'w, ObserverFrame>,
    session: Res<'w, ObserverSession>,
    ui: Res<'w, ObserverUiState>,
    view: Navigation<'w>,
    selected: Res<'w, SelectedCounty>,
    hovered: Res<'w, HoveredCounty>,
    organizer: Option<Res<'w, OrganizerClient>>,
}

impl MapObservation<'_> {
    /// Whether the lens reads the organizer's page and that page may have changed.
    fn land_changed(&self) -> bool {
        let page = self.organizer.as_ref();
        self.ui.lens == MapLens::Soil && page.is_some_and(DetectChanges::is_changed)
    }
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "the cast feeds display geometry, where f64 approximation is invisible; the display value is range-checked before the f32 narrowing"
)]
fn height(value: Option<u64>, maximum: Option<u64>) -> f32 {
    let ratio = match (value, maximum) {
        (Some(value), Some(maximum)) if maximum > 0 => {
            (value as f64 / maximum as f64).clamp(0.0, 1.0)
        }
        _ => 0.0,
    };
    BASE_HEIGHT + DATA_HEIGHT * ratio as f32
}

fn scene_point(point: Vec2, origin: Vec2, y: f32) -> Vec3 {
    let point = (point - origin) * METRES_TO_SCENE;
    Vec3::new(point.x, y, -point.y)
}

fn push_triangle(positions: &mut Vec<[f32; 3]>, normals: &mut Vec<[f32; 3]>, points: [Vec3; 3]) {
    let normal = (points[1] - points[0]).cross(points[2] - points[0]);
    if let Some(normal) = normal.try_normalize() {
        positions.extend(points.map(|point| point.to_array()));
        normals.extend([normal.to_array(); 3]);
    }
}

/// Build one closed prism from the atlas's existing triangulation and every
/// exterior/hole boundary. No bounding-box approximation or invented site.
fn county_prism(
    atlas: &CountyAtlas,
    triangles: &Tessellation,
    index: usize,
    origin: Vec2,
) -> (Mesh, Mesh) {
    let county = atlas.county(index).expect("atlas index was enumerated");
    let (start, end) = triangles.county_vertex_range[index];
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    let first = triangles.indices.partition_point(|index| *index < start);
    let last = triangles.indices.partition_point(|index| *index < end);
    for triangle in triangles.indices[first..last].as_chunks::<3>().0 {
        let mut top = [triangle[0], triangle[1], triangle[2]].map(|index| {
            let point = triangles.positions[index as usize];
            scene_point(Vec2::new(point[0], point[1]), origin, 1.0)
        });
        if (top[1] - top[0]).cross(top[2] - top[0]).y < 0.0 {
            top.swap(1, 2);
        }
        push_triangle(&mut positions, &mut normals, top);
        push_triangle(
            &mut positions,
            &mut normals,
            [
                Vec3::new(top[0].x, 0.0, top[0].z),
                Vec3::new(top[2].x, 0.0, top[2].z),
                Vec3::new(top[1].x, 0.0, top[1].z),
            ],
        );
    }
    let mut edges = Vec::new();
    for ring in county.rings {
        let start = ring.vertex_start as usize;
        let points = &atlas.vertices()[start..start + ring.vertex_count as usize];
        let signed_area: f64 = points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .map(|(a, b)| f64::from(a.x) * f64::from(b.y) - f64::from(b.x) * f64::from(a.y))
            .sum();
        let forward = (signed_area > 0.0) != ring.is_hole;
        for (a, b) in points.iter().zip(points.iter().cycle().skip(1)) {
            let a0 = scene_point(*a, origin, 0.0);
            let b0 = scene_point(*b, origin, 0.0);
            let a1 = scene_point(*a, origin, 1.0);
            let b1 = scene_point(*b, origin, 1.0);
            let faces = if forward {
                [[a0, b0, b1], [a0, b1, a1]]
            } else {
                [[a0, b1, b0], [a0, a1, b1]]
            };
            for face in faces {
                push_triangle(&mut positions, &mut normals, face);
            }
            edges.extend([
                scene_point(*a, origin, 1.004).to_array(),
                scene_point(*b, origin, 1.004).to_array(),
            ]);
        }
    }
    let mut body = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    body.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    body.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    let mut outline = Mesh::new(PrimitiveTopology::LineList, RenderAssetUsages::default());
    outline.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; edges.len()]);
    outline.insert_attribute(Mesh::ATTRIBUTE_POSITION, edges);
    (body, outline)
}

#[allow(
    clippy::too_many_arguments,
    reason = "Bevy injects each independent resource the observer reads"
)]
fn hover_county(
    over: On<PointerOver>,
    overlays: OrganizerOverlays,
    windows: Query<&Window, With<PrimaryWindow>>,
    counties: Query<&CountySlab>,
    navigation: Navigation,
    mut hovered: ResMut<HoveredCounty>,
) {
    if !matches!(
        navigation.workspace(),
        Some(Workspace::Map | Workspace::Organizer)
    ) || !navigation.world_takes_input()
    {
        return;
    }
    if navigation.workspace() == Some(Workspace::Organizer)
        && (navigation.shows_history()
            || !navigation.world_clear()
            || windows.single().is_ok_and(|window| {
                overlay_contains(&overlays, over.pointer.position * window.scale_factor())
            }))
    {
        return;
    }
    if let Ok(county) = counties.get(over.entity) {
        if hovered.0 != Some(county.atlas_index) {
            hovered.0 = Some(county.atlas_index);
        }
    }
}
fn leave_county(
    out: On<PointerOut>,
    counties: Query<&CountySlab>,
    mut hovered: ResMut<HoveredCounty>,
) {
    if counties
        .get(out.entity)
        .is_ok_and(|county| hovered.0 == Some(county.atlas_index))
    {
        hovered.0 = None;
    }
}
fn select_county(
    click: On<PointerClick>,
    counties: Query<&CountySlab>,
    navigation: Navigation,
    mut selected: ResMut<SelectedCounty>,
    mut commands: MessageWriter<ObserverCommand>,
) {
    if click.button != PointerButton::Primary
        || navigation.workspace() != Some(Workspace::Map)
        || !navigation.world_takes_input()
    {
        return;
    }
    let Ok(county) = counties.get(click.entity) else {
        return;
    };
    // The land of a state that is not open opens it; the command handler records the way back.
    match UsState::of_county(&county.fips).filter(|state| navigation.open_state() != Some(*state)) {
        Some(state) => {
            commands.write(ObserverCommand::OpenState(state));
        }
        None if selected.0 != Some(county.atlas_index) => {
            selected.0 = Some(county.atlas_index);
        }
        // The county that is already chosen: its web of ties opens.
        None => {
            commands.write(ObserverCommand::CountyWeb);
        }
    }
}

/// Gives a material its colour. A write marks it for the renderer, so an equal colour is not written.
fn paint(
    materials: &mut Assets<StandardMaterial>,
    handle: &Handle<StandardMaterial>,
    color: Color,
) {
    if materials
        .get(handle)
        .is_some_and(|material| material.base_color != color)
    {
        if let Some(mut material) = materials.get_mut(handle) {
            material.base_color = color;
        }
    }
}

#[allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    reason = "the cast feeds display geometry, where f64 approximation is invisible; the display value is range-checked before the f32 narrowing"
)]
fn update_observation(
    input: MapObservation,
    mut counties: Query<(
        &CountySlab,
        &mut Transform,
        &MeshMaterial3d<StandardMaterial>,
    )>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut legend: Query<&mut Text, With<MapLegend>>,
    mut last_context: Local<Option<(ObservationContext, MapLens)>>,
) {
    let context = (input.session.context(), input.ui.lens.clone());
    let data_changed =
        input.frame.is_changed() || input.land_changed() || last_context.as_ref() != Some(&context);
    let outline_changed = input.selected.is_changed() || input.hovered.is_changed();
    if !(data_changed || outline_changed || input.view.is_changed() || input.ui.is_changed()) {
        return;
    }
    if data_changed {
        *last_context = Some(context);
    }
    let frame = input.frame.for_session(&input.session);
    let projection = map_soil::read(
        &input.ui.lens,
        frame,
        input.organizer.as_deref(),
        input.session.viewed_tick,
    );
    let maximum = projection.maximum();
    // Outside a game the slabs keep the look of the workspace the campaign opens in.
    let scene = input.view.scene(input.session.organizer_enabled);
    let level = SceneLevel::new(&input, scene, counties.iter().map(|(county, ..)| county));
    for (county, mut transform, material) in &mut counties {
        let value = projection.county(&county.fips).value();
        let stand = level.stand(county);
        let target_height = if scene == Workspace::Organizer || stand == Stand::Outside {
            BASE_HEIGHT
        } else {
            height(value, maximum)
        };
        if (data_changed || input.view.is_changed()) && transform.scale.y.ne(&target_height) {
            transform.scale.y = target_height;
        }
        let color =
            if scene == Workspace::Organizer || matches!(input.ui.lens, MapLens::Relationships) {
                level.ground(&county.fips)
            } else if matches!(input.ui.lens, MapLens::Money | MapLens::Readiness) {
                theme::LAND
            } else {
                value.map_or(theme::GRAY, |value| {
                    let weight = maximum
                        .filter(|maximum| *maximum > 0)
                        .map_or(0.0, |maximum| {
                            (value as f64 / maximum as f64).clamp(0.0, 1.0) as f32
                        });
                    theme::BLUE.mix(&theme::YELLOW, weight)
                })
            };
        let selected = input.selected.0 == Some(county.atlas_index);
        let color = if selected
            && scene == Workspace::Map
            && matches!(input.ui.lens, MapLens::Relationships)
        {
            // The land carries no reading under this lens, so its fill is free to show the pick.
            theme::YELLOW
        } else {
            stand.shade(color)
        };
        paint(&mut materials, &material.0, color);
        let outline = if selected {
            theme::PAPER
        } else if stand == Stand::Pointed {
            theme::BLUE
        } else if county.fips == "26163" && stand != Stand::Outside {
            county_palette::WAYNE_OUTLINE
        } else {
            level.seam(color)
        };
        paint(&mut materials, &county.outline, outline);
    }
    for mut text in &mut legend {
        if input.ui.lens == MapLens::Readiness {
            // The readiness lens writes its own legend.
            continue;
        }
        if matches!(input.ui.lens, MapLens::Money | MapLens::Relationships) {
            text.set_if_neq(Text::new(
                "County geography | schematic supply relationships",
            ));
            continue;
        }
        text.set_if_neq(Text::new(format!(
            "{} | period {} | 0..{} {}\nCounty readings | gray: unavailable | controls and encoding: Lenses",
            projection.label, input.session.viewed_tick, maximum.map_or_else(|| "-".into(), grouped), projection.unit,
        )));
    }
}

fn legend_rect(world: Rect, measured: Vec2) -> Option<Rect> {
    let inner = Rect::from_corners(world.min + Vec2::splat(8.0), world.max - Vec2::splat(8.0));
    if !measured.is_finite()
        || measured.min_element() <= 0.0
        || measured.x > inner.width()
        || measured.y > inner.height()
    {
        return None;
    }
    let min = Vec2::new(inner.min.x, inner.max.y - measured.y);
    Some(Rect::from_corners(min, min + measured))
}

fn place_legend(
    ui: Res<ObserverUiState>,
    navigation: Navigation,
    viewport: Res<ObserverViewport>,
    scale: Res<UiScale>,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut legends: Query<(&ComputedNode, &mut Node, &mut Visibility), With<MapLegend>>,
) {
    let active = navigation.workspace() == Some(Workspace::Map)
        && navigation.world_clear()
        && !matches!(ui.lens, MapLens::Money | MapLens::Relationships);
    for (computed, mut node, mut visibility) in &mut legends {
        let placement = viewport
            .0
            .zip(windows.single().ok())
            .and_then(|(world, window)| {
                let max_width = px(((world.width() - 16.0) / scale.0).max(0.0));
                if node.max_width != max_width {
                    node.max_width = max_width;
                }
                active
                    .then(|| legend_rect(world, computed.size() / window.scale_factor()))
                    .flatten()
            });
        visibility.set_if_neq(if placement.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if let Some(rect) = placement {
            let (left, top) = (px(rect.min.x / scale.0), px(rect.min.y / scale.0));
            if node.left != left || node.top != top {
                node.left = left;
                node.top = top;
            }
        }
    }
}

type OrganizerOverlays<'w, 's> = Query<
    'w,
    's,
    (
        &'static ComputedNode,
        &'static UiGlobalTransform,
        Option<&'static CalculatedClip>,
    ),
    With<OrganizerOverlay>,
>;

fn overlay_contains(overlays: &OrganizerOverlays, point: Vec2) -> bool {
    overlays.iter().any(|(node, transform, clip)| {
        node.size().min_element() > 0.0
            && node.contains_point(*transform, point)
            && clip.is_none_or(|clip| clip.contains_point(point))
    })
}

#[cfg(test)]
pub(crate) fn assert_paper_blocks_navigation(app: &mut App, point: Vec2) {
    use bevy::ecs::system::RunSystemOnce as _;
    app.init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(AccumulatedMouseMotion {
            delta: Vec2::new(40.0, 10.0),
        })
        .insert_resource(AccumulatedMouseScroll {
            delta: Vec2::Y,
            ..default()
        })
        .insert_resource(MapGeometry {
            extent: Vec2::splat(200.0),
            ..default()
        })
        .insert_resource(MapOrbit::new(200.0));
    set_cursor(app, point);
    for button in [MouseButton::Right, MouseButton::Middle] {
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(button);
    }
    let before = app.world().resource::<MapOrbit>().transform();
    app.world_mut()
        .run_system_once(navigate)
        .expect("ordinary camera input");
    assert_eq!(app.world().resource::<MapOrbit>().transform(), before);
    // The control: the same gesture over a point the paper does not cover moves the camera, so
    // the refusal above is the paper's and not an absent viewport or a position that blocks all.
    let free = app
        .world_mut()
        .run_system_once(|input: NavigationInput| {
            let window = input.windows.single().ok()?;
            let rect = input.viewport.0?;
            let scale = window.scale_factor();
            let mut y = rect.min.y;
            while y < rect.max.y {
                let mut x = rect.min.x;
                while x < rect.max.x {
                    let point = Vec2::new(x, y);
                    if !overlay_contains(&input.overlays, point * scale) {
                        return Some(point);
                    }
                    x += 8.0;
                }
                y += 8.0;
            }
            None
        })
        .expect("the free point search runs")
        .expect("the map has a point the paper does not cover");
    set_cursor(app, free);
    app.world_mut()
        .run_system_once(navigate)
        .expect("ordinary camera input");
    assert_ne!(
        app.world().resource::<MapOrbit>().transform(),
        before,
        "the same gesture must move the camera where no paper is"
    );
}

#[cfg(test)]
fn set_cursor(app: &mut App, point: Vec2) {
    let world = app.world_mut();
    let mut windows = world.query_filtered::<&mut Window, With<PrimaryWindow>>();
    windows
        .single_mut(world)
        .expect("native window")
        .set_cursor_position(Some(point));
}

#[cfg(test)]
pub(crate) fn install_pointer_navigation_fixture(app: &mut App) -> Entity {
    app.insert_resource(MapGeometry {
        extent: Vec2::splat(200.0),
        ..default()
    })
    .insert_resource(MapOrbit::new(200.0))
    .insert_resource(ObserverViewport(Some(Rect::from_corners(
        Vec2::ZERO,
        Vec2::splat(500.0),
    ))))
    .add_systems(
        Update,
        navigate
            .after(ObserverSet::Input)
            .before(ObserverSet::Paint),
    )
    .add_systems(Update, sync_camera.after(ObserverSet::Paint));
    app.world_mut()
        .spawn((
            ObserverMapCamera,
            Camera::default(),
            Transform::default(),
            Projection::default(),
        ))
        .id()
}

#[derive(SystemParam)]
struct NavigationInput<'w, 's> {
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    overlays: OrganizerOverlays<'w, 's>,
    wiki_page: WikiPageCover<'w, 's>,
    money: Option<Res<'w, MoneyView>>,
    viewport: Res<'w, ObserverViewport>,
    ui: Res<'w, ObserverUiState>,
    position: Navigation<'w>,
    mouse: Res<'w, ButtonInput<MouseButton>>,
    keys: Res<'w, ButtonInput<KeyCode>>,
    keyboard_claim: Option<Res<'w, ObserverKeyboardClaim>>,
    atlas: Option<Res<'w, CountyAtlas>>,
    scope: Option<Res<'w, CountyMapScope>>,
    motion: Res<'w, AccumulatedMouseMotion>,
    scroll: Res<'w, AccumulatedMouseScroll>,
    time: Res<'w, Time>,
    buttons: Query<'w, 's, &'static Interaction, With<Button>>,
}

#[derive(Default)]
struct OrganizerDrag {
    orbit: bool,
    pan: bool,
}

fn navigate(
    input: NavigationInput,
    geometry: Res<MapGeometry>,
    mut orbit: ResMut<MapOrbit>,
    mut drag: Local<OrganizerDrag>,
) {
    if (input.position.workspace() == Some(Workspace::Map)
        && input.ui.lens == MapLens::Money
        && input.money.as_deref().is_some_and(MoneyView::shows_sankey))
        || !matches!(
            input.position.workspace(),
            Some(Workspace::Map | Workspace::Organizer)
        )
        || !input.position.world_clear()
        || (input.position.workspace() == Some(Workspace::Organizer)
            && input.position.inspector() != OrganizerInspector::Closed)
    {
        *drag = OrganizerDrag::default();
        return;
    }
    let Ok(window) = input.windows.single() else {
        *drag = OrganizerDrag::default();
        return;
    };
    let over_map = window
        .cursor_position()
        .zip(input.viewport.0)
        .is_some_and(|(cursor, rect)| {
            let point = cursor * window.scale_factor();
            // An open wiki page lies over the map, and the wheel that scrolls it is not the
            // map's: the page covers the points it is drawn on, as the organizer's papers do.
            rect.contains(cursor)
                && !input.wiki_page.contains(point)
                && (input.position.workspace() != Some(Workspace::Organizer)
                    || !overlay_contains(&input.overlays, point))
        })
        && !input
            .buttons
            .iter()
            .any(|interaction| *interaction != Interaction::None);
    // A held gesture keeps the permission granted at its origin. Leaving a
    // paper panel cannot turn its gesture into a camera gesture.
    if input.position.workspace() == Some(Workspace::Organizer) {
        let OrganizerDrag { orbit, pan } = &mut *drag;
        for (button, allowed) in [(MouseButton::Right, orbit), (MouseButton::Middle, pan)] {
            if !input.mouse.pressed(button) {
                *allowed = false;
            } else if input.mouse.just_pressed(button) {
                *allowed = over_map;
            }
        }
    } else {
        *drag = OrganizerDrag::default();
    }
    let dt = input.time.delta_secs().min(0.1);
    if !input
        .keyboard_claim
        .as_ref()
        .is_some_and(|claim| claim.blocks_world_shortcuts())
        && (input.keys.just_pressed(KeyCode::Home)
            || [
                KeyCode::KeyW,
                KeyCode::KeyA,
                KeyCode::KeyS,
                KeyCode::KeyD,
                KeyCode::Equal,
                KeyCode::Minus,
            ]
            .iter()
            .any(|key| input.keys.pressed(*key)))
    {
        if input.position.workspace() == Some(Workspace::Organizer)
            && input.keys.just_pressed(KeyCode::Home)
        {
            if let (Some(atlas), Some(scope)) = (input.atlas.as_ref(), input.scope.as_ref()) {
                if let Some((target, extent, _)) = wayne_focus(atlas, scope, &geometry) {
                    *orbit = MapOrbit::new(extent.max_element());
                    orbit.rig.target = target;
                    orbit.framed_extent = Some(extent);
                }
            }
        } else {
            keyboard_orbit(&input.keys, dt, &geometry, &mut orbit);
        }
    }
    if over_map {
        pointer_orbit(&input, &drag, &mut orbit);
    }
    let min_distance = orbit.fitted_distance * 0.08;
    let max_distance = orbit.fitted_distance * 3.0;
    let mut bounded = orbit.rig;
    bounded.clamp_distance(min_distance, max_distance);
    bounded.clamp_target(geometry.extent);
    // A write marks the resource changed, so each bound is written only when it moves.
    if orbit.rig.distance.ne(&bounded.distance) {
        orbit.rig.distance = bounded.distance;
    }
    if orbit.rig.target != bounded.target {
        orbit.rig.target = bounded.target;
    }
}

fn pointer_orbit(input: &NavigationInput, drag: &OrganizerDrag, orbit: &mut ResMut<MapOrbit>) {
    let organizer = input.position.workspace() == Some(Workspace::Organizer);
    let next = orbit.rig.with_pointer(PointerGesture {
        drag: PointerDrag {
            turns: input.mouse.pressed(MouseButton::Right) && (!organizer || drag.orbit),
            pans: input.mouse.pressed(MouseButton::Middle) && (!organizer || drag.pan),
        },
        motion: input.motion.delta,
        wheel: orbit::wheel_zoom(&input.scroll),
    });
    // A write marks the resource changed, so the rig is written only when it moves.
    if orbit.rig != next {
        orbit.rig = next;
    }
}

fn keyboard_orbit(
    keys: &ButtonInput<KeyCode>,
    dt: f32,
    geometry: &MapGeometry,
    orbit: &mut MapOrbit,
) {
    if keys.just_pressed(KeyCode::Home) {
        *orbit = MapOrbit::new(geometry.extent.max_element());
    }
    orbit.rig = orbit.rig.with_keys(keys, dt);
}

fn wayne_focus(
    atlas: &CountyAtlas,
    scope: &CountyMapScope,
    geometry: &MapGeometry,
) -> Option<(Vec3, Vec2, usize)> {
    let index = atlas
        .index_of_fips("26163")
        .filter(|index| scope.counties().contains(index))?;
    let county = atlas.county(index)?;
    let extent = (county.bbox.max - county.bbox.min) * METRES_TO_SCENE * 4.0;
    let center = (county.bbox.min + county.bbox.max) * 0.5;
    Some((scene_point(center, geometry.origin, 0.0), extent, index))
}

/// Fit the player map to counties disclosed for the selected aid recipient or comparison.
#[derive(Event)]
pub(crate) struct FrameOrganizerCounties(pub(crate) Vec<CountyGeoid>);

fn frame_organizer_counties(
    event: On<FrameOrganizerCounties>,
    view: Navigation,
    atlas: Res<CountyAtlas>,
    scope: Res<CountyMapScope>,
    geometry: Res<MapGeometry>,
    mut orbit: ResMut<MapOrbit>,
) {
    if view.workspace() != Some(Workspace::Organizer) {
        return;
    }
    let mut bounds: Option<Rect> = None;
    for county in &event.0 {
        let Some(index) = atlas
            .index_of_fips(county.as_str())
            .filter(|i| scope.contains(*i))
        else {
            return;
        };
        let Some(county) = atlas.county(index) else {
            return;
        };
        let rect = Rect::from_corners(county.bbox.min, county.bbox.max);
        bounds = Some(bounds.map_or(rect, |area| area.union(rect)));
    }
    let Some(bounds) = bounds else { return };
    let margin = if event.0.len() == 1 { 4.0 } else { 1.5 };
    let extent = bounds.size() * METRES_TO_SCENE * margin;
    orbit.rig.target = scene_point(bounds.center(), geometry.origin, 0.0);
    orbit.rig.distance = orbit.fitted_distance;
    orbit.framed_extent = Some(extent);
}

#[derive(SystemParam)]
struct CameraView<'w> {
    geometry: Res<'w, MapGeometry>,
    view: Navigation<'w>,
    session: Option<Res<'w, ObserverSession>>,
    viewport: Res<'w, ObserverViewport>,
    atlas: Option<Res<'w, CountyAtlas>>,
    scope: Option<Res<'w, CountyMapScope>>,
    selected: Option<ResMut<'w, SelectedCounty>>,
}

#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the display value is range-checked before the f32 narrowing; the value is non-negative before the unsigned cast"
)]
fn sync_camera(
    mut orbit: ResMut<MapOrbit>,
    input: CameraView,
    windows: Query<&Window, With<PrimaryWindow>>,
    mut saved: Local<Option<MapOrbit>>,
    mut cameras: Query<(&mut Camera, &mut Transform, &mut Projection), With<ObserverMapCamera>>,
) {
    let CameraView {
        geometry,
        view,
        session,
        viewport,
        atlas,
        scope,
        mut selected,
    } = input;
    // Outside a game the camera keeps the scene of the workspace the campaign opens in.
    let scene = view.scene(session.is_some_and(|session| session.organizer_enabled));
    if scene == Workspace::Organizer && saved.is_none() {
        if let (Some(atlas), Some(scope)) = (atlas.as_ref(), scope.as_ref()) {
            if let Some((target, extent, index)) = wayne_focus(atlas, scope, &geometry) {
                *saved = Some(orbit.clone());
                orbit.framed_extent = Some(extent);
                orbit.rig.target = target;
                orbit.rig.distance = extent.max_element() * 1.7;
                orbit.fitted_distance = orbit.rig.distance;
                if let Some(selected) = selected.as_deref_mut() {
                    selected.0 = Some(index);
                }
            }
        }
    } else if scene != Workspace::Organizer {
        if let Some(old) = saved.take() {
            *orbit = old;
        }
    }
    if scene == Workspace::Map {
        let level = view.map_level().unwrap_or_default();
        if orbit.framed.as_ref().map(Framed::level) != Some(level) {
            if let (Some(atlas), Some(scope), Some(rect)) =
                (atlas.as_ref(), scope.as_ref(), viewport.0)
            {
                if let Some(framed) =
                    level::frame(atlas, scope, &geometry, level, rect.width() / rect.height())
                {
                    *orbit = framed;
                }
            }
        }
    }
    let Ok((mut camera, mut transform, mut projection)) = cameras.single_mut() else {
        return;
    };
    // The production view and the class hypergraph have scenes of their own. The comparison
    // page shows the world around its panel.
    let active = match scene {
        Workspace::Map | Workspace::Organizer => true,
        Workspace::Production | Workspace::Classes | Workspace::Circulation | Workspace::Market => {
            false
        }
    };
    if camera.is_active != active {
        camera.is_active = active;
    }
    if let (Some(rect), Ok(window)) = (viewport.0, windows.single()) {
        let mut fitted = orbit.clone();
        let aspect = rect.width() / rect.height();
        match orbit.framed.as_ref().filter(|_| scene == Workspace::Map) {
            Some(framed) => fitted.fit(framed.distance(aspect)),
            None => scene::fit_orbit(
                &mut fitted,
                orbit.framed_extent.unwrap_or(geometry.extent),
                aspect,
            ),
        }
        orbit.set_if_neq(fitted);
        let value = Viewport {
            physical_position: (rect.min * window.scale_factor()).as_uvec2(),
            physical_size: (rect.size() * window.scale_factor()).as_uvec2(),
            ..default()
        };
        if camera.viewport.as_ref().is_none_or(|old| {
            old.physical_position != value.physical_position
                || old.physical_size != value.physical_size
        }) {
            camera.viewport = Some(value);
        }
    }
    transform.set_if_neq(orbit.transform());
    let far = scene::camera_far(geometry.extent, &orbit);
    if matches!(&*projection, Projection::Perspective(perspective) if perspective.far.to_bits() != far.to_bits())
    {
        if let Projection::Perspective(perspective) = &mut *projection {
            perspective.far = far;
        }
    }
}

pub struct ObserverMap3dPlugin;
impl Plugin for ObserverMap3dPlugin {
    fn build(&self, app: &mut App) {
        if !app.is_plugin_added::<MeshPickingPlugin>() {
            app.add_plugins(MeshPickingPlugin);
        }
        app.init_asset::<StandardMaterial>()
            .init_resource::<MapGeometry>()
            .init_resource::<MapOrbit>()
            .init_resource::<CountyAnchors>()
            .add_observer(frame_organizer_counties)
            .add_systems(
                Update,
                scene::setup_map
                    .after(crate::map::MapScopeSet)
                    .before(ObserverSet::Paint),
            )
            .add_systems(
                Update,
                (navigate, level::keep_selection_in_the_open_state).in_set(ObserverSet::Input),
            )
            .add_systems(
                Update,
                level::name_the_land
                    .after(scene::setup_map)
                    .before(ObserverSet::Paint),
            )
            .add_systems(Update, update_observation.in_set(ObserverSet::Paint))
            .add_systems(
                Update,
                (sync_camera, place_legend).after(ObserverSet::Paint),
            );
        app.init_resource::<MapLabelExclusions>().add_systems(
            Update,
            (symbols::place, scene::place_geographic_labels)
                .chain()
                .after(sync_camera),
        );
        relationships::install(app);
        readiness::install(app);
        money_map::install(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::Place;
    use crate::observer::Perspective;
    use crate::observer_focus::{ObserverFocusPlugin, ObserverFocusTarget, ObserverFocusWorld};
    use babylon_persistence::observer_reader::{ObserverEconomySnapshot, ObserverVisibility};

    use crate::map_economy_lens::EconomyMetric;
    use crate::navigation::{support, MapLevel, NavigationPlugin, NavigationSnapshot, PopoverKind};
    use crate::observer_layout::{HistoryDrawerState, ObserverLayout};
    use babylon_persistence::identity::CampaignId;
    use bevy::asset::AssetPlugin;
    use bevy::ecs::system::RunSystemOnce;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::mouse::MouseScrollUnit;
    use bevy::input::{ButtonState, InputPlugin};
    use bevy::input_focus::tab_navigation::TabGroup;
    use bevy::input_focus::InputFocus;
    use bevy::mesh::VertexAttributeValues;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;
    use uuid::Uuid;

    fn focused_navigation_app() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            InputPlugin,
            ObserverFocusPlugin,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            16,
        )))
        .init_resource::<ObserverUiState>()
        .add_plugins(NavigationPlugin)
        .insert_resource(ObserverViewport(Some(Rect::from_corners(
            Vec2::ZERO,
            Vec2::splat(500.0),
        ))))
        .insert_resource(MapGeometry {
            extent: Vec2::splat(200.0),
            ..default()
        })
        .insert_resource(MapOrbit::new(200.0))
        .add_systems(Update, navigate);
        support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::splat(100.0)));
        let window = app.world_mut().spawn((window, PrimaryWindow)).id();
        let root = app
            .world_mut()
            .spawn((Node::default(), TabGroup::new(0)))
            .id();
        let mut target = ObserverFocusTarget::reading(None);
        target.available = true;
        let reading = app.world_mut().spawn((Node::default(), target)).id();
        app.world_mut().entity_mut(root).add_child(reading);
        app.update();
        queue_camera_key(&mut app, window, KeyCode::Tab, ButtonState::Pressed);
        app.update();
        queue_camera_key(&mut app, window, KeyCode::Tab, ButtonState::Released);
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(reading));
        assert!(app
            .world()
            .resource::<ObserverKeyboardClaim>()
            .blocks_world_shortcuts());
        (app, window, reading)
    }

    fn queue_camera_key(app: &mut App, window: Entity, key_code: KeyCode, state: ButtonState) {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state,
            text: None,
            repeat: false,
            window,
        });
    }

    #[test]
    fn focused_reading_blocks_each_camera_key_until_world_focus_returns() {
        for key in [
            KeyCode::Home,
            KeyCode::KeyW,
            KeyCode::KeyA,
            KeyCode::KeyS,
            KeyCode::KeyD,
            KeyCode::Equal,
            KeyCode::Minus,
        ] {
            let (mut app, window, reading) = focused_navigation_app();
            app.world_mut().resource_mut::<MapOrbit>().rig.yaw = 0.4;
            let before = app.world().resource::<MapOrbit>().transform();
            queue_camera_key(&mut app, window, key, ButtonState::Pressed);
            app.update();
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(reading));
            assert_eq!(
                app.world().resource::<MapOrbit>().transform(),
                before,
                "{key:?}"
            );
            queue_camera_key(&mut app, window, key, ButtonState::Released);
            app.update();
            app.world_mut().trigger(ObserverFocusWorld);
            app.update();
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(window));
            queue_camera_key(&mut app, window, key, ButtonState::Pressed);
            app.update();
            assert_ne!(
                app.world().resource::<MapOrbit>().transform(),
                before,
                "{key:?}"
            );
        }
    }

    #[test]
    fn first_tab_claims_same_frame_camera_keys_before_navigation() {
        let (mut app, window, reading) = focused_navigation_app();
        app.world_mut().trigger(ObserverFocusWorld);
        app.update();
        app.world_mut().resource_mut::<MapOrbit>().rig.yaw = 0.4;
        let before = app.world().resource::<MapOrbit>().transform();
        for key in [KeyCode::Tab, KeyCode::Home, KeyCode::KeyD] {
            queue_camera_key(&mut app, window, key, ButtonState::Pressed);
        }
        app.update();
        assert_eq!(app.world().resource::<InputFocus>().get(), Some(reading));
        assert_eq!(app.world().resource::<MapOrbit>().transform(), before);
    }

    #[test]
    fn focused_reading_preserves_pointer_orbit_pan_and_wheel_over_map() {
        for gesture in [Some(MouseButton::Right), Some(MouseButton::Middle), None] {
            let (mut app, _, reading) = focused_navigation_app();
            let before = app.world().resource::<MapOrbit>().transform();
            if let Some(button) = gesture {
                app.world_mut()
                    .resource_mut::<ButtonInput<MouseButton>>()
                    .press(button);
                app.world_mut()
                    .resource_mut::<AccumulatedMouseMotion>()
                    .delta = Vec2::new(40.0, 10.0);
            } else {
                app.world_mut()
                    .resource_mut::<AccumulatedMouseScroll>()
                    .delta = Vec2::Y;
            }
            // Exercise the same navigator using Bevy's accumulated pointer
            // input while the actual focused-reading claim remains active.
            app.world_mut()
                .run_system_once(navigate)
                .expect("the Bevy system completes one run");
            assert_ne!(app.world().resource::<MapOrbit>().transform(), before);
            assert_eq!(app.world().resource::<InputFocus>().get(), Some(reading));
            assert!(app
                .world()
                .resource::<ObserverKeyboardClaim>()
                .blocks_world_shortcuts());
        }
    }

    #[test]
    fn organizer_paper_blocks_orbit_pan_and_wheel_beneath_nonbutton_content() {
        let (mut app, _, _) = focused_navigation_app();
        support::show(&mut app, Place::entering(Workspace::Organizer));
        let panel = app
            .world_mut()
            .spawn((
                OrganizerOverlay,
                ComputedNode {
                    size: Vec2::splat(120.0),
                    ..default()
                },
                UiGlobalTransform::from_translation(Vec2::splat(100.0)),
            ))
            .id();
        let navigate = app.world_mut().register_system(navigate);
        let before = app.world().resource::<MapOrbit>().transform();
        {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.press(MouseButton::Right);
            mouse.press(MouseButton::Middle);
        }
        app.world_mut()
            .resource_mut::<AccumulatedMouseMotion>()
            .delta = Vec2::new(40.0, 10.0);
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta = Vec2::Y;
        app.world_mut().run_system(navigate).expect("camera input");
        assert_eq!(app.world().resource::<MapOrbit>().transform(), before);
        app.world_mut()
            .resource_mut::<AccumulatedMouseScroll>()
            .delta = Vec2::ZERO;
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        app.world_mut().despawn(panel);
        app.world_mut()
            .run_system(navigate)
            .expect("held drag leaves paper");
        assert_eq!(
            app.world().resource::<MapOrbit>().transform(),
            before,
            "a paper gesture may not become a map drag"
        );
        {
            let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
            mouse.release(MouseButton::Right);
            mouse.release(MouseButton::Middle);
        }
        app.world_mut().run_system(navigate).expect("release");
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app.world_mut()
            .run_system(navigate)
            .expect("fresh map drag");
        let started = app.world().resource::<MapOrbit>().transform();
        assert_ne!(started, before);
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .clear();
        support::put_at_keeping_place(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
        );
        app.world_mut()
            .run_system(navigate)
            .expect("drawer opens midgesture");
        support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
        app.world_mut().run_system(navigate).expect("drawer closes");
        assert_eq!(app.world().resource::<MapOrbit>().transform(), started);
    }

    #[test]
    fn raw_map_tour_resets_held_orbit_and_pan_until_a_new_gesture() {
        for button in [MouseButton::Right, MouseButton::Middle] {
            let (mut app, _, _) = focused_navigation_app();
            support::show(&mut app, Place::entering(Workspace::Organizer));
            let navigate = app.world_mut().register_system(navigate);
            let before = app.world().resource::<MapOrbit>().transform();
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .press(button);
            app.world_mut()
                .resource_mut::<AccumulatedMouseMotion>()
                .delta = Vec2::new(40.0, 10.0);
            app.world_mut()
                .run_system(navigate)
                .expect("normal map drag");
            let started = app.world().resource::<MapOrbit>().transform();
            assert_ne!(started, before, "positive control: a map drag starts");
            app.world_mut()
                .resource_mut::<ButtonInput<MouseButton>>()
                .clear();
            support::put_at_keeping_place(&mut app, NavigationSnapshot::interface_tour());
            app.world_mut()
                .run_system(navigate)
                .expect("tour interrupts map drag");
            assert_eq!(app.world().resource::<MapOrbit>().transform(), started);
            support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
            app.world_mut()
                .run_system(navigate)
                .expect("held drag after tour");
            assert_eq!(
                app.world().resource::<MapOrbit>().transform(),
                started,
                "a pre-tour held gesture cannot resume after closing"
            );
            {
                let mut mouse = app.world_mut().resource_mut::<ButtonInput<MouseButton>>();
                mouse.release(button);
                mouse.press(button);
            }
            app.world_mut().run_system(navigate).expect("new map drag");
            assert_ne!(app.world().resource::<MapOrbit>().transform(), started);
        }
    }

    #[derive(Resource, Default)]
    struct OrbitChanged(bool);

    fn record_orbit_change(orbit: Res<MapOrbit>, mut changed: ResMut<OrbitChanged>) {
        changed.0 = orbit.is_changed();
    }

    #[test]
    fn idle_camera_does_not_publish_changes_with_reading_or_world_focus() {
        let (mut app, _, _) = focused_navigation_app();
        app.init_resource::<OrbitChanged>()
            .add_systems(Last, record_orbit_change);
        app.update();
        app.update();
        assert!(!app.world().resource::<OrbitChanged>().0);
        app.world_mut().trigger(ObserverFocusWorld);
        app.update();
        app.update();
        assert!(!app.world().resource::<OrbitChanged>().0);
    }

    #[test]
    fn legend_stays_inside_measured_world_across_layout_and_scope_changes() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .insert_resource(ObserverUiState {
            lens: MapLens::Qcew(EconomyMetric::Employment),
            ..default()
        })
        .add_plugins(NavigationPlugin)
        .init_resource::<ObserverViewport>()
        .init_resource::<UiScale>()
        .add_systems(Update, place_legend);
        support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let legend = app
            .world_mut()
            .spawn((
                MapLegend,
                ComputedNode::default(),
                Node::default(),
                Visibility::Hidden,
            ))
            .id();
        for window_size in [Vec2::new(1366.0, 768.0), Vec2::new(1920.0, 1080.0)] {
            for scale in [1.0, 1.15, 1.3] {
                for history_open in [false, true] {
                    let layout = ObserverLayout::new(
                        window_size,
                        scale,
                        if history_open {
                            HistoryDrawerState::Open
                        } else {
                            HistoryDrawerState::Closed
                        },
                    );
                    let world =
                        Rect::from_corners(layout.world.min * scale, layout.world.max * scale);
                    app.world_mut().resource_mut::<ObserverViewport>().0 = Some(world);
                    app.world_mut().resource_mut::<UiScale>().0 = scale;
                    if history_open {
                        support::open_history(&mut app);
                    } else {
                        support::close_history(&mut app);
                    }
                    let measured = Vec2::new(500.0, 36.0) * scale;
                    app.world_mut()
                        .get_mut::<ComputedNode>(legend)
                        .expect("the fixture world holds the addressed component")
                        .size = measured;
                    app.update();
                    let node = app
                        .world()
                        .get::<Node>(legend)
                        .expect("the fixture world holds the addressed component");
                    let (Val::Px(left), Val::Px(top)) = (node.left, node.top) else {
                        panic!("legend placement uses measured pixel coordinates");
                    };
                    let min = Vec2::new(left, top) * scale;
                    assert!(min.cmpge(world.min).all());
                    assert!((min + measured).cmple(world.max).all());
                    assert_eq!(
                        *app.world()
                            .get::<Visibility>(legend)
                            .expect("the fixture world holds the addressed component"),
                        Visibility::Visible
                    );
                }
            }
        }
        app.world_mut().resource_mut::<ObserverUiState>().lens = MapLens::Relationships;
        app.update();
        assert_eq!(
            *app.world()
                .get::<Visibility>(legend)
                .expect("the fixture world holds the addressed component"),
            Visibility::Hidden
        );
        app.world_mut().resource_mut::<ObserverUiState>().lens =
            MapLens::Qcew(EconomyMetric::Employment);
        support::show(&mut app, Place::entering(Workspace::Production));
        app.update();
        assert_eq!(
            *app.world()
                .get::<Visibility>(legend)
                .expect("the fixture world holds the addressed component"),
            Visibility::Hidden
        );
        support::show(&mut app, Place::entering(Workspace::Map));
        support::put_at_keeping_place(
            &mut app,
            NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
        );
        app.update();
        assert_eq!(
            *app.world()
                .get::<Visibility>(legend)
                .expect("the fixture world holds the addressed component"),
            Visibility::Hidden
        );
    }

    fn positions_with_the_world_covered() -> Vec<NavigationSnapshot> {
        scene::projection_fixture::covered_positions()
    }

    #[test]
    fn legend_is_placed_only_in_a_live_world_with_no_popover() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .insert_resource(ObserverUiState {
            lens: MapLens::Qcew(EconomyMetric::Employment),
            ..default()
        })
        .add_plugins(NavigationPlugin)
        .insert_resource(ObserverViewport(Some(Rect::new(16.0, 100.0, 620.0, 300.0))))
        .insert_resource(UiScale(1.0))
        .add_systems(Update, place_legend);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        let legend = app
            .world_mut()
            .spawn((
                MapLegend,
                ComputedNode {
                    size: Vec2::new(500.0, 36.0),
                    ..default()
                },
                Node::default(),
                Visibility::Hidden,
            ))
            .id();
        for position in positions_with_the_world_covered()
            .into_iter()
            .chain([NavigationSnapshot::in_game()])
        {
            support::put_at_keeping_place(&mut app, position);
            app.update();
            let expected = if position == NavigationSnapshot::in_game() {
                Visibility::Visible
            } else {
                Visibility::Hidden
            };
            assert_eq!(
                *app.world()
                    .get::<Visibility>(legend)
                    .expect("the legend keeps its visibility"),
                expected,
                "legend at {position:?}"
            );
        }
    }

    #[test]
    fn unmeasured_or_oversized_legend_never_overflows_the_world() {
        let world = Rect::new(16.0, 100.0, 620.0, 300.0);
        for measured in [Vec2::ZERO, Vec2::new(100.0, 201.0), Vec2::new(605.0, 36.0)] {
            assert_eq!(legend_rect(world, measured), None);
        }
        let rect = legend_rect(world, Vec2::new(500.0, 36.0))
            .expect("the fixture call `legend_rect` succeeds for the authored inputs");
        assert_eq!(rect.min, Vec2::new(24.0, 256.0));
        assert_eq!(rect.max, Vec2::new(524.0, 292.0));
    }

    #[test]
    fn metric_height_is_linear_bounded_and_unknown_is_only_a_base() {
        assert_eq!(height(None, Some(10)).to_bits(), BASE_HEIGHT.to_bits());
        assert_eq!(height(Some(0), Some(0)).to_bits(), BASE_HEIGHT.to_bits());
        assert_eq!(
            height(Some(5), Some(10)).to_bits(),
            (BASE_HEIGHT + DATA_HEIGHT / 2.0).to_bits()
        );
        assert_eq!(
            height(Some(u64::MAX), Some(u64::MAX)).to_bits(),
            (BASE_HEIGHT + DATA_HEIGHT).to_bits()
        );
    }

    fn geographic_observation() -> (ObserverSession, ObserverEconomySnapshot) {
        use babylon_persistence::observer_reader::ObserverCountyEconomy;

        let campaign = CampaignId::from_uuid(Uuid::nil());
        let mut session = ObserverSession::new(campaign);
        session.ready(4, Some("a".repeat(64)));
        let snapshot = ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: 4,
            foundation_digest: "f".repeat(64),
            tick_content_hash: Some("a".repeat(64)),
            nominal_world_hash: None,
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            counties: vec![ObserverCountyEconomy {
                county_geoid: "26163".into(),
                annual_avg_estabs_count: None,
                annual_avg_emplvl: Some(10),
                total_annual_wages: None,
                annual_avg_wkly_wage: None,
            }],
            production: None,
        };
        (session, snapshot)
    }

    #[test]
    fn geographic_fills_survive_context_changes_without_replacing_metric_colors_or_outlines() {
        let (session, snapshot) = geographic_observation();
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(session)
            .insert_resource(ObserverFrame(Some(snapshot), None))
            .init_resource::<ObserverUiState>()
            .init_resource::<SelectedCounty>()
            .init_resource::<HoveredCounty>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_systems(Update, update_observation);
        support::open(&mut app, Place::entering(Workspace::Organizer));
        let mut handles = Vec::new();
        for (atlas_index, fips) in ["26163", "26099"].into_iter().enumerate() {
            let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            let fill = materials.add(StandardMaterial::default());
            let outline = materials.add(StandardMaterial::default());
            app.world_mut().spawn((
                CountySlab {
                    atlas_index,
                    fips: fips.into(),
                    outline: outline.clone(),
                },
                Transform::default(),
                MeshMaterial3d(fill.clone()),
            ));
            handles.push((fill, outline));
        }
        let material_color = |app: &App, handle: &Handle<StandardMaterial>| {
            app.world()
                .resource::<Assets<StandardMaterial>>()
                .get(handle)
                .expect("fixture material")
                .base_color
        };
        app.update();
        let geographic = [
            county_palette::color("26163"),
            county_palette::color("26099"),
        ];
        assert_ne!(geographic[0], geographic[1]);
        for ((fill, _), color) in handles.iter().zip(geographic) {
            assert_eq!(material_color(&app, fill), color);
        }
        assert_eq!(
            material_color(&app, &handles[0].1),
            county_palette::WAYNE_OUTLINE
        );
        app.world_mut().resource_mut::<SelectedCounty>().0 = Some(0);
        app.update();
        assert_eq!(material_color(&app, &handles[0].0), geographic[0]);
        assert_eq!(material_color(&app, &handles[0].1), theme::PAPER);
        app.world_mut().resource_mut::<SelectedCounty>().0 = None;
        app.world_mut().resource_mut::<HoveredCounty>().0 = Some(0);
        app.update();
        assert_eq!(material_color(&app, &handles[0].1), theme::BLUE);
        support::show(&mut app, Place::entering(Workspace::Map));
        app.world_mut().resource_mut::<ObserverUiState>().lens = MapLens::Relationships;
        let michigan = UsState::of_county("26163").expect("a state");
        let in_a_state = support::position(&app).with_map_level(MapLevel::State(michigan));
        support::put_at(&mut app, in_a_state);
        app.update();
        assert_eq!(material_color(&app, &handles[0].0), geographic[0]);
        app.world_mut().resource_mut::<ObserverUiState>().lens =
            MapLens::Qcew(EconomyMetric::Employment);
        app.update();
        assert_eq!(material_color(&app, &handles[0].0), theme::YELLOW);
        assert_eq!(material_color(&app, &handles[1].0), theme::GRAY);
        let world = app.world_mut();
        for (county, transform) in world.query::<(&CountySlab, &Transform)>().iter(world) {
            let expected = if county.fips == "26163" {
                BASE_HEIGHT + DATA_HEIGHT
            } else {
                BASE_HEIGHT
            };
            assert_eq!(transform.scale.y.to_bits(), expected.to_bits());
        }
        app.world_mut().resource_mut::<ObserverUiState>().lens = MapLens::Relationships;
        app.world_mut()
            .resource_mut::<ObserverSession>()
            .viewed_tick = 9;
        app.update();
        assert_eq!(material_color(&app, &handles[0].0), geographic[0]);
        assert_eq!(material_color(&app, &handles[1].0), geographic[1]);
    }

    #[test]
    fn the_land_stands_by_state_and_an_open_state_stands_out() {
        let (session, mut snapshot) = geographic_observation();
        let mut ohio = snapshot.counties[0].clone();
        ohio.county_geoid = "39095".into();
        snapshot.counties.push(ohio);
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .insert_resource(session)
            .insert_resource(ObserverFrame(Some(snapshot), None))
            .init_resource::<ObserverUiState>()
            .init_resource::<SelectedCounty>()
            .init_resource::<HoveredCounty>()
            .init_resource::<Assets<StandardMaterial>>()
            .add_systems(Update, update_observation);
        support::open(&mut app, Place::MAP);
        let slabs: Vec<_> = ["26099", "26161", "39095"]
            .into_iter()
            .enumerate()
            .map(|(atlas_index, fips)| {
                let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
                let fill = materials.add(StandardMaterial::default());
                let outline = materials.add(StandardMaterial::default());
                app.world_mut()
                    .spawn((
                        CountySlab {
                            atlas_index,
                            fips: fips.into(),
                            outline,
                        },
                        Transform::default(),
                        MeshMaterial3d(fill),
                    ))
                    .id()
            })
            .collect();
        let look = |app: &App, slab: usize| {
            let entity = app.world().entity(slabs[slab]);
            let materials = app.world().resource::<Assets<StandardMaterial>>();
            let color = |handle: &Handle<StandardMaterial>| {
                materials.get(handle).expect("a material").base_color
            };
            (
                color(
                    &entity
                        .get::<MeshMaterial3d<StandardMaterial>>()
                        .expect("a fill")
                        .0,
                ),
                color(&entity.get::<CountySlab>().expect("a slab").outline),
                entity.get::<Transform>().expect("a transform").scale.y,
            )
        };
        let [michigan, ohio] =
            ["26163", "39095"].map(|county| UsState::of_county(county).expect("a state"));

        app.world_mut().resource_mut::<HoveredCounty>().0 = Some(0);
        app.update();
        let state = county_palette::state_color;
        assert_eq!(look(&app, 0).0, state(michigan));
        assert_eq!(look(&app, 1).0, state(michigan), "one fill for one state");
        assert_eq!(look(&app, 2).0, state(ohio));
        assert_eq!(look(&app, 1).1, theme::BLUE, "the whole state answers");
        assert_ne!(look(&app, 2).1, theme::BLUE);

        let open = support::position(&app).with_map_level(MapLevel::State(michigan));
        support::put_at(&mut app, open);
        app.update();
        assert_eq!(look(&app, 0).0, county_palette::color("26099"));
        assert_eq!(look(&app, 0).1, theme::BLUE);
        assert_ne!(look(&app, 1).1, theme::BLUE, "one county answers");
        assert_eq!(
            look(&app, 2).0,
            Stand::Outside.shade(county_palette::color("39095"))
        );
        app.world_mut().resource_mut::<SelectedCounty>().0 = Some(1);
        app.update();
        assert_eq!(look(&app, 1).0, theme::YELLOW, "the pick stands out");
        assert_eq!(look(&app, 0).0, county_palette::color("26099"));
        app.world_mut().resource_mut::<HoveredCounty>().0 = Some(2);
        app.update();
        assert_eq!(look(&app, 2).1, theme::BLUE, "a press here opens Ohio");
        app.world_mut().resource_mut::<ObserverUiState>().lens =
            MapLens::Qcew(EconomyMetric::Employment);
        app.world_mut().resource_mut::<HoveredCounty>().0 = None;
        app.update();
        assert!(
            look(&app, 2).2 <= BASE_HEIGHT,
            "no bar outside the open state"
        );
    }

    #[test]
    fn stale_campaign_tick_and_visibility_never_feed_geographic_heights() {
        let campaign = CampaignId::from_uuid(Uuid::nil());
        let mut session = ObserverSession::new(campaign);
        session.ready(4, Some("a".repeat(64)));
        let mut snapshot = ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: 4,
            foundation_digest: "f".repeat(64),
            tick_content_hash: Some("a".repeat(64)),
            nominal_world_hash: None,
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            counties: Vec::new(),
            production: None,
        };
        assert!(ObserverFrame(Some(snapshot.clone()), None)
            .for_session(&session)
            .is_some());
        snapshot.resolve_tick = 3;
        assert!(ObserverFrame(Some(snapshot.clone()), None)
            .for_session(&session)
            .is_none());
        snapshot.resolve_tick = 4;
        snapshot.visibility = ObserverVisibility::KnownPreview;
        assert!(ObserverFrame(Some(snapshot.clone()), None)
            .for_session(&session)
            .is_none());
        session.key_view(Perspective::PlayerKnowledge);
        assert!(ObserverFrame(Some(snapshot.clone()), None)
            .for_session(&session)
            .is_some());
        session.foundation_digest = Some("g".repeat(64));
        assert!(ObserverFrame(Some(snapshot.clone()), None)
            .for_session(&session)
            .is_none());
        session.foundation_digest = Some(snapshot.foundation_digest.clone());
        snapshot.tick_content_hash = Some("b".repeat(64));
        assert!(ObserverFrame(Some(snapshot.clone()), None)
            .for_session(&session)
            .is_none());
        session.viewed_tick = 3;
        snapshot.resolve_tick = 3;
        assert!(ObserverFrame(Some(snapshot.clone()), None)
            .for_session(&session)
            .is_some());
        snapshot.campaign_id = Uuid::from_u128(1).to_string();
        assert!(ObserverFrame(Some(snapshot), None)
            .for_session(&session)
            .is_none());
    }

    #[test]
    fn open_drawers_block_raw_orbit_and_wheel_until_closed() {
        let mut app = orbit_app();
        let original = app.world().resource::<MapOrbit>().transform();
        let distance = app.world().resource::<MapOrbit>().rig.distance.to_bits();
        for drawer in [PopoverKind::TimeControls, PopoverKind::LensPicker] {
            support::put_at_keeping_place(
                &mut app,
                NavigationSnapshot::in_game_with_popover(drawer),
            );
            app.update();
            assert_eq!(app.world().resource::<MapOrbit>().transform(), original);
            assert_eq!(
                app.world().resource::<MapOrbit>().rig.distance.to_bits(),
                distance
            );
        }
        support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
        app.update();
        assert_ne!(app.world().resource::<MapOrbit>().transform(), original);
        assert_ne!(
            app.world().resource::<MapOrbit>().rig.distance.to_bits(),
            distance
        );
    }

    #[test]
    fn an_open_wiki_page_keeps_the_wheel_and_the_drags_over_it_from_the_map() {
        use crate::wiki::page::WikiPageRoot;

        // The cursor is at (100, 100) with the wheel turned and the right button held.
        let mut app = orbit_app();
        let original = app.world().resource::<MapOrbit>().transform();
        let distance = app.world().resource::<MapOrbit>().rig.distance.to_bits();
        let page = app
            .world_mut()
            .spawn((
                WikiPageRoot,
                Visibility::Visible,
                ComputedNode {
                    size: Vec2::splat(120.0),
                    ..default()
                },
                UiGlobalTransform::from_translation(Vec2::splat(100.0)),
            ))
            .id();
        app.update();
        assert_eq!(
            app.world().resource::<MapOrbit>().rig.distance.to_bits(),
            distance,
            "the wheel over an open page must not zoom the map behind it"
        );
        assert_eq!(
            app.world().resource::<MapOrbit>().transform(),
            original,
            "a drag over an open page must not turn the map behind it"
        );

        // The controls: the same gesture moves the camera beside the page, and under a page
        // that is hidden.
        app.world_mut()
            .entity_mut(page)
            .insert(UiGlobalTransform::from_translation(Vec2::splat(400.0)));
        app.update();
        let beside = app.world().resource::<MapOrbit>().transform();
        assert_ne!(beside, original, "the map takes the wheel beside the page");
        app.world_mut().entity_mut(page).insert((
            UiGlobalTransform::from_translation(Vec2::splat(100.0)),
            Visibility::Hidden,
        ));
        app.update();
        assert_ne!(
            app.world().resource::<MapOrbit>().transform(),
            beside,
            "a hidden page covers nothing"
        );
    }

    #[test]
    fn the_camera_moves_only_in_a_live_world_with_no_popover() {
        for position in positions_with_the_world_covered() {
            let mut app = orbit_app();
            let original = app.world().resource::<MapOrbit>().transform();
            support::put_at_keeping_place(&mut app, position);
            app.update();
            assert_eq!(
                app.world().resource::<MapOrbit>().transform(),
                original,
                "camera at {position:?}"
            );
        }
        let mut app = orbit_app();
        let original = app.world().resource::<MapOrbit>().transform();
        app.update();
        assert_ne!(app.world().resource::<MapOrbit>().transform(), original);
    }

    /// A map at the live world with the right button held and the cursor over it.
    fn orbit_app() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ))
        .init_resource::<ObserverUiState>()
        .add_plugins(NavigationPlugin)
        .insert_resource(ObserverViewport(Some(Rect::from_corners(
            Vec2::ZERO,
            Vec2::splat(500.0),
        ))))
        .insert_resource(MapGeometry {
            extent: Vec2::splat(200.0),
            ..default()
        })
        .insert_resource(MapOrbit::new(200.0))
        .init_resource::<ButtonInput<MouseButton>>()
        .init_resource::<ButtonInput<KeyCode>>()
        .insert_resource(AccumulatedMouseMotion {
            delta: Vec2::new(40.0, 10.0),
        })
        .insert_resource(AccumulatedMouseScroll {
            unit: MouseScrollUnit::Line,
            delta: Vec2::Y,
        })
        .add_systems(Update, navigate);
        support::put_at_keeping_place(&mut app, NavigationSnapshot::in_game());
        let mut window = Window::default();
        window.set_cursor_position(Some(Vec2::splat(100.0)));
        app.world_mut().spawn((window, PrimaryWindow));
        app.world_mut()
            .resource_mut::<ButtonInput<MouseButton>>()
            .press(MouseButton::Right);
        app
    }

    #[test]
    fn a_press_on_the_land_opens_its_state_and_then_selects_the_county() {
        use bevy::picking::backend::HitData;
        use bevy::picking::pointer::{Location, PointerId};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ));
        app.init_resource::<SelectedCounty>();
        app.init_resource::<ObserverUiState>()
            .add_message::<ObserverCommand>()
            .add_plugins(NavigationPlugin);
        let entity = app
            .world_mut()
            .spawn(CountySlab {
                atlas_index: 42,
                fips: "26163".into(),
                outline: Handle::default(),
            })
            .observe(select_county)
            .id();
        let click = || PointerClick {
            entity,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: bevy::camera::NormalizedRenderTarget::None {
                        width: 0,
                        height: 0,
                    },
                    position: Vec2::ZERO,
                },
            ),
            button: PointerButton::Primary,
            hit: HitData::new(Entity::PLACEHOLDER, 1.0, Some(Vec3::ZERO), Some(Vec3::Y)),
            duration: Duration::ZERO,
            count: 1,
        };
        for position in positions_with_the_world_covered()
            .into_iter()
            .filter(|position| !position.world_live())
        {
            support::put_at_keeping_place(&mut app, position);
            app.world_mut().trigger(click());
            assert_eq!(
                app.world().resource::<SelectedCounty>().0,
                None,
                "{position:?} blocks the world"
            );
        }
        assert_tour_blocks_county_pointer_events(&mut app, click());
        let [michigan, ohio] =
            ["26163", "39095"].map(|county| UsState::of_county(county).expect("a state"));
        let open = ObserverCommand::OpenState;
        let sent = |app: &mut App| -> Vec<ObserverCommand> {
            app.world_mut()
                .resource_mut::<Messages<ObserverCommand>>()
                .drain()
                .collect()
        };
        assert_eq!(sent(&mut app), [], "a covered world opens nothing");
        for position in [
            NavigationSnapshot::in_game(),
            NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
        ] {
            for (level, selects, opens) in [
                (MapLevel::Country, None, vec![open(michigan)]),
                (MapLevel::State(ohio), None, vec![open(michigan)]),
                (MapLevel::State(michigan), Some(42), Vec::new()),
            ] {
                let position = position.with_map_level(level);
                support::put_at_keeping_place(&mut app, position);
                app.world_mut().resource_mut::<SelectedCounty>().0 = None;
                app.world_mut().trigger(click());
                assert_eq!(
                    app.world().resource::<SelectedCounty>().0,
                    selects,
                    "{position:?} leaves the world live"
                );
                assert_eq!(sent(&mut app), opens, "{position:?}");
            }
        }
        app.world_mut().resource_mut::<SelectedCounty>().0 = None;
        support::show(&mut app, Place::entering(Workspace::Production));
        app.world_mut().trigger(click());
        assert_eq!(app.world().resource::<SelectedCounty>().0, None);
        assert_eq!(sent(&mut app), []);
    }

    fn assert_tour_blocks_county_pointer_events(app: &mut App, click: PointerClick) {
        app.init_resource::<HoveredCounty>();
        app.world_mut()
            .entity_mut(click.entity)
            .observe(hover_county);
        let over = PointerOver {
            entity: click.entity,
            pointer: click.pointer.clone(),
            hit: click.hit.clone(),
        };
        support::put_at_keeping_place(app, NavigationSnapshot::interface_tour());
        app.world_mut().trigger(over.clone());
        app.world_mut().trigger(click);
        assert_eq!(app.world().resource::<SelectedCounty>().0, None);
        assert_eq!(app.world().resource::<HoveredCounty>().0, None);
        support::put_at_keeping_place(app, NavigationSnapshot::in_game());
        app.world_mut().trigger(over);
        assert_eq!(app.world().resource::<HoveredCounty>().0, Some(42));
    }

    #[test]
    fn hovering_a_county_follows_the_live_world_and_the_organizer_popover() {
        use bevy::picking::backend::HitData;
        use bevy::picking::pointer::{Location, PointerId};
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            crate::test_support::HeadlessVisibilityPlugin,
        ));
        app.init_resource::<HoveredCounty>()
            .init_resource::<ObserverUiState>()
            .add_plugins(NavigationPlugin);
        let entity = app
            .world_mut()
            .spawn(CountySlab {
                atlas_index: 42,
                fips: "26163".into(),
                outline: Handle::default(),
            })
            .observe(hover_county)
            .id();
        let over = || PointerOver {
            entity,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: bevy::camera::NormalizedRenderTarget::None {
                        width: 0,
                        height: 0,
                    },
                    position: Vec2::ZERO,
                },
            ),
            hit: HitData::new(Entity::PLACEHOLDER, 1.0, Some(Vec3::ZERO), Some(Vec3::Y)),
        };
        for (view, position, hovered) in [
            (Place::MAP, NavigationSnapshot::warning(), false),
            (Place::MAP, NavigationSnapshot::title_home(), false),
            (Place::MAP, NavigationSnapshot::pause_menu(), false),
            (Place::MAP, NavigationSnapshot::in_game(), true),
            (
                Place::MAP,
                NavigationSnapshot::in_game_with_popover(PopoverKind::LensPicker),
                true,
            ),
            (Place::ORGANIZER, NavigationSnapshot::in_game(), true),
            (
                Place::ORGANIZER,
                NavigationSnapshot::in_game_with_popover(PopoverKind::TimeControls),
                false,
            ),
        ] {
            support::put_at(&mut app, position.at(view));
            app.world_mut().resource_mut::<HoveredCounty>().0 = None;
            app.world_mut().trigger(over());
            assert_eq!(
                app.world().resource::<HoveredCounty>().0,
                hovered.then_some(42),
                "{view:?} hover at {position:?}"
            );
        }
    }

    #[test]
    fn map_bootstrap_loads_the_atlas_without_creating_a_render_scene() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            crate::test_support::HeadlessVisibilityPlugin,
        ));
        app.insert_resource(ObserverSession::new(CampaignId::from_uuid(Uuid::nil())));
        app.add_plugins(crate::map::MapPlugin);
        app.update();
        assert!(app.world().contains_resource::<CountyAtlas>());
        let world = app.world_mut();
        assert_eq!(
            world
                .query_filtered::<Entity, With<Camera2d>>()
                .iter(world)
                .count(),
            0
        );
        assert_eq!(
            world
                .query_filtered::<Entity, With<Mesh2d>>()
                .iter(world)
                .count(),
            0
        );
    }

    #[test]
    fn michigan_land_probes_hit_island_and_mainland_prisms_but_not_water() {
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("committed atlas");
        let triangles = crate::tessellate::tessellate(&atlas);
        let probes = crate::atlas::land_probes::load();
        for index in 0..atlas.len() {
            let county = atlas.county(index).expect("county");
            if !county.fips.starts_with("26") {
                continue;
            }
            let origin = county.centroid;
            let (body, _) = county_prism(&atlas, &triangles, index, origin);
            let Some(VertexAttributeValues::Float32x3(positions)) =
                body.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("prism positions");
            };
            for probe in &probes {
                let point = scene_point(Vec2::from_array(probe.epsg5070), origin, 1.0);
                let point = Vec2::new(point.x, point.z);
                let hit = positions.as_chunks::<3>().0.iter().any(|triangle| {
                    if !triangle.iter().all(|p| p[1].to_bits() == 1.0_f32.to_bits()) {
                        return false;
                    }
                    let a = Vec2::new(triangle[0][0], triangle[0][2]);
                    let b = Vec2::new(triangle[1][0], triangle[1][2]);
                    let c = Vec2::new(triangle[2][0], triangle[2][2]);
                    let sides = [
                        (b - a).perp_dot(point - a),
                        (c - b).perp_dot(point - b),
                        (a - c).perp_dot(point - c),
                    ];
                    sides.iter().all(|side| *side >= 0.0) || sides.iter().all(|side| *side <= 0.0)
                });
                assert_eq!(
                    hit,
                    probe.county_fips.as_deref() == Some(county.fips),
                    "{} in {}",
                    probe.label,
                    county.fips
                );
            }
        }
    }

    #[test]
    fn all_michigan_counties_have_finite_closed_geometry_on_the_real_projection() {
        let atlas = CountyAtlas::parse(include_bytes!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../assets/map/county_atlas.bin"
        )))
        .expect("committed atlas");
        let triangles = crate::tessellate::tessellate(&atlas);
        let indices: Vec<_> = (0..atlas.len())
            .filter(|index| atlas.county(*index).expect("index").fips.starts_with("26"))
            .collect();
        assert_eq!(indices.len(), 83);
        for index in indices {
            let county = atlas.county(index).expect("county");
            let origin = county.centroid;
            let (mesh, outline) = county_prism(&atlas, &triangles, index, origin);
            let Some(VertexAttributeValues::Float32x3(positions)) =
                mesh.attribute(Mesh::ATTRIBUTE_POSITION)
            else {
                panic!("positions");
            };
            assert_ne!(positions.len(), 0);
            assert_eq!(positions.len() % 3, 0);
            assert!(positions.iter().flatten().all(|value| value.is_finite()));
            assert!(positions.iter().any(|point| point[1] == 0.0));
            assert!(positions
                .iter()
                .any(|point| point[1].to_bits() == 1.0_f32.to_bits()));
            let Some(VertexAttributeValues::Float32x3(normals)) =
                mesh.attribute(Mesh::ATTRIBUTE_NORMAL)
            else {
                panic!("normals");
            };
            assert_eq!(normals.len(), positions.len());
            assert!(normals.iter().any(|normal| normal[1] > 0.999));
            assert!(normals.iter().any(|normal| normal[1] < -0.999));
            assert_eq!(outline.primitive_topology(), PrimitiveTopology::LineList);
        }
    }
}

#[cfg(test)]
#[path = "map_scope_tests.rs"]
mod scope_tests;
