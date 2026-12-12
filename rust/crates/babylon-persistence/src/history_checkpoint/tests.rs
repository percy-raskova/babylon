use super::{HistoryCheckpoint, HistoryCheckpointError, DOMAIN, MAX_HISTORY_CHECKPOINT_BYTES};
use crate::production_projection::history::{Delivery, FinalOrder, FinalTotals, OrderHistory};
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    FinalDemandOrder, FinalDemandPrincipalId, GoodId, OrderId, RouteId, SiteId, UnitId,
};
use std::collections::BTreeSet;

const FOUNDATION: [u8; 32] = [7; 32];

fn delivery(seed: u8) -> Delivery {
    Delivery {
        route: RouteId::from_bytes([seed; 32]),
        supplier: SiteId::from_bytes([seed.wrapping_add(1); 32]),
        buyer: SiteId::from_bytes([seed.wrapping_add(2); 32]),
        good: GoodId::from_bytes([seed.wrapping_add(3); 32]),
        unit: UnitId::from_bytes([seed.wrapping_add(4); 32]),
        ordered: 10 + u64::from(seed),
        shipped: 9,
        delivered: 8,
        lost: 1,
        realized: 7,
    }
}

fn final_order(seed: u8, expired: u64) -> FinalOrder {
    FinalOrder {
        order: FinalDemandOrder {
            order_id: OrderId::from_bytes([seed; 32]),
            retailer_site_id: SiteId::from_bytes([seed.wrapping_add(1); 32]),
            demand_principal_id: FinalDemandPrincipalId::from_bytes([seed.wrapping_add(2); 32]),
            good_id: GoodId::from_bytes([seed.wrapping_add(3); 32]),
            unit_id: UnitId::from_bytes([seed.wrapping_add(4); 32]),
            ordered: 5,
            fulfilled: 3,
        },
        expired,
    }
}

fn history() -> OrderHistory {
    let mut orders = OrderHistory::default();
    for seed in [3_u8, 1, 2] {
        orders
            .deliveries
            .insert(OrderId::from_bytes([seed; 32]), delivery(seed));
        orders
            .final_orders
            .insert(OrderId::from_bytes([seed; 32]), final_order(seed, 2));
    }
    for seed in [40_u8, 20] {
        let row = delivery(seed);
        orders.retired_deliveries.insert(
            (row.route, row.supplier, row.buyer, row.good, row.unit),
            row,
        );
    }
    orders.retired_final.insert(
        (
            FinalDemandPrincipalId::from_bytes([9; 32]),
            GoodId::from_bytes([8; 32]),
            UnitId::from_bytes([6; 32]),
        ),
        FinalTotals {
            ordered: 12,
            fulfilled: 10,
            expired: 2,
            count: 3,
            retailers: BTreeSet::from([SiteId::from_bytes([5; 32]), SiteId::from_bytes([4; 32])]),
        },
    );
    orders
}

fn checkpoint() -> HistoryCheckpoint {
    HistoryCheckpoint {
        resolve_tick: 4,
        foundation_digest: FOUNDATION,
        lookup_chain: [2; 32],
        previous_lookup_chain: [1; 32],
        orders: history(),
    }
}

fn encoded() -> Vec<u8> {
    checkpoint()
        .encode()
        .expect("the fixture history fits the bound")
}

/// Offset of the first delivery row's order identity, after the header and its count.
const FIRST_DELIVERY: usize = DOMAIN.len() + 8 + 3 * 32 + 8;

#[test]
fn a_checkpoint_round_trips_to_the_same_canonical_bytes() {
    let bytes = encoded();
    let decoded = HistoryCheckpoint::decode(&bytes, 4, FOUNDATION)
        .expect("the canonical bytes decode for their own period and foundation");
    assert_eq!(decoded.lookup_chain, [2; 32]);
    assert_eq!(decoded.previous_lookup_chain, [1; 32]);
    assert_eq!(decoded.orders.deliveries.len(), 3);
    assert_eq!(decoded.orders.retired_deliveries.len(), 2);
    assert_eq!(
        decoded
            .encode()
            .expect("a decoded checkpoint encodes again"),
        bytes,
        "decode then encode must reproduce the stored bytes exactly"
    );
    assert_eq!(super::digest(&bytes), content_digest::sha256_of(&bytes));
}

#[test]
fn the_canonical_bytes_follow_key_order_not_insertion_order() {
    let mut reordered = OrderHistory::default();
    for seed in [1_u8, 2, 3] {
        reordered
            .deliveries
            .insert(OrderId::from_bytes([seed; 32]), delivery(seed));
        reordered
            .final_orders
            .insert(OrderId::from_bytes([seed; 32]), final_order(seed, 2));
    }
    reordered.retired_deliveries = history().retired_deliveries;
    reordered.retired_final = history().retired_final;
    let bytes = HistoryCheckpoint {
        orders: reordered,
        ..checkpoint()
    }
    .encode()
    .expect("the fixture history fits the bound");
    assert_eq!(bytes, encoded(), "equal histories have equal bytes");
}

#[test]
fn another_period_foundation_or_domain_is_refused() {
    let bytes = encoded();
    assert_eq!(
        HistoryCheckpoint::decode(&bytes, 5, FOUNDATION).err(),
        Some(HistoryCheckpointError::Tick)
    );
    assert_eq!(
        HistoryCheckpoint::decode(&bytes, 4, [8; 32]).err(),
        Some(HistoryCheckpointError::Foundation)
    );
    let mut other = bytes;
    other[DOMAIN.len() - 2] ^= 1;
    assert_eq!(
        HistoryCheckpoint::decode(&other, 4, FOUNDATION).err(),
        Some(HistoryCheckpointError::Domain)
    );
}

#[test]
fn truncated_trailing_and_reordered_bytes_are_refused() {
    let bytes = encoded();
    assert_eq!(
        HistoryCheckpoint::decode(&bytes[..bytes.len() - 1], 4, FOUNDATION).err(),
        Some(HistoryCheckpointError::Bounds)
    );
    let mut trailing = bytes.clone();
    trailing.push(0);
    assert_eq!(
        HistoryCheckpoint::decode(&trailing, 4, FOUNDATION).err(),
        Some(HistoryCheckpointError::Trailing)
    );
    // Give the second delivery the first one's identity: no longer strictly increasing.
    let row = 32 + super::DELIVERY_BYTES;
    let mut repeated = bytes.clone();
    let first: Vec<u8> = repeated[FIRST_DELIVERY..FIRST_DELIVERY + 32].to_vec();
    repeated[FIRST_DELIVERY + row..FIRST_DELIVERY + row + 32].copy_from_slice(&first);
    assert_eq!(
        HistoryCheckpoint::decode(&repeated, 4, FOUNDATION).err(),
        Some(HistoryCheckpointError::Order)
    );
    let mut huge = bytes;
    huge[FIRST_DELIVERY - 8..FIRST_DELIVERY].copy_from_slice(&u64::MAX.to_be_bytes());
    assert_eq!(
        HistoryCheckpoint::decode(&huge, 4, FOUNDATION).err(),
        Some(HistoryCheckpointError::Bounds),
        "a count past the remaining bytes is refused before any allocation"
    );
}

#[test]
fn bytes_past_the_stored_bound_are_refused() {
    let oversized = vec![0; MAX_HISTORY_CHECKPOINT_BYTES + 1];
    assert_eq!(
        HistoryCheckpoint::decode(&oversized, 4, FOUNDATION).err(),
        Some(HistoryCheckpointError::Bounds)
    );
}
