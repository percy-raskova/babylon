//! What every household has still to buy this period, and what it bought of its wants.
//!
//! A household's list holds its needs (tier 1) and its wants (tiers 2 and 3). The list gives each
//! rung of a bid its reserve: the posted cost of what is ahead of it in the list and still to buy.

use super::records::{self, HouseholdTierReceipt, HouseholdWantReceipt};
use crate::clearing::{BidRung, OneHousehold};
use crate::custom::{purse, Dealing, SharedCustom};
use crate::recurring::households;
use crate::recurring::households::Intent;
use crate::services::Request;
use crate::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, GoodId, HouseholdCohort, HouseholdNeed,
    HouseholdPurchasePolicy, HouseholdWant, MarketClearingPolicy, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, MonetaryCircuit, OrderId, RecurringEconomy, SiteId,
    TaxBasis, UnitId, WageAccrualReceipt, WantTier,
};
use babylon_kernel::currency::Currency;
use std::collections::{BTreeMap, BTreeSet};

type Product = (FinalDemandPrincipalId, GoodId, UnitId);

/// One need or want of one account.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ListItem {
    pub principal: FinalDemandPrincipalId,
    /// 1 for a need, 2 for a comfort, 3 for a luxury.
    pub tier: u8,
    /// The product's place in the order of paying; `usize::MAX` for a need outside it.
    pub place: usize,
    pub good: GoodId,
    pub unit: UnitId,
    pub seller: SiteId,
    pub order_id: OrderId,
    pub posted: Currency,
    pub wanted: u64,
    pub bought: u64,
    pub still: u64,
    /// The market's price once the item's market has cleared.
    pub cleared: Option<Currency>,
    /// The most one unit may cost, where the policy limits it (ADR407).
    pub dearest: Option<Currency>,
}

impl ListItem {
    /// An item no market has cleared yet: everything wanted is still to buy.
    #[must_use]
    #[allow(
        clippy::too_many_arguments,
        reason = "one flat row of the list; the fields are its columns"
    )]
    pub(crate) fn new(
        product: Product,
        tier: u8,
        place: usize,
        seller: SiteId,
        order_id: OrderId,
        posted: Currency,
        wanted: u64,
    ) -> Self {
        Self {
            principal: product.0,
            tier,
            place,
            good: product.1,
            unit: product.2,
            seller,
            order_id,
            posted,
            wanted,
            bought: 0,
            still: wanted,
            cleared: None,
            dearest: None,
        }
    }

    /// The item with a limit on what one unit may cost.
    #[must_use]
    pub(crate) fn within(mut self, dearest: Option<Currency>) -> Self {
        self.dearest = dearest;
        self
    }

    fn product(&self) -> Product {
        (self.principal, self.good, self.unit)
    }

    /// The order of the list: account, tier, good, unit, and the seller within a product.
    fn sort_key(&self) -> (FinalDemandPrincipalId, u8, GoodId, UnitId, SiteId) {
        (self.principal, self.tier, self.good, self.unit, self.seller)
    }

    fn cost_still(&self) -> Result<i128, MaterialCircuitError> {
        records::value(self.still, self.posted)
    }
}

/// One rung of a bid with the order it would be bought under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ListRung {
    pub tier: u8,
    pub order_id: OrderId,
    pub rung: BidRung,
    /// The most one unit may cost the rung (ADR407).
    pub dearest: Option<Currency>,
}

/// What every household has still to buy this period, and what it bought of its wants.
#[derive(Debug, Clone, Default)]
pub(crate) struct HouseholdLists {
    /// Sorted by account, tier, good, unit and seller: one item a seller of the product.
    items: Vec<ListItem>,
    /// Every account of the period, in order.
    principals: Vec<FinalDemandPrincipalId>,
    /// The order a need rung would carry for a product the account wants and does not need, at each of
    /// its sellers.
    bare_needs: BTreeMap<(Product, SiteId), OrderId>,
    /// The order id of every want, so a household moment asks once per order, not once per item.
    want_orders: BTreeSet<OrderId>,
    /// The wage tax each account owes for the period as the lists opened: held back from every want.
    tax_ahead: BTreeMap<FinalDemandPrincipalId, Currency>,
}

impl HouseholdLists {
    /// The list of the period: empty unless the catalog has a market policy with wants.
    ///
    /// `wage_accruals` are the wages the period has booked so far: those paid at its opening, before
    /// any buying (rule R6). They give each account's wage tax, which is ahead of its wants.
    ///
    /// # Errors
    /// The refusals of the household intents and of the service requests; `PurchaseInvariant` for a
    /// bought product with no offer; `FinalDemandInvariant` for a want with no purchase row or cohort;
    /// `Arithmetic`, or `FinancialInvariant` for a tax row the close would refuse too.
    pub(crate) fn open(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
        wage_accruals: &[WageAccrualReceipt],
        custom: &SharedCustom,
    ) -> Result<Self, MaterialCircuitError> {
        let Some(policy) = catalog
            .market_clearing
            .as_ref()
            .filter(|policy| !policy.household_wants.is_empty())
        else {
            return Ok(Self::default());
        };
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return Ok(Self::default());
        };
        let Some(rows) = &economy.recurring else {
            return Ok(Self::default());
        };
        // The period's own validation first, so a malformed state gets its own refusal, not one of the
        // intents or the requests.
        crate::recurring::validate(catalog, state)?;
        let opening = Opening::new(
            catalog,
            state,
            policy,
            rows,
            custom,
            households::household_intents(catalog, state, rows, custom)?,
            crate::services::requests(catalog, state, custom)?,
        );
        let mut lists = Self {
            principals: rows.households.iter().map(|r| r.principal_id).collect(),
            tax_ahead: wage_tax_ahead(economy, state.period, wage_accruals)?,
            ..Self::default()
        };
        let mut needed: BTreeSet<Product> = BTreeSet::new();
        for need in &catalog.household_needs {
            for item in opening.need_items(need)? {
                needed.insert(item.product());
                lists.items.push(item);
            }
        }
        for want in &policy.household_wants {
            let key = (want.principal_id, want.good_id, want.unit_id);
            for (item, bare) in opening.want_items(want)? {
                if !needed.contains(&key) {
                    lists.bare_needs.insert((key, item.seller), bare);
                }
                lists.items.push(item);
            }
        }
        lists.items.sort_by_key(ListItem::sort_key);
        lists.want_orders = lists
            .items
            .iter()
            .filter(|i| i.tier > 1)
            .map(|i| i.order_id)
            .collect();
        Ok(lists)
    }

    /// Tests only: a list from hand-built items, without a catalog or a state.
    #[cfg(test)]
    pub(crate) fn from_items(mut items: Vec<ListItem>) -> Self {
        items.sort_by_key(ListItem::sort_key);
        let mut principals: Vec<_> = items.iter().map(|i| i.principal).collect();
        principals.dedup();
        let want_orders = items
            .iter()
            .filter(|i| i.tier > 1)
            .map(|i| i.order_id)
            .collect();
        Self {
            items,
            principals,
            bare_needs: BTreeMap::new(),
            want_orders,
            tax_ahead: BTreeMap::new(),
        }
    }

    /// Tests only: the wage tax an account owes for the period.
    #[cfg(test)]
    pub(crate) fn with_tax_ahead(
        mut self,
        principal: FinalDemandPrincipalId,
        amount: Currency,
    ) -> Self {
        self.tax_ahead.insert(principal, amount);
        self
    }

    /// The wage tax the account owes for the period as the lists opened: what the close will assess
    /// on the wages paid at the opening. 0 for an account with no wage tax row.
    #[must_use]
    pub(crate) fn tax_ahead(&self, principal: FinalDemandPrincipalId) -> Currency {
        self.tax_ahead
            .get(&principal)
            .copied()
            .unwrap_or_else(|| Currency::from_micro_units(0))
    }

    /// Tests only: seed the need rung of a product the account only wants, at one of its sellers.
    #[cfg(test)]
    pub(crate) fn with_bare_need(
        mut self,
        product: Product,
        seller: SiteId,
        order: OrderId,
    ) -> Self {
        self.bare_needs.insert((product, seller), order);
        self
    }

    /// Tests only: the items of one account, in the order of the list.
    #[cfg(test)]
    pub(crate) fn account_items(&self, principal: FinalDemandPrincipalId) -> &[ListItem] {
        self.account(principal)
    }

    fn account(&self, principal: FinalDemandPrincipalId) -> &[ListItem] {
        let start = self.items.partition_point(|i| i.principal < principal);
        let end = self.items.partition_point(|i| i.principal <= principal);
        &self.items[start..end]
    }

    /// The posted cost of what is ahead of `want` in its account's list and still to buy: needs, and
    /// wants of an earlier tier or, inside its tier, of an earlier place, of every other product.
    fn reserve(account: &[ListItem], want: &ListItem) -> Result<Currency, MaterialCircuitError> {
        let mut total = 0_i128;
        for item in account {
            let ahead =
                item.tier < want.tier || (item.tier == want.tier && item.place < want.place);
            if ahead && item.product() != want.product() {
                total = total
                    .checked_add(item.cost_still()?)
                    .ok_or(MaterialCircuitError::Arithmetic)?;
            }
        }
        Ok(Currency::from_micro_units(total))
    }

    /// The rungs of one account in one market, the market of one seller: its need (`need` units, reserve
    /// 0), then each want of the product at that seller, each with its reserve.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a product the account neither needs nor wants at the seller;
    /// `Arithmetic`.
    pub(crate) fn rungs(
        &self,
        principal: FinalDemandPrincipalId,
        good: GoodId,
        unit: UnitId,
        seller: SiteId,
        need: u64,
    ) -> Result<Vec<ListRung>, MaterialCircuitError> {
        let account = self.account(principal);
        let tax = self.tax_ahead(principal).micro_units();
        let key = (principal, good, unit);
        let needed = account
            .iter()
            .find(|i| i.tier == 1 && i.product() == key && i.seller == seller);
        let need_order = needed
            .map(|i| i.order_id)
            .or_else(|| self.bare_needs.get(&(key, seller)).copied())
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        let mut rungs = vec![ListRung {
            tier: 1,
            order_id: need_order,
            rung: BidRung {
                wanted: need,
                reserve: Currency::from_micro_units(0),
            },
            dearest: needed.and_then(|i| i.dearest),
        }];
        for want in account
            .iter()
            .filter(|i| i.tier > 1 && i.product() == key && i.seller == seller)
        {
            rungs.push(ListRung {
                tier: want.tier,
                order_id: want.order_id,
                rung: BidRung {
                    wanted: want.wanted,
                    reserve: Currency::from_micro_units(
                        Self::reserve(account, want)?
                            .micro_units()
                            .checked_add(tax)
                            .ok_or(MaterialCircuitError::Arithmetic)?,
                    ),
                },
                dearest: want.dearest,
            });
        }
        Ok(rungs)
    }

    /// Record each rung's (order id, bought), the need's included, and settle the product's items at the
    /// seller whose market cleared.
    ///
    /// A need is still to buy by the part it did not get; a want is done whatever it got.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for an order that is not an item of the product (the bare need rung
    /// of a product only wanted is one, but may buy only 0), more bought than wanted, a price below
    /// the posted one, or a product settled twice.
    pub(crate) fn settle(
        &mut self,
        principal: FinalDemandPrincipalId,
        good: GoodId,
        unit: UnitId,
        seller: SiteId,
        bought: &[(OrderId, u64)],
        price: Currency,
    ) -> Result<(), MaterialCircuitError> {
        let start = self.items.partition_point(|i| i.principal < principal);
        let end = self.items.partition_point(|i| i.principal <= principal);
        let key = (principal, good, unit);
        let bare = self.bare_needs.get(&(key, seller)).copied();
        let account = &mut self.items[start..end];
        for (order, quantity) in bought {
            if Some(*order) == bare {
                // The need rung of a product the account only wants: it wants 0, so it buys 0.
                if *quantity != 0 {
                    return Err(MaterialCircuitError::MarketClearingInvariant);
                }
            } else if !account
                .iter()
                .any(|i| i.product() == key && i.seller == seller && i.order_id == *order)
            {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            }
        }
        for item in account
            .iter_mut()
            .filter(|i| i.product() == key && i.seller == seller)
        {
            let got = bought
                .iter()
                .filter(|(order, _)| *order == item.order_id)
                .try_fold(0_u64, |sum, (_, quantity)| sum.checked_add(*quantity))
                .ok_or(MaterialCircuitError::Arithmetic)?;
            if item.cleared.is_some() || got > item.wanted || price < item.posted {
                return Err(MaterialCircuitError::MarketClearingInvariant);
            }
            item.bought = got;
            item.still = if item.tier == 1 { item.wanted - got } else { 0 };
            item.cleared = Some(price);
        }
        Ok(())
    }

    /// The items of one account's product at one seller, in tier order.
    fn seller_items(
        &mut self,
        key: Product,
        seller: SiteId,
    ) -> impl Iterator<Item = &mut ListItem> {
        let start = self.items.partition_point(|i| i.principal < key.0);
        let end = self.items.partition_point(|i| i.principal <= key.0);
        self.items[start..end]
            .iter_mut()
            .filter(move |i| i.product() == key && i.seller == seller)
    }

    /// The carry gives `quantity` more units of `tier` (1 the need, 2 comfort, 3 luxury) to the item at the
    /// seller whose market is about to clear: its `wanted` and `still` grow together.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a product with no item of that tier at the seller, or an item already
    /// cleared; `Arithmetic` on overflow.
    pub(crate) fn raise(
        &mut self,
        key: Product,
        seller: SiteId,
        tier: u8,
        quantity: u64,
    ) -> Result<(), MaterialCircuitError> {
        if quantity == 0 {
            return Ok(());
        }
        let item = self
            .seller_items(key, seller)
            .find(|i| i.tier == tier && i.cleared.is_none())
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        item.wanted = item
            .wanted
            .checked_add(quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        item.still = item
            .still
            .checked_add(quantity)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        Ok(())
    }

    /// The carry took `quantity` units of `tier` away from the item at the seller whose market has cleared and
    /// could not serve them: a need's `still` and a want's `wanted` fall, so that each unit is counted once.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a product with no item of that tier at the seller, or more units than the
    /// item left unserved.
    pub(crate) fn lower(
        &mut self,
        key: Product,
        seller: SiteId,
        tier: u8,
        quantity: u64,
    ) -> Result<(), MaterialCircuitError> {
        if quantity == 0 {
            return Ok(());
        }
        let item = self
            .seller_items(key, seller)
            .find(|i| i.tier == tier)
            .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        if tier == 1 {
            item.still = item
                .still
                .checked_sub(quantity)
                .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        } else {
            // A want's `wanted` never falls below what it bought.
            item.wanted = item
                .wanted
                .checked_sub(quantity)
                .filter(|&wanted| wanted >= item.bought)
                .ok_or(MaterialCircuitError::MarketClearingInvariant)?;
        }
        Ok(())
    }

    /// What the account's product at the seller left unserved once its market has cleared: the need's `still`,
    /// and for each want tier what was wanted and not bought (comfort, then luxury).
    pub(crate) fn unmet(&self, key: Product, seller: SiteId) -> [u64; 3] {
        let account = self.account(key.0);
        let mut unmet = [0_u64; 3];
        for item in account
            .iter()
            .filter(|i| i.product() == key && i.seller == seller)
        {
            match item.tier {
                1 => unmet[0] = item.still,
                2 | 3 => {
                    unmet[usize::from(item.tier) - 1] = item.wanted.saturating_sub(item.bought);
                }
                _ => {}
            }
        }
        unmet
    }

    /// The posted cost of what the lists' wants ask at each seller, by account's product and seller: the part
    /// of a shared product's purse that each seller's wants claim.
    ///
    /// # Errors
    /// `Arithmetic` on overflow.
    pub(crate) fn want_costs(
        &self,
    ) -> Result<BTreeMap<(Product, SiteId), u128>, MaterialCircuitError> {
        let mut costs = BTreeMap::new();
        for item in self.items.iter().filter(|i| i.tier > 1) {
            let cost = purse::posted_cost(item.wanted, item.posted)?;
            let total: &mut u128 = costs.entry((item.product(), item.seller)).or_default();
            *total = total
                .checked_add(cost)
                .ok_or(MaterialCircuitError::Arithmetic)?;
        }
        Ok(costs)
    }

    /// Whether the period's lists hold nothing: a catalog without wants.
    pub(crate) fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub(crate) fn is_want_order(&self, order: OrderId) -> bool {
        self.want_orders.contains(&order)
    }

    /// One row per want and two per account, at posted prices; empty when no account wants anything.
    ///
    /// # Errors
    /// `MarketClearingInvariant` for a record that does not hold together; `Arithmetic`.
    pub(crate) fn receipts(
        &self,
        period: u64,
    ) -> Result<(Vec<HouseholdWantReceipt>, Vec<HouseholdTierReceipt>), MaterialCircuitError> {
        let mut wants = vec![];
        for item in self.items.iter().filter(|i| i.tier > 1) {
            wants.push(HouseholdWantReceipt {
                period,
                principal_id: item.principal,
                tier: tier_of(item.tier)?,
                seller_site_id: item.seller,
                good_id: item.good,
                unit_id: item.unit,
                order_id: item.order_id,
                wanted_quantity: item.wanted,
                bought_quantity: item.bought,
                posted_price: item.posted,
                unit_price: item.cleared.unwrap_or(item.posted),
            });
        }
        let mut tiers = vec![];
        if !self.items.is_empty() {
            let grouped = records::group_by_tier(&wants);
            for &principal in &self.principals {
                for tier in [WantTier::Comfort, WantTier::Luxury] {
                    let (wanted, bought) = records::tier_sums(grouped.get(&(principal, tier)))?;
                    tiers.push(HouseholdTierReceipt {
                        period,
                        principal_id: principal,
                        tier,
                        wanted_value: Currency::from_micro_units(wanted),
                        bought_value: Currency::from_micro_units(bought),
                    });
                }
            }
        }
        records::validate_records(&wants, &tiers)?;
        Ok((wants, tiers))
    }
}

/// The wage tax each account owes for the period: for every wage tax row of a household payer,
/// the same fraction of the wages booked that `collect_taxes` assesses at the close.
fn wage_tax_ahead(
    economy: &MonetaryCircuit,
    period: u64,
    accruals: &[WageAccrualReceipt],
) -> Result<BTreeMap<FinalDemandPrincipalId, Currency>, MaterialCircuitError> {
    // The period's wages of each payee, summed once: a scan of the accruals for every tax row is a
    // square when both families hold a row for every account.
    let mut booked: BTreeMap<AccountId, i128> = BTreeMap::new();
    for accrual in accruals.iter().filter(|a| a.period == period) {
        let sum = booked.entry(accrual.payee).or_insert(0_i128);
        *sum = sum
            .checked_add(accrual.amount.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut owed = BTreeMap::new();
    for row in &economy.financial.taxes {
        let (AccountId::Household(principal), TaxBasis::WageIncome) = (row.payer, row.basis) else {
            continue;
        };
        let wages = booked.get(&row.payer).copied().unwrap_or(0);
        let due = crate::financial::fraction(
            Currency::from_micro_units(wages),
            u64::from(row.rate_bps),
            10_000,
        )?;
        let total = owed.entry(principal).or_insert(0_i128);
        *total = total
            .checked_add(due.micro_units())
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    Ok(owed
        .into_iter()
        .map(|(principal, micro)| (principal, Currency::from_micro_units(micro)))
        .collect())
}

/// What the list of a period is read from, with each family of rows indexed by the key a need or a
/// want looks it up by (a key's rows, in the order given): the national world has tens of thousands of
/// accounts, and a scan for every one of them is a square.
struct Opening<'a> {
    catalog: &'a MaterialCatalog,
    state: &'a MaterialCircuitState,
    policy: &'a MarketClearingPolicy,
    custom: &'a SharedCustom,
    intents: Vec<Intent>,
    requests: Vec<Request>,
    /// The posted price of each seller's product.
    offers: BTreeMap<(SiteId, GoodId, UnitId), Currency>,
    /// The purchase rows of each account's product, one a seller, in seller order.
    purchases: BTreeMap<Product, Vec<&'a HouseholdPurchasePolicy>>,
    /// The cohort of each account.
    cohorts: BTreeMap<FinalDemandPrincipalId, &'a HouseholdCohort>,
    /// The places in `intents` of each account's product, one a seller.
    intent_places: BTreeMap<Product, Vec<usize>>,
    /// The places in `requests` of each household's requests of a service as a need (one without a
    /// tier), one a provider.
    need_requests: BTreeMap<Product, Vec<usize>>,
}

/// The first value of each key, in the order given.
fn first_by_key<K: Ord, V>(rows: impl Iterator<Item = (K, V)>) -> BTreeMap<K, V> {
    let mut map = BTreeMap::new();
    for (key, value) in rows {
        map.entry(key).or_insert(value);
    }
    map
}

/// Every value of each key, in the order given.
fn all_by_key<K: Ord, V>(rows: impl Iterator<Item = (K, V)>) -> BTreeMap<K, Vec<V>> {
    let mut map = BTreeMap::<K, Vec<V>>::new();
    for (key, value) in rows {
        map.entry(key).or_default().push(value);
    }
    map
}

impl<'a> Opening<'a> {
    fn new(
        catalog: &'a MaterialCatalog,
        state: &'a MaterialCircuitState,
        policy: &'a MarketClearingPolicy,
        rows: &'a RecurringEconomy,
        custom: &'a SharedCustom,
        intents: Vec<Intent>,
        requests: Vec<Request>,
    ) -> Self {
        Self {
            offers: first_by_key(
                rows.offers
                    .iter()
                    .map(|r| ((r.site_id, r.good_id, r.unit_id), r.unit_price)),
            ),
            purchases: all_by_key(
                rows.household_purchases
                    .iter()
                    .map(|p| ((p.principal_id, p.good_id, p.unit_id), p)),
            ),
            cohorts: first_by_key(rows.households.iter().map(|c| (c.principal_id, c))),
            intent_places: all_by_key(
                intents
                    .iter()
                    .enumerate()
                    .map(|(at, i)| ((i.principal_id, i.good_id, i.unit_id), at)),
            ),
            need_requests: all_by_key(requests.iter().enumerate().filter_map(|(at, r)| {
                match (r.tier, r.buyer) {
                    (None, AccountId::Household(principal)) => {
                        Some(((principal, r.good, r.unit), at))
                    }
                    _ => None,
                }
            })),
            catalog,
            state,
            policy,
            custom,
            intents,
            requests,
        }
    }

    fn posted(
        &self,
        seller: SiteId,
        good: GoodId,
        unit: UnitId,
    ) -> Result<Currency, MaterialCircuitError> {
        self.offers
            .get(&(seller, good, unit))
            .copied()
            .ok_or(MaterialCircuitError::PurchaseInvariant)
    }

    /// A need: one item a seller of its product, each seller, order and quantity today's, from the
    /// intent or the service request of that seller.
    fn need_items(&self, need: &HouseholdNeed) -> Result<Vec<ListItem>, MaterialCircuitError> {
        let key = (need.principal_id, need.good_id, need.unit_id);
        let place = self.policy.place(key.1, key.2).unwrap_or(usize::MAX);
        let mut items = vec![];
        if crate::services::is_service(self.catalog, key.1, key.2) {
            // The requests also hold the want requests of the same key: a need's is the one without
            // a tier, whatever the order of the requests.
            let at = self
                .need_requests
                .get(&key)
                .ok_or(MaterialCircuitError::ServiceInvariant)?;
            for request in at.iter().map(|&at| &self.requests[at]) {
                let posted = self.posted(request.provider, key.1, key.2)?;
                let item = ListItem::new(
                    key,
                    1,
                    place,
                    request.provider,
                    request.order_id,
                    posted,
                    request.requested,
                );
                items.push(item.within(of_need(request.one_household, posted)?));
            }
        } else {
            let at = self
                .intent_places
                .get(&key)
                .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
            for intent in at.iter().map(|&at| &self.intents[at]) {
                let posted = self.posted(intent.retailer_site_id, key.1, key.2)?;
                let item = ListItem::new(
                    key,
                    1,
                    place,
                    intent.retailer_site_id,
                    intent.order_id,
                    posted,
                    intent.requested_quantity,
                );
                items.push(item.within(of_need(intent.one_household, posted)?));
            }
        }
        Ok(items)
    }

    /// A want, one item a seller of its product, each with the order its product's need rung would carry
    /// at that seller were the product not needed. A shared product's want is dealt over its sellers by
    /// their weights.
    fn want_items(
        &self,
        want: &HouseholdWant,
    ) -> Result<Vec<(ListItem, OrderId)>, MaterialCircuitError> {
        let period = self.state.period;
        let key = (want.principal_id, want.good_id, want.unit_id);
        let rows = self
            .purchases
            .get(&key)
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let cohort = self
            .cohorts
            .get(&key.0)
            .copied()
            .ok_or(MaterialCircuitError::FinalDemandInvariant)?;
        let shared = self.custom.is_shared(&key);
        // The custom and the catalog each say whether a key has share rows (the order ids follow the catalog,
        // the parts follow the custom): they must not drift apart unseen.
        debug_assert_eq!(
            shared,
            households::household_key_is_shared(self.catalog, key),
            "the custom and the catalog disagree on whether {key:?} is shared"
        );
        let place = self.policy.place(key.1, key.2).unwrap_or(usize::MAX);
        let mut dealing = Dealing::default();
        let mut items = vec![];
        for purchase in rows {
            let asked = if purchase.enabled {
                want.quantity(cohort)?
            } else {
                0
            };
            let wanted = if shared {
                dealing.part(self.custom, key, asked, purchase.retailer_site_id)?
            } else {
                asked
            };
            let seller = purchase.retailer_site_id;
            let (order_id, need_order) = if crate::services::is_service(self.catalog, key.1, key.2)
            {
                let buyer = AccountId::Household(key.0);
                (
                    records::recurring_service_want_order_id(
                        period, key.0, seller, key.1, key.2, want.tier,
                    ),
                    crate::recurring_service_order_id(period, buyer, seller, key.1, key.2),
                )
            } else {
                let versioned = households::household_key_is_shared(self.catalog, key);
                (
                    records::household_want_order_id(period, key, seller, want.tier, versioned),
                    households::household_order_id(period, key, seller, versioned),
                )
            };
            let posted = self.posted(seller, key.1, key.2)?;
            let item = ListItem::new(
                key,
                want.tier as u8,
                place,
                seller,
                order_id,
                posted,
                wanted,
            );
            let dearest = OneHousehold::of(self.catalog, want.quantity(cohort)?, cohort)
                .map(|one| one.for_a_want(posted))
                .transpose()?;
            items.push((item.within(dearest), need_order));
        }
        Ok(items)
    }
}

/// The most one unit of a need may cost one household, where the policy limits it.
fn of_need(
    one: Option<OneHousehold>,
    posted: Currency,
) -> Result<Option<Currency>, MaterialCircuitError> {
    one.map(|one| one.for_a_need(posted)).transpose()
}

fn tier_of(tier: u8) -> Result<WantTier, MaterialCircuitError> {
    match tier {
        2 => Ok(WantTier::Comfort),
        3 => Ok(WantTier::Luxury),
        _ => Err(MaterialCircuitError::MarketClearingInvariant),
    }
}

#[cfg(test)]
mod opening_tests {
    use super::*;
    use crate::clearing::limit_fixture;
    use crate::{
        CapacitySupply, CommodityDefinition, CommodityKind, HouseholdNeedBasis, ServiceStage,
    };

    fn principal() -> FinalDemandPrincipalId {
        FinalDemandPrincipalId::from_bytes([9; 32])
    }

    fn order(n: u8) -> OrderId {
        OrderId::from_bytes([n; 32])
    }

    fn request(order_n: u8, tier: Option<WantTier>, requested: u64) -> Request {
        Request {
            order_id: order(order_n),
            buyer: AccountId::Household(principal()),
            provider: limit_fixture::site(7),
            good: limit_fixture::good(1),
            unit: limit_fixture::units(),
            requested,
            floor: Currency::from_micro_units(0),
            tier,
            most: None,
            one_household: None,
            beside: None,
        }
    }

    /// A service need whose requests hold the want's request ahead of the need's own.
    #[test]
    #[allow(clippy::too_many_lines, reason = "the policy names every rule")]
    fn a_service_need_takes_its_own_request_not_a_wants() {
        let need = HouseholdNeed {
            principal_id: principal(),
            good_id: limit_fixture::good(1),
            unit_id: limit_fixture::units(),
            basis: HouseholdNeedBasis::Persons,
            units_per_basis: 1,
        };
        let policy = MarketClearingPolicy {
            plans_from_spare_money: false,
            service_inputs_from_the_market: false,
            equipment_from_free_cash: false,
            equipment_from_any_maker: false,
            inputs_follow_labour: false,
            equipment_paid_at_delivery: false,
            equipment_without_opening_ceiling: false,
            equipment_from_realized_surplus: false,
            public_budgets_follow_receipts: false,
            equipment_advance_at_order: false,
            households_budget_each_need: false,
            equipment_fund_before_payout: false,
            restock_moves_to_other_makers: false,
            restock_soonest_maker_first: false,
            public_budgets_spend_idle_cash: false,
            restart_reads_every_supplier: false,
            restart_counts_orders_and_idle_machines: false,
            restart_prices_unoffered_input_free: false,
            owners_put_in_wages: false,
            equipment_on_order_at_opening: false,
            merchants_plan_room: false,
            merchants_plan_held_back: false,
            equipment_ordered_ahead: false,
            mechanize_on_reinvest: false,
            mechanization: Vec::new(),
            mechanization_industries: Vec::new(),
            services_follow_hours_worked: false,
            hiring_reads_refused_services: false,
            services_serve_workplaces_first: false,
            bills_between_businesses: false,
            limits_share_the_margin: false,
            restock_by_shares: false,
            employers_move_pay: false,
            makers_close_the_gap_in_parts: false,
            owners_restart_in_part: false,
            public_grants_cover_shortfalls: false,
            payouts_without_period_cap: false,
            equipment_fund_counts_savings: false,
            households_budget_each_want: false,
            households_limit_each_unit: false,
            hands_go_where_they_pay: false,
            equipment_soonest_maker_first: false,
            growth_out_of_surplus: None,
            public_debt: None,
            share_market: None,
            household_shares: Vec::new(),
            seller_reaches: Vec::new(),
            adjustments: Vec::new(),
            paying_order: vec![(limit_fixture::good(1), limit_fixture::units())],
            household_wants: vec![],
        };
        let catalog = MaterialCatalog::try_new(crate::MaterialCatalogDefinition {
            company_portfolios: None,
            company_payouts: vec![],
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: vec![],
            process_outputs: vec![],
            input_coefficients: vec![],
            trades: vec![],
            labor_coefficients: vec![],
            commodities: vec![CommodityDefinition {
                good_id: limit_fixture::good(1),
                unit_id: limit_fixture::units(),
                kind: CommodityKind::PeriodService {
                    stage: ServiceStage::UtilityProvision,
                },
            }],
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![],
            handling_coefficients: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs: vec![],
            household_needs: vec![need.clone()],
            market_clearing: Some(policy.clone()),
        })
        .expect("the fixture catalog is valid");
        let (_, recurring) = limit_fixture::world();
        let state = limit_fixture::state_of(recurring);
        let rows = state
            .recurring_economy()
            .expect("the fixture state is monetary");
        let custom = SharedCustom::default();
        let opening = Opening::new(
            &catalog,
            &state,
            &policy,
            rows,
            &custom,
            vec![],
            vec![
                request(20, Some(WantTier::Comfort), 5),
                request(10, None, 3),
            ],
        );
        let items = opening.need_items(&need).expect("the need has its request");
        assert_eq!(items.len(), 1);
        assert_eq!((items[0].order_id, items[0].wanted), (order(10), 3));
    }
}

#[cfg(test)]
mod carry_tests {
    use super::*;

    fn site(n: u8) -> SiteId {
        SiteId::from_bytes([n; 32])
    }

    fn product() -> Product {
        (
            FinalDemandPrincipalId::from_bytes([9; 32]),
            GoodId::from_bytes([1; 32]),
            UnitId::from_bytes([1; 32]),
        )
    }

    fn order(n: u8) -> OrderId {
        OrderId::from_bytes([n; 32])
    }

    fn posted() -> Currency {
        Currency::from_micro_units(10)
    }

    /// The need of 6 and the comfort of 3 at the first seller, the need of 4 and the comfort of 2 at the second.
    fn lists() -> HouseholdLists {
        let item = |tier: u8, seller: u8, order_n: u8, wanted: u64| {
            ListItem::new(
                product(),
                tier,
                0,
                site(seller),
                order(order_n),
                posted(),
                wanted,
            )
        };
        HouseholdLists::from_items(vec![
            item(1, 1, 1, 6),
            item(2, 1, 2, 3),
            item(1, 2, 3, 4),
            item(2, 2, 4, 2),
        ])
    }

    fn settle(lists: &mut HouseholdLists, seller: u8, need: (u8, u64), comfort: (u8, u64)) {
        lists
            .settle(
                product().0,
                product().1,
                product().2,
                site(seller),
                &[(order(need.0), need.1), (order(comfort.0), comfort.1)],
                posted(),
            )
            .expect("the seller's items settle");
    }

    #[test]
    fn what_the_first_seller_left_unserved_is_read_and_moved_to_the_second() {
        let mut lists = lists();
        settle(&mut lists, 1, (1, 3), (2, 0));
        assert_eq!(lists.unmet(product(), site(1)), [3, 3, 0]);
        // The second seller takes the 3 of the need and the 3 of the comfort: its items grow, the first's fall,
        // so each unit is counted once.
        lists
            .raise(product(), site(2), 1, 3)
            .expect("the need item is open");
        lists
            .raise(product(), site(2), 2, 3)
            .expect("the comfort item is open");
        lists
            .lower(product(), site(1), 1, 3)
            .expect("the need was unserved");
        lists
            .lower(product(), site(1), 2, 3)
            .expect("the comfort was unserved");
        settle(&mut lists, 2, (3, 7), (4, 5));
        assert_eq!(lists.unmet(product(), site(1)), [0, 0, 0]);
        assert_eq!(lists.unmet(product(), site(2)), [0, 0, 0]);
        let (wants, tiers) = lists.receipts(1).expect("the records hold together");
        let wanted: u64 = wants.iter().map(|w| w.wanted_quantity).sum();
        let bought: u64 = wants.iter().map(|w| w.bought_quantity).sum();
        assert_eq!(
            (wanted, bought),
            (5, 5),
            "the comfort is wanted once and bought once"
        );
        assert_eq!(tiers.len(), 2);
    }

    #[test]
    fn more_cannot_be_taken_back_than_was_left_unserved() {
        let mut lists = lists();
        settle(&mut lists, 1, (1, 3), (2, 2));
        assert_eq!(
            lists.lower(product(), site(1), 1, 4),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
        // The comfort bought 2 of 3: only 1 is unserved.
        assert_eq!(
            lists.lower(product(), site(1), 2, 2),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
        assert_eq!(lists.lower(product(), site(1), 2, 1), Ok(()));
    }

    #[test]
    fn a_cleared_item_cannot_be_raised() {
        let mut lists = lists();
        settle(&mut lists, 1, (1, 6), (2, 3));
        assert_eq!(
            lists.raise(product(), site(1), 1, 1),
            Err(MaterialCircuitError::MarketClearingInvariant)
        );
    }
}
