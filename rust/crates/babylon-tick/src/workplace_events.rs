//! An employer closing a workplace or opening it again, as a causal event (ADR420 R1, build order 2).
//!
//! A workplace is closed at a close that leaves nobody employed there where people were employed as
//! the period opened. It is opened again when its owner puts in the money to restart it (ADR314).
//! Both are the act of whoever answers for the workplace.

use babylon_kernel::content_digest;
use babylon_material_circuit::{
    AdjustmentReceipt, MaterialCircuitTransition, RestartTest, SiteId, StaffingMemberReceipt,
    UnitId,
};
use babylon_practice_contract::{
    CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind, EventTarget,
    EMPLOYER_CLOSED_WORKPLACE, EMPLOYER_REOPENED_WORKPLACE,
};
use std::collections::{BTreeMap, BTreeSet};

/// Domain of the content digest that names a decision to close or reopen a workplace.
const DECISION_DOMAIN: &[u8] = b"babylon.workplace-decision.v1";

/// The workplaces a close closed or opened again.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkplaceChanges {
    /// The persons let go at each workplace and unit left with nobody employed.
    closed: BTreeMap<(SiteId, UnitId), u64>,
    /// The money in micros its owner put into each workplace that restarted.
    reopened: BTreeMap<SiteId, i128>,
}

impl WorkplaceChanges {
    /// What `transition` closed and opened again.
    ///
    /// # Errors
    ///
    /// Returns [`EventError::Arithmetic`] where a workplace's persons pass `u64`.
    pub(crate) fn read(transition: &MaterialCircuitTransition) -> Result<Self, EventError> {
        Ok(Self {
            closed: closed(&transition.staffing_members)?,
            reopened: transition
                .adjustments
                .iter()
                .filter_map(|receipt| match receipt {
                    AdjustmentReceipt::Restart(row) if row.test == RestartTest::Restarted => {
                        Some((row.site_id, row.money.micro_units()))
                    }
                    _ => None,
                })
                .collect(),
        })
    }

    /// The acts of the employers that closed a workplace of `places` or opened one again in `period`, by
    /// workplace and unit from `ordinal` on. `employer` names who answers for a site.
    ///
    /// # Errors
    ///
    /// Returns the refusal of `employer`, and [`EventError::Arithmetic`] when the ordinals run out.
    pub(crate) fn events(
        &self,
        places: &BTreeSet<(SiteId, UnitId)>,
        employer: impl Fn(SiteId) -> Result<EventActor, EventError>,
        period: u64,
        ordinal: u32,
    ) -> Result<Vec<CausalEvent>, EventError> {
        let mut events = Vec::new();
        let mut opened = BTreeSet::new();
        for place in places {
            let change = if let Some(persons) = self.closed.get(place) {
                Change::Closed { persons: *persons }
            } else if let Some(money) = self.reopened.get(&place.0) {
                // The money went into the workplace once, whatever units its people work.
                if !opened.insert(place.0) {
                    continue;
                }
                Change::Reopened { money: *money }
            } else {
                continue;
            };
            let ordinal = u32::try_from(events.len())
                .ok()
                .and_then(|count| ordinal.checked_add(count))
                .ok_or(EventError::Arithmetic)?;
            events.push(change.act(*place, employer(place.0)?, period, ordinal));
        }
        Ok(events)
    }
}

/// The persons employed at each workplace and unit as the period opened, where none are as the next opens.
fn closed(
    members: &[StaffingMemberReceipt],
) -> Result<BTreeMap<(SiteId, UnitId), u64>, EventError> {
    let mut places: BTreeMap<(SiteId, UnitId), (u64, bool)> = BTreeMap::new();
    for row in members {
        let (persons, empty) = places
            .entry((row.site_id, row.unit_id))
            .or_insert((0, true));
        *persons = persons
            .checked_add(row.opening_employed)
            .ok_or(EventError::Arithmetic)?;
        *empty &= row.closing_employed == 0;
    }
    Ok(places
        .into_iter()
        .filter(|(_, (persons, empty))| *persons > 0 && *empty)
        .map(|(place, (persons, _))| (place, persons))
        .collect())
}

/// One employer's decision about whether a workplace runs.
#[derive(Clone, Copy)]
enum Change {
    Closed { persons: u64 },
    Reopened { money: i128 },
}

impl Change {
    fn act(
        self,
        (site, unit): (SiteId, UnitId),
        employer: EventActor,
        period: u64,
        ordinal: u32,
    ) -> CausalEvent {
        let (write, money_micros) = match self {
            Self::Closed { persons } => (format!("{EMPLOYER_CLOSED_WORKPLACE}/{persons}"), 0),
            Self::Reopened { money } => (EMPLOYER_REOPENED_WORKPLACE.to_owned(), money),
        };
        CausalEvent {
            kind: EventKind::Act,
            actor: Some(employer),
            cell: None,
            practice: None,
            target: Some(EventTarget::Workplace {
                site_id: site.as_bytes(),
                unit_id: unit.as_bytes(),
            }),
            site: None,
            causes: vec![EventCause::Decision(decision_digest(
                period, site, unit, &write,
            ))],
            draws: vec![],
            writes: vec![write],
            cost: EventCost {
                hours: 0,
                money_micros,
            },
            period,
            ordinal,
        }
    }
}

/// The digest of a decision: the closed period, the workplace, its unit and what was decided, under
/// [`DECISION_DOMAIN`], all big-endian after a zero separator.
fn decision_digest(period: u64, site: SiteId, unit: UnitId, write: &str) -> [u8; 32] {
    let mut bytes = Vec::from(DECISION_DOMAIN);
    bytes.push(0);
    bytes.extend_from_slice(&period.to_be_bytes());
    bytes.extend_from_slice(&site.as_bytes());
    bytes.extend_from_slice(&unit.as_bytes());
    bytes.extend_from_slice(write.as_bytes());
    content_digest::sha256_of(&bytes)
}

#[cfg(test)]
#[path = "workplace_events_tests.rs"]
mod tests;
