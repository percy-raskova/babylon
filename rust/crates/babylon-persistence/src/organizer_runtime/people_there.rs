//! Whom the transfer from abroad misses at each workplace of the organization's county (ADR425 C10), on the
//! organizer's snapshot.
//!
//! How many it misses is public: it follows from the workplace's average wage and the published spread of pay in its
//! trade. How many our members met there in the last year, and how many of those came over, the organization knows
//! because they are its own meetings.

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_material_circuit::SiteId;
use babylon_practice_contract::OrganizerStrikeTerms;
use babylon_tick::company_graph;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::{WorkplaceMemory, PERSON};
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
    /// Those who came over there and still belong to the group the transfer misses.
    pub came_over: u64,
}

/// A measured zero still describes a workplace. A site with no household memberships has no reading.
fn crew(
    graph: &impl GraphSubstrate,
    node: NodeId,
    workplace: OrganizerStrikeTerms,
    memory: Option<&WorkplaceMemory>,
) -> Result<Option<PeopleThere>> {
    let mut totals = None;
    for edge in graph
        .hyperedges_of(node, "WORKFORCE")
        .map_err(|_| REFUSED)?
    {
        for member in graph.members_of(edge).map_err(|_| REFUSED)? {
            if member == node {
                continue;
            }
            let people = |field: &str| {
                let count = graph
                    .membership_attribute(edge, member, field)
                    .map_err(|_| REFUSED)?;
                company_graph::whole_number(count).ok_or(REFUSED)
            };
            let employed = people("workforce/employed")?;
            let missed = people("workforce/left-out")?;
            if missed > employed {
                return Err(REFUSED);
            }
            let (at_work, left_out) = totals.get_or_insert((0_u64, 0_u64));
            *at_work = at_work.checked_add(employed).ok_or(REFUSED)?;
            *left_out = left_out.checked_add(missed).ok_or(REFUSED)?;
        }
    }
    let Some((at_work, left_out)) = totals else {
        return Ok(None);
    };
    let won = memory
        .into_iter()
        .flat_map(|place| place.won.values().copied())
        .try_fold(0_u64, u64::checked_add)
        .ok_or(REFUSED)?;
    Ok(Some(PeopleThere {
        workplace,
        at_work,
        left_out,
        met: memory.map_or(0, WorkplaceMemory::met_in_a_year),
        came_over: won / PERSON,
    }))
}

/// Read our workplace and the county targets at the same close. Our workplace uses Reinforce
/// and therefore never appears in the list of places to organize (ADR360 R2).
///
/// # Errors
/// Refuses missing organizer terms, unresolved sites and malformed workforce counts.
pub(crate) fn read(session: &MaterialReplaySession<HypergraphStore>) -> Result<Vec<PeopleThere>> {
    let Some(memory) = session.material().class_hours() else {
        return Ok(Vec::new());
    };
    if session.completed_tick() == 0 {
        return Ok(Vec::new());
    }
    let config = session
        .material()
        .organizer_config()
        .ok_or(RuntimeSessionErrorCode::OrganizerUnavailable)?;
    let subjects: BTreeMap<_, _> = session
        .labor()
        .bindings()
        .iter()
        .map(|row| (row.pool().site_id(), row.subject()))
        .collect();
    let graph = session.graph_session();
    let targets = config.county_workplaces.iter().map(|row| row.workplace);
    let mut rows = Vec::new();
    for workplace in config.strike.into_iter().chain(targets) {
        let site = SiteId::from_bytes(workplace.site_id);
        let Some(StableElementKey::Node { local_name, .. }) = subjects.get(&site) else {
            return Err(REFUSED);
        };
        let node = graph
            .stable_resolver()
            .node_handle_by_local_name(local_name)
            .map_err(|_| REFUSED)?;
        if let Some(row) = crew(graph.graph(), node, workplace, memory.workplaces.get(&site))? {
            rows.push(row);
        }
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;
    use babylon_material_circuit::FinalDemandPrincipalId;

    #[test]
    fn an_idle_workforce_needs_a_complete_reading() {
        let mut graph = HypergraphStore::new();
        let site = graph.add_node("WORKPLACE").expect("site");
        let home = graph.add_node("HOUSEHOLD").expect("home");
        let workplace = OrganizerStrikeTerms {
            site_id: [1; 32],
            unit_id: [2; 32],
        };
        let memory = WorkplaceMemory {
            met: vec![81],
            // Three whole people and a half came over.
            won: BTreeMap::from([
                (FinalDemandPrincipalId::from_bytes([3; 32]), 2 * PERSON),
                (FinalDemandPrincipalId::from_bytes([4; 32]), PERSON * 3 / 2),
            ]),
        };
        let read = |graph: &HypergraphStore| crew(graph, site, workplace, Some(&memory));
        assert_eq!(read(&graph), Ok(None));
        let edge = graph
            .add_hyperedge("WORKFORCE", &[site, home])
            .expect("workforce");
        graph
            .update_membership_attribute(edge, home, "workforce/employed", 0.0)
            .expect("idle");
        assert_eq!(read(&graph), Err(REFUSED));
        graph
            .update_membership_attribute(edge, home, "workforce/left-out", 1.0)
            .expect("inconsistent");
        assert_eq!(read(&graph), Err(REFUSED));
        graph
            .update_membership_attribute(edge, home, "workforce/left-out", 0.0)
            .expect("nobody");
        assert_eq!(
            read(&graph),
            Ok(Some(PeopleThere {
                workplace,
                at_work: 0,
                left_out: 0,
                met: 81,
                came_over: 3
            }))
        );
    }
}
