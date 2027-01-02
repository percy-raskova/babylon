//! Machines on order at the opening (PER-370): a market policy that sets `equipment_on_order_at_opening` opens
//! each buying process with an order for the machines that age out in the first period (ADR371), run or idle.
//!
//! The order is the one the purchase decision would place at a close before the first period, under its own
//! identity for period 0, and on the same terms: what the policy's ceiling lets one period's order hold, what
//! the buyer's cash above its floor (and above the need of a period, where equipment is bought from free cash)
//! pays for, the maker chosen as any maker is chosen where that is asked, else the policy's own, and the money
//! the policy asks at the order (an escrow of the whole price, or nothing where equipment is paid at delivery,
//! with the advance where that is asked). Nothing else moves. Every number is whole.

use std::collections::{BTreeMap, BTreeSet};

use super::makers::Makers;
use super::{InstalledEquipmentCohort, InvestmentPolicy, ProductiveEquipment, Result};
use crate::{
    AccountId, CircuitAccounting, GoodId, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, MonetaryBook, MoneyTransferReceipt, OrderAccessMode, OrderRow,
    OutboundOrderId, PurchaseEscrow, SiteId, UnitId,
};
use babylon_kernel::currency::Currency;

/// Whether the catalog's market policy opens with machines on order.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.equipment_on_order_at_opening)
}

/// The machines of a process that age out in `period` (ADR371): each cohort usable by then whose service left is
/// no more than its nameplate at `rate` batches a machine, the age it takes in a period, run or idle.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(crate) fn ending(cohorts: &[InstalledEquipmentCohort], period: u64, rate: u64) -> Result<u64> {
    let mut ends = 0_u64;
    for cohort in cohorts {
        if cohort.usable_from_period > period {
            continue;
        }
        let nameplate = cohort
            .units
            .checked_mul(rate)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        if cohort.remaining_service_batches <= nameplate {
            ends = ends
                .checked_add(cohort.units)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
    }
    Ok(ends)
}

/// The whole units a free cash pays for at a price, no more than `wanted`; none at no price.
fn paid_for(cash: i128, price: Currency, wanted: u64) -> Result<u64> {
    let Some(units) = cash
        .checked_div(price.micro_units())
        .filter(|_| price.micro_units() > 0)
    else {
        return Ok(0);
    };
    u64::try_from(units.clamp(0, i128::from(wanted))).map_err(|_| MaterialCircuitError::Arithmetic)
}

/// One seller's product: the site, the good and the unit.
type Product = (SiteId, GoodId, UnitId);

/// What the opening's orders are read from, before any is placed.
struct Opening {
    offers: BTreeMap<Product, Currency>,
    /// Each site's need of a period, where the policy buys equipment from free cash (PER-379); else empty.
    need: BTreeMap<SiteId, i128>,
    /// The makers a buyer may choose, where any maker with stock may fill an order (PER-379); else none.
    makers: Option<Makers>,
    /// Whether one period's order is not held to the policy's units a period (PER-379).
    without_ceiling: bool,
}

impl Opening {
    fn read(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        content: &ProductiveEquipment,
    ) -> Result<Self> {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return Err(MaterialCircuitError::EquipmentInvariant);
        };
        let recurring = economy
            .recurring
            .as_ref()
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let offers: BTreeMap<Product, Currency> = recurring
            .offers
            .iter()
            .map(|row| ((row.site_id, row.good_id, row.unit_id), row.unit_price))
            .collect();
        Ok(Self {
            need: if super::need::asked_for(catalog) {
                super::need::of_sites(catalog, state)?
            } else {
                BTreeMap::new()
            },
            makers: if super::makers::asked_for(catalog) {
                Some(Makers::read(
                    catalog,
                    state,
                    content,
                    &offers,
                    &BTreeSet::new(),
                )?)
            } else {
                None
            },
            offers,
            without_ceiling: catalog
                .market_clearing
                .as_ref()
                .is_some_and(|policy| policy.equipment_without_opening_ceiling),
        })
    }

    /// The machines a process orders: those that age out in `period`, within one period's order.
    fn wanted(
        &self,
        p: &InvestmentPolicy,
        cohorts: &[InstalledEquipmentCohort],
        period: u64,
        rate: u64,
    ) -> Result<u64> {
        let mine = &cohorts[super::cohorts_for(cohorts, p.process_id)];
        let most = if self.without_ceiling {
            u64::MAX
        } else {
            p.maximum_purchase_per_period
        };
        Ok(ending(mine, period, rate)?.min(most))
    }

    /// The maker of a buyer's `want`, its price and the units the buyer's free cash admits of `wanted`: as any
    /// maker is chosen where that is asked, else the policy's own maker at its posted price.
    fn choose(
        &mut self,
        p: &InvestmentPolicy,
        want: Product,
        wanted: u64,
        cash: i128,
    ) -> Result<(SiteId, Currency, u64)> {
        let reckon = |price: Currency| -> Result<(u64, u64)> {
            let units = paid_for(cash, price, wanted)?;
            Ok((units, units))
        };
        if let Some(makers) = &mut self.makers {
            let chosen = makers.choose(want, false, reckon)?;
            makers.take((chosen.0, want.1, want.2), chosen.2)?;
            return Ok(chosen);
        }
        let price = *self
            .offers
            .get(&(p.supplier_site_id, want.1, want.2))
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        Ok((p.supplier_site_id, price, reckon(price)?.1))
    }

    /// A site's cash above the policy's floor and its need of a period.
    fn free_cash(&self, book: &MonetaryBook, p: &InvestmentPolicy, site: SiteId) -> Result<i128> {
        Ok(book
            .cash(AccountId::Site(site))?
            .micro_units()
            .saturating_sub(p.cash_floor.micro_units())
            .saturating_sub(self.need.get(&site).copied().unwrap_or(0))
            .max(0))
    }
}

/// Place the opening's machine orders on an opening state, where the market policy asks; the money transfers
/// they make, in order. A policy that does not ask changes nothing.
///
/// # Errors
/// `EquipmentInvariant` for an opening without money, a recurring economy, a buyer's maker or its price; the
/// limits of order principals; the book's refusals; `Arithmetic` on overflow.
pub fn order_equipment_at_opening(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
) -> Result<Vec<MoneyTransferReceipt>> {
    let mut transfers = Vec::new();
    let Some(content) = catalog.equipment_content().filter(|_| asked_for(catalog)) else {
        return Ok(transfers);
    };
    let period = state.period;
    let ordered_in = period
        .checked_sub(1)
        .ok_or(MaterialCircuitError::EquipmentInvariant)?;
    let mut opening = Opening::read(catalog, state, content)?;
    let at_delivery = super::delivery::asked_for(catalog);
    let advanced = super::advance::asked_for(catalog);
    let MaterialCircuitState {
        accounting,
        orders,
        capacity_reservations,
        final_demand_orders,
        service_orders,
        ..
    } = state;
    let CircuitAccounting::Monetary(economy) = accounting else {
        return Err(MaterialCircuitError::EquipmentInvariant);
    };
    let cohorts = &capacity_reservations.equipment.cohorts;
    let mut named: BTreeSet<_> = orders.iter().map(|order| order.order_id).collect();
    for p in &content.investment_policies {
        let (b, d) = content.definition(p.process_id)?;
        let wanted = opening.wanted(p, cohorts, period, d.batches_per_unit_per_period)?;
        if wanted == 0 {
            continue;
        }
        let cash = opening.free_cash(&economy.book, p, b.site_id)?;
        let want = (b.site_id, d.equipment_good_id, d.equipment_unit_id);
        let (supplier, price, admitted) = opening.choose(p, want, wanted, cash)?;
        if admitted == 0 {
            continue;
        }
        crate::transition::check_order_principal_limits(
            orders
                .len()
                .checked_add(1)
                .ok_or(MaterialCircuitError::Arithmetic)?,
            final_demand_orders.len(),
            service_orders.len(),
        )?;
        let order = OrderRow {
            order_id: super::equipment_purchase_order_id(ordered_in, p.process_id),
            access_mode: OrderAccessMode::CommoditySale,
            buyer_site_id: b.site_id,
            supplier_site_id: supplier,
            good_id: want.1,
            unit_id: want.2,
            ordered: admitted,
            shipped: 0,
            lost: 0,
            delivered: 0,
            realized: 0,
        };
        // An order paid at delivery reserves nothing: its money leaves when the maker sends (PER-379).
        if !at_delivery {
            transfers.push(economy.book.reserve_purchase(PurchaseEscrow::new(
                OutboundOrderId::Delivery(order.order_id),
                AccountId::Site(b.site_id),
                AccountId::Site(supplier),
                admitted,
                price,
            )?)?);
        }
        if advanced {
            super::advance::pay(&named, &mut economy.book, &order, price, &mut transfers)?;
        }
        named.insert(order.order_id);
        orders.push(order);
    }
    orders.sort_by_key(|order| order.order_id);
    Ok(transfers)
}

#[cfg(test)]
mod tests {
    use super::{ending, paid_for};
    use crate::{EquipmentCohortId, InstalledEquipmentCohort, ProcessId};
    use babylon_kernel::currency::Currency;

    fn cohort(
        id: u8,
        units: u64,
        remaining: u64,
        usable_from_period: u64,
    ) -> InstalledEquipmentCohort {
        InstalledEquipmentCohort {
            id: EquipmentCohortId::from_bytes([id; 32]),
            process_id: ProcessId::from_bytes([1; 32]),
            units,
            remaining_service_batches: remaining,
            usable_from_period,
        }
    }

    #[test]
    fn the_machines_ending_are_those_that_age_out_in_the_period_run_or_idle() {
        // Two machines at 2 batches each with 3 batches left age out; three with 300 left do not.
        let cohorts = [cohort(1, 2, 3, 1), cohort(2, 3, 300, 1)];
        assert_eq!(ending(&cohorts, 1, 2), Ok(2));
        // Order does not matter, and a cohort with exactly its nameplate left ends too.
        let later = [cohort(2, 3, 300, 1), cohort(1, 2, 4, 1)];
        assert_eq!(ending(&later, 1, 2), Ok(2));
        // A cohort not yet usable is left out.
        let installing = [cohort(1, 2, 3, 2), cohort(2, 3, 300, 1)];
        assert_eq!(ending(&installing, 1, 2), Ok(0));
    }

    #[test]
    fn free_cash_pays_for_whole_machines_up_to_those_wanted() {
        let price = Currency::from_micro_units(20);
        assert_eq!(paid_for(45, price, 5), Ok(2));
        assert_eq!(paid_for(450, price, 5), Ok(5));
        assert_eq!(paid_for(0, price, 5), Ok(0));
        assert_eq!(paid_for(45, Currency::from_micro_units(0), 5), Ok(0));
    }
}
