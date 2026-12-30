//! The scene of the two maps: its camera, its light, its sheets, and the picture drawn on them.
//! The picture is drawn again only when a number or the place that shows changed.

use std::collections::BTreeSet;

use babylon_interface::theme::CardPrints;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::observer_reader::CountyBooks;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::{NoFrustumCulling, RenderLayers};
use bevy::core_pipeline::tonemapping::Tonemapping;
use bevy::ecs::system::SystemParam;
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::mesh::PrimitiveTopology;
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::close;
use super::ink::{self, Inks};
use super::land::{self, Ground, Outline};
use super::picture::{self, Name, Picture, Ribbon};
use super::read::Current;
use super::reading::Reading;
use super::rivers::{self, Network};
use crate::atlas::CountyAtlas;
use crate::classes;
use crate::classes::scene::Pointer;
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::{Navigation, Workspace};
use crate::observer_focus::ObserverKeyboardClaim;
use crate::observer_io::ObserverSet;
use crate::observer_map3d::money_map::rail;
use crate::observer_map3d::CIRCULATION_LAYER;
use crate::observer_theme as theme;
use crate::observer_ui::ObserverViewport;
use crate::orbit::OrbitRig;
use crate::selection::Selection;
use crate::tessellate::{self, Tessellation};

/// The vertical field of view of the camera, in radians.
const FIELD_OF_VIEW: f32 = 0.453_785_6;
/// The shape of the view the camera's distances are set for. A narrower one stands farther back.
const SHAPE: f32 = 16.0 / 9.0;

/// Whether the maps stand close to one place, or far enough back for the whole country.
#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Near(pub(super) bool);

/// What the maps show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum View {
    Country,
    /// The place whose books hold the county the player stands in.
    Place(CountyGeoid),
}

/// What shows, worked out of how close the maps stand, where the player stands and what is read.
#[derive(SystemParam)]
pub(super) struct Showing<'w> {
    near: Res<'w, Near>,
    selected: Res<'w, Selection>,
    pub(super) current: Res<'w, Current>,
}

impl Showing<'_> {
    pub(super) fn is_changed(&self) -> bool {
        self.near.is_changed() || self.selected.is_changed() || self.current.is_changed()
    }

    pub(super) fn view(&self) -> View {
        View::of(*self.near, &self.selected, &self.current)
    }
}

impl View {
    /// Without a reading no one knows which counties a place holds, so the country shows bare.
    pub(super) fn of(near: Near, selected: &Selection, current: &Current) -> Self {
        current
            .reading()
            .filter(|_| near.0)
            .and_then(|reading| reading.books.place_of(selected.place()))
            .map_or(Self::Country, Self::Place)
    }

    /// Where the camera looks, its pitch and how far back it stands.
    const fn pose(self) -> (Vec3, f32, f32) {
        match self {
            Self::Country => (Vec3::new(-1.6, 3.5, 0.3), 0.50, 28.0),
            Self::Place(_) => (Vec3::new(0.0, 1.9, 0.2), 0.56, 17.5),
        }
    }
}

/// The root of the scene. It stays spawned and hides by state.
#[derive(Component)]
struct CirculationScene;

/// The camera of the scene. It is active only in the workspace.
#[derive(Component)]
pub(super) struct CirculationCamera;

/// A part of the picture, which leaves when the picture is drawn again.
#[derive(Component)]
struct PicturePart;

/// The land of both sheets for one view.
#[derive(Component)]
struct Sheets(View);

/// The atlas cut to triangles, and the country laid out.
#[derive(Resource)]
struct Geography {
    triangles: Tessellation,
    country: Outline,
}

/// The ways of the money, for the books they were found for.
#[derive(Resource, Default)]
struct Ways {
    books: CountyBooks,
    ends: usize,
    network: Network,
}

/// The names of the picture, and where a press opens a place.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub(super) struct PictureNames {
    pub(super) names: Vec<Name>,
    spots: Vec<(CountyGeoid, Vec3)>,
}

#[derive(Resource)]
struct Grounds {
    fill: Handle<StandardMaterial>,
    seams: Handle<StandardMaterial>,
    borders: Handle<StandardMaterial>,
    river: Handle<StandardMaterial>,
}

#[derive(SystemParam)]
struct Workshop<'w, 's> {
    commands: Commands<'w, 's>,
    meshes: ResMut<'w, Assets<Mesh>>,
    materials: ResMut<'w, Assets<StandardMaterial>>,
    grounds: Res<'w, Grounds>,
    roots: Query<'w, 's, Entity, With<CirculationScene>>,
}

/// The camera's pose, and whether the player chose it. Home, and another view, let it follow
/// the view again.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
struct Orbit {
    rig: OrbitRig,
    /// What it looks at.
    view: View,
    held: bool,
}

impl Default for Orbit {
    fn default() -> Self {
        Self {
            rig: framed(View::Country, SHAPE),
            view: View::Country,
            held: false,
        }
    }
}

fn framed(view: View, aspect: f32) -> OrbitRig {
    let (at, pitch, far) = view.pose();
    let narrow = (SHAPE / aspect.max(0.1)).max(1.0);
    OrbitRig::new(at, 0.0, pitch, far * narrow)
}

fn setup(mut commands: Commands, mut materials: ResMut<Assets<StandardMaterial>>) {
    let layer = RenderLayers::layer(CIRCULATION_LAYER);
    let line = |color: Color| StandardMaterial {
        base_color: color,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    };
    commands.insert_resource(Grounds {
        fill: materials.add(StandardMaterial {
            base_color: Color::from(LinearRgba::gray(0.55)),
            perceptual_roughness: 0.8,
            metallic: 0.04,
            ..default()
        }),
        seams: materials.add(line(theme::INK.with_alpha(0.12))),
        borders: materials.add(line(theme::INK.with_alpha(0.8))),
        river: materials.add(StandardMaterial {
            unlit: true,
            cull_mode: None,
            ..default()
        }),
    });
    commands
        .spawn((
            CirculationScene,
            DeclaredSurface::new(SurfaceId::Circulation),
            Transform::default(),
            Visibility::Hidden,
            layer.clone(),
        ))
        .with_children(|scene| {
            scene.spawn((
                DirectionalLight {
                    color: theme::PAPER,
                    illuminance: 9000.0,
                    shadow_maps_enabled: true,
                    ..default()
                },
                Transform::from_xyz(-6.0, 11.0, 8.0).looking_at(Vec3::ZERO, Vec3::Y),
                CascadeShadowConfigBuilder {
                    num_cascades: 1,
                    minimum_distance: 8.0,
                    first_cascade_far_bound: 60.0,
                    maximum_distance: 60.0,
                    ..default()
                }
                .build(),
                layer.clone(),
            ));
            scene.spawn((
                DirectionalLight {
                    color: theme::PAPER,
                    illuminance: 2600.0,
                    ..default()
                },
                Transform::from_xyz(4.0, 4.0, 10.0).looking_at(Vec3::ZERO, Vec3::Y),
                layer.clone(),
            ));
        });
    commands.spawn((
        Camera3d::default(),
        Tonemapping::AcesFitted,
        Camera {
            is_active: false,
            clear_color: ClearColorConfig::Custom(theme::INK),
            ..default()
        },
        Projection::Perspective(PerspectiveProjection {
            fov: FIELD_OF_VIEW,
            near: 0.5,
            far: 300.0,
            ..default()
        }),
        Orbit::default().rig.transform(),
        layer,
        Msaa::Sample4,
        CirculationCamera,
    ));
}

/// Lays out the country, and the table under it, the first time the workspace opens.
fn lay_country(
    position: Navigation,
    known: Option<Res<Geography>>,
    atlas: Option<Res<CountyAtlas>>,
    prints: Option<Res<CardPrints>>,
    mut shop: Workshop,
) {
    if known.is_some() || position.workspace() != Some(Workspace::Circulation) {
        return;
    }
    let (Some(atlas), Ok(root)) = (atlas, shop.roots.single()) else {
        return;
    };
    let triangles = tessellate::tessellate(&atlas);
    let Some(country) = shop.sheets(root, &atlas, &triangles, View::Country, &Ground::Country)
    else {
        return;
    };
    let table = prints.map_or_else(
        || StandardMaterial::from(theme::PANEL),
        |prints| StandardMaterial::from(prints.table().clone()),
    );
    let table = StandardMaterial {
        unlit: true,
        ..table
    };
    let (board, wood) = (
        shop.meshes.add(Cuboid::new(150.0, 0.2, 150.0)),
        shop.materials.add(table),
    );
    shop.commands.spawn((
        Mesh3d(board),
        MeshMaterial3d(wood),
        Transform::from_xyz(4.0, -2.0, -6.0),
        NotShadowCaster,
        RenderLayers::layer(CIRCULATION_LAYER),
        ChildOf(root),
    ));
    shop.commands
        .insert_resource(Geography { triangles, country });
}

impl Workshop<'_, '_> {
    /// Lays out the land of a view on both of its sheets.
    fn sheets(
        &mut self,
        root: Entity,
        atlas: &CountyAtlas,
        triangles: &Tessellation,
        view: View,
        ground: &Ground,
    ) -> Option<Outline> {
        let land = land::lay(atlas, triangles, ground)?;
        let (span, apart) = match view {
            View::Country => (picture::SPAN, picture::APART),
            View::Place(_) => (close::SPAN, close::APART),
        };
        let meshes = [
            (&land.body, &self.grounds.fill),
            (&land.seams, &self.grounds.seams),
            (&land.borders, &self.grounds.borders),
        ]
        // One county has no seams.
        .into_iter()
        .filter(|(mesh, _)| mesh.count_vertices() > 0)
        .map(|(mesh, material)| (self.meshes.add(mesh.clone()), material.clone()))
        .collect::<Vec<_>>();
        let holder = self
            .commands
            .spawn((
                Sheets(view),
                Transform::default(),
                Visibility::Inherited,
                ChildOf(root),
            ))
            .id();
        // A place taller than it is wide stands no deeper than the others.
        let outline = land.outline().clone();
        let wide = span * outline.fit();
        for up in [0.0, apart] {
            for (mesh, material) in &meshes {
                self.commands.spawn((
                    Mesh3d(mesh.clone()),
                    MeshMaterial3d(material.clone()),
                    Transform::from_xyz(0.0, up, 0.0).with_scale(Vec3::splat(wide)),
                    NoFrustumCulling,
                    NotShadowCaster,
                    RenderLayers::layer(CIRCULATION_LAYER),
                    ChildOf(holder),
                ));
            }
        }
        Some(outline)
    }
}

/// The counties of the atlas that keep their books in one place.
fn counties_of(atlas: &CountyAtlas, reading: &Reading, place: CountyGeoid) -> Ground {
    Ground::Counties(
        reading
            .books
            .counties(place)
            .iter()
            .filter_map(|county| atlas.index_of_fips(county.as_str()))
            .collect(),
    )
}

/// The name of a place: its county, and how many more share its books.
pub(super) fn place_name(county: CountyGeoid, books: &CountyBooks, atlas: &CountyAtlas) -> String {
    let name = rail::location(Some(&format!("county:{}", county.as_str())), atlas);
    match books.counties(county).len() {
        0 | 1 => name,
        2 => format!("{name}, and 1 more county"),
        more => format!("{name}, and {} more counties", more - 1),
    }
}

/// Finds the ways of the money, once for each set of places.
fn find_ways(
    current: Res<Current>,
    geography: Option<Res<Geography>>,
    atlas: Option<Res<CountyAtlas>>,
    mut ways: ResMut<Ways>,
) {
    let (Some(reading), Some(geography), Some(atlas)) = (current.reading(), geography, atlas)
    else {
        return;
    };
    let ends: BTreeSet<EconomicLocation> = reading
        .flows
        .keys()
        .flat_map(|(from, to)| [*from, *to])
        .chain(
            reading
                .places
                .keys()
                .filter_map(|county| EconomicLocation::domestic_county(*county).ok()),
        )
        .chain(reading.territories.keys().copied())
        .collect();
    let known = ways.books == reading.books
        && ends
            .iter()
            .all(|end| ways.network.node_of(*end).is_some() || ways.ends == ends.len());
    if known && ways.ends > 0 {
        return;
    }
    let at = |point| {
        let at = geography.country.at(point);
        Vec2::new(at.x, at.z)
    };
    *ways = Ways {
        books: reading.books.clone(),
        ends: ends.len(),
        network: rivers::network(&atlas, &reading.books, ends, at),
    };
}

/// Draws the picture of what shows.
fn paint(
    showing: Showing,
    (geography, atlas): (Option<Res<Geography>>, Option<Res<CountyAtlas>>),
    mut ways: ResMut<Ways>,
    old: Query<Entity, With<PicturePart>>,
    mut sheets: Query<(Entity, &Sheets, &mut Visibility)>,
    (mut inks, mut names): (ResMut<Inks>, ResMut<PictureNames>),
    mut shop: Workshop,
) {
    let (Some(geography), Some(atlas), Ok(root)) = (geography, atlas, shop.roots.single()) else {
        return;
    };
    if !showing.is_changed() && !geography.is_added() {
        return;
    }
    let reading = showing.current.reading();
    let shown = showing.view();
    let mut there = false;
    for (entity, sheet, mut visible) in &mut sheets {
        there |= sheet.0 == shown;
        visible.set_if_neq(if sheet.0 == shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        if sheet.0 != shown && sheet.0 != View::Country {
            shop.commands.entity(entity).despawn();
        }
    }
    for entity in &old {
        shop.commands.entity(entity).despawn();
    }
    let picture = match (reading, shown) {
        (None, _) => Picture::default(),
        (Some(reading), View::Country) => {
            let rivers = ways.network.rivers(reading);
            picture::country(&ways.network, &rivers, reading, |county| {
                short_name(&atlas, county)
            })
        }
        (Some(reading), View::Place(county)) => {
            if !there {
                let ground = counties_of(&atlas, reading, county);
                shop.sheets(root, &atlas, &geography.triangles, shown, &ground);
            }
            close::place(county, reading, |end| match end {
                EconomicLocation::County(county) => short_name(&atlas, county.geoid()),
                _ => rail::location(Some(&end.to_string()), &atlas),
            })
        }
    };
    if !picture.ribbons.is_empty() {
        let mesh = shop.meshes.add(water(&picture.ribbons));
        let river = shop.grounds.river.clone();
        shop.commands.spawn((
            PicturePart,
            Mesh3d(mesh),
            MeshMaterial3d(river),
            NoFrustumCulling,
            NotShadowCaster,
            RenderLayers::layer(CIRCULATION_LAYER),
            DeclaredSurface::new(SurfaceId::Circulation),
            ChildOf(root),
        ));
    }
    for part in &picture.pen.0 {
        let drawn = inks.part(
            &mut shop.meshes,
            &mut shop.materials,
            part,
            CIRCULATION_LAYER,
        );
        let mut spawned = shop.commands.spawn((PicturePart, drawn, ChildOf(root)));
        if let Some(flat) = ink::shadowless(part) {
            spawned.insert(flat);
        }
    }
    names.set_if_neq(PictureNames {
        names: picture.names,
        spots: picture.spots,
    });
}

fn short_name(atlas: &CountyAtlas, county: CountyGeoid) -> String {
    atlas
        .index_of_fips(county.as_str())
        .and_then(|index| atlas.county(index))
        .map(|county| county.name.to_owned())
        .unwrap_or_default()
}

/// The rivers as one mesh: flat, dark where they leave and bright where they arrive.
fn water(ribbons: &[Ribbon]) -> Mesh {
    let (mut points, mut colours) = (vec![], vec![]);
    for ribbon in ribbons {
        let span = ribbon.b - ribbon.a;
        let Ok(way) = Dir3::new(span) else {
            continue;
        };
        // To the right of the way, seen from above.
        let right = Vec3::new(-way.z, 0.0, way.x);
        let [near, far] = [ribbon.off, ribbon.off + ribbon.wide].map(|off| right * off);
        let [leaves, arrives] = [0.5, 1.0].map(|bright| theme::INK.mix(&ribbon.colour, bright));
        for (point, colour) in [
            (ribbon.a + near, leaves),
            (ribbon.a + far, leaves),
            (ribbon.b + far, arrives),
            (ribbon.a + near, leaves),
            (ribbon.b + far, arrives),
            (ribbon.b + near, arrives),
        ] {
            points.push(point.to_array());
            colours.push(colour.to_linear().to_f32_array());
        }
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; points.len()]);
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colours);
    mesh
}

/// Turns the pointer and the keys into the camera's pose, as on the map and in Classes.
fn steer(
    position: Navigation,
    pointer: Pointer,
    keys: Res<ButtonInput<KeyCode>>,
    claim: Option<Res<ObserverKeyboardClaim>>,
    time: Res<Time>,
    mut orbit: ResMut<Orbit>,
) {
    if position.workspace() != Some(Workspace::Circulation) || !position.world_clear() {
        return;
    }
    let mut next = *orbit;
    if !claim.is_some_and(|claim| claim.blocks_world_shortcuts()) {
        if keys.just_pressed(KeyCode::Home) {
            next.held = false;
        }
        next.rig = next.rig.with_keys(&keys, time.delta_secs().min(0.1));
    }
    if let Some(gesture) = pointer.gesture() {
        next.rig = next.rig.with_pointer(gesture);
    }
    if next.rig != orbit.rig {
        next.held = true;
        next.rig.clamp_distance(5.0, 90.0);
        next.rig.clamp_target(Vec2::splat(12.0));
    }
    if *orbit != next {
        *orbit = next;
    }
}

/// Keeps the camera on its pose and its viewport, and active only in the workspace.
fn sync_camera(
    position: Navigation,
    (viewport, windows): (Res<ObserverViewport>, Query<&Window, With<PrimaryWindow>>),
    showing: Showing,
    mut orbit: ResMut<Orbit>,
    mut cameras: Query<(&mut Camera, &mut Transform), With<CirculationCamera>>,
    mut scenes: Query<&mut Visibility, With<CirculationScene>>,
) {
    let Ok((mut camera, mut transform)) = cameras.single_mut() else {
        return;
    };
    let shown = position.workspace() == Some(Workspace::Circulation);
    if camera.is_active != shown {
        camera.is_active = shown;
    }
    for mut scene in &mut scenes {
        scene.set_if_neq(if shown {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let rect = viewport
        .0
        .filter(|rect| rect.width() >= 1.0 && rect.height() >= 1.0);
    if let (Some(rect), Ok(window)) = (rect, windows.single()) {
        let next = classes::scene::physical_viewport(rect, window);
        if camera.viewport.as_ref().is_none_or(|old| {
            old.physical_position != next.physical_position
                || old.physical_size != next.physical_size
        }) {
            camera.viewport = Some(next);
        }
    }
    let view = showing.view();
    let mut next = *orbit;
    next.held &= next.view == view;
    next.view = view;
    if !next.held {
        let aspect = rect.map_or(SHAPE, |rect| rect.width() / rect.height());
        next.rig = framed(view, aspect);
    }
    if *orbit != next {
        *orbit = next;
    }
    transform.set_if_neq(orbit.rig.transform());
}

/// The system that gives the camera its pose. What follows the camera runs after.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct CirculationPose;

/// How near the pointer must be to a place to open it, in window pixels.
const REACH: f32 = 18.0;

/// The place whose pool or post the pointer presses on the map of the country.
pub(super) fn pressed(
    position: Navigation,
    names: Res<PictureNames>,
    windows: Query<&Window, With<PrimaryWindow>>,
    viewport: Res<ObserverViewport>,
    mouse: Res<ButtonInput<MouseButton>>,
    cameras: Query<(&Camera, &Transform), With<CirculationCamera>>,
) -> Option<CountyGeoid> {
    if !mouse.just_pressed(MouseButton::Left)
        || position.workspace() != Some(Workspace::Circulation)
    {
        return None;
    }
    let pointer = windows.single().ok()?.cursor_position()?;
    viewport.0?.contains(pointer).then_some(())?;
    let (camera, transform) = cameras.single().ok()?;
    let eye = GlobalTransform::from(*transform);
    names
        .spots
        .iter()
        .filter_map(|(county, at)| {
            let far = camera.world_to_viewport(&eye, *at).ok()?.distance(pointer);
            (far <= REACH).then_some((*county, far))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(county, _)| county)
}

/// Registers the scene.
pub(super) fn install(app: &mut App) {
    app.init_resource::<Inks>()
        .init_resource::<Near>()
        .init_resource::<Selection>()
        .init_resource::<Ways>()
        .init_resource::<PictureNames>()
        .init_resource::<Orbit>()
        .add_systems(Startup, setup)
        .add_systems(
            Update,
            steer.after(ObserverSet::Input).before(ObserverSet::Paint),
        )
        .add_systems(
            Update,
            (lay_country, find_ways, paint)
                .chain()
                .in_set(ObserverSet::Paint),
        )
        .add_systems(
            Update,
            sync_camera
                .in_set(CirculationPose)
                .after(ObserverSet::Paint),
        );
}

#[cfg(test)]
mod tests {
    use super::super::reading::support as reading;
    use super::*;
    use babylon_kernel::economic_location::ForeignCounterpart;

    #[test]
    fn a_river_is_flat_brighter_where_it_arrives_and_on_the_right_of_its_way() {
        let mesh = water(&[Ribbon {
            a: Vec3::ZERO,
            b: Vec3::X,
            off: 0.1,
            wide: 0.2,
            colour: theme::FLOW_MONEY,
        }]);
        let points = mesh
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|points| points.as_float3())
            .expect("points");
        // Going east, south is on the right.
        assert!(points
            .iter()
            .all(|[_, y, z]| *y == 0.0 && (0.099..0.301).contains(z)));
        assert_eq!(points.len(), 6);
    }

    /// How high a point of the country stands in the view: more is higher.
    fn height(at: Vec2, up: f32) -> f32 {
        let eye = framed(View::Country, SHAPE)
            .transform()
            .to_matrix()
            .inverse();
        let point = Vec3::new(at.x, 0.0, at.y) * picture::SPAN + Vec3::Y * up;
        let seen = eye.transform_point3(point);
        seen.y / -seen.z
    }

    #[test]
    fn what_stands_south_of_the_money_s_map_is_clear_of_the_posts_below_it() {
        // The north edge of the 48 states, in widths of the country, and half the height of a name.
        let posts = height(Vec2::new(0.0, -0.27), picture::TALL);
        let name = 11.0 / (597.0 / 2.0) * (FIELD_OF_VIEW / 2.0).tan();
        for south in [
            rivers::beside(ForeignCounterpart::Mexico),
            rivers::beside(ForeignCounterpart::LatinAmericaCaribbean),
            rivers::TERRITORIES,
            rivers::APART[1].west,
        ] {
            assert!(height(south, picture::APART) - name > posts, "{south}");
        }
    }

    #[test]
    fn a_place_shows_only_once_its_counties_are_read() {
        let read = Current::of(Ok(reading::reading()));
        // Oakland keeps its books in Wayne's place in this reading.
        let selected = Selection::of_county(Some(reading::county("26125")));
        let shown = |near, current: &Current| View::of(Near(near), &selected, current);
        assert_eq!(shown(true, &Current::default()), View::Country);
        assert_eq!(shown(false, &read), View::Country);
        assert_eq!(shown(true, &read), View::Place(reading::county("26163")));
    }

    #[test]
    fn a_narrow_view_stands_farther_back() {
        for view in [
            View::Country,
            View::Place(crate::class_graph::read::wayne()),
        ] {
            assert!(framed(view, 1.0).distance > framed(view, SHAPE).distance);
        }
    }
}
