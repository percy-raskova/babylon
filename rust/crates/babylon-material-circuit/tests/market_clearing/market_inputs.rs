//! Service inputs from the market (PER-370): under the flag of the market policy a business reaches every
//! provider of a service input, the hiring bound reads the product's market and the row's cash floor is not
//! applied. A world that does not ask keeps every byte.

use super::service_support::{ServiceFixture, LOCAL, UTILITY};
use super::support;
use babylon_kernel::content_digest;
use babylon_material_circuit::{AdjustmentRule, MaterialCircuitTransition};
use std::fmt::Write as _;

/// The fixture's periods, one after another.
fn run(fixture: &ServiceFixture, periods: usize) -> Vec<MaterialCircuitTransition> {
    let (catalog, mut state) = fixture.build();
    let mut closes = Vec::with_capacity(periods);
    for period in 1..=periods {
        let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .unwrap_or_else(|error| panic!("period {period} closes: {error:?}"));
        state = closed.state.clone();
        closes.push(closed);
    }
    closes
}

/// A business that plans `batches` batches of one unit of utility each, with the bound on hiring.
fn business(batches: u64) -> ServiceFixture {
    let mut fixture = ServiceFixture::new(&[], &[]);
    fixture.business = Some(support::dollars(40_000));
    fixture.business_batches = batches;
    fixture.paying_order = Some(vec![UTILITY]);
    fixture.adjustments = vec![AdjustmentRule::HiringWithinMeans];
    fixture
}

/// The worlds that do not ask: a business at one provider, at one short provider, at two providers, at two
/// with the second short, and beside two households that buy the utility and the local service.
fn quiet_worlds() -> Vec<(&'static str, ServiceFixture)> {
    let one = business(50);
    let mut short = business(50);
    short.utility_capacity = 20;
    let mut two = business(50);
    two.second_utility = Some(100);
    let mut second_short = business(50);
    second_short.second_utility = Some(10);
    let mut households = ServiceFixture::new(
        &[support::dollars(300), support::dollars(90)],
        &[vec![(UTILITY, 30), (LOCAL, 20)], vec![(UTILITY, 30)]],
    );
    households.business = Some(support::dollars(40_000));
    households.business_batches = 50;
    households.utility_capacity = 70;
    households.adjustments = vec![AdjustmentRule::HiringWithinMeans];
    vec![
        ("one provider", one),
        ("one short provider", short),
        ("two providers", two),
        ("two providers, the second short", second_short),
        ("beside households", households),
    ]
}

/// The hex SHA-256 of the catalog digest, then each period's state digest and the bytes of its transition's
/// `Debug` text: state, receipts and catalog at once.
fn fingerprint(fixture: &ServiceFixture) -> String {
    let (catalog, _) = fixture.build();
    let mut bytes = catalog.catalog_digest().to_vec();
    for closed in run(fixture, 3) {
        let state =
            babylon_material_circuit::material_circuit_state_digest(&catalog, &closed.state)
                .expect("the state has a digest");
        bytes.extend_from_slice(&state);
        bytes.extend_from_slice(format!("{closed:?}").as_bytes());
    }
    let mut text = String::new();
    for byte in content_digest::sha256_of(&bytes) {
        write!(text, "{byte:02x}").expect("a string takes hex");
    }
    text
}

/// A world that does not ask for service inputs from the market keeps every byte of its states, receipts and
/// catalog.
#[test]
fn a_world_that_does_not_ask_keeps_its_bytes() {
    const PINNED: [&str; 5] = [
        "1e0d7363a63697222097e80bd89c038e9ae92dc23b6435b1a61c21c4c40e29ca",
        "b0f04feb5c1e1e801b4e45881525e9124fb70815c30520c05bb646c9228c544b",
        "e8658f1ba6dc0703c7e804de5ea7f98bace7dfc7d455bfd8bc9c36927dc49717",
        "38a471a711949f477ad8bedff8625e6c6a7db734c7ae9f65f2713c24f5647902",
        "8014f30b9b3e839fe77ac07cafa628aa0edff4b981682cd8648fb1cc79112b03",
    ];
    let got: Vec<(&str, String)> = quiet_worlds()
        .iter()
        .map(|(name, fixture)| (*name, fingerprint(fixture)))
        .collect();
    let want: Vec<(&str, String)> = quiet_worlds()
        .iter()
        .zip(PINNED)
        .map(|((name, _), hash)| (*name, hash.to_owned()))
        .collect();
    // All five are printed when one differs.
    assert_eq!(got, want);
}
