//! What a closed period shows the organization's meeting of its workplace (ADR348): the household
//! groups paid a wage there, what each member slice and each invited slice is paid, what membership
//! would bring an invited slice while the call stands (the strike pay its fund would pay, and the
//! rise the call asks, R10), the rise the call asks for each member slice weighing whether to stay
//! (R10), and what the fund paid each member.
//!
//! The rules live in `babylon_practice_contract::resolve_organization_period`. This module only
//! reads the receipts of the close and splits a group's figures over its slices exactly, by
//! cumulative floors in member order.
use std::collections::BTreeMap;

use babylon_kernel::content_digest;
use babylon_kernel::currency::Currency;
use babylon_kernel::shares;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, FinalDemandPrincipalId, GoesWithout, HouseholdWeighing,
    LaborCompensation, MaterialCircuitState, MonetaryCircuit, OrganizationAccountId, PayFightBook,
    SiteId, Stoppage, UnitId,
};
use babylon_practice_contract::{
    BenefitKind, MemberSlice, MembershipBenefit, OrganizationBrought, OrganizationMemberId,
    OrganizationPoolFacts, OrganizationSliceFacts, OrganizationWorkplace, OrganizerConfig,
    OrganizerState, OrganizerStrikeCall,
};

use super::pay_fight::{self, GroupWorkers, PayFightReceipts};
use super::MaterialWorldError;

/// The rows the meeting borrows as its [`OrganizationWorkplace`].
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct WorkplaceFacts {
    pools: Vec<OrganizationPoolFacts>,
    slices: Vec<OrganizationSliceFacts>,
    strike_pay: Vec<OrganizationBrought>,
}

impl WorkplaceFacts {
    /// The facts as the meeting reads them.
    pub(super) fn workplace(&self) -> OrganizationWorkplace<'_> {
        OrganizationWorkplace {
            pools: &self.pools,
            slices: &self.slices,
            strike_pay: &self.strike_pay,
        }
    }
}

/// Everything the workplace's facts are read from.
pub(super) struct Reading<'a> {
    /// The state after the close.
    pub(super) state: &'a MaterialCircuitState,
    /// The period closed, whose meeting sits.
    pub(super) period: u64,
    pub(super) config: &'a OrganizerConfig,
    /// The organizer's state as the period opened: its roster and invitations.
    pub(super) opening: &'a OrganizerState,
    /// The call standing after the period's practice, if any.
    pub(super) call: Option<OrganizerStrikeCall>,
    pub(super) receipts: &'a PayFightReceipts,
    /// The weighings' book as the period opened: what is asked where a call stands.
    pub(super) book: &'a PayFightBook,
}

/// The organization's workplace and unit, and its account.
struct Terms {
    site_id: SiteId,
    unit_id: UnitId,
    organization: OrganizationAccountId,
}

/// The workplace's facts for the meeting of `reading.period`. A campaign without a book, strike
/// terms, dues or an account of its own, or a state without money, has none.
///
/// # Errors
/// `Arithmetic` on overflow.
pub(super) fn facts(reading: &Reading<'_>) -> Result<WorkplaceFacts, MaterialWorldError> {
    let (Some(_), Some(strike), Some(_), Some(collection), CircuitAccounting::Monetary(economy)) = (
        &reading.opening.organization,
        reading.config.strike,
        reading.config.dues,
        &reading.config.collection,
        &reading.state.accounting,
    ) else {
        return Ok(WorkplaceFacts::default());
    };
    let terms = Terms {
        site_id: SiteId::from_bytes(strike.site_id),
        unit_id: UnitId::from_bytes(strike.unit_id),
        organization: OrganizationAccountId::from_bytes(collection.organization_account_id),
    };
    let pools = pools(economy, &terms, &reading.receipts.workers)?;
    let mut slices = member_slices(reading, economy, &terms)?;
    slices.extend(invited_slices(reading, economy, &terms, &pools)?);
    slices.sort_by_key(|row| row.member);
    Ok(WorkplaceFacts {
        strike_pay: strike_pay(reading, &terms)?,
        pools,
        slices,
    })
}

/// The household groups paid a wage at the workplace with workers there as the next period opens,
/// in principal order.
fn pools(
    economy: &MonetaryCircuit,
    terms: &Terms,
    workers: &[GroupWorkers],
) -> Result<Vec<OrganizationPoolFacts>, MaterialWorldError> {
    let mut groups: BTreeMap<FinalDemandPrincipalId, (u64, u64)> = BTreeMap::new();
    for row in workers.iter().filter(|row| {
        (row.site_id, row.unit_id) == (terms.site_id, terms.unit_id)
            && row.workers > 0
            && waged(economy, terms, row.household)
    }) {
        let group = groups
            .entry(row.household)
            .or_insert((0, row.hours_per_worker));
        group.0 = group
            .0
            .checked_add(row.workers)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    Ok(groups
        .into_iter()
        .map(
            |(household, (workers, hours_per_worker))| OrganizationPoolFacts {
                household: household.as_bytes(),
                site_id: terms.site_id.as_bytes(),
                unit_id: terms.unit_id.as_bytes(),
                workers,
                hours_per_worker,
            },
        )
        .collect())
}

/// Whether `household`'s people are paid a wage at the workplace.
fn waged(economy: &MonetaryCircuit, terms: &Terms, household: FinalDemandPrincipalId) -> bool {
    economy.employment.iter().any(|row| {
        (row.payee, row.site_id, row.unit_id) == (household, terms.site_id, terms.unit_id)
            && matches!(row.compensation, LaborCompensation::Wage(_))
    })
}

/// `amount` split over `slices` by their households, cumulative floors in their order.
fn split_over(
    amount: i128,
    slices: &[(OrganizationMemberId, MemberSlice)],
) -> Result<Vec<i128>, MaterialWorldError> {
    let total = u128::try_from(amount.max(0)).map_err(|_| MaterialWorldError::Arithmetic)?;
    let parts: Vec<u64> = slices.iter().map(|(_, slice)| slice.households).collect();
    let base = parts
        .iter()
        .try_fold(0_u64, |sum, part| sum.checked_add(*part))
        .ok_or(MaterialWorldError::Arithmetic)?;
    let split = shares::cumulative_floor_shares(total, &parts, base)
        .ok_or(MaterialWorldError::Arithmetic)?;
    split
        .parts
        .into_iter()
        .map(|part| i128::try_from(part).map_err(|_| MaterialWorldError::Arithmetic))
        .collect()
}

/// The member slices of each group at the workplace on the opening roster, in member order.
fn slices_by_group(
    reading: &Reading<'_>,
    terms: &Terms,
) -> BTreeMap<[u8; 32], Vec<(OrganizationMemberId, MemberSlice)>> {
    slices_at(reading, |site_id, unit_id| {
        (site_id, unit_id) == (terms.site_id, terms.unit_id)
    })
}

/// The member slices of each group at the workplaces `at` holds, on the opening roster, in member
/// order.
fn slices_at(
    reading: &Reading<'_>,
    at: impl Fn(SiteId, UnitId) -> bool,
) -> BTreeMap<[u8; 32], Vec<(OrganizationMemberId, MemberSlice)>> {
    let mut groups: BTreeMap<[u8; 32], Vec<(OrganizationMemberId, MemberSlice)>> = BTreeMap::new();
    if let Some(book) = &reading.opening.organization {
        for member in book.roster.members() {
            if let Some(slice) = member.slice.filter(|slice| {
                at(
                    SiteId::from_bytes(slice.site_id),
                    UnitId::from_bytes(slice.unit_id),
                )
            }) {
                groups
                    .entry(member.household)
                    .or_default()
                    .push((member.id, slice));
            }
        }
    }
    groups
}

/// Each member slice's pay of the period, net of the wage tax to come: the pay of its share's own
/// hours as the close took dues on it, split over the group's slices by their households. A share
/// that was out was paid nothing. While a call stands at the workplace, each also carries the rise
/// it asks, which a member weighing whether to stay counts as an invited slice does (ADR348 R10).
fn member_slices(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    terms: &Terms,
) -> Result<Vec<OrganizationSliceFacts>, MaterialWorldError> {
    let mut facts = Vec::new();
    for (household, slices) in slices_by_group(reading, terms) {
        let asked = asked_rise(
            reading,
            economy,
            terms,
            FinalDemandPrincipalId::from_bytes(household),
        )?
        .map(|(_, rise)| rise.micro_units())
        .filter(|rise| *rise > 0);
        let net = reading
            .receipts
            .wage_shares
            .iter()
            .find(|row| {
                row.order.payer.as_bytes() == household
                    && row.order.organization == terms.organization
            })
            .map_or(0, |row| row.net_wages.micro_units());
        for ((member, _), pay) in slices.iter().zip(split_over(net, &slices)?) {
            facts.push(OrganizationSliceFacts {
                member: *member,
                pay_per_period_micros: pay,
                offered: None,
                asked_rise_micros_per_hour: asked,
            });
        }
    }
    Ok(facts)
}

/// Each invited slice's pay of the period, net of the wage tax to come, and what the fund would pay
/// it for the next period out while the call stands, where it would stop.
fn invited_slices(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    terms: &Terms,
    pools: &[OrganizationPoolFacts],
) -> Result<Vec<OrganizationSliceFacts>, MaterialWorldError> {
    let Some(book) = &reading.opening.organization else {
        return Ok(Vec::new());
    };
    let organization = reading.config.controlled_actor_id;
    let fund_left = fund_after_members(reading, economy, terms)?;
    let mut facts = Vec::new();
    for invitation in &book.pending_invitations {
        let Some(slice) = invitation.slice else {
            continue;
        };
        let household = FinalDemandPrincipalId::from_bytes(invitation.household);
        let hours_per_worker = pools
            .iter()
            .find(|pool| pool.household == invitation.household)
            .map_or(0, |pool| pool.hours_per_worker);
        let hours = slice
            .households
            .checked_mul(hours_per_worker)
            .ok_or(MaterialWorldError::Arithmetic)?;
        let gross = hours_pay(reading, terms, household, hours)?;
        let net = babylon_material_circuit::wages_net_of_tax(reading.state, household, gross)
            .map_err(|_| MaterialWorldError::Arithmetic)?;
        let member = invitation.member_id(organization);
        let asked = asked_rise(reading, economy, terms, household)?;
        facts.push(OrganizationSliceFacts {
            member,
            pay_per_period_micros: net.micro_units(),
            offered: offer(reading, economy, &slice, household, hours, fund_left, asked)?.map(
                |money| MembershipBenefit {
                    source_receipt: offer_receipt(reading.period, member, money),
                    period: reading.period.saturating_add(1),
                    kind: BenefitKind::StrikePay,
                    money_micros: money,
                },
            ),
            asked_rise_micros_per_hour: asked
                .map(|(_, rise)| rise.micro_units())
                .filter(|rise| *rise > 0),
        });
    }
    Ok(facts)
}

/// The pay of `hours` of a group's hours at the workplace in the period: the wages its people
/// there accrued, times `hours` over the hours they offered, rounded down.
fn hours_pay(
    reading: &Reading<'_>,
    terms: &Terms,
    household: FinalDemandPrincipalId,
    hours: u64,
) -> Result<Currency, MaterialWorldError> {
    let (mut wages, mut offered) = (0_i128, 0_u64);
    for row in reading.receipts.member_labor_use.iter().filter(|row| {
        (row.payee, row.site_id, row.unit_id) == (household, terms.site_id, terms.unit_id)
    }) {
        wages = wages
            .checked_add(row.accrued_wages.micro_units())
            .ok_or(MaterialWorldError::Arithmetic)?;
        offered = offered
            .checked_add(row.available_hours)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    if offered == 0 {
        return Ok(Currency::from_micro_units(0));
    }
    wages
        .checked_mul(i128::from(hours.min(offered)))
        .map(|product| product / i128::from(offered))
        .map(Currency::from_micro_units)
        .ok_or(MaterialWorldError::Arithmetic)
}

/// What the organization's account would have left for strike pay after a period out of its
/// current members at the workplace: its cash less their pay there, never less than nothing.
fn fund_after_members(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    terms: &Terms,
) -> Result<i128, MaterialWorldError> {
    let cash = economy
        .book
        .cash(AccountId::Organization(terms.organization))
        .map_or(0, Currency::micro_units);
    let whole = pay_fight::member_households(reading.config, reading.opening);
    let shares = pay_fight::member_shares(
        reading.config,
        reading.opening,
        reading.state,
        &reading.receipts.workers,
    )?;
    let mut owed = 0_i128;
    for terms_row in economy.employment.iter().filter(|row| {
        (row.site_id, row.unit_id) == (terms.site_id, terms.unit_id) && whole.contains(&row.payee)
    }) {
        let hours = economy
            .member_labor
            .iter()
            .find(|row| row.member_id == terms_row.member_id && row.period == reading.state.period)
            .map_or(0, |row| row.available_hours);
        owed = owed
            .checked_add(pay_of(terms_row.compensation, hours)?)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    for share in shares
        .iter()
        .filter(|row| (row.site_id, row.unit_id) == (terms.site_id, terms.unit_id))
    {
        owed = owed
            .checked_add(pay_of(
                rate_of(economy, terms, share.household),
                share.hours,
            )?)
            .ok_or(MaterialWorldError::Arithmetic)?;
    }
    Ok(cash.saturating_sub(owed).max(0))
}

/// The rate of an hour of `household`'s people at the workplace; no wage where they are paid none.
fn rate_of(
    economy: &MonetaryCircuit,
    terms: &Terms,
    household: FinalDemandPrincipalId,
) -> LaborCompensation {
    economy
        .employment
        .iter()
        .find(|row| {
            (row.payee, row.site_id, row.unit_id) == (household, terms.site_id, terms.unit_id)
        })
        .map_or(LaborCompensation::UnpaidFamily, |row| row.compensation)
}

/// The pay of `hours` at `compensation`: a wage's rate times the hours, nothing otherwise.
fn pay_of(compensation: LaborCompensation, hours: u64) -> Result<i128, MaterialWorldError> {
    match compensation {
        LaborCompensation::Wage(rate) => rate
            .micro_units()
            .checked_mul(i128::from(hours))
            .ok_or(MaterialWorldError::Arithmetic),
        LaborCompensation::WorkingOwner | LaborCompensation::UnpaidFamily => Ok(0),
    }
}

/// The rate of an hour of `household`'s people at the workplace, and what the call standing there
/// asks an hour above it (PF10): what the weighings' book asks where the call has been weighed, or
/// the steps the call wrote of the national step of pay on that rate where it was put in the
/// period that closed. None where no call stands at the workplace, a call at another workplace
/// asking nothing here (ADR349 R4), or where its people there are paid no wage.
///
/// # Errors
/// `PayFight` or `Arithmetic` on overflow.
fn asked_rise(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    terms: &Terms,
    household: FinalDemandPrincipalId,
) -> Result<Option<(Currency, Currency)>, MaterialWorldError> {
    let (Some(call), LaborCompensation::Wage(rate)) = (
        reading.call.filter(|call| call.workplace.is_none()),
        rate_of(economy, terms, household),
    ) else {
        return Ok(None);
    };
    let rise = if let Some(ask) = reading.book.asks().get(&(terms.site_id, terms.unit_id)) {
        ask.asked_rate
            .checked_sub(rate)
            .map_err(|_| MaterialWorldError::Arithmetic)?
    } else {
        let step = babylon_material_circuit::national_pay_step(rate)
            .map_err(MaterialWorldError::PayFight)?;
        step.micro_units()
            .checked_mul(i128::from(call.asked_steps))
            .map(Currency::from_micro_units)
            .ok_or(MaterialWorldError::Arithmetic)?
    };
    Ok(Some((rate, rise)))
}

/// What the fund would pay an invited slice for a period out while the call stands (PF3, PF5): the
/// pay of its hours or what the fund has left after the current members, whichever is less,
/// counted only where PF5 would have the slice stop on it, with its households' part of its
/// group's cash and nothing yet lost. None where no call stands at the workplace (`asked`, the
/// rate there and what the call asks above it): a call at another workplace pays no strike pay
/// here (ADR349 R4).
fn offer(
    reading: &Reading<'_>,
    economy: &MonetaryCircuit,
    slice: &MemberSlice,
    household: FinalDemandPrincipalId,
    hours: u64,
    fund_left: i128,
    asked: Option<(Currency, Currency)>,
) -> Result<Option<i128>, MaterialWorldError> {
    let Some((rate, rise)) = asked else {
        return Ok(None);
    };
    let pay = pay_of(LaborCompensation::Wage(rate), hours)?;
    let offered = pay.min(fund_left);
    if offered <= 0 {
        return Ok(None);
    }
    let cash = economy
        .book
        .cash(AccountId::Household(household))
        .map_or(0, Currency::micro_units)
        .max(0);
    let group = pay_fight::group_households(reading.state, household).unwrap_or(slice.households);
    let parts = shares::cumulative_floor_shares(
        u128::try_from(cash).map_err(|_| MaterialWorldError::Arithmetic)?,
        &[slice.households],
        slice.households.max(group),
    )
    .ok_or(MaterialWorldError::Arithmetic)?;
    let slice_cash = i128::try_from(parts.parts[0]).map_err(|_| MaterialWorldError::Arithmetic)?;
    let stops = babylon_material_circuit::household_stops(&HouseholdWeighing {
        rise: rise.max(Currency::from_micro_units(0)),
        cash: Currency::from_micro_units(slice_cash),
        fund_pay: Currency::from_micro_units(offered),
        goes_without: GoesWithout::No,
        hours,
        rate,
        cost_within_year: Currency::from_micro_units(0),
    })
    .map_err(MaterialWorldError::PayFight)?;
    Ok((stops == Stoppage::Stops).then_some(offered))
}

/// The receipt that names what the fund would pay an invited slice: a digest of the period, the
/// slice and the money.
fn offer_receipt(period: u64, member: OrganizationMemberId, money: i128) -> [u8; 32] {
    let mut bytes = b"babylon.org-strike-pay-offer.v1\0".to_vec();
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.extend_from_slice(&member.to_bytes());
    bytes.extend_from_slice(&money.to_be_bytes());
    content_digest::sha256_of(&bytes)
}

/// What the fund paid each member at the period's opening (PF3): a payment to a household that is
/// a member whole is that member's; a payment to a group with slices at the workplace where the
/// call stood when the payment was ordered, the one asked in the weighings' book as the period
/// opened (ADR349 R4), is split over its slices there by their households. In member, period and
/// receipt order.
fn strike_pay(
    reading: &Reading<'_>,
    terms: &Terms,
) -> Result<Vec<OrganizationBrought>, MaterialWorldError> {
    let Some(book) = &reading.opening.organization else {
        return Ok(Vec::new());
    };
    let organization = reading.config.controlled_actor_id;
    let asks = reading.book.asks();
    let groups = slices_at(reading, |site_id, unit_id| {
        asks.contains_key(&(site_id, unit_id))
    });
    let mut rows = Vec::new();
    for payment in reading
        .receipts
        .fund_payments
        .iter()
        .filter(|row| row.order.organization == terms.organization)
    {
        let household = payment.order.household.as_bytes();
        let whole = OrganizationMemberId::derive(organization, household);
        let paid: Vec<(OrganizationMemberId, i128)> = if book.roster.member(whole).is_some() {
            vec![(whole, payment.order.amount.micro_units())]
        } else if let Some(slices) = groups.get(&household) {
            slices
                .iter()
                .map(|(member, _)| *member)
                .zip(split_over(payment.order.amount.micro_units(), slices)?)
                .collect()
        } else {
            Vec::new()
        };
        for (member, money) in paid.into_iter().filter(|(_, money)| *money > 0) {
            let mut bytes = b"babylon.org-strike-pay.v1\0".to_vec();
            bytes.extend_from_slice(&reading.period.to_be_bytes());
            bytes.extend_from_slice(&household);
            bytes.extend_from_slice(&payment.transfer_ordinal.to_be_bytes());
            bytes.extend_from_slice(&member.to_bytes());
            rows.push(OrganizationBrought {
                member,
                benefit: MembershipBenefit {
                    source_receipt: content_digest::sha256_of(&bytes),
                    period: reading.period,
                    kind: BenefitKind::StrikePay,
                    money_micros: money,
                },
            });
        }
    }
    rows.sort_by_key(|row| (row.member, row.benefit.period, row.benefit.source_receipt));
    Ok(rows)
}
