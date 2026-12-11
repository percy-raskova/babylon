//! The nodes of the State's tree City PD has used on the controlled organization (ADR344 R3).
//!
//! The organizer's view names a node only once City PD has acted with it on the organization where the
//! organization can see it, and never the State's holding. The practice contract names
//! detain-known-organizers from the organization's own record of its detained members. This module adds the
//! root, observe-public-activity, from what the organization saw: a visit City PD completed at the workplace
//! that the venue published to the organizer, or a detention of a member. A case is City PD's own file, which
//! the organization cannot read, so a case alone names nothing (percy's ruling under PER-403).

use babylon_practice_contract::{
    CityPdDecision, CityPdOutcome, OrganizerConfig, OrganizerStateNodeUse, OrganizerView,
    TreeNodeId, OBSERVE_PUBLIC_ACTIVITY,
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

/// Name the nodes City PD has used on the organization, in the tree's order: the root where the organization
/// saw City PD act on it, then what the organization's own record names. A node the State does
/// not hold is never named, and a campaign that does not play the State's tree names none.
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
    let Ok(root) = TreeNodeId::new(OBSERVE_PUBLIC_ACTIVITY) else {
        return;
    };
    if !record.holding.contains(&root) {
        return;
    }
    if let Some(first_period) = first_seen(config, pd, detained) {
        view.state_nodes_used.insert(
            0,
            OrganizerStateNodeUse {
                node: root,
                first_period,
            },
        );
    }
}
