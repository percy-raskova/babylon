//! `economics/rate-of-profit` on the national class declarations (ADR396): the rate, the composition, the
//! exploitation of labour and the jobs machines took, worked out by the rule from the sums on a capital body.
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_graph::substrate::GraphSubstrate;
use std::fmt::Write as _;

const DECLARATIONS: &str =
    include_str!("../../../../content/scenarios/national/structure-companies-class.bscn");
const RULES: &str = include_str!("../../../../content/scenarios/national/class-theory.bsl");

/// Every field the rule reads.
const READ: [&str; 13] = [
    "hours-worked",
    "hours-paid",
    "hours-advanced",
    "hours-attended",
    "hours-replaced",
    "people",
    "periods-read",
    "profit-rate",
    "composition",
    "exploitation",
    "jobs-replaced",
    "profit-rate-first",
    "composition-first",
];

/// One capital body after the rule ran once on it.
struct Body {
    graph: HypergraphStore,
}

impl Body {
    /// The rule on a body holding `amounts`, every other field zero.
    fn after(amounts: &[(&str, i64)]) -> Self {
        let mut source = DECLARATIONS
            .strip_suffix(")\n")
            .expect("the declarations are one form")
            .to_owned();
        source.push_str(
            "\n(node capital-body-world NodeType/CAPITAL_BODY (capital-body/scope CapitalScope/WORLD) \
             (capital-body/county-fips 0) (capital-body/exploitation-first 0)",
        );
        for field in READ {
            let value = amounts
                .iter()
                .find(|(name, _)| *name == field)
                .map_or(0, |(_, value)| *value);
            write!(source, " (capital-body/{field} {value})")
                .expect("writing to a string cannot fail");
        }
        source.push_str("))");
        let mut graph = HypergraphStore::new();
        let mut sink = CollectingSink::default();
        let report = babylon_tick::run_once_into(&source, RULES, &mut graph, &mut sink)
            .expect("the rule runs on the body");
        assert!(report
            .per_rule_fired
            .iter()
            .any(|(rule, fired)| rule == "economics/rate-of-profit" && *fired == 1));
        Self { graph }
    }

    fn field(&self, name: &str) -> f64 {
        let body = self.graph.nodes("CAPITAL_BODY")[0];
        self.graph
            .node_attribute(body, &format!("capital-body/{name}"))
            .expect("the rule wrote the field")
    }

    fn reads(&self, expected: &[(&str, f64)]) {
        for (name, value) in expected {
            let read = self.field(name);
            assert!((read - value).abs() < 1e-12, "{name}: {read} for {value}");
        }
    }
}

#[test]
fn the_rate_is_the_surplus_over_the_capital_advanced() {
    // 1,000 hours worked, 600 back through wages, 1,000 held as machines and stock.
    let body = Body::after(&[
        ("hours-worked", 1_000),
        ("hours-paid", 600),
        ("hours-advanced", 1_000),
        ("hours-attended", 1_600),
        ("hours-replaced", 320),
        ("people", 10),
    ]);
    body.reads(&[
        ("surplus-hours", 400.0),
        ("profit-rate", 0.25),
        ("composition", 1_000.0 / 600.0),
        ("exploitation", 400.0 / 600.0),
        // A job is 160 hours on the clock, so 320 hours taken over are two jobs.
        ("jobs-replaced", 2.0),
        ("profit-rate-first", 0.25),
        ("composition-first", 1_000.0 / 600.0),
        ("exploitation-first", 400.0 / 600.0),
        ("periods-read", 1.0),
    ]);
    // The law's own form: r = (s / v) / (K / v + 1).
    let law = body.field("exploitation") / (body.field("composition") + 1.0);
    assert!((body.field("profit-rate") - law).abs() < 1e-12);
}

#[test]
fn more_machines_at_the_same_exploitation_press_the_rate_down() {
    let work = |advanced| {
        Body::after(&[
            ("hours-worked", 1_000),
            ("hours-paid", 500),
            ("hours-advanced", advanced),
        ])
        .field("profit-rate")
    };
    assert!(work(2_000) < work(1_000));
}

#[test]
fn wages_that_bring_back_more_than_was_worked_read_below_zero() {
    // The country of a labour aristocracy: its profits are hours worked elsewhere.
    let body = Body::after(&[
        ("hours-worked", 600),
        ("hours-paid", 1_000),
        ("hours-advanced", 1_000),
    ]);
    body.reads(&[
        ("surplus-hours", -400.0),
        ("profit-rate", -0.2),
        ("exploitation", -0.4),
    ]);
}

#[test]
fn a_later_period_keeps_the_last_reading_and_the_first() {
    let body = Body::after(&[
        ("hours-worked", 1_000),
        ("hours-paid", 600),
        ("hours-advanced", 1_000),
        ("periods-read", 3),
        ("profit-rate", 2),
        ("composition", 5),
        ("exploitation", 7),
        ("jobs-replaced", 9),
        ("profit-rate-first", 11),
        ("composition-first", 13),
    ]);
    body.reads(&[
        ("profit-rate", 0.25),
        ("profit-rate-before", 2.0),
        ("composition-before", 5.0),
        ("exploitation-before", 7.0),
        ("jobs-replaced-before", 9.0),
        ("profit-rate-first", 11.0),
        ("composition-first", 13.0),
        ("periods-read", 4.0),
    ]);
}

#[test]
fn a_body_with_no_capital_and_no_wages_reads_zero() {
    Body::after(&[("profit-rate", 2), ("composition", 5)]).reads(&[
        ("profit-rate", 0.0),
        ("composition", 0.0),
        ("exploitation", 0.0),
        ("jobs-replaced", 0.0),
    ]);
}
