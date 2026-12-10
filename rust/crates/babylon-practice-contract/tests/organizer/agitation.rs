//! Agitation's readiness (PER-56, T4): a fading stock a hex and a target class, raised at the site and its
//! immediate H3 neighbours and nowhere else.

use babylon_kernel::content_digest;
use babylon_kernel::H3CellId;
use babylon_practice_contract::{
    AgitationBook, OrganizerConfig, OrganizerOrganizationTerms, OrganizerState,
    OrganizerStrikeCall, OrganizerStrikeTerms, AGITATION_FADE_DIVISOR, AGITATION_NEIGHBOUR_UNITS,
    AGITATION_READINESS_CAP, AGITATION_SITE_UNITS,
};

/// An ordinary resolution-7 cell, with six neighbours.
pub(crate) const HEXAGON: u64 = 0x0872_8308_28ff_ffff;
/// The resolution-7 pentagon of base cell 4, with five neighbours.
const PENTAGON: u64 = 0x0870_8000_00ff_ffff;
pub(crate) const TARGET: [u8; 32] = [7; 32];
const OTHER_TARGET: [u8; 32] = [8; 32];

pub(crate) fn cell(raw: u64) -> H3CellId {
    H3CellId::try_from(raw).expect("the fixture is a valid H3 cell")
}

fn agitated(site: u64, times: usize) -> AgitationBook {
    let mut book = AgitationBook::default();
    for _ in 0..times {
        book.agitate(cell(site), TARGET);
    }
    book
}

fn assert_reaches_the_site_and_its_ring_only(site: u64, neighbours: usize) {
    let site = cell(site);
    let book = agitated(site.as_u64(), 1);
    let ring = site.immediate_neighbours();
    assert_eq!(ring.len(), neighbours);
    assert_eq!(book.units(site, TARGET), AGITATION_SITE_UNITS);
    for neighbour in ring.iter() {
        assert_eq!(book.units(neighbour, TARGET), AGITATION_NEIGHBOUR_UNITS);
    }
    // No other hex: the rows are exactly the site and its ring, so the second ring holds nothing.
    assert_eq!(book.rows().len(), neighbours + 1);
    for neighbour in ring.iter() {
        for second in neighbour.immediate_neighbours().iter() {
            if second != site && !site.is_immediate_neighbour(second) {
                assert_eq!(book.units(second, TARGET), 0);
            }
        }
    }
    assert_eq!(book.units(site, OTHER_TARGET), 0);
}

#[test]
fn t4_agitation_reaches_the_site_and_its_six_neighbours_and_no_other_hex() {
    assert_reaches_the_site_and_its_ring_only(HEXAGON, 6);
}

#[test]
fn t4_agitation_at_a_pentagon_reaches_its_five_neighbours_and_no_other_hex() {
    assert_reaches_the_site_and_its_ring_only(PENTAGON, 5);
}

#[test]
fn the_site_gains_more_than_a_neighbour() {
    const { assert!(AGITATION_SITE_UNITS > AGITATION_NEIGHBOUR_UNITS) };
    const { assert!(AGITATION_NEIGHBOUR_UNITS > 0) };
}

#[test]
fn readiness_fades_each_period_and_a_row_that_reaches_zero_is_dropped() {
    let mut book = agitated(HEXAGON, 1);
    book.fade();
    assert_eq!(
        book.units(cell(HEXAGON), TARGET),
        AGITATION_SITE_UNITS - (AGITATION_SITE_UNITS / AGITATION_FADE_DIVISOR).max(1)
    );
    // A neighbour held one unit: it is gone, and so is its row.
    assert_eq!(book.rows().len(), 1);
    let mut periods = 1;
    while !book.rows().is_empty() {
        book.fade();
        periods += 1;
        assert!(
            periods <= AGITATION_READINESS_CAP,
            "a stock always fades out"
        );
    }
    assert_eq!(book, AgitationBook::default());
}

#[test]
fn a_large_stock_fades_by_its_share_and_a_small_one_by_one_unit() {
    let mut book = agitated(HEXAGON, 8);
    assert_eq!(book.units(cell(HEXAGON), TARGET), AGITATION_READINESS_CAP);
    book.fade();
    assert_eq!(
        book.units(cell(HEXAGON), TARGET),
        AGITATION_READINESS_CAP - AGITATION_READINESS_CAP / AGITATION_FADE_DIVISOR
    );
}

#[test]
fn readiness_saturates_at_the_cap() {
    let book = agitated(HEXAGON, 64);
    assert!(book
        .rows()
        .iter()
        .all(|row| row.units == AGITATION_READINESS_CAP));
    assert_eq!(book.rows().len(), 7);
}

#[test]
fn rows_stay_sorted_by_cell_then_target_whatever_the_order_of_the_acts() {
    let ring = cell(HEXAGON).immediate_neighbours();
    let far = ring.as_slice()[0];
    let mut one = AgitationBook::default();
    one.agitate(cell(HEXAGON), OTHER_TARGET);
    one.agitate(far, TARGET);
    one.agitate(cell(HEXAGON), TARGET);
    let mut other = AgitationBook::default();
    other.agitate(cell(HEXAGON), TARGET);
    other.agitate(far, TARGET);
    other.agitate(cell(HEXAGON), OTHER_TARGET);
    assert_eq!(one, other);
    assert!(one
        .rows()
        .windows(2)
        .all(|pair| (pair[0].cell, pair[0].target) < (pair[1].cell, pair[1].target)));
    assert!(one.is_canonical());
}

#[test]
fn a_spend_debits_only_a_stock_that_holds_enough() {
    let mut book = agitated(HEXAGON, 1);
    assert!(!book.spend(cell(HEXAGON), TARGET, AGITATION_SITE_UNITS + 1));
    assert!(!book.spend(cell(HEXAGON), OTHER_TARGET, 1));
    assert_eq!(book, agitated(HEXAGON, 1));
    assert!(book.spend(cell(HEXAGON), TARGET, 1));
    assert_eq!(book.units(cell(HEXAGON), TARGET), AGITATION_SITE_UNITS - 1);
    assert!(book.spend(cell(HEXAGON), TARGET, AGITATION_SITE_UNITS - 1));
    assert_eq!(book.units(cell(HEXAGON), TARGET), 0);
    assert_eq!(book.rows().len(), 6, "a spent-out row is dropped");
}

#[test]
fn a_book_with_a_zero_row_an_unsorted_row_or_an_invalid_cell_does_not_decode_as_canonical() {
    let row =
        |cell: u64, units: u32| format!(r#"{{"cell":{cell},"target":{TARGET:?},"units":{units}}}"#);
    let book = |rows: &[String]| {
        serde_json::from_str::<AgitationBook>(&format!(r#"{{"rows":[{}]}}"#, rows.join(",")))
            .expect("the book's shape decodes")
    };
    let ring = cell(HEXAGON).immediate_neighbours();
    let (low, high) = (ring.as_slice()[0].as_u64(), ring.as_slice()[1].as_u64());
    assert!(book(&[row(low, 1), row(high, 2)]).is_canonical());
    assert!(!book(&[row(high, 1), row(low, 2)]).is_canonical());
    assert!(!book(&[row(low, 1), row(low, 2)]).is_canonical());
    assert!(!book(&[row(low, 0)]).is_canonical());
    assert!(!book(&[row(low, AGITATION_READINESS_CAP + 1)]).is_canonical());
    assert!(!book(&[row(1, 1)]).is_canonical());
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::new(), |mut out, byte| {
        write!(out, "{byte:02x}").expect("a string takes every write");
        out
    })
}

/// The campaigns that existed before agitation: fixed time, household time, and household time with a
/// strike site, an organization book and a call standing.
fn campaigns_without_agitation() -> Vec<(OrganizerConfig, OrganizerState)> {
    let mut rich = super::aid::captured();
    rich.strike = Some(OrganizerStrikeTerms {
        site_id: [21; 32],
        unit_id: [22; 32],
    });
    rich.organization = Some(OrganizerOrganizationTerms {
        member_hours_cap: 16,
        member_assignment_hours: 2,
        struggle_hours_per_item: 3,
        split_threshold: 2,
        dues_per_period_micros: 5_000_000,
    });
    [super::support::config(), super::aid::captured(), rich]
        .into_iter()
        .map(|config| {
            let mut state = babylon_practice_contract::initial_organizer_state(&config)
                .expect("the campaign opens");
            if config.strike.is_some() {
                state.strike_call = Some(OrganizerStrikeCall {
                    asked_steps: 2,
                    called_period: 0,
                });
            }
            (config, state)
        })
        .collect()
}

/// SHA-256 of the JSON of each campaign's config and state, taken before the config and the state learned
/// of agitation. A campaign without agitation terms must keep them.
const BYTES_BEFORE_AGITATION: [(&str, &str); 3] = [
    (
        "5eb1b59fa6b895959553739306ade6cea3c55ae526058cab0c0b975f328866af",
        "d18be60eb85b691b99d52fecea31da63b3d54dfe0bc8b17483fa916972a08819",
    ),
    (
        "ad7edba4e28e7af5f0454425265b7d448765febdea3b0c53bcb130385bae3262",
        "d18be60eb85b691b99d52fecea31da63b3d54dfe0bc8b17483fa916972a08819",
    ),
    (
        "9b0420955ed2885640584a04846e59a7b9e9a924e9aa533e8e7f4afc738c6b94",
        "5a0f9121fcd36278ff25b569dc724e26405d76538c749a3039ba61d2e9d02b2e",
    ),
];

#[test]
fn a_config_and_a_state_without_agitation_keep_the_bytes_they_had_before_it() {
    let digests: Vec<_> = campaigns_without_agitation()
        .iter()
        .map(|(config, state)| {
            let config_bytes = serde_json::to_vec(config).expect("the config serializes");
            let state_bytes = serde_json::to_vec(state).expect("the state serializes");
            (
                hex(&content_digest::sha256_of(&config_bytes)),
                hex(&content_digest::sha256_of(&state_bytes)),
            )
        })
        .collect();
    let expected: Vec<_> = BYTES_BEFORE_AGITATION
        .iter()
        .map(|(config, state)| ((*config).to_owned(), (*state).to_owned()))
        .collect();
    assert_eq!(digests, expected);
}
