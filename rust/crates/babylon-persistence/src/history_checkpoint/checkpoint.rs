//! The canonical checkpoint codec and the runtime's fold of one committed period.

use crate::production_projection::history::{Delivery, FinalOrder, FinalTotals, OrderHistory};
use crate::production_projection::lifecycle;
use crate::production_projection::ProductionProjectionError;
use babylon_kernel::content_digest;
use babylon_material_circuit::{
    FinalDemandOrder, FinalDemandPrincipalId, GoodId, MaterialCatalog, MaterialCircuitState,
    OrderId, RouteId, SiteId, UnitId,
};
use babylon_tick::material_replay::IdentifiedMaterialTick;
use babylon_tick::material_world;
use babylon_tick::material_world::{MaterialTickReceipts, PreparedMaterialWorld};
use std::collections::{BTreeMap, BTreeSet};

/// Exact domain and version of the stored history checkpoint.
pub(crate) const DOMAIN: &[u8] = b"babylon.observer-history-checkpoint.v1\0";

/// Designed bound on one stored checkpoint: 256 MiB, room four times over for the national game,
/// whose checkpoint settles near 57 MB (57,088,647 bytes at its fourth period).
/// The `history_checkpoint_v1.checkpoint_bytes` CHECK holds the same number.
pub(crate) const MAX_HISTORY_CHECKPOINT_BYTES: usize = 268_435_456;

const HEADER_BYTES: usize = DOMAIN.len() + 8 + 3 * 32;
pub(crate) const DELIVERY_BYTES: usize = 5 * 32 + 5 * 8;
const FINAL_ORDER_BYTES: usize = 5 * 32 + 3 * 8;
const RETIRED_FINAL_BYTES: usize = 3 * 32 + 5 * 8;

/// Why stored checkpoint bytes were refused or could not be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HistoryCheckpointError {
    /// The bytes pass the stored bound, or a count passes the bytes that remain.
    Bounds,
    /// The domain or version differs.
    Domain,
    /// The checkpoint names another period.
    Tick,
    /// The checkpoint names another campaign foundation.
    Foundation,
    /// A key is out of strict order, repeated, or differs from its row.
    Order,
    /// Bytes remain after the last section.
    Trailing,
}

/// The state a full observer fold carries forward after one committed period, beyond the
/// period's own register and receipts.
pub(crate) struct HistoryCheckpoint {
    /// The completed period this fold ends at.
    pub(crate) resolve_tick: u64,
    /// The campaign's composite material foundation.
    pub(crate) foundation_digest: [u8; 32],
    /// The period's storage lookup chain.
    pub(crate) lookup_chain: [u8; 32],
    /// The previous period's storage lookup chain.
    pub(crate) previous_lookup_chain: [u8; 32],
    /// The order history after the period.
    pub(crate) orders: OrderHistory,
}

impl HistoryCheckpoint {
    /// Encode the canonical bytes. Maps are written in their key order.
    ///
    /// # Errors
    /// Refuses a checkpoint whose bytes pass [`MAX_HISTORY_CHECKPOINT_BYTES`].
    pub(crate) fn encode(&self) -> Result<Vec<u8>, HistoryCheckpointError> {
        let orders = &self.orders;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(DOMAIN);
        bytes.extend_from_slice(&self.resolve_tick.to_be_bytes());
        bytes.extend_from_slice(&self.foundation_digest);
        bytes.extend_from_slice(&self.lookup_chain);
        bytes.extend_from_slice(&self.previous_lookup_chain);
        put_count(&mut bytes, orders.deliveries.len())?;
        for (id, delivery) in &orders.deliveries {
            bytes.extend_from_slice(&id.as_bytes());
            put_delivery(&mut bytes, delivery);
        }
        put_count(&mut bytes, orders.final_orders.len())?;
        for (id, known) in &orders.final_orders {
            bytes.extend_from_slice(&id.as_bytes());
            put_final_order(&mut bytes, known);
        }
        put_count(&mut bytes, orders.retired_deliveries.len())?;
        for delivery in orders.retired_deliveries.values() {
            put_delivery(&mut bytes, delivery);
        }
        put_count(&mut bytes, orders.retired_final.len())?;
        for ((principal, good, unit), total) in &orders.retired_final {
            bytes.extend_from_slice(&principal.as_bytes());
            bytes.extend_from_slice(&good.as_bytes());
            bytes.extend_from_slice(&unit.as_bytes());
            for value in [total.ordered, total.fulfilled, total.expired, total.count] {
                bytes.extend_from_slice(&value.to_be_bytes());
            }
            put_count(&mut bytes, total.retailers.len())?;
            for retailer in &total.retailers {
                bytes.extend_from_slice(&retailer.as_bytes());
            }
        }
        if bytes.len() > MAX_HISTORY_CHECKPOINT_BYTES {
            return Err(HistoryCheckpointError::Bounds);
        }
        Ok(bytes)
    }

    /// Decode exact canonical bytes for the named period and foundation.
    ///
    /// # Errors
    /// Refuses bytes past the bound, another domain, period or foundation, keys that are out of
    /// strict order or differ from their rows, short sections and trailing bytes.
    pub(crate) fn decode(
        bytes: &[u8],
        resolve_tick: u64,
        foundation_digest: [u8; 32],
    ) -> Result<Self, HistoryCheckpointError> {
        if bytes.len() > MAX_HISTORY_CHECKPOINT_BYTES || bytes.len() < HEADER_BYTES {
            return Err(HistoryCheckpointError::Bounds);
        }
        let mut reader = Reader { bytes, position: 0 };
        if reader.take(DOMAIN.len())? != DOMAIN {
            return Err(HistoryCheckpointError::Domain);
        }
        if reader.number()? != resolve_tick {
            return Err(HistoryCheckpointError::Tick);
        }
        if reader.id()? != foundation_digest {
            return Err(HistoryCheckpointError::Foundation);
        }
        let lookup_chain = reader.id()?;
        let previous_lookup_chain = reader.id()?;
        let mut orders = OrderHistory::default();
        for _ in 0..reader.count(32 + DELIVERY_BYTES)? {
            let id = OrderId::from_bytes(reader.id()?);
            let delivery = reader.delivery()?;
            insert_ordered(&mut orders.deliveries, id, delivery)?;
        }
        for _ in 0..reader.count(32 + FINAL_ORDER_BYTES)? {
            let id = OrderId::from_bytes(reader.id()?);
            let known = reader.final_order()?;
            insert_ordered(&mut orders.final_orders, id, known)?;
        }
        for _ in 0..reader.count(DELIVERY_BYTES)? {
            let delivery = reader.delivery()?;
            let key = (
                delivery.route,
                delivery.supplier,
                delivery.buyer,
                delivery.good,
                delivery.unit,
            );
            insert_ordered(&mut orders.retired_deliveries, key, delivery)?;
        }
        for _ in 0..reader.count(RETIRED_FINAL_BYTES)? {
            let key = (
                FinalDemandPrincipalId::from_bytes(reader.id()?),
                GoodId::from_bytes(reader.id()?),
                UnitId::from_bytes(reader.id()?),
            );
            let mut total = FinalTotals {
                ordered: reader.number()?,
                fulfilled: reader.number()?,
                expired: reader.number()?,
                count: reader.number()?,
                retailers: BTreeSet::new(),
            };
            let mut last = None;
            for _ in 0..reader.count(32)? {
                let retailer = SiteId::from_bytes(reader.id()?);
                if last.is_some_and(|previous| previous >= retailer) {
                    return Err(HistoryCheckpointError::Order);
                }
                last = Some(retailer);
                total.retailers.insert(retailer);
            }
            insert_ordered(&mut orders.retired_final, key, total)?;
        }
        if reader.position != bytes.len() {
            return Err(HistoryCheckpointError::Trailing);
        }
        Ok(Self {
            resolve_tick,
            foundation_digest,
            lookup_chain,
            previous_lookup_chain,
            orders,
        })
    }
}

/// The SHA-256 the committed material envelope binds as its tag 9 payload.
#[must_use]
pub(crate) fn digest(bytes: &[u8]) -> [u8; 32] {
    content_digest::sha256_of(bytes)
}

/// The storage lookup chains of the previous and the candidate period.
#[derive(Clone, Copy)]
pub(crate) struct LookupChains {
    pub(crate) previous: [u8; 32],
    pub(crate) current: [u8; 32],
}

/// What a commit stores beside a candidate period: the order history after it and the bytes of
/// its checkpoint.
pub(crate) struct NextCheckpoint {
    /// Absent when the previous history is unknown or the fold refuses.
    pub(crate) orders: Option<OrderHistory>,
    /// Absent with the history, or when the bytes pass their bound.
    pub(crate) bytes: Option<Vec<u8>>,
}

/// Fold the candidate period into the previous period's order history exactly as the observer's
/// replay does, and encode its checkpoint. A refusal yields no checkpoint and never refuses the
/// period: the period then commits as before, and observers replay it.
pub(crate) fn next_checkpoint(
    previous: Option<&OrderHistory>,
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    material: &PreparedMaterialWorld,
    identity: &IdentifiedMaterialTick,
    chains: LookupChains,
) -> NextCheckpoint {
    let none = || NextCheckpoint {
        orders: None,
        bytes: None,
    };
    let Some(mut orders) = previous.cloned() else {
        return none();
    };
    let Ok(receipts) = material_world::decode_material_receipts(material.receipt_bytes()) else {
        return none();
    };
    if fold_period(
        &mut orders,
        catalog,
        prior,
        material.register().state(),
        &receipts,
    )
    .is_err()
    {
        return none();
    }
    drop(receipts);
    let checkpoint = HistoryCheckpoint {
        resolve_tick: identity.resolve_tick(),
        foundation_digest: identity.foundation_digest(),
        lookup_chain: chains.current,
        previous_lookup_chain: chains.previous,
        orders,
    };
    let bytes = checkpoint.encode().ok();
    NextCheckpoint {
        orders: Some(checkpoint.orders),
        bytes,
    }
}

/// Fold one committed period into the order history exactly as the observer's replay does:
/// the single lifecycle validator, then the order index.
///
/// # Errors
/// Returns the validator's or the index's refusal; the history is then unusable.
fn fold_period(
    orders: &mut OrderHistory,
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipts: &MaterialTickReceipts,
) -> Result<(), ProductionProjectionError> {
    let period = lifecycle::validate_period(catalog, prior, current, receipts)?;
    orders.record(catalog, prior, &period)
}

fn put_count(bytes: &mut Vec<u8>, count: usize) -> Result<(), HistoryCheckpointError> {
    let count = u64::try_from(count).map_err(|_| HistoryCheckpointError::Bounds)?;
    bytes.extend_from_slice(&count.to_be_bytes());
    Ok(())
}

fn put_delivery(bytes: &mut Vec<u8>, delivery: &Delivery) {
    bytes.extend_from_slice(&delivery.route.as_bytes());
    bytes.extend_from_slice(&delivery.supplier.as_bytes());
    bytes.extend_from_slice(&delivery.buyer.as_bytes());
    bytes.extend_from_slice(&delivery.good.as_bytes());
    bytes.extend_from_slice(&delivery.unit.as_bytes());
    for value in [
        delivery.ordered,
        delivery.shipped,
        delivery.delivered,
        delivery.lost,
        delivery.realized,
    ] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
}

fn put_final_order(bytes: &mut Vec<u8>, known: &FinalOrder) {
    let order = &known.order;
    bytes.extend_from_slice(&order.order_id.as_bytes());
    bytes.extend_from_slice(&order.retailer_site_id.as_bytes());
    bytes.extend_from_slice(&order.demand_principal_id.as_bytes());
    bytes.extend_from_slice(&order.good_id.as_bytes());
    bytes.extend_from_slice(&order.unit_id.as_bytes());
    for value in [order.ordered, order.fulfilled, known.expired] {
        bytes.extend_from_slice(&value.to_be_bytes());
    }
}

fn insert_ordered<K: Ord, V>(
    map: &mut BTreeMap<K, V>,
    key: K,
    value: V,
) -> Result<(), HistoryCheckpointError> {
    if map
        .last_key_value()
        .is_some_and(|(previous, _)| *previous >= key)
    {
        return Err(HistoryCheckpointError::Order);
    }
    map.insert(key, value);
    Ok(())
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], HistoryCheckpointError> {
        let end = self
            .position
            .checked_add(length)
            .filter(|&end| end <= self.bytes.len())
            .ok_or(HistoryCheckpointError::Bounds)?;
        let taken = &self.bytes[self.position..end];
        self.position = end;
        Ok(taken)
    }

    fn id(&mut self) -> Result<[u8; 32], HistoryCheckpointError> {
        self.take(32)?
            .try_into()
            .map_err(|_| HistoryCheckpointError::Bounds)
    }

    fn number(&mut self) -> Result<u64, HistoryCheckpointError> {
        Ok(u64::from_be_bytes(
            self.take(8)?
                .try_into()
                .map_err(|_| HistoryCheckpointError::Bounds)?,
        ))
    }

    /// A count whose rows, at their least width, still fit in the bytes that remain.
    fn count(&mut self, row_bytes: usize) -> Result<u64, HistoryCheckpointError> {
        let count = self.number()?;
        let remaining = self.bytes.len() - self.position;
        let needed = usize::try_from(count)
            .ok()
            .and_then(|count| count.checked_mul(row_bytes))
            .ok_or(HistoryCheckpointError::Bounds)?;
        if needed > remaining {
            return Err(HistoryCheckpointError::Bounds);
        }
        Ok(count)
    }

    fn delivery(&mut self) -> Result<Delivery, HistoryCheckpointError> {
        Ok(Delivery {
            route: RouteId::from_bytes(self.id()?),
            supplier: SiteId::from_bytes(self.id()?),
            buyer: SiteId::from_bytes(self.id()?),
            good: GoodId::from_bytes(self.id()?),
            unit: UnitId::from_bytes(self.id()?),
            ordered: self.number()?,
            shipped: self.number()?,
            delivered: self.number()?,
            lost: self.number()?,
            realized: self.number()?,
        })
    }

    fn final_order(&mut self) -> Result<FinalOrder, HistoryCheckpointError> {
        Ok(FinalOrder {
            order: FinalDemandOrder {
                order_id: OrderId::from_bytes(self.id()?),
                retailer_site_id: SiteId::from_bytes(self.id()?),
                demand_principal_id: FinalDemandPrincipalId::from_bytes(self.id()?),
                good_id: GoodId::from_bytes(self.id()?),
                unit_id: UnitId::from_bytes(self.id()?),
                ordered: self.number()?,
                fulfilled: self.number()?,
            },
            expired: self.number()?,
        })
    }
}
