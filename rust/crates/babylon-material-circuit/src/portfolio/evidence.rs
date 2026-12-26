//! Material close facts for the companies' next orders.
use super::model::{self, Result};
use super::{CompanyPortfolioEvidence, CompanyPortfolioRegister, CompanyProcessEvidence};
use crate::{
    AccountId, CircuitAccounting, CompanyId, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, MaterialCircuitTransition, SiteId,
};
use babylon_kernel::currency::Currency;
use std::collections::BTreeMap;
use MaterialCircuitError::CompanyPortfolioEvidence as Invalid;

/// Only direct, exclusively parent-owned workplaces take a portfolio.
pub(super) fn members(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, CompanyId>> {
    let CircuitAccounting::Monetary(m) = &state.accounting else {
        return Err(Invalid);
    };
    let mut roster = BTreeMap::new();
    for row in &m.financial.ownership {
        if let AccountId::Company(parent) = row.beneficiary {
            if catalog
                .company_payouts
                .binary_search_by_key(&parent, |p| p.company)
                .is_err()
                || roster.insert(row.issuer_site_id, parent).is_some()
            {
                return Err(Invalid);
            }
        }
    }
    if m.financial.ownership.iter().any(|r| {
        roster.contains_key(&r.issuer_site_id) && !matches!(r.beneficiary, AccountId::Company(_))
    }) {
        return Err(Invalid);
    }
    Ok(roster)
}
impl CompanyPortfolioRegister {
    /// Observe what each workplace of each company earned in the completed period and the machines it asks for.
    /// # Errors
    /// Refuses missing company membership or inconsistent receipt evidence.
    pub fn observe(
        catalog: &MaterialCatalog,
        opening: &MaterialCircuitState,
        close: &MaterialCircuitTransition,
    ) -> Result<Self> {
        if catalog.company_portfolios.is_none() {
            return Err(Invalid);
        }
        let period = opening.period;
        if close.state.period
            != period
                .checked_add(1)
                .ok_or(MaterialCircuitError::Arithmetic)?
        {
            return Err(Invalid);
        }
        let roster = members(catalog, &close.state)?;
        let CircuitAccounting::Monetary(m) = &close.state.accounting else {
            return Err(Invalid);
        };
        let statements: BTreeMap<_, _> = close.income.iter().map(|r| (r.account, r)).collect();
        let floors: BTreeMap<_, _> = m
            .financial
            .distributions
            .iter()
            .map(|r| (r.issuer_site_id, r.cash_floor))
            .collect();
        let mut sites = BTreeMap::new();
        for &site in roster.keys() {
            let row = statements.get(&AccountId::Site(site)).ok_or(Invalid)?;
            if row.period != period {
                return Err(Invalid);
            }
            let income = row.statement.operating_income()?;
            let spent = row
                .statement
                .sales
                .checked_sub(income)
                .map_err(|_| MaterialCircuitError::Arithmetic)?;
            let cash = m.book.cash(AccountId::Site(site))?;
            let floor = floors.get(&site).ok_or(Invalid)?;
            sites.insert(
                site,
                SiteMoney {
                    free_cash: Currency::from_micro_units(
                        cash.micro_units()
                            .saturating_sub(floor.micro_units())
                            .max(0),
                    ),
                    income,
                    capital: spent,
                },
            );
        }
        for r in &close.investment {
            let Some(money) = sites.get_mut(&r.site_id) else {
                continue;
            };
            let machines = r
                .unit_price
                .micro_units()
                .checked_mul(i128::from(r.installed_units))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            money.capital = model::add(money.capital, Currency::from_micro_units(machines))?;
        }
        let mut processes = observe_processes(catalog, opening, close, &roster, &sites)?;
        let mut protected = BTreeMap::new();
        for r in &m.financial.contributions {
            if let AccountId::Company(parent) = r.contributor {
                let n = protected.entry(parent).or_insert_with(model::zero);
                *n = model::add(*n, r.amount)?;
            }
        }
        let mut companies = Vec::with_capacity(catalog.company_payouts.len());
        for terms in &catalog.company_payouts {
            let parent = terms.company;
            let funds = m.book.cash(AccountId::Company(parent))?.micro_units();
            let protected = protected
                .get(&parent)
                .copied()
                .unwrap_or_else(model::zero)
                .micro_units();
            let free = Currency::from_micro_units(funds.saturating_sub(protected).max(0));
            companies.push(CompanyPortfolioEvidence::from_close(
                parent,
                period,
                free,
                processes.remove(&parent).unwrap_or_default(),
            )?);
        }
        Ok(Self { companies })
    }
}

/// One workplace's money at the close.
struct SiteMoney {
    free_cash: Currency,
    income: Currency,
    capital: Currency,
}

fn observe_processes(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    close: &MaterialCircuitTransition,
    roster: &BTreeMap<SiteId, CompanyId>,
    sites: &BTreeMap<SiteId, SiteMoney>,
) -> Result<BTreeMap<CompanyId, Vec<CompanyProcessEvidence>>> {
    let investments: BTreeMap<_, _> = close
        .investment
        .iter()
        .map(|r| ((r.site_id, r.process_id), r))
        .collect();
    let production: BTreeMap<_, _> = close
        .production
        .iter()
        .map(|r| ((r.site_id, r.process_id), r.produced_batches))
        .collect();
    let mut plans: BTreeMap<_, _> = close
        .production_plans
        .iter()
        .map(|r| ((r.site_id, r.process_id), r.unshipped_quantity))
        .collect();
    for r in &close.service_markets {
        let unmet = r
            .admitted_quantity
            .checked_sub(r.performed_quantity)
            .ok_or(Invalid)?;
        if plans.insert((r.site_id, r.process_id), unmet).is_some() {
            return Err(Invalid);
        }
    }
    let capacities: BTreeMap<_, _> = opening
        .capacities
        .iter()
        .filter(|r| r.period == opening.period)
        .map(|r| ((r.site_id, r.process_id), r.available_batches))
        .collect();
    let mut wear = BTreeMap::new();
    for r in &close.equipment_wear {
        let n = wear.entry((r.site_id, r.process_id)).or_insert(0_u64);
        *n = n
            .checked_add(r.aged_batches)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut processes = BTreeMap::<_, Vec<_>>::new();
    for output in &catalog.process_outputs {
        let site = output.site_id;
        let Some(company) = roster.get(&site) else {
            continue;
        };
        let key = (site, output.process_id);
        let money = sites.get(&site).ok_or(Invalid)?;
        let mut process = CompanyProcessEvidence {
            site,
            process: output.process_id,
            produced_batches: production.get(&key).copied().unwrap_or(0),
            capacity_batches: capacities.get(&key).copied().unwrap_or(0),
            unmet_accepted_units: plans.get(&key).copied().unwrap_or(0),
            used_service_batches: wear.get(&key).copied().unwrap_or(0),
            replacement: 0,
            expansion: 0,
            unit_price: model::zero(),
            free_cash: money.free_cash,
            earnings_budget: model::zero(),
            income: money.income,
            capital: money.capital,
        };
        if let Some(r) = investments.get(&key) {
            let purchased_expansion = r
                .admitted_units
                .saturating_sub(r.replacement_requested_units);
            process.replacement = r
                .replacement_requested_units
                .saturating_sub(r.admitted_units);
            process.expansion = r
                .expansion_requested_units
                .checked_sub(purchased_expansion)
                .ok_or(Invalid)?;
            process.unit_price = r.unit_price;
            let spent = i128::from(purchased_expansion)
                .checked_mul(r.unit_price.micro_units())
                .ok_or(MaterialCircuitError::Arithmetic)?;
            process.earnings_budget = Currency::from_micro_units(
                r.earnings_budget
                    .micro_units()
                    .checked_sub(spent)
                    .ok_or(Invalid)?,
            );
        }
        processes.entry(*company).or_default().push(process);
    }
    Ok(processes)
}
