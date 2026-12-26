use super::WorkplaceChanges;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::geography::CountyGeoid;
use babylon_material_circuit::{
    FinalDemandPrincipalId, InvestmentReceipt, OrderId, ProcessId, SiteId, StaffingMemberBinding,
    StaffingMemberId, StaffingMemberReceipt, StaffingPoolId, UnitId,
};
use babylon_practice_contract::{EventActor, EventError, EventKind, EventLog, EventTarget};
use std::collections::BTreeSet;

const OWNER: EventActor = EventActor::Organization(41);

fn place(site: u8) -> (SiteId, UnitId) {
    (SiteId::from_bytes([site; 32]), UnitId::from_bytes([9; 32]))
}

/// One household's staffing at `site`: how many of its ten persons worked there as the period opened, and how
/// many as the next opens.
fn row(site: u8, household: u8, opening: u64, closing: u64) -> StaffingMemberReceipt {
    let (site_id, unit_id) = place(site);
    let pool_id = StaffingPoolId::from_bytes([site; 32]);
    StaffingMemberReceipt {
        period: 3,
        pool_id,
        site_id,
        unit_id,
        member: StaffingMemberBinding::try_new(
            StaffingMemberId::from_bytes([household; 32]),
            FinalDemandPrincipalId::from_bytes([household; 32]),
            EconomicLocation::domestic_county(
                CountyGeoid::try_from("26163").expect("Wayne County"),
            )
            .expect("a county of the country"),
            10,
        )
        .expect("a household of ten"),
        hours_per_person: 40,
        opening_employed: opening,
        opening_reserve: 10 - opening,
        hires: closing.saturating_sub(opening),
        separations: opening.saturating_sub(closing),
        closing_employed: closing,
        closing_reserve: 10 - closing,
        next_opening_hours: closing * 40,
    }
}

#[test]
fn a_workplace_closes_when_the_last_of_its_people_go_and_not_before() {
    let members = [
        row(1, 1, 4, 0),
        row(1, 2, 3, 0),
        row(2, 1, 4, 0),
        row(2, 2, 3, 1),
        row(3, 1, 0, 0),
        row(4, 1, 0, 5),
    ];
    assert_eq!(
        super::closed(&members).expect("few persons"),
        [(place(1), 7)].into(),
        "one with somebody left still runs, and one that was already empty closed before"
    );
}

#[test]
fn what_the_owners_of_the_county_s_workplaces_decide_is_an_act_and_no_other_is() {
    let changes = WorkplaceChanges {
        closed: [(place(1), 7), (place(5), 90)].into(),
        reopened: [(place(2).0, 1_250_000), (place(6).0, 1)].into(),
        bought: [(place(2).0, (4, 9_000_000)), (place(5).0, (1, 1))].into(),
        mechanized: [place(3).0, place(6).0].into(),
    };
    let county = BTreeSet::from([place(1), place(2), place(3)]);
    let events = changes
        .events(&county, |_| Ok(OWNER), 3, 8)
        .expect("four acts");
    assert_eq!(
        events
            .iter()
            .map(|event| (
                event.ordinal,
                event.writes[0].as_str(),
                event.cost.money_micros
            ))
            .collect::<Vec<_>>(),
        vec![
            (8, "business/closed-workplace/7", 0),
            (9, "business/reopened-workplace", 1_250_000),
            (10, "business/bought-machines/4", 9_000_000),
            (11, "business/mechanized", 0),
        ]
    );
    let mut log = EventLog::new();
    for (event, site) in events.into_iter().zip([1, 2, 2, 3]) {
        assert_eq!(event.kind, EventKind::Act);
        assert_eq!(event.actor, Some(OWNER));
        assert_eq!(
            event.target,
            Some(EventTarget::Workplace {
                site_id: [site; 32],
                unit_id: [9; 32]
            })
        );
        log.append(event).expect("a lawful act");
    }
    assert_eq!(
        changes.events(&county, |_| Err(EventError::InputMismatch), 3, 8),
        Err(EventError::InputMismatch),
        "nobody closes a workplace unnamed"
    );
}

#[test]
fn a_workplace_s_machines_are_one_order_and_nothing_bought_is_no_act() {
    let order = |site: u8, admitted_units, dollars: i128| InvestmentReceipt {
        period: 3,
        order_id: OrderId::from_bytes([site; 32]),
        process_id: ProcessId::from_bytes([site; 32]),
        site_id: place(site).0,
        supplier_site_id: place(9).0,
        installed_units: 1,
        pending_units: 0,
        on_hand_units: 0,
        outstanding_inbound_units: 0,
        captured_plan_batches: 1,
        accepted_output_orders: 0,
        output_stock: 0,
        output_buffer: 0,
        replacement_requested_units: 5,
        expansion_requested_units: 0,
        admitted_units,
        unit_price: Currency::from_micro_units(dollars * 1_000_000),
        free_cash: Currency::from_micro_units(0),
        earnings_budget: Currency::from_micro_units(0),
    };
    assert_eq!(
        super::bought(&[order(1, 2, 10), order(1, 1, 7), order(2, 0, 10)]).expect("small orders"),
        [(place(1).0, (3, 27_000_000))].into()
    );
}

#[test]
fn an_act_keeps_a_workplace_s_money_to_its_first_unit() {
    let second = (place(1).0, UnitId::from_bytes([10; 32]));
    let changes = WorkplaceChanges {
        bought: [(place(1).0, (2, 5))].into(),
        ..WorkplaceChanges::default()
    };
    let events = changes
        .events(&BTreeSet::from([place(1), second]), |_| Ok(OWNER), 3, 0)
        .expect("one act");
    assert_eq!(events.len(), 1);
}
