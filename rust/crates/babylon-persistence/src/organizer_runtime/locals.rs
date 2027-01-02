//! The locals the organization holds (ADR420 K3, ADR423), on the organizer's snapshot: where each stands, how many
//! members it had as the last period opened, and its part of the fight with the police.
//!
//! Beside them it reads the coalition.
//!
//! The rules found and end them all on the graph. This reads them and decides nothing.
use std::collections::BTreeMap;
use std::result::Result as StdResult;

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_kernel::opposition::Sides;
use babylon_material_circuit::SiteId;
use babylon_practice_contract::OrganizerStrikeTerms;
use babylon_tick::company_graph;
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::roster_graph;
use serde::{Deserialize, Serialize};

use crate::runtime_session::RuntimeSessionErrorCode;

type Result<T> = StdResult<T, RuntimeSessionErrorCode>;

/// One local of the organization.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrganizationLocal {
    pub workplace: OrganizerStrikeTerms,
    /// The members who worked there as the last period opened.
    pub members: u64,
}

/// One local's part of the police against the organization (ADR420 R2), in hours.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalAgainstPolice {
    pub workplace: OrganizerStrikeTerms,
    /// Pole A: the paid hours spent on detaining its members.
    pub police_hours: u64,
    /// Pole B: the hours its members gave.
    pub member_hours: u64,
}

impl LocalAgainstPolice {
    /// The hours spent against the local's members against the hours they gave.
    #[must_use]
    pub const fn sides(&self) -> Sides {
        Sides {
            a: self.police_hours as u128,
            b: self.member_hours as u128,
        }
    }
}

/// The locals of the session's graph with their nodes, in the order of their workplaces.
///
/// A workplace the organization no longer names as one of its own is left out: its local ends as the next period
/// opens.
///
/// # Errors
/// `StorageRefused` for a local whose tie or count the graph does not hold.
fn standing(
    session: &MaterialReplaySession<HypergraphStore>,
) -> Result<Vec<(NodeId, OrganizationLocal)>> {
    let graph = session.graph_session().graph();
    let mut ties = graph.edges(roster_graph::ORGANIZES);
    if ties.is_empty() {
        return Ok(Vec::new());
    }
    let refused = RuntimeSessionErrorCode::StorageRefused;
    let resolver = session.graph_session().stable_resolver();
    let sites: BTreeMap<NodeId, SiteId> = session
        .labor()
        .bindings()
        .iter()
        .filter_map(|row| {
            let StableElementKey::Node { local_name, .. } = row.subject() else {
                return None;
            };
            let node = resolver.node_handle_by_local_name(local_name).ok()?;
            Some((node, row.pool().site_id()))
        })
        .collect();
    let units: BTreeMap<[u8; 32], [u8; 32]> = session
        .material()
        .organizer_config()
        .into_iter()
        .flat_map(|config| {
            config
                .strike
                .into_iter()
                .chain(config.county_workplaces.iter().map(|row| row.workplace))
        })
        .map(|workplace| (workplace.site_id, workplace.unit_id))
        .collect();
    ties.sort_unstable();
    let mut locals = Vec::with_capacity(ties.len());
    for (local, workplace) in ties {
        let site_id = sites.get(&workplace).ok_or(refused)?.as_bytes();
        let unit_id = *units.get(&site_id).ok_or(refused)?;
        locals.push((
            local,
            OrganizationLocal {
                workplace: OrganizerStrikeTerms { site_id, unit_id },
                members: super::abroad::whole(graph, local, roster_graph::MEMBERS)?,
            },
        ));
    }
    locals.sort_unstable_by_key(|(_, local)| (local.workplace.site_id, local.workplace.unit_id));
    Ok(locals)
}

/// The organization's locals, in the order of their workplaces.
///
/// # Errors
/// As [`standing`].
pub(crate) fn read(
    session: &MaterialReplaySession<HypergraphStore>,
) -> Result<Vec<OrganizationLocal>> {
    Ok(standing(session)?
        .into_iter()
        .map(|(_, local)| local)
        .collect())
}

/// The partners in one coalition with the organization, by their ids, in ascending order (ADR423).
///
/// # Errors
/// `StorageRefused` where the graph does not hold a group's members or a partner.
pub(crate) fn allies(session: &MaterialReplaySession<HypergraphStore>) -> Result<Vec<u64>> {
    let graph = session.graph_session().graph();
    let refused = |_| RuntimeSessionErrorCode::StorageRefused;
    let (Some(coalition), Some(config)) = (
        graph.hyperedges(roster_graph::COALITION).first().copied(),
        session.material().organizer_config(),
    ) else {
        return Ok(Vec::new());
    };
    let members = graph.members_of(coalition).map_err(refused)?;
    let resolver = session.graph_session().stable_resolver();
    let mut allies = Vec::new();
    for (partner, name) in [
        (&config.workplace_partner, roster_graph::WORKPLACE_COMMITTEE),
        (&config.neighborhood_partner, roster_graph::NEIGHBORHOOD),
    ] {
        let node = resolver
            .node_handle_by_local_name(name)
            .map_err(|_| RuntimeSessionErrorCode::StorageRefused)?;
        if members.contains(&node) {
            allies.push(partner.actor_id);
        }
    }
    allies.sort_unstable();
    Ok(allies)
}

/// Each local's part of the police against the organization. A local founded as the last period closed has been
/// through none and is left out.
///
/// # Errors
/// As [`standing`]. Also refuses an incomplete or invalid pair of hours.
pub(super) fn against_police(
    session: &MaterialReplaySession<HypergraphStore>,
) -> Result<Vec<LocalAgainstPolice>> {
    let graph = session.graph_session().graph();
    let mut locals = Vec::new();
    for (node, local) in standing(session)? {
        if let Some(hours) = measured_hours(graph, node, local.workplace)? {
            locals.push(hours);
        }
    }
    Ok(locals)
}

fn measured_hours(
    graph: &HypergraphStore,
    node: NodeId,
    workplace: OrganizerStrikeTerms,
) -> Result<Option<LocalAgainstPolice>> {
    let refused = RuntimeSessionErrorCode::StorageRefused;
    match (
        graph.node_attribute(node, roster_graph::POLICE_HOURS),
        graph.node_attribute(node, roster_graph::MEMBER_HOURS),
    ) {
        (Err(_), Err(_)) if graph.node_exists(node) => Ok(None),
        (Ok(police), Ok(members)) => Ok(Some(LocalAgainstPolice {
            workplace,
            police_hours: company_graph::whole_number(police).ok_or(refused)?,
            member_hours: company_graph::whole_number(members).ok_or(refused)?,
        })),
        _ => Err(refused),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_with_incomplete_or_fractional_hours_is_not_newborn() {
        let mut graph = HypergraphStore::new();
        let local = graph.add_node("ORGANIZATION").expect("local");
        let workplace = OrganizerStrikeTerms {
            site_id: [1; 32],
            unit_id: [2; 32],
        };
        let read = |graph: &HypergraphStore| measured_hours(graph, local, workplace);
        let refused = Err(RuntimeSessionErrorCode::StorageRefused);
        graph
            .update_node(local, roster_graph::POLICE_HOURS, 0.0)
            .expect("paid hours");
        assert_eq!(read(&graph), refused);
        graph
            .update_node(local, roster_graph::MEMBER_HOURS, 0.5)
            .expect("malformed hours");
        assert_eq!(read(&graph), refused);
        graph
            .update_node(local, roster_graph::MEMBER_HOURS, 0.0)
            .expect("member hours");
        assert_eq!(
            read(&graph),
            Ok(Some(LocalAgainstPolice {
                workplace,
                member_hours: 0,
                police_hours: 0,
            }))
        );
    }
}
