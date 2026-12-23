//! A finite `choose` and its adjacent recognizer load as one typed pair, and
//! the forecast reads the recognizer's exact preimage (Amendment AJ, ADR248).

use babylon_bsl::probability::TICKET_DENOMINATOR;
use babylon_graph::stable_element::StableElementKey;
use babylon_tick::ContentRuleSource;

const SCENARIO: &str = include_str!("fixtures/engine_choice_recognizer.bscn");
const RULES: &str = include_str!("fixtures/engine_choice_recognizer.bsl");

fn sources() -> [ContentRuleSource<'static>; 1] {
    [ContentRuleSource {
        source_id: "rules/engine_choice_recognizer.bsl",
        source: RULES,
    }]
}

fn scenario() -> ContentRuleSource<'static> {
    ContentRuleSource {
        source_id: "scenarios/engine_choice_recognizer.bscn",
        source: SCENARIO,
    }
}

#[test]
fn the_fixture_loads_as_one_adjacent_typed_kernel_projection_pair() {
    let analysis = babylon_tick::analyze_content_set_sources(scenario(), &[], &sources())
        .expect("the fixture call `analyze_content_set_sources` succeeds for the authored inputs");
    assert_eq!(analysis.rules.len(), 2);
    assert_eq!(analysis.rules[0].rule_id, "struggle/spark-mechanic");
    assert_eq!(analysis.rules[1].rule_id, "struggle/spark-recognizer");
    assert_eq!(analysis.links.len(), 1);
    assert_eq!(analysis.links[0].sample, "struggle/spark");
}

#[test]
fn the_likelihood_is_the_exact_recognizer_preimage_not_authored_payload() {
    let likelihoods = babylon_tick::forecast_event_likelihoods(
        SCENARIO,
        None,
        &sources(),
        "struggle/spark",
        &StableElementKey::Node {
            scenario: "struggle/spark-conformance".to_owned(),
            local_name: "workers".to_owned(),
        },
        1,
    )
    .expect("the fixture call `forecast_event_likelihoods` succeeds for the authored inputs");
    assert_eq!(likelihoods.len(), 1);
    assert_eq!(likelihoods[0].event_type, "EXCESSIVE_FORCE");
    assert_eq!(likelihoods[0].favorable_outcomes, ["EXCESSIVE_FORCE"]);
    assert_eq!(likelihoods[0].numerator, TICKET_DENOMINATOR / 4);
    assert_eq!(likelihoods[0].denominator, TICKET_DENOMINATOR);
    assert!(!RULES.contains("(probability "));
}
