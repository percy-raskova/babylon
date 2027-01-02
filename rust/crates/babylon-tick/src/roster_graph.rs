//! The organization's roster on the graph, for the rules that found and dissolve its locals (ADR420 K3, ADR423).
//!
//! Before the rules of a period run, the engine writes how many members the organization's roster held as the
//! period opened: on the organization's own node, and on each workplace where some of them work. It founds
//! nothing. A rule reads the counts, founds a local where they allow one, holds it with a `HOLDS` tie and
//! dissolves it when its members have gone.
//!
//! It also writes the hours that the organization's members gave in the last period and the paid hours that the
//! forces spent against it (ADR366), on its node, and each local's own part of both on the local's. The parts add
//! up to no more than the whole.
//!
//! A member counted at a workplace is a household of a slice (ADR348 R1), one worker there. A group on the
//! roster whole works in many places and is counted once, on the organization alone. A cadre off
//! the job stays on the roster but leaves the workplace count until returning to work (ADR505).
use crate::class_orientation::Movement;
use crate::material_staffing::{
    self, MaterialStaffingError, StaffingComposition, StaffingEffectContext,
};
use babylon_bsl::causal_contract::{
    self, AuditReceipt, ContractError, EvidenceClass, RuleContract, RuleRole,
};
use babylon_bsl::structural_verbs::{EffectExecutor, PendingWrite, WriteOperand};
use babylon_bsl::write_log::CollectingWriteLog;
use babylon_graph::stable_element::StableElementKey;
use babylon_graph::substrate::{GraphSubstrate, NodeId};
use babylon_practice_contract::{OrganizationRoster, OrganizerConfig, OrganizerState};
use std::collections::BTreeMap;

/// The native composition's governed rule identity: the counted roster.
pub const EVIDENCE_RULE: &str = "organizer/roster";
/// The node of the organization that the player leads.
pub const COLLECTIVE: &str = "wayne-organizing-collective";
/// The node of the workplace committee, the first of its two standing partners.
pub const WORKPLACE_COMMITTEE: &str = "wayne-workplace-committee";
/// The node of the neighborhood contact group, the second.
pub const NEIGHBORHOOD: &str = "wayne-neighborhood-contact-group";
/// 1 on a partner whose agreement with the organization held as the period opened, else 0 (ADR423).
pub const IN_AGREEMENT: &str = "organization/in-agreement";
/// The organization and the partners whose agreements hold, as one group.
pub const COALITION: &str = "COALITION";
/// The people on an organization's roster; 0 for an organization whose roster the game does not keep.
pub const MEMBERS: &str = "organization/members";
/// The organization's members who work at a workplace.
pub const WORKPLACE_MEMBERS: &str = "business/organized-members";
/// The hours the organization's members gave last period; on a local, its members' part of them.
pub const MEMBER_HOURS: &str = "organization/member-hours";
/// The paid hours the forces spent against the organization last period; on a local, those against its members.
pub const POLICE_HOURS: &str = "organization/police-hours";
/// The tie from an organization to one it holds. An organization has at most one that holds it (ADR420 K3).
pub const HOLDS: &str = "HOLDS";
/// The tie from a local to the workplace it organizes.
pub const ORGANIZES: &str = "ORGANIZES";

/// Why the roster could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RosterGraphError {
    /// A member's workplace is no workplace of the economy.
    UnknownWorkplace([u8; 32]),
    Arithmetic,
    Graph(MaterialStaffingError),
    Audit(ContractError),
}

/// The members the roster counts, in all and by the workplace they work at.
fn counts(roster: &OrganizationRoster) -> Option<(u64, BTreeMap<[u8; 32], u64>)> {
    let mut all = 0_u64;
    let mut workplaces = BTreeMap::new();
    for member in roster.members() {
        let households = member.slice.map_or(1, |slice| slice.households);
        all = all.checked_add(households)?;
        if let Some(slice) = member.working_slice() {
            let there: &mut u64 = workplaces.entry(slice.site_id).or_default();
            *there = there.checked_add(households)?;
        }
    }
    Some((all, workplaces))
}

/// Write the roster's counts where they changed, through the observed executor that BSL uses. A world whose
/// scenario declares no `organization/members` keeps no locals, and nothing is written.
pub(crate) fn publish(
    graph: &mut impl GraphSubstrate,
    context: StaffingEffectContext<'_>,
    composition: &StaffingComposition,
    organizer: (&OrganizerConfig, &OrganizerState),
    movement: &Movement,
) -> Result<Vec<AuditReceipt>, RosterGraphError> {
    let (config, state) = organizer;
    let Some(book) = &state.organization else {
        return Ok(Vec::new());
    };
    if !context.types.fields.contains_key(MEMBERS) {
        return Ok(Vec::new());
    }
    let (all, mut workplaces) = counts(&book.roster).ok_or(RosterGraphError::Arithmetic)?;
    let collective = StableElementKey::Node {
        scenario: context.resolver.scenario_scope().to_owned(),
        local_name: COLLECTIVE.to_owned(),
    };
    let node = material_staffing::resolve_node(graph, context, &collective, "ORGANIZATION")
        .map_err(RosterGraphError::Graph)?;
    let mut writes = Vec::new();
    for (field, value) in [
        (MEMBERS, all),
        (MEMBER_HOURS, movement.organization_hours),
        (POLICE_HOURS, movement.repression_hours),
    ] {
        write_changed(graph, node, field, value, Some(0.0), &mut writes)?;
    }
    for (partner, name) in [
        (config.workplace_partner.actor_id, WORKPLACE_COMMITTEE),
        (config.neighborhood_partner.actor_id, NEIGHBORHOOD),
    ] {
        let key = StableElementKey::Node {
            scenario: context.resolver.scenario_scope().to_owned(),
            local_name: name.to_owned(),
        };
        let node = material_staffing::resolve_node(graph, context, &key, "ORGANIZATION")
            .map_err(RosterGraphError::Graph)?;
        let holds = u64::from(state.in_agreement(partner, state.period));
        write_changed(graph, node, IN_AGREEMENT, holds, Some(0.0), &mut writes)?;
    }
    let mut sites = BTreeMap::new();
    for row in composition.bindings() {
        let there = workplaces
            .remove(&row.pool().site_id().as_bytes())
            .unwrap_or_default();
        let node = material_staffing::resolve_node(graph, context, row.subject(), "BUSINESS")
            .map_err(RosterGraphError::Graph)?;
        write_changed(
            graph,
            node,
            WORKPLACE_MEMBERS,
            there,
            Some(0.0),
            &mut writes,
        )?;
        sites.insert(node, row.pool().site_id());
    }
    for (local, workplace) in graph.edges(ORGANIZES) {
        let hours = sites
            .get(&workplace)
            .and_then(|site| movement.workplaces.get(site))
            .copied()
            .unwrap_or_default();
        write_changed(graph, local, MEMBER_HOURS, hours.given, None, &mut writes)?;
        write_changed(graph, local, POLICE_HOURS, hours.against, None, &mut writes)?;
    }
    if let Some((site, _)) = workplaces.pop_first() {
        return Err(RosterGraphError::UnknownWorkplace(site));
    }
    let mut log = CollectingWriteLog::new();
    {
        let mut executor =
            EffectExecutor::observed(context.types, context.enums, EVIDENCE_RULE, &mut log);
        for write in &writes {
            executor
                .apply_pending_write(write, graph)
                .map_err(|error| RosterGraphError::Graph(error.into()))?;
        }
    }
    let contract = RuleContract {
        rule_id: EVIDENCE_RULE.to_owned(),
        role: RuleRole::Mechanic,
        evidence: EvidenceClass::Derived,
    };
    causal_contract::reduce_audit_receipts(&contract, &[], &log.records)
        .map_err(RosterGraphError::Audit)
}

/// Unwritten counts read as zero. A new local has no measurement yet, so its
/// first pair of hours must be written even when either or both are zero.
fn write_changed(
    graph: &impl GraphSubstrate,
    node: NodeId,
    field: &'static str,
    count: u64,
    unwritten: Option<f64>,
    writes: &mut Vec<PendingWrite>,
) -> Result<(), RosterGraphError> {
    let write =
        material_staffing::typed_write(node, field, count).map_err(RosterGraphError::Graph)?;
    let previous = graph.node_attribute(node, field).ok().or(unwritten);
    if previous.map(WriteOperand::Real).as_ref() != Some(&write.operand) {
        writes.push(write);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{counts, OrganizationRoster};
    use babylon_practice_contract::{MemberRole, MemberSlice, OffTheJob, OrganizationMember};

    #[test]
    fn leaving_and_returning_to_work_changes_the_local_count_but_keeps_the_member() {
        let organization = 3;
        let organizer = OrganizationMember::new(organization, [1; 32], 1, MemberRole::Organizer, 1);
        let workplace = MemberSlice {
            site_id: [2; 32],
            unit_id: [3; 32],
            households: 2,
            invited_period: 1,
            apart: None,
        };
        let crew = OrganizationMember::slice_of(organization, [4; 32], workplace, 1);
        let mut cadre = OrganizationMember::slice_of(
            organization,
            [5; 32],
            MemberSlice {
                households: 1,
                ..workplace
            },
            1,
        );
        cadre.role = MemberRole::Cadre;
        let id = cadre.id;
        let members = [organizer, crew, cadre]
            .into_iter()
            .map(|m| (m.id, m))
            .collect();
        let mut roster = OrganizationRoster::new(organization, 8, members).expect("valid roster");
        for (away, workers) in [
            (None, 3),
            (Some(OffTheJob::FullTime { since: 2 }), 2),
            (Some(OffTheJob::Looking { since: 3 }), 2),
            (None, 3),
        ] {
            roster = roster.with_off_the_job(&[(id, away)].into());
            let (members, sites) = counts(&roster).expect("roster counts fit");
            assert_eq!(members, 4);
            assert_eq!(sites[&workplace.site_id], workers);
        }
    }
}
