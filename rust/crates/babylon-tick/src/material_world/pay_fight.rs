//! The pay fight between periods in a world that weighs it (ADR323, PF5 and PF7; PER-371).
//!
//! The weighings read a closed period and write the orders of the next. A campaign that weighs them keeps their
//! book and those orders in this section of its register, so a restart reads them back and a replay of the same
//! acts weighs the same. The close itself never reads the book: it reads only the orders.

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, CommonHarvestReceipt, FinalDemandPrincipalId, FundPaymentOrder,
    FundPaymentReceipt, GaveWay, GoodId, HouseholdDecision, HouseholdServiceReceipt, IncomeReceipt,
    LaborCompensation, MarketMoment, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, MemberDues, MemberLaborUseReceipt, MemberShare, MonetaryCircuit,
    OffTheJobOrder, OffTheJobReceipt, OrderReceipt, OrganizationAccountId,
    OrganizationPaymentOrder, PayFightAsked, PayFightBook, PayFightReading, PayFightWeighings,
    PeriodOrders, RateOrder, Refused, ShareDuesOrder, SiteId, StaffingMemberId,
    StaffingMemberReceipt, StockCover, StrikeCall, StrikeFund, UnitId, WageShareOrder,
    WageShareReceipt, WithheldHoursOrder, WithheldOrder, WithheldReceipt,
};
use babylon_practice_contract::{
    MemberSlice, OffTheJob, OrganizationContract, OrganizerChoice, OrganizerCommitment,
    OrganizerConfig, OrganizerState, OrganizerStrikeCall, OrganizerStrikeTerms,
    OrganizerTimeBindingMode,
};
use std::collections::{BTreeMap, BTreeSet};

use super::MaterialWorldError;

/// The domain that leads the section's frame in the register.
pub(super) const PAY_FIGHT_FRAME_DOMAIN: &[u8] = b"babylon.material-world-register.pay-fight.v1\0";

/// What a world that weighs the pay fight keeps between periods: the weighings' book, and the orders the last
/// close's weighings wrote for the next period, if any.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PayFightRegister {
    book: PayFightBook,
    orders: Option<PeriodOrders>,
}

impl PayFightRegister {
    /// The section of a campaign's opening: an empty book and no orders.
    #[must_use]
    pub fn opening() -> Self {
        Self::default()
    }

    /// A section from a book and the next period's orders.
    ///
    /// # Errors
    /// `Wire` for orders other than the weighings write (rates, hours withheld, payments from a fund and shares
    /// of wages, each in key order and once).
    pub fn try_new(
        book: PayFightBook,
        orders: Option<PeriodOrders>,
    ) -> Result<Self, MaterialWorldError> {
        if let Some(orders) = &orders {
            validate_orders(orders)?;
        }
        Ok(Self { book, orders })
    }

    /// The weighings' book.
    #[must_use]
    pub const fn book(&self) -> &PayFightBook {
        &self.book
    }

    /// The orders of the next period, when the last close's weighings wrote any.
    #[must_use]
    pub const fn orders(&self) -> Option<&PeriodOrders> {
        self.orders.as_ref()
    }
}

/// What the weighings of one close decided, for the period's events (ADR340). None of it is kept in the register:
/// the register keeps the book and the orders these wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PayFightOutcomes {
    /// Each employer that gave way (PF7), in workplace order.
    pub gave_way: Vec<GaveWay>,
    /// Each employer that refused (PF7), in workplace order.
    pub refused: Vec<Refused>,
    /// Each household's decision for the next period (PF5), in workplace and household order.
    pub decisions: Vec<HouseholdDecision>,
    /// The period the organization put the first call of the strike the close weighed, where one stood.
    pub called_period: Option<u64>,
    /// Each call the close ended because its employer gave way (PF11), in workplace order. A strike that stands at
    /// several workplaces goes on at the others (ADR506).
    pub ended: Vec<StrikeCall>,
}

impl PayFightOutcomes {
    /// Whether the close decided nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.gave_way.is_empty()
            && self.refused.is_empty()
            && self.decisions.is_empty()
            && self.ended.is_empty()
    }
}

/// One household group's workers at a workplace and unit as the next period opens, and their hours a person
/// there: what a member share's hours are read from (ADR348).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct GroupWorkers {
    pub(super) member_id: StaffingMemberId,
    pub(super) household: FinalDemandPrincipalId,
    pub(super) site_id: SiteId,
    pub(super) unit_id: UnitId,
    pub(super) workers: u64,
    pub(super) hours_per_worker: u64,
}

impl GroupWorkers {
    /// A group's workers at a workplace as its staffing receipt shows them as the next period opens.
    pub(super) const fn of(row: &StaffingMemberReceipt) -> Self {
        Self {
            member_id: row.member.member_id(),
            household: row.member.household_id(),
            site_id: row.site_id,
            unit_id: row.unit_id,
            workers: row.closing_employed,
            hours_per_worker: row.hours_per_person,
        }
    }
}

/// The receipts of a close the weighings read, kept from the transition only where the opening weighs the fight.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct PayFightReceipts {
    /// Each workplace's own income of the period, which PF7 reads its profit from.
    income: Vec<IncomeReceipt>,
    pub(super) member_labor_use: Vec<MemberLaborUseReceipt>,
    pub(super) withheld: Vec<WithheldReceipt>,
    /// Organizations' people off the job and their keep (ADR505).
    pub(super) off_the_job: Vec<OffTheJobReceipt>,
    pub(super) fund_payments: Vec<FundPaymentReceipt>,
    /// The shares of wages the close took, each household's dues and each member share's (ADR348).
    pub(super) wage_shares: Vec<WageShareReceipt>,
    /// The pay of each member share's own hours as the close took its dues, by the workplace it works (ADR348 R6,
    /// ADR360 R5).
    pub(super) share_pay: Vec<SharePay>,
    /// Each household group's workers at each workplace as the next period opens.
    pub(super) workers: Vec<GroupWorkers>,
    /// What each household group needed of each service and went without, what the programs of the members gave them, and
    /// the price of each service at each provider.
    pub(super) services: Vec<HouseholdServiceReceipt>,
    pub(super) harvests: Vec<CommonHarvestReceipt>,
    pub(super) service_prices: Vec<ServicePrice>,
    /// The wear of each workplace's machines in the period.
    wear: Vec<(SiteId, Currency)>,
    /// What each maker sold from goods made before the period, against what it meant to make in it.
    sold_from_stock: Vec<(SiteId, StockCover)>,
}

/// What one paid provider asked for a unit of a service in the period.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ServicePrice {
    pub(super) good_id: GoodId,
    pub(super) unit_id: UnitId,
    pub(super) price: Currency,
}

/// The pay of one member share's own hours in a closed period, net of the wage tax to come, as the close took its
/// dues on it (ADR348 R6): the receipt of its share of wages, at the workplace of the member its order named.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SharePay {
    pub(super) household: FinalDemandPrincipalId,
    pub(super) organization: OrganizationAccountId,
    pub(super) site_id: SiteId,
    pub(super) unit_id: UnitId,
    pub(super) net_wages: Currency,
}

/// Each member share's pay of the period: the close's receipts of shares of wages paired with the share-dues orders
/// it took them by (`applied`). The close writes one receipt for each order, among its payer's and organization's
/// in member order, and no household pays an organization both whole and through shares (ADR348, ADR360 R5); the
/// receipt names no member, so the order says at which workplace the share works.
///
/// # Errors
/// `Wire` where the receipts do not answer the orders one for one, or an order names a member the economy does not
/// employ.
fn share_pay(
    transition: &MaterialCircuitTransition,
    wage_shares: &[WageShareReceipt],
    applied: &[ShareDuesOrder],
) -> Result<Vec<SharePay>, MaterialWorldError> {
    if applied.is_empty() {
        return Ok(Vec::new());
    }
    let CircuitAccounting::Monetary(economy) = &transition.state.accounting else {
        return Err(MaterialWorldError::Wire);
    };
    let keys: BTreeSet<(FinalDemandPrincipalId, OrganizationAccountId)> = applied
        .iter()
        .map(|order| (order.payer, order.organization))
        .collect();
    let receipts: Vec<&WageShareReceipt> = wage_shares
        .iter()
        .filter(|row| keys.contains(&(row.order.payer, row.order.organization)))
        .collect();
    if receipts.len() != applied.len() {
        return Err(MaterialWorldError::Wire);
    }
    let mut out = Vec::with_capacity(applied.len());
    for (order, receipt) in applied.iter().zip(receipts) {
        let terms = economy
            .employment
            .iter()
            .find(|row| row.member_id == order.member_id)
            .ok_or(MaterialWorldError::Wire)?;
        if (
            receipt.order.payer,
            receipt.order.organization,
            receipt.order.share_bps,
        ) != (order.payer, order.organization, order.share_bps)
        {
            return Err(MaterialWorldError::Wire);
        }
        out.push(SharePay {
            household: order.payer,
            organization: order.organization,
            site_id: terms.site_id,
            unit_id: terms.unit_id,
            net_wages: receipt.net_wages,
        });
    }
    Ok(out)
}

impl PayFightReceipts {
    /// The receipts of `transition` the weighings and the meeting read, its member shares' pay paired with the
    /// share-dues orders the close took (`applied`).
    ///
    /// # Errors
    /// `Wire` where the shares' receipts do not answer `applied`.
    pub(super) fn of(
        catalog: &MaterialCatalog,
        transition: &MaterialCircuitTransition,
        applied: &[ShareDuesOrder],
    ) -> Result<Self, MaterialWorldError> {
        let wage_shares: Vec<WageShareReceipt> = transition
            .orders
            .iter()
            .filter_map(|row| match row {
                OrderReceipt::WageShare(share) => Some(*share),
                _ => None,
            })
            .collect();
        Ok(Self {
            share_pay: share_pay(transition, &wage_shares, applied)?,
            sold_from_stock: babylon_material_circuit::sold_from_stock(catalog, transition)
                .map_err(MaterialWorldError::PayFight)?,
            wear: transition
                .equipment_wear
                .iter()
                .map(|row| (row.site_id, row.transferred))
                .collect(),
            wage_shares,
            workers: transition
                .staffing_members
                .iter()
                .map(GroupWorkers::of)
                .collect(),
            services: transition.household_services.clone(),
            harvests: babylon_material_circuit::common_harvests_of(&transition.orders),
            service_prices: transition
                .market_clearings
                .iter()
                .filter(|row| row.moment == MarketMoment::LocalService)
                .map(|row| ServicePrice {
                    good_id: row.good_id,
                    unit_id: row.unit_id,
                    price: row.quote_price,
                })
                .collect(),
            income: transition
                .income
                .iter()
                .filter(|row| matches!(row.account, AccountId::Site(_)))
                .cloned()
                .collect(),
            member_labor_use: transition.member_labor_use.clone(),
            off_the_job: babylon_material_circuit::off_the_job_of(&transition.orders),
            withheld: transition
                .orders
                .iter()
                .filter_map(|row| match row {
                    OrderReceipt::Withheld(withheld) => Some(*withheld),
                    _ => None,
                })
                .collect(),
            fund_payments: transition
                .orders
                .iter()
                .filter_map(|row| match row {
                    OrderReceipt::FundPayment(payment) => Some(*payment),
                    _ => None,
                })
                .collect(),
        })
    }
}

/// The weighings' calls from the organization's own record (PF10): each call of its standing strike (ADR506) at the
/// workplace it names, or at the workplace captured for its members where it names none (ADR349 R2), asking the steps
/// it wrote, in workplace and unit order. None where the campaign has no strike terms or no call stands.
#[must_use]
pub fn strike_calls(config: &OrganizerConfig, state: &OrganizerState) -> Vec<StrikeCall> {
    let mut calls: Vec<StrikeCall> = state
        .standing_calls()
        .filter_map(|call| weighed_call(config, call))
        .collect();
    calls.sort_by_key(|call| (call.site_id, call.unit_id));
    calls
}

/// The organization's call as the weighings read it: at the workplace it names, or its own where it names none.
/// None where the campaign offers no call.
fn weighed_call(config: &OrganizerConfig, call: OrganizerStrikeCall) -> Option<StrikeCall> {
    babylon_practice_contract::workplace_of(config, call.workplace).map(|terms| StrikeCall {
        site_id: SiteId::from_bytes(terms.site_id),
        unit_id: UnitId::from_bytes(terms.unit_id),
        asked_steps: call.asked_steps,
    })
}

/// The households whose people give their hours to the organization itself (PF3, PF10), as the campaign binds
/// them: its members where it keeps no book of its own. None where its people are bound to no household.
#[must_use]
pub fn strike_members(config: &OrganizerConfig) -> BTreeSet<FinalDemandPrincipalId> {
    let OrganizerTimeBindingMode::Household { bindings } = &config.time_binding else {
        return BTreeSet::new();
    };
    let own: BTreeSet<u64> = config
        .participants
        .iter()
        .filter(|participant| {
            participant
                .commitments
                .iter()
                .any(|commitment| commitment.actor_id == config.controlled_actor_id)
        })
        .map(|participant| participant.contributor_id)
        .collect();
    bindings
        .iter()
        .filter(|binding| own.contains(&binding.contributor_id))
        .map(|binding| FinalDemandPrincipalId::from_bytes(binding.principal_id))
        .collect()
}

/// The organization's member households (PF3, PF10; ADR348 R6): where the campaign keeps a book, the households
/// on its roster that are members whole, its roster being the one source of who pays dues and who is paid strike
/// pay; where it keeps none, the households it binds (`strike_members`). A member share is not among them.
#[must_use]
pub fn member_households(
    config: &OrganizerConfig,
    state: &OrganizerState,
) -> BTreeSet<FinalDemandPrincipalId> {
    state.organization.as_ref().map_or_else(
        || strike_members(config),
        |book| {
            book.roster
                .members()
                .filter(|member| member.slice.is_none())
                .map(|member| FinalDemandPrincipalId::from_bytes(member.household))
                .collect()
        },
    )
}

/// The fund behind each call of the organization's standing strike (PF3, PF10; ADR506) at the call's workplace
/// (ADR349 R4), in workplace and unit order: the account its collections fill, paying strike pay to its member
/// households (`member_households`) and to its member shares there. One account pays them all, so what it pays at the
/// first is gone for the next. None where no call stands or the organization has no account of its own.
#[must_use]
pub fn strike_funds(config: &OrganizerConfig, state: &OrganizerState) -> Vec<StrikeFund> {
    let mut funds: Vec<StrikeFund> = babylon_practice_contract::strike_stands_at(config, state)
        .into_iter()
        .filter_map(|terms| fund_at(config, state, terms))
        .collect();
    funds.sort_by_key(|fund| (fund.site_id, fund.unit_id));
    funds
}

/// The fund that would pay strike pay behind a call at `terms` (PF3): the account the organization's
/// collections fill, paying its member households (`member_households`) and its member shares there. None
/// where the organization has no account of its own, or no member.
pub(super) fn fund_at(
    config: &OrganizerConfig,
    state: &OrganizerState,
    terms: OrganizerStrikeTerms,
) -> Option<StrikeFund> {
    let collection = config.collection.as_ref()?;
    let members = member_households(config, state);
    let shared = state
        .organization
        .as_ref()
        .is_some_and(|book| book.roster.members().any(|member| member.slice.is_some()));
    if members.is_empty() && !shared {
        return None;
    }
    Some(StrikeFund {
        site_id: SiteId::from_bytes(terms.site_id),
        unit_id: UnitId::from_bytes(terms.unit_id),
        organization: OrganizationAccountId::from_bytes(collection.organization_account_id),
        members,
    })
}

/// The dues the organization takes (PF3): where the campaign's members pay dues, each member household
/// (`member_households`) pays the account its collections fill the share the campaign wrote, whether or not a
/// call stands, and each member share pays it on its own hours. None where the campaign takes no dues or the
/// organization has no account of its own.
#[must_use]
pub fn strike_dues(config: &OrganizerConfig, state: &OrganizerState) -> Vec<MemberDues> {
    let (Some(terms), Some(collection)) = (config.dues, &config.collection) else {
        return Vec::new();
    };
    let members = member_households(config, state);
    let shared = state
        .organization
        .as_ref()
        .is_some_and(|book| book.roster.members().any(|member| member.slice.is_some()));
    if members.is_empty() && !shared {
        return Vec::new();
    }
    vec![MemberDues {
        organization: OrganizationAccountId::from_bytes(collection.organization_account_id),
        members,
        share_bps: terms.share_bps,
    }]
}

/// Where the household groups on the organization's roster whole are paid a wage as the next period opens
/// (ADR349 R10): each workplace and unit besides its own where one of them has people paid a wage with hours on
/// the rolls, in site and unit order, which the close writes into its book so a call may be put there. None where
/// the campaign offers no call or keeps no book.
///
/// # Errors
/// `PayFight(NotMonetary)` for a state without money.
pub(super) fn whole_member_workplaces(
    config: &OrganizerConfig,
    state: &OrganizerState,
    material: &MaterialCircuitState,
) -> Result<Vec<OrganizerStrikeTerms>, MaterialWorldError> {
    let (Some(own), Some(_)) = (config.strike, &state.organization) else {
        return Ok(Vec::new());
    };
    let members = member_households(config, state);
    if members.is_empty() {
        return Ok(Vec::new());
    }
    Ok(
        babylon_material_circuit::waged_workplaces(material, &members)
            .map_err(MaterialWorldError::PayFight)?
            .into_iter()
            .map(|(site_id, unit_id)| OrganizerStrikeTerms {
                site_id: site_id.as_bytes(),
                unit_id: unit_id.as_bytes(),
            })
            .filter(|place| *place != own)
            .collect(),
    )
}

/// The organization's member shares (ADR348 R6): for each household group with slices on the roster at a
/// workplace, the slices' households, the group's households, and the share's hours there in the next period:
/// one worker a household, as many as the group still employs there, at the group's hours a person. In order of
/// household, workplace and unit. None where the organization has no account of its own.
///
/// A cadre off the job is in none of these: their hours are not the crew's to withhold and earn no wage, so they pay no
/// dues (ADR505).
///
/// A slice whose member identity `held` names is held by a force in the next period and pays no dues while held
/// (the Director's ruling of 2026-12-16): the share owes dues on its hours less one worker's hours for each held
/// household. A held household is one of the share's workers, so it lowers dues even where the group employs fewer
/// than the share's households there.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn member_shares(
    config: &OrganizerConfig,
    state: &OrganizerState,
    material: &MaterialCircuitState,
    workers: &[GroupWorkers],
    held: &BTreeSet<[u8; 32]>,
) -> Result<Vec<MemberShare>, MaterialWorldError> {
    let (Some(book), Some(collection)) = (&state.organization, &config.collection) else {
        return Ok(Vec::new());
    };
    let shares = book.roster.shares().ok_or(MaterialWorldError::Arithmetic)?;
    let mut out = Vec::with_capacity(shares.len());
    for ((household, site, unit), households) in shares {
        // Homes where nobody is paid have no hours to withhold and owe no dues (ADR190).
        if site == [0; 32] {
            continue;
        }
        let off = book
            .roster
            .slices_of(household, site, unit)
            .filter(|(member, _)| member.off_the_job.is_some())
            .try_fold(0_u64, |sum, (_, slice)| sum.checked_add(slice.households))
            .ok_or(MaterialWorldError::Arithmetic)?;
        let households = households.saturating_sub(off);
        if households == 0 {
            continue;
        }
        let household = FinalDemandPrincipalId::from_bytes(household);
        let (site_id, unit_id) = (SiteId::from_bytes(site), UnitId::from_bytes(unit));
        let group = workers
            .iter()
            .find(|row| (row.household, row.site_id, row.unit_id) == (household, site_id, unit_id));
        let (employed, hours_per_worker) = group.map_or((0, 0), |row| {
            (row.workers.saturating_sub(off), row.hours_per_worker)
        });
        let working = households.min(employed);
        let hours = working
            .checked_mul(hours_per_worker)
            .ok_or(MaterialWorldError::Arithmetic)?;
        let mut held_households = 0_u64;
        for (member, slice) in book.roster.slices_of(household.as_bytes(), site, unit) {
            if held.contains(&member.id.to_bytes()) && member.off_the_job.is_none() {
                held_households = held_households
                    .checked_add(slice.households)
                    .ok_or(MaterialWorldError::Arithmetic)?;
            }
        }
        let dues_hours = working
            .saturating_sub(held_households)
            .checked_mul(hours_per_worker)
            .ok_or(MaterialWorldError::Arithmetic)?;
        out.push(MemberShare {
            organization: OrganizationAccountId::from_bytes(collection.organization_account_id),
            household,
            site_id,
            unit_id,
            households,
            group_households: group_households(material, household).unwrap_or(employed),
            hours,
            dues_hours,
        });
    }
    Ok(out)
}

/// The job one worker of `household`'s group has at the workplace of `slice` as the next period opens, and what its
/// hours earn at the rate there, in micros; none where the group has nobody on the rolls there or is paid no wage.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn job_of<'a>(
    economy: &MonetaryCircuit,
    workers: &'a [GroupWorkers],
    household: [u8; 32],
    slice: &MemberSlice,
) -> Result<Option<(&'a GroupWorkers, i128)>, MaterialWorldError> {
    let Some(group) = workers.iter().find(|row| {
        (
            row.household.as_bytes(),
            row.site_id.as_bytes(),
            row.unit_id.as_bytes(),
        ) == (household, slice.site_id, slice.unit_id)
            && row.workers > 0
            && row.hours_per_worker > 0
    }) else {
        return Ok(None);
    };
    let Some(LaborCompensation::Wage(rate)) = economy
        .employment
        .iter()
        .find(|row| row.member_id == group.member_id)
        .map(|row| row.compensation)
    else {
        return Ok(None);
    };
    let earns = rate
        .micro_units()
        .checked_mul(i128::from(group.hours_per_worker))
        .ok_or(MaterialWorldError::Arithmetic)?;
    Ok(Some((group, earns)))
}

/// The organization's people off the job in the next period (ADR505), in member order: each cadre its roster holds so,
/// at the hours one of their group has on the rolls at their workplace. One who works for it full time is paid what
/// those hours earn at the rate there, while its cash after `payments` covers it; one it can't cover, and one who looks
/// for work, is paid nothing. None for somebody whose group has nobody left on the rolls there.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn off_the_job_orders(
    config: &OrganizerConfig,
    state: &OrganizerState,
    material: &MaterialCircuitState,
    workers: &[GroupWorkers],
    payments: &[OrganizationPaymentOrder],
) -> Result<Vec<OffTheJobOrder>, MaterialWorldError> {
    let (Some(book), Some(collection), CircuitAccounting::Monetary(economy)) = (
        &state.organization,
        &config.collection,
        &material.accounting,
    ) else {
        return Ok(Vec::new());
    };
    let organization = OrganizationAccountId::from_bytes(collection.organization_account_id);
    let mut cash = economy
        .book
        .cash(AccountId::Organization(organization))
        .map_or(0, Currency::micro_units);
    for payment in payments
        .iter()
        .filter(|row| row.organization == organization)
    {
        cash = cash
            .checked_sub(payment.amount.micro_units())
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    let mut places: BTreeMap<StaffingMemberId, u64> = BTreeMap::new();
    let mut orders = Vec::new();
    for member in book.roster.members() {
        let (Some(now), Some(slice)) = (member.off_the_job, member.slice) else {
            continue;
        };
        let Some((group, earns)) = job_of(economy, workers, member.household, &slice)? else {
            continue;
        };
        let taken = places.entry(group.member_id).or_insert(0);
        if *taken >= group.workers {
            continue;
        }
        *taken += 1;
        let keep = if matches!(now, OffTheJob::FullTime { .. }) && earns <= cash {
            earns
        } else {
            0
        };
        cash -= keep;
        orders.push(OffTheJobOrder {
            organization,
            person: member.id.to_bytes(),
            member_id: group.member_id,
            hours: group.hours_per_worker,
            keep: Currency::from_micro_units(keep),
        });
    }
    Ok(orders)
}

/// The households of a household group, as its cohort counts them; none where no cohort row holds it.
pub(super) fn group_households(
    material: &MaterialCircuitState,
    household: FinalDemandPrincipalId,
) -> Option<u64> {
    let CircuitAccounting::Monetary(economy) = &material.accounting else {
        return None;
    };
    economy
        .recurring
        .as_ref()?
        .households
        .iter()
        .find(|cohort| cohort.principal_id == household)
        .map(|cohort| cohort.households)
}

/// The dates of the organization's contracts at the close of a period (PF11), read from its book as the period
/// opened and the order of its period, so that the close's staffing and the weighings after it read the same.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ContractDates {
    /// The workplaces and units whose employers do not cut at this close: a contract covers the period its cut
    /// would be decided in, or is renewed at this close.
    pub no_cut: BTreeSet<(SiteId, UnitId)>,
    /// The contracts renewed as they stand at this close, as the book holds them before renewal.
    pub renewing: Vec<OrganizationContract>,
}

/// The dates of the organization's contracts at the close of `period` (PF11; ADR323 F6), from its book as the
/// period opened and `commitment`, the order that resolves in `period`.
///
/// - Until a contract's last period the employer does not cut: a cut is decided at a close and holds from the
///   next period, so the employer cuts at no close from the one before its first period to its last.
/// - The organization may call once the contract has ended: a call resolving in the period after its last is
///   the first it may put there (the call's refusal, `StrikeUnderContract`). At the close of that period the
///   contract is renewed as it stands for one more term, unless the organization asked for something there:
///   its order of the period is a call at the workplace, or it declared an organizing demand there since
///   bargaining opened (ADR363 R1). A renewed contract binds the employer at that close too.
///
/// A campaign without a book has no contract.
#[must_use]
pub fn contract_dates(
    config: &OrganizerConfig,
    state: &OrganizerState,
    period: u64,
    commitment: Option<&OrganizerCommitment>,
) -> ContractDates {
    let mut dates = ContractDates::default();
    let Some(book) = &state.organization else {
        return dates;
    };
    let called = commitment
        .filter(|commitment| commitment.resolves_period == period)
        .and_then(|commitment| match commitment.command.choice {
            OrganizerChoice::CallStrike { workplace, .. } => {
                babylon_practice_contract::workplace_of(config, workplace)
            }
            _ => None,
        });
    for contract in &book.contracts {
        let key = (
            SiteId::from_bytes(contract.site_id),
            UnitId::from_bytes(contract.unit_id),
        );
        let running =
            contract.from_period <= period.saturating_add(1) && period <= contract.last_period;
        let ended_last = contract.last_period.checked_add(1) == Some(period);
        if running {
            dates.no_cut.insert(key);
        } else if ended_last {
            let workplace = contract.workplace();
            let demanded = book.organizing_demands.iter().any(|demand| {
                demand.workplace == workplace && demand.period >= contract.bargaining_opens()
            });
            if called != Some(workplace) && !demanded {
                dates.no_cut.insert(key);
                dates.renewing.push(*contract);
            }
        }
    }
    dates
}

/// Renew each of `renewing` in the organization's book as it stands, for one more term (PF11).
///
/// # Errors
/// `Wire` for a contract the book does not hold; `Arithmetic` on overflow.
pub(super) fn renew_contracts(
    state: &mut OrganizerState,
    renewing: &[OrganizationContract],
) -> Result<(), MaterialWorldError> {
    if renewing.is_empty() {
        return Ok(());
    }
    let book = state
        .organization
        .as_mut()
        .ok_or(MaterialWorldError::Wire)?;
    for contract in renewing {
        let held = book
            .contracts
            .iter_mut()
            .find(|row| *row == contract)
            .ok_or(MaterialWorldError::Wire)?;
        *held = contract.renewed().ok_or(MaterialWorldError::Arithmetic)?;
    }
    Ok(())
}

/// End each of the organization's calls whose employer gave way at this close (PF11): what was asked is won, and a call
/// still standing would put a new ask on the new rate. The strike goes on wherever else it stands (ADR506). The
/// organization's book keeps each contract it won, the rise on the rate the call was first put on, from the period
/// after this close (ADR348 R5), and the line the call was put under (the Director's ruling of 2026-12-17 on
/// trade-union strikes). Returns the calls it ended, in workplace and unit order.
///
/// The calls are those standing in `state`, and `stood`, the ones that stood as the period opened. A call withdrawn
/// in the period still stood through it: the employer's answer at the close reads that period's stoppage, and the
/// withdrawal is a decision for the next (ADR323, the order inside a period; ADR349 R2, a call stands until
/// withdrawn or won). So a win at that close ends it as won.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn end_won_calls(
    config: &OrganizerConfig,
    state: &mut OrganizerState,
    stood: &[OrganizerStrikeCall],
    opening: &PayFightBook,
    closed_period: u64,
    gave_way: &[GaveWay],
) -> Result<Vec<StrikeCall>, MaterialWorldError> {
    // A call standing now is read before the same one as the period opened.
    let mut calls = BTreeMap::new();
    for call in state.standing_calls().chain(stood.iter().copied()) {
        if let Some(weighed) = weighed_call(config, call) {
            calls
                .entry((weighed.site_id, weighed.unit_id))
                .or_insert((weighed, call));
        }
    }
    let mut ended = Vec::new();
    for (key, (weighed, call)) in calls {
        let Some(won) = gave_way
            .iter()
            .find(|row| (row.site_id, row.unit_id) == key)
        else {
            continue;
        };
        state.end_call(config, call.workplace);
        if let (Some(book), Some(ask)) = (state.organization.as_mut(), opening.asks().get(&key)) {
            let rise = won
                .rate
                .checked_sub(ask.rate_before)
                .map_err(|_| MaterialWorldError::Arithmetic)?;
            if rise.micro_units() > 0 {
                let from_period = closed_period
                    .checked_add(1)
                    .ok_or(MaterialWorldError::Arithmetic)?;
                book.contracts.push(
                    OrganizationContract::won(
                        weighed.site_id.as_bytes(),
                        weighed.unit_id.as_bytes(),
                        from_period,
                        rise.micro_units(),
                    )
                    .ok_or(MaterialWorldError::Arithmetic)?
                    .with_line(call.line),
                );
                book.contracts
                    .sort_by_key(|row| (row.site_id, row.unit_id, row.from_period));
            }
        }
        ended.push(weighed);
    }
    Ok(ended)
}

/// What an organization puts to a close's weighings: its calls, the fund behind each call that has one, the dues
/// its members pay, its own payments, and its member shares.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PayFightAsks {
    /// The calls standing, in workplace and unit order.
    pub calls: Vec<StrikeCall>,
    /// The fund that pays strike pay behind a call, in the same order.
    pub funds: Vec<StrikeFund>,
    /// The dues taken, in organization order.
    pub dues: Vec<MemberDues>,
    /// What organizations decided this period to pay accounts that are not a household's (PER-385: bail to the
    /// county), in organization and payee order: paid at the next opening, before strike pay.
    pub payments: Vec<OrganizationPaymentOrder>,
    /// The member shares (ADR348 R6), in household, workplace and unit order: the register reads them from the
    /// roster and the close's receipts when it weighs.
    pub shares: Vec<MemberShare>,
    /// The organization's people off the job in the next period and their keep (ADR505), in organization and person
    /// order: the register reads them from the roster and the wages when it weighs.
    pub off_the_job: Vec<OffTheJobOrder>,
}

impl PayFightAsks {
    /// What the organization of a campaign puts to a close, from its own record.
    #[must_use]
    pub fn of(config: &OrganizerConfig, state: &OrganizerState) -> Self {
        Self {
            calls: strike_calls(config, state),
            funds: strike_funds(config, state),
            dues: strike_dues(config, state),
            payments: Vec::new(),
            shares: Vec::new(),
            off_the_job: Vec::new(),
        }
    }
}

/// The weighings of one close (PF7, then PF5) from the section as the period opened, with the fund that pays
/// strike pay behind each call that has one and the dues of the next period: the section after them, each
/// employer that gave way and each household's decision.
pub(super) fn weigh(
    opening: &PayFightRegister,
    closed_period: u64,
    state: &MaterialCircuitState,
    receipts: &PayFightReceipts,
    asks: &PayFightAsks,
) -> Result<(PayFightRegister, PayFightOutcomes), MaterialWorldError> {
    let reading = PayFightReading {
        period: closed_period,
        state,
        income: &receipts.income,
        member_labor_use: &receipts.member_labor_use,
        withheld: &receipts.withheld,
        fund_payments: &receipts.fund_payments,
        wear: &receipts.wear,
        sold_from_stock: &receipts.sold_from_stock,
    };
    let weighed = babylon_material_circuit::weigh_pay_fight(
        &opening.book,
        PayFightWeighings::On,
        &reading,
        &PayFightAsked {
            calls: &asks.calls,
            funds: &asks.funds,
            dues: &asks.dues,
            payments: &asks.payments,
            shares: &asks.shares,
            off_the_job: &asks.off_the_job,
        },
    )
    .map_err(MaterialWorldError::PayFight)?;
    Ok((
        PayFightRegister::try_new(weighed.book, weighed.orders)?,
        PayFightOutcomes {
            gave_way: weighed.gave_way,
            refused: weighed.refused,
            decisions: weighed.decisions,
            called_period: None,
            ended: Vec::new(),
        },
    ))
}

/// The weighings write rates, hours withheld (as a share of a member's hours or exactly), payments from a fund,
/// shares of wages, member shares' dues and people off the job, each list in key order with no key twice.
fn validate_orders(orders: &PeriodOrders) -> Result<(), MaterialWorldError> {
    let only_ours =
        orders.above_rolls.is_empty() && orders.floors.is_empty() && orders.moves.is_empty();
    let shares_ordered = orders
        .wage_shares
        .windows(2)
        .all(|pair| (pair[0].payer, pair[0].organization) < (pair[1].payer, pair[1].organization));
    let payments_ordered = orders.fund_payments.windows(2).all(|pair| {
        (pair[0].organization, pair[0].household) < (pair[1].organization, pair[1].household)
    }) && orders
        .organization_payments
        .windows(2)
        .all(|pair| (pair[0].organization, pair[0].payee) < (pair[1].organization, pair[1].payee));
    let rates_ordered = orders
        .rates
        .windows(2)
        .all(|pair| (pair[0].site_id, pair[0].unit_id) < (pair[1].site_id, pair[1].unit_id));
    let withheld_ordered = orders
        .withheld
        .windows(2)
        .all(|pair| pair[0].member_id < pair[1].member_id)
        && orders
            .withheld_hours
            .windows(2)
            .all(|pair| pair[0].member_id < pair[1].member_id)
        && orders.share_dues.windows(2).all(|pair| {
            (pair[0].payer, pair[0].organization, pair[0].member_id)
                < (pair[1].payer, pair[1].organization, pair[1].member_id)
        })
        && orders.off_the_job.windows(2).all(|pair| {
            (pair[0].organization, pair[0].person) < (pair[1].organization, pair[1].person)
        });
    if only_ours && rates_ordered && withheld_ordered && payments_ordered && shares_ordered {
        Ok(())
    } else {
        Err(MaterialWorldError::Wire)
    }
}

/// The section's frame: its domain, the book's canonical bytes, then the next period's orders when present: the
/// rates, the hours withheld, the payments from a fund and the shares of wages, each list behind its count. The
/// orders are for the period after `completed_tick`.
pub(super) fn encode(
    register: &PayFightRegister,
    completed_tick: u64,
) -> Result<Vec<u8>, MaterialWorldError> {
    let book = register
        .book
        .canonical_bytes()
        .map_err(MaterialWorldError::PayFight)?;
    let mut out = PAY_FIGHT_FRAME_DOMAIN.to_vec();
    put_count(&mut out, book.len())?;
    out.extend_from_slice(&book);
    let Some(orders) = &register.orders else {
        out.push(0);
        return Ok(out);
    };
    validate_orders(orders)?;
    if completed_tick.checked_add(1) != Some(orders.period) {
        return Err(MaterialWorldError::PeriodMismatch);
    }
    out.push(1);
    out.extend_from_slice(&orders.period.to_be_bytes());
    put_count(&mut out, orders.rates.len())?;
    for rate in &orders.rates {
        out.extend_from_slice(&rate.site_id.as_bytes());
        out.extend_from_slice(&rate.unit_id.as_bytes());
        out.extend_from_slice(&rate.rate.micro_units().to_be_bytes());
    }
    put_count(&mut out, orders.withheld.len())?;
    for withheld in &orders.withheld {
        out.extend_from_slice(&withheld.member_id.as_bytes());
        out.extend_from_slice(&withheld.share_bps.to_be_bytes());
    }
    put_count(&mut out, orders.fund_payments.len())?;
    for payment in &orders.fund_payments {
        out.extend_from_slice(&payment.organization.as_bytes());
        out.extend_from_slice(&payment.household.as_bytes());
        out.extend_from_slice(&payment.amount.micro_units().to_be_bytes());
    }
    put_count(&mut out, orders.wage_shares.len())?;
    for share in &orders.wage_shares {
        out.extend_from_slice(&share.payer.as_bytes());
        out.extend_from_slice(&share.organization.as_bytes());
        out.extend_from_slice(&share.share_bps.to_be_bytes());
    }
    // Written only where an organization pays an account that is not a household's (PER-385), or a member share is
    // ordered (ADR348), so a frame without either keeps the bytes it had before them. The member shares' lists
    // follow the payments' count, which a frame with shares writes even when it is nothing.
    // Those off the job (ADR505) come last, after the shares' lists, which a frame with them writes even when they
    // are empty.
    let off_the_job = !orders.off_the_job.is_empty();
    let shared = off_the_job || !orders.withheld_hours.is_empty() || !orders.share_dues.is_empty();
    if !orders.organization_payments.is_empty() || shared {
        put_count(&mut out, orders.organization_payments.len())?;
        for payment in &orders.organization_payments {
            let (kind, id) = payment.payee.wire_parts();
            out.extend_from_slice(&payment.organization.as_bytes());
            out.push(kind);
            out.extend_from_slice(&id);
            out.extend_from_slice(&payment.amount.micro_units().to_be_bytes());
        }
    }
    if shared {
        put_count(&mut out, orders.withheld_hours.len())?;
        for withheld in &orders.withheld_hours {
            out.extend_from_slice(&withheld.member_id.as_bytes());
            out.extend_from_slice(&withheld.hours.to_be_bytes());
        }
        put_count(&mut out, orders.share_dues.len())?;
        for dues in &orders.share_dues {
            out.extend_from_slice(&dues.payer.as_bytes());
            out.extend_from_slice(&dues.organization.as_bytes());
            out.extend_from_slice(&dues.member_id.as_bytes());
            out.extend_from_slice(&dues.hours.to_be_bytes());
            out.extend_from_slice(&dues.share_bps.to_be_bytes());
        }
    }
    if off_the_job {
        put_count(&mut out, orders.off_the_job.len())?;
        for order in &orders.off_the_job {
            out.extend_from_slice(&order.organization.as_bytes());
            out.extend_from_slice(&order.person);
            out.extend_from_slice(&order.member_id.as_bytes());
            out.extend_from_slice(&order.hours.to_be_bytes());
            out.extend_from_slice(&order.keep.micro_units().to_be_bytes());
        }
    }
    Ok(out)
}

/// Read the section's frame back; only the frame `encode` writes for `completed_tick` reads.
pub(super) fn decode(
    bytes: &[u8],
    completed_tick: u64,
) -> Result<PayFightRegister, MaterialWorldError> {
    let mut reader = Reader {
        rest: bytes
            .strip_prefix(PAY_FIGHT_FRAME_DOMAIN)
            .ok_or(MaterialWorldError::Wire)?,
    };
    let book_length = reader.count(1)?;
    let book = PayFightBook::from_canonical_bytes(reader.slice(book_length)?)
        .map_err(MaterialWorldError::PayFight)?;
    let orders = match reader.byte()? {
        0 => None,
        1 => {
            let period = reader.u64()?;
            if completed_tick.checked_add(1) != Some(period) {
                return Err(MaterialWorldError::PeriodMismatch);
            }
            let mut rates = Vec::new();
            for _ in 0..reader.count(80)? {
                rates.push(RateOrder {
                    site_id: SiteId::from_bytes(reader.id()?),
                    unit_id: UnitId::from_bytes(reader.id()?),
                    rate: Currency::from_micro_units(i128::from_be_bytes(reader.take()?)),
                });
            }
            let mut withheld = Vec::new();
            for _ in 0..reader.count(34)? {
                withheld.push(WithheldOrder {
                    member_id: StaffingMemberId::from_bytes(reader.id()?),
                    share_bps: u16::from_be_bytes(reader.take()?),
                });
            }
            let mut fund_payments = Vec::new();
            for _ in 0..reader.count(80)? {
                fund_payments.push(FundPaymentOrder {
                    organization: OrganizationAccountId::from_bytes(reader.id()?),
                    household: FinalDemandPrincipalId::from_bytes(reader.id()?),
                    amount: Currency::from_micro_units(i128::from_be_bytes(reader.take()?)),
                });
            }
            let mut wage_shares = Vec::new();
            for _ in 0..reader.count(66)? {
                wage_shares.push(WageShareOrder {
                    payer: FinalDemandPrincipalId::from_bytes(reader.id()?),
                    organization: OrganizationAccountId::from_bytes(reader.id()?),
                    share_bps: u16::from_be_bytes(reader.take()?),
                });
            }
            let mut organization_payments = Vec::new();
            if !reader.rest.is_empty() {
                for _ in 0..reader.count(81)? {
                    let organization = OrganizationAccountId::from_bytes(reader.id()?);
                    let [kind] = reader.take()?;
                    let payee = super::monetary_receipt::account(kind, reader.id()?)?;
                    organization_payments.push(OrganizationPaymentOrder {
                        organization,
                        payee,
                        amount: Currency::from_micro_units(i128::from_be_bytes(reader.take()?)),
                    });
                }
            }
            let (withheld_hours, share_dues) = if reader.rest.is_empty() {
                (Vec::new(), Vec::new())
            } else {
                read_member_shares(&mut reader)?
            };
            let off_the_job = if reader.rest.is_empty() {
                Vec::new()
            } else {
                read_off_the_job(&mut reader)?
            };
            Some(PeriodOrders {
                rates,
                withheld,
                fund_payments,
                wage_shares,
                organization_payments,
                withheld_hours,
                share_dues,
                off_the_job,
                ..PeriodOrders::none(period)
            })
        }
        _ => return Err(MaterialWorldError::Wire),
    };
    if !reader.rest.is_empty() {
        return Err(MaterialWorldError::Wire);
    }
    let register = PayFightRegister::try_new(book, orders)?;
    if encode(&register, completed_tick)? != bytes {
        return Err(MaterialWorldError::Wire);
    }
    Ok(register)
}

/// The member shares' orders of a frame (ADR348): the hours withheld exactly, then the shares' dues.
fn read_member_shares(
    reader: &mut Reader<'_>,
) -> Result<(Vec<WithheldHoursOrder>, Vec<ShareDuesOrder>), MaterialWorldError> {
    let mut withheld_hours = Vec::new();
    for _ in 0..reader.count(40)? {
        withheld_hours.push(WithheldHoursOrder {
            member_id: StaffingMemberId::from_bytes(reader.id()?),
            hours: reader.u64()?,
        });
    }
    let mut share_dues = Vec::new();
    for _ in 0..reader.count(106)? {
        share_dues.push(ShareDuesOrder {
            payer: FinalDemandPrincipalId::from_bytes(reader.id()?),
            organization: OrganizationAccountId::from_bytes(reader.id()?),
            member_id: StaffingMemberId::from_bytes(reader.id()?),
            hours: reader.u64()?,
            share_bps: u16::from_be_bytes(reader.take()?),
        });
    }
    Ok((withheld_hours, share_dues))
}

/// Those off the job of a frame (ADR505).
fn read_off_the_job(reader: &mut Reader<'_>) -> Result<Vec<OffTheJobOrder>, MaterialWorldError> {
    (0..reader.count(120)?)
        .map(|_| {
            Ok(OffTheJobOrder {
                organization: OrganizationAccountId::from_bytes(reader.id()?),
                person: reader.id()?,
                member_id: StaffingMemberId::from_bytes(reader.id()?),
                hours: reader.u64()?,
                keep: Currency::from_micro_units(i128::from_be_bytes(reader.take()?)),
            })
        })
        .collect()
}

fn put_count(out: &mut Vec<u8>, count: usize) -> Result<(), MaterialWorldError> {
    let count = u64::try_from(count).map_err(|_| MaterialWorldError::Arithmetic)?;
    out.extend_from_slice(&count.to_be_bytes());
    Ok(())
}

/// The unread rest of a section's frame.
struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    fn slice(&mut self, length: usize) -> Result<&'a [u8], MaterialWorldError> {
        let (head, rest) = self
            .rest
            .split_at_checked(length)
            .ok_or(MaterialWorldError::Wire)?;
        self.rest = rest;
        Ok(head)
    }

    fn take<const N: usize>(&mut self) -> Result<[u8; N], MaterialWorldError> {
        self.slice(N)?
            .try_into()
            .map_err(|_| MaterialWorldError::Wire)
    }

    fn byte(&mut self) -> Result<u8, MaterialWorldError> {
        Ok(self.take::<1>()?[0])
    }

    fn u64(&mut self) -> Result<u64, MaterialWorldError> {
        Ok(u64::from_be_bytes(self.take()?))
    }

    fn id(&mut self) -> Result<[u8; 32], MaterialWorldError> {
        self.take()
    }

    /// A count of rows of at least `row_bytes` each, refused where the rest cannot hold them.
    fn count(&mut self, row_bytes: usize) -> Result<usize, MaterialWorldError> {
        let count = usize::try_from(self.u64()?).map_err(|_| MaterialWorldError::Wire)?;
        if count
            .checked_mul(row_bytes)
            .is_none_or(|bytes| bytes > self.rest.len())
        {
            return Err(MaterialWorldError::Wire);
        }
        Ok(count)
    }
}
