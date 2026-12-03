//! Business staffing: who staffs this workplace's site at the committed period.
//!
//! One card over the committed production snapshot: the read must be the exact
//! committed observation the page shows, and the rows keep the returned
//! staffing-account order with exact counts. A site with no published staffing
//! rows says so; the card never renders an invented person, zero, or hours.

use babylon_material_circuit::SiteId;
use babylon_persistence::observer_reader::ObserverEconomySnapshot;
use babylon_persistence::production_observation::{ProductionSnapshot, ProductionStaffingAccount};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Who staffs this site at the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-staff");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the committed period publishes no staffing rows for
/// the bound site, including a period with no production projection at all.
const NO_STAFFING_ROWS: &str =
    "The committed period publishes no staffing rows for the bound site.";

/// The honest line when the committed observation is not the one requested.
const SNAPSHOT_DRIFT: &str = "The economic snapshot did not match the page's committed identity: ";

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
    let reader = match access::economy_reader(request.visibility) {
        Ok(reader) => reader,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    let snapshot = match reader.snapshot(request.campaign, request.tick) {
        Ok(snapshot) => snapshot,
        Err(error) => return CardOutcome::Refused(error.to_string()),
    };
    card_outcome(&snapshot, request, site)
}

/// The page's outcome once the exact committed snapshot is in hand: identity
/// drift refuses, no staffing rows for the bound site is missing, and rows
/// are the returned accounts composed in returned order.
#[must_use]
fn card_outcome(
    snapshot: &ObserverEconomySnapshot,
    request: &CardRequest,
    site: SiteId,
) -> CardOutcome {
    if let Some(drift) = identity_drift(snapshot, request) {
        return CardOutcome::Refused(drift);
    }
    let accounts = match snapshot.production.as_ref() {
        Some(production) => staffing_at_site(production, site),
        None => Vec::new(),
    };
    rows_or_missing(&accounts)
}

/// Name every snapshot identity field that drifted from the page request, so
/// the refusal states what is wrong instead of only that something is.
#[must_use]
fn identity_drift(snapshot: &ObserverEconomySnapshot, request: &CardRequest) -> Option<String> {
    let mut drifted: Vec<&str> = Vec::new();
    if snapshot.campaign_id != request.campaign.as_uuid().to_string() {
        drifted.push("campaign");
    }
    if snapshot.resolve_tick != request.tick {
        drifted.push("period");
    }
    if crate::cli::identity_bytes(&snapshot.foundation_digest) != Some(request.foundation) {
        drifted.push("foundation");
    }
    if snapshot
        .tick_content_hash
        .as_deref()
        .and_then(crate::cli::identity_bytes)
        != request.tick_hash
    {
        drifted.push("tick identity");
    }
    if drifted.is_empty() {
        None
    } else {
        Some(format!("{SNAPSHOT_DRIFT}{}.", drifted.join(", ")))
    }
}

/// The bound site's staffing accounts, in the order the read returned them.
/// The bound site is compared as lowercase hexadecimal, the snapshot's own
/// spelling of a site identity.
#[must_use]
fn staffing_at_site(
    production: &ProductionSnapshot,
    site: SiteId,
) -> Vec<&ProductionStaffingAccount> {
    let site_id = crate::dossier::hex_bytes(site.as_bytes());
    production
        .staffing_accounts
        .iter()
        .filter(|account| account.site_id == site_id)
        .collect()
}

/// Published rows when the site has staffing accounts; otherwise the exact
/// honest reason the period shows nothing here.
#[must_use]
fn rows_or_missing(accounts: &[&ProductionStaffingAccount]) -> CardOutcome {
    if accounts.is_empty() {
        CardOutcome::Missing(NO_STAFFING_ROWS.to_owned())
    } else {
        CardOutcome::Rows(compose(accounts))
    }
}

/// Pure composition: one row per returned staffing account, in returned order,
/// with the subject label and the account's exact published counts.
#[must_use]
pub(crate) fn compose(accounts: &[&ProductionStaffingAccount]) -> Vec<Vec<DossierSegment>> {
    accounts
        .iter()
        .map(|account| {
            vec![
                DossierSegment {
                    text: format!(
                        "{} / {}  ",
                        account.subject.scenario, account.subject.local_name
                    ),
                    tone: DossierTone::BoneDim,
                },
                DossierSegment {
                    text: "| labor force ".to_owned(),
                    tone: DossierTone::Dim,
                },
                DossierSegment {
                    text: human_numbers::grouped(u128::from(account.labor_force)),
                    tone: DossierTone::Bone,
                },
                DossierSegment {
                    text: " | employed ".to_owned(),
                    tone: DossierTone::Dim,
                },
                DossierSegment {
                    text: human_numbers::grouped(u128::from(account.employed)),
                    tone: DossierTone::Bone,
                },
                DossierSegment {
                    text: " | reserve ".to_owned(),
                    tone: DossierTone::Dim,
                },
                DossierSegment {
                    text: human_numbers::grouped(u128::from(account.reserve)),
                    tone: DossierTone::Bone,
                },
                DossierSegment {
                    text: " | ".to_owned(),
                    tone: DossierTone::Dim,
                },
                DossierSegment {
                    text: format!(
                        "{} hours per person / period",
                        human_numbers::grouped(u128::from(account.hours_per_person))
                    ),
                    tone: DossierTone::Bone,
                },
            ]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use babylon_kernel::clock::CampaignDuration;
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::production_observation::ProductionStaffingSubject;
    use babylon_persistence::ArchivePageRef;
    use uuid::Uuid;

    fn account(
        site: [u8; 32],
        name: &str,
        labor_force: u64,
        employed: u64,
        reserve: u64,
    ) -> ProductionStaffingAccount {
        ProductionStaffingAccount {
            pool_id: format!("pool-{name}"),
            site_id: crate::dossier::hex_bytes(site),
            unit_id: format!("unit-{name}"),
            subject: ProductionStaffingSubject {
                scenario: "michigan".to_owned(),
                local_name: name.to_owned(),
            },
            hours_per_person: 36,
            labor_force,
            employed,
            reserve,
            previous_unretained_hours: 0,
            members: Vec::new(),
            next_opening_period: 4,
            next_opening_hours: 0,
            completed: None,
        }
    }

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
        }
    }

    fn snapshot(request: &CardRequest) -> ObserverEconomySnapshot {
        ObserverEconomySnapshot {
            campaign_id: request.campaign.as_uuid().to_string(),
            resolve_tick: request.tick,
            foundation_digest: crate::dossier::hex_bytes(request.foundation),
            nominal_world_hash: None,
            tick_content_hash: request.tick_hash.map(crate::dossier::hex_bytes),
            envelope_digest: None,
            visibility: request.visibility,
            counties: Vec::new(),
            production: None,
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn staffing_rows_keep_the_returned_order_and_exact_counts() {
        let bakery = account([4; 32], "Detroit Bakery", 1_204, 1_150, 54);
        let cannery = account([4; 32], "Detroit Cannery", 87, 80, 7);
        let rows = compose(&[&bakery, &cannery]);
        assert_eq!(rows.len(), 2);
        assert_eq!(
            row_text(&rows[0]),
            "michigan / Detroit Bakery  | labor force 1,204 | employed 1,150 | reserve 54 | \
             36 hours per person / period"
        );
        assert_eq!(
            row_text(&rows[1]),
            "michigan / Detroit Cannery  | labor force 87 | employed 80 | reserve 7 | \
             36 hours per person / period"
        );
    }

    #[test]
    fn staffing_accounts_other_sites_are_never_shown() {
        let here = account([4; 32], "Detroit Bakery", 12, 10, 2);
        let elsewhere = account([9; 32], "Flint Foundry", 40, 30, 10);
        let production = ProductionSnapshot {
            staffing_accounts: vec![here, elsewhere],
            ..empty_production()
        };
        let shown = staffing_at_site(&production, SiteId::from_bytes([4; 32]));
        let labels: Vec<&str> = shown
            .iter()
            .map(|row| row.subject.local_name.as_str())
            .collect();
        assert_eq!(labels, ["Detroit Bakery"]);
    }

    #[test]
    fn no_staffing_rows_for_the_bound_site_is_missing_with_pinned_wording() {
        let request = request();
        match card_outcome(&snapshot(&request), &request, SiteId::from_bytes([4; 32])) {
            CardOutcome::Missing(reason) => assert_eq!(
                reason,
                "The committed period publishes no staffing rows for the bound site."
            ),
            other => panic!("expected a missing outcome, got {other:?}"),
        }
    }

    #[test]
    fn render_reports_a_missing_binding_before_any_read() {
        let request = CardRequest {
            workplace_site: None,
            workplace_company: None,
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
    fn a_drifted_snapshot_identity_names_the_drifted_field() {
        let request = request();
        assert_eq!(identity_drift(&snapshot(&request), &request), None);
        let drifted = ObserverEconomySnapshot {
            resolve_tick: request.tick + 1,
            foundation_digest: crate::dossier::hex_bytes([0x11; 32]),
            ..snapshot(&request)
        };
        assert_eq!(
            identity_drift(&drifted, &request).as_deref(),
            Some(
                "The economic snapshot did not match the page's committed identity: \
                 period, foundation."
            )
        );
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

    /// A production projection with every row collection empty; tests replace
    /// only the collection they pin.
    fn empty_production() -> ProductionSnapshot {
        ProductionSnapshot {
            scenario_label: "michigan".to_owned(),
            duration: CampaignDuration::Continuous,
            content_authority_sha256: String::new(),
            physical_edges: Vec::new(),
            road_source: None,
            sites: Vec::new(),
            routes: Vec::new(),
            physical_routes: Vec::new(),
            freight: Vec::new(),
            freight_capacity_accounts: Vec::new(),
            freight_order_definitions: Vec::new(),
            events: Vec::new(),
            merchant_handling_accounts: Vec::new(),
            final_demand_accounts: Vec::new(),
            household_accounts: Vec::new(),
            household_service_accounts: Vec::new(),
            goods_price_accounts: Vec::new(),
            maintenance_account: None,
            labor_accounts: Vec::new(),
            staffing_accounts: Vec::new(),
            material_balance: None,
            observed_contexts: Vec::new(),
            national_observed_contexts: Vec::new(),
            process_attributions: Vec::new(),
            provenance: Vec::new(),
        }
    }
}
