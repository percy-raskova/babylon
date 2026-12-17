//! The agitation readiness lens: the projection of a cell onto the atlas, the five bands, the
//! hexagons the lens draws, and the words of its legend.
use super::{Band, ReadinessCell, ReadinessFocus};
use crate::atlas::CountyAtlas;
use crate::map_economy_lens::{EconomyMetric, MapLens};
use crate::navigation::{support, NavigationPlugin, NavigationSnapshot, Place};
use crate::observer_map3d::{self, readiness, MapGeometry};
use crate::observer_ui::ObserverUiState;
use crate::organizer::tests as organizer_fixture;
use babylon_kernel::H3CellId;
use babylon_practice_contract::ReadinessRow;
use bevy::asset::AssetPlugin;
use bevy::prelude::*;
use std::str::FromStr;

/// The resolution-7 cell over downtown Detroit, in Wayne County.
fn detroit() -> H3CellId {
    H3CellId::from_str("872ab2c58ffffff").expect("a canonical resolution-7 cell")
}

const WORKERS: [u8; 32] = [0xa1; 32];
const TENANTS: [u8; 32] = [0xb2; 32];

/// One act of agitation at the cell: four units there and one at each neighbour, and a second
/// class standing at the cell itself.
fn rows(site: H3CellId) -> Vec<ReadinessRow> {
    let mut rows = vec![
        ReadinessRow {
            cell: site.as_u64(),
            target: WORKERS,
            units: 4,
        },
        ReadinessRow {
            cell: site.as_u64(),
            target: TENANTS,
            units: 9,
        },
    ];
    rows.extend(site.immediate_neighbours().iter().map(|cell| ReadinessRow {
        cell: cell.as_u64(),
        target: WORKERS,
        units: 1,
    }));
    rows.sort_by_key(|row| (row.cell, row.target));
    rows
}

#[test]
fn the_projection_matches_proj_for_epsg_5070() {
    // Reference values from PROJ, EPSG:4326 to EPSG:5070, as longitude, latitude, x, y.
    for (lng, lat, x, y) in [
        (-83.0458, 42.3314, 1_057_359.564_530, 2_220_153.540_443),
        (-84.5555, 42.7325, 929_382.767_381, 2_248_842.568_573),
        (-96.0, 23.0, 0.0, 0.0),
        (-122.4194, 37.7749, -2_275_431.914_745, 1_955_935.417_138),
        (-87.3954, 46.5436, 661_127.703_216, 2_647_099.917_125),
    ] {
        let [found_x, found_y] = readiness::albers_conus(lat, lng);
        assert!(
            (found_x - x).abs() < 0.01 && (found_y - y).abs() < 0.01,
            "{lat}, {lng}: {found_x}, {found_y} is not {x}, {y}"
        );
    }
}

#[test]
fn the_five_bands_are_hard_and_no_units_is_no_band() {
    assert_eq!(Band::of(0), None);
    for (units, band, label) in [
        (1, Band::One, "1"),
        (2, Band::TwoToThree, "2-3"),
        (3, Band::TwoToThree, "2-3"),
        (4, Band::FourToSix, "4-6"),
        (6, Band::FourToSix, "4-6"),
        (7, Band::SevenToNine, "7-9"),
        (9, Band::SevenToNine, "7-9"),
        (10, Band::TenToSixteen, "10-16"),
        (16, Band::TenToSixteen, "10-16"),
    ] {
        assert_eq!(Band::of(units), Some(band), "{units} units");
        assert_eq!(band.label(), label);
    }
    let colors: Vec<Color> = Band::ALL.into_iter().map(Band::color).collect();
    for (index, color) in colors.iter().enumerate() {
        assert!(
            !colors[..index].contains(color),
            "band {index} repeats a colour"
        );
    }
}

#[test]
fn a_cell_reads_every_class_and_takes_the_band_of_its_highest() {
    let site = detroit();
    let readings = readiness::cell_readings(&rows(site));
    assert_eq!(readings.len(), 7);
    let here = &readings[&site.as_u64()];
    assert_eq!(here.top, 9);
    assert_eq!(here.rows.len(), 2);
    assert!(readings
        .iter()
        .filter(|(cell, _)| **cell != site.as_u64())
        .all(|(_, reading)| reading.top == 1 && reading.rows.len() == 1));
}

fn lens_app(lens: MapLens) -> App {
    let (mut client, session) = organizer_fixture::ready();
    client
        .view
        .as_mut()
        .expect("the fixture has a view")
        .agitation_readiness = rows(detroit());
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), NavigationPlugin))
        .init_asset::<Mesh>()
        .init_asset::<StandardMaterial>()
        .insert_resource(ObserverUiState { lens, ..default() })
        .insert_resource(client)
        .insert_resource(session)
        .insert_resource(MapGeometry {
            extent: Vec2::splat(1.0),
            origin: Vec2::ZERO,
        });
    super::install(&mut app);
    support::put_at(&mut app, NavigationSnapshot::in_game_at(Place::MAP));
    app.update();
    app
}

fn drawn(app: &mut App) -> Vec<(u64, Vec3)> {
    let world = app.world_mut();
    world
        .query::<(&ReadinessCell, &Transform)>()
        .iter(world)
        .map(|(cell, transform)| (cell.cell, transform.translation))
        .collect()
}

#[test]
fn the_lens_draws_one_hexagon_for_each_cell_inside_wayne_county_and_another_lens_removes_them() {
    let mut app = lens_app(MapLens::Readiness);
    let cells = drawn(&mut app);
    assert_eq!(cells.len(), 7, "the site and its six neighbours");
    let atlas = CountyAtlas::parse(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../assets/map/county_atlas.bin"
    )))
    .expect("the committed atlas");
    let wayne = atlas
        .county(atlas.index_of_fips("26163").expect("Wayne County"))
        .expect("Wayne County");
    let low = observer_map3d::scene_point(wayne.bbox.min, Vec2::ZERO, 0.0);
    let high = observer_map3d::scene_point(wayne.bbox.max, Vec2::ZERO, 0.0);
    for (cell, centre) in &cells {
        assert!(
            (low.x.min(high.x)..=low.x.max(high.x)).contains(&centre.x)
                && (low.z.min(high.z)..=low.z.max(high.z)).contains(&centre.z),
            "cell {cell:x} at {centre} is outside Wayne County's bounds"
        );
    }

    app.world_mut().resource_mut::<ObserverUiState>().lens =
        MapLens::Qcew(EconomyMetric::Employment);
    app.update();
    assert_eq!(drawn(&mut app), [], "another lens draws no hexagon");

    // The lens draws on the World map only.
    let mut app = lens_app(MapLens::Readiness);
    support::put_at(&mut app, NavigationSnapshot::in_game_at(Place::ORGANIZER));
    app.update();
    assert_eq!(drawn(&mut app), []);
}

#[test]
fn the_legend_names_the_period_the_bands_and_the_cell_that_is_read() {
    let site = detroit();
    let (mut client, mut session) = organizer_fixture::ready();
    client
        .view
        .as_mut()
        .expect("the fixture has a view")
        .agitation_readiness = rows(site);
    let words = readiness::legend_words(Some(&client), &session);
    assert!(
        words.starts_with("Agitation readiness | our organization | read at period 3 | units of 16, the highest class in each cell"),
        "{words}"
    );
    let focus = ReadinessFocus {
        hovered: None,
        selected: Some(site.as_u64()),
    };
    assert_eq!(
        readiness::readout(Some(&client), &session, &focus),
        format!(
            "\nCELL {site} · H3 resolution 7 · class a1a1a1a1: 4 of 16 · class b2b2b2b2: 9 of 16"
        )
    );
    let hover = ReadinessFocus {
        hovered: site
            .immediate_neighbours()
            .iter()
            .next()
            .map(H3CellId::as_u64),
        selected: None,
    };
    assert!(
        readiness::readout(Some(&client), &session, &hover).ends_with("class a1a1a1a1: 1 of 16")
    );
    assert_eq!(
        readiness::readout(Some(&client), &session, &ReadinessFocus::default()),
        "\n7 cells hold readiness. Point at a cell or click it to read it. A cell with no hexagon holds none."
    );

    // No readiness, no view, and a period the view is not of: each is said, and none is zero.
    client
        .view
        .as_mut()
        .expect("the fixture has a view")
        .agitation_readiness
        .clear();
    assert_eq!(
        readiness::readout(Some(&client), &session, &ReadinessFocus::default()),
        "\nNo readiness stands in any cell: our agitation has raised none, or it has faded."
    );
    session.viewed_tick = 2;
    assert_eq!(
        readiness::legend_words(Some(&client), &session),
        "Agitation readiness | not known for period 2: our organization's view is of period 3. Return Live to read it."
    );
    assert_eq!(
        readiness::readout(Some(&client), &session, &ReadinessFocus::default()),
        ""
    );
    assert_eq!(
        readiness::legend_words(None, &session),
        "Agitation readiness | not known: this campaign has no organizer's view, so no organization's readiness is disclosed here."
    );
}
