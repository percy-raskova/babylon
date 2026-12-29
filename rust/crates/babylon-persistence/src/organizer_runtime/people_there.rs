//! Whom the transfer from abroad misses at each workplace of the organization's county (ADR425 C10), on the
//! organizer's snapshot.
//!
//! How many it misses is public: it follows from the workplace's average wage and the published spread of pay in its
//! trade. How many our members met there in the last year, and how many of those came over, the organization knows
//! because they are its own meetings.

use babylon_graph::stable_element::{StableElementKey, StableElementResolver};
use babylon_graph::substrate::{GraphSubstrate, HyperedgeId, NodeId};
use babylon_material_circuit::SiteId;
use babylon_practice_contract::{OrganizerCountyWorkplace, OrganizerStrikeTerms};
use babylon_tick::material_staffing::StaffingComposition;
use babylon_tick::material_world::{ClassHoursRegister, PERSON};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::result::Result as StdResult;

use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

const REFUSED: RuntimeSessionErrorCode = RuntimeSessionErrorCode::StorageRefused;

/// The people of one workplace as the last period closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PeopleThere {
    pub workplace: OrganizerStrikeTerms,
    /// Everyone who works there.
    pub at_work: u64,
    /// Those of them whom the transfer misses: they have nothing to lose, so meeting them can win them.
    pub left_out: u64,
    /// Those our members met there in the last year.
    pub met: u64,
    /// Those who came over to the movement there.
    pub came_over: u64,
}

/// The stored count of one household group's people at a workplace.
fn people(
    graph: &impl GraphSubstrate,
    (hyperedge, household): (HyperedgeId, NodeId),
    field: &str,
) -> Result<u64> {
    let value = graph
        .membership_attribute(hyperedge, household, field)
        .map_err(|_| REFUSED)?;
    if value.fract() != 0.0 || !(0.0..=9.0e15).contains(&value) {
        return Err(REFUSED);
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "checked above to be a whole number in the exact range of a real"
    )]
    let count = value as u64;
    Ok(count)
}

/// Everyone at work at the workplace `node` stands for, and those whom the transfer misses.
fn crew(graph: &impl GraphSubstrate, node: NodeId) -> Result<(u64, u64)> {
    let (mut at_work, mut left_out) = (0_u64, 0_u64);
    for hyperedge in graph
        .hyperedges_of(node, "WORKFORCE")
        .map_err(|_| REFUSED)?
    {
        for member in graph.members_of(hyperedge).map_err(|_| REFUSED)? {
            if member == node {
                continue;
            }
            for (total, field) in [
                (&mut at_work, "workforce/employed"),
                (&mut left_out, "workforce/left-out"),
            ] {
                let there = people(graph, (hyperedge, member), field)?;
                *total = total.checked_add(there).ok_or(REFUSED)?;
            }
        }
    }
    Ok((at_work, left_out))
}

/// Read the people at `workplaces` from the graph and from what the class layer remembers. Empty for a world with no
/// class layer; a workplace with nobody at work has no row.
///
/// # Errors
/// `StorageRefused` for a workplace no node stands for, or a count that does not read as the engine writes it.
pub(crate) fn read(
    graph: &impl GraphSubstrate,
    resolver: &StableElementResolver,
    labor: &StaffingComposition,
    memory: Option<&ClassHoursRegister>,
    workplaces: &[OrganizerCountyWorkplace],
) -> Result<Vec<PeopleThere>> {
    let Some(memory) = memory else {
        return Ok(Vec::new());
    };
    let subjects: BTreeMap<_, _> = labor
        .bindings()
        .iter()
        .map(|row| (row.pool().site_id(), row.subject()))
        .collect();
    let mut rows = Vec::new();
    for OrganizerCountyWorkplace { workplace, .. } in workplaces {
        let site = SiteId::from_bytes(workplace.site_id);
        let Some(StableElementKey::Node { local_name, .. }) = subjects.get(&site) else {
            return Err(REFUSED);
        };
        let node = resolver
            .node_handle_by_local_name(local_name)
            .map_err(|_| REFUSED)?;
        let (at_work, left_out) = crew(graph, node)?;
        if at_work == 0 {
            continue;
        }
        let place = memory.workplaces.get(&site);
        rows.push(PeopleThere {
            workplace: *workplace,
            at_work,
            left_out,
            met: place.map_or(0, |place| place.met_in_a_year().min(at_work)),
            came_over: place.map_or(0, |place| place.won.values().sum::<u64>() / PERSON),
        });
    }
    Ok(rows)
}
