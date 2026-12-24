//! The doctrine tree and the State's tree, as one reading (PER-386, PER-387, PER-403).
//!
//! The doctrine half draws the practice contract's catalog: four trunks of three nodes, each
//! with what it requires, excludes, costs and grants. Where the campaign plays the doctrine
//! tree, the committed organizer view carries our holding: each node reads as held since its
//! period, as one we can declare or study, or as blocked with the reason, with the hours we have
//! already studied toward it, and the reading offers a control that drafts the declaration. A
//! node that costs more hours than a period leaves after upkeep is studied over several periods
//! (the Director's ruling of 2026-12-12): each declaration pays what the period leaves, and the
//! one that pays the last hour adopts it. The draft goes through review and confirmation like
//! every other ruling. A campaign that does not play the tree shows every node as not held and
//! offers no declaration.
//!
//! The State half lists the six nodes of the State's tree in line order. A node is named only
//! when the committed organizer view says City PD has used it on the organization; every other
//! node is "Not known to us" (percy's ruling under PER-403). The client receives no holding of
//! the State in either view, so the full view keeps the same rule and says so.
use super::OrganizerClient;
use crate::human_numbers;
use crate::navigation::{GodMode, Perspective};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{OrganizerChoice, OrganizerRefusal, OrganizerView};
use babylon_practice_contract::{
    self as practice_contract, DoctrineLines, EventCost, NodeGrant, OrganizerDoctrineNotice,
    PracticeId, PracticeTargetTag, TreeCatalog, TreeNode, TreeNodeId, BINDING_MEETINGS,
    CLOSED_CELLS, CRITICISM_AND_SELF_CRITICISM, DOCTRINE_BASE_PRACTICES,
    FROM_THE_MASSES_TO_THE_MASSES, GENDER_STRAND, LABOUR_ARISTOCRACY_THESIS, OPPRESSED_NATIONS,
    SERVE_THE_PEOPLE, SOCIAL_INVESTIGATION, THIRTY_FOR_FORTY, WAGE_DEMANDS, WORKPLACE_COMMITTEES,
};
use std::fmt::Write as _;

/// The title of the reading, and the label of the board's control that opens it.
pub(super) const TITLE: &str = "Doctrine and the State";

/// The decision question the reading answers (UI-10).
pub(super) const QUESTION: &str =
    "Which line do we take up, and what can the police do to us now, as far as we know?";

/// One trunk of the doctrine tree. The catalog names no trunk, so its heading is here.
pub(super) struct Trunk {
    /// The slug of the node it starts at.
    pub(super) root: &'static str,
    pub(super) name: &'static str,
    /// The trunk it closes, if any.
    pub(super) excludes: Option<&'static str>,
}

/// The trunks in the order the Director's ruling of 2026-12-09 names them.
pub(super) const TRUNKS: [Trunk; 4] = [
    Trunk {
        root: SOCIAL_INVESTIGATION,
        name: "MASS LINE",
        excludes: None,
    },
    Trunk {
        root: BINDING_MEETINGS,
        name: "DEMOCRATIC CENTRALISM",
        excludes: None,
    },
    Trunk {
        root: LABOUR_ARISTOCRACY_THESIS,
        name: "ANTI-IMPERIALIST LINE",
        excludes: Some("shuts out trade-union economism"),
    },
    Trunk {
        root: WORKPLACE_COMMITTEES,
        name: "TRADE-UNION ECONOMISM",
        excludes: Some("shuts out the anti-imperialist line"),
    },
];

const NOT_PLAYED: &str = "This campaign does not play the doctrine tree. Our organization keeps no doctrine holding here, so every node below is not held, and this page offers no act to declare one.";

/// How a node is declared, a sentence to a line.
pub(super) const HOW_TO_DECLARE: [&str; 5] = [
    "Taking up a line is a period's work: pick one, look over the plan and confirm it.",
    "We hold it from the next period, and our routine waits that once.",
    "Our own organizer hours pay for it, after the upkeep of what we hold.",
    "One that costs more hours than we have is studied: each period we give it puts in what we have, the hours are kept, and we hold it once they are all paid.",
    "The meeting's struggle draws on the same hours.",
];

/// What holding a node does.
pub(super) const WHAT_A_LINE_DOES: [&str; 4] = [
    "The anti-imperialist line and trade-union economism exclude each other: holding one shuts the other.",
    "A line changes what we can do, never a number.",
    "Agitation and the strike each need a line that opens them.",
    "A line that is not open yet changes nothing in the game so far, so we cannot take it up and it costs nothing.",
];

/// What a node takes, and what happens when it is not paid.
pub(super) const WHAT_A_LINE_TAKES: [&str; 5] = [
    "Upkeep is paid each period from our organizer hours before the period's act.",
    "A line whose upkeep is not paid is lost, and so is every line that stands on it.",
    "One that costs money is paid from our own account in the period its last hour is paid.",
    "If the account cannot pay it then, it waits, and the hours studied are kept.",
    "Hours studied toward a line stay with it while we do other work or study another.",
];

pub(super) const STATE_QUESTION: &str = "What can the police do to us now, as far as we know?";

pub(super) const STATE_RULE: &str = "The State adopts the next node when what City PD documents of us has grown and its force's paid hours cover the cost. We see a node once it has been used against us.";

pub(super) const FULL_VIEW_NOTE: &str = "FULL VIEW · The client does not receive the State's holding, so this page keeps the known-only rule: it names a node only once City PD has used it on us. An adoption shows on its period's page of events.";

/// The view the reading is of: this campaign's view of the live period.
pub(super) fn live_view<'a>(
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

/// Whether holding `node` opens `act`.
pub(super) fn opens(node: &TreeNode, act: PracticeId) -> bool {
    node.grants.contains(&NodeGrant::OpensPractice(act))
}

/// Whether the game has work for `node` yet, or for a node it leads to (ADR411 N1).
pub(super) fn is_open(node: &TreeNode) -> bool {
    DoctrineLines::default().opens(&node.id)
}

/// What holding `node` lets us do, as the game plays it today. The game asks the tree only whether a line opens
/// agitation or the strike, and which line a strike is called on. A node that opens neither says so, and says
/// where it leads.
pub(super) fn lets_us(node: &TreeNode) -> String {
    if node.id.as_str() == practice_contract::LABOUR_ARISTOCRACY_THESIS {
        return "We can call a strike. The hours our members stay out count as hours given to the movement."
            .into();
    }
    if opens(node, PracticeId::Strike) {
        return "We can call a strike, as a trade union does.".into();
    }
    if opens(node, PracticeId::Agitate) {
        return "We can agitate, at the workplace and in the neighbourhood. It makes people ready for a strike."
            .into();
    }
    if !is_open(node) {
        return "It changes nothing in the game so far.".into();
    }
    let catalog = practice_contract::doctrine_tree_catalog();
    let next = catalog
        .nodes()
        .find(|child| child.parent.as_ref() == Some(&node.id))
        .map(|child| node_name(&child.id));
    next.map_or_else(
        || "Opens nothing new yet.".to_owned(),
        |next| format!("Opens nothing by itself yet. It leads to {next}."),
    )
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
        NodeGrant::SetsTag(tag) => tag.as_str().replace('-', " "),
    }
}

/// The nodes of the trunk that starts at the root `root`, each after its parent.
pub(super) fn trunk<'a>(catalog: &'a TreeCatalog, root: &str) -> Vec<&'a TreeNode> {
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
    /// Admission would take a declaration of it now, and the period's hours would complete it.
    CanDeclare,
    /// Admission would take a declaration of it now, but the period's hours would only study it.
    CanStudy,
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
    match notice.declaration_refusal(node.identity()) {
        Some(why) => Standing::Blocked(why),
        None if period_completes(notice, node) => Standing::CanDeclare,
        None => Standing::CanStudy,
    }
}

/// Whether the standing hours the upkeep leaves cover what `node` still owes.
fn period_completes(notice: &OrganizerDoctrineNotice, node: &TreeNode) -> bool {
    notice
        .hours_owed(node.identity())
        .is_some_and(|owed| owed <= notice.hours_after_upkeep())
}

/// The hours studied toward `node`, of its cost, where any are: "7 of 8 hours".
fn studied_words(notice: &OrganizerDoctrineNotice, node: &TreeNode) -> Option<String> {
    let studied = notice.studied_hours(node.identity());
    (studied > 0).then(|| {
        format!(
            "{} of {}",
            human_numbers::grouped(u128::from(studied)),
            hours(node.cost.hours)
        )
    })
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
        Some(SOCIAL_INVESTIGATION) => "Take up Social investigation",
        Some(FROM_THE_MASSES_TO_THE_MASSES) => "Take up From the masses to the masses",
        Some(SERVE_THE_PEOPLE) => "Take up Serve the people",
        Some(BINDING_MEETINGS) => "Take up Binding meetings",
        Some(CRITICISM_AND_SELF_CRITICISM) => "Take up Criticism and self criticism",
        Some(CLOSED_CELLS) => "Take up Closed cells",
        Some(LABOUR_ARISTOCRACY_THESIS) => "Take up the Labour aristocracy thesis",
        Some(OPPRESSED_NATIONS) => "Take up Oppressed nations",
        Some(GENDER_STRAND) => "Take up the Gender strand",
        Some(WORKPLACE_COMMITTEES) => "Take up Workplace committees",
        Some(WAGE_DEMANDS) => "Take up Wage demands",
        Some(THIRTY_FOR_FORTY) => "Take up Thirty for forty",
        _ => "Take up a line",
    }
}

/// The organizer hours the declaration `choice` makes would pay next period, or `None` for a
/// declaration of no catalog node: what the node still owes, within the standing hours the upkeep
/// leaves, where the view carries our holding, and its whole cost where it does not.
pub(super) fn declaration_hours(view: &OrganizerView, choice: OrganizerChoice) -> Option<u64> {
    let node = declared_node(choice)?;
    if not_open(view, choice) {
        return Some(0);
    }
    Some(view.doctrine.as_ref().map_or(node.cost.hours, |notice| {
        notice
            .hours_owed(node.identity())
            .unwrap_or(node.cost.hours)
            .min(notice.hours_after_upkeep())
    }))
}

/// Whether `choice` declares a node that is not open and that we do not hold. The page never drafts one:
/// it is an order that a saved game carries (ADR411 N2).
pub(super) fn not_open(view: &OrganizerView, choice: OrganizerChoice) -> bool {
    let (Some(notice), Some(node)) = (view.doctrine.as_ref(), declared_node(choice)) else {
        return false;
    };
    !notice.lines.opens(&node.id)
}

/// Whether the declaration `choice` makes would only study its node next period: the view carries
/// our holding and the node owes more hours than the upkeep leaves.
pub(super) fn studies(view: &OrganizerView, choice: OrganizerChoice) -> bool {
    let (Some(notice), Some(node)) = (view.doctrine.as_ref(), declared_node(choice)) else {
        return false;
    };
    !period_completes(notice, &node)
}

/// What the declaration `choice` makes would do with next period's hours, where the view carries
/// our holding: study the node, or complete it.
pub(super) fn study_terms(view: &OrganizerView, choice: OrganizerChoice) -> Option<String> {
    let (notice, node) = (view.doctrine.as_ref()?, declared_node(choice)?);
    let owed = notice.hours_owed(node.identity())?;
    let studied = notice.studied_hours(node.identity());
    let free = notice.hours_after_upkeep();
    Some(if owed <= free {
        if studied > 0 {
            format!(
                "This pays the last {} of {} and adopts it; {} already studied",
                hours(owed),
                hours(node.cost.hours),
                human_numbers::grouped(u128::from(studied))
            )
        } else {
            format!("This pays all {} and adopts it", hours(owed))
        }
    } else {
        format!(
            "Study · this puts in {} of the {} it still owes, kept toward it; {} studied so far",
            human_numbers::grouped(u128::from(free)),
            hours(owed),
            human_numbers::grouped(u128::from(studied))
        )
    })
}

/// What a card or a review states of the declaration `choice` makes: what it costs, what it
/// takes each period, and what it grants.
pub(super) fn declaration_terms(choice: OrganizerChoice) -> String {
    declared_node(choice).map_or_else(
        || "This names no line we know".into(),
        |node| {
            format!(
                "Cost to take up · {} of our own organizer hours\nUpkeep · {} a period, before the period's act\nWhat it lets us do · {}",
                cost_words(node.cost),
                cost_words(node.upkeep),
                lets_us(&node)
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
        Standing::CanDeclare | Standing::CanStudy | Standing::Blocked(_)
    )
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
            "take up {} first",
            names(node.requires.iter().filter(|id| !held(id)))
        ),
        OrganizerRefusal::DoctrineExcluded => {
            format!("{} shuts it out", names(node.excludes.iter().filter(held)))
        }
        OrganizerRefusal::DoctrineFundsShort => format!(
            "it costs {}, and we have no account of our own to pay it from",
            human_numbers::currency_to_cent(node.cost.money_micros)
        ),
        OrganizerRefusal::InsufficientCommittedTime => format!(
            "upkeep takes all {} of our standing hours a period, so none are left to study it",
            human_numbers::grouped(u128::from(notice.hours_available))
        ),
        other => super::presentation::refusal(other).to_owned(),
    }
}

/// How `node` stands, in the reading's words.
pub(super) fn standing_words(view: &OrganizerView, node: &TreeNode) -> String {
    let Some(notice) = &view.doctrine else {
        return "not held".into();
    };
    let studied = studied_words(notice, node);
    let words = match standing(view, node) {
        Standing::Held(period) => format!("held since period {period}"),
        Standing::CanDeclare => studied.as_ref().map_or_else(
            || "ours to take up now".into(),
            |_| "ours to take up · next period pays the rest".into(),
        ),
        Standing::CanStudy => format!(
            "ours to study · a period puts in {}",
            hours(notice.hours_after_upkeep())
        ),
        Standing::Blocked(OrganizerRefusal::DoctrineNotOpen) => "not open yet".into(),
        Standing::Blocked(why) => format!("shut · {}", blocked_words(notice, node, why)),
        Standing::NotPlayed => "not held".into(),
    };
    match studied {
        Some(studied) if !notice.lines.opens(&node.id) => {
            format!("{words} · the {studied} we studied are kept")
        }
        Some(studied) => format!("{words} · studied {studied}"),
        None => words,
    }
}

/// What a node asks and gives, a line each.
pub(super) fn node_terms(node: &TreeNode) -> [String; 6] {
    [
        format!("Requires · {}", names(&node.requires)),
        format!("Excludes · {}", names(&node.excludes)),
        if is_open(node) {
            format!("Cost to take up · {}", cost_words(node.cost))
        } else {
            "Cost to take up · nothing, because it is not open yet".into()
        },
        if is_open(node) {
            format!("Upkeep · {} a period", cost_words(node.upkeep))
        } else {
            "Upkeep · nothing until it opens".into()
        },
        format!("What it lets us do · {}", lets_us(node)),
        format!("In the tree, and not played yet · {}", unplayed(node)),
    ]
}

/// What the tree gives a node that nothing in the game asks for yet: [`lets_us`] tells the rest.
fn unplayed(node: &TreeNode) -> String {
    let played = |practice| matches!(practice, PracticeId::Agitate | PracticeId::Strike);
    let grants: Vec<String> = node
        .grants
        .iter()
        .filter(|grant| match grant {
            NodeGrant::OpensPractice(practice) | NodeGrant::ValidTarget { practice, .. } => {
                !played(*practice)
            }
            NodeGrant::SetsTag(_) => true,
        })
        .map(grant_words)
        .collect();
    grants.join("; ")
}

/// What a node takes, on one line.
pub(super) fn price(node: &TreeNode) -> String {
    if !is_open(node) {
        return "Costs nothing until it opens".into();
    }
    format!(
        "{} to take up · then {} a period",
        cost_words(node.cost),
        cost_words(node.upkeep)
    )
}

fn append_node(text: &mut String, place: usize, node: &TreeNode, view: &OrganizerView) {
    let _ = write!(
        text,
        "\n{place} · {} · {}\n   {}",
        node_name(&node.id),
        standing_words(view, node),
        node_terms(node).join("\n   ")
    );
}

/// What we hold and what it takes, or that the campaign does not play the tree.
pub(super) fn line_words(view: &OrganizerView) -> String {
    let Some(notice) = &view.doctrine else {
        return NOT_PLAYED.into();
    };
    let held = match notice.held.len() {
        0 => "We hold no line yet.".to_owned(),
        1 => "We hold 1 line.".to_owned(),
        count => format!("We hold {count} lines."),
    };
    let catalog = practice_contract::doctrine_tree_catalog();
    let mut study = String::new();
    for row in &notice.studying {
        if let Some(node) = catalog
            .get(&row.node)
            .filter(|node| notice.lines.opens(&node.id))
        {
            let _ = write!(
                study,
                " Studying {}: {} of {}.",
                node_name(&row.node).to_lowercase(),
                human_numbers::grouped(u128::from(row.hours_paid)),
                hours(node.cost.hours)
            );
        }
    }
    format!(
        "{held}{study} Upkeep takes {} of our {} a period.",
        human_numbers::grouped(u128::from(notice.upkeep_hours)),
        hours(notice.hours_available)
    )
}

/// What every organization can do before it declares anything.
pub(super) fn base_words() -> String {
    let base: Vec<String> = DOCTRINE_BASE_PRACTICES
        .iter()
        .map(|(practice, target)| format!("{} {}", practice.label(), target_words(*target)))
        .collect();
    format!(
        "With no doctrine, every organization has: {}.",
        base.join("; ")
    )
}

fn append_doctrine(text: &mut String, view: &OrganizerView) {
    let _ = write!(
        text,
        "OUR LINE · read at period {}\n{}",
        view.period,
        line_words(view)
    );
    if view.doctrine.is_some() {
        let _ = write!(text, " {}", HOW_TO_DECLARE.join(" "));
    }
    let _ = write!(text, "\n{}", base_words());
    let catalog = practice_contract::doctrine_tree_catalog();
    for found in TRUNKS {
        let _ = write!(text, "\n\n{}", found.name);
        if let Some(excludes) = found.excludes {
            let _ = write!(text, " · {excludes}");
        }
        for (index, node) in trunk(&catalog, found.root).into_iter().enumerate() {
            append_node(text, index + 1, node, view);
        }
    }
    let _ = write!(
        text,
        "\n\n{} {}",
        WHAT_A_LINE_DOES.join(" "),
        WHAT_A_LINE_TAKES.join(" ")
    );
}

/// The slugs of the State's tree in line order: the catalog's nodes by their depth.
pub(super) fn state_line() -> Vec<TreeNodeId> {
    let catalog = practice_contract::state_tree_catalog();
    let mut line: Vec<&TreeNode> = catalog.nodes().collect();
    line.sort_by_key(|node| (catalog.depth(&node.id), &node.id));
    line.into_iter().map(|node| node.id.clone()).collect()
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
