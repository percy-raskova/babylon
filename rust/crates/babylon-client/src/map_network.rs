//! Disclosed domestic county owners as a geographic, schematic network.
//! Display offsets separate county aggregates; they are never factory locations.

use super::super::{MapOrbit, ObserverMapCamera, BASE_HEIGHT, MAP_LAYER};
use super::{
    CountyAnchors, RelationshipEntity, RelationshipLabel, RelationshipObservation, RoadSegment,
    RoadSegments,
};
use crate::decision_surface::{DeclaredSurface, SurfaceId};
use crate::navigation::Navigation;
use crate::navigation::Workspace;
use crate::observer::{ObservationContext, ObserverSession};
use crate::observer_io::ObserverSet;
use crate::observer_theme as theme;
use crate::observer_ui::NetworkSector;
use crate::observer_ui::{ObserverUiState, ObserverViewport, RoadLayer};
use crate::production::ProductionCommand;
use crate::trade_family::TradeFamily;
use babylon_kernel::economic_identity::EconomicFunction;
use babylon_kernel::geography::CountyGeoid;
use babylon_persistence::production_observation::ProductionSite;

use bevy::ecs::system::SystemParam;
use bevy::picking::pointer::PointerButton;
use bevy::prelude::*;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

#[path = "map_facilities.rs"]
mod facilities;
use self::facilities::{Active, Choice, LegendFocus};
use crate::map_economy_lens::MapLens;
use crate::observer_map3d::symbols::GeographicSymbol;
use crate::visual_assets::{MapSymbol, VisualAssets};
use babylon_persistence::identity::CampaignId;

#[path = "map_network_projection.rs"]
mod projection;
use crate::observer_ui::ObserverFontRole;
use crate::production_layout;
use bevy::camera::visibility::RenderLayers;
use bevy::window::PrimaryWindow;
#[path = "map_network_peers.rs"]
mod peers;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NodeKey {
    Site(String),
    EndBuyers(String),
}

#[derive(Clone, Debug, PartialEq)]
struct NetworkNode {
    key: NodeKey,
    symbols: Vec<MapSymbol>,
    site_id: String,
    county: String,
    /// The family of its trade. `None` for the people who buy.
    family: Option<TradeFamily>,
    position: Vec3,
    caption: String,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct NetworkLink {
    from: NodeKey,
    to: NodeKey,
    kind: NetworkLinkKind,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum NetworkLinkKind {
    Commodity { good: String, unit: String },
    Maintenance,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ExternalPeer {
    site_id: String,
    caption: String,
}

#[derive(Default)]
struct NetworkProjection {
    selected_county: Option<String>,
    external: BTreeMap<NodeKey, ExternalPeer>,
    nodes: BTreeMap<NodeKey, NetworkNode>,
    links: BTreeSet<NetworkLink>,
    total_cohorts: usize,
    total_links: usize,
    available: bool,
}

/// The family of the workplace's trade.
fn family_of(site: &ProductionSite) -> Option<TradeFamily> {
    TradeFamily::of_key(&site.function)
}

/// The name of the workplace's trade.
fn trade_of(site: &ProductionSite) -> &str {
    EconomicFunction::from_source_key(&site.function)
        .map_or(site.function.as_str(), |trade| trade.label())
}

fn node_caption(site: &ProductionSite, workforce: Option<(u64, u64)>) -> String {
    let mut text = format!(
        "{}\n{}",
        crate::production::site_subject(site),
        trade_of(site)
    );
    if let Some(code) = &site.industry_code {
        write!(text, " · NAICS {code}").expect("String write");
    }
    for process in &site.processes {
        write!(text, "\n{} / {}", process.output_good, process.output_unit).expect("String write");
    }
    if let Some((employed, reserve)) = workforce {
        write!(text, "\n{employed} employed · {reserve} reserve / Derived").expect("String write");
    }
    text.push_str("\nClick: trace connections · Circuit [P]: accounts");
    text
}

#[allow(
    clippy::cast_precision_loss,
    reason = "The bounded county node rank is only a schematic display offset."
)]
fn node_position(anchor: Vec3, rank: usize) -> Vec3 {
    anchor
        + Vec3::new(
            (rank % 3) as f32 * 12.0 - 12.0,
            0.0,
            (rank / 3) as f32 * 12.0 - 6.0,
        )
}

#[derive(Component)]
struct EconomyEntity;
#[derive(Component, Clone)]
struct EconomyNode {
    context: ObservationContext,
    node: NetworkNode,
}
#[derive(Component)]
struct EconomyLabel {
    key: NodeKey,
    position: Vec3,
}
#[derive(Component)]
struct NetworkLegend;
#[derive(Resource, Default)]
struct HoveredNode(Option<NodeKey>);
#[derive(Resource, Default)]
struct NetworkScope(Option<ObservationContext>);

/// The color of a node: its trade's family, or paper for the people who buy.
fn node_color(family: Option<TradeFamily>) -> Color {
    family.map_or(theme::PAPER, TradeFamily::color)
}

/// What a line of the network stands for: goods from a seller of one family, or upkeep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum LinkInk {
    Goods(Option<TradeFamily>),
    Upkeep,
}

impl LinkInk {
    fn color(self) -> Color {
        match self {
            Self::Goods(family) => node_color(family),
            Self::Upkeep => theme::GRAY,
        }
    }
}

/// Every family a node can have, and none.
fn node_families() -> impl Iterator<Item = Option<TradeFamily>> {
    TradeFamily::ALL.into_iter().map(Some).chain([None])
}

#[derive(Resource)]
struct NetworkAssets {
    marker: Handle<Mesh>,
    nodes: BTreeMap<Option<TradeFamily>, Handle<StandardMaterial>>,
    links: BTreeMap<LinkInk, Handle<StandardMaterial>>,
    selected: Handle<StandardMaterial>,
}

fn setup_network(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let material = |color| StandardMaterial {
        base_color: color,
        unlit: true,
        ..default()
    };
    commands.insert_resource(NetworkAssets {
        marker: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        nodes: node_families()
            .map(|family| (family, materials.add(material(node_color(family)))))
            .collect(),
        links: node_families()
            .map(LinkInk::Goods)
            .chain([LinkInk::Upkeep])
            .map(|ink| {
                (
                    ink,
                    materials.add(material(ink.color().mix(&theme::INK, 0.4))),
                )
            })
            .collect(),
        selected: materials.add(material(theme::PAPER)),
    });
}

/// What a shown network holds. With no network to read, the county panel says how to get one and
/// the map stays clear.
fn heading(projection: &NetworkProjection, filter: NetworkSector) -> String {
    let Some(county) = &projection.selected_county else {
        return "ECONOMY NETWORK\nSelect a county to inspect its direct suppliers and buyers."
            .into();
    };
    let cohorts = projection
        .nodes
        .keys()
        .chain(projection.external.keys())
        .filter(|key| matches!(key, NodeKey::Site(_)))
        .count();
    let counties = projection
        .nodes
        .values()
        .map(|node| &node.county)
        .collect::<BTreeSet<_>>()
        .len();
    format!("{county} + direct counterparts\n{cohorts} / {} disclosed cohorts · {counties} mapped counties\n{} / {} disclosed links · {}\n{} counterparts listed outside this map\nArrows: supplier → buyer; county aggregates, not factories\nChoose a workplace symbol to open its sites · dots trace other relationships",
        projection.total_cohorts, projection.links.len(), projection.total_links,
        filter.label(), projection.external.len())
}

fn heading_bundle(projection: &NetworkProjection, filter: NetworkSector) -> impl Bundle {
    (
        super::label_bundle(heading(projection, filter), None, 0, theme::PAPER),
        // At fractional UI scales, rounding the final content width can add a
        // wrapped line after height measurement. Keep both on the same width.
        LayoutConfig {
            use_rounding: false,
        },
    )
}

#[derive(SystemParam)]
struct NetworkArt<'w> {
    assets: Res<'w, NetworkAssets>,
    visual: Res<'w, VisualAssets>,
    meshes: ResMut<'w, Assets<Mesh>>,
}

fn rebuild_network(
    mut commands: Commands,
    observation: RelationshipObservation,
    mut art: NetworkArt,
    active: Res<Active>,
    (mut scope, mut hovered): (ResMut<NetworkScope>, ResMut<HoveredNode>),
    mut keyboard: LegendFocus,
    old: Query<(Entity, Option<&Mesh3d>), With<EconomyEntity>>,
) {
    let context = observation.session.context();
    if scope.0.as_ref() == Some(&context) && !observation.changed() && !active.is_changed() {
        return;
    }
    scope.0 = Some(context.clone());
    hovered.0 = None;
    for (entity, mesh) in &old {
        if let Some(mesh) = mesh {
            if mesh.0 != art.assets.marker {
                art.meshes.remove(mesh.0.id());
            }
        }
        commands.entity(entity).despawn();
    }
    if observation
        .position
        .scene(observation.session.organizer_enabled)
        != Workspace::Map
        || matches!(observation.ui.lens, MapLens::Money)
        || observation.ui.road_layer != RoadLayer::EconomyNetwork
    {
        return;
    }
    let good = match &observation.ui.lens {
        MapLens::Material { good, .. } => good.as_ref(),
        _ => None,
    };
    let mut projection = projection::project_network(
        &observation.frame,
        &observation.session,
        &observation.anchors,
        observation.selected.county(),
        observation.ui.network_sector,
        good,
    );
    if matches!(observation.ui.lens, MapLens::Relationships) {
        for node in projection.nodes.values_mut() {
            if node.symbols.is_empty() {
                node.position.y = BASE_HEIGHT + 8.0;
            } else {
                node.position = observation
                    .anchors
                    .county_position(&node.county)
                    .expect("the projected group has a county anchor");
            }
        }
    }
    if projection.available {
        commands
            .spawn(heading_bundle(&projection, observation.ui.network_sector))
            .remove::<RelationshipEntity>()
            .insert((
                EconomyEntity,
                Pickable::IGNORE,
                crate::observer_map3d::symbols::MapObstruction,
            ));
        facilities::spawn(
            &mut commands,
            &projection,
            &observation,
            &art.visual,
            &active,
            &mut keyboard,
        );
    }
    spawn_network_connections(
        &mut commands,
        &art.assets,
        &mut art.meshes,
        &projection,
        observation.selected.site(),
    );
    peers::spawn_peers(&mut commands, &projection, &context);
    spawn_network_nodes(
        &mut commands,
        &art.assets,
        projection,
        &context,
        observation.selected.site(),
    );
}

fn spawn_network_connections(
    commands: &mut Commands,
    assets: &NetworkAssets,
    meshes: &mut Assets<Mesh>,
    projection: &NetworkProjection,
    selected_site: Option<&str>,
) {
    let mut connections = BTreeMap::<(NodeKey, NodeKey), LinkInk>::new();
    for link in &projection.links {
        if !projection.nodes.contains_key(&link.from) || !projection.nodes.contains_key(&link.to) {
            continue;
        }
        connections.insert(
            (link.from.clone(), link.to.clone()),
            if link.kind == NetworkLinkKind::Maintenance {
                LinkInk::Upkeep
            } else {
                LinkInk::Goods(projection.nodes[&link.from].family)
            },
        );
    }
    let mut batches = BTreeMap::<(LinkInk, bool), RoadSegments>::new();
    for (index, ((from_key, to_key), ink)) in connections.into_iter().enumerate() {
        let from = projection.nodes[&from_key].position;
        let to = projection.nodes[&to_key].position;
        // Co-located groups retain their disclosed relationship in the reader.
        if from == to {
            continue;
        }
        let focused = [&from_key, &to_key]
            .into_iter()
            .any(|key| matches!(key, NodeKey::Site(id) if selected_site == Some(id.as_str())));
        let lift = if ink == LinkInk::Upkeep { 12.0 } else { 4.0 };
        let points = [from, from.lerp(to, 0.5) + Vec3::Y * lift, to];
        let batch = batches.entry((ink, focused)).or_default();
        for (part, pair) in points.windows(2).enumerate() {
            // These integer keys only identify display segments, never infrastructure.
            let id = i64::try_from(index).expect("bounded disclosed network");
            batch.insert(
                RoadSegment([
                    [id, i64::try_from(part).expect("a segment index fits i64")],
                    [id, 3],
                ]),
                [pair[0], pair[1]],
            );
        }
        let direction = (to - points[1]).normalize_or_zero();
        let tip = points[1].lerp(to, 0.78);
        let side = direction.cross(Vec3::Y).normalize_or_zero() * 2.0;
        for (part, wing) in [side, -side].into_iter().enumerate() {
            let id = i64::try_from(index).expect("bounded disclosed network");
            batch.insert(
                RoadSegment([
                    [
                        id,
                        4 + i64::try_from(part).expect("a segment index fits i64"),
                    ],
                    [id, 7],
                ]),
                [tip - direction * 4.0 + wing, tip],
            );
        }
    }
    for ((ink, focused), segments) in batches {
        if let Some(mesh) = super::road_mesh(&segments, if focused { 1.6 } else { 0.7 }) {
            commands.spawn((
                Mesh3d(meshes.add(mesh)),
                MeshMaterial3d(if focused {
                    assets.selected.clone()
                } else {
                    assets.links[&ink].clone()
                }),
                Transform::default(),
                RenderLayers::layer(MAP_LAYER),
                Pickable::IGNORE,
                EconomyEntity,
                DeclaredSurface::new(SurfaceId::ObserverProduction),
            ));
        }
    }
}
fn spawn_network_nodes(
    commands: &mut Commands,
    assets: &NetworkAssets,
    projection: NetworkProjection,
    context: &ObservationContext,
    selected_site: Option<&str>,
) {
    for node in projection
        .nodes
        .into_values()
        .filter(|node| node.symbols.is_empty())
    {
        let focused = selected_site == Some(node.site_id.as_str());
        let scale = if focused { 6.0 } else { 4.2 };
        commands
            .spawn((
                Mesh3d(assets.marker.clone()),
                MeshMaterial3d(if focused {
                    assets.selected.clone()
                } else {
                    assets.nodes[&node.family].clone()
                }),
                Transform::from_translation(node.position).with_scale(Vec3::splat(scale)),
                RenderLayers::layer(MAP_LAYER),
                EconomyEntity,
                EconomyNode {
                    context: context.clone(),
                    node: node.clone(),
                },
                DeclaredSurface::new(SurfaceId::ObserverProduction),
            ))
            .observe(hover_node)
            .observe(leave_node)
            .observe(select_node);
        commands
            .spawn(super::label_bundle(
                node.caption,
                Some(node.position),
                1,
                node_color(node.family),
            ))
            .remove::<(RelationshipEntity, RelationshipLabel)>()
            .insert((
                EconomyEntity,
                Pickable::IGNORE,
                EconomyLabel {
                    key: node.key,
                    position: node.position,
                },
            ));
    }
}

fn usable(ui: &ObserverUiState, position: &Navigation, view: Option<Workspace>) -> bool {
    view == Some(Workspace::Map)
        && ui.road_layer == RoadLayer::EconomyNetwork
        && position.world_clear()
}

fn hover_node(
    event: On<PointerOver>,
    nodes: Query<&EconomyNode>,
    mut hovered: ResMut<HoveredNode>,
    ui: Res<ObserverUiState>,
    navigation: Navigation,
    session: Res<ObserverSession>,
) {
    if !usable(&ui, &navigation, navigation.workspace()) {
        return;
    }
    if let Ok(node) = nodes.get(event.entity) {
        if session.accepts(&node.context) {
            hovered.0 = Some(node.node.key.clone());
        }
    }
}
fn leave_node(event: On<PointerOut>, nodes: Query<&EconomyNode>, mut hovered: ResMut<HoveredNode>) {
    if nodes
        .get(event.entity)
        .is_ok_and(|node| hovered.0.as_ref() == Some(&node.node.key))
    {
        hovered.0 = None;
    }
}
fn select_node(
    event: On<PointerClick>,
    nodes: Query<&EconomyNode>,
    mut commands: MessageWriter<ProductionCommand>,
    ui: Res<ObserverUiState>,
    navigation: Navigation,
    session: Res<ObserverSession>,
) {
    if event.button != PointerButton::Primary || !usable(&ui, &navigation, navigation.workspace()) {
        return;
    }
    if let Ok(node) = nodes.get(event.entity) {
        if session.accepts(&node.context) {
            commands.write(ProductionCommand::Focus {
                site_id: node.node.site_id.clone(),
                context: node.context.clone(),
            });
        }
    }
}

#[derive(SystemParam)]
struct NetworkLabelPlacement<'w, 's> {
    observation: RelationshipObservation<'w>,
    hovered: Res<'w, HoveredNode>,
    viewport: Res<'w, ObserverViewport>,
    scale: Res<'w, UiScale>,
    windows: Query<'w, 's, &'static Window, With<PrimaryWindow>>,
    camera: Query<'w, 's, (&'static Camera, &'static Transform), With<ObserverMapCamera>>,
    labels: Query<
        'w,
        's,
        (
            &'static EconomyLabel,
            &'static ComputedNode,
            &'static mut Node,
            &'static mut Visibility,
        ),
    >,
}

fn place_network_labels(mut placement: NetworkLabelPlacement) {
    let active = usable(
        &placement.observation.ui,
        &placement.observation.position,
        placement.observation.position.workspace(),
    );
    for (label, computed, mut node, mut visibility) in &mut placement.labels {
        let focused = match &label.key {
            NodeKey::Site(id) => placement.observation.selected.is_site(id),
            NodeKey::EndBuyers(_) => false,
        };
        let show = active
            && (placement.hovered.0.as_ref() == Some(&label.key)
                || (placement.hovered.0.is_none() && focused));
        let rect = if show {
            match (
                placement.viewport.0,
                placement.camera.single(),
                placement.windows.single(),
            ) {
                (Some(bounds), Ok((camera, transform)), Ok(window)) => camera
                    .world_to_viewport(&GlobalTransform::from(*transform), label.position)
                    .ok()
                    .and_then(|point| {
                        production_layout::place_label(
                            point,
                            bounds,
                            computed.size() / window.scale_factor(),
                            &[],
                        )
                    }),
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
            node.left = px(rect.min.x / placement.scale.0);
            node.top = px(rect.min.y / placement.scale.0);
        }
    }
}

/// Enter a selected county's disclosed network once. Period refreshes and row activation preserve manual pan and zoom.
/// With a state open the camera stays on that state, whose counties are there to press: the network reaches over the
/// whole country, further than the camera goes there.
fn frame_network(
    observation: RelationshipObservation,
    viewport: Res<ObserverViewport>,
    mut orbit: ResMut<MapOrbit>,
    markers: Query<&GeographicSymbol, With<Choice>>,
    remaining: Query<&EconomyNode>,
    mut framed: Local<Option<(CampaignId, CountyGeoid)>>,
) {
    if observation.position.workspace() != Some(Workspace::Map)
        || observation.ui.lens == MapLens::Money
        || observation.ui.road_layer != RoadLayer::EconomyNetwork
    {
        *framed = None;
        return;
    }
    let Some(county) = observation.selected.county() else {
        return;
    };
    let key = (observation.session.campaign, county);
    if observation.position.open_state().is_some() {
        *framed = Some(key);
    }
    if *framed == Some(key)
        || !usable(
            &observation.ui,
            &observation.position,
            observation.position.workspace(),
        )
        || super::disclosed_snapshot(&observation.frame, &observation.session).is_none()
    {
        return;
    }
    let Some(bounds) = viewport.0.filter(|r| r.size().min_element() > 0.0) else {
        return;
    };
    let positions = markers
        .iter()
        .map(|m| m.anchor)
        .chain(remaining.iter().map(|n| n.node.position));
    if let Some((lo, hi)) = positions
        .map(|point| (point, point))
        .reduce(|(a, b), (x, y)| (a.min(x), b.max(y)))
    {
        super::super::money_map::frame_bounds(&mut orbit, lo, hi, bounds.width() / bounds.height());
        *framed = Some(key);
    }
}

pub(super) fn install(app: &mut App) {
    app.init_resource::<Active>()
        .init_resource::<NetworkScope>()
        .init_resource::<HoveredNode>()
        .add_systems(Startup, setup_network)
        .add_systems(Update, rebuild_network.in_set(ObserverSet::Paint))
        .add_systems(Update, peers::sync_disclosure.after(rebuild_network))
        .add_systems(Update, frame_network.after(super::super::sync_camera))
        .add_systems(
            Update,
            place_network_labels.after(super::super::sync_camera),
        )
        .add_systems(Update, place_legend.after(super::super::sync_camera))
        .add_systems(Update, peers::place_peers.after(super::super::sync_camera));
}

/// Where the legend begins under the strip that names the land.
const UNDER_THE_TRAIL: f32 = 56.0;

fn place_legend(
    ui: Res<ObserverUiState>,
    navigation: Navigation,
    viewport: Res<ObserverViewport>,
    scale: Res<UiScale>,
    mut legends: Query<(&mut Node, &mut Visibility), With<NetworkLegend>>,
) {
    for (mut node, mut visibility) in &mut legends {
        let bounds = viewport
            .0
            .filter(|_| usable(&ui, &navigation, navigation.workspace()));
        visibility.set_if_neq(if bounds.is_some() {
            Visibility::Visible
        } else {
            Visibility::Hidden
        });
        if let Some(bounds) = bounds {
            node.max_height = px((bounds.height() / scale.0 - UNDER_THE_TRAIL - 8.0).max(0.0));
            let width = bounds.width() / scale.0;
            node.max_width = px((width * 0.32)
                .clamp(190.0, 250.0)
                .min((width - 16.0).max(0.0)));
            node.left = px((bounds.min.x + 8.0) / scale.0);
            node.top = px(bounds.min.y / scale.0 + UNDER_THE_TRAIL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests;
    use super::*;
    use crate::class_graph::read;
    use crate::map::UsState;
    use crate::map_economy_lens::MaterialGoodKey;
    use crate::navigation::{support, MapLevel, NavigationSet, NavigationSnapshot};
    use crate::observer::Perspective;
    use crate::observer::SessionPhase;
    use crate::observer_map3d::scene::projection_fixture;
    use crate::observer_ui::{ObserverFeedback, ObserverFrame};
    use crate::production::{self, ProductionNavigation};
    use crate::selection;
    use crate::selection::Selection;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::production_observation::ProductionSiteRole;

    /// Runs the economy network at `position`: its legend, whether the camera framed it, and how
    /// many node labels show.
    fn economy_network_at(position: NavigationSnapshot) -> (Visibility, bool, usize) {
        let mut app = super::super::tests::road_layer_app();
        *app.world_mut().resource_mut::<ObserverUiState>() = ObserverUiState::default();
        app.insert_resource(ObserverViewport(Some(Rect::new(15.0, 100.0, 780.0, 620.0))));
        app.world_mut().spawn((Window::default(), PrimaryWindow));
        app.world_mut().spawn(projection_fixture::map_camera());
        support::put_at(&mut app, position);
        let before = app.world().resource::<MapOrbit>().rig.distance;
        for _ in 0..3 {
            app.update();
        }
        let key = NodeKey::Site("hovered".into());
        app.world_mut().spawn((
            EconomyLabel {
                key: key.clone(),
                position: Vec3::ZERO,
            },
            ComputedNode {
                size: Vec2::new(60.0, 20.0),
                ..default()
            },
            Node::default(),
            Visibility::Hidden,
        ));
        app.world_mut().resource_mut::<HoveredNode>().0 = Some(key);
        app.update();
        let world = app.world_mut();
        let (node, legend) = world
            .query_filtered::<(&Node, &Visibility), With<NetworkLegend>>()
            .single(world)
            .expect("the network legend");
        let legend = *legend;
        if legend == Visibility::Visible {
            assert_eq!(
                node.top,
                px(100.0 + UNDER_THE_TRAIL),
                "the legend leaves the strip that names the land free"
            );
        }
        let shown = world
            .query_filtered::<&Visibility, With<EconomyLabel>>()
            .iter(world)
            .filter(|visibility| **visibility == Visibility::Visible)
            .count();
        let framed = world.resource::<MapOrbit>().rig.distance.to_bits() != before.to_bits();
        (legend, framed, shown)
    }

    #[test]
    fn the_economy_network_is_framed_labelled_and_legended_only_in_a_live_world_with_no_popover() {
        let (legend, framed, shown) = economy_network_at(NavigationSnapshot::in_game());
        assert_eq!(legend, Visibility::Visible, "the live legend");
        assert!(framed, "the live world frames the network");
        assert_eq!(shown, 1, "the hovered node shows its label");
        let michigan = UsState::of_county("26163").expect("a state");
        let in_a_state = NavigationSnapshot::in_game().with_map_level(MapLevel::State(michigan));
        assert_eq!(
            economy_network_at(in_a_state),
            (Visibility::Visible, false, 1),
            "an open state keeps the camera, and the network is drawn over it"
        );
        for position in projection_fixture::covered_positions() {
            assert_eq!(
                economy_network_at(position),
                (Visibility::Hidden, false, 0),
                "the economy network at {position:?}"
            );
        }
    }

    #[test]
    fn a_move_of_the_position_clears_the_hovered_node() {
        let mut app = super::super::tests::road_layer_app();
        *app.world_mut().resource_mut::<ObserverUiState>() = ObserverUiState::default();
        support::put_at(&mut app, NavigationSnapshot::in_game());
        for _ in 0..3 {
            app.update();
        }
        let key = NodeKey::Site("hovered".into());
        app.world_mut().resource_mut::<HoveredNode>().0 = Some(key.clone());
        app.update();
        assert_eq!(
            app.world().resource::<HoveredNode>().0,
            Some(key),
            "a frame with no move keeps the hover"
        );
        support::put_at(&mut app, NavigationSnapshot::pause_menu());
        app.update();
        assert_eq!(
            app.world().resource::<HoveredNode>().0,
            None,
            "a move of the position clears the hover"
        );
    }

    /// The map, with Production's commands running beside it.
    fn map_beside_production() -> App {
        let mut app = super::super::tests::road_layer_app();
        *app.world_mut().resource_mut::<ObserverUiState>() = ObserverUiState::default();
        app.world_mut().resource_mut::<Selection>().let_go();
        app.init_resource::<Time>()
            .init_resource::<ProductionNavigation>()
            .init_resource::<ObserverFeedback>()
            .add_message::<ProductionCommand>()
            .add_systems(
                Update,
                production::navigation::navigate.before(NavigationSet::AfterInstall),
            );
        app
    }

    fn command(app: &mut App, command: ProductionCommand) {
        app.world_mut().write_message(command);
        for _ in 0..3 {
            app.update();
        }
    }

    /// The meshes the network draws: those marked as picked, and the others.
    fn marked(app: &mut App) -> (usize, usize) {
        let picked = app.world().resource::<NetworkAssets>().selected.id();
        let world = app.world_mut();
        let (marked, plain): (Vec<_>, Vec<_>) = world
            .query_filtered::<&MeshMaterial3d<StandardMaterial>, With<EconomyEntity>>()
            .iter(world)
            .partition(|material| material.0.id() == picked);
        (marked.len(), plain.len())
    }

    #[test]
    fn a_workplace_picked_in_production_is_the_one_marked_on_the_map() {
        let mut app = map_beside_production();
        let context = app.world().resource::<ObserverSession>().context();
        command(&mut app, ProductionCommand::Map);
        assert_eq!(marked(&mut app).0, 0, "nothing is picked yet");
        command(
            &mut app,
            ProductionCommand::Select {
                site_id: "b".into(),
                context,
            },
        );
        assert_eq!(
            support::position(&app).workspace(),
            Some(Workspace::Production)
        );
        command(&mut app, ProductionCommand::Map);
        assert_eq!(
            app.world().resource::<Selection>().county(),
            Some(selection::support::macomb()),
            "the player stands where the workplace is"
        );
        assert!(marked(&mut app).0 > 0, "the workplace's links are marked");
    }

    #[test]
    fn standing_in_another_county_lets_go_of_the_workplace_on_every_screen() {
        let mut app = map_beside_production();
        let context = app.world().resource::<ObserverSession>().context();
        command(
            &mut app,
            ProductionCommand::Focus {
                site_id: "b".into(),
                context,
            },
        );
        assert!(marked(&mut app).0 > 0);
        app.world_mut()
            .resource_mut::<Selection>()
            .stand_in(Some(read::wayne()));
        for _ in 0..3 {
            app.update();
        }
        let (picked, others) = marked(&mut app);
        assert_eq!(picked, 0, "the map marks nothing");
        assert!(others > 0, "the network is still drawn");
        command(&mut app, ProductionCommand::Open);
        assert_eq!(app.world().resource::<Selection>().site(), None);
        assert!(
            app.world().resource::<ProductionNavigation>().county_open,
            "Production opens the county, not the workplace left behind"
        );
    }

    fn retail_fixture() -> (ObserverSession, ObserverFrame, CountyAnchors) {
        let (session, mut frame, anchors) = tests::fixture();
        let snapshot = frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        snapshot.sites[1].roles = vec![ProductionSiteRole::Retail];
        snapshot.sites[1].function = "distribution_transport".into();
        let mut isolated = snapshot.sites[1].clone();
        isolated.id = "local-isolated".into();
        for process in &mut isolated.processes {
            process.inputs.clear();
        }
        snapshot.sites.push(isolated);
        snapshot.final_demand_accounts.push(
            babylon_persistence::production_observation::ProductionFinalDemandAccount {
                total_order_count: 1,
                expired: 0,
                demand_principal_id: "demand".into(),
                location: "county:26099"
                    .parse()
                    .expect("the authored literal parses as the declared type"),
                good_id: "steel".into(),
                unit_id: "kg".into(),
                good: "Steel".into(),
                unit: "kg".into(),
                ordered: 10,
                fulfilled: 3,
                outstanding: 7,
                retail_stock_on_hand: 2,
                retailer_site_ids: vec!["b".into()],
                orders: vec![
                    babylon_persistence::production_observation::ProductionFinalDemandOrder {
                        expired: 0,
                        order_id: "final".into(),
                        retailer_site_id: "b".into(),
                        ordered: 10,
                        fulfilled: 3,
                        outstanding: 7,
                    },
                ],
                completed: None,
            },
        );
        (session, frame, anchors)
    }

    #[test]
    fn network_keeps_local_isolated_cohorts_and_direct_retail_relationships_without_inventing_routes(
    ) {
        let (session, mut frame, anchors) = retail_fixture();
        let full = projection::project_network(
            &frame,
            &session,
            &anchors,
            Some(selection::support::macomb()),
            NetworkSector::All,
            None,
        );
        assert_eq!(full.total_cohorts, 4);
        assert_eq!(full.nodes.len(), 4);
        assert!(!full.nodes.contains_key(&NodeKey::Site("unrelated".into())));
        assert_eq!(
            full.links.len(),
            3,
            "two goods and one local final-demand relationship"
        );
        assert!(
            full.nodes
                .contains_key(&NodeKey::Site("local-isolated".into())),
            "isolated producers in the selected county stay visible"
        );
        assert!(full
            .links
            .iter()
            .any(|link| link.to == NodeKey::EndBuyers("26099".into())));
        let only = projection::project_network(
            &frame,
            &session,
            &anchors,
            Some(selection::support::macomb()),
            NetworkSector::Family(TradeFamily::Services),
            Some(&MaterialGoodKey {
                good_id: "steel".into(),
                unit_id: "kg".into(),
            }),
        );
        assert_eq!(only.links.len(), 2);
        assert_eq!(
            only.nodes.len(),
            3,
            "shops keep their source and their end buyers"
        );
        assert!(only
            .links
            .iter()
            .all(|link| matches!(&link.kind, NetworkLinkKind::Commodity { good, unit } if good == "steel" && unit == "kg")));
        let snapshot = frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production
            .as_mut()
            .expect("the fixture set the optional field before this borrow");
        snapshot.sites.reverse();
        snapshot.final_demand_accounts.reverse();
        let permuted = projection::project_network(
            &frame,
            &session,
            &anchors,
            Some(selection::support::macomb()),
            NetworkSector::All,
            None,
        );
        assert_eq!(full.nodes, permuted.nodes);
        assert_eq!(full.links, permuted.links);
        assert!(
            snapshot_routes_empty(&frame),
            "schematic end-buyer edges never manufacture a transport route"
        );
    }

    fn snapshot_routes_empty(frame: &ObserverFrame) -> bool {
        frame
            .0
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .production
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .routes
            .is_empty()
    }

    #[test]
    fn network_refuses_stale_loading_and_restricted_observations() {
        for invalid in ["stale", "loading", "preview"] {
            let (mut session, mut frame, anchors) = tests::fixture();
            assert!(
                projection::project_network(
                    &frame,
                    &session,
                    &anchors,
                    Some(selection::support::macomb()),
                    NetworkSector::All,
                    None
                )
                .available
            );
            match invalid {
                "stale" => {
                    frame
                        .0
                        .as_mut()
                        .expect("the fixture set the optional field before this borrow")
                        .resolve_tick = 2;
                }
                "loading" => session.phase = SessionPhase::Loading,
                "preview" => {
                    session.set_perspective(Perspective::PlayerKnowledge);
                    frame
                        .0
                        .as_mut()
                        .expect("the fixture set the optional field before this borrow")
                        .visibility = ObserverVisibility::KnownPreview;
                }
                _ => unreachable!(),
            }
            let hidden = projection::project_network(
                &frame,
                &session,
                &anchors,
                Some(selection::support::macomb()),
                NetworkSector::All,
                None,
            );
            assert!(!hidden.available);
            assert!(
                hidden.nodes.is_empty() && hidden.links.is_empty() && hidden.external.is_empty()
            );
        }
    }
    #[test]
    fn maintenance_network_discloses_service_endpoints_only_to_the_current_full_observer() {
        let (session, mut frame, anchors) = tests::fixture();
        let source = frame
            .0
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .production
            .as_ref()
            .expect("the fixture set the optional field before this read");
        let snapshot = crate::maintenance_fixture::snapshot(source, 3, Some(1));
        let provider = snapshot
            .sites
            .last()
            .expect("the fixture sequence is non-empty")
            .id
            .clone();
        let consumer = snapshot.sites[0].id.clone();
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .production = Some(snapshot);
        let full = projection::project_network(
            &frame,
            &session,
            &anchors,
            Some(read::wayne()),
            NetworkSector::All,
            None,
        );
        assert!(full
            .links
            .iter()
            .any(|link| link.kind == NetworkLinkKind::Maintenance
                && link.from == NodeKey::Site(provider.clone())
                && link.to == NodeKey::Site(consumer.clone())));
        let goods_only = projection::project_network(
            &frame,
            &session,
            &anchors,
            Some(read::wayne()),
            NetworkSector::All,
            Some(&MaterialGoodKey {
                good_id: "steel".into(),
                unit_id: "kg".into(),
            }),
        );
        assert!(!goods_only.nodes.contains_key(&NodeKey::Site(provider)));
        frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .visibility = ObserverVisibility::KnownPreview;
        let hidden = projection::project_network(
            &frame,
            &session,
            &anchors,
            Some(read::wayne()),
            NetworkSector::All,
            None,
        );
        assert!(!hidden.available);
        assert!(hidden.nodes.is_empty() && hidden.links.is_empty() && hidden.external.is_empty());
    }
}

#[cfg(test)]
#[path = "map_network_focus_tests.rs"]
mod focus_tests;
#[cfg(test)]
#[path = "map_network_render_tests.rs"]
mod render_tests;
