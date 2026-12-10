use std::collections::{BTreeMap, BTreeSet};

use babylon_practice_contract as practice_contract;
use babylon_practice_contract::{
    AdoptionRefusal, EventCost, NodeGrant, NodeTag, PracticeId, PracticeTargetTag, TreeCatalog,
    TreeHolding, TreeKind, TreeNodeId, AGITATION_FROM_FINDINGS_TAG, BASE_AREA_TAG,
    BINDING_MEETINGS, CLOSED_CELLS, CLOSED_CELLS_TAG, CORE_WORKPLACE_TAG,
    CRITICISM_AND_SELF_CRITICISM, CRITICISM_SELF_CRITICISM_TAG, DOCTRINE_BASE_PRACTICES,
    FROM_THE_MASSES_TO_THE_MASSES, GENDER_STRAND, GENDER_STRAND_TAG, INVESTIGATION_FINDINGS_TAG,
    LABOUR_ARISTOCRACY_THESIS, MEETING_BINDS_MEMBERS_TAG, NATIONAL_STRAND_TAG, OPPRESSED_NATIONS,
    ORGANIZE_THE_EXPLOITED_TAG, SERVE_THE_PEOPLE, SHORTER_HOURS_CAMPAIGN_TAG, SOCIAL_INVESTIGATION,
    STRIKE_AMONG_THE_EXPLOITED_TAG, THIRTY_FOR_FORTY, THREE_STRANDS_TAG, WAGE_DEMANDS,
    WAGE_DEMANDS_TAG, WORKPLACE_COMMITTEES,
};
use serde_json::Value;

/// The four trunks, root first.
const TRUNKS: [[&str; 3]; 4] = [
    [
        SOCIAL_INVESTIGATION,
        FROM_THE_MASSES_TO_THE_MASSES,
        SERVE_THE_PEOPLE,
    ],
    [BINDING_MEETINGS, CRITICISM_AND_SELF_CRITICISM, CLOSED_CELLS],
    [LABOUR_ARISTOCRACY_THESIS, OPPRESSED_NATIONS, GENDER_STRAND],
    [WORKPLACE_COMMITTEES, WAGE_DEMANDS, THIRTY_FOR_FORTY],
];

/// Every tag constant the doctrine tree declares.
const TAG_CONSTANTS: [&str; 14] = [
    INVESTIGATION_FINDINGS_TAG,
    AGITATION_FROM_FINDINGS_TAG,
    BASE_AREA_TAG,
    MEETING_BINDS_MEMBERS_TAG,
    CRITICISM_SELF_CRITICISM_TAG,
    CLOSED_CELLS_TAG,
    ORGANIZE_THE_EXPLOITED_TAG,
    STRIKE_AMONG_THE_EXPLOITED_TAG,
    NATIONAL_STRAND_TAG,
    GENDER_STRAND_TAG,
    THREE_STRANDS_TAG,
    CORE_WORKPLACE_TAG,
    WAGE_DEMANDS_TAG,
    SHORTER_HOURS_CAMPAIGN_TAG,
];

fn id(slug: &str) -> TreeNodeId {
    TreeNodeId::new(slug).expect("the doctrine slug is valid")
}

fn plenty() -> EventCost {
    EventCost {
        hours: 1_000,
        money_micros: 1_000_000_000,
    }
}

fn catalog() -> TreeCatalog {
    practice_contract::doctrine_tree_catalog()
}

fn adopt_all(catalog: &TreeCatalog, slugs: &[&str]) -> TreeHolding {
    let mut holding = TreeHolding::new();
    for slug in slugs {
        holding = practice_contract::adopt(catalog, &holding, &id(slug), plenty())
            .unwrap_or_else(|refusal| panic!("{slug} is open in its trunk: {refusal}"));
    }
    holding
}

fn base() -> BTreeSet<(PracticeId, PracticeTargetTag)> {
    DOCTRINE_BASE_PRACTICES.into_iter().collect()
}

#[test]
fn the_doctrine_catalog_is_four_trunks_of_three() {
    let catalog = catalog();
    assert_eq!(catalog.len(), 12, "four trunks of three nodes each");
    let mut roots = BTreeSet::new();
    for node in catalog.nodes() {
        assert_eq!(
            node.tree,
            TreeKind::Doctrine,
            "{} is a doctrine node",
            node.id
        );
        let depth = catalog.depth(&node.id).expect("every node has a depth");
        assert!(depth <= 2, "{} sits deeper than three: {depth}", node.id);
        if node.parent.is_none() {
            roots.insert(node.id.clone());
        }
    }
    let expected_roots: BTreeSet<TreeNodeId> = TRUNKS.iter().map(|trunk| id(trunk[0])).collect();
    assert_eq!(roots, expected_roots, "each trunk has one root");
    for trunk in TRUNKS {
        for (depth, slug) in trunk.iter().enumerate() {
            let node = catalog
                .get(&id(slug))
                .expect("every trunk node is in the catalog");
            assert_eq!(
                catalog.depth(&node.id),
                Some(depth),
                "{slug} sits at its place in the trunk"
            );
            if depth > 0 {
                let parent = id(trunk[depth - 1]);
                assert_eq!(
                    node.parent.as_ref(),
                    Some(&parent),
                    "{slug} hangs from its parent"
                );
                assert_eq!(
                    node.requires,
                    BTreeSet::from([parent]),
                    "{slug} requires only its parent"
                );
            }
        }
    }
}

#[test]
fn the_anti_imperialist_and_economism_roots_exclude_each_other() {
    let catalog = catalog();
    let anti_imperialist = id(LABOUR_ARISTOCRACY_THESIS);
    let economism = id(WORKPLACE_COMMITTEES);
    for node in catalog.nodes() {
        let expected = if node.id == anti_imperialist {
            BTreeSet::from([economism.clone()])
        } else if node.id == economism {
            BTreeSet::from([anti_imperialist.clone()])
        } else {
            BTreeSet::new()
        };
        assert_eq!(
            node.excludes, expected,
            "{} excludes only the ruled pair",
            node.id
        );
    }
}

#[test]
fn adopting_one_line_refuses_the_other_and_its_descendants() {
    let catalog = catalog();
    let anti_imperialist = adopt_all(&catalog, &[LABOUR_ARISTOCRACY_THESIS]);
    assert_eq!(
        practice_contract::check_adoption(
            &catalog,
            &anti_imperialist,
            &id(WORKPLACE_COMMITTEES),
            plenty()
        ),
        Err(AdoptionRefusal::Excluded(id(LABOUR_ARISTOCRACY_THESIS))),
        "the anti-imperialist root refuses the economism root"
    );
    for slug in [WAGE_DEMANDS, THIRTY_FOR_FORTY] {
        assert!(
            matches!(
                practice_contract::check_adoption(&catalog, &anti_imperialist, &id(slug), plenty()),
                Err(AdoptionRefusal::MissingRequirement(_))
            ),
            "{slug} stays closed under the anti-imperialist line"
        );
    }

    let economism = adopt_all(&catalog, &[WORKPLACE_COMMITTEES]);
    assert_eq!(
        practice_contract::check_adoption(
            &catalog,
            &economism,
            &id(LABOUR_ARISTOCRACY_THESIS),
            plenty()
        ),
        Err(AdoptionRefusal::Excluded(id(WORKPLACE_COMMITTEES))),
        "the economism root refuses the anti-imperialist root"
    );
    for slug in [OPPRESSED_NATIONS, GENDER_STRAND] {
        assert!(
            matches!(
                practice_contract::check_adoption(&catalog, &economism, &id(slug), plenty()),
                Err(AdoptionRefusal::MissingRequirement(_))
            ),
            "{slug} stays closed under economism"
        );
    }
}

#[test]
fn each_trunk_adopts_in_order_with_exactly_its_cost() {
    let catalog = catalog();
    for trunk in TRUNKS {
        let mut holding = TreeHolding::new();
        for slug in trunk {
            let node = catalog
                .get(&id(slug))
                .expect("every trunk node is in the catalog");
            let short = EventCost {
                hours: node.cost.hours - 1,
                money_micros: node.cost.money_micros,
            };
            assert_eq!(
                practice_contract::check_adoption(&catalog, &holding, &node.id, short),
                Err(AdoptionRefusal::Unaffordable),
                "{slug} refuses one hour short of its cost"
            );
            holding = practice_contract::adopt(&catalog, &holding, &node.id, node.cost)
                .unwrap_or_else(|refusal| panic!("{slug} adopts with its cost: {refusal}"));
        }
        assert_eq!(holding.len(), 3, "the whole trunk is held");
    }
}

#[test]
fn the_designed_costs_are_as_ruled() {
    let catalog = catalog();
    let expected: [(&str, u64, i128, u64); 12] = [
        (SOCIAL_INVESTIGATION, 4, 0, 1),
        (FROM_THE_MASSES_TO_THE_MASSES, 8, 0, 1),
        (SERVE_THE_PEOPLE, 8, 200_000_000, 2),
        (BINDING_MEETINGS, 4, 0, 1),
        (CRITICISM_AND_SELF_CRITICISM, 8, 0, 1),
        (CLOSED_CELLS, 12, 100_000_000, 2),
        (LABOUR_ARISTOCRACY_THESIS, 8, 0, 1),
        (OPPRESSED_NATIONS, 8, 0, 1),
        (GENDER_STRAND, 8, 0, 1),
        (WORKPLACE_COMMITTEES, 4, 0, 1),
        (WAGE_DEMANDS, 4, 0, 1),
        (THIRTY_FOR_FORTY, 4, 0, 1),
    ];
    for (slug, hours, money_micros, upkeep_hours) in expected {
        let node = catalog
            .get(&id(slug))
            .expect("every node is in the catalog");
        assert_eq!(
            node.cost,
            EventCost {
                hours,
                money_micros
            },
            "{slug} costs as ruled"
        );
        assert_eq!(
            node.upkeep,
            EventCost {
                hours: upkeep_hours,
                money_micros: 0
            },
            "{slug} keeps as ruled"
        );
    }
}

#[test]
fn economism_is_cheaper_than_the_anti_imperialist_line() {
    let catalog = catalog();
    let hours = |trunk: [&str; 3]| -> u64 {
        trunk
            .iter()
            .map(|slug| catalog.get(&id(slug)).expect("trunk node").cost.hours)
            .sum()
    };
    assert!(
        hours(TRUNKS[3]) < hours(TRUNKS[2]),
        "economism tempts: its trunk costs fewer hours"
    );
}

#[test]
fn an_organization_with_no_doctrine_has_the_base_three() {
    let catalog = catalog();
    let available = practice_contract::available_practice_targets(&catalog, &TreeHolding::new());
    assert_eq!(
        available,
        BTreeSet::from([
            (PracticeId::Investigate, PracticeTargetTag::Facility),
            (PracticeId::Organize, PracticeTargetTag::SocialClass),
            (PracticeId::MutualAid, PracticeTargetTag::SocialClass),
        ]),
        "the November organizer loop is the base"
    );
}

#[test]
fn from_the_masses_to_the_masses_opens_agitation() {
    let catalog = catalog();
    let agitate = (PracticeId::Agitate, PracticeTargetTag::SocialClass);
    let before = adopt_all(&catalog, &[SOCIAL_INVESTIGATION]);
    assert!(
        !practice_contract::available_practice_targets(&catalog, &before).contains(&agitate),
        "social investigation alone does not open agitation"
    );
    let after = adopt_all(
        &catalog,
        &[SOCIAL_INVESTIGATION, FROM_THE_MASSES_TO_THE_MASSES],
    );
    let available = practice_contract::available_practice_targets(&catalog, &after);
    assert!(
        available.contains(&agitate),
        "agitation opens: {available:?}"
    );
    assert!(available.is_superset(&base()), "the base stays open");
}

#[test]
fn either_strike_root_opens_the_strike() {
    let catalog = catalog();
    let strike = (PracticeId::Strike, PracticeTargetTag::LaborProcess);
    assert!(
        !base().contains(&strike),
        "the strike is not in the base set"
    );
    for root in [LABOUR_ARISTOCRACY_THESIS, WORKPLACE_COMMITTEES] {
        let holding = adopt_all(&catalog, &[root]);
        let available = practice_contract::available_practice_targets(&catalog, &holding);
        assert!(
            available.contains(&strike),
            "{root} opens the strike: {available:?}"
        );
    }
}

#[test]
fn every_opened_practice_comes_with_its_target() {
    for node in catalog().nodes() {
        for grant in &node.grants {
            let NodeGrant::OpensPractice(practice) = grant else {
                continue;
            };
            let has_target = node.grants.iter().any(|other| {
                matches!(other, NodeGrant::ValidTarget { practice: aimed, .. } if aimed == practice)
            });
            assert!(
                has_target,
                "{} opens {practice:?} without a target, which opens nothing",
                node.id
            );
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
fn no_doctrine_node_writes_a_number() {
    for node in catalog().nodes() {
        assert!(!node.grants.is_empty(), "{} grants something", node.id);
        for grant in &node.grants {
            let value = serde_json::to_value(grant).expect("a grant serializes");
            assert!(
                !holds_a_number(&value),
                "{} grant {grant:?} wrote a number: {value}",
                node.id
            );
        }
    }
}

#[test]
fn every_tag_names_one_meaning_set_by_one_node() {
    let distinct: BTreeSet<&str> = TAG_CONSTANTS.into_iter().collect();
    assert_eq!(
        distinct.len(),
        TAG_CONSTANTS.len(),
        "two tag constants share one slug"
    );
    let mut setters: BTreeMap<NodeTag, Vec<TreeNodeId>> = BTreeMap::new();
    for node in catalog().nodes() {
        for grant in &node.grants {
            if let NodeGrant::SetsTag(tag) = grant {
                setters
                    .entry(tag.clone())
                    .or_default()
                    .push(node.id.clone());
            }
        }
    }
    let granted: BTreeSet<&str> = setters.keys().map(NodeTag::as_str).collect();
    assert_eq!(
        granted, distinct,
        "every tag constant is set, and only those"
    );
    for (tag, nodes) in &setters {
        assert_eq!(nodes.len(), 1, "{tag} is set by one node, not {nodes:?}");
    }
}
