//! What a company holds back for its stopped plants before it pays its shareholders (ADR464).
//!
//! The restart's test (ADR380) runs at the very end of a close, after the company has passed on what its plants paid
//! it, so the company had nothing left when a plant that would pay asked for money. Each close the test writes down
//! what such a plant asked of its company and did not get. At the next close the company holds that much back, out of
//! what it has, and pays out the rest. The test then judges every stopped plant again with the figures of that close:
//! the money goes to those that pass, best first, and what no plant takes is the company's own until its next payout,
//! where it is held again only if a plant asked again.

use std::collections::BTreeMap;

use babylon_kernel::currency::Currency;

use super::Result;
use crate::{
    AccountId, CircuitAccounting, CompanyId, HeldForRestartReceipt, MaterialCatalog,
    MaterialCircuitError, SiteId, WorkplaceStanding,
};

/// Millionths of a dollar in a dollar: what a plant asks is kept in whole dollars.
const DOLLAR: i128 = 1_000_000;
/// The periods of a year.
const PERIODS_PER_YEAR: i128 = 13;
/// The whole of a rate in basis points.
const WHOLE: i128 = 10_000;

/// The least a stopped plant must earn a year on what its restart costs, where companies hold money back for it.
pub(crate) fn least_return(catalog: &MaterialCatalog) -> Option<u16> {
    catalog
        .market_clearing
        .as_ref()
        .and_then(|policy| policy.company_restart_return_bps)
}

/// Whether a restart that earns `earn` a period on a `plan` earns at least `least_bps` a year on it.
pub(crate) fn clears(earn: i128, plan: i128, least_bps: u16) -> Result<bool> {
    let arithmetic = MaterialCircuitError::Arithmetic;
    let earned = earn
        .checked_mul(PERIODS_PER_YEAR)
        .and_then(|year| year.checked_mul(WHOLE))
        .ok_or(arithmetic)?;
    let asked = plan.checked_mul(i128::from(least_bps)).ok_or(arithmetic)?;
    Ok(plan > 0 && earned >= asked)
}

/// The money a restart asks, in whole dollars, never less than it needs.
pub(crate) fn whole_dollars(money: i128) -> Result<u64> {
    let dollars = money.max(0).checked_add(DOLLAR - 1);
    dollars
        .and_then(|money| u64::try_from(money / DOLLAR).ok())
        .ok_or(MaterialCircuitError::Arithmetic)
}

/// What the stopped plants of each company asked of it at the last close: the company, their count and the money.
pub(crate) type Asked = BTreeMap<CompanyId, (u64, Currency)>;

/// What each company's plants asked at the last close, where companies hold money back for them.
pub(crate) fn asked(
    catalog: &MaterialCatalog,
    accounting: &CircuitAccounting,
    standing: Option<&WorkplaceStanding>,
) -> Result<Asked> {
    let mut asked = Asked::new();
    let (Some(_), Some(standing), CircuitAccounting::Monetary(economy)) =
        (least_return(catalog), standing, accounting)
    else {
        return Ok(asked);
    };
    let mut holder = BTreeMap::<SiteId, AccountId>::new();
    for claim in &economy.financial.ownership {
        holder
            .entry(claim.issuer_site_id)
            .or_insert(claim.beneficiary);
    }
    for row in standing.rows().iter().filter(|row| row.restart_asks > 0) {
        let Some(AccountId::Company(company)) = holder.get(&row.site_id) else {
            continue;
        };
        let (plants, money) = asked.entry(*company).or_insert((0, super::zero()));
        *plants = plants
            .checked_add(1)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let one = i128::from(row.restart_asks)
            .checked_mul(DOLLAR)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        *money = super::add(*money, Currency::from_micro_units(one))?;
    }
    Ok(asked)
}

/// What a company holds back: what its plants asked, or all it has beyond what it promised where that is less.
pub(crate) fn held(
    period: u64,
    company: CompanyId,
    (plants, asked): (u64, Currency),
    available: Currency,
) -> HeldForRestartReceipt {
    HeldForRestartReceipt {
        period,
        company,
        plants,
        asked,
        held: asked.min(available).max(super::zero()),
        put_in: super::zero(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plant_clears_at_the_least_return_a_year() -> Result<()> {
        // $13 a period on $1,690 is $169 a year: ten per cent exactly.
        assert!(clears(13, 1_690, 1_000)?);
        assert!(!clears(13, 1_691, 1_000)?);
        assert!(!clears(-1, 1_690, 0)?, "a loss never clears");
        assert!(!clears(13, 0, 1_000)?, "no plan has no rate");
        Ok(())
    }

    #[test]
    fn a_plant_asks_whole_dollars_and_never_less_than_it_needs() -> Result<()> {
        assert_eq!(whole_dollars(1)?, 1);
        assert_eq!(whole_dollars(DOLLAR)?, 1);
        assert_eq!(whole_dollars(DOLLAR + 1)?, 2);
        assert_eq!(whole_dollars(-5)?, 0);
        Ok(())
    }

    #[test]
    fn a_company_holds_back_no_more_than_it_has() {
        let money = |whole: i128| Currency::from_micro_units(whole * DOLLAR);
        let company = CompanyId::from_bytes([1; 32]);
        let row = |available| held(3, company, (2, money(50)), money(available)).held;
        assert_eq!(row(80), money(50));
        assert_eq!(row(30), money(30));
        assert_eq!(row(0), money(0));
    }
}
