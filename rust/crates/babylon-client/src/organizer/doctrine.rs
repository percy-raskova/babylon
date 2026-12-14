//! The doctrine tree and the State's tree, as one reading (PER-386, PER-387, PER-403).
//!
//! The doctrine half draws the practice contract's catalog: four trunks of three nodes, each
//! with what it requires, excludes, costs and grants. Where the campaign plays the doctrine
//! tree, the committed organizer view carries our holding: each node reads as held since its
//! period, as one we can declare, or as blocked with the reason, and the reading offers a
//! control that drafts the declaration. The draft goes through review and confirmation like
//! every other ruling. A campaign that does not play the tree shows every node as not held and
//! offers no declaration.
//!
//! The State half lists the six nodes of the State's tree in line order. A node is named only
//! when the committed organizer view says City PD has used it on the organization; every other
//! node is "Not known to us" (percy's ruling under PER-403). The client receives no holding of
//! the State in either view, so the full view keeps the same rule and says so.
use super::ui::{self, DetailControls, OrganizerAction};
use super::{OrganizerClient, OrganizerInspector};
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{OrganizerChoice, OrganizerRefusal, OrganizerView};
use babylon_practice_contract::{
    self as practice_contract, EventCost, NodeGrant, OrganizerDoctrineNotice, PracticeId,
    PracticeTargetTag, TreeCatalog, TreeNode, TreeNodeId, BINDING_MEETINGS, CLOSED_CELLS,
    CRITICISM_AND_SELF_CRITICISM, DOCTRINE_BASE_PRACTICES, FROM_THE_MASSES_TO_THE_MASSES,
    GENDER_STRAND, LABOUR_ARISTOCRACY_THESIS, OPPRESSED_NATIONS, SERVE_THE_PEOPLE,
    SOCIAL_INVESTIGATION, STATE_TREE_AWAITING_RULING, THIRTY_FOR_FORTY, WAGE_DEMANDS,
    WORKPLACE_COMMITTEES,
};
use bevy::prelude::*;
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Doctrine and the State";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "Which line do we declare, and what can the police do to us now, as far as we know?";

/// The trunks in the order the Director's ruling of 2026-12-09 names them, each by the slug of
/// its root. The catalog names no trunk, so the heading of each is here.
const TRUNKS: [(&str, &str); 4] = [
    (SOCIAL_INVESTIGATION, "MASS LINE"),
    (BINDING_MEETINGS, "DEMOCRATIC CENTRALISM"),
    (
        LABOUR_ARISTOCRACY_THESIS,
        "ANTI-IMPERIALIST LINE · excludes trade-union economism",
    ),
    (
        WORKPLACE_COMMITTEES,
        "TRADE-UNION ECONOMISM · excludes the anti-imperialist line",
    ),
];

const NOT_PLAYED: &str = "This campaign does not play the doctrine tree. Our organization keeps no doctrine holding here, so every node below is not held, and this page offers no act to declare one.";

const HOW_TO_DECLARE: &str = "Declaring a node is this period's ruling: choose it below, review it and confirm it. It resolves next period and replaces the routine once. Our own organizer hours pay for it, after the upkeep of what we hold.";

const DOCTRINE_RULES: &str = "The anti-imperialist line and trade-union economism exclude each other: holding a node of one closes the other trunk. A node changes which acts and targets we have, never a number. Where the tree is played, agitation and the strike need a held node that opens them. Upkeep is paid each period from our organizer hours before the period's act. A node whose upkeep is not paid lapses, and every node that requires it lapses with it. A node that costs money is paid from the organization's own account when the period resolves, and is not declared if the account cannot pay it. No world moves that money yet, so no such declaration succeeds.";

const STATE_QUESTION: &str = "What can the police do to us now, as far as we know?";

const STATE_RULE: &str = "The State adopts the next node when what City PD documents of us has grown and its force's paid hours cover the cost. We see a node once it has been used against us.";

const FULL_VIEW_NOTE: &str = "FULL VIEW · The client does not receive the State's holding, so this page keeps the known-only rule: it names a node only once City PD has used it on us. An adoption shows on its period's page of events.";

/// The view the reading is of: this campaign's view of the live period.
fn live_view<'a>(
    client: &'a OrganizerClient,
    session: &ObserverSession,
) -> Option<&'a OrganizerView> {
    if client.campaign != Some(*session.campaign.as_uuid())
        || session.viewed_tick != session.durable_tick
    {
        return None;
    }
    client
        .view
        .as_ref()
        .filter(|view| view.period == session.viewed_tick)
}

/// Whether the reading has an entry: the campaign has a view of its live period. Its control
/// stands in the board's row of readings and is always shown.
pub(super) fn has_entry(client: &OrganizerClient, session: &ObserverSession) -> bool {
    live_view(client, session).is_some()
}

/// A node's name from its slug: the words of the slug, the first with a capital.
pub(super) fn node_name(id: &TreeNodeId) -> String {
    let words = id.as_str().replace('-', " ");
    let mut letters = words.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

fn names<'a>(ids: impl IntoIterator<Item = &'a TreeNodeId>) -> String {
    let named: Vec<String> = ids.into_iter().map(node_name).collect();
    if named.is_empty() {
        "nothing".into()
    } else {
        named.join(", ")
    }
}

fn hours(count: u64) -> String {
    format!(
        "{} {}",
        human_numbers::grouped(u128::from(count)),
        if count == 1 { "hour" } else { "hours" }
    )
}

/// A cost in hours and money. A part that is nothing is left out, and a cost of nothing is
/// "nothing": the catalog authors each cost, so none is unknown.
fn cost_words(cost: EventCost) -> String {
    match (cost.hours, cost.money_micros) {
        (0, 0) => "nothing".into(),
        (spent, 0) => hours(spent),
        (0, money) => human_numbers::currency_to_cent(money),
        (spent, money) => format!(
            "{} and {}",
            hours(spent),
            human_numbers::currency_to_cent(money)
        ),
    }
}

const fn target_words(target: PracticeTargetTag) -> &'static str {
    match target {
        PracticeTargetTag::SocialClass => "a social class",
        PracticeTargetTag::LaborProcess => "a labor process",
        PracticeTargetTag::Route => "a route",
        PracticeTargetTag::ShipmentClass => "a class of shipment",
        PracticeTargetTag::AccessPoint => "an access point",
        PracticeTargetTag::Facility => "a facility",
        PracticeTargetTag::Territory => "a territory",
        PracticeTargetTag::Stock => "a stock",
        PracticeTargetTag::InvestmentCommitment => "an investment commitment",
        PracticeTargetTag::CreditCommitment => "a credit commitment",
        PracticeTargetTag::ProcurementCommitment => "a procurement commitment",
        PracticeTargetTag::ProductionCommitment => "a production commitment",
        PracticeTargetTag::Organization => "an organization",
    }
}

fn grant_words(grant: &NodeGrant) -> String {
    match grant {
        NodeGrant::OpensPractice(practice) => format!("opens {}", practice.label()),
        NodeGrant::ValidTarget { practice, target } => {
            format!("{} may aim at {}", practice.label(), target_words(*target))
        }
        NodeGrant::SetsTag(tag) => format!("tag {}", tag.as_str()),
    }
}

/// The nodes of the trunk that starts at the root `root`, each after its parent.
fn trunk<'a>(catalog: &'a TreeCatalog, root: &str) -> Vec<&'a TreeNode> {
    let mut line = Vec::new();
    let mut next = catalog.nodes().find(|node| node.id.as_str() == root);
    while let Some(node) = next {
        line.push(node);
        next = catalog
            .nodes()
            .find(|child| child.parent.as_ref() == Some(&node.id));
    }
    line
}

/// How a node stands for our organization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Standing {
    /// We hold it since this period.
    Held(u64),
    /// Admission would take a declaration of it now.
    CanDeclare,
    /// Admission would refuse a declaration of it, for this reason.
    Blocked(OrganizerRefusal),
    /// The campaign does not play the doctrine tree.
    NotPlayed,
}

/// The choice that declares `node`.
pub(super) fn declaration(node: &TreeNode) -> OrganizerChoice {
    OrganizerChoice::DeclareDoctrine {
        node: node.identity(),
    }
}

/// How `node` stands in the view: held, open to a declaration, or blocked as admission would
/// refuse it.
pub(super) fn standing(view: &OrganizerView, node: &TreeNode) -> Standing {
    let Some(notice) = &view.doctrine else {
        return Standing::NotPlayed;
    };
    if let Some(held) = notice.held.iter().find(|held| held.node == node.id) {
        return Standing::Held(held.adopted_period);
    }
    notice
        .declaration_refusal(node.identity())
        .map_or(Standing::CanDeclare, Standing::Blocked)
}

/// The catalog node a declaration names.
fn declared_node(choice: OrganizerChoice) -> Option<TreeNode> {
    let OrganizerChoice::DeclareDoctrine { node } = choice else {
        return None;
    };
    practice_contract::doctrine_tree_catalog()
        .nodes()
        .find(|candidate| candidate.identity() == node)
        .cloned()
}

/// The name of the declaration `choice` makes. A declaration of no catalog node keeps the
/// general name.
pub(super) fn label(choice: OrganizerChoice) -> &'static str {
    let slug = declared_node(choice).map(|node| node.id.as_str().to_owned());
    match slug.as_deref() {
        Some(SOCIAL_INVESTIGATION) => "Declare social investigation",
        Some(FROM_THE_MASSES_TO_THE_MASSES) => "Declare from the masses to the masses",
        Some(SERVE_THE_PEOPLE) => "Declare serve the people",
        Some(BINDING_MEETINGS) => "Declare binding meetings",
        Some(CRITICISM_AND_SELF_CRITICISM) => "Declare criticism and self criticism",
        Some(CLOSED_CELLS) => "Declare closed cells",
        Some(LABOUR_ARISTOCRACY_THESIS) => "Declare the labour aristocracy thesis",
        Some(OPPRESSED_NATIONS) => "Declare oppressed nations",
        Some(GENDER_STRAND) => "Declare the gender strand",
        Some(WORKPLACE_COMMITTEES) => "Declare workplace committees",
        Some(WAGE_DEMANDS) => "Declare wage demands",
        Some(THIRTY_FOR_FORTY) => "Declare thirty for forty",
        _ => "Declare a doctrine node",
    }
}

/// The organizer hours the declaration `choice` makes costs, or `None` for a declaration of no
/// catalog node.
pub(super) fn declaration_hours(choice: OrganizerChoice) -> Option<u64> {
    declared_node(choice).map(|node| node.cost.hours)
}

/// What a card or a review states of the declaration `choice` makes: what it costs, what it
/// takes each period, and what it grants.
pub(super) fn declaration_terms(choice: OrganizerChoice) -> String {
    declared_node(choice).map_or_else(
        || "This names no node of the doctrine tree".into(),
        |node| {
            let grants: Vec<String> = node.grants.iter().map(grant_words).collect();
            format!(
                "Cost to adopt · {} of our own organizer hours\nUpkeep · {} a period, before the period's act\nGrants · {}",
                cost_words(node.cost),
                cost_words(node.upkeep),
                grants.join("; ")
            )
        },
    )
}

/// Why the view refuses `choice` on doctrine's account, as admission will: a declaration the
/// tree does not admit, or agitation or a call of a stoppage that no held node opens. `None`
/// for every other choice, and for an act the campaign does not offer at all.
pub(super) fn refusal(view: &OrganizerView, choice: OrganizerChoice) -> Option<OrganizerRefusal> {
    let Some(notice) = &view.doctrine else {
        return matches!(choice, OrganizerChoice::DeclareDoctrine { .. })
            .then_some(OrganizerRefusal::DoctrineUnavailable);
    };
    let (practice, target) = match choice {
        OrganizerChoice::DeclareDoctrine { node } => return notice.declaration_refusal(node),
        OrganizerChoice::Agitate { .. } if view.agitation.is_some() => {
            (PracticeId::Agitate, PracticeTargetTag::SocialClass)
        }
        OrganizerChoice::CallStrike { .. } if view.strike.is_some() => {
            (PracticeId::Strike, PracticeTargetTag::LaborProcess)
        }
        _ => return None,
    };
    (!notice.opens(practice, target)).then_some(OrganizerRefusal::DoctrineLineMissing)
}

/// Whether the reading offers the control that drafts `choice`: a declaration of a node we do
/// not hold, in a campaign that plays the tree, at its live period.
pub(super) fn declares(
    choice: OrganizerChoice,
    client: &OrganizerClient,
    session: &ObserverSession,
) -> bool {
    let (Some(view), Some(node)) = (live_view(client, session), declared_node(choice)) else {
        return false;
    };
    matches!(
        standing(view, &node),
        Standing::CanDeclare | Standing::Blocked(_)
    )
}

/// The reading's controls: one for each node, in trunk order. Each drafts the declaration of
/// its node; the draft is then reviewed and confirmed like every other ruling.
pub(super) fn spawn_choices(body: &mut ChildSpawnerCommands) {
    let catalog = practice_contract::doctrine_tree_catalog();
    body.spawn((ui::column(), DetailControls(OrganizerInspector::Doctrine)))
        .with_children(|panel| {
            for (root, _) in TRUNKS {
                for node in trunk(&catalog, root) {
                    let choice = declaration(node);
                    ui::button(panel, label(choice), OrganizerAction::Choose(choice));
                }
            }
        });
}

/// Why a declaration is blocked, in the reading's words.
fn blocked_words(
    notice: &OrganizerDoctrineNotice,
    node: &TreeNode,
    why: OrganizerRefusal,
) -> String {
    let held = |id: &&TreeNodeId| notice.held.iter().any(|row| row.node == **id);
    match why {
        OrganizerRefusal::DoctrineRequirementMissing => format!(
            "declare {} first",
            names(node.requires.iter().filter(|id| !held(id)))
        ),
        OrganizerRefusal::DoctrineExcluded => {
            format!("{} excludes it", names(node.excludes.iter().filter(held)))
        }
        OrganizerRefusal::DoctrineFundsShort => format!(
            "it costs {}, and we have no account of our own to pay it from",
            human_numbers::currency_to_cent(node.cost.money_micros)
        ),
        OrganizerRefusal::InsufficientCommittedTime => format!(
            "it costs {}, and upkeep leaves {} of our {} a period",
            hours(node.cost.hours),
            human_numbers::grouped(u128::from(
                notice.hours_available.saturating_sub(notice.upkeep_hours)
            )),
            hours(notice.hours_available)
        ),
        other => super::presentation::refusal(other).to_owned(),
    }
}

fn standing_words(view: &OrganizerView, node: &TreeNode) -> String {
    match (standing(view, node), &view.doctrine) {
        (Standing::Held(period), _) => format!("held since period {period}"),
        (Standing::CanDeclare, _) => "can declare".into(),
        (Standing::Blocked(why), Some(notice)) => {
            format!("blocked · {}", blocked_words(notice, node, why))
        }
        (Standing::Blocked(_) | Standing::NotPlayed, _) => "not held".into(),
    }
}

fn append_node(text: &mut String, place: usize, node: &TreeNode, view: &OrganizerView) {
    let grants: Vec<String> = node.grants.iter().map(grant_words).collect();
    let _ = write!(
        text,
        "\n{place} · {} · {}\n   Requires · {}\n   Excludes · {}\n   Cost to adopt · {}\n   Upkeep · {} a period\n   Grants · {}",
        node_name(&node.id),
        standing_words(view, node),
        names(&node.requires),
        names(&node.excludes),
        cost_words(node.cost),
        cost_words(node.upkeep),
        grants.join("; ")
    );
}

/// What we hold and what it takes, or that the campaign does not play the tree.
fn line_words(view: &OrganizerView) -> String {
    let Some(notice) = &view.doctrine else {
        return NOT_PLAYED.into();
    };
    let held = match notice.held.len() {
        0 => "We have declared no node.".to_owned(),
        1 => "We hold 1 node.".to_owned(),
        count => format!("We hold {count} nodes."),
    };
    format!(
        "{held} Upkeep takes {} of our {} a period. {HOW_TO_DECLARE}",
        human_numbers::grouped(u128::from(notice.upkeep_hours)),
        hours(notice.hours_available)
    )
}

fn append_doctrine(text: &mut String, view: &OrganizerView) {
    let _ = write!(
        text,
        "OUR LINE · read at period {}\n{}\n",
        view.period,
        line_words(view)
    );
    let base: Vec<String> = DOCTRINE_BASE_PRACTICES
        .iter()
        .map(|(practice, target)| format!("{} {}", practice.label(), target_words(*target)))
        .collect();
    let _ = write!(
        text,
        "With no doctrine, every organization has: {}.",
        base.join("; ")
    );
    let catalog = practice_contract::doctrine_tree_catalog();
    for (root, heading) in TRUNKS {
        let _ = write!(text, "\n\n{heading}");
        for (index, node) in trunk(&catalog, root).into_iter().enumerate() {
            append_node(text, index + 1, node, view);
        }
    }
    let _ = write!(text, "\n\n{DOCTRINE_RULES}");
}

/// The slugs of the State's tree in line order: the catalog's nodes by their depth, then the
/// nodes that wait for a ruling.
fn state_line() -> Vec<TreeNodeId> {
    let catalog = practice_contract::state_tree_catalog();
    let mut held_line: Vec<&TreeNode> = catalog.nodes().collect();
    held_line.sort_by_key(|node| (catalog.depth(&node.id), &node.id));
    held_line
        .into_iter()
        .map(|node| node.id.clone())
        .chain(
            STATE_TREE_AWAITING_RULING
                .iter()
                .filter_map(|slug| TreeNodeId::new(slug).ok()),
        )
        .collect()
}

fn append_state(text: &mut String, view: &OrganizerView) {
    let _ = write!(text, "\n\nTHE STATE · CITY PD\n{STATE_QUESTION}");
    for (index, id) in state_line().iter().enumerate() {
        let place = index + 1;
        match view.state_nodes_used.iter().find(|used| used.node == *id) {
            Some(used) => {
                let _ = write!(
                    text,
                    "\nNode {place} · {} · used against us since period {}",
                    node_name(id),
                    used.first_period
                );
            }
            None => {
                let _ = write!(text, "\nNode {place} · Not known to us");
            }
        }
    }
    let _ = write!(text, "\n{STATE_RULE}");
}

/// The body of the reading.
pub(super) fn reading(
    client: &OrganizerClient,
    session: &ObserverSession,
    view_shown: Perspective,
    god_mode: GodMode,
) -> String {
    if client.view.is_none() || client.campaign != Some(*session.campaign.as_uuid()) {
        return "No doctrine reading is available.".into();
    }
    let Some(view) = live_view(client, session) else {
        return "The doctrine and State trees are read at the live period. Return Live to read them.".into();
    };
    let full_view = god_mode == GodMode::On && view_shown == Perspective::FullObserver;
    let mut text = format!("{QUESTION}\n\n");
    append_doctrine(&mut text, view);
    append_state(&mut text, view);
    if full_view {
        let _ = write!(text, "\n{FULL_VIEW_NOTE}");
    }
    text
}
