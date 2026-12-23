use super::CampaignActor;
use crate::material_runtime::MaterialRuntimeError;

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
