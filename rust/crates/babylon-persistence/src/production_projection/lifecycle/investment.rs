//! Actual funded equipment purchase claims are joined to captured supplier policy.
use super::super::equipment::Definitions;
use super::equipment_pay::Terms;
use super::{PeriodOrders, ProductionProjectionError, Result};
use babylon_material_circuit::EquipmentDefinition;
use babylon_material_circuit::{
    AccountId, AdjustmentReceipt, GoodId, InvestmentReceipt, MaterialCatalog, MaterialCircuitState,
    OrderAccessMode, OrderRow, OutboundOrderId, PurchaseEscrow, SiteId, SupplierRoute, UnitId,
};
use babylon_tick::material_world::MaterialTickReceipts;
use std::collections::{BTreeMap, BTreeSet};
pub(super) fn admit(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
    orders: &mut PeriodOrders,
    admissions: &mut BTreeMap<OutboundOrderId, PurchaseEscrow>,
) -> Result<()> {
    let Some(equipment) = super::super::equipment::get(catalog) else {
        return if receipt.investment.is_empty() {
            Ok(())
        } else {
            Err(ProductionProjectionError::State)
        };
    };
    let definitions = Definitions::new(equipment)?;
    let mut policies: BTreeMap<_, _> = equipment
        .investment_policies
        .iter()
        .map(|r| (r.process_id, r))
        .collect();
    let offers = super::offer_index(prior)?;
    let rules = OrderRules::of(catalog);
    for r in &receipt.investment {
        r.validate().map_err(|_| ProductionProjectionError::State)?;
        let policy = policies
            .remove(&r.process_id)
            .ok_or(ProductionProjectionError::State)?;
        let (binding, definition) = definitions.get(r.process_id)?;
        if r.period != prior.period
            || r.order_id
                != babylon_material_circuit::equipment_purchase_order_id(prior.period, r.process_id)
            || r.site_id != binding.site_id
            || !rules.is_a_maker(
                (r.site_id, r.supplier_site_id),
                policy.supplier_site_id,
                (definition.equipment_good_id, definition.equipment_unit_id),
            )
            || r.admitted_units > rules.most(policy.maximum_purchase_per_period)
            || Some(&r.unit_price)
                != offers.get(&(
                    r.supplier_site_id,
                    definition.equipment_good_id,
                    definition.equipment_unit_id,
                ))
            || orders.deliveries.contains_key(&r.order_id)
        {
            return Err(ProductionProjectionError::State);
        }
        if r.admitted_units > 0 {
            // An order paid at delivery reserves nothing when it is placed (PER-379): `equipment_pay` reads its
            // money.
            let escrow = !Terms::of(catalog).at_delivery;
            admit_positive(r, definition, orders, escrow.then_some(admissions))?;
        }
    }
    if !policies.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    money_uses(catalog, &definitions, receipt)
}
/// What each business did with its money (ADR463) is of a process that buys machines, of its own workplace, once a
/// process, and weighed against the least return the market policy names; without those terms there is none.
fn money_uses(
    catalog: &MaterialCatalog,
    definitions: &Definitions<'_>,
    receipt: &MaterialTickReceipts,
) -> Result<()> {
    let least = catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.growth_out_of_surplus)
        .map(|terms| terms.least_yearly_return_bps);
    let bought: BTreeSet<_> = receipt.investment.iter().map(|r| r.process_id).collect();
    let mut seen = BTreeSet::new();
    for row in &receipt.adjustments {
        let AdjustmentReceipt::MoneyUse(used) = row else {
            continue;
        };
        let (binding, _) = definitions.get(used.process_id)?;
        if Some(used.least_yearly_bps) != least
            || used.site_id != binding.site_id
            || !bought.contains(&used.process_id)
            || !seen.insert(used.process_id)
        {
            return Err(ProductionProjectionError::State);
        }
    }
    Ok(())
}
/// The ways by what a receipt names of them.
pub(super) fn ways_of(routes: &[SupplierRoute]) -> BTreeSet<(SiteId, SiteId, GoodId, UnitId)> {
    routes
        .iter()
        .map(|way| {
            (
                way.buyer_site_id,
                way.supplier_site_id,
                way.good_id,
                way.unit_id,
            )
        })
        .collect()
}
/// What the catalog's market policy lets an equipment order be: of the policy's own maker and within the
/// policy's units a period, or, where the policy asks, of any maker the buyer's site has a supply way to
/// (`equipment_from_any_maker`) and of as many units as were asked (`equipment_without_opening_ceiling`).
pub(super) struct OrderRules {
    /// The supply ways of the catalog's machines, where any maker may fill an order: the buyer, the maker, the good
    /// and the unit.
    pub(super) any_maker: Option<BTreeSet<(SiteId, SiteId, GoodId, UnitId)>>,
    pub(super) without_ceiling: bool,
}

impl OrderRules {
    fn of(catalog: &MaterialCatalog) -> Self {
        let policy = catalog.market_clearing.as_ref();
        Self {
            any_maker: policy
                .is_some_and(|policy| policy.equipment_from_any_maker)
                .then(|| ways_of(&catalog.supplier_routes)),
            without_ceiling: policy.is_some_and(|policy| policy.equipment_without_opening_ceiling),
        }
    }

    /// Whether the receipt's maker is one the writer could have chosen: the policy's own, or, where any maker
    /// fills an order, one the buyer's site has a supply way to for the machine and that is not the buyer.
    /// Which of them the writer chose is the receipt's to say.
    pub(super) fn is_a_maker(
        &self,
        (buyer, maker): (SiteId, SiteId),
        stored: SiteId,
        machine: (GoodId, UnitId),
    ) -> bool {
        let Some(ways) = &self.any_maker else {
            return maker == stored;
        };
        maker != buyer && ways.contains(&(buyer, maker, machine.0, machine.1))
    }

    /// The most units one period's order admits under the policy's ceiling, or any where it is set aside.
    pub(super) const fn most(&self, ceiling: u64) -> u64 {
        if self.without_ceiling {
            u64::MAX
        } else {
            ceiling
        }
    }
}

fn admit_positive(
    r: &InvestmentReceipt,
    definition: &EquipmentDefinition,
    orders: &mut PeriodOrders,
    admissions: Option<&mut BTreeMap<OutboundOrderId, PurchaseEscrow>>,
) -> Result<()> {
    let order = OrderRow {
        order_id: r.order_id,
        access_mode: OrderAccessMode::CommoditySale,
        buyer_site_id: r.site_id,
        supplier_site_id: r.supplier_site_id,
        good_id: definition.equipment_good_id,
        unit_id: definition.equipment_unit_id,
        ordered: r.admitted_units,
        shipped: 0,
        delivered: 0,
        realized: 0,
        lost: 0,
    };
    orders.deliveries.insert(r.order_id, (order.clone(), order));
    orders.after_outbound.insert(r.order_id);
    let Some(admissions) = admissions else {
        return Ok(());
    };
    let id = OutboundOrderId::Delivery(r.order_id);
    let purchase = PurchaseEscrow::new(
        id,
        AccountId::Site(r.site_id),
        AccountId::Site(r.supplier_site_id),
        r.admitted_units,
        r.unit_price,
    )
    .map_err(|_| ProductionProjectionError::State)?;
    if admissions.insert(id, purchase).is_some() {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}
