use std::collections::{BTreeMap, HashMap};
use std::fmt::Write;

use babylon_bsl::exemptions::EXTENSIVE_INTENSIVE_EXEMPTIONS;
use babylon_bsl::scenario::compose_declaration_preludes;
use babylon_bsl::typecheck::{TypeCode, TypeEnv};
use babylon_bsl::types::FieldKind;

use babylon_bsl::reader;
use babylon_bsl::scenario;
use babylon_bsl::scenario::LoadedScenario;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_bsl::typecheck;
use babylon_graph::memory::MemoryGraph;
use babylon_graph::substrate::GraphSubstrate;
use babylon_kernel::content_digest;
use babylon_practice_contract::{PracticeId, VerbMode, VerbStem};
use serde_json::Value;

const PRACTICE_PRELUDE: &str = include_str!("../content/declarations/organization-practice.bscn");
const PRACTICE_SCENARIO: &str =
    include_str!("../content/scenarios/organization-practice-contract.bscn");
const PRACTICE_SCHEMA: &str = include_str!("../../../../contracts/practice_budget_topology.yaml");
const VECTOR_CORPUS: &str =
    include_str!("../../../../contracts/practice_budget_topology_vectors.jsonl");

fn load_contract(prelude: &str, scenario: &str) -> LoadedScenario {
    let mut graph = MemoryGraph::new();
    scenario::load_scenario_with_prelude(prelude, scenario, &mut graph)
        .expect("practice contract loads")
}

fn ordinal(loaded: &LoadedScenario, enum_name: &str, member: &str) -> u32 {
    let enum_id = loaded.enums.resolve(enum_name).expect("declared enum");
    loaded
        .enums
        .ordinal(enum_id, member)
        .expect("declared member")
}

fn raw_hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len() * 2);
    for byte in bytes.iter().take(1_048_577) {
        write!(&mut output, "{byte:02x}").expect("writing to a String cannot fail");
    }
    output
}

#[test]
fn declaration_ordinals_match_contract() {
    let loaded = load_contract(PRACTICE_PRELUDE, PRACTICE_SCENARIO);
    assert_eq!(ordinal(&loaded, "VerbMode", "CANVASS"), 0);
    assert_eq!(ordinal(&loaded, "VerbMode", "AGITATE"), 1);
    assert_eq!(ordinal(&loaded, "ConsciousnessTendency", "LIBERAL"), 0);
    assert_eq!(ordinal(&loaded, "ConsciousnessTendency", "FASCIST"), 1);
    assert_eq!(
        ordinal(&loaded, "ConsciousnessTendency", "REVOLUTIONARY"),
        2
    );
}

#[test]
fn practice_machine_verbs_match_declared_modes() {
    let loaded = load_contract(PRACTICE_PRELUDE, PRACTICE_SCENARIO);
    let organize = babylon_practice_contract::practice_machine_verb(PracticeId::Organize)
        .expect("declared practice mapping");
    let agitate = babylon_practice_contract::practice_machine_verb(PracticeId::Agitate)
        .expect("declared practice mapping");
    let mutual_aid = babylon_practice_contract::practice_machine_verb(PracticeId::MutualAid)
        .expect("declared practice mapping");
    assert_eq!(
        (organize.stem, organize.mode),
        (VerbStem::Mobilize, Some(VerbMode::Canvass))
    );
    assert_eq!(
        (agitate.stem, agitate.mode),
        (VerbStem::Mobilize, Some(VerbMode::Agitate))
    );
    assert_eq!((mutual_aid.stem, mutual_aid.mode), (VerbStem::Aid, None));
    for (practice, expected_member) in [
        (PracticeId::Organize, Some("CANVASS")),
        (PracticeId::Agitate, Some("AGITATE")),
        (PracticeId::MutualAid, None),
    ] {
        let machine_member = babylon_practice_contract::practice_machine_verb(practice)
            .expect("declared practice mapping")
            .mode
            .map(|mode| match mode {
                VerbMode::Canvass => "CANVASS",
                VerbMode::Agitate => "AGITATE",
            });
        assert_eq!(machine_member, expected_member);
        if let Some(member) = machine_member {
            let verb_mode = loaded
                .enums
                .resolve("VerbMode")
                .expect("the fixture call `resolve` succeeds for the authored inputs");
            assert!(loaded.enums.ordinal(verb_mode, member).is_some());
        }
    }
}

#[test]
fn wire_discriminants_are_stable() {
    assert_eq!(PracticeId::Organize as u8, 1);
    assert_eq!(PracticeId::Agitate as u8, 2);
    assert_eq!(PracticeId::MutualAid as u8, 3);
    assert_eq!(VerbMode::Canvass as u8, 1);
    assert_eq!(VerbMode::Agitate as u8, 2);
}

#[test]
fn display_labels_match_contract() {
    for label in ["ORGANIZE", "AGITATE", "MUTUAL-AID"] {
        assert!(PRACTICE_SCHEMA.contains(&format!("display_label: {label}")));
    }
}

#[test]
fn prelude_identity_vector_matches_bytes_and_digest() {
    let mut identity = None;
    let mut identity_count = 0_usize;
    for line in VECTOR_CORPUS.lines().take(513) {
        let value: Value = serde_json::from_str(line).expect("valid vector JSON");
        if value["kind"] == "organization-practice-prelude" {
            identity_count += 1;
            identity = Some(value);
        }
    }
    assert_eq!(identity_count, 1);
    let identity = identity.expect("one prelude identity vector");
    assert_eq!(
        identity["data"]["raw_hex"]
            .as_str()
            .expect("the JSON fixture field is a string"),
        raw_hex(PRACTICE_PRELUDE.as_bytes())
    );
    let digest = babylon_tick::hex(&content_digest::sha256_of(PRACTICE_PRELUDE.as_bytes()));
    assert_eq!(
        digest,
        "3fe86a1f60114b56a6141ec31a61f824119cadf74be7dd1788e5a166492fdcc4"
    );
    assert_eq!(
        identity["data"]["digest_hex"]
            .as_str()
            .expect("the JSON fixture field is a string"),
        digest
    );
}

#[test]
fn prelude_is_declaration_only_and_scenario_is_the_topology_witness() {
    assert!(!PRACTICE_PRELUDE.contains("NodeType"));
    assert!(!PRACTICE_PRELUDE.contains("EdgeType"));
    assert!(!PRACTICE_SCENARIO.contains("(rule "));
    assert!(PRACTICE_SCENARIO.contains(
        "(defvocabulary EdgeType\n    (MEMBERSHIP PRESENCE COMMAND TRANSACTIONAL SOLIDARISTIC \
SOLIDARITY\n     TENANCY ADJACENCY))"
    ));

    let mut graph = MemoryGraph::new();
    let loaded =
        scenario::load_scenario_with_prelude(PRACTICE_PRELUDE, PRACTICE_SCENARIO, &mut graph)
            .expect("topology witness loads");
    let ids: HashMap<&str, _> = loaded
        .node_content_ids
        .iter()
        .map(|(id, name)| (name.as_str(), *id))
        .collect();
    let organization = ids["practice-organization"];
    let territory = ids["practice-territory"];
    let class = ids["practice-class"];
    assert_eq!(graph.edges("PRESENCE"), vec![(organization, territory)]);
    assert_eq!(graph.edges("TENANCY"), vec![(class, territory)]);
    assert_eq!(graph.edges("MEMBERSHIP"), vec![(organization, class)]);
    assert_eq!(graph.edges("SOLIDARITY"), vec![(organization, class)]);
    let strength = graph
        .edge_attribute("SOLIDARITY", organization, class, "solidarity/strength")
        .expect("solidarity strength");
    assert!(strength.is_finite() && strength > 0.0);
}

#[test]
fn action_budget_is_intensive_and_aggregation_law_is_pinned() {
    let loaded = load_contract(PRACTICE_PRELUDE, PRACTICE_SCENARIO);
    let budget = loaded
        .fields
        .get("organization/action-budget")
        .expect("action budget declaration");
    assert_eq!(budget.kind, FieldKind::Intensive);
    let env = TypeEnv {
        membership_fields: BTreeMap::new(),
        fields: loaded.fields,
        exemptions: EXTENSIVE_INTENSIVE_EXEMPTIONS,
    };
    let code = |form: &str| {
        typecheck::typecheck_aggregation(
            &reader::read(form).expect("valid aggregation form").0,
            &env,
        )
        .err()
        .and_then(|error| error.code)
    };
    assert_eq!(
        code("(sum organization/action-budget)"),
        Some(TypeCode::SumOfIntensive)
    );
    assert_eq!(
        code("(mean organization/action-budget)"),
        Some(TypeCode::UnweightedMeanOfIntensive)
    );
    for form in [
        "(min organization/action-budget)",
        "(max organization/action-budget)",
        "(count organization/action-budget)",
    ] {
        let result = typecheck::typecheck_aggregation(
            &reader::read(form).expect("valid aggregation form").0,
            &env,
        );
        assert!(result.is_ok(), "{form}: {result:?}");
    }
}

/// A rule reads a field and an enum that only the prelude declares, through
/// both one-shot entry points: the scenario itself holds neither.
#[test]
fn a_rule_runs_on_fields_that_only_the_prelude_declares() {
    let rule = r#"
(rule organization/spend-a-turn
  :role mechanic :evidence derived :material-basis "engine probe: a prelude field and a prelude enum in one rule"
  :fuel 32
  (bindings
    (binding tendency :field organization/consciousness-tendency)
    (binding budget :field organization/action-budget))
  (when (= tendency ConsciousnessTendency/REVOLUTIONARY))
  (effects (update-node self organization/action-budget (sub budget))))
"#;
    let mut graph = MemoryGraph::new();
    let mut sink = CollectingSink::default();
    let into = babylon_tick::run_once_into_with_prelude(
        PRACTICE_SCENARIO,
        PRACTICE_PRELUDE,
        rule,
        &mut graph,
        &mut sink,
    )
    .expect("the rule reads the prelude's declarations");
    assert_eq!(into.fired, 1);
    let organization = graph.nodes("ORGANIZATION")[0];
    assert!(graph
        .node_attribute(organization, "organization/action-budget")
        .is_ok_and(|budget| budget.to_bits() == 0.0_f64.to_bits()));

    let one_shot = babylon_tick::run_once_with_prelude(PRACTICE_SCENARIO, PRACTICE_PRELUDE, rule)
        .expect("the one-shot form reads them too");
    assert_eq!((one_shot.before, one_shot.after), (into.before, into.after));
    assert!(
        babylon_tick::run_once(PRACTICE_SCENARIO, rule).is_err(),
        "without the prelude nothing declares the fields"
    );
}

#[test]
fn prelude_composition_is_ordered_and_bounded() {
    let first = "(defenum A (ONE))\n";
    let second = "(defenum B (TWO))\n";
    assert_eq!(
        compose_declaration_preludes(&[first, second]).expect("the authored sections compose"),
        format!("{first}{second}")
    );
    assert_eq!(
        compose_declaration_preludes(&["\n"]).expect("the authored sections compose"),
        "\n"
    );
    assert!(compose_declaration_preludes(&["\n"; 17]).is_err());
    assert!(compose_declaration_preludes(&[&"x".repeat(262_145)]).is_err());
    let max_source = format!("{}\n", "x".repeat(262_143));
    assert_eq!(max_source.len(), 262_144);
    assert_eq!(
        compose_declaration_preludes(&[&max_source, &max_source, &max_source, &max_source])
            .expect("the authored sections compose")
            .len(),
        1_048_576
    );
    assert!(compose_declaration_preludes(&[
        &max_source,
        &max_source,
        &max_source,
        &max_source,
        "\n"
    ])
    .is_err());
    for invalid in [
        "",
        "(defenum A (ONE))",
        "(defenum A (ONE))\n\n",
        "(defenum A\r (ONE))\n",
    ] {
        assert!(
            compose_declaration_preludes(&[invalid]).is_err(),
            "{invalid:?}"
        );
    }
}

#[test]
fn mismatch_mutations_do_not_satisfy_the_registry_contract() {
    let reordered = PRACTICE_PRELUDE.replace(
        "(defenum VerbMode (CANVASS AGITATE))",
        "(defenum VerbMode (AGITATE CANVASS))",
    );
    let loaded = load_contract(&reordered, PRACTICE_SCENARIO);
    assert_ne!(ordinal(&loaded, "VerbMode", "CANVASS"), 0);

    let pseudo_mode = PRACTICE_PRELUDE.replace(
        "(defenum VerbMode (CANVASS AGITATE))",
        "(defenum VerbMode (CANVASS AGITATE MUTUAL_AID))",
    );
    let loaded = load_contract(&pseudo_mode, PRACTICE_SCENARIO);
    let verb_mode = loaded
        .enums
        .resolve("VerbMode")
        .expect("the fixture call `resolve` succeeds for the authored inputs");
    assert_ne!(loaded.enums.member_count(verb_mode), 2);

    let duplicate = format!(
        "{PRACTICE_PRELUDE}(deffield organization/consciousness-tendency enum ConsciousnessTendency)\n"
    );
    let mut graph = MemoryGraph::new();
    assert!(
        scenario::load_scenario_with_prelude(&duplicate, PRACTICE_SCENARIO, &mut graph).is_err()
    );

    let extensive = PRACTICE_PRELUDE.replace(
        "(deffield organization/action-budget int intensive)",
        "(deffield organization/action-budget int extensive)",
    );
    let mut graph = MemoryGraph::new();
    assert!(
        scenario::load_scenario_with_prelude(&extensive, PRACTICE_SCENARIO, &mut graph).is_err()
    );

    assert_ne!(
        content_digest::sha256_of(reordered.as_bytes()),
        content_digest::sha256_of(PRACTICE_PRELUDE.as_bytes())
    );
    assert!(!PRACTICE_SCHEMA
        .replace("display_label: MUTUAL-AID", "display_label: MUTUAL_AID")
        .contains("display_label: MUTUAL-AID"));
}
