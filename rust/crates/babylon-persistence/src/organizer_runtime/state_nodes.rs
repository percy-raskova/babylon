//! The nodes of the State's tree City PD has used on the controlled organization (ADR344 R3).
//!
//! The organizer's view names a node only once City PD has acted with it on the organization, and never the
//! State's holding. The practice contract names detain-known-organizers from the organization's own record of
//! its detained members. This module adds the root, observe-public-activity, from City PD's register: a case
//! it opened from an act of the organization it observed, or a visit it completed at the workplace.

use babylon_practice_contract::{
    CityPdCaseSource, CityPdDecision, CityPdOutcome, OrganizerConfig, OrganizerStateNodeUse,
    OrganizerView, TreeNodeId, OBSERVE_PUBLIC_ACTIVITY,
};
use babylon_tick::material_world::{CityPdRegister, MaterialWorldRegister};

/// The first period City PD opened a case from an act of the organization it observed at the workplace, or
/// completed a visit there. The case a campaign opens with is its authored opening file, not an act in play.
fn first_observed(config: &OrganizerConfig, pd: &CityPdRegister) -> Option<u64> {
    let cases = pd
        .state
        .cases
        .iter()
        .filter(|case| {
            case.subject_id == config.workplace_id
                && case.source_kind == CityPdCaseSource::ObservedOrganizerReceipt
        })
        .map(|case| case.acquired_period);
    let visits = pd
        .attempts
        .iter()
        .filter(|attempt| {
            attempt.receipt.outcome == CityPdOutcome::Completed
                && matches!(
                    &attempt.decision.decision,
                    CityPdDecision::Selected(intent) if intent.subject_id == config.workplace_id
                )
        })
        .map(|attempt| attempt.receipt.resolve_period);
    cases.chain(visits).min()
}

/// Name the nodes City PD has used on the organization, in the tree's order: the root where City PD's register
/// shows it observed the organization, then what the organization's own record names. A node the State does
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
    view.state_nodes_used
        .retain(|used| record.holding.contains(&used.node));
    let Ok(root) = TreeNodeId::new(OBSERVE_PUBLIC_ACTIVITY) else {
        return;
    };
    if !record.holding.contains(&root) {
        return;
    }
    if let Some(first_period) = first_observed(config, pd) {
        view.state_nodes_used.insert(
            0,
            OrganizerStateNodeUse {
                node: root,
                first_period,
            },
        );
    }
}
