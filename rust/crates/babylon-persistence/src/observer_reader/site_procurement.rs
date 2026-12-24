//! Buyer orders submitted during one authenticated completed period.

use super::saved_readings::wire;
use super::{ObserverEconomyError, ObserverMaterialCursor};
use crate::economic_catalog::CommodityLabel;
use crate::economic_content::EconomicContentAdmission;
use crate::identity::CampaignId;
use crate::observer_material::ObserverFrameClose;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, GoodId, MoneyTransferPurpose, OrderId, OrderRow, OutboundOrderId,
    ProcurementReceipt, SiteId, UnitId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

type Result<T> = StdResult<T, ObserverEconomyError>;
const INVALID: ObserverEconomyError = ObserverEconomyError::InvalidProjection;

/// Outcome of a newly funded claim at the close which recorded the request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommodityOutcome {
    Goods {
        awaiting_dispatch: u64,
        in_transit: u64,
        lost: u64,
        /// Paid for, but never sent: the period's sale took these units off the order and returned their money.
        cancelled: u64,
    },
    Service {
        expired: u64,
    },
}

/// Exact quantities in the order's native unit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcurementQuantities {
    pub requested: u64,
    pub funded: u64,
    pub delivered: u64,
    pub outcome: CommodityOutcome,
}

impl ProcurementQuantities {
    fn goods(requested: u64, funded: u64, settlement: &GoodsSettlement) -> Result<Self> {
        let GoodsSettlement {
            shipped,
            delivered,
            lost,
            cancelled,
        } = *settlement;
        let awaiting_dispatch = funded
            .checked_sub(cancelled)
            .and_then(|open| open.checked_sub(shipped))
            .ok_or(INVALID)?;
        let in_transit = shipped
            .checked_sub(delivered)
            .and_then(|rest| rest.checked_sub(lost))
            .ok_or(INVALID)?;
        if funded > requested {
            return Err(INVALID);
        }
        Ok(Self {
            requested,
            funded,
            delivered,
            outcome: CommodityOutcome::Goods {
                awaiting_dispatch,
                in_transit,
                lost,
                cancelled,
            },
        })
    }

    fn service(requested: u64, funded: u64, performed: u64, expired: u64) -> Result<Self> {
        if funded > requested || performed.checked_add(expired) != Some(funded) {
            return Err(INVALID);
        }
        Ok(Self {
            requested,
            funded,
            delivered: performed,
            outcome: CommodityOutcome::Service { expired },
        })
    }
}

/// Inventory position when the buyer considered this goods request.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StockPosition {
    pub on_hand: u64,
    pub outstanding_inbound: u64,
    pub target: u64,
}

/// One positive procurement request, including requests that the buyer could not fund.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteProcurementOrder {
    #[serde(with = "wire::order")]
    pub order_id: OrderId,
    #[serde(with = "wire::site")]
    pub supplier_site_id: SiteId,
    pub good: String,
    pub unit: String,
    pub quantities: ProcurementQuantities,
    #[serde(with = "wire::micros")]
    pub unit_price: Currency,
    pub reserved_micros: i128,
    pub stock_position: Option<StockPosition>,
}

impl SiteProcurementOrder {
    fn new(
        labels: &BTreeMap<(GoodId, UnitId), &CommodityLabel>,
        order_id: OrderId,
        supplier_site_id: SiteId,
        commodity: (GoodId, UnitId),
        quantities: ProcurementQuantities,
        unit_price: Currency,
        stock_position: Option<StockPosition>,
    ) -> Result<Self> {
        let label = labels.get(&commodity).ok_or(INVALID)?;
        let reserved_micros = unit_price
            .micro_units()
            .checked_mul(i128::from(quantities.funded))
            .ok_or(INVALID)?;
        Ok(Self {
            order_id,
            supplier_site_id,
            good: label.label.clone(),
            unit: label.unit_label.clone(),
            quantities,
            unit_price,
            reserved_micros,
            stock_position,
        })
    }
}

/// An authenticated delivery total on earlier orders from one supplier.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EarlierOrderDelivery {
    #[serde(with = "wire::site")]
    pub supplier_site_id: SiteId,
    pub good: String,
    pub unit: String,
    pub delivered: u64,
}

/// New requests and deliveries from earlier orders cannot overlap.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SiteProcurementReading {
    pub new_orders: Vec<SiteProcurementOrder>,
    pub earlier_deliveries: Vec<EarlierOrderDelivery>,
}

#[derive(Default)]
struct GoodsSettlement {
    shipped: u64,
    delivered: u64,
    lost: u64,
    cancelled: u64,
}

impl ObserverMaterialCursor {
    /// Read new requests and arrivals from earlier orders at the displayed close.
    ///
    /// Goods receipts join by order identity to that close's deliveries, local
    /// transfers, freight losses and remaining orders. Service receipts already
    /// record admission, performance and expiry for each provider.
    ///
    /// # Errors
    /// Refuses changed frames, unknown buyers and inconsistent close quantities.
    pub fn site_procurement_for_frame(
        &self,
        campaign: CampaignId,
        tick: u64,
        buyer: SiteId,
        foundation: [u8; 32],
        tick_hash: [u8; 32],
    ) -> Result<SiteProcurementReading> {
        let (admission, close) = self.displayed_frame(campaign, tick, foundation, tick_hash)?;
        if !admission
            .view()
            .opening
            .sites
            .iter()
            .any(|site| site.site_id == buyer)
        {
            return Err(ObserverEconomyError::SiteAbsent);
        }
        Ok(readings(&admission, close, |site| site == buyer)?
            .remove(&buyer)
            .unwrap_or_default())
    }
}

/// What each buyer that `asked` holds for asked for and received at the close, over one pass of the period's rows.
/// A buyer with neither has no entry.
pub(super) fn readings(
    admission: &EconomicContentAdmission,
    close: &ObserverFrameClose,
    asked: impl Fn(SiteId) -> bool,
) -> Result<BTreeMap<SiteId, SiteProcurementReading>> {
    let opening = admission.view().opening;
    let rows = &close.receipts;
    let earlier: BTreeMap<OrderId, &OrderRow> = close
        .opening(admission)
        .state()
        .orders
        .iter()
        .filter(|row| asked(row.buyer_site_id))
        .map(|row| (row.order_id, row))
        .collect();
    let mut settlements: BTreeMap<OrderId, GoodsSettlement> = rows
        .procurement
        .iter()
        .filter(|row| asked(row.buyer_site_id) && row.desired_quantity > 0)
        .map(|row| (row.order_id, GoodsSettlement::default()))
        .collect();
    for (order, quantity) in deliveries(rows) {
        if let Some(settlement) = settlements.get_mut(&order) {
            settlement.delivered = settlement.delivered.checked_add(quantity).ok_or(INVALID)?;
        }
    }
    for row in &rows.losses {
        if let Some(settlement) = settlements.get_mut(&row.order_id) {
            settlement.lost = settlement.lost.checked_add(row.quantity).ok_or(INVALID)?;
        }
    }
    let labels: BTreeMap<(GoodId, UnitId), &CommodityLabel> = opening
        .commodity_labels
        .iter()
        .map(|row| ((row.good_id, row.unit_id), row))
        .collect();
    let mut read: BTreeMap<SiteId, SiteProcurementReading> = BTreeMap::new();
    let closing = &close.register.state().orders;
    let refunded = refunded(rows);
    for row in &rows.procurement {
        let Some(settlement) = settlements.remove(&row.order_id) else {
            continue;
        };
        let quantities =
            goods_quantities(row, settlement, refunded.contains(&row.order_id), closing)?;
        let order = SiteProcurementOrder::new(
            &labels,
            row.order_id,
            row.supplier_site_id,
            (row.good_id, row.unit_id),
            quantities,
            row.unit_price,
            Some(StockPosition {
                on_hand: row.on_hand,
                outstanding_inbound: row.outstanding_inbound,
                target: row.target_stock,
            }),
        )?;
        read.entry(row.buyer_site_id)
            .or_default()
            .new_orders
            .push(order);
    }
    for row in &rows.service_performance {
        let AccountId::Site(buyer) = row.buyer else {
            continue;
        };
        if !asked(buyer) || row.requested_quantity == 0 {
            continue;
        }
        let quantities = ProcurementQuantities::service(
            row.requested_quantity,
            row.admitted_quantity,
            row.performed_quantity,
            row.expired_quantity,
        )?;
        let order = SiteProcurementOrder::new(
            &labels,
            row.order_id,
            row.provider_site_id,
            (row.good_id, row.unit_id),
            quantities,
            row.unit_price,
            None,
        )?;
        read.entry(buyer).or_default().new_orders.push(order);
    }
    for ((buyer, supplier_site_id, good, unit), delivered) in
        earlier_delivery_totals(&earlier, deliveries(rows))?
    {
        let label = labels.get(&(good, unit)).ok_or(INVALID)?;
        read.entry(buyer)
            .or_default()
            .earlier_deliveries
            .push(EarlierOrderDelivery {
                supplier_site_id,
                good: label.label.clone(),
                unit: label.unit_label.clone(),
                delivered,
            });
    }
    Ok(read)
}

/// What became of one goods request by the close. `refunded` says whether money for it came back in the period, which
/// it does where the sale takes units that nobody sent off the order. An order of which nothing is left has no row.
fn goods_quantities(
    row: &ProcurementReceipt,
    mut settlement: GoodsSettlement,
    refunded: bool,
    closing: &[OrderRow],
) -> Result<ProcurementQuantities> {
    let settled = settlement
        .delivered
        .checked_add(settlement.lost)
        .ok_or(INVALID)?;
    let (kept, shipped) = match closing.binary_search_by_key(&row.order_id, |order| order.order_id)
    {
        Ok(index) => {
            let order = &closing[index];
            if (
                order.buyer_site_id,
                order.supplier_site_id,
                order.good_id,
                order.unit_id,
            ) != (
                row.buyer_site_id,
                row.supplier_site_id,
                row.good_id,
                row.unit_id,
            ) || order.delivered != settlement.delivered
                || order.lost != settlement.lost
            {
                return Err(INVALID);
            }
            (order.ordered, order.shipped)
        }
        Err(_) => (settled, settled),
    };
    settlement.shipped = shipped;
    settlement.cancelled = row.admitted_quantity.checked_sub(kept).ok_or(INVALID)?;
    if settlement.cancelled > 0 && !refunded {
        return Err(INVALID);
    }
    ProcurementQuantities::goods(row.desired_quantity, row.admitted_quantity, &settlement)
}

/// The orders for which money came back to the buyer in the period.
fn refunded(rows: &MaterialTickReceipts) -> BTreeSet<OrderId> {
    rows.money_transfers
        .iter()
        .filter_map(|transfer| match transfer.purpose {
            MoneyTransferPurpose::PurchaseRefund(OutboundOrderId::Delivery(order)) => Some(order),
            _ => None,
        })
        .collect()
}

fn deliveries(rows: &MaterialTickReceipts) -> impl Iterator<Item = (OrderId, u64)> + '_ {
    rows.deliveries
        .iter()
        .map(|row| (row.order_id, row.quantity))
        .chain(
            rows.local_transfers
                .iter()
                .map(|row| (row.order_id, row.quantity)),
        )
}

type BuyerCommodity = (SiteId, SiteId, GoodId, UnitId);

/// What arrived in the period on orders that stood at its opening, by buyer, supplier and good.
fn earlier_delivery_totals(
    earlier: &BTreeMap<OrderId, &OrderRow>,
    receipts: impl Iterator<Item = (OrderId, u64)>,
) -> Result<BTreeMap<BuyerCommodity, u64>> {
    let mut totaled = BTreeMap::<_, u64>::new();
    for (order_id, quantity) in receipts {
        if let Some(order) = earlier.get(&order_id) {
            let key = (
                order.buyer_site_id,
                order.supplier_site_id,
                order.good_id,
                order.unit_id,
            );
            let total = totaled.entry(key).or_default();
            *total = total.checked_add(quantity).ok_or(INVALID)?;
        }
    }
    Ok(totaled)
}

#[cfg(test)]
mod tests {
    use super::{goods_quantities, CommodityOutcome, GoodsSettlement, ProcurementQuantities};
    use babylon_kernel::currency::Currency;
    use babylon_material_circuit::{
        GoodId, OrderAccessMode, OrderId, OrderRow, ProcurementReceipt, SiteId, UnitId,
    };
    use std::collections::BTreeMap;

    #[test]
    fn earlier_deliveries_use_the_opening_order_even_when_fully_settled() {
        let buyer = SiteId::from_bytes([1; 32]);
        let supplier = SiteId::from_bytes([2; 32]);
        let other_buyer = SiteId::from_bytes([3; 32]);
        let good = GoodId::from_bytes([4; 32]);
        let unit = UnitId::from_bytes([5; 32]);
        let prior = OrderRow {
            order_id: OrderId::from_bytes([6; 32]),
            access_mode: OrderAccessMode::CommoditySale,
            buyer_site_id: buyer,
            supplier_site_id: supplier,
            good_id: good,
            unit_id: unit,
            ordered: 34,
            shipped: 34,
            lost: 0,
            delivered: 0,
            realized: 0,
        };
        let unrelated = OrderRow {
            order_id: OrderId::from_bytes([7; 32]),
            buyer_site_id: other_buyer,
            ..prior.clone()
        };
        let new_order = OrderId::from_bytes([8; 32]);
        let deliveries = [
            (prior.order_id, 12),
            (prior.order_id, 22),
            (unrelated.order_id, 27),
            (new_order, 88),
        ];
        let earlier = BTreeMap::from([(prior.order_id, &prior), (unrelated.order_id, &unrelated)]);
        assert_eq!(
            super::earlier_delivery_totals(&earlier, deliveries.into_iter()),
            Ok(BTreeMap::from([
                ((buyer, supplier, good, unit), 34),
                ((other_buyer, supplier, good, unit), 27),
            ])),
        );
    }

    fn settled(shipped: u64, delivered: u64, lost: u64) -> GoodsSettlement {
        GoodsSettlement {
            shipped,
            delivered,
            lost,
            cancelled: 0,
        }
    }

    #[test]
    fn units_nobody_sent_are_cancelled_only_where_their_money_came_back() {
        let (order_id, buyer_site_id) = (OrderId::from_bytes([6; 32]), SiteId::from_bytes([1; 32]));
        let supplier_site_id = SiteId::from_bytes([2; 32]);
        let (good_id, unit_id) = (GoodId::from_bytes([4; 32]), UnitId::from_bytes([5; 32]));
        let asked = ProcurementReceipt {
            period: 3,
            order_id,
            buyer_site_id,
            supplier_site_id,
            good_id,
            unit_id,
            on_hand: 0,
            outstanding_inbound: 0,
            target_stock: 40,
            desired_quantity: 40,
            admitted_quantity: 30,
            unit_price: Currency::from_micro_units(1),
        };
        let left = OrderRow {
            order_id,
            access_mode: OrderAccessMode::CommoditySale,
            buyer_site_id,
            supplier_site_id,
            good_id,
            unit_id,
            ordered: 12,
            shipped: 12,
            lost: 1,
            delivered: 5,
            realized: 5,
        };
        let read = |settlement, refunded, closing: &[OrderRow]| {
            goods_quantities(&asked, settlement, refunded, closing)
        };
        let part = read(settled(0, 5, 1), true, std::slice::from_ref(&left)).expect("a close");
        assert_eq!(
            part.outcome,
            CommodityOutcome::Goods {
                awaiting_dispatch: 0,
                in_transit: 6,
                lost: 1,
                cancelled: 18,
            }
        );
        assert!(read(settled(0, 5, 1), false, &[left]).is_err());
        // The whole order went, so the close holds no row of it.
        let whole = read(settled(0, 0, 0), true, &[]).expect("a close");
        assert_eq!(
            whole.outcome,
            CommodityOutcome::Goods {
                awaiting_dispatch: 0,
                in_transit: 0,
                lost: 0,
                cancelled: 30,
            }
        );
        assert!(read(settled(0, 0, 0), false, &[]).is_err());
    }

    #[test]
    fn partial_admission_keeps_delivery_pending_and_loss_separate() {
        let quantities =
            ProcurementQuantities::goods(20, 16, &settled(8, 6, 1)).expect("consistent settlement");
        assert_eq!(quantities.requested, 20);
        assert_eq!(quantities.funded, 16);
        assert_eq!(quantities.delivered, 6);
        assert_eq!(
            quantities.outcome,
            CommodityOutcome::Goods {
                awaiting_dispatch: 8,
                in_transit: 1,
                lost: 1,
                cancelled: 0,
            },
        );
        assert!(ProcurementQuantities::goods(20, 16, &settled(8, 8, 1)).is_err());
    }

    #[test]
    fn period_service_expires_while_an_unfunded_request_never_ships() {
        let service = ProcurementQuantities::service(20, 14, 3, 11).expect("service close");
        assert_eq!(service.delivered, 3);
        assert_eq!(service.outcome, CommodityOutcome::Service { expired: 11 });
        assert!(ProcurementQuantities::service(20, 14, 3, 0).is_err());

        let unfunded =
            ProcurementQuantities::goods(20, 0, &settled(0, 0, 0)).expect("unfunded order");
        assert_eq!(unfunded.funded, 0);
        assert_eq!(unfunded.delivered, 0);
        assert_eq!(
            unfunded.outcome,
            CommodityOutcome::Goods {
                awaiting_dispatch: 0,
                in_transit: 0,
                lost: 0,
                cancelled: 0,
            },
        );
    }
}
