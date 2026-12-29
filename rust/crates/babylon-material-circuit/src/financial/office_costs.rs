//! What each public office's plan costs its place in one turn, beside the amount its place set for it (ADR331 G8).
//!
//! The opening sets an office's operating grant to its pay, the wear of its machines and its inputs, less its fees
//! (`public_provider_grant`). This reads the same difference from today's books, but for the wear, which only the
//! receipts of a close hold. It decides nothing.
use std::collections::BTreeMap;

use babylon_kernel::currency::Currency;

use super::{PublicTransferTreatment, Result};
use crate::{
    AccountId, CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    PublicAccountId, SiteId,
};

/// One office: its place, the amount of its operating grant, and what its standing plan costs above its fees.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OfficeCost {
    pub place: PublicAccountId,
    pub office: SiteId,
    /// What the place's row offers it a period.
    pub set: Currency,
    /// The wages and inputs of its standing plan, before the wear of its machines, less what another row of
    /// its place pays for (the force's payroll). Never under nothing.
    pub costs: Currency,
    /// What the fees of that plan bring at the posted price.
    pub fees: Currency,
}

/// Every office with an operating grant, in the order of the rows.
///
/// # Errors
/// What the reading of the plans refuses; `Arithmetic` for a sum that does not fit.
pub fn office_costs(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<Vec<OfficeCost>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(Vec::new());
    };
    let rows = &economy.financial.public_allocations;
    let needs = crate::equipment::need::of_sites(catalog, state)?;
    let fees = crate::equipment::need::of_sales(catalog, state)?;
    // Another row to the same workplace pays a part of its plan already: the force's payroll (ADR362 R7).
    let mut beside: BTreeMap<SiteId, Currency> = BTreeMap::new();
    for row in rows {
        if let (PublicTransferTreatment::AgencyPayroll, AccountId::Site(site)) =
            (row.treatment, row.recipient)
        {
            let paid = beside.entry(site).or_insert_with(super::zero);
            *paid = super::add(*paid, row.amount_per_period)?;
        }
    }
    let of = |sums: &BTreeMap<SiteId, i128>, site: SiteId| {
        Currency::from_micro_units(sums.get(&site).copied().unwrap_or(0))
    };
    rows.iter()
        .filter(|row| row.treatment == PublicTransferTreatment::ProviderOperatingGrant)
        .map(|row| {
            let AccountId::Site(office) = row.recipient else {
                return Err(MaterialCircuitError::FinancialInvariant);
            };
            let paid = beside.get(&office).copied().unwrap_or_else(super::zero);
            Ok(OfficeCost {
                place: row.public_account,
                office,
                set: row.amount_per_period,
                costs: super::sub(of(&needs, office), paid)?.max(super::zero()),
                fees: of(&fees, office),
            })
        })
        .collect()
}
