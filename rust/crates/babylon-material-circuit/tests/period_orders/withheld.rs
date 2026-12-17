//! Hours withheld (PF2): off the clock, unpaid and making nothing, with the people still on the rolls; the stop
//! rule, the resting price and the restart leave a struck workplace alone; output, shortage and prices follow in the
//! circuit.

use super::support::{self, Closed, Period, Refused};
use babylon_circuit_worlds::{Household, Kind, Place, Scale, Workplace, World};
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, AdjustmentRule, CircuitAccounting, FinalDemandPrincipalId,
    LaborCompensation, MaterialCircuitState, MemberLaborUseReceipt, OrderReceipt,
    OrderedCloseError, PeriodOrderError, PeriodOrders, SiteId, StaffingMemberId, StopHold,
    StopReceipt, WithheldOrder, WithheldReceipt,
};

const FARM_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Farm,
};
const CLINIC_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Clinic,
};
const UTILITY_A: Workplace = Workplace {
    place: Place::A,
    kind: Kind::Utility,
};

fn workers(workplace: Workplace) -> FinalDemandPrincipalId {
    Household::Workers(workplace).principal()
}

/// The orders of `period` withholding `share_bps` of each workplace's own member.
fn striking(period: u64, struck: &[(Workplace, u16)]) -> PeriodOrders {
    let mut withheld: Vec<WithheldOrder> = struck
        .iter()
        .map(|(workplace, share_bps)| WithheldOrder {
            member_id: workplace.member_id(),
            share_bps: *share_bps,
        })
        .collect();
    withheld.sort_by_key(|row| row.member_id);
    PeriodOrders {
        withheld,
        ..PeriodOrders::none(period)
    }
}

/// The member's labor row of the state's period: its hours on the rolls.
fn rolls(state: &MaterialCircuitState, member: StaffingMemberId) -> u64 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world holds money");
    };
    economy
        .member_labor
        .iter()
        .find(|row| row.member_id == member && row.period == state.period)
        .expect("the member has a labor row of the period")
        .available_hours
}

fn member_use(closed: &Closed, member: StaffingMemberId) -> &MemberLaborUseReceipt {
    closed
        .transition
        .member_labor_use
        .iter()
        .find(|row| row.member_id == member)
        .expect("the member's use of the period")
}

fn produced(closed: &Closed, site: SiteId) -> u64 {
    closed
        .transition
        .production
        .iter()
        .filter(|row| row.site_id == site)
        .map(|row| row.produced_batches)
        .sum()
}

fn stop_of(closed: &Closed, site: SiteId) -> StopReceipt {
    closed
        .transition
        .adjustments
        .iter()
        .find_map(|row| match row {
            AdjustmentReceipt::Stop(stop) if stop.site_id == site => Some(*stop),
            _ => None,
        })
        .expect("the stop rule tested the workplace")
}

fn refused(period: &Period, orders: &PeriodOrders) -> Option<PeriodOrderError> {
    match support::close(period, orders) {
        Err(Refused::Close(OrderedCloseError::Order(error))) => Some(error),
        _ => None,
    }
}

#[test]
fn withheld_hours_are_not_on_the_clock_not_paid_and_make_nothing() {
    let period = support::opening(&support::fund_world());
    let member = FARM_A.member_id();
    let on_rolls = rolls(&period.state, member);
    assert!(on_rolls > 0, "farm A's people have hours on the rolls");
    let closed = support::close(&period, &striking(1, &[(FARM_A, 10_000)])).expect("the close");
    let used = member_use(&closed, member);
    assert_eq!(
        (
            used.available_hours,
            used.planned_hours,
            used.unplanned_hours,
            used.attended_hours,
            used.unattended_hours,
            used.accrued_wages.micro_units(),
        ),
        (0, 0, 0, 0, 0, 0)
    );
    let site = FARM_A.site_id();
    assert!(closed
        .transition
        .labor_use
        .iter()
        .filter(|row| row.site_id == site)
        .all(|row| row.available_hours == 0));
    assert!(closed
        .transition
        .wage_accruals
        .iter()
        .all(|row| row.payee != AccountId::Household(workers(FARM_A))));
    assert_eq!(produced(&closed, site), 0);
    assert_eq!(
        closed.transition.orders,
        vec![OrderReceipt::Withheld(WithheldReceipt {
            period: 1,
            member_id: member,
            site_id: site,
            payee: workers(FARM_A),
            rolls_hours: on_rolls,
            withheld_hours: on_rolls,
        })]
    );
}

#[test]
fn the_people_stay_on_the_rolls() {
    let period = support::opening(&support::fund_world());
    let member = FARM_A.member_id();
    let on_rolls = rolls(&period.state, member);
    let closed = support::close(&period, &striking(1, &[(FARM_A, 10_000)])).expect("the close");
    let next = support::next(&period, &closed);
    assert_eq!(next.state.period, 2);
    assert_eq!(rolls(&next.state, member), on_rolls);
    let unstruck = support::close(&next, &PeriodOrders::none(2)).expect("period 2 without orders");
    assert!(member_use(&unstruck, member).attended_hours > 0);
    let again = support::close(&next, &striking(2, &[(FARM_A, 10_000)])).expect("period 2 struck");
    assert!(matches!(
        again.transition.orders.as_slice(),
        [OrderReceipt::Withheld(WithheldReceipt { rolls_hours, withheld_hours, .. })]
            if *rolls_hours == on_rolls && *withheld_hours == on_rolls
    ));
}

#[test]
fn a_partly_struck_workplace_pays_the_rest() {
    let period = support::opening(&support::fund_world());
    let (utility, farm) = (UTILITY_A.member_id(), FARM_A.member_id());
    let (utility_rolls, farm_rolls) = (rolls(&period.state, utility), rolls(&period.state, farm));
    let closed = support::close(
        &period,
        &striking(1, &[(UTILITY_A, 5_000), (FARM_A, 2_500)]),
    )
    .expect("the close");
    let half = utility_rolls / 2;
    let quarter = farm_rolls / 4;
    assert_eq!(
        member_use(&closed, utility).available_hours,
        utility_rolls - half
    );
    assert_eq!(
        member_use(&closed, farm).available_hours,
        farm_rolls - quarter
    );
    let receipts: Vec<(StaffingMemberId, u64, u64)> = closed
        .transition
        .orders
        .iter()
        .filter_map(|row| match row {
            OrderReceipt::Withheld(w) => Some((w.member_id, w.rolls_hours, w.withheld_hours)),
            _ => None,
        })
        .collect();
    let mut expected = vec![(utility, utility_rolls, half), (farm, farm_rolls, quarter)];
    expected.sort_by_key(|row| row.0);
    assert_eq!(receipts, expected);
}

#[test]
fn a_withheld_order_names_a_waged_member_and_a_share() {
    let period = support::opening(&support::fund_world());
    let member = FARM_A.member_id();
    let unknown = StaffingMemberId::from_bytes([99; 32]);
    let order = |member_id, share_bps| PeriodOrders {
        withheld: vec![WithheldOrder {
            member_id,
            share_bps,
        }],
        ..PeriodOrders::none(1)
    };
    assert_eq!(
        refused(&period, &order(unknown, 10_000)),
        Some(PeriodOrderError::UnknownMember(unknown))
    );
    for share_bps in [0, 10_001] {
        assert_eq!(
            refused(&period, &order(member, share_bps)),
            Some(PeriodOrderError::ShareOutOfRange {
                member_id: member,
                share_bps,
            })
        );
    }
    let mut owned = period;
    let CircuitAccounting::Monetary(economy) = &mut owned.state.accounting else {
        panic!("the world holds money");
    };
    economy
        .employment
        .iter_mut()
        .find(|row| row.member_id == member)
        .expect("farm A's own terms")
        .compensation = LaborCompensation::WorkingOwner;
    assert_eq!(
        refused(&owned, &order(member, 10_000)),
        Some(PeriodOrderError::NotAWage { member_id: member })
    );
}

#[test]
fn a_struck_workplace_is_not_tested_for_a_restart_and_its_quiet_count_stays() {
    let world = World {
        rules: World::switches_at(Scale::Small).to_vec(),
        ..World::scene()
    };
    let mut period = support::opening(&world);
    let site = CLINIC_A.site_id();
    let mut rolls_by_period = Vec::new();
    for n in 1..=5 {
        let closed = support::close(&period, &striking(n, &[(CLINIC_A, 10_000)]))
            .unwrap_or_else(|error| panic!("period {n}: {error:?}"));
        let withheld: u64 = closed
            .transition
            .orders
            .iter()
            .filter_map(|row| match row {
                OrderReceipt::Withheld(w) => Some(w.withheld_hours),
                _ => None,
            })
            .sum();
        rolls_by_period.push(withheld);
        let row = closed
            .placed
            .standing
            .rows()
            .iter()
            .find(|row| row.site_id == site)
            .copied()
            .unwrap_or_else(|| panic!("period {n}: clinic A's standing"));
        if withheld > 0 {
            // Hours withheld: neither quiet nor busy, never tested, and the stop rule leaves it free.
            assert_eq!(
                (row.periods_since_work, row.quiet_periods),
                (0, 0),
                "period {n}"
            );
            assert!(
                !closed.transition.adjustments.iter().any(|receipt| matches!(
                    receipt,
                    AdjustmentReceipt::Restart(restart) if restart.site_id == site
                ))
            );
            assert_eq!(
                stop_of(&closed, site),
                StopReceipt {
                    period: n,
                    site_id: site,
                    could_not_pay: false,
                    hold: StopHold::Free,
                    limit: None,
                },
                "period {n}"
            );
        }
        period = support::next(&period, &closed);
    }
    // Review Focus 2 of the plan, pinned: ordinary staffing still separates the strikers, as it separates anyone
    // whose workplace plans fewer hours. The order withholds every hour that is left on the rolls.
    assert_eq!(rolls_by_period, vec![40, 40, 20, 0, 0]);
}

#[test]
fn output_shortage_and_prices_follow_in_the_circuit() {
    let world = World {
        rules: vec![AdjustmentRule::SeekingInPlace, AdjustmentRule::RestingPrice],
        ..World::scene()
    };
    let mut period = support::opening(&world);
    let (farm, shop) = (
        FARM_A.site_id(),
        Workplace {
            place: Place::A,
            kind: Kind::Shop,
        }
        .site_id(),
    );
    let mut short = false;
    for n in 1..=6 {
        let closed = support::close(&period, &striking(n, &[(FARM_A, 10_000)]))
            .unwrap_or_else(|error| panic!("period {n}: {error:?}"));
        assert_eq!(produced(&closed, farm), 0, "period {n}");
        short |= closed
            .transition
            .household_consumption
            .iter()
            .any(|row| row.unmet_quantity > 0);
        assert!(!closed.transition.adjustments.iter().any(|receipt| matches!(
            receipt,
            AdjustmentReceipt::RestingPrice(rest) if rest.site_id == farm || rest.site_id == shop
        )));
        period = support::next(&period, &closed);
    }
    assert!(
        short,
        "a household goes short of what the struck farm makes"
    );
}
