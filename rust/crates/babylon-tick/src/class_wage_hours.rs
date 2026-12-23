//! The hours each household received through wages in one period (ADR322 H1), read by the recorded-labor
//! ledger the class layer carries from period to period (`ClassHoursRegister`; PER-412).
//!
//! The ledger's book was opened once, at the campaign's opening, at the hours each stock's catalog recipe
//! takes, and its purses with every household's money of no recorded kind; each period folds the book over
//! the period in hours of work and keeps the closing book, and the purses follow the period's money, so
//! money paid as wages keeps its kind after the period it was paid in. What reached a household is split by
//! the money that paid for it: its wages, its other revenue, or money it held at the opening, whose kind is
//! not recorded. A second fold, in units of the stock held at the period's own opening, counts how much of
//! what reached a household was already in stock when the period opened.
//!
//! Each period also ages every household's window of its last `WINDOW_PERIODS` periods: the hours that came
//! back to it through wages and the wages it was paid, by any employer, so the class reading can set a
//! workplace's wages of the period against the hours a dollar of the household's wages brought back over
//! the window.
//!
//! An agency's paid visit is a household's own hours for the agency's wage, and it makes no good. The
//! fold is given no agency rows: the visit's hours would only enter and leave the book, so nothing a
//! household received moves without them. The wage is followed as a wage like any other. The hours
//! the household attended are counted apart as `visited`, so the reader can set them beside the hours
//! its wages brought back.

use crate::capital_reading::{self, SiteCapital};
use crate::material_world::{self, ClassHoursError, ClassHoursRegister, WageSlice};
use crate::profit_rate::ProfitRateError;
use babylon_material_circuit::{
    AccountId, AgencyObservationFundingReceipt, FinalDemandPrincipalId,
    LocalRetailFulfillmentReceipt, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, MoneyTransferReceipt, OutboundOrderId, ServicePerformanceReceipt,
    SiteId, WageAccrualReceipt,
};
use babylon_recorded_labor::{
    self as labor, Book, Carry, ClaimError, ClaimHours, Handed, LaborEdge, LaborNode,
    LaborReceiptFamily, Paid, PeriodView, Purses, ReceiptView, RecordedLaborError, MICROS_PER_HOUR,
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
    /// of no recorded kind: their hours are the carried book's, not the period's own work (ADR317,
    /// ruling 18).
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
    /// A wage accrued below zero.
    NegativeWage,
    /// A household's window left its range.
    Window(ClassHoursError),
    /// The workplaces' hours of capital could not be read from the ledger's fold.
    Capital(Box<ProfitRateError>),
}

/// Each household's window totals this period: the hours back through wages and the wages of its last
/// `WINDOW_PERIODS` periods, this one included. A household with no window is absent.
pub type HouseholdWindows = BTreeMap<FinalDemandPrincipalId, WageSlice>;

/// One period read by the carried ledger.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClassHoursReading {
    /// Every household's hours back through wages this period, with its agencies' visits.
    pub households: HouseholdWageHours,
    /// Every household's window totals after this period.
    pub windows: HouseholdWindows,
    /// Every producing workplace's hours of the period, from the same fold.
    pub capital: BTreeMap<SiteId, SiteCapital>,
}

/// Read the period `before` closed into `transition` from the class layer's `ledger` as the period opened:
/// the period's reading and the ledger as it closed. The ledger is not changed.
///
/// # Errors
/// Refuses a period the ledger or the purses refuse, a hand-over to a household that no order paid for, a
/// wage below zero, and a window total that leaves its range.
pub fn read_carried(
    catalog: &MaterialCatalog,
    ledger: &ClassHoursRegister,
    before: &MaterialCircuitState,
    transition: &MaterialCircuitTransition,
) -> Result<(ClassHoursReading, ClassHoursRegister), WageHoursError> {
    let view = view_of(before, transition);
    let mut purses = ledger.purses().clone();
    let Folded {
        mut households,
        closing,
        edges,
    } = fold_wage_hours(
        catalog,
        &view,
        &transition.money_transfers,
        ledger.book(),
        &mut purses,
    )?;
    // Before the visits are added, so what the workplaces' workers got back is what the goods held.
    let commanded = households
        .values()
        .try_fold(0_u128, |total, row| total.checked_add(row.commanded))
        .ok_or(WageHoursError::Claim(ClaimError::Arithmetic))?;
    let capital =
        capital_reading::read_sites(catalog, &view, transition, &edges, &closing, commanded)
            .map_err(|error| WageHoursError::Capital(Box::new(error)))?;
    add_visits(&mut households, &transition.agency_attendance)?;
    let slices = period_slices(&households, &transition.wage_accruals)?;
    let next =
        material_world::age_windows(ledger.windows(), &slices).map_err(WageHoursError::Window)?;
    let mut windows = HouseholdWindows::new();
    for (principal, window) in &next {
        windows.insert(*principal, window.totals().map_err(WageHoursError::Window)?);
    }
    Ok((
        ClassHoursReading {
            households,
            windows,
            capital,
        },
        ClassHoursRegister::from_parts(closing, purses, next),
    ))
}

/// Each household's slice of the period: the hours back through wages, and every wage paid to it, by a
/// workplace or by an agency.
pub(crate) fn period_slices(
    households: &HouseholdWageHours,
    wages: &[WageAccrualReceipt],
) -> Result<BTreeMap<FinalDemandPrincipalId, WageSlice>, WageHoursError> {
    let mut slices: BTreeMap<FinalDemandPrincipalId, WageSlice> = BTreeMap::new();
    for (principal, hours) in households {
        if hours.commanded > 0 {
            slices.entry(*principal).or_default().back_work = hours.commanded;
        }
    }
    for row in wages {
        let AccountId::Household(payee) = row.payee else {
            continue;
        };
        let amount =
            u128::try_from(row.amount.micro_units()).map_err(|_| WageHoursError::NegativeWage)?;
        add(&mut slices.entry(payee).or_default().wages, amount)?;
    }
    Ok(slices)
}

/// Every household's hours back through wages in one period, folded from `book` (the hours each stock
/// held at the period's opening) with `purses` (each household's money by kind at the opening). The purses
/// follow the period's money; the closing book is returned so a caller can carry both to the next period.
/// Agencies' visits are not added.
///
/// # Errors
/// Refuses a period the ledger or the purses refuse, and a hand-over to a household that no order
/// paid for.
pub fn read_wage_hours_from(
    catalog: &MaterialCatalog,
    view: &PeriodView<'_>,
    money_transfers: &[MoneyTransferReceipt],
    book: &Book,
    purses: &mut Purses,
) -> Result<(HouseholdWageHours, Book), WageHoursError> {
    let folded = fold_wage_hours(catalog, view, money_transfers, book, purses)?;
    Ok((folded.households, folded.closing))
}

/// One period's fold: the households' hours back through wages, the closing book, and every move of
/// hours between workplaces' stocks, machines and processes.
struct Folded {
    households: HouseholdWageHours,
    closing: Book,
    edges: Vec<LaborEdge>,
}

/// As `read_wage_hours_from`, with the fold's moves.
fn fold_wage_hours(
    catalog: &MaterialCatalog,
    view: &PeriodView<'_>,
    money_transfers: &[MoneyTransferReceipt],
    book: &Book,
    purses: &mut Purses,
) -> Result<Folded, WageHoursError> {
    let hours =
        labor::fold_period(book, catalog, view, Carry::Hours).map_err(WageHoursError::Ledger)?;
    let units_book = labor::opening_book(catalog, view.before, Carry::OpeningUnits)
        .map_err(WageHoursError::Ledger)?;
    let units = labor::fold_period(&units_book, catalog, view, Carry::OpeningUnits)
        .map_err(WageHoursError::Ledger)?;
    let paid = purses
        .follow(money_transfers)
        .map_err(WageHoursError::Claim)?;
    purses.check(view.after).map_err(WageHoursError::Claim)?;
    let orders = Orders {
        fulfillments: view.receipts.local_fulfillments,
        services: view.receipts.service_performance,
    };
    let result = by_household(orders, &paid, &hours.handed, &units.handed)?;
    Ok(Folded {
        households: result,
        closing: hours.closing,
        edges: hours.edges,
    })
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
