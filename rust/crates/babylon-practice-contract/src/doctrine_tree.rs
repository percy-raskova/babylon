//! An organization's doctrine tree for the first playable (PER-386).
//!
//! Doctrine is a declared line only (the Director's ruling of 2026-12-09):
//! four trunks of three nodes each. The mass line runs social investigation,
//! from the masses to the masses, serve the people. Democratic centralism runs
//! binding meetings, criticism and self-criticism, closed cells. The
//! anti-imperialist line runs the labour aristocracy thesis, oppressed
//! nations, the gender strand. Trade-union economism runs workplace
//! committees, wage demands, thirty for forty. The anti-imperialist root and
//! the economism root exclude each other, so an organization declares one of
//! the two lines on the strike or neither.
//!
//! The line opens acts and targets. A node grants only a practice, a target
//! for a practice, or a tag, never a number. Every organization starts from
//! [`DOCTRINE_BASE_PRACTICES`], the November organizer loop, and the line
//! adds to it. Tags carry no effect here: the verbs, and later the
//! organization's internal life, read them by name.
//!
//! Economism is cheaper and opens the strike at its root, so it tempts. The
//! anti-imperialist line opens the strike too, but aims it among the most
//! exploited and asks more hours of the organization to declare. What either
//! line leads to emerges from the world the organization acts in; nothing
//! here scripts a consequence. Everything here is a pure value: no graph
//! mutation and no I/O.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::{
    EventCost, NodeGrant, NodeTag, PracticeId, PracticeTargetTag, TreeCatalog, TreeHolding,
    TreeKind, TreeNode, TreeNodeId,
};

// --- Mass line ---------------------------------------------------------------

/// Slug of the mass line's root.
pub const SOCIAL_INVESTIGATION: &str = "social-investigation";
/// Slug of the mass line's second node.
pub const FROM_THE_MASSES_TO_THE_MASSES: &str = "from-the-masses-to-the-masses";
/// Slug of the mass line's third node.
pub const SERVE_THE_PEOPLE: &str = "serve-the-people";

/// Tag social investigation sets: the organization's investigations produce
/// findings that its later acts can draw on.
pub const INVESTIGATION_FINDINGS_TAG: &str = "investigation-findings";
/// Tag from the masses to the masses sets: agitation carries what the
/// organization's investigation found back to the people it came from.
pub const AGITATION_FROM_FINDINGS_TAG: &str = "agitation-from-findings";
/// Tag serve the people sets: the organization keeps a base area whose people
/// it serves directly.
pub const BASE_AREA_TAG: &str = "base-area";

/// Designed: half a shift of organizer time to set the investigation method.
const SOCIAL_INVESTIGATION_COST: EventCost = EventCost {
    hours: 4,
    money_micros: 0,
};
/// Designed: one organizer hour each period to keep the method alive.
const SOCIAL_INVESTIGATION_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};
/// Designed: one organizer shift to train members in the method.
const FROM_THE_MASSES_TO_THE_MASSES_COST: EventCost = EventCost {
    hours: 8,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const FROM_THE_MASSES_TO_THE_MASSES_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};
/// Designed: one organizer shift and 200 dollars to open a base area.
const SERVE_THE_PEOPLE_COST: EventCost = EventCost {
    hours: 8,
    money_micros: 200_000_000,
};
/// Designed: two organizer hours each period to keep the base area.
const SERVE_THE_PEOPLE_UPKEEP: EventCost = EventCost {
    hours: 2,
    money_micros: 0,
};

// --- Democratic centralism ---------------------------------------------------

/// Slug of democratic centralism's root.
pub const BINDING_MEETINGS: &str = "binding-meetings";
/// Slug of democratic centralism's second node.
pub const CRITICISM_AND_SELF_CRITICISM: &str = "criticism-and-self-criticism";
/// Slug of democratic centralism's third node.
pub const CLOSED_CELLS: &str = "closed-cells";

/// Tag binding meetings sets: a meeting's decision binds every member.
pub const MEETING_BINDS_MEMBERS_TAG: &str = "meeting-binds-members";
/// Tag criticism and self-criticism sets: members review their own and each
/// other's practice inside the organization.
pub const CRITICISM_SELF_CRITICISM_TAG: &str = "criticism-self-criticism";
/// Tag closed cells sets: members organize in cells that do not know each
/// other's members.
pub const CLOSED_CELLS_TAG: &str = "closed-cells";

/// Designed: half a shift of organizer time to adopt a meeting rule.
const BINDING_MEETINGS_COST: EventCost = EventCost {
    hours: 4,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const BINDING_MEETINGS_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};
/// Designed: one organizer shift to run the first review.
const CRITICISM_AND_SELF_CRITICISM_COST: EventCost = EventCost {
    hours: 8,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const CRITICISM_AND_SELF_CRITICISM_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};
/// Designed: a shift and a half of organizer time and 100 dollars to split
/// the membership into cells.
const CLOSED_CELLS_COST: EventCost = EventCost {
    hours: 12,
    money_micros: 100_000_000,
};
/// Designed: two organizer hours each period to keep the cells apart.
const CLOSED_CELLS_UPKEEP: EventCost = EventCost {
    hours: 2,
    money_micros: 0,
};

// --- Anti-imperialist line ---------------------------------------------------

/// Slug of the anti-imperialist line's root. It excludes
/// [`WORKPLACE_COMMITTEES`].
pub const LABOUR_ARISTOCRACY_THESIS: &str = "labour-aristocracy-thesis";
/// Slug of the anti-imperialist line's second node.
pub const OPPRESSED_NATIONS: &str = "oppressed-nations";
/// Slug of the anti-imperialist line's third node.
pub const GENDER_STRAND: &str = "gender-strand";

/// Tag the labour aristocracy thesis sets: the organization organizes among
/// the most exploited.
pub const ORGANIZE_THE_EXPLOITED_TAG: &str = "organize-the-exploited";
/// Tag the labour aristocracy thesis sets: the organization's strikes stand
/// among the most exploited.
pub const STRIKE_AMONG_THE_EXPLOITED_TAG: &str = "strike-among-the-exploited";
/// Tag oppressed nations sets: the organization works the national strand.
pub const NATIONAL_STRAND_TAG: &str = "national-strand";
/// Tag the gender strand sets: the organization works the gender strand.
pub const GENDER_STRAND_TAG: &str = "gender-strand";
/// Tag the gender strand sets: the organization holds class, nation and
/// gender together.
pub const THREE_STRANDS_TAG: &str = "three-strands";

/// Designed: one organizer shift to study and declare the thesis.
const LABOUR_ARISTOCRACY_THESIS_COST: EventCost = EventCost {
    hours: 8,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const LABOUR_ARISTOCRACY_THESIS_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};
/// Designed: one organizer shift.
const OPPRESSED_NATIONS_COST: EventCost = EventCost {
    hours: 8,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const OPPRESSED_NATIONS_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};
/// Designed: one organizer shift.
const GENDER_STRAND_COST: EventCost = EventCost {
    hours: 8,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const GENDER_STRAND_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};

// --- Trade-union economism ---------------------------------------------------

/// Slug of trade-union economism's root. It excludes
/// [`LABOUR_ARISTOCRACY_THESIS`].
pub const WORKPLACE_COMMITTEES: &str = "workplace-committees";
/// Slug of trade-union economism's second node.
pub const WAGE_DEMANDS: &str = "wage-demands";
/// Slug of trade-union economism's third node.
pub const THIRTY_FOR_FORTY: &str = "thirty-for-forty";

/// Tag workplace committees sets: the organization's core is the workplace.
pub const CORE_WORKPLACE_TAG: &str = "core-workplace";
/// Tag wage demands sets: the organization's demands are wage demands.
pub const WAGE_DEMANDS_TAG: &str = "wage-demands";
/// Tag thirty for forty sets: the organization campaigns for thirty hours'
/// work at forty hours' pay.
pub const SHORTER_HOURS_CAMPAIGN_TAG: &str = "shorter-hours-campaign";

/// Designed: half a shift of organizer time to set up a committee.
const WORKPLACE_COMMITTEES_COST: EventCost = EventCost {
    hours: 4,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const WORKPLACE_COMMITTEES_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};
/// Designed: half a shift of organizer time.
const WAGE_DEMANDS_COST: EventCost = EventCost {
    hours: 4,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const WAGE_DEMANDS_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};
/// Designed: half a shift of organizer time.
const THIRTY_FOR_FORTY_COST: EventCost = EventCost {
    hours: 4,
    money_micros: 0,
};
/// Designed: one organizer hour each period.
const THIRTY_FOR_FORTY_UPKEEP: EventCost = EventCost {
    hours: 1,
    money_micros: 0,
};

// --- Base set and catalog ----------------------------------------------------

/// The (practice, target kind) pairs every organization has with no
/// doctrine: the November organizer loop of investigating a facility,
/// organizing a class and mutual aid for a class.
pub const DOCTRINE_BASE_PRACTICES: [(PracticeId, PracticeTargetTag); 3] = [
    (PracticeId::Investigate, PracticeTargetTag::Facility),
    (PracticeId::Organize, PracticeTargetTag::SocialClass),
    (PracticeId::MutualAid, PracticeTargetTag::SocialClass),
];

fn slug_id(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("the doctrine tree slugs are authored slugs")
}

fn slug_tag(slug: &str) -> NodeTag {
    NodeTag::new(slug).expect("the doctrine tree tags are authored slugs")
}

fn sets_tag(slug: &str) -> NodeGrant {
    NodeGrant::SetsTag(slug_tag(slug))
}

/// The grants that open `practice` aimed at `target`. Opening a practice alone
/// opens nothing, so the pair always travels together.
fn opens(practice: PracticeId, target: PracticeTargetTag) -> [NodeGrant; 2] {
    [
        NodeGrant::OpensPractice(practice),
        NodeGrant::ValidTarget { practice, target },
    ]
}

/// A doctrine node hanging from `parent`, which is also its only requirement.
fn doctrine_node(
    slug: &str,
    parent: Option<&str>,
    cost: EventCost,
    upkeep: EventCost,
    grants: Vec<NodeGrant>,
) -> TreeNode {
    let parent = parent.map(slug_id);
    TreeNode {
        id: slug_id(slug),
        tree: TreeKind::Doctrine,
        requires: parent.iter().cloned().collect(),
        parent,
        excludes: BTreeSet::new(),
        cost,
        upkeep,
        grants,
    }
}

/// The mass line: social investigation, from the masses to the masses, serve
/// the people.
fn mass_line() -> [TreeNode; 3] {
    let social_investigation = doctrine_node(
        SOCIAL_INVESTIGATION,
        None,
        SOCIAL_INVESTIGATION_COST,
        SOCIAL_INVESTIGATION_UPKEEP,
        vec![sets_tag(INVESTIGATION_FINDINGS_TAG)],
    );
    let mut from_the_masses = Vec::from(opens(PracticeId::Agitate, PracticeTargetTag::SocialClass));
    from_the_masses.push(sets_tag(AGITATION_FROM_FINDINGS_TAG));
    let from_the_masses = doctrine_node(
        FROM_THE_MASSES_TO_THE_MASSES,
        Some(SOCIAL_INVESTIGATION),
        FROM_THE_MASSES_TO_THE_MASSES_COST,
        FROM_THE_MASSES_TO_THE_MASSES_UPKEEP,
        from_the_masses,
    );
    let serve_the_people = doctrine_node(
        SERVE_THE_PEOPLE,
        Some(FROM_THE_MASSES_TO_THE_MASSES),
        SERVE_THE_PEOPLE_COST,
        SERVE_THE_PEOPLE_UPKEEP,
        vec![sets_tag(BASE_AREA_TAG)],
    );
    [social_investigation, from_the_masses, serve_the_people]
}

/// Democratic centralism: binding meetings, criticism and self-criticism,
/// closed cells.
fn democratic_centralism() -> [TreeNode; 3] {
    let binding_meetings = doctrine_node(
        BINDING_MEETINGS,
        None,
        BINDING_MEETINGS_COST,
        BINDING_MEETINGS_UPKEEP,
        vec![sets_tag(MEETING_BINDS_MEMBERS_TAG)],
    );
    let criticism = doctrine_node(
        CRITICISM_AND_SELF_CRITICISM,
        Some(BINDING_MEETINGS),
        CRITICISM_AND_SELF_CRITICISM_COST,
        CRITICISM_AND_SELF_CRITICISM_UPKEEP,
        vec![sets_tag(CRITICISM_SELF_CRITICISM_TAG)],
    );
    let closed_cells = doctrine_node(
        CLOSED_CELLS,
        Some(CRITICISM_AND_SELF_CRITICISM),
        CLOSED_CELLS_COST,
        CLOSED_CELLS_UPKEEP,
        vec![sets_tag(CLOSED_CELLS_TAG)],
    );
    [binding_meetings, criticism, closed_cells]
}

/// The anti-imperialist line: the labour aristocracy thesis, oppressed
/// nations, the gender strand. Its root excludes the economism root.
fn anti_imperialist_line() -> [TreeNode; 3] {
    let mut thesis_grants = Vec::from(opens(PracticeId::Strike, PracticeTargetTag::LaborProcess));
    thesis_grants.push(sets_tag(ORGANIZE_THE_EXPLOITED_TAG));
    thesis_grants.push(sets_tag(STRIKE_AMONG_THE_EXPLOITED_TAG));
    let mut labour_aristocracy = doctrine_node(
        LABOUR_ARISTOCRACY_THESIS,
        None,
        LABOUR_ARISTOCRACY_THESIS_COST,
        LABOUR_ARISTOCRACY_THESIS_UPKEEP,
        thesis_grants,
    );
    labour_aristocracy.excludes = BTreeSet::from([slug_id(WORKPLACE_COMMITTEES)]);
    let mut nations_grants =
        Vec::from(opens(PracticeId::Organize, PracticeTargetTag::Organization));
    nations_grants.push(sets_tag(NATIONAL_STRAND_TAG));
    let oppressed_nations = doctrine_node(
        OPPRESSED_NATIONS,
        Some(LABOUR_ARISTOCRACY_THESIS),
        OPPRESSED_NATIONS_COST,
        OPPRESSED_NATIONS_UPKEEP,
        nations_grants,
    );
    let gender_strand = doctrine_node(
        GENDER_STRAND,
        Some(OPPRESSED_NATIONS),
        GENDER_STRAND_COST,
        GENDER_STRAND_UPKEEP,
        vec![sets_tag(GENDER_STRAND_TAG), sets_tag(THREE_STRANDS_TAG)],
    );
    [labour_aristocracy, oppressed_nations, gender_strand]
}

/// Trade-union economism: workplace committees, wage demands, thirty for
/// forty. Its root excludes the anti-imperialist root.
fn trade_union_economism() -> [TreeNode; 3] {
    let mut committee_grants =
        Vec::from(opens(PracticeId::Strike, PracticeTargetTag::LaborProcess));
    committee_grants.push(sets_tag(CORE_WORKPLACE_TAG));
    let mut workplace_committees = doctrine_node(
        WORKPLACE_COMMITTEES,
        None,
        WORKPLACE_COMMITTEES_COST,
        WORKPLACE_COMMITTEES_UPKEEP,
        committee_grants,
    );
    workplace_committees.excludes = BTreeSet::from([slug_id(LABOUR_ARISTOCRACY_THESIS)]);
    let wage_demands = doctrine_node(
        WAGE_DEMANDS,
        Some(WORKPLACE_COMMITTEES),
        WAGE_DEMANDS_COST,
        WAGE_DEMANDS_UPKEEP,
        vec![sets_tag(WAGE_DEMANDS_TAG)],
    );
    let mut hours_grants = Vec::from(opens(PracticeId::Agitate, PracticeTargetTag::SocialClass));
    hours_grants.push(sets_tag(SHORTER_HOURS_CAMPAIGN_TAG));
    let thirty_for_forty = doctrine_node(
        THIRTY_FOR_FORTY,
        Some(WAGE_DEMANDS),
        THIRTY_FOR_FORTY_COST,
        THIRTY_FOR_FORTY_UPKEEP,
        hours_grants,
    );
    [workplace_committees, wage_demands, thirty_for_forty]
}

/// The doctrine catalog: four trunks of three nodes, the anti-imperialist and
/// economism roots excluding each other.
///
/// # Panics
///
/// Never: the authored nodes form a valid catalog, as the tests pin.
#[must_use]
pub fn doctrine_tree_catalog() -> TreeCatalog {
    let nodes = [
        mass_line(),
        democratic_centralism(),
        anti_imperialist_line(),
        trade_union_economism(),
    ]
    .into_iter()
    .flatten()
    .collect();
    TreeCatalog::new(nodes).expect("the authored doctrine tree is a valid catalog")
}

/// The (practice, target kind) pairs an organization holding `holding` may
/// take: [`DOCTRINE_BASE_PRACTICES`] and every target its held nodes open.
///
/// A node that opens a practice also opens its target, because a practice
/// with no target names nothing to aim at; the target grants carry the
/// practice.
#[must_use]
pub fn available_practice_targets(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
) -> BTreeSet<(PracticeId, PracticeTargetTag)> {
    let mut available: BTreeSet<(PracticeId, PracticeTargetTag)> =
        DOCTRINE_BASE_PRACTICES.into_iter().collect();
    available.extend(crate::granted_targets(catalog, holding));
    available
}

/// Whether an organization holding `holding` may aim `practice` at `target`.
///
/// A practice of the base loop stays open at every target the organizer's loop already aims it at:
/// the standing-work controls and partner contacts file as organizing an organization, and no ruling
/// closes them. A practice outside the base loop, agitation or the strike, is open only at a target a
/// held node opens, as [`available_practice_targets`] lists.
#[must_use]
pub fn doctrine_opens(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    practice: PracticeId,
    target: PracticeTargetTag,
) -> bool {
    DOCTRINE_BASE_PRACTICES
        .iter()
        .any(|(base, _)| *base == practice)
        || available_practice_targets(catalog, holding).contains(&(practice, target))
}

/// The nodes that change nothing in play yet (ADR411 N1): no rule reads what they grant, and no node
/// that a rule does read stands on them. A node leaves this list in the change that gives it work.
pub const DOCTRINE_NOT_OPEN: [&str; 6] = [
    SERVE_THE_PEOPLE,
    BINDING_MEETINGS,
    CRITICISM_AND_SELF_CRITICISM,
    CLOSED_CELLS,
    OPPRESSED_NATIONS,
    GENDER_STRAND,
];

/// Which nodes of the doctrine tree a campaign plays. A campaign saved before the choice existed
/// carries none and reads as the default, so its idle nodes stop costing it hours.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DoctrineLines {
    /// The nodes that do something, or lead to one that does. A node of [`DOCTRINE_NOT_OPEN`] cannot
    /// be declared, and one already held is kept and takes no upkeep.
    #[default]
    WithWork,
    /// Every node of the tree, at its authored price.
    Whole,
}

impl DoctrineLines {
    /// Whether the campaign's organization can declare `node`, as far as the tree has work for it.
    #[must_use]
    pub fn opens(self, node: &TreeNodeId) -> bool {
        match self {
            Self::WithWork => !DOCTRINE_NOT_OPEN.contains(&node.as_str()),
            Self::Whole => true,
        }
    }

    /// The catalog as the campaign plays it: a node that is not open takes no upkeep. Its adoption
    /// cost stays as authored, because a saved campaign's records are checked against it.
    ///
    /// # Panics
    ///
    /// Never: taking upkeep away from a valid catalog leaves it valid.
    #[must_use]
    pub fn catalog(self) -> TreeCatalog {
        let nodes = doctrine_tree_catalog()
            .nodes()
            .cloned()
            .map(|mut node| {
                if !self.opens(&node.id) {
                    node.upkeep = EventCost::default();
                }
                node
            })
            .collect();
        TreeCatalog::new(nodes).expect("a catalog with less upkeep is still a catalog")
    }

    /// Whether this is the choice a saved campaign leaves unwritten.
    #[must_use]
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[cfg(test)]
mod tests {
    use super::{doctrine_tree_catalog, DOCTRINE_BASE_PRACTICES};
    use crate::intent;
    use crate::NodeGrant;

    #[test]
    fn every_doctrine_target_is_in_the_closed_practice_table() {
        for (practice, target) in DOCTRINE_BASE_PRACTICES {
            assert!(
                intent::target_is_valid(practice, target),
                "the base pair {practice:?} at {target:?} is outside the closed table"
            );
        }
        for node in doctrine_tree_catalog().nodes() {
            for grant in &node.grants {
                if let NodeGrant::ValidTarget { practice, target } = grant {
                    assert!(
                        intent::target_is_valid(*practice, *target),
                        "{} opens {practice:?} at {target:?}, outside the closed table",
                        node.id
                    );
                }
            }
        }
    }
}
