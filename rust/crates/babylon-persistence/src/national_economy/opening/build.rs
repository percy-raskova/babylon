//! Leaf implementation for the parent module; public paths stay on the parent.
use super::technique::{self, PeripheryHours};
use crate::national_economy::grain::FinancialDomainId;
use crate::national_economy::grain::NationalGenerationWitness;
use crate::national_economy::grain::NationalGrainError;
use crate::national_economy::grain::OpeningProductiveEndowment;
use babylon_material_circuit::AccountId;

use super::fund::Indices;
use super::{
    actors, aid, claimant, external, financial, fund, household_time, markets, routes, templates,
};

use super::super::{GameCommodity, NationalGamePolicy};
use crate::national_economy::companies::{
    self, CompanyCapture, CompanyCaptureError, CompanyFinances, TreasuryError,
};

use crate::economic_catalog::{
    CatalogAccounting, CatalogCapacity, CatalogLogistics, CatalogOpeningOrders, CatalogPolicies,
    EconomicOpening, EconomicSiteSeed,
};
use crate::national_ages::NationalAgeReference;
use crate::national_cohorts::NationalCohortReference;
use crate::national_commuting::NationalCommutingReference;
use crate::national_counties::NationalCountyReference;
use crate::national_economy::homes::HomesOpening;
use crate::national_economy::nations::{self, NationsOpening};
use crate::national_economy::street::{self, StreetOpening};
use crate::national_household_allocation::{HouseholdAllocationError, HouseholdBudgetKey};
use crate::national_households::NationalHouseholdReference;
use crate::national_resident_allocation::AllocationError;
use crate::national_resident_workforce::NationalResidentWorkforceReference;
use crate::national_trade_pay::NationalTradePayReference;
use crate::national_transport::NationalTransportReference;
use crate::world_reference::WorldReference;

use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::{EconomicFunction, QcewOwnership, TradeSet};
use babylon_kernel::economic_location::EconomicLocation;

use babylon_material_circuit::{
    FinancialInstitutions, GoodId, LogisticsNodeId, ProcessId, ReplenishmentPolicy,
    RollingProcessSupply, SellerOffer, SiteId, UnitId,
};

use crate::national_household_allocation;
use crate::national_household_allocation::NationalHouseholdAllocation;
use crate::national_household_refinement::{
    ConsolidationError, HouseholdRefinementError, NationalDetailPartition,
};
use crate::national_household_time_allocation;
use crate::national_household_time_allocation::HouseholdTimeAllocationError;
use crate::national_household_time_allocation::NationalHouseholdTimeAllocation;
use crate::national_resident_allocation;
use crate::national_resident_allocation::{AssignedResidentWorkplace, ResidentWorkplaceAllocation};
use aid::NationalAidCapture;
use babylon_material_circuit::EquipmentPosition;
use babylon_material_circuit::FinalDemandPrincipalId;
use babylon_material_circuit::HouseholdTimeAccounting;
use babylon_material_circuit::MaterialCircuitError;
use claimant::NationalSupportClaimant;
use std::collections::BTreeMap;
use std::fmt::Formatter;

/// Specific opening refusals; no source absence becomes an invented observation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NationalOpeningError {
    SourceScope,
    Companies(CompanyCaptureError),
    Treasury(TreasuryError),
    Grain(NationalGrainError),
    MissingObservation,
    Policy,
    Identity,
    Route,
    Bounds,
    Arithmetic,
    /// A private product opens under its cost at the nation's average wage (O5, schema 8).
    UnderCost(EconomicFunction),
    /// A workplace's own opening price is not above zero (O5, schema 8).
    Price(EconomicFunction),
    Workforce(AllocationError),
    /// A household the side file's cash table gives no row (the household's own name).
    MissingCash(String),
    /// A row of the side file's cash table that names no household (its name).
    UnknownCashHousehold(String),
    /// A place's budget holds less than the support its side file says it paid before the game opens.
    SupportOverBudget(String),
    /// A household named twice in the side file's cash table (its name).
    CashTwice(String),
    Households(HouseholdAllocationError),
    HouseholdTime(HouseholdTimeAllocationError),
    HouseholdRefinement(HouseholdRefinementError),
    Detail(ConsolidationError),
    TimeAccount(MaterialCircuitError),
}

impl std::fmt::Display for NationalOpeningError {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "national economic opening refused: {self:?}")
    }
}

impl std::error::Error for NationalOpeningError {}

pub(in crate::national_economy) type Result<T> = std::result::Result<T, NationalOpeningError>;

/// Initialization-only facts. Durable people and plans belong to graph/material state.
#[derive(Clone, Debug)]
pub(in crate::national_economy) struct ActorContext {
    pub(in crate::national_economy) site_id: SiteId,
    pub(in crate::national_economy) function: EconomicFunction,
    pub(in crate::national_economy) source_ownership: Option<QcewOwnership>,
    pub(in crate::national_economy) location: EconomicLocation,
    pub(in crate::national_economy) employed: u64,
    pub(in crate::national_economy) employee_persons: u64,
    pub(in crate::national_economy) force: u64,
    pub(in crate::national_economy) wage: Currency,
    pub(in crate::national_economy) price_scale_bps: u16,
    pub(in crate::national_economy) planned_batches: u64,
    pub(in crate::national_economy) process_id: Option<ProcessId>,
}

pub(in crate::national_economy) struct Builder<'a> {
    pub(in crate::national_economy) policy: &'a NationalGamePolicy,
    /// The pay table: `Some` exactly under `GameWages::Observed`.
    pub(in crate::national_economy) pay: Option<&'a NationalTradePayReference>,
    /// The wage of each domestic site under `GameWages::Observed`; empty under `Single`.
    pub(in crate::national_economy) workplace_wages: BTreeMap<SiteId, Currency>,
    pub(in crate::national_economy) endowments: BTreeMap<SiteId, OpeningProductiveEndowment>,
    pub(in crate::national_economy) financial_domains: BTreeMap<AccountId, FinancialDomainId>,
    pub(in crate::national_economy) aid: NationalAidCapture,
    pub(in crate::national_economy) support_claimant: Option<NationalSupportClaimant>,
    pub(in crate::national_economy) eligible_overrides: BTreeMap<FinalDemandPrincipalId, u64>,
    pub(in crate::national_economy) household_keys:
        BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>,
    pub(in crate::national_economy) transport: &'a NationalTransportReference,
    pub(in crate::national_economy) labor_unit: UnitId,
    pub(in crate::national_economy) opening: EconomicOpening,
    pub(in crate::national_economy) actors: BTreeMap<SiteId, ActorContext>,
    pub(in crate::national_economy) sites: BTreeMap<SiteId, usize>,
    pub(in crate::national_economy) logistics_nodes: BTreeMap<EconomicLocation, LogisticsNodeId>,
    /// The luxury scale of each account the scenario names, found once, after the households exist.
    pub(in crate::national_economy) luxury_scales: BTreeMap<FinalDemandPrincipalId, u32>,
    /// The opening's national wage of each private trade with a recipe, set once under schema 8 (O5).
    pub(in crate::national_economy) national_wages: BTreeMap<EconomicFunction, Currency>,
    /// Each periphery region's hours a batch of each trade (PER-378); empty with the switch off.
    pub(in crate::national_economy) periphery_hours: PeripheryHours,
    /// The units a batch of each site the pace moved (the country's recipe elsewhere), set once under the table of
    /// day-one demand.
    pub(in crate::national_economy) paced_units: BTreeMap<SiteId, u64>,
    /// The pace of each place's shops, in parts of a million, set once under the table of day-one demand.
    pub(in crate::national_economy) shop_paces: BTreeMap<EconomicLocation, u64>,
    /// Indices of the final rows, built once when the fund's programs are worked out.
    pub(in crate::national_economy) fund_indices: Indices,
    offer_indices: BTreeMap<(SiteId, GoodId, UnitId), usize>,
    procurement_indices: BTreeMap<(SiteId, SiteId, GoodId, UnitId), usize>,
}

/// Designed policy joined to the exact source digest used by captured aid mandates.
#[derive(Clone, Copy)]
pub struct NationalOpeningPolicy<'a> {
    pub policy: &'a NationalGamePolicy,
    pub ages: Option<&'a NationalAgeReference>,
    /// The pay table: `Some` exactly when the policy's trades are the twelve.
    pub pay: Option<&'a NationalTradePayReference>,
    /// Who works where: read when the policy keeps commutes between regions.
    pub commuting: Option<&'a NationalCommutingReference>,
    pub source_hash: [u8; 32],
}

/// Initialize every captured county and bounded foreign/dependency counterpart.
/// Households and workplace members are cohorts, never individual decision agents.
/// # Errors
/// Refuses contradictory supplied captures, invalid policy, unavailable required
/// observations, missing physical routes and checked quantity/currency overflow.
pub fn build_national_opening(
    counties: &NationalCountyReference,
    cohorts: &NationalCohortReference,
    residents: &NationalResidentWorkforceReference,
    household_margins: &NationalHouseholdReference,
    world: &WorldReference,
    transport: &NationalTransportReference,
    captured_policy: NationalOpeningPolicy<'_>,
) -> Result<NationalOpening> {
    let NationalOpeningPolicy {
        policy,
        source_hash: policy_source_hash,
        ages,
        pay,
        commuting,
    } = captured_policy;
    if u64::from(transport.period_days()) != policy.period_days
        || pay.is_some() != (policy.trades == TradeSet::Twelve)
    {
        return Err(NationalOpeningError::Policy);
    }
    let household_budgets = national_household_allocation::allocate_households(
        counties,
        household_margins,
        residents,
        policy.households.private_owner_households_bps,
        policy.households.next_forty_households_bps,
    )
    .map_err(NationalOpeningError::Households)?;
    let time_controls =
        national_household_time_allocation::allocate_household_time(counties, &household_budgets)
            .map_err(NationalOpeningError::HouseholdTime)?;
    let (leaf_roster, support_claimant) = claimant::refine(
        &household_budgets,
        &time_controls,
        policy.household_support_claimant,
        policy_source_hash,
    )?;
    let mut allocation = national_resident_allocation::allocate_home_county(
        counties,
        cohorts,
        residents,
        &household_budgets,
        &leaf_roster,
        policy,
        pay,
    )
    .map_err(NationalOpeningError::Workforce)?;
    let mut builder = Builder::new(policy, pay, transport, support_claimant)?;
    aid::prepare(
        &mut builder,
        &household_budgets,
        &time_controls,
        &mut allocation,
        policy_source_hash,
    )?;
    let mut opening = builder.finish(
        counties,
        world,
        allocation,
        &household_budgets,
        &time_controls,
        commuting,
    )?;
    match (&policy.household_lifecycle, ages) {
        (Some(terms), Some(reference)) => super::lifecycle::wire(
            &mut opening,
            reference,
            policy,
            terms,
            policy.retailer_buffer_periods,
        )?,
        (None, None) => {}
        _ => return Err(NationalOpeningError::SourceScope),
    }
    Ok(opening)
}

/// The companies that the policy gathers the workplaces into, where it writes any.
fn companies_of(
    policy: &NationalGamePolicy,
    workplaces: &[AssignedResidentWorkplace],
) -> Result<Option<CompanyCapture>> {
    policy
        .companies
        .map(|targets| {
            let base = companies::from_workplaces(policy.trades, workplaces, targets.employment)?;
            match targets.experiment {
                Some(population) => companies::partition(base, population),
                None => Ok(base),
            }
        })
        .transpose()
        .map_err(NationalOpeningError::Companies)
}

impl<'a> Builder<'a> {
    /// The county's homes, with their landlords' money taken out of their owners'.
    fn wire_homes(&mut self, companies: Option<&CompanyCapture>) -> Result<Option<HomesOpening>> {
        crate::national_economy::homes::wire(
            &mut self.opening,
            &self.household_keys,
            companies,
            self.policy.homes.as_ref(),
        )
    }

    /// Who of the county's people belongs to which nation.
    fn count_nations(&self, homes: Option<&HomesOpening>) -> Result<Option<NationsOpening>> {
        nations::count(
            &self.opening,
            &self.household_keys,
            self.policy.nations.as_ref(),
            homes,
        )
    }

    /// Each trade's hours and pay, for the value accounts the policy keeps.
    fn wire_trades(&mut self) {
        if let Some(accounts) = &self.policy.value_accounts {
            self.opening.policies.trades =
                accounts.trades(&self.opening, &self.policy.pay_by_trade);
        }
    }

    /// The county's street economy (ADR490).
    fn wire_street(&self) -> Result<Option<StreetOpening>> {
        let street = self.policy.street.as_ref();
        street
            .map(|street| street::wire(&self.opening, &self.household_keys, street))
            .transpose()
    }

    pub(super) fn finish(
        self,
        counties: &NationalCountyReference,
        world: &WorldReference,
        allocation: ResidentWorkplaceAllocation,
        household_budgets: &NationalHouseholdAllocation,
        time_controls: &NationalHouseholdTimeAllocation,
        commuting: Option<&NationalCommutingReference>,
    ) -> Result<NationalOpening> {
        let mut builder = self;
        let policy = builder.policy;
        let transport = builder.transport;
        let membership = crate::national_economy::grain::capture_membership(
            counties,
            transport,
            &allocation,
            household_budgets,
            &builder.aid,
            policy,
        )
        .map_err(NationalOpeningError::Grain)?;
        let roster = crate::national_economy::grain::coarsen_source_allocation(
            allocation,
            household_budgets,
            time_controls,
            &builder.aid,
            builder.support_claimant.as_ref(),
            policy,
            &membership,
            builder.pay,
            commuting,
        )
        .map_err(NationalOpeningError::Grain)?;
        let companies = companies_of(policy, &roster.workplaces.workplaces)?;
        builder.endowments = roster.workplace_endowments;
        builder.workplace_wages = roster.workplace_wages;
        builder.financial_domains = roster.financial_domains;
        actors::domestic(
            &mut builder,
            counties,
            &roster.workplaces,
            &roster.households,
        )?;
        claimant::household(&mut builder)?;
        aid::fund(&mut builder)?;
        external::world(&mut builder, world)?;
        super::cash::apply(&mut builder)?;
        markets::wire(&mut builder)?;
        // Under the switch, each trade's mechanization range (PER-388): after the markets, which set the national
        // wages, the prices and the machines it is derived from.
        super::mechanization::wire(&mut builder)?;
        actors::validate_people(&builder.opening)?;
        financial::wire(&mut builder)?;
        fund::wire(&mut builder)?;
        routes::finish(&mut builder)?;
        household_time::wire(&mut builder, time_controls)?;
        sort_principals(&mut builder);
        builder.wire_trades();
        wire_wants(&mut builder)?;
        builder
            .opening
            .policies
            .aid_mandates
            .clone_from(&builder.aid.mandates);
        let finances = companies
            .as_ref()
            .zip(policy.companies)
            .map(|(roster, terms)| {
                // Growth out of surplus takes the place of the companies' ranking (ADR463, ADR421 C8): one rule decides.
                builder.opening.policies.company_portfolios =
                    policy.growth.is_none().then_some(terms.portfolio);
                companies::fund(
                    &mut builder.opening,
                    roster,
                    terms.treasury_bps,
                    policy.financial.private_distribution_bps,
                )
            })
            .transpose()
            .map_err(NationalOpeningError::Treasury)?;
        // The landlords' money comes out of their owners' (ADR430), before the detail counts the households' cash.
        let homes = builder.wire_homes(companies.as_ref())?;
        let nations = builder.count_nations(homes.as_ref())?;
        let street = builder.wire_street()?;
        // The background workplace rows report each site's cash after its opening transfer.
        let detail = super::detail::partition(&builder, &builder.aid)?;
        if policy.economy_adjustment {
            // After the people are validated and after the detail partition, which reads the wage terms of
            // its households: a seeker's term must not draw a workplace into the detail.
            super::seekers::wire(&mut builder.opening)?;
        }
        Ok(NationalOpening {
            finances,
            companies,
            homes,
            nations,
            street,
            opening: builder.opening,
            household_keys: builder.household_keys,
            workplace_wages: builder.workplace_wages,
            aid: builder.aid,
            support_claimant: builder.support_claimant,
            detail,
            representation: roster.representation,
        })
    }

    pub(in crate::national_economy) fn domain(
        &self,
        account: AccountId,
        location: EconomicLocation,
    ) -> Result<FinancialDomainId> {
        if let Some(domain) = self.financial_domains.get(&account) {
            return Ok(*domain);
        }
        match location {
            EconomicLocation::County(_) => Err(NationalOpeningError::Grain(
                NationalGrainError::MissingFinancialDomain(account),
            )),
            EconomicLocation::Foreign(_) | EconomicLocation::Dependency(_) => {
                Ok(FinancialDomainId::detailed(location))
            }
        }
    }
    pub(super) fn new(
        policy: &'a NationalGamePolicy,
        pay: Option<&'a NationalTradePayReference>,
        transport: &'a NationalTransportReference,
        support_claimant: Option<NationalSupportClaimant>,
    ) -> Result<Self> {
        let labor_unit = UnitId::from_bytes(babylon_kernel::content_digest::sha256_of(
            b"NationalLaborHourV1\0",
        ));
        let periphery_hours = technique::calibrate(policy, pay)?;
        let (commodities, commodity_labels, recipes, household_templates) =
            templates::compile(policy, labor_unit, &periphery_hours)?;
        Ok(Self {
            policy,
            pay,
            periphery_hours,
            workplace_wages: BTreeMap::new(),
            endowments: BTreeMap::new(),
            financial_domains: BTreeMap::new(),
            aid: NationalAidCapture::default(),
            support_claimant,
            eligible_overrides: BTreeMap::new(),
            household_keys: BTreeMap::new(),
            transport,
            labor_unit,
            actors: BTreeMap::new(),
            sites: BTreeMap::new(),
            logistics_nodes: transport
                .nodes()
                .iter()
                .filter(|node| {
                    matches!(
                        node.kind(),
                        crate::national_transport::TransportNodeKind::County
                            | crate::national_transport::TransportNodeKind::Foreign
                            | crate::national_transport::TransportNodeKind::Dependency
                    )
                })
                .map(|node| (node.location(), actors::node_id(node.id())))
                .collect(),
            luxury_scales: BTreeMap::new(),
            national_wages: BTreeMap::new(),
            paced_units: BTreeMap::new(),
            shop_paces: BTreeMap::new(),
            fund_indices: Indices::default(),
            offer_indices: BTreeMap::new(),
            procurement_indices: BTreeMap::new(),
            opening: EconomicOpening {
                market_clearing: templates::market_clearing(policy)?,
                commodity_labels,
                commodities,
                recipes,
                household_templates,
                sites: vec![],
                households: vec![],
                staffing: vec![],
                employment: vec![],
                accounting: CatalogAccounting::Monetary,
                institutional_cash: vec![],
                institutions: FinancialInstitutions::empty(),
                equity: vec![],
                equipment: vec![],
                equipment_position: EquipmentPosition::default(),
                capacity: CatalogCapacity::Rolling(RollingProcessSupply::CapturedNameplate(vec![])),
                policies: CatalogPolicies {
                    company_portfolios: None,
                    company_payouts: vec![],
                    trades: vec![],
                    aid_mandates: Vec::new(),
                    household_time: HouseholdTimeAccounting::NotModeled,
                    household_time_policy: Vec::new(),
                    offers: vec![],
                    replenishment: vec![],
                    household_purchases: vec![],
                    service_inputs: vec![],
                    service_connections: vec![],
                },
                logistics: CatalogLogistics {
                    supplier_routes: vec![],
                    route_stages: vec![],
                    memberships: vec![],
                    shared_capacity: vec![],
                },
                orders: CatalogOpeningOrders {
                    principals: vec![],
                    goods: vec![],
                    final_demand: vec![],
                },
                maintenance: None,
            },
        })
    }
    pub(in crate::national_economy) fn commodity(&self, key: &str) -> Result<&GameCommodity> {
        self.policy
            .commodities
            .get(key)
            .ok_or(NationalOpeningError::Policy)
    }
    pub(in crate::national_economy) fn add_site(
        &mut self,
        context: ActorContext,
        site: EconomicSiteSeed,
    ) -> Result<()> {
        let id = context.site_id;
        if id != site.site_id || self.actors.contains_key(&id) {
            return Err(NationalOpeningError::Identity);
        }
        self.sites.insert(id, self.opening.sites.len());
        self.opening.sites.push(site);
        self.actors.insert(id, context);
        Ok(())
    }
    pub(in crate::national_economy) fn set_offer(&mut self, offer: SellerOffer) {
        let key = (offer.site_id, offer.good_id, offer.unit_id);
        if let Some(index) = self.offer_indices.get(&key) {
            self.opening.policies.offers[*index] = offer;
        } else {
            self.offer_indices
                .insert(key, self.opening.policies.offers.len());
            self.opening.policies.offers.push(offer);
        }
    }
    /// The opening price a seller posts for a good, while the offers are still being written (the indices are
    /// true until the offers are sorted without `settle_rows`).
    pub(in crate::national_economy) fn posted_price(
        &self,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
    ) -> Option<Currency> {
        let index = self.offer_indices.get(&(site, good, unit))?;
        self.opening
            .policies
            .offers
            .get(*index)
            .map(|offer| offer.unit_price)
    }
    /// The offer a seller posts for a good. Valid once the offers are sorted (`settle_rows`, or `markets::wire`
    /// at its end, after which no offer is written); the offer indices are not kept through a plain sort.
    pub(in crate::national_economy) fn offer(
        &self,
        site: SiteId,
        good: GoodId,
        unit: UnitId,
    ) -> Option<&SellerOffer> {
        let offers = &self.opening.policies.offers;
        offers
            .binary_search_by_key(&(site, good, unit), |o| (o.site_id, o.good_id, o.unit_id))
            .ok()
            .and_then(|index| offers.get(index))
    }
    /// Sorts the offers and the restocking rows into the order they are written in, and keeps their indices
    /// true to it, so that `offer` and a binary search of the rows read them and `set_offer` still writes.
    pub(in crate::national_economy) fn settle_rows(&mut self) {
        let policies = &mut self.opening.policies;
        policies
            .offers
            .sort_unstable_by_key(|r| (r.site_id, r.good_id, r.unit_id));
        policies
            .replenishment
            .sort_unstable_by_key(|r| (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id));
        self.offer_indices = policies
            .offers
            .iter()
            .enumerate()
            .map(|(index, r)| ((r.site_id, r.good_id, r.unit_id), index))
            .collect();
        self.procurement_indices = policies
            .replenishment
            .iter()
            .enumerate()
            .map(|(index, r)| {
                (
                    (r.buyer_site_id, r.supplier_site_id, r.good_id, r.unit_id),
                    index,
                )
            })
            .collect();
    }
    pub(in crate::national_economy) fn add_procurement(
        &mut self,
        row: ReplenishmentPolicy,
    ) -> Result<()> {
        let key = (
            row.buyer_site_id,
            row.supplier_site_id,
            row.good_id,
            row.unit_id,
        );
        if let Some(index) = self.procurement_indices.get(&key) {
            let existing = &mut self.opening.policies.replenishment[*index];
            if existing.cash_floor != row.cash_floor {
                return Err(NationalOpeningError::Policy);
            }
            existing.target_stock = existing
                .target_stock
                .checked_add(row.target_stock)
                .ok_or(NationalOpeningError::Arithmetic)?;
            existing.maximum_purchase = existing
                .maximum_purchase
                .checked_add(row.maximum_purchase)
                .ok_or(NationalOpeningError::Arithmetic)?;
        } else {
            self.procurement_indices
                .insert(key, self.opening.policies.replenishment.len());
            self.opening.policies.replenishment.push(row);
        }
        Ok(())
    }
    pub(in crate::national_economy) fn site_mut(
        &mut self,
        id: SiteId,
    ) -> Result<&mut EconomicSiteSeed> {
        let index = *self.sites.get(&id).ok_or(NationalOpeningError::Identity)?;
        self.opening
            .sites
            .get_mut(index)
            .ok_or(NationalOpeningError::Identity)
    }
}

pub(in crate::national_economy) fn quantity(a: u64, b: u64) -> Result<u64> {
    a.checked_mul(b).ok_or(NationalOpeningError::Arithmetic)
}

/// `quantity x bps / 10,000`, rounded up.
pub(in crate::national_economy) fn stock_for(quantity: u64, bps: u64) -> Result<u64> {
    crate::national_economy::policy::stock_for(quantity, bps)
        .ok_or(NationalOpeningError::Arithmetic)
}

pub(in crate::national_economy) fn amount(quantity: u64, price: Currency) -> Result<Currency> {
    price
        .micro_units()
        .checked_mul(i128::from(quantity))
        .map(Currency::from_micro_units)
        .ok_or(NationalOpeningError::Arithmetic)
}

pub(in crate::national_economy) fn sum_amount(left: Currency, right: Currency) -> Result<Currency> {
    left.checked_add(right)
        .map_err(|_| NationalOpeningError::Arithmetic)
}

/// One current complete national capture; aid metadata must be installed by admission.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NationalOpening {
    /// The county's homes and their landlords, where the policy writes `[homes]` (ADR430).
    pub homes: Option<HomesOpening>,
    /// The nations of the county's people, where the policy writes `[nations]` (ADR480).
    pub nations: Option<NationsOpening>,
    /// The county's street economy, where the policy writes `[street]` (ADR490).
    pub street: Option<StreetOpening>,
    pub companies: Option<CompanyCapture>,
    pub finances: Option<CompanyFinances>,
    pub representation: NationalGenerationWitness,
    pub opening: EconomicOpening,
    /// Opening budget identity by exact admitted household principal.
    pub(crate) household_keys: BTreeMap<FinalDemandPrincipalId, HouseholdBudgetKey>,
    /// The wage each domestic site pays under `GameWages::Observed` (empty under `Single`): the census reads
    /// the wage of a site with no employee, which no row of the opening holds.
    pub(crate) workplace_wages: BTreeMap<SiteId, Currency>,
    pub aid: NationalAidCapture,
    pub support_claimant: Option<NationalSupportClaimant>,
    /// Authored foreground identities and conserved counted background cohorts.
    pub detail: NationalDetailPartition,
}

/// Fill the market policy's wants from the accounts, now in canonical order. A policy that clears by
/// price has wants only under schema 8.
fn wire_wants(builder: &mut Builder<'_>) -> Result<()> {
    if builder.opening.market_clearing.is_none() {
        return Ok(());
    }
    let wants = templates::household_wants(builder)?;
    if let Some(clearing) = builder.opening.market_clearing.as_mut() {
        clearing.household_wants = wants;
    }
    Ok(())
}

fn sort_principals(builder: &mut Builder<'_>) {
    builder
        .opening
        .sites
        .sort_unstable_by_key(|site| site.site_id);
    builder
        .opening
        .households
        .sort_unstable_by_key(|row| row.principal_id);
    builder
        .opening
        .staffing
        .sort_unstable_by_key(|row| row.pool.pool_id());
    builder
        .opening
        .employment
        .sort_unstable_by_key(|row| row.member_id);
}
