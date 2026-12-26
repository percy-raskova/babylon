//! Where hours end: every way they leave the book, and whether that happens where they were held.
//!
//! The money map puts a loss in the county of the workplace or household that held the hours only where the table
//! here says so. A way that isn't in the table stops every checked build, tests first, at the period that meets it.
use crate::model::{LaborDisposition as End, LaborNode, LaborReceiptFamily as Receipt};

/// Whether the place that held the hours is the place where they ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LossPlace {
    /// They ended at the household, workplace or process that held them.
    AtSource,
    /// They ended on the way, or with somebody the receipt does not place.
    Elsewhere,
}

/// The way hours end: what they end as, the kind of node that held them, and the receipt that says so.
pub type Loss = (End, &'static str, Receipt);

/// Every way hours leave the book.
pub const LOSSES: &[(Loss, LossPlace)] = &[
    (
        (
            End::HouseholdConsumption,
            "household_stock",
            Receipt::HouseholdConsumption,
        ),
        LossPlace::AtSource,
    ),
    // A household buys beyond its need at a shop of its own county, and uses it up there.
    (
        (
            End::HouseholdConsumption,
            "site_stock",
            Receipt::LocalFulfillments,
        ),
        LossPlace::AtSource,
    ),
    (
        (End::HouseholdConsumption, "work", Receipt::Handling),
        LossPlace::AtSource,
    ),
    (
        (
            End::HouseholdServiceUse,
            "household_stock",
            Receipt::HouseholdServices,
        ),
        LossPlace::AtSource,
    ),
    (
        (
            End::HouseholdServiceUse,
            "household_stock",
            Receipt::ServicePerformance,
        ),
        LossPlace::AtSource,
    ),
    // The part of a workplace's hours that enters no good ends where the work was done.
    (
        (End::StoresNothing, "work", Receipt::Production),
        LossPlace::AtSource,
    ),
    (
        (End::StoresNothing, "work", Receipt::Handling),
        LossPlace::AtSource,
    ),
    (
        (End::StoresNothing, "work", Receipt::Maintenance),
        LossPlace::AtSource,
    ),
    (
        (End::StoresNothing, "work", Receipt::Installation),
        LossPlace::AtSource,
    ),
    (
        (End::StoresNothing, "work", Receipt::Aid),
        LossPlace::AtSource,
    ),
    (
        (
            End::UnallocatedServiceExpiry,
            "site_stock",
            Receipt::ServiceOutputs,
        ),
        LossPlace::AtSource,
    ),
    (
        (
            End::UnusedServiceExpiry,
            "household_stock",
            Receipt::ServicePerformance,
        ),
        LossPlace::AtSource,
    ),
    (
        (
            End::UnusedServiceExpiry,
            "site_stock",
            Receipt::ServicePerformance,
        ),
        LossPlace::AtSource,
    ),
    // A machine that stands idle ages where it stands (ADR371).
    (
        (
            End::UnusedServiceExpiry,
            "equipment",
            Receipt::EquipmentWear,
        ),
        LossPlace::AtSource,
    ),
    (
        (End::MaintenanceExpiry, "maintenance", Receipt::Maintenance),
        LossPlace::AtSource,
    ),
    (
        (
            End::FinalDemandOutlay,
            "site_stock",
            Receipt::LocalFulfillments,
        ),
        LossPlace::Elsewhere,
    ),
    (
        (End::FinalDemandOutlay, "work", Receipt::Handling),
        LossPlace::Elsewhere,
    ),
    (
        (End::FreightLoss, "freight", Receipt::Losses),
        LossPlace::Elsewhere,
    ),
    (
        (End::AidFreightLoss, "freight", Receipt::Aid),
        LossPlace::Elsewhere,
    ),
    (
        (
            End::AgencyObservation,
            "household_work",
            Receipt::AgencyPaid,
        ),
        LossPlace::Elsewhere,
    ),
    (
        (
            End::OrganizerCashCollection,
            "household_work",
            Receipt::Collections,
        ),
        LossPlace::Elsewhere,
    ),
];

/// Where hours that leave `source` for `destination` end, or `None` where no line of the table says.
#[must_use]
pub fn loss_place(
    source: LaborNode,
    destination: LaborNode,
    receipt: Receipt,
) -> Option<LossPlace> {
    let LaborNode::Sink { purpose } = destination else {
        return None;
    };
    let loss = (purpose, source.kind(), receipt);
    LOSSES
        .iter()
        .find_map(|(known, place)| (*known == loss).then_some(*place))
}
