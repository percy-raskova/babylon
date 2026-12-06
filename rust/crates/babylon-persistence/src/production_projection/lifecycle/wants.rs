//! A household's want of a good, bought: the order and the purchase its want row stands for.
use super::{PeriodOrders, ProductionProjectionError, Result};
use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CommodityKind, FinalDemandOrder, GoodId, HouseholdWantReceipt, MaterialCatalog,
    OutboundOrderId, PurchaseEscrow, SiteId, UnitId,
};
use std::collections::{BTreeMap, BTreeSet};

/// A seller's product.
type Offer = (SiteId, GoodId, UnitId);

/// Whether a want row of a good is one the writer makes for the account's purchase row at this seller: the
/// want's own order for its account, product, seller and tier in the period (`shared` says whether the
/// account's product has share rows, and so whether the order names its seller), valued at the seller's
/// posted price, and holding together (bought within wanted, paid no less than posted).
pub(super) fn is_the_writer_s(
    period: u64,
    want: &HouseholdWantReceipt,
    posted: Option<Currency>,
    shared: bool,
) -> bool {
    let key = (want.principal_id, want.good_id, want.unit_id);
    want.validate().is_ok()
        && want.period == period
        && posted == Some(want.posted_price)
        && want.order_id
            == babylon_material_circuit::household_want_order_id(
                period,
                key,
                want.seller_site_id,
                want.tier,
                shared,
            )
}

/// Every want of a good that bought units opens the order of those units, paid at the price the want paid,
/// as a need's receipt opens its own. A want that bought nothing opens nothing.
///
/// # Errors
/// `State` for a want row the writer does not make, a want at a seller the account holds no purchase row
/// for, or an order named twice.
pub(super) fn admit_goods(
    catalog: &MaterialCatalog,
    period: u64,
    sellers: &BTreeSet<(AccountId, Offer)>,
    offers: &BTreeMap<Offer, Currency>,
    wants: &[HouseholdWantReceipt],
    out: (
        &mut PeriodOrders,
        &mut BTreeMap<OutboundOrderId, PurchaseEscrow>,
    ),
) -> Result<()> {
    let (orders, admissions) = out;
    let services: BTreeSet<_> = catalog
        .commodities
        .iter()
        .filter(|r| matches!(r.kind, CommodityKind::PeriodService { .. }))
        .map(|r| (r.good_id, r.unit_id))
        .collect();
    for want in wants
        .iter()
        .filter(|want| !services.contains(&(want.good_id, want.unit_id)))
    {
        let offer = (want.seller_site_id, want.good_id, want.unit_id);
        let buyer = AccountId::Household(want.principal_id);
        let shared = babylon_material_circuit::household_key_is_shared(
            catalog,
            (want.principal_id, want.good_id, want.unit_id),
        );
        if !sellers.contains(&(buyer, offer))
            || !is_the_writer_s(period, want, offers.get(&offer).copied(), shared)
        {
            return Err(ProductionProjectionError::State);
        }
        if want.bought_quantity == 0 {
            continue;
        }
        let order = FinalDemandOrder {
            order_id: want.order_id,
            demand_principal_id: want.principal_id,
            retailer_site_id: want.seller_site_id,
            good_id: want.good_id,
            unit_id: want.unit_id,
            ordered: want.bought_quantity,
            fulfilled: 0,
        };
        let id = OutboundOrderId::LocalFinalDemand(want.order_id);
        let purchase = PurchaseEscrow::new(
            id,
            buyer,
            AccountId::Site(want.seller_site_id),
            want.bought_quantity,
            want.unit_price,
        )
        .map_err(|_| ProductionProjectionError::State)?;
        if orders
            .final_orders
            .insert(want.order_id, (order.clone(), order))
            .is_some()
            || admissions.insert(id, purchase).is_some()
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(())
}
