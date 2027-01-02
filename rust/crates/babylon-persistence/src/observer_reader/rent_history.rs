//! A county's imperial rent from the class bodies of authenticated closes.
//! Each close supplies its own hours. The founding seeds every amount at zero.
use super::{ClassRelation, Reading, REFUSED};
use crate::identity::CampaignId;
use crate::observer_reader::{ObserverEconomyError, ObserverVisibility};
use babylon_graph::stable_state::{StableGraphNodeF64Row, StableGraphNodeRow};
use babylon_kernel::geography::CountyGeoid;
use babylon_tick::leaning::{self, Part};
use babylon_tick::material_world::{REMEMBERED_PERIODS, YEAR_PERIODS};
use std::collections::BTreeMap;

/// The county in an admitted campaign.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RentScope {
    pub(crate) campaign: CampaignId,
    pub(crate) county: CountyGeoid,
    pub(crate) foundation: [u8; 32],
}

/// One closed period and both identities its committed marker holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RentMarker {
    pub(crate) scope: RentScope,
    pub(crate) period: u64,
    pub(crate) tick_hash: [u8; 32],
    pub(crate) envelope: [u8; 32],
}

/// Three separate sums of recorded class amounts, in whole hours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RentHours {
    pub given: u64,
    pub commanded: u64,
    pub transfer: u64,
}

/// A presentation copy of one admitted reading, including a recorded absence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RentSample {
    pub(crate) marker: RentMarker,
    pub(crate) hours: Option<RentHours>,
}

/// The closing hours, the first closed period's transfer, and the loss over years.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RentHistory {
    pub current: RentHours,
    pub opening: u64,
    /// A year cannot be compared until a whole year has been read.
    pub loss: Option<Part>,
}

/// The opening measurement and the last two years, once per period in date order.
/// Tick zero seeds class bodies, so the first measurement is the first close.
pub(crate) fn periods(through: u64) -> Vec<u64> {
    if through == 0 {
        return Vec::new();
    }
    let span = u64::try_from(REMEMBERED_PERIODS - 1).unwrap_or(u64::MAX);
    let start = through.saturating_sub(span).max(2);
    std::iter::once(1).chain(start..=through).collect()
}

/// Compare admitted readings with the markers of the current database snapshot.
/// An absent measurement leaves the history unknown. A mismatch refuses the read.
pub(crate) fn history(
    through: RentMarker,
    markers: &[RentMarker],
    samples: &[RentSample],
) -> Reading<Option<RentHistory>> {
    let wanted = periods(through.period);
    if markers.len() != wanted.len() || samples.len() != wanted.len() {
        return Err(REFUSED);
    }
    if wanted.is_empty() {
        return Ok(None);
    }
    if markers.last() != Some(&through) {
        return Err(REFUSED);
    }
    for ((marker, sample), period) in markers.iter().zip(samples).zip(wanted) {
        if marker.scope != through.scope || marker.period != period || *marker != sample.marker {
            return Err(REFUSED);
        }
    }
    let Some(hours) = samples
        .iter()
        .map(|sample| sample.hours)
        .collect::<Option<Vec<_>>>()
    else {
        return Ok(None);
    };
    let opening = hours.first().ok_or(REFUSED)?.transfer;
    let current = *hours.last().ok_or(REFUSED)?;
    // The opening remains the brightness reference after it leaves the loss window.
    let start = hours.len().saturating_sub(REMEMBERED_PERIODS);
    let transfers: Vec<_> = hours[start..]
        .iter()
        .map(|period| period.transfer)
        .collect();
    let loss = (transfers.len() >= YEAR_PERIODS).then(|| leaning::fall(&transfers));
    Ok(Some(RentHistory {
        current,
        opening,
        loss,
    }))
}

const RELATION: &str = "class-body/relation";
const COUNTY: &str = "class-body/county-fips";
const GIVEN: &str = "class-body/hours-given";
const COMMANDED: &str = "class-body/hours-commanded";
const RENT: &str = "class-body/imperial-rent";

#[derive(Default)]
struct Body<'a> {
    present: bool,
    values: BTreeMap<&'a str, u64>,
}

impl Body<'_> {
    fn value(&self, field: &str) -> Reading<u64> {
        self.values.get(field).copied().ok_or(REFUSED)
    }
}

/// Project the six class bodies from an already admitted graph's node view.
/// The fields are whole hours. Sum the awards themselves, preserving every
/// class's gain even when other classes in the same county receive less.
pub(crate) fn county_hours(
    county: CountyGeoid,
    nodes: &[StableGraphNodeRow],
    fields: &[StableGraphNodeF64Row],
) -> Reading<Option<RentHours>> {
    let fips = county.as_str().parse::<u64>().map_err(|_| REFUSED)?;
    let mut bodies: BTreeMap<_, _> = ClassRelation::ALL
        .into_iter()
        .map(|relation| {
            (
                super::body_name(county, relation),
                (relation, Body::default()),
            )
        })
        .collect();
    for (name, kind) in nodes {
        if let Some((_, body)) = bodies.get_mut(name) {
            if body.present || kind != "CLASS_BODY" {
                return Err(REFUSED);
            }
            body.present = true;
        }
    }
    for (name, field, bits) in fields {
        let Some((_, body)) = bodies.get_mut(name) else {
            continue;
        };
        if [RELATION, COUNTY, GIVEN, COMMANDED, RENT].contains(&field.as_str()) {
            let value = super::exact_integer(*bits)?;
            if body.values.insert(field, value).is_some() {
                return Err(REFUSED);
            }
        }
    }
    if bodies
        .values()
        .all(|(_, body)| !body.present && body.values.is_empty())
    {
        return Ok(None);
    }
    let mut total = RentHours::default();
    for (relation, body) in bodies.values() {
        if !body.present
            || body.value(RELATION)? != relation.ordinal()
            || body.value(COUNTY)? != fips
        {
            return Err(REFUSED);
        }
        super::add(&mut total.given, body.value(GIVEN)?)?;
        super::add(&mut total.commanded, body.value(COMMANDED)?)?;
        super::add(&mut total.transfer, body.value(RENT)?)?;
    }
    Ok(Some(total))
}

/// One full-observer read's rolling window. A sample is reusable only after
/// checking its campaign, county, foundation and both committed digests.
#[derive(Clone, Default)]
pub struct CountyRentCache {
    samples: Vec<RentSample>,
}

impl CountyRentCache {
    /// Never consult the observer cache in the known-only view. Check this
    /// before looking at the requested frame, even if it is the founding.
    pub(crate) fn begin(&mut self, view: ObserverVisibility, tick: u64) -> Reading<()> {
        if view != ObserverVisibility::FullObserver {
            self.samples.clear();
            return Err(ObserverEconomyError::Authority);
        }
        if tick == 0 {
            return Err(ObserverEconomyError::TickAbsent);
        }
        Ok(())
    }

    fn known(&self, marker: &RentMarker) -> Option<RentSample> {
        self.samples
            .iter()
            .find(|sample| sample.marker == *marker)
            .copied()
    }

    /// Read consecutive misses together. Hand the caller a detached replacement
    /// to install only after the read transaction commits.
    pub(crate) fn refresh(
        &self,
        through: RentMarker,
        markers: &[RentMarker],
        mut read: impl FnMut(&[RentMarker]) -> Reading<Vec<RentSample>>,
    ) -> Reading<(Option<RentHistory>, Self)> {
        let mut pending = markers;
        let mut samples = Vec::with_capacity(markers.len());
        while let Some((first, rest)) = pending.split_first() {
            if let Some(sample) = self.known(first) {
                samples.push(sample);
                pending = rest;
                continue;
            }
            let adjacent = pending
                .windows(2)
                .take_while(|pair| {
                    pair[0].period.checked_add(1) == Some(pair[1].period)
                        && self.known(&pair[1]).is_none()
                })
                .count();
            let (missing, remaining) = pending.split_at(adjacent + 1);
            samples.extend(read(missing)?);
            pending = remaining;
        }
        let result = history(through, markers, &samples)?;
        Ok((result, Self { samples }))
    }
}

#[cfg(test)]
#[path = "rent_history_tests.rs"]
mod tests;
