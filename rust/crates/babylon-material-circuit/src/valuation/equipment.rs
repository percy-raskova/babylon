//! Instrument cost follows finite productive use; installation remains an asset.
use super::close::ActiveCosts;
use super::CostClose;
use super::HistoricalCostBook;
use super::Result;
use crate::payments::LaborUse;
use crate::{
    AccountId, EquipmentAssetId, EquipmentCohortId, EquipmentWearReceipt, InstallationId,
    MaterialCatalog, MaterialCircuitError, MaterialCircuitState, ProcessId, SiteId, UnitId,
};
use crate::{CompanyBasisAsset, CompanyBasisMovement};
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

/// Where a cohort's period of age goes: into its process's output, or to the unused service expense.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CohortUse {
    Running,
    Idle,
}

/// A process's period of age: the batches its cohorts aged by and the carrying cost they moved.
struct Aged {
    batches: u64,
    cost: Currency,
}

/// Books a process's period of age on its site's income statement: capitalized into the output for a running
/// process, the unused service expense for an idle one.
fn book_age(active: &mut ActiveCosts, site: SiteId, use_: CohortUse, cost: Currency) -> Result<()> {
    let statement = active.statement(AccountId::Site(site))?;
    match use_ {
        CohortUse::Running => {
            statement.equipment_wear_capitalized =
                super::add(statement.equipment_wear_capitalized, cost)?;
        }
        CohortUse::Idle => {
            statement.unused_service_expense = super::add(statement.unused_service_expense, cost)?;
        }
    }
    Ok(())
}

impl CostClose {
    /// Ages a process's usable cohorts by one period at its production (ADR371). Their carrying cost moves into
    /// the output where the process produced batches, and to the site's unused service expense where it produced
    /// none. Returns the cost moved into the output.
    ///
    /// # Errors
    /// `EquipmentInvariant` for batches past the cohorts' age or a process aged twice in a period;
    /// `ValuationInvariant` for a cohort without its carrying row; `Arithmetic` on overflow.
    pub(crate) fn wear(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        process: ProcessId,
        batches: u64,
    ) -> Result<Currency> {
        if catalog.equipment_content().is_none() {
            return Ok(super::zero());
        }
        let use_ = if batches == 0 {
            CohortUse::Idle
        } else {
            CohortUse::Running
        };
        let aged = self.age(catalog, state, process, use_)?;
        if aged.batches < batches {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        Ok(match use_ {
            CohortUse::Running => aged.cost,
            CohortUse::Idle => super::zero(),
        })
    }

    /// Ages every process with installed cohorts that production did not reach this period (ADR371): idle
    /// machines wear out with age as running ones do, and their carrying cost is the unused service expense.
    ///
    /// # Errors
    /// As `wear`.
    pub(crate) fn age_idle(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
    ) -> Result<()> {
        if catalog.equipment_content().is_none() {
            return Ok(());
        }
        let idle: BTreeSet<ProcessId> = crate::equipment::position(state)
            .cohorts
            .iter()
            .map(|c| c.process_id)
            .filter(|p| !self.aged.contains(p))
            .collect();
        for process in idle {
            self.age(catalog, state, process, CohortUse::Idle)?;
        }
        Ok(())
    }

    /// One period of age of a process's usable cohorts, in cohort order: each moves its age's share of its
    /// carrying cost, exactly proportional to its service, and the whole remainder at its last period.
    fn age(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        process: ProcessId,
        use_: CohortUse,
    ) -> Result<Aged> {
        if !self.aged.insert(process) {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        let period = state.period;
        let content = catalog
            .equipment_content()
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let (binding, definition) = content.definition(process)?;
        let site = binding.site_id;
        let rate = crate::technique::rate(
            catalog,
            crate::equipment::position(state),
            process,
            definition,
        )?;
        let active = self
            .active
            .as_mut()
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let mut aged = Aged {
            batches: 0,
            cost: super::zero(),
        };
        let position = crate::equipment::position_mut(state);
        let range = crate::equipment::cohorts_for(&position.cohorts, process);
        for cohort in &mut position.cohorts[range] {
            if cohort.usable_from_period > period {
                continue;
            }
            let opening_service = cohort.remaining_service_batches;
            let age = rate.age(cohort.units, opening_service)?;
            if age == 0 {
                continue;
            }
            let key = EquipmentAssetId::Installed(cohort.id);
            let &(owner, opening) = active
                .book
                .equipment
                .get(&key)
                .ok_or(MaterialCircuitError::ValuationInvariant)?;
            if owner != site {
                return Err(MaterialCircuitError::ValuationInvariant);
            }
            let taken = super::portion(opening, opening_service, age)?;
            let retained = super::sub(opening, taken)?;
            let row = EquipmentWearReceipt {
                period,
                cohort_id: cohort.id,
                process_id: process,
                site_id: site,
                opening_service_batches: opening_service,
                aged_batches: age,
                remaining_service_batches: opening_service - age,
                opening_carrying: opening,
                transferred: taken,
                closing_carrying: retained,
            };
            active.transfer(&CompanyBasisMovement {
                source: CompanyBasisAsset::Equipment(site, cohort.id),
                destination: match use_ {
                    CohortUse::Running => Some(CompanyBasisAsset::Process(site, process)),
                    CohortUse::Idle => None,
                },
                sale: None,
                available: opening_service,
                quantity: age,
                opening,
            })?;
            row.validate()?;
            self.wear_receipts.push(row);
            cohort.remaining_service_batches -= age;
            if cohort.remaining_service_batches == 0 {
                active.book.equipment.remove(&key);
            } else {
                active.book.equipment.insert(key, (site, retained));
            }
            aged.batches = aged
                .batches
                .checked_add(age)
                .ok_or(MaterialCircuitError::Arithmetic)?;
            aged.cost = super::add(aged.cost, taken)?;
        }
        book_age(active, site, use_, aged.cost)?;
        Ok(aged)
    }
    pub(crate) fn installation_start(
        &mut self,
        id: InstallationId,
        site: SiteId,
        amount: Currency,
    ) -> Result<()> {
        let a = self
            .active
            .as_mut()
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        if a.book
            .equipment
            .insert(EquipmentAssetId::Installation(id), (site, amount))
            .is_some()
        {
            return Err(MaterialCircuitError::DuplicateRow);
        }
        Ok(())
    }
    pub(crate) fn installation_work(
        &mut self,
        id: InstallationId,
        site: SiteId,
        unit: UnitId,
        hours: u64,
    ) -> Result<(Currency, Currency)> {
        let wages = self
            .attendance
            .consume(site, unit, hours, LaborUse::Installation)?;
        let a = self
            .active
            .as_mut()
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let (owner, amount) = a
            .book
            .equipment
            .get_mut(&EquipmentAssetId::Installation(id))
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        if *owner != site {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
        *amount = super::add(*amount, wages)?;
        let closing = *amount;
        let statement = a.statement(AccountId::Site(site))?;
        statement.installation_labor_capitalized =
            super::add(statement.installation_labor_capitalized, wages)?;
        Ok((wages, closing))
    }
    pub(crate) fn installation_carrying(&self, id: InstallationId) -> Result<Currency> {
        self.active
            .as_ref()
            .and_then(|a| a.book.equipment.get(&EquipmentAssetId::Installation(id)))
            .map(|r| r.1)
            .ok_or(MaterialCircuitError::ValuationInvariant)
    }
    pub(crate) fn installation_complete(
        &mut self,
        id: InstallationId,
        cohort: EquipmentCohortId,
    ) -> Result<()> {
        let a = self
            .active
            .as_mut()
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let value = a
            .book
            .equipment
            .remove(&EquipmentAssetId::Installation(id))
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        a.entire(
            CompanyBasisAsset::Installation(value.0, id),
            CompanyBasisAsset::Equipment(value.0, cohort),
            value.1,
        )?;
        if a.book
            .equipment
            .insert(EquipmentAssetId::Installed(cohort), value)
            .is_some()
        {
            return Err(MaterialCircuitError::DuplicateRow);
        }
        Ok(())
    }
    /// A site's net income of the period as its statement books it: its sales less its consumed costs, with
    /// its other incomes and less its taxes and other outlays. A debt its makers wrote off is a gain in the book and
    /// no surplus: nothing came in (ADR398). Never under zero.
    pub(crate) fn period_surplus(&self, site: SiteId) -> Result<Currency> {
        let Some(a) = &self.active else {
            return Ok(super::zero());
        };
        let statement = a
            .income
            .get(&AccountId::Site(site))
            .ok_or(MaterialCircuitError::ValuationInvariant)?;
        Ok(super::sub(statement.net_income()?, statement.gift_income)?.max(super::zero()))
    }

    /// Sets aside a workplace's fund for equipment at this close (PER-370). The fund stays in the workplace's
    /// cash and earnings: the owners' pay and the equipment decision read it.
    ///
    /// # Errors
    /// `ValuationInvariant` for a fund under zero or a second fund of one workplace.
    pub(crate) fn set_aside(&mut self, site: SiteId, fund: Currency) -> Result<()> {
        let Some(a) = &mut self.active else {
            return Ok(());
        };
        if fund < super::zero() || a.funds.insert(AccountId::Site(site), fund).is_some() {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
        Ok(())
    }
    /// What an account set aside for equipment at this close; nothing where it set nothing aside.
    pub(crate) fn fund(&self, account: AccountId) -> Currency {
        self.active
            .as_ref()
            .and_then(|a| a.funds.get(&account).copied())
            .unwrap_or_else(super::zero)
    }
    /// Records the money of machines a workplace lets go at this close (ADR463).
    ///
    /// # Errors
    /// `ValuationInvariant` for money under zero or a second row of one workplace.
    pub(crate) fn release(&mut self, site: SiteId, money: Currency) -> Result<()> {
        let Some(a) = &mut self.active else {
            return Ok(());
        };
        if money < super::zero() || a.released.insert(AccountId::Site(site), money).is_some() {
            return Err(MaterialCircuitError::ValuationInvariant);
        }
        Ok(())
    }
    /// The money of the machines an account let go at this close; nothing where it let none go.
    pub(crate) fn released(&self, account: AccountId) -> Currency {
        self.active
            .as_ref()
            .and_then(|a| a.released.get(&account).copied())
            .unwrap_or_else(super::zero)
    }
    pub(crate) fn investment_earnings(&self, site: SiteId) -> Result<Currency> {
        let Some(a) = &self.active else {
            return Ok(super::zero());
        };
        let owner = AccountId::Site(site);
        Ok(super::sub(
            self.eligible_earnings(owner)?,
            a.distributions
                .get(&owner)
                .copied()
                .unwrap_or_else(super::zero),
        )?
        .max(super::zero()))
    }
}
pub(super) fn validate_assets(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    book: &HistoricalCostBook,
) -> Result<()> {
    let mut expected = BTreeMap::new();
    if let Some(content) = catalog.equipment_content() {
        let position = crate::equipment::position(state);
        for c in &position.cohorts {
            let (b, _) = content.definition(c.process_id)?;
            expected.insert(EquipmentAssetId::Installed(c.id), b.site_id);
        }
        for p in &position.pending {
            let (b, _) = content.definition(p.process_id)?;
            expected.insert(EquipmentAssetId::Installation(p.id), b.site_id);
        }
    }
    if expected.len() != book.equipment.len()
        || expected
            .iter()
            .any(|(id, owner)| book.equipment.get(id).is_none_or(|row| row.0 != *owner))
    {
        return Err(MaterialCircuitError::ValuationInvariant);
    }
    Ok(())
}
