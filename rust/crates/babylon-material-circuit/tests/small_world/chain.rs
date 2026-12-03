//! The small world with rule A5 (ADR314): at the close each business orders what its new plan needs
//! of the services it buys, and each service plans from those orders, until the plans rest. The
//! record is `reports/economy-repair-2026-11-20/small-world.md`.

use super::support::{self, Push, World};
use babylon_kernel::content_digest;
use std::fmt::Write as _;

/// The six worlds that do not ask for the rule: no policy, a policy without tiers, tiers, the fund
/// (two pushes) and rule A6.
fn worlds() -> [World; 6] {
    [
        World::plain(),
        World::less_supply().with_market(),
        World::higher_pay().with_tiers(),
        World::benefits().with_tiers().pushed(Push::LessSupply),
        World::benefits().with_tiers().pushed(Push::LowerFundTaxes),
        World::higher_pay().with_tiers().with_spare_money(),
    ]
}

/// The hex SHA-256 of the catalog digest, then each period's state digest and the bytes of its
/// transition's `Debug` text: state, receipts and catalog at once.
fn fingerprint(world: &World) -> String {
    let (catalog, _) = world.build();
    let mut bytes = catalog.catalog_digest().to_vec();
    support::run_observed(world, &mut |period, closed| {
        let state =
            babylon_material_circuit::material_circuit_state_digest(&catalog, &closed.state)
                .unwrap_or_else(|error| panic!("period {period}'s state has a digest: {error:?}"));
        bytes.extend_from_slice(&state);
        bytes.extend_from_slice(format!("{closed:?}").as_bytes());
    });
    let mut text = String::new();
    for byte in content_digest::sha256_of(&bytes) {
        write!(text, "{byte:02x}").expect("a string takes hex");
    }
    text
}

/// A world that does not ask for rule A5 keeps every byte of its states, receipts and catalog.
#[test]
fn a_world_that_does_not_ask_keeps_its_bytes() {
    const PINNED: [(&str, &str); 6] = [
        (
            "plain",
            "26fe2e5cbead2a25a279a8161c7e2d5709c5250e7b2929ac7c7d9d72ae1d8a1b",
        ),
        (
            "market P2",
            "32f00dc60e6b0ef1c0327ec3c2cace6e7a9e0739087a055d70e633f907333562",
        ),
        (
            "tiers P4",
            "7d723788cc92f6874222d4bd1cd370124f8bb75d81b3fba5da4fc86880014bc0",
        ),
        (
            "fund tiers P2",
            "ec2e88f8c0e88e2d1d8bef9052cf41ad3440f4bc2536c7feeaa2e7e8865fd290",
        ),
        (
            "fund tiers P5",
            "c8300f5438bb3f91e2e9adcbd9804cc941607fbcbf1e59a356a9dfd636a60f08",
        ),
        (
            "spare tiers P4",
            "2547d31bc7fad00864e0ad43252228a1ed90836876e82cc721c779b46f3dded1",
        ),
    ];
    let got: Vec<(&str, String)> = PINNED
        .iter()
        .zip(worlds())
        .map(|((name, _), world)| (*name, fingerprint(&world)))
        .collect();
    let want: Vec<(&str, String)> = PINNED
        .iter()
        .map(|(name, hash)| (*name, (*hash).to_owned()))
        .collect();
    // All six are printed when one differs.
    assert_eq!(got, want);
}
