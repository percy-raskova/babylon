//! Instrument cost follows finite productive use; installation remains an asset.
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
use std::collections::BTreeMap;
impl CostClose {
    pub(crate) fn wear(
        &mut self,
        catalog: &MaterialCatalog,
        state: &mut MaterialCircuitState,
        process: ProcessId,
        batches: u64,
    ) -> Result<Currency> {
        let period = state.period;
        let Some(content) = catalog.equipment_content() else {
            return Ok(super::zero());
        };
        if batches == 0 {
            return Ok(super::zero());
        }
        let (binding, definition) = content.definition(process)?;
        let site = binding.site_id;
        // Each cohort's batches of the period at the process's step, the process rounded once (PER-388).
        let shares = {
            let position = crate::equipment::position(state);
            let cohorts =
                &position.cohorts[crate::equipment::cohorts_for(&position.cohorts, process)];
            crate::technique::rate(catalog, position, process, definition)?
                .shares(&crate::technique::usable(cohorts, period))?
        };
        let active = self
            .active
            .as_mut()
            .ok_or(MaterialCircuitError::EquipmentInvariant)?;
        let mut remaining = batches;
        let mut total = super::zero();
        let position = crate::equipment::position_mut(state);
        let range = crate::equipment::cohorts_for(&position.cohorts, process);
        for (cohort, share) in position.cohorts[range].iter_mut().zip(shares) {
            if remaining == 0 {
                break;
            }
            if cohort.usable_from_period > period {
                continue;
            }
            let used = remaining.min(share);
            if used == 0 {
                continue;
            }
            // One wear receipt a cohort that ran: the period's receipts keep their own bound, below the cohorts'.
            if self.wear_receipts.len() >= crate::MAX_EQUIPMENT_WEAR_RECEIPTS_PER_PERIOD {
                return Err(MaterialCircuitError::RowLimit);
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
            let taken = super::portion(opening, cohort.remaining_service_batches, used)?;
            let retained = super::sub(opening, taken)?;
            let row = EquipmentWearReceipt {
                period,
                cohort_id: cohort.id,
                process_id: process,
                site_id: site,
                opening_service_batches: cohort.remaining_service_batches,
                used_batches: used,
                remaining_service_batches: cohort.remaining_service_batches - used,
                opening_carrying: opening,
                carried_to_output: taken,
                closing_carrying: retained,
            };
            active.transfer(&CompanyBasisMovement {
                source: CompanyBasisAsset::Equipment(site, cohort.id),
                destination: Some(CompanyBasisAsset::Process(site, process)),
                sale: None,
                available: cohort.remaining_service_batches,
                quantity: used,
                opening,
            })?;
            row.validate()?;
            self.wear_receipts.push(row);
            cohort.remaining_service_batches -= used;
            remaining -= used;
            if cohort.remaining_service_batches == 0 {
                active.book.equipment.remove(&key);
            } else {
                active.book.equipment.insert(key, (site, retained));
            }
            total = super::add(total, taken)?;
        }
        if remaining != 0 {
            return Err(MaterialCircuitError::EquipmentInvariant);
        }
        let statement = active.statement(AccountId::Site(site))?;
        statement.equipment_wear_capitalized =
            super::add(statement.equipment_wear_capitalized, total)?;
        Ok(total)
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
    /// its other incomes and less its taxes and other outlays. Never under zero.
    pub(crate) fn period_surplus(&self, site: SiteId) -> Result<Currency> {
        let Some(a) = &self.active else {
            return Ok(super::zero());
        };
        Ok(a.income
            .get(&AccountId::Site(site))
            .ok_or(MaterialCircuitError::ValuationInvariant)?
            .net_income()?
            .max(super::zero()))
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
