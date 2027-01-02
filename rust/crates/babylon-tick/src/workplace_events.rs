//! What an employer decides about a workplace, as causal events (ADR420 R1, build order 2).
//!
//! A workplace is closed at a close that leaves nobody employed there where people were employed as
//! the period opened. It is opened again when its owner puts in the money to restart it (ADR314).
//! Its owner orders machines for it, and may choose machines that need fewer hours (PER-388).
//! Each is the act of whoever answers for the workplace.

use babylon_kernel::content_digest;
use babylon_material_circuit::{
    technique, AdjustmentReceipt, InvestmentReceipt, MaterialCatalog, MaterialCircuitState,
    MaterialCircuitTransition, ProcessId, RestartTest, SiteId, StaffingMemberReceipt, UnitId,
};
use babylon_practice_contract::{
    CausalEvent, EventActor, EventCause, EventCost, EventError, EventKind, EventTarget,
    EMPLOYER_BOUGHT_MACHINES, EMPLOYER_CLOSED_WORKPLACE, EMPLOYER_MECHANIZED,
    EMPLOYER_REOPENED_WORKPLACE,
};
use std::collections::{BTreeMap, BTreeSet};

/// Domain of the content digest that names a decision to close or reopen a workplace.
const DECISION_DOMAIN: &[u8] = b"babylon.workplace-decision.v1";

/// What a close's employers decided about their workplaces.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WorkplaceChanges {
    /// The persons let go at each workplace and unit left with nobody employed.
    closed: BTreeMap<(SiteId, UnitId), u64>,
    /// The money in micros its owner put into each workplace that restarted.
    reopened: BTreeMap<SiteId, i128>,
    /// The machines its owner ordered for each workplace, and their price in micros.
    bought: BTreeMap<SiteId, (u64, i128)>,
    /// The workplaces whose owner chose machines that need fewer hours.
    mechanized: BTreeSet<SiteId>,
}

impl WorkplaceChanges {
    /// What was decided in `transition`, which closes the period that `opening` opened.
    ///
    /// # Errors
    ///
    /// Returns [`EventError::Arithmetic`] where a workplace's persons or machines do not fit, and
    /// [`EventError::InputMismatch`] where a step belongs to no workplace.
    pub(crate) fn read(
        catalog: &MaterialCatalog,
        opening: &MaterialCircuitState,
        transition: &MaterialCircuitTransition,
    ) -> Result<Self, EventError> {
        Ok(Self {
            bought: bought(&transition.investment)?,
            mechanized: mechanized(catalog, opening, &transition.state)?,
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

    /// What the employers decided about the workplaces of `places` in `period`, by workplace and unit from
    /// `ordinal` on. `employer` names who answers for a site.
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
            for change in self.changes(*place, opened.insert(place.0)) {
                let ordinal = u32::try_from(events.len())
                    .ok()
                    .and_then(|count| ordinal.checked_add(count))
                    .ok_or(EventError::Arithmetic)?;
                events.push(change.act(*place, employer(place.0)?, period, ordinal));
            }
        }
        Ok(events)
    }

    /// What was decided about one workplace. Its money is spent once, whatever units its people work, so only
    /// its first unit carries it.
    fn changes(&self, place: (SiteId, UnitId), first: bool) -> Vec<Change> {
        let closed = self
            .closed
            .get(&place)
            .map(|persons| Change::Closed { persons: *persons });
        let site = first.then_some(place.0);
        let reopened = site
            .and_then(|site| self.reopened.get(&site))
            .map(|money| Change::Reopened { money: *money });
        let bought = site
            .and_then(|site| self.bought.get(&site))
            .map(|(machines, money)| Change::Bought {
                machines: *machines,
                money: *money,
            });
        let mechanized = site
            .filter(|site| self.mechanized.contains(site))
            .map(|_| Change::Mechanized);
        [closed, reopened, bought, mechanized]
            .into_iter()
            .flatten()
            .collect()
    }
}

/// The machines ordered for each workplace in a period, and their price in micros.
fn bought(orders: &[InvestmentReceipt]) -> Result<BTreeMap<SiteId, (u64, i128)>, EventError> {
    let mut sites = BTreeMap::new();
    for order in orders.iter().filter(|order| order.admitted_units > 0) {
        let (machines, money) = sites.entry(order.site_id).or_insert((0_u64, 0_i128));
        *machines = machines
            .checked_add(order.admitted_units)
            .ok_or(EventError::Arithmetic)?;
        *money = order
            .unit_price
            .micro_units()
            .checked_mul(i128::from(order.admitted_units))
            .and_then(|price| money.checked_add(price))
            .ok_or(EventError::Arithmetic)?;
    }
    Ok(sites)
}

/// The workplaces where a step to machines of fewer hours waits as the period closes and did not as it opened,
/// or waits behind one that came in.
fn mechanized(
    catalog: &MaterialCatalog,
    opening: &MaterialCircuitState,
    closing: &MaterialCircuitState,
) -> Result<BTreeSet<SiteId>, EventError> {
    let before = &opening.capacity_reservations.equipment;
    let chosen: BTreeSet<ProcessId> = closing
        .capacity_reservations
        .equipment
        .techniques
        .iter()
        .filter(|row| {
            let was = technique::standing(before, row.process_id);
            row.pending && (!was.pending || row.step > was.step)
        })
        .map(|row| row.process_id)
        .collect();
    let (found, sites): (BTreeSet<_>, BTreeSet<_>) = catalog
        .process_outputs
        .iter()
        .filter(|output| chosen.contains(&output.process_id))
        .map(|output| (output.process_id, output.site_id))
        .unzip();
    if found == chosen {
        Ok(sites)
    } else {
        Err(EventError::InputMismatch)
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

/// One employer's decision about a workplace.
#[derive(Clone, Copy)]
enum Change {
    Closed { persons: u64 },
    Reopened { money: i128 },
    Bought { machines: u64, money: i128 },
    Mechanized,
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
            Self::Bought { machines, money } => {
                (format!("{EMPLOYER_BOUGHT_MACHINES}/{machines}"), money)
            }
            Self::Mechanized => (EMPLOYER_MECHANIZED.to_owned(), 0),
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
