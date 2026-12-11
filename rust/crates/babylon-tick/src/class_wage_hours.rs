//! The hours each household received through wages in one period (ADR322 H1), read fresh by the
//! recorded-labor ledger from that period's own opening.
//!
//! The ledger is opened at the period's opening, every stock and every purse not measured, and folded
//! over the one period twice: once in hours of work and once in units of opening stock. What reached a
//! household is split by the money that paid for it: its wages, its other revenue, or money it held at
//! the opening, whose kind is not recorded. Nothing is carried from a past period, so the reading needs
//! no stored state; every hour held in stock or paid with money from before the period is unknown,
//! never zero, and is counted apart so a reader knows the hours through wages are a lower bound.
//!
//! An agency's paid visit is a household's own hours for the agency's wage, and it makes no good. The
//! fold is given no agency rows: the visit's hours would only enter and leave the book, so nothing a
//! household received moves without them. The wage is followed as a wage like any other. The hours
//! the household attended are counted apart as `visited`, so the reader can set them beside the hours
//! its wages brought back.

use babylon_material_circuit::{
    AgencyObservationFundingReceipt, FinalDemandPrincipalId, LocalRetailFulfillmentReceipt,
    MaterialCatalog, MaterialCircuitState, MaterialCircuitTransition, OutboundOrderId,
    ServicePerformanceReceipt,
};
use babylon_recorded_labor::{
    self as labor, Carry, ClaimError, ClaimHours, Handed, LaborNode, LaborReceiptFamily, Paid,
    PeriodView, Purses, ReceiptView, RecordedLaborError, MICROS_PER_HOUR,
};
use std::collections::BTreeMap;

/// One household's hours back through wages this period, with what the figure cannot see.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WageHours {
    /// Micro-hours in what reached the household that came through wages.
    pub commanded: u128,
    /// Micro-hours in what reached it paid with money held at the period's opening, of no recorded kind.
    pub unknown: u128,
    /// Micro-units of stock held at the period's opening that reached it paid with wages or with money
    /// of no recorded kind: their hours were never measured (ADR317, ruling 18).
    pub unmeasured_units: u128,
    /// Micro-hours the household gave on agencies' paid visits: hours for a wage on a clock that no
    /// workplace keeps. The fold does not follow them, so they stand beside what it read.
    pub visited: u128,
}

/// Every household's hours back through wages, by principal; a household that received nothing is absent.
pub type HouseholdWageHours = BTreeMap<FinalDemandPrincipalId, WageHours>;

/// Closed refusals of the wage-hours reading.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WageHoursError {
    /// The ledger refused the period.
    Ledger(RecordedLaborError),
    /// The purses could not follow the period's money, or do not match its book.
    Claim(ClaimError),
    /// The two folds handed over different moves.
    RunsDiffer,
    /// Goods reached a household by no order of the period.
    Unordered,
}

/// Read every household's hours back through wages in the period `before` closed into `transition`.
///
/// # Errors
/// Refuses a period the ledger or the purses refuse, and a hand-over to a household that no order
/// paid for.
pub fn read_wage_hours(
    catalog: &MaterialCatalog,
    before: &MaterialCircuitState,
    transition: &MaterialCircuitTransition,
) -> Result<HouseholdWageHours, WageHoursError> {
    let view = view_of(before, transition);
    let fold = |carry| {
        let book = labor::opening_book(catalog, before, carry).map_err(WageHoursError::Ledger)?;
        labor::fold_period(&book, catalog, &view, carry).map_err(WageHoursError::Ledger)
    };
    let hours = fold(Carry::Hours)?;
    let units = fold(Carry::OpeningUnits)?;
    let mut purses = Purses::open(before).map_err(WageHoursError::Claim)?;
    let paid = purses
        .follow(&transition.money_transfers)
        .map_err(WageHoursError::Claim)?;
    purses
        .check(&transition.state)
        .map_err(WageHoursError::Claim)?;
    let orders = Orders {
        fulfillments: &transition.local_fulfillments,
        services: &transition.service_performance,
    };
    let mut result = by_household(orders, &paid, &hours.handed, &units.handed)?;
    add_visits(&mut result, &transition.agency_attendance)?;
    Ok(result)
}

/// The period's receipts that name the order behind a hand-over to a household.
#[derive(Clone, Copy)]
pub(crate) struct Orders<'a> {
    pub(crate) fulfillments: &'a [LocalRetailFulfillmentReceipt],
    pub(crate) services: &'a [ServicePerformanceReceipt],
}

/// The two runs' hand-overs into household stock, split by the money that paid for each.
fn by_household(
    orders: Orders<'_>,
    paid: &Paid,
    hours: &[Handed],
    units: &[Handed],
) -> Result<HouseholdWageHours, WageHoursError> {
    if hours.len() != units.len() {
        return Err(WageHoursError::RunsDiffer);
    }
    let mut result = HouseholdWageHours::new();
    for (hours, units) in hours.iter().zip(units) {
        if (hours.receipt, hours.from, hours.to, hours.quantity)
            != (units.receipt, units.from, units.to, units.quantity)
        {
            return Err(WageHoursError::RunsDiffer);
        }
        let LaborNode::HouseholdStock { household, .. } = hours.to else {
            continue;
        };
        let mix = paid
            .get(&order_of(orders, hours)?)
            .ok_or(WageHoursError::Claim(ClaimError::Unpaid))?;
        let split = |amount| labor::split_hours(amount, mix).map_err(WageHoursError::Claim);
        let in_hours = split(hours.basis.recorded_micro_hours)?;
        let in_units = split(units.basis.recorded_micro_hours)?;
        let row = result
            .entry(FinalDemandPrincipalId::from_bytes(household.0))
            .or_default();
        add(&mut row.commanded, in_hours.work)?;
        add(&mut row.unknown, in_hours.not_recorded)?;
        add(&mut row.unmeasured_units, through_wages(in_units)?)?;
    }
    Ok(result)
}

/// The opening units that wages, or money that may have been wages, paid for.
fn through_wages(units: ClaimHours) -> Result<u128, WageHoursError> {
    units
        .work
        .checked_add(units.not_recorded)
        .ok_or(WageHoursError::Claim(ClaimError::Arithmetic))
}

/// Add the hours each household attended on the agencies' visits; a visit no one attended adds none.
pub(crate) fn add_visits(
    result: &mut HouseholdWageHours,
    visits: &[AgencyObservationFundingReceipt],
) -> Result<(), WageHoursError> {
    for visit in visits {
        if visit.attended_hours == 0 {
            continue;
        }
        let hours = u128::from(visit.attended_hours)
            .checked_mul(MICROS_PER_HOUR)
            .ok_or(WageHoursError::Claim(ClaimError::Arithmetic))?;
        let row = result.entry(visit.input.principal_id).or_default();
        add(&mut row.visited, hours)?;
    }
    Ok(())
}

fn add(total: &mut u128, amount: u128) -> Result<(), WageHoursError> {
    *total = total
        .checked_add(amount)
        .ok_or(WageHoursError::Claim(ClaimError::Arithmetic))?;
    Ok(())
}

/// The order whose money paid for what a hand-over brought to a household: its receipt's own.
pub(crate) fn order_of(
    orders: Orders<'_>,
    handed: &Handed,
) -> Result<OutboundOrderId, WageHoursError> {
    let ordinal = handed.receipt.ordinal;
    match handed.receipt.family {
        LaborReceiptFamily::LocalFulfillments => orders
            .fulfillments
            .get(ordinal)
            .map(|row| OutboundOrderId::LocalFinalDemand(row.order_id)),
        LaborReceiptFamily::ServicePerformance => orders
            .services
            .get(ordinal)
            .map(|row| OutboundOrderId::Service(row.order_id)),
        _ => None,
    }
    .ok_or(WageHoursError::Unordered)
}

/// The view of the period: the state before, the transition's own receipts, no agency.
pub(crate) fn view_of<'a>(
    before: &'a MaterialCircuitState,
    transition: &'a MaterialCircuitTransition,
) -> PeriodView<'a> {
    PeriodView {
        period: before.period,
        before,
        after: &transition.state,
        receipts: ReceiptView {
            aid: &transition.aid,
            collections: &transition.collections,
            agency: &[],
            installation: &transition.installation,
            equipment_wear: &transition.equipment_wear,
            maintenance: transition.maintenance.as_ref(),
            production: &transition.production,
            dispatches: &transition.dispatches,
            losses: &transition.losses,
            arrivals: &transition.arrivals,
            handling: &transition.handling,
            local_fulfillments: &transition.local_fulfillments,
            local_transfers: &transition.local_transfers,
            procurement: &transition.procurement,
            service_outputs: &transition.service_outputs,
            service_performance: &transition.service_performance,
            household_services: &transition.household_services,
            household_wants: &transition.household_wants,
            household_consumption: &transition.household_consumption,
        },
    }
}

#[cfg(test)]
#[path = "class_wage_hours_tests.rs"]
mod tests;
