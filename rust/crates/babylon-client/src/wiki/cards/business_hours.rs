//! Business hours: what recorded labor moved through this workplace's site.
//!
//! One card over `recorded_labor_flows_for_frame`: the read is bound to the
//! committed frame's foundation and tick identity, ranks the counterparties of
//! the bound site's cash account, and this card shows only the page it returns,
//! in returned order, with exact recorded hours. A period whose page holds no
//! ranked group says so; it never renders the read's zero totals as content.

use babylon_material_circuit::SiteId;
use babylon_persistence::money_journal::{
    FlowGroup, FlowQuery, LaborFlowPage, LaborFlowRow, PeriodWindow,
};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "What labor moved through this site in the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-hours");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line at the foundation: labor flows need a committed tick.
const FOUNDATION: &str = "Labor-flow reads begin with the first committed period.";

/// The honest line when the committed period recorded no labor flow.
const NO_FLOWS: &str = "The committed period recorded no labor flows for the bound site.";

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
    let query = labor_query(request, site);
    let foundation = crate::dossier::hex_bytes(request.foundation);
    let tick_hash = crate::dossier::hex_bytes(tick_hash);
    match reader.recorded_labor_flows_for_frame(request.campaign, &query, &foundation, &tick_hash) {
        Ok(page) => page_outcome(&page),
        Err(error) => CardOutcome::Refused(error.to_string()),
    }
}

/// The committed period's read, focused on the bound site's own cash account
/// and grouped by counterparty. The focus key is the journal's own spelling:
/// `account_kind || ':' || encode(account_id, 'hex')`, and a site's cash
/// account id is its site id.
#[must_use]
fn labor_query(request: &CardRequest, site: SiteId) -> FlowQuery {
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
fn page_outcome(page: &LaborFlowPage) -> CardOutcome {
    if page.groups.is_empty() {
        return CardOutcome::Missing(NO_FLOWS.to_owned());
    }
    CardOutcome::Rows(compose(page))
}

/// Pure composition: the returned ranked counterparty rows in returned order,
/// then the honest statement that this is the read's own ranked page.
#[must_use]
pub(crate) fn compose(page: &LaborFlowPage) -> Vec<Vec<DossierSegment>> {
    let mut rows: Vec<Vec<DossierSegment>> = page.groups.iter().map(labor_row).collect();
    rows.push(vec![DossierSegment {
        text: RANKED_PAGE.to_owned(),
        tone: DossierTone::Dim,
    }]);
    rows
}

/// One returned counterparty row: its label, then the read's recorded
/// inbound, outbound and internal hours.
fn labor_row(row: &LaborFlowRow) -> Vec<DossierSegment> {
    let label = access::counterparty_words(row.key.as_deref(), row.label.as_deref());
    vec![
        DossierSegment {
            text: format!("{label}  "),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: format!(
                "in {}",
                hours_text(&row.current.inbound.recorded_micro_hours)
            ),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: " | ".to_owned(),
            tone: DossierTone::Gold,
        },
        DossierSegment {
            text: format!(
                "out {}",
                hours_text(&row.current.outbound.recorded_micro_hours)
            ),
            tone: DossierTone::Bone,
        },
        DossierSegment {
            text: " | ".to_owned(),
            tone: DossierTone::Gold,
        },
        DossierSegment {
            text: format!(
                "within {}",
                hours_text(&row.current.within.recorded_micro_hours)
            ),
            tone: DossierTone::Bone,
        },
    ]
}

/// Hours for one read amount, to the hour. A sum beyond `u128` keeps its complete decimal
/// microhours.
fn hours_text(micros: &str) -> String {
    micros.parse::<u128>().map_or_else(
        |_| format!("{micros} microhours"),
        |value| format!("{} hours", human_numbers::micro_hours_to_hour(value)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::money_journal::{LaborAmount, LaborDirections};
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

    fn amount(micros: &str) -> LaborAmount {
        LaborAmount {
            recorded_micro_hours: micros.to_owned(),
            unknown_basis_movements: "0".to_owned(),
            movement_count: "1".to_owned(),
        }
    }

    fn directions(inbound: &str, outbound: &str, within: &str) -> LaborDirections {
        LaborDirections {
            inbound: amount(inbound),
            outbound: amount(outbound),
            within: amount(within),
            net_recorded_micro_hours: "0".to_owned(),
        }
    }

    fn row(label: &str, rank: u64, directions: LaborDirections) -> LaborFlowRow {
        LaborFlowRow {
            key: Some(format!("company:{label}")),
            label: Some(label.to_owned()),
            rank: Some(rank),
            groups: 1,
            current: directions,
            comparison: None,
            net_change_recorded_micro_hours: None,
        }
    }

    /// The page's own aggregate rows, which this card never composes.
    fn aggregate_row() -> LaborFlowRow {
        LaborFlowRow {
            key: None,
            label: None,
            rank: None,
            groups: 0,
            current: directions("0", "0", "0"),
            comparison: None,
            net_change_recorded_micro_hours: None,
        }
    }

    fn page(groups: Vec<LaborFlowRow>) -> LaborFlowPage {
        LaborFlowPage {
            county_carry: None,
            groups,
            remainder: aggregate_row(),
            total: aggregate_row(),
        }
    }

    fn two_rows() -> Vec<LaborFlowRow> {
        vec![
            row("Acme Mills", 1, directions("1250000", "0", "3000000")),
            row("Wayne County", 2, directions("0", "250000", "500000")),
        ]
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn labor_rows_keep_the_returned_order_with_recorded_hours() {
        let rows = compose(&page(two_rows()));
        assert_eq!(rows.len(), 3);
        assert_eq!(
            row_text(&rows[0]),
            "Acme Mills  in 1 hours | out 0 hours | within 3 hours"
        );
        assert_eq!(
            row_text(&rows[1]),
            "Wayne County  in 0 hours | out 0 hours | within 1 hours"
        );
        assert_eq!(row_text(&rows[2]), RANKED_PAGE);
    }

    #[test]
    fn workplace_card_names_the_trade_and_place_and_admits_a_missing_counterparty() {
        let mut unreported = row("|", 1, directions("57828118968", "0", "0"));
        unreported.key = None;
        let mut service = row(
            "foreign:west_asia_north_africa|Business services",
            2,
            directions("0", "8143522991", "0"),
        );
        service.key = Some("site_cash:0102".to_owned());
        let rows = compose(&page(vec![unreported, service]));
        assert_eq!(rows[0][0].text.trim(), "Counterparty unnamed");
        assert_eq!(
            rows[1][0].text.trim(),
            "Business services, West Asia and North Africa"
        );
    }

    #[test]
    fn an_empty_ranked_page_is_a_missing_outcome_with_its_own_wording() {
        match page_outcome(&page(Vec::new())) {
            CardOutcome::Missing(reason) => assert_eq!(reason, NO_FLOWS),
            other => panic!("expected a missing labor page, got {other:?}"),
        }
    }

    #[test]
    fn the_query_focuses_the_bound_sites_cash_account() {
        let query = labor_query(&request(), SiteId::from_bytes([4; 32]));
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
