//! Organization report: what the retained Archive discloses about this
//! organization at the committed period.
//!
//! One card over `dossier_as_of`: the read must be the exact committed
//! observation the page shows, and the rows keep the retained signal order.
//! Each row carries only the signal's own label, value, and citation. A
//! report still processing, an observation the Archive cannot answer, and a
//! report with no disclosed signals each say so; the card never invents a
//! value, a default, or a zero.

use babylon_persistence::archive_revision::{
    ArchiveDossierBounds, ArchiveDossierRead, ArchiveDossierState, ArchiveReadScope,
};
use babylon_persistence::{ArchiveSignal, ArchiveSubjectKind, SemanticArchiveReader};

use crate::dossier;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str =
    "What does the retained Archive report disclose about this organization at the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("organization-report");

/// The honest line while the Archive still owes this report its completion.
const PENDING: &str =
    "The Archive has not finished processing this organization's report for the committed period.";

/// The lead-in for an observation the retained Archive cannot answer.
const UNAVAILABLE_LEAD: &str = "The retained Archive cannot answer this observation.";

/// The honest line when the retained report discloses no signals.
const NO_SIGNALS: &str =
    "The retained Archive report discloses no signals for this organization at the committed period.";

/// The honest line when the read is not the committed observation.
const READ_CHANGED: &str = "The Archive read did not match the committed observation.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Organization],
    question: QUESTION,
    render,
};

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let scope = match committed_scope(request) {
        Ok(scope) => scope,
        Err(error) => return CardOutcome::Refused(error),
    };
    let reader = match SemanticArchiveReader::from_env() {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    let read =
        match reader.dossier_as_of(&scope, &request.subject, &ArchiveDossierBounds::default()) {
            Ok(read) => read,
            Err(error) => return CardOutcome::Refused(error.to_string()),
        };
    checked(&read, &scope, request)
}

/// The article has already read this dossier. Its card must cite the very same revision.
pub(crate) fn from_page(request: &CardRequest, read: &ArchiveDossierRead) -> CardOutcome {
    match committed_scope(request) {
        Ok(scope) => checked(read, &scope, request),
        Err(error) => CardOutcome::Refused(error),
    }
}

fn checked(
    read: &ArchiveDossierRead,
    scope: &ArchiveReadScope,
    request: &CardRequest,
) -> CardOutcome {
    if !read_identity_matches(read, scope, request) {
        return CardOutcome::Refused(READ_CHANGED.to_owned());
    }
    compose(&read.state)
}

/// The exact committed Archive scope for one request, built exactly as the
/// page builds it.
fn committed_scope(request: &CardRequest) -> Result<ArchiveReadScope, String> {
    let hash_hex = request.tick_hash.map(crate::dossier::hex_bytes);
    dossier::observation_scope(request.campaign, request.tick, hash_hex.as_deref())
}

/// The read must answer the scope that was asked for, for the requested
/// subject; anything else is a named refusal, never content.
#[must_use]
fn read_identity_matches(
    read: &ArchiveDossierRead,
    scope: &ArchiveReadScope,
    request: &CardRequest,
) -> bool {
    read.scope == *scope
        && read.subject == request.subject
        && read.scope.campaign_id() == request.campaign
        && read.scope.tick() == request.tick
        && read.scope.tick_content_hash() == request.tick_hash
}

/// Pure composition: the retained report state and nothing else.
#[must_use]
pub(crate) fn compose(state: &ArchiveDossierState) -> CardOutcome {
    match state {
        ArchiveDossierState::Ready { page, .. } => {
            if page.signals.is_empty() {
                return CardOutcome::Missing(NO_SIGNALS.to_owned());
            }
            CardOutcome::Rows(page.signals.iter().map(signal_row).collect())
        }
        ArchiveDossierState::Pending { reason, .. } => {
            CardOutcome::Missing(format!("{PENDING} {}", dossier::pending_label(*reason)))
        }
        ArchiveDossierState::Unavailable(reason) => CardOutcome::Missing(format!(
            "{UNAVAILABLE_LEAD} {}",
            dossier::unavailable_label(*reason)
        )),
    }
}

/// One retained signal, in the report's own order: its label, its value, and
/// its own citation; nothing else.
#[must_use]
fn signal_row(signal: &ArchiveSignal) -> Vec<DossierSegment> {
    vec![
        DossierSegment {
            text: signal.label().to_owned(),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: " | ".to_owned(),
            tone: DossierTone::Gold,
        },
        DossierSegment {
            text: signal.value().to_owned(),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: format!(
                " | Source: {}; {}",
                signal.citation().source_id(),
                signal.citation().locator()
            ),
            tone: DossierTone::Dim,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_persistence::archive_revision::{
        ArchiveChangePage, ArchiveDossierPage, ArchiveDossierPending, ArchiveDossierUnavailable,
    };
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::{ArchiveCitation, ArchivePageRef};
    use uuid::Uuid;

    fn campaign_id() -> CampaignId {
        CampaignId::from_uuid(Uuid::nil())
    }

    fn citation(locator: &str) -> ArchiveCitation {
        ArchiveCitation::try_new("retained-org-report".to_owned(), locator.to_owned())
            .expect("the authored fixture satisfies the constructor invariants")
    }

    fn page() -> ArchiveDossierPage {
        ArchiveDossierPage {
            revision_id: [1; 32],
            effective_tick: 2,
            content_source: ArchiveReadScope::committed(campaign_id(), 2, [0xaa; 32])
                .expect("the fixture observation carries the committed value"),
            title: "Retained organization report".into(),
            question: "What did this organization do in the committed period?".into(),
            signals: vec![
                ArchiveSignal::try_new(
                    "observed-org-members".into(),
                    "Membership".into(),
                    "412 organized workers".into(),
                    citation("article/4"),
                )
                .expect("the authored fixture satisfies the constructor invariants"),
                ArchiveSignal::try_new(
                    "observed-org-cash-share".into(),
                    "Cash share".into(),
                    "18 percent".into(),
                    citation("article/7"),
                )
                .expect("the authored fixture satisfies the constructor invariants"),
            ],
            markdown: "Exact retained narrative".into(),
            content_sha256: [2; 32],
            citations: vec![citation("article/4")],
            atoms: Vec::new(),
            links: Vec::new(),
            changes: ArchiveChangePage {
                coverage_from_tick: 2,
                changes: Vec::new(),
                next_cursor: None,
            },
        }
    }

    fn request() -> CardRequest {
        CardRequest {
            campaign: campaign_id(),
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Organization, "42".to_owned())
                .expect("the authored fixture satisfies the constructor invariants"),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: None,
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn read(state: ArchiveDossierState) -> ArchiveDossierRead {
        ArchiveDossierRead {
            scope: ArchiveReadScope::committed(campaign_id(), 3, [0xcd; 32])
                .expect("the fixture observation carries the committed value"),
            subject: request().subject,
            durable_tick: 3,
            processed_tick: 3,
            state,
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn rows_keep_the_retained_signal_order_with_each_signal_own_citation() {
        match compose(&ArchiveDossierState::Ready {
            page: page(),
            verified_through_tick: 3,
        }) {
            CardOutcome::Rows(rows) => {
                assert_eq!(rows.len(), 2);
                assert_eq!(
                    row_text(&rows[0]),
                    "Membership | 412 organized workers | Source: retained-org-report; article/4"
                );
                assert_eq!(
                    row_text(&rows[1]),
                    "Cash share | 18 percent | Source: retained-org-report; article/7"
                );
                assert_eq!(rows[0][0].tone, DossierTone::BoneDim);
                assert_eq!(rows[0][1].tone, DossierTone::Gold);
                assert_eq!(rows[0][2].tone, DossierTone::Bone);
                assert_eq!(rows[0][3].tone, DossierTone::Dim);
            }
            other => panic!("a ready report composes rows, got {other:?}"),
        }
    }

    #[test]
    fn a_pending_report_names_the_remaining_archive_work() {
        for reason in [
            ArchiveDossierPending::ReceiptProcessing,
            ArchiveDossierPending::KnowledgeRefresh,
        ] {
            assert_eq!(
                compose(&ArchiveDossierState::Pending {
                    page: Some(page()),
                    reason,
                }),
                CardOutcome::Missing(format!(
                    "{PENDING} {}",
                    crate::dossier::pending_label(reason)
                ))
            );
        }
        assert_eq!(
            compose(&ArchiveDossierState::Pending {
                page: None,
                reason: ArchiveDossierPending::ReceiptProcessing,
            }),
            CardOutcome::Missing(
                "The Archive has not finished processing this organization's report for the \
                 committed period. Archive is still processing this observation"
                    .to_owned()
            )
        );
    }

    #[test]
    fn an_unavailable_report_names_the_reason_the_state_carries() {
        for reason in [
            ArchiveDossierUnavailable::FoundationHasNoPage,
            ArchiveDossierUnavailable::SubjectNotDisclosed,
            ArchiveDossierUnavailable::PageNotMaterialized,
        ] {
            match compose(&ArchiveDossierState::Unavailable(reason)) {
                CardOutcome::Missing(text) => assert_eq!(
                    text,
                    format!(
                        "{UNAVAILABLE_LEAD} {}",
                        crate::dossier::unavailable_label(reason)
                    )
                ),
                other => panic!("an unavailable report is missing, got {other:?}"),
            }
        }
        assert_eq!(
            compose(&ArchiveDossierState::Unavailable(
                ArchiveDossierUnavailable::PageNotMaterialized
            )),
            CardOutcome::Missing(
                "The retained Archive cannot answer this observation. \
                 No Archive page has been published for this subject at this period"
                    .to_owned()
            )
        );
    }

    #[test]
    fn a_report_without_disclosed_signals_says_so_instead_of_showing_a_blank_card() {
        let mut empty = page();
        empty.signals.clear();
        assert_eq!(
            compose(&ArchiveDossierState::Ready {
                page: empty,
                verified_through_tick: 3,
            }),
            CardOutcome::Missing(NO_SIGNALS.to_owned())
        );
    }

    #[test]
    fn the_scope_is_the_requests_exact_committed_identity() {
        let request = request();
        let scope = committed_scope(&request).expect("the fixture request is committed");
        assert_eq!(scope.campaign_id(), request.campaign);
        assert_eq!(scope.tick(), 3);
        assert_eq!(scope.tick_content_hash(), Some([0xcd; 32]));
        assert!(read_identity_matches(
            &read(ArchiveDossierState::Unavailable(
                ArchiveDossierUnavailable::PageNotMaterialized
            )),
            &scope,
            &request
        ));
    }

    #[test]
    fn a_read_for_another_observation_or_subject_is_refused_by_name() {
        let request = request();
        let scope = committed_scope(&request).expect("the fixture request is committed");
        let mut drifted = read(ArchiveDossierState::Unavailable(
            ArchiveDossierUnavailable::PageNotMaterialized,
        ));
        drifted.subject =
            ArchivePageRef::try_new(ArchiveSubjectKind::Organization, "43".to_owned())
                .expect("the authored fixture satisfies the constructor invariants");
        assert!(!read_identity_matches(&drifted, &scope, &request));

        let mut other_tick = read(ArchiveDossierState::Unavailable(
            ArchiveDossierUnavailable::PageNotMaterialized,
        ));
        other_tick.scope = ArchiveReadScope::committed(campaign_id(), 4, [0xcd; 32])
            .expect("the fixture observation carries the committed value");
        assert!(!read_identity_matches(&other_tick, &scope, &request));
    }

    #[test]
    fn a_request_without_a_committed_identity_refuses_before_any_read() {
        let request = CardRequest {
            tick_hash: None,
            ..request()
        };
        match render(&request) {
            CardOutcome::Refused(reason) => assert!(
                reason.contains("no committed identity"),
                "refusal names its cause: {reason}"
            ),
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_reader_credential_is_a_named_refusal_not_content() {
        let reader = EnvVarGuard::lock("BABYLON_READER_DSN");
        reader.remove();
        match render(&request()) {
            CardOutcome::Refused(reason) => assert!(
                reason.contains("MissingEnv"),
                "refusal names its cause: {reason}"
            ),
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }
}
