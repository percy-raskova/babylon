use super::admission::Request;
use super::kind;
use super::CommodityKind;
use super::GoodId;
use super::HouseholdServiceReceipt;
use super::MaterialCircuitError;
use super::MaterialCircuitState;
use super::Result;
use super::ServiceMarketReceipt;
use super::ServiceOrder;
use super::ServiceOutputReceipt;
use super::ServicePerformanceReceipt;
use super::ServiceStage;
use super::UnitId;
use crate::adjustment::RestingPriceReceipt;
use crate::clearing::MarketTable;
use crate::collection_funding::ServiceAdmissions;
use crate::custom::SharedCustom;
use crate::inventory;
use crate::inventory::InventoryLedger;
use crate::tiers::HouseholdLists;
use crate::valuation::CostClose;
use crate::SiteId;
use crate::{
    AccountId, CircuitAccounting, MoneyTransferReceipt, OutboundOrderId, ProductionCommitment,
};
use crate::{FinalDemandPrincipalId, MaterialCatalog, OrderId};
use crate::{HouseholdTierReceipt, HouseholdWantReceipt};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
type GrantKey = (AccountId, GoodId, UnitId);

/// Transient current-period grants. No field can be captured as durable service stock.
pub(crate) struct ServiceClose {
    pub(crate) collection_admissions: ServiceAdmissions,
    pub(crate) performance: Vec<ServicePerformanceReceipt>,
    pub(crate) household: Vec<HouseholdServiceReceipt>,
    pub(crate) markets: Vec<ServiceMarketReceipt>,
    pub(crate) outputs: Vec<ServiceOutputReceipt>,
    /// The service prices that rested at this close.
    pub(crate) rests: Vec<RestingPriceReceipt>,
    households: BTreeMap<GrantKey, u64>,
    /// What households were granted of their wants, used at the grant and never a need's supply.
    wants_used: BTreeMap<GrantKey, u64>,
    /// The requests of the period, kept for the stages of a market policy to admit.
    requests: Vec<Request>,
    donor: Option<FinalDemandPrincipalId>,
    /// What every household has still to buy this period; kept for the stages that buy wants.
    lists: HouseholdLists,
    /// What each provider of a household's shared product sees of its purse, the asks of the period's requests.
    custom: SharedCustom,
}
impl ServiceClose {
    pub(crate) fn new(
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        movements: &mut Vec<MoneyTransferReceipt>,
        donor: Option<FinalDemandPrincipalId>,
        lists: HouseholdLists,
        mut custom: SharedCustom,
    ) -> Result<Self> {
        let mut collection_admissions = ServiceAdmissions::capture_opening(state, donor)?;
        if catalog.market_clearing.is_some() {
            // The orders are admitted in their stages, when the output is known.
            let requests = super::admission::requests(catalog, state, &custom)?;
            super::admission::register_asks(state, &requests, &mut custom)?;
            return Ok(Self {
                collection_admissions,
                markets: super::market::capture(catalog, state)?,
                performance: vec![],
                outputs: vec![],
                rests: vec![],
                household: vec![],
                households: BTreeMap::new(),
                wants_used: BTreeMap::new(),
                requests,
                donor,
                lists,
                custom,
            });
        }
        let performance = super::admission::admit(catalog, state, movements)?;
        collection_admissions.capture_requests(&performance, donor);
        Ok(Self {
            collection_admissions,
            markets: super::market::capture(catalog, state)?,
            performance,
            outputs: vec![],
            rests: vec![],
            household: vec![],
            households: BTreeMap::new(),
            wants_used: BTreeMap::new(),
            requests: vec![],
            donor,
            lists,
            custom,
        })
    }
    /// The period's shared custom, its weights as they were opened before attendance was funded.
    pub(crate) fn custom(&self) -> &SharedCustom {
        &self.custom
    }
    /// The orders of this period that buy wants: the rows of `performance` that are no need's.
    pub(crate) fn want_orders(&self) -> BTreeSet<OrderId> {
        self.performance
            .iter()
            .map(|row| row.order_id)
            .filter(|&id| self.lists.is_want_order(id))
            .collect()
    }
    /// What each account wanted and bought of its wants, and in each tier, this period.
    pub(crate) fn tier_receipts(
        &self,
        period: u64,
    ) -> Result<(Vec<HouseholdWantReceipt>, Vec<HouseholdTierReceipt>)> {
        self.lists.receipts(period)
    }
    /// Bid for, price and fund the service orders of one stage. A no-op without a market policy.
    #[allow(
        clippy::too_many_arguments,
        reason = "the plan fixes this signature; the stage reads the catalog, the state, the stage's output and the period's books"
    )]
    pub(crate) fn admit_stage(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        phase: ServiceStage,
        potential: &InventoryLedger,
        costs: &CostClose,
        movements: &mut Vec<MoneyTransferReceipt>,
        markets: &mut MarketTable,
    ) -> Result<()> {
        if catalog.market_clearing.is_none() {
            return Ok(());
        }
        super::admission::admit_stage(
            catalog,
            state,
            &self.requests,
            (phase, potential),
            &mut self.performance,
            movements,
            (markets, costs, &mut self.lists, &mut self.custom),
        )
    }
    /// What buyers could fund at the posted prices, by market, for the stage's cap on batches.
    pub(crate) fn funded_at_quotes(
        &self,
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        phase: ServiceStage,
    ) -> Result<InventoryLedger> {
        super::admission::funded_at_quotes(
            catalog,
            state,
            &self.requests,
            phase,
            (&self.lists, &self.custom),
        )
    }
    /// The products of the stage that a household's shared request reaches; empty without share rows.
    pub(crate) fn open_to_carry(
        &self,
        catalog: &MaterialCatalog,
        phase: ServiceStage,
    ) -> Result<BTreeSet<(SiteId, GoodId, UnitId)>> {
        super::admission::carry_open(catalog, &self.requests, phase, &self.custom)
    }
    /// Cut the batches of each product open to a carry to what its admitted orders need, so that no batch
    /// is run, and no input or hour used up, for output nobody was admitted for.
    pub(crate) fn cut_to_admitted(
        &self,
        catalog: &MaterialCatalog,
        period: u64,
        open: &BTreeSet<(SiteId, GoodId, UnitId)>,
        (commitments, allocations): (&[ProductionCommitment], &mut [u64]),
    ) -> Result<()> {
        if open.is_empty() {
            return Ok(());
        }
        let mut admitted = BTreeMap::<(SiteId, GoodId, UnitId), u64>::new();
        for row in self.performance.iter().filter(|r| r.period == period) {
            let sum = admitted
                .entry((row.provider_site_id, row.good_id, row.unit_id))
                .or_default();
            *sum = sum
                .checked_add(row.admitted_quantity)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        for (commitment, batches) in commitments.iter().zip(allocations.iter_mut()) {
            let output = catalog
                .process_outputs
                .binary_search_by_key(&commitment.process_id, |o| o.process_id)
                .ok()
                .map(|i| &catalog.process_outputs[i])
                .ok_or(MaterialCircuitError::ProcessInvariant)?;
            let key = (output.site_id, output.good_id, output.unit_id);
            if open.contains(&key) {
                let needed = admitted
                    .get(&key)
                    .copied()
                    .unwrap_or(0)
                    .div_ceil(output.quantity_per_batch);
                *batches = (*batches).min(needed);
            }
        }
        Ok(())
    }
    pub(crate) fn allocate(
        &mut self,
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        commitments: &[ProductionCommitment],
        allocations: &mut [u64],
    ) -> Result<()> {
        let potential = potential_output(catalog, commitments, allocations)?;
        let due: Vec<_> = self
            .performance
            .iter()
            .filter(|r| potential.contains_key(&(r.provider_site_id, r.good_id, r.unit_id)))
            .map(|r| ServiceOrder {
                order_id: r.order_id,
                performance_period: r.period,
                provider_site_id: r.provider_site_id,
                buyer: r.buyer,
                good_id: r.good_id,
                unit_id: r.unit_id,
                quantity: r.admitted_quantity,
            })
            .collect();
        let granted =
            crate::transition::outbound::allocate_services(catalog, state, &due, &potential)?;
        for (order, quantity) in due.iter().zip(granted) {
            let i = self
                .performance
                .binary_search_by_key(&order.order_id, |r| r.order_id)
                .map_err(|_| MaterialCircuitError::ServiceInvariant)?;
            self.performance[i].performed_quantity = quantity;
        }
        Ok(())
    }
    pub(crate) fn handoff(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        phase: ServiceStage,
        costs: &mut CostClose,
        movements: &mut Vec<MoneyTransferReceipt>,
    ) -> Result<()> {
        let first = self.outputs.len();
        self.capture_outputs(catalog, state, phase, costs)?;
        let mut quantities = inventory::take_inventory(state);
        self.sell_grants(catalog, state, phase, costs, movements, &mut quantities)?;
        self.expire_outputs(first, costs, &mut quantities)?;
        self.credit_grants(catalog, phase, costs, &mut quantities)?;
        self.outputs
            .sort_by_key(|r| (r.site_id, r.good_id, r.unit_id));
        inventory::publish_inventory(state, quantities);
        Ok(())
    }
    fn capture_outputs(
        &mut self,
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        phase: ServiceStage,
        costs: &CostClose,
    ) -> Result<()> {
        let outputs: Vec<_> = catalog
            .process_outputs
            .iter()
            .filter_map(|r| match super::stage(catalog, r) {
                Ok(Some(s)) if s == phase => Some(Ok(r.clone())),
                Err(e) => Some(Err(e)),
                _ => None,
            })
            .collect::<Result<_>>()?;
        for output in outputs {
            let direct_cost = costs.service_carrying((
                AccountId::Site(output.site_id),
                output.good_id,
                output.unit_id,
            ));
            let produced_quantity = state
                .inventory
                .binary_search_by_key(&(output.site_id, output.good_id, output.unit_id), |r| {
                    (r.site_id, r.good_id, r.unit_id)
                })
                .ok()
                .map_or(0, |i| state.inventory[i].quantity);
            self.outputs.push(ServiceOutputReceipt {
                period: state.period,
                process_id: output.process_id,
                site_id: output.site_id,
                good_id: output.good_id,
                unit_id: output.unit_id,
                produced_quantity,
                allocated_quantity: 0,
                expired_quantity: 0,
                direct_cost,
                expired_cost: Currency::from_micro_units(0),
            });
            if let Some(market) = self
                .markets
                .binary_search_by_key(&(output.site_id, output.good_id, output.unit_id), |r| {
                    (r.site_id, r.good_id, r.unit_id)
                })
                .ok()
                .map(|i| &mut self.markets[i])
            {
                market.direct_cost = direct_cost;
            }
        }
        Ok(())
    }
    fn sell_grants(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        phase: ServiceStage,
        costs: &mut CostClose,
        movements: &mut Vec<MoneyTransferReceipt>,
        quantities: &mut InventoryLedger,
    ) -> Result<()> {
        for row in &mut self.performance {
            if !matches!(kind(catalog,row.good_id,row.unit_id)?,CommodityKind::PeriodService{stage:s} if s==phase)
            {
                continue;
            }
            let key = (row.provider_site_id, row.good_id, row.unit_id);
            let available = quantities.get(&key).copied().unwrap_or(0);
            costs.service_handoff(row, available)?;
            inventory::debit_inventory(
                quantities,
                key,
                row.performed_quantity,
                MaterialCircuitError::ServiceInvariant,
            )?;
            row.expired_quantity = row
                .admitted_quantity
                .checked_sub(row.performed_quantity)
                .ok_or(MaterialCircuitError::ServiceInvariant)?;
            if row.admitted_quantity > 0 {
                let CircuitAccounting::Monetary(e) = &mut state.accounting else {
                    return Err(MaterialCircuitError::MonetaryInvariant);
                };
                let id = OutboundOrderId::Service(row.order_id);
                if row.performed_quantity > 0 {
                    movements.push(e.book.settle_purchase(id, row.performed_quantity)?.transfer);
                }
                if row.expired_quantity > 0 {
                    movements.push(e.book.refund_purchase(id, row.expired_quantity)?.transfer);
                }
                e.book.retire_purchase(id)?;
            }
        }
        Ok(())
    }
    fn expire_outputs(
        &mut self,
        first: usize,
        costs: &mut CostClose,
        quantities: &mut InventoryLedger,
    ) -> Result<()> {
        // Finish every seller withdrawal before any buyer basis joins the same pool.
        for output in &mut self.outputs[first..] {
            let key = (output.site_id, output.good_id, output.unit_id);
            output.expired_quantity = quantities.remove(&key).unwrap_or(0);
            output.allocated_quantity = output
                .produced_quantity
                .checked_sub(output.expired_quantity)
                .ok_or(MaterialCircuitError::ServiceInvariant)?;
            let cost_key = (
                AccountId::Site(output.site_id),
                output.good_id,
                output.unit_id,
            );
            output.expired_cost = costs.service_carrying(cost_key);
            costs.expire_service(cost_key, output.expired_quantity)?;
            output.validate()?;
        }
        Ok(())
    }
    fn credit_grants(
        &mut self,
        catalog: &MaterialCatalog,
        phase: ServiceStage,
        costs: &mut CostClose,
        quantities: &mut InventoryLedger,
    ) -> Result<()> {
        for row in &self.performance {
            if !matches!(kind(catalog,row.good_id,row.unit_id)?,CommodityKind::PeriodService{stage:s} if s==phase)
            {
                continue;
            }
            if self.lists.is_want_order(row.order_id)
                && row.performed_quantity != row.admitted_quantity
            {
                // Under a market policy every admitted order is performed in full.
                return Err(MaterialCircuitError::ServiceInvariant);
            }
            costs.receive_service(row)?;
            match row.buyer {
                AccountId::Site(site) => inventory::credit_inventory(
                    quantities,
                    (site, row.good_id, row.unit_id),
                    row.performed_quantity,
                )?,
                AccountId::Household(_) => {
                    let grants = if self.lists.is_want_order(row.order_id) {
                        &mut self.wants_used
                    } else {
                        &mut self.households
                    };
                    let quantity = grants
                        .entry((row.buyer, row.good_id, row.unit_id))
                        .or_default();
                    *quantity = quantity
                        .checked_add(row.performed_quantity)
                        .ok_or(MaterialCircuitError::Arithmetic)?;
                }
                _ => return Err(MaterialCircuitError::ServiceInvariant),
            }
        }
        Ok(())
    }
    pub(crate) fn finish(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        costs: &mut CostClose,
    ) -> Result<()> {
        if catalog.market_clearing.is_some() {
            // Every stage has admitted its orders; the donor's requests are now complete.
            self.collection_admissions
                .capture_requests(&self.performance, self.donor);
        }
        let mut remaining: BTreeMap<GrantKey, u64> = state
            .inventory
            .iter()
            .filter(|r| super::is_service(catalog, r.good_id, r.unit_id))
            .map(|r| {
                (
                    (AccountId::Site(r.site_id), r.good_id, r.unit_id),
                    r.quantity,
                )
            })
            .collect();
        self.consume_households(catalog, state, costs, &mut remaining)?;
        for row in &self.performance {
            remaining
                .entry((row.buyer, row.good_id, row.unit_id))
                .or_default();
        }
        // Canonical order attributes used quantities while carrying costs remain a pooled exact basis.
        let mut performed = BTreeMap::<GrantKey, u64>::new();
        for r in &self.performance {
            let q = performed
                .entry((r.buyer, r.good_id, r.unit_id))
                .or_default();
            *q = q
                .checked_add(r.performed_quantity)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        let mut used = BTreeMap::new();
        for (key, total) in performed {
            let unused = remaining.get(&key).copied().unwrap_or(0);
            used.insert(
                key,
                total
                    .checked_sub(unused)
                    .ok_or(MaterialCircuitError::ServiceInvariant)?,
            );
            costs.expire_service(key, unused)?;
        }
        // A want is used at its grant: its rows take their performed quantity first, and the need
        // rows share what is left in order identity.
        for wants in [true, false] {
            for r in &mut self.performance {
                if self.lists.is_want_order(r.order_id) != wants {
                    continue;
                }
                let q = used
                    .get_mut(&(r.buyer, r.good_id, r.unit_id))
                    .ok_or(MaterialCircuitError::ServiceInvariant)?;
                if wants && *q < r.performed_quantity {
                    return Err(MaterialCircuitError::ServiceInvariant);
                }
                r.used_quantity = (*q).min(r.performed_quantity);
                *q -= r.used_quantity;
                r.unused_quantity = r.performed_quantity - r.used_quantity;
            }
        }
        let services: BTreeSet<_> = catalog
            .commodities
            .iter()
            .filter(|r| matches!(r.kind, CommodityKind::PeriodService { .. }))
            .map(|r| (r.good_id, r.unit_id))
            .collect();
        state
            .inventory
            .retain(|r| !services.contains(&(r.good_id, r.unit_id)));
        costs.clear_service_rows(&services)?;
        state
            .service_orders
            .retain(|r| r.performance_period != state.period);
        Ok(())
    }
    fn consume_households(
        &mut self,
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        costs: &mut CostClose,
        remaining: &mut BTreeMap<GrantKey, u64>,
    ) -> Result<()> {
        let CircuitAccounting::Monetary(e) = &state.accounting else {
            return Ok(());
        };
        let mut controlled = BTreeSet::new();
        // A want is used first: its part leaves the key's pool before the need reads its own.
        for (&key, &want) in &self.wants_used {
            let need = self.households.get(&key).copied().unwrap_or(0);
            let available = need
                .checked_add(want)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            costs.consume_service(key, available, want, false)?;
            remaining.insert(key, need);
        }
        if let Some(r) = &e.recurring {
            for need in &catalog.household_needs {
                if !super::is_service(catalog, need.good_id, need.unit_id) {
                    continue;
                }
                let cohort = r
                    .households
                    .binary_search_by_key(&need.principal_id, |r| r.principal_id)
                    .ok()
                    .map(|i| &r.households[i])
                    .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
                let required = need.required_quantity(cohort)?;
                let key = (
                    AccountId::Household(need.principal_id),
                    need.good_id,
                    need.unit_id,
                );
                let available = self.households.get(&key).copied().unwrap_or(0);
                let used = available.min(required);
                costs.consume_service(key, available, used, false)?;
                remaining.insert(key, available - used);
                controlled.insert(key);
                self.household.push(HouseholdServiceReceipt {
                    period: state.period,
                    principal_id: need.principal_id,
                    good_id: need.good_id,
                    unit_id: need.unit_id,
                    required_quantity: required,
                    performed_quantity: available,
                    satisfied_quantity: used,
                    unmet_quantity: required - used,
                    unused_quantity: available - used,
                });
            }
        }
        for (&key, &available) in &self.households {
            if !controlled.contains(&key) {
                costs.consume_service(key, available, available, true)?;
                remaining.insert(key, 0);
            }
        }
        self.household
            .sort_by_key(|r| (r.principal_id, r.good_id, r.unit_id));
        Ok(())
    }
    pub(crate) fn plan(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        priced: &MarketTable,
        next_period: u64,
    ) -> Result<()> {
        let owed = super::admission::owed_quantities(&self.performance, &self.requests)?;
        super::market::update(
            catalog,
            state,
            (&self.performance, priced, &owed),
            &mut self.markets,
            next_period,
            &mut self.rests,
        )
    }
    /// Rule A5: plan the placed services again from their business buyers' orders, after the makers of
    /// goods have planned. Called only when the catalog asks.
    pub(crate) fn plan_through_the_chain(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        priced: &MarketTable,
        next_period: u64,
    ) -> Result<()> {
        let owed = super::admission::owed_quantities(&self.performance, &self.requests)?;
        super::chain::plan(
            catalog,
            state,
            (priced, &owed),
            &mut self.markets,
            next_period,
        )?;
        Ok(())
    }
}

/// What the stage's providers could produce from these batches, by product.
pub(crate) fn potential_output(
    catalog: &MaterialCatalog,
    commitments: &[ProductionCommitment],
    allocations: &[u64],
) -> Result<InventoryLedger> {
    let mut potential = InventoryLedger::new();
    for (c, q) in commitments.iter().zip(allocations.iter()) {
        let output = catalog
            .process_outputs
            .binary_search_by_key(&c.process_id, |o| o.process_id)
            .ok()
            .map(|i| &catalog.process_outputs[i])
            .ok_or(MaterialCircuitError::ProcessInvariant)?;
        potential.insert(
            (output.site_id, output.good_id, output.unit_id),
            q.checked_mul(output.quantity_per_batch)
                .ok_or(MaterialCircuitError::Arithmetic)?,
        );
    }
    Ok(potential)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clearing::limit_fixture;

    #[test]
    fn a_need_and_a_want_past_the_largest_quantity_are_refused() {
        let (catalog, recurring) = limit_fixture::world();
        let state = limit_fixture::state_of(recurring);
        let mut costs = CostClose::new(&state, &catalog);
        let key = (
            AccountId::Site(limit_fixture::site(7)),
            limit_fixture::good(1),
            limit_fixture::units(),
        );
        let mut close = ServiceClose {
            collection_admissions: ServiceAdmissions::default(),
            performance: vec![],
            household: vec![],
            markets: vec![],
            outputs: vec![],
            rests: vec![],
            households: BTreeMap::from([(key, u64::MAX)]),
            wants_used: BTreeMap::from([(key, 1)]),
            requests: vec![],
            donor: None,
            lists: HouseholdLists::default(),
            custom: SharedCustom::default(),
        };
        let result = close.consume_households(&catalog, &state, &mut costs, &mut BTreeMap::new());
        assert_eq!(result, Err(MaterialCircuitError::Arithmetic));
    }
}
