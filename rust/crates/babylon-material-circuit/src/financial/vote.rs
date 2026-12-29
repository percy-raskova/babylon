//! A place in the country votes its offices' budgets once a year (ADR331 G8).
//!
//! An office's row holds what its place offers it a period. The opening set it to what the office's plan then cost
//! above its fees, and nothing set it again, so a place shared its money by the prices and crews of the first day.
//! At the close of each budget period every place sets each of its offices' rows to what the office's standing plan
//! costs now: its wages and inputs and the wear of its machines, less its fees. Whether the money is there is the
//! next openings' to say: a budget still follows what its place takes in (PER-380), and a place that is short still
//! cuts (G10).
//!
//! Two offices keep the amount they have. One without a standing plan has no figures to vote on. One that went short
//! in the period that closes may have a smaller plan because it was short, so its row can rise and not fall:
//! otherwise one bad year would be its size for good.
//!
//! The rest of a place's budget keeps its own rules. The relief list is the County Review's (ADR301). The force, its
//! visits and the debt are ADR362's. Household support elsewhere takes what the offices leave (ADR381).
use std::collections::{BTreeMap, BTreeSet};

use babylon_kernel::currency::Currency;

use super::{
    GrantOpening, OfficeCost, PublicAllocation, PublicBudgetReceipt, PublicTransferTreatment,
    Result, DEBT_YEAR_PERIODS,
};
use crate::{
    AccountId, CircuitAccounting, EquipmentWearReceipt, MaterialCatalog, MaterialCircuitError,
    MaterialCircuitState, PublicAccountId, SiteId,
};

/// Whether the places vote at the close of `period`: once in a year of thirteen periods, always the same one.
#[must_use]
pub const fn is_budget_period(period: u64) -> bool {
    period > 0 && period.is_multiple_of(DEBT_YEAR_PERIODS as u64)
}

/// The first budget period after `closed`: the one whose close takes the next vote. None past the last period there is.
#[must_use]
pub fn next_budget_period(closed: u64) -> Option<u64> {
    let year = u64::from(DEBT_YEAR_PERIODS);
    closed.checked_add(year).map(|next| next - next % year)
}

/// One office's row at a vote: what its place offered it a period until now, and what it offers from the next opening.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Voted {
    place: PublicAccountId,
    office: SiteId,
    amount: Currency,
}

/// What `cost` makes of an office's row, where its machines wear `wear` a period and it `went_short` or not.
fn voted(cost: &OfficeCost, wear: Currency, went_short: bool) -> Result<Currency> {
    if cost.costs == super::zero() {
        return Ok(cost.set);
    }
    let net = super::sub(super::add(cost.costs, wear)?, cost.fees)?;
    if net <= super::zero() {
        return Ok(cost.set);
    }
    Ok(if went_short { net.max(cost.set) } else { net })
}

/// Sets every domestic office's row at the close of a budget period, and the county's grant to a municipal office with
/// that office's own row. At any other close, and where `grants` is absent, nothing changes.
///
/// # Errors
/// What the reading of the offices' plans refuses; `FinancialInvariant` for a municipal office without its county's
/// grant; `Arithmetic` for a sum that does not fit.
pub(super) fn vote(
    catalog: &MaterialCatalog,
    state: &mut MaterialCircuitState,
    grants: Option<&GrantOpening>,
    wear: &[EquipmentWearReceipt],
    paid: &[PublicBudgetReceipt],
) -> Result<()> {
    let Some(grants) = grants.filter(|_| is_budget_period(state.period)) else {
        return Ok(());
    };
    let mut worn: BTreeMap<SiteId, Currency> = BTreeMap::new();
    for row in wear {
        let sum = worn.entry(row.site_id).or_insert_with(super::zero);
        *sum = super::add(*sum, row.transferred)?;
    }
    let short: BTreeSet<(PublicAccountId, AccountId)> = paid
        .iter()
        .filter(|row| {
            row.treatment == PublicTransferTreatment::ProviderOperatingGrant
                && row.unfunded > super::zero()
        })
        .map(|row| (row.public_account, row.recipient))
        .collect();
    let rows = super::office_costs(catalog, state)?;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Ok(());
    };
    let municipal: BTreeMap<PublicAccountId, PublicAccountId> = economy
        .financial
        .public_allocations
        .iter()
        .filter_map(|row| Some((row.municipal_recipient()?, row.public_account)))
        .collect();
    for cost in rows {
        let county = municipal.get(&cost.place).copied();
        if !grants.is_domestic(county.unwrap_or(cost.place)) {
            continue;
        }
        let went_short = short.contains(&(cost.place, AccountId::Site(cost.office)));
        let wear = worn.get(&cost.office).copied().unwrap_or_else(super::zero);
        let voted = Voted {
            place: cost.place,
            office: cost.office,
            amount: voted(&cost, wear, went_short)?,
        };
        write(&mut economy.financial.public_allocations, voted, county)?;
    }
    Ok(())
}

/// Writes one vote into the office's row, and into its county's grant where a county funds the place.
fn write(
    rows: &mut [PublicAllocation],
    voted: Voted,
    county: Option<PublicAccountId>,
) -> Result<()> {
    let own = rows.iter_mut().find(|row| {
        row.public_account == voted.place
            && row.treatment == PublicTransferTreatment::ProviderOperatingGrant
            && row.recipient == AccountId::Site(voted.office)
    });
    own.ok_or(MaterialCircuitError::FinancialInvariant)?
        .amount_per_period = voted.amount;
    let Some(county) = county else {
        return Ok(());
    };
    let grant = rows
        .iter_mut()
        .find(|row| row.public_account == county && row.municipal_recipient() == Some(voted.place));
    grant
        .ok_or(MaterialCircuitError::FinancialInvariant)?
        .amount_per_period = voted.amount;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{is_budget_period, next_budget_period, voted, OfficeCost};
    use crate::{PublicAccountId, SiteId};
    use babylon_kernel::currency::Currency;

    fn office(set: i128, costs: i128, fees: i128) -> OfficeCost {
        OfficeCost {
            place: PublicAccountId::from_bytes([1; 32]),
            office: SiteId::from_bytes([2; 32]),
            set: Currency::from_micro_units(set),
            costs: Currency::from_micro_units(costs),
            fees: Currency::from_micro_units(fees),
        }
    }
    fn amount(cost: &OfficeCost, wear: i128, went_short: bool) -> i128 {
        voted(cost, Currency::from_micro_units(wear), went_short)
            .expect("a vote")
            .micro_units()
    }

    #[test]
    fn the_places_vote_in_the_same_period_of_every_year() {
        let seasons: Vec<u64> = (0..=53)
            .filter(|&period| is_budget_period(period))
            .collect();
        assert_eq!(seasons, [13, 26, 39, 52]);
        let next: Vec<_> = [0, 12, 13, 25, 26].map(next_budget_period).to_vec();
        assert_eq!(next, [Some(13), Some(13), Some(26), Some(26), Some(39)]);
        assert_eq!(next_budget_period(u64::MAX), None);
    }

    #[test]
    fn an_office_is_voted_its_wages_inputs_and_wear_less_its_fees() {
        assert_eq!(amount(&office(100, 150, 30), 5, false), 125);
        assert_eq!(amount(&office(100, 80, 30), 5, false), 55);
    }

    #[test]
    fn an_office_that_went_short_is_never_voted_less() {
        assert_eq!(amount(&office(100, 80, 30), 5, true), 100);
        assert_eq!(amount(&office(100, 150, 30), 5, true), 125);
    }

    #[test]
    fn an_office_without_a_plan_or_one_its_fees_carry_keeps_its_amount() {
        assert_eq!(amount(&office(100, 0, 0), 5, false), 100);
        assert_eq!(amount(&office(100, 40, 60), 5, false), 100);
    }
}
