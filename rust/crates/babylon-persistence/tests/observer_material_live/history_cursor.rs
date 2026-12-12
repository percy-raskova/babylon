//! A warm read cannot hide corrupt material outside its two current endpoints.
use super::{
    CampaignId, DisposableTarget, DurableMaterialRuntime, MichiganContentPreset,
    MichiganDeliveryPreset, NoTls, ObserverEconomyError, ObserverEconomyReader, ObserverVisibility,
    Uuid,
};
use babylon_persistence::michigan_material::MichiganMaterialCatalog;
use babylon_persistence::observer_reader::{
    CommittedMaterialObservation, ObserverEconomySnapshot, ObserverMaterialCursor,
};
use babylon_tick::material_world::MaterialWorldRegister;
use postgres::Client;

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime and committed material ticks"]
#[allow(
    clippy::too_many_lines,
    reason = "`cached_history_refuses_earlier_receipt_corruption_and_preserves_the_cursor` keeps one authored boundary's fixture and assertions together"
)]
fn cached_history_refuses_earlier_receipt_corruption_and_preserves_the_cursor() {
    let mut target = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0034_3261_6344));
    let catalog = MichiganMaterialCatalog::from_defines_toml(include_str!(
        "../../../../../content/scenarios/michigan/defines.toml"
    ))
    .expect("the authored input admits the derived value");
    let foundation = MichiganContentPreset::new_campaign(MichiganDeliveryPreset::Standard)
        .create_foundation(&catalog)
        .expect("the authored catalog builds the foundation");
    let mut runtime = DurableMaterialRuntime::create(&target.writer, campaign, foundation)
        .expect("the test database creates the fixture campaign");
    // A save without history checkpoints: every cold read replays from the founding. With them a
    // cold read starts at the checkpoint (`a_cold_read_from_a_checkpoint_is_the_replayed_read`).
    runtime.stop_storing_history_checkpoints();
    super::provision_observer_role(&target.writer)
        .expect("the test database provisions the observer role");
    let observer_config = target.login("babylon_observer", "prefix");
    let observer =
        ObserverEconomyReader::connect(&observer_config, ObserverVisibility::FullObserver)
            .expect("the test database accepts the connection");
    for _ in 0..4 {
        super::advance_material_period(&mut runtime);
    }
    let mut cursor = None;
    let healthy = observer
        .snapshot_with_cursor(campaign, 4, &mut cursor)
        .expect("the fixture snapshot carries its cursor");
    let mut complete_cursor = None;
    let complete = observer
        .committed_material_observation_with_cursor(campaign, 4, &mut complete_cursor)
        .expect("the fixture call `committed_material_observation_with_cursor` succeeds for the authored inputs");
    assert_owned_register(complete_cursor.as_ref(), runtime.session().material());
    let owned_register_address = register_address(complete_cursor.as_ref());
    let repeated = observer
        .committed_material_observation_with_cursor(campaign, 4, &mut complete_cursor)
        .expect("the fixture call `committed_material_observation_with_cursor` succeeds for the authored inputs");
    assert_complete_observations_equal(&complete, &repeated);
    assert_eq!(
        owned_register_address,
        register_address(complete_cursor.as_ref())
    );
    assert!(complete
        .accounting
        .receipts
        .shares_allocation(&repeated.accounting.receipts));
    // Retained history must survive expiry of its weak foundation owner. The
    // new capability captures and admits the foundation again before reuse.
    drop(observer);
    let observer =
        ObserverEconomyReader::connect(&observer_config, ObserverVisibility::FullObserver)
            .expect("the test database accepts the connection");
    assert_eq!(
        cursor
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .completed_tick(),
        4
    );
    let mut writer = target
        .writer
        .connect(NoTls)
        .expect("the test database accepts the connection");
    let original: Vec<u8> = writer.query_one(
        "SELECT receipt_storage_bytes FROM babylon_state.material_tick_v3 WHERE campaign_id=$1 AND resolve_tick=1",
        &[campaign.as_uuid()],
    ).expect("the seeded row is present exactly once").get(0);
    let mut corrupted = original.clone();
    corrupted.push(0);
    let update = "UPDATE babylon_state.material_tick_v3 SET receipt_storage_bytes=$2 WHERE campaign_id=$1 AND resolve_tick=1";
    assert_eq!(
        writer
            .execute(update, &[campaign.as_uuid(), &corrupted])
            .expect("the test database applies the setup statement"),
        1
    );
    let cold = observer.snapshot(campaign, 4);
    let warm = observer.snapshot_with_cursor(campaign, 4, &mut cursor);
    let complete_refusal =
        observer.committed_material_observation_with_cursor(campaign, 4, &mut complete_cursor);
    // Restore exact owned bytes before any assertion or cleanup can stop the test.
    assert_eq!(
        writer
            .execute(update, &[campaign.as_uuid(), &original])
            .expect("the test database applies the setup statement"),
        1
    );
    assert_eq!(
        cursor
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .completed_tick(),
        4
    );
    assert_eq!(
        complete_cursor
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .completed_tick(),
        4
    );
    assert_eq!(
        owned_register_address,
        register_address(complete_cursor.as_ref())
    );
    let restored = observer
        .snapshot_with_cursor(campaign, 4, &mut cursor)
        .expect("the fixture snapshot carries its cursor");
    assert_eq!(restored, healthy);
    super::advance_material_period(&mut runtime);
    let next = observer
        .snapshot_with_cursor(campaign, 5, &mut cursor)
        .expect("the fixture snapshot carries its cursor");
    assert_eq!(
        next,
        observer
            .snapshot(campaign, 5)
            .expect("the fixture captures a consistent snapshot")
    );
    let next_complete = observer
        .committed_material_observation_with_cursor(campaign, 5, &mut complete_cursor)
        .expect("the fixture call `committed_material_observation_with_cursor` succeeds for the authored inputs");
    let cold_complete = observer.committed_material_observation(campaign, 5).expect(
        "the fixture call `committed_material_observation` succeeds for the authored inputs",
    );
    assert_complete_observations_equal(&next_complete, &cold_complete);
    assert_owned_register(complete_cursor.as_ref(), runtime.session().material());
    assert_eq!(
        cursor
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .completed_tick(),
        5
    );
    drop(writer);
    drop(observer);
    drop(runtime);
    drop(target);
    assert_history_refusals(&cold, &warm, &complete_refusal);
}

fn assert_history_refusals(
    cold: &Result<ObserverEconomySnapshot, ObserverEconomyError>,
    warm: &Result<ObserverEconomySnapshot, ObserverEconomyError>,
    complete_refusal: &Result<CommittedMaterialObservation, ObserverEconomyError>,
) {
    assert!(
        matches!(cold, Err(ObserverEconomyError::InvalidProjection)),
        "the same earlier corrupt receipt must refuse cold admission"
    );
    assert!(
        matches!(warm, Err(ObserverEconomyError::InvalidProjection)),
        "cached P4 must freshly authenticate P1 outside its current/prior endpoints"
    );
    assert!(matches!(
        complete_refusal,
        Err(ObserverEconomyError::InvalidProjection)
    ));
}

fn assert_complete_observations_equal(
    left: &CommittedMaterialObservation,
    right: &CommittedMaterialObservation,
) {
    assert_eq!(left.snapshot, right.snapshot);
    assert_eq!(left.accounting, right.accounting);
    assert_eq!(left.production_evidence, right.production_evidence);
}

fn assert_owned_register(
    cursor: Option<&ObserverMaterialCursor>,
    expected: &MaterialWorldRegister,
) {
    assert_eq!(
        cursor
            .expect("the fixture session returns its cursor")
            .current_register()
            .expect("the fixture call `current_register` succeeds for the authored inputs"),
        expected
    );
}

fn register_address(cursor: Option<&ObserverMaterialCursor>) -> *const MaterialWorldRegister {
    std::ptr::from_ref(
        cursor
            .expect("the fixture session returns its cursor")
            .current_register()
            .expect("the fixture call `current_register` succeeds for the authored inputs"),
    )
}

/// A cold read starts from the history checkpoint stored with its period and reads exactly what a
/// replay from the founding reads: the same game stored without checkpoints, and a cursor carried
/// from the founding period by period, give the same snapshot bytes at every period. A changed or
/// missing checkpoint is refused, never replayed around. A reopened campaign keeps storing them;
/// one saved without them never starts.
#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime and committed material ticks"]
#[allow(
    clippy::too_many_lines,
    reason = "two campaigns of one game, their reads, refusals and reopening stay together"
)]
fn a_cold_read_from_a_checkpoint_is_the_replayed_read() {
    let mut target = DisposableTarget::create();
    let checkpointed = CampaignId::from_uuid(Uuid::from_u128(0x0410_0000_0001));
    let replayed = CampaignId::from_uuid(Uuid::from_u128(0x0410_0000_0002));
    let catalog = MichiganMaterialCatalog::from_defines_toml(include_str!(
        "../../../../../content/scenarios/michigan/defines.toml"
    ))
    .expect("the authored input admits the derived value");
    let foundation = || {
        MichiganContentPreset::new_campaign(MichiganDeliveryPreset::Standard)
            .create_foundation(&catalog)
            .expect("the authored catalog builds the foundation")
    };
    let digest = foundation().digest();
    let mut runtime = DurableMaterialRuntime::create(&target.writer, checkpointed, foundation())
        .expect("the test database creates the fixture campaign");
    let mut old = DurableMaterialRuntime::create(&target.writer, replayed, foundation())
        .expect("the test database creates the fixture campaign");
    assert!(runtime.stores_history_checkpoints());
    old.stop_storing_history_checkpoints();
    for period in 1..=5 {
        super::advance_material_period(&mut runtime);
        super::advance_material_period(&mut old);
        assert_eq!(
            runtime
                .session()
                .current_world_hash()
                .expect("the committed session publishes a world hash"),
            old.session()
                .current_world_hash()
                .expect("the committed session publishes a world hash"),
            "period {period}: storing checkpoints leaves the game's world alone"
        );
        assert_eq!(
            runtime
                .tail()
                .map(|tail| tail.tick_content_hash().as_bytes().to_vec()),
            old.tail()
                .map(|tail| tail.tick_content_hash().as_bytes().to_vec()),
            "period {period}: and its content hash"
        );
    }
    let mut writer = target
        .writer
        .connect(NoTls)
        .expect("the test database accepts the connection");
    assert_eq!(stored_checkpoints(&mut writer, checkpointed), 5);
    assert_eq!(stored_checkpoints(&mut writer, replayed), 0);
    super::provision_observer_role(&target.writer)
        .expect("the test database provisions the observer role");
    let observer = ObserverEconomyReader::connect(
        &target.login("babylon_observer", "checkpoint"),
        ObserverVisibility::FullObserver,
    )
    .expect("the test database accepts the connection");
    let mut carried = None;
    for tick in 0..=5 {
        let warm = observer
            .snapshot_with_cursor(checkpointed, tick, &mut carried)
            .expect("the cursor carried from the founding reads the period");
        let cold = observer
            .snapshot(checkpointed, tick)
            .expect("a cold read starts from the period's checkpoint");
        assert_eq!(
            snapshot_bytes(&cold),
            snapshot_bytes(&warm),
            "period {tick}"
        );
        let old_cold = observer
            .snapshot(replayed, tick)
            .expect("a save without checkpoints replays from the founding");
        if tick > 0 {
            assert_ne!(
                old_cold.envelope_digest, cold.envelope_digest,
                "period {tick}: only the checkpointed envelope binds family 9"
            );
        }
        assert_eq!(
            snapshot_bytes(&same_campaign(old_cold, &cold)),
            snapshot_bytes(&cold),
            "period {tick}: the save without checkpoints reads the same"
        );
    }
    assert_checkpoint_refusals(&observer, &mut writer, checkpointed, &mut carried);
    drop(runtime);
    drop(old);
    let mut runtime = DurableMaterialRuntime::open(&target.writer, checkpointed, digest)
        .expect("the checkpointed campaign reopens");
    let mut old = DurableMaterialRuntime::open(&target.writer, replayed, digest)
        .expect("the save without checkpoints reopens");
    assert!(runtime.stores_history_checkpoints());
    assert!(!old.stores_history_checkpoints());
    super::advance_material_period(&mut runtime);
    super::advance_material_period(&mut old);
    assert_eq!(stored_checkpoints(&mut writer, checkpointed), 6);
    assert_eq!(stored_checkpoints(&mut writer, replayed), 0);
    let warm = observer
        .snapshot_with_cursor(checkpointed, 6, &mut carried)
        .expect("the cursor carried from the founding reads the period");
    let cold = observer
        .snapshot(checkpointed, 6)
        .expect("a cold read starts from the reopened runtime's checkpoint");
    assert_eq!(snapshot_bytes(&cold), snapshot_bytes(&warm));
    let old_cold = observer
        .snapshot(replayed, 6)
        .expect("a save without checkpoints replays from the founding");
    assert_eq!(
        snapshot_bytes(&same_campaign(old_cold, &cold)),
        snapshot_bytes(&cold)
    );
}

/// A changed checkpoint of period 5 is refused by a cold read and by a cursor carried from the
/// founding; a missing one is refused, never replayed around. Restored, it reads as before.
fn assert_checkpoint_refusals(
    observer: &ObserverEconomyReader,
    writer: &mut Client,
    checkpointed: CampaignId,
    carried: &mut Option<ObserverMaterialCursor>,
) {
    let healthy = observer
        .snapshot(checkpointed, 5)
        .expect("a cold read starts from the period's checkpoint");
    let select = "SELECT checkpoint_bytes FROM babylon_state.history_checkpoint_v1 WHERE campaign_id=$1::uuid AND resolve_tick=5";
    let original: Vec<u8> = writer
        .query_one(select, &[checkpointed.as_uuid()])
        .expect("the seeded row is present exactly once")
        .get(0);
    let update = "UPDATE babylon_state.history_checkpoint_v1 SET checkpoint_bytes=$2 WHERE campaign_id=$1::uuid AND resolve_tick=5";
    let mut changed = original.clone();
    *changed.last_mut().expect("a checkpoint is never empty") ^= 1;
    assert_eq!(
        writer
            .execute(update, &[checkpointed.as_uuid(), &changed])
            .expect("the test database applies the setup statement"),
        1
    );
    let cold_refusal = observer.snapshot(checkpointed, 5);
    let warm_refusal = observer.snapshot_with_cursor(checkpointed, 5, carried);
    assert_eq!(
        writer
            .execute(update, &[checkpointed.as_uuid(), &original])
            .expect("the test database applies the setup statement"),
        1
    );
    assert_eq!(cold_refusal, Err(ObserverEconomyError::InvalidProjection));
    assert_eq!(warm_refusal, Err(ObserverEconomyError::InvalidProjection));
    // A missing checkpoint is not replayed around: its period's envelope still binds it.
    assert_eq!(
        writer
            .execute(
                "DELETE FROM babylon_state.history_checkpoint_v1 WHERE campaign_id=$1::uuid AND resolve_tick=5",
                &[checkpointed.as_uuid()],
            )
            .expect("the test database applies the setup statement"),
        1
    );
    let missing = observer.snapshot(checkpointed, 5);
    assert_eq!(
        writer
            .execute(
                "INSERT INTO babylon_state.history_checkpoint_v1(campaign_id,resolve_tick,checkpoint_bytes) VALUES($1::uuid,5,$2)",
                &[checkpointed.as_uuid(), &original],
            )
            .expect("the test database applies the setup statement"),
        1
    );
    assert_eq!(missing, Err(ObserverEconomyError::InvalidProjection));
    assert_eq!(
        observer
            .snapshot(checkpointed, 5)
            .expect("the restored checkpoint reads"),
        healthy
    );
}

fn stored_checkpoints(writer: &mut Client, campaign: CampaignId) -> i64 {
    writer
        .query_one(
            "SELECT count(*) FROM babylon_state.history_checkpoint_v1 WHERE campaign_id=$1::uuid",
            &[campaign.as_uuid()],
        )
        .expect("the checkpoints count")
        .get(0)
}

/// The snapshot's exact serialized bytes.
fn snapshot_bytes(snapshot: &ObserverEconomySnapshot) -> Vec<u8> {
    serde_json::to_vec(snapshot).expect("a snapshot serializes")
}

/// A snapshot of another campaign of the same game, named as `like` is: the campaign and its
/// envelope digest are the only fields that may differ.
fn same_campaign(
    mut snapshot: ObserverEconomySnapshot,
    like: &ObserverEconomySnapshot,
) -> ObserverEconomySnapshot {
    snapshot.campaign_id.clone_from(&like.campaign_id);
    snapshot.envelope_digest.clone_from(&like.envelope_digest);
    snapshot
}
