//! The last walkout at each workplace the organizer may call at (ADR349 R1, R6).

use std::collections::BTreeMap;

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementKey;
use babylon_material_circuit::SiteId;
use babylon_practice_contract::{OrganizerStrikeTerms, OrganizerView};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::strike_reading::Walkout;
use serde::{Deserialize, Serialize};

use crate::runtime_session::RuntimeSessionErrorCode;

/// Only workplace totals cross the wire. A new call can follow the last walkout here.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkplaceWalkout {
    /// As on a call, no other site means the organizer's own workplace.
    pub workplace: Option<OrganizerStrikeTerms>,
    pub walkout: Walkout,
}

pub(super) fn read(
    session: &MaterialReplaySession<HypergraphStore>,
    view: &OrganizerView,
) -> Result<Vec<WorkplaceWalkout>, RuntimeSessionErrorCode> {
    if view.strike.is_none() {
        return Ok(Vec::new());
    }
    let refused = RuntimeSessionErrorCode::StorageRefused;
    let graph = session.graph_session();
    let latest = graph.latest_walkouts().map_err(|_| refused)?;
    if latest.is_empty() {
        return Ok(Vec::new());
    }
    let home = session
        .material()
        .organizer_config()
        .and_then(|config| config.strike)
        .ok_or(refused)?;
    let subjects: BTreeMap<_, _> = session
        .labor()
        .bindings()
        .iter()
        .map(|row| (row.pool().site_id(), row.subject()))
        .collect();
    let mut rows = Vec::new();
    for workplace in
        std::iter::once(None).chain(view.other_strike_workplaces.iter().copied().map(Some))
    {
        let site = SiteId::from_bytes(workplace.unwrap_or(home).site_id);
        let Some(StableElementKey::Node { local_name, .. }) = subjects.get(&site) else {
            return Err(refused);
        };
        let node = graph
            .stable_resolver()
            .node_handle_by_local_name(local_name)
            .map_err(|_| refused)?;
        if let Some(&walkout) = latest.get(&node) {
            rows.push(WorkplaceWalkout { workplace, walkout });
        }
    }
    Ok(rows)
}
