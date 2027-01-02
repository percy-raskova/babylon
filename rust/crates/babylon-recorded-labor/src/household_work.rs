//! Household hours that leave the book without a good: observations of an agency and the organizer's
//! cash collection; and the members' work on common land, whose hours stay in the food. All read the view of one period.
use crate::book::{Frame, Result};
use crate::model::{
    LaborDisposition, LaborNode, LaborReceiptFamily, ReceiptRef, RecordedLaborError,
};
use crate::view::PeriodView;
use babylon_material_circuit::{
    CircuitAccounting, HouseholdServiceReceipt, HouseholdTimeAccounting,
};

/// Hours a household gave to an agency leave the book.
///
/// # Errors
/// A receipt that does not match the stock, or an arithmetic overflow: `RecordedLaborError`.
pub fn agency_observations(frame: &mut Frame, view: &PeriodView<'_>) -> Result<()> {
    for (ordinal, row) in view.receipts.agency.iter().enumerate() {
        let basis = frame.direct(
            LaborNode::household_work(row.principal_id, row.labor_unit_id),
            LaborNode::sink(LaborDisposition::AgencyObservation),
            row.hours,
            ReceiptRef::new(LaborReceiptFamily::AgencyPaid, ordinal),
        )?;
        frame.release_basis(basis)?;
    }
    Ok(())
}

/// The cash gift consumes an identified household contribution without creating a carried good.
///
/// # Errors
/// A receipt that does not match the stock, or an arithmetic overflow: `RecordedLaborError`.
pub fn collections(frame: &mut Frame, view: &PeriodView<'_>) -> Result<()> {
    let mismatch = RecordedLaborError::ReceiptMismatch("collections");
    let row = match view.receipts.collections {
        [] => return Ok(()),
        [row] => row,
        _ => return Err(mismatch),
    };
    row.validate().map_err(|_| mismatch)?;
    if row.period != view.period {
        return Err(mismatch);
    }
    let CircuitAccounting::Monetary(e) = &view.after.accounting else {
        return Err(mismatch);
    };
    let HouseholdTimeAccounting::Modeled(book) = &e.household_time else {
        return Err(mismatch);
    };
    let Some(usage) = row.contribution_use() else {
        return Ok(());
    };
    let index = book
        .contributions
        .binary_search_by_key(&usage.use_id, |actual| actual.contribution.use_id)
        .map_err(|_| mismatch)?;
    let actual = &book.contributions[index];
    if actual.period != row.period || actual.contribution != usage {
        return Err(mismatch);
    }
    let basis = frame.direct(
        LaborNode::household_work(row.donor, row.labor_unit_id),
        LaborNode::sink(LaborDisposition::OrganizerCashCollection),
        usage.hours,
        ReceiptRef::new(LaborReceiptFamily::Collections, 0),
    )?;
    frame.release_basis(basis)
}

/// The members' work on common land is in the food it grew, which each household takes into its stock (ADR441). Their
/// work at a service, like care, is used as it is given.
///
/// # Errors
/// A harvest of another period, or an arithmetic overflow: `RecordedLaborError`.
pub fn common_harvests(frame: &mut Frame, view: &PeriodView<'_>) -> Result<()> {
    for (ordinal, row) in view.receipts.common_harvests.iter().enumerate() {
        if row.period != view.period {
            return Err(RecordedLaborError::ReceiptMismatch("common harvests"));
        }
        let is_row = |service: &HouseholdServiceReceipt| {
            (service.principal_id, service.good_id, service.unit_id)
                == (row.household, row.good_id, row.unit_id)
        };
        if view.receipts.household_services.iter().any(is_row) {
            let basis = frame.direct(
                LaborNode::common_land(row.good_id, row.unit_id),
                LaborNode::sink(LaborDisposition::HouseholdServiceUse),
                row.hours,
                ReceiptRef::new(LaborReceiptFamily::CommonHarvests, ordinal),
            )?;
            frame.release_basis(basis)?;
            continue;
        }
        let stock = LaborNode::household(row.household, row.good_id, row.unit_id);
        let basis = frame.direct(
            LaborNode::common_land(row.good_id, row.unit_id),
            stock,
            row.hours,
            ReceiptRef::new(LaborReceiptFamily::CommonHarvests, ordinal),
        )?;
        frame.credit(stock, row.quantity, basis)?;
    }
    Ok(())
}
