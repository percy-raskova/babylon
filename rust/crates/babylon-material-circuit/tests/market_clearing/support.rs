//! A small recurring economy with one retailer and any number of household accounts.

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, AidBook, AttendancePlan, CapacityReservations, CapacityRow, CapacitySupply,
    CashAccount, CircuitAccounting, CommodityDefinition, CommodityKind, CorridorCapacity,
    CorridorId, EmploymentTerms, FinalDemandOrder, FinalDemandPrincipal, FinalDemandPrincipalId,
    FinancialInstitutions, GoodId, HistoricalCostBook, HouseholdCohort, HouseholdKind,
    HouseholdNeed, HouseholdNeedBasis, HouseholdPurchasePolicy, HouseholdStock,
    HouseholdTimeAccounting, HouseholdWant, InputOutputCoefficient, InstitutionLocation,
    InventoryRow, LaborCapacityRow, LaborCoefficient, LaborCompensation, LogisticsNodeId,
    MarketClearingPolicy, MaterialCatalog, MaterialCatalogDefinition, MaterialCircuitState,
    MemberLaborCapacityRow, MerchantHandling, MerchantHandlingCoefficient, MerchantRole,
    MonetaryBook, MonetaryCircuit, OrderId, OutboundOrderId, PricePolicy, ProcessId, ProcessOutput,
    ProductionCommitment, ProductionDemandPolicy, PublicAccountId, PurchaseEscrow,
    RecurringEconomy, SellerOffer, SiteId, SiteLogisticsNode, StaffingMemberId, StockCarryingValue,
    TaxBasis, TaxPolicy, UnitId, WantTier,
};
use std::collections::BTreeSet;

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

pub(crate) fn money(micro: i128) -> Currency {
    Currency::from_micro_units(micro)
}

/// Dollars as money.
pub(crate) fn dollars(value: i128) -> Currency {
    Currency::from_micro_units(value * 1_000_000)
}

/// Whether a seller's offer is a good or a service.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Product {
    Good,
    Service,
}

/// Whether a fixed-price offer of a product that clears by price is held at its price or kept fixed
/// on purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FixedPrice {
    Held,
    Kept,
}

impl From<bool> for FixedPrice {
    fn from(keep_fixed: bool) -> Self {
        if keep_fixed {
            Self::Kept
        } else {
            Self::Held
        }
    }
}

/// A posted price that cannot move: bounds that both equal it. A product that clears by price has no
/// seller with a fixed price (P12), so a fixture whose seller must keep its price holds it here.
pub(crate) fn pinned(price: Currency, product: Product) -> PricePolicy {
    let step = Currency::from_micro_units(1);
    if product == Product::Service {
        PricePolicy::ServiceResponsive {
            minimum: price,
            maximum: price,
            step,
        }
    } else {
        PricePolicy::Responsive {
            minimum: price,
            maximum: price,
            step,
            target_stock: 0,
        }
    }
}

/// What a seller's offer of `good` carries: `wanted` as it is when the product is left out of the
/// order of paying or the fixture keeps its fixed price on purpose, else a price that is held.
pub(crate) fn held(
    wanted: &PricePolicy,
    order: Option<&[u8]>,
    fixed: FixedPrice,
    good: u8,
    price: Currency,
    product: Product,
) -> PricePolicy {
    let priced = order.is_some_and(|order| order.contains(&good));
    if matches!(wanted, PricePolicy::Fixed) && priced && fixed == FixedPrice::Held {
        pinned(price, product)
    } else {
        wanted.clone()
    }
}

/// The retailer's site.
pub(crate) const RETAILER: u8 = 3;
/// The buyer of an order that was accepted in an earlier period.
pub(crate) const EARLIER_BUYER: u8 = 99;

pub(crate) fn account(index: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([10 + index; 32])
}

/// The account of the `index`th household of a fixture: `account` for the first 50, and one of its
/// own beyond them, for the fixtures of a country's size.
pub(crate) fn account_at(index: usize) -> FinalDemandPrincipalId {
    match u8::try_from(index) {
        Ok(small) if small < 50 => account(small),
        _ => {
            let mut bytes = [0xee_u8; 32];
            bytes[..8].copy_from_slice(&u64::try_from(index).expect("an index").to_le_bytes());
            FinalDemandPrincipalId::from_bytes(bytes)
        }
    }
}

/// One good on the shelf.
#[derive(Clone)]
pub(crate) struct Shelf {
    pub good: u8,
    pub price: Currency,
    pub stock: u64,
    /// Households need the good. When false it has a purchase row for the wants that name it, and
    /// no need row and no stock row.
    pub needed: bool,
}

/// What one fixture holds.
#[derive(Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one switch a rule or a shape of the fixture, each read by name"
)]
pub(crate) struct Fixture {
    pub shelves: Vec<Shelf>,
    /// The cash of each household account.
    pub purses: Vec<Currency>,
    /// What each household account asks for of each good.
    pub wanted: u64,
    /// The handling hours of the retailer in the period.
    pub hours: u64,
    /// The retailer's handling rows: hours a block takes and the units the block handles.
    pub block: (u64, u64),
    /// The goods in the order of paying, or `None` for a catalog without a policy.
    pub paying_order: Option<Vec<u8>>,
    /// Units of the first good owed to an order accepted earlier.
    pub owed: u64,
    /// A process at the retailer that takes the first good as an input and plans this many batches.
    pub process_batches: Option<u64>,
    /// Write no inventory row and no carrying value for the retailer's shelves.
    pub no_stock_rows: bool,
    /// The posted-price policy of every shelf.
    pub pricing: PricePolicy,
    /// The retailer's process makes the first good itself, from nothing but hours, instead of a
    /// good of its own from the shelf. It needs `process_batches`.
    pub makes_shelf: bool,
    /// The output the seller's process keeps ready beyond what was sent and waited for.
    pub output_buffer: u64,
    /// Keep the retailer's fixed price even where its good is in the order (to see it refused).
    pub keep_fixed: bool,
    /// What the accounts want: account, tier, shelf good and quantity, written as a `Households`
    /// want of that many units (each account is one household).
    pub household_wants: Vec<(usize, WantTier, u8, u64)>,
    /// The scale every want row carries, in parts in 10,000.
    pub want_scale_bps: u32,
    /// The account the retailer's hours are paid to, and the wage for an hour. `None` pays the
    /// earlier buyer one millionth of a dollar an hour.
    pub wage: Option<(u8, Currency)>,
    /// A wage tax row for every household account at each of these rates (points), each to a public
    /// account of its own.
    pub wage_taxes: Vec<u16>,
    /// A household's bid for a need spends at most the posted cost of what it asks (PER-378).
    pub need_budget: bool,
    /// A household's bid for a want does too (ADR389).
    pub want_budget: bool,
    /// No unit costs an account more than one of its households spends on the good (ADR407).
    pub unit_limit: bool,
    /// A merchant short of hands uses them where they pay the most (ADR409).
    pub hands_pay: bool,
    /// The households of each account.
    pub homes: u64,
    /// The retailer plans its handling with room (PER-370).
    pub plan_room: bool,
    /// The retailer plans the hours its offer holds back (PER-370).
    pub plan_held_back: bool,
}

/// The public account that takes the `row`th wage tax of a fixture.
pub(crate) fn public(row: usize) -> PublicAccountId {
    PublicAccountId::from_bytes([40 + u8::try_from(row).expect("few tax rows"); 32])
}

impl Fixture {
    pub(crate) fn new(stock: u64, purses: &[Currency]) -> Self {
        Self {
            shelves: vec![Shelf {
                good: 2,
                price: dollars(4),
                stock,
                needed: true,
            }],
            purses: purses.to_vec(),
            wanted: 100,
            hours: 100_000,
            block: (1, 1),
            paying_order: Some(vec![2]),
            owed: 0,
            process_batches: None,
            no_stock_rows: false,
            pricing: PricePolicy::Fixed,
            makes_shelf: false,
            output_buffer: 0,
            keep_fixed: false,
            household_wants: vec![],
            want_scale_bps: babylon_material_circuit::WANT_SCALE_ONE_BPS,
            wage: None,
            wage_taxes: vec![],
            need_budget: false,
            want_budget: false,
            unit_limit: false,
            hands_pay: false,
            homes: 1,
            plan_room: false,
            plan_held_back: false,
        }
    }

    fn financial(&self) -> FinancialInstitutions {
        let mut financial = FinancialInstitutions::empty();
        let location: EconomicLocation = "county:26163"
            .parse()
            .expect("the authored literal parses as the declared type");
        for (row, &rate_bps) in self.wage_taxes.iter().enumerate() {
            financial.locations.push(InstitutionLocation {
                account: AccountId::Public(public(row)),
                location,
            });
            for index in 0..self.purses.len() {
                financial.taxes.push(TaxPolicy {
                    payer: AccountId::Household(account_at(index)),
                    public_recipient: public(row),
                    basis: TaxBasis::WageIncome,
                    rate_bps,
                    cash_floor: money(0),
                });
            }
        }
        financial
    }

    /// Whether the account buys the shelf's good: it needs it or wants it.
    fn bought(wanted: &BTreeSet<(usize, u8)>, holder: usize, row: &Shelf) -> bool {
        row.needed || wanted.contains(&(holder, row.good))
    }

    pub(crate) fn build(&self) -> (MaterialCatalog, MaterialCircuitState) {
        (
            MaterialCatalog::try_new(self.definition()).expect("the fixture catalog is valid"),
            self.state(),
        )
    }

    #[allow(clippy::too_many_lines, reason = "a fixture builds its whole catalog")]
    fn definition(&self) -> MaterialCatalogDefinition {
        let retailer = site(RETAILER);
        let mut commodities: Vec<_> = self
            .shelves
            .iter()
            .map(|shelf| CommodityDefinition {
                good_id: good(shelf.good),
                unit_id: units(),
                kind: CommodityKind::Storable { grams_per_unit: 1 },
            })
            .collect();
        let mut process_outputs = vec![];
        let mut input_coefficients = vec![];
        let mut labor_coefficients = vec![];
        if self.process_batches.is_some() {
            let made = if self.makes_shelf {
                self.shelves[0].good
            } else {
                commodities.push(CommodityDefinition {
                    good_id: good(50),
                    unit_id: units(),
                    kind: CommodityKind::Storable { grams_per_unit: 1 },
                });
                input_coefficients.push(InputOutputCoefficient {
                    process_id: ProcessId::from_bytes([50; 32]),
                    good_id: good(self.shelves[0].good),
                    unit_id: units(),
                    quantity_per_batch: 1,
                    stops: babylon_material_circuit::InputStop::All,
                });
                50
            };
            process_outputs.push(ProcessOutput {
                process_id: ProcessId::from_bytes([50; 32]),
                site_id: retailer,
                good_id: good(made),
                unit_id: units(),
                quantity_per_batch: 1,
            });
            labor_coefficients.push(LaborCoefficient {
                process_id: ProcessId::from_bytes([50; 32]),
                unit_id: hours(),
                quantity_per_batch: 1,
            });
        }
        let mut household_needs = vec![];
        for index in 0..self.purses.len() {
            for shelf in self.shelves.iter().filter(|shelf| shelf.needed) {
                household_needs.push(HouseholdNeed {
                    principal_id: account_at(index),
                    good_id: good(shelf.good),
                    unit_id: units(),
                    basis: HouseholdNeedBasis::Persons,
                    units_per_basis: 1,
                });
            }
        }
        MaterialCatalogDefinition {
            market_clearing: self
                .paying_order
                .as_ref()
                .map(|order| MarketClearingPolicy {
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
                    households_budget_each_need: self.need_budget,
                    equipment_fund_before_payout: false,
                    restock_moves_to_other_makers: false,
                    restock_soonest_maker_first: false,
                    public_budgets_spend_idle_cash: false,
                    restart_reads_every_supplier: false,
                    restart_counts_orders_and_idle_machines: false,
                    restart_prices_unoffered_input_free: false,
                    owners_put_in_wages: false,
                    equipment_on_order_at_opening: false,
                    merchants_plan_room: self.plan_room,
                    merchants_plan_held_back: self.plan_held_back,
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
                    households_budget_each_want: self.want_budget,
                    households_limit_each_unit: self.unit_limit,
                    hands_go_where_they_pay: self.hands_pay,
                    equipment_soonest_maker_first: false,
                    growth_out_of_surplus: None,
                    public_debt: None,
                    share_market: None,
                    household_shares: Vec::new(),
                    seller_reaches: Vec::new(),
                    adjustments: Vec::new(),
                    paying_order: order.iter().map(|&g| (good(g), units())).collect(),
                    household_wants: self
                        .household_wants
                        .iter()
                        .map(|&(index, tier, shelf, quantity)| HouseholdWant {
                            principal_id: account_at(index),
                            tier,
                            good_id: good(shelf),
                            unit_id: units(),
                            basis: HouseholdNeedBasis::Households,
                            units_per_basis: quantity,
                            scale_bps: self.want_scale_bps,
                        })
                        .collect(),
                }),
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: vec![SiteLogisticsNode {
                site_id: retailer,
                node_id: LogisticsNodeId::from_bytes([RETAILER; 32]),
            }],
            process_outputs,
            input_coefficients,
            trades: vec![],
            labor_coefficients,
            commodities,
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![MerchantHandling {
                site_id: retailer,
                location: "county:26163"
                    .parse()
                    .expect("the authored literal parses as the declared type"),
                role: MerchantRole::Retail,
                capacity_id: CorridorId::from_bytes([RETAILER; 32]),
                labor_unit_id: hours(),
            }],
            handling_coefficients: self
                .shelves
                .iter()
                .map(|shelf| MerchantHandlingCoefficient {
                    site_id: retailer,
                    good_id: good(shelf.good),
                    unit_id: units(),
                    hours_per_unit: self.block.0,
                    units: self.block.1,
                })
                .collect(),
            company_portfolios: None,
            company_payouts: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs: vec![],
            household_needs,
        }
    }

    fn recurring(&self) -> RecurringEconomy {
        let retailer = site(RETAILER);
        let mut households = vec![];
        let mut stocks = vec![];
        let mut purchases = vec![];
        let wanted: BTreeSet<(usize, u8)> = self
            .household_wants
            .iter()
            .map(|&(holder, _, good, _)| (holder, good))
            .collect();
        for index in 0..self.purses.len() {
            households.push(HouseholdCohort {
                kind: HouseholdKind::Ordinary,
                principal_id: account_at(index),
                households: self.homes,
                persons: self.wanted,
            });
            for shelf in &self.shelves {
                if shelf.needed {
                    stocks.push(HouseholdStock {
                        principal_id: account_at(index),
                        good_id: good(shelf.good),
                        unit_id: units(),
                        quantity: 0,
                    });
                }
                if !Self::bought(&wanted, index, shelf) {
                    continue;
                }
                purchases.push(HouseholdPurchasePolicy {
                    principal_id: account_at(index),
                    retailer_site_id: retailer,
                    good_id: good(shelf.good),
                    unit_id: units(),
                    target_closing_stock: 0,
                    maximum_purchase: self.wanted,
                    enabled: true,
                });
            }
        }
        RecurringEconomy {
            households,
            household_stocks: stocks,
            household_purchases: purchases,
            offers: self
                .shelves
                .iter()
                .map(|shelf| SellerOffer {
                    site_id: retailer,
                    good_id: good(shelf.good),
                    unit_id: units(),
                    unit_price: shelf.price,
                    pricing: held(
                        &self.pricing,
                        self.paying_order.as_deref(),
                        self.keep_fixed.into(),
                        shelf.good,
                        shelf.price,
                        Product::Good,
                    ),
                })
                .collect(),
            replenishment: vec![],
            production: self
                .process_batches
                .map(|batches| ProductionDemandPolicy {
                    process_id: ProcessId::from_bytes([50; 32]),
                    site_id: retailer,
                    output_buffer: self.output_buffer,
                    planned_batches: batches,
                })
                .into_iter()
                .collect(),
            attendance: vec![AttendancePlan {
                site_id: retailer,
                unit_id: hours(),
                period: 1,
                planned_hours: self.hours,
            }],
            last_household_admission_period: 0,
            last_household_consumption_period: 0,
        }
    }

    #[allow(clippy::too_many_lines, reason = "a fixture builds its whole state")]
    fn state(&self) -> MaterialCircuitState {
        let retailer = site(RETAILER);
        let mut accounts = vec![CashAccount {
            id: AccountId::Site(retailer),
            cash: dollars(1_000),
        }];
        for (index, purse) in self.purses.iter().enumerate() {
            accounts.push(CashAccount {
                id: AccountId::Household(account_at(index)),
                cash: *purse,
            });
        }
        for row in 0..self.wage_taxes.len() {
            accounts.push(CashAccount {
                id: AccountId::Public(public(row)),
                cash: money(0),
            });
        }
        let earlier = FinalDemandPrincipalId::from_bytes([EARLIER_BUYER; 32]);
        accounts.push(CashAccount {
            id: AccountId::Household(earlier),
            cash: dollars(1_000_000),
        });
        let mut book = MonetaryBook::open(accounts).expect("the fixture opens the authored source");
        let first = &self.shelves[0];
        let earlier_order = OrderId::from_bytes([EARLIER_BUYER; 32]);
        let mut final_demand_orders = vec![];
        if self.owed > 0 {
            book.reserve_purchase(
                PurchaseEscrow::new(
                    OutboundOrderId::LocalFinalDemand(earlier_order),
                    AccountId::Household(earlier),
                    AccountId::Site(retailer),
                    self.owed,
                    first.price,
                )
                .expect("the fixture escrow is valid"),
            )
            .expect("the earlier buyer can fund its order");
            final_demand_orders.push(FinalDemandOrder {
                order_id: earlier_order,
                retailer_site_id: retailer,
                demand_principal_id: earlier,
                good_id: good(first.good),
                unit_id: units(),
                ordered: self.owed,
                fulfilled: 0,
            });
        }
        let mut carrying: Vec<_> = self
            .shelves
            .iter()
            .filter(|_| !self.no_stock_rows)
            .map(|shelf| StockCarryingValue {
                owner: AccountId::Site(retailer),
                good_id: good(shelf.good),
                unit_id: units(),
                amount: money(shelf.price.micro_units() * i128::from(shelf.stock) / 2),
            })
            .collect();
        for index in 0..self.purses.len() {
            for shelf in self.shelves.iter().filter(|shelf| shelf.needed) {
                carrying.push(StockCarryingValue {
                    owner: AccountId::Household(account_at(index)),
                    good_id: good(shelf.good),
                    unit_id: units(),
                    amount: money(0),
                });
            }
        }
        let costs = HistoricalCostBook::open(&book, carrying, vec![], vec![], vec![])
            .expect("the fixture opens the authored source");
        let member = StaffingMemberId::from_bytes(retailer.as_bytes());
        let mut principals: Vec<_> = (0..self.purses.len()).map(account_at).collect();
        principals.push(earlier);
        let location: EconomicLocation = "county:26163"
            .parse()
            .expect("the authored literal parses as the declared type");
        let process = ProcessId::from_bytes([50; 32]);
        MaterialCircuitState {
            period: 1,
            accounting: CircuitAccounting::Monetary(Box::new(MonetaryCircuit {
                aid: AidBook::default(),
                household_time: HouseholdTimeAccounting::NotModeled,
                financial: self.financial(),
                member_labor: (1..=9)
                    .map(|period| MemberLaborCapacityRow {
                        member_id: member,
                        period,
                        available_hours: self.hours,
                    })
                    .collect(),
                costs,
                book,
                recurring: Some(Box::new(self.recurring())),
                employment: vec![EmploymentTerms {
                    member_id: member,
                    site_id: retailer,
                    unit_id: hours(),
                    payee: self.wage.map_or(earlier, |(index, _)| account(index)),
                    compensation: LaborCompensation::Wage(
                        self.wage.map_or(money(1), |(_, rate)| rate),
                    ),
                }],
            })),
            service_connections: vec![],
            service_orders: vec![],
            route_stage_capacities: vec![],
            inventory: self
                .shelves
                .iter()
                .filter(|_| !self.no_stock_rows)
                .map(|shelf| InventoryRow {
                    site_id: retailer,
                    good_id: good(shelf.good),
                    unit_id: units(),
                    quantity: shelf.stock,
                })
                .collect(),
            orders: vec![],
            freight: vec![],
            corridor_capacities: (1..=9)
                .map(|period| CorridorCapacity {
                    corridor_id: CorridorId::from_bytes([RETAILER; 32]),
                    period,
                    available_grams: 1_000_000,
                })
                .collect(),
            capacities: self
                .process_batches
                .map(|batches| {
                    (1..=9)
                        .map(|period| CapacityRow {
                            process_id: process,
                            site_id: retailer,
                            period,
                            available_batches: if self.makes_shelf { 1_000 } else { batches },
                        })
                        .collect()
                })
                .unwrap_or_default(),
            labor: (1..=9)
                .map(|period| LaborCapacityRow {
                    site_id: retailer,
                    unit_id: hours(),
                    period,
                    available: self.hours,
                })
                .collect(),
            production_commitments: self
                .process_batches
                .map(|batches| ProductionCommitment {
                    process_id: process,
                    site_id: retailer,
                    period: 1,
                    planned_batches: batches,
                })
                .into_iter()
                .collect(),
            final_demand_principals: principals
                .into_iter()
                .map(|id| FinalDemandPrincipal { id, location })
                .collect(),
            final_demand_orders,
            maintenance_service: None,
            capacity_reservations: CapacityReservations::default(),
        }
    }
}
