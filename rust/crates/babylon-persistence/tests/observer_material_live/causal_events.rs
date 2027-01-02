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
use babylon_persistence::{CampaignNames, CausalEventError};
use babylon_practice_contract::{
    CausalEvent, DecisionKind, EarlierEvent, EventActor, EventCause, EventCost, EventKind,
    EventTarget, OrganizerAllocation, OrganizerMeetingOrder, PeriodEvents, PeriodEventsError,
};
use postgres::{NoTls, Transaction};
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
    let names = observer
        .campaign_names(campaign)
        .expect("the campaign's names are stored with its founding");
    for event in read
        .events
        .iter()
        .filter(|event| event.kind == EventKind::Act)
    {
        assert_named(&names, event);
    }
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
    assert_eq!(
        known.campaign_names(campaign),
        Err(CausalEventError::Authority),
        "so are the names of everybody who can act"
    );

    assert_tampered_json_is_refused(&target, &observer, campaign);
}

/// Every act names its actor and its target, and the campaign holds a name for each.
fn assert_named(names: &CampaignNames, act: &CausalEvent) {
    let actor = act.actor.expect("an act has an actor");
    // The owners of a workplace that no company owns go by its name.
    let name = match actor {
        EventActor::Business(site) => names.site(site),
        EventActor::Organization(_) | EventActor::StateApparatus(_) => names.actor(actor),
    };
    assert!(name.is_some(), "{actor:?} has no name");
    match act.target.expect("an act has a target") {
        EventTarget::Actor(actor) => {
            assert!(names.actor(actor).is_some(), "{actor:?} has no name");
        }
        EventTarget::Member { organization, .. } => assert!(
            names
                .actor(EventActor::Organization(organization))
                .is_some(),
            "organization {organization} has no name"
        ),
        EventTarget::Workplace { site_id, unit_id } => assert!(
            names.workplace(site_id, unit_id).is_some(),
            "workplace {site_id:02x?} has no name"
        ),
        EventTarget::Households => {}
    }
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

/// A period-2 outcome whose only cause is `cited`, an event given as period 1's.
fn second_period_citing(cited: &CausalEvent) -> PeriodEvents {
    let outcome = CausalEvent {
        kind: EventKind::Outcome,
        actor: None,
        cell: None,
        practice: None,
        target: None,
        site: None,
        causes: vec![EventCause::Event(cited.event_id())],
        draws: vec![],
        writes: vec!["organizer/ContactCompleted".to_owned()],
        cost: EventCost::default(),
        period: 2,
        ordinal: 0,
    };
    let earlier = EarlierEvent {
        id: cited.event_id(),
        period: cited.period,
    };
    PeriodEvents::try_new_citing(2, [earlier], vec![outcome], vec![])
        .expect("an outcome of an act given as an earlier period's")
}

fn stored_second_period_rows(tx: &mut Transaction<'_>, campaign: CampaignId) -> i64 {
    tx.query_one(
        "SELECT pg_catalog.count(*) FROM babylon_state.causal_event_v1 \
         WHERE campaign_id=$1 AND resolve_tick=2",
        &[campaign.as_uuid()],
    )
    .expect("the test database counts the period's rows")
    .get(0)
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime and qualified statewide sources"]
fn a_period_citing_an_earlier_event_that_is_not_stored_is_refused() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0381_0002));
    commit_one_ordered_period(&target, campaign);
    let observer = ObserverEconomyReader::connect(
        &target.login("babylon_observer", "earliercauses"),
        ObserverVisibility::FullObserver,
    )
    .expect("the observer credential is admitted");
    let stored_act = observer
        .committed_period_events(campaign, 1)
        .expect("the committed period's events read back")
        .events
        .first()
        .expect("the order wrote an act")
        .clone();
    // The same act by another organization: an event no period stored.
    let absent_act = CausalEvent {
        actor: Some(EventActor::Organization(u64::MAX)),
        ..stored_act.clone()
    };
    assert_ne!(absent_act.event_id(), stored_act.event_id());

    let mut writer = target
        .writer
        .connect(NoTls)
        .expect("the test database accepts the connection");
    let mut tx = writer
        .transaction()
        .expect("the test database opens the transaction");
    assert_eq!(
        babylon_persistence::insert_period_events(
            &mut tx,
            campaign,
            2,
            &[7; 32],
            &second_period_citing(&absent_act),
        ),
        Err(CausalEventError::EarlierCauseAbsent(absent_act.event_id())),
        "a cause that names an event no earlier period stored refuses the commit"
    );
    assert_eq!(
        stored_second_period_rows(&mut tx, campaign),
        0,
        "the refusal comes before any row of the period"
    );
    assert_eq!(
        babylon_persistence::insert_period_events(
            &mut tx,
            campaign,
            2,
            &[7; 32],
            &second_period_citing(&stored_act),
        ),
        Ok(()),
        "a cause that names a stored event of an earlier period is admitted"
    );
    assert_eq!(
        stored_second_period_rows(&mut tx, campaign),
        1,
        "the admitted period stores its event"
    );
    let other = CampaignId::from_uuid(Uuid::from_u128(0x0381_0003));
    assert_eq!(
        babylon_persistence::insert_period_events(
            &mut tx,
            other,
            2,
            &[7; 32],
            &second_period_citing(&stored_act),
        ),
        Err(CausalEventError::EarlierCauseAbsent(stored_act.event_id())),
        "an event another campaign stored does not answer for this one"
    );
    tx.rollback()
        .expect("the test database rolls the unmarked period back");
}
