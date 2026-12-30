//! A small economy of service providers: a utility, a local service, a public service, any number of
//! household accounts and one business that takes the utility as an input.

use super::support::{self, Product};
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::{
    AccountId, AdjustmentRule, AidBook, AttendancePlan, CapacityReservations, CapacityRow,
    CapacitySupply, CashAccount, CircuitAccounting, CommodityDefinition, CommodityKind,
    EmploymentTerms, FinalDemandPrincipal, FinalDemandPrincipalId, FinancialInstitutions, GoodId,
    HistoricalCostBook, HouseholdCohort, HouseholdKind, HouseholdNeed, HouseholdNeedBasis,
    HouseholdPurchasePolicy, HouseholdTimeAccounting, HouseholdWant, InputOutputCoefficient,
    LaborCapacityRow, LaborCoefficient, LaborCompensation, LogisticsNodeId, MarketClearingPolicy,
    MaterialCatalog, MaterialCatalogDefinition, MaterialCircuitState, MemberLaborCapacityRow,
    MonetaryBook, MonetaryCircuit, OrderId, OutboundOrderId, PricePolicy, ProcessId, ProcessOutput,
    ProductionCommitment, ProductionDemandPolicy, PurchaseEscrow, RecurringEconomy, SellerOffer,
    ServiceConnection, ServiceInputPolicy, ServiceOrder, ServiceStage, SiteLogisticsNode,
    StaffingMemberId, WantTier,
};

/// The utility, a service of the first stage.
pub(crate) const UTILITY: u8 = 1;
/// The local service, a service of the second stage.
pub(crate) const LOCAL: u8 = 2;
/// A public provision, a service of the second stage that is left out of the order of paying.
pub(crate) const PUBLIC: u8 = 3;
/// The good the business makes with the utility.
const PRODUCT: u8 = 5;
/// The business that takes the utility as an input.
pub(crate) const BUSINESS: u8 = 4;
/// The provider of the public service.
pub(crate) const PUBLIC_PROVIDER: u8 = 6;
/// The payee of every wage.
const PAYEE: u8 = 99;
/// The second provider of the utility, when a fixture has one.
pub(crate) const SECOND: u8 = 7;

/// The posted price of the second provider's utility.
pub(crate) fn second_posted() -> Currency {
    support::dollars(6)
}

pub(crate) fn account(index: u8) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([10 + index; 32])
}

/// The posted price of a service.
pub(crate) fn posted(service: u8) -> Currency {
    match service {
        UTILITY => support::dollars(4),
        _ => support::dollars(3),
    }
}

/// The provider of a service. Services are numbered after their providers' sites.
fn provider(service: u8) -> u8 {
    match service {
        PUBLIC => PUBLIC_PROVIDER,
        other => other,
    }
}

/// An order for a service already funded for the period, by one household account.
#[derive(Clone)]
pub(crate) struct Funded {
    pub buyer: u8,
    pub service: u8,
    pub quantity: u64,
    pub price: Currency,
    pub order: u8,
}

/// Where a market policy takes a business's service inputs from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ServiceInputs {
    /// From the providers its rows name, as every shipped world does.
    FromOwnProviders,
    /// From every provider of the product (PER-370).
    FromTheMarket,
    /// From every provider too, and the bound on hiring reads what the business was refused
    /// (D261225-workplace-refused-service-hires-less).
    ReadingRefusals,
}

#[derive(Clone)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each switch is one independent setting of the fixture that a test turns on alone"
)]
pub(crate) struct ServiceFixture {
    pub utility_capacity: u64,
    pub local_capacity: u64,
    pub public_capacity: u64,
    pub purses: Vec<Currency>,
    /// What each household account needs, by service.
    pub wants: Vec<Vec<(u8, u64)>>,
    /// The cash of the business that asks for 100 units of utility, if there is one.
    pub business: Option<Currency>,
    /// The services in the order of paying, or `None` for a catalog without a policy.
    pub paying_order: Option<Vec<u8>>,
    pub funded: Vec<Funded>,
    /// The posted-price policy of the utility.
    pub utility_pricing: PricePolicy,
    /// The hours the utility's workers can give, if fewer than its nameplate batches.
    pub utility_hours: Option<u64>,
    /// Keep every provider's fixed price even where its service is in the order (to see it refused).
    pub keep_fixed: bool,
    /// What each account wants after its needs: account, tier, service, quantity. Each account is
    /// one household. A want of a service the account does not need adds its purchase row and
    /// connection.
    pub household_wants: Vec<(u8, WantTier, u8, u64)>,
    /// Put the public service in the utility stage, ahead of the local service's market, instead of
    /// the local stage where it shares a stage with the local service.
    pub public_in_utility_stage: bool,
    /// The batches the business plans, each taking one unit of utility.
    pub business_batches: u64,
    /// A second provider of the utility with this capacity: the business then holds a row at each provider.
    pub second_utility: Option<u64>,
    /// The caps of the business's rows at the first and the second provider. A cap of 0 at the second is no row
    /// there: the business is tied to the first alone, with a row of 100.
    pub business_caps: (u64, u64),
    /// The adjustments the catalog's policy asks for.
    pub adjustments: Vec<AdjustmentRule>,
    /// The business takes one unit of the local service a batch too.
    pub business_takes_local: bool,
    /// The hours one batch of the business takes.
    pub business_hours: u64,
    /// The terms of the business's members, each offering an equal share of its hours; none for one member on a
    /// wage of one micro-unit an hour.
    pub business_crew: Vec<LaborCompensation>,
    /// The business takes no service input.
    pub business_without_input: bool,
    /// The units of utility the public provider's process takes a batch, from the utility's provider, at most
    /// `public_capacity` a period; none for 0.
    pub public_utility_a_batch: u64,
    /// The batches the utility can run from the second period on, where that is fewer than its first period's.
    pub utility_later_capacity: Option<u64>,
    /// The cash the public provider holds once its payroll is paid, in place of one thousand dollars.
    pub public_cash: Option<Currency>,
    /// Where the policy takes a business's service inputs from (PER-370).
    pub service_inputs: ServiceInputs,
    /// The cash floor of the business's rows of the utility.
    pub business_floor: Currency,
    /// The posted price of the second provider's utility.
    pub second_price: Currency,
    /// Whether the policy lets inputs follow the labour employed (PER-379).
    pub inputs_follow_labour: bool,
    /// Whether the policy serves workplaces' standing orders first (PER-395).
    pub workplaces_first: bool,
    /// Limit service bids to the share of hours the workplace kept (PER-395).
    pub services_follow_hours_worked: bool,
    /// A household's bid for a want spends at most the posted cost of what it asks (ADR389).
    pub want_budget: bool,
    /// No unit costs an account more than one of its households spends on it (ADR407).
    pub unit_limit: bool,
    /// A merchant short of hands uses them where they pay the most (ADR409).
    pub hands_pay: bool,
}

impl ServiceFixture {
    pub(crate) fn new(purses: &[Currency], wants: &[Vec<(u8, u64)>]) -> Self {
        Self {
            utility_capacity: 1_000,
            local_capacity: 1_000,
            public_capacity: 1_000,
            purses: purses.to_vec(),
            wants: wants.to_vec(),
            business: None,
            paying_order: Some(vec![UTILITY, LOCAL]),
            funded: vec![],
            utility_pricing: PricePolicy::Fixed,
            utility_hours: None,
            keep_fixed: false,
            household_wants: vec![],
            want_budget: false,
            unit_limit: false,
            hands_pay: false,
            public_in_utility_stage: false,
            business_batches: 100,
            second_utility: None,
            business_caps: (70, 30),
            adjustments: vec![],
            business_takes_local: false,
            business_hours: 1,
            business_crew: vec![],
            business_without_input: false,
            public_utility_a_batch: 0,
            utility_later_capacity: None,
            public_cash: None,
            service_inputs: ServiceInputs::FromOwnProviders,
            business_floor: support::money(0),
            second_price: second_posted(),
            inputs_follow_labour: false,
            workplaces_first: false,
            services_follow_hours_worked: false,
        }
    }

    /// Whether the business holds a row at each of two providers of the utility.
    fn two_rows(&self) -> bool {
        self.second_utility.is_some() && self.business_caps.1 > 0
    }

    /// The hours a producer's people give: its nameplate batches at their hours, but for a utility with fewer hands.
    fn hours_of(&self, id: u8, planned: u64) -> u64 {
        let hours = self.hands(id, planned);
        if id == BUSINESS {
            hours * self.business_hours
        } else {
            hours
        }
    }

    /// The business's cash with the period's payroll added, where its crew is named: the figure of `business` is
    /// then what is left at the bound after the wages are paid.
    fn with_payroll(&self, cash: Currency) -> Currency {
        if self.business_crew.is_empty() {
            return cash;
        }
        let share =
            self.hours_of(BUSINESS, self.business_batches) / self.business_crew.len() as u64;
        let bill: i128 = self
            .business_crew
            .iter()
            .map(|terms| terms.wage_rate().micro_units() * i128::from(share))
            .sum();
        support::money(cash.micro_units() + bill)
    }

    /// The public provider's cash with its period's payroll added: the figure of `public_cash` is what is left
    /// after the wages are paid.
    fn public_with_payroll(&self, cash: Currency) -> Currency {
        let bill: i128 = self
            .crew(PUBLIC_PROVIDER)
            .iter()
            .map(|(_, terms)| terms.wage_rate().micro_units() * i128::from(self.public_capacity))
            .sum();
        support::money(cash.micro_units() + bill)
    }

    /// The members of a producer: the id of each and its terms.
    fn crew(&self, id: u8) -> Vec<(StaffingMemberId, LaborCompensation)> {
        let first = StaffingMemberId::from_bytes(support::site(id).as_bytes());
        if id != BUSINESS || self.business_crew.is_empty() {
            return vec![(first, LaborCompensation::Wage(support::money(1)))];
        }
        self.business_crew
            .iter()
            .enumerate()
            .map(|(at, terms)| {
                let at = u8::try_from(at).expect("few members");
                let member = if at == 0 {
                    first
                } else {
                    StaffingMemberId::from_bytes([150 + at; 32])
                };
                (member, *terms)
            })
            .collect()
    }

    /// The accounts' purchase rows: what each needs and what it only wants, once each.
    fn bought(&self) -> Vec<(u8, u8, u64)> {
        let mut rows: Vec<(u8, u8, u64)> = vec![];
        for (index, needs) in self.wants.iter().enumerate() {
            let index = u8::try_from(index).expect("few accounts");
            rows.extend(
                needs
                    .iter()
                    .map(|&(service, quantity)| (index, service, quantity)),
            );
        }
        for &(index, _, service, quantity) in &self.household_wants {
            if !rows.iter().any(|&(i, s, _)| (i, s) == (index, service)) {
                rows.push((index, service, quantity));
            }
        }
        rows.sort_unstable();
        rows
    }

    pub(crate) fn build(&self) -> (MaterialCatalog, MaterialCircuitState) {
        (
            MaterialCatalog::try_new(self.definition()).expect("the fixture catalog is valid"),
            self.state(),
        )
    }

    fn capacity(&self, service: u8) -> u64 {
        match service {
            UTILITY => self.utility_capacity,
            LOCAL => self.local_capacity,
            _ => self.public_capacity,
        }
    }

    /// The hours a producer can give: its nameplate batches, but for a utility with fewer hands.
    fn hands(&self, id: u8, planned: u64) -> u64 {
        match self.utility_hours {
            Some(hours) if id == UTILITY => hours,
            _ => planned,
        }
    }

    fn process(service: u8) -> ProcessId {
        ProcessId::from_bytes([provider(service) + 40; 32])
    }

    fn second_process() -> ProcessId {
        ProcessId::from_bytes([SECOND + 40; 32])
    }

    fn business_process() -> ProcessId {
        ProcessId::from_bytes([BUSINESS + 40; 32])
    }

    /// Every producing site with the process it runs and its hours in the period.
    fn producers(&self) -> Vec<(u8, ProcessId, u64)> {
        let mut rows: Vec<_> = [UTILITY, LOCAL, PUBLIC]
            .into_iter()
            .map(|service| {
                (
                    provider(service),
                    Self::process(service),
                    self.capacity(service),
                )
            })
            .collect();
        if self.business.is_some() {
            rows.push((BUSINESS, Self::business_process(), self.business_batches));
        }
        if let Some(capacity) = self.second_utility {
            rows.push((SECOND, Self::second_process(), capacity));
        }
        rows
    }

    #[allow(clippy::too_many_lines, reason = "a fixture builds its whole catalog")]
    fn definition(&self) -> MaterialCatalogDefinition {
        let public_first = self.public_in_utility_stage;
        let stage = |service: u8| match service {
            UTILITY => ServiceStage::UtilityProvision,
            PUBLIC if public_first => ServiceStage::UtilityProvision,
            _ => ServiceStage::LocalServiceProvision,
        };
        let mut commodities: Vec<_> = [UTILITY, LOCAL, PUBLIC]
            .into_iter()
            .map(|service| CommodityDefinition {
                good_id: support::good(service),
                unit_id: support::units(),
                kind: CommodityKind::PeriodService {
                    stage: stage(service),
                },
            })
            .collect();
        let mut process_outputs: Vec<_> = [UTILITY, LOCAL, PUBLIC]
            .into_iter()
            .map(|service| ProcessOutput {
                process_id: Self::process(service),
                site_id: support::site(provider(service)),
                good_id: support::good(service),
                unit_id: support::units(),
                quantity_per_batch: 1,
            })
            .collect();
        if self.second_utility.is_some() {
            process_outputs.push(ProcessOutput {
                process_id: Self::second_process(),
                site_id: support::site(SECOND),
                good_id: support::good(UTILITY),
                unit_id: support::units(),
                quantity_per_batch: 1,
            });
        }
        let mut input_coefficients = vec![];
        let mut service_inputs = vec![];
        if self.business.is_some() {
            commodities.push(CommodityDefinition {
                good_id: support::good(PRODUCT),
                unit_id: support::units(),
                kind: CommodityKind::Storable { grams_per_unit: 1 },
            });
            process_outputs.push(ProcessOutput {
                process_id: Self::business_process(),
                site_id: support::site(BUSINESS),
                good_id: support::good(PRODUCT),
                unit_id: support::units(),
                quantity_per_batch: 1,
            });
            if !self.business_without_input {
                input_coefficients.push(InputOutputCoefficient {
                    process_id: Self::business_process(),
                    good_id: support::good(UTILITY),
                    unit_id: support::units(),
                    quantity_per_batch: 1,
                    stops: babylon_material_circuit::InputStop::All,
                });
                service_inputs.push(ServiceInputPolicy {
                    buyer_site_id: support::site(BUSINESS),
                    provider_site_id: support::site(UTILITY),
                    good_id: support::good(UTILITY),
                    unit_id: support::units(),
                    quantity_per_period: if self.two_rows() {
                        self.business_caps.0
                    } else {
                        100
                    },
                    maximum_purchase: if self.two_rows() {
                        self.business_caps.0
                    } else {
                        100
                    },
                    cash_floor: self.business_floor,
                });
                if self.business_takes_local {
                    input_coefficients.push(InputOutputCoefficient {
                        process_id: Self::business_process(),
                        good_id: support::good(LOCAL),
                        unit_id: support::units(),
                        quantity_per_batch: 1,
                        stops: babylon_material_circuit::InputStop::All,
                    });
                    service_inputs.push(ServiceInputPolicy {
                        buyer_site_id: support::site(BUSINESS),
                        provider_site_id: support::site(LOCAL),
                        good_id: support::good(LOCAL),
                        unit_id: support::units(),
                        quantity_per_period: 100,
                        maximum_purchase: 100,
                        cash_floor: self.business_floor,
                    });
                }
                if self.two_rows() {
                    service_inputs.push(ServiceInputPolicy {
                        buyer_site_id: support::site(BUSINESS),
                        provider_site_id: support::site(SECOND),
                        good_id: support::good(UTILITY),
                        unit_id: support::units(),
                        quantity_per_period: self.business_caps.1,
                        maximum_purchase: self.business_caps.1,
                        cash_floor: self.business_floor,
                    });
                }
            }
        }
        if self.public_utility_a_batch > 0 {
            input_coefficients.push(InputOutputCoefficient {
                process_id: Self::process(PUBLIC),
                good_id: support::good(UTILITY),
                unit_id: support::units(),
                quantity_per_batch: self.public_utility_a_batch,
                stops: babylon_material_circuit::InputStop::All,
            });
            service_inputs.push(ServiceInputPolicy {
                buyer_site_id: support::site(PUBLIC_PROVIDER),
                provider_site_id: support::site(UTILITY),
                good_id: support::good(UTILITY),
                unit_id: support::units(),
                quantity_per_period: self.public_capacity,
                maximum_purchase: self.public_capacity,
                cash_floor: support::money(0),
            });
        }
        let mut household_needs = vec![];
        for (index, wants) in self.wants.iter().enumerate() {
            for &(service, quantity) in wants {
                household_needs.push(HouseholdNeed {
                    principal_id: account(u8::try_from(index).expect("few accounts")),
                    good_id: support::good(service),
                    unit_id: support::units(),
                    basis: HouseholdNeedBasis::Persons,
                    units_per_basis: quantity,
                });
            }
        }
        commodities.sort_by_key(|row| (row.good_id, row.unit_id));
        MaterialCatalogDefinition {
            market_clearing: self
                .paying_order
                .as_ref()
                .map(|order| MarketClearingPolicy {
                    plans_from_spare_money: false,
                    service_inputs_from_the_market: self.service_inputs
                        != ServiceInputs::FromOwnProviders,
                    equipment_from_free_cash: false,
                    equipment_from_any_maker: false,
                    inputs_follow_labour: self.inputs_follow_labour,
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
                    services_follow_hours_worked: self.services_follow_hours_worked,
                    hiring_reads_refused_services: self.service_inputs
                        == ServiceInputs::ReadingRefusals,
                    services_serve_workplaces_first: self.workplaces_first,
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
                    adjustments: self.adjustments.clone(),
                    paying_order: order
                        .iter()
                        .map(|&g| (support::good(g), support::units()))
                        .collect(),
                    household_wants: self
                        .household_wants
                        .iter()
                        .map(|&(index, tier, service, quantity)| HouseholdWant {
                            principal_id: account(index),
                            tier,
                            good_id: support::good(service),
                            unit_id: support::units(),
                            basis: HouseholdNeedBasis::Households,
                            units_per_basis: quantity,
                            scale_bps: babylon_material_circuit::WANT_SCALE_ONE_BPS,
                        })
                        .collect(),
                }),
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: self
                .producers()
                .iter()
                .map(|&(id, _, _)| SiteLogisticsNode {
                    site_id: support::site(id),
                    node_id: LogisticsNodeId::from_bytes([id; 32]),
                })
                .collect(),
            process_outputs,
            input_coefficients,
            trades: vec![],
            labor_coefficients: self
                .producers()
                .iter()
                .map(|&(_, process, _)| LaborCoefficient {
                    process_id: process,
                    unit_id: support::hours(),
                    quantity_per_batch: if process == Self::business_process() {
                        self.business_hours
                    } else {
                        1
                    },
                })
                .collect(),
            commodities,
            supplier_routes: vec![],
            route_stages: vec![],
            merchants: vec![],
            handling_coefficients: vec![],
            company_portfolios: None,
            company_payouts: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs,
            household_needs,
        }
    }

    #[allow(clippy::too_many_lines, reason = "a fixture builds its whole economy")]
    fn recurring(&self) -> RecurringEconomy {
        let mut households = vec![];
        let mut purchases = vec![];
        for index in 0..self.wants.len() {
            let principal = account(u8::try_from(index).expect("few accounts"));
            households.push(HouseholdCohort {
                kind: HouseholdKind::Ordinary,
                principal_id: principal,
                households: 1,
                persons: 1,
            });
        }
        for (index, service, quantity) in self.bought() {
            purchases.push(HouseholdPurchasePolicy {
                principal_id: account(index),
                retailer_site_id: support::site(provider(service)),
                good_id: support::good(service),
                unit_id: support::units(),
                target_closing_stock: 0,
                maximum_purchase: quantity,
                enabled: true,
            });
        }
        let mut offers: Vec<_> = [UTILITY, LOCAL, PUBLIC]
            .into_iter()
            .map(|service| SellerOffer {
                site_id: support::site(provider(service)),
                good_id: support::good(service),
                unit_id: support::units(),
                unit_price: posted(service),
                pricing: support::held(
                    &if service == UTILITY {
                        self.utility_pricing.clone()
                    } else {
                        PricePolicy::Fixed
                    },
                    self.paying_order.as_deref(),
                    self.keep_fixed.into(),
                    service,
                    posted(service),
                    Product::Service,
                ),
            })
            .collect();
        if self.second_utility.is_some() {
            offers.push(SellerOffer {
                site_id: support::site(SECOND),
                good_id: support::good(UTILITY),
                unit_id: support::units(),
                unit_price: self.second_price,
                pricing: support::held(
                    &PricePolicy::Fixed,
                    self.paying_order.as_deref(),
                    self.keep_fixed.into(),
                    UTILITY,
                    self.second_price,
                    Product::Service,
                ),
            });
            offers.sort_by_key(|o| (o.site_id, o.good_id, o.unit_id));
        }
        if self.business.is_some() {
            // The business sells what it makes at a price that covers the utility many times over,
            // so its limit (P5) never binds in these tests.
            offers.push(SellerOffer {
                site_id: support::site(BUSINESS),
                good_id: support::good(PRODUCT),
                unit_id: support::units(),
                unit_price: support::dollars(100),
                pricing: support::held(
                    &PricePolicy::Fixed,
                    self.paying_order.as_deref(),
                    self.keep_fixed.into(),
                    PRODUCT,
                    support::dollars(100),
                    Product::Good,
                ),
            });
            offers.sort_by_key(|o| (o.site_id, o.good_id, o.unit_id));
        }
        RecurringEconomy {
            households,
            household_stocks: vec![],
            household_purchases: purchases,
            offers,
            replenishment: vec![],
            production: self
                .producers()
                .iter()
                .map(|&(id, process, hours)| ProductionDemandPolicy {
                    process_id: process,
                    site_id: support::site(id),
                    // A business that is bound keeps a stock twice its batches, so it plans them again after making them.
                    output_buffer: if id == BUSINESS && !self.adjustments.is_empty() {
                        2 * hours
                    } else {
                        0
                    },
                    planned_batches: hours,
                })
                .collect(),
            attendance: self
                .producers()
                .iter()
                .map(|&(id, _, planned)| AttendancePlan {
                    site_id: support::site(id),
                    unit_id: support::hours(),
                    period: 1,
                    planned_hours: self.hours_of(id, planned),
                })
                .collect(),
            last_household_admission_period: 0,
            last_household_consumption_period: 0,
        }
    }

    fn connections(&self) -> Vec<ServiceConnection> {
        let mut rows = vec![];
        for (index, service, _) in self.bought() {
            rows.push(ServiceConnection {
                provider_site_id: support::site(provider(service)),
                buyer: AccountId::Household(account(index)),
                good_id: support::good(service),
                unit_id: support::units(),
            });
        }
        if self.public_utility_a_batch > 0 {
            rows.push(ServiceConnection {
                provider_site_id: support::site(UTILITY),
                buyer: AccountId::Site(support::site(PUBLIC_PROVIDER)),
                good_id: support::good(UTILITY),
                unit_id: support::units(),
            });
        }
        if self.business.is_some() {
            if self.business_without_input {
                rows.sort();
                return rows;
            }
            rows.push(ServiceConnection {
                provider_site_id: support::site(UTILITY),
                buyer: AccountId::Site(support::site(BUSINESS)),
                good_id: support::good(UTILITY),
                unit_id: support::units(),
            });
            if self.business_takes_local {
                rows.push(ServiceConnection {
                    provider_site_id: support::site(LOCAL),
                    buyer: AccountId::Site(support::site(BUSINESS)),
                    good_id: support::good(LOCAL),
                    unit_id: support::units(),
                });
            }
            if self.two_rows() {
                rows.push(ServiceConnection {
                    provider_site_id: support::site(SECOND),
                    buyer: AccountId::Site(support::site(BUSINESS)),
                    good_id: support::good(UTILITY),
                    unit_id: support::units(),
                });
            }
        }
        rows.sort();
        rows
    }

    #[allow(clippy::too_many_lines, reason = "a fixture builds its whole state")]
    fn state(&self) -> MaterialCircuitState {
        let payee = FinalDemandPrincipalId::from_bytes([PAYEE; 32]);
        let mut accounts: Vec<_> = self
            .producers()
            .iter()
            .map(|&(id, _, _)| CashAccount {
                id: AccountId::Site(support::site(id)),
                cash: if id == BUSINESS {
                    self.business
                        .map_or_else(|| support::money(0), |cash| self.with_payroll(cash))
                } else if id == PUBLIC_PROVIDER && self.public_cash.is_some() {
                    self.public_cash
                        .map_or_else(|| support::money(0), |cash| self.public_with_payroll(cash))
                } else {
                    support::dollars(1_000)
                },
            })
            .collect();
        for (index, purse) in self.purses.iter().enumerate() {
            accounts.push(CashAccount {
                id: AccountId::Household(account(u8::try_from(index).expect("few accounts"))),
                cash: *purse,
            });
        }
        accounts.push(CashAccount {
            id: AccountId::Household(payee),
            cash: support::dollars(1_000_000),
        });
        let mut book = MonetaryBook::open(accounts).expect("the fixture opens the authored source");
        let mut service_orders = vec![];
        for row in &self.funded {
            let order = ServiceOrder {
                order_id: OrderId::from_bytes([row.order; 32]),
                performance_period: 1,
                provider_site_id: support::site(provider(row.service)),
                buyer: AccountId::Household(account(row.buyer)),
                good_id: support::good(row.service),
                unit_id: support::units(),
                quantity: row.quantity,
            };
            book.reserve_purchase(
                PurchaseEscrow::new(
                    OutboundOrderId::Service(order.order_id),
                    order.buyer,
                    AccountId::Site(order.provider_site_id),
                    row.quantity,
                    row.price,
                )
                .expect("the fixture escrow is valid"),
            )
            .expect("the buyer can fund its order");
            service_orders.push(order);
        }
        service_orders.sort_by_key(|row| row.order_id);
        let costs = HistoricalCostBook::open(&book, vec![], vec![], vec![], vec![])
            .expect("the fixture opens the authored source");
        let mut principals: Vec<_> = (0..self.purses.len())
            .map(|index| account(u8::try_from(index).expect("few accounts")))
            .collect();
        principals.push(payee);
        let location: EconomicLocation = "county:26163"
            .parse()
            .expect("the authored literal parses as the declared type");
        let producers = self.producers();
        MaterialCircuitState {
            period: 1,
            accounting: CircuitAccounting::Monetary(Box::new(MonetaryCircuit {
                aid: AidBook::default(),
                household_time: HouseholdTimeAccounting::NotModeled,
                financial: FinancialInstitutions::empty(),
                member_labor: producers
                    .iter()
                    .flat_map(|&(id, _, planned)| {
                        let crew = self.crew(id);
                        let share = self.hours_of(id, planned) / crew.len() as u64;
                        (1..=9).flat_map(move |period| {
                            crew.clone().into_iter().map(move |(member_id, _)| {
                                MemberLaborCapacityRow {
                                    member_id,
                                    period,
                                    available_hours: share,
                                }
                            })
                        })
                    })
                    .collect(),
                costs,
                book,
                recurring: Some(Box::new(self.recurring())),
                employment: producers
                    .iter()
                    .flat_map(|&(id, _, _)| {
                        self.crew(id)
                            .into_iter()
                            .map(move |(member_id, compensation)| EmploymentTerms {
                                member_id,
                                site_id: support::site(id),
                                unit_id: support::hours(),
                                payee,
                                compensation,
                            })
                    })
                    .collect(),
            })),
            service_connections: self.connections(),
            service_orders,
            route_stage_capacities: vec![],
            inventory: vec![],
            orders: vec![],
            freight: vec![],
            corridor_capacities: vec![],
            capacities: producers
                .iter()
                .flat_map(|&(id, process, planned)| {
                    (1..=9).map(move |period| CapacityRow {
                        process_id: process,
                        site_id: support::site(id),
                        period,
                        available_batches: match self.utility_later_capacity {
                            Some(later) if id == UTILITY && period > 1 => later,
                            _ => planned,
                        },
                    })
                })
                .collect(),
            labor: producers
                .iter()
                .flat_map(|&(id, _, planned)| {
                    let hours = self.hours_of(id, planned);
                    (1..=9).map(move |period| LaborCapacityRow {
                        site_id: support::site(id),
                        unit_id: support::hours(),
                        period,
                        available: hours,
                    })
                })
                .collect(),
            production_commitments: producers
                .iter()
                .map(|&(id, process, planned)| ProductionCommitment {
                    process_id: process,
                    site_id: support::site(id),
                    period: 1,
                    planned_batches: planned,
                })
                .collect(),
            final_demand_principals: principals
                .into_iter()
                .map(|id| FinalDemandPrincipal { id, location })
                .collect(),
            final_demand_orders: vec![],
            maintenance_service: None,
            capacity_reservations: CapacityReservations::default(),
        }
    }
}

/// The good of a service.
pub(crate) fn service_good(service: u8) -> GoodId {
    support::good(service)
}
