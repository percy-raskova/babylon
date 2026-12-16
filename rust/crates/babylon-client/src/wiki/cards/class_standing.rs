//! Class standing: how many households of the county stand in this class, and what the class
//! reading stores of them.
//!
//! One card over `county_class_graph_for_frame`, the full observer's read of the class
//! hypergraph (ADR342, ADR354). Nothing grants the organization a class reading yet, so in the
//! known-only view the card is missing and reads nothing. In the full view each row is the
//! exact amount the reading stored; a zero the reading stored stays a zero.

use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};
use babylon_persistence::observer_reader::{ClassNode, ClassRelation, CountyClassGraph};
use babylon_persistence::ArchiveSubjectKind;

use super::access;

/// The one decision question this card answers.
const QUESTION: &str = "How many household groups stand in this class here?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("class-standing");

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Class],
    question: QUESTION,
    render,
};

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    outcome(request, access::class_graph_read)
}

/// The card's outcome with the read as a value, so a test answers without a database. The
/// known-only view never calls `read`.
fn outcome(
    request: &CardRequest,
    read: impl FnOnce(&CardRequest) -> Result<CountyClassGraph, CardOutcome>,
) -> CardOutcome {
    if let Some(missing) = access::class_not_granted(request) {
        return missing;
    }
    let Some((_, relation)) = request.subject.class_parts() else {
        return CardOutcome::Refused("The page's subject is not a class identity.".to_owned());
    };
    match read(request) {
        Ok(graph) => CardOutcome::Rows(compose(relation, &graph)),
        Err(outcome) => outcome,
    }
}

fn row(label: &str, value: String) -> Vec<DossierSegment> {
    vec![
        DossierSegment {
            text: label.to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: " | ".to_owned(),
            tone: DossierTone::Gold,
        },
        DossierSegment {
            text: value,
            tone: DossierTone::Bone,
        },
    ]
}

/// The node of `relation`: the reading holds the six relations in declaration order.
fn node(relation: ClassRelation, graph: &CountyClassGraph) -> Option<&ClassNode> {
    graph
        .classes
        .iter()
        .find(|class| class.relation == relation)
}

/// Pure composition: the households first, then each amount the reading stores, in the
/// reading's own order.
#[must_use]
pub(crate) fn compose(
    relation: ClassRelation,
    graph: &CountyClassGraph,
) -> Vec<Vec<DossierSegment>> {
    let Some(class) = node(relation, graph) else {
        return vec![vec![DossierSegment {
            text: "The class reading holds no node of this relation.".to_owned(),
            tone: DossierTone::Crimson,
        }]];
    };
    let mut rows = vec![
        row(
            // The reader counts the household nodes of the graph, each a household group.
            "Household groups",
            format!(
                "{} of the {} household groups in the county's class relations",
                human_numbers::grouped(class.households.into()),
                human_numbers::grouped(graph.households.into())
            ),
        ),
        row("Persons", human_numbers::grouped(class.persons.into())),
        row(
            "Hours on the clock",
            human_numbers::grouped(class.hours.into()),
        ),
        row(
            "Income",
            human_numbers::currency_to_cent(class.income_micros.into()),
        ),
        row(
            "Hours brought back through wages",
            human_numbers::micro_hours(class.hours_commanded_micros.into()),
        ),
        row(
            "Hours of unknown kind",
            human_numbers::micro_hours(class.hours_unknown_micros.into()),
        ),
        row(
            "Units never measured",
            human_numbers::micro_hours(class.units_unmeasured_micros.into()),
        ),
    ];
    if let Some(banded) = class.banded {
        rows.push(row(
            "Banded this period",
            if banded { "yes" } else { "no" }.to_owned(),
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::mapping::fixture;
    use crate::wiki::cards::fixtures;
    use babylon_persistence::observer_reader::ObserverVisibility;

    fn full_request() -> CardRequest {
        CardRequest {
            visibility: ObserverVisibility::FullObserver,
            ..fixtures::class_request()
        }
    }

    #[test]
    fn the_known_view_is_missing_because_nothing_grants_it_and_reads_nothing() {
        let request = fixtures::class_request();
        let missing = outcome(&request, |_| {
            panic!("the known-only view must not read the class hypergraph")
        });
        assert_eq!(missing, render(&request));
        let CardOutcome::Missing(why) = missing else {
            panic!("the known-only view is missing, not refused");
        };
        assert!(why.contains("Nothing grants"), "{why}");
        assert!(why.contains("full view"), "{why}");
        assert!(
            !why.bytes().any(|byte| byte.is_ascii_digit()),
            "no figure of the class shows in play: {why}"
        );
    }

    #[test]
    fn the_full_view_shows_the_exact_amounts_the_reading_stored() {
        let mut graph = fixture::wayne_graph();
        graph.classes[1].income_micros = 9_876_543_210_000;
        graph.classes[1].hours = 480_000;
        graph.classes[1].hours_commanded_micros = 239_921_875;
        let CardOutcome::Rows(rows) = outcome(&full_request(), |_| Ok(graph)) else {
            panic!("the full view composes rows");
        };
        assert_eq!(
            fixtures::lines(&rows),
            vec![
                "Household groups | 150,000 of the 700,000 household groups in the county's class relations",
                "Persons | 300,000",
                "Hours on the clock | 480,000",
                "Income | $9,876,543.21",
                "Hours brought back through wages | 239.921875",
                "Hours of unknown kind | 0",
                "Units never measured | 0",
            ]
        );
    }

    #[test]
    fn the_question_names_what_the_reader_counts() {
        assert!(
            !QUESTION
                .replace("household group", "")
                .contains("household"),
            "the reader counts household groups: {QUESTION}"
        );
    }

    #[test]
    fn the_lumpen_page_says_whether_the_place_was_banded() {
        let mut graph = fixture::wayne_graph();
        graph.classes[3].banded = Some(true);
        let rows = compose(ClassRelation::Lumpen, &graph);
        assert_eq!(
            fixtures::lines(&rows).last().map(String::as_str),
            Some("Banded this period | yes")
        );
    }

    #[test]
    fn a_refused_read_is_named_and_never_becomes_content() {
        let refused = CardOutcome::Refused("the committed observer refused this read".to_owned());
        assert_eq!(outcome(&full_request(), |_| Err(refused.clone())), refused);
    }
}
