//! Scope is exercised through the scene system with real committed atlas geometry.
use super::level::{self, LevelName};
use super::scene;
use super::CountySlab;
use super::{MapGeometry, MapOrbit, ObserverMapCamera};
use crate::atlas::CountyAtlas;
use crate::map::CountyMapScope;
use crate::map::{HoveredCounty, SelectedCounty, UsState};
use crate::navigation::{support, MapLevel, Place};
use crate::observer::ObserverSession;
use crate::observer::Perspective;
use crate::observer_io::ObserverSet;
use crate::observer_ui::ObserverFrame;
use babylon_kernel::geography::{CountyGeoid, NationalCountyRoster};
use babylon_persistence::identity::CampaignId;
use babylon_persistence::observer_reader::{
    ObserverCountyEconomy, ObserverEconomySnapshot, ObserverVisibility,
};
use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use std::collections::BTreeMap;
use uuid::Uuid;

fn atlas() -> CountyAtlas {
    CountyAtlas::parse(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/map/county_atlas.bin"
    )))
    .expect("the authored literal parses as the declared type")
}
fn domestic_counties() -> Vec<String> {
    let atlas = atlas();
    let counties: Vec<_> = (0..atlas.len())
        .map(|i| {
            atlas
                .county(i)
                .expect("the fixture catalog holds the addressed county")
                .fips
        })
        .filter(|fips| !fips.starts_with("72"))
        .map(|fips| CountyGeoid::try_from(fips).expect("the fixture value fits the target range"))
        .collect();
    NationalCountyRoster::try_new(counties.clone())
        .expect("the authored fixture satisfies the constructor invariants");
    counties
        .into_iter()
        .map(|county| county.to_string())
        .collect()
}
fn observation(campaign: CampaignId, counties: Vec<String>) -> ObserverFrame {
    ObserverFrame(
        Some(ObserverEconomySnapshot {
            campaign_id: campaign.as_uuid().to_string(),
            resolve_tick: 0,
            foundation_digest: "f".repeat(64),
            tick_content_hash: None,
            nominal_world_hash: None,
            envelope_digest: None,
            visibility: ObserverVisibility::FullObserver,
            production: None,
            counties: counties
                .into_iter()
                .map(|county_geoid| ObserverCountyEconomy {
                    county_geoid,
                    annual_avg_estabs_count: None,
                    annual_avg_emplvl: None,
                    total_annual_wages: None,
                    annual_avg_wkly_wage: None,
                })
                .collect(),
        }),
        None,
    )
}
fn scene(counties: Vec<String>) -> App {
    let campaign = CampaignId::from_uuid(Uuid::nil());
    let mut session = ObserverSession::new(campaign);
    session.foundation_digest = Some("f".repeat(64));
    session.ready(0, None);
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin::default(),
        crate::map::MapPlugin,
    ))
    .init_asset::<StandardMaterial>()
    .insert_resource(session)
    .insert_resource(observation(campaign, counties))
    .add_systems(
        Update,
        scene::setup_map
            .after(crate::map::MapScopeSet)
            .before(ObserverSet::Paint),
    );
    app.update();
    app
}
fn slabs(app: &mut App) -> BTreeMap<String, Entity> {
    let world = app.world_mut();
    world
        .query::<(Entity, &CountySlab)>()
        .iter(world)
        .map(|(entity, slab)| (slab.fips.clone(), entity))
        .collect()
}
#[test]
fn national_scene_uses_all_admitted_counties_without_dependency_substitution() {
    let counties = domestic_counties();
    let mut app = scene(counties.clone());
    let rendered = slabs(&mut app);
    assert_eq!(rendered.len(), 3144);
    assert_eq!(rendered.keys().cloned().collect::<Vec<_>>(), counties);
    assert!(rendered.contains_key("02013"));
    assert!(rendered.contains_key("15005"));
    assert!(!rendered.keys().any(|county| county.starts_with("72")));
}
#[test]
fn loading_same_campaign_preserves_meshes_but_switch_clears_stale_counties() {
    let counties = domestic_counties()
        .into_iter()
        .filter(|fips| fips.starts_with("26"))
        .collect();
    let mut app = scene(counties);
    let original = slabs(&mut app);
    assert_eq!(original.len(), 83);
    app.world_mut().resource_mut::<ObserverFrame>().0 = None;
    app.update();
    assert_eq!(slabs(&mut app), original);
    app.world_mut().resource_mut::<ObserverSession>().campaign =
        CampaignId::from_uuid(Uuid::from_u128(1));
    app.update();
    assert!(slabs(&mut app).is_empty());
}

#[test]
fn campaign_switch_installs_known_geography_and_preserves_admitted_wayne_selection() {
    let mut app = scene(vec!["26163".into()]);
    let wayne = app
        .world()
        .resource::<CountyAtlas>()
        .index_of_fips("26163")
        .expect("the fixture call `index_of_fips` succeeds for the authored inputs");
    assert_eq!(app.world().resource::<SelectedCounty>().0, Some(wayne));
    app.world_mut().resource_mut::<HoveredCounty>().0 = Some(wayne);
    let campaign = CampaignId::from_uuid(Uuid::from_u128(2));
    {
        let mut session = app.world_mut().resource_mut::<ObserverSession>();
        session.campaign = campaign;
        session.key_view(Perspective::PlayerKnowledge);
    }
    let mut frame = observation(
        campaign,
        vec!["02013".into(), "15005".into(), "26163".into()],
    );
    frame
        .0
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .visibility = ObserverVisibility::KnownPreview;
    *app.world_mut().resource_mut::<ObserverFrame>() = frame;
    app.update();
    assert_eq!(
        slabs(&mut app).keys().cloned().collect::<Vec<_>>(),
        ["02013", "15005", "26163"]
    );
    assert_eq!(app.world().resource::<SelectedCounty>().0, Some(wayne));
    assert_eq!(app.world().resource::<HoveredCounty>().0, None);
    let world = app.world_mut();
    assert_eq!(
        world
            .query::<&Text>()
            .iter(world)
            .filter(|text| text.0.contains("out of its place"))
            .count(),
        2
    );
}

#[test]
fn changed_geography_in_one_foundation_refuses_and_removes_the_old_scene() {
    let mut app = scene(vec!["26163".into()]);
    {
        let mut frame = app.world_mut().resource_mut::<ObserverFrame>();
        let counties = &mut frame
            .0
            .as_mut()
            .expect("the fixture set the optional field before this borrow")
            .counties;
        let mut addition = counties[0].clone();
        addition.county_geoid = "26165".into();
        counties.push(addition);
    }
    app.update();
    assert_eq!(
        app.world().resource::<ObserverSession>().phase,
        crate::observer::SessionPhase::Failed
    );
    assert!(slabs(&mut app).is_empty());
    assert_eq!(app.world().resource::<SelectedCounty>().0, None);
    assert!(app
        .world()
        .resource::<ObserverSession>()
        .error
        .as_deref()
        .expect("the fixture set the optional value before this read")
        .contains("ChangedGeography"));
    app.update();
    assert!(slabs(&mut app).is_empty());
}

#[test]
fn organizer_camera_frames_admitted_wayne_and_restores_map_orbit() {
    use crate::navigation::Workspace;
    use crate::observer_ui::ObserverViewport;
    use bevy::window::PrimaryWindow;
    let mut app = scene(vec!["17031".into(), "26163".into(), "26165".into()]);
    app.insert_resource(ObserverViewport(Some(Rect::from_corners(
        Vec2::ZERO,
        Vec2::new(900.0, 600.0),
    ))))
    .add_systems(Update, super::sync_camera)
    .add_observer(super::frame_organizer_counties);
    support::open(&mut app, Place::MAP);
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.update();
    let previous = app.world().resource::<MapOrbit>().clone();
    let other = app
        .world()
        .resource::<CountyAtlas>()
        .index_of_fips("26165")
        .expect("other admitted county");
    app.world_mut().resource_mut::<SelectedCounty>().0 = Some(other);
    support::show(&mut app, Place::entering(Workspace::Organizer));
    app.update();
    let world = app.world();
    let atlas = world.resource::<CountyAtlas>();
    let wayne = atlas.index_of_fips("26163").expect("Wayne atlas county");
    assert_eq!(world.resource::<SelectedCounty>().0, Some(wayne));
    let (target, _, _) = super::wayne_focus(
        atlas,
        world.resource::<CountyMapScope>(),
        world.resource::<MapGeometry>(),
    )
    .expect("Wayne is admitted");
    assert_eq!(world.resource::<MapOrbit>().rig.target, target);
    let camera_active = {
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<&Camera, With<ObserverMapCamera>>();
        cameras.single(world).expect("map camera entity").is_active
    };
    assert!(camera_active);
    let cook = "17031".parse().expect("Cook GEOID");
    let wayne = "26163".parse().expect("Wayne GEOID");
    app.world_mut()
        .trigger(super::FrameOrganizerCounties(vec![wayne, cook]));
    app.update();
    let overview = app.world().resource::<MapOrbit>().clone();
    assert_ne!(
        overview.rig.target, target,
        "overview includes the remote county"
    );
    app.world_mut()
        .trigger(super::FrameOrganizerCounties(vec![cook]));
    app.update();
    let remote = app.world().resource::<MapOrbit>().clone();
    assert_ne!(remote.rig.target, overview.rig.target);
    assert!(
        remote.framed_extent.expect("one county").x
            < overview.framed_extent.expect("two counties").x
    );
    app.update();
    assert_eq!(
        app.world().resource::<MapOrbit>().rig.target,
        remote.rig.target,
        "ordinary repaint keeps Cook in view"
    );
    support::show(&mut app, Place::entering(Workspace::Map));
    app.update();
    assert!(*app.world().resource::<MapOrbit>() == previous);
}

#[test]
fn the_map_camera_is_off_in_each_workspace_that_has_its_own_scene() {
    use crate::navigation::Workspace;
    use crate::observer_ui::ObserverViewport;
    use bevy::window::PrimaryWindow;
    let mut app = scene(vec!["26163".into()]);
    app.insert_resource(ObserverViewport(Some(Rect::from_corners(
        Vec2::ZERO,
        Vec2::new(900.0, 600.0),
    ))))
    .add_systems(Update, super::sync_camera);
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    support::open(&mut app, Place::MAP);
    for (workspace, expected) in [
        (Workspace::Map, true),
        (Workspace::Classes, false),
        (Workspace::Circulation, false),
        (Workspace::Market, false),
        (Workspace::Organizer, true),
        (Workspace::Production, false),
        (Workspace::Map, true),
    ] {
        support::show(&mut app, Place::entering(workspace));
        app.update();
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<&Camera, With<ObserverMapCamera>>();
        assert_eq!(
            cameras.single(world).expect("map camera entity").is_active,
            expected,
            "the map camera in {workspace:?}"
        );
    }
}

#[test]
fn the_map_camera_stays_on_behind_the_comparison_page() {
    use crate::navigation::{Launch, NavigationSnapshot, TitleMenu};
    use crate::observer_ui::ObserverViewport;
    use bevy::window::PrimaryWindow;
    let mut app = scene(vec!["26163".into()]);
    app.insert_resource(ObserverViewport(Some(Rect::from_corners(
        Vec2::ZERO,
        Vec2::new(900.0, 600.0),
    ))))
    .add_systems(Update, super::sync_camera);
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    let active = |app: &mut App| {
        let world = app.world_mut();
        let mut cameras = world.query_filtered::<&Camera, With<ObserverMapCamera>>();
        cameras.single(world).expect("map camera entity").is_active
    };
    // The comparison page has no cover, so the world shows around its panel.
    support::place_at(
        &mut app,
        NavigationSnapshot::title(TitleMenu::Comparison, Launch::Idle),
    );
    app.update();
    assert!(active(&mut app), "the map is drawn behind the comparison");
    support::open(&mut app, Place::PRODUCTION);
    app.update();
    assert!(!active(&mut app), "the production view has its own camera");
    support::show(&mut app, Place::MAP);
    app.update();
    assert!(active(&mut app));
}

/// The map with a window, at the country level.
fn map_scene(counties: &[&str]) -> App {
    use crate::observer_ui::ObserverViewport;
    use bevy::window::PrimaryWindow;
    let mut app = scene(counties.iter().map(|county| (*county).to_owned()).collect());
    app.insert_resource(ObserverViewport(Some(Rect::from_corners(
        Vec2::ZERO,
        Vec2::new(900.0, 600.0),
    ))))
    .add_systems(
        Update,
        (
            level::keep_selection_in_the_open_state.in_set(ObserverSet::Input),
            level::name_the_land
                .after(scene::setup_map)
                .before(ObserverSet::Paint),
            super::sync_camera.after(ObserverSet::Paint),
        ),
    );
    support::open(&mut app, Place::MAP);
    app.world_mut().spawn((Window::default(), PrimaryWindow));
    app.update();
    app
}

fn open_state(app: &mut App, county: &str) -> UsState {
    let state = UsState::of_county(county).expect("a state");
    let target = support::position(app).with_map_level(MapLevel::State(state));
    support::put_at(app, target);
    app.update();
    state
}

fn names(app: &mut App) -> Vec<String> {
    let world = app.world_mut();
    let mut names: Vec<_> = world
        .query_filtered::<&Text, With<LevelName>>()
        .iter(world)
        .map(|text| text.0.clone())
        .collect();
    names.sort_unstable();
    names
}

#[test]
fn an_open_state_fills_the_view_and_the_country_comes_back_whole() {
    let mut app = map_scene(&["17031", "26161", "26163", "39095"]);
    let country = app.world().resource::<MapOrbit>().clone();
    assert_eq!(names(&mut app), ["Illinois", "Michigan", "Ohio"]);
    open_state(&mut app, "26163");
    let state = app.world().resource::<MapOrbit>().clone();
    assert!(state.fitted_distance < country.fitted_distance * 0.6);
    let (target, _, _) = super::wayne_focus(
        app.world().resource::<CountyAtlas>(),
        app.world().resource::<CountyMapScope>(),
        app.world().resource::<MapGeometry>(),
    )
    .expect("Wayne is admitted");
    assert!(
        state.rig.target.distance(target) < 120.0,
        "the state's land is in the middle"
    );
    assert_eq!(names(&mut app), ["Washtenaw", "Wayne"]);
    app.world_mut().resource_mut::<MapOrbit>().rig.distance *= 0.5;
    app.update();
    assert!(
        app.world().resource::<MapOrbit>().rig.distance < state.rig.distance * 0.6,
        "the camera is framed once, and then the player's"
    );
    let back = support::position(&app).with_map_level(MapLevel::Country);
    support::put_at(&mut app, back);
    app.update();
    assert!(*app.world().resource::<MapOrbit>() == country);
    assert_eq!(names(&mut app), ["Illinois", "Michigan", "Ohio"]);
}

#[test]
fn the_open_state_and_the_selected_county_keep_together() {
    let mut app = map_scene(&["17031", "26161", "26163", "39095"]);
    let county = |app: &App, fips| app.world().resource::<CountyAtlas>().index_of_fips(fips);
    let wayne = county(&app, "26163");
    app.world_mut().resource_mut::<SelectedCounty>().0 = wayne;
    let michigan = open_state(&mut app, "26163");
    assert_eq!(app.world().resource::<SelectedCounty>().0, wayne, "inside");
    open_state(&mut app, "39095");
    assert_eq!(app.world().resource::<SelectedCounty>().0, None, "let go");
    app.world_mut().resource_mut::<SelectedCounty>().0 = wayne;
    app.update();
    app.update();
    assert_eq!(
        support::position(&app).map_level(),
        Some(MapLevel::State(michigan)),
        "a county selected elsewhere opens its own state"
    );
    assert_eq!(app.world().resource::<SelectedCounty>().0, wayne);
}
