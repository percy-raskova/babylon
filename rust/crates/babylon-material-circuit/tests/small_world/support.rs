//! A small world that opens in balance: a utility, a farm, a clinic and a shop in one place, one
//! household account for each site's workforce, one owner account that holds every share, and as
//! a variant one public account. The engine runs it period after period, staffed by its own
//! staffing rule, and each period is reduced to a `Snapshot` of what the record measures.
//!
//! The numbers and how they balance are written out in
//! `reports/economy-repair-2026-11-20/small-world.md`.

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::PublicSpendingRule;
use babylon_material_circuit::{
    AccountId, AidBook, AttendancePlan, CapacityReservations, CapacityRow, CapacitySupply,
    CashAccount, CircuitAccounting, CommodityDefinition, CommodityKind, CorridorCapacity,
    CorridorId, DistributionPolicy, EmploymentTerms, EquityCarryingValue, FinalDemandPrincipal,
    FinalDemandPrincipalId, FinancialInstitutions, GoodId, HistoricalCostBook, HouseholdCohort,
    HouseholdKind, HouseholdNeed, HouseholdNeedBasis, HouseholdPurchasePolicy,
    HouseholdPurchaseShare, HouseholdStandard, HouseholdStock, HouseholdTimeAccounting,
    HouseholdWant, InputOutputCoefficient, InstitutionLocation, InventoryRow, LaborCapacityRow,
    LaborCoefficient, LaborCompensation, LogisticsNodeId, MarketClearingPolicy, MaterialCatalog,
    MaterialCatalogDefinition, MaterialCircuitState, MaterialCircuitTransition,
    MemberLaborCapacityRow, MerchantHandling, MerchantHandlingCoefficient, MerchantRole,
    MonetaryBook, MonetaryCircuit, OwnershipClaim, PricePolicy, ProcessId, ProcessOutput,
    ProductionCommitment, ProductionDemandPolicy, PublicAccountId, PublicAllocation, PublicBudget,
    PublicProgram, PublicProgramKey, PublicProgramTerms, PublicTransferTreatment, RecurringEconomy,
    ReplenishmentPolicy, RouteId, SellerOffer, SellerOpeningReach, ServiceConnection,
    ServiceInputPolicy, ServiceStage, SiteId, SiteLogisticsNode, StaffingMemberBinding,
    StaffingMemberId, StaffingMemberReceipt, StaffingMemberState, StaffingPolicy,
    StaffingPoolBinding, StaffingPoolId, StaffingPoolState, StaffingState, StaffingWorkSource,
    StockCarryingValue, SupplierRoute, SupplierTransport, TaxBasis, TaxPolicy, UnitId, WantTier,
};
use std::collections::BTreeMap;

/// The key of the fund's benefit for each person.
pub(crate) const NO_EARNER: &str = "no_earner";
/// The key of the fund's half pay after a layoff.
pub(crate) const LAID_OFF: &str = "laid_off";

/// The number of periods of every run.
pub(crate) const PERIODS: u64 = 34;

/// The sites, in the order of every per-site array.
pub(crate) const UTILITY: usize = 0;
pub(crate) const FARM: usize = 1;
pub(crate) const CLINIC: usize = 2;
pub(crate) const SHOP: usize = 3;

/// The goods, in the order of every per-need array.
pub(crate) const FOOD: usize = 0;
pub(crate) const POWER: usize = 1;
pub(crate) const CARE: usize = 2;

/// Units of utility a farm batch takes, and the farm's hours per batch.
const FARM_BATCH_INPUT: u64 = 10;

/// Food per farm batch in the balanced opening. P2 lowers the catalog's yield, not the opening.
const OPENING_FARM_YIELD: u64 = 10;

pub(crate) fn dollars(value: i128) -> Currency {
    Currency::from_micro_units(value * 1_000_000)
}

pub(crate) fn site(index: usize) -> SiteId {
    SiteId::from_bytes([u8::try_from(index + 1).expect("four sites"); 32])
}

fn process(index: usize) -> ProcessId {
    ProcessId::from_bytes([u8::try_from(index + 1).expect("three processes"); 32])
}

fn good(index: usize) -> GoodId {
    GoodId::from_bytes([u8::try_from(index + 1).expect("three goods"); 32])
}

fn units() -> UnitId {
    UnitId::from_bytes([1; 32])
}

fn hours() -> UnitId {
    UnitId::from_bytes([2; 32])
}

pub(crate) fn worker(index: usize) -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([u8::try_from(index + 11).expect("four sites"); 32])
}

fn owner() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([20; 32])
}

pub(crate) fn supported() -> FinalDemandPrincipalId {
    FinalDemandPrincipalId::from_bytes([21; 32])
}

pub(crate) fn treasury() -> PublicAccountId {
    PublicAccountId::from_bytes([30; 32])
}

pub(crate) fn fund_account() -> PublicAccountId {
    PublicAccountId::from_bytes([31; 32])
}

pub(crate) fn clinic_process() -> ProcessId {
    process(CLINIC)
}

pub(crate) fn member(index: usize) -> StaffingMemberId {
    StaffingMemberId::from_bytes(site(index).as_bytes())
}

fn place() -> EconomicLocation {
    "county:26163"
        .parse()
        .expect("the authored literal parses as a county")
}

/// The public account of the taxed variant.
#[derive(Clone, Debug)]
pub(crate) struct Taxes {
    pub wage_bps: u16,
    pub operating_bps: u16,
    /// Persons of the household account that the public account supports.
    pub supported_persons: u64,
}

/// The fund: a second public account beside the treasury. It taxes the same payers, holds cash,
/// and spends by its own budget.
#[derive(Clone, Debug)]
pub(crate) struct Fund {
    pub wage_bps: u16,
    pub operating_bps: u16,
    pub opening_cash: Currency,
    /// The benefit for each person of the account that does not work.
    pub per_person: Option<Currency>,
    /// The share of a laid-off worker's pay and its length in half periods, paid to the four
    /// worker accounts at rank 0.
    pub after_layoff: Option<(u16, u16)>,
}

/// A second clinic in the place (site index 4) with its own staff, and the household rows by seller (C1) that
/// share each account's care between the two clinics. Set with `World::two_clinics`.
#[derive(Clone, Debug)]
pub(crate) struct SecondClinic {
    /// The persons of the second clinic's staff account. It holds no needs: it only earns.
    pub workers: u64,
    /// The opening shares of each consuming account's care at the first and the second clinic.
    pub shares: (u64, u64),
    /// The batches each clinic plans for period 1.
    pub plans: (u64, u64),
    /// What each consuming account holds at the opening, so that no purse binds.
    pub household_cash: Currency,
    /// The two clinics' staff exchange places: the consuming staff account works at the second clinic and the
    /// account that holds no needs at the first. Set with `World::mirrored`.
    pub staff_swapped: bool,
}

/// One change to an opening: the four pushes of the record and one to the fund's taxes.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Push {
    LessDemand,
    LessSupply,
    LessMoney,
    HigherPay,
    LowerFundTaxes,
}

/// Everything that sets one world. `World::plain()` and `World::taxed()` are the two openings.
#[derive(Clone, Debug)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "each switch is one independent rule a run asks for"
)]
pub(crate) struct World {
    pub hours_per_person: u64,
    /// The hourly wage at each site.
    pub wage: [Currency; 4],
    /// The persons of each site's workforce, all employed and all in its household account.
    pub workers: [u64; 4],
    pub owner_persons: u64,
    /// P1: the owner account's cohort counts half its persons, so it needs half as much. Its
    /// opening stock, cash and purchase policy stay those of the balanced opening.
    pub owner_needs_half: bool,
    /// The posted prices of utility, farm food, clinic service and shop food.
    pub price: [Currency; 4],
    pub cash: [Currency; 4],
    pub owner_cash: Currency,
    pub farm_output_per_batch: u64,
    pub taxes: Option<Taxes>,
    /// A second public account, the fund. Set with `with_fund`.
    pub fund: Option<Fund>,
    /// The market policy on the catalog, in the order food, utility, household services.
    pub market: bool,
    /// Every household account wants, per person, one household service in tier 2 and one food
    /// and one utility in tier 3. Set with `with_tiers`, which also sets `market`.
    pub tiers: bool,
    /// Rule A6 on the market policy: a workplace with spare money plans for what was asked of it.
    /// Set with `with_spare_money`, which also sets `market`.
    pub spare_money: bool,
    /// Asks for payouts with no period cap, which keep the money a workplace runs on first (ADR381, ADR383).
    pub uncapped: bool,
    /// How many periods a run lasts: `PERIODS` unless a test asks for a longer look.
    pub periods: u64,
    /// A second clinic in the place and each account's care shared between the two. Set with `two_clinics`.
    pub second_clinic: Option<SecondClinic>,
}

impl World {
    /// No public account. Eight hours a person at ten dollars an hour.
    pub(crate) fn plain() -> Self {
        Self {
            hours_per_person: 8,
            wage: [dollars(10); 4],
            workers: [15, 5, 5, 5],
            owner_persons: 10,
            owner_needs_half: false,
            price: [dollars(12), dollars(25), dollars(30), dollars(38)],
            cash: [dollars(1_200), dollars(880), dollars(880), dollars(1_400)],
            owner_cash: dollars(800),
            farm_output_per_batch: 10,
            taxes: None,
            fund: None,
            market: false,
            tiers: false,
            spare_money: false,
            uncapped: false,
            periods: PERIODS,
            second_clinic: None,
        }
    }

    /// The plain world on the market policy with a second clinic: both have people for a whole need (forty
    /// hours), care is shared six to four, and the plans of period 1 are the shares of the need.
    pub(crate) fn two_clinics() -> Self {
        Self {
            market: true,
            second_clinic: Some(SecondClinic {
                workers: 5,
                shares: (6, 4),
                plans: (24, 16),
                household_cash: dollars(1_500),
                staff_swapped: false,
            }),
            ..Self::plain()
        }
    }

    /// The world with the two clinics' ids exchanged.
    pub(crate) fn mirrored(mut self) -> Self {
        let second = self
            .second_clinic
            .as_mut()
            .expect("a world with two clinics");
        second.plans = (second.plans.1, second.plans.0);
        second.shares = (second.shares.1, second.shares.0);
        second.staff_swapped = !second.staff_swapped;
        self
    }

    /// The account that works at site `i` and is paid by it.
    fn staff_of(&self, i: usize) -> FinalDemandPrincipalId {
        match &self.second_clinic {
            Some(second) if second.staff_swapped && i == CLINIC => worker(4),
            Some(second) if second.staff_swapped && i == 4 => worker(CLINIC),
            _ => worker(i),
        }
    }

    /// The same world with the clinics' plans of period 1 set by the caller.
    pub(crate) fn with_clinic_plans(mut self, plans: (u64, u64)) -> Self {
        self.second_clinic
            .as_mut()
            .expect("a world with two clinics")
            .plans = plans;
        self
    }

    /// The number of sites: four, and a fifth when there is a second clinic.
    pub(crate) fn site_count(&self) -> usize {
        4 + usize::from(self.second_clinic.is_some())
    }

    /// The persons that work at site `i`.
    pub(crate) fn workers_of(&self, i: usize) -> u64 {
        match (&self.second_clinic, i) {
            (Some(second), 4) => second.workers,
            _ => self.workers[i],
        }
    }

    /// The hours the people of site `i` offer in period 1 (never the plan's hours).
    fn offered(&self, i: usize) -> u64 {
        if self.second_clinic.is_some() {
            self.workers_of(i) * self.hours_per_person
        } else {
            self.site_hours()[i]
        }
    }

    /// The batches site `i` plans in period 1, for a site with a process.
    fn planned_batches(&self, i: usize) -> u64 {
        let [utility, farm, clinic] = self.batches();
        match (&self.second_clinic, i) {
            (Some(second), CLINIC) => second.plans.0,
            (Some(second), 4) => second.plans.1,
            (_, UTILITY) => utility,
            (_, FARM) => farm,
            _ => clinic,
        }
    }

    /// The hours site `i` plans to attend in period 1.
    fn planned_hours(&self, i: usize) -> u64 {
        if i == SHOP || i == FARM || i == UTILITY || self.second_clinic.is_none() {
            self.site_hours()[i.min(3)]
        } else {
            self.planned_batches(i)
        }
    }

    /// The sites that own a process: the utility, the farm and the clinics.
    fn producers(&self) -> Vec<usize> {
        let mut sites = vec![UTILITY, FARM, CLINIC];
        if self.second_clinic.is_some() {
            sites.push(4);
        }
        sites
    }

    /// The account of the second clinic's staff, which holds no needs: its persons and cash.
    fn staff_account(&self) -> Option<(FinalDemandPrincipalId, u64, Currency)> {
        self.second_clinic
            .as_ref()
            .map(|second| (worker(4), second.workers, dollars(0)))
    }

    /// The clinics of the place, in site order.
    fn clinics(&self) -> Vec<usize> {
        let mut sites = vec![CLINIC];
        if self.second_clinic.is_some() {
            sites.push(4);
        }
        sites
    }

    /// The share rows (C1) and the reach rows (C4) of the second clinic's world; both empty without it.
    fn share_tables(&self) -> (Vec<HouseholdPurchaseShare>, Vec<SellerOpeningReach>) {
        let Some(second) = &self.second_clinic else {
            return (Vec::new(), Vec::new());
        };
        let mut shares = Vec::new();
        for (principal, _, _, _) in self.households() {
            for (clinic, weight) in [(CLINIC, second.shares.0), (4, second.shares.1)] {
                shares.push(HouseholdPurchaseShare {
                    principal_id: principal,
                    seller_site_id: site(clinic),
                    good_id: good(CARE),
                    unit_id: units(),
                    weight,
                });
            }
        }
        shares.sort_by_key(HouseholdPurchaseShare::key);
        let reaches = [CLINIC, 4]
            .into_iter()
            .map(|clinic| SellerOpeningReach {
                site_id: site(clinic),
                good_id: good(CARE),
                unit_id: units(),
                opening_reach: self.offered(clinic),
            })
            .collect();
        (shares, reaches)
    }

    /// A wage tax and an operating-income tax pay one support payment. Ten hours a person.
    pub(crate) fn taxed() -> Self {
        Self {
            hours_per_person: 10,
            workers: [12, 4, 4, 4],
            owner_persons: 8,
            owner_cash: dollars(640),
            taxes: Some(Taxes {
                wage_bps: 2_000,
                operating_bps: 2_000,
                supported_persons: 8,
            }),
            ..Self::plain()
        }
    }

    /// The taxed world with its tax shared between the treasury and a fund: the treasury at 500
    /// points and the fund at 1,500. The fund opens with two periods of payments and pays `no_earner`,
    /// $60 a person, to the account that does not work; the treasury pays the rest of the support.
    pub(crate) fn benefits() -> Self {
        let mut world = Self::taxed();
        let taxes = world
            .taxes
            .as_mut()
            .expect("the taxed world has a treasury");
        taxes.wage_bps = 500;
        taxes.operating_bps = 500;
        world.with_fund(Fund {
            wage_bps: 1_500,
            operating_bps: 1_500,
            opening_cash: dollars(960),
            per_person: Some(dollars(60)),
            after_layoff: Some((5_000, 13)),
        })
    }

    /// P1, less demand: the owner account needs half as much.
    pub(crate) fn less_demand() -> Self {
        Self::plain().pushed(Push::LessDemand)
    }

    /// P2, less supply: the farm's output per batch is a tenth lower.
    pub(crate) fn less_supply() -> Self {
        Self::plain().pushed(Push::LessSupply)
    }

    /// P3, less money: the shop opens with half its cash.
    pub(crate) fn less_money() -> Self {
        Self::plain().pushed(Push::LessMoney)
    }

    /// P4, higher pay: the clinic's wage is a tenth higher.
    pub(crate) fn higher_pay() -> Self {
        Self::plain().pushed(Push::HigherPay)
    }

    /// One push applied to this world, whatever its opening is.
    pub(crate) fn pushed(mut self, push: Push) -> Self {
        match push {
            Push::LessDemand => self.owner_needs_half = true,
            Push::LessSupply => self.farm_output_per_batch = 9,
            Push::LessMoney => self.cash[SHOP] = dollars(700),
            Push::HigherPay => self.wage[CLINIC] = dollars(11),
            Push::LowerFundTaxes => {
                let fund = self
                    .fund
                    .as_mut()
                    .expect("only a world with a fund has fund taxes to lower");
                fund.wage_bps = fund.wage_bps / 4 * 3;
                fund.operating_bps = fund.operating_bps / 4 * 3;
            }
        }
        self
    }

    pub(crate) fn with_market(mut self) -> Self {
        self.market = true;
        self
    }

    /// The market policy with the household wants: comforts and luxuries bought in tiers.
    pub(crate) fn with_tiers(mut self) -> Self {
        self.market = true;
        self.tiers = true;
        self
    }

    /// Rule A6 on the market policy: a workplace holding more money than one period of what it pays
    /// out plans for what was asked of it, as far as that money carries.
    pub(crate) fn with_spare_money(mut self) -> Self {
        self.market = true;
        self.spare_money = true;
        self
    }

    /// The same world, run for `periods` periods. The catalog's horizon follows it.
    pub(crate) fn for_periods(mut self, periods: u64) -> Self {
        self.periods = periods;
        self
    }

    /// A fund beside the treasury: it taxes the same payers at its own rates, holds its cash, and
    /// spends by a budget that is capped at nothing until a program gives it something to pay.
    pub(crate) fn with_fund(mut self, fund: Fund) -> Self {
        self.fund = Some(fund);
        self
    }

    fn supported_persons(&self) -> u64 {
        self.taxes.as_ref().map_or(0, |t| t.supported_persons)
    }

    /// Every consuming person; each needs one food, one utility and one household service.
    fn persons(&self) -> u64 {
        self.workers.iter().sum::<u64>() + self.owner_persons + self.supported_persons()
    }

    /// The opening need of each good: one a person.
    fn need(&self) -> u64 {
        self.workers.iter().sum::<u64>() + self.owner_persons + self.supported_persons()
    }

    /// Opening batches: utility for households, the farm and the clinic; food; services.
    fn batches(&self) -> [u64; 3] {
        let need = self.need();
        let farm = need / 10;
        [need + farm * FARM_BATCH_INPUT + need, farm, need]
    }

    /// The hours each site works at the opening.
    fn site_hours(&self) -> [u64; 4] {
        let [utility, farm, clinic] = self.batches();
        [utility, farm * FARM_BATCH_INPUT, clinic, self.need()]
    }

    /// What a worker account holds at the opening: nothing, unless the second clinic's world sets it.
    fn consumer_cash(&self) -> Currency {
        self.second_clinic
            .as_ref()
            .map_or(dollars(0), |second| second.household_cash)
    }

    /// Every household account with its persons, need rate and opening cash.
    fn households(&self) -> Vec<(FinalDemandPrincipalId, u64, u64, Currency)> {
        let mut rows: Vec<_> = (0..4)
            .map(|i| (worker(i), self.workers[i], 1, self.consumer_cash()))
            .collect();
        rows.push((owner(), self.owner_persons, 1, self.owner_cash));
        if self.taxes.is_some() {
            rows.push((supported(), self.supported_persons(), 1, dollars(0)));
        }
        rows.sort_by_key(|row| row.0);
        rows
    }

    pub(crate) fn build(&self) -> (MaterialCatalog, MaterialCircuitState) {
        assert_eq!(self.persons(), 40, "the world is sized for forty persons");
        (
            MaterialCatalog::try_new(self.definition()).expect("the small-world catalog is valid"),
            self.state(),
        )
    }

    #[allow(clippy::too_many_lines, reason = "a fixture builds its whole catalog")]
    fn definition(&self) -> MaterialCatalogDefinition {
        let mut commodities = vec![
            CommodityDefinition {
                good_id: good(FOOD),
                unit_id: units(),
                kind: CommodityKind::Storable { grams_per_unit: 1 },
            },
            CommodityDefinition {
                good_id: good(POWER),
                unit_id: units(),
                kind: CommodityKind::PeriodService {
                    stage: ServiceStage::UtilityProvision,
                },
            },
            CommodityDefinition {
                good_id: good(CARE),
                unit_id: units(),
                kind: CommodityKind::PeriodService {
                    stage: ServiceStage::LocalServiceProvision,
                },
            },
        ];
        commodities.sort_by_key(|row| (row.good_id, row.unit_id));
        let mut outputs = vec![
            (UTILITY, POWER, 1),
            (FARM, FOOD, self.farm_output_per_batch),
            (CLINIC, CARE, 1),
        ];
        let (household_shares, seller_reaches) = self.share_tables();
        let clinics = self.clinics();
        if self.second_clinic.is_some() {
            outputs.push((4, CARE, 1));
        }
        let [_, farm, clinic] = self.batches();
        let mut household_needs = vec![];
        for (principal, _, rate, _) in self.households() {
            for g in [FOOD, POWER, CARE] {
                household_needs.push(HouseholdNeed {
                    principal_id: principal,
                    good_id: good(g),
                    unit_id: units(),
                    basis: HouseholdNeedBasis::Persons,
                    units_per_basis: rate,
                });
            }
        }
        household_needs.sort_by_key(|row| (row.principal_id, row.good_id, row.unit_id));
        let farm_utility = farm * FARM_BATCH_INPUT;
        let mut household_wants = vec![];
        if self.tiers {
            for (principal, _, _, _) in self.households() {
                for (tier, g) in [
                    (WantTier::Comfort, CARE),
                    (WantTier::Luxury, FOOD),
                    (WantTier::Luxury, POWER),
                ] {
                    household_wants.push(HouseholdWant {
                        principal_id: principal,
                        tier,
                        good_id: good(g),
                        unit_id: units(),
                        basis: HouseholdNeedBasis::Persons,
                        units_per_basis: 1,
                        scale_bps: babylon_material_circuit::WANT_SCALE_ONE_BPS,
                    });
                }
            }
            household_wants
                .sort_by_key(|row| (row.principal_id, row.tier, row.good_id, row.unit_id));
        }
        MaterialCatalogDefinition {
            market_clearing: self.market.then(|| MarketClearingPolicy {
                plans_from_spare_money: self.spare_money,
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
                payouts_without_period_cap: self.uncapped,
                equipment_fund_counts_savings: false,
                households_budget_each_want: false,
                households_limit_each_unit: false,
                hands_go_where_they_pay: false,
                equipment_soonest_maker_first: false,
                growth_out_of_surplus: None,
                public_debt: None,
                share_market: None,
                household_shares,
                seller_reaches,
                adjustments: Vec::new(),
                paying_order: [FOOD, POWER, CARE]
                    .into_iter()
                    .map(|g| (good(g), units()))
                    .collect(),
                household_wants,
            }),
            capacity_policy: CapacitySupply::FiniteSchedule,
            site_logistics_nodes: (0..self.site_count())
                .map(|i| SiteLogisticsNode {
                    site_id: site(i),
                    node_id: LogisticsNodeId::from_bytes(site(i).as_bytes()),
                })
                .collect(),
            process_outputs: outputs
                .iter()
                .map(|&(s, g, quantity_per_batch)| ProcessOutput {
                    process_id: process(s),
                    site_id: site(s),
                    good_id: good(g),
                    unit_id: units(),
                    quantity_per_batch,
                })
                .collect(),
            input_coefficients: [(FARM, FARM_BATCH_INPUT)]
                .into_iter()
                .chain(clinics.iter().map(|&clinic| (clinic, 1)))
                .map(|(s, quantity_per_batch)| InputOutputCoefficient {
                    process_id: process(s),
                    good_id: good(POWER),
                    unit_id: units(),
                    quantity_per_batch,
                    stops: babylon_material_circuit::InputStop::All,
                })
                .collect(),
            trades: vec![],
            labor_coefficients: [(UTILITY, 1), (FARM, FARM_BATCH_INPUT)]
                .into_iter()
                .chain(clinics.iter().map(|&clinic| (clinic, 1)))
                .map(|(s, quantity_per_batch)| LaborCoefficient {
                    process_id: process(s),
                    unit_id: hours(),
                    quantity_per_batch,
                })
                .collect(),
            commodities,
            supplier_routes: vec![SupplierRoute {
                buyer_site_id: site(SHOP),
                supplier_site_id: site(FARM),
                good_id: good(FOOD),
                unit_id: units(),
                route_id: RouteId::from_bytes([2; 32]),
                transport_kind: SupplierTransport::Local,
            }],
            route_stages: vec![],
            merchants: vec![MerchantHandling {
                site_id: site(SHOP),
                location: place(),
                role: MerchantRole::Retail,
                capacity_id: CorridorId::from_bytes([4; 32]),
                labor_unit_id: hours(),
            }],
            handling_coefficients: vec![MerchantHandlingCoefficient {
                site_id: site(SHOP),
                good_id: good(FOOD),
                unit_id: units(),
                hours_per_unit: 1,
                units: 1,
            }],
            company_portfolios: None,
            company_payouts: vec![],
            maintenance_binding: None,
            aid_mandates: vec![],
            household_time_policy: vec![],
            // The caps are twice the opening requirement, so they never bind in these runs.
            service_inputs: [(FARM, farm_utility)]
                .into_iter()
                .chain(clinics.iter().map(|&site| (site, clinic)))
                .map(|(s, quantity)| ServiceInputPolicy {
                    buyer_site_id: site(s),
                    provider_site_id: site(UTILITY),
                    good_id: good(POWER),
                    unit_id: units(),
                    quantity_per_period: 2 * quantity,
                    maximum_purchase: 2 * quantity,
                    cash_floor: dollars(0),
                })
                .collect(),
            household_needs,
        }
    }

    #[allow(
        clippy::too_many_lines,
        reason = "a fixture builds its whole recurring economy"
    )]
    fn recurring(&self) -> RecurringEconomy {
        let need = self.need();
        let [_, farm, _] = self.batches();
        let mut households = vec![];
        let mut stocks = vec![];
        let mut purchases = vec![];
        for (principal, persons, rate, _) in self.households() {
            let required = persons * rate;
            households.push(HouseholdCohort {
                kind: HouseholdKind::Ordinary,
                principal_id: principal,
                households: 1,
                persons: if principal == owner() && self.owner_needs_half {
                    persons / 2
                } else {
                    persons
                },
            });
            // Food is stored: a household keeps one period's need, as the national opening does.
            stocks.push(HouseholdStock {
                principal_id: principal,
                good_id: good(FOOD),
                unit_id: units(),
                quantity: required,
            });
            let mut rows = vec![(FOOD, SHOP, required), (POWER, UTILITY, 0)];
            rows.extend(self.clinics().into_iter().map(|clinic| (CARE, clinic, 0)));
            for (g, seller, target) in rows {
                purchases.push(HouseholdPurchasePolicy {
                    principal_id: principal,
                    retailer_site_id: site(seller),
                    good_id: good(g),
                    unit_id: units(),
                    target_closing_stock: target,
                    maximum_purchase: required,
                    enabled: true,
                });
            }
        }
        let step = dollars(1);
        let goods = |target_stock: u64| PricePolicy::Responsive {
            minimum: step,
            maximum: dollars(1_000),
            step,
            target_stock,
        };
        let service = PricePolicy::ServiceResponsive {
            minimum: step,
            maximum: dollars(1_000),
            step,
        };
        let farm_output = farm * OPENING_FARM_YIELD;
        households.sort_by_key(|row| row.principal_id);
        let mut offers = vec![
            SellerOffer {
                site_id: site(UTILITY),
                good_id: good(POWER),
                unit_id: units(),
                unit_price: self.price[UTILITY],
                pricing: service.clone(),
            },
            SellerOffer {
                site_id: site(FARM),
                good_id: good(FOOD),
                unit_id: units(),
                unit_price: self.price[FARM],
                pricing: goods(farm_output),
            },
            SellerOffer {
                site_id: site(CLINIC),
                good_id: good(CARE),
                unit_id: units(),
                unit_price: self.price[CLINIC],
                pricing: service.clone(),
            },
            SellerOffer {
                site_id: site(SHOP),
                good_id: good(FOOD),
                unit_id: units(),
                unit_price: self.price[SHOP],
                pricing: goods(need),
            },
        ];
        if self.second_clinic.is_some() {
            offers.push(SellerOffer {
                site_id: site(4),
                good_id: good(CARE),
                unit_id: units(),
                unit_price: self.price[CLINIC],
                pricing: service,
            });
        }
        offers.sort_by_key(|row| (row.site_id, row.good_id, row.unit_id));
        RecurringEconomy {
            households,
            household_stocks: stocks,
            household_purchases: purchases,
            offers,
            replenishment: vec![ReplenishmentPolicy {
                buyer_site_id: site(SHOP),
                supplier_site_id: site(FARM),
                good_id: good(FOOD),
                unit_id: units(),
                target_stock: need,
                maximum_purchase: need,
                cash_floor: dollars(0),
            }],
            production: self
                .producers()
                .into_iter()
                .map(|s| ProductionDemandPolicy {
                    process_id: process(s),
                    site_id: site(s),
                    output_buffer: if s == FARM { farm_output } else { 0 },
                    planned_batches: self.planned_batches(s),
                })
                .collect(),
            attendance: (0..self.site_count())
                .map(|i| AttendancePlan {
                    site_id: site(i),
                    unit_id: self::hours(),
                    period: 1,
                    planned_hours: self.planned_hours(i),
                })
                .collect(),
            last_household_admission_period: 0,
            last_household_consumption_period: 0,
        }
    }

    fn financial(&self) -> FinancialInstitutions {
        let mut f = FinancialInstitutions::empty();
        for i in 0..self.site_count() {
            f.ownership.push(OwnershipClaim {
                issuer_site_id: site(i),
                beneficiary: AccountId::Household(owner()),
                shares: 1,
            });
            f.distributions.push(DistributionPolicy {
                issuer_site_id: site(i),
                earnings_fraction_bps: 10_000,
                period_cap: dollars(1_000_000),
                cash_floor: dollars(0),
            });
        }
        if let Some(taxes) = &self.taxes {
            let public = AccountId::Public(treasury());
            f.locations.push(InstitutionLocation {
                account: public,
                location: place(),
            });
            for i in 0..4 {
                f.taxes.push(TaxPolicy {
                    payer: AccountId::Household(worker(i)),
                    public_recipient: treasury(),
                    basis: TaxBasis::WageIncome,
                    rate_bps: taxes.wage_bps,
                    cash_floor: dollars(0),
                });
                f.taxes.push(TaxPolicy {
                    payer: AccountId::Site(site(i)),
                    public_recipient: treasury(),
                    basis: TaxBasis::PositiveOperatingIncome,
                    rate_bps: taxes.operating_bps,
                    cash_floor: dollars(0),
                });
            }
            let support = self.support_payment();
            f.public_budgets.push(PublicBudget {
                public_account: treasury(),
                period_cap: support,
                cash_floor: dollars(0),
                rule: PublicSpendingRule::CappedInOrder,
            });
            f.public_allocations.push(PublicAllocation {
                public_account: treasury(),
                recipient: AccountId::Household(supported()),
                treatment: PublicTransferTreatment::HouseholdIncomeSupport,
                priority: 0,
                amount_per_period: support,
            });
        }
        if let Some(fund) = &self.fund {
            Self::add_fund(&mut f, fund);
        }
        f
    }

    /// The fund's location, its tax rows on every worker household and site, and its budget.
    fn add_fund(f: &mut FinancialInstitutions, fund: &Fund) {
        f.locations.push(InstitutionLocation {
            account: AccountId::Public(fund_account()),
            location: place(),
        });
        for i in 0..4 {
            f.taxes.push(TaxPolicy {
                payer: AccountId::Household(worker(i)),
                public_recipient: fund_account(),
                basis: TaxBasis::WageIncome,
                rate_bps: fund.wage_bps,
                cash_floor: dollars(0),
            });
            f.taxes.push(TaxPolicy {
                payer: AccountId::Site(site(i)),
                public_recipient: fund_account(),
                basis: TaxBasis::PositiveOperatingIncome,
                rate_bps: fund.operating_bps,
                cash_floor: dollars(0),
            });
        }
        f.public_budgets.push(PublicBudget {
            public_account: fund_account(),
            period_cap: dollars(0),
            cash_floor: dollars(0),
            rule: PublicSpendingRule::CashInProportion,
        });
        if let Some(amount_per_person) = fund.per_person {
            f.programs.push(PublicProgram {
                key: PublicProgramKey::new(NO_EARNER).expect("a well-formed key"),
                payer: fund_account(),
                rank: 0,
                terms: PublicProgramTerms::PerPerson { amount_per_person },
                recipients: vec![supported()],
                own_amounts: vec![],
            });
        }
        if let Some((wage_share_bps, half_periods)) = fund.after_layoff {
            let mut recipients: Vec<_> = (0..4).map(worker).collect();
            recipients.sort();
            f.programs.push(PublicProgram {
                key: PublicProgramKey::new(LAID_OFF).expect("a well-formed key"),
                payer: fund_account(),
                rank: 0,
                terms: PublicProgramTerms::AfterLayoff {
                    wage_share_bps,
                    half_periods,
                },
                recipients,
                own_amounts: vec![],
            });
            f.programs.sort_by(|a, b| a.key.cmp(&b.key));
        }
    }

    /// The basket of one person at the opening prices.
    fn basket(&self) -> Currency {
        Currency::from_micro_units(
            self.price[SHOP].micro_units()
                + self.price[UTILITY].micro_units()
                + self.price[CLINIC].micro_units(),
        )
    }

    /// What the treasury pays the supported account: its basket, less the fund's benefit.
    fn support_payment(&self) -> Currency {
        let benefit = self
            .fund
            .as_ref()
            .and_then(|fund| fund.per_person)
            .map_or(0, Currency::micro_units);
        Currency::from_micro_units(
            (self.basket().micro_units() - benefit) * i128::from(self.supported_persons()),
        )
    }

    #[allow(clippy::too_many_lines, reason = "a fixture builds its whole state")]
    fn state(&self) -> MaterialCircuitState {
        let need = self.need();
        let [utility, farm, clinic] = self.batches();
        let farm_output = farm * OPENING_FARM_YIELD;
        let mut accounts: Vec<_> = (0..self.site_count())
            .map(|i| CashAccount {
                id: AccountId::Site(site(i)),
                cash: self.cash[if i < 4 { i } else { CLINIC }],
            })
            .collect();
        if let Some((principal, _, cash)) = self.staff_account() {
            accounts.push(CashAccount {
                id: AccountId::Household(principal),
                cash,
            });
        }
        for (principal, _, _, cash) in self.households() {
            accounts.push(CashAccount {
                id: AccountId::Household(principal),
                cash,
            });
        }
        if self.taxes.is_some() {
            accounts.push(CashAccount {
                id: AccountId::Public(treasury()),
                cash: self.support_payment(),
            });
        }
        if let Some(fund) = &self.fund {
            accounts.push(CashAccount {
                id: AccountId::Public(fund_account()),
                cash: fund.opening_cash,
            });
        }
        let book = MonetaryBook::open(accounts).expect("the small world opens its accounts");
        let unit_cost = |price: Currency, quantity: u64| {
            Currency::from_micro_units(price.micro_units() * i128::from(quantity))
        };
        // Opening stock is carried at what it cost: the farm's direct cost per unit, the shop's
        // purchase price, and the shop's price for what households hold.
        let farm_unit = Currency::from_micro_units(
            (self.wage[FARM].micro_units() * i128::from(FARM_BATCH_INPUT)
                + self.price[UTILITY].micro_units() * i128::from(FARM_BATCH_INPUT))
                / i128::from(OPENING_FARM_YIELD),
        );
        let mut carrying = vec![
            StockCarryingValue {
                owner: AccountId::Site(site(FARM)),
                good_id: good(FOOD),
                unit_id: units(),
                amount: unit_cost(farm_unit, farm_output),
            },
            StockCarryingValue {
                owner: AccountId::Site(site(SHOP)),
                good_id: good(FOOD),
                unit_id: units(),
                amount: unit_cost(self.price[FARM], need),
            },
        ];
        for (principal, persons, rate, _) in self.households() {
            carrying.push(StockCarryingValue {
                owner: AccountId::Household(principal),
                good_id: good(FOOD),
                unit_id: units(),
                amount: unit_cost(self.price[SHOP], persons * rate),
            });
        }
        let equity = (0..self.site_count())
            .map(|i| EquityCarryingValue {
                owner: AccountId::Household(owner()),
                issuer_site_id: site(i),
                amount: dollars(0),
            })
            .collect();
        let costs = HistoricalCostBook::open(&book, carrying, vec![], equity, vec![])
            .expect("the small world opens its historical costs");
        let horizon = self.periods + 2;
        let capacity = [utility, 2 * farm, clinic, 0, clinic];
        MaterialCircuitState {
            period: 1,
            accounting: CircuitAccounting::Monetary(Box::new(MonetaryCircuit {
                aid: AidBook::default(),
                household_time: HouseholdTimeAccounting::NotModeled,
                financial: self.financial(),
                member_labor: (0..self.site_count())
                    .map(|i| MemberLaborCapacityRow {
                        member_id: member(i),
                        period: 1,
                        available_hours: self.offered(i),
                    })
                    .collect(),
                costs,
                book,
                recurring: Some(Box::new(self.recurring())),
                employment: (0..self.site_count())
                    .map(|i| EmploymentTerms {
                        member_id: member(i),
                        site_id: site(i),
                        unit_id: self::hours(),
                        payee: self.staff_of(i),
                        compensation: LaborCompensation::Wage(
                            self.wage[if i < 4 { i } else { CLINIC }],
                        ),
                    })
                    .collect(),
            })),
            service_connections: self.connections(),
            service_orders: vec![],
            route_stage_capacities: vec![],
            inventory: vec![
                InventoryRow {
                    site_id: site(FARM),
                    good_id: good(FOOD),
                    unit_id: units(),
                    quantity: farm_output,
                },
                InventoryRow {
                    site_id: site(SHOP),
                    good_id: good(FOOD),
                    unit_id: units(),
                    quantity: need,
                },
            ],
            orders: vec![],
            freight: vec![],
            corridor_capacities: (1..=horizon)
                .map(|period| CorridorCapacity {
                    corridor_id: CorridorId::from_bytes([4; 32]),
                    period,
                    available_grams: 1_000_000,
                })
                .collect(),
            capacities: (1..=horizon)
                .flat_map(|period| {
                    self.producers().into_iter().map(move |i| CapacityRow {
                        process_id: process(i),
                        site_id: site(i),
                        period,
                        available_batches: capacity[i],
                    })
                })
                .collect(),
            labor: (0..self.site_count())
                .map(|i| LaborCapacityRow {
                    site_id: site(i),
                    unit_id: self::hours(),
                    period: 1,
                    available: self.offered(i),
                })
                .collect(),
            production_commitments: self
                .producers()
                .into_iter()
                .map(|i| ProductionCommitment {
                    process_id: process(i),
                    site_id: site(i),
                    period: 1,
                    planned_batches: self.planned_batches(i),
                })
                .collect(),
            final_demand_principals: {
                let mut principals: Vec<_> = self
                    .households()
                    .into_iter()
                    .map(|(id, _, _, _)| id)
                    .chain(self.staff_account().map(|row| row.0))
                    .collect();
                principals.sort_unstable();
                principals
                    .into_iter()
                    .map(|id| FinalDemandPrincipal {
                        id,
                        location: place(),
                    })
                    .collect()
            },
            final_demand_orders: vec![],
            maintenance_service: None,
            capacity_reservations: CapacityReservations::default(),
        }
    }

    fn connections(&self) -> Vec<ServiceConnection> {
        let mut rows = vec![];
        for (principal, _, _, _) in self.households() {
            let mut providers = vec![(POWER, UTILITY)];
            providers.extend(self.clinics().into_iter().map(|clinic| (CARE, clinic)));
            for (g, provider) in providers {
                rows.push(ServiceConnection {
                    provider_site_id: site(provider),
                    buyer: AccountId::Household(principal),
                    good_id: good(g),
                    unit_id: units(),
                });
            }
        }
        let buyers = std::iter::once(FARM).chain(self.clinics());
        for buyer in buyers {
            rows.push(ServiceConnection {
                provider_site_id: site(UTILITY),
                buyer: AccountId::Site(site(buyer)),
                good_id: good(POWER),
                unit_id: units(),
            });
        }
        rows.sort();
        rows
    }

    /// One staffing pool per site, its whole workforce employed, its last request the opening's.
    fn staffing(&self) -> (Vec<StaffingPoolBinding>, StaffingState) {
        let bindings: Vec<_> = (0..self.site_count())
            .map(|i| {
                let source = if i == SHOP {
                    StaffingWorkSource::MerchantHandling(site(i))
                } else {
                    StaffingWorkSource::Production(process(i))
                };
                StaffingPoolBinding::try_new(
                    StaffingPoolId::from_bytes(site(i).as_bytes()),
                    site(i),
                    self::hours(),
                    self.workers_of(i),
                    StaffingPolicy::one_period(self.hours_per_person).expect("a positive schedule"),
                    vec![source],
                )
                .expect("one work source per pool")
            })
            .collect();
        let pools = bindings
            .iter()
            .enumerate()
            .map(|(i, binding)| {
                StaffingPoolState::try_new(binding.clone(), self.workers_of(i), 0, self.offered(i))
                    .expect("the whole workforce is employed")
            })
            .collect();
        (
            bindings,
            StaffingState::try_new(1, pools).expect("the pools are distinct"),
        )
    }
}

/// What the record measures of one closed period.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub period: u64,
    /// Closing cash in whole dollars (exact micro-units are kept in `micro_cash`).
    pub cash: BTreeMap<&'static str, i128>,
    pub micro_cash: BTreeMap<&'static str, i128>,
    /// By site: the batches (shop: handling hours) planned for the next period.
    pub planned: [u64; 4],
    /// By site: the hours asked of staffing for the next period.
    pub asked: [u64; 4],
    /// By site: hours planned, attended and used in this period.
    pub hours_planned: [u64; 4],
    pub hours_attended: [u64; 4],
    pub hours_used: [u64; 4],
    /// By site: persons employed for the next period.
    pub employed: [u64; 4],
    /// Utility, farm and clinic output in units; the shop's is what it received.
    pub output: [u64; 4],
    /// Closing stock of food at the farm and the shop (zero for the services).
    pub stock: [u64; 4],
    /// The posted price for the next period, in whole cents.
    pub price_cents: [i128; 4],
    /// Units sold: utility and clinic performed, farm to the shop, shop to households.
    pub sales: [u64; 4],
    /// By need, summed over household accounts: requirement, purchase, consumption, unmet.
    pub required: [u64; 3],
    pub bought: [u64; 3],
    pub consumed: [u64; 3],
    pub unmet: [u64; 3],
    /// Unmet need of each good by account name.
    pub unmet_by_account: BTreeMap<&'static str, [u64; 3]>,
    /// By site: the price at which a short market cleared this period, in cents; 0 if none.
    pub cleared_cents: [i128; 4],
    /// Units bought for wants, by good.
    pub want_bought: [u64; 3],
    /// By account, in whole dollars at posted prices, (wanted, bought) in tiers 2 and 3.
    pub tier_values: BTreeMap<&'static str, [(i128, i128); 2]>,
    /// By account, how well it lived this period. Empty without wants.
    pub standards: BTreeMap<&'static str, HouseholdStandard>,
    /// By program key and account name, in micro-units, what each program owed and paid.
    pub program_due: BTreeMap<(String, &'static str), i128>,
    pub program_paid: BTreeMap<(String, &'static str), i128>,
    /// By account name, the persons the programs counted for it.
    pub covered: BTreeMap<&'static str, u64>,
    pub public_receipts: i128,
    pub public_payments: i128,
    pub total_money: i128,
}

fn account_name(id: AccountId) -> &'static str {
    match id {
        AccountId::Site(s) if s == site(UTILITY) => "utility",
        AccountId::Site(s) if s == site(FARM) => "farm",
        AccountId::Site(s) if s == site(CLINIC) => "clinic",
        AccountId::Site(s) if s == site(SHOP) => "shop",
        AccountId::Site(s) if s == site(4) => "clinic2",
        AccountId::Household(h) if h == worker(4) => "w_clinic2",
        AccountId::Household(h) if h == worker(UTILITY) => "w_utility",
        AccountId::Household(h) if h == worker(FARM) => "w_farm",
        AccountId::Household(h) if h == worker(CLINIC) => "w_clinic",
        AccountId::Household(h) if h == worker(SHOP) => "w_shop",
        AccountId::Household(h) if h == owner() => "owner",
        AccountId::Household(h) if h == supported() => "supported",
        AccountId::Public(p) if p == fund_account() => "fund",
        AccountId::Public(_) => "public",
        other => panic!("an account outside the small world: {other:?}"),
    }
}

fn site_index(id: SiteId) -> usize {
    (0..5)
        .find(|&i| site(i) == id)
        .expect("a site of the small world")
}

fn good_index(id: GoodId) -> usize {
    (0..3)
        .find(|&i| good(i) == id)
        .expect("a good of the small world")
}

pub(crate) fn economy(state: &MaterialCircuitState) -> &MonetaryCircuit {
    let CircuitAccounting::Monetary(e) = &state.accounting else {
        panic!("the small world is monetary")
    };
    e
}

/// The first four of five slots: the sites every world has.
fn first4<T: Copy>(row: [T; 5]) -> [T; 4] {
    [row[0], row[1], row[2], row[3]]
}

type TierMeasures = (
    [u64; 3],
    BTreeMap<&'static str, [(i128, i128); 2]>,
    BTreeMap<&'static str, HouseholdStandard>,
);

/// What the period's want and tier records say: units bought for wants, each account's values by
/// tier, and each account's standard.
fn tier_measures(closed: &MaterialCircuitTransition) -> TierMeasures {
    let mut want_bought = [0; 3];
    for row in &closed.household_wants {
        want_bought[good_index(row.good_id)] += row.bought_quantity;
    }
    let mut tier_values = BTreeMap::new();
    let mut standards = BTreeMap::new();
    for row in &closed.household_tiers {
        let name = account_name(AccountId::Household(row.principal_id));
        let slot = match row.tier {
            WantTier::Comfort => 0,
            WantTier::Luxury => 1,
        };
        tier_values.entry(name).or_insert([(0, 0); 2])[slot] = (
            row.wanted_value.micro_units() / 1_000_000,
            row.bought_value.micro_units() / 1_000_000,
        );
        standards.entry(name).or_insert_with(|| {
            babylon_material_circuit::household_standard(
                row.principal_id,
                &closed.household_consumption,
                &closed.household_services,
                &closed.household_tiers,
            )
            .expect("every account has both tier rows")
        });
    }
    (want_bought, tier_values, standards)
}

#[allow(clippy::too_many_lines, reason = "one reduction of every measured row")]
fn snapshot(
    catalog: &MaterialCatalog,
    closed: &MaterialCircuitTransition,
    asked: [u64; 5],
    employed: [u64; 5],
) -> Snapshot {
    let state = &closed.state;
    let e = economy(state);
    let mut cash = BTreeMap::new();
    let mut micro_cash = BTreeMap::new();
    for row in e.book.snapshot().accounts {
        let name = account_name(row.id);
        micro_cash.insert(name, row.cash.micro_units());
        cash.insert(name, row.cash.micro_units() / 1_000_000);
    }
    let recurring = e.recurring.as_ref().expect("the world is recurring");
    let mut planned = [0; 5];
    for row in &recurring.production {
        planned[site_index(row.site_id)] = row.planned_batches;
    }
    for row in &recurring.attendance {
        if row.site_id == site(SHOP) {
            planned[SHOP] = row.planned_hours;
        }
    }
    let mut hours_planned = [0; 5];
    let mut hours_attended = [0; 5];
    let mut hours_used = [0; 5];
    for row in &closed.labor_use {
        let i = site_index(row.site_id);
        hours_planned[i] = row.planned_hours;
        hours_attended[i] = row.funded_hours + row.non_wage_hours;
        hours_used[i] = row.used_hours;
    }
    let mut output = [0; 5];
    for row in &closed.production {
        let i = site_index(row.site_id);
        let per_batch = catalog
            .process_outputs
            .iter()
            .find(|o| o.process_id == row.process_id)
            .expect("a process of the catalog")
            .quantity_per_batch;
        output[i] = row.produced_batches * per_batch;
    }
    let mut sales = [0; 5];
    for row in &closed.local_transfers {
        sales[site_index(row.supplier_site_id)] += row.quantity;
        output[site_index(row.buyer_site_id)] += row.quantity;
    }
    for row in &closed.local_fulfillments {
        sales[site_index(row.retailer_site_id)] += row.quantity;
    }
    for row in &closed.service_markets {
        sales[site_index(row.site_id)] += row.performed_quantity;
    }
    let mut stock = [0; 5];
    for row in &state.inventory {
        stock[site_index(row.site_id)] += row.quantity;
    }
    let mut price_cents = [0; 5];
    for row in &recurring.offers {
        price_cents[site_index(row.site_id)] = row.unit_price.micro_units() / 10_000;
    }
    let mut required = [0; 3];
    let mut bought = [0; 3];
    let mut consumed = [0; 3];
    let mut unmet = [0; 3];
    let mut unmet_by_account = BTreeMap::new();
    for row in &closed.household_demand {
        bought[good_index(row.good_id)] += row.fulfilled_quantity;
    }
    for row in &closed.household_consumption {
        let g = good_index(row.good_id);
        required[g] += row.required_quantity;
        consumed[g] += row.consumed_quantity;
        unmet[g] += row.unmet_quantity;
        unmet_by_account
            .entry(account_name(AccountId::Household(row.principal_id)))
            .or_insert([0; 3])[g] += row.unmet_quantity;
    }
    for row in &closed.household_services {
        let g = good_index(row.good_id);
        required[g] += row.required_quantity;
        bought[g] += row.performed_quantity;
        consumed[g] += row.satisfied_quantity;
        unmet[g] += row.unmet_quantity;
        unmet_by_account
            .entry(account_name(AccountId::Household(row.principal_id)))
            .or_insert([0; 3])[g] += row.unmet_quantity;
    }
    let mut cleared_cents = [0; 5];
    for row in &closed.market_clearings {
        let i = site_index(row.site_id);
        cleared_cents[i] = cleared_cents[i].max(row.clearing_price.micro_units() / 10_000);
    }
    let (want_bought, tier_values, standards) = tier_measures(closed);
    let mut program_due = BTreeMap::new();
    let mut program_paid = BTreeMap::new();
    let mut covered = BTreeMap::new();
    for row in &closed.public_programs {
        let name = account_name(AccountId::Household(row.recipient));
        let key = (row.program.as_str().to_owned(), name);
        program_due.insert(key.clone(), row.due.micro_units());
        program_paid.insert(key, row.paid.micro_units());
        *covered.entry(name).or_insert(0) += row.covered_persons;
    }
    Snapshot {
        program_due,
        program_paid,
        covered,
        period: state.period - 1,
        cleared_cents: first4(cleared_cents),
        want_bought,
        tier_values,
        standards,
        cash,
        micro_cash,
        planned: first4(planned),
        asked: first4(asked),
        hours_planned: first4(hours_planned),
        hours_attended: first4(hours_attended),
        hours_used: first4(hours_used),
        employed: first4(employed),
        output: first4(output),
        stock: first4(stock),
        price_cents: first4(price_cents),
        sales: first4(sales),
        required,
        bought,
        consumed,
        unmet,
        unmet_by_account,
        public_receipts: closed
            .taxes
            .iter()
            .map(|r| r.collected.micro_units())
            .sum::<i128>()
            / 1_000_000,
        public_payments: (closed
            .public_budgets
            .iter()
            .map(|r| r.paid.micro_units())
            .chain(closed.public_programs.iter().map(|r| r.paid.micro_units()))
            .sum::<i128>())
            / 1_000_000,
        total_money: e
            .book
            .total_cash_and_reserves()
            .expect("the book totals")
            .micro_units(),
    }
}

/// The opening as a snapshot of period zero, for the comparisons of the quiet run.
pub(crate) fn opening_cash(world: &World) -> BTreeMap<&'static str, i128> {
    let (_, state) = world.build();
    economy(&state)
        .book
        .snapshot()
        .accounts
        .into_iter()
        .map(|row| (account_name(row.id), row.cash.micro_units() / 1_000_000))
        .collect()
}

/// Run a world for `world.periods` periods: close, staff from the engine's own requests, finish.
pub(crate) fn run(world: &World) -> Vec<Snapshot> {
    run_observed(world, &mut |_, _| {})
}

/// `run`, showing each finished period's transition to `observe`.
pub(crate) fn run_observed(
    world: &World,
    observe: &mut dyn FnMut(u64, &MaterialCircuitTransition),
) -> Vec<Snapshot> {
    run_staffed(world, None, observe)
}

/// A run in which staffing is done by hand: `employed(p)` is each site's persons after period `p`.
/// It tests the programs, not the staffing rule.
pub(crate) fn run_driven(world: &World, employed: impl Fn(u64) -> [u64; 4]) -> Vec<Snapshot> {
    run_staffed(world, Some(&employed), &mut |_, _| {})
}

/// `run_driven` for a world of any number of sites: `employed(p)` holds one count for each.
pub(crate) fn run_driven_sites(world: &World, employed: impl Fn(u64) -> Vec<u64>) -> Vec<Snapshot> {
    run_staffed_sites(world, Some(&employed), &mut |_, _| {})
}

/// The one member of a site's pool, as the engine's staffing sees it.
fn member_state(world: &World, site_index: usize, employed: u64) -> StaffingMemberState {
    let force = world.workers_of(site_index);
    let binding = StaffingMemberBinding::from_living_force(
        member(site_index),
        world.staff_of(site_index),
        place(),
        force,
    );
    StaffingMemberState::try_new(binding, employed, force - employed)
        .expect("the member's persons are the pool's")
}

/// What the engine's staffing decided for the next period.
pub(crate) struct Staffed {
    pub labor: Vec<LaborCapacityRow>,
    pub receipts: Vec<StaffingMemberReceipt>,
    pub employed: Vec<u64>,
}
impl Staffed {
    /// One member row for each site's labor row.
    pub(crate) fn member_labor(&self) -> Vec<MemberLaborCapacityRow> {
        self.labor
            .iter()
            .map(|row| MemberLaborCapacityRow {
                member_id: member(site_index(row.site_id)),
                period: row.period,
                available_hours: row.available,
            })
            .collect()
    }
}

fn labor_row(world: &World, closed_period: u64, i: usize, employed: u64) -> LaborCapacityRow {
    LaborCapacityRow {
        site_id: site(i),
        unit_id: self::hours(),
        period: closed_period + 1,
        available: employed * world.hours_per_person,
    }
}

/// Staffing by hand: each site's persons after the period are given.
pub(crate) fn staff_by_hand(
    world: &World,
    period: u64,
    before: [u64; 4],
    after: [u64; 4],
) -> Staffed {
    staff_by_hand_sites(world, period, &before, &after)
}

/// `staff_by_hand` for a world of any number of sites.
pub(crate) fn staff_by_hand_sites(
    world: &World,
    period: u64,
    before: &[u64],
    after: &[u64],
) -> Staffed {
    let mut labor = Vec::new();
    let mut receipts = Vec::new();
    for i in 0..world.site_count() {
        labor.push(labor_row(world, period, i, after[i]));
        let force = world.workers_of(i);
        let (hires, separations) = (
            after[i].saturating_sub(before[i]),
            before[i].saturating_sub(after[i]),
        );
        let receipt = StaffingMemberReceipt {
            period,
            pool_id: StaffingPoolId::from_bytes(site(i).as_bytes()),
            site_id: site(i),
            unit_id: self::hours(),
            member: member_state(world, i, before[i]).binding().clone(),
            hours_per_person: world.hours_per_person,
            opening_employed: before[i],
            opening_reserve: force - before[i],
            hires,
            separations,
            closing_employed: after[i],
            closing_reserve: force - after[i],
            next_opening_hours: after[i] * world.hours_per_person,
        };
        receipt
            .validate()
            .expect("the hand staffing conserves persons");
        receipts.push(receipt);
    }
    Staffed {
        labor,
        receipts,
        employed: after.to_vec(),
    }
}

pub(crate) fn run_staffed(
    world: &World,
    by_hand: Option<&dyn Fn(u64) -> [u64; 4]>,
    observe: &mut dyn FnMut(u64, &MaterialCircuitTransition),
) -> Vec<Snapshot> {
    let widened = by_hand.map(|employed| move |period: u64| employed(period).to_vec());
    run_staffed_sites(
        world,
        widened
            .as_ref()
            .map(|employed| employed as &dyn Fn(u64) -> Vec<u64>),
        observe,
    )
}

/// The slots of a row of five that a world of four sites does not fill stay 0.
fn five(counts: &[u64]) -> [u64; 5] {
    let mut row = [0; 5];
    row[..counts.len()].copy_from_slice(counts);
    row
}

pub(crate) fn run_staffed_sites(
    world: &World,
    by_hand: Option<&dyn Fn(u64) -> Vec<u64>>,
    observe: &mut dyn FnMut(u64, &MaterialCircuitTransition),
) -> Vec<Snapshot> {
    let (catalog, mut state) = world.build();
    let (bindings, mut staffing) = world.staffing();
    let opening_money = economy(&state)
        .book
        .total_cash_and_reserves()
        .expect("the book totals")
        .micro_units();
    let mut rows = Vec::new();
    let mut before: Vec<u64> = (0..world.site_count())
        .map(|i| world.workers_of(i))
        .collect();
    for period in 1..=world.periods {
        let closed = babylon_material_circuit::close_material_period(&catalog, &state)
            .unwrap_or_else(|e| panic!("period {period} closes: {e:?}"));
        let requests = closed
            .staffing_requests(&catalog, &bindings)
            .unwrap_or_else(|e| panic!("period {period} asks for staff: {e:?}"));
        let mut asked = [0; 5];
        for request in &requests {
            asked[site_index(request.site_id())] += request.hours();
        }
        let staffed = if let Some(employed) = by_hand {
            staff_by_hand_sites(world, period, &before, &employed(period))
        } else {
            let staffed = babylon_material_circuit::advance_staffing(&staffing, &requests)
                .unwrap_or_else(|e| panic!("period {period} staffs: {e:?}"));
            let mut employed = vec![0; world.site_count()];
            let mut receipts = Vec::new();
            for receipt in staffed.receipts() {
                let i = site_index(receipt.binding().site_id());
                employed[i] = receipt.closing_employed();
                let members = [member_state(world, i, receipt.opening_employed())];
                receipts.extend(
                    babylon_material_circuit::distribute_staffing_members(receipt, &members)
                        .unwrap_or_else(|e| panic!("period {period} has members: {e:?}")),
                );
            }
            let labor = staffed.next_labor().to_vec();
            staffing = staffed.into_state();
            Staffed {
                labor,
                receipts,
                employed,
            }
        };
        let members = staffed.member_labor();
        let closed = closed
            .finish_with_staffing(&catalog, staffed.labor, members, &staffed.receipts)
            .unwrap_or_else(|e| panic!("period {period} finishes: {e:?}"));
        observe(period, &closed);
        before.clone_from(&staffed.employed);
        let row = snapshot(&catalog, &closed, asked, five(&staffed.employed));
        assert_eq!(
            row.total_money, opening_money,
            "period {period}: money is conserved"
        );
        rows.push(row);
        state = closed.state;
    }
    rows
}

/// Every period's measures equal the first period's, and the first period's cash is the opening's.
pub(crate) fn assert_still(world: &World) -> Snapshot {
    assert_still_rows(world, &run(world))
}

/// `assert_still` over rows the caller already produced from `world`.
pub(crate) fn assert_still_rows(world: &World, rows: &[Snapshot]) -> Snapshot {
    assert_eq!(
        rows.len(),
        usize::try_from(world.periods).expect("few periods")
    );
    let first = rows[0].clone();
    assert_eq!(
        first.cash,
        opening_cash(world),
        "period 1 closes with the opening cash"
    );
    for row in rows {
        let mut same = row.clone();
        same.period = first.period;
        assert_eq!(same, first, "period {} moved", row.period);
    }
    assert_eq!(first.planned, [120, 4, 40, 40]);
    assert_eq!(first.hours_attended, [120, 40, 40, 40]);
    assert_eq!(first.output, [120, 40, 40, 40]);
    assert_eq!(first.stock, [0, 40, 0, 40]);
    assert_eq!(first.price_cents, [1_200, 2_500, 3_000, 3_800]);
    assert_eq!(first.sales, [120, 40, 40, 40]);
    for good in [FOOD, POWER, CARE] {
        assert_eq!(first.required[good], 40);
        assert_eq!(first.consumed[good], 40);
        assert_eq!(first.unmet[good], 0);
    }
    first
}

/// One table line per shown period, for the record. Printed only by the ignored dump test.
pub(crate) fn describe(name: &str, rows: &[Snapshot]) -> String {
    use std::fmt::Write;
    let mut text = format!("== {name}\n");
    for row in rows {
        let _ = writeln!(
            text,
            "p{:>2} cash {:?} | planned {:?} asked {:?} hp {:?} att {:?} used {:?} emp {:?} | out {:?} stock {:?} price {:?} sales {:?} | req {:?} bought {:?} cons {:?} unmet {:?} {:?} | pub {} {} | cleared {:?} | wants {:?} tiers {:?} standards {:?}",
            row.period,
            row.cash,
            row.planned,
            row.asked,
            row.hours_planned,
            row.hours_attended,
            row.hours_used,
            row.employed,
            row.output,
            row.stock,
            row.price_cents,
            row.sales,
            row.required,
            row.bought,
            row.consumed,
            row.unmet,
            row.unmet_by_account,
            row.public_receipts,
            row.public_payments,
            row.cleared_cents,
            row.want_bought,
            row.tier_values,
            row.standards,
        );
        if !row.program_due.is_empty() {
            let _ = writeln!(
                text,
                "    programs due {:?} paid {:?} covered {:?}",
                row.program_due, row.program_paid, row.covered
            );
        }
    }
    text
}

pub(crate) fn good_of(index: usize) -> GoodId {
    good(index)
}
pub(crate) fn site_name(id: SiteId) -> usize {
    site_index(id)
}
