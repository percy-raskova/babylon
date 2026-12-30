//! The county's law on the tick (ADR364 R9 to R11; elections and government design D.2 to D.6,
//! F.3 step 5).
//!
//! A bill a seat moves in period N waits in the county's government; at the county's step of N+1
//! the body votes it seat by seat on the Commission as it then stands, the roll call is news, and a
//! bill the body enacts is a row of the county's law in force from N+2. The county's step of a
//! period applies the rows in force in the next one, whose opening it writes:
//!
//! - The order when short: while a row of it is in force the step sets what the county's debt
//!   book protects, and the county's own rule (`DebtBook::choose`) is not called.
//! - The county pay floor: every workplace the county's account funds with an operating grant
//!   whose wage rows are under the floor has its grant raised by exactly those rows' hours on the
//!   rolls times their rise, and the weighings of the same close write it a rate order at the
//!   floor for the next opening. A cut an employer made at the close (PF4) leaves the row under the
//!   floor again, and the next opening restores it. The floor composes with the weighings' own
//!   rate orders by the higher.
//! - A private pay floor is void from the day it passes: a row of Michigan preempts it.
//! - County relief: while a row of it is in force, the county's relief session of the period pays
//!   each unit of relief at the row's price where that is above the unit price, so the lines it
//!   announces, which the households are paid at the next opening, carry the raise, and the
//!   county's money bounds them as it bounds every line (the Director's ruling of 19 December
//!   2026, that a county race is winnable through county relief). The count of the period reads
//!   the same price as what the county's relief pays a household.
//!
//! A play in which no seat moves a bill keeps no law, and none of this reads anything.

use babylon_kernel::currency::Currency;
use babylon_material_circuit::{
    AccountId, CircuitAccounting, DebtOrder, LaborCompensation, MaterialCircuitState,
    MonetaryCircuit, PeriodOrders, PublicAccountId, PublicAllocation, PublicTransferTreatment,
    RateOrder, SiteId, UnitId,
};
use babylon_practice_contract::{
    Body, CountyDebtOrder, CountyGovernment, CountyGovernmentTerms, CountyLapsedMotion,
    CountyMotion, CountyReviewConfig, CountyRollCall, DecisionKind, EventDecision, EventError,
    EventId, LapseReason, LawJurisdiction, LawRegister, LawScope, LawStatus, LawValue, Lever,
    OrganizerConfig, OrganizerPeriodJournalEntries, PerceivedThreat, PeriodEventsError,
    StreetPolicing,
};

use std::borrow::Cow;

use super::county_government::{self, GovernmentEvents};
use super::county_review::{self, CountyReviewRegisterError};
use super::MaterialWorldError;

/// The bill the organizer's period moved, as the county receives it: the motion its journal
/// records for `period`, moved by the organization the campaign controls. None where the period
/// moved nothing.
#[must_use]
pub(super) fn period_motion(
    organizer: Option<&OrganizerConfig>,
    entries: Option<&OrganizerPeriodJournalEntries>,
    period: u64,
) -> Option<CountyMotion> {
    let (organizer, entries) = (organizer?, entries?);
    let motion = entries
        .motion
        .as_ref()
        .filter(|_| entries.period == period)?;
    Some(CountyMotion {
        moved_period: period,
        mover: organizer.controlled_actor_id,
        receipt_id: motion.receipt_id,
        bill: motion.bill.clone(),
    })
}

/// The county's government after its law's step in `period`: the motion waiting from an earlier
/// period is voted on the body as it stands, and a bill enacted joins the county's rows; then
/// `motion`, moved in this period, waits for the next. Without a government and a motion nothing is
/// kept; a motion where the county has kept no government is received by the Commission as it
/// stands.
///
/// A motion whose mover holds no seat on the body as it stands after this period's seating lapses
/// (design D.3): the waiting one gets no roll call, the period's own does not wait, nothing of
/// either is enacted, and the county keeps the period's lapses in place of any earlier ones.
///
/// # Errors
///
/// `Government` for a motion in a game without the Commission's terms, a motion of another
/// period or of a row that is not the county's or not in force two periods after it, a motion
/// waiting from this period or a later one, or a row the register refuses.
pub(super) fn hold_law(
    terms: Option<&CountyGovernmentTerms>,
    government: Option<CountyGovernment>,
    motion: Option<CountyMotion>,
    period: u64,
) -> Result<Option<CountyGovernment>, MaterialWorldError> {
    let refused = || MaterialWorldError::from(CountyReviewRegisterError::Government);
    let mut government = match (government, &motion) {
        (None, None) => return Ok(None),
        (Some(government), _) => government,
        (None, Some(_)) => {
            let terms = terms.ok_or_else(refused)?;
            CountyGovernment::standing(county_government::standing_body(terms, period)?)
        }
    };
    let mut lapsed = Vec::new();
    let mut seated_or_lapsed = |motion: CountyMotion, body: &Body| {
        if body.seats_held_by(motion.mover) > 0 {
            return Some(motion);
        }
        lapsed.push(CountyLapsedMotion {
            lapsed_period: period,
            motion,
            reason: LapseReason::MoverHoldsNoSeat,
        });
        None
    };
    if let Some(waiting) = government.law.motion.take() {
        if waiting.moved_period >= period {
            return Err(refused());
        }
        let terms = terms.ok_or_else(refused)?;
        if let Some(waiting) = seated_or_lapsed(waiting, &government.body) {
            let roll_call =
                government
                    .body
                    .roll_call(&waiting.bill, waiting.mover, terms.incumbents)?;
            if roll_call.enacted() {
                let mut rows = government.law.enacted.clone();
                rows.push(waiting.bill.clone());
                government.law.enacted = LawRegister::new(rows).map_err(|_| refused())?.rows;
            }
            government.law.roll_call = Some(CountyRollCall {
                voted_period: period,
                motion: waiting,
                roll_call,
            });
        }
    }
    if let Some(motion) = motion {
        let from = period.checked_add(2).ok_or_else(refused)?;
        let of_county = motion.bill.jurisdiction == government.body.jurisdiction;
        if motion.moved_period != period || !of_county || motion.bill.effective.from != from {
            return Err(refused());
        }
        government.law.motion = seated_or_lapsed(motion, &government.body);
    }
    if !lapsed.is_empty() {
        government.law.lapsed = lapsed;
    }
    Ok(Some(government))
}

/// The register the county's rows are weighed under: the Observed rows above the county and the
/// rows its body enacted. Readers weigh a row's status under it, as the county's step does.
///
/// # Errors
///
/// The register's refusals.
pub fn register_of(
    government: Option<&CountyGovernment>,
) -> Result<LawRegister, MaterialWorldError> {
    let mut rows = county_government::law_in_force()?.rows;
    if let Some(government) = government {
        rows.extend(government.law.enacted.iter().cloned());
    }
    Ok(LawRegister::new(rows)?)
}

/// The order a short county pays in during `period`, where a row of the county's law sets it: the
/// row in force that took effect last, and of two from one period the later in the register's
/// order. None where no row is in force.
///
/// # Errors
///
/// The register's refusals.
pub(crate) fn order_in_force(
    government: Option<&CountyGovernment>,
    period: u64,
) -> Result<Option<CountyDebtOrder>, MaterialWorldError> {
    let Some(held) = government.filter(|held| !held.law.enacted.is_empty()) else {
        return Ok(None);
    };
    let register = register_of(Some(held))?;
    let mut last: Option<(u64, CountyDebtOrder)> = None;
    for row in &held.law.enacted {
        let LawValue::DebtOrder(value) = row.value else {
            continue;
        };
        let in_force = register.status_at(row, period)? == Some(LawStatus::InForce);
        if in_force && last.is_none_or(|(from, _)| row.effective.from >= from) {
            last = Some((row.effective.from, value));
        }
    }
    Ok(last.map(|(_, value)| value))
}

/// How the police of `county` go after the street during `period`, where a row of the county's law sets it (ADR492):
/// the row in force that took effect last, and of two from one period the later in the register's order. None where no
/// row is in force.
///
/// # Errors
///
/// The register's refusals.
pub(crate) fn policing_in_force(
    government: &CountyGovernment,
    county: LawJurisdiction,
    period: u64,
) -> Result<Option<StreetPolicing>, MaterialWorldError> {
    let mut last: Option<(u64, StreetPolicing)> = None;
    let mut register = None;
    for row in &government.law.enacted {
        let LawValue::Policing(value) = row.value else {
            continue;
        };
        if row.jurisdiction != county {
            continue;
        }
        if register.is_none() {
            register = Some(register_of(Some(government))?);
        }
        let status = match &register {
            Some(register) => register.status_at(row, period)?,
            None => None,
        };
        if status == Some(LawStatus::InForce)
            && last.is_none_or(|(from, _)| row.effective.from >= from)
        {
            last = Some((row.effective.from, value));
        }
    }
    Ok(last.map(|(_, value)| value))
}

/// The county pay floor in `period`, in millionths of a dollar an hour: the highest of the county's
/// floors in force for its own workers (design D.4). None where none is.
///
/// # Errors
///
/// The register's refusals.
pub(crate) fn floor_in_force(
    government: Option<&CountyGovernment>,
    county: [u8; 5],
    period: u64,
) -> Result<Option<i128>, MaterialWorldError> {
    let Some(held) = government.filter(|held| {
        held.law
            .enacted
            .iter()
            .any(|row| row.lever == Lever::CountyPayFloor)
    }) else {
        return Ok(None);
    };
    Ok(register_of(Some(held))?
        .floor_at(
            LawScope::CountyFundedWorkplaces,
            LawJurisdiction::Place(county),
            period,
        )?
        .map(|floor| floor.hourly_micros))
}

/// What one unit of the county's relief pays in `period`, in millionths of a dollar: the highest
/// of the county's rows of county relief in force (design D.4). None where none is.
///
/// # Errors
///
/// The register's refusals.
pub(crate) fn relief_in_force(
    government: Option<&CountyGovernment>,
    county: [u8; 5],
    period: u64,
) -> Result<Option<i128>, MaterialWorldError> {
    let Some(held) = government.filter(|held| {
        held.law
            .enacted
            .iter()
            .any(|row| row.lever == Lever::CountyRelief)
    }) else {
        return Ok(None);
    };
    Ok(register_of(Some(held))?.relief_unit_at(LawJurisdiction::Place(county), period)?)
}

/// The county's configuration as its relief pays in `period`: the unit price raised to the county
/// relief in force where that is higher, and the configuration as captured otherwise, so a county
/// that enacted no relief keeps every byte. The county's session pays by it, and whoever reads or
/// previews the county's relief reads it here too.
///
/// # Errors
///
/// The register's refusals.
pub fn relief_config<'config>(
    config: &'config CountyReviewConfig,
    government: Option<&CountyGovernment>,
    period: u64,
) -> Result<Cow<'config, CountyReviewConfig>, MaterialWorldError> {
    match relief_in_force(government, config.county, period)? {
        Some(unit) if unit > config.unit_price_micros => Ok(Cow::Owned(CountyReviewConfig {
            unit_price_micros: unit,
            ..config.clone()
        })),
        Some(_) | None => Ok(Cow::Borrowed(config)),
    }
}

/// One workplace and unit the floor lifts: what its operating grant rises by, the sum over its
/// wage rows of their hours on the rolls times the floor less their rate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FloorLift {
    pub(super) site_id: SiteId,
    pub(super) unit_id: UnitId,
    pub(super) grant_rise: Currency,
}

fn economy(state: &MaterialCircuitState) -> Result<&MonetaryCircuit, MaterialWorldError> {
    let CircuitAccounting::Monetary(economy) = &state.accounting else {
        return Err(CountyReviewRegisterError::Economy.into());
    };
    Ok(economy)
}

fn is_grant(
    row: &PublicAllocation,
    account: PublicAccountId,
    office: Option<PublicAccountId>,
) -> bool {
    (row.public_account == account || Some(row.public_account) == office)
        && row.treatment == PublicTransferTreatment::ProviderOperatingGrant
}

/// The workplaces and units the county pay floor `floor_micros` lifts in `state`: each one whose
/// site `account` funds with an operating grant and whose highest wage is under the floor, an
/// employer's rate being the highest of its rows' as PF4 reads it. A row is lifted by its hours on
/// the rolls in the state's period. In workplace and unit order.
///
/// # Errors
///
/// `Economy` for a state without money; `Arithmetic` on overflow.
pub(super) fn floor_lifts(
    account: PublicAccountId,
    floor_micros: i128,
    state: &MaterialCircuitState,
) -> Result<Vec<FloorLift>, MaterialWorldError> {
    let economy = economy(state)?;
    let office = economy.financial.city_office(account);
    let funded = |site: SiteId| {
        economy
            .financial
            .public_allocations
            .iter()
            .any(|row| is_grant(row, account, office) && row.recipient == AccountId::Site(site))
    };
    let mut places: Vec<(SiteId, UnitId)> = economy
        .employment
        .iter()
        .filter(|terms| matches!(terms.compensation, LaborCompensation::Wage(_)))
        .filter(|terms| funded(terms.site_id))
        .map(|terms| (terms.site_id, terms.unit_id))
        .collect();
    places.sort();
    places.dedup();
    let mut lifts = Vec::new();
    for (site_id, unit_id) in places {
        let mut highest = i128::MIN;
        let mut rise = 0_i128;
        for terms in economy
            .employment
            .iter()
            .filter(|terms| (terms.site_id, terms.unit_id) == (site_id, unit_id))
        {
            let LaborCompensation::Wage(rate) = terms.compensation else {
                continue;
            };
            let rate = rate.micro_units();
            highest = highest.max(rate);
            let hours = economy
                .member_labor
                .iter()
                .filter(|row| row.member_id == terms.member_id && row.period == state.period)
                .try_fold(0_u64, |sum, row| sum.checked_add(row.available_hours))
                .ok_or(CountyReviewRegisterError::Arithmetic)?;
            let row_rise = floor_micros
                .checked_sub(rate)
                .and_then(|gap| gap.checked_mul(i128::from(hours)))
                .ok_or(CountyReviewRegisterError::Arithmetic)?;
            rise = rise
                .checked_add(row_rise)
                .ok_or(CountyReviewRegisterError::Arithmetic)?;
        }
        if highest < floor_micros {
            lifts.push(FloorLift {
                site_id,
                unit_id,
                grant_rise: Currency::from_micro_units(rise),
            });
        }
    }
    Ok(lifts)
}

/// Raise the operating grant `account` pays each lifted workplace by its lifts' rise: the first
/// grant row of that site in the rows' order takes the whole rise.
///
/// # Errors
///
/// `Economy` for a state without money or a lifted site with no grant row; `Arithmetic` on
/// overflow.
pub(super) fn raise_grants(
    account: PublicAccountId,
    lifts: &[FloorLift],
    state: &mut MaterialCircuitState,
) -> Result<(), MaterialWorldError> {
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(CountyReviewRegisterError::Economy.into());
    };
    let office = economy.financial.city_office(account);
    for lift in lifts {
        let row = economy
            .financial
            .public_allocations
            .iter_mut()
            .find(|row| {
                is_grant(row, account, office) && row.recipient == AccountId::Site(lift.site_id)
            })
            .ok_or(CountyReviewRegisterError::Economy)?;
        row.amount_per_period = row
            .amount_per_period
            .checked_add(lift.grant_rise)
            .map_err(|_| CountyReviewRegisterError::Arithmetic)?;
        // The county funds the rise once. Its transfer and the office's
        // grant describe the two legs of the same wage obligation.
        if row.public_account != account {
            let city = row.public_account;
            let amount = row.amount_per_period;
            let transfer = economy
                .financial
                .public_allocations
                .iter_mut()
                .find(|r| {
                    r.public_account == account
                        && r.treatment == PublicTransferTreatment::CityOfficeGrant
                        && r.recipient == AccountId::Public(city)
                })
                .ok_or(CountyReviewRegisterError::Economy)?;
            transfer.amount_per_period = amount;
        }
    }
    Ok(())
}

/// The orders of the opening of `period` with the floor's rate at each lifted workplace and unit:
/// where the weighings already wrote a rate there, the higher of the two stands. None where the
/// weighings wrote nothing and the floor lifts nothing.
///
/// # Errors
///
/// `Wire` for orders of another period.
pub(super) fn floor_orders(
    orders: Option<PeriodOrders>,
    lifts: &[FloorLift],
    floor_micros: i128,
    period: u64,
) -> Result<Option<PeriodOrders>, MaterialWorldError> {
    if lifts.is_empty() {
        return Ok(orders);
    }
    let mut orders = orders.unwrap_or_else(|| PeriodOrders::none(period));
    if orders.period != period {
        return Err(MaterialWorldError::Wire);
    }
    let floor = Currency::from_micro_units(floor_micros);
    for lift in lifts {
        let key = (lift.site_id, lift.unit_id);
        match orders
            .rates
            .iter_mut()
            .find(|order| (order.site_id, order.unit_id) == key)
        {
            Some(order) => {
                if order.rate.micro_units() < floor_micros {
                    order.rate = floor;
                }
            }
            None => orders.rates.push(RateOrder {
                site_id: lift.site_id,
                unit_id: lift.unit_id,
                rate: floor,
            }),
        }
    }
    orders
        .rates
        .sort_by_key(|order| (order.site_id, order.unit_id));
    Ok(Some(orders))
}

/// What the county protects when short at the next opening: the order a row of its law sets
/// (`law`), without calling the county's own rule; else, where City PD documented a `threat`, the
/// county's own choice (ADR362 R6). Without a debt book nothing changes.
///
/// # Errors
///
/// `Economy` for a state without money; `Arithmetic` on overflow.
pub(super) fn hold_debt_order(
    account: PublicAccountId,
    law: Option<CountyDebtOrder>,
    threat: Option<PerceivedThreat>,
    state: &mut MaterialCircuitState,
) -> Result<(), MaterialWorldError> {
    let Some(order) = law else {
        return match threat {
            Some(threat) => county_review::choose_debt_order(account, threat, state),
            None => Ok(()),
        };
    };
    let CircuitAccounting::Monetary(economy) = &mut state.accounting else {
        return Err(CountyReviewRegisterError::Economy.into());
    };
    if let Some(book) = economy
        .financial
        .debt_books
        .iter_mut()
        .find(|book| book.account == account)
    {
        book.protects = match order {
            CountyDebtOrder::Creditors => DebtOrder::Creditors,
            CountyDebtOrder::Force => DebtOrder::Force,
        };
    }
    Ok(())
}

/// The events of the county's law in `period` from `ordinal`, read from its government as the
/// period closed (`after`): the roll call taken in the period, with the enacted bill's status as
/// the vote leaves it; each row of the county's law in its first period, in force or void; the
/// motion moved in the period, an outcome of the organizer's act `moved`, whether it waits or
/// lapsed at once; and each motion that lapsed in the period. The county administration `actor`
/// holds the vote, applies the row and records the lapse. Nothing otherwise.
///
/// # Errors
///
/// `OutcomeWithoutEventCause` for a motion with no act that moved it; the event schema's and the
/// register's refusals.
pub(crate) fn law_events(
    after: Option<&CountyGovernment>,
    period: u64,
    actor: u64,
    ordinal: u32,
    moved: Option<EventId>,
) -> Result<GovernmentEvents, PeriodEventsError> {
    let mut filed = GovernmentEvents::default();
    let Some(government) = after.filter(|government| !government.law.is_empty()) else {
        return Ok(filed);
    };
    let law = &government.law;
    let register = register_of(Some(government)).map_err(|_| EventError::InputMismatch)?;
    let next = |filed: &GovernmentEvents| {
        u32::try_from(filed.events.len())
            .ok()
            .and_then(|count| ordinal.checked_add(count))
            .ok_or(EventError::Arithmetic)
    };
    if let Some(record) = law
        .roll_call
        .as_ref()
        .filter(|record| record.voted_period == period)
    {
        let status = if record.roll_call.enacted() {
            register
                .status_at(&record.motion.bill, period)
                .map_err(|_| EventError::InputMismatch)?
        } else {
            None
        };
        let events = babylon_practice_contract::county_roll_call_events(
            record,
            status,
            actor,
            next(&filed)?,
        )?;
        filed.events.extend(events);
        filed.decisions.push(EventDecision::from_body(
            record.digest(),
            DecisionKind::CountyRollCall,
            record,
        )?);
    }
    for row in law
        .enacted
        .iter()
        .filter(|row| row.effective.from == period)
    {
        let status = register
            .status_at(row, period)
            .map_err(|_| EventError::InputMismatch)?
            .ok_or(EventError::InputMismatch)?;
        let digest = row.id().map_err(|_| EventError::InputMismatch)?.0;
        let events = babylon_practice_contract::county_law_events(
            row,
            status,
            actor,
            period,
            next(&filed)?,
        )?;
        filed.events.extend(events);
        filed.decisions.push(EventDecision::from_body(
            digest,
            DecisionKind::CountyLaw,
            row,
        )?);
    }
    let lapsed: Vec<&CountyLapsedMotion> = law
        .lapsed
        .iter()
        .filter(|lapse| lapse.lapsed_period == period)
        .collect();
    // The period's own motion is news whether it waits for its vote or lapsed at once.
    let moved_now = law
        .motion
        .iter()
        .chain(lapsed.iter().map(|lapse| &lapse.motion))
        .find(|motion| motion.moved_period == period);
    if let Some(motion) = moved_now {
        let moved = moved.ok_or(EventError::OutcomeWithoutEventCause)?;
        filed
            .events
            .extend(babylon_practice_contract::county_motion_events(
                motion,
                moved,
                next(&filed)?,
            )?);
    }
    for lapse in lapsed {
        let events =
            babylon_practice_contract::county_motion_lapsed_events(lapse, actor, next(&filed)?)?;
        filed.events.extend(events);
        filed.decisions.push(EventDecision::from_body(
            lapse.digest(),
            DecisionKind::CountyMotionLapsed,
            lapse,
        )?);
    }
    Ok(filed)
}
