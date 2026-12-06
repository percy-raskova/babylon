//! Cash-limited ordinary purchases; replacement and expansion are decision evidence.
use super::makers::Makers;
use super::InvestmentPolicy;
use super::InvestmentReceipt;
use super::MaterialCircuitError;
use super::MaterialCircuitState;
use super::ProcessId;
use super::ProductiveEquipment;
use super::Result;
use crate::inventory::InventoryLedger;
use crate::portfolio::CompanyInvestment;
use crate::valuation::CostClose;
use crate::{
    AccountId, CircuitAccounting, EquipmentPosition, MaterialCatalog, MonetaryBook,
    MoneyTransferReceipt, OrderAccessMode, OrderId, OrderRow, OutboundOrderId, ProcessOutput,
    ProductionDemandPolicy, PurchaseEscrow,
};
use babylon_kernel::currency::Currency;

use super::InstalledEquipmentCohort;
use crate::GoodId;
use crate::SiteId;
use crate::UnitId;
use babylon_kernel::content_digest;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
/// Stable ordinary equipment-purchase principal for one process and period.
#[must_use]
pub fn equipment_purchase_order_id(period: u64, process: ProcessId) -> OrderId {
    let mut b = b"babylon.equipment-purchase.v1\0".to_vec();
    b.extend_from_slice(&period.to_be_bytes());
    b.extend_from_slice(&process.as_bytes());
    OrderId::from_bytes(content_digest::sha256_of(&b))
}
fn sum(mut rows: impl Iterator<Item = u64>) -> Result<u64> {
    rows.try_fold(0_u64, |n, v| {
        n.checked_add(v).ok_or(MaterialCircuitError::Arithmetic)
    })
}
fn add<K: Ord>(map: &mut BTreeMap<K, u64>, key: K, value: u64) -> Result<()> {
    let n = map.entry(key).or_default();
    *n = n
        .checked_add(value)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(())
}
/// The machines a plan aims to hold: `ceil(planned / batches_per_unit)`, or the replacement target where that is
/// more; capped at the policy's most machines unless `without_ceiling`. A reach past the plan is added to it.
fn aim(without_ceiling: bool, planned: u64, batches_per_unit: u64, p: &InvestmentPolicy) -> u64 {
    let wanted = planned
        .div_ceil(batches_per_unit)
        .max(p.replacement_target_units);
    if without_ceiling {
        wanted
    } else {
        wanted.min(p.maximum_installed_units)
    }
}
/// Machines no more than `most` where there is a most (PER-378, machines follow the staff).
fn within(most: Option<u64>, machines: u64) -> u64 {
    most.map_or(machines, |most| machines.min(most))
}
/// Whether a process may aim past its plan (PER-379, accumulation): its plan is some batches and no fewer than
/// its installed equipment runs, and its output on hand above its accepted orders is within its buffer.
fn at_its_bound_and_sold(planned: u64, capacity: u64, unsold: u64, buffer: u64) -> bool {
    super::surplus::at_bound(planned, capacity) && unsold <= buffer
}
/// The whole machines a surplus pays for at a price; none at no price or no surplus.
fn machines_paid_for(surplus: i128, price: Currency) -> Result<u64> {
    if surplus <= 0 || price.micro_units() <= 0 {
        return Ok(0);
    }
    u64::try_from(surplus / price.micro_units()).map_err(|_| MaterialCircuitError::Arithmetic)
}
/// What one process's reach past its plan is read from.
struct Reach {
    site: SiteId,
    planned: u64,
    capacity: u64,
    output: (SiteId, GoodId, UnitId),
    buffer: u64,
    price: Option<Currency>,
}
struct Evidence {
    period: u64,
    stock: InventoryLedger,
    observed_stock: InventoryLedger,
    inbound: InventoryLedger,
    accepted: InventoryLedger,
    pending: BTreeMap<ProcessId, u64>,
    outputs: BTreeMap<ProcessId, ProcessOutput>,
    plans: BTreeMap<ProcessId, ProductionDemandPolicy>,
    offers: BTreeMap<(SiteId, GoodId, UnitId), Currency>,
    earnings: BTreeMap<SiteId, i128>,
    /// Each site's need of a period, where the policy buys equipment from free cash (PER-379); else empty.
    need: BTreeMap<SiteId, i128>,
    /// The makers a buyer may choose, where any maker with stock may fill an order (PER-379); else none, and
    /// the order goes to the maker of the policy.
    makers: Option<Makers>,
    /// Whether the policy's most machines is not read (PER-379): the plan and the replacement target set the aim.
    without_ceiling: bool,
    /// Whether a process at its equipment's bound that sold what it made aims past its plan (PER-379).
    from_surplus: bool,
    /// Each site's net income of the closed period not yet aimed at machines, where `from_surplus`.
    surplus: BTreeMap<SiteId, i128>,
    /// Whether the expansion is paid from the fund set aside before the owners were paid (PER-370).
    from_fund: bool,
    /// Where the market policy orders machines ahead (PER-370), the periods within which a machine the plan uses
    /// up counts as not held.
    ahead: Option<u64>,
    /// Where machines follow the staff (PER-378), the most machines each process with labour may aim to hold.
    workable: Option<BTreeMap<ProcessId, u64>>,
}
impl Evidence {
    /// The price a machine is reckoned at before a maker is chosen: the cheapest posted to the buyer by a
    /// maker it has a way to, or its dealt maker's where the order goes to that one.
    fn reckoning_price(
        &self,
        p: &InvestmentPolicy,
        want: (SiteId, GoodId, UnitId),
    ) -> Option<Currency> {
        match &self.makers {
            Some(makers) => makers.cheapest(want),
            None => self
                .offers
                .get(&(p.supplier_site_id, want.1, want.2))
                .copied(),
        }
    }
    /// The machines a process aims at beyond its plan's: as many as its site's net income of the period pays
    /// for at `price`, after the site's processes before it, where the process stands at its bound and sold
    /// what it made; else none.
    fn rise(&mut self, costs: &CostClose, reach: &Reach) -> Result<u64> {
        let Some(price) = reach.price else {
            return Ok(0);
        };
        let unsold = self
            .observed_stock
            .get(&reach.output)
            .copied()
            .unwrap_or(0)
            .saturating_sub(self.accepted.get(&reach.output).copied().unwrap_or(0));
        if !self.from_surplus
            || !at_its_bound_and_sold(reach.planned, reach.capacity, unsold, reach.buffer)
        {
            return Ok(0);
        }
        let left = match self.surplus.entry(reach.site) {
            std::collections::btree_map::Entry::Occupied(row) => row.into_mut(),
            std::collections::btree_map::Entry::Vacant(row) => {
                row.insert(costs.period_surplus(reach.site)?.micro_units())
            }
        };
        let units = machines_paid_for(*left, price)?;
        *left -= i128::from(units)
            .checked_mul(price.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(units)
    }
    /// The machines a process aims to hold: those its plan needs, or its replacement target where that is more,
    /// and no more than the policy's most machines unless the market policy sets that ceiling aside.
    /// Where machines follow the staff, no more than its staff can work.
    fn target(&self, planned: u64, batches_per_unit: u64, p: &InvestmentPolicy) -> u64 {
        within(
            self.most(p),
            aim(self.without_ceiling, planned, batches_per_unit, p),
        )
    }
    /// The replacement target a process asks for: the policy's, or where machines follow the staff no more than
    /// its staff can work.
    fn replacement_target(&self, p: &InvestmentPolicy) -> u64 {
        within(self.most(p), p.replacement_target_units)
    }
    /// The most machines a process's staff can work, where machines follow the staff and it has labour.
    fn most(&self, p: &InvestmentPolicy) -> Option<u64> {
        self.workable
            .as_ref()
            .and_then(|workable| workable.get(&p.process_id))
            .copied()
    }
    fn new(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        content: &ProductiveEquipment,
        position: &EquipmentPosition,
        withdrawn: &BTreeSet<OrderId>,
    ) -> Result<Self> {
        let stock: InventoryLedger = state
            .inventory
            .iter()
            .map(|r| ((r.site_id, r.good_id, r.unit_id), r.quantity))
            .collect();
        let CircuitAccounting::Monetary(m) = &state.accounting else {
            return Err(MaterialCircuitError::EquipmentInvariant);
        };
        let mut result = Self {
            period: state.period,
            observed_stock: stock.clone(),
            stock,
            inbound: BTreeMap::new(),
            accepted: crate::clearing::sale_commitments(state)?,
            pending: BTreeMap::new(),
            outputs: catalog
                .process_outputs
                .iter()
                .map(|r| (r.process_id, r.clone()))
                .collect(),
            plans: m
                .recurring
                .iter()
                .flat_map(|r| r.production.iter())
                .map(|r| (r.process_id, r.clone()))
                .collect(),
            offers: m
                .recurring
                .iter()
                .flat_map(|r| r.offers.iter())
                .map(|r| ((r.site_id, r.good_id, r.unit_id), r.unit_price))
                .collect(),
            earnings: BTreeMap::new(),
            need: if super::need::asked_for(catalog) {
                super::need::of_sites(catalog, state)?
            } else {
                BTreeMap::new()
            },
            makers: None,
            without_ceiling: catalog
                .market_clearing
                .as_ref()
                .is_some_and(|policy| policy.equipment_without_opening_ceiling),
            from_surplus: super::surplus::asked_for(catalog),
            surplus: BTreeMap::new(),
            from_fund: super::fund::asked_for(catalog),
            ahead: super::ahead::asked_for(catalog).then_some(super::ahead::AHEAD_PERIODS),
            workable: if super::staff::asked_for(catalog) {
                Some(super::staff::workable(catalog, state, content)?)
            } else {
                None
            },
        };
        if super::makers::asked_for(catalog) {
            result.makers = Some(Makers::read(catalog, state, content, &result.offers)?);
        }
        for pending in &position.pending {
            add(&mut result.pending, pending.process_id, pending.units)?;
        }
        for o in &state.orders {
            // An order whose unsent units are about to be withdrawn counts for what was sent of it.
            let standing = if withdrawn.contains(&o.order_id) {
                o.shipped
            } else {
                o.ordered
            };
            let pending = standing
                .checked_sub(o.delivered)
                .and_then(|n| n.checked_sub(o.lost))
                .ok_or(MaterialCircuitError::EquipmentInvariant)?;
            add(
                &mut result.inbound,
                (o.buyer_site_id, o.good_id, o.unit_id),
                pending,
            )?;
        }
        let mut pledges = result.accepted.clone();
        super::choice::protect_sales(&mut result.stock, &mut pledges);
        super::choice::protect_sales(&mut result.inbound, &mut pledges);
        Ok(result)
    }
    fn position(
        &mut self,
        content: &ProductiveEquipment,
        installed_units: &[InstalledEquipmentCohort],
        p: &InvestmentPolicy,
        target: u64,
    ) -> Result<Position> {
        let (b, d) = content.definition(p.process_id)?;
        let key = (b.site_id, d.equipment_good_id, d.equipment_unit_id);
        let mine = &installed_units[super::cohorts_for(installed_units, p.process_id)];
        let installed = sum(mine.iter().map(|c| c.units))?;
        // Ordered ahead (PER-370): the machines the plan ends within the next periods are not held.
        let ending = if let Some(periods) = self.ahead {
            super::ahead::ending_within(
                mine,
                self.period,
                periods,
                d.batches_per_unit_per_period,
                self.plans
                    .get(&p.process_id)
                    .map_or(0, |plan| plan.planned_batches),
            )?
        } else {
            0
        };
        let pending = self.pending.get(&p.process_id).copied().unwrap_or(0);
        let used = installed
            .saturating_sub(ending)
            .checked_add(pending)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let need = target.saturating_sub(used);
        let stock = self.stock.entry(key).or_default();
        let on_hand = (*stock).min(need);
        *stock -= on_hand;
        let inbound = self.inbound.entry(key).or_default();
        let incoming = (*inbound).min(need - on_hand);
        *inbound -= incoming;
        let total = used
            .checked_add(on_hand)
            .and_then(|n| n.checked_add(incoming))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(Position {
            installed,
            pending,
            on_hand,
            incoming,
            total,
        })
    }
}
/// The units asked to replace and then to expand, of a replacement target, a target and what is held towards it. One period's
/// order is of no more than the policy's units a period, unless the opening's ceilings are set aside.
fn asked(
    without_ceiling: bool,
    p: &InvestmentPolicy,
    (replace_to, target): (u64, u64),
    held: u64,
) -> Result<(u64, u64)> {
    let most = if without_ceiling {
        u64::MAX
    } else {
        p.maximum_purchase_per_period
    };
    let replacement = replace_to.saturating_sub(held).min(most);
    let expansion = target
        .saturating_sub(
            held.checked_add(replacement)
                .ok_or(MaterialCircuitError::Arithmetic)?,
        )
        .min(most - replacement);
    Ok((replacement, expansion))
}
/// What a site's expansion may spend and the part of it one process may: its earnings after its owners were
/// paid and the policy's fraction of them, or, where the market policy asks for the fund (PER-370), whole, the
/// fund the site set aside before its owners were paid or its retained earnings after they were paid where
/// those are more: what earlier closes kept and no loss has taken since.
fn earnings(
    from_fund: bool,
    p: &InvestmentPolicy,
    costs: &CostClose,
    site: SiteId,
) -> Result<(i128, i128)> {
    if from_fund {
        let saved = costs
            .fund(AccountId::Site(site))
            .max(costs.investment_earnings(site)?)
            .micro_units();
        return Ok((saved, saved));
    }
    let eligible = costs.investment_earnings(site)?.micro_units();
    // Bounded bps and positive eligible make each term and their sum <= eligible.
    let fraction = eligible / 10000 * i128::from(p.expansion_earnings_fraction_bps)
        + (eligible % 10000) * i128::from(p.expansion_earnings_fraction_bps) / 10000;
    Ok((eligible, fraction))
}
/// What each site's standing plans ask of machines beyond those it holds, has on order and replaces, at the
/// price the decision reckons a machine at, and the highest cash floor of its equipment policies (PER-370).
/// It is read as the equipment decision of this close will read it: the units of last close's orders that
/// their makers did not send are not on order where any maker may fill an order, for the decision withdraws
/// them first.
///
/// # Errors
/// `EquipmentInvariant` for a process without a definition; `Arithmetic` on overflow.
pub(super) fn plan_needs(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, (i128, Currency)>> {
    let mut needs = BTreeMap::new();
    let Some(content) = catalog.equipment_content() else {
        return Ok(needs);
    };
    let withdrawn: BTreeSet<OrderId> = match state.period.checked_sub(1) {
        Some(last) if super::makers::asked_for(catalog) => content
            .investment_policies
            .iter()
            .map(|p| equipment_purchase_order_id(last, p.process_id))
            .collect(),
        _ => BTreeSet::new(),
    };
    let position = super::position(state);
    let mut evidence = Evidence::new(catalog, state, content, position, &withdrawn)?;
    for p in &content.investment_policies {
        let (b, d) = content.definition(p.process_id)?;
        let planned = evidence
            .plans
            .get(&p.process_id)
            .map_or(0, |r| r.planned_batches);
        let target = evidence.target(planned, d.batches_per_unit_per_period, p);
        let held = evidence.position(content, &position.cohorts, p, target)?;
        let replace_to = evidence.replacement_target(p);
        let (_, expansion) = asked(
            evidence.without_ceiling,
            p,
            (replace_to, target),
            held.total,
        )?;
        let want = (b.site_id, d.equipment_good_id, d.equipment_unit_id);
        let price = evidence
            .reckoning_price(p, want)
            .map_or(0, |price| price.micro_units().max(0));
        let cost = i128::from(expansion)
            .checked_mul(price)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let row = needs.entry(b.site_id).or_insert((0_i128, p.cash_floor));
        row.0 = row
            .0
            .checked_add(cost)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        row.1 = row.1.max(p.cash_floor);
    }
    Ok(needs)
}
struct Position {
    installed: u64,
    pending: u64,
    on_hand: u64,
    incoming: u64,
    total: u64,
}
fn decision(
    content: &ProductiveEquipment,
    position: &EquipmentPosition,
    p: &InvestmentPolicy,
    evidence: &mut Evidence,
    book: &MonetaryBook,
    costs: &CostClose,
    portfolios: &CompanyInvestment,
) -> Result<InvestmentReceipt> {
    let (b, d) = content.definition(p.process_id)?;
    let cohorts = &position.cohorts;
    let plan = evidence.plans.get(&p.process_id);
    let planned = plan.map_or(0, |r| r.planned_batches);
    let buffer = plan.map_or(0, |r| r.output_buffer);
    let output = evidence
        .outputs
        .get(&p.process_id)
        .ok_or(MaterialCircuitError::EquipmentInvariant)?;
    let key = (b.site_id, output.good_id, output.unit_id);
    let machine = (d.equipment_good_id, d.equipment_unit_id);
    let reach = Reach {
        site: b.site_id,
        planned,
        capacity: super::surplus::runs(cohorts, p.process_id, d.batches_per_unit_per_period)?,
        output: key,
        buffer,
        price: evidence.reckoning_price(p, (b.site_id, machine.0, machine.1)),
    };
    let target = evidence
        .target(planned, d.batches_per_unit_per_period, p)
        .checked_add(evidence.rise(costs, &reach)?)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let position = evidence.position(content, cohorts, p, target)?;
    let replace_to = evidence.replacement_target(p);
    let (replacement, requested) = asked(
        evidence.without_ceiling,
        p,
        (replace_to, target),
        position.total,
    )?;
    let (eligible, fraction) = earnings(evidence.from_fund, p, costs, b.site_id)?;
    let available = *evidence.earnings.entry(b.site_id).or_insert(eligible);
    let budget = available.min(fraction);
    let cash = book
        .cash(AccountId::Site(b.site_id))?
        .micro_units()
        .saturating_sub(p.cash_floor.micro_units())
        .saturating_sub(evidence.need.get(&b.site_id).copied().unwrap_or(0))
        .max(0);
    // The units of a price: what the budget expands by, and what the cash admits of what is wanted.
    let reckon = |price: Currency| -> Result<(u64, (u64, u64))> {
        let expansion = u64::try_from((budget / price.micro_units()).min(i128::from(requested)))
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let desired = portfolios.desired(b.site_id, p.process_id, replacement, expansion, price)?;
        let admitted = u64::try_from((cash / price.micro_units()).min(i128::from(desired)))
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        Ok((admitted, (expansion, admitted)))
    };
    let (supplier, price, (expansion, admitted)) = if let Some(makers) = &mut evidence.makers {
        let chosen = makers.choose((b.site_id, machine.0, machine.1), reckon)?;
        makers.take((chosen.0, machine.0, machine.1), chosen.2 .1)?;
        chosen
    } else {
        let price = *evidence
            .offers
            .get(&(p.supplier_site_id, machine.0, machine.1))
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        (p.supplier_site_id, price, reckon(price)?.1)
    };
    let spent = i128::from(admitted.saturating_sub(replacement))
        .checked_mul(price.micro_units())
        .ok_or(MaterialCircuitError::Arithmetic)?;
    evidence.earnings.insert(
        b.site_id,
        available
            .checked_sub(spent)
            .ok_or(MaterialCircuitError::Arithmetic)?,
    );
    let row = InvestmentReceipt {
        period: evidence.period,
        order_id: equipment_purchase_order_id(evidence.period, p.process_id),
        process_id: p.process_id,
        site_id: b.site_id,
        supplier_site_id: supplier,
        installed_units: position.installed,
        pending_units: position.pending,
        on_hand_units: position.on_hand,
        outstanding_inbound_units: position.incoming,
        captured_plan_batches: planned,
        accepted_output_orders: evidence.accepted.get(&key).copied().unwrap_or(0),
        output_stock: evidence.observed_stock.get(&key).copied().unwrap_or(0),
        output_buffer: buffer,
        replacement_requested_units: replacement,
        expansion_requested_units: expansion,
        admitted_units: admitted,
        unit_price: price,
        free_cash: Currency::from_micro_units(cash),
        earnings_budget: Currency::from_micro_units(budget),
    };
    row.validate()?;
    Ok(row)
}
pub(crate) fn invest(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    costs: &CostClose,
    transfers: &mut Vec<MoneyTransferReceipt>,
    portfolios: &CompanyInvestment,
) -> Result<Vec<InvestmentReceipt>> {
    let Some(content) = catalog.equipment_content() else {
        return Ok(vec![]);
    };
    if content.investment_policies.is_empty() {
        return Ok(vec![]);
    }
    if super::makers::asked_for(catalog) {
        super::makers::withdraw_unsent(content, state, transfers)?;
    }
    let position = super::position(state).clone();
    let mut evidence = Evidence::new(catalog, state, content, &position, &BTreeSet::new())?;
    let CircuitAccounting::Monetary(m) = &mut state.accounting else {
        return Err(MaterialCircuitError::EquipmentInvariant);
    };
    let at_delivery = super::delivery::asked_for(catalog);
    let advanced = super::advance::asked_for(catalog);
    let mut receipts = Vec::with_capacity(content.investment_policies.len());
    for p in &content.investment_policies {
        let row = decision(
            content,
            &position,
            p,
            &mut evidence,
            &m.book,
            costs,
            portfolios,
        )?;
        if row.admitted_units > 0 {
            crate::transition::check_order_principal_limits(
                state
                    .orders
                    .len()
                    .checked_add(1)
                    .ok_or(MaterialCircuitError::Arithmetic)?,
                state.final_demand_orders.len(),
                state.service_orders.len(),
            )?;
            let (_, d) = content.definition(p.process_id)?;
            // An order paid at delivery reserves nothing: its money leaves when the maker sends (PER-379).
            if !at_delivery {
                transfers.push(m.book.reserve_purchase(PurchaseEscrow::new(
                    OutboundOrderId::Delivery(row.order_id),
                    AccountId::Site(row.site_id),
                    AccountId::Site(row.supplier_site_id),
                    row.admitted_units,
                    row.unit_price,
                )?)?);
            }
            let order = OrderRow {
                order_id: row.order_id,
                access_mode: OrderAccessMode::CommoditySale,
                buyer_site_id: row.site_id,
                supplier_site_id: row.supplier_site_id,
                good_id: d.equipment_good_id,
                unit_id: d.equipment_unit_id,
                ordered: row.admitted_units,
                shipped: 0,
                lost: 0,
                delivered: 0,
                realized: 0,
            };
            // Where the policy asks, the buyer advances a part of the price to the maker now (PER-379).
            if advanced {
                super::advance::pay(
                    &state.orders,
                    &mut m.book,
                    &order,
                    row.unit_price,
                    transfers,
                )?;
            }
            state.orders.push(order);
        }
        receipts.push(row);
    }
    state.orders.sort_by_key(|o| o.order_id);
    Ok(receipts)
}

#[cfg(test)]
mod tests {
    use super::{aim, asked, at_its_bound_and_sold, machines_paid_for, within};
    use crate::{InvestmentPolicy, ProcessId, SiteId};
    use babylon_kernel::currency::Currency;

    /// A policy that replaces up to two machines and was written with two as the most.
    fn policy() -> InvestmentPolicy {
        InvestmentPolicy {
            process_id: ProcessId::from_bytes([1; 32]),
            supplier_site_id: SiteId::from_bytes([2; 32]),
            replacement_target_units: 2,
            maximum_installed_units: 2,
            maximum_purchase_per_period: 1,
            expansion_earnings_fraction_bps: 10_000,
            cash_floor: Currency::from_micro_units(0),
        }
    }

    #[test]
    fn a_process_reaches_past_its_plan_only_at_its_bound_with_its_output_sold() {
        // Ten batches planned of ten the machines run, three units unsold of a buffer of three.
        assert!(at_its_bound_and_sold(10, 10, 3, 3));
        assert!(
            !at_its_bound_and_sold(9, 10, 3, 3),
            "a plan under the bound"
        );
        assert!(
            !at_its_bound_and_sold(10, 10, 4, 3),
            "output past the buffer"
        );
        assert!(!at_its_bound_and_sold(0, 0, 0, 0), "no plan");
    }

    #[test]
    fn one_periods_order_is_within_the_policys_units_unless_the_ceilings_are_set_aside() {
        // Five aimed at and none held: two to replace and three to expand, of which the policy lets one.
        let replace_to = policy().replacement_target_units;
        assert_eq!(asked(false, &policy(), (replace_to, 5), 0), Ok((1, 0)));
        assert_eq!(asked(true, &policy(), (replace_to, 5), 0), Ok((2, 3)));
    }

    #[test]
    fn machines_that_follow_the_staff_ask_for_no_more_than_it_can_work() {
        // The staff can work one machine: the aim of five and the replacement target of two fall to one, so one
        // is replaced and none is added; with no cap the whole is asked for.
        let p = policy();
        let aimed = aim(true, 5, 1, &p);
        assert_eq!(aimed, 5);
        let (replace_to, target) = (
            within(Some(1), p.replacement_target_units),
            within(Some(1), aimed),
        );
        assert_eq!((replace_to, target), (1, 1));
        assert_eq!(asked(true, &p, (replace_to, target), 0), Ok((1, 0)));
        assert_eq!(
            asked(true, &p, (within(None, 2), within(None, aimed)), 0),
            Ok((2, 3))
        );
        // A staff that can work none asks for none.
        assert_eq!(
            asked(true, &p, (within(Some(0), 2), within(Some(0), aimed)), 0),
            Ok((0, 0))
        );
    }

    #[test]
    fn a_surplus_pays_for_whole_machines() {
        let price = Currency::from_micro_units(40);
        assert_eq!(machines_paid_for(119, price), Ok(2));
        assert_eq!(machines_paid_for(39, price), Ok(0));
        assert_eq!(machines_paid_for(-5, price), Ok(0));
        assert_eq!(machines_paid_for(119, Currency::from_micro_units(0)), Ok(0));
    }

    #[test]
    fn the_ceiling_caps_the_aim_of_a_plan_past_it() {
        // Seven batches at two a machine need four machines.
        assert_eq!(aim(false, 7, 2, &policy()), 2);
    }

    #[test]
    fn without_the_ceiling_the_plan_sets_the_aim() {
        assert_eq!(aim(true, 7, 2, &policy()), 4);
    }

    #[test]
    fn a_small_plan_aims_at_the_replacement_target_either_way() {
        assert_eq!(aim(false, 1, 2, &policy()), 2);
        assert_eq!(aim(true, 1, 2, &policy()), 2);
    }
}
