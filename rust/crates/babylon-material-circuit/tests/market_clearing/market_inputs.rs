//! Service inputs from the market (PER-370): under the flag of the market policy a business reaches every
//! provider of a service input, the hiring bound reads the product's market and the row's cash floor is not
//! applied. A world that does not ask keeps every byte.

use super::service_support::{
    self, ServiceFixture, ServiceInputs, BUSINESS, LOCAL, SECOND, UTILITY,
};
use super::support;
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, AdjustmentRule, HiringLimit, MaterialCircuitTransition,
    ServicePerformanceReceipt,
};
use std::fmt::Write as _;

/// The fixture's periods, one after another.
fn run(fixture: &ServiceFixture, periods: usize) -> Vec<MaterialCircuitTransition> {
    let (catalog, mut state) = fixture.build();
    let mut closes = Vec::with_capacity(periods);
    for period in 1..=periods {
        let transition = babylon_material_circuit::advance_material_circuit(&catalog, &state)
            .unwrap_or_else(|error| panic!("period {period} closes: {error:?}"));
        state = transition.state.clone();
        closes.push(transition);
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
        // The share market came after these worlds were pinned. None of them has one, so its name is left out.
        let printed = format!("{closed:?}").replace(", share_market: None", "");
        bytes.extend_from_slice(printed.as_bytes());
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
        "30d22b66a015408af1e53eacaa157e1c24eaf06ce6b918ff70e3da1df8b93eb7",
        "b841780116f1e8106f1cecf4818a993bd3053768ffc970b4f8463f7e6c3aef58",
        "182724836c389a225f5d069b614721d91b074caa6cd360fbb3b65b5a08d2d8cf",
        "aedafb771c150fcd619042096d84572b82ec8f20c47edba074be88b06ffccdd1",
        "f0980fcb6f2a216070f1136506e7b9b26a9f065031563f291cc788989d7b965e",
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

/// The business of `business(50)` tied to the first utility alone, which can make `first` units, beside a second
/// utility that can make `second` and that the business holds no row at.
fn tied(first: u64, second: u64) -> ServiceFixture {
    let mut fixture = business(50);
    fixture.utility_capacity = first;
    fixture.second_utility = Some(second);
    fixture.business_caps = (100, 0);
    fixture
}

fn asking(mut fixture: ServiceFixture) -> ServiceFixture {
    fixture.service_inputs = ServiceInputs::FromTheMarket;
    fixture
}

/// The business's service receipts at one provider: asked, admitted, performed and the price paid.
fn bought_at(closed: &MaterialCircuitTransition, provider: u8) -> Vec<(u64, u64, u64, i128)> {
    let business = AccountId::Site(support::site(BUSINESS));
    closed
        .service_performance
        .iter()
        .filter(|row| row.buyer == business && row.provider_site_id == support::site(provider))
        .map(|row: &ServicePerformanceReceipt| {
            (
                row.requested_quantity,
                row.admitted_quantity,
                row.performed_quantity,
                row.unit_price.micro_units(),
            )
        })
        .collect()
}

/// The batches the business made.
fn made(closed: &MaterialCircuitTransition) -> u64 {
    closed
        .production
        .iter()
        .filter(|row| row.site_id == support::site(BUSINESS))
        .map(|row| row.produced_batches)
        .sum()
}

/// The units of utility a provider made.
fn provided(closed: &MaterialCircuitTransition, provider: u8) -> u64 {
    closed
        .service_outputs
        .iter()
        .filter(|row| row.site_id == support::site(provider))
        .map(|row| row.produced_quantity)
        .sum()
}

/// The hiring bound of the business's next period, as the close wrote it.
fn bound_of(closed: &MaterialCircuitTransition) -> Vec<(u64, u64, HiringLimit)> {
    closed
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::HiringBound(receipt)
                if receipt.site_id == support::site(BUSINESS) =>
            {
                Some((receipt.asked_hours, receipt.bound_hours, receipt.limit))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn without_the_flag_a_short_provider_leaves_the_business_short() {
    // The business asks 50 units of its provider, which can make 20. The second utility has no buyer and makes
    // nothing; the business runs the 20 batches its utility feeds.
    let closed = &run(&tied(20, 100), 1)[0];
    let own = bought_at(closed, UTILITY);
    assert_eq!(own.len(), 1);
    assert_eq!((own[0].0, own[0].1, own[0].2), (50, 20, 20));
    assert_eq!(bought_at(closed, SECOND), vec![]);
    assert_eq!(provided(closed, SECOND), 0);
    assert_eq!(made(closed), 20);
}

#[test]
fn what_a_short_provider_did_not_admit_is_sold_by_the_other_provider() {
    // Part 1. The same world asks: the 30 units the first utility could not admit are offered to the second,
    // which sells them at its own posted price under their own order. It runs 30 batches for them and the
    // business runs its 50.
    let fixture = asking(tied(20, 100));
    let closed = &run(&fixture, 1)[0];
    let own = bought_at(closed, UTILITY);
    assert_eq!(own.len(), 1);
    assert_eq!((own[0].0, own[0].1, own[0].2), (50, 20, 20));
    assert_eq!(
        bought_at(closed, SECOND),
        vec![(30, 30, 30, service_support::second_posted().micro_units())]
    );
    let base = babylon_material_circuit::recurring_service_order_id(
        1,
        AccountId::Site(support::site(BUSINESS)),
        support::site(UTILITY),
        support::good(UTILITY),
        support::units(),
    );
    let moved =
        babylon_material_circuit::recurring_service_rematch_order_id(base, support::site(SECOND));
    assert!(closed
        .service_performance
        .iter()
        .any(|row| row.order_id == moved && row.provider_site_id == support::site(SECOND)));
    assert_eq!(provided(closed, SECOND), 30);
    assert_eq!(provided(closed, UTILITY), 20);
    assert_eq!(made(closed), 50);
}

#[test]
fn the_other_provider_sells_no_more_than_it_has_left() {
    // The second utility can make 12: it sells 12 of the 30 and the business runs 32 batches.
    let closed = &run(&asking(tied(20, 12)), 1)[0];
    let moved = bought_at(closed, SECOND);
    assert_eq!(moved.len(), 1);
    assert_eq!((moved[0].0, moved[0].1, moved[0].2), (12, 12, 12));
    assert_eq!(made(closed), 32);
}

#[test]
fn a_buyer_whose_own_provider_has_units_left_is_not_offered_elsewhere() {
    // The first utility can make 100 and the business's cash pays for 32 of its 50 at $4, with $2 over. The
    // second utility posts $1 and has 100 to sell, but the shortfall is the buyer's money, not its provider's
    // supply: nothing is offered to the second.
    let mut fixture = asking(tied(100, 100));
    fixture.business = Some(support::dollars(130));
    fixture.second_price = support::dollars(1);
    let closed = &run(&fixture, 1)[0];
    let own = bought_at(closed, UTILITY);
    assert_eq!((own[0].0, own[0].1), (50, 32));
    assert_eq!(bought_at(closed, SECOND), vec![]);
    assert_eq!(provided(closed, SECOND), 0);
}

#[test]
fn a_business_with_a_floor_buys_with_all_its_cash_under_the_flag() {
    // Part 3. The business keeps a floor of $39,899 of its $40,000: once its wages are paid, what it holds above
    // the floor pays for 25 of the 50 units at $4. Under the flag the request carries no floor and all 50 are
    // bought.
    let mut fixture = business(50);
    fixture.business_floor = support::dollars(39_899);
    let closed = &run(&fixture, 1)[0];
    let own = bought_at(closed, UTILITY);
    assert_eq!((own[0].0, own[0].1), (50, 25));
    assert_eq!(made(closed), 25);
    let closed = &run(&asking(fixture), 1)[0];
    let own = bought_at(closed, UTILITY);
    assert_eq!((own[0].0, own[0].1), (50, 50));
    assert_eq!(made(closed), 50);
}

#[test]
fn the_bound_on_hiring_reads_the_market_of_the_input() {
    // Part 2. Without the flag the bound of the next period reads the business's own provider, which can make
    // 20: 20 of the 50 hours asked are allowed.
    assert_eq!(
        bound_of(&run(&tied(20, 100), 1)[0]),
        vec![(50, 20, HiringLimit::Inputs)]
    );
    // Under the flag it reads what every provider of the utility plans: the first its 20, the second the 30 it
    // sold. The 50 hours are allowed, and the business runs its 50 batches in the second period too. (In the
    // third the fixture's business has its buffer of 100 and plans nothing.)
    let closes = run(&asking(tied(20, 100)), 2);
    assert_eq!(bound_of(&closes[0]), vec![(50, 50, HiringLimit::None)]);
    assert_eq!(closes.iter().map(made).collect::<Vec<_>>(), vec![50; 2]);
}

#[test]
fn the_bound_stops_at_what_the_market_plans() {
    // The second utility can make 12: the market plans 20 and 12, and 32 of the 50 hours are allowed.
    assert_eq!(
        bound_of(&run(&asking(tied(20, 12)), 1)[0]),
        vec![(50, 32, HiringLimit::Inputs)]
    );
}

/// The business of `business(50)` beside two households that want 30 units of the same utility each, at one
/// provider that can make 70: the three ask 110 and someone is refused.
fn crowded(service_inputs: ServiceInputs) -> ServiceFixture {
    let mut fixture = ServiceFixture::new(
        &[support::dollars(30_000), support::dollars(30_000)],
        &[vec![(UTILITY, 30)], vec![(UTILITY, 30)]],
    );
    fixture.business = Some(support::dollars(40_000));
    fixture.business_batches = 50;
    fixture.utility_capacity = 70;
    fixture.adjustments = vec![AdjustmentRule::HiringWithinMeans];
    fixture.service_inputs = service_inputs;
    fixture
}

#[test]
fn a_business_that_was_refused_a_service_hires_for_what_it_got_and_half_of_the_rest() {
    // The provider plans 70, more than the 50 the business asks. Read by what the market plans, the bound allows a
    // full crew again, whatever the business was refused.
    let closed = &run(&crowded(ServiceInputs::FromTheMarket), 1)[0];
    let own = bought_at(closed, UTILITY);
    let (asked, got) = (own[0].0, own[0].2);
    assert_eq!((own.len(), asked), (1, 50));
    assert!(got < asked, "the business is refused part of it: {own:?}");
    assert_eq!(made(closed), got);
    assert_eq!(bound_of(closed), vec![(50, 50, HiringLimit::None)]);
    // Reading refusals, it hires for what it got and half of what it did not get.
    let closed = &run(&crowded(ServiceInputs::ReadingRefusals), 1)[0];
    assert_eq!(bought_at(closed, UTILITY), own);
    assert_eq!(
        bound_of(closed),
        vec![(50, got + (asked - got).div_ceil(2), HiringLimit::Inputs)]
    );
}

#[test]
fn a_refused_business_buys_services_only_for_the_hours_it_pays() {
    // The whole crew of 50 stays on the rolls in the second period, as it does in a game: people are laid off once
    // the need has been low for two closes. The business pays fewer of their hours, so it asks for fewer units.
    let closes = run(&crowded(ServiceInputs::ReadingRefusals), 2);
    let (_, paid, _) = bound_of(&closes[0])[0];
    assert!(paid < 50, "the first period's refusal cuts the hours");
    let crew = closes[1]
        .labor_use
        .iter()
        .find(|row| row.site_id == support::site(BUSINESS))
        .expect("the business's crew");
    assert_eq!((crew.available_hours, crew.planned_hours), (50, paid));
    assert_eq!(bought_at(&closes[1], UTILITY)[0].0, paid);
}

#[test]
fn a_business_that_got_all_it_asked_for_is_bound_as_before() {
    let mut fixture = tied(20, 100);
    fixture.service_inputs = ServiceInputs::ReadingRefusals;
    let closes = run(&fixture, 2);
    // Its own provider refused 30 of the 50 and the second sold them: nothing was refused in the end.
    assert_eq!(bound_of(&closes[0]), vec![(50, 50, HiringLimit::None)]);
    assert_eq!(closes.iter().map(made).collect::<Vec<_>>(), vec![50; 2]);
}

/// One business with 40 batches at 16 hours and one unit of utility each. The utility can make all
/// 40 next period, even when it is short of hands in this one.
fn striking_business() -> ServiceFixture {
    let mut fixture = business(40);
    fixture.business_hours = 16;
    fixture.inputs_follow_labour = true;
    fixture.service_inputs = ServiceInputs::ReadingRefusals;
    fixture.services_follow_hours_worked = true;
    fixture.workplaces_first = true;
    fixture
}

/// Keep everyone on the rolls after the close so that the return tests the attendance plan itself.
fn stoppage(fixture: &ServiceFixture, withheld_bps: u16) -> MaterialCircuitTransition {
    use babylon_material_circuit::{
        CircuitAccounting, PeriodOrders, StaffingMemberId, WithheldOrder,
    };
    let (catalog, opening) = fixture.build();
    let mut orders = PeriodOrders::none(1);
    if withheld_bps > 0 {
        orders.withheld.push(WithheldOrder {
            member_id: StaffingMemberId::from_bytes(support::site(BUSINESS).as_bytes()),
            share_bps: withheld_bps,
        });
    }
    let closed = babylon_material_circuit::close_material_period_with_orders(
        &catalog, &opening, None, &orders,
    )
    .expect("the stoppage closes");
    let CircuitAccounting::Monetary(economy) = opening.accounting else {
        panic!("the business pays wages");
    };
    let labor = opening
        .labor
        .into_iter()
        .filter(|row| row.period == 2)
        .collect();
    let members = economy
        .member_labor
        .into_iter()
        .filter(|row| row.period == 2)
        .collect();
    closed
        .finish_with_workforce(&catalog, labor, members)
        .expect("the second period opens")
}

#[test]
fn a_service_the_business_held_back_for_a_stoppage_was_not_refused() {
    let fixture = striking_business();
    for (share, bought) in [(0, 40), (5_000, 20), (10_000, 0)] {
        let closed = stoppage(&fixture, share);
        let own = bought_at(&closed, UTILITY);
        // The provider still plans for all 40. The business bids for what the people who stayed can use.
        assert_eq!((own[0].0, own[0].1, own[0].2), (40, bought, bought));
        assert_eq!(bound_of(&closed), vec![(640, 640, HiringLimit::None)]);
        let (catalog, _) = fixture.build();
        let back = babylon_material_circuit::advance_material_circuit(&catalog, &closed.state)
            .expect("the people go back");
        let row = back
            .member_labor_use
            .iter()
            .find(|row| row.site_id == support::site(BUSINESS))
            .expect("the business's crew");
        assert_eq!(
            (row.available_hours, row.planned_hours, row.attended_hours),
            (640, 640, 640)
        );
    }
}

#[test]
fn a_partial_walkout_still_counts_what_the_provider_actually_refused() {
    let mut fixture = striking_business();
    fixture.utility_hours = Some(10);
    let closed = stoppage(&fixture, 5_000);
    let own = bought_at(&closed, UTILITY);
    assert_eq!((own[0].0, own[0].1, own[0].2), (40, 10, 10));
    // 20 held for the return, 10 delivered and half of the 10 refused give 35 batches.
    assert_eq!(bound_of(&closed), vec![(640, 35 * 16, HiringLimit::Inputs)]);
}

#[test]
fn another_provider_filling_the_partial_walkouts_bid_leaves_no_refusal() {
    let mut fixture = striking_business();
    fixture.utility_hours = Some(10);
    fixture.second_utility = Some(100);
    fixture.business_caps = (100, 0);
    let closed = stoppage(&fixture, 5_000);
    let own = bought_at(&closed, UTILITY);
    let moved = bought_at(&closed, SECOND);
    assert_eq!((own[0].0, own[0].1, own[0].2), (40, 10, 10));
    assert_eq!((moved[0].0, moved[0].1, moved[0].2), (10, 10, 10));
    assert_eq!(bound_of(&closed), vec![(640, 640, HiringLimit::None)]);
}
