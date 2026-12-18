//! PF4 (ADR323): employers move pay by A15 behind `employers_move_pay`. With the switch off a run of closes is the
//! run it was before the switch existed, byte for byte.

use super::support::{self, Period};
use babylon_circuit_worlds::{OpeningPush, Places, Pushed, Scale, World};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    self as engine, CircuitAccounting, LaborCompensation, MaterialCatalog, MaterialCircuitState,
    PayStepCause, PayStepReceipt, PeriodOrders, SiteId, UnitId,
};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

/// The national-figure scene with the six rules of ADR314 on: every workplace is staffed in its place.
fn adjusting_world() -> World {
    World {
        scale: Scale::National,
        rules: World::switches_at(Scale::National).to_vec(),
        ..World::scene()
    }
}

/// The state digest after each of `periods` closes with no orders, and every pay step of the run.
fn run(mut period: Period, periods: usize) -> (Vec<String>, Vec<PayStepReceipt>) {
    let mut digests = Vec::with_capacity(periods);
    let mut steps = Vec::new();
    for _ in 0..periods {
        let orders = PeriodOrders::none(period.state.period);
        let closed = support::close(&period, &orders).expect("the period closes");
        let digest =
            engine::material_circuit_state_digest(&period.catalog, &closed.transition.state)
                .expect("the state digests");
        digests.push(digest.iter().fold(String::new(), |mut hex, byte| {
            write!(hex, "{byte:02x}").expect("a string takes the digits");
            hex
        }));
        let before = rates(&period.state);
        let after = rates(&closed.transition.state);
        for step in closed.placed.pay_steps() {
            let key = (step.site_id, step.unit_id);
            assert_eq!(
                before.get(&key),
                Some(&step.old_rate),
                "the old rate is the state's"
            );
            assert_eq!(
                after.get(&key),
                Some(&step.new_rate),
                "the next state pays the new rate"
            );
            let moved = step.old_rate.micro_units() * engine::PAY_STEP_BPS / 10_000;
            let expected = match step.cause {
                PayStepCause::Cut => step.old_rate.micro_units() - moved,
                PayStepCause::Raise => step.old_rate.micro_units() + moved,
            };
            assert_eq!(
                step.new_rate.micro_units(),
                expected,
                "one A15 step, no more"
            );
        }
        for (key, rate) in &after {
            if !closed
                .placed
                .pay_steps()
                .iter()
                .any(|step| (step.site_id, step.unit_id) == *key)
            {
                assert_eq!(
                    before.get(key),
                    Some(rate),
                    "a workplace that did not step keeps its rate"
                );
            }
        }
        let mut keys: Vec<_> = closed
            .placed
            .pay_steps()
            .iter()
            .map(|step| (step.site_id, step.unit_id))
            .collect();
        keys.dedup();
        assert_eq!(
            keys.len(),
            closed.placed.pay_steps().len(),
            "one step a workplace a period"
        );
        steps.extend(closed.placed.pay_steps().iter().copied());
        period = support::next(&period, &closed);
    }
    (digests, steps)
}

/// Each workplace's rate: the highest wage of its rows.
fn rates(state: &MaterialCircuitState) -> BTreeMap<(SiteId, UnitId), Currency> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world holds money");
    };
    let mut rates = BTreeMap::new();
    for term in &economy.employment {
        if let LaborCompensation::Wage(rate) = term.compensation {
            let held = rates.entry((term.site_id, term.unit_id)).or_insert(rate);
            *held = (*held).max(rate);
        }
    }
    rates
}

/// The digests of twelve periods of `adjusting_world()` on the code before `employers_move_pay` existed.
const BEFORE: [&str; 12] = [
    "e531f98289215a76d79db233a66455a6e34ecbc38835f1ca89f7baa1b4c33e7b",
    "32311a0ec996e8783396c0752bf1f6f59bc9d91d3e1f108da5e25e882ccf2ae8",
    "6e43336a52858af32f772cfdb56b7e94d8bba6ff6a75baa7722b0cb4dbe20b01",
    "456e1f669834c57cbebf1e920acffcd74cba471ec2e82419a137fba1273d7b3e",
    "8e7a9186632ce2d39ef8e4b92e3736c947fa94ed4b6e10fe7094e3265a87cc57",
    "e31d6fb81acefb34204afc1661323968a00477c3d8f8b50017988abf26381e4d",
    "043028ebb19c58c9d6b57661637bc53337b089563067684cbf4a8caabe68599b",
    "ca950a5e754a539435157b0b2f43bc5b675dec6d3194e0011e087c5cbdca0ef1",
    "f06f72aa5c909c9761651bf41d5ec12675b58fa216842a5856e850ef22b7ce2c",
    "f227de78b1b21d76790552a2f71e0e5e70db814c87a757e7aa9676d3e519641d",
    "12a5f431719abb93cf194c4764ac9e04332993158bc321640991695c94b1faf9",
    "4e6f36dbbafeecac72dfa4f34582578f134c84a42294a7255ce03ce34a117361",
];

#[test]
fn with_the_switch_off_no_pay_moves_and_every_byte_is_as_before() {
    let period = support::opening(&adjusting_world());
    assert!(
        !period
            .catalog
            .market_clearing
            .as_ref()
            .expect("a market policy")
            .employers_move_pay,
        "the switch is off by default"
    );
    let (digests, steps) = run(period, BEFORE.len());
    assert!(
        steps.is_empty(),
        "no employer moves pay with the switch off"
    );
    assert_eq!(
        digests, BEFORE,
        "the run is the run before the switch, byte for byte"
    );
}

#[test]
fn with_the_switch_on_employers_step_pay_by_a15() {
    // The power cut from the opening: workplaces lose money and lay people off, and some lack hands.
    let world = World {
        pushed: Some(Pushed {
            push: OpeningPush::PowerCut,
            places: Places::Both,
        }),
        ..adjusting_world()
    };
    let mut period = support::opening(&world);
    let mut definition = period.catalog.clone().into_definition();
    definition
        .market_clearing
        .as_mut()
        .expect("a market policy")
        .employers_move_pay = true;
    period.catalog = MaterialCatalog::try_new(definition).expect("the catalog with the switch");
    // `run` holds each step to one A15 step from the state's rate, applied to the next state.
    let (_, steps) = run(period, 24);
    assert!(
        steps.iter().any(|step| step.cause == PayStepCause::Cut),
        "a losing workplace with people to replace its own cuts: {steps:?}"
    );
    assert!(
        steps.iter().any(|step| step.cause == PayStepCause::Raise),
        "a workplace short of hands raises: {steps:?}"
    );
}

/// PF11 (ADR323 F6): a workplace a contract covers does not cut. The power-cut run with the switch on, closed again
/// with a contract over the first workplace that cut: at the period it cut before, its rate holds, and it never cuts
/// while the contract covers it.
#[test]
fn a_workplace_a_contract_covers_does_not_cut() {
    let world = World {
        pushed: Some(Pushed {
            push: OpeningPush::PowerCut,
            places: Places::Both,
        }),
        ..adjusting_world()
    };
    let switched = || {
        let mut period = support::opening(&world);
        let mut definition = period.catalog.clone().into_definition();
        definition
            .market_clearing
            .as_mut()
            .expect("a market policy")
            .employers_move_pay = true;
        period.catalog = MaterialCatalog::try_new(definition).expect("the catalog with the switch");
        period
    };
    let (_, steps) = run(switched(), 24);
    let first_cut = steps
        .iter()
        .find(|step| step.cause == PayStepCause::Cut)
        .copied()
        .expect("a workplace cuts with no contract");
    let key = (first_cut.site_id, first_cut.unit_id);
    let contracted = BTreeSet::from([key]);
    let mut period = switched();
    while period.state.period <= first_cut.period {
        let orders = PeriodOrders::none(period.state.period);
        let closed = support::close_under_contracts(&period, &orders, &contracted)
            .expect("the period closes");
        assert!(
            !closed
                .placed
                .pay_steps()
                .iter()
                .any(|step| (step.site_id, step.unit_id) == key && step.cause == PayStepCause::Cut),
            "the contract covers the workplace at the close of {}: no cut",
            period.state.period
        );
        if period.state.period == first_cut.period {
            assert_eq!(
                rates(&closed.transition.state).get(&key),
                Some(&first_cut.old_rate),
                "the rate it cut from without a contract holds under one"
            );
        }
        period = support::next(&period, &closed);
    }
}
