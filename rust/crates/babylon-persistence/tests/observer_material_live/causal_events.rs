//! A committed organizer period's causal events cross the marker transaction and come
//! back to the full observer with every identity re-verified (PER-381).
use super::support;
use super::support::DisposableTarget;
use crate::CampaignId;
use crate::DurableMaterialRuntime;
use crate::MichiganContentPreset;
use crate::MichiganDeliveryPreset;
use crate::ObserverEconomyReader;
use crate::ObserverVisibility;
use babylon_persistence::michigan_material::MichiganMaterialCatalog;
use babylon_persistence::runtime_session::{
    OrganizerChoice, OrganizerCommand, OrganizerCommitment,
};
use babylon_persistence::CausalEventError;
use babylon_practice_contract::{
    DecisionKind, EventActor, EventCause, EventKind, OrganizerAllocation, OrganizerMeetingOrder,
    PeriodEventsError,
};
use postgres::NoTls;
use std::path::Path;
use uuid::Uuid;

fn reinforce(runtime: &DurableMaterialRuntime) -> OrganizerCommand {
    let snapshot = runtime
        .organizer_snapshot()
        .expect("the fixture snapshot builds");
    OrganizerCommand {
        allocation: OrganizerAllocation::None,
        meeting: OrganizerMeetingOrder::default(),
        campaign_id: *runtime.campaign_id().canonical_bytes(),
        actor_id: snapshot.view.actor_id,
        authority_id: snapshot.view.authority_id,
        expected_period: snapshot.view.period,
        content_digest: snapshot.view.content_digest,
        resource_digest: snapshot.view.resource_digest,
        nonce: [5; 16],
        choice: OrganizerChoice::Reinforce,
    }
}

/// Create a Wayne campaign, admit one order and commit the period it resolves in.
fn commit_one_ordered_period(
    target: &DisposableTarget,
    campaign: CampaignId,
) -> OrganizerCommitment {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/scenarios/michigan/defines.toml");
    let catalog =
        MichiganMaterialCatalog::load_for_preset(&path, MichiganDeliveryPreset::OrganizeInWayne)
            .expect("the preset content loads");
    let foundation = MichiganContentPreset::OrganizeInWayne
        .create_foundation_for_campaign(&catalog, campaign)
        .expect("the authored catalog builds the campaign foundation");
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign, foundation)
        .expect("the test database creates the fixture campaign");
    babylon_persistence::install_reader_role(&target.writer)
        .expect("the test database installs the reader role");
    babylon_persistence::observer_reader::provision_observer_role(&target.writer)
        .expect("the test database provisions the observer role");
    let accepted = runtime
        .submit_organizer_command(&reinforce(&runtime))
        .expect("the organizer order is admitted");
    support::advance_material_period(&mut runtime);
    accepted
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime and qualified statewide sources"]
fn committed_organizer_events_read_back_only_to_the_full_observer() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0381_0001));
    let accepted = commit_one_ordered_period(&target, campaign);
    let observer = ObserverEconomyReader::connect(
        &target.login("babylon_observer", "causalevents"),
        ObserverVisibility::FullObserver,
    )
    .expect("the observer credential is admitted");

    let read = observer
        .committed_period_events(campaign, 1)
        .expect("the committed period's events read back");
    let marker: Vec<u8> = target
        .writer
        .connect(NoTls)
        .expect("the test database accepts the connection")
        .query_one(
            "SELECT tick_content_hash FROM babylon_state.tick_commit \
             WHERE campaign_id=$1 AND resolve_tick=1",
            &[campaign.as_uuid()],
        )
        .expect("the period has its marker")
        .get(0);
    assert_eq!(
        read.tick_content_hash[..],
        marker[..],
        "the events are bound to the marker"
    );
    let act = read.events.first().expect("the order wrote an act");
    assert_eq!(act.kind, EventKind::Act, "the record opens with the act");
    assert!(
        matches!(act.actor, Some(EventActor::Organization(_))),
        "the organizer decided"
    );
    assert_eq!(
        act.causes,
        vec![EventCause::Decision(accepted.commitment_id)],
        "the accepted order is the act's root cause"
    );
    babylon_practice_contract::validate_event_dag(&read.events)
        .expect("the stored record is still a causal record");

    let decision = observer
        .committed_event_decision(campaign, accepted.commitment_id)
        .expect("the order's body is stored by its digest");
    assert_eq!(
        decision.first_period, 1,
        "the period that named it stored it"
    );
    assert_eq!(decision.decision.kind, DecisionKind::OrganizerCommitment);
    assert_eq!(
        decision.decision.body_json,
        serde_json::to_vec(&accepted).expect("a commitment serializes"),
        "the body is the accepted order"
    );
    assert_eq!(
        observer.committed_event_decision(campaign, [0; 32]),
        Err(CausalEventError::DecisionAbsent),
        "an unnamed digest has no body"
    );
    assert_eq!(
        observer.committed_period_events(campaign, 2),
        Err(CausalEventError::PeriodAbsent),
        "an uncommitted period has no events"
    );

    let known = ObserverEconomyReader::connect(
        &target.login("babylon_reader", "causalpreview"),
        ObserverVisibility::KnownPreview,
    )
    .expect("the reader credential is admitted");
    assert_eq!(
        known.committed_period_events(campaign, 1),
        Err(CausalEventError::Authority),
        "events are full-view data"
    );

    assert_tampered_json_is_refused(&target, &observer, campaign);
}

/// Change one stored event's JSON behind the writer's back.
fn assert_tampered_json_is_refused(
    target: &DisposableTarget,
    observer: &ObserverEconomyReader,
    campaign: CampaignId,
) {
    let mut writer = target
        .writer
        .connect(NoTls)
        .expect("the test database accepts the connection");
    writer
        .execute(
            "UPDATE babylon_state.causal_event_v1 \
             SET event_json = pg_catalog.convert_to(pg_catalog.replace( \
                 pg_catalog.convert_from(event_json,'UTF8'),'\"period\":1','\"period\":01'),'UTF8') \
             WHERE campaign_id=$1 AND resolve_tick=1 AND ordinal=0",
            &[campaign.as_uuid()],
        )
        .expect("the test database applies the tamper");
    assert_eq!(
        observer.committed_period_events(campaign, 1),
        Err(CausalEventError::Stored(PeriodEventsError::IdMismatch)),
        "a stored event whose JSON changed is refused"
    );
}
