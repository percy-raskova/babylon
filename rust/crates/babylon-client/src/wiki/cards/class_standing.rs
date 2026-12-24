//! Class standing: how many households of the county stand in this class, and what the class
//! reading stores of them.
//!
//! One card over the class hypergraph of the county (ADR342, ADR354), which the page's request
//! carries from the client's one reading of it. The card reads nothing itself. Nothing grants
//! the organization a class reading yet, so in the known-only view the card is missing and
//! looks at no graph. In the full view each amount is the exact amount the reading stored; a
//! zero the reading stored stays a zero.
//!
//! One thing the reading stores is a caveat on its other rows, and the card says it in plain words only where it changes
//! how to read them. A county that was banded this period is the usual case and is not stated; a county that could not
//! be banded is, because its count of lumpen is then a gap and not a zero.

use crate::human_numbers;
use crate::tooltip;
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

/// What the reading says of a county it could not band this period.
const NOT_BANDED: &str = "Only household groups in the bottom half of a county can be read as lumpen. This period the county's household groups could not be sorted into those bands, so the reading counts no lumpen here. That is a gap in the reading, not a finding that there are none.";

/// One pure composition of the class reading the request carries; the card reads nothing.
/// The known-only view looks at no graph, whatever the request carries.
fn render(request: &CardRequest) -> CardOutcome {
    if let Some(missing) = access::class_not_granted(request) {
        return missing;
    }
    let Some((_, relation)) = request.subject.class_parts() else {
        return CardOutcome::Refused("The page's subject is not a class identity.".to_owned());
    };
    match access::class_graph(request) {
        Ok(graph) => CardOutcome::Rows(compose(relation, graph)),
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

/// A caveat on the rows above it, as one line.
fn caveat(text: &str) -> Vec<DossierSegment> {
    vec![DossierSegment {
        text: text.to_owned(),
        tone: DossierTone::BoneDim,
    }]
}

/// The node of `relation`: the reading holds the six relations in declaration order.
fn node(relation: ClassRelation, graph: &CountyClassGraph) -> Option<&ClassNode> {
    graph
        .classes
        .iter()
        .find(|class| class.relation == relation)
}

/// Pure composition: the household groups first, then each amount the reading stores, in the
/// reading's own order, then the caveat where the county was not banded.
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
                "{} of the {} in the county's class relations",
                human_numbers::grouped(class.households.into()),
                tooltip::counted(
                    graph.households.into(),
                    "household group",
                    "household groups"
                )
            ),
        ),
        row("Persons", human_numbers::grouped(class.persons.into())),
        row(
            "Hours on the clock",
            human_numbers::grouped(class.hours.into()),
        ),
        row("Income", human_numbers::money(class.income_micros.into())),
        row(
            "Hours their pay commands over the world",
            human_numbers::micro_hours(class.hours_commanded_micros.into()),
        ),
    ];
    // Only the lumpen carry the banding. A place the rule of thirds could not band reads no
    // lumpen, and says so instead of reading as zero.
    if class.banded == Some(false) {
        rows.push(caveat(NOT_BANDED));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::mapping::fixture;
    use crate::wiki::card::ClassReading;
    use crate::wiki::cards::fixtures;
    use babylon_persistence::observer_reader::ObserverVisibility;

    /// The full-view request of the page, carrying `graph` as the client read it.
    fn full_request(graph: CountyClassGraph) -> CardRequest {
        CardRequest {
            visibility: ObserverVisibility::FullObserver,
            class_reading: ClassReading::Graph(Box::new(graph)),
            ..fixtures::class_request()
        }
    }

    #[test]
    fn the_known_view_is_missing_because_nothing_grants_it_whatever_the_request_carries() {
        // A request never carries a graph in the known-only view. Were one to reach it, the
        // card still shows none of it.
        for class_reading in [
            ClassReading::NotAsked,
            ClassReading::Graph(Box::new(fixture::wayne_graph())),
        ] {
            let request = CardRequest {
                class_reading,
                ..fixtures::class_request()
            };
            let CardOutcome::Missing(why) = render(&request) else {
                panic!("the known-only view is missing, not refused");
            };
            assert!(why.contains("Nothing grants"), "{why}");
            assert!(why.contains("full view"), "{why}");
            assert!(
                !why.bytes().any(|byte| byte.is_ascii_digit()),
                "no figure of the class shows in play: {why}"
            );
        }
    }

    #[test]
    fn the_full_view_shows_the_exact_amounts_the_reading_stored() {
        let mut graph = fixture::wayne_graph();
        graph.classes[1].income_micros = 9_876_543_210_000;
        graph.classes[1].hours = 480_000;
        graph.classes[1].hours_commanded_micros = 239_921_875;
        let CardOutcome::Rows(rows) = render(&full_request(graph)) else {
            panic!("the full view composes rows");
        };
        assert_eq!(
            fixtures::lines(&rows),
            vec![
                "Household groups | 150,000 of the 700,000 household groups in the county's class relations",
                "Persons | 300,000",
                "Hours on the clock | 480,000",
                "Income | $9.9 million",
                "Hours their pay commands over the world | 239.921875",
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

    // ---- The play check of 2026-12-16, third run: fault 18 ----

    #[test]
    fn a_caveat_that_is_zero_is_left_out_and_a_banded_county_says_nothing_of_bands() {
        let mut graph = fixture::wayne_graph();
        graph.classes[3].banded = Some(true);
        let lines = fixtures::lines(&compose(ClassRelation::Lumpen, &graph));
        assert_eq!(
            lines[0],
            "Household groups | 10,000 of the 700,000 household groups in the county's class relations"
        );
        assert_eq!(lines.len(), 5, "{lines:?}");
        for jargon in ["Banded", "bands"] {
            assert!(
                !lines.iter().any(|line| line.contains(jargon)),
                "{jargon}: {lines:?}"
            );
        }
    }

    #[test]
    fn a_county_that_could_not_be_banded_says_what_that_means_for_the_count() {
        let mut graph = fixture::wayne_graph();
        graph.classes[3].banded = Some(false);
        let shown = fixtures::text(&compose(ClassRelation::Lumpen, &graph));
        assert!(!shown.contains("Banded this period"), "{shown}");
        assert!(
            shown.contains("could not be sorted into those bands"),
            "{shown}"
        );
        assert!(
            shown.contains("not a finding that there are none"),
            "{shown}"
        );
    }

    #[test]
    fn one_household_group_in_the_county_is_singular() {
        let mut graph = fixture::wayne_graph();
        graph.households = 1;
        graph.classes[1].households = 1;
        let lines = fixtures::lines(&compose(ClassRelation::LabourAristocracy, &graph));
        assert_eq!(
            lines[0],
            "Household groups | 1 of the 1 household group in the county's class relations"
        );
    }

    #[test]
    fn a_refused_or_missing_reading_is_named_and_never_becomes_content() {
        for (class_reading, expected) in [
            (
                ClassReading::Refused("the committed observer refused this read".to_owned()),
                CardOutcome::Refused("the committed observer refused this read".to_owned()),
            ),
            (
                ClassReading::Missing("no period stores one".to_owned()),
                CardOutcome::Missing("no period stores one".to_owned()),
            ),
        ] {
            let request = CardRequest {
                class_reading,
                ..full_request(fixture::wayne_graph())
            };
            assert_eq!(render(&request), expected);
        }
        // A full-view request that carries no reading shows nothing of a class.
        let unasked = CardRequest {
            class_reading: ClassReading::NotAsked,
            ..full_request(fixture::wayne_graph())
        };
        assert!(matches!(render(&unasked), CardOutcome::Refused(_)));
    }
}
