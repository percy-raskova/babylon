use super::CampaignActor;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::material_runtime::MaterialRuntimeError;
use babylon_practice_contract as practice_contract;
use practice_contract::OrganizerStrikeTerms;
use std::collections::BTreeMap;
use uuid::Uuid;

fn actor(id: u64, name: &str) -> CampaignActor {
    CampaignActor::organization(id, name)
}

#[test]
fn an_actor_listed_twice_has_one_row_and_two_actors_never_share_an_id() {
    let twice = vec![actor(9, "Aid"), actor(2, "Committee"), actor(9, "Aid")];
    assert_eq!(
        super::in_id_order(twice).expect("one actor, listed twice"),
        [actor(2, "Committee"), actor(9, "Aid")]
    );
    for other in [actor(9, "Another"), CampaignActor::agency(9, "Aid")] {
        assert!(matches!(
            super::in_id_order(vec![actor(9, "Aid"), other]),
            Err(MaterialRuntimeError::FoundationMismatch)
        ));
    }
}

#[test]
fn a_row_reads_back_as_its_actor_and_no_other_spelling_does() {
    for written in [
        actor(2_616_301, "Collective"),
        CampaignActor::agency(94, "City PD"),
    ] {
        let (id, kind) = written.columns().expect("an actor with a row");
        assert_eq!(
            CampaignActor::of_columns(&id, kind, written.name.clone()),
            Some(written)
        );
    }
    for (id, kind) in [
        ("0", "organization"),
        ("094", "organization"),
        ("+94", "organization"),
        ("94", "business"),
    ] {
        assert_eq!(CampaignActor::of_columns(id, kind, "Name".into()), None);
    }
}

/// The register names every jail and prison under the workplace that an order to send hours there is done to.
#[test]
fn an_order_to_a_prison_is_done_to_a_workplace_the_register_names() {
    let game = economic_catalog::national_game_catalog_input();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0026_1631_7036));
    let captured = CapturedEconomicCatalog::capture_national_campaign(game, campaign)
        .expect("the game captures");
    let organizer = captured.organizer_config().expect("the organizer");
    let prisons = organizer.prisons.as_ref().expect("the game holds prisons");
    let mut named = super::workplaces_of(organizer);
    let register: BTreeMap<_, _> = named
        .iter()
        .map(|row| (row.key(), row.name.as_str()))
        .collect();
    for (prison, name) in (1..).zip(&prisons.names) {
        let OrganizerStrikeTerms { site_id, unit_id } = practice_contract::prison_workplace(prison);
        assert_eq!(register.get(&(site_id, unit_id)), Some(&name.as_str()));
    }
    let rows = named.len();
    named.dedup_by_key(|row| row.key());
    assert_eq!(named.len(), rows, "no two workplaces share a row");
}
