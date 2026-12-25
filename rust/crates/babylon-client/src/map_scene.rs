//! Rebuild geographic geometry only when the admitted campaign scope changes.
use super::symbols::MapLabelExclusions;
use super::{
    relationships, CountySlab, MapGeometry, MapLegend, MapOrbit, ObserverMapCamera, BASE_HEIGHT,
    DATA_HEIGHT, MAP_LAYER, METRES_TO_SCENE,
};
use crate::atlas::CountyAtlas;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::map::CountyMapScope;
use crate::navigation::Navigation;
use crate::navigation::Workspace;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverFontRole;
use crate::observer_ui::ObserverViewport;
use crate::tessellate::Tessellation;
use babylon_interface::theme::{CardPrints, ColorToken};
use bevy::camera::visibility::RenderLayers;
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::light::CascadeShadowConfigBuilder;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;
use relationships::CountyAnchors;

/// How far the sheet runs past the land, and its edge past the sheet.
const SHEET_MARGIN: f32 = 60.0;
const SHEET_EDGE: f32 = 6.0;
/// The side of the table, in lengths of the land.
const TABLE_SIDE: f32 = 3.4;
/// How far under an inset its caption stands, in metres of the map.
const INSET_CAPTION_DROP: f32 = 110_000.0;

#[derive(Component)]
pub(super) struct MapScene;

/// A name that stands at a point of the land in one workspace.
#[derive(Component)]
pub(super) struct GeographicLabel {
    pub(super) anchor: Vec3,
    pub(super) view: Workspace,
    pub(super) seat: Seat,
    /// The lowest rank takes its place first; a name with no room left stays hidden.
    pub(super) rank: u32,
}

/// Where a name stands to its point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Seat {
    /// Above it, or beside that where the edge of the view is near.
    Above,
    /// On it and nowhere else, so that a name never stands on a neighbor's land.
    On,
    /// On it or as near as the view allows: the caption of an inset, read over the whole country.
    Caption,
}

impl Seat {
    /// The room kept free round a name.
    const fn gap(self) -> f32 {
        match self {
            Self::Above | Self::Caption => 6.0,
            Self::On => 1.0,
        }
    }

    fn rect(self, anchor: Vec2, bounds: Rect, size: Vec2) -> Option<Rect> {
        match self {
            Self::Above => crate::production_layout::place_label(anchor, bounds, size, &[]),
            Self::On => {
                let rect = Rect::from_center_size(anchor, size);
                (bounds.contains(rect.min) && bounds.contains(rect.max)).then_some(rect)
            }
            Self::Caption => {
                let room = bounds.inflate(-4.0);
                let half = size * 0.5;
                let fits = size.cmple(room.size()).all();
                fits.then(|| {
                    let center = anchor.clamp(room.min + half, room.max - half);
                    Rect::from_center_size(center, size)
                })
            }
        }
    }
}

/// How a name on the land is set.
pub(super) struct NameStyle {
    pub(super) size: f32,
    pub(super) color: Color,
    pub(super) role: ObserverFontRole,
    pub(super) ground: Color,
    pub(super) pad: UiRect,
}

/// The bundle of a name on the land, hidden until it is placed.
pub(super) fn geographic_label(
    name: impl Into<String>,
    style: NameStyle,
    label: GeographicLabel,
) -> impl Bundle {
    let surface = match label.view {
        Workspace::Organizer => SurfaceId::OrganizerWorkspace,
        _ => SurfaceId::ObserverShell,
    };
    (
        Text::new(name),
        TextFont {
            font_size: FontSize::Px(style.size),
            ..default()
        },
        TextColor(style.color),
        style.role,
        Node {
            position_type: PositionType::Absolute,
            padding: style.pad,
            ..default()
        },
        BackgroundColor(style.ground),
        ZIndex(4),
        Pickable::IGNORE,
        Visibility::Hidden,
        label,
        MapScene,
        DeclaredSurface::new(surface),
    )
}

#[derive(SystemParam)]
pub(super) struct SceneAssets<'w> {
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    prints: Option<Res<'w, CardPrints>>,
}

pub(super) fn setup_map(
    mut commands: Commands,
    atlas: Res<CountyAtlas>,
    scope: Res<CountyMapScope>,
    mut assets: SceneAssets,
    old: Query<Entity, With<MapScene>>,
    mut rendered: Local<Option<CountyMapScope>>,
    mut triangles: Local<Option<Tessellation>>,
) {
    if rendered.as_ref() == Some(&scope) {
        return;
    }
    *rendered = Some(scope.clone());
    for entity in &old {
        commands.entity(entity).despawn();
    }
    commands.insert_resource(CountyAnchors::default());
    commands.insert_resource(MapGeometry::default());
    let counties = scope.counties();
    let Some(bounds) = scope_bounds(&atlas, counties) else {
        return;
    };
    let origin = bounds.center();
    let extent = bounds.size() * METRES_TO_SCENE;
    let triangles = triangles.get_or_insert_with(|| crate::tessellate::tessellate(&atlas));
    commands.insert_resource(CountyAnchors::from_atlas(&atlas, counties, origin));
    for &index in counties {
        spawn_county(&mut commands, &mut assets, &atlas, triangles, index, origin);
    }
    spawn_map_scene(&mut commands, extent, origin, &mut assets);
    spawn_insets(&mut commands, &atlas, counties, origin);
    let Some(wayne_index) = atlas
        .index_of_fips("26163")
        .filter(|index| counties.contains(index))
    else {
        return;
    };
    let adjacent = atlas
        .neighbors(wayne_index)
        .iter()
        .map(|index| *index as usize);
    for index in std::iter::once(wayne_index)
        .chain(adjacent)
        .filter(|index| counties.contains(index))
    {
        let Some(county) = atlas.county(index) else {
            continue;
        };
        let anchor = super::scene_point(county.centroid, origin, BASE_HEIGHT);
        let wayne = index == wayne_index;
        commands.spawn(geographic_label(
            county.name.to_uppercase(),
            NameStyle {
                size: if wayne { 22.0 } else { 13.0 },
                color: if wayne { theme::PAPER } else { theme::GRAY },
                role: ObserverFontRole::Display,
                ground: theme::INK.with_alpha(if wayne { 0.72 } else { 0.5 }),
                pad: UiRect::ZERO,
            },
            GeographicLabel {
                anchor,
                view: Workspace::Organizer,
                seat: Seat::Above,
                rank: u32::from(!wayne),
            },
        ));
    }
}

fn scope_bounds(atlas: &CountyAtlas, counties: &[usize]) -> Option<Rect> {
    counties
        .iter()
        .filter_map(|&i| atlas.county(i))
        .map(|c| Rect::from_corners(c.bbox.min, c.bbox.max))
        .reduce(|a, b| Rect::from_corners(a.min.min(b.min), a.max.max(b.max)))
}

fn spawn_county(
    commands: &mut Commands,
    assets: &mut SceneAssets,
    atlas: &CountyAtlas,
    triangles: &Tessellation,
    index: usize,
    origin: Vec2,
) {
    let county = atlas
        .county(index)
        .expect("scope admits each atlas identity");
    let (body, edge) = super::county_prism(atlas, triangles, index, origin);
    let outline = assets.materials.add(StandardMaterial {
        base_color: theme::INK,
        unlit: true,
        ..default()
    });
    commands
        .spawn((
            Mesh3d(assets.meshes.add(body)),
            MeshMaterial3d(assets.materials.add(StandardMaterial {
                base_color: theme::LAND,
                perceptual_roughness: 0.78,
                metallic: 0.08,
                ..default()
            })),
            Transform::from_scale(Vec3::new(1.0, BASE_HEIGHT, 1.0)),
            RenderLayers::layer(MAP_LAYER),
            MapScene,
            CountySlab {
                atlas_index: index,
                fips: county.fips.to_owned(),
                outline: outline.clone(),
            },
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .with_child((
            Mesh3d(assets.meshes.add(edge)),
            MeshMaterial3d(outline),
            RenderLayers::layer(MAP_LAYER),
            Pickable::IGNORE,
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ))
        .observe(super::hover_county)
        .observe(super::leave_county)
        .observe(super::select_county);
}

/// The table the map lies on, and the sheet the land is laid out on.
///
/// The table is drawn as it is lit, so it takes no light of its own; the sheet takes the shadows of the land.
fn spawn_table(commands: &mut Commands, extent: Vec2, assets: &mut SceneAssets) {
    let sheet = extent + Vec2::splat(SHEET_MARGIN);
    let mut lay = |size: Vec3, top: f32, material: StandardMaterial| {
        commands.spawn((
            Mesh3d(assets.meshes.add(Cuboid::from_size(size))),
            MeshMaterial3d(assets.materials.add(material)),
            Transform::from_xyz(0.0, top - size.y * 0.5, 0.0),
            RenderLayers::layer(MAP_LAYER),
            Pickable::IGNORE,
            MapScene,
            DeclaredSurface::new(SurfaceId::ObserverShell),
        ));
    };
    lay(
        Vec3::new(sheet.x, 10.0, sheet.y),
        -0.1,
        StandardMaterial {
            base_color: theme::INK,
            perceptual_roughness: 0.94,
            ..default()
        },
    );
    // The edge of the sheet, a little below it.
    lay(
        Vec3::new(sheet.x + SHEET_EDGE, 8.0, sheet.y + SHEET_EDGE),
        -1.1,
        StandardMaterial {
            base_color: theme::play(ColorToken::Chrome3),
            unlit: true,
            ..default()
        },
    );
    if let Some(prints) = &assets.prints {
        let side = extent.max_element() * TABLE_SIDE;
        lay(
            Vec3::new(side, 2.0, side),
            -10.1,
            StandardMaterial {
                base_color_texture: Some(prints.table().clone()),
                unlit: true,
                ..default()
            },
        );
    }
}

fn spawn_map_scene(commands: &mut Commands, extent: Vec2, origin: Vec2, assets: &mut SceneAssets) {
    spawn_table(commands, extent, assets);
    commands.spawn((
        DirectionalLight {
            color: theme::PAPER,
            illuminance: 9000.0,
            shadow_maps_enabled: true,
            ..default()
        },
        Transform::from_xyz(-400.0, 800.0, 300.0).looking_at(Vec3::ZERO, Vec3::Y),
        CascadeShadowConfigBuilder {
            first_cascade_far_bound: extent.max_element() * 0.5,
            maximum_distance: extent.max_element() * 6.0,
            ..default()
        }
        .build(),
        RenderLayers::layer(MAP_LAYER),
        MapScene,
    ));
    commands.spawn((
        DirectionalLight {
            color: theme::BLUE,
            illuminance: 1800.0,
            ..default()
        },
        Transform::from_xyz(500.0, 300.0, -300.0).looking_at(Vec3::ZERO, Vec3::Y),
        RenderLayers::layer(MAP_LAYER),
        MapScene,
    ));
    let orbit = MapOrbit::new(extent.max_element());
    commands.spawn((
        Camera3d::default(),
        // The observer never ships `tonemapping_luts`, so the default
        // TonyMcMapface curve (a LUT sampler) is unavailable. AcesFitted is a
        // LUT-free display transform that keeps exposure and color grading in
        // the pipeline; Bevy without the feature logs an error and renders an
        // untonemapped view instead.
        Tonemapping::AcesFitted,
        Camera {
            clear_color: ClearColorConfig::Custom(theme::INK),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: 45.0_f32.to_radians(),
            near: 0.5,
            far: camera_far(extent, &orbit),
            ..default()
        }),
        orbit.transform(),
        RenderLayers::layer(MAP_LAYER),
        ObserverMapCamera,
        Msaa::Sample4,
        MapScene,
    ));
    commands.insert_resource(orbit);
    commands.insert_resource(MapGeometry { extent, origin });
    commands.spawn((
        Text::new("Campaign county geography"),
        TextFont {
            font_size: FontSize::Px(14.0),
            ..default()
        },
        TextColor(theme::PAPER),
        ObserverFontRole::Body,
        Node {
            position_type: PositionType::Absolute,
            max_width: px(700),
            padding: UiRect::axes(px(10), px(6)),
            ..default()
        },
        BackgroundColor(theme::INK),
        ZIndex(4),
        Pickable::IGNORE,
        Visibility::Hidden,
        MapLegend,
        MapScene,
        DeclaredSurface::new(SurfaceId::ObserverShell),
    ));
}

pub(super) fn camera_far(extent: Vec2, orbit: &MapOrbit) -> f32 {
    // The far corner remains inside the frustum at maximum allowed pan and zoom.
    orbit.rig.distance.max(orbit.fitted_distance * 3.0)
        + extent.length() * 1.5
        + DATA_HEIGHT
        + 100.0
}

fn spawn_insets(commands: &mut Commands, atlas: &CountyAtlas, counties: &[usize], origin: Vec2) {
    for (prefix, caption) in [
        ("02", "Alaska · relocated inset · 35% scale"),
        ("15", "Hawaii · relocated inset · original scale"),
    ] {
        let indices: Vec<_> = counties
            .iter()
            .copied()
            .filter(|&i| atlas.county(i).is_some_and(|c| c.fips.starts_with(prefix)))
            .collect();
        let Some(bounds) = scope_bounds(atlas, &indices) else {
            continue;
        };
        let anchor = super::scene_point(
            Vec2::new(bounds.center().x, bounds.min.y - INSET_CAPTION_DROP),
            origin,
            BASE_HEIGHT,
        );
        commands.spawn(geographic_label(
            caption,
            NameStyle {
                size: 14.0,
                color: theme::PAPER,
                role: ObserverFontRole::Body,
                ground: theme::INK,
                pad: UiRect::axes(px(6), px(4)),
            },
            GeographicLabel {
                anchor,
                view: Workspace::Map,
                seat: Seat::Caption,
                rank: 0,
            },
        ));
    }
}

#[derive(SystemParam)]
pub(super) struct InsetPlacement<'w, 's> {
    exclusions: Res<'w, MapLabelExclusions>,
    position: Navigation<'w>,
    viewport: Res<'w, ObserverViewport>,
    scale: Res<'w, UiScale>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera: Query<'w, 's, (&'static Camera, &'static Transform), With<ObserverMapCamera>>,
    labels: Query<
        'w,
        's,
        (
            Entity,
            &'static GeographicLabel,
            &'static ComputedNode,
            &'static mut Node,
            &'static mut Visibility,
        ),
    >,
}

pub(super) fn place_geographic_labels(mut placement: InsetPlacement) {
    let active = placement.position.world_clear();
    let mut taken = placement.exclusions.0.clone();
    let mut order: Vec<_> = placement
        .labels
        .iter()
        .map(|(entity, label, ..)| (label.rank, entity))
        .collect();
    order.sort_unstable();
    for (_, entity) in order {
        let Ok((_, label, computed, mut node, mut visibility)) = placement.labels.get_mut(entity)
        else {
            continue;
        };
        let reads_here = Some(label.view) == placement.position.workspace()
            && (label.seat != Seat::Caption || placement.position.open_state().is_none());
        let rect = if active && reads_here {
            match (
                placement.viewport.0,
                placement.camera.single(),
                placement.windows.single(),
            ) {
                (Some(bounds), Ok((camera, transform)), Ok(window)) => {
                    let size = computed.size() / window.scale_factor();
                    (size.is_finite() && size.min_element() > 0.0)
                        .then(|| {
                            camera
                                .world_to_viewport(&GlobalTransform::from(*transform), label.anchor)
                                .ok()
                                .and_then(|anchor| label.seat.rect(anchor, bounds, size))
                        })
                        .flatten()
                }
                _ => None,
            }
        } else {
            None
        };
        // Keep the geographic names at their land and give the player controls priority.
        let rect = rect.filter(|label_rect| {
            taken.iter().all(|occupied| {
                label_rect
                    .intersect(occupied.inflate(label.seat.gap()))
                    .is_empty()
            })
        });
        visibility.set_if_neq(if rect.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if let Some(rect) = rect {
            taken.push(rect);
            let left = px(rect.min.x / placement.scale.0);
            let top = px(rect.min.y / placement.scale.0);
            if node.left != left {
                node.left = left;
            }
            if node.top != top {
                node.top = top;
            }
        }
    }
}

pub(super) fn fit_orbit(orbit: &mut MapOrbit, extent: Vec2, aspect: f32) {
    if !aspect.is_finite() || aspect <= 0.0 || extent.min_element() <= 0.0 {
        return;
    }
    let vertical = 45.0_f32.to_radians() * 0.5;
    let half_angle = (vertical.tan() * aspect.min(1.0)).atan();
    let radius = extent.length() * 0.5 + BASE_HEIGHT + DATA_HEIGHT;
    orbit.fit(radius / half_angle.sin());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::navigation::{support, NavigationPlugin, NavigationSnapshot};

    #[test]
    fn geographic_names_are_placed_only_in_a_live_world_with_no_popover() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins)
            .add_plugins(NavigationPlugin)
            .init_resource::<MapLabelExclusions>()
            .insert_resource(ObserverViewport(Some(projection_fixture::VIEWPORT)))
            .insert_resource(UiScale(1.0))
            .add_systems(Update, place_geographic_labels);
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut().spawn(projection_fixture::map_camera());
        let label = app
            .world_mut()
            .spawn((
                GeographicLabel {
                    anchor: Vec3::ZERO,
                    view: Workspace::Map,
                    seat: Seat::Above,
                    rank: 0,
                },
                ComputedNode {
                    size: Vec2::new(60.0, 20.0),
                    ..default()
                },
                Node::default(),
                Visibility::Hidden,
            ))
            .id();
        for position in projection_fixture::covered_positions()
            .into_iter()
            .chain([NavigationSnapshot::in_game()])
        {
            let placed = position == NavigationSnapshot::in_game();
            support::put_at(&mut app, position);
            app.update();
            assert_eq!(
                *app.world().get::<Visibility>(label).expect("the label"),
                if placed {
                    Visibility::Visible
                } else {
                    Visibility::Hidden
                },
                "geographic name at {position:?}"
            );
        }
    }

    #[test]
    fn national_camera_fits_corners_and_keeps_maximum_pan_zoom_finite() {
        let extent = Vec2::new(4625.4, 4310.3);
        for aspect in [0.5, 1.0, 2.0] {
            let mut orbit = MapOrbit::new(extent.max_element());
            fit_orbit(&mut orbit, extent, aspect);
            let far = camera_far(extent, &orbit);
            let view = orbit.transform().to_matrix().inverse();
            let projection = bevy::math::proj::perspective(45.0_f32.to_radians(), aspect, 0.5, far);
            for x in [-extent.x * 0.5, extent.x * 0.5] {
                for z in [-extent.y * 0.5, extent.y * 0.5] {
                    for y in [0.0, BASE_HEIGHT + DATA_HEIGHT] {
                        let clip = projection * view * Vec4::new(x, y, z, 1.0);
                        assert!(clip.is_finite());
                        assert!(clip.w > 0.0);
                        assert!((clip.x / clip.w).abs() <= 1.0);
                        assert!((clip.y / clip.w).abs() <= 1.0);
                        assert!((0.0..=1.0).contains(&(clip.z / clip.w)));
                    }
                }
            }
            orbit.rig.distance = orbit.fitted_distance * 3.0;
            orbit.rig.target.x = extent.x;
            orbit.rig.target.z = extent.y;
            let camera = orbit.transform().translation;
            for corner in [
                Vec3::new(-extent.x * 0.5, 0.0, -extent.y * 0.5),
                Vec3::new(extent.x * 0.5, BASE_HEIGHT + DATA_HEIGHT, extent.y * 0.5),
            ] {
                assert!(camera.distance(corner) < camera_far(extent, &orbit));
            }
        }
    }
}

/// A camera that places the world origin at the centre of a 1000 by 800 viewport, for tests of
/// systems that project labels and symbols.
#[cfg(test)]
pub(super) mod projection_fixture {
    use super::ObserverMapCamera;
    use crate::navigation::NavigationSnapshot;
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo};
    use bevy::prelude::*;

    /// Every position where the world is not live with no popover over it.
    pub(in super::super) fn covered_positions() -> Vec<NavigationSnapshot> {
        crate::navigation::support::positions()
            .into_iter()
            .filter(|position| !position.world_clear())
            .collect()
    }

    /// The viewport the camera projects into.
    pub(in super::super) const VIEWPORT: Rect = Rect {
        min: Vec2::ZERO,
        max: Vec2::new(1000.0, 800.0),
    };

    /// The camera, five units back from the origin and looking at it.
    pub(in super::super) fn map_camera() -> impl Bundle {
        (
            ObserverMapCamera,
            Camera {
                computed: ComputedCameraValues {
                    clip_from_view: bevy::math::proj::perspective(
                        std::f32::consts::FRAC_PI_4,
                        1.25,
                        0.1,
                        100.0,
                    ),
                    target_info: Some(RenderTargetInfo {
                        physical_size: UVec2::new(1000, 800),
                        scale_factor: 1.0,
                    }),
                    ..default()
                },
                ..default()
            },
            Transform::from_xyz(0.0, 0.0, 5.0),
        )
    }
}
