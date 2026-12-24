//! Business identity: who this workplace's economy site is at the committed
//! period.
//!
//! One card over the observer snapshot's production family. The page binds a
//! workplace to exactly one site identity from reader-returned rows, and this
//! card shows only the site row the snapshot publishes for that same identity.
//! Every field is a returned value: an optional source field that was not
//! published says so, and never becomes an invented value or a zero.

use babylon_kernel::economic_identity::EconomicFunction;
use babylon_material_circuit::SiteId;
use babylon_persistence::observer_reader::ObserverEconomySnapshot;
use babylon_persistence::production_observation::{
    ProductionSite, ProductionSiteRole, ProductionSnapshot,
};
use babylon_persistence::ArchiveSubjectKind;

use super::access;
use crate::human_numbers;
use crate::ui::dossier_compose::{DossierSegment, DossierTone};
use crate::wiki::card::{CardKindId, CardOutcome, CardRequest, CardSpec};

/// The one decision question this card answers.
const QUESTION: &str = "Who is this business at the committed period?";

/// This card's stable kind identity.
pub const KIND: CardKindId = CardKindId::new("business-identity");

/// The honest line when no economy site is bound to this workplace.
const NO_BOUND_SITE: &str =
    "No economy site is published for this workplace in this view at the committed period.";

/// The honest line when the period publishes no production reading at all.
const NO_PRODUCTION: &str =
    "The committed snapshot publishes no production reading for this period.";

/// The honest line when the snapshot carries no row for the bound site.
const NO_SITE_ROW: &str =
    "The committed snapshot publishes no site row for the bound site at this period.";

/// The honest line when the snapshot belongs to another campaign.
const DRIFT_CAMPAIGN: &str =
    "The committed snapshot belongs to another campaign; this business is not identified here.";

/// The honest line when the snapshot is another period than the page's.
const DRIFT_PERIOD: &str =
    "The committed snapshot is another period than the page's; nothing is identified here.";

/// The honest line when the snapshot was read under another view.
const DRIFT_VISIBILITY: &str =
    "The committed snapshot was read under another view; nothing is identified here.";

/// The honest line when the snapshot's foundation digest drifted.
const DRIFT_FOUNDATION: &str =
    "The committed snapshot's foundation digest drifted; nothing is identified here.";

/// The honest line when the snapshot's committed tick identity drifted.
const DRIFT_TICK: &str =
    "The committed snapshot's tick identity drifted; nothing is identified here.";

/// The honest segment for an optional field the source did not publish.
const NOT_PUBLISHED: &str = "not published";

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
    identify(&snapshot, request, site)
}

/// The identity outcome of one matching snapshot; no reader is consulted.
fn identify(
    snapshot: &ObserverEconomySnapshot,
    request: &CardRequest,
    site: SiteId,
) -> CardOutcome {
    if let Some(drift) = scope_drift(snapshot, request) {
        return CardOutcome::Refused(drift.to_owned());
    }
    let Some(production) = snapshot.production.as_ref() else {
        return CardOutcome::Missing(NO_PRODUCTION.to_owned());
    };
    match bound_site_row(production, site) {
        Some(row) => CardOutcome::Rows(compose(row)),
        None => CardOutcome::Missing(NO_SITE_ROW.to_owned()),
    }
}

/// Whether the snapshot is the exact committed observation the page shows.
///
/// The page derives every request field from this same snapshot, so any
/// mismatch means the read answered for a different observation; the drift is
/// named rather than rendered.
#[must_use]
fn scope_drift(snapshot: &ObserverEconomySnapshot, request: &CardRequest) -> Option<&'static str> {
    if snapshot.campaign_id != request.campaign.as_uuid().to_string() {
        return Some(DRIFT_CAMPAIGN);
    }
    if snapshot.resolve_tick != request.tick {
        return Some(DRIFT_PERIOD);
    }
    if snapshot.visibility != request.visibility {
        return Some(DRIFT_VISIBILITY);
    }
    if snapshot.foundation_digest != crate::dossier::hex_bytes(request.foundation) {
        return Some(DRIFT_FOUNDATION);
    }
    if !tick_hash_matches(snapshot, request) {
        return Some(DRIFT_TICK);
    }
    None
}

/// The committed tick identity must match when the page carries one.
///
/// The foundation carries no tick identity, so an absent request hash admits
/// the snapshot's own absence or value; a present request hash must be equal.
#[must_use]
fn tick_hash_matches(snapshot: &ObserverEconomySnapshot, request: &CardRequest) -> bool {
    request.tick_hash.is_none_or(|hash| {
        snapshot.tick_content_hash.as_deref() == Some(crate::dossier::hex_bytes(hash).as_str())
    })
}

/// The published site row whose identity is the bound site's.
///
/// Site rows spell their identity as 64 lowercase hexadecimal digits, the same
/// rendering the page decodes when it binds a workplace: compare the bound
/// site through that one spelling rather than through a second interpretation.
#[must_use]
fn bound_site_row(production: &ProductionSnapshot, site: SiteId) -> Option<&ProductionSite> {
    let site_hex = crate::dossier::hex_bytes(site.as_bytes());
    production
        .sites
        .iter()
        .find(|row| row.id.as_str() == site_hex.as_str())
}

/// Pure composition: the published identity fields in declared order.
#[must_use]
pub(crate) fn compose(site: &ProductionSite) -> Vec<Vec<DossierSegment>> {
    let employment = site
        .observed_employment
        .map(|people| human_numbers::grouped(u128::from(people)));
    let roles = site
        .roles
        .iter()
        .map(|role| role_label(*role))
        .collect::<Vec<_>>()
        .join(" | ");
    let trade = EconomicFunction::from_source_key(&site.function)
        .map_or(site.function.as_str(), |function| function.label());
    vec![
        labelled("Name", &site.name),
        labelled("Trade", trade),
        labelled_optional("Sector", site.sector_code.as_deref()),
        labelled_optional("Industry code", site.industry_code.as_deref()),
        labelled_optional("Observed employment", employment.as_deref()),
        labelled_optional("Roles", (!roles.is_empty()).then_some(roles.as_str())),
    ]
}

/// One row for a value the read always returns.
fn labelled(label: &str, value: &str) -> Vec<DossierSegment> {
    vec![
        DossierSegment {
            text: format!("{label}  "),
            tone: DossierTone::BoneDim,
        },
        DossierSegment {
            text: value.to_owned(),
            tone: DossierTone::Bone,
        },
    ]
}

/// One row for a value the read may not publish.
fn labelled_optional(label: &str, value: Option<&str>) -> Vec<DossierSegment> {
    value.map_or_else(
        || {
            vec![
                DossierSegment {
                    text: format!("{label}  "),
                    tone: DossierTone::BoneDim,
                },
                DossierSegment {
                    text: NOT_PUBLISHED.to_owned(),
                    tone: DossierTone::BoneDim,
                },
            ]
        },
        |value| labelled(label, value),
    )
}

/// The player-facing spelling of one published site role.
fn role_label(role: ProductionSiteRole) -> &'static str {
    match role {
        ProductionSiteRole::Production => "production",
        ProductionSiteRole::Wholesale => "wholesale",
        ProductionSiteRole::Retail => "retail",
        ProductionSiteRole::Maintenance => "maintenance",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::EnvVarGuard;
    use crate::wiki::card::{ClassReading, OrganizerKnowledge};
    use babylon_persistence::identity::CampaignId;
    use babylon_persistence::observer_reader::ObserverVisibility;
    use babylon_persistence::{ArchivePageRef, ArchiveSubjectKind};
    use uuid::Uuid;

    /// The committed Michigan campaign scenario, as the snapshot rows spell it.
    const MICHIGAN_SCENARIO: &str = "production/michigan-observer-v2";

    /// The bound site's identity, spelled as the snapshot spells site ids.
    fn site_hex() -> String {
        crate::dossier::hex_bytes([4; 32])
    }

    fn site() -> ProductionSite {
        ProductionSite {
            id: site_hex(),
            location: "county:26163"
                .parse()
                .expect("the authored literal parses as the declared type"),
            name: "Wayne metal-machining works".to_owned(),
            industry_code: Some("3327".to_owned()),
            observed_employment: Some(1_284),
            roles: vec![
                ProductionSiteRole::Production,
                ProductionSiteRole::Wholesale,
            ],
            sector_code: Some("31-33".to_owned()),
            function: "metal-working".to_owned(),
            processes: Vec::new(),
            inventory: Vec::new(),
        }
    }

    fn production() -> ProductionSnapshot {
        ProductionSnapshot {
            scenario_label: MICHIGAN_SCENARIO.to_owned(),
            duration: babylon_kernel::clock::CampaignDuration::Finite { final_period: 16 },
            content_authority_sha256: "a".repeat(64),
            physical_edges: Vec::new(),
            road_source: None,
            sites: vec![site()],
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
            workplace_causes: Vec::new(),
            provenance: Vec::new(),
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
            known: OrganizerKnowledge::NotAsked,
            class_reading: ClassReading::NotAsked,
        }
    }

    fn snapshot() -> ObserverEconomySnapshot {
        let request = request();
        ObserverEconomySnapshot {
            campaign_id: request.campaign.as_uuid().to_string(),
            resolve_tick: request.tick,
            foundation_digest: crate::dossier::hex_bytes(request.foundation),
            nominal_world_hash: None,
            tick_content_hash: request.tick_hash.map(crate::dossier::hex_bytes),
            envelope_digest: None,
            visibility: request.visibility,
            counties: Vec::new(),
            production: Some(production()),
        }
    }

    fn row_text(row: &[DossierSegment]) -> String {
        row.iter().map(|segment| segment.text.as_str()).collect()
    }

    #[test]
    fn identity_rows_keep_the_published_field_order() {
        let rows = compose(&site());
        assert_eq!(rows.len(), 6);
        assert_eq!(row_text(&rows[0]), "Name  Wayne metal-machining works");
        assert_eq!(row_text(&rows[1]), "Trade  metal-working");
        assert_eq!(row_text(&rows[2]), "Sector  31-33");
        assert_eq!(row_text(&rows[3]), "Industry code  3327");
        assert_eq!(row_text(&rows[4]), "Observed employment  1,284");
        assert_eq!(row_text(&rows[5]), "Roles  production | wholesale");
    }

    #[test]
    fn unpublished_optionals_say_not_published_and_a_returned_zero_stays_zero() {
        let unpublished = ProductionSite {
            industry_code: None,
            observed_employment: None,
            roles: Vec::new(),
            sector_code: None,
            ..site()
        };
        let rows = compose(&unpublished);
        assert_eq!(row_text(&rows[2]), format!("Sector  {NOT_PUBLISHED}"));
        assert_eq!(
            row_text(&rows[3]),
            format!("Industry code  {NOT_PUBLISHED}")
        );
        assert_eq!(
            row_text(&rows[4]),
            format!("Observed employment  {NOT_PUBLISHED}")
        );
        assert_eq!(row_text(&rows[5]), format!("Roles  {NOT_PUBLISHED}"));
        for row in &rows[2..] {
            assert!(
                row.iter().any(|segment| segment.text == NOT_PUBLISHED),
                "an absent field never invents a value"
            );
        }

        // A returned zero is data, not an absence.
        let zero = ProductionSite {
            observed_employment: Some(0),
            ..site()
        };
        assert_eq!(
            row_text(&compose(&zero)[4]),
            "Observed employment  0",
            "a published zero stays explicit"
        );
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

    #[test]
    fn the_matching_snapshot_has_no_drift() {
        assert_eq!(scope_drift(&snapshot(), &request()), None);

        // The foundation carries no tick identity: an absent request hash
        // admits the snapshot's own absence.
        let mut genesis = snapshot();
        genesis.tick_content_hash = None;
        let foundation = CardRequest {
            tick_hash: None,
            ..request()
        };
        assert_eq!(scope_drift(&genesis, &foundation), None);
    }

    #[test]
    fn each_drifted_identity_refuses_with_its_own_named_line() {
        let request = request();

        let mut campaign = snapshot();
        campaign.campaign_id = "another-campaign".to_owned();
        assert_eq!(scope_drift(&campaign, &request), Some(DRIFT_CAMPAIGN));

        let mut period = snapshot();
        period.resolve_tick += 1;
        assert_eq!(scope_drift(&period, &request), Some(DRIFT_PERIOD));

        let mut view = snapshot();
        view.visibility = ObserverVisibility::KnownPreview;
        assert_eq!(scope_drift(&view, &request), Some(DRIFT_VISIBILITY));

        let mut foundation = snapshot();
        foundation.foundation_digest = crate::dossier::hex_bytes([0x11; 32]);
        assert_eq!(scope_drift(&foundation, &request), Some(DRIFT_FOUNDATION));

        let mut identity = snapshot();
        identity.tick_content_hash = Some(crate::dossier::hex_bytes([0x11; 32]));
        assert_eq!(scope_drift(&identity, &request), Some(DRIFT_TICK));
    }

    #[test]
    fn a_snapshot_without_a_production_reading_is_missing_not_refused() {
        let mut absent = snapshot();
        absent.production = None;
        match identify(&absent, &request(), SiteId::from_bytes([4; 32])) {
            CardOutcome::Missing(reason) => {
                assert_eq!(reason, NO_PRODUCTION);
                assert!(
                    reason.contains("publishes no production reading"),
                    "the line says what is missing: {reason}"
                );
            }
            other => panic!("expected a missing production reading, got {other:?}"),
        }
    }

    #[test]
    fn the_bound_site_matches_the_hex_identity_the_page_binds() {
        let production = production();
        let row = bound_site_row(&production, SiteId::from_bytes([4; 32]))
            .expect("the fixture publishes the bound site's row");
        assert_eq!(row.id, "04".repeat(32));
        assert!(
            bound_site_row(&production, SiteId::from_bytes([9; 32])).is_none(),
            "an unbound identity never borrows another site's row"
        );
    }
}
