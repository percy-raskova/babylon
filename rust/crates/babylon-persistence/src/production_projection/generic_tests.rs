//! The public observer consumes the captured common compiler, including controls.
use super::history::OrderHistory;
use super::ProductionProjectionError;

use crate::economic_catalog::CapturedEconomicCatalog;

use crate::michigan_economy;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_material_circuit::SiteId;
use babylon_tick::material_world::MaterialWorldRegister;

#[test]
fn actual_captured_control_projects_from_common_opening_and_source_identity() {
    let source = CapturedEconomicCatalog::from_michigan(&crate::test_support::catalog())
        .expect("the Michigan fixture content loads");
    let compiled = source
        .view()
        .opening
        .compile()
        .expect("the authored scenario compiles");
    let register = MaterialWorldRegister::try_new(&compiled.catalog, 0, compiled.state)
        .expect("the authored fixture satisfies the constructor invariants");
    let history = OrderHistory::from_opening(&compiled.catalog, register.state())
        .expect("the opening register admits its sections");
    let view = source.view();
    let snapshot =
        super::project_economic_current(view, &compiled.catalog, &register, None, None, &history)
            .expect("the fixture projection accepts the authored input");
    assert_eq!(
        snapshot.content_authority_sha256,
        michigan_economy::digest_hex(&view.source_digest)
    );
    assert_eq!(snapshot.sites.len(), view.opening.sites.len());
    assert_eq!(
        snapshot.routes.len(),
        view.opening.logistics.supplier_routes.len()
    );
    assert!(snapshot.routes.iter().any(|r| r.ordered > 0));
    assert!(snapshot.sites.iter().all(|r| !r.roles.is_empty()));
    let mut forged = view.opening.clone();
    forged.sites[0].site_id = SiteId::from_bytes([237; 32]);
    let mut bad_view = view;
    bad_view.opening = &forged;
    assert!(matches!(
        super::project_economic_current(
            bad_view,
            &compiled.catalog,
            &register,
            None,
            None,
            &history
        ),
        Err(ProductionProjectionError::Content | ProductionProjectionError::State)
    ));
}

#[test]
fn native_source_view_keeps_foreign_scope_and_suppressed_jobs_without_michigan_labels() {
    use crate::economic_catalog::{EconomicSiteSource, EconomicSourceView};
    let source = CapturedEconomicCatalog::from_michigan(&crate::test_support::catalog())
        .expect("the Michigan fixture content loads");
    let mut opening = source.view().opening.clone();
    for site in &mut opening.sites {
        site.source = EconomicSiteSource::Designed {
            source_ownership: None,
            key: "bounded-projection-control".into(),
        };
    }
    let cohorts = crate::national_cohorts::national_cohort_reference()
        .expect("the cohort reference fixture loads");
    let observed = cohorts
        .admitted_cohorts()
        .find(|r| r.jobs().missing_members() > 0)
        .expect("the fixture holds the searched element");
    opening.sites[0].source = EconomicSiteSource::Qcew(observed.key());
    opening.sites[0].location = EconomicLocation::domestic_county(observed.key().county)
        .expect("the fixture geoid names a domestic county");
    opening.sites[0].function = observed
        .key()
        .function
        .expect("the observed site carries its function");
    opening.sites[1].location = "foreign:canada"
        .parse()
        .expect("the authored literal parses as the declared type");
    let compiled = opening.compile().expect("the authored scenario compiles");
    let register = MaterialWorldRegister::try_new(&compiled.catalog, 0, compiled.state)
        .expect("the authored fixture satisfies the constructor invariants");
    let history = OrderHistory::from_opening(&compiled.catalog, register.state())
        .expect("the opening register admits its sections");
    let mut view = source.view();
    view.opening = &opening;
    view.sources = EconomicSourceView::National {
        ages: None,
        pay: None,
        value_terms: None,
        counties: crate::national_counties::national_county_reference()
            .expect("the county reference fixture loads"),
        cohorts,
        households: crate::national_households::national_household_reference()
            .expect("the household reference fixture loads"),
        residents: crate::national_resident_workforce::national_resident_workforce_reference()
            .expect("the workforce reference fixture loads"),
        world: crate::world_reference::world_reference()
            .expect("the world reference fixture loads"),
        transport: crate::national_transport::national_transport_reference()
            .expect("the transport reference fixture loads"),
    };
    let snapshot =
        super::project_economic_current(view, &compiled.catalog, &register, None, None, &history)
            .expect("the fixture projection accepts the authored input");
    let domestic = snapshot
        .sites
        .iter()
        .find(|r| r.id == michigan_economy::digest_hex(&opening.sites[0].site_id.as_bytes()))
        .expect("the fixture holds the searched element");
    assert!(domestic.is_in_county(observed.key().county.as_str()));
    assert_eq!(domestic.observed_employment, None);
    assert!(domestic.industry_code.is_none() && domestic.sector_code.is_none());
    let foreign = snapshot
        .sites
        .iter()
        .find(|r| r.id == michigan_economy::digest_hex(&opening.sites[1].site_id.as_bytes()))
        .expect("the fixture holds the searched element");
    assert_eq!(
        foreign.location,
        "foreign:canada"
            .parse()
            .expect("the authored literal parses as the declared type")
    );
    assert!(foreign.county_geoid().is_none() && foreign.industry_code.is_none());
    assert!(snapshot.road_source.is_none() && snapshot.physical_edges.is_empty());
}
