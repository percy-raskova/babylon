//! The nodes of the State's tree its forces have used on the controlled organization (ADR344 R3, ADR347 C.8).
//!
//! The organizer's view names a node only once a force has acted with it on the organization where the
//! organization can see it, and never the State's holding. The practice contract names a detention's node
//! from the organization's own record of its detained members: detain-known-organizers for a member City PD
//! held, the fusion center for one the state force held and federal charges for one the federal force held,
//! each dated from that force's first detention. This module adds the
//! root, observe-public-activity, from what the organization saw: a visit City PD completed at the workplace
//! that the venue published to the organizer, or a detention of a member. A case is City PD's own file, which
//! the organization cannot read, so a case alone names nothing (percy's ruling under PER-403).
//!
//! It also adds watch-the-workplace. That node opens a case from a stoppage, and the case is private. The
//! organization first sees the node used on it when City PD completes a visit on that case at the workplace
//! and the venue publishes the visit to the organizer: the visit is there because of the case. The node is
//! dated from that visit, never from the case. A detention is not read as a use of this node: City PD's
//! register does not keep which cases a detention rested on, so no detention can be laid to the stoppage case.

use babylon_practice_contract::{
    CityPdCaseSource, CityPdDecision, CityPdOutcome, OrganizerConfig, OrganizerStateNodeUse,
    OrganizerView, TreeNodeId, OBSERVE_PUBLIC_ACTIVITY, WATCH_THE_WORKPLACE,
};
use babylon_tick::material_world::{CityPdRegister, MaterialWorldRegister};

/// The first period the organization saw City PD act on it: the earlier of the first visit City PD completed
/// at the workplace that the venue published to the organizer, and `detained`, the first period the
/// organization's own record shows a member detained.
pub(crate) fn first_seen(
    config: &OrganizerConfig,
    pd: &CityPdRegister,
    detained: Option<u64>,
) -> Option<u64> {
    pd.attempts
        .iter()
        .filter(|attempt| {
            attempt.receipt.outcome == CityPdOutcome::Completed
                && attempt.receipt.player_witness_evidence_id.is_some()
                && matches!(
                    &attempt.decision.decision,
                    CityPdDecision::Selected(intent) if intent.subject_id == config.workplace_id
                )
        })
        .map(|attempt| attempt.receipt.resolve_period)
        .chain(detained)
        .min()
}

/// The first period the organization saw City PD visit its workplace on a case City PD opened from a
/// stoppage: a visit it completed there that the venue published to the organizer. None while the case is
/// only in City PD's file.
pub(crate) fn first_stoppage_visit_seen(
    config: &OrganizerConfig,
    pd: &CityPdRegister,
) -> Option<u64> {
    pd.attempts
        .iter()
        .filter(|attempt| {
            attempt.receipt.outcome == CityPdOutcome::Completed
                && attempt.receipt.player_witness_evidence_id.is_some()
                && pd.state.cases.iter().any(|case| {
                    case.case_id == attempt.receipt.case_id
                        && case.subject_id == config.workplace_id
                        && case.source_kind == CityPdCaseSource::ObservedStoppage
                })
        })
        .map(|attempt| attempt.receipt.resolve_period)
        .min()
}

/// Put `used` in the tree's order: each node after the node it rests on. The State's tree is one line, so a
/// node's depth is its place. A node the catalog does not hold keeps its place after the rest.
pub(crate) fn in_tree_order(used: &mut [OrganizerStateNodeUse]) {
    let catalog = babylon_practice_contract::state_tree_catalog();
    used.sort_by_key(|row| catalog.depth(&row.node).unwrap_or(usize::MAX));
}

/// Name the nodes the State's forces have used on the organization, in the tree's order: the root where the
/// organization saw City PD act on it, the node of each force the organization's own record shows detained a
/// member, and watch-the-workplace where the organization saw a visit on a case opened from a stoppage. A
/// node the State does not hold is never named, and a campaign that does not play the State's tree names
/// none.
pub(super) fn disclose(
    view: &mut OrganizerView,
    config: &OrganizerConfig,
    register: &MaterialWorldRegister,
) {
    let Some((pd, record)) = register
        .city_pd()
        .and_then(|pd| Some((pd, pd.state_tree.as_ref()?)))
    else {
        view.state_nodes_used.clear();
        return;
    };
    let detained = view
        .state_nodes_used
        .iter()
        .map(|used| used.first_period)
        .min();
    view.state_nodes_used
        .retain(|used| record.holding.contains(&used.node));
    let seen = [
        (OBSERVE_PUBLIC_ACTIVITY, first_seen(config, pd, detained)),
        (WATCH_THE_WORKPLACE, first_stoppage_visit_seen(config, pd)),
    ];
    for (slug, first_period) in seen {
        let (Ok(node), Some(first_period)) = (TreeNodeId::new(slug), first_period) else {
            continue;
        };
        if record.holding.contains(&node) {
            view.state_nodes_used
                .push(OrganizerStateNodeUse { node, first_period });
        }
    }
    // Watch-the-workplace stands between City PD's detention node and the fusion center.
    in_tree_order(&mut view.state_nodes_used);
}
