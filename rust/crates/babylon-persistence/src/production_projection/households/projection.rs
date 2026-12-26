//! Leaf implementation for the parent module; public paths stay on the parent.

use super::super::{lifecycle, ProductionProjectionError};

use babylon_kernel::economic_location::EconomicLocation;

use babylon_material_circuit::{
    AdjustmentReceipt, FinalDemandPrincipalId, GoodId, HouseholdCohort,
    HouseholdConsumptionReceipt, HouseholdDemandReceipt, HouseholdNeed, HouseholdPurchasePolicy,
    HouseholdPurchaseShare, MaterialCatalog, MaterialCircuitState, SiteId, UnitId,
};

use babylon_tick::material_world::MaterialTickReceipts;

use serde::{Deserialize, Serialize};

use crate::household_sellers::{self, NeedTotals};
use crate::michigan_economy;
use babylon_kernel::currency::Currency;
use babylon_material_circuit::HouseholdKind;
use babylon_material_circuit::RecurringEconomy;
use std::collections::{BTreeMap, BTreeSet};
use std::result::Result as StdResult;

pub(in crate::production_projection) type Result<T> = StdResult<T, ProductionProjectionError>;

pub(in crate::production_projection) type Key = (FinalDemandPrincipalId, GoodId, UnitId);

/// Captured residence accounting: collective residents are not ordinary households.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProductionHouseholdKind {
    Ordinary,
    CollectiveResidence,
}

impl From<HouseholdKind> for ProductionHouseholdKind {
    fn from(kind: HouseholdKind) -> Self {
        match kind {
            HouseholdKind::Ordinary => Self::Ordinary,
            HouseholdKind::CollectiveResidence => Self::CollectiveResidence,
        }
    }
}

impl ProductionHouseholdKind {
    pub(crate) const fn admits_counts(self, persons: u64, households: u64) -> bool {
        let kind = match self {
            Self::Ordinary => HouseholdKind::Ordinary,
            Self::CollectiveResidence => HouseholdKind::CollectiveResidence,
        };
        kind.admits_counts(persons, households)
    }
}

/// Dated basis for a household requirement when population changes, including an empty cohort.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HouseholdNeedChange {
    opening_persons: u64,
    opening_households: u64,
    units: HouseholdNeedUnits,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum HouseholdNeedUnits {
    PerPerson(u64),
    PerHousehold(u64),
}

impl HouseholdNeedChange {
    pub(super) fn for_receipt(
        receipts: &MaterialTickReceipts,
        need: &HouseholdNeed,
    ) -> Result<Option<Self>> {
        use babylon_material_circuit::HouseholdNeedBasis;
        let Ok(index) = receipts
            .household_lifecycle
            .binary_search_by_key(&need.principal_id, |r| r.principal_id)
        else {
            return Ok(None);
        };
        let row = &receipts.household_lifecycle[index];
        let opening_persons = row
            .opening
            .persons()
            .map_err(|_| ProductionProjectionError::Arithmetic)?;
        let closing_persons = row
            .closing
            .persons()
            .map_err(|_| ProductionProjectionError::Arithmetic)?;
        if closing_persons != 0
            && opening_persons == closing_persons
            && row.opening_households == row.closing_households
        {
            return Ok(None);
        }
        let units = match need.basis {
            HouseholdNeedBasis::Persons => HouseholdNeedUnits::PerPerson(need.units_per_basis),
            HouseholdNeedBasis::Households => {
                HouseholdNeedUnits::PerHousehold(need.units_per_basis)
            }
        };
        Ok(Some(Self {
            opening_persons,
            opening_households: row.opening_households,
            units,
        }))
    }
    pub(crate) fn validates(
        &self,
        kind: ProductionHouseholdKind,
        persons: u64,
        households: u64,
        required: u64,
        next: u64,
    ) -> bool {
        let counts = |p, h| (p == 0 && h == 0) || kind.admits_counts(p, h);
        if !counts(self.opening_persons, self.opening_households)
            || !counts(persons, households)
            || (persons != 0
                && (persons, households) == (self.opening_persons, self.opening_households))
        {
            return false;
        }
        let (opening, closing, per_unit) = match self.units {
            HouseholdNeedUnits::PerPerson(q) => (self.opening_persons, persons, q),
            HouseholdNeedUnits::PerHousehold(q) if kind == ProductionHouseholdKind::Ordinary => {
                (self.opening_households, households, q)
            }
            HouseholdNeedUnits::PerHousehold(_) => return false,
        };
        per_unit > 0
            && opening.checked_mul(per_unit) == Some(required)
            && closing.checked_mul(per_unit) == Some(next)
    }
}

/// One resident cohort and native good. People and households have separate units.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductionHouseholdAccount {
    pub kind: ProductionHouseholdKind,
    pub demand_principal_id: String,
    pub location: EconomicLocation,
    pub good_id: String,
    pub unit_id: String,
    pub good: String,
    pub unit: String,
    pub household_count: u64,
    pub person_count: u64,
    pub retailer_site_id: String,
    pub stock_on_hand: u64,
    pub required_per_period: u64,
    pub completed: Option<CompletedHouseholdBalance>,
}

/// Purchases transfer title into resident stock; consumption subsequently uses it.
/// Expired orders refund money and never consume or create goods.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompletedHouseholdBalance {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub population_basis: Option<HouseholdNeedChange>,
    pub period: u64,
    pub opening_stock: u64,
    /// Ordinary retail fulfillment only; support is accounted separately.
    pub received: u64,
    pub support_granted: u64,
    pub support_dispatched: u64,
    pub required: u64,
    pub consumed: u64,
    pub unmet: u64,
    pub closing_stock: u64,
    pub desired: u64,
    pub requested: u64,
    pub admitted: u64,
    pub fulfilled: u64,
    pub expired: u64,
    /// The persons of the cohort who died of hunger in the period (ADR393), the same on each of its goods.
    #[serde(default, skip_serializing_if = "nobody")]
    pub starved: u64,
}

#[allow(
    clippy::trivially_copy_pass_by_ref,
    reason = "serde calls the predicate with a reference"
)]
const fn nobody(persons: &u64) -> bool {
    *persons == 0
}

/// The persons of each cohort who died of hunger in the period.
fn starved(receipt: &MaterialTickReceipts) -> Result<BTreeMap<FinalDemandPrincipalId, u64>> {
    receipt
        .adjustments
        .iter()
        .filter_map(|row| match row {
            AdjustmentReceipt::Starvation(row) => Some(row),
            _ => None,
        })
        .map(|row| {
            let dead = row
                .deaths
                .persons()
                .map_err(|_| ProductionProjectionError::Arithmetic)?;
            Ok((row.principal_id, dead))
        })
        .collect()
}

pub(in crate::production_projection) fn project_with_labels(
    catalog: &MaterialCatalog,
    current: &MaterialCircuitState,
    prior: Option<&MaterialCircuitState>,
    receipts: Option<&MaterialTickReceipts>,
    labels: impl Fn(GoodId, UnitId) -> Option<(String, String)>,
) -> Result<Vec<ProductionHouseholdAccount>> {
    let Some(rows) = lifecycle::recurring(current) else {
        if prior.is_some_and(|state| lifecycle::recurring(state).is_some())
            || receipts.is_some_and(|rows| {
                !rows.household_demand.is_empty() || !rows.household_consumption.is_empty()
            })
        {
            return Err(ProductionProjectionError::State);
        }
        return Ok(Vec::new());
    };
    let completed = match (prior, receipts) {
        (None, None) if current.period == 1 => BTreeMap::new(),
        (Some(prior), Some(receipts)) => completed_balances(catalog, prior, current, receipts)?,
        _ => return Err(ProductionProjectionError::History),
    };
    let cohorts: BTreeMap<_, _> = rows
        .households
        .iter()
        .map(|row| (row.principal_id, row))
        .collect();
    let needs: BTreeMap<_, _> = catalog
        .household_needs
        .iter()
        .map(|row| ((row.principal_id, row.good_id, row.unit_id), row))
        .collect();
    // One row a seller: an account's product holds a policy for each of its sellers.
    let mut policies = BTreeMap::<Key, Vec<&HouseholdPurchasePolicy>>::new();
    for row in &rows.household_purchases {
        policies
            .entry((row.principal_id, row.good_id, row.unit_id))
            .or_default()
            .push(row);
    }
    let offers: BTreeMap<_, _> = rows
        .offers
        .iter()
        .map(|row| ((row.site_id, row.good_id, row.unit_id), row.unit_price))
        .collect();
    let principals: BTreeMap<_, _> = current
        .final_demand_principals
        .iter()
        .map(|row| (row.id, row))
        .collect();
    let mut result = Vec::new();
    for stock in &rows.household_stocks {
        let key = (stock.principal_id, stock.good_id, stock.unit_id);
        let household = cohorts
            .get(&key.0)
            .ok_or(ProductionProjectionError::State)?;
        let need = needs.get(&key).ok_or(ProductionProjectionError::State)?;
        let shares = catalog
            .market_clearing
            .as_ref()
            .map(|policy| policy.shares_of(key.0, key.1, key.2))
            .unwrap_or_default();
        let seller = shown_seller(
            shares,
            key,
            policies.get(&key).ok_or(ProductionProjectionError::State)?,
            &offers,
        )?;
        let principal = principals
            .get(&key.0)
            .ok_or(ProductionProjectionError::State)?;
        let (good, unit) = labels(key.1, key.2).ok_or(ProductionProjectionError::Content)?;
        result.push(ProductionHouseholdAccount {
            kind: household.kind.into(),
            demand_principal_id: michigan_economy::digest_hex(&key.0.as_bytes()),
            location: principal.location,
            good_id: michigan_economy::digest_hex(&key.1.as_bytes()),
            unit_id: michigan_economy::digest_hex(&key.2.as_bytes()),
            good,
            unit,
            household_count: household.households,
            person_count: household.persons,
            retailer_site_id: michigan_economy::digest_hex(&seller.as_bytes()),
            stock_on_hand: stock.quantity,
            required_per_period: need
                .required_quantity(household)
                .map_err(|_| ProductionProjectionError::State)?,
            completed: completed.get(&key).cloned(),
        });
    }
    Ok(result)
}

/// The seller an account's product shows: its one seller, or of several the one of the largest share of
/// the catalog's table (ties to the lower site id); rows with no share table show the lowest site id.
fn shown_seller(
    shares: &[HouseholdPurchaseShare],
    key: Key,
    policies: &[&HouseholdPurchasePolicy],
    offers: &BTreeMap<(SiteId, GoodId, UnitId), Currency>,
) -> Result<SiteId> {
    if let [only] = policies {
        return Ok(only.retailer_site_id);
    }
    let largest =
        household_sellers::largest_share(shares, |site| offers.get(&(site, key.1, key.2)).copied())
            .map_err(|_| ProductionProjectionError::State)?;
    match largest {
        Some((seller, _)) => Ok(seller),
        None => policies
            .iter()
            .map(|row| row.retailer_site_id)
            .min()
            .ok_or(ProductionProjectionError::State),
    }
}

/// The demand of each need. One row a seller: the rows of a key are one need, read as their sum.
fn demand_by_need(
    receipt: &MaterialTickReceipts,
) -> Result<BTreeMap<Key, Vec<&HouseholdDemandReceipt>>> {
    let mut demand = BTreeMap::<Key, Vec<&HouseholdDemandReceipt>>::new();
    let mut sellers = BTreeSet::new();
    for row in &receipt.household_demand {
        let key = (row.principal_id, row.good_id, row.unit_id);
        if !sellers.insert((key, row.retailer_site_id)) {
            return Err(ProductionProjectionError::State);
        }
        demand.entry(key).or_default().push(row);
    }
    Ok(demand)
}

pub(in crate::production_projection) fn completed_balances(
    catalog: &MaterialCatalog,
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<BTreeMap<Key, CompletedHouseholdBalance>> {
    let (before, after) = population_history(prior, current, receipt)?;
    let households: BTreeMap<_, _> = before
        .households
        .iter()
        .map(|row| (row.principal_id, row))
        .collect();
    let needs: BTreeMap<_, _> = catalog
        .household_needs
        .iter()
        .map(|row| ((row.principal_id, row.good_id, row.unit_id), row))
        .collect();
    let mut opening: BTreeMap<_, _> = before
        .household_stocks
        .iter()
        .map(|row| ((row.principal_id, row.good_id, row.unit_id), row.quantity))
        .collect();
    let closing: BTreeMap<_, _> = after
        .household_stocks
        .iter()
        .map(|row| ((row.principal_id, row.good_id, row.unit_id), row.quantity))
        .collect();
    let mut demand = demand_by_need(receipt)?;
    if opening.len() != before.household_stocks.len()
        || closing.len() != after.household_stocks.len()
        || opening.keys().ne(closing.keys())
    {
        return Err(ProductionProjectionError::State);
    }
    let mut received = received_stock(receipt, &opening)?;
    let gifts = super::super::aid::join(catalog, prior, current, receipt)?;
    let starved = starved(receipt)?;
    let mut result = BTreeMap::new();
    for row in &receipt.household_consumption {
        let key = (row.principal_id, row.good_id, row.unit_id);
        let stock = opening
            .remove(&key)
            .ok_or(ProductionProjectionError::State)?;
        let purchase = household_sellers::totals(
            demand
                .remove(&key)
                .ok_or(ProductionProjectionError::State)?,
        )
        .map_err(|_| ProductionProjectionError::State)?;
        let received = received.remove(&key).unwrap_or(0);
        let support_granted = gifts.received.get(&key).copied().unwrap_or(0);
        let support_dispatched = gifts.sent.get(&key).copied().unwrap_or(0);
        let demand_opening = stock
            .checked_add(gifts.before_demand.get(&key).copied().unwrap_or(0))
            .ok_or(ProductionProjectionError::Arithmetic)?;
        let available = stock
            .checked_add(received)
            .and_then(|q| q.checked_add(support_granted))
            .and_then(|q| q.checked_sub(support_dispatched))
            .ok_or(ProductionProjectionError::State)?;
        let required = required_quantity(key, &households, &needs)?;
        validate_consumption_balance(
            row,
            &purchase,
            prior.period,
            required,
            demand_opening,
            available,
            closing.get(&key),
        )?;
        result.insert(
            key,
            CompletedHouseholdBalance {
                population_basis: HouseholdNeedChange::for_receipt(
                    receipt,
                    needs.get(&key).ok_or(ProductionProjectionError::State)?,
                )?,
                period: prior.period,
                opening_stock: stock,
                received,
                support_granted,
                support_dispatched,
                required,
                consumed: row.consumed_quantity,
                unmet: row.unmet_quantity,
                closing_stock: row.closing_quantity,
                desired: purchase.desired,
                requested: purchase.requested,
                admitted: purchase.admitted,
                fulfilled: purchase.fulfilled,
                expired: purchase.expired,
                starved: starved.get(&row.principal_id).copied().unwrap_or_default(),
            },
        );
    }
    if !opening.is_empty() || !demand.is_empty() {
        return Err(ProductionProjectionError::State);
    }
    Ok(result)
}

fn population_history<'a>(
    prior: &'a MaterialCircuitState,
    current: &'a MaterialCircuitState,
    receipt: &MaterialTickReceipts,
) -> Result<(&'a RecurringEconomy, &'a RecurringEconomy)> {
    if prior.period.checked_add(1) != Some(current.period) || receipt.resolve_tick != prior.period {
        return Err(ProductionProjectionError::History);
    }
    let before = lifecycle::recurring(prior).ok_or(ProductionProjectionError::State)?;
    let after = lifecycle::recurring(current).ok_or(ProductionProjectionError::State)?;
    validate_population(
        prior,
        current,
        &before.households,
        &after.households,
        receipt,
    )?;
    Ok((before, after))
}

fn validate_population(
    prior: &MaterialCircuitState,
    current: &MaterialCircuitState,
    before: &[HouseholdCohort],
    after: &[HouseholdCohort],
    receipt: &MaterialTickReceipts,
) -> Result<()> {
    if before.len() != after.len() {
        return Err(ProductionProjectionError::State);
    }
    let mut flows = receipt.household_lifecycle.iter().peekable();
    for (opening, closing) in before.iter().zip(after) {
        let id = opening.principal_id;
        let flow = flows.next_if(|r| r.principal_id == id);
        let old = prior.household_lifecycle().and_then(|b| b.position(id));
        let new = current.household_lifecycle().and_then(|b| b.position(id));
        match (old, new, flow) {
            (None, None, None) if opening == closing => {}
            (Some(old), Some(new), Some(r))
                if r.period == receipt.resolve_tick
                    && r.validate().is_ok()
                    && closing.principal_id == id
                    && opening.kind == closing.kind
                    && r.opening == old.ages
                    && r.closing == new.ages
                    && r.opening.persons().ok() == Some(opening.persons)
                    && r.closing.persons().ok() == Some(closing.persons)
                    && r.opening_households == opening.households
                    && r.closing_households == closing.households => {}
            _ => return Err(ProductionProjectionError::State),
        }
    }
    if flows.next().is_some() {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

pub(in crate::production_projection) fn required_quantity(
    key: Key,
    households: &BTreeMap<FinalDemandPrincipalId, &HouseholdCohort>,
    needs: &BTreeMap<Key, &HouseholdNeed>,
) -> Result<u64> {
    let cohort = households
        .get(&key.0)
        .ok_or(ProductionProjectionError::State)?;
    let need = needs.get(&key).ok_or(ProductionProjectionError::State)?;
    need.required_quantity(cohort)
        .map_err(|_| ProductionProjectionError::State)
}

pub(in crate::production_projection) fn validate_consumption_balance(
    row: &HouseholdConsumptionReceipt,
    purchase: &NeedTotals,
    period: u64,
    required: u64,
    demand_opening: u64,
    available: u64,
    closing: Option<&u64>,
) -> Result<()> {
    if row.period != period
        || purchase.period != period
        || row.required_quantity != required
        || purchase.required != required
        || purchase.opening_stock != demand_opening
        || available != row.available_quantity
        || row.consumed_quantity != row.available_quantity.min(required)
        || row.consumed_quantity.checked_add(row.unmet_quantity) != Some(required)
        || row.available_quantity.checked_sub(row.consumed_quantity) != Some(row.closing_quantity)
        || closing != Some(&row.closing_quantity)
    {
        return Err(ProductionProjectionError::State);
    }
    Ok(())
}

pub(in crate::production_projection) fn received_stock(
    receipt: &MaterialTickReceipts,
    opening: &BTreeMap<Key, u64>,
) -> Result<BTreeMap<Key, u64>> {
    // A want's goods are handed over and used at the sale: they never enter the account's stock. Its orders are
    // the stored want rows'.
    let wants: BTreeSet<_> = receipt
        .household_wants
        .iter()
        .map(|want| want.order_id)
        .collect();
    let mut received = BTreeMap::<Key, u64>::new();
    for row in &receipt.local_fulfillments {
        let key = (row.demand_principal_id, row.good_id, row.unit_id);
        if opening.contains_key(&key) && !wants.contains(&row.order_id) {
            let sum = received.entry(key).or_default();
            *sum = sum
                .checked_add(row.quantity)
                .ok_or(ProductionProjectionError::Arithmetic)?;
        }
    }
    // Food grown on common land joins the stock at the same point, before the household uses any (ADR441).
    for row in &receipt.common_harvests {
        let key = (row.household, row.good_id, row.unit_id);
        let sum = received.entry(key).or_default();
        *sum = sum
            .checked_add(row.quantity)
            .ok_or(ProductionProjectionError::Arithmetic)?;
    }
    Ok(received)
}

#[cfg(test)]
mod received_stock_tests {
    use super::*;
    use crate::test_support;
    use babylon_material_circuit::CommonHarvestReceipt;

    /// Food from common land joins a household's stock before it eats, as what it bought does (ADR441).
    #[test]
    fn what_common_land_grew_is_received() {
        let key: Key = (
            FinalDemandPrincipalId::from_bytes([1; 32]),
            GoodId::from_bytes([2; 32]),
            UnitId::from_bytes([3; 32]),
        );
        let mut receipts = test_support::material_receipts(4);
        receipts.common_harvests = vec![CommonHarvestReceipt {
            period: 4,
            household: key.0,
            good_id: key.1,
            unit_id: key.2,
            quantity: 12,
            hours: 130,
        }];
        let received = received_stock(&receipts, &BTreeMap::from([(key, 5)]));
        assert_eq!(received, Ok(BTreeMap::from([(key, 12)])));
    }
}

#[cfg(test)]
mod shown_seller_tests {
    use super::*;

    fn site(id: u8) -> SiteId {
        SiteId::from_bytes([id; 32])
    }
    fn key() -> Key {
        (
            FinalDemandPrincipalId::from_bytes([1; 32]),
            GoodId::from_bytes([7; 32]),
            UnitId::from_bytes([8; 32]),
        )
    }
    fn policy(seller: u8) -> HouseholdPurchasePolicy {
        HouseholdPurchasePolicy {
            principal_id: key().0,
            retailer_site_id: site(seller),
            good_id: key().1,
            unit_id: key().2,
            target_closing_stock: 0,
            maximum_purchase: 10,
            enabled: true,
        }
    }
    fn share(seller: u8, weight: u64) -> HouseholdPurchaseShare {
        HouseholdPurchaseShare {
            principal_id: key().0,
            seller_site_id: site(seller),
            good_id: key().1,
            unit_id: key().2,
            weight,
        }
    }
    fn offers() -> BTreeMap<(SiteId, GoodId, UnitId), Currency> {
        BTreeMap::from([
            (
                (site(1), key().1, key().2),
                Currency::from_micro_units(10_000_000),
            ),
            (
                (site(2), key().1, key().2),
                Currency::from_micro_units(12_500_000),
            ),
        ])
    }

    #[test]
    fn two_rows_with_shares_of_six_and_four_show_the_first_seller() {
        let (first, second) = (policy(2), policy(1));
        let shown = shown_seller(
            &[share(1, 6), share(2, 4)],
            key(),
            &[&first, &second],
            &offers(),
        );
        assert_eq!(shown.ok(), Some(site(1)));
    }

    #[test]
    fn one_row_shows_its_seller_and_no_table_shows_the_lowest_site_id() {
        let only = policy(2);
        assert_eq!(
            shown_seller(&[], key(), &[&only], &offers()).ok(),
            Some(site(2))
        );
        let (first, second) = (policy(2), policy(1));
        assert_eq!(
            shown_seller(&[], key(), &[&first, &second], &offers()).ok(),
            Some(site(1))
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_material_circuit::HouseholdKind;
    use babylon_material_circuit::{CircuitAccounting, HouseholdNeedBasis};
    use babylon_tick::material_world;
    use babylon_tick::material_world::MaterialWorldRegister;

    #[test]
    fn projection_authenticates_person_and_household_requirements_from_committed_consumption() {
        for (kind, count, basis, required) in [
            (HouseholdKind::Ordinary, 2, HouseholdNeedBasis::Persons, 4),
            (
                HouseholdKind::Ordinary,
                2,
                HouseholdNeedBasis::Households,
                2,
            ),
            (
                HouseholdKind::CollectiveResidence,
                0,
                HouseholdNeedBasis::Persons,
                4,
            ),
        ] {
            let (catalog, mut opening) = super::super::super::recurring_fixture::materials();
            let CircuitAccounting::Monetary(economy) = &mut opening.accounting else {
                panic!("monetary control");
            };
            let recurring = economy
                .recurring
                .as_mut()
                .expect("the fixture set the optional field before this borrow");
            recurring.households[0].kind = kind;
            recurring.households[0].households = count;
            let mut catalog = catalog.into_definition();
            catalog.household_needs[0].basis = basis;
            let catalog = MaterialCatalog::try_new(catalog).expect("valid fixture catalog");
            let opening = MaterialWorldRegister::try_new(&catalog, 0, opening)
                .expect("the authored fixture satisfies the constructor invariants");
            let next = opening
                .prepare_next(&catalog)
                .expect("the fixture prepares the authored state");
            let mut receipts = material_world::decode_material_receipts(next.receipt_bytes())
                .expect("the canonical bytes decode into the declared type");
            let project = |receipts: &MaterialTickReceipts| {
                project_with_labels(
                    &catalog,
                    next.register().state(),
                    Some(opening.state()),
                    Some(receipts),
                    |_, _| Some(("food".to_owned(), "units".to_owned())),
                )
            };
            let rows =
                project(&receipts).expect("the fixture projection accepts the authored state");
            assert_eq!(rows.len(), 1);
            assert_eq!(rows[0].kind, ProductionHouseholdKind::from(kind));
            assert_eq!((rows[0].person_count, rows[0].household_count), (4, count));
            assert_eq!(rows[0].required_per_period, required);
            let completed = rows[0]
                .completed
                .as_ref()
                .expect("the fixture set the optional field before this read");
            assert_eq!(
                (completed.required, completed.consumed),
                (required, required)
            );
            assert_eq!(
                completed.opening_stock + completed.received + completed.support_granted,
                completed.consumed + completed.closing_stock + completed.support_dispatched
            );
            receipts.household_consumption[0].required_quantity += 1;
            assert!(project(&receipts).is_err());
        }
    }
}
