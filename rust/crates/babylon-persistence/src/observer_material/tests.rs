use super::snapshot::{MaterialHistory, MaterialObservationRow, PeriodFold};
use crate::economic_catalog::CapturedEconomicCatalog;
use crate::economic_content::EconomicContentAdmission;
use crate::history_checkpoint;
use crate::history_checkpoint::HistoryCheckpoint;
use crate::identity::CampaignId;
use crate::material_runtime::MaterialRuntimeFoundation;
use crate::material_storage::OpeningRegister;
use crate::michigan_content::MichiganContentPreset;
use crate::michigan_material::MichiganMaterialCatalog;
use crate::observer_reader::ObserverEconomyError;
use crate::production_observation::ProductionSnapshot;
use crate::production_projection;
use crate::production_projection::history::OrderHistory;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_graph::hypergraph_store::HypergraphStore;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_practice_contract::OrderedPracticeActionBatch;
use babylon_tick::material_replay::{MaterialReplaySession, PreparedMaterialTick};
use babylon_tick::material_world::{self, MaterialWorldRegister};
use babylon_tick::replay_session::ReplayCommitDisposition;
use uuid::Uuid;

#[test]
fn admitted_opening_row_reuses_its_canonical_owner_and_refuses_altered_evidence() {
    let catalog = crate::test_support::catalog();
    let expected = MichiganContentPreset::FourWeekStandard
        .admitted(&catalog)
        .expect("the fixture admits the authored value");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(339));
    let opening = MaterialObservationRow {
        row_campaign: *campaign.as_uuid(),
        row_tick: 0,
        register_storage_bytes: expected.initial_register().canonical_bytes().to_vec(),
        lookup_delta: None,
        receipts: None,
        identity: None,
        content_hash: None,
    };
    let mut history = MaterialHistory::new(&expected)
        .expect("the constructor accepts the authored fixture arguments");
    assert!(std::ptr::eq(
        history.register(&expected).state(),
        expected.initial_register().state()
    ));
    let canonical_owner = history.register(&expected).canonical_bytes().as_ptr();
    history
        .append_decoded(campaign, &expected, 0, opening.clone(), PeriodFold::Replay)
        .expect("the fixture call `append_decoded` succeeds for the authored inputs");
    // Admission of identical, already validated opening bytes must not allocate
    // a second canonical register owner at national scale.
    assert_eq!(
        history.register(&expected).canonical_bytes().as_ptr(),
        canonical_owner
    );
    assert!(std::ptr::eq(
        history.register(&expected),
        expected.initial_register()
    ));
    assert!(history.opening.is_none());
    assert!(history.receipt.is_none());
    assert!(history.prior_world.is_none());

    let mut wrong_campaign = opening.clone();
    wrong_campaign.row_campaign = Uuid::from_u128(340);
    let mut wrong_period = opening.clone();
    wrong_period.row_tick = 1;
    let mut trailing_register = opening.clone();
    trailing_register.register_storage_bytes.push(0);
    let mut changed_register = opening.clone();
    changed_register.register_storage_bytes[0] ^= 1;
    let mut different_opening = opening.clone();
    different_opening.register_storage_bytes = MichiganContentPreset::FourWeekDelayed
        .admitted(&catalog)
        .expect("the fixture admits the authored value")
        .initial_register()
        .canonical_bytes()
        .to_vec();
    let mut lookup = opening.clone();
    lookup.lookup_delta = Some(Vec::new());
    let mut receipt = opening.clone();
    receipt.receipts = Some(Vec::new());
    let mut identity = opening.clone();
    identity.identity = Some(Vec::new());
    let mut content = opening;
    content.content_hash = Some(Vec::new());
    for refused in [
        wrong_campaign,
        wrong_period,
        trailing_register,
        changed_register,
        different_opening,
        lookup,
        receipt,
        identity,
        content,
    ] {
        let mut candidate = MaterialHistory::new(&expected)
            .expect("the constructor accepts the authored fixture arguments");
        let original_owner = candidate.register(&expected).canonical_bytes().as_ptr();
        let original_chain = candidate.lookup_chain;
        assert!(candidate
            .append_decoded(campaign, &expected, 0, refused, PeriodFold::Replay)
            .is_err());
        assert_eq!(
            candidate.register(&expected).canonical_bytes().as_ptr(),
            original_owner
        );
        assert!(std::ptr::eq(
            candidate.register(&expected),
            expected.initial_register()
        ));
        assert_eq!(candidate.lookup_chain, original_chain);
        assert!(candidate.opening.is_none());
        assert!(candidate.receipt.is_none());
        assert!(candidate.prior_world.is_none());
    }
}

#[test]
#[allow(
    clippy::too_many_lines,
    reason = "`continuous_cursor_replays_beyond_sixteen_and_refuses_a_broken_tail` keeps one authored boundary's fixture and assertions together"
)]
fn continuous_cursor_replays_beyond_sixteen_and_refuses_a_broken_tail() {
    let catalog = MichiganMaterialCatalog::from_defines_toml(include_str!(
        "../../../../../content/scenarios/michigan/defines.toml"
    ))
    .expect("the authored input admits the derived value");
    let preset = MichiganContentPreset::FourWeekStandard;
    let expected = preset
        .admitted(&catalog)
        .expect("the fixture admits the authored value");
    let mut session = preset
        .create_foundation(&catalog)
        .expect("the authored catalog builds the foundation")
        .into_session()
        .expect("the fixture opens a session");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(338));
    let mut history = MaterialHistory::new(&expected)
        .expect("the constructor accepts the authored fixture arguments");
    let expected_lookup = OpeningRegister::from_opening(expected.initial_register())
        .expect("the opening register admits its sections");
    let foundation = MaterialObservationRow {
        row_campaign: *campaign.as_uuid(),
        row_tick: 0,
        register_storage_bytes: expected.initial_register().canonical_bytes().to_vec(),
        lookup_delta: None,
        receipts: None,
        identity: None,
        content_hash: None,
    };
    history
        .append_decoded(
            campaign,
            &expected,
            0,
            foundation.clone(),
            PeriodFold::Replay,
        )
        .expect("the fixture call `append_decoded` succeeds for the authored inputs");
    let mut rows = vec![foundation];
    for period in 1..=20 {
        let actions = OrderedPracticeActionBatch::empty(
            session.graph_session().session_identity().clone(),
            period,
        )
        .expect("the empty authored batch constructs");
        let next = session
            .prepare_advance(&actions)
            .expect("the session prepares the authored advance");
        if period == 17 {
            verify_restart(&catalog, preset, &next);
        }
        let encoded = crate::material_storage::encode(
            next.material().register(),
            next.material().receipt_bytes(),
            &history.lookup,
            history.lookup_chain,
        )
        .expect("the fixture value encodes canonically");
        let row = MaterialObservationRow {
            row_campaign: *campaign.as_uuid(),
            row_tick: i64::try_from(period).expect("the fixture value fits the target range"),
            register_storage_bytes: encoded.register_storage_bytes,
            lookup_delta: Some(encoded.lookup_delta_bytes),
            receipts: Some(encoded.receipt_storage_bytes),
            identity: Some(next.identity().canonical_bytes().to_vec()),
            content_hash: Some(next.identity().tick_content_hash().as_bytes().to_vec()),
        };
        verify_refusals(campaign, &expected, &row, &history);
        assert_eq!(history.register.completed_tick(), period - 1);
        history
            .append_decoded(campaign, &expected, period, row.clone(), PeriodFold::Replay)
            .expect("the fixture call `append_decoded` succeeds for the authored inputs");
        if period == 1 {
            assert!(std::ptr::eq(
                history
                    .opening(&expected)
                    .expect("the fixture call `opening` succeeds for the authored inputs"),
                expected.initial_register()
            ));
        }
        rows.push(row);
        verify_published_period(&history, &expected, &expected_lookup, period);
        session
            .commit_prepared_and_publish(&mut CollectingSink::default(), next, |_, _| {
                Ok::<_, ()>(ReplayCommitDisposition::Committed)
            })
            .expect("the prepared period commits");
    }
    let mut cold = MaterialHistory::new(&expected)
        .expect("the constructor accepts the authored fixture arguments");
    for (period, row) in rows.into_iter().enumerate() {
        cold.append_decoded(
            campaign,
            &expected,
            u64::try_from(period).expect("the fixture value fits the target range"),
            row,
            PeriodFold::Replay,
        )
        .expect("the fixture call `append_decoded` succeeds for the authored inputs");
    }
    assert_eq!(cold.register, history.register);
    assert_eq!(cold.receipt, history.receipt);
    let project = |value: &MaterialHistory| {
        production_projection::project_economic_current(
            expected.view(),
            expected.material_catalog(),
            value.register(&expected),
            value.opening(&expected),
            value.receipt(),
            &value.orders,
        )
        .expect("the fixture projection accepts the authored input")
    };
    assert_eq!(project(&cold), project(&history));
    assert!(project(&history)
        .events
        .iter()
        .all(|event| event.period == 20));
}

fn verify_published_period(
    history: &MaterialHistory,
    expected: &EconomicContentAdmission,
    expected_lookup: &OpeningRegister,
    period: u64,
) {
    assert_eq!(
        history.lookup.lookup().entries(),
        expected_lookup.lookup().entries()
    );
    assert_eq!(
        history
            .opening
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .completed_tick(),
        period - 1
    );
    assert_eq!(
        history
            .receipt
            .as_ref()
            .expect("the fixture set the optional field before this read")
            .0
            .resolve_tick,
        period
    );
    assert!(history
        .register(expected)
        .state()
        .capacities
        .iter()
        .all(|capacity| capacity.period == period + 1));
}

fn verify_refusals(
    campaign: CampaignId,
    expected: &EconomicContentAdmission,
    row: &MaterialObservationRow,
    history: &MaterialHistory,
) {
    let admitted_owner = history.clone();
    let period = u64::try_from(row.row_tick).expect("the fixture value fits the target range");
    let mut damaged = row.clone();
    damaged
        .lookup_delta
        .as_mut()
        .expect("the fixture set the optional field before this borrow")
        .push(0);
    let mut absent = row.clone();
    absent.lookup_delta = None;
    let mut wrong_hash = row.clone();
    wrong_hash
        .content_hash
        .as_mut()
        .expect("the fixture set the optional field before this borrow")[0] ^= 1;
    let mut missing_receipts = row.clone();
    missing_receipts.receipts = None;
    let mut wrong_period = row.clone();
    let delta = wrong_period
        .lookup_delta
        .as_mut()
        .expect("the fixture set the optional field before this borrow");
    let offset = crate::material_storage::LOOKUP_DOMAIN.len() + 2 + 32;
    delta[offset..offset + 8].copy_from_slice(&(period + 1).to_be_bytes());
    for refused in [damaged, absent, wrong_hash, missing_receipts, wrong_period] {
        let mut candidate = history.clone();
        assert!(candidate
            .append_decoded(campaign, expected, period, refused, PeriodFold::Replay)
            .is_err());
        assert_eq!(
            candidate.lookup.lookup().entries(),
            history.lookup.lookup().entries()
        );
        assert_eq!(candidate.lookup_chain, history.lookup_chain);
        assert_eq!(
            candidate.previous_lookup_chain,
            history.previous_lookup_chain
        );
        assert_eq!(candidate.register, history.register);
        // A refused detached read can discard obsolete state, but it cannot
        // change the previously admitted owner that remains available to play.
        assert_eq!(history.opening, admitted_owner.opening);
        assert_eq!(history.receipt, admitted_owner.receipt);
        assert_eq!(candidate.prior_world, history.prior_world);
    }
}

fn verify_restart(
    catalog: &MichiganMaterialCatalog,
    preset: MichiganContentPreset,
    next: &PreparedMaterialTick<HypergraphStore>,
) {
    let mut resumed = preset
        .create_foundation(catalog)
        .expect("the authored catalog builds the foundation")
        .into_session()
        .expect("the fixture opens a session");
    resumed
        .restore_full_checkpoint(
            next.graph_report().result_stable_graph(),
            next.graph_report().material_state_rows(),
            next.graph_report().result_registers().canonical_bytes(),
            MaterialWorldRegister::decode_external(
                resumed.catalog(),
                next.material().register().canonical_bytes().to_vec(),
            )
            .expect("the committed canonical bytes decode"),
        )
        .expect("the committed checkpoint restores");
    assert_eq!(resumed.completed_tick(), 17);
    let subsequent =
        OrderedPracticeActionBatch::empty(resumed.graph_session().session_identity().clone(), 18)
            .expect("the empty authored batch constructs");
    assert!(resumed.prepare_advance(&subsequent).is_ok());
}

/// Committed rows and the history checkpoints the runtime stores with them, for `periods`
/// periods of a Michigan campaign.
struct StoredPeriods {
    expected: EconomicContentAdmission,
    campaign: CampaignId,
    rows: Vec<MaterialObservationRow>,
    checkpoints: Vec<Option<Vec<u8>>>,
}

fn stored_periods(preset: MichiganContentPreset, periods: u64) -> StoredPeriods {
    let catalog = crate::test_support::catalog();
    let expected = preset
        .admitted(&catalog)
        .expect("the fixture admits the authored value");
    let session = preset
        .create_foundation(&catalog)
        .expect("the authored catalog builds the foundation")
        .into_session()
        .expect("the fixture opens a session");
    drive_stored_periods(expected, session, periods, |session, period| {
        OrderedPracticeActionBatch::empty(
            session.graph_session().session_identity().clone(),
            period,
        )
        .expect("the empty authored batch constructs")
    })
}

/// Drives `periods` periods of `session` and stores each as the durable runtime does: the stored row, and
/// the history checkpoint the runtime's commit step writes beside it.
fn drive_stored_periods(
    expected: EconomicContentAdmission,
    mut session: MaterialReplaySession<HypergraphStore>,
    periods: u64,
    mut actions_for: impl FnMut(
        &MaterialReplaySession<HypergraphStore>,
        u64,
    ) -> OrderedPracticeActionBatch,
) -> StoredPeriods {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(341));
    let lookup = OpeningRegister::from_opening(expected.initial_register())
        .expect("the opening register admits its sections");
    let mut chain = crate::material_storage::initial_lookup_chain(&lookup)
        .expect("the opening register builds its first lookup chain");
    let mut orders = Some(
        OrderHistory::from_opening(session.catalog(), session.material().state())
            .expect("the opening orders index"),
    );
    let mut rows = vec![MaterialObservationRow {
        row_campaign: *campaign.as_uuid(),
        row_tick: 0,
        register_storage_bytes: expected.initial_register().canonical_bytes().to_vec(),
        lookup_delta: None,
        receipts: None,
        identity: None,
        content_hash: None,
    }];
    let mut checkpoints = vec![None];
    for period in 1..=periods {
        let actions = actions_for(&session, period);
        let next = session
            .prepare_advance(&actions)
            .expect("the session prepares the authored advance");
        let encoded = crate::material_storage::encode(
            next.material().register(),
            next.material().receipt_bytes(),
            &lookup,
            chain,
        )
        .expect("the fixture value encodes canonically");
        // Exactly the runtime's commit step.
        let receipts = material_world::decode_material_receipts(next.material().receipt_bytes())
            .expect("the period's receipts decode");
        let completed = production_projection::complete(
            session.catalog(),
            session.material().state(),
            next.material().register().state(),
            &receipts,
        )
        .expect("the period's orders join");
        orders = history_checkpoint::orders_after(
            orders.as_ref(),
            session.catalog(),
            session.material().state(),
            next.material().register().state(),
            &receipts,
            &completed,
        );
        let stored = orders.as_ref().and_then(|orders| {
            history_checkpoint::checkpoint_bytes(
                orders,
                next.identity(),
                history_checkpoint::LookupChains {
                    previous: chain,
                    current: encoded.lookup_chain,
                },
            )
        });
        assert!(stored.is_some(), "period {period} stores a checkpoint");
        checkpoints.push(stored);
        chain = encoded.lookup_chain;
        rows.push(MaterialObservationRow {
            row_campaign: *campaign.as_uuid(),
            row_tick: i64::try_from(period).expect("the fixture value fits the target range"),
            register_storage_bytes: encoded.register_storage_bytes,
            lookup_delta: Some(encoded.lookup_delta_bytes),
            receipts: Some(encoded.receipt_storage_bytes),
            identity: Some(next.identity().canonical_bytes().to_vec()),
            content_hash: Some(next.identity().tick_content_hash().as_bytes().to_vec()),
        });
        session
            .commit_prepared_and_publish(&mut CollectingSink::default(), next, |_, _| {
                Ok::<_, ()>(ReplayCommitDisposition::Committed)
            })
            .expect("the prepared period commits");
    }
    StoredPeriods {
        expected,
        campaign,
        rows,
        checkpoints,
    }
}

impl StoredPeriods {
    fn replay(&self, through: usize) -> MaterialHistory {
        let mut history = MaterialHistory::new(&self.expected)
            .expect("the constructor accepts the authored fixture arguments");
        for (period, row) in self.rows[..=through].iter().enumerate() {
            history
                .append_decoded(
                    self.campaign,
                    &self.expected,
                    u64::try_from(period).expect("the fixture value fits the target range"),
                    row.clone(),
                    PeriodFold::Replay,
                )
                .expect("every stored period replays");
        }
        history
    }

    fn resume(&self, tick: usize, bytes: &[u8]) -> Result<MaterialHistory, ObserverEconomyError> {
        MaterialHistory::resume(
            self.campaign,
            &self.expected,
            u64::try_from(tick).expect("the fixture value fits the target range"),
            bytes,
            self.rows[tick - 1].clone(),
            self.rows[tick].clone(),
        )
    }

    fn checkpoint(&self, tick: usize) -> &[u8] {
        self.checkpoints[tick]
            .as_deref()
            .expect("every fixture period stores a checkpoint")
    }

    fn project(&self, history: &MaterialHistory) -> ProductionSnapshot {
        production_projection::project_economic_current(
            self.expected.view(),
            self.expected.material_catalog(),
            history.register(&self.expected),
            history.opening(&self.expected),
            history.receipt(),
            &history.orders,
        )
        .expect("the fixture projection accepts the authored input")
    }
}

fn assert_same_fold(left: &MaterialHistory, right: &MaterialHistory, context: &str) {
    assert_eq!(left.register, right.register, "{context}: register");
    assert_eq!(left.opening, right.opening, "{context}: opening");
    assert_eq!(left.receipt, right.receipt, "{context}: receipts");
    assert_eq!(left.prior_world, right.prior_world, "{context}: world");
    assert_eq!(left.lookup_chain, right.lookup_chain, "{context}: chain");
    assert_eq!(
        left.previous_lookup_chain, right.previous_lookup_chain,
        "{context}: previous chain"
    );
}

#[test]
fn a_history_resumed_from_a_checkpoint_projects_exactly_as_a_full_replay() {
    let stored = stored_periods(MichiganContentPreset::SharedFreightAmple, 6);
    assert_checkpoints_fold_as_replay(&stored);
}

/// For every stored period from 2: the runtime's checkpoint is the observer's own fold re-encoded, and a
/// history resumed from it, or from the period before and then folded on, is the full replay's history and
/// projects the same snapshot.
fn assert_checkpoints_fold_as_replay(stored: &StoredPeriods) {
    let last = stored.rows.len() - 1;
    for tick in 2..=last {
        let full = stored.replay(tick);
        let mut header = HistoryCheckpoint::decode(
            stored.checkpoint(tick),
            u64::try_from(tick).expect("the fixture value fits the target range"),
            stored.expected.digest(),
        )
        .expect("the stored checkpoint decodes");
        header.orders = full.orders.clone();
        assert_eq!(
            header.encode().expect("the replayed history encodes"),
            stored.checkpoint(tick),
            "period {tick}: the runtime's checkpoint is the observer's own fold"
        );
        let resumed = stored
            .resume(tick, stored.checkpoint(tick))
            .expect("the period's own checkpoint resumes");
        assert_same_fold(
            &resumed,
            &full,
            &format!("period {tick} from its checkpoint"),
        );
        let projected = stored.project(&full);
        assert_eq!(stored.project(&resumed), projected);
        drop(resumed);
        if tick >= 3 {
            let mut previous = stored
                .resume(tick - 1, stored.checkpoint(tick - 1))
                .expect("the previous period's checkpoint resumes");
            previous
                .append_decoded(
                    stored.campaign,
                    &stored.expected,
                    u64::try_from(tick).expect("the fixture value fits the target range"),
                    stored.rows[tick].clone(),
                    PeriodFold::Replay,
                )
                .expect("the next period folds onto a resumed history");
            assert_same_fold(
                &previous,
                &full,
                &format!("period {tick} from {}", tick - 1),
            );
            assert_eq!(stored.project(&previous), projected);
        }
    }
}

/// The shipped national game, founded in memory.
fn national_foundation() -> MaterialRuntimeFoundation {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x0410_0000_0005));
    CapturedEconomicCatalog::capture_national_campaign(
        crate::economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national campaign")
    .create_foundation(
        ReplaySessionId::try_from("observer-load/national-checkpoint").expect("session identity"),
        ReplaySeed::new(319),
    )
    .expect("the national game builds the foundation")
}

fn organizer_actions(
    session: &MaterialReplaySession<HypergraphStore>,
    _period: u64,
) -> OrderedPracticeActionBatch {
    babylon_practice_contract::organizer_action_batch(
        session
            .material()
            .organizer_config()
            .expect("the organizer"),
        session
            .material()
            .organizer_state()
            .expect("current organizer"),
        None,
        session.graph_session().session_identity().clone(),
    )
    .expect("an ordinary organizer period")
}

/// The national game over `BABYLON_CHECKPOINT_PERIODS` periods (three unless set). Storing a checkpoint
/// beside each period leaves the game itself alone: a second session that stores none reaches the same
/// identity, world hash and content hash every period. And every checkpoint resumes to the full replay.
#[test]
#[ignore = "observer load: the national game in memory, two sessions and about two minutes a period"]
fn the_national_game_keeps_its_world_and_resumes_from_its_checkpoints_as_a_full_replay() {
    let periods = std::env::var("BABYLON_CHECKPOINT_PERIODS")
        .map_or(3, |text| text.parse().expect("a count of periods"));
    let expected = EconomicContentAdmission::from_foundation(national_foundation())
        .expect("the observer admits the national game");
    let session = national_foundation()
        .into_session()
        .expect("a typed replay session");
    let stored = drive_stored_periods(expected, session, periods, organizer_actions);
    let mut plain = national_foundation()
        .into_session()
        .expect("a typed replay session");
    for period in 1..=periods {
        let actions = organizer_actions(&plain, period);
        let next = plain
            .prepare_advance(&actions)
            .expect("the period is prepared");
        let index = usize::try_from(period).expect("the fixture value fits the target range");
        assert_eq!(
            Some(next.identity().canonical_bytes()),
            stored.rows[index].identity.as_deref(),
            "period {period}: the identity (world and content hashes) is the checkpointed run's"
        );
        plain
            .commit_prepared_and_publish(&mut CollectingSink::default(), next, |_, _| {
                Ok::<_, ()>(ReplayCommitDisposition::Committed)
            })
            .expect("the period commits");
    }
    drop(plain);
    assert_checkpoints_fold_as_replay(&stored);
}

#[test]
fn a_checkpoint_resumes_only_its_own_period_and_binds_its_exact_bytes() {
    let stored = stored_periods(MichiganContentPreset::FourWeekStandard, 4);
    let own = stored
        .resume(4, stored.checkpoint(4))
        .expect("the period's own checkpoint resumes");
    let anchor = own.anchor.expect("a resumed history names its checkpoint");
    assert_eq!(anchor.tick, 4);
    assert_eq!(
        anchor.digest,
        history_checkpoint::digest(stored.checkpoint(4))
    );
    assert!(
        stored.resume(4, stored.checkpoint(3)).is_err(),
        "another period's checkpoint is refused"
    );
    // A changed quantity still decodes; its digest no longer matches the one the period's
    // envelope binds, which the endpoint reader then refuses.
    let mut changed = stored.checkpoint(4).to_vec();
    let last = changed.len() - 1;
    changed[last] ^= 1;
    let tampered = stored.resume(4, &changed);
    if let Ok(tampered) = tampered {
        assert_ne!(
            tampered.anchor.map(|anchor| anchor.digest),
            Some(anchor.digest),
            "changed bytes cannot carry the bound digest"
        );
    }
    let mut truncated = stored.checkpoint(4).to_vec();
    truncated.pop();
    assert!(stored.resume(4, &truncated).is_err());
    // The checkpoint's lookup chains must be the stored rows' own.
    let mut chain = stored.checkpoint(4).to_vec();
    let offset = crate::history_checkpoint::DOMAIN.len() + 8 + 32;
    chain[offset] ^= 1;
    assert!(stored.resume(4, &chain).is_err(), "another current chain");
    let mut previous = stored.checkpoint(4).to_vec();
    previous[offset + 32] ^= 1;
    assert!(
        stored.resume(4, &previous).is_err(),
        "another previous chain"
    );
    // A replay may not adopt a checkpoint for a period it does not resume from.
    let mut replay = stored.replay(3);
    let decoded = HistoryCheckpoint::decode(stored.checkpoint(4), 4, stored.expected.digest())
        .expect("the stored checkpoint decodes");
    assert!(replay
        .append_decoded(
            stored.campaign,
            &stored.expected,
            4,
            stored.rows[4].clone(),
            PeriodFold::Checkpoint(decoded.orders),
        )
        .is_err());
}
