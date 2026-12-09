//! A rate that changes at a period's boundary (PF1): one rate for every row of a workplace's unit from the first
//! hour of the period, read by every rule that reads a rate, and answered with a receipt.

use super::support::{self, Refused};
use babylon_circuit_worlds::{ids, Kind, Place, Workplace};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    CircuitAccounting, LaborCompensation, MaterialCircuitState, OrderReceipt, OrderedCloseError,
    PeriodOrderError, PeriodOrders, RateOrder, RateReceipt, SiteId, UnitId,
};

const FARM_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};

fn rating(period: u64, site_id: SiteId, unit_id: UnitId, dollars: i128) -> PeriodOrders {
    PeriodOrders {
        rates: vec![RateOrder {
            site_id,
            unit_id,
            rate: support::dollars(dollars),
        }],
        ..PeriodOrders::none(period)
    }
}

/// The wage rates of a workplace's unit in a state, one for each of its rows paid a wage.
fn rates_at(state: &MaterialCircuitState, site: SiteId, unit: UnitId) -> Vec<i128> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world holds money");
    };
    economy
        .employment
        .iter()
        .filter(|terms| (terms.site_id, terms.unit_id) == (site, unit))
        .filter_map(|terms| match terms.compensation {
            LaborCompensation::Wage(rate) => Some(rate.micro_units()),
            LaborCompensation::WorkingOwner | LaborCompensation::UnpaidFamily => None,
        })
        .collect()
}

#[test]
fn a_rate_holds_from_the_first_hour_of_the_period() {
    let period = support::opening(&support::fund_world());
    let (site, unit) = (FARM_A.site_id(), ids::hours_unit());
    let before = rates_at(&period.state, site, unit);
    assert!(!before.is_empty(), "the farm pays wages by the hour");
    let old = before[0];
    let closed = support::close(&period, &rating(1, site, unit, 12)).expect("the close");
    let after = rates_at(&closed.transition.state, site, unit);
    assert!(
        after.iter().all(|rate| *rate == 12_000_000),
        "every row of the farm's unit pays the new rate: {after:?}"
    );
    let used = closed
        .transition
        .member_labor_use
        .iter()
        .find(|row| row.member_id == FARM_A.member_id())
        .expect("the farm's own people worked");
    assert!(used.attended_hours > 0, "the farm's people worked");
    assert_eq!(
        used.accrued_wages.micro_units(),
        i128::from(used.available_hours) * 12_000_000,
        "the period's wages accrue at the new rate"
    );
    let rows = u32::try_from(before.len()).expect("a few rows");
    assert_eq!(
        closed.transition.orders,
        vec![OrderReceipt::Rate(RateReceipt {
            period: 1,
            site_id: site,
            unit_id: unit,
            old_rate: Currency::from_micro_units(old),
            new_rate: support::dollars(12),
            rows,
        })]
    );
}

#[test]
fn a_rate_order_names_a_wage_and_a_positive_rate() {
    let period = support::opening(&support::fund_world());
    let (site, unit) = (FARM_A.site_id(), ids::hours_unit());
    let refused = |orders: &PeriodOrders| match support::close(&period, orders) {
        Err(Refused::Close(OrderedCloseError::Order(error))) => Some(error),
        _ => None,
    };
    assert_eq!(
        refused(&rating(1, site, unit, 0)),
        Some(PeriodOrderError::RateNotPositive { site_id: site })
    );
    let other = UnitId::from_bytes([200; 32]);
    assert_eq!(
        refused(&rating(1, site, other, 12)),
        Some(PeriodOrderError::NoWageAt {
            site_id: site,
            unit_id: other
        })
    );
}
