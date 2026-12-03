//! The small world with rule A5 (ADR314): at the close each business orders what its new plan needs
//! of the services it buys, and each service plans from those orders, until the plans rest. The
//! record is `reports/economy-repair-2026-11-20/small-world.md`.

use super::support::{self, Push, World, CLINIC, FARM, UTILITY};
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, MaterialCircuitTransition, ProcessId, ServiceMarketReceipt,
};
use std::fmt::Write as _;

/// The policy caps of the farm's and the clinic's power, and of the farm's care where it buys it:
/// twice the opening need.
const CAP_FARM_POWER: u64 = 80;
const CAP_CLINIC_POWER: u64 = 80;
/// The utility's posted price in period 1, in millionths of a dollar.
const POWER_PRICE: i128 = 12_000_000;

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

/// The batches the state plans for a process at the next close.
fn state_batches(closed: &MaterialCircuitTransition, process: ProcessId) -> u64 {
    let CircuitAccounting::Monetary(economy) = &closed.state.accounting else {
        panic!("the small world is monetary")
    };
    economy
        .recurring
        .as_ref()
        .expect("the small world plans recurring production")
        .production
        .iter()
        .find(|row| row.process_id == process)
        .map_or(0, |row| row.planned_batches)
}

/// What the close of period 1 planned and what the businesses asked of the utility in it.
struct FirstClose {
    utility: ServiceMarketReceipt,
    clinic: ServiceMarketReceipt,
    farm_batches: u64,
    clinic_batches: u64,
    /// What the farm and the clinic asked of the utility in period 1.
    asked_of_utility: u64,
    /// Whether each of them was admitted in full.
    admitted_in_full: bool,
    /// The cash of the farm and of the clinic at the close, in millionths.
    cash: [i128; 2],
}

fn market_of(closed: &MaterialCircuitTransition, index: usize) -> ServiceMarketReceipt {
    closed
        .service_markets
        .iter()
        .find(|row| row.site_id == support::site(index))
        .unwrap_or_else(|| panic!("site {index} has a service market"))
        .clone()
}

fn first_close(world: &World) -> FirstClose {
    let mut first = None;
    support::run_observed(&world.clone().for_periods(1), &mut |period, closed| {
        assert_eq!(period, 1);
        let business: Vec<_> = closed
            .service_performance
            .iter()
            .filter(|row| {
                row.provider_site_id == support::site(UTILITY)
                    && matches!(row.buyer, AccountId::Site(_))
            })
            .collect();
        let cash = [FARM, CLINIC].map(|index| {
            support::economy(&closed.state)
                .book
                .cash(AccountId::Site(support::site(index)))
                .expect("a site has cash")
                .micro_units()
        });
        first = Some(FirstClose {
            utility: market_of(closed, UTILITY),
            clinic: market_of(closed, CLINIC),
            farm_batches: state_batches(closed, support::process_of(FARM)),
            clinic_batches: state_batches(closed, support::process_of(CLINIC)),
            asked_of_utility: business.iter().map(|row| row.requested_quantity).sum(),
            admitted_in_full: business
                .iter()
                .all(|row| row.admitted_quantity == row.requested_quantity),
            cash,
        });
    });
    first.expect("period 1 closed")
}

/// The power the farm and the clinic order for the batches the asking state plans, each capped by
/// its policy; both purses cover their order at the posted price.
fn power_orders(with: &FirstClose) -> u64 {
    let farm = (10 * with.farm_batches).min(CAP_FARM_POWER);
    let clinic = with.clinic_batches.min(CAP_CLINIC_POWER);
    assert!(with.cash[0] >= POWER_PRICE * i128::from(farm));
    assert!(with.cash[1] >= POWER_PRICE * i128::from(clinic));
    farm + clinic
}

/// The utility's plan moves by its business buyers' orders less what they asked of it in the period.
fn assert_utility_follows_the_orders(with: &FirstClose, without: &FirstClose) {
    assert!(without.admitted_in_full && with.admitted_in_full);
    assert_eq!(with.asked_of_utility, without.asked_of_utility);
    assert_eq!(
        i128::from(with.utility.planned_quantity) - i128::from(without.utility.planned_quantity),
        i128::from(power_orders(with)) - i128::from(with.asked_of_utility)
    );
}

/// In a quiet world every business orders what it was paying for, so the rule changes nothing.
#[test]
fn asking_changes_nothing_in_a_quiet_world() {
    for not_asking in [
        World::plain().with_market(),
        World::plain().with_tiers(),
        World::benefits().with_tiers(),
        World::plain().with_tiers().with_spare_money(),
    ] {
        let asking = not_asking.clone().with_chain();
        let rows = support::run(&asking);
        support::assert_still_rows(&asking, &rows);
        assert_eq!(rows, support::run(&not_asking));
    }
}

#[test]
fn asking_changes_nothing_in_a_quiet_world_for_400_periods() {
    for world in [
        World::plain().with_tiers(),
        World::benefits().with_tiers(),
        World::plain().with_tiers().with_spare_money(),
    ] {
        let asking = world.for_periods(400).with_chain();
        support::assert_still_rows(&asking, &support::run(&asking));
    }
}

/// Under less supply the farm plans more batches at the close of period 1 than it ran, and the
/// utility plans for the power those batches need, not for the power the farm bought in period 1.
/// With tiers the business part is recorded where the seats are priced, without them where the
/// stage market is.
#[test]
fn the_utility_plans_for_its_buyers_new_plans() {
    for (world, plans) in [
        (World::less_supply().with_tiers(), UTILITY_PLANS_TIERS),
        (World::less_supply().with_market(), UTILITY_PLANS_MARKET),
    ] {
        let with = first_close(&world.clone().with_chain());
        let without = first_close(&world);
        assert_ne!(
            with.utility.planned_quantity,
            without.utility.planned_quantity
        );
        assert_utility_follows_the_orders(&with, &without);
        assert_eq!(
            with.clinic.planned_quantity,
            without.clinic.planned_quantity
        );
        assert_eq!(
            (
                with.utility.planned_quantity,
                without.utility.planned_quantity
            ),
            plans
        );
    }
}

/// The utility's plan at the close of period 1 under less supply, asking and not asking.
const UTILITY_PLANS_TIERS: (u64, u64) = (130, 120);
const UTILITY_PLANS_MARKET: (u64, u64) = (130, 120);

/// Where the farm buys care the clinic has a business buyer, so its plan moves, and the utility
/// must plan from the clinic's moved plan: a pass that read the clinic's batches from the state
/// and not from the plans it was given fails the second assertion.
#[test]
fn a_last_stage_service_with_a_business_buyer_chains_into_the_utility() {
    let world = World::less_supply().with_tiers().with_farm_buying_care();
    let with = first_close(&world.clone().with_chain());
    let without = first_close(&world);
    assert_ne!(
        with.clinic.planned_quantity,
        without.clinic.planned_quantity
    );
    assert_ne!(with.clinic_batches, without.clinic_batches);
    assert_utility_follows_the_orders(&with, &without);
}

/// The next period reads the state's batches and rule A6 the receipt: they carry the same plan.
#[test]
fn the_receipt_carries_the_chained_plan() {
    for world in [
        World::less_supply().with_tiers(),
        World::higher_pay().with_tiers(),
        World::benefits().with_tiers().pushed(Push::LowerFundTaxes),
    ] {
        support::run_observed(&world.with_chain(), &mut |period, closed| {
            for market in &closed.service_markets {
                // One unit a batch in the small world.
                assert_eq!(
                    state_batches(closed, market.process_id),
                    market.planned_quantity.div_ceil(1),
                    "period {period}"
                );
            }
        });
    }
}

/// Every pushed world closes all its periods asking for the rule: the plans rest within the bound,
/// no business part exceeds what was payable, and the harness checks money in every period.
#[test]
fn every_push_closes_with_the_chain() {
    let plain = [
        Push::LessDemand,
        Push::LessSupply,
        Push::LessMoney,
        Push::HigherPay,
    ]
    .map(|push| World::plain().with_tiers().pushed(push));
    let fund = [Push::LessSupply, Push::HigherPay, Push::LowerFundTaxes]
        .map(|push| World::benefits().with_tiers().pushed(push));
    let others = [
        World::less_supply().with_market(),
        World::higher_pay().with_tiers().with_spare_money(),
    ];
    for world in plain.into_iter().chain(fund).chain(others) {
        let asking = world.with_chain();
        assert_eq!(
            support::run(&asking).len(),
            usize::try_from(asking.periods).expect("few periods")
        );
    }
}
