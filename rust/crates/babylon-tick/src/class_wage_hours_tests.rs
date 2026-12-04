//! The split of what reached a household by the money that paid for it.

use super::{Orders, WageHours, WageHoursError};
use babylon_material_circuit::{
    FinalDemandPrincipalId, GoodId, LocalRetailFulfillmentReceipt, OrderId, OutboundOrderId,
    SiteId, UnitId,
};
use babylon_recorded_labor::{
    Claim, ClaimError, Handed, LaborBasis, LaborNode, LaborReceiptFamily, Mix, Paid, ReceiptRef,
};

fn home() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([4; 32])
}

fn order() -> OrderId {
    OrderId::from_bytes([5; 32])
}

fn fulfillment() -> LocalRetailFulfillmentReceipt {
    LocalRetailFulfillmentReceipt {
        order_id: order(),
        retailer_site_id: SiteId::from_bytes([1; 32]),
        demand_principal_id: home(),
        good_id: GoodId::from_bytes([2; 32]),
        unit_id: UnitId::from_bytes([3; 32]),
        quantity: 10,
    }
}

/// One hand-over of ten units into the home's stock carrying `carried`: hours or opening units.
fn handed(family: LaborReceiptFamily, carried: u128) -> Handed {
    let row = fulfillment();
    Handed {
        receipt: ReceiptRef::new(family, 0),
        from: LaborNode::site(row.retailer_site_id, row.good_id, row.unit_id),
        to: LaborNode::household(home(), row.good_id, row.unit_id),
        quantity: 10,
        basis: LaborBasis {
            recorded_micro_hours: carried,
            unknown_opening: true,
        },
    }
}

/// The order paid three parts by wages, one by profit and one by money held at the opening.
fn paid() -> Paid {
    let mut mix = Mix::of(Claim::Work, 300);
    mix.add(Mix::of(Claim::Owning, 100)).expect("adds");
    mix.add(Mix::of(Claim::NotRecorded, 100)).expect("adds");
    Paid::from([(OutboundOrderId::LocalFinalDemand(order()), mix)])
}

fn read(hours: &[Handed], units: &[Handed]) -> Result<WageHours, WageHoursError> {
    let fulfillments = [fulfillment()];
    let orders = Orders {
        fulfillments: &fulfillments,
        services: &[],
    };
    let mut read = super::by_household(orders, &paid(), hours, units)?;
    Ok(read.remove(&home()).unwrap_or_default())
}

#[test]
fn what_reached_a_household_is_split_by_the_money_that_paid_for_it() {
    let family = LaborReceiptFamily::LocalFulfillments;
    assert_eq!(
        read(&[handed(family, 5_000_000)], &[handed(family, 2_000_000)]),
        Ok(WageHours {
            commanded: 3_000_000,
            unknown: 1_000_000,
            // Three fifths by wages and one fifth by money of no recorded kind.
            unmeasured_units: 1_600_000,
        }),
        "the hours through wages, the hours of unknown kind, and the opening units either paid for"
    );
}

#[test]
fn a_move_into_no_household_brings_no_one_hours() {
    let family = LaborReceiptFamily::LocalFulfillments;
    let mut to_site = handed(family, 5_000_000);
    to_site.to = to_site.from;
    assert_eq!(read(&[to_site], &[to_site]), Ok(WageHours::default()));
}

#[test]
fn the_two_runs_must_hand_over_the_same_moves() {
    let family = LaborReceiptFamily::LocalFulfillments;
    let mut other = handed(family, 0);
    other.quantity = 9;
    assert_eq!(
        read(&[handed(family, 1)], &[other]),
        Err(WageHoursError::RunsDiffer)
    );
    assert_eq!(
        read(&[handed(family, 1)], &[]),
        Err(WageHoursError::RunsDiffer)
    );
}

#[test]
fn a_move_to_a_household_by_no_order_or_no_payment_refuses() {
    let transfer = handed(LaborReceiptFamily::LocalTransfers, 1);
    assert_eq!(
        read(&[transfer], &[transfer]),
        Err(WageHoursError::Unordered)
    );
    let fulfillments = [LocalRetailFulfillmentReceipt {
        order_id: OrderId::from_bytes([6; 32]),
        ..fulfillment()
    }];
    let orders = Orders {
        fulfillments: &fulfillments,
        services: &[],
    };
    let moved = handed(LaborReceiptFamily::LocalFulfillments, 1);
    assert_eq!(
        super::by_household(orders, &paid(), &[moved], &[moved]),
        Err(WageHoursError::Claim(ClaimError::Unpaid)),
        "hours with no money that paid for them refuse"
    );
}
