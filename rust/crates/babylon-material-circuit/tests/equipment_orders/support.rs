//! A small world for the equipment order rules (PER-379): one buyer with a process, a machine installed and a
//! standing plan, and the makers of machines it has a way to. Money is in micro-units.

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, AidBook, AttendancePlan, CapacityReservations, CapacityRow, CapacitySupply,
    CashAccount, CircuitAccounting, CommodityDefinition, CommodityKind, CorridorCapacity,
    CorridorId, DistributionPolicy, EmploymentTerms, EquipmentAssetId, EquipmentBinding,
    EquipmentCarryingValue, EquipmentCohortId, EquipmentDefinition, EquipmentDefinitionId,
    EquipmentPosition, EquityCarryingValue, FinalDemandPrincipal, FinalDemandPrincipalId,
    FinancialInstitutions, GoodId, GrowthTerms, HistoricalCostBook, HouseholdTimeAccounting,
    InstallationPolicy, InstallationTarget, InstalledEquipmentCohort, InstitutionLocation,
    InventoryRow, InvestmentPolicy, LaborCapacityRow, LaborCoefficient, LaborCompensation,
    LogisticsNodeId, MarketClearingPolicy, MaterialCatalog, MaterialCatalogDefinition,
    MaterialCircuitState, MechanizationIndustry, MechanizationRange, MemberLaborCapacityRow,
    MerchantHandling, MerchantHandlingCoefficient, MerchantRole, MonetaryBook, MonetaryCircuit,
    OwnershipClaim, PricePolicy, ProcessId, ProcessOutput, ProductionDemandPolicy,
    ProductiveEquipment, PublicAccountId, PublicAllocation, PublicBudget, PublicSpendingRule,
    PublicTransferTreatment, RecurringEconomy, ReplenishmentPolicy, RollingCapacitySupply,
    RollingProcessSupply, RouteId, RouteStage, RouteStageCapacity, SellerOffer,
    SharedCapacitySupply, SiteId, SiteLogisticsNode, SiteTurns, StaffingMemberId,
    StockCarryingValue, SupplierRoute, SupplierTransport, UnitId,
};

pub fn money(micros: i128) -> Currency {
    Currency::from_micro_units(micros)
}

/// The buyer's site.
pub fn buyer() -> SiteId {
    SiteId::from_bytes([1; 32])
}

/// The site of maker `index`, in the order of `World::makers`.
pub fn maker(index: usize) -> SiteId {
    SiteId::from_bytes([10 + u8::try_from(index).expect("few makers"); 32])
}

/// The site of shop `index`, in the order of `World::shops`.
pub fn shop(index: usize) -> SiteId {
    SiteId::from_bytes([50 + u8::try_from(index).expect("few shops"); 32])
}

pub fn process() -> ProcessId {
    ProcessId::from_bytes([1; 32])
}

/// The machine.
pub fn machine() -> GoodId {
    GoodId::from_bytes([1; 32])
}

/// What the buyer's process makes.
fn output() -> GoodId {
    GoodId::from_bytes([4; 32])
}

pub fn unit() -> UnitId {
    UnitId::from_bytes([7; 32])
}

/// The unit of the buyer's labour.
pub fn hours() -> UnitId {
    UnitId::from_bytes([8; 32])
}

fn household() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([9; 32])
}

fn treasury() -> PublicAccountId {
    PublicAccountId::from_bytes([9; 32])
}

pub fn owner() -> AccountId {
    AccountId::Household(household())
}

pub fn definition() -> EquipmentDefinitionId {
    EquipmentDefinitionId::from_bytes([1; 32])
}

/// One maker of machines the buyer has a way to.
#[derive(Clone, Copy)]
pub struct Maker {
    pub stock: u64,
    pub price: i128,
    /// A local hand-over, else a route of one period.
    pub local: bool,
}

/// The rules of PER-379 a world's market policy sets.
#[derive(Clone, Copy, Default)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "one flag a rule, as the market policy has them"
)]
pub struct Rules {
    /// The buyer keeps to its dealt maker while the way to it is open.
    pub others_only_while_shut: bool,
    pub free_cash: bool,
    pub any_maker: bool,
    /// A new order goes to the makers whose machines come soonest (ADR466).
    pub soonest: bool,
    pub paid_at_delivery: bool,
    pub without_ceiling: bool,
    pub from_surplus: bool,
    pub advance: bool,
    pub fund: bool,
    pub on_order_at_opening: bool,
    pub ahead: bool,
    /// The fund counts what was saved and the machines that wear out (ADR382).
    pub saves: bool,
    /// Grants cover what the buyer lacks (ADR381); the public account also spends its idle cash.
    pub covers: bool,
    /// Payouts have no period cap (ADR381), after the money of the next period (ADR383).
    pub uncapped: bool,
    /// Mechanization on reinvestment (PER-388), with `mechanization_range` for the buyer's process.
    pub mechanize: bool,
    /// Growth out of surplus (ADR463).
    pub growth: Option<GrowthTerms>,
}

/// The buyer's process's mechanization range where `Rules::mechanize` is set: steps of a tenth of the hours, each
/// set to cut what a unit costs by 2%, up to 13.
pub fn mechanization_range() -> MechanizationRange {
    MechanizationRange {
        process_id: process(),
        hours_cut_bps: 1_000,
        cost_cut_bps: 200,
        max_steps: 13,
    }
}

/// How the buyer pays its owner, the household: all its earnings, within a cap and above a cash floor.
#[derive(Clone, Copy)]
pub struct Payout {
    pub cap: i128,
    pub floor: i128,
}

/// The world as a test writes it.
#[derive(Clone)]
pub struct World {
    /// The buyer's cash at the open.
    pub cash: i128,
    /// The makers; the first is the one the buyer's policy was dealt.
    pub makers: Vec<Maker>,
    /// The machines the buyer's process has installed, and the machines its policy replaces up to.
    pub installed: u64,
    pub replacement_target: u64,
    pub maximum_purchase: u64,
    /// The batches of the standing plan; a machine runs two a period and a batch takes one hour.
    pub plan: u64,
    /// The service the installed machines have left; `None` for a whole life of 300 batches a machine.
    pub service_left: Option<u64>,
    /// The wage of an hour.
    pub wage: i128,
    pub rules: Rules,
    /// What a public account grants the buyer at the close: its income of the period.
    pub grant: i128,
    /// The buyer's retained earnings at the open: under zero for losses carried.
    pub retained: i128,
    /// The household owns the buyer and is paid by this rule; `None` for a buyer with no owner.
    pub payout: Option<Payout>,
    /// The cash floor of the buyer's equipment policy.
    pub equipment_floor: i128,
    /// The hours a batch of the buyer's process takes.
    pub batch_hours: u64,
    /// The output the buyer's plan keeps on hand: its next plan makes up to it.
    pub output_buffer: u64,
    /// The installed cohorts as (units, service left) where not empty, in place of the one of `installed`.
    pub cohorts: Vec<(u64, u64)>,
    /// The price the buyer posts for a unit of its output, one a batch; `None` where it posts none.
    pub output_price: Option<i128>,
    /// The machines the buyer holds uninstalled.
    pub machines_on_hand: u64,
    /// What the buyer's installation policy aims at, and the hours a machine takes to install.
    pub installation: InstallationTarget,
    pub installation_hours: u64,
    /// The machines of the buyer's industry at the opening, where it mechanizes: it opens a step each time it has
    /// built a tenth of them, rounded up.
    pub opening_units: u64,
    /// The turns the buyer's process builds a site for before it has more machines than it opened with; `None` where
    /// its machines are no big things.
    pub site_turns: Option<u16>,
    /// The periods the buyer's member has hours in.
    pub periods: u64,
    /// The product the buyer has on hand to sell at the open.
    pub output_on_hand: u64,
    /// The shops that restock the buyer's product beside it, each with its cash and the units it wants. They sell a unit
    /// on for 50, so they can pay up to that.
    pub shops: Vec<(i128, u64)>,
    /// The place the shops stand in.
    pub place: &'static str,
}

impl World {
    /// One maker with two machines at 20 on a route; one machine installed of two wanted; a plan of two
    /// batches at a wage of 2, so a period needs 4.
    pub fn new(cash: i128) -> Self {
        Self {
            cash,
            makers: vec![Maker {
                stock: 2,
                price: 20,
                local: false,
            }],
            installed: 1,
            replacement_target: 2,
            maximum_purchase: 1,
            plan: 2,
            service_left: None,
            wage: 2,
            rules: Rules::default(),
            grant: 0,
            retained: 0,
            payout: None,
            equipment_floor: 0,
            batch_hours: 1,
            output_buffer: 0,
            cohorts: Vec::new(),
            output_price: None,
            machines_on_hand: 0,
            installation: InstallationTarget::FixedUnits(0),
            installation_hours: 3,
            opening_units: 10,
            site_turns: None,
            periods: 4,
            output_on_hand: 0,
            shops: Vec::new(),
            place: "county:26163",
        }
    }

    fn equipment(&self) -> ProductiveEquipment {
        ProductiveEquipment {
            definitions: vec![EquipmentDefinition {
                id: definition(),
                equipment_good_id: machine(),
                equipment_unit_id: unit(),
                batches_per_unit_per_period: 2,
                service_batches_per_unit: 300,
                installation_labor_unit_id: hours(),
                installation_hours_per_unit: self.installation_hours,
            }],
            bindings: vec![EquipmentBinding {
                process_id: process(),
                site_id: buyer(),
                definition_id: definition(),
            }],
            installation_inputs: vec![],
            installation_policies: vec![InstallationPolicy {
                process_id: process(),
                target: self.installation,
                maximum_started_units_per_period: 1,
                maximum_hours_per_period: 2,
            }],
            investment_policies: vec![InvestmentPolicy {
                process_id: process(),
                supplier_site_id: maker(0),
                replacement_target_units: self.replacement_target,
                maximum_installed_units: self.replacement_target.max(self.installed),
                maximum_purchase_per_period: self.maximum_purchase,
                expansion_earnings_fraction_bps: 10_000,
                cash_floor: money(self.equipment_floor),
                others_only_while_shut: self.rules.others_only_while_shut,
            }],
            site_turns: self
                .site_turns
                .map(|turns| SiteTurns {
                    process_id: process(),
                    turns,
                })
                .into_iter()
                .collect(),
        }
    }

    fn route(index: usize) -> RouteId {
        RouteId::from_bytes([20 + u8::try_from(index).expect("few makers"); 32])
    }

    pub fn corridor(index: usize) -> CorridorId {
        CorridorId::from_bytes([40 + u8::try_from(index).expect("few makers"); 32])
    }

    fn node(site: SiteId) -> LogisticsNodeId {
        LogisticsNodeId::from_bytes(site.as_bytes())
    }

    /// The market policy of the rules asked for: it clears the output by price and asks for nothing else.
    fn market_policy(&self) -> MarketClearingPolicy {
        MarketClearingPolicy {
            paying_order: vec![(output(), unit())],
            household_wants: Vec::new(),
            plans_from_spare_money: false,
            service_inputs_from_the_market: false,
            equipment_from_free_cash: self.rules.free_cash,
            equipment_from_any_maker: self.rules.any_maker,
            inputs_follow_labour: false,
            equipment_paid_at_delivery: self.rules.paid_at_delivery,
            equipment_without_opening_ceiling: self.rules.without_ceiling,
            equipment_from_realized_surplus: self.rules.from_surplus,
            public_budgets_follow_receipts: false,
            equipment_advance_at_order: self.rules.advance,
            households_budget_each_need: false,
            equipment_fund_before_payout: self.rules.fund,
            restock_moves_to_other_makers: false,
            restock_soonest_maker_first: false,
            public_budgets_spend_idle_cash: self.rules.covers,
            restart_reads_every_supplier: false,
            restart_counts_orders_and_idle_machines: false,
            restart_prices_unoffered_input_free: false,
            owners_put_in_wages: false,
            equipment_on_order_at_opening: self.rules.on_order_at_opening,
            merchants_plan_room: false,
            merchants_plan_held_back: false,
            equipment_ordered_ahead: self.rules.ahead,
            mechanize_on_reinvest: self.rules.mechanize,
            mechanization: if self.rules.mechanize {
                vec![mechanization_range()]
            } else {
                Vec::new()
            },
            mechanization_industries: if self.rules.mechanize {
                vec![MechanizationIndustry {
                    definition_id: definition(),
                    opening_units: self.opening_units,
                    unlock_share_bps: 1_000,
                }]
            } else {
                Vec::new()
            },
            services_follow_hours_worked: false,
            hiring_reads_refused_services: false,
            services_serve_workplaces_first: false,
            bills_between_businesses: false,
            limits_share_the_margin: false,
            restock_by_shares: false,
            employers_move_pay: false,
            makers_close_the_gap_in_parts: false,
            owners_restart_in_part: false,
            public_grants_cover_shortfalls: self.rules.covers,
            payouts_without_period_cap: self.rules.uncapped,
            equipment_fund_counts_savings: self.rules.saves,
            households_budget_each_want: false,
            households_limit_each_unit: false,
            hands_go_where_they_pay: false,
            equipment_soonest_maker_first: self.rules.soonest,
            growth_out_of_surplus: self.rules.growth,
            public_debt: None,
            share_market: None,
            adjustments: Vec::new(),
            household_shares: Vec::new(),
            seller_reaches: Vec::new(),
        }
    }

    pub fn catalog(&self) -> MaterialCatalog {
        let mut nodes = vec![SiteLogisticsNode {
            site_id: buyer(),
            node_id: Self::node(buyer()),
        }];
        let mut routes = Vec::new();
        let mut stages = Vec::new();
        let mut shared = Vec::new();
        for (index, row) in self.makers.iter().enumerate() {
            nodes.push(SiteLogisticsNode {
                site_id: maker(index),
                node_id: Self::node(maker(index)),
            });
            routes.push(SupplierRoute {
                buyer_site_id: buyer(),
                supplier_site_id: maker(index),
                good_id: machine(),
                unit_id: unit(),
                route_id: Self::route(index),
                transport_kind: if row.local {
                    SupplierTransport::Local
                } else {
                    SupplierTransport::Staged
                },
            });
            if !row.local {
                stages.push(RouteStage {
                    route_id: Self::route(index),
                    stage_index: 0,
                    from_node_id: Self::node(maker(index)),
                    to_node_id: Self::node(buyer()),
                    travel_periods: 1,
                    loss_ppm: 0,
                });
                shared.push(SharedCapacitySupply {
                    corridor_id: Self::corridor(index),
                    grams_per_period: 100,
                });
            }
        }
        for index in 0..self.shops.len() {
            nodes.push(SiteLogisticsNode {
                site_id: shop(index),
                node_id: Self::node(buyer()),
            });
            routes.push(SupplierRoute {
                buyer_site_id: shop(index),
                supplier_site_id: buyer(),
                good_id: output(),
                unit_id: unit(),
                route_id: Self::route(100 + index),
                transport_kind: SupplierTransport::Local,
            });
            shared.push(SharedCapacitySupply {
                corridor_id: Self::corridor(100 + index),
                grams_per_period: 100,
            });
        }
        let (merchants, handling_coefficients) = self.shopkeepers();
        let definition = MaterialCatalogDefinition {
            market_clearing: Some(self.market_policy()),
            capacity_policy: CapacitySupply::Rolling(Box::new(RollingCapacitySupply {
                processes: RollingProcessSupply::Equipment(Box::new(self.equipment())),
                shared,
            })),
            site_logistics_nodes: nodes,
            process_outputs: vec![ProcessOutput {
                site_id: buyer(),
                process_id: process(),
                good_id: output(),
                unit_id: unit(),
                quantity_per_batch: 1,
            }],
            input_coefficients: vec![],
            trades: vec![],
            labor_coefficients: vec![LaborCoefficient {
                process_id: process(),
                unit_id: hours(),
                quantity_per_batch: self.batch_hours,
            }],
            commodities: [machine(), output()]
                .into_iter()
                .map(|good_id| CommodityDefinition {
                    good_id,
                    unit_id: unit(),
                    kind: CommodityKind::Storable { grams_per_unit: 1 },
                })
                .collect(),
            supplier_routes: routes,
            route_stages: stages,
            merchants,
            handling_coefficients,
            company_portfolios: None,
            company_payouts: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            service_inputs: vec![],
            household_needs: vec![],
        };
        MaterialCatalog::try_new(definition).expect("the world's catalog is valid")
    }

    /// The shops' handling: a retailer each, an hour a unit of the buyer's product.
    fn shopkeepers(&self) -> (Vec<MerchantHandling>, Vec<MerchantHandlingCoefficient>) {
        (0..self.shops.len())
            .map(|index| {
                (
                    MerchantHandling {
                        site_id: shop(index),
                        location: self.place.parse().expect("a place"),
                        role: MerchantRole::Retail,
                        capacity_id: Self::corridor(100 + index),
                        labor_unit_id: hours(),
                    },
                    MerchantHandlingCoefficient {
                        site_id: shop(index),
                        good_id: output(),
                        unit_id: unit(),
                        hours_per_unit: 1,
                        units: 1,
                    },
                )
            })
            .unzip()
    }

    fn book(&self) -> MonetaryBook {
        let mut accounts = vec![
            CashAccount {
                id: AccountId::Site(buyer()),
                cash: money(self.cash),
            },
            CashAccount {
                id: AccountId::Household(household()),
                cash: money(0),
            },
        ];
        accounts.extend((0..self.makers.len()).map(|index| CashAccount {
            id: AccountId::Site(maker(index)),
            cash: money(0),
        }));
        for (index, &(cash, _)) in self.shops.iter().enumerate() {
            accounts.push(CashAccount {
                id: AccountId::Site(shop(index)),
                cash: money(cash),
            });
        }
        if self.grant > 0 {
            accounts.push(CashAccount {
                id: AccountId::Public(treasury()),
                // Two periods of the grant.
                cash: money(2 * self.grant),
            });
        }
        MonetaryBook::open(accounts).expect("the world's book opens")
    }

    /// The owner's claim and pay, and the public account that grants the buyer its income.
    fn financial(&self) -> FinancialInstitutions {
        let mut rows = FinancialInstitutions::empty();
        if let Some(payout) = self.payout {
            rows.ownership.push(OwnershipClaim {
                issuer_site_id: buyer(),
                beneficiary: AccountId::Household(household()),
                shares: 1,
            });
            rows.distributions.push(DistributionPolicy {
                issuer_site_id: buyer(),
                earnings_fraction_bps: 10_000,
                period_cap: money(payout.cap),
                cash_floor: money(payout.floor),
            });
        }
        if self.grant > 0 {
            rows.locations.push(InstitutionLocation {
                account: AccountId::Public(treasury()),
                location: "county:26163".parse().expect("a county location"),
            });
            rows.public_budgets.push(PublicBudget {
                public_account: treasury(),
                period_cap: money(self.grant),
                cash_floor: money(0),
                rule: PublicSpendingRule::CappedInOrder,
            });
            rows.public_allocations.push(PublicAllocation {
                public_account: treasury(),
                recipient: AccountId::Site(buyer()),
                treatment: PublicTransferTreatment::ProviderOperatingGrant,
                priority: 1,
                amount_per_period: money(self.grant),
            });
        }
        rows
    }

    /// The cost book: the buyer's retained earnings as the world writes them, and its owner's claim at no cost.
    fn costs(
        &self,
        book: &MonetaryBook,
        stocks: Vec<StockCarryingValue>,
        carried: Vec<EquipmentCarryingValue>,
    ) -> HistoricalCostBook {
        let equity = self
            .payout
            .iter()
            .map(|_| EquityCarryingValue {
                owner: AccountId::Household(household()),
                issuer_site_id: buyer(),
                amount: money(0),
            })
            .collect();
        let costs = HistoricalCostBook::open(book, stocks, vec![], equity, carried)
            .expect("the world's cost book opens");
        if self.retained == 0 {
            return costs;
        }
        let mut snapshot = costs.snapshot();
        let account = snapshot
            .accounts
            .iter_mut()
            .find(|row| row.account == AccountId::Site(buyer()))
            .expect("the buyer has a capital account");
        account.opening_capital = account
            .opening_capital
            .checked_sub(money(self.retained))
            .expect("the world's arithmetic stays in range");
        account.retained_earnings = money(self.retained);
        HistoricalCostBook::from_snapshot(snapshot).expect("the snapshot admits the earnings")
    }

    fn recurring(&self) -> RecurringEconomy {
        RecurringEconomy {
            households: vec![],
            household_stocks: vec![],
            household_purchases: vec![],
            offers: self
                .output_price
                .map(|price| SellerOffer {
                    site_id: buyer(),
                    good_id: output(),
                    unit_id: unit(),
                    unit_price: money(price),
                    pricing: PricePolicy::Responsive {
                        minimum: money(1),
                        maximum: money(price.max(1) * 10),
                        step: money(1),
                        target_stock: 1,
                    },
                })
                .into_iter()
                .chain(
                    self.makers
                        .iter()
                        .enumerate()
                        .map(|(index, row)| SellerOffer {
                            site_id: maker(index),
                            good_id: machine(),
                            unit_id: unit(),
                            unit_price: money(row.price),
                            pricing: PricePolicy::Fixed,
                        }),
                )
                .chain((0..self.shops.len()).map(|index| SellerOffer {
                    site_id: shop(index),
                    good_id: output(),
                    unit_id: unit(),
                    unit_price: money(50),
                    pricing: PricePolicy::Responsive {
                        minimum: money(1),
                        maximum: money(500),
                        step: money(1),
                        target_stock: 1,
                    },
                }))
                .collect(),
            replenishment: self
                .shops
                .iter()
                .enumerate()
                .map(|(index, &(_, wants))| ReplenishmentPolicy {
                    buyer_site_id: shop(index),
                    supplier_site_id: buyer(),
                    good_id: output(),
                    unit_id: unit(),
                    target_stock: wants,
                    maximum_purchase: wants,
                    cash_floor: money(0),
                })
                .collect(),
            production: vec![ProductionDemandPolicy {
                process_id: process(),
                site_id: buyer(),
                output_buffer: self.output_buffer,
                planned_batches: self.plan,
            }],
            attendance: vec![AttendancePlan {
                site_id: buyer(),
                unit_id: hours(),
                period: 1,
                planned_hours: 0,
            }],
            last_household_admission_period: 0,
            last_household_consumption_period: 0,
        }
    }

    /// The carrying values and the stock rows: the buyer's product and each maker's machines.
    fn stocks(&self) -> (Vec<StockCarryingValue>, Vec<InventoryRow>) {
        let mut stocks = vec![StockCarryingValue {
            owner: AccountId::Site(buyer()),
            good_id: output(),
            unit_id: unit(),
            amount: money(0),
        }];
        let mut inventory = vec![InventoryRow {
            site_id: buyer(),
            good_id: output(),
            unit_id: unit(),
            quantity: self.output_on_hand,
        }];
        if self.machines_on_hand > 0 {
            stocks.insert(
                0,
                StockCarryingValue {
                    owner: AccountId::Site(buyer()),
                    good_id: machine(),
                    unit_id: unit(),
                    amount: money(0),
                },
            );
            inventory.insert(
                0,
                InventoryRow {
                    site_id: buyer(),
                    good_id: machine(),
                    unit_id: unit(),
                    quantity: self.machines_on_hand,
                },
            );
        }
        for (index, row) in self.makers.iter().enumerate() {
            stocks.push(StockCarryingValue {
                owner: AccountId::Site(maker(index)),
                good_id: machine(),
                unit_id: unit(),
                amount: money(i128::from(row.stock) * 10),
            });
            inventory.push(InventoryRow {
                site_id: maker(index),
                good_id: machine(),
                unit_id: unit(),
                quantity: row.stock,
            });
        }
        for index in 0..self.shops.len() {
            stocks.push(StockCarryingValue {
                owner: AccountId::Site(shop(index)),
                good_id: output(),
                unit_id: unit(),
                amount: money(0),
            });
            inventory.push(InventoryRow {
                site_id: shop(index),
                good_id: output(),
                unit_id: unit(),
                quantity: 0,
            });
        }
        (stocks, inventory)
    }

    fn stage_capacities(&self) -> Vec<RouteStageCapacity> {
        self.makers
            .iter()
            .enumerate()
            .filter(|(_, row)| !row.local)
            .map(|(index, _)| RouteStageCapacity {
                route_id: Self::route(index),
                stage_index: 0,
                corridor_id: Self::corridor(index),
            })
            .collect()
    }

    fn corridor_capacities(&self) -> Vec<CorridorCapacity> {
        self.makers
            .iter()
            .enumerate()
            .filter(|(_, row)| !row.local)
            .map(|(index, _)| CorridorCapacity {
                corridor_id: Self::corridor(index),
                period: 1,
                available_grams: 100,
            })
            .chain((0..self.shops.len()).map(|index| CorridorCapacity {
                corridor_id: Self::corridor(100 + index),
                period: 1,
                available_grams: 100,
            }))
            .collect()
    }

    pub fn state(&self) -> MaterialCircuitState {
        let book = self.book();
        let (stocks, inventory) = self.stocks();
        let installed: Vec<InstalledEquipmentCohort> = if self.cohorts.is_empty() {
            (self.installed > 0)
                .then_some((
                    self.installed,
                    self.service_left.unwrap_or(300 * self.installed),
                ))
                .into_iter()
                .collect::<Vec<_>>()
        } else {
            self.cohorts.clone()
        }
        .into_iter()
        .enumerate()
        .map(|(index, (units, remaining))| InstalledEquipmentCohort {
            id: EquipmentCohortId::from_bytes([1 + u8::try_from(index).expect("few cohorts"); 32]),
            process_id: process(),
            units,
            remaining_service_batches: remaining,
            usable_from_period: 1,
        })
        .collect();
        let carried = installed
            .iter()
            .map(|row| EquipmentCarryingValue {
                asset: EquipmentAssetId::Installed(row.id),
                owner: buyer(),
                amount: money(0),
            })
            .collect();
        let costs = self.costs(&book, stocks, carried);
        let member = StaffingMemberId::from_bytes([1; 32]);
        let labor: Vec<LaborCapacityRow> = (1..=self.periods)
            .map(|period| LaborCapacityRow {
                site_id: buyer(),
                unit_id: hours(),
                period,
                available: 0,
            })
            .collect();
        let recurring = self.recurring();
        MaterialCircuitState {
            period: 1,
            accounting: CircuitAccounting::Monetary(Box::new(MonetaryCircuit {
                aid: AidBook::default(),
                household_time: HouseholdTimeAccounting::NotModeled,
                book,
                costs,
                financial: self.financial(),
                recurring: Some(Box::new(recurring)),
                member_labor: labor
                    .iter()
                    .map(|row| MemberLaborCapacityRow {
                        member_id: member,
                        period: row.period,
                        available_hours: row.available,
                    })
                    .collect(),
                employment: vec![EmploymentTerms {
                    member_id: member,
                    site_id: buyer(),
                    unit_id: hours(),
                    payee: household(),
                    compensation: LaborCompensation::Wage(money(self.wage)),
                }],
            })),
            service_connections: vec![],
            service_orders: vec![],
            route_stage_capacities: self.stage_capacities(),
            inventory,
            orders: vec![],
            freight: vec![],
            corridor_capacities: self.corridor_capacities(),
            capacities: vec![CapacityRow {
                site_id: buyer(),
                process_id: process(),
                period: 1,
                available_batches: installed
                    .iter()
                    .map(|row| (2 * row.units).min(row.remaining_service_batches))
                    .sum(),
            }],
            labor,
            production_commitments: vec![],
            final_demand_principals: vec![FinalDemandPrincipal {
                id: household(),
                location: "county:26163".parse().expect("a county location"),
            }],
            final_demand_orders: vec![],
            maintenance_service: None,
            capacity_reservations: CapacityReservations {
                equipment: EquipmentPosition {
                    cohorts: installed.into_iter().collect(),
                    ..EquipmentPosition::default()
                },
                future: vec![],
            },
        }
    }
}

/// The cash of a site in a state's book.
pub fn cash(state: &MaterialCircuitState, site: SiteId) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world has money");
    };
    economy
        .book
        .cash(AccountId::Site(site))
        .expect("the site has an account")
        .micro_units()
}

/// The cash of the buyer's owner in a state's book.
pub fn owner_cash(state: &MaterialCircuitState) -> i128 {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        panic!("the world has money");
    };
    economy
        .book
        .cash(owner())
        .expect("the owner has an account")
        .micro_units()
}

/// The state with `hours` of the buyer's labour in its first period, offered, attended and planned.
pub fn staffed(mut state: MaterialCircuitState, hours: u64) -> MaterialCircuitState {
    state.labor[0].available = hours;
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        panic!("the world has money");
    };
    economy.member_labor[0].available_hours = hours;
    economy
        .recurring
        .as_mut()
        .expect("the world's recurring rows")
        .attendance[0]
        .planned_hours = hours;
    state
}
