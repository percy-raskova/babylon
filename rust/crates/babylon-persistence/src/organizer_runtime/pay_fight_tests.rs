//! The pay fight's switch on the captured national campaign (ADR323, PER-371): the organization can call a
//! stoppage only at its own member's workplace, and only in a world that weighs the pay fight.

use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_material_circuit::{LaborCompensation, SiteId, UnitId};
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerCommitment,
    OrganizerStrikeTerms,
};
use babylon_tick::material_replay::MaterialReplaySession;
use babylon_tick::material_world::PayFightRegister;
use uuid::Uuid;

use crate::economic_catalog::{self, CapturedEconomicCatalog, SourceArtifactKind};
use crate::identity::CampaignId;
use crate::state_storage::{
    decode_admitted_with_resolver, encode_register_with_opening, OpeningRegister, TypedLookup,
};

type Session = MaterialReplaySession<HypergraphStore>;

fn campaign() -> CampaignId {
    CampaignId::from_uuid(Uuid::from_u128(0x0026_1632_3711))
}

/// The game's country, with the pay fight's weighings switched on where asked.
fn game(weighs: bool) -> CapturedEconomicCatalog {
    let mut input = economic_catalog::national_game_catalog_input();
    if weighs {
        let duration = input.duration;
        let mut defines = input
            .sources
            .iter()
            .find(|source| source.kind() == SourceArtifactKind::NationalGamePolicy)
            .expect("the game's defines")
            .bytes()
            .to_vec();
        // The game's defines end in `[economy_adjustment]`, where the switch is written.
        defines.extend_from_slice(b"pay_fight_weighings = true\n");
        input = economic_catalog::national_catalog_input_for(&defines)
            .expect("the defines with the switch parse");
        input.duration = duration;
    }
    CapturedEconomicCatalog::capture_national_campaign(input, campaign())
        .expect("the national campaign captures")
}

#[test]
fn the_organization_calls_only_at_its_members_workplace_and_only_where_the_fight_is_weighed() {
    let shipped = game(false);
    assert_eq!(
        shipped.organizer_config().and_then(|config| config.strike),
        None,
        "the shipped game offers no call"
    );
    assert_eq!(shipped.initial_pay_fight(), None);
    let weighed = game(true);
    let config = weighed
        .organizer_config()
        .expect("the campaign's organizer");
    let terms: OrganizerStrikeTerms = config.strike.expect("a world that weighs offers the call");
    let opening = weighed.opening();
    let donor = opening
        .employment
        .iter()
        .filter(|term| {
            (term.site_id, term.unit_id)
                == (
                    SiteId::from_bytes(terms.site_id),
                    UnitId::from_bytes(terms.unit_id),
                )
        })
        .collect::<Vec<_>>();
    assert!(
        !donor.is_empty(),
        "the call stands at a workplace where the organization's member works"
    );
    assert!(donor
        .iter()
        .all(|term| matches!(term.compensation, LaborCompensation::Wage(_))));
    assert_eq!(
        weighed.initial_pay_fight(),
        Some(PayFightRegister::opening())
    );
}

fn accepted(session: &Session, choice: OrganizerChoice) -> OrganizerCommitment {
    let config = session.material().organizer_config().expect("organizer");
    let state = session.material().organizer_state().expect("state");
    babylon_practice_contract::admit_organizer(
        config,
        state,
        &OrganizerCommand {
            allocation: OrganizerAllocation::None,
            campaign_id: config.campaign_id,
            actor_id: config.controlled_actor_id,
            authority_id: config.input_authority_id,
            expected_period: state.period,
            content_digest: config.content_digest,
            resource_digest: babylon_practice_contract::organizer_resource_digest()
                .expect("the resource digest"),
            nonce: [11; 16],
            choice,
        },
    )
    .expect("the organizer's choice is admitted")
}

#[test]
#[ignore = "PER-371: builds the twelve-trade national foundation and closes a period, about a minute and a half"]
fn the_national_close_weighs_the_organizers_call_and_the_register_is_stored_whole() {
    let catalog = game(true);
    let terms = catalog
        .organizer_config()
        .and_then(|config| config.strike)
        .expect("the call's terms");
    let live = catalog
        .create_foundation(
            ReplaySessionId::try_from("pay-fight/national").expect("session identity"),
            ReplaySeed::new(319),
        )
        .expect("the foundation")
        .into_session()
        .expect("the session");
    let opening = live.material();
    assert!(opening
        .canonical_bytes()
        .starts_with(b"babylon.material-world-register.pf\0"));
    let authority = OpeningRegister::from_opening(opening).expect("the store walks the opening");
    let commitment = accepted(&live, OrganizerChoice::CallStrike { asked_steps: 1 });
    let actions = babylon_practice_contract::organizer_action_batch(
        opening.organizer_config().expect("organizer"),
        opening.organizer_state().expect("state"),
        Some(&commitment),
        live.graph_session().session_identity().clone(),
    )
    .expect("the organizer's actions");
    let candidate = live
        .prepare_advance_with_organizer(&actions, Some(&commitment))
        .expect("the period closes");
    let closed = candidate.material().register();
    assert!(closed
        .organizer_state()
        .is_some_and(|state| state.strike_call.is_some()));
    let section = closed.pay_fight().expect("the section");
    assert!(section.book().asks().contains_key(&(
        SiteId::from_bytes(terms.site_id),
        UnitId::from_bytes(terms.unit_id)
    )));
    let encoded = encode_register_with_opening(&authority, closed, authority.lookup())
        .expect("the store encodes the close");
    let mut entries = authority.lookup().entries().to_vec();
    entries.extend_from_slice(&encoded.lookup_delta);
    let lookup = TypedLookup::from_entries(entries).expect("the lookup with the close's entries");
    let read = decode_admitted_with_resolver(
        live.catalog(),
        &authority,
        &encoded.package,
        &lookup,
        [0; 32],
        Some(live.graph_session().stable_resolver()),
    )
    .expect("the store reads the close back");
    assert_eq!(read.canonical_bytes(), closed.canonical_bytes());
    assert_eq!(read.pay_fight(), Some(section));
}
