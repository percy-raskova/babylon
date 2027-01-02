//! The causes of a close are read from its receipts: only a workplace something acted on has a row.

use super::{
    ProductionHiringCut, ProductionHiringLimit, ProductionInputShort, ProductionPlanFall,
    ProductionRestartCause, ProductionRestartOutcome, ProductionServiceFall, ProductionStopCause,
    ProductionWentWithout, ProductionWorkplaceCause,
};
use crate::michigan_economy;
use crate::test_support;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AdjustmentReceipt, FinalDemandPrincipalId, GoodId, HiringBoundReceipt, HiringLimit, InputStop,
    OrderId, ProcessId, ProcurementReceipt, ProductionPlanReceipt, ProductionReceipt,
    RestartReceipt, RestartTest, ServiceMarketReceipt, ServicePriceDecision, SiteId,
    StaffingMemberBinding, StaffingMemberId, StaffingMemberReceipt, StaffingPoolId, StopHold,
    StopReceipt, UnitId, WentWithoutReceipt,
};
use babylon_tick::material_world::MaterialTickReceipts;

fn site(byte: u8) -> SiteId {
    SiteId::from_bytes([byte; 32])
}

fn hex(site: SiteId) -> String {
    michigan_economy::digest_hex(&site.as_bytes())
}

fn stop(site: SiteId, could_not_pay: bool, hold: StopHold) -> AdjustmentReceipt {
    AdjustmentReceipt::Stop(StopReceipt {
        period: 3,
        site_id: site,
        could_not_pay,
        hold,
        limit: None,
    })
}

#[test]
fn a_close_where_nothing_acted_has_no_causes() {
    let mut receipts = test_support::material_receipts(3);
    receipts.adjustments = vec![
        stop(site(1), false, StopHold::Free),
        AdjustmentReceipt::Restart(RestartReceipt {
            period: 3,
            site_id: site(2),
            test: RestartTest::NotTested,
            inputs_short: false,
            owner: None,
            money: Currency::from_micro_units(0),
            batch_cost: Currency::from_micro_units(0),
            turned: 0,
        }),
        AdjustmentReceipt::HiringBound(HiringBoundReceipt {
            period: 4,
            site_id: site(3),
            unit_id: UnitId::from_bytes([9; 32]),
            asked_hours: 80,
            bound_hours: 80,
            limit: HiringLimit::None,
        }),
    ];
    assert_eq!(
        super::project(&receipts, |_, _| None, |_| None, |_, _, _| None),
        Vec::new()
    );
}

/// A close where a stop held one workplace, the restart failed a quiet one, a bound cut a third's hiring, a
/// buyer could not get its parts in full and the held workplace's plan fell.
fn receipts_where_rules_acted(
    (held, quiet, bound, buyer): (SiteId, SiteId, SiteId, SiteId),
    (good, unit, process): (GoodId, UnitId, ProcessId),
) -> MaterialTickReceipts {
    let mut receipts = test_support::material_receipts(3);
    receipts.adjustments = vec![
        stop(held, true, StopHold::Held),
        AdjustmentReceipt::Restart(RestartReceipt {
            period: 3,
            site_id: quiet,
            test: RestartTest::Failed,
            inputs_short: true,
            owner: None,
            money: Currency::from_micro_units(0),
            batch_cost: Currency::from_micro_units(5),
            turned: 12,
        }),
        AdjustmentReceipt::HiringBound(HiringBoundReceipt {
            period: 4,
            site_id: bound,
            unit_id: unit,
            asked_hours: 80,
            bound_hours: 40,
            limit: HiringLimit::Inputs,
        }),
    ];
    receipts.procurement = vec![ProcurementReceipt {
        period: 3,
        order_id: OrderId::from_bytes([5; 32]),
        buyer_site_id: buyer,
        supplier_site_id: held,
        good_id: good,
        unit_id: unit,
        on_hand: 1,
        outstanding_inbound: 0,
        target_stock: 10,
        desired_quantity: 9,
        admitted_quantity: 4,
        unit_price: Currency::from_micro_units(1),
    }];
    receipts.production = vec![ProductionReceipt {
        process_id: process,
        site_id: held,
        planned_batches: 6,
        produced_batches: 6,
    }];
    receipts.production_plans = vec![ProductionPlanReceipt {
        period: 3,
        next_period: 4,
        process_id: process,
        site_id: held,
        dispatched_quantity: 30,
        unshipped_quantity: 0,
        closing_output_stock: 50,
        output_buffer: 20,
        planned_batches: 2,
    }];
    receipts
}

#[test]
fn each_rule_that_acted_and_each_short_input_and_falling_plan_is_read_by_workplace() {
    let (held, quiet, bound, buyer) = (site(4), site(2), site(3), site(1));
    let (good, unit) = (GoodId::from_bytes([7; 32]), UnitId::from_bytes([8; 32]));
    let process = ProcessId::from_bytes([6; 32]);
    let receipts = receipts_where_rules_acted((held, quiet, bound, buyer), (good, unit, process));
    let causes = super::project(
        &receipts,
        |g, u| (g == good && u == unit).then(|| ("parts".to_owned(), "crates".to_owned())),
        |_| None,
        |_, _, _| None,
    );
    assert_eq!(
        causes,
        vec![
            ProductionWorkplaceCause {
                site_id: hex(buyer),
                inputs_short: vec![ProductionInputShort {
                    good_id: michigan_economy::digest_hex(&good.as_bytes()),
                    unit_id: michigan_economy::digest_hex(&unit.as_bytes()),
                    good: "parts".to_owned(),
                    unit: "crates".to_owned(),
                    supplier_site_id: hex(held),
                    on_hand: 1,
                    wanted: 9,
                    had: 4,
                }],
                ..ProductionWorkplaceCause::default()
            },
            ProductionWorkplaceCause {
                site_id: hex(quiet),
                restart: Some(ProductionRestartCause {
                    outcome: ProductionRestartOutcome::Failed,
                    inputs_short: true,
                    turned: 12,
                    owner_money_micro_units: 0,
                }),
                ..ProductionWorkplaceCause::default()
            },
            ProductionWorkplaceCause {
                site_id: hex(bound),
                hiring_cuts: vec![ProductionHiringCut {
                    unit_id: michigan_economy::digest_hex(&unit.as_bytes()),
                    asked_hours: 80,
                    bound_hours: 40,
                    limit: ProductionHiringLimit::Inputs,
                }],
                ..ProductionWorkplaceCause::default()
            },
            ProductionWorkplaceCause {
                site_id: hex(held),
                stop: Some(ProductionStopCause {
                    could_not_pay: true,
                    held: true,
                    limit: None,
                }),
                plans_fell: vec![ProductionPlanFall {
                    process_id: michigan_economy::digest_hex(&process.as_bytes()),
                    produced_batches: 6,
                    planned_batches: 2,
                    sold: 30,
                    unshipped: 0,
                    closing_stock: 50,
                    buffer: 20,
                }],
                ..ProductionWorkplaceCause::default()
            },
        ]
    );
}

#[test]
fn an_empty_record_leaves_the_causes_out_and_reads_back() {
    let cause = ProductionWorkplaceCause {
        site_id: hex(site(1)),
        ..ProductionWorkplaceCause::default()
    };
    let text = serde_json::to_string(&cause).expect("a cause serializes");
    assert_eq!(text, format!("{{\"site_id\":\"{}\"}}", hex(site(1))));
    assert_eq!(
        serde_json::from_str::<ProductionWorkplaceCause>(&text).expect("it reads back"),
        cause
    );
}

/// A clinic that wanted 100 batches of 2 bundles each and held 80 bundles made 70: 30 of them without, and 30 more
/// left undone. An office that nothing stops made all it wanted.
#[test]
fn a_workplace_says_what_it_worked_without_and_what_it_left_undone() {
    let (clinic, office) = (site(1), site(2));
    let (good, unit) = (GoodId::from_bytes([7; 32]), UnitId::from_bytes([8; 32]));
    let process = |site: SiteId| ProcessId::from_bytes(site.as_bytes());
    let mut receipts = test_support::material_receipts(3);
    receipts.production = [(clinic, 70), (office, 100)]
        .map(|(site_id, made)| ProductionReceipt {
            process_id: process(site_id),
            site_id,
            planned_batches: made,
            produced_batches: made,
        })
        .to_vec();
    receipts.adjustments = [(clinic, 60), (office, 120)]
        .map(|(site_id, units)| {
            AdjustmentReceipt::WentWithout(WentWithoutReceipt {
                period: 3,
                process_id: process(site_id),
                site_id,
                good_id: good,
                unit_id: unit,
                units,
            })
        })
        .to_vec();
    let causes = super::project(
        &receipts,
        |_, _| Some(("consumer goods".to_owned(), "bundles".to_owned())),
        |_| None,
        |at, _, _| {
            let stops = if at == process(clinic) {
                InputStop::Half
            } else {
                InputStop::None
            };
            Some((2, stops))
        },
    );
    let row = |site: SiteId, needed, had, made, left_out| ProductionWorkplaceCause {
        site_id: hex(site),
        went_without: vec![ProductionWentWithout {
            process_id: hex(site),
            good_id: michigan_economy::digest_hex(&good.as_bytes()),
            unit_id: michigan_economy::digest_hex(&unit.as_bytes()),
            good: "consumer goods".to_owned(),
            unit: "bundles".to_owned(),
            needed,
            had,
            made,
            left_out,
        }],
        ..ProductionWorkplaceCause::default()
    };
    assert_eq!(
        causes,
        vec![row(clinic, 140, 80, 70, 30), row(office, 200, 80, 100, 0)]
    );
}

fn staffed(site: SiteId, employed: u64, kept: u64) -> StaffingMemberReceipt {
    StaffingMemberReceipt {
        period: 3,
        pool_id: StaffingPoolId::from_bytes([5; 32]),
        site_id: site,
        unit_id: UnitId::from_bytes([3; 32]),
        member: StaffingMemberBinding::from_living_force(
            StaffingMemberId::from_bytes([6; 32]),
            FinalDemandPrincipalId::from_bytes([8; 32]),
            "county:26163".parse().expect("a county"),
            employed,
        ),
        hours_per_person: 40,
        opening_employed: employed,
        opening_reserve: 0,
        hires: 0,
        separations: employed - kept,
        closing_employed: kept,
        closing_reserve: employed - kept,
        next_opening_hours: 0,
    }
}

fn service(site: SiteId, performed: u64, requested: u64) -> ServiceMarketReceipt {
    let money = Currency::from_micro_units(2);
    ServiceMarketReceipt {
        period: 3,
        next_period: 4,
        process_id: ProcessId::from_bytes([1; 32]),
        site_id: site,
        good_id: GoodId::from_bytes([7; 32]),
        unit_id: UnitId::from_bytes([8; 32]),
        requested_quantity: requested,
        admitted_quantity: performed,
        performed_quantity: performed,
        available_capacity: 9,
        direct_cost: money,
        old_price: money,
        next_price: money,
        reason: ServicePriceDecision::Hold,
        planned_quantity: requested,
    }
}

#[test]
fn a_service_where_people_were_let_go_and_a_plan_of_nothing_where_people_work_are_read() {
    let (shed, kept, idle_staffed, idle_empty) = (site(1), site(2), site(3), site(4));
    let mut receipts = test_support::material_receipts(3);
    receipts.service_markets = vec![
        service(shed, 3, 3),
        service(kept, 5, 5),
        service(idle_staffed, 0, 0),
        service(idle_empty, 0, 0),
    ];
    receipts.staffing_members = vec![
        staffed(shed, 10, 4),
        staffed(kept, 10, 10),
        staffed(idle_staffed, 10, 10),
    ];
    let causes = super::project(
        &receipts,
        |_, _| Some(("care".to_owned(), "days".to_owned())),
        |_| Some((30, 2)),
        |_, _, _| None,
    );
    // 10 people at 40 hours offer 400 hours: 13 batches of 30 hours, 2 days a batch.
    let fall = |made, asked| ProductionServiceFall {
        process_id: michigan_economy::digest_hex(&ProcessId::from_bytes([1; 32]).as_bytes()),
        good: "care".to_owned(),
        unit: "days".to_owned(),
        could: Some(26),
        made,
        planned: asked,
        asked,
    };
    assert_eq!(
        causes,
        vec![
            ProductionWorkplaceCause {
                site_id: hex(shed),
                services_fell: vec![fall(3, 3)],
                ..ProductionWorkplaceCause::default()
            },
            ProductionWorkplaceCause {
                site_id: hex(idle_staffed),
                services_fell: vec![fall(0, 0)],
                ..ProductionWorkplaceCause::default()
            },
        ]
    );
}
