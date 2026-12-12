//! The state and federal forces (ADR347 B.1): the payroll site rule and its refusals, the
//! federal share, and both forces on the national game's real opening.
use crate::economic_catalog::{
    self, CapturedEconomicCatalog, EconomicCatalogError, EconomicHouseholdSeed, EconomicOpening,
    EconomicSiteSeed, EconomicSiteSource, HouseholdTemplateId,
};
use crate::identity::CampaignId;
use crate::national_economy::city_pd::tests as city_pd_tests;
use crate::national_economy::forces;
use babylon_graph::stable_element::StableElementKey;
use babylon_kernel::currency::Currency;
use babylon_kernel::economic_identity::QcewOwnership;
use babylon_kernel::economic_location::EconomicLocation;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{FinalDemandPrincipalId, HouseholdKind};
use babylon_practice_contract::{ForceJurisdiction, ForceKind};
use uuid::Uuid;

fn location(county: &str) -> EconomicLocation {
    format!("county:{county}")
        .parse()
        .expect("a county location")
}

/// A public-provisioning site of `owner` in `county`, which employs nobody.
fn site(tag: u8, owner: QcewOwnership, county: &str) -> EconomicSiteSeed {
    EconomicSiteSeed {
        location: location(county),
        source: EconomicSiteSource::Designed {
            key: format!("site-{tag}"),
            source_ownership: Some(owner),
        },
        ..city_pd_tests::local_government_site(tag)
    }
}

fn refusal(result: Result<&EconomicSiteSeed, EconomicCatalogError>) -> &'static str {
    match result {
        Err(EconomicCatalogError::Opening(reason)) => reason,
        other => panic!("the payroll site must be refused by name, got {other:?}"),
    }
}

#[test]
fn a_force_has_no_payroll_site_without_one_of_its_owner_in_michigan() {
    let mut opening = city_pd_tests::empty_opening();
    assert!(refusal(forces::payroll_site(
        &opening,
        QcewOwnership::StateGovernment,
        0
    ))
    .contains("no "));
    // A site of the owner outside Michigan, or of another owner in Michigan, is not one.
    opening
        .sites
        .push(site(1, QcewOwnership::StateGovernment, "17031"));
    opening
        .sites
        .push(site(2, QcewOwnership::FederalGovernment, "26163"));
    assert!(refusal(forces::payroll_site(
        &opening,
        QcewOwnership::StateGovernment,
        0
    ))
    .contains("no "));
    assert_eq!(
        forces::payroll_site(&opening, QcewOwnership::FederalGovernment, 0)
            .map(|site| site.site_id),
        Ok(opening.sites[1].site_id),
        "the federal site in Wayne is in Michigan"
    );
}

#[test]
fn a_tie_or_too_few_employees_refuses_the_payroll_site() {
    let mut opening = city_pd_tests::empty_opening();
    opening
        .sites
        .push(site(1, QcewOwnership::StateGovernment, "26163"));
    assert!(
        refusal(forces::payroll_site(
            &opening,
            QcewOwnership::StateGovernment,
            1
        ))
        .contains("fewer persons"),
        "a site that employs nobody cannot pay one position"
    );
    opening
        .sites
        .push(site(2, QcewOwnership::StateGovernment, "26125"));
    assert!(
        refusal(forces::payroll_site(
            &opening,
            QcewOwnership::StateGovernment,
            0
        ))
        .contains("equally"),
        "no identifier breaks a tie"
    );
    opening.sites.reverse();
    assert!(refusal(forces::payroll_site(
        &opening,
        QcewOwnership::StateGovernment,
        0
    ))
    .contains("equally"));
}

fn households(opening: &mut EconomicOpening, county: &str, persons: u64) {
    let tag = u8::try_from(opening.households.len()).expect("few households");
    opening.households.push(EconomicHouseholdSeed {
        kind: HouseholdKind::Ordinary,
        principal_id: FinalDemandPrincipalId::from_bytes([tag; 32]),
        subject: StableElementKey::Node {
            scenario: "forces-test".into(),
            local_name: format!("household-{tag}"),
        },
        location: location(county),
        persons,
        households: 1,
        template: HouseholdTemplateId(0),
        opening_stock: vec![],
        opening_cash: Currency::from_micro_units(0),
    });
}

#[test]
fn the_federal_force_takes_michigans_share_of_the_nations_persons_rounded_down() {
    let mut opening = city_pd_tests::empty_opening();
    assert!(
        forces::michigan_share(&opening, 37_083).is_err(),
        "no persons"
    );
    households(&mut opening, "26163", 3);
    households(&mut opening, "26125", 1);
    households(&mut opening, "17031", 96);
    // 37,083 × 4 ÷ 100 = 1,483.32.
    assert_eq!(forces::michigan_share(&opening, 37_083), Ok(1483));
    let mut abroad = opening.clone();
    abroad.households.push(EconomicHouseholdSeed {
        location: "foreign:canada".parse().expect("a foreign location"),
        persons: 1_000,
        ..abroad.households[0].clone()
    });
    assert_eq!(
        forces::michigan_share(&abroad, 37_083),
        Ok(1483),
        "persons abroad are outside the nation"
    );
    let mut illinois = city_pd_tests::empty_opening();
    households(&mut illinois, "17031", 5);
    assert!(
        forces::michigan_share(&illinois, 37_083).is_err(),
        "no Michigan persons"
    );
}

fn national_catalog() -> CapturedEconomicCatalog {
    CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_0347_0001)),
    )
    .expect("the national game captures")
}

#[test]
fn the_national_game_carries_both_forces_and_a_reopen_rebuilds_them() {
    let catalog = national_catalog();
    let forces = catalog.state_forces().expect("both forces assemble");
    let city_pd = catalog.city_pd_config().expect("City PD").clone();
    let state = forces.state_police.expect("the state force");
    let federal = forces.federal.expect("the federal force");
    assert_eq!(state.kind, ForceKind::StatePolice);
    assert_eq!(state.positions, 3856, "Observed: the MSP's FY2024-25 FTE");
    assert_eq!(state.jurisdiction, ForceJurisdiction::State(*b"26"));
    assert_eq!(federal.jurisdiction, ForceJurisdiction::Nation);
    assert_eq!(
        federal.positions,
        forces::michigan_share(catalog.opening(), 37_083).expect("a share"),
        "Derived: Michigan's share of the FBI's positions"
    );
    assert!(
        (900..=1_400).contains(&federal.positions),
        "about 3 % of the nation, got {}",
        federal.positions
    );
    for force in [state, federal] {
        assert_eq!(force.validate(), Ok(()));
        assert_eq!(force.hours_per_position, 160);
        assert_eq!(
            force.payroll_micros,
            i128::from(force.positions) * 160 * force.hourly_wage_micros,
            "the payroll is exact in micros"
        );
        assert_ne!(force.actor_id, city_pd.actor_id);
        assert_ne!(
            force.payroll_site_account_id,
            city_pd.payroll_site_account_id
        );
        let detention = force.detention.expect("authored detention terms");
        assert_eq!(detention.price.hours, 8);
        assert_eq!(
            detention.price.money_micros,
            8 * force.hourly_wage_micros,
            "eight force hours at the force's own wage"
        );
    }
    assert!(state
        .detention
        .and_then(|d| d.support_hourly_micros)
        .is_some());
    assert!(federal
        .detention
        .and_then(|d| d.support_hourly_micros)
        .is_none());
    assert_ne!(state.actor_id, federal.actor_id);

    let foundation = catalog
        .create_foundation(
            ReplaySessionId::try_from("national/forces").expect("session identity"),
            ReplaySeed::new(347),
        )
        .expect("the national game founds");
    assert_eq!(foundation.forces, forces, "admission recomputes the forces");
    let reopened = foundation
        .reconstruct_captured()
        .expect("the foundation reconstructs from its captured parts");
    assert_eq!(
        reopened.forces, forces,
        "a reopen rebuilds the same settings"
    );
    assert_eq!(
        reopened.register.city_pd().map(|pd| &pd.config),
        Some(&city_pd),
        "City PD's configuration is the one captured"
    );
    let session = reopened.into_session().expect("a session");
    assert_eq!(session.forces(), &forces, "the forces reach the tick");
}

#[test]
fn the_ten_trade_national_scenario_carries_both_forces_at_its_one_wage() {
    let catalog = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_catalog_input(),
        CampaignId::from_uuid(Uuid::from_u128(0x0026_0347_0002)),
    )
    .expect("the ten-trade national scenario captures");
    let forces = catalog.state_forces().expect("both forces assemble");
    let city_pd = catalog.city_pd_config().expect("City PD");
    for force in [forces.state_police, forces.federal] {
        let force = force.expect("the scenario authors the force");
        assert_eq!(force.validate(), Ok(()));
        assert_eq!(
            force.hourly_wage_micros, city_pd.hourly_wage_micros,
            "under one scenario wage every force is paid it"
        );
    }
}
