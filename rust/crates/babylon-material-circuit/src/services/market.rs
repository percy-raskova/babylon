use super::GoodId;
use super::MaterialCircuitError;
use super::MaterialCircuitState;
use super::Result;
use super::ServiceMarketReceipt;
use super::ServicePerformanceReceipt;
use super::ServicePriceDecision;
use super::UnitId;
use crate::adjustment::{self, AdjustmentRule, RestingPriceReceipt};
use crate::clearing::{MarketMoment, MarketTable};
use crate::MaterialCatalog;
use crate::ProcessId;
use crate::ProductionDemandPolicy;
use crate::SiteId;
use crate::{CircuitAccounting, CommodityKind, PricePolicy, ServiceOrder, ServiceStage};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;

type MarketKey = (SiteId, GoodId, UnitId);

pub(super) fn capture(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<Vec<ServiceMarketReceipt>> {
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        return Ok(vec![]);
    };
    let Some(r) = &e.recurring else {
        return Ok(vec![]);
    };
    let mut markets = Vec::new();
    for output in &catalog.process_outputs {
        if super::stage(catalog, output)?.is_none() {
            continue;
        }
        let offer = r
            .offers
            .binary_search_by_key(&(output.site_id, output.good_id, output.unit_id), |r| {
                (r.site_id, r.good_id, r.unit_id)
            })
            .ok()
            .map(|i| &r.offers[i])
            .ok_or(MaterialCircuitError::PurchaseInvariant)?;
        markets.push(ServiceMarketReceipt {
            period: state.period,
            next_period: 0,
            process_id: output.process_id,
            site_id: output.site_id,
            good_id: output.good_id,
            unit_id: output.unit_id,
            requested_quantity: 0,
            admitted_quantity: 0,
            performed_quantity: 0,
            available_capacity: crate::capacity::process_available(
                catalog,
                state,
                output.process_id,
                output.site_id,
                state.period,
            )?
            .checked_mul(output.quantity_per_batch)
            .ok_or(MaterialCircuitError::Arithmetic)?,
            direct_cost: Currency::from_micro_units(0),
            old_price: offer.unit_price,
            next_price: offer.unit_price,
            reason: ServicePriceDecision::Fixed,
            planned_quantity: 0,
        });
    }
    markets.sort_by_key(|r| (r.site_id, r.good_id, r.unit_id));
    Ok(markets)
}
fn sum(
    rows: &[&ServicePerformanceReceipt],
    quantity: impl Fn(&ServicePerformanceReceipt) -> u64,
) -> Result<u64> {
    rows.iter().try_fold(0_u64, |n, r| {
        n.checked_add(quantity(r))
            .ok_or(MaterialCircuitError::Arithmetic)
    })
}
pub(super) fn update(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    closed: (
        &[ServicePerformanceReceipt],
        &MarketTable,
        &BTreeMap<MarketKey, u64>,
    ),
    markets: &mut [ServiceMarketReceipt],
    next_period: u64,
    rests: &mut Vec<RestingPriceReceipt>,
) -> Result<()> {
    let (performance, priced, owed) = closed;
    // The providers that rest at this close, read before the offers are borrowed for their quotes.
    let resting = adjustment::resting_among(
        catalog,
        state,
        markets.iter().map(|market| {
            let key = (market.site_id, market.good_id, market.unit_id);
            (key, priced.offered(key.0, key.1, key.2))
        }),
    );
    let closing = state.period;
    let staffed = staffed_plans(catalog, state, markets, next_period)?;
    let idle = idle_crews(catalog, state, markets)?;
    let CircuitAccounting::Monetary(e) = &mut state.accounting else {
        return Ok(());
    };
    let Some(r) = &mut e.recurring else {
        return Ok(());
    };
    // Group borrowed rows, but sum lazily in market order to preserve first refusal.
    let mut performance_groups = BTreeMap::<MarketKey, Vec<&ServicePerformanceReceipt>>::new();
    for row in performance {
        performance_groups
            .entry((row.provider_site_id, row.good_id, row.unit_id))
            .or_default()
            .push(row);
    }
    let mut future_groups = BTreeMap::<MarketKey, Vec<&ServiceOrder>>::new();
    for order in &state.service_orders {
        if order.performance_period == next_period {
            future_groups
                .entry((order.provider_site_id, order.good_id, order.unit_id))
                .or_default()
                .push(order);
        }
    }
    for market in markets {
        let key = (market.site_id, market.good_id, market.unit_id);
        market.next_period = next_period;
        let rows = performance_groups.get(&key).map_or(&[][..], Vec::as_slice);
        market.requested_quantity = sum(rows, |r| r.requested_quantity)?;
        market.admitted_quantity = sum(rows, |r| r.admitted_quantity)?;
        market.performed_quantity = sum(rows, |r| r.performed_quantity)?;
        let offer = r
            .offers
            .binary_search_by_key(&key, |r| (r.site_id, r.good_id, r.unit_id))
            .ok()
            .map(|i| &mut r.offers[i])
            .ok_or(MaterialCircuitError::PurchaseInvariant)?;
        let future = future_groups
            .get(&key)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .try_fold(0_u64, |n, o| {
                n.checked_add(o.quantity)
                    .ok_or(MaterialCircuitError::Arithmetic)
            })?;
        let asked = planned_quantity(
            catalog,
            (market, key),
            (priced, owed.get(&key).copied().unwrap_or(0)),
            future,
        )?;
        let room = if idle.contains_key(&key) {
            asked / CREW_ROOM
        } else {
            0
        };
        market.planned_quantity = asked
            .checked_add(room)
            .ok_or(MaterialCircuitError::Arithmetic)?
            .max(staffed.get(&key).copied().unwrap_or(0));
        set_planned_batches(catalog, &mut r.production, market)?;
        let priced_out = priced.priced_out(market.site_id, market.good_id, market.unit_id) > 0;
        let (price, reason) = if resting.contains(&key) {
            rests.push(RestingPriceReceipt {
                period: closing,
                site_id: key.0,
                good_id: key.1,
                unit_id: key.2,
                price: market.old_price,
            });
            (market.old_price, ServicePriceDecision::Hold)
        } else {
            let full_crew = idle
                .get(&key)
                .is_some_and(|units| *units <= market.performed_quantity / CREW_ROOM);
            quote(market, &offer.pricing, (priced_out, full_crew))?
        };
        offer.unit_price = price;
        market.next_price = price;
        market.reason = reason;
    }
    Ok(())
}
/// Sets the batches the process plans for the next period: the units the market plans, over the units a batch
/// makes, rounded up.
fn set_planned_batches(
    catalog: &MaterialCatalog,
    production: &mut [ProductionDemandPolicy],
    market: &ServiceMarketReceipt,
) -> Result<()> {
    let per_batch = crate::production::process_output(catalog, market.process_id)
        .ok_or(MaterialCircuitError::ProcessInvariant)?
        .quantity_per_batch;
    production
        .binary_search_by_key(&market.process_id, |p| p.process_id)
        .ok()
        .map(|i| &mut production[i])
        .ok_or(MaterialCircuitError::ProcessInvariant)?
        .planned_batches = market.planned_quantity.div_ceil(per_batch);
    Ok(())
}
/// What the people of each public provider can make in the next period, by product: where the market policy asks
/// for the bound on hiring (ADR327, S4; ADR325, N3), a public provider keeps the staff the data gives it, so it
/// plans `floor(hours / labor hours a batch) x units a batch`, with `hours` what its members offered in the
/// closing period at the workplace (the hours of every member at a site and labor unit count for the public
/// plan, as `sites_with_hours` counts them), capped by the batches its capacity runs in the next. A process with no labor
/// coefficient, or a product that is no public provision, has no row.
fn staffed_plans(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    markets: &[ServiceMarketReceipt],
    next_period: u64,
) -> Result<BTreeMap<MarketKey, u64>> {
    let mut plans = BTreeMap::new();
    let asks = catalog.market_clearing.as_ref().is_some_and(|policy| {
        adjustment::asks(&policy.adjustments, AdjustmentRule::HiringWithinMeans)
    });
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(plans);
    };
    if !asks {
        return Ok(plans);
    }
    let public: Vec<_> = markets
        .iter()
        .filter(|market| adjustment::is_shared_service(catalog, market.good_id, market.unit_id))
        .collect();
    if public.is_empty() {
        return Ok(plans);
    }
    let mut offered: BTreeMap<_, u64> = BTreeMap::new();
    for row in economy
        .member_labor
        .iter()
        .filter(|row| row.period == state.period)
    {
        let hours = offered.entry(row.member_id).or_insert(0);
        *hours = hours
            .checked_add(row.available_hours)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut hours: BTreeMap<(SiteId, UnitId), u64> = BTreeMap::new();
    for terms in &economy.employment {
        let Some(&given) = offered.get(&terms.member_id) else {
            continue;
        };
        let at = hours.entry((terms.site_id, terms.unit_id)).or_insert(0);
        *at = at
            .checked_add(given)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let labour = labour_of_batches(catalog, state, &public)?;
    for market in public {
        let labour = labour.get(&market.process_id);
        if let Some(units) = people_can_make(catalog, state, (market, labour), &hours, next_period)?
        {
            plans.insert((market.site_id, market.good_id, market.unit_id), units);
        }
    }
    Ok(plans)
}

/// The labor a batch asks at each labor unit, for the process of each of `markets`. The rows of every process are
/// read once, not once a market.
fn labour_of_batches(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    markets: &[&ServiceMarketReceipt],
) -> Result<BTreeMap<ProcessId, BTreeMap<UnitId, u64>>> {
    let mut labour: BTreeMap<_, BTreeMap<UnitId, u64>> = markets
        .iter()
        .map(|market| (market.process_id, BTreeMap::new()))
        .collect();
    for row in crate::technique::labour_rows(catalog, state)?.iter() {
        let Some(per_batch) = labour.get_mut(&row.process_id) else {
            continue;
        };
        let sum = per_batch.entry(row.unit_id).or_insert(0);
        *sum = sum
            .checked_add(row.quantity_per_batch)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(labour)
}

/// The units one public provider's people can make: the batches its hours cover at each labor unit its process
/// uses (the fewest), capped by the batches its capacity runs in `next_period`, at the units a batch makes. `None`
/// where the process asks for no labor.
fn people_can_make(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    (market, labour): (&ServiceMarketReceipt, Option<&BTreeMap<UnitId, u64>>),
    hours: &BTreeMap<(SiteId, UnitId), u64>,
    next_period: u64,
) -> Result<Option<u64>> {
    let mut batches: Option<u64> = None;
    let per_batch = labour.into_iter().flatten();
    for (&unit, &labor) in per_batch.filter(|&(_, &labor)| labor > 0) {
        let given = hours.get(&(market.site_id, unit)).copied().unwrap_or(0);
        let covered = given / labor;
        batches = Some(batches.map_or(covered, |most| most.min(covered)));
    }
    let Some(batches) = batches else {
        return Ok(None);
    };
    let capacity = crate::capacity::process_available(
        catalog,
        state,
        market.process_id,
        market.site_id,
        next_period,
    )?;
    let per_batch_units = crate::production::process_output(catalog, market.process_id)
        .map(|out| out.quantity_per_batch)
        .ok_or(MaterialCircuitError::ProcessInvariant)?;
    batches
        .min(capacity)
        .checked_mul(per_batch_units)
        .map(Some)
        .ok_or(MaterialCircuitError::Arithmetic)
}
/// The quantity a provider plans for the next period. Without a market policy, and for a product
/// left out of the order of paying, it is what was asked, or what is funded for the next period if
/// that is more. With a policy it is what the buyers could pay for at the posted price in this
/// period's market, with what was funded for the period before the stage, or what is funded for the
/// next period if that is more (P14).
fn planned_quantity(
    catalog: &MaterialCatalog,
    market: (&ServiceMarketReceipt, MarketKey),
    books: (&MarketTable, u64),
    future: u64,
) -> Result<u64> {
    let (row, key) = market;
    let (priced, owed) = books;
    let asked = row.requested_quantity.max(future);
    let Some(policy) = &catalog.market_clearing else {
        return Ok(asked);
    };
    if policy.place(key.1, key.2).is_none() {
        return Ok(asked);
    }
    let moment = match super::kind(catalog, key.1, key.2)? {
        CommodityKind::PeriodService {
            stage: ServiceStage::UtilityProvision,
        } => MarketMoment::Utility,
        CommodityKind::PeriodService { .. } => MarketMoment::LocalService,
        CommodityKind::Storable { .. } => return Err(MaterialCircuitError::ServiceInvariant),
    };
    let funded = priced
        .demand_at_quote(moment, key.0, key.1, key.2)
        .unwrap_or(0);
    // What a struck workplace held back is planned for: it comes back to the same provider (PER-395).
    let held = priced.held(moment, key.0, key.1, key.2);
    let wanted = owed
        .checked_add(funded)
        .and_then(|wanted| wanted.checked_add(held))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(wanted.max(future))
}
/// The part of what a local service was asked for that it hires hands for on top, and that its crew may stand idle
/// before its price steps down: one in a hundred. A price step of a fortieth moves what homes ask for by about as much.
const CREW_ROOM: u64 = 100;

/// Where the market policy asks for `ServiceStepDownWithSpareCrew`, what each local service's crew could still have made
/// in the closing period, in units, past the one batch that rounding may leave; else nothing. Such a service is made of
/// its crew's hours, and its machines nearly always have room: read from them, the price fell each time every buyer
/// was served, and the lower price sold the next period out. A utility sells what its plant or its homes can carry, so
/// it has no row. `labor.available` holds the hours paid or given in the closing period and not used.
fn idle_crews(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    markets: &[ServiceMarketReceipt],
) -> Result<BTreeMap<MarketKey, u64>> {
    let mut idle = BTreeMap::new();
    let asks = catalog.market_clearing.as_ref().is_some_and(|policy| {
        adjustment::asks(
            &policy.adjustments,
            AdjustmentRule::ServiceStepDownWithSpareCrew,
        )
    });
    if !asks {
        return Ok(idle);
    }
    for market in markets {
        let CommodityKind::PeriodService {
            stage: ServiceStage::LocalServiceProvision,
        } = super::kind(catalog, market.good_id, market.unit_id)?
        else {
            continue;
        };
        let Some(labor) = crate::technique::labour(catalog, state, market.process_id)? else {
            continue;
        };
        let left = state
            .labor
            .binary_search_by_key(&(state.period, market.site_id, labor.unit_id), |hours| {
                (hours.period, hours.site_id, hours.unit_id)
            })
            .map_or(0, |index| state.labor[index].available);
        let batches = left.checked_div(labor.quantity_per_batch).unwrap_or(0);
        let per_batch = crate::production::process_output(catalog, market.process_id)
            .ok_or(MaterialCircuitError::ProcessInvariant)?
            .quantity_per_batch;
        let units = batches
            .saturating_sub(1)
            .checked_mul(per_batch)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        idle.insert((market.site_id, market.good_id, market.unit_id), units);
    }
    Ok(idle)
}
/// A step up where buyers with money went without or a unit cost more than it brought, a step down where there was
/// room for more buyers, and else no step. A local service with a full crew has no such room, however many of its machines stood
/// still (`idle_crews`).
fn quote(
    row: &ServiceMarketReceipt,
    policy: &PricePolicy,
    (priced_out, full_crew): (bool, bool),
) -> Result<(Currency, ServicePriceDecision)> {
    let PricePolicy::ServiceResponsive {
        minimum,
        maximum,
        step,
    } = *policy
    else {
        return if matches!(policy, PricePolicy::Fixed) {
            Ok((row.old_price, ServicePriceDecision::Fixed))
        } else {
            Err(MaterialCircuitError::ServiceInvariant)
        };
    };
    let receipts_value = row
        .old_price
        .micro_units()
        .checked_mul(i128::from(row.performed_quantity))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let reason = if row.admitted_quantity > row.performed_quantity {
        ServicePriceDecision::FundedUnmet
    } else if priced_out {
        ServicePriceDecision::PricedOut
    } else if row.performed_quantity > 0 && row.direct_cost.micro_units() > receipts_value {
        ServicePriceDecision::CostPressure
    } else if !full_crew
        && row.performed_quantity < row.available_capacity
        && (row.performed_quantity == 0 || row.direct_cost.micro_units() < receipts_value)
    {
        ServicePriceDecision::SpareCapacity
    } else {
        ServicePriceDecision::Hold
    };
    let price = match reason {
        ServicePriceDecision::FundedUnmet
        | ServicePriceDecision::PricedOut
        | ServicePriceDecision::CostPressure => Currency::from_micro_units(
            row.old_price
                .micro_units()
                .saturating_add(step.micro_units())
                .min(maximum.micro_units()),
        ),
        ServicePriceDecision::SpareCapacity => Currency::from_micro_units(
            row.old_price
                .micro_units()
                .saturating_sub(step.micro_units())
                .max(minimum.micro_units()),
        ),
        _ => row.old_price,
    };
    Ok((price, reason))
}
