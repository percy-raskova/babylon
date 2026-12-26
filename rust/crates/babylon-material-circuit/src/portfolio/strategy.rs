//! Which of a company's uses may buy machines, and with what money (ADR421): each with its workplace's own cash, and
//! the highest rate of profit first where the company itself holds any (ADR314 A19). Today it holds none.
use super::model::{self, Result};
use super::{CompanyPortfolioEvidence, CompanyProcessEvidence, CompanyProcessPlan};
use crate::{CompanyId, MaterialCircuitError, SiteId};
use babylon_kernel::currency::Currency;
use std::cmp::Reverse;
use std::collections::BTreeMap;

impl CompanyPortfolioEvidence {
    pub(super) fn from_close(
        company: CompanyId,
        period: u64,
        treasury_available: Currency,
        mut processes: Vec<CompanyProcessEvidence>,
    ) -> Result<Self> {
        if period == 0 || treasury_available.micro_units() < 0 {
            return Err(MaterialCircuitError::FinancialInvariant);
        }
        processes.sort_unstable_by_key(|r| (r.site, r.process));
        if processes
            .windows(2)
            .any(|r| (r[0].site, r[0].process) == (r[1].site, r[1].process))
            || processes.iter().any(|r| {
                r.free_cash.micro_units() < 0
                    || r.earnings_budget.micro_units() < 0
                    || r.unit_price.micro_units() < 0
                    || r.capital.micro_units() < 0
                    || ((r.replacement > 0 || r.expansion > 0) && r.unit_price.micro_units() == 0)
                    || r.produced_batches > r.capacity_batches
            })
        {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        // Income, capital and cash are the workplace's, so its uses hold them alike.
        if processes.windows(2).any(|r| {
            r[0].site == r[1].site
                && (r[0].income, r[0].capital, r[0].free_cash)
                    != (r[1].income, r[1].capital, r[1].free_cash)
        }) {
            return Err(MaterialCircuitError::FinancialInvariant);
        }
        Ok(Self {
            company,
            period,
            treasury_available,
            processes,
        })
    }

    /// The company's uses in the order the treasury reaches them: the highest rate of profit first, equal rates by
    /// identity. A use with no rate comes last.
    #[must_use]
    pub fn ranked(&self) -> Vec<&CompanyProcessEvidence> {
        let mut uses: Vec<_> = self.processes.iter().collect();
        uses.sort_by_key(|r| (Reverse(r.rate_ppm()), r.site, r.process));
        uses
    }

    /// What the company puts into each use in the next period, in the order of [`Self::ranked`].
    ///
    /// Every use that earns `least_rate_ppm` or more is paid for in turn: its workplace's own free cash first,
    /// then the treasury, until that is gone. A workplace replaces its worn machines before it adds any, and
    /// adds no more than its own earnings budget. A use that earns less gets nothing, so it runs down.
    ///
    /// # Errors
    /// Refuses currency arithmetic that does not fit.
    pub fn plan(&self, least_rate_ppm: u64) -> Result<Vec<CompanyProcessPlan>> {
        let ranked: Vec<_> = self
            .ranked()
            .into_iter()
            .filter(|r| {
                r.rate_ppm()
                    .is_some_and(|rate| rate >= i128::from(least_rate_ppm))
            })
            .collect();
        let mut money = Money::of(self.treasury_available, &ranked);
        let mut plans = Vec::new();
        for uses in ranked.chunk_by(|a, b| a.site == b.site) {
            let replaced = uses
                .iter()
                .map(|r| money.replace(r))
                .collect::<Result<Vec<_>>>()?;
            for (r, (replacement, first)) in uses.iter().zip(replaced) {
                let (expansion, second) = money.add(r)?;
                if replacement > 0 || expansion > 0 {
                    plans.push(CompanyProcessPlan {
                        site: r.site,
                        process: r.process,
                        replacement,
                        expansion,
                        funding: model::add(first, second)?,
                    });
                }
            }
        }
        Ok(plans)
    }
}

/// The money a company has left while it goes down its ranking.
struct Money {
    treasury: i128,
    /// Each workplace's own free cash.
    cash: BTreeMap<SiteId, i128>,
    /// What each workplace may still add from its earnings.
    earnings: BTreeMap<SiteId, i128>,
}

impl Money {
    fn of(treasury: Currency, uses: &[&CompanyProcessEvidence]) -> Self {
        let mut earnings = BTreeMap::new();
        for r in uses {
            let most = earnings.entry(r.site).or_insert(0_i128);
            *most = (*most).max(r.earnings_budget.micro_units());
        }
        Self {
            treasury: treasury.micro_units(),
            cash: uses
                .iter()
                .map(|r| (r.site, r.free_cash.micro_units()))
                .collect(),
            earnings,
        }
    }

    /// The worn machines of a use that the money replaces, and the treasury's part of their price.
    fn replace(&mut self, r: &CompanyProcessEvidence) -> Result<(u64, Currency)> {
        self.buy(r, r.replacement, None)
    }

    /// The machines the money adds to a use beyond its worn ones, and the treasury's part of their price.
    fn add(&mut self, r: &CompanyProcessEvidence) -> Result<(u64, Currency)> {
        let left = self.earnings.get(&r.site).copied().unwrap_or(0);
        let bought = self.buy(
            r,
            r.expansion,
            Some(left.min(r.earnings_budget.micro_units())),
        )?;
        if let Some(earnings) = self.earnings.get_mut(&r.site) {
            *earnings -= cost(r, bought.0)?;
        }
        Ok(bought)
    }

    fn buy(
        &mut self,
        r: &CompanyProcessEvidence,
        requested: u64,
        most: Option<i128>,
    ) -> Result<(u64, Currency)> {
        if requested == 0 {
            return Ok((0, model::zero()));
        }
        let cash = self
            .cash
            .get_mut(&r.site)
            .ok_or(MaterialCircuitError::FinancialInvariant)?;
        let funds = cash
            .checked_add(self.treasury)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let funds = most.map_or(funds, |most| funds.min(most));
        let units = u64::try_from((funds / r.unit_price.micro_units()).min(i128::from(requested)))
            .map_err(|_| MaterialCircuitError::Arithmetic)?;
        let cost = cost(r, units)?;
        let own = (*cash).min(cost);
        *cash -= own;
        self.treasury -= cost - own;
        Ok((units, Currency::from_micro_units(cost - own)))
    }
}

fn cost(r: &CompanyProcessEvidence, units: u64) -> Result<i128> {
    i128::from(units)
        .checked_mul(r.unit_price.micro_units())
        .ok_or(MaterialCircuitError::Arithmetic)
}
