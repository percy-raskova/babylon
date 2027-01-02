//! The organizer's facts of a workplace whose process has stepped along its mechanization range (PER-388): the
//! hours it performed are its batches at the step it stood at through the period.

use babylon_material_circuit::{
    CommodityKind, IndustryFrontier, MaterialCatalog, ProcessTechnique, ProductionCommitment,
};
use babylon_practice_contract::{
    OrganizerConfig, OrganizerPartner, OrganizerPartnerPolicy, OrganizerTimeBindingMode,
    ORGANIZER_SCHEMA_VERSION,
};

use super::register;

#[allow(
    dead_code,
    reason = "the equipment order world also supports tests this file does not run"
)]
#[path = "../../../babylon-material-circuit/tests/equipment_orders/support.rs"]
mod support;

use support::{Rules, World};

/// An organizer whose workplace is the world's buyer's process.
fn organizer() -> OrganizerConfig {
    let partner = |actor_id: u64, authority: u8| OrganizerPartner {
        actor_id,
        authority_id: [authority; 16],
        label: format!("Fixture partner {actor_id}"),
        policy: OrganizerPartnerPolicy::Participate,
        permits_work_report: true,
        permits_maintenance_report: false,
    };
    OrganizerConfig {
        prisons: None,
        doctrine: None,
        election: None,
        agitation: None,
        dues: None,
        organization: None,
        strike: None,
        hearing: None,
        review: None,
        schema_version: ORGANIZER_SCHEMA_VERSION,
        collection: None,
        campaign_id: [3; 16],
        controlled_actor_id: 101,
        input_authority_id: [8; 16],
        organization_label: "Fixture organizing collective".to_owned(),
        workplace_id: 104,
        workplace_process_id: support::process().as_bytes(),
        workplace_label: "Fixture workplace".to_owned(),
        workplace_partner: partner(102, 9),
        neighborhood_partner: partner(103, 10),
        participants: vec![],
        time_binding: OrganizerTimeBindingMode::FixedTimeControl,
        aid_bindings: vec![],
        county_workplaces: Vec::new(),
        county_landlords: Vec::new(),
        faction: None,
        county_lender: None,
        county_doors: None,
        inquiry_hours: 12,
        contact_hours: 8,
        partner_response_hours: 2,
        initial_agreement_through_period: 3,
        contact_renewal_periods: 2,
        content_digest: [5; 32],
        initial_observations: vec![],
    }
}

/// The catalog with each unit of its goods a kilogram, as the organizer's report counts whole kilograms.
fn in_kilograms(catalog: MaterialCatalog) -> MaterialCatalog {
    let mut definition = catalog.into_definition();
    for row in &mut definition.commodities {
        if let CommodityKind::Storable { grams_per_unit } = &mut row.kind {
            *grams_per_unit = 1_000;
        }
    }
    MaterialCatalog::try_new(definition).expect("the catalog in kilograms")
}

#[test]
fn organizer_facts_count_stepped_hours() {
    // One machine with one batch of service left makes one batch of ten hours at step 0, of nine at step 1.
    for (step, hours) in [(0, 10), (1, 9)] {
        let mut world = World::new(1_000);
        world.batch_hours = 10;
        world.service_left = Some(1);
        world.rules = Rules {
            mechanize: true,
            ..Rules::default()
        };
        let mut opening = support::staffed(world.state(), 100);
        let position = &mut opening.capacity_reservations.equipment;
        position.techniques = (step > 0)
            .then_some(ProcessTechnique {
                process_id: support::process(),
                step,
                pending: false,
                machine_factor_ppb: 888_888_888,
                pending_machine_factor_ppb: 0,
            })
            .into_iter()
            .collect();
        position.frontiers = (step > 0)
            .then_some(IndustryFrontier {
                definition_id: support::definition(),
                open_steps: step,
                built_since_open: 0,
            })
            .into_iter()
            .collect();
        opening.production_commitments.push(ProductionCommitment {
            process_id: support::process(),
            site_id: support::buyer(),
            period: 1,
            planned_batches: 1,
        });
        let catalog = world.catalog();
        let transition = babylon_material_circuit::advance_material_circuit(&catalog, &opening)
            .expect("the close");
        assert_eq!(transition.production[0].produced_batches, 1, "step {step}");
        let facts = register::organizer_workplace_facts(
            &organizer(),
            &in_kilograms(catalog),
            &opening,
            &transition,
        )
        .expect("the organizer's facts");
        assert_eq!(facts.performed_labor_hours, hours, "step {step}");
        assert_eq!(facts.output_kg, 1, "step {step}");
    }
}
