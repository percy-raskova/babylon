//! A harvest from common land (ADR441): who takes it, what it changes in the close and what it leaves alone.

use super::support::{self, Closed, Period, Refused};
use babylon_circuit_worlds::{ids, Good, Kind, Place, Workplace, World};
use babylon_material_circuit::{
    AdjustmentRule, CommonHarvestOrder, CommonHarvestReceipt, FinalDemandPrincipalId,
    HouseholdConsumptionReceipt, OrderReceipt, OrderedCloseError, PeriodOrderError, PeriodOrders,
    WithheldOrder,
};
use std::collections::BTreeMap;

const FARM: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};

/// The hours in every harvest here.
const HOURS: u64 = 520;

/// The farm's people withhold every hour and `quantity` of food comes from common land.
fn orders(period: &Period, quantity: u64) -> PeriodOrders {
    PeriodOrders {
        withheld: vec![WithheldOrder {
            member_id: FARM.member_id(),
            share_bps: 10_000,
        }],
        common_harvests: (quantity > 0)
            .then(|| CommonHarvestOrder {
                location: ids::location().expect("the world's place"),
                good_id: Good::Food.good_id(),
                unit_id: ids::goods_unit(),
                quantity,
                hours: HOURS,
            })
            .into_iter()
            .collect(),
        ..PeriodOrders::none(period.state.period)
    }
}

fn food(closed: &Closed) -> BTreeMap<FinalDemandPrincipalId, HouseholdConsumptionReceipt> {
    closed
        .transition
        .household_consumption
        .iter()
        .filter(|row| row.good_id == Good::Food.good_id())
        .map(|row| (row.principal_id, row.clone()))
        .collect()
}

fn harvest(closed: &Closed) -> Vec<CommonHarvestReceipt> {
    closed
        .transition
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::CommonHarvest(row) => Some(*row),
            _ => None,
        })
        .collect()
}

/// The first opening at which the struck farm leaves somebody short of food, and what that period closes as.
fn hungry() -> (Period, Closed) {
    let world = World {
        rules: vec![AdjustmentRule::SeekingInPlace, AdjustmentRule::RestingPrice],
        ..World::scene()
    };
    let mut period = support::opening(&world);
    for _ in 0..12 {
        let closed = support::close(&period, &orders(&period, 0)).expect("the period closes");
        if food(&closed).values().any(|row| row.unmet_quantity > 0) {
            return (period, closed);
        }
        period = support::next(&period, &closed);
    }
    panic!("nobody went short of the struck farm's food");
}

#[test]
fn a_harvest_feeds_those_who_went_without_and_moves_no_money() {
    let (period, without) = hungry();
    let before = food(&without);
    let missing: u64 = before.values().map(|row| row.unmet_quantity).sum();
    for quantity in [1, missing, missing + 7] {
        let closed = support::close(&period, &orders(&period, quantity)).expect("it closes");
        let took: BTreeMap<_, _> = harvest(&closed)
            .iter()
            .map(|row| (row.household, row.quantity))
            .collect();
        assert_eq!(took.values().sum::<u64>(), quantity, "all of it is taken");
        let hours: u64 = harvest(&closed).iter().map(|row| row.hours).sum();
        assert_eq!(hours, HOURS, "and all the work in it");
        for (household, row) in food(&closed) {
            let had = &before[&household];
            let took = took.get(&household).copied().unwrap_or_default();
            assert_eq!(row.available_quantity, had.available_quantity + took);
            if quantity <= missing {
                assert!(took <= had.unmet_quantity, "only what it was short of");
            } else {
                assert_eq!(row.unmet_quantity, 0, "nobody goes without");
            }
        }
        assert_eq!(
            closed.transition.money_transfers, without.transition.money_transfers,
            "nobody paid and nobody was paid"
        );
    }
}

#[test]
fn a_harvest_of_nothing_or_of_what_nobody_needs_is_refused() {
    let period = support::opening(&World::scene());
    let base = orders(&period, 5);
    let refused = |harvest: CommonHarvestOrder| {
        let orders = PeriodOrders {
            common_harvests: vec![harvest],
            ..PeriodOrders::none(1)
        };
        match support::close(&period, &orders) {
            Err(Refused::Close(OrderedCloseError::Order(error))) => Some(error),
            _ => None,
        }
    };
    let good_id = Good::Food.good_id();
    let grown = base.common_harvests[0];
    let nothing = CommonHarvestOrder {
        quantity: 0,
        ..grown
    };
    let unneeded = CommonHarvestOrder {
        unit_id: ids::hours_unit(),
        ..grown
    };
    for harvest in [nothing, unneeded] {
        assert_eq!(
            refused(harvest),
            Some(PeriodOrderError::NoHarvest { good_id })
        );
    }
}
