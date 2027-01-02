//! Agency record: what this agency has done to the organization, as the organization knows it.
//!
//! One card over the organizer view the client holds, which the page carries in its request
//! (ADR354). It shows the same record in both views: the methods the agency has used on the
//! organization, its visits on record and the detentions of the organization's members. It
//! reads nothing of the agency's own file, so no case, no member the file knows and no method
//! the agency holds and has not used appears here.

use crate::ui::dossier_compose::{DossierSegment, DossierTone, Named};
use crate::wiki::card::{
    AgencyFacts, CardKindId, CardOutcome, CardRequest, CardSpec, OrganizerKnowledge,
};
use babylon_persistence::ArchiveSubjectKind;

use super::access;

/// The one decision question this card answers.
const QUESTION: &str = "What has this agency done to us?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("agency-record");

/// The honest line when the organization's view records no visit of the agency.
const NOT_MET: &str =
    "The organization's view of this period records no visit of this agency, so it knows nothing of it.";

/// The honest line when the agency has used no method on the organization.
const NO_METHOD: &str = "It has used none of its methods on us that we know of.";

/// The honest line when no member is or was held.
const NO_DETENTION: &str = "It holds none of our members, and the record keeps no detention.";

/// The honest line when the campaign keeps no organization book.
const NO_BOOK: &str =
    "This campaign keeps no organization book, so the view carries no detention of a member.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Agency],
    question: QUESTION,
    render,
};

/// One read of the request's own snapshot and one pure composition.
fn render(request: &CardRequest) -> CardOutcome {
    match &request.known {
        OrganizerKnowledge::Agency(facts) => CardOutcome::Rows(compose(facts)),
        other => access::known_gap(other, request.tick, NOT_MET),
    }
}

fn heading(text: &str) -> Vec<DossierSegment> {
    vec![DossierSegment {
        text: text.to_owned(),
        tone: DossierTone::Gold,
    }]
}

fn plain(text: impl Into<String>, tone: DossierTone) -> Vec<DossierSegment> {
    vec![DossierSegment {
        text: text.into(),
        tone,
    }]
}

/// Pure composition: the methods in the State tree's order, the visits oldest first, then the
/// detentions in member order, each under its heading.
#[must_use]
pub(crate) fn compose(facts: &AgencyFacts) -> Vec<Vec<DossierSegment>> {
    let mut rows = vec![heading("Methods used on us")];
    if facts.methods.is_empty() {
        rows.push(plain(NO_METHOD, DossierTone::BoneDim));
    }
    for method in &facts.methods {
        rows.push(vec![
            DossierSegment {
                text: method.name.clone(),
                tone: DossierTone::Bone,
            },
            DossierSegment {
                text: format!(" | since period {}", method.first_period),
                tone: DossierTone::BoneDim,
            },
        ]);
    }
    rows.push(heading("Visits on record"));
    for visit in &facts.visits {
        rows.push(vec![
            DossierSegment {
                text: format!("Period {}", visit.period),
                tone: DossierTone::Bone,
            },
            access::segment(" | ".to_owned(), DossierTone::BoneDim),
            // A visit on the organization's record is at its own workplace.
            access::name(visit.place.clone(), Named::OurWorkplace),
        ]);
    }
    rows.push(heading("Members detained"));
    match &facts.detentions {
        None => rows.push(plain(NO_BOOK, DossierTone::BoneDim)),
        Some(detentions) if detentions.is_empty() => {
            rows.push(plain(NO_DETENTION, DossierTone::BoneDim));
        }
        Some(detentions) => {
            rows.extend(
                detentions
                    .iter()
                    .map(|taken| plain(access::exact_font(taken), DossierTone::Bone)),
            );
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiki::card::{AgencyVisit, MethodUse};
    use crate::wiki::cards::fixtures;
    use babylon_persistence::observer_reader::ObserverVisibility;

    #[test]
    fn the_record_lists_methods_visits_and_detentions_in_order() {
        let facts = AgencyFacts {
            methods: vec![
                MethodUse {
                    name: "Observe public activity".into(),
                    first_period: 2,
                },
                MethodUse {
                    name: "Detain known organizers".into(),
                    first_period: 5,
                },
            ],
            visits: vec![
                AgencyVisit {
                    period: 2,
                    place: "Fixture workplace".into(),
                },
                AgencyVisit {
                    period: 4,
                    place: "Fixture workplace".into(),
                },
            ],
            detentions: Some(vec![
                "Dale Brook · taken in period 5 · held for 2 more periods, counting this one · free again in period 7".into(),
            ]),
        };
        assert_eq!(
            fixtures::lines(&compose(&facts)),
            vec![
                "Methods used on us",
                "Observe public activity | since period 2",
                "Detain known organizers | since period 5",
                "Visits on record",
                "Period 2 | Fixture workplace",
                "Period 4 | Fixture workplace",
                "Members detained",
                "Dale Brook | taken in period 5 | held for 2 more periods, counting this one | free again in period 7",
            ]
        );
    }

    #[test]
    fn an_agency_that_used_no_method_and_holds_no_one_says_so_and_shows_no_zero() {
        let facts = AgencyFacts {
            methods: Vec::new(),
            visits: vec![AgencyVisit {
                period: 2,
                place: "Fixture workplace".into(),
            }],
            detentions: Some(Vec::new()),
        };
        let shown = fixtures::lines(&compose(&facts));
        assert!(shown.contains(&NO_METHOD.to_owned()), "{shown:?}");
        assert!(shown.contains(&NO_DETENTION.to_owned()), "{shown:?}");
        let without_book = AgencyFacts {
            detentions: None,
            ..facts
        };
        assert!(fixtures::lines(&compose(&without_book)).contains(&NO_BOOK.to_owned()));
    }

    #[test]
    fn the_card_shows_the_same_record_in_both_views() {
        let known = fixtures::agency_request(fixtures::known_agency());
        let full = CardRequest {
            visibility: ObserverVisibility::FullObserver,
            ..known.clone()
        };
        let CardOutcome::Rows(rows) = render(&known) else {
            panic!("the known view composes rows");
        };
        assert_eq!(render(&full), CardOutcome::Rows(rows));
    }

    #[test]
    fn an_agency_the_organization_has_not_met_is_missing_and_shows_nothing_of_it() {
        let request = fixtures::agency_request(OrganizerKnowledge::SubjectNotHeld);
        assert_eq!(render(&request), CardOutcome::Missing(NOT_MET.to_owned()));
        let no_view = fixtures::agency_request(OrganizerKnowledge::NoView);
        let CardOutcome::Missing(why) = render(&no_view) else {
            panic!("no view is a missing read");
        };
        assert!(
            why.contains("holds no organizer view of committed period 3"),
            "{why}"
        );
    }

    #[test]
    fn the_card_serves_the_agency_page_only() {
        assert_eq!(SPEC.page_kinds, &[ArchiveSubjectKind::Agency]);
        assert_eq!(SPEC.kind, KIND);
    }
}
