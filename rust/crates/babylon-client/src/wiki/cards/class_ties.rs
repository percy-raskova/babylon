//! Class ties: the workforce groups and the owners that share households with this class.
//!
//! One card over `county_class_graph_for_frame`, the full observer's read of the class
//! hypergraph (ADR342, ADR354). Nothing grants the organization a class reading yet, so in the
//! known-only view the card is missing and reads nothing. In the full view a row counts the
//! households the class shares with one group or one owner, as the Classes workspace draws
//! them, and apportions no person, hour or money amount between them. The reader counts the
//! household nodes of the graph, each a household group (ADR342), so a row names them so. The
//! card lists every tie; a tooltip of the Classes workspace lists the strongest and sends the
//! reader here for the rest.

use crate::classes::mapping::{self, ClassScene, EdgeKind};
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};
use babylon_persistence::observer_reader::{ClassRelation, CountyClassGraph};
use babylon_persistence::ArchiveSubjectKind;

use super::access;

/// The one decision question this card answers.
const QUESTION: &str = "Which workforce groups and owners share household groups with this class?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("class-ties");

/// The honest line when the class shares no household with a group or an owner.
const NO_TIE: &str =
    "The class reading links this class to no workforce group and to no owner this period.";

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
        Ok(graph) => compose(relation, &graph),
        Err(outcome) => outcome,
    }
}

/// Pure composition: one row for each hyperedge of the scene that joins the class, in the
/// scene's order: the workforce groups, then the owners.
#[must_use]
pub(crate) fn compose(relation: ClassRelation, graph: &CountyClassGraph) -> CardOutcome {
    let scene = ClassScene::of(graph);
    let class = mapping::class_id(relation);
    let rows: Vec<Vec<DossierSegment>> = scene
        .edges
        .iter()
        .filter_map(|edge| {
            let (anchor, classes) = edge.spokes.split_first()?;
            let shared = classes.iter().find(|spoke| spoke.node == class)?;
            let name = scene
                .nodes
                .iter()
                .find(|node| node.id == anchor.node)
                .map_or(anchor.node.as_str(), |node| node.name.as_str());
            Some(vec![
                DossierSegment {
                    text: match edge.kind {
                        EdgeKind::Workforce => "Works in".to_owned(),
                        EdgeKind::Ownership => "Holds a claim on".to_owned(),
                    },
                    tone: DossierTone::BoneDim,
                },
                DossierSegment {
                    text: " | ".to_owned(),
                    tone: DossierTone::Gold,
                },
                DossierSegment {
                    text: access::exact_font(name),
                    tone: DossierTone::Bone,
                },
                DossierSegment {
                    text: format!(
                        " | {} household groups shared",
                        human_numbers::grouped(shared.households.into())
                    ),
                    tone: DossierTone::BoneDim,
                },
            ])
        })
        .collect();
    if rows.is_empty() {
        return CardOutcome::Missing(NO_TIE.to_owned());
    }
    CardOutcome::Rows(rows)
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
        assert!(!why.contains("forge-motor"), "{why}");
    }

    #[test]
    fn the_full_view_counts_the_households_shared_with_each_group_and_owner() {
        let CardOutcome::Rows(rows) = outcome(&full_request(), |_| Ok(fixture::wayne_graph()))
        else {
            panic!("the full view composes rows");
        };
        assert_eq!(
            fixtures::lines(&rows),
            vec![
                "Works in | Manufacturing | in county | 25,000 household groups shared",
                "Holds a claim on | forge-motor | 500 household groups shared",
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
    fn a_class_no_group_or_owner_shares_households_with_is_missing() {
        assert_eq!(
            compose(ClassRelation::PublicRevenue, &fixture::wayne_graph()),
            CardOutcome::Missing(NO_TIE.to_owned())
        );
    }
}
