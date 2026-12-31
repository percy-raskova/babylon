//! The highest price a business pays for an input (P5).
//!
//! A maker pays up to what one batch of its product earns at its own posted price, less its wages
//! and its other inputs. A merchant pays up to its own posted price less the wages of handling.
//! The limit is never under the input's posted price, and a buyer with no selling price of its own
//! never outbids. Where the market policy sets `limits_share_the_margin`, a maker's inputs share one
//! batch's margin in proportion to what they cost at their quotes.

use std::collections::BTreeMap;

use crate::valuation::CostClose;
use crate::{
    CircuitAccounting, GoodId, InputOutputCoefficient, LaborCoefficient, MaterialCatalog,
    MaterialCircuitError, MaterialCircuitState, ProcessId, ProcessOutput, RecurringEconomy, SiteId,
    UnitId,
};
use babylon_kernel::currency::Currency;

/// The wages and the hours a site has funded for one kind of labor.
type Funded<'a> = &'a dyn Fn(SiteId, UnitId) -> Result<(Currency, u64), MaterialCircuitError>;

/// What a market pass reads of the catalog and the recurring rows to price a limit, kept by key:
/// the sellers of each `(buyer, good, unit)`, the input rows of each process, the outputs of each
/// site and the merchant of each site. It holds positions and ids, never a borrow. Posted prices are
/// read at each call, so a price that moves inside a pass is still seen, unless the pass moves none
/// and says so (`with_standing_prices`). Each pass builds one and passes it down.
#[derive(Debug, Default)]
pub(crate) struct LimitIndex {
    sellers: BTreeMap<(SiteId, GoodId, UnitId), Vec<SiteId>>,
    inputs: BTreeMap<ProcessId, Vec<usize>>,
    outputs: BTreeMap<SiteId, Vec<usize>>,
    merchants: BTreeMap<SiteId, usize>,
    /// The labour of a batch of each process, unit and hours, row by row: the catalog's, or at the step the
    /// process stands at where the index is of a state (PER-388).
    labour: BTreeMap<ProcessId, Vec<(UnitId, u64)>>,
    /// The lowest price posted by the sellers of each key of `sellers`, for a pass that moves no posted price.
    cheapest: BTreeMap<(SiteId, GoodId, UnitId), i128>,
}

impl LimitIndex {
    /// The index of a catalog and its recurring rows: the replenishment rows' suppliers, then the
    /// service inputs' providers, in the order of the rows.
    pub(crate) fn new(catalog: &MaterialCatalog, recurring: &RecurringEconomy) -> Self {
        let mut index = Self::default();
        for row in &recurring.replenishment {
            index
                .sellers
                .entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default()
                .push(row.supplier_site_id);
        }
        for row in &catalog.service_inputs {
            index
                .sellers
                .entry((row.buyer_site_id, row.good_id, row.unit_id))
                .or_default()
                .push(row.provider_site_id);
        }
        for (position, row) in catalog.input_coefficients.iter().enumerate() {
            index
                .inputs
                .entry(row.process_id)
                .or_default()
                .push(position);
        }
        for (position, row) in catalog.process_outputs.iter().enumerate() {
            index.outputs.entry(row.site_id).or_default().push(position);
        }
        for (position, row) in catalog.merchants.iter().enumerate() {
            index.merchants.entry(row.site_id).or_insert(position);
        }
        index.labour = Self::labour_of(&catalog.labor_coefficients);
        index
    }

    fn labour_of(rows: &[LaborCoefficient]) -> BTreeMap<ProcessId, Vec<(UnitId, u64)>> {
        let mut labour: BTreeMap<ProcessId, Vec<(UnitId, u64)>> = BTreeMap::new();
        for row in rows {
            labour
                .entry(row.process_id)
                .or_default()
                .push((row.unit_id, row.quantity_per_batch));
        }
        labour
    }

    /// The index of a state's recurring rows, its labour at the steps the state's processes stand at; empty when
    /// the state has none (no limit is read then).
    ///
    /// # Errors
    /// Refuses what `technique::labour_rows` refuses.
    pub(crate) fn of_state(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
    ) -> Result<Self, MaterialCircuitError> {
        let CircuitAccounting::Monetary(economy) = &state.accounting else {
            return Ok(Self::default());
        };
        let Some(recurring) = economy.recurring.as_ref() else {
            return Ok(Self::default());
        };
        let mut index = Self::new(catalog, recurring);
        index.labour = Self::labour_of(&crate::technique::labour_rows(catalog, state)?);
        Ok(index)
    }

    /// As [`Self::of_state`], for a pass that moves no posted price: what each buyer's cheapest supplier asks is worked
    /// out once, and not again for every other input that the buyer bids for.
    ///
    /// # Errors
    /// Refuses what `technique::labour_rows` refuses.
    pub(crate) fn with_standing_prices(
        catalog: &MaterialCatalog,
        state: &MaterialCircuitState,
    ) -> Result<Self, MaterialCircuitError> {
        let index = Self::of_state(catalog, state)?;
        Ok(match &state.accounting {
            CircuitAccounting::Monetary(economy) => match economy.recurring.as_deref() {
                Some(recurring) => index.while_prices_stand(recurring),
                None => index,
            },
            CircuitAccounting::PhysicalControl => index,
        })
    }

    fn while_prices_stand(mut self, recurring: &RecurringEconomy) -> Self {
        self.cheapest = self
            .sellers
            .iter()
            .map(|(&key, sellers)| (key, lowest_posted(recurring, sellers, key.1, key.2)))
            .collect();
        self
    }

    fn coefficients<'a>(
        &'a self,
        catalog: &'a MaterialCatalog,
        process: ProcessId,
    ) -> impl Iterator<Item = &'a InputOutputCoefficient> {
        self.inputs
            .get(&process)
            .into_iter()
            .flatten()
            .map(|&position| &catalog.input_coefficients[position])
    }
}

/// The highest price this business pays for this input (P5). Never under the input's posted price.
///
/// # Errors
/// `Arithmetic` on overflow, `MerchantInvariant` for a merchant's product with no handling
/// coefficient.
pub(crate) fn limit_price(
    catalog: &MaterialCatalog,
    index: &LimitIndex,
    state: &MaterialCircuitState,
    costs: &CostClose,
    product: (SiteId, GoodId, UnitId),
    quote: Currency,
) -> Result<Currency, MaterialCircuitError> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Ok(quote);
    };
    let Some(recurring) = &economy.recurring else {
        return Ok(quote);
    };
    limit_in(
        (catalog, index),
        recurring,
        &|site, labor| costs.funded_wage(site, labor),
        product,
        quote,
    )
}

fn limit_in(
    books: (&MaterialCatalog, &LimitIndex),
    recurring: &RecurringEconomy,
    funded: Funded<'_>,
    product: (SiteId, GoodId, UnitId),
    quote: Currency,
) -> Result<Currency, MaterialCircuitError> {
    let (catalog, index) = books;
    let (buyer, good, unit) = product;
    let mut best: Option<i128> = None;
    for &position in index.outputs.get(&buyer).into_iter().flatten() {
        let output = &catalog.process_outputs[position];
        let figure = maker_figure(books, recurring, funded, output, (good, unit), quote)?;
        best = best.max(figure);
    }
    best = best.max(merchant_figure(books, recurring, funded, product)?);
    Ok(best.map_or(quote, |figure| {
        Currency::from_micro_units(figure.max(quote.micro_units()))
    }))
}

/// The posted price of a seller's product, if it has an offer.
fn posted(
    recurring: &RecurringEconomy,
    site: SiteId,
    good: GoodId,
    unit: UnitId,
) -> Option<Currency> {
    recurring
        .offers
        .binary_search_by_key(&(site, good, unit), |o| (o.site_id, o.good_id, o.unit_id))
        .ok()
        .map(|index| recurring.offers[index].unit_price)
}

/// What `hours` of a site's labor cost at the average of its funded wages.
fn wage_of_hours(
    funded: Funded<'_>,
    site: SiteId,
    unit: UnitId,
    hours: u64,
) -> Result<i128, MaterialCircuitError> {
    let (wages, funded_hours) = funded(site, unit)?;
    if funded_hours == 0 {
        return Ok(0);
    }
    let total = wages
        .micro_units()
        .checked_mul(i128::from(hours))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(total.div_euclid(i128::from(funded_hours)))
}

/// The lowest posted price among the buyer's own suppliers and providers of a product, or 0.
fn cheapest_supplier(
    index: &LimitIndex,
    recurring: &RecurringEconomy,
    buyer: SiteId,
    good: GoodId,
    unit: UnitId,
) -> i128 {
    let key = (buyer, good, unit);
    let sellers = index.sellers.get(&key).map_or(&[][..], Vec::as_slice);
    if let Some(&lowest) = index.cheapest.get(&key) {
        debug_assert_eq!(
            lowest,
            lowest_posted(recurring, sellers, good, unit),
            "no posted price moves in a pass with standing prices"
        );
        return lowest;
    }
    lowest_posted(recurring, sellers, good, unit)
}

/// The lowest price that `sellers` post for a product, or 0.
fn lowest_posted(
    recurring: &RecurringEconomy,
    sellers: &[SiteId],
    good: GoodId,
    unit: UnitId,
) -> i128 {
    sellers
        .iter()
        .filter_map(|&seller| posted(recurring, seller, good, unit))
        .map(Currency::micro_units)
        .min()
        .unwrap_or(0)
}

/// What one batch of this process leaves to pay for the input, per unit of the input. Where the market
/// policy sets `limits_share_the_margin`, the input's share of the batch's margin at `quote`
/// (`shared_figure`).
fn maker_figure(
    books: (&MaterialCatalog, &LimitIndex),
    recurring: &RecurringEconomy,
    funded: Funded<'_>,
    output: &ProcessOutput,
    input: (GoodId, UnitId),
    quote: Currency,
) -> Result<Option<i128>, MaterialCircuitError> {
    let (catalog, index) = books;
    let coefficients = || index.coefficients(catalog, output.process_id);
    let Some(taken) = coefficients().find(|c| (c.good_id, c.unit_id) == input) else {
        return Ok(None);
    };
    let Some(price) = posted(recurring, output.site_id, output.good_id, output.unit_id) else {
        return Ok(None);
    };
    let receipts = price
        .micro_units()
        .checked_mul(i128::from(output.quantity_per_batch))
        .ok_or(MaterialCircuitError::Arithmetic)?;
    let mut wages = 0_i128;
    for &(unit, hours) in index.labour.get(&output.process_id).into_iter().flatten() {
        let paid = wage_of_hours(funded, output.site_id, unit, hours)?;
        wages = wages
            .checked_add(paid)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let mut costs = wages;
    for other in coefficients().filter(|c| (c.good_id, c.unit_id) != input) {
        let each = cheapest_supplier(
            index,
            recurring,
            output.site_id,
            other.good_id,
            other.unit_id,
        );
        let spent = each
            .checked_mul(i128::from(other.quantity_per_batch))
            .ok_or(MaterialCircuitError::Arithmetic)?;
        costs = costs
            .checked_add(spent)
            .ok_or(MaterialCircuitError::Arithmetic)?;
    }
    let per_batch = i128::from(taken.quantity_per_batch);
    if per_batch == 0 {
        return Err(MaterialCircuitError::Arithmetic);
    }
    if shares_the_margin(catalog) {
        let earned = receipts
            .checked_sub(wages)
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let inputs = costs
            .checked_sub(wages)
            .and_then(|others| {
                quote
                    .micro_units()
                    .checked_mul(per_batch)?
                    .checked_add(others)
            })
            .ok_or(MaterialCircuitError::Arithmetic)?;
        let units = coefficients()
            .try_fold(0_i128, |sum, c| {
                sum.checked_add(i128::from(c.quantity_per_batch))
            })
            .ok_or(MaterialCircuitError::Arithmetic)?;
        return shared_figure(earned, inputs, quote.micro_units(), units).map(Some);
    }
    let left = receipts
        .checked_sub(costs)
        .ok_or(MaterialCircuitError::Arithmetic)?;
    Ok(Some(left.div_euclid(per_batch)))
}

/// Whether the catalog's market policy asks that a maker's inputs share one batch's margin.
fn shares_the_margin(catalog: &MaterialCatalog) -> bool {
    catalog
        .market_clearing
        .as_ref()
        .is_some_and(|policy| policy.limits_share_the_margin)
}

/// An input's share of one batch's margin, per unit (`limits_share_the_margin`): its `quote` times what the
/// batch `earned` less its wages, over what the batch's `inputs` cost at their quotes, rounded down, so the
/// shares of all the inputs of a batch, each times its units, add to no more than `earned`. Where the inputs
/// cost nothing, `earned` over the batch's `units` of input, rounded down.
fn shared_figure(
    earned: i128,
    inputs: i128,
    quote: i128,
    units: i128,
) -> Result<i128, MaterialCircuitError> {
    if inputs > 0 {
        return quote
            .checked_mul(earned)
            .map(|share| share.div_euclid(inputs))
            .ok_or(MaterialCircuitError::Arithmetic);
    }
    if units == 0 {
        return Err(MaterialCircuitError::Arithmetic);
    }
    Ok(earned.div_euclid(units))
}

/// A site with a price of its own for the same product pays that price less its handling wages.
fn merchant_figure(
    books: (&MaterialCatalog, &LimitIndex),
    recurring: &RecurringEconomy,
    funded: Funded<'_>,
    product: (SiteId, GoodId, UnitId),
) -> Result<Option<i128>, MaterialCircuitError> {
    let (catalog, index) = books;
    let (site, good, unit) = product;
    let Some(price) = posted(recurring, site, good, unit) else {
        return Ok(None);
    };
    let mut handling = 0;
    if let Some(merchant) = index.merchants.get(&site).map(|&at| &catalog.merchants[at]) {
        let (hours, units) =
            crate::transition::merchant_admission::handling_row(catalog, site, good, unit)?;
        let block = wage_of_hours(funded, site, merchant.labor_unit_id, hours)?;
        handling = crate::transition::merchant_admission::handling_cost_per_unit(1, units, block)?;
    }
    price
        .micro_units()
        .checked_sub(handling)
        .map(Some)
        .ok_or(MaterialCircuitError::Arithmetic)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::{
        CapacitySupply, CommodityDefinition, CommodityKind, CorridorId, FinalDemandPrincipalId,
        InputOutputCoefficient, LaborCoefficient, LaborCompensation, LogisticsNodeId,
        MarketClearingPolicy, MaterialCatalogDefinition, MemberLaborUseReceipt, MerchantHandling,
        MerchantHandlingCoefficient, MerchantRole, PricePolicy, ProcessId, ReplenishmentPolicy,
        SellerOffer, SiteLogisticsNode, StaffingMemberId,
    };

    pub(crate) fn site(id: u8) -> SiteId {
        SiteId::from_bytes([id; 32])
    }
    pub(crate) fn good(id: u8) -> GoodId {
        GoodId::from_bytes([id; 32])
    }
    pub(crate) fn units() -> UnitId {
        UnitId::from_bytes([1; 32])
    }
    pub(crate) fn hours() -> UnitId {
        UnitId::from_bytes([2; 32])
    }
    pub(crate) fn dollars(value: i128) -> Currency {
        Currency::from_micro_units(value * 1_000_000)
    }
    pub(crate) fn offer(owner: u8, item: u8, price: Currency) -> SellerOffer {
        SellerOffer {
            site_id: site(owner),
            good_id: good(item),
            unit_id: units(),
            unit_price: price,
            pricing: PricePolicy::Fixed,
        }
    }

    /// Site 7 makes good 9 (4 per batch) from 2 of good 1 and 1 of good 2, with 3 hours a batch;
    /// good 2 comes from sites 5 at $30 and 6 at $40. Site 7 also sells good 1 over a counter.
    pub(crate) fn world() -> (MaterialCatalog, RecurringEconomy) {
        let process = ProcessId::from_bytes([9; 32]);
        let definition = MaterialCatalogDefinition {
            company_portfolios: None,
            company_payouts: vec![],
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: vec![SiteLogisticsNode {
                site_id: site(7),
                node_id: LogisticsNodeId::from_bytes([7; 32]),
            }],
            process_outputs: vec![crate::ProcessOutput {
                process_id: process,
                site_id: site(7),
                good_id: good(9),
                unit_id: units(),
                quantity_per_batch: 4,
            }],
            input_coefficients: vec![
                InputOutputCoefficient {
                    process_id: process,
                    good_id: good(1),
                    unit_id: units(),
                    quantity_per_batch: 2,
                    stops: crate::InputStop::All,
                },
                InputOutputCoefficient {
                    process_id: process,
                    good_id: good(2),
                    unit_id: units(),
                    quantity_per_batch: 1,
                    stops: crate::InputStop::All,
                },
            ],
            trades: vec![],
            labor_coefficients: vec![LaborCoefficient {
                process_id: process,
                unit_id: hours(),
                quantity_per_batch: 3,
            }],
            commodities: [1, 2, 9]
                .into_iter()
                .map(|item| CommodityDefinition {
                    good_id: good(item),
                    unit_id: units(),
                    kind: CommodityKind::Storable { grams_per_unit: 1 },
                })
                .collect(),
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![MerchantHandling {
                site_id: site(7),
                location: "county:26163".parse().expect("the literal parses"),
                role: MerchantRole::Retail,
                capacity_id: CorridorId::from_bytes([7; 32]),
                labor_unit_id: hours(),
            }],
            handling_coefficients: vec![MerchantHandlingCoefficient {
                site_id: site(7),
                good_id: good(1),
                unit_id: units(),
                hours_per_unit: 2,
                units: 1,
            }],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs: vec![],
            household_needs: vec![],
            market_clearing: None,
        };
        let recurring = RecurringEconomy {
            households: vec![],
            household_stocks: vec![],
            household_purchases: vec![],
            offers: vec![
                offer(5, 2, dollars(30)),
                offer(6, 2, dollars(40)),
                offer(7, 1, dollars(60)),
                offer(7, 9, dollars(80)),
            ],
            replenishment: [5, 6]
                .into_iter()
                .map(|supplier| ReplenishmentPolicy {
                    buyer_site_id: site(7),
                    supplier_site_id: site(supplier),
                    good_id: good(2),
                    unit_id: units(),
                    target_stock: 1,
                    maximum_purchase: 1,
                    cash_floor: dollars(0),
                })
                .collect(),
            production: vec![],
            attendance: vec![],
            last_household_admission_period: 0,
            last_household_consumption_period: 0,
        };
        (
            MaterialCatalog::try_new(definition).expect("the fixture catalog is valid"),
            recurring,
        )
    }

    /// A monetary state holding the recurring rows and a cash account for site 7.
    pub(crate) fn state_of(recurring: RecurringEconomy) -> MaterialCircuitState {
        use crate::{
            AidBook, CapacityReservations, CashAccount, FinancialInstitutions, HistoricalCostBook,
            HouseholdTimeAccounting, MonetaryBook, MonetaryCircuit,
        };
        let book = MonetaryBook::open(vec![CashAccount {
            id: crate::AccountId::Site(site(7)),
            cash: dollars(1_000),
        }])
        .expect("the fixture book opens");
        let costs = HistoricalCostBook::open(&book, vec![], vec![], vec![], vec![])
            .expect("the fixture costs open");
        MaterialCircuitState {
            period: 1,
            accounting: CircuitAccounting::Monetary(Box::new(MonetaryCircuit {
                aid: AidBook::default(),
                household_time: HouseholdTimeAccounting::NotModeled,
                financial: FinancialInstitutions::empty(),
                member_labor: vec![],
                costs,
                book,
                recurring: Some(Box::new(recurring)),
                employment: vec![],
            })),
            service_connections: vec![],
            service_orders: vec![],
            route_stage_capacities: vec![],
            inventory: vec![],
            orders: vec![],
            freight: vec![],
            corridor_capacities: vec![],
            capacities: vec![],
            labor: vec![],
            production_commitments: vec![],
            final_demand_principals: vec![],
            final_demand_orders: vec![],
            maintenance_service: None,
            capacity_reservations: CapacityReservations::default(),
        }
    }

    /// One member row of site 7's hours: attended hours at a compensation.
    pub(crate) fn member_row(
        member: u8,
        compensation: LaborCompensation,
        hours_worked: u64,
    ) -> MemberLaborUseReceipt {
        let wages = Currency::from_micro_units(
            compensation.wage_rate().micro_units() * i128::from(hours_worked),
        );
        let none = Currency::from_micro_units(0);
        MemberLaborUseReceipt {
            member_id: StaffingMemberId::from_bytes([member; 32]),
            site_id: site(7),
            unit_id: hours(),
            payee: FinalDemandPrincipalId::from_bytes([member; 32]),
            compensation,
            period: 1,
            available_hours: hours_worked,
            planned_hours: hours_worked,
            unplanned_hours: 0,
            attended_hours: hours_worked,
            unattended_hours: 0,
            production_hours: hours_worked,
            handling_hours: 0,
            maintenance_hours: 0,
            installation_hours: 0,
            idle_hours: 0,
            accrued_wages: wages,
            production_wages: wages,
            handling_wages: none,
            maintenance_wages: none,
            installation_wages: none,
            idle_wages: none,
        }
    }

    /// $200 funded over 20 hours: one wage earner and one working owner of 10 hours each.
    fn funded(site_id: SiteId, unit: UnitId) -> (Currency, u64) {
        if site_id == site(7) && unit == hours() {
            (dollars(200), 20)
        } else {
            (dollars(0), 0)
        }
    }

    #[test]
    fn a_makers_limit_is_what_a_batch_leaves_for_one_unit() {
        let (catalog, recurring) = world();
        // receipts 4 x $80 = $320; wages floor(3 x $200 / 20) = $30; the other input 1 x $30;
        // floor(($320 - $30 - $30) / 2) = $130. The handling figure of the same site is
        // $60 - 2 x $10 = $40, so the maker's figure stands.
        let index = LimitIndex::new(&catalog, &recurring);
        let limit = limit_in(
            (&catalog, &index),
            &recurring,
            &|s, u| Ok(funded(s, u)),
            (site(7), good(1), units()),
            dollars(50),
        )
        .expect("the limit reads");
        assert_eq!(limit, dollars(130));
    }

    #[test]
    fn a_limit_is_never_under_the_quote() {
        let (catalog, recurring) = world();
        let index = LimitIndex::new(&catalog, &recurring);
        let limit = limit_in(
            (&catalog, &index),
            &recurring,
            &|s, u| Ok(funded(s, u)),
            (site(7), good(1), units()),
            dollars(500),
        )
        .expect("the limit reads");
        assert_eq!(limit, dollars(500));
    }

    #[test]
    fn a_buyer_with_no_price_of_its_own_never_outbids() {
        let (catalog, recurring) = world();
        let index = LimitIndex::new(&catalog, &recurring);
        let limit = limit_in(
            (&catalog, &index),
            &recurring,
            &|s, u| Ok(funded(s, u)),
            (site(8), good(1), units()),
            dollars(50),
        )
        .expect("the limit reads");
        assert_eq!(limit, dollars(50));
    }

    #[test]
    fn a_merchants_limit_is_its_price_less_handling() {
        let (catalog, recurring) = world();
        let index = LimitIndex::new(&catalog, &recurring);
        let figure = merchant_figure(
            (&catalog, &index),
            &recurring,
            &|s, u| Ok(funded(s, u)),
            (site(7), good(1), units()),
        )
        .expect("the figure reads");
        assert_eq!(figure, Some(40_000_000));
    }

    #[test]
    fn unfunded_hours_cost_nothing() {
        let (catalog, recurring) = world();
        let unfunded = |_: SiteId, _: UnitId| Ok((dollars(0), 0));
        let index = LimitIndex::new(&catalog, &recurring);
        let limit = limit_in(
            (&catalog, &index),
            &recurring,
            &unfunded,
            (site(7), good(1), units()),
            dollars(50),
        )
        .expect("the limit reads");
        // receipts $320 less the other input $30, over 2 units.
        assert_eq!(limit, dollars(145));
    }

    #[test]
    fn the_limit_reads_the_sites_own_funded_wage() {
        let (catalog, recurring) = world();
        let state = state_of(recurring);
        // One wage earner at $20 and one working owner, 10 hours each: $200 funded over 20 hours.
        let costs = CostClose::with_members(
            &state,
            &catalog,
            vec![
                member_row(1, LaborCompensation::Wage(dollars(20)), 10),
                member_row(2, LaborCompensation::WorkingOwner, 10),
            ],
        );
        let index = LimitIndex::of_state(&catalog, &state).expect("the index");
        let limit = limit_price(
            &catalog,
            &index,
            &state,
            &costs,
            (site(7), good(1), units()),
            dollars(50),
        )
        .expect("the limit reads");
        // The maker's figure of the example above: floor(($320 - $30 - $30) / 2).
        assert_eq!(limit, dollars(130));
    }

    /// Whether the market policy asks that a maker's inputs share one batch's margin.
    #[derive(Clone, Copy)]
    enum Margin {
        Shared,
        EachInput,
    }

    /// The world with site 7 also buying good 1 from site 5 at `good_1` and good 2 at `good_2` from both its
    /// suppliers, under a market policy that sets `limits_share_the_margin` or not.
    fn buying_both(
        margin: Margin,
        good_1: Currency,
        good_2: Currency,
    ) -> (MaterialCatalog, RecurringEconomy) {
        let (catalog, mut recurring) = world();
        let mut definition: MaterialCatalogDefinition = (*catalog).clone();
        definition.market_clearing = Some(MarketClearingPolicy {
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
            limits_share_the_margin: matches!(margin, Margin::Shared),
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
            paying_order: vec![(good(1), units())],
            household_wants: vec![],
        });
        for row in &mut recurring.offers {
            if row.good_id == good(2) {
                row.unit_price = good_2;
            }
        }
        recurring.offers.push(offer(5, 1, good_1));
        recurring
            .offers
            .sort_by_key(|o| (o.site_id, o.good_id, o.unit_id));
        recurring.replenishment.push(ReplenishmentPolicy {
            buyer_site_id: site(7),
            supplier_site_id: site(5),
            good_id: good(1),
            unit_id: units(),
            target_stock: 1,
            maximum_purchase: 1,
            cash_floor: dollars(0),
        });
        (
            MaterialCatalog::try_new(definition).expect("the policy is valid"),
            recurring,
        )
    }

    /// Site 7's limits for goods 1 and 2, each at the quote of its cheapest seller.
    fn limits_of(
        world: &(MaterialCatalog, RecurringEconomy),
        quotes: (Currency, Currency),
    ) -> (i128, i128) {
        let (catalog, recurring) = world;
        let index = LimitIndex::new(catalog, recurring);
        let limit = |item: u8, quote: Currency| {
            limit_in(
                (catalog, &index),
                recurring,
                &|s, u| Ok(funded(s, u)),
                (site(7), good(item), units()),
                quote,
            )
            .expect("the limit reads")
            .micro_units()
        };
        (limit(1, quotes.0), limit(2, quotes.1))
    }

    #[test]
    fn a_makers_limits_share_one_batchs_margin() {
        // A batch earns $320 less $30 of wages: $290. Its inputs cost 2 x $50 + 1 x $30 = $130 at their quotes.
        // Good 1: floor($50 x $290 / $130); good 2: floor($30 x $290 / $130).
        let shared = buying_both(Margin::Shared, dollars(50), dollars(30));
        let (good_1, good_2) = limits_of(&shared, (dollars(50), dollars(30)));
        assert_eq!((good_1, good_2), (111_538_461, 66_923_076));
        assert!(2 * good_1 + good_2 <= dollars(290).micro_units());
        // Each input alone takes what the others leave: ($290 - $30) / 2 and $290 - 2 x $50.
        let each = buying_both(Margin::EachInput, dollars(50), dollars(30));
        assert_eq!(
            limits_of(&each, (dollars(50), dollars(30))),
            (dollars(130).micro_units(), dollars(190).micro_units())
        );
    }

    #[test]
    fn a_shared_limit_is_never_under_the_quote() {
        // At $200 for good 1 the inputs cost $430, more than the $290 a batch earns less wages.
        let shared = buying_both(Margin::Shared, dollars(200), dollars(30));
        let (good_1, good_2) = limits_of(&shared, (dollars(200), dollars(30)));
        assert_eq!(
            (good_1, good_2),
            (dollars(200).micro_units(), dollars(30).micro_units())
        );
    }

    #[test]
    fn inputs_that_cost_nothing_share_the_margin_by_units() {
        // Three units of input a batch: floor($290 / 3) each.
        let shared = buying_both(Margin::Shared, dollars(0), dollars(0));
        assert_eq!(
            limits_of(&shared, (dollars(0), dollars(0))),
            (96_666_666, 96_666_666)
        );
    }

    /// Today's scanning functions, kept as the oracle of the index.
    mod scan {
        use super::*;

        pub(super) fn cheapest_supplier(
            catalog: &MaterialCatalog,
            recurring: &RecurringEconomy,
            buyer: SiteId,
            good: GoodId,
            unit: UnitId,
        ) -> i128 {
            let suppliers = recurring
                .replenishment
                .iter()
                .filter(|p| (p.buyer_site_id, p.good_id, p.unit_id) == (buyer, good, unit))
                .map(|p| p.supplier_site_id);
            let providers = catalog
                .service_inputs
                .iter()
                .filter(|p| (p.buyer_site_id, p.good_id, p.unit_id) == (buyer, good, unit))
                .map(|p| p.provider_site_id);
            suppliers
                .chain(providers)
                .filter_map(|seller| posted(recurring, seller, good, unit))
                .map(Currency::micro_units)
                .min()
                .unwrap_or(0)
        }

        fn maker_figure(
            catalog: &MaterialCatalog,
            recurring: &RecurringEconomy,
            funded: Funded<'_>,
            output: &ProcessOutput,
            input: (GoodId, UnitId),
        ) -> Result<Option<i128>, MaterialCircuitError> {
            let coefficients = || {
                catalog
                    .input_coefficients
                    .iter()
                    .filter(|c| c.process_id == output.process_id)
            };
            let Some(taken) = coefficients().find(|c| (c.good_id, c.unit_id) == input) else {
                return Ok(None);
            };
            let Some(price) = posted(recurring, output.site_id, output.good_id, output.unit_id)
            else {
                return Ok(None);
            };
            let mut costs = 0_i128;
            for labor in catalog
                .labor_coefficients
                .iter()
                .filter(|l| l.process_id == output.process_id)
            {
                costs += wage_of_hours(
                    funded,
                    output.site_id,
                    labor.unit_id,
                    labor.quantity_per_batch,
                )?;
            }
            for other in coefficients().filter(|c| (c.good_id, c.unit_id) != input) {
                costs += cheapest_supplier(
                    catalog,
                    recurring,
                    output.site_id,
                    other.good_id,
                    other.unit_id,
                ) * i128::from(other.quantity_per_batch);
            }
            let left = price.micro_units() * i128::from(output.quantity_per_batch) - costs;
            Ok(Some(left.div_euclid(i128::from(taken.quantity_per_batch))))
        }

        fn merchant_figure(
            catalog: &MaterialCatalog,
            recurring: &RecurringEconomy,
            funded: Funded<'_>,
            product: (SiteId, GoodId, UnitId),
        ) -> Result<Option<i128>, MaterialCircuitError> {
            let (site, good, unit) = product;
            let Some(price) = posted(recurring, site, good, unit) else {
                return Ok(None);
            };
            let mut handling = 0;
            if let Some(merchant) = catalog.merchants.iter().find(|m| m.site_id == site) {
                let (hours, units) =
                    crate::transition::merchant_admission::handling_row(catalog, site, good, unit)?;
                let block = wage_of_hours(funded, site, merchant.labor_unit_id, hours)?;
                handling =
                    crate::transition::merchant_admission::handling_cost_per_unit(1, units, block)?;
            }
            Ok(Some(price.micro_units() - handling))
        }

        pub(super) fn limit_in(
            catalog: &MaterialCatalog,
            recurring: &RecurringEconomy,
            funded: Funded<'_>,
            product: (SiteId, GoodId, UnitId),
            quote: Currency,
        ) -> Result<Currency, MaterialCircuitError> {
            let (buyer, good, unit) = product;
            let mut best: Option<i128> = None;
            for output in catalog
                .process_outputs
                .iter()
                .filter(|o| o.site_id == buyer)
            {
                best = best.max(maker_figure(
                    catalog,
                    recurring,
                    funded,
                    output,
                    (good, unit),
                )?);
            }
            best = best.max(merchant_figure(catalog, recurring, funded, product)?);
            Ok(best.map_or(quote, |figure| {
                Currency::from_micro_units(figure.max(quote.micro_units()))
            }))
        }
    }

    /// Every `(buyer, good, unit)` of the fixture gives the same limit through the index as through
    /// the scan, with one supplier of a product, with two suppliers and two providers of it, and
    /// with a price that has moved after the index was built.
    #[test]
    fn the_index_gives_the_limit_the_scan_gives() {
        let (catalog, mut recurring) = world();
        let mut definition: MaterialCatalogDefinition = (*catalog).clone();
        for provider in [3_u8, 4] {
            definition.service_inputs.push(crate::ServiceInputPolicy {
                buyer_site_id: site(7),
                provider_site_id: site(provider),
                good_id: good(2),
                unit_id: units(),
                quantity_per_period: 1,
                maximum_purchase: 1,
                cash_floor: dollars(0),
            });
        }
        let crowded = MaterialCatalog::try_new(definition).expect("the crowded catalog is valid");
        recurring.offers.push(offer(3, 2, dollars(12)));
        recurring.offers.push(offer(4, 2, dollars(55)));
        recurring
            .offers
            .sort_by_key(|o| (o.site_id, o.good_id, o.unit_id));
        let mut moved = recurring.clone();
        for row in &mut moved.offers {
            if row.site_id == site(3) {
                row.unit_price = dollars(90);
            }
        }
        let wages = |s: SiteId, u: UnitId| Ok(funded(s, u));
        let mut compared = 0;
        let mut read = 0;
        for (catalog, recurring, index) in [
            (&catalog, &recurring, LimitIndex::new(&catalog, &recurring)),
            (&crowded, &recurring, LimitIndex::new(&crowded, &recurring)),
            (
                &crowded,
                &recurring,
                LimitIndex::new(&crowded, &recurring).while_prices_stand(&recurring),
            ),
        ] {
            for buyer in [site(5), site(7), site(8)] {
                for item in [1_u8, 2, 9, 4] {
                    for quote in [dollars(5), dollars(500)] {
                        let product = (buyer, good(item), units());
                        let through =
                            limit_in((catalog, &index), recurring, &wages, product, quote);
                        let scanned = scan::limit_in(catalog, recurring, &wages, product, quote);
                        assert_eq!(
                            format!("{through:?}"),
                            format!("{scanned:?}"),
                            "{product:?}"
                        );
                        compared += 1;
                        read += usize::from(through.is_ok());
                    }
                    assert_eq!(
                        cheapest_supplier(&index, recurring, buyer, good(item), units()),
                        scan::cheapest_supplier(catalog, recurring, buyer, good(item), units()),
                    );
                }
            }
        }
        // A price moved after the index was built is read as it stands.
        let index = LimitIndex::new(&crowded, &recurring);
        let product = (site(7), good(1), units());
        let through = limit_in((&crowded, &index), &moved, &wages, product, dollars(5))
            .expect("the indexed limit reads");
        let scanned = scan::limit_in(&crowded, &moved, &wages, product, dollars(5))
            .expect("the scanned limit reads");
        assert_eq!(through, scanned);
        assert_ne!(
            through,
            limit_in((&crowded, &index), &recurring, &wages, product, dollars(5))
                .expect("the limit reads")
        );
        assert_eq!(compared, 72);
        assert!(read > 0, "some limits read, the others refuse alike");
        // The cheapest of the crowded product is the provider at $12.
        assert_eq!(
            cheapest_supplier(&index, &recurring, site(7), good(2), units()),
            12_000_000
        );
    }
}
