//! Leaf implementation for the parent module; public paths stay on the parent.

use super::ProductionGoodsPriceAccount;

use super::{flows, model};

use super::super::outbound::{self, CompletedPeriod};
use super::super::{lifecycle, ProductionProjectionError};

use babylon_material_circuit::{
    AdjustmentReceipt, CommodityKind, GoodId, GoodsOfferReceipt, MaterialCatalog,
    MaterialCircuitState, PriceDecision, PricePolicy, PriceReceipt, RestingPriceReceipt,
    RestingPriceToCostReceipt, SellerOffer, SiteId, UnitId,
};

use babylon_tick::material_world::MaterialTickReceipts;

use flows::Flows;
use lifecycle::PeriodOrders;
use std::collections::BTreeMap;
use std::result::Result as StdResult;

pub(in crate::production_projection) type Result<T> = StdResult<T, ProductionProjectionError>;

pub(in crate::production_projection) type Key = (SiteId, GoodId, UnitId);

pub(in crate::production_projection) fn offers<'a>(
    catalog: &MaterialCatalog,
    state: &'a MaterialCircuitState,
) -> Result<BTreeMap<Key, &'a SellerOffer>> {
    let goods: BTreeMap<_, _> = catalog
        .commodities
        .iter()
        .map(|r| ((r.good_id, r.unit_id), r.kind))
        .collect();
    let mut result = BTreeMap::new();
    for row in lifecycle::recurring(state)
        .map(|r| r.offers.as_slice())
        .unwrap_or_default()
    {
        if matches!(
            goods.get(&(row.good_id, row.unit_id)),
            Some(CommodityKind::PeriodService { .. })
        ) {
            continue;
        }
        if !goods.contains_key(&(row.good_id, row.unit_id))
            || result
                .insert((row.site_id, row.good_id, row.unit_id), row)
                .is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(result)
}

pub(in crate::production_projection) fn validate(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    orders: &PeriodOrders,
) -> Result<()> {
    let before = offers(catalog, prior)?;
    let after = offers(catalog, current)?;
    if before.keys().ne(after.keys()) || before.len() != receipt.prices.len() {
        return Err(ProductionProjectionError::State);
    }
    let flows = Flows::new(catalog, current, receipt, orders)?;
    let inventory: BTreeMap<_, _> = current
        .inventory
        .iter()
        .map(|r| ((r.site_id, r.good_id, r.unit_id), r.quantity))
        .collect();
    let adjusted = Adjusted::read(receipt, prior.period)?;
    let mut expected = before;
    for row in &receipt.prices {
        let key = (row.site_id, row.good_id, row.unit_id);
        let offer = expected
            .remove(&key)
            .ok_or(ProductionProjectionError::State)?;
        let next = after.get(&key).ok_or(ProductionProjectionError::State)?;
        if row.period != prior.period
            || row.old_price != offer.unit_price
            || row.next_price != next.unit_price
            || offer.pricing != next.pricing
            || row.closing_stock != inventory.get(&key).copied().unwrap_or(0)
            || row.unserved_quantity != flows.waiting.get(&key).copied().unwrap_or(0)
        {
            return Err(ProductionProjectionError::State);
        }
        flows.validate_cost(row)?;
        if adjusted.resting.contains_key(&key) {
            adjusted.rested(row)?;
        } else {
            validate_reason(row, &offer.pricing, adjusted.unsold(key))?;
        }
    }
    if !expected.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    flows.validate_handling_wages(receipt)
}

/// What the adjustment rules (ADR314) wrote of the period's goods prices, read from their stored receipts: the
/// sellers that rested at the close (A17, A19), whose price stays unless a raise to one unit's cost lifted it,
/// and the goods markets' offers and sales (A1), where goods beyond the buffer went unsold.
#[derive(Default)]
struct Adjusted<'a> {
    resting: BTreeMap<Key, &'a RestingPriceReceipt>,
    raised: BTreeMap<Key, &'a RestingPriceToCostReceipt>,
    offers: BTreeMap<Key, &'a GoodsOfferReceipt>,
}

impl<'a> Adjusted<'a> {
    fn read(receipt: &'a MaterialTickReceipts, period: u64) -> Result<Self> {
        let mut adjusted = Self::default();
        for row in &receipt.adjustments {
            let (at, duplicate) = match row {
                AdjustmentReceipt::RestingPrice(row) => (
                    row.period,
                    adjusted
                        .resting
                        .insert((row.site_id, row.good_id, row.unit_id), row)
                        .is_some(),
                ),
                AdjustmentReceipt::RestingPriceToCost(row) => (
                    row.period,
                    adjusted
                        .raised
                        .insert((row.site_id, row.good_id, row.unit_id), row)
                        .is_some(),
                ),
                AdjustmentReceipt::GoodsOffer(row) => (
                    row.period,
                    adjusted
                        .offers
                        .insert((row.site_id, row.good_id, row.unit_id), row)
                        .is_some(),
                ),
                _ => continue,
            };
            if at != period || duplicate {
                return Err(ProductionProjectionError::State);
            }
        }
        // Only a resting price is raised to one unit's cost.
        if adjusted
            .raised
            .keys()
            .any(|key| !adjusted.resting.contains_key(key))
        {
            return Err(ProductionProjectionError::State);
        }
        Ok(adjusted)
    }

    /// Whether the seller's goods markets sold less than they offered beyond what its production keeps as a
    /// buffer: `sold + kept < offered`. A seller with no offer receipt left nothing unsold.
    fn unsold(&self, key: Key) -> bool {
        self.offers.get(&key).is_some_and(|row| {
            u128::from(row.sold) + u128::from(row.kept) < u128::from(row.offered)
        })
    }

    /// A resting seller holds the price it posted, whatever its stock and its unserved demand; where the
    /// restart raised a resting price under one unit's cost, the price next posted is the raise's.
    fn rested(&self, row: &PriceReceipt) -> Result<()> {
        let key = (row.site_id, row.good_id, row.unit_id);
        let held = self
            .resting
            .get(&key)
            .is_some_and(|rest| rest.price == row.old_price);
        let next = match self.raised.get(&key) {
            Some(raise) if raise.old == row.old_price && raise.raised > raise.old => raise.raised,
            Some(_) => return Err(ProductionProjectionError::State),
            None => row.old_price,
        };
        if !held || row.reason != PriceDecision::Hold || row.next_price != next {
            return Err(ProductionProjectionError::State);
        }
        Ok(())
    }
}

// Check the declared reason and bounded policy, not a second quote planner. Where goods markets step a price
// down (A1), a seller with no unserved demand steps down when its goods went unsold, as when its stock is above
// its target.
pub(in crate::production_projection) fn validate_reason(
    row: &PriceReceipt,
    policy: &PricePolicy,
    unsold: bool,
) -> Result<()> {
    let unit_cost = row
        .cost
        .unit_cost()
        .map_err(|_| ProductionProjectionError::State)?;
    let cost_pressure = unit_cost.is_some_and(|cost| cost > row.old_price);
    let valid = match policy {
        PricePolicy::Fixed => row.reason == PriceDecision::Fixed && row.old_price == row.next_price,
        PricePolicy::Responsive {
            minimum,
            maximum,
            step,
            target_stock,
        } => {
            let shortage = row.unserved_quantity > 0 && row.closing_stock <= *target_stock;
            let excess =
                row.unserved_quantity == 0 && (row.closing_stock > *target_stock || unsold);
            let delta = row
                .next_price
                .micro_units()
                .checked_sub(row.old_price.micro_units())
                .ok_or(ProductionProjectionError::Arithmetic)?;
            let within = row.next_price >= *minimum
                && row.next_price <= *maximum
                && delta.unsigned_abs() <= step.micro_units().unsigned_abs();
            within
                && match row.reason {
                    PriceDecision::UnservedDemand => shortage && delta >= 0,
                    PriceDecision::CostPressure => !shortage && cost_pressure && delta >= 0,
                    PriceDecision::ExcessStock => {
                        !shortage && !cost_pressure && excess && delta <= 0
                    }
                    PriceDecision::Hold => !(shortage || cost_pressure || excess) && delta == 0,
                    PriceDecision::Fixed => false,
                }
        }
        PricePolicy::ServiceResponsive { .. } => false,
    };
    if valid {
        Ok(())
    } else {
        Err(ProductionProjectionError::State)
    }
}

pub(in crate::production_projection) fn project_with_labels(
    catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    receipts: Option<&MaterialTickReceipts>,
    period: Option<&CompletedPeriod>,
    labels: impl Fn(GoodId, UnitId) -> Option<(String, String)>,
) -> Result<Vec<ProductionGoodsPriceAccount>> {
    let mut own = None;
    match (prior, receipts) {
        (None, None) if current.period == 1 => {}
        (Some(prior), Some(receipts)) => {
            let period = outbound::completed(period, &mut own, catalog, prior, current, receipts)?;
            validate(catalog, prior, current, receipts, &period.orders)?;
        }
        _ => return Err(ProductionProjectionError::History),
    }
    let completed: BTreeMap<_, _> = receipts
        .map(|r| r.prices.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|r| ((r.site_id, r.good_id, r.unit_id), r))
        .collect();
    offers(catalog, current)?
        .into_iter()
        .map(|(key, offer)| {
            let (good, unit) = labels(key.1, key.2).ok_or(ProductionProjectionError::Content)?;
            Ok(ProductionGoodsPriceAccount {
                site_id: crate::michigan_economy::digest_hex(&key.0.as_bytes()),
                good_id: crate::michigan_economy::digest_hex(&key.1.as_bytes()),
                unit_id: crate::michigan_economy::digest_hex(&key.2.as_bytes()),
                good,
                unit,
                current_price_micro: offer.unit_price.micro_units(),
                completed: completed
                    .get(&key)
                    .map(|r| model::completed(r))
                    .transpose()?,
            })
        })
        .collect()
}
