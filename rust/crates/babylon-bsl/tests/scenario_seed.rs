//! Captured typed instances share the authored scenario admission semantics.
use babylon_bsl::reader::{ScaledKind, ScaledLit};
use babylon_bsl::scenario;
use babylon_bsl::scenario::{LoadedScenario, ScenarioError};
use babylon_bsl::scenario_seed;
use babylon_bsl::scenario_seed::{
    EdgeSeed, GraphSeed, HyperedgeSeed, MemberSeed, NodeSeed, SeedAttribute, SeedValue,
};
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::stable_element::StableElementResolver;
use babylon_graph::stable_state;
use babylon_graph::substrate::GraphSubstrate;

use babylon_kernel::currency::Currency;

const DECLARATIONS: &str = r"
(scenario capture/control
 (defvocabulary NodeType (SOCIAL_CLASS))
 (defvocabulary EdgeType (SOLIDARITY))
 (defvocabulary HyperedgeType (ECONOMIC_SECTOR))
 (deffield social-class/employed-population int extensive)
 (deffield social-class/reserve-population int extensive)
 (deffield social-class/cash currency extensive))";

fn node(name: &str, employed: i64) -> NodeSeed {
    NodeSeed {
        local_name: name.to_owned(),
        node_type: "SOCIAL_CLASS".to_owned(),
        attributes: vec![
            SeedAttribute {
                field: "social-class/employed-population".to_owned(),
                value: SeedValue::Integer(employed),
            },
            SeedAttribute {
                field: "social-class/reserve-population".to_owned(),
                value: SeedValue::Integer(2),
            },
            SeedAttribute {
                field: "social-class/cash".to_owned(),
                value: SeedValue::Currency(Currency::from_micro_units(3_000_001)),
            },
        ],
    }
}

fn graph_bytes(graph: &HypergraphStore, loaded: &LoadedScenario) -> Vec<u8> {
    let resolver = StableElementResolver::seal(
        graph,
        &loaded.id,
        &loaded.node_content_ids,
        &loaded.hyperedge_content_ids,
    )
    .expect("the fixture seals the prepared period");
    stable_state::encode_stable_graph_state(graph, &resolver)
        .expect("the fixture graph encodes its stable state")
        .canonical_bytes()
        .to_vec()
}

#[test]
fn typed_nodes_edges_and_native_membership_equal_authored_instances() {
    let seed = GraphSeed::try_new(
        vec![node("workers-b", 8), node("workers-a", 4)],
        vec![EdgeSeed {
            edge_type: "SOLIDARITY".to_owned(),
            source: "workers-a".to_owned(),
            target: "workers-b".to_owned(),
            strength: SeedValue::Scaled(ScaledLit {
                kind: ScaledKind::Coefficient,
                unscaled: 5,
                scale: 1,
            }),
            attributes: vec![],
        }],
        vec![HyperedgeSeed {
            local_name: "sector".to_owned(),
            hyperedge_type: "ECONOMIC_SECTOR".to_owned(),
            members: vec![MemberSeed::bare("workers-a"), MemberSeed::bare("workers-b")],
            attributes: vec![],
        }],
    )
    .expect("the authored fixture satisfies the constructor invariants");
    let mut typed = HypergraphStore::new();
    let loaded = scenario_seed::load_scenario_with_seed(DECLARATIONS, None, &seed, &mut typed)
        .expect("the authored scenario compiles with its seed");
    let authored = DECLARATIONS
        .strip_suffix(')')
        .expect("the fixture call `strip_suffix` succeeds for the authored inputs")
        .to_owned()
        + r"
 (node workers-a NodeType/SOCIAL_CLASS
  (social-class/employed-population 4) (social-class/reserve-population 2)
  (social-class/cash 3.000001$))
 (node workers-b NodeType/SOCIAL_CLASS
  (social-class/employed-population 8) (social-class/reserve-population 2)
  (social-class/cash 3.000001$))
 (edge EdgeType/SOLIDARITY workers-a workers-b 0.5c)
 (hyperedge sector HyperedgeType/ECONOMIC_SECTOR (members workers-a workers-b)))";
    let mut text = HypergraphStore::new();
    let authored =
        scenario::load_scenario(&authored, &mut text).expect("the authored scenario compiles");
    assert_eq!(graph_bytes(&typed, &loaded), graph_bytes(&text, &authored));
    assert_eq!(loaded.node_count, 2);
    assert_eq!(loaded.edge_count, 1);
    assert_eq!(loaded.hyperedge_types["ECONOMIC_SECTOR"], 1);
    assert_eq!(loaded.max_members_seen["ECONOMIC_SECTOR"], 2);
}

#[test]
fn captured_seed_refuses_duplicate_authority_and_invalid_literal_domains() {
    assert!(
        GraphSeed::try_new(vec![node("workers", 1), node("workers", 2)], vec![], vec![]).is_err()
    );
    let mut duplicate = node("workers", 1);
    duplicate.attributes.push(duplicate.attributes[0].clone());
    assert!(GraphSeed::try_new(vec![duplicate], vec![], vec![]).is_err());
    for invalid in [
        SeedValue::Integer(9_007_199_254_740_993),
        SeedValue::Currency(Currency::from_micro_units(-1)),
        SeedValue::Scaled(ScaledLit {
            kind: ScaledKind::Coefficient,
            unscaled: 11,
            scale: 1,
        }),
        SeedValue::Scaled(ScaledLit {
            kind: ScaledKind::Coefficient,
            unscaled: 5,
            scale: 10,
        }),
    ] {
        let mut row = node("workers", 1);
        row.attributes[0].value = invalid;
        assert!(GraphSeed::try_new(vec![row], vec![], vec![]).is_err());
    }
}

#[test]
fn seed_admission_requires_declared_fields_closed_types_and_known_endpoints() {
    let mut unknown_field = node("workers", 1);
    unknown_field.attributes[0].field = "social-class/undeclared".to_owned();
    let mut unknown_type = node("workers", 1);
    unknown_type.node_type = "INVENTED_CLASS".to_owned();
    for row in [unknown_field, unknown_type] {
        let seed = GraphSeed::try_new(vec![row], vec![], vec![])
            .expect("the authored fixture satisfies the constructor invariants");
        assert!(scenario_seed::load_scenario_with_seed(
            DECLARATIONS,
            None,
            &seed,
            &mut HypergraphStore::new()
        )
        .is_err());
    }
    assert!(GraphSeed::try_new(
        vec![node("workers", 1)],
        vec![EdgeSeed {
            edge_type: "SOLIDARITY".to_owned(),
            source: "workers".to_owned(),
            target: "absent".to_owned(),
            strength: SeedValue::Integer(1),
            attributes: vec![],
        }],
        vec![]
    )
    .is_err());
    let seed = GraphSeed::try_new(vec![node("workers", 1)], vec![], vec![])
        .expect("the authored fixture satisfies the constructor invariants");
    assert!(scenario_seed::load_scenario_with_seed(
        "(scenario capture/control (node hidden NodeType/SOCIAL_CLASS))",
        None,
        &seed,
        &mut HypergraphStore::new(),
    )
    .is_err());
}

#[test]
fn native_seed_preserves_practice_topology_admission() {
    let declarations = "(scenario capture/practice
      (defvocabulary NodeType (ORGANIZATION))
      (deffield organization/active int intensive)
      (deffield organization/action-budget int intensive))";
    let seed = GraphSeed::try_new(
        vec![NodeSeed {
            local_name: "organization".to_owned(),
            node_type: "ORGANIZATION".to_owned(),
            attributes: vec![SeedAttribute {
                field: "organization/active".to_owned(),
                value: SeedValue::Integer(1),
            }],
        }],
        vec![],
        vec![],
    )
    .expect("the authored fixture satisfies the constructor invariants");
    let error = scenario_seed::load_scenario_with_seed(
        declarations,
        None,
        &seed,
        &mut HypergraphStore::new(),
    )
    .expect_err("`load_scenario_with_seed` rejects the malformed input");
    assert_eq!(error.code, Some("E-LOAD-063"));
}

#[test]
fn native_seed_admits_the_measured_national_actor_count_with_a_finite_ceiling() {
    use babylon_bsl::scenario_seed::{GraphSeed, NodeSeed};
    let rows = |count| {
        (0..count)
            .map(|index| NodeSeed {
                local_name: format!("workplace-{index}"),
                node_type: "BUSINESS".to_owned(),
                attributes: vec![],
            })
            .collect()
    };
    // Captured 3,144 counties + 60,634 workplaces + 100,301 counted staffing
    // members + 15,693 household budgets. These are never person agents.
    assert!(GraphSeed::try_new(rows(179_772), vec![], vec![]).is_ok());
    assert!(GraphSeed::try_new(rows(262_144), vec![], vec![]).is_ok());
    assert!(GraphSeed::try_new(rows(262_145), vec![], vec![]).is_err());
    let mut duplicate = rows(179_772);
    duplicate[179_771] = duplicate[0].clone();
    assert!(GraphSeed::try_new(duplicate, vec![], vec![]).is_err());
}

const MEMBERSHIP_DECLARATIONS: &str = r"
(scenario capture/membership
 (defvocabulary NodeType (BUSINESS HOUSEHOLD))
 (defvocabulary HyperedgeType (WORKFORCE))
 (deffield workforce/employed int extensive :member NodeType/HOUSEHOLD)
 (deffield workforce/wages real extensive :member NodeType/HOUSEHOLD))";

fn bare(kind: &str, name: &str) -> NodeSeed {
    NodeSeed {
        local_name: name.to_owned(),
        node_type: kind.to_owned(),
        attributes: vec![],
    }
}

fn member(name: &str, values: &[(&str, SeedValue)]) -> MemberSeed {
    MemberSeed {
        local_name: name.to_owned(),
        attributes: values
            .iter()
            .map(|(field, value)| SeedAttribute {
                field: (*field).to_owned(),
                value: value.clone(),
            })
            .collect(),
    }
}

fn workforce(members: Vec<MemberSeed>) -> Result<GraphSeed, Box<ScenarioError>> {
    GraphSeed::try_new(
        vec![
            bare("BUSINESS", "plant"),
            bare("HOUSEHOLD", "home-b"),
            bare("HOUSEHOLD", "home-a"),
        ],
        vec![],
        vec![HyperedgeSeed {
            local_name: "plant-workforce".to_owned(),
            hyperedge_type: "WORKFORCE".to_owned(),
            members,
            attributes: vec![],
        }],
    )
    .map_err(Box::new)
}

#[test]
fn seeded_member_values_equal_authored_member_items() {
    let wages = SeedValue::Scaled(ScaledLit {
        kind: ScaledKind::Ratio,
        unscaled: 25,
        scale: 1,
    });
    let seed = workforce(vec![
        member(
            "home-b",
            &[
                ("workforce/wages", SeedValue::Integer(0)),
                ("workforce/employed", SeedValue::Integer(3)),
            ],
        ),
        member("plant", &[]),
        member(
            "home-a",
            &[
                ("workforce/employed", SeedValue::Integer(7)),
                ("workforce/wages", wages),
            ],
        ),
    ])
    .expect("the authored fixture satisfies the constructor invariants");
    let mut typed = HypergraphStore::new();
    let loaded =
        scenario_seed::load_scenario_with_seed(MEMBERSHIP_DECLARATIONS, None, &seed, &mut typed)
            .expect("a membership written whole hydrates");
    let authored = MEMBERSHIP_DECLARATIONS
        .strip_suffix(')')
        .expect("the declarations close one scenario form")
        .to_owned()
        + r"
 (node home-a NodeType/HOUSEHOLD)
 (node home-b NodeType/HOUSEHOLD)
 (node plant NodeType/BUSINESS)
 (hyperedge plant-workforce HyperedgeType/WORKFORCE
  (members
   (member NodeType/HOUSEHOLD home-a (workforce/employed 7) (workforce/wages 2.5r))
   (member NodeType/HOUSEHOLD home-b (workforce/employed 3) (workforce/wages 0))
   plant)))";
    let mut text = HypergraphStore::new();
    let authored =
        scenario::load_scenario(&authored, &mut text).expect("the authored scenario compiles");
    assert_eq!(
        graph_bytes(&typed, &loaded),
        graph_bytes(&text, &authored),
        "a seeded membership value must hydrate exactly as the authored member item"
    );
    let (&hyperedge, _) = loaded
        .hyperedge_content_ids
        .iter()
        .next()
        .expect("the workforce hyperedge is minted");
    let home_a = loaded
        .node_content_ids
        .iter()
        .find(|(_, name)| name.as_str() == "home-a")
        .map(|(id, _)| *id)
        .expect("the household is minted");
    let wages = typed
        .membership_attribute(hyperedge, home_a, "workforce/wages")
        .expect("the seeded membership value is stored");
    assert!(
        (wages - 2.5).abs() < f64::EPSILON,
        "the seeded wages reach the membership slot, found {wages}"
    );
}

#[test]
fn seeded_memberships_are_written_whole() {
    let partial = workforce(vec![
        member("home-a", &[("workforce/employed", SeedValue::Integer(1))]),
        member(
            "home-b",
            &[
                ("workforce/employed", SeedValue::Integer(1)),
                ("workforce/wages", SeedValue::Integer(0)),
            ],
        ),
        member("plant", &[]),
    ])
    .expect("the constructor does not read declarations");
    let error = scenario_seed::load_scenario_with_seed(
        MEMBERSHIP_DECLARATIONS,
        None,
        &partial,
        &mut HypergraphStore::new(),
    )
    .expect_err("a missing membership field refuses");
    assert_eq!(error.code, Some("E-LOAD-047"), "{}", error.message);
    let bare_household = workforce(vec![
        member("home-a", &[]),
        member("home-b", &[]),
        member("plant", &[]),
    ])
    .expect("the constructor does not read declarations");
    let error = scenario_seed::load_scenario_with_seed(
        MEMBERSHIP_DECLARATIONS,
        None,
        &bare_household,
        &mut HypergraphStore::new(),
    )
    .expect_err("a bare member of a type with membership fields refuses");
    assert_eq!(error.code, Some("E-LOAD-047"), "{}", error.message);
    let twice = workforce(vec![
        member(
            "home-a",
            &[
                ("workforce/employed", SeedValue::Integer(1)),
                ("workforce/employed", SeedValue::Integer(2)),
            ],
        ),
        member("plant", &[]),
    ]);
    assert!(twice.is_err(), "a membership field seeded twice refuses");
    let duplicate = workforce(vec![member("plant", &[]), member("plant", &[])]);
    assert!(duplicate.is_err(), "a member seeded twice refuses");
}

/// The room for a tie that rules may make is a declaration, so a campaign's declarations file can say it (ADR501
/// S5), and the seeded ties are held to it.
#[test]
fn declarations_say_how_much_room_a_tie_has_and_the_seed_is_held_to_it() {
    let tie = |name: &str| HyperedgeSeed {
        local_name: name.to_owned(),
        hyperedge_type: "ECONOMIC_SECTOR".to_owned(),
        members: vec![MemberSeed::bare("workers-a"), MemberSeed::bare("workers-b")],
        attributes: vec![],
    };
    let seed = GraphSeed::try_new(
        vec![node("workers-a", 4), node("workers-b", 8)],
        vec![],
        vec![tie("one"), tie("two")],
    )
    .expect("the authored fixture satisfies the constructor invariants");
    let load = |room: &str| {
        let declarations = DECLARATIONS.replacen(
            " (deffield",
            &format!(" (ceiling HyperedgeType/ECONOMIC_SECTOR {room})\n (deffield"),
            1,
        );
        scenario_seed::load_scenario_with_seed(
            &declarations,
            None,
            &seed,
            &mut HypergraphStore::new(),
        )
        .expect("a room is a declaration")
    };
    let ceilings = load(":ceiling 9 :max-members 3")
        .cardinality_ceilings()
        .expect("the seed fits");
    assert_eq!(ceilings.ceiling("HyperedgeType/ECONOMIC_SECTOR"), Some(9));
    for small in [":ceiling 1 :max-members 3", ":ceiling 9 :max-members 1"] {
        let refusal = load(small)
            .cardinality_ceilings()
            .expect_err("the seed does not fit");
        assert_eq!(refusal.code, Some("E-LOAD-041"), "{small}");
    }
}
