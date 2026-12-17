use std::collections::BTreeSet;

use babylon_kernel::content_digest;
use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    AdoptionRefusal, CatalogError, EventActor, EventCause, EventCost, EventError, EventKind,
    EventLog, EventPractice, GridCell, NodeGrant, NodeTag, PracticeId, PracticeTargetTag,
    SlugError, TreeCatalog, TreeHolding, TreeKind, TreeNode, TreeNodeId, UpkeepSettlement,
};
use serde_json::Value;

fn id(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("the fixture slug is valid")
}

fn tag(slug: &str) -> NodeTag {
    NodeTag::new(slug).expect("the fixture tag is valid")
}

fn ids(slugs: &[&str]) -> BTreeSet<TreeNodeId> {
    slugs.iter().map(|slug| id(slug)).collect()
}

fn cost(hours: u64, money_micros: i128) -> EventCost {
    EventCost {
        hours,
        money_micros,
    }
}

/// A doctrine node with a parent that is also its only requirement.
fn node(slug: &str, parent: Option<&str>) -> TreeNode {
    TreeNode {
        id: id(slug),
        tree: TreeKind::Doctrine,
        parent: parent.map(id),
        requires: parent.map(|parent| ids(&[parent])).unwrap_or_default(),
        excludes: BTreeSet::new(),
        cost: cost(10, 1_000),
        upkeep: cost(1, 100),
        grants: vec![NodeGrant::SetsTag(tag(slug))],
    }
}

fn catalog(nodes: Vec<TreeNode>) -> TreeCatalog {
    TreeCatalog::new(nodes).expect("the fixture catalog is valid")
}

/// root -> middle -> leaf, plus two mutually exclusive roots `left` and `right`
/// and a State root.
fn fixture_nodes() -> Vec<TreeNode> {
    let mut left = node("left", None);
    left.excludes = ids(&["right"]);
    left.grants = vec![NodeGrant::OpensPractice(PracticeId::Strike)];
    let mut right = node("right", None);
    right.excludes = ids(&["left"]);
    let mut middle = node("middle", Some("root"));
    middle.grants = vec![
        NodeGrant::OpensPractice(PracticeId::Agitate),
        NodeGrant::ValidTarget {
            practice: PracticeId::Agitate,
            target: PracticeTargetTag::SocialClass,
        },
    ];
    let mut state = node("state-root", None);
    state.tree = TreeKind::State;
    vec![
        node("root", None),
        middle,
        node("leaf", Some("middle")),
        left,
        right,
        state,
    ]
}

fn plenty() -> EventCost {
    cost(1_000, 1_000_000)
}

fn adopt_all(catalog: &TreeCatalog, slugs: &[&str]) -> TreeHolding {
    let mut holding = TreeHolding::new();
    for slug in slugs {
        holding = practice_contract::adopt(catalog, &holding, &id(slug), plenty())
            .expect("the fixture adoption is open");
    }
    holding
}

// --- Slugs and identity -----------------------------------------------------

#[test]
fn a_slug_is_lowercase_letters_digits_and_inner_hyphens() {
    assert!(TreeNodeId::new("mass-line-2").is_ok(), "a plain slug");
    let too_long = "a".repeat(TreeNodeId::MAX_LEN + 1);
    let cases = [
        ("", SlugError::Empty),
        (too_long.as_str(), SlugError::TooLong),
        ("Mass-line", SlugError::InvalidCharacter),
        ("mass line", SlugError::InvalidCharacter),
        ("mass_line", SlugError::InvalidCharacter),
        ("2-line", SlugError::LeadingNonLetter),
        ("-line", SlugError::LeadingNonLetter),
        ("line-", SlugError::MisplacedHyphen),
        ("mass--line", SlugError::MisplacedHyphen),
    ];
    for (slug, expected) in cases {
        assert_eq!(
            TreeNodeId::new(slug),
            Err(expected),
            "the node id {slug:?} is refused"
        );
        assert_eq!(
            NodeTag::new(slug),
            Err(expected),
            "the tag {slug:?} is refused"
        );
    }
    assert!(
        serde_json::from_str::<TreeNodeId>("\"Bad\"").is_err(),
        "deserialization validates the slug"
    );
    assert!(
        serde_json::from_str::<NodeTag>("\"bad--tag\"").is_err(),
        "deserialization validates the tag"
    );
}

#[test]
fn a_node_identity_is_domain_separated_and_names_its_tree() {
    let doctrine = id("mass-line").identity(TreeKind::Doctrine);
    assert_eq!(
        doctrine,
        id("mass-line").identity(TreeKind::Doctrine),
        "equal content gives an equal identity"
    );
    assert_ne!(
        doctrine,
        id("mass-line").identity(TreeKind::State),
        "the tree kind is part of the identity"
    );
    assert_ne!(
        doctrine,
        id("mass-lines").identity(TreeKind::Doctrine),
        "the slug is part of the identity"
    );
    assert_ne!(
        doctrine,
        content_digest::sha256_of(b"mass-line"),
        "the identity is not the bare digest of the slug"
    );
    let mut domain = Vec::from(practice_contract::TREE_NODE_DOMAIN_BYTES);
    domain.extend_from_slice(b"\0\0mass-line");
    assert_eq!(
        doctrine,
        content_digest::sha256_of(&domain),
        "domain, separator, tree code, then the slug bytes"
    );
    let full = node("mass-line", None);
    assert_eq!(full.identity(), doctrine, "a node names itself in its tree");
}

#[test]
fn a_tree_node_round_trips_and_refuses_unknown_fields() {
    let original = fixture_nodes()
        .into_iter()
        .find(|node| node.id == id("middle"))
        .expect("the fixture has a middle node");
    let text = serde_json::to_string(&original).expect("a node serializes");
    let back: TreeNode = serde_json::from_str(&text).expect("a node deserializes");
    assert_eq!(back, original, "the node survives a round trip");
    let mut value: Value = serde_json::from_str(&text).expect("node json");
    value
        .as_object_mut()
        .expect("a node is an object")
        .insert("weight".to_owned(), Value::from(2));
    assert!(
        serde_json::from_value::<TreeNode>(value).is_err(),
        "an unknown field such as a numeric weight is refused"
    );
}

// --- NodeGrant carries no number ---------------------------------------------

/// Compile-time pin: adding a `NodeGrant` variant breaks this match, so the
/// author must come here and keep the no-number rule.
fn grant_payload_is_schema_only(grant: &NodeGrant) -> bool {
    match grant {
        NodeGrant::OpensPractice(practice) => {
            let _: &PracticeId = practice;
            true
        }
        NodeGrant::ValidTarget { practice, target } => {
            let _: (&PracticeId, &PracticeTargetTag) = (practice, target);
            true
        }
        NodeGrant::SetsTag(node_tag) => {
            let _: &NodeTag = node_tag;
            true
        }
    }
}

fn holds_a_number(value: &Value) -> bool {
    match value {
        Value::Number(_) => true,
        Value::Array(items) => items.iter().any(holds_a_number),
        Value::Object(fields) => fields.values().any(holds_a_number),
        Value::Null | Value::Bool(_) | Value::String(_) => false,
    }
}

#[test]
fn a_node_grant_changes_schema_and_tags_never_a_number() {
    let grants = [
        NodeGrant::OpensPractice(PracticeId::MutualAid),
        NodeGrant::ValidTarget {
            practice: PracticeId::CapitalStrike,
            target: PracticeTargetTag::ProductionCommitment,
        },
        NodeGrant::SetsTag(tag("dual-power")),
    ];
    for grant in grants {
        assert!(grant_payload_is_schema_only(&grant), "{grant:?}");
        let value = serde_json::to_value(&grant).expect("a grant serializes");
        assert!(
            !holds_a_number(&value),
            "the grant {grant:?} wrote a number: {value}"
        );
        let back: NodeGrant = serde_json::from_value(value).expect("a grant deserializes");
        assert_eq!(back, grant, "the grant survives a round trip");
    }
    assert!(
        serde_json::from_str::<NodeGrant>(r#"{"opens_practice":2}"#).is_err(),
        "a practice code number is not a grant"
    );
}

// --- Catalog construction ----------------------------------------------------

#[test]
fn a_catalog_admits_the_fixture_trees() {
    let built = catalog(fixture_nodes());
    assert_eq!(built.len(), 6, "every node is admitted");
    assert_eq!(
        built.get(&id("leaf")).map(|node| node.tree),
        Some(TreeKind::Doctrine),
        "a node is found by its id"
    );
    assert_eq!(built.depth(&id("root")), Some(0), "a root has depth zero");
    assert_eq!(built.depth(&id("leaf")), Some(2), "the leaf is two deep");
}

#[test]
fn a_catalog_iterates_in_id_order_whatever_the_input_order() {
    let forward = catalog(fixture_nodes());
    let mut reversed_nodes = fixture_nodes();
    reversed_nodes.reverse();
    let reversed = catalog(reversed_nodes);
    assert_eq!(forward, reversed, "input order does not change the catalog");
    let order: Vec<&str> = forward.nodes().map(|node| node.id.as_str()).collect();
    assert_eq!(
        order,
        ["leaf", "left", "middle", "right", "root", "state-root"],
        "iteration follows the id order"
    );
}

fn refused(nodes: Vec<TreeNode>) -> CatalogError {
    TreeCatalog::new(nodes).expect_err("the fixture catalog is invalid")
}

#[test]
fn a_catalog_refuses_a_duplicate_id() {
    assert_eq!(
        refused(vec![node("root", None), node("root", None)]),
        CatalogError::DuplicateNode(id("root")),
        "two nodes cannot share an id"
    );
}

#[test]
fn a_catalog_refuses_an_unknown_reference() {
    let mut unknown_parent = node("child", None);
    unknown_parent.parent = Some(id("ghost"));
    unknown_parent.requires = ids(&["ghost"]);
    let mut unknown_requirement = node("child", None);
    unknown_requirement.requires = ids(&["ghost"]);
    let mut unknown_exclusion = node("child", None);
    unknown_exclusion.excludes = ids(&["ghost"]);
    for child in [unknown_parent, unknown_requirement, unknown_exclusion] {
        assert_eq!(
            refused(vec![node("root", None), child]),
            CatalogError::UnknownReference {
                node: id("child"),
                reference: id("ghost"),
            },
            "every named node must exist"
        );
    }
}

#[test]
fn a_catalog_refuses_a_reference_into_another_tree() {
    let mut state = node("state-root", None);
    state.tree = TreeKind::State;
    let mut child = node("child", Some("state-root"));
    child.tree = TreeKind::Doctrine;
    assert_eq!(
        refused(vec![state.clone(), child]),
        CatalogError::CrossTreeReference {
            node: id("child"),
            reference: id("state-root"),
        },
        "a doctrine node cannot require a State node"
    );
    let mut excluding = node("doctrine-root", None);
    excluding.excludes = ids(&["state-root"]);
    state.excludes = ids(&["doctrine-root"]);
    assert_eq!(
        refused(vec![state, excluding]),
        CatalogError::CrossTreeReference {
            node: id("doctrine-root"),
            reference: id("state-root"),
        },
        "a doctrine node cannot exclude a State node"
    );
}

#[test]
fn a_catalog_refuses_a_parent_outside_the_requirements() {
    let mut child = node("child", Some("root"));
    child.requires = BTreeSet::new();
    assert_eq!(
        refused(vec![node("root", None), child]),
        CatalogError::ParentNotRequired(id("child")),
        "a node requires its parent"
    );
}

#[test]
fn a_catalog_refuses_requiring_and_excluding_one_node() {
    let mut root = node("root", None);
    root.excludes = ids(&["child"]);
    let mut child = node("child", Some("root"));
    child.excludes = ids(&["root"]);
    assert_eq!(
        refused(vec![root, child]),
        CatalogError::RequiresAndExcludes {
            node: id("child"),
            other: id("root"),
        },
        "a node cannot both need and forbid one node"
    );
}

#[test]
fn a_catalog_refuses_a_node_excluding_itself() {
    let mut root = node("root", None);
    root.excludes = ids(&["root"]);
    assert_eq!(
        refused(vec![root]),
        CatalogError::ExcludesItself(id("root")),
        "a node cannot exclude itself"
    );
}

#[test]
fn a_catalog_refuses_a_one_sided_exclusion() {
    let mut left = node("left", None);
    left.excludes = ids(&["right"]);
    assert_eq!(
        refused(vec![left, node("right", None)]),
        CatalogError::AsymmetricExclusion {
            node: id("left"),
            other: id("right"),
        },
        "an exclusion is declared on both sides"
    );
}

#[test]
fn a_catalog_refuses_a_requirement_cycle() {
    let mut first = node("first", None);
    first.requires = ids(&["second"]);
    let mut second = node("second", None);
    second.requires = ids(&["first"]);
    assert_eq!(
        refused(vec![first, second]),
        CatalogError::RequirementCycle(id("first")),
        "requirements form a directed acyclic graph"
    );
    let mut own = node("own", None);
    own.requires = ids(&["own"]);
    assert_eq!(
        refused(vec![own]),
        CatalogError::RequirementCycle(id("own")),
        "a node cannot require itself"
    );
}

#[test]
fn a_catalog_refuses_negative_money() {
    let mut costly = node("root", None);
    costly.cost.money_micros = -1;
    assert_eq!(
        refused(vec![costly]),
        CatalogError::NegativeCost(id("root")),
        "an adoption cannot pay the actor"
    );
    let mut upkeep = node("root", None);
    upkeep.upkeep.money_micros = -1;
    assert_eq!(
        refused(vec![upkeep]),
        CatalogError::NegativeUpkeep(id("root")),
        "an upkeep cannot pay the actor"
    );
}

#[test]
fn a_catalog_refuses_a_node_that_grants_nothing() {
    let mut empty = node("root", None);
    empty.grants = vec![];
    assert_eq!(
        refused(vec![empty]),
        CatalogError::EmptyGrants(id("root")),
        "a node must change the act schema or a tag"
    );
}

// --- Adoption ----------------------------------------------------------------

#[test]
fn a_three_deep_chain_adopts_in_order_and_refuses_out_of_order() {
    let built = catalog(fixture_nodes());
    let empty = TreeHolding::new();
    assert_eq!(
        practice_contract::check_adoption(&built, &empty, &id("leaf"), plenty()),
        Err(AdoptionRefusal::MissingRequirement(id("middle"))),
        "the leaf waits for the middle"
    );
    assert_eq!(
        practice_contract::check_adoption(&built, &empty, &id("middle"), plenty()),
        Err(AdoptionRefusal::MissingRequirement(id("root"))),
        "the middle waits for the root"
    );
    let held = adopt_all(&built, &["root", "middle", "leaf"]);
    assert_eq!(
        held.iter().map(TreeNodeId::as_str).collect::<Vec<_>>(),
        ["leaf", "middle", "root"],
        "the whole chain is held"
    );
}

#[test]
fn adoption_returns_a_new_holding() {
    let built = catalog(fixture_nodes());
    let before = TreeHolding::new();
    let after =
        practice_contract::adopt(&built, &before, &id("root"), plenty()).expect("a root is open");
    assert!(before.is_empty(), "the old holding is unchanged");
    assert!(after.contains(&id("root")), "the new holding has the node");
    assert_eq!(after.len(), 1, "one node is held");
}

#[test]
fn adoption_refuses_unknown_held_excluded_and_unaffordable_nodes() {
    let built = catalog(fixture_nodes());
    let held = adopt_all(&built, &["root", "left"]);
    let cases = [
        ("ghost", plenty(), AdoptionRefusal::UnknownNode(id("ghost"))),
        ("root", plenty(), AdoptionRefusal::AlreadyHeld),
        ("right", plenty(), AdoptionRefusal::Excluded(id("left"))),
        ("middle", cost(9, 1_000_000), AdoptionRefusal::Unaffordable),
        ("middle", cost(1_000, 999), AdoptionRefusal::Unaffordable),
    ];
    for (slug, available, expected) in cases {
        assert_eq!(
            practice_contract::check_adoption(&built, &held, &id(slug), available),
            Err(expected.clone()),
            "adopting {slug} is refused"
        );
        assert_eq!(
            practice_contract::adopt(&built, &held, &id(slug), available),
            Err(expected),
            "adopt refuses as the check does"
        );
    }
    assert_eq!(
        practice_contract::check_adoption(&built, &held, &id("middle"), cost(10, 1_000)),
        Ok(()),
        "an exact budget is enough"
    );
}

#[test]
fn adoption_checks_run_in_their_documented_order() {
    let built = catalog(fixture_nodes());
    let held = adopt_all(&built, &["root", "left"]);
    let broke = cost(0, 0);
    assert_eq!(
        practice_contract::check_adoption(&built, &held, &id("root"), broke),
        Err(AdoptionRefusal::AlreadyHeld),
        "held comes before unaffordable"
    );
    assert_eq!(
        practice_contract::check_adoption(&built, &held, &id("leaf"), broke),
        Err(AdoptionRefusal::MissingRequirement(id("middle"))),
        "a missing requirement comes before unaffordable"
    );
    assert_eq!(
        practice_contract::check_adoption(&built, &held, &id("right"), broke),
        Err(AdoptionRefusal::Excluded(id("left"))),
        "an exclusion comes before unaffordable"
    );
}

#[test]
fn mutually_exclusive_roots_close_each_other() {
    let built = catalog(fixture_nodes());
    let with_left = adopt_all(&built, &["left"]);
    let with_right = adopt_all(&built, &["right"]);
    assert_eq!(
        practice_contract::check_adoption(&built, &with_left, &id("right"), plenty()),
        Err(AdoptionRefusal::Excluded(id("left"))),
        "left closes right"
    );
    assert_eq!(
        practice_contract::check_adoption(&built, &with_right, &id("left"), plenty()),
        Err(AdoptionRefusal::Excluded(id("right"))),
        "right closes left"
    );
}

// --- Upkeep and decay ----------------------------------------------------------

#[test]
fn upkeep_pays_every_node_when_the_budget_allows() {
    let built = catalog(fixture_nodes());
    let held = adopt_all(&built, &["root", "middle", "leaf"]);
    let settlement = practice_contract::settle_upkeep(&built, &held, plenty());
    assert_eq!(
        settlement,
        UpkeepSettlement {
            holding: held,
            paid: cost(3, 300),
            lapsed: vec![],
        },
        "three upkeeps are paid and nothing lapses"
    );
}

#[test]
fn an_unpaid_upkeep_lapses_the_node_and_its_dependants_but_keeps_the_parent() {
    let built = catalog(fixture_nodes());
    let held = adopt_all(&built, &["root", "middle", "leaf", "left"]);
    // Depth zero: left, root (id order). Depth one: middle. Depth two: leaf.
    // Two upkeeps' hours pay left and root; middle cannot be paid and lapses,
    // and the leaf that requires it lapses with it.
    let settlement = practice_contract::settle_upkeep(&built, &held, cost(2, 1_000_000));
    assert_eq!(
        settlement.lapsed,
        vec![id("middle"), id("leaf")],
        "the lapse cascades to the dependant"
    );
    assert_eq!(
        settlement.paid,
        cost(2, 200),
        "only the kept nodes are paid"
    );
    assert_eq!(
        settlement.holding,
        adopt_all(&built, &["root", "left"]),
        "the holder decays toward the parent"
    );
}

#[test]
fn a_dependant_lapses_with_its_requirement_even_when_it_could_pay() {
    let mut nodes = fixture_nodes();
    for node in &mut nodes {
        if node.id == id("middle") {
            node.upkeep = cost(500, 0);
        }
        if node.id == id("leaf") {
            node.upkeep = cost(0, 0);
        }
    }
    let built = catalog(nodes);
    let held = adopt_all(&built, &["root", "middle", "leaf"]);
    let settlement = practice_contract::settle_upkeep(&built, &held, cost(100, 1_000));
    assert_eq!(
        settlement.lapsed,
        vec![id("middle"), id("leaf")],
        "the free leaf still lapses because it requires the lapsed middle"
    );
    assert_eq!(settlement.paid, cost(1, 100), "only the root is paid");
    assert_eq!(
        settlement.holding,
        adopt_all(&built, &["root"]),
        "the holder decays to the root"
    );
}

#[test]
fn upkeep_pays_the_shallowest_nodes_first_and_never_in_part() {
    let built = catalog(fixture_nodes());
    let held = adopt_all(&built, &["root", "middle", "left"]);
    // Hours for all three, money for one: left (depth 0, first id) is paid,
    // root cannot pay its money and lapses whole, so middle lapses too.
    let settlement = practice_contract::settle_upkeep(&built, &held, cost(100, 150));
    assert_eq!(settlement.paid, cost(1, 100), "no partial payment");
    assert_eq!(
        settlement.lapsed,
        vec![id("root"), id("middle")],
        "root lapses whole and middle follows it"
    );
    assert_eq!(
        settlement.holding,
        adopt_all(&built, &["left"]),
        "only the paid node is kept"
    );
}

#[test]
fn upkeep_settlement_is_deterministic() {
    let forward = catalog(fixture_nodes());
    let mut reversed_nodes = fixture_nodes();
    reversed_nodes.reverse();
    let reversed = catalog(reversed_nodes);
    let held = adopt_all(&forward, &["root", "middle", "leaf", "left"]);
    let reversed_held = adopt_all(&reversed, &["left", "root", "middle", "leaf"]);
    let budget = cost(2, 1_000_000);
    let first = practice_contract::settle_upkeep(&forward, &held, budget);
    assert_eq!(
        first,
        practice_contract::settle_upkeep(&forward, &held, budget),
        "equal inputs give an equal settlement"
    );
    assert_eq!(
        first,
        practice_contract::settle_upkeep(&reversed, &reversed_held, budget),
        "input and adoption order do not change the settlement"
    );
}

// --- Reads -------------------------------------------------------------------

#[test]
fn a_holding_reads_its_practices_targets_and_tags() {
    let built = catalog(fixture_nodes());
    let held = adopt_all(&built, &["root", "middle", "left"]);
    assert_eq!(
        practice_contract::granted_practices(&built, &held),
        BTreeSet::from([PracticeId::Agitate, PracticeId::Strike]),
        "middle opens agitate and left opens strike"
    );
    assert_eq!(
        practice_contract::granted_targets(&built, &held),
        BTreeSet::from([(PracticeId::Agitate, PracticeTargetTag::SocialClass)]),
        "middle opens one target"
    );
    assert_eq!(
        practice_contract::tags(&built, &held),
        BTreeSet::from([tag("root")]),
        "root sets its tag"
    );
    assert!(
        practice_contract::granted_practices(&built, &TreeHolding::new()).is_empty(),
        "an empty holding grants nothing"
    );
}

// --- The adoption act --------------------------------------------------------

#[test]
fn an_adoption_event_is_a_valid_caused_act() {
    let built = catalog(fixture_nodes());
    let middle = built.get(&id("middle")).expect("the fixture has middle");
    let decision = EventCause::Decision([7; 32]);
    let event = practice_contract::adoption_event(
        middle,
        EventActor::Organization(41),
        Some(practice_contract::DOCTRINE_ADOPTION_CELL),
        12,
        3,
        vec![decision],
        middle.cost,
    )
    .expect("a caused adoption is a valid act");
    assert_eq!(event.kind, EventKind::Act, "an adoption is an act");
    assert_eq!(event.actor, Some(EventActor::Organization(41)), "the actor");
    assert_eq!(
        event.cell,
        Some(GridCell {
            row: GridCell::ROW_BUILD_ORGANIZATION,
            column: GridCell::COLUMN_ORGANIZATION,
        }),
        "an adoption builds the organization"
    );
    assert_eq!(
        event.practice,
        Some(EventPractice::TreeNode(middle.identity())),
        "the act names the node identity"
    );
    assert_eq!(event.causes, vec![decision], "the decision is the cause");
    assert_eq!(event.cost, cost(10, 1_000), "the act spends the node cost");
    assert_eq!((event.period, event.ordinal), (12, 3), "the act's place");
    assert_eq!(
        practice_contract::validate_event_dag(std::slice::from_ref(&event)),
        Ok(()),
        "the act passes the event record's own check"
    );
    EventLog::new()
        .append(event)
        .expect("the act joins an event record");
}

#[test]
fn an_adoption_event_refuses_an_act_without_a_cause_or_with_a_bad_cost() {
    let built = catalog(fixture_nodes());
    let root = built.get(&id("root")).expect("the fixture has root");
    let actor = EventActor::StateApparatus(3);
    assert_eq!(
        practice_contract::adoption_event(root, actor, None, 1, 0, vec![], root.cost),
        Err(EventError::ActWithoutCause),
        "an adoption needs its decision"
    );
    let decision = EventCause::Decision([1; 32]);
    assert_eq!(
        practice_contract::adoption_event(
            root,
            actor,
            None,
            1,
            0,
            vec![decision, decision],
            root.cost
        ),
        Err(EventError::DuplicateCause(decision)),
        "a cause is named once"
    );
    assert_eq!(
        practice_contract::adoption_event(root, actor, None, 1, 0, vec![decision], cost(0, -1)),
        Err(EventError::NegativeCost),
        "an adoption cannot be paid for with negative money"
    );
}

#[test]
fn a_state_adoption_files_outside_the_grid() {
    let built = catalog(fixture_nodes());
    let root = built.get(&id("root")).expect("the fixture has root");
    let event = practice_contract::adoption_event(
        root,
        EventActor::StateApparatus(3),
        None,
        4,
        0,
        vec![EventCause::Decision([2; 32])],
        root.cost,
    )
    .expect("an act outside the grid is valid");
    assert_eq!(event.cell, None, "the State acts outside the player's 3x3");
}
