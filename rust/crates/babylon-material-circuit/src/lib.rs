//! Exact conserved production, inventory, order, and realization transitions.
//!
//! One transition closes one four-week period. Period ordinals advance by one;
//! explicit finite schedules or installed capacity supply each interval; staffing owns labor.
//! Inventories, people, order principals and per-batch recipes retain their units.

mod accounts;
mod adjustment;
pub use adjustment::{
    gone_without, workplace_rates, AdjustmentReceipt, AdjustmentRule, AdvanceReturnReceipt,
    DeliveryPaymentReceipt, GoneWithout, GoodsOfferReceipt, HiringBoundReceipt, HiringLimit,
    JailReceipt, OwnerSpareReceipt, PayStepCause, PayStepReceipt, PlaceMoveReceipt, RestartReceipt,
    RestartTest, RestingPriceReceipt, RestingPriceToCostReceipt, RestockSizingReceipt, StopHold,
    StopReceipt, WentWithoutReceipt, WorkplaceStanding, WorkplaceStandingRow, PAY_STEP_BPS,
    RESTART_QUIET_PERIODS,
};
mod agency_attendance;
pub use agency_attendance::{
    agency_shift_id, AgencyAttendanceInput, AgencyAttendanceOutcome,
    AgencyObservationFundingReceipt, CityPdAttendance, MAX_AGENCY_ATTENDANCE_PER_PERIOD,
};
mod aid;
pub use aid::*;
mod collection;
mod collection_funding;
pub use collection::{
    collection_contribution_id, CollectionOutcome, CollectionReceipt, CollectionResolveInput,
};
mod capacity;
mod catalog;
mod clearing;
mod custom;
pub use custom::reach::seller_reach;
mod equipment;
mod financial;
mod household_lifecycle;
mod household_time;
pub use household_lifecycle::{
    jail_rows, reconcile_resident_workforce, HouseholdLifecycleBook, HouseholdLifecyclePosition,
    HouseholdLifecycleRates, HouseholdLifecycleReceipt, JailedHousehold, ResidentAges,
    ResidentWorkforceAttrition, Workforce, WorkforceAccount, WorkforceShare,
};
mod housing;
pub use housing::{
    apportion_homes, HomeLoanTerms, HomeLoans, HomeOwners, HomeStake, HomesAfterTerms, HomesBook,
    HomesDoor, HomesDoorAt, HomesGroup, HomesLandlord, HomesTenancy, HomesTerms, HomesWaiting,
    HousingPayment, HousingPaymentKind, LandlordDecided, StrikeEnd, LATE_STEPS, REDEEM_STEPS,
    SAVE_STEPS, SPREAD_AT, WAIT_STEPS,
};
mod inventory;
mod maintenance;
mod model;
mod orders;
mod pay_fight;
pub use pay_fight::{
    employer_gives_way, forecast as forecast_strike, household_stops, national_pay_step,
    organizable_workplace, organizable_workplaces, sold_from_stock, struck_period_cost,
    wage_paying_workplaces, waged_part_of_cost, waged_workplaces, weigh as weigh_pay_fight,
    year_of_ask, Ask, AskForecast, DeciderForecast, Employer, Employers, ForecastReading, GaveWay,
    GoesWithout, HouseholdDecision, HouseholdWeighing, MemberDues, MemberShare, PayFightAsked,
    PayFightBook, PayFightError, PayFightReading, PayFightWeighings, PeriodForecast, Refused,
    SiteForecast, StockCover, Stoppage, StrikeCall, StrikeFund, Weighed, WorkplaceRow,
    MEMBER_DUES_BPS, NATIONAL_PAY_STEP_BPS, PAY_FIGHT_BOOK_DOMAIN, STOPPAGE_SHARE_BPS,
    YEAR_PERIODS,
};
pub mod ground;
mod payments;
mod production;
mod recurring;
mod services;
mod share_market;
pub use share_market::{
    index_members, index_points, line_plants, moved_by, price_over_plants, LinePlant,
    PlantHeldAbroad, PlantsAbroad, ShareLine, ShareLineId, ShareMarket, ShareMarketTerms,
    ShareMove, ShareMoveCause, ShareMoveParts, YearlyPace, INDEX_AT_OPENING, MARKET_YEAR_PERIODS,
};
mod staffing;
mod street;
pub use street::{Book as StreetBook, Group as StreetGroup, Terms as StreetTerms};
pub mod technique;
pub use ground::{ProcessGround, MAX_HOURS_FACTOR_PPB};
mod tiers;
mod transition;
mod valuation;
mod wire;

pub use accounts::{
    AccountId, CashAccount, CashTransferPurpose, CompanyId, FundedShift, MonetaryBook,
    MonetaryBookSnapshot, MonetaryError, MoneyLocation, MoneyPosting, MoneyTransferPurpose,
    MoneyTransferReceipt, OrganizationAccountId, PublicAccountId, PurchaseEscrow,
    PurchaseMovementReceipt, ShiftId, ShiftState, WageAccrualReceipt,
};
pub use catalog::{MaterialCatalog, MaterialCatalogDefinition};
pub use clearing::{
    clear_ladder_market, clear_market, BidRung, LadderBid, LadderOutcome, MarketBid,
    MarketClearingPolicy, MarketClearingReceipt, MarketMoment, MarketOutcome,
    MERCHANTS_PLAN_ROOM_PPM,
};
pub use equipment::{
    equipment_advance_order_id, equipment_advance_return_order_id, equipment_installation_id,
    equipment_purchase_order_id, equipment_site_installation_id, order_equipment_at_opening,
    EquipmentAssetId, EquipmentBinding, EquipmentCarryingValue, EquipmentCohortId,
    EquipmentDefinition, EquipmentDefinitionId, EquipmentPosition, EquipmentWearReceipt,
    GrowthTerms, InstallationDecisionReceipt, InstallationId, InstallationInput,
    InstallationPolicy, InstallationReceipt, InstallationTarget, InstalledEquipmentCohort,
    InvestmentPolicy, InvestmentReceipt, MachineSize, MoneyUse, MoneyUseReceipt,
    PendingInstallation, ProductiveEquipment, RollingProcessSupply, Room, SiteTurns, YearOfPlans,
    EQUIPMENT_ADVANCE_PARTS, MAX_SITE_TURNS, TURNS_OF_A_YEAR,
};
mod portfolio;
pub use financial::{
    debt_bound, debt_room, is_budget_period, lending_floor, next_budget_period, office_costs,
    validate_company_distributions, validate_distribution_receipts, Bill, BillEvent, BillReceipt,
    CapitalContributionOrder, CapitalContributionReceipt, CompanyDistributionReceipt,
    CompanyPayoutPolicy, ContributionId, DebtBook, DebtClaim, DebtMemory, DebtOrder, DebtPeriod,
    DistributionPolicy, DistributionReceipt, FinancialInstitutions, FoodAidClaim, GrantOpening,
    GrantOrigin, GrantPopulation, InstitutionLocation, LayoffRecord, OfficeCost, OwnershipClaim,
    PreferenceClaim, PreferenceTaking, PublicAllocation, PublicBudget, PublicBudgetReceipt,
    PublicDebtBorrower, PublicDebtEvent, PublicDebtReceipt, PublicDebtTerms, PublicProgram,
    PublicProgramKey, PublicProgramReceipt, PublicProgramTerms, PublicSpendingRule,
    PublicTransferTreatment, SetAsideClaim, TaxBasis, TaxPolicy, TaxReceipt, DEBT_YEAR_PERIODS,
    MAX_LAYOFF_HALF_PERIODS, MAX_LAYOFF_PERIODS, MAX_PROGRAM_SHARE_BPS,
};
pub use household_time::{
    consume_household_contributions, HouseholdContributionReceipt, HouseholdContributionUse,
    HouseholdTimeAccounting, HouseholdTimeBasis, HouseholdTimeBook, HouseholdTimeCommitment,
    HouseholdTimePolicy, HouseholdTimeReceipt, HouseholdUnmetTimeBurden,
};
pub use model::*;
pub use orders::{
    common_harvests_of, off_the_job_of, period_orders_digest, wages_net_of_tax, AboveRollsCause,
    AboveRollsOrder, AboveRollsReceipt, CommonHarvestOrder, CommonHarvestReceipt, FloorHeld,
    FloorOrder, FloorReceipt, FundPaymentOrder, FundPaymentReceipt, OffTheJobOrder,
    OffTheJobReceipt, OrderKind, OrderReceipt, OrderedCloseError, OrganizationPaymentOrder,
    OrganizationPaymentReceipt, PeriodOrderError, PeriodOrders, RateOrder, RateReceipt,
    ShareDuesOrder, StaffingOrder, StaffingOrderKind, StaffingOrderReceipt, WageShareOrder,
    WageShareReceipt, WithheldHoursOrder, WithheldOrder, WithheldReceipt,
};
pub use payments::{
    admit_material_purchase, member_shift_id, CircuitAccounting, EmploymentTerms,
    LaborCompensation, LaborUseReceipt, MaterialPurchase, MemberLaborUseReceipt, MonetaryCircuit,
    MAX_MONEY_TRANSFERS_PER_PERIOD,
};
pub use portfolio::{
    CompanyPortfolioEvidence, CompanyPortfolioPolicy, CompanyPortfolioRegister,
    CompanyPortfolioSelection, CompanyProcessEvidence, CompanyProcessPlan,
    COMPANY_PORTFOLIO_DOMAIN,
};
pub use recurring::*;
pub use services::{
    recurring_service_order_id, recurring_service_rematch_order_id,
    recurring_service_topup_order_id, CommodityDefinition, CommodityKind, HouseholdServiceReceipt,
    ServiceConnection, ServiceInputPolicy, ServiceMarketReceipt, ServiceOrder,
    ServiceOutputReceipt, ServicePerformanceReceipt, ServicePriceDecision, ServiceStage,
    MAX_SERVICE_RECEIPTS_PER_PERIOD,
};
pub use staffing::{
    advance_staffing, capped_shares, distribute_staffing_members, ChancesByHousehold,
    HouseholdChances, MemberLaborCapacityRow, PlaceStaffing, PlaceStaffingError, PoolMembers,
    StaffingError, StaffingMemberBinding, StaffingMemberId, StaffingMemberReceipt,
    StaffingMemberState, StaffingPlace, StaffingPolicy, StaffingPoolBinding, StaffingPoolId,
    StaffingPoolState, StaffingReceipt, StaffingState, StaffingTransition, StaffingWorkRequest,
    StaffingWorkSource, MAX_STAFFING_MEMBERS, ORDINARY_CHANCE,
};
pub use technique::{
    IndustryFrontier, MechanizationIndustry, MechanizationRange, ProcessTechnique,
};
pub use valuation::{
    AccountClaim, AccountClaimKind, CapitalAccount, CompanyBasisAsset, CompanyBasisMovement,
    CompanySale, EquityCarryingValue, FreightCarryingValue, HistoricalCostBook,
    HistoricalCostSnapshot, IncomeReceipt, IncomeStatement, StockCarryingValue,
    MAX_CARRYING_STOCKS, MAX_COMPANY_BASIS_MOVEMENTS,
};

pub use tiers::{
    household_standard, household_want_order_id, recurring_household_seller_want_order_id,
    recurring_household_want_order_id, recurring_service_want_order_id, HouseholdStandard,
    HouseholdTierReceipt, HouseholdWantReceipt,
};
pub use transition::{
    advance_material_circuit, advance_material_circuit_with_aid, close_material_period,
    close_material_period_with_aid, close_material_period_with_inputs,
    close_material_period_with_ordered_inputs, close_material_period_with_orders,
    close_material_period_with_portfolios, close_material_period_with_standing,
    close_material_period_with_support, ClosedMaterialPeriod, PeriodCloseInputs,
};
pub use wire::{
    admit_in_place, admit_material_circuit_state, decode_material_circuit_state,
    decode_material_circuit_state_for_encoding, encode_admitted_circuit_state,
    encode_material_circuit_state, material_circuit_state_digest, sort_circuit_state,
    DecodedMaterialCircuitState, MATERIAL_CIRCUIT_BILLS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_FIRST_DEBT_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_BILLS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_BILLS_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_LIFECYCLE_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_PUBLIC_PROGRAMS_TECHNIQUES_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_ROOMS_STATE_SCHEMA_VERSIONS,
    MATERIAL_CIRCUIT_SHARE_MARKET_STATE_SCHEMA_VERSIONS,
    MATERIAL_CIRCUIT_SIZES_STATE_SCHEMA_VERSIONS, MATERIAL_CIRCUIT_SOURCE_SHA256,
    MATERIAL_CIRCUIT_STATE_DOMAIN_BYTES, MATERIAL_CIRCUIT_STATE_SCHEMA_VERSION,
    MATERIAL_CIRCUIT_TECHNIQUES_STATE_SCHEMA_VERSION, MATERIAL_CIRCUIT_YEARS_STATE_SCHEMA_VERSIONS,
};
