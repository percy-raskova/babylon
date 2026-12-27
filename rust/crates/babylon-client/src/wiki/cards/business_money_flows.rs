//! Business money flows: where this workplace's money moved in one committed period.
//!
//! One card over `economic_payment_flows_for_frame`: the read is bound to the
//! committed frame's foundation and tick identity, ranks the counterparties of
//! the bound site's cash account, and this card shows only the page it returns,
//! in returned order, with exact money. A period whose page holds no ranked
//! group says so; it never renders the read's zero totals as content.

use babylon_material_circuit::SiteId;
use babylon_persistence::money_journal::{FlowGroup, FlowPage, FlowQuery, FlowRow, PeriodWindow};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Where did this site's money move in the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-money-flows");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line at the foundation: money flows need a committed tick.
const FOUNDATION: &str = "Money-flow reads begin with the first committed period.";

/// The honest line when the committed period recorded no payment flow.
const NO_FLOWS: &str = "The committed period recorded no payment flows for the bound site.";

/// The honest segment for the read's ranked, limited page.
const RANKED_PAGE: &str = "Ranked page | this is the read's ranked page for the committed period.";

/// The card's complete declaration: one file, one registry line.
pub const SPEC: CardSpec = CardSpec {
    kind: KIND,
    page_kinds: &[ArchiveSubjectKind::Workplace],
    question: QUESTION,
    render,
};

/// One typed read and one pure composition; nothing else is consulted.
fn render(request: &CardRequest) -> CardOutcome {
    let Some(site) = request.workplace_site else {
        return CardOutcome::Missing(NO_BOUND_SITE.to_owned());
    };
    let Some(tick_hash) = request.tick_hash else {
        return CardOutcome::Missing(FOUNDATION.to_owned());
    };
    let reader = match access::economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    let query = flow_query(request, site);
    let foundation = crate::dossier::hex_bytes(request.foundation);
    let tick_hash = crate::dossier::hex_bytes(tick_hash);
    match reader.economic_payment_flows_for_frame(request.campaign, &query, &foundation, &tick_hash)
    {
        Ok(page) => page_outcome(&page),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// The committed period's read, focused on the bound site's own cash account
/// and grouped by counterparty. The focus key is the journal's own spelling:
/// `account_kind || ':' || encode(account_id, 'hex')`, and a site's cash
/// account id is its site id.
#[must_use]
fn flow_query(request: &CardRequest, site: SiteId) -> FlowQuery {
    FlowQuery {
        window: PeriodWindow {
            first: request.tick,
            last: request.tick,
        },
        comparison: None,
        group: FlowGroup::Counterparty,
        peer: None,
        focus_group: Some(FlowGroup::Account),
        focus: Some(format!(
            "site_cash:{}",
            crate::dossier::hex_bytes(site.as_bytes())
        )),
        offset: 0,
        viewport_4269: None,
    }
}

/// Map the returned page to an outcome without inventing a row.
#[must_use]
fn page_outcome(page: &FlowPage) -> CardOutcome {
    if page.groups.is_empty() {
        return CardOutcome::Missing(NO_FLOWS.to_owned());
    }
    CardOutcome::Rows(compose(page))
}

/// Pure composition: the returned ranked counterparty rows in returned order,
/// then the honest statement that this is the read's own ranked page.
#[must_use]
pub(crate) fn compose(page: &FlowPage) -> Vec<Vec<DossierSegment>> {
    let mut rows: Vec<Vec<DossierSegment>> = page.groups.iter().map(flow_row).collect();
    rows.push(vec![DossierSegment {
        text: RANKED_PAGE.to_owned(),
        tone: DossierTone::Dim,
    }]);
    rows
}

/// One returned counterparty row: its label, then the read's exact external
/// inflow, external outflow, and net.
fn flow_row(row: &FlowRow) -> Vec<DossierSegment> {
    let label = access::counterparty_words(row.key.as_deref(), row.label.as_deref());
    vec![
        DossierSegment {
            text: format!("{label}  "),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: format!("in {}", money_text(&row.current.inflow_micros)),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: " | ".to_owned(),
            tone: DossierTone::Gold,
        },
        DossierSegment {
            text: format!("out {}", money_text(&row.current.outflow_micros)),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: " | ".to_owned(),
            tone: DossierTone::Gold,
        },
        DossierSegment {
            text: format!("net {}", money_text(&row.current.net_micros)),
            tone: DossierTone::Bone,
        },
    ]
}

/// Money for one read amount, in the words of [`human_numbers::money`]. A period sum
/// beyond `i128` keeps its complete decimal micros.
fn money_text(micros: &str) -> String {
    micros
        .parse::<i128>()
        .map_or_else(|_| format!("{micros} micros"), human_numbers::money)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::money_journal::FlowAmounts;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    fn request() -> CardRequest {
        CardRequest {
            campaign: CampaignId::from_uuid(Uuid::nil()),
            subject: ArchivePageRef::try_new(ArchiveSubjectKind::Workplace, "7".to_owned())
                .expect("the authored fixture satisfies the constructor invariants"),
            tick: 3,
            foundation: [0xab; 32],
            tick_hash: Some([0xcd; 32]),
            visibility: ObserverVisibility::FullObserver,
            workplace_site: Some(SiteId::from_bytes([4; 32])),
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn row(label: &str, rank: u64, inflow: &str, outflow: &str, net: &str) -> FlowRow {
        FlowRow {
            key: Some(format!("counterparty:{label}")),
            label: Some(label.to_owned()),
            rank: Some(rank),
            groups: 1,
            current: FlowAmounts {
                inflow_micros: inflow.to_owned(),
                outflow_micros: outflow.to_owned(),
                internal_micros: "0".to_owned(),
                net_micros: net.to_owned(),
            },
            comparison: None,
            net_change_micros: None,
        }
    }

    /// The page's own aggregate rows, which this card never composes.
    fn aggregate_row() -> FlowRow {
        FlowRow {
            key: None,
            label: None,
            rank: None,
            groups: 0,
            current: FlowAmounts {
                inflow_micros: "0".to_owned(),
                outflow_micros: "0".to_owned(),
                internal_micros: "0".to_owned(),
                net_micros: "0".to_owned(),
            },
            comparison: None,
            net_change_micros: None,
        }
    }

    fn page(groups: Vec<FlowRow>) -> FlowPage {
        FlowPage {
            groups,
            remainder: aggregate_row(),
            total: aggregate_row(),
        }
    }

    fn two_rows() -> Vec<FlowRow> {
        vec![
            row("Acme Mills", 1, "1500000", "0", "1500000"),
            row("Wayne County", 2, "0", "2250000", "-2250000"),
        ]
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn counterparty_rows_keep_the_returned_order_with_exact_money() {
        let rows = compose(&page(two_rows()));
        assert_eq!(rows.len(), 3);
        assert_eq!(
            row_text(&rows[0]),
            "Acme Mills  in $1.50 | out $0.00 | net $1.50"
        );
        assert_eq!(
            row_text(&rows[1]),
            "Wayne County  in $0.00 | out $2.25 | net -$2.25"
        );
        assert_eq!(row_text(&rows[2]), RANKED_PAGE);
    }

    #[test]
    fn workplace_card_names_the_households_and_county_from_the_account() {
        let mut buyer = row("county:26163|", 1, "1500000", "0", "1500000");
        buyer.key = Some("household_cash:0102".to_owned());
        let rows = compose(&page(vec![buyer]));
        assert_eq!(rows[0][0].text.trim(), "Households, Wayne County, Michigan");
    }

    #[test]
    fn an_empty_ranked_page_is_a_missing_outcome_with_its_own_wording() {
        match page_outcome(&page(Vec::new())) {
            CardOutcome::Missing(reason) => assert_eq!(reason, NO_FLOWS),
            other => panic!("expected a missing flow page, got {other:?}"),
        }
    }

    #[test]
    fn the_query_focuses_the_bound_sites_cash_account() {
        let query = flow_query(&request(), SiteId::from_bytes([4; 32]));
        assert_eq!(query.group, FlowGroup::Counterparty);
        assert_eq!(query.focus_group, Some(FlowGroup::Account));
        assert_eq!(
            query.focus.as_deref(),
            Some(concat!(
                "site_cash:04040404040404040404040404040404",
                "04040404040404040404040404040404"
            ))
        );
        assert_eq!(query.window, PeriodWindow { first: 3, last: 3 });
        assert_eq!(query.comparison, None);
        assert_eq!(query.peer, None);
        assert_eq!(query.offset, 0);
        assert!(query.viewport_4269.is_none());
    }

    #[test]
    fn the_foundation_has_no_committed_tick_to_read() {
        let request = CardRequest {
            tick: 0,
            tick_hash: None,
            ..request()
        };
        match render(&request) {
            CardOutcome::Missing(reason) => assert_eq!(reason, FOUNDATION),
            other => panic!("expected a missing tick identity, got {other:?}"),
        }
    }

    #[test]
    fn render_reports_a_missing_binding_before_any_read() {
        let request = CardRequest {
            workplace_site: None,
            workplace_company: None,
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
            ..request()
        };
        match render(&request) {
            CardOutcome::Missing(reason) => assert_eq!(
                reason,
                "No economy site is published for this workplace in this view at the committed period."
            ),
            other => panic!("expected a missing binding, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_observer_credential_is_a_named_refusal_not_content() {
        let observer = EnvVarGuard::lock("BABYLON_OBSERVER_DSN");
        observer.remove();
        match render(&request()) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains("MissingDsn"),
                    "refusal names its cause: {reason}"
                );
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }

    #[test]
    fn an_absent_known_credential_refuses_without_inventing_content() {
        let known = EnvVarGuard::lock("BABYLON_READER_DSN");
        known.remove();
        let request = CardRequest {
            visibility: ObserverVisibility::KnownPreview,
            ..request()
        };
        match render(&request) {
            CardOutcome::Refused(reason) => {
                assert!(
                    reason.contains("MissingDsn"),
                    "refusal names its cause: {reason}"
                );
            }
            other => panic!("expected a named refusal, got {other:?}"),
        }
    }
}
