//! The State's tech tree for the first playable (PER-387).
//!
//! The State's tree is six nodes in nearly a straight line (percy, 2026-12-08,
//! Q3): observe public activity (1), detain known organizers (2), watch the
//! workplace (3), informant (4), fusion center (5) and federal charges (6).
//! Nodes 1 to 3 may be adopted (ADR344 R3, approved 2026-12-09), nodes 5
//! and 6 since the Director's ruling of 2026-12-12 (ADR347 C), and the
//! informant since her ruling of 2026-12-18 (ADR369): fascist and liberal
//! households give City PD informants, and some liberal ones won't.
//!
//! Each node has a payer, the force whose paid time keeps it
//! ([`state_tree_payer`]): City PD for nodes 1 to 4, the state force for the
//! fusion center and the federal force for federal charges.
//!
//! The State advances by its budget and its perceived threat together.
//! Perceived threat is what City PD has documented: its open cases on known
//! public organizing, the known size of the organization, and the
//! organization's public acts in the last 13 turns, as the Director ruled on
//! 2026-12-12 (ADR344 R4): "Threat counts documented agitation, contacts and
//! called strikes over 13 turns; steady public work escalates the State, quiet
//! turns let it cool." No rule here compares an amount with a designed
//! constant that sets where the answer turns. The State adopts when its threat
//! has grown since its last adoption, by its own counts, and when its own
//! available hours and money pay the node's cost and upkeep. A node only opens
//! acts or sets tags, never a numeric bonus.
//!
//! A higher tier joins only after the tier below it has detained (the
//! Director's ruling of 2026-12-16): the state force's fusion center only once
//! City PD has detained someone and the organization has outlasted it, and the
//! federal force's charges only once the state force has. Escalation answers
//! the organization's survival, not one more documented act. Everything here
//! is a pure value: no graph mutation and no I/O.

use std::cmp::Ordering;
use std::collections::BTreeSet;

use babylon_kernel::content_digest;
use serde::Serialize;

use crate::{
    AdoptionRefusal, CausalEvent, CityPdCase, CityPdCaseSource, CityPdCaseStatus, EventActor,
    EventCause, EventCost, EventError, ForceKind, NodeGrant, NodeTag, TreeCatalog, TreeHolding,
    TreeKind, TreeNode, TreeNodeId,
};

/// Slug of the root node, held at the opening.
pub const OBSERVE_PUBLIC_ACTIVITY: &str = "observe-public-activity";
/// Slug of node 2 in the line, which opens `DETAIN_KNOWN_ORGANIZER` (ADR344 R1).
pub const DETAIN_KNOWN_ORGANIZERS: &str = "detain-known-organizers";
/// Slug of node 3 in the line.
pub const WATCH_THE_WORKPLACE: &str = "watch-the-workplace";
/// Tag the root sets: the State watches public organizing.
pub const OBSERVE_PUBLIC_ACTIVITY_TAG: &str = "state-observe-public-activity";
/// Tag detain-known-organizers sets: City PD may detain the best-documented
/// participant of an organization its file documents.
pub const DETAIN_KNOWN_ORGANIZER_TAG: &str = "state-detain-known-organizer";
/// Tag watch-the-workplace sets: a case may open from a strike at a workplace
/// that City PD's file links to the organization.
pub const CASES_FROM_STRIKES_TAG: &str = "state-cases-from-strikes";

/// Slug of node 4 in the line, which City PD pays for (ADR369 R1).
pub const INFORMANT: &str = "informant";
/// Tag the informant sets: City PD runs informants from the households that go along with it,
/// and they sit at its table in a fight (ADR369 R2).
pub const INFORMANT_TAG: &str = "state-informant";

/// Slug of node 5 in the line, which the state force pays for (ADR347 C.1).
pub const FUSION_CENTER: &str = "fusion-center";
/// Slug of node 6 in the line, which the federal force pays for (ADR347 C.1).
pub const FEDERAL_CHARGES: &str = "federal-charges";
/// Tag the fusion center sets: the state force may weigh members on the file
/// it pools with City PD's.
pub const FUSION_CENTER_TAG: &str = "state-fusion-center";
/// Tag federal charges sets: the federal force may weigh members.
pub const FEDERAL_CHARGES_TAG: &str = "state-federal-charges";

// Designed: the root is held at the opening and is never adopted, so its
// adoption spends nothing.
const OBSERVE_PUBLIC_ACTIVITY_COST: EventCost = EventCost {
    hours: 0,
    money_micros: 0,
};
// Designed: half a shift of investigator time each period at the City PD
// fixture wage of 24 dollars an hour.
const OBSERVE_PUBLIC_ACTIVITY_UPKEEP: EventCost = EventCost {
    hours: 4,
    money_micros: 96_000_000,
};
// Designed: one investigator week to assemble the files a detention rests on,
// at 24 dollars an hour.
const DETAIN_KNOWN_ORGANIZERS_COST: EventCost = EventCost {
    hours: 40,
    money_micros: 960_000_000,
};
// Designed: one investigator shift each period to keep those files current, at
// 24 dollars an hour.
const DETAIN_KNOWN_ORGANIZERS_UPKEEP: EventCost = EventCost {
    hours: 8,
    money_micros: 192_000_000,
};
// Designed: one investigator week to set up the workplace file, at 24 dollars
// an hour.
const WATCH_THE_WORKPLACE_COST: EventCost = EventCost {
    hours: 40,
    money_micros: 960_000_000,
};
// Designed: one investigator shift each period to keep the workplace file, at
// 24 dollars an hour.
const WATCH_THE_WORKPLACE_UPKEEP: EventCost = EventCost {
    hours: 8,
    money_micros: 192_000_000,
};

// Designed: node 3's cost, so the tree adds no number (ADR369 R1, Amendment AO): one
// investigator week to recruit and vet the first informants, at 24 dollars an hour.
const INFORMANT_COST: EventCost = WATCH_THE_WORKPLACE_COST;
// Designed: node 3's upkeep, one investigator shift each period to handle them.
const INFORMANT_UPKEEP: EventCost = WATCH_THE_WORKPLACE_UPKEEP;
// Designed: node 3's cost, so the tree adds no number (ADR347 C.1, Amendment
// AO): one officer week to set up the shared desk, at 24 dollars an hour.
const FUSION_CENTER_COST: EventCost = WATCH_THE_WORKPLACE_COST;
// Designed: node 3's upkeep, one officer shift each period to keep the desk.
const FUSION_CENTER_UPKEEP: EventCost = WATCH_THE_WORKPLACE_UPKEEP;
// Designed: node 3's cost, one agent week to open the federal case file.
const FEDERAL_CHARGES_COST: EventCost = WATCH_THE_WORKPLACE_COST;
// Designed: node 3's upkeep, one agent shift each period to keep it.
const FEDERAL_CHARGES_UPKEEP: EventCost = WATCH_THE_WORKPLACE_UPKEEP;

/// How many periods back the State counts the public acts City PD has documented: the 13 turns
/// of the Director's rulings of 2026-12-08 (Q3) and 2026-12-12 ("over 13 turns", ADR344 R4),
/// the period it decides in and the 12 before it.
///
/// Designed, by the Director: one year of four-week periods. It stands where a memory shape
/// would, under Amendment AO. Gameplay: the player can read the window and plan against it, so
/// steady public work escalates the State and a quiet spell lets it cool on a clock the player
/// sees. Realism: a police file judges an organization by its record over the past year, and
/// an act drops out of that review a year on. Effort: a principled number would need an
/// observed account of how fast a police unit's attention to a public act decays, which no
/// source this game holds supplies, for a count that only orders the State's next step.
pub const PUBLIC_ACT_MEMORY_PERIODS: u64 = 13;

/// Domain of the content digest that names a State tree decision. Version 2: the third count
/// is the public acts City PD has documented, no longer the strikes its cases record.
pub const STATE_TREE_DECISION_DOMAIN_BYTES: &[u8] = b"babylon.state-tree-decision.v2";

fn slug_id(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("the State tree slugs are authored slugs")
}

fn slug_tag(slug: &str) -> NodeTag {
    NodeTag::new(slug).expect("the State tree tags are authored slugs")
}

/// The State's catalog: the nodes that may be adopted now.
///
/// # Panics
///
/// Never: the authored nodes form a valid catalog, as the tests pin.
#[must_use]
pub fn state_tree_catalog() -> TreeCatalog {
    let root = slug_id(OBSERVE_PUBLIC_ACTIVITY);
    let observe = TreeNode {
        id: root.clone(),
        tree: TreeKind::State,
        parent: None,
        requires: BTreeSet::new(),
        excludes: BTreeSet::new(),
        cost: OBSERVE_PUBLIC_ACTIVITY_COST,
        upkeep: OBSERVE_PUBLIC_ACTIVITY_UPKEEP,
        grants: vec![NodeGrant::SetsTag(slug_tag(OBSERVE_PUBLIC_ACTIVITY_TAG))],
    };
    let detain_id = slug_id(DETAIN_KNOWN_ORGANIZERS);
    let detain = TreeNode {
        id: detain_id.clone(),
        tree: TreeKind::State,
        parent: Some(root.clone()),
        requires: BTreeSet::from([root]),
        excludes: BTreeSet::new(),
        cost: DETAIN_KNOWN_ORGANIZERS_COST,
        upkeep: DETAIN_KNOWN_ORGANIZERS_UPKEEP,
        grants: vec![NodeGrant::SetsTag(slug_tag(DETAIN_KNOWN_ORGANIZER_TAG))],
    };
    let watch_id = slug_id(WATCH_THE_WORKPLACE);
    let watch = TreeNode {
        id: watch_id.clone(),
        tree: TreeKind::State,
        parent: Some(detain_id.clone()),
        requires: BTreeSet::from([detain_id]),
        excludes: BTreeSet::new(),
        cost: WATCH_THE_WORKPLACE_COST,
        upkeep: WATCH_THE_WORKPLACE_UPKEEP,
        grants: vec![NodeGrant::SetsTag(slug_tag(CASES_FROM_STRIKES_TAG))],
    };
    let informant_id = slug_id(INFORMANT);
    let informant = TreeNode {
        id: informant_id.clone(),
        tree: TreeKind::State,
        parent: Some(watch_id.clone()),
        requires: BTreeSet::from([watch_id]),
        excludes: BTreeSet::new(),
        cost: INFORMANT_COST,
        upkeep: INFORMANT_UPKEEP,
        grants: vec![NodeGrant::SetsTag(slug_tag(INFORMANT_TAG))],
    };
    let fusion_id = slug_id(FUSION_CENTER);
    let fusion = TreeNode {
        id: fusion_id.clone(),
        tree: TreeKind::State,
        parent: Some(informant_id.clone()),
        requires: BTreeSet::from([informant_id]),
        excludes: BTreeSet::new(),
        cost: FUSION_CENTER_COST,
        upkeep: FUSION_CENTER_UPKEEP,
        grants: vec![NodeGrant::SetsTag(slug_tag(FUSION_CENTER_TAG))],
    };
    let federal = TreeNode {
        id: slug_id(FEDERAL_CHARGES),
        tree: TreeKind::State,
        parent: Some(fusion_id.clone()),
        requires: BTreeSet::from([fusion_id]),
        excludes: BTreeSet::new(),
        cost: FEDERAL_CHARGES_COST,
        upkeep: FEDERAL_CHARGES_UPKEEP,
        grants: vec![NodeGrant::SetsTag(slug_tag(FEDERAL_CHARGES_TAG))],
    };
    TreeCatalog::new(vec![observe, detain, watch, informant, fusion, federal])
        .expect("the authored State tree is a valid catalog")
}

/// The force that pays for a node of the State's tree (ADR347 C.2): City PD
/// for nodes 1 to 4 (the informant by ADR369 R1), the state force for the fusion center and the federal
/// force for federal charges. None for a node the catalog does not hold.
#[must_use]
pub fn state_tree_payer(node: &TreeNodeId) -> Option<ForceKind> {
    match node.as_str() {
        OBSERVE_PUBLIC_ACTIVITY | DETAIN_KNOWN_ORGANIZERS | WATCH_THE_WORKPLACE | INFORMANT => {
            Some(ForceKind::CityPd)
        }
        FUSION_CENTER => Some(ForceKind::StatePolice),
        FEDERAL_CHARGES => Some(ForceKind::Federal),
        _ => None,
    }
}

/// The State's holding at the opening: the root alone.
///
/// # Panics
///
/// Never for [`state_tree_catalog`]: the root has no requirement and costs
/// nothing.
#[must_use]
pub fn state_tree_opening_holding(catalog: &TreeCatalog) -> TreeHolding {
    crate::adopt(
        catalog,
        &TreeHolding::new(),
        &slug_id(OBSERVE_PUBLIC_ACTIVITY),
        OBSERVE_PUBLIC_ACTIVITY_COST,
    )
    .expect("the root has no requirement and costs nothing")
}

/// What City PD has documented of the threat, as three counts.
///
/// The counts compare without weights, as a partial order: one threat is
/// greater than another only when no count is lower and at least one is
/// higher. Two threats where one count rose and another fell do not compare.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct PerceivedThreat {
    /// City PD's open cases on known public organizing.
    pub open_cases: u64,
    /// The known size of the organization.
    pub known_members: u64,
    /// The organization's public acts City PD has documented in the last 13 turns
    /// ([`public_acts_documented`]).
    pub public_acts_last_13: u64,
}

/// How many of the organization's public acts City PD has documented whose act fell in the
/// [`PUBLIC_ACT_MEMORY_PERIODS`] periods that end with `period`.
///
/// Each is a case City PD opened on a public record of an act of the organization's that a
/// paid visit read from the workplace's venue: a held agitation, a completed contact or a
/// called strike (`CityPdCaseSource::ObservedOrganizerReceipt`), documented by `period`. One
/// record is one act, and the act's period is the record's, so a case counts from the period it
/// was documented until 13 periods after its act, open or closed. The desk's own opening notice
/// is no act of the organization's, and a case opened from a stoppage is City PD's file on a
/// call the venue already publishes, so neither counts here; both count among the open cases.
#[must_use]
pub fn public_acts_documented(cases: &[CityPdCase], period: u64) -> u64 {
    let mut count = 0_u64;
    for case in cases {
        if case.source_kind == CityPdCaseSource::ObservedOrganizerReceipt
            && case.acquired_period <= period
            && case.observed_period <= period
            && period - case.observed_period < PUBLIC_ACT_MEMORY_PERIODS
        {
            count = count.saturating_add(1);
        }
    }
    count
}

impl PerceivedThreat {
    /// The threat City PD's case list documents at the end of `period`, with the caller's
    /// known member count: its open cases, and the public acts it has documented in the 13
    /// periods that end with `period`.
    #[must_use]
    pub fn from_city_pd(cases: &[CityPdCase], known_members: u64, period: u64) -> Self {
        let mut open_cases = 0_u64;
        for case in cases {
            if case.status == CityPdCaseStatus::Open {
                open_cases = open_cases.saturating_add(1);
            }
        }
        Self {
            open_cases,
            known_members,
            public_acts_last_13: public_acts_documented(cases, period),
        }
    }

    /// Whether this threat is greater than `earlier`: no count lower and at
    /// least one higher.
    #[must_use]
    pub fn has_grown_since(&self, earlier: &Self) -> bool {
        self.partial_cmp(earlier) == Some(Ordering::Greater)
    }

    fn counts(self) -> [u64; 3] {
        [
            self.open_cases,
            self.known_members,
            self.public_acts_last_13,
        ]
    }
}

impl PartialOrd for PerceivedThreat {
    /// The product order on the three counts, with no weight on any of them.
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        let mut any_less = false;
        let mut any_greater = false;
        for (mine, theirs) in self.counts().into_iter().zip(other.counts()) {
            match mine.cmp(&theirs) {
                Ordering::Less => any_less = true,
                Ordering::Greater => any_greater = true,
                Ordering::Equal => {}
            }
        }
        match (any_less, any_greater) {
            (false, false) => Some(Ordering::Equal),
            (false, true) => Some(Ordering::Greater),
            (true, false) => Some(Ordering::Less),
            (true, true) => None,
        }
    }
}

/// What the State remembers of its own last adoption.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StateTreeMemory {
    /// The perceived threat when the State last adopted a node. At the
    /// opening, the zero threat.
    pub threat_at_last_adoption: PerceivedThreat,
    /// The period of the last adoption. None at the opening.
    pub last_adoption_period: Option<u64>,
}

impl StateTreeMemory {
    /// The memory after adopting at `period` with threat `threat_now`.
    #[must_use]
    pub const fn after_adoption(threat_now: PerceivedThreat, period: u64) -> Self {
        Self {
            threat_at_last_adoption: threat_now,
            last_adoption_period: Some(period),
        }
    }
}

/// Why the State holds this period.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StateHoldReason {
    /// Every node in the catalog is held or not yet open.
    NothingLeft,
    /// The next node's payer is a tier above City PD, and the tier below it has not yet
    /// detained anyone in a period before this one: the organization has not yet outlasted a
    /// detention by that tier.
    TierBelowHasNotDetained,
    /// The threat has not grown since the last adoption.
    ThreatNotGrown,
    /// The State cannot pay the next node's cost plus its upkeep over the
    /// horizon.
    CannotPay,
}

/// The State's tree decision for one period.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StateAdoptionDecision {
    /// Adopt the next node in line.
    Adopt(TreeNodeId),
    /// Adopt nothing.
    Hold(StateHoldReason),
}

/// The next node in line: the shallowest unheld node, then by id, that the
/// holding may adopt apart from its cost.
#[must_use]
pub fn state_tree_next_in_line<'catalog>(
    catalog: &'catalog TreeCatalog,
    holding: &TreeHolding,
) -> Option<&'catalog TreeNode> {
    catalog
        .nodes()
        .filter(|node| crate::check_adoption(catalog, holding, &node.id, node.cost).is_ok())
        .min_by_key(|node| (catalog.depth(&node.id), &node.id))
}

/// What remains of `available` after `upkeep` for `periods` periods, or None
/// when the upkeep exceeds it or overflows.
fn after_upkeep(available: EventCost, upkeep: EventCost, periods: u64) -> Option<EventCost> {
    let hours = upkeep.hours.checked_mul(periods)?;
    let money = upkeep.money_micros.checked_mul(i128::from(periods))?;
    let remaining = EventCost {
        hours: available.hours.checked_sub(hours)?,
        money_micros: available.money_micros.checked_sub(money)?,
    };
    (remaining.money_micros >= 0).then_some(remaining)
}

/// Whether the tier below the payer of `node` has detained, as a higher tier
/// requires before it joins (the Director's ruling of 2026-12-16): always for
/// a node City PD pays for, and for a node a higher force pays for only when
/// `detained`, the forces that began a detention in a period before the one
/// the State decides in, holds the force one tier below that payer.
#[must_use]
pub fn tier_below_has_detained(node: &TreeNodeId, detained: &BTreeSet<ForceKind>) -> bool {
    state_tree_payer(node)
        .and_then(ForceKind::tier_below)
        .is_none_or(|below| detained.contains(&below))
}

/// Decide whether the State adopts its next node this period.
///
/// The State adopts the next node in line only when the tier below the node's
/// payer has detained ([`tier_below_has_detained`] of `detained`), when
/// `threat_now` has grown since [`StateTreeMemory::threat_at_last_adoption`]
/// and when `available` pays the node's cost plus its upkeep for
/// `upkeep_horizon_periods` periods, the State's own budget period. The checks
/// run in this order: nothing left, tier below has not detained, threat not
/// grown, cannot pay.
#[must_use]
pub fn decide_state_adoption(
    catalog: &TreeCatalog,
    holding: &TreeHolding,
    memory: &StateTreeMemory,
    threat_now: &PerceivedThreat,
    detained: &BTreeSet<ForceKind>,
    available: EventCost,
    upkeep_horizon_periods: u64,
) -> StateAdoptionDecision {
    let Some(next) = state_tree_next_in_line(catalog, holding) else {
        return StateAdoptionDecision::Hold(StateHoldReason::NothingLeft);
    };
    if !tier_below_has_detained(&next.id, detained) {
        return StateAdoptionDecision::Hold(StateHoldReason::TierBelowHasNotDetained);
    }
    if !threat_now.has_grown_since(&memory.threat_at_last_adoption) {
        return StateAdoptionDecision::Hold(StateHoldReason::ThreatNotGrown);
    }
    let Some(for_adoption) = after_upkeep(available, next.upkeep, upkeep_horizon_periods) else {
        return StateAdoptionDecision::Hold(StateHoldReason::CannotPay);
    };
    match crate::check_adoption(catalog, holding, &next.id, for_adoption) {
        Ok(()) => StateAdoptionDecision::Adopt(next.id.clone()),
        Err(AdoptionRefusal::Unaffordable) => {
            StateAdoptionDecision::Hold(StateHoldReason::CannotPay)
        }
        Err(
            AdoptionRefusal::UnknownNode(_)
            | AdoptionRefusal::AlreadyHeld
            | AdoptionRefusal::MissingRequirement(_)
            | AdoptionRefusal::Excluded(_),
        ) => unreachable!("state_tree_next_in_line admits only a node open apart from its cost"),
    }
}

/// The digest of what the State decided from: the threat now, its memory, the
/// force whose paid time it read and what that force had available, under
/// [`STATE_TREE_DECISION_DOMAIN_BYTES`].
///
/// The bytes are the domain, a zero separator, then big-endian fields: the
/// three current counts, the three remembered counts, a presence byte and the
/// last adoption period (zero when absent), the available hours and the
/// available money in micros. A payer above City PD appends one byte, 2 for
/// the state force and 3 for the federal force; City PD appends none, so a
/// decision City PD pays for keeps the digest it had before the other forces
/// (ADR347 E.1).
#[must_use]
pub fn state_tree_decision_digest(
    threat_now: &PerceivedThreat,
    memory: &StateTreeMemory,
    payer: ForceKind,
    available: EventCost,
) -> [u8; 32] {
    let mut bytes = Vec::from(STATE_TREE_DECISION_DOMAIN_BYTES);
    bytes.push(0);
    for count in threat_now
        .counts()
        .into_iter()
        .chain(memory.threat_at_last_adoption.counts())
    {
        bytes.extend_from_slice(&count.to_be_bytes());
    }
    bytes.push(u8::from(memory.last_adoption_period.is_some()));
    bytes.extend_from_slice(&memory.last_adoption_period.unwrap_or(0).to_be_bytes());
    bytes.extend_from_slice(&available.hours.to_be_bytes());
    bytes.extend_from_slice(&available.money_micros.to_be_bytes());
    if let Some(byte) = payer.digest_byte() {
        bytes.push(byte);
    }
    content_digest::sha256_of(&bytes)
}

/// The inputs of one State tree decision, for its adoption act.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StateTreeDecisionBasis<'basis> {
    pub threat_now: &'basis PerceivedThreat,
    pub memory: &'basis StateTreeMemory,
    /// The force whose paid time the decision read: the next node's payer.
    pub payer: ForceKind,
    /// What that force had available after its upkeep.
    pub available: EventCost,
}

/// What the State decided from, as the body of the decision an adoption act names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct StateTreeDecisionBody {
    pub open_cases: u64,
    pub known_members: u64,
    pub public_acts_last_13: u64,
    pub remembered_open_cases: u64,
    pub remembered_known_members: u64,
    pub remembered_public_acts_last_13: u64,
    pub last_adoption_period: Option<u64>,
    pub available: EventCost,
    /// The force whose paid time the decision read; absent for City PD, so a
    /// decision City PD pays for keeps its stored body (ADR347 E.1).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub payer: Option<ForceKind>,
}

impl StateTreeDecisionBasis<'_> {
    /// The basis as the stored body of its decision.
    #[must_use]
    pub const fn body(&self) -> StateTreeDecisionBody {
        let remembered = self.memory.threat_at_last_adoption;
        StateTreeDecisionBody {
            open_cases: self.threat_now.open_cases,
            known_members: self.threat_now.known_members,
            public_acts_last_13: self.threat_now.public_acts_last_13,
            remembered_open_cases: remembered.open_cases,
            remembered_known_members: remembered.known_members,
            remembered_public_acts_last_13: remembered.public_acts_last_13,
            last_adoption_period: self.memory.last_adoption_period,
            available: self.available,
            payer: match self.payer {
                ForceKind::CityPd => None,
                payer => Some(payer),
            },
        }
    }

    /// The digest of the basis, which names its decision.
    #[must_use]
    pub fn digest(&self) -> [u8; 32] {
        state_tree_decision_digest(self.threat_now, self.memory, self.payer, self.available)
    }
}

/// The adoption act a decision records, or None when the State holds.
///
/// The act's actor is the State apparatus `payer_actor_id`, the force that
/// pays for the node (ADR347 C.2), it files in no cell, it spends the node's
/// cost, and its one cause is the [`state_tree_decision_digest`] of `basis`,
/// so god mode can show why.
///
/// # Errors
///
/// Returns [`EventError::InputMismatch`] when the decision names a node the
/// catalog does not hold, or the [`EventError`] of `adoption_event`.
pub fn state_adoption_events(
    catalog: &TreeCatalog,
    decision: &StateAdoptionDecision,
    payer_actor_id: u64,
    basis: StateTreeDecisionBasis<'_>,
    period: u64,
    ordinal: u32,
) -> Result<Option<CausalEvent>, EventError> {
    let StateAdoptionDecision::Adopt(id) = decision else {
        return Ok(None);
    };
    let node = catalog.get(id).ok_or(EventError::InputMismatch)?;
    crate::adoption_event(
        node,
        EventActor::StateApparatus(payer_actor_id),
        None,
        period,
        ordinal,
        vec![EventCause::Decision(basis.digest())],
        node.cost,
    )
    .map(Some)
}
