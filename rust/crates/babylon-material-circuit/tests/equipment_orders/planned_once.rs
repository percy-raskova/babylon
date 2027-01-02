//! A machine is ordered at one close and sent in the period after it. Its maker plans it once, as the order waits,
//! and not again as it is sent (D261230-machine-orders-come-evenly).

use super::support::{self, Maker, World};
use babylon_material_circuit::{
    AttendancePlan, CapacityRow, CapacitySupply, CircuitAccounting, EmploymentTerms,
    EquipmentBinding, InstallationPolicy, InstallationTarget, LaborCapacityRow, LaborCoefficient,
    MaterialCatalog, MaterialCircuitState, MemberLaborCapacityRow, ProcessId, ProcessOutput,
    ProductionDemandPolicy, ProductionPlanReceipt, RollingProcessSupply, StaffingMemberId,
};

/// The process with which the first maker makes machines, one a batch.
fn making() -> ProcessId {
    ProcessId::from_bytes([200; 32])
}

/// A buyer short of eight machines, with the cash for them, and a maker with twelve on its shelf that keeps four.
fn world(in_parts: bool) -> (MaterialCatalog, MaterialCircuitState) {
    let mut world = World::new(1_000);
    world.makers = vec![Maker {
        stock: 12,
        price: 20,
        local: false,
    }];
    world.replacement_target = 9;
    world.maximum_purchase = 8;
    let mut definition = world.catalog().into_definition();
    let policy = definition.market_clearing.as_mut().expect("the policy");
    policy.makers_close_the_gap_in_parts = in_parts;
    definition.process_outputs.push(ProcessOutput {
        site_id: support::maker(0),
        process_id: making(),
        good_id: support::machine(),
        unit_id: support::unit(),
        quantity_per_batch: 1,
    });
    definition.labor_coefficients.push(LaborCoefficient {
        process_id: making(),
        unit_id: support::hours(),
        quantity_per_batch: 1,
    });
    let CapacitySupply::Rolling(supply) = &mut definition.capacity_policy else {
        panic!("the world's capacity rolls");
    };
    let RollingProcessSupply::Equipment(equipment) = &mut supply.processes else {
        panic!("the world's capacity is its machines");
    };
    equipment.bindings.push(EquipmentBinding {
        process_id: making(),
        site_id: support::maker(0),
        definition_id: support::definition(),
    });
    equipment.installation_policies.push(InstallationPolicy {
        process_id: making(),
        target: InstallationTarget::FixedUnits(0),
        maximum_started_units_per_period: 1,
        maximum_hours_per_period: 1,
    });
    let mut state = world.state();
    state.capacities.push(CapacityRow {
        site_id: support::maker(0),
        process_id: making(),
        period: 1,
        available_batches: 0,
    });
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the world has money");
    };
    // One person of the world's household works for the maker, and no hour is hired in either period.
    let member = StaffingMemberId::from_bytes([200; 32]);
    let terms = EmploymentTerms {
        member_id: member,
        site_id: support::maker(0),
        ..economy.employment[0]
    };
    economy.employment.push(terms);
    for period in 1..=4 {
        economy.member_labor.push(MemberLaborCapacityRow {
            member_id: member,
            period,
            available_hours: 0,
        });
        state.labor.push(LaborCapacityRow {
            site_id: support::maker(0),
            unit_id: support::hours(),
            period,
            available: 0,
        });
    }
    let recurring = economy.recurring.as_mut().expect("the recurring rows");
    recurring.production.push(ProductionDemandPolicy {
        process_id: making(),
        site_id: support::maker(0),
        output_buffer: 4,
        planned_batches: 0,
    });
    recurring.attendance.push(AttendancePlan {
        site_id: support::maker(0),
        unit_id: support::hours(),
        period: 1,
        planned_hours: 0,
    });
    let catalog = MaterialCatalog::try_new(definition).expect("the catalog with a maker's work");
    (catalog, state)
}

/// The maker's plans at the first two closes.
fn plans(in_parts: bool) -> Vec<ProductionPlanReceipt> {
    let (catalog, mut state) = world(in_parts);
    (0..2)
        .map(|_| {
            let closed = babylon_material_circuit::advance_material_circuit(&catalog, &state)
                .expect("the close");
            state = closed.state;
            closed
                .production_plans
                .into_iter()
                .find(|row| row.process_id == making())
                .expect("the maker's plan")
        })
        .collect()
}

#[test]
fn a_maker_of_machines_plans_an_order_as_it_waits_and_not_as_it_is_sent() {
    let plans = plans(true);
    // Eight wait. The shelf holds eight above the four it keeps, so a quarter of eight less is made.
    assert_eq!(
        (plans[0].dispatched_quantity, plans[0].unshipped_quantity),
        (0, 8)
    );
    assert_eq!(plans[0].planned_batches, 6);
    // They were sent and nothing waits. The shelf is at its four, and one turn of orders above it takes a quarter of
    // eight: planned as sent, the same eight machines would be made again.
    assert_eq!(
        (plans[1].dispatched_quantity, plans[1].unshipped_quantity),
        (8, 0)
    );
    assert_eq!(plans[1].closing_output_stock, 4);
    assert_eq!(plans[1].planned_batches, 2);
}

#[test]
fn a_catalog_that_closes_the_gap_at_once_plans_as_before() {
    let plans = plans(false);
    assert_eq!(
        plans[1].planned_batches, 8,
        "what was sent, to a shelf at its four"
    );
}
