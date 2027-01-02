//! Public budgets follow receipts (PER-380): what the funding at the open and the close share of the rule.
//!
//! A market policy that sets `public_budgets_follow_receipts` gives a public account that spends in order up
//! to a cap a budget of what it received in the closed period before: taxes, payouts from its workplaces and companies,
//! and place grants actually paid to it (ADR331 G9). The close writes that sum as the budget's `period_cap`, so
//! no field is stored beside the ones a state already has. From the second period the funding offers the whole
//! budget to the account's standing rows, each its share of the rows' amounts, as far as the account's cash
//! pays. The first period spends the opening's cap as before. Every number is whole.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    CompanyDistributionReceipt, DistributionReceipt, PublicAllocation, PublicBudget,
    PublicSpendingRule, PublicTransferTreatment, Result, TaxReceipt,
};
use crate::{
    AccountId, CircuitAccounting, MaterialCatalog, MaterialCircuitError, MaterialCircuitState,
    PublicAccountId, SiteId,
};
use babylon_kernel::currency::Currency;

/// Whether the catalog's market policy lets public budgets follow receipts.
pub(crate) fn asked_for(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.public_budgets_follow_receipts)
}

/// The periods over which an account spends down its cash above its floor: a year of four-week periods.
const SPEND_DOWN_PERIODS: i128 = 13;

/// Whether the catalog's market policy has public accounts spend their idle cash.
pub(crate) fn spends_idle_cash(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.public_budgets_spend_idle_cash)
}

/// Whether the funding at the open of `period` reads the budget the close before wrote. The first period has
/// no close before it and spends the opening's cap.
pub(super) fn applies(catalog: &MaterialCatalog, period: u64) -> bool {
    period > 1 && (asked_for(catalog) || spends_idle_cash(catalog))
}

/// The budget of an account that spends its idle cash (PER-380): what it received, and a thirteenth, rounded
/// down, of its free cash above one period of its standing rows. Where budgets do not follow receipts
/// (`follows` false) the budget is never under the rows' amounts, so that no row is offered less than it asks.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn idle_cash_budget(
    received: Currency,
    standing: Currency,
    free: Currency,
    follows: bool,
) -> Result<Currency> {
    let idle = free
        .micro_units()
        .checked_sub(standing.micro_units())
        .ok_or(MaterialCircuitError::Arithmetic)?
        .max(0);
    let budget = received
        .micro_units()
        .checked_add(idle / SPEND_DOWN_PERIODS)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let least = if follows { 0 } else { standing.micro_units() };
    Ok(Currency::from_micro_units(budget.max(least)))
}

/// The sum of each account's standing rows' amounts.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn standing(rows: &[PublicAllocation]) -> Result<BTreeMap<PublicAccountId, Currency>> {
    let mut sums = BTreeMap::new();
    for row in rows {
        let sum = sums.entry(row.public_account).or_insert_with(super::zero);
        *sum = super::add(*sum, row.amount_per_period)?;
    }
    Ok(sums)
}

/// What `budget` offers each standing row of one account, in the rows' order: `floor(budget x amount / sum of
/// the amounts)`, and the micro-units still left one each to the rows in their order, so that the offers add
/// to the budget. No row gets an offer where there is none.
///
/// # Errors
/// `FinancialInvariant` for a negative budget or a row without an amount; `Arithmetic` on overflow.
pub(super) fn offers(budget: Currency, rows: &[PublicAllocation]) -> Result<Vec<Currency>> {
    let budget = budget.micro_units();
    if budget < 0 || rows.iter().any(|r| r.amount_per_period.micro_units() <= 0) {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    let total = rows.iter().try_fold(0_i128, |sum, r| {
        sum.checked_add(r.amount_per_period.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)
    })?;
    let mut offered = Vec::with_capacity(rows.len());
    let mut given = 0_i128;
    for r in rows {
        let share = r
            .amount_per_period
            .micro_units()
            .checked_mul(budget)
            .ok_or(MaterialCircuitError::Arithmetic)?
            / total;
        given += share;
        offered.push(share);
    }
    // Each floor loses less than one micro-unit, so what is left is fewer micro-units than there are rows.
    let mut left = budget - given;
    for share in &mut offered {
        if left == 0 {
            break;
        }
        *share += 1;
        left -= 1;
    }
    Ok(offered
        .into_iter()
        .map(Currency::from_micro_units)
        .collect())
}

/// Whether the catalog's market policy sizes operating grants to their recipients' shortfalls (ADR381).
pub(crate) fn covers_shortfalls(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.public_grants_cover_shortfalls)
}

/// The money every workplace opens the next period on. Where payouts are `uncapped` that is the money of the crew it
/// has, or where that is more the wages and services of its standing plan, or a merchant's wages for `handling`, the
/// hours that everything asked of it takes (ADR383). For a workplace with a public grant that covers its need it is the
/// money it plans its next crew on (ADR384). Its owners are paid after it.
///
/// # Errors
/// What the reading of the plans refuses; a sum that does not fit.
pub(super) fn opens_on(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
    handling: &BTreeMap<SiteId, i128>,
    uncapped: bool,
) -> Result<BTreeMap<SiteId, Currency>> {
    let crews = crew_money(catalog, state)?;
    if !uncapped {
        return Ok(crews
            .into_iter()
            .map(|(site, money)| (site, money.kept()))
            .collect());
    }
    let mut opens = crate::recurring::crews::standing(catalog, state)?;
    let planned = crate::equipment::need::of_crews(catalog, state)?;
    for (&site, &asked) in planned.iter().chain(handling) {
        if !crews.contains_key(&site) {
            let money = opens.entry(site).or_insert(0);
            *money = asked.max(*money);
        }
    }
    Ok(opens
        .into_iter()
        .map(|(site, money)| (site, Currency::from_micro_units(money)))
        .collect())
}

/// The workplaces whose need of a period a public grant covers at the next open (ADR381): those with a standing
/// operating grant, where the market policy asks for it; else none.
pub(crate) fn granted(catalog: &MaterialCatalog, state: &MaterialCircuitState) -> BTreeSet<SiteId> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return BTreeSet::new();
    };
    if !covers_shortfalls(catalog) {
        return BTreeSet::new();
    }
    economy
        .financial
        .public_allocations
        .iter()
        .filter(|row| row.treatment == PublicTransferTreatment::ProviderOperatingGrant)
        .filter_map(|row| match row.recipient {
            AccountId::Site(site) => Some(site),
            _ => None,
        })
        .collect()
}

/// The money a workplace with a public grant plans its next crew on (ADR384). It plans at the close and its grant comes
/// at the open, so it must hold that money as it plans.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CrewMoney {
    /// The captured floor under which it pays its owners nothing.
    floor: Currency,
    /// What its standing plan pays as a period opens, in wages and services.
    crew: Currency,
}

impl CrewMoney {
    /// What it holds back at a close: its floor, or the crew's money where that is more.
    pub(crate) fn kept(self) -> Currency {
        self.floor.max(self.crew)
    }
    /// What it holds back above its floor.
    ///
    /// # Errors
    /// `Arithmetic` for a difference that does not fit.
    pub(crate) fn above_floor(self) -> Result<i128> {
        Ok(super::sub(self.kept(), self.floor)?.micro_units())
    }
}

/// The money of the next crew of every workplace with a public grant that covers its need; none where the market
/// policy does not ask for such grants.
///
/// # Errors
/// What the reading of the plans refuses.
pub(crate) fn crew_money(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, CrewMoney>> {
    let granted = granted(catalog, state);
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    if granted.is_empty() {
        return Ok(BTreeMap::new());
    }
    let crews = crate::equipment::need::of_crews(catalog, state)?;
    Ok(economy
        .financial
        .distributions
        .iter()
        .filter(|row| granted.contains(&row.issuer_site_id))
        .map(|row| {
            let crew = crews.get(&row.issuer_site_id).copied().unwrap_or(0);
            let money = CrewMoney {
                floor: row.cash_floor,
                crew: Currency::from_micro_units(crew),
            };
            (row.issuer_site_id, money)
        })
        .collect())
}

/// What each workplace that has owners keeps where grants cover a shortfall (ADR381): the money it plans its next crew
/// on, its floor at least (ADR384), what its standing plan costs it in a period, in wages and inputs, and the price of
/// the machines that plan runs and it does not hold.
///
/// # Errors
/// What the reading of the plans refuses; a sum that does not fit.
pub(super) fn keeps(
    catalog: &MaterialCatalog,
    state: &MaterialCircuitState,
) -> Result<BTreeMap<SiteId, Currency>> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(BTreeMap::new());
    };
    let needs = crate::equipment::need::with_machines(catalog, state)?;
    let crews = crew_money(catalog, state)?;
    economy
        .financial
        .distributions
        .iter()
        .map(|row| {
            let site = row.issuer_site_id;
            let need = needs.get(&site).copied().unwrap_or(0);
            let holds = crews
                .get(&site)
                .map_or(row.cash_floor, |money| money.kept());
            Ok((site, super::add(holds, Currency::from_micro_units(need))?))
        })
        .collect()
}

/// What a provider's cash lacks of what it keeps (ADR381): the money it plans its next crew on (ADR384), its need of a
/// period and the price of the machines its plan runs and it does not hold, less its cash, never under nothing.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn shortfall(kept: Currency, cash: Currency) -> Result<Currency> {
    Ok(super::sub(kept, cash)?.max(super::zero()))
}

/// One row's offer and what its receipt asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct RowOffer {
    pub offer: Currency,
    pub requested: Currency,
}

/// What an account with a debt book holds as it funds, and what it keeps of that before it passes anything on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct KeptBack {
    pub free: Currency,
    pub kept: Currency,
}

/// What a budget offers each row of one account, in the rows' order, and what each row's receipt asks for
/// (PER-380): each row its share of the budget (`offers`), asking for its standing amount or the offer where
/// that is more.
///
/// Where `caps` holds a cap for a row (ADR381, an operating grant's recipient's shortfall), the row is offered
/// no more than its cap and asks for no more. What the capped rows leave is offered to the account's household
/// support rows, each its share by their amounts, and each of them asks for at least what it is offered; without
/// such rows it is offered to no row. Where `kept_back` holds an account's free cash and what it keeps of it, all that
/// this cash is above the offers and what is kept is passed on instead, so that no idle cash is left.
///
/// # Errors
/// As `offers`; `FinancialInvariant` when `caps` is not one entry a row.
pub(super) fn row_offers(
    budget: Currency,
    rows: &[PublicAllocation],
    caps: Option<&[Option<Currency>]>,
    kept_back: Option<KeptBack>,
) -> Result<Vec<RowOffer>> {
    row_offers_after_returns(budget, rows, caps, kept_back, super::zero())
}

/// Only the part of the capped offers that remains after the return can
/// augment support. The book's excess is based on its original free cash.
pub(super) fn row_offers_after_returns(
    budget: Currency,
    rows: &[PublicAllocation],
    caps: Option<&[Option<Currency>]>,
    kept_back: Option<KeptBack>,
    reserved: Currency,
) -> Result<Vec<RowOffer>> {
    let mut sized: Vec<RowOffer> = offers(budget, rows)?
        .into_iter()
        .zip(rows)
        .map(|(offer, r)| RowOffer {
            offer,
            requested: r.amount_per_period.max(offer),
        })
        .collect();
    let Some(caps) = caps else {
        if reserved != super::zero() {
            return Err(MaterialCircuitError::FinancialInvariant);
        }
        return Ok(sized);
    };
    if caps.len() != rows.len() {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    let mut left = super::zero();
    for (row, cap) in sized.iter_mut().zip(caps) {
        if let Some(cap) = cap {
            left = super::add(left, super::sub(row.offer, row.offer.min(*cap))?)?;
            row.offer = row.offer.min(*cap);
            row.requested = row.requested.min(*cap);
        }
    }
    if reserved < super::zero() || reserved > left {
        return Err(MaterialCircuitError::FinancialInvariant);
    }
    if let Some(KeptBack { free, kept }) = kept_back {
        let offered = sized
            .iter()
            .try_fold(kept, |sum, row| super::add(sum, row.offer))?;
        left = super::sub(free, offered)?;
    }
    left = super::available(left.max(super::zero()), reserved)?;
    let support: Vec<usize> = (0..rows.len())
        .filter(|&i| rows[i].treatment == PublicTransferTreatment::HouseholdIncomeSupport)
        .collect();
    if support.is_empty() || left <= super::zero() {
        return Ok(sized);
    }
    let support_rows: Vec<PublicAllocation> = support.iter().map(|&i| rows[i].clone()).collect();
    for (&i, extra) in support.iter().zip(offers(left, &support_rows)?) {
        let row = &mut sized[i];
        row.offer = super::add(row.offer, extra)?;
        row.requested = row.requested.max(row.offer);
    }
    Ok(sized)
}

/// What an account without a debt book pays its rows from its free cash: each its offer, in the rows' order, as far as
/// the cash goes. What reaches the offices of the first rank is then shared over what each was offered, so that a
/// short account cuts them together and none is closed for coming last
/// (D261230-a-short-budget-cuts-its-offices-together).
///
/// # Errors
/// `Arithmetic` for a sum that does not fit.
pub(super) fn paid_from_receipts(
    rows: &[PublicAllocation],
    offers: &[RowOffer],
    free: Currency,
) -> Result<Vec<Currency>> {
    let mut remaining = free;
    let mut paid = Vec::with_capacity(rows.len());
    for offer in offers {
        let amount = offer.offer.min(remaining);
        remaining = super::sub(remaining, amount)?;
        paid.push(amount);
    }
    let offices: Vec<usize> = (0..rows.len())
        .filter(|&i| {
            rows[i].priority == 0
                && rows[i].treatment == PublicTransferTreatment::ProviderOperatingGrant
        })
        .collect();
    let reached = offices
        .iter()
        .try_fold(super::zero(), |sum, &i| super::add(sum, paid[i]))?;
    let weights: Vec<i128> = offices
        .iter()
        .map(|&i| offers[i].offer.micro_units())
        .collect();
    for (&i, share) in offices
        .iter()
        .zip(super::debt::split(reached.micro_units(), &weights)?)
    {
        paid[i] = Currency::from_micro_units(share);
    }
    Ok(paid)
}

/// What each public account received in the period the receipts close: the taxes collected for it, and what
/// the workplaces and the companies it owns paid it. An account that received nothing has no entry.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn received(
    taxes: &[TaxReceipt],
    distributions: &[DistributionReceipt],
    company_distributions: &[CompanyDistributionReceipt],
) -> Result<BTreeMap<PublicAccountId, Currency>> {
    let collected = taxes.iter().map(|r| (r.public_recipient, r.collected));
    let paid_out = distributions
        .iter()
        .map(|r| (r.beneficiary, r.paid))
        .chain(
            company_distributions
                .iter()
                .map(|r| (r.beneficiary, r.paid)),
        )
        .filter_map(|(beneficiary, paid)| match beneficiary {
            AccountId::Public(account) => Some((account, paid)),
            _ => None,
        });
    let mut sums = BTreeMap::new();
    for (account, amount) in collected.chain(paid_out) {
        let sum = sums.entry(account).or_insert_with(super::zero);
        *sum = super::add(*sum, amount)?;
    }
    Ok(sums)
}

/// Each capped budget's cap becomes what its account received; an account that received nothing has a budget
/// of nothing. A budget in proportion has no cap and is left as it is.
pub(super) fn write_budgets(
    budgets: &mut [PublicBudget],
    received: &BTreeMap<PublicAccountId, Currency>,
) {
    for budget in budgets {
        if budget.rule == PublicSpendingRule::CappedInOrder {
            budget.period_cap = received
                .get(&budget.public_account)
                .copied()
                .unwrap_or_else(super::zero);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        idle_cash_budget, offers, paid_from_receipts, received, row_offers, shortfall, standing,
        write_budgets, KeptBack, RowOffer,
    };
    use crate::{
        AccountId, CompanyDistributionReceipt, CompanyId, DistributionReceipt,
        FinalDemandPrincipalId, MaterialCircuitError, PublicAccountId, PublicAllocation,
        PublicBudget, PublicSpendingRule, PublicTransferTreatment, SiteId, TaxBasis, TaxReceipt,
    };
    use babylon_kernel::currency::Currency;

    fn money(micros: i128) -> Currency {
        Currency::from_micro_units(micros)
    }

    fn account(tag: u8) -> PublicAccountId {
        PublicAccountId::from_bytes([tag; 32])
    }

    fn row(amount: i128) -> PublicAllocation {
        PublicAllocation {
            public_account: account(1),
            recipient: AccountId::Site(SiteId::from_bytes([9; 32])),
            treatment: PublicTransferTreatment::ProviderOperatingGrant,
            priority: 0,
            amount_per_period: money(amount),
        }
    }

    fn micros(offered: &[Currency]) -> Vec<i128> {
        offered.iter().map(|c| c.micro_units()).collect()
    }

    #[test]
    fn a_short_account_cuts_its_offices_together_and_the_rest_in_order() {
        let mut rows = vec![row(60), row(30), row(20), row(10)];
        rows[2].treatment = PublicTransferTreatment::AgencyPayroll;
        rows[3].treatment = PublicTransferTreatment::HouseholdIncomeSupport;
        rows[3].priority = 1;
        let offers: Vec<RowOffer> = rows
            .iter()
            .map(|r| RowOffer {
                offer: r.amount_per_period,
                requested: r.amount_per_period,
            })
            .collect();
        let paid = |free| {
            micros(&paid_from_receipts(&rows, &offers, money(free)).expect("the rows are paid"))
        };
        assert_eq!(paid(120), [60, 30, 20, 10], "enough for all");
        assert_eq!(paid(95), [60, 30, 5, 0], "enough for the offices");
        assert_eq!(paid(60), [40, 20, 0, 0], "each office a third less");
        assert_eq!(paid(0), [0, 0, 0, 0]);
    }

    #[test]
    fn idle_cash_above_one_period_of_the_rows_is_spent_a_thirteenth_a_period() {
        // 1,040 free, 40 standing: 1,000 idle, 76 of it this period, beside the 12 received.
        let budget = idle_cash_budget(money(12), money(40), money(1_040), false).expect("budget");
        assert_eq!(budget, money(88));
        // Free cash at or under one period of the rows is not idle.
        for free in [0, 39, 40, 52] {
            assert_eq!(
                idle_cash_budget(money(90), money(40), money(free), false),
                Ok(money(90))
            );
        }
    }

    #[test]
    fn the_budget_is_never_under_the_rows_unless_budgets_follow_receipts() {
        assert_eq!(
            idle_cash_budget(money(12), money(40), money(100), false),
            Ok(money(40)),
            "twelve received and four of the idle sixty: the rows' forty stand"
        );
        assert_eq!(
            idle_cash_budget(money(12), money(40), money(100), true),
            Ok(money(16)),
            "following receipts, the budget is the receipts and the idle share"
        );
        assert_eq!(
            idle_cash_budget(money(0), money(40), money(0), true),
            Ok(money(0))
        );
    }

    #[test]
    fn the_standing_amounts_add_by_account() {
        let other = PublicAllocation {
            public_account: account(2),
            ..row(7)
        };
        let sums = standing(&[row(300), row(100), other]).expect("sums");
        assert_eq!(sums.get(&account(1)), Some(&money(400)));
        assert_eq!(sums.get(&account(2)), Some(&money(7)));
    }

    #[test]
    fn a_budget_of_the_rows_amounts_offers_each_row_its_amount() {
        let rows = [row(300), row(100), row(600)];
        let offered = offers(money(1_000), &rows).expect("offers");
        assert_eq!(micros(&offered), [300, 100, 600]);
    }

    #[test]
    fn a_smaller_and_a_larger_budget_keep_the_rows_proportions() {
        let rows = [row(300), row(100), row(600)];
        assert_eq!(
            micros(&offers(money(500), &rows).expect("offers")),
            [150, 50, 300]
        );
        assert_eq!(
            micros(&offers(money(2_000), &rows).expect("offers")),
            [600, 200, 1_200]
        );
    }

    #[test]
    fn the_micro_units_the_floors_lose_go_to_the_first_rows() {
        let rows = [row(1), row(1), row(1)];
        let offered = offers(money(11), &rows).expect("offers");
        assert_eq!(micros(&offered), [4, 4, 3]);
        assert_eq!(micros(&offered).iter().sum::<i128>(), 11);
    }

    #[test]
    fn no_budget_offers_nothing_and_no_rows_get_no_offer() {
        let rows = [row(300), row(100)];
        assert_eq!(micros(&offers(money(0), &rows).expect("offers")), [0, 0]);
        assert_eq!(micros(&offers(money(7), &[]).expect("offers")), [0_i128; 0]);
    }

    fn support(amount: i128) -> PublicAllocation {
        PublicAllocation {
            recipient: AccountId::Household(FinalDemandPrincipalId::from_bytes([4; 32])),
            treatment: PublicTransferTreatment::HouseholdIncomeSupport,
            priority: 1,
            ..row(amount)
        }
    }

    fn sized(offered: &[RowOffer]) -> Vec<(i128, i128)> {
        offered
            .iter()
            .map(|o| (o.offer.micro_units(), o.requested.micro_units()))
            .collect()
    }

    #[test]
    fn without_caps_each_row_asks_its_amount_or_its_offer() {
        let rows = [row(300), support(100)];
        let offered = row_offers(money(800), &rows, None, None).expect("offers");
        assert_eq!(sized(&offered), [(600, 600), (200, 200)]);
        let offered = row_offers(money(200), &rows, None, None).expect("offers");
        assert_eq!(sized(&offered), [(150, 300), (50, 100)]);
    }

    #[test]
    fn a_grant_is_capped_at_its_shortfall_and_the_rest_goes_to_household_support() {
        // 1,000 offered 600 / 200 / 200; the first grant lacks 100, the second nothing.
        let rows = [row(300), row(100), support(60), support(40)];
        let caps = [Some(money(100)), Some(money(0)), None, None];
        let offered = row_offers(money(1_000), &rows, Some(&caps), None).expect("offers");
        // 600 - 100 + 200 left: 700, dealt 60:40 to the support rows on top of their 120 and 80.
        assert_eq!(
            sized(&offered),
            [(100, 100), (0, 0), (540, 540), (360, 360)]
        );
        let total: i128 = offered.iter().map(|o| o.offer.micro_units()).sum();
        assert_eq!(total, 1_000, "the budget is offered whole");
    }

    #[test]
    fn a_book_passes_on_all_its_cash_above_what_it_keeps() {
        // The grant takes 50 and support 100 of a budget of 400.
        let rows = [row(300), support(100)];
        let caps = [Some(money(50)), None];
        let passed = |free, kept| {
            let kept_back = KeptBack {
                free: money(free),
                kept: money(kept),
            };
            let offered = row_offers(money(400), &rows, Some(&caps), Some(kept_back));
            sized(&offered.expect("offers"))
        };
        assert_eq!(passed(550, 400), [(50, 50), (100, 100)], "nothing above it");
        assert_eq!(passed(600, 400), [(50, 50), (150, 150)], "50 above it");
        assert_eq!(passed(900, 400), [(50, 50), (450, 450)], "350 above it");
        assert_eq!(passed(10, 400), [(50, 50), (100, 100)], "short of its rows");
    }

    #[test]
    fn an_account_without_support_keeps_what_the_grants_leave() {
        let only =
            row_offers(money(300), &[row(300)], Some(&[Some(money(50))]), None).expect("offers");
        assert_eq!(sized(&only), [(50, 50)]);
    }

    #[test]
    fn a_shortfall_is_what_the_cash_lacks_of_the_floor() {
        assert_eq!(shortfall(money(100), money(30)), Ok(money(70)));
        assert_eq!(shortfall(money(100), money(130)), Ok(money(0)));
        assert_eq!(shortfall(money(0), money(0)), Ok(money(0)));
    }

    #[test]
    fn caps_are_one_a_row() {
        assert_eq!(
            row_offers(money(10), &[row(1), row(1)], Some(&[None]), None),
            Err(MaterialCircuitError::FinancialInvariant)
        );
    }

    #[test]
    fn a_negative_budget_is_refused() {
        assert_eq!(
            offers(money(-1), &[row(1)]),
            Err(MaterialCircuitError::FinancialInvariant)
        );
    }

    fn tax(recipient: u8, collected: i128) -> TaxReceipt {
        TaxReceipt {
            period: 1,
            payer: AccountId::Site(SiteId::from_bytes([7; 32])),
            public_recipient: account(recipient),
            basis: TaxBasis::WageIncome,
            rate_bps: 100,
            taxable_amount: money(collected * 200),
            assessed: money(collected * 2),
            collected: money(collected),
            uncollected: money(collected),
        }
    }

    fn payout(beneficiary: AccountId, paid: i128) -> DistributionReceipt {
        DistributionReceipt {
            period: 1,
            issuer_site_id: SiteId::from_bytes([7; 32]),
            beneficiary,
            shares: 1,
            total_shares: 1,
            eligible_earnings: money(paid),
            declared_total: money(paid),
            paid: money(paid),
        }
    }

    fn company_payout(beneficiary: AccountId, paid: i128) -> CompanyDistributionReceipt {
        CompanyDistributionReceipt {
            period: 1,
            company: CompanyId::from_bytes([5; 32]),
            beneficiary,
            weight: 1,
            total_weight: 1,
            eligible_earnings: money(paid),
            protected_contributions: money(0),
            declared: money(paid),
            paid: money(paid),
        }
    }

    #[test]
    fn receipts_are_the_taxes_collected_and_the_payouts_to_the_account() {
        let household = AccountId::Household(FinalDemandPrincipalId::from_bytes([3; 32]));
        let sums = received(
            &[tax(1, 40), tax(2, 5), tax(1, 2)],
            &[
                payout(AccountId::Public(account(1)), 30),
                payout(household, 900),
            ],
            &[
                company_payout(AccountId::Public(account(1)), 8),
                company_payout(household, 700),
            ],
        )
        .expect("sums");
        assert_eq!(sums.get(&account(1)), Some(&money(80)));
        assert_eq!(sums.get(&account(2)), Some(&money(5)));
        assert_eq!(sums.len(), 2, "what a household was paid is no receipt");
    }

    #[test]
    fn the_close_writes_the_receipts_as_the_cap_of_a_capped_budget_only() {
        let budget = |tag, rule| PublicBudget {
            public_account: account(tag),
            period_cap: money(if rule == PublicSpendingRule::CappedInOrder {
                1_000
            } else {
                0
            }),
            cash_floor: money(0),
            rule,
        };
        let mut budgets = [
            budget(1, PublicSpendingRule::CappedInOrder),
            budget(2, PublicSpendingRule::CashInProportion),
            budget(3, PublicSpendingRule::CappedInOrder),
        ];
        let sums = received(&[tax(1, 40), tax(2, 5)], &[], &[]).expect("sums");
        write_budgets(&mut budgets, &sums);
        assert_eq!(budgets[0].period_cap, money(40));
        assert_eq!(
            budgets[1].period_cap,
            money(0),
            "a budget in proportion has no cap"
        );
        assert_eq!(
            budgets[2].period_cap,
            money(0),
            "nothing received is a budget of nothing"
        );
    }
}
