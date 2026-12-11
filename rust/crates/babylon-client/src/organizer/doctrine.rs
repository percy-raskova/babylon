//! The doctrine tree and the State's tree, as one reading (PER-386, PER-387, PER-403).
//!
//! The doctrine half draws the practice contract's catalog: four trunks of three nodes, each
//! with what it requires, excludes, costs and grants. The engine keeps no doctrine holding of
//! an organization yet, so the reading shows every node as not held and offers no act to
//! declare one.
//!
//! The State half lists the six nodes of the State's tree in line order. A node is named only
//! when the committed organizer view says City PD has used it on the organization; every other
//! node is "Not known to us" (percy's ruling under PER-403). The client receives no holding of
//! the State in either view, so the full view keeps the same rule and says so.
use super::OrganizerClient;
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::OrganizerView;
use babylon_practice_contract::{
    self as practice_contract, EventCost, NodeGrant, PracticeTargetTag, TreeCatalog, TreeNode,
    TreeNodeId, BINDING_MEETINGS, DOCTRINE_BASE_PRACTICES, LABOUR_ARISTOCRACY_THESIS,
    SOCIAL_INVESTIGATION, STATE_TREE_AWAITING_RULING, WORKPLACE_COMMITTEES,
};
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

const NOT_DECLARED: &str = "Declaring a line is not yet in the game. The engine keeps no doctrine holding of an organization, so every node below is not held, and this page offers no act to declare one.";

const DOCTRINE_RULES: &str = "The anti-imperialist line and trade-union economism exclude each other: holding a node of one closes the other trunk. A node changes which acts and targets we have, never a number. By the contract's rule, a node whose upkeep is not paid lapses, and every node that requires it lapses with it.";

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
fn node_name(id: &TreeNodeId) -> String {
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

fn append_node(text: &mut String, place: usize, node: &TreeNode) {
    let grants: Vec<String> = node.grants.iter().map(grant_words).collect();
    let _ = write!(
        text,
        "\n{place} · {} · not held\n   Requires · {}\n   Excludes · {}\n   Cost to adopt · {}\n   Upkeep · {} a period\n   Grants · {}",
        node_name(&node.id),
        names(&node.requires),
        names(&node.excludes),
        cost_words(node.cost),
        cost_words(node.upkeep),
        grants.join("; ")
    );
}

fn append_doctrine(text: &mut String, period: u64) {
    let _ = write!(text, "OUR LINE · read at period {period}\n{NOT_DECLARED}\n");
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
            append_node(text, index + 1, node);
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
    append_doctrine(&mut text, view.period);
    append_state(&mut text, view);
    if full_view {
        let _ = write!(text, "\n{FULL_VIEW_NOTE}");
    }
    text
}
