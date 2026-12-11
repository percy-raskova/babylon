//! Public H3 identity contracts pinned to checked-in language-neutral vectors.

use babylon_kernel::{H3CellId, H3CellIdError};
use h3o::{CellIndex, LatLng, Resolution};
use std::str::FromStr;

#[path = "support/h3_cell_vectors.rs"]
mod h3_cell_vectors;

use h3_cell_vectors::{
    INVALID_ANCESTOR_VECTOR_COUNT, INVALID_RAW_VECTOR_COUNT, INVALID_SQL_VECTOR_COUNT,
    INVALID_TEXT_VECTOR_COUNT, PENTAGON_VECTOR_COUNT, VALID_VECTOR_COUNT,
};

#[test]
fn h3_cell_id_layout_and_order_follow_unsigned_identity() {
    let fixture = h3_cell_vectors::load_fixture();
    let ordinary = fixture
        .valid
        .iter()
        .take(VALID_VECTOR_COUNT)
        .filter(|vector| vector.label.starts_with("ordinary_"))
        .collect::<Vec<_>>();
    assert_eq!(ordinary.len(), 16);
    assert_eq!(std::mem::size_of::<H3CellId>(), 8);

    let mut ids = ordinary
        .iter()
        .take(16)
        .rev()
        .map(|vector| H3CellId::try_from(vector.raw_u64).expect("fixture cell should validate"))
        .collect::<Vec<_>>();
    ids.sort_unstable();

    let sorted_raws = ids
        .iter()
        .take(16)
        .map(|cell| cell.as_u64())
        .collect::<Vec<_>>();
    let expected_raws = ordinary
        .iter()
        .take(16)
        .map(|vector| vector.raw_u64)
        .collect::<Vec<_>>();
    assert_eq!(sorted_raws, expected_raws);

    let mut raw_order = fixture
        .valid
        .iter()
        .take(VALID_VECTOR_COUNT)
        .map(|vector| H3CellId::try_from(vector.raw_u64).expect("fixture cell should validate"))
        .collect::<Vec<_>>();
    let mut resolution_then_raw = raw_order.clone();
    raw_order.sort_unstable();
    resolution_then_raw.sort_unstable_by_key(|cell| (cell.resolution(), cell.as_u64()));

    assert_eq!(raw_order, resolution_then_raw);
    for resolution in 0_u8..16 {
        assert_eq!(
            raw_order
                .iter()
                .take(VALID_VECTOR_COUNT)
                .filter(|cell| cell.resolution() == resolution)
                .count(),
            13,
            "raw order contract must cover every ordinary and pentagon vector at resolution {resolution}"
        );
    }
}

#[test]
fn h3_cell_id_round_trips_display_bytes_sql_and_semantic_parents_from_vectors() {
    let fixture = h3_cell_vectors::load_fixture();
    let pentagons = fixture
        .valid
        .iter()
        .take(VALID_VECTOR_COUNT)
        .filter(|vector| vector.label.starts_with("pentagon_"))
        .count();
    assert_eq!(pentagons, PENTAGON_VECTOR_COUNT);

    for vector in fixture.valid.iter().take(VALID_VECTOR_COUNT) {
        let from_raw =
            H3CellId::try_from(vector.raw_u64).expect("fixture raw cell should validate");
        assert_eq!(from_raw.as_u64(), vector.raw_u64);
        assert_eq!(from_raw.resolution(), vector.resolution);
        assert_eq!(from_raw.to_string(), vector.text);
        assert_eq!(
            H3CellId::from_str(&vector.text)
                .expect("the authored JSON matches the declared schema"),
            from_raw
        );
        assert_eq!(from_raw.to_be_bytes(), vector.bytes_be);
        assert_eq!(
            i64::try_from(from_raw).expect("the fixture value fits the target range"),
            vector.sql_i64
        );
        assert_eq!(
            H3CellId::try_from(vector.sql_i64).expect("the fixture value fits the target range"),
            from_raw
        );
        assert_eq!(
            vector.ancestor_chain_r0_to_self.len(),
            usize::from(vector.resolution) + 1
        );
        let numbered_ancestors = vector.ancestor_chain_r0_to_self.iter().take(16).enumerate();
        for (requested_resolution, expected_ancestor) in numbered_ancestors {
            let requested_resolution = u8::try_from(requested_resolution)
                .expect("the fixture value fits the target range");
            assert_eq!(
                vector.ancestor_at(requested_resolution),
                Some(expected_ancestor.as_str())
            );
            assert_eq!(
                from_raw
                    .ancestor_at(requested_resolution)
                    .expect("the fixture call `ancestor_at` succeeds for the authored inputs")
                    .to_string(),
                *expected_ancestor
            );
        }

        if let Some(parent) = &vector.immediate_parent {
            assert_eq!(
                from_raw
                    .immediate_parent()
                    .expect("the fixture call `immediate_parent` succeeds for the authored inputs")
                    .to_string(),
                *parent
            );
            assert_eq!(
                from_raw
                    .ancestor_at(vector.resolution.saturating_sub(1))
                    .expect("the fixture call `ancestor_at` succeeds for the authored inputs")
                    .to_string(),
                *parent
            );
        } else {
            assert_eq!(from_raw.immediate_parent(), None);
        }
    }
}

#[test]
fn h3_cell_id_validation_rejects_invalid_raw_vectors() {
    let fixture = h3_cell_vectors::load_fixture();

    for vector in fixture.invalid_raw.iter().take(INVALID_RAW_VECTOR_COUNT) {
        assert_eq!(
            H3CellId::try_from(vector.raw_u64),
            Err(H3CellIdError::InvalidCellIndex {
                raw: vector.raw_u64,
            }),
            "raw invalid vector {} should stay rejected",
            vector.label
        );
    }
}

#[test]
fn h3_cell_id_validation_rejects_invalid_sql_and_text_vectors() {
    let fixture = h3_cell_vectors::load_fixture();

    for vector in fixture.invalid_sql.iter().take(INVALID_SQL_VECTOR_COUNT) {
        assert_eq!(
            H3CellId::try_from(vector.sql_i64),
            Err(H3CellIdError::NegativeSqlValue {
                raw: vector.sql_i64,
            }),
            "negative SQL vector {} should stay rejected",
            vector.label
        );
    }

    for vector in fixture.invalid_text.iter().take(INVALID_TEXT_VECTOR_COUNT) {
        let expected = match vector.label.as_str() {
            "upper_case" => H3CellIdError::NonLowercaseHexText,
            "prefixed" => H3CellIdError::InvalidTextLength { actual_bytes: 17 },
            "leading_zero" | "long" => H3CellIdError::InvalidTextLength { actual_bytes: 16 },
            "short" => H3CellIdError::InvalidTextLength { actual_bytes: 14 },
            "non_ascii" => H3CellIdError::NonAsciiText,
            other => panic!("unexpected invalid text vector {other}"),
        };
        assert_eq!(
            H3CellId::from_str(&vector.text),
            Err(expected),
            "text vector {} should stay rejected",
            vector.label
        );
    }
}

#[test]
fn h3_cell_id_ancestor_requests_reject_too_fine_or_out_of_range_resolution() {
    let fixture = h3_cell_vectors::load_fixture();

    for vector in fixture
        .invalid_ancestor
        .iter()
        .take(INVALID_ANCESTOR_VECTOR_COUNT)
    {
        let cell = H3CellId::from_str(&vector.text).expect("fixture ancestor cell is valid");
        let error = cell
            .ancestor_at(vector.requested_resolution)
            .expect_err("the fixture call `ancestor_at` fails for the authored inputs");
        match vector.label.as_str() {
            "too_fine_parent" => assert_eq!(
                error,
                H3CellIdError::AncestorResolutionTooFine {
                    current: 10,
                    requested: 11,
                }
            ),
            "resolution_above_15" => {
                assert_eq!(error, H3CellIdError::ResolutionOutOfRange { requested: 16 });
            }
            other => panic!("unexpected invalid ancestor vector {other}"),
        }
    }
}

#[test]
fn immediate_children_are_complete_ordered_and_round_trip_their_parent() {
    let ordinary = H3CellId::from_str("872664800ffffff")
        .expect("the authored JSON matches the declared schema");
    let ordinary_children = ordinary
        .immediate_children()
        .expect("the fixture call `immediate_children` succeeds for the authored inputs");
    let expected_ordinary = [
        "8826648001fffff",
        "8826648003fffff",
        "8826648005fffff",
        "8826648007fffff",
        "8826648009fffff",
        "882664800bfffff",
        "882664800dfffff",
    ];
    assert_eq!(ordinary_children.len(), 7);
    assert!(!ordinary_children.is_empty());
    assert_eq!(
        ordinary_children
            .iter()
            .map(|cell| cell.to_string())
            .collect::<Vec<_>>(),
        expected_ordinary
    );

    let pentagon = H3CellId::from_str("81083ffffffffff")
        .expect("the authored JSON matches the declared schema");
    let pentagon_children = pentagon
        .immediate_children()
        .expect("the fixture call `immediate_children` succeeds for the authored inputs");
    let expected_pentagon = [
        "820807fffffffff",
        "820817fffffffff",
        "82081ffffffffff",
        "820827fffffffff",
        "82082ffffffffff",
        "820837fffffffff",
    ];
    assert_eq!(pentagon_children.len(), 6);
    assert_eq!(
        pentagon_children
            .iter()
            .map(|cell| cell.to_string())
            .collect::<Vec<_>>(),
        expected_pentagon
    );

    for (parent, children) in [
        (ordinary, ordinary_children.as_slice()),
        (pentagon, pentagon_children.as_slice()),
    ] {
        assert!(children
            .windows(2)
            .all(|pair| pair[0].as_u64() < pair[1].as_u64()));
        assert!(children.iter().all(|child| {
            child.resolution() == parent.resolution() + 1
                && child.immediate_parent() == Some(parent)
        }));
    }

    let finest = H3CellId::from_str("8f2664800d2d569")
        .expect("the authored JSON matches the declared schema");
    assert_eq!(
        finest.immediate_children(),
        Err(H3CellIdError::NoImmediateChildren { current: 15 })
    );
}

/// Return the resolution-7 cell over downtown Detroit in Wayne County, Michigan.
fn wayne_county_resolution_seven_cell() -> H3CellId {
    let detroit = LatLng::new(42.3314, -83.0458).expect("Detroit coordinates are finite");
    let cell = detroit.to_cell(Resolution::Seven);
    H3CellId::try_from(u64::from(cell)).expect("h3o returns a valid cell index")
}

fn assert_immediate_neighbourhood(cell: H3CellId, expected_len: usize) {
    let neighbours = cell.immediate_neighbours();
    assert_eq!(
        neighbours.len(),
        expected_len,
        "cell {cell} must name exactly {expected_len} immediate neighbours"
    );
    assert!(!neighbours.is_empty(), "cell {cell} always has neighbours");
    assert!(
        neighbours
            .as_slice()
            .windows(2)
            .all(|pair| pair[0].as_u64() < pair[1].as_u64()),
        "neighbours of {cell} must be strictly ascending, so free of duplicates"
    );
    assert!(
        !neighbours.as_slice().contains(&cell),
        "cell {cell} must not name itself as its own neighbour"
    );
    let origin = CellIndex::try_from(cell.as_u64()).expect("H3CellId is a valid cell");
    for neighbour in neighbours.iter() {
        assert_eq!(
            neighbour.resolution(),
            cell.resolution(),
            "neighbour {neighbour} of {cell} must keep the cell resolution"
        );
        let other = CellIndex::try_from(neighbour.as_u64()).expect("H3CellId is a valid cell");
        assert_eq!(
            origin.is_neighbor_with(other),
            Ok(true),
            "h3o must agree that {neighbour} borders {cell}"
        );
        assert!(
            cell.is_immediate_neighbour(neighbour),
            "{cell} must recognize its named neighbour {neighbour}"
        );
        assert!(
            neighbour.immediate_neighbours().as_slice().contains(&cell),
            "neighbourhood must be symmetric: {neighbour} must name {cell} back"
        );
    }
    assert!(
        !cell.is_immediate_neighbour(cell),
        "cell {cell} is not its own neighbour"
    );
}

#[test]
fn an_ordinary_wayne_county_cell_names_six_sorted_neighbours() {
    let cell = wayne_county_resolution_seven_cell();
    assert_eq!(cell.resolution(), 7);
    assert_immediate_neighbourhood(cell, 6);
}

#[test]
fn a_pentagon_names_five_neighbours_and_each_of_them_names_six() {
    let pentagon =
        H3CellId::from_str("81083ffffffffff").expect("the authored pentagon text is canonical");
    assert_immediate_neighbourhood(pentagon, 5);
    for neighbour in pentagon.immediate_neighbours().iter() {
        assert_immediate_neighbourhood(neighbour, 6);
    }
}

#[test]
fn distant_cells_and_other_resolutions_are_not_immediate_neighbours() {
    let cell = wayne_county_resolution_seven_cell();
    let parent = cell
        .immediate_parent()
        .expect("a resolution-7 cell has a parent");
    assert!(!cell.is_immediate_neighbour(parent));
    let far = LatLng::new(-33.8688, 151.2093)
        .expect("Sydney coordinates are finite")
        .to_cell(Resolution::Seven);
    let far = H3CellId::try_from(u64::from(far)).expect("h3o returns a valid cell index");
    assert!(!cell.is_immediate_neighbour(far));
}

fn shared_vertices(cell: H3CellId, other: H3CellId) -> usize {
    let theirs = other.boundary_degrees();
    cell.boundary_degrees()
        .as_slice()
        .iter()
        .filter(|[lat, lng]| {
            theirs.as_slice().iter().any(|[other_lat, other_lng]| {
                (lat - other_lat).abs() < 1e-9 && (lng - other_lng).abs() < 1e-9
            })
        })
        .count()
}

#[test]
fn a_hexagon_boundary_has_six_vertices_and_shares_an_edge_with_each_neighbour() {
    let cell = wayne_county_resolution_seven_cell();
    let boundary = cell.boundary_degrees();
    assert_eq!(boundary.len(), 6);
    assert!(!boundary.is_empty());
    // Wayne County lies between 42 and 42.5 degrees north and 82.9 and 83.6 degrees west.
    for [lat, lng] in boundary.as_slice() {
        assert!((42.0..42.6).contains(lat), "latitude {lat}");
        assert!((-83.7..-82.8).contains(lng), "longitude {lng}");
    }
    let neighbours = cell.immediate_neighbours();
    assert_eq!(neighbours.len(), 6);
    for neighbour in neighbours.iter() {
        assert_eq!(
            shared_vertices(cell, neighbour),
            2,
            "{cell} and {neighbour} share one edge"
        );
    }
}

#[test]
fn a_boundary_matches_the_published_h3_vertices_of_the_documented_cell() {
    // The cellToBoundary example of the H3 documentation, as latitude and longitude.
    let cell = H3CellId::from_str("8928308280fffff").expect("the documented cell");
    let published = [
        [37.775_197_782_893_386, -122.417_199_718_416_58],
        [37.776_880_448_402_26, -122.416_128_357_792_64],
        [37.778_385_004_930_925, -122.417_387_976_176_2],
        [37.778_206_872_622_38, -122.419_718_954_148_07],
        [37.776_524_206_993_21, -122.420_790_245_418_77],
        [37.775_019_673_792_606, -122.419_530_517_966_5],
    ];
    let boundary = cell.boundary_degrees();
    assert_eq!(boundary.len(), published.len());
    for [lat, lng] in published {
        assert!(
            boundary
                .as_slice()
                .iter()
                .any(|[found_lat, found_lng]| (found_lat - lat).abs() < 1e-6
                    && (found_lng - lng).abs() < 1e-6),
            "vertex {lat}, {lng} is missing from {:?}",
            boundary.as_slice()
        );
    }
}

#[test]
fn a_resolution_zero_pentagon_boundary_has_five_vertices() {
    let pentagon = H3CellId::try_from(u64::from(
        CellIndex::base_cells()
            .find(|cell| cell.is_pentagon())
            .expect("H3 has twelve pentagons"),
    ))
    .expect("a base cell is canonical");
    assert_eq!(pentagon.boundary_degrees().len(), 5);
}
