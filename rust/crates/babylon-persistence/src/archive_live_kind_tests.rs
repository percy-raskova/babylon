//! Live subject kinds (ADR354): their identity grammars, and that the Archive stores none.

use super::{
    ArchiveAtomSubject, ArchiveCitation, ArchiveKnowledgeGrant, ArchiveLink, ArchivePageRef,
    ArchiveSubject, ArchiveSubjectKind, SemanticArchiveError,
};
use crate::archive;
use crate::archive_revision::emission::ArchiveEmissionLink;
use crate::observer_reader::ClassRelation;

const LIVE: [ArchiveSubjectKind; 3] = [
    ArchiveSubjectKind::Agency,
    ArchiveSubjectKind::Class,
    ArchiveSubjectKind::Stoppage,
];

fn live_refs() -> Vec<ArchivePageRef> {
    [
        (ArchiveSubjectKind::Agency, "77"),
        (ArchiveSubjectKind::Class, "26163-labour-aristocracy"),
        (ArchiveSubjectKind::Stoppage, "90-3"),
    ]
    .into_iter()
    .map(|(kind, id)| {
        ArchivePageRef::try_new(kind, id.to_owned())
            .unwrap_or_else(|error| panic!("{kind:?} {id} is a lawful live identity: {error}"))
    })
    .collect()
}

fn citation() -> ArchiveCitation {
    ArchiveCitation::try_new("fixture".to_owned(), "live/kind".to_owned())
        .expect("the authored fixture satisfies the constructor invariants")
}

fn refused(kind: ArchiveSubjectKind, id: &str) -> bool {
    ArchivePageRef::try_new(kind, id.to_owned()) == Err(SemanticArchiveError::InvalidIdentity)
}

#[test]
fn the_kinds_stand_in_alphabetical_order_and_three_are_live() {
    let spelled: Vec<&str> = ArchiveSubjectKind::ALL
        .iter()
        .map(|kind| kind.as_str())
        .collect();
    let mut sorted = spelled.clone();
    sorted.sort_unstable();
    assert_eq!(spelled, sorted, "the declaration order is alphabetical");
    let mut ordered = ArchiveSubjectKind::ALL;
    ordered.sort();
    assert_eq!(ordered, ArchiveSubjectKind::ALL, "ALL is the derived order");
    let live: Vec<ArchiveSubjectKind> = ArchiveSubjectKind::ALL
        .into_iter()
        .filter(|kind| !kind.retained())
        .collect();
    assert_eq!(live, LIVE);
}

#[test]
fn the_retained_kinds_keep_their_relative_order() {
    // The knowledge snapshot hashes its grants in this order, so it must not move.
    assert!(ArchiveSubjectKind::County < ArchiveSubjectKind::Organization);
    assert!(ArchiveSubjectKind::Organization < ArchiveSubjectKind::Place);
    assert!(ArchiveSubjectKind::Place < ArchiveSubjectKind::Workplace);
}

#[test]
fn an_agency_is_an_actor_identity() {
    let agency = ArchivePageRef::try_new(ArchiveSubjectKind::Agency, "77".to_owned())
        .expect("a nonzero actor identity");
    assert_eq!(agency.page_key(), "agency/77");
    for id in ["", "0", "077", "7a", "-7", "77-3", "18446744073709551616"] {
        assert!(refused(ArchiveSubjectKind::Agency, id), "{id:?}");
    }
}

#[test]
fn a_stoppage_is_the_calling_organization_and_the_called_period() {
    let stoppage = ArchivePageRef::stoppage(90, 3).expect("a lawful stoppage identity");
    assert_eq!(stoppage.kind(), ArchiveSubjectKind::Stoppage);
    assert_eq!(stoppage.id(), "90-3");
    assert_eq!(stoppage.stoppage_parts(), Some((90, 3)));
    assert_eq!(
        ArchivePageRef::stoppage(90, 0)
            .expect("a call put in the opening period")
            .stoppage_parts(),
        Some((90, 0))
    );
    assert_eq!(
        ArchivePageRef::stoppage(0, 3),
        Err(SemanticArchiveError::InvalidIdentity)
    );
    for id in ["90", "90-", "-3", "090-3", "90-03", "90-3-1", "90_3", "x-3"] {
        assert!(refused(ArchiveSubjectKind::Stoppage, id), "{id:?}");
    }
    let agency = ArchivePageRef::try_new(ArchiveSubjectKind::Agency, "77".to_owned())
        .expect("a nonzero actor identity");
    assert_eq!(agency.stoppage_parts(), None);
}

#[test]
fn a_class_is_a_county_and_one_of_the_six_class_tags() {
    for relation in ClassRelation::ALL {
        let class = ArchivePageRef::class("26163", relation).expect("a lawful class identity");
        assert_eq!(class.kind(), ArchiveSubjectKind::Class);
        assert_eq!(class.id(), format!("26163-{}", relation.tag()));
        assert_eq!(class.class_parts(), Some(("26163", relation)));
    }
    assert_eq!(
        ArchivePageRef::class("2616", ClassRelation::Lumpen),
        Err(SemanticArchiveError::InvalidIdentity)
    );
    for id in [
        "26163",
        "26163-",
        "26163-peasantry",
        "2616-lumpen",
        "261630-lumpen",
        "26163-LUMPEN",
        "26163_lumpen",
    ] {
        assert!(refused(ArchiveSubjectKind::Class, id), "{id:?}");
    }
    let county = ArchivePageRef::try_new(ArchiveSubjectKind::County, "26163".to_owned())
        .expect("a five-digit county");
    assert_eq!(county.class_parts(), None);
}

#[test]
fn the_retained_grammars_did_not_move() {
    for (kind, id) in [
        (ArchiveSubjectKind::County, "26163"),
        (ArchiveSubjectKind::Place, "2622000"),
        (ArchiveSubjectKind::Organization, "2616301"),
        (ArchiveSubjectKind::Workplace, "7"),
    ] {
        assert!(
            ArchivePageRef::try_new(kind, id.to_owned()).is_ok(),
            "{kind:?} {id}"
        );
    }
    for (kind, id) in [
        (ArchiveSubjectKind::County, "2616"),
        (ArchiveSubjectKind::County, "2616a"),
        (ArchiveSubjectKind::Place, "26163"),
        (ArchiveSubjectKind::Organization, "0"),
        (ArchiveSubjectKind::Organization, "07"),
        (ArchiveSubjectKind::Workplace, ""),
        (ArchiveSubjectKind::Workplace, "7-3"),
    ] {
        assert!(refused(kind, id), "{kind:?} {id:?}");
    }
}

#[test]
fn no_archive_subject_is_of_a_live_kind() {
    for page_ref in live_refs() {
        assert_eq!(
            ArchiveSubject::try_new(
                page_ref.kind(),
                page_ref.id().to_owned(),
                "Fixture".to_owned()
            ),
            Err(SemanticArchiveError::LiveSubjectKind),
            "{page_ref:?}"
        );
    }
}

#[test]
fn no_archive_link_points_at_a_live_kind() {
    for page_ref in live_refs() {
        assert_eq!(
            ArchiveLink::try_new(page_ref.clone(), "Fixture".to_owned()),
            Err(SemanticArchiveError::LiveSubjectKind),
            "{page_ref:?}"
        );
        assert_eq!(
            ArchiveEmissionLink::try_new(page_ref.clone(), None),
            Err(SemanticArchiveError::LiveSubjectKind),
            "{page_ref:?}"
        );
    }
}

#[test]
fn no_knowledge_grant_is_about_a_live_kind() {
    for page_ref in live_refs() {
        assert_eq!(
            ArchiveKnowledgeGrant::try_new(page_ref.clone(), "subject".to_owned(), 1, citation()),
            Err(SemanticArchiveError::LiveSubjectKind),
            "{page_ref:?}"
        );
    }
}

#[test]
fn no_atom_is_about_a_live_kind() {
    for page_ref in live_refs() {
        assert_eq!(
            ArchiveAtomSubject::from_page_ref(&page_ref),
            Err(SemanticArchiveError::LiveSubjectKind),
            "{page_ref:?}"
        );
    }
}

#[test]
fn no_stored_spelling_decodes_to_a_live_kind() {
    for kind in ArchiveSubjectKind::ALL {
        let decoded = archive::decode_subject_kind(kind.as_str());
        if kind.retained() {
            assert_eq!(decoded, Ok(kind));
        } else {
            assert_eq!(
                decoded,
                Err(SemanticArchiveError::StoredPageMismatch),
                "{kind:?}"
            );
        }
    }
}

#[test]
fn no_grant_row_is_written_for_a_live_kind() {
    for page_ref in live_refs() {
        assert_eq!(
            archive::validate_grant_subject(page_ref.kind().as_str(), page_ref.id()),
            Err(SemanticArchiveError::LiveSubjectKind),
            "{page_ref:?}"
        );
    }
    for (kind, id) in [
        ("county", "26163"),
        ("place", "2622000"),
        ("workplace", "7"),
        ("organization", "2616301"),
    ] {
        assert_eq!(
            archive::validate_grant_subject(kind, id),
            Ok(()),
            "{kind} {id}"
        );
    }
    assert_eq!(
        archive::validate_grant_subject("county", "2616"),
        Err(SemanticArchiveError::InvalidIdentity)
    );
    assert_eq!(
        archive::validate_grant_subject("faction", "7"),
        Err(SemanticArchiveError::InvalidIdentity)
    );
}
