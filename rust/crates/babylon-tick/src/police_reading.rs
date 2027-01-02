//! What the forces did against the organization, for where that fight stands (ADR426 L2): how far up the forces that
//! acted in the last 13 periods reach, and the hours of the ones above the city.
//!
//! The classes weigh a period as it opens, on the hours of the period before it ([`crate::class_orientation`]). This
//! reads the same period, so that a close shows the forces' hours beside the hours they are a part of.
//!
//! The register drops a detention once its member is free. The organizer's journal keeps every one, because the next
//! meeting answers it, so the detentions are read there.

use babylon_kernel::clock::TICKS_PER_YEAR;
use babylon_practice_contract::{
    CityPdOutcome, Detention, ForceKind, OrganizationBook, OrganizerPeriodJournal, StateForces,
};

use crate::class_orientation;
use crate::material_world::CityPdRegister;

/// The forces against the organization, as the classes weighed them in the period that closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PoliceReading {
    /// The widest force that visited the organization or held a member of it in the last 13 periods. None where no
    /// force did.
    pub widest: Option<ForceKind>,
    /// The hours of one period that the State Police spent on holding members.
    pub state_police_hours: u64,
    /// The hours of one period that the federal force spent on holding members.
    pub federal_hours: u64,
}

/// Read the forces against the organization of `book` as the last period of its `journal` closed.
#[must_use]
pub fn read(
    book: &OrganizationBook,
    journal: &OrganizerPeriodJournal,
    pd: &CityPdRegister,
    forces: &StateForces,
) -> PoliceReading {
    let Some(weighed) = journal.periods.iter().rev().nth(1).map(|row| row.period) else {
        return PoliceReading::default();
    };
    let visits = pd
        .attempts
        .iter()
        .filter(|attempt| attempt.receipt.outcome == CityPdOutcome::Completed)
        .map(|attempt| attempt.receipt.resolve_period);
    let held_by = |force| {
        detentions(book, journal)
            .filter(|row| row.from_period == weighed && row.force_kind() == force)
            .fold(0_u64, |hours, _| {
                hours.saturating_add(class_orientation::detention_price(pd, forces, force))
            })
    };
    PoliceReading {
        widest: widest(detentions(book, journal), visits, weighed),
        state_police_hours: held_by(ForceKind::StatePolice),
        federal_hours: held_by(ForceKind::Federal),
    }
}

/// The widest force that began to hold a member, or visited, in the 13 periods that end with `last`. Only City PD
/// visits.
fn widest<'a>(
    held: impl Iterator<Item = &'a Detention>,
    visits: impl Iterator<Item = u64>,
    last: u64,
) -> Option<ForceKind> {
    held.map(|row| (row.from_period, row.force_kind()))
        .chain(visits.map(|period| (period, ForceKind::CityPd)))
        .filter(|(period, _)| *period <= last && last - *period < TICKS_PER_YEAR)
        .map(|(_, force)| force)
        .max()
}

/// Every detention of a member that the organization has had to answer, and those its next meeting will.
fn detentions<'a>(
    book: &'a OrganizationBook,
    journal: &'a OrganizerPeriodJournal,
) -> impl Iterator<Item = &'a Detention> {
    journal
        .periods
        .iter()
        .filter_map(|row| row.meeting.as_ref())
        .flat_map(|meeting| &meeting.detentions)
        .map(|row| &row.item.detention)
        .chain(book.detentions.iter().map(|item| &item.detention))
}

#[cfg(test)]
#[path = "police_reading_tests.rs"]
mod tests;
