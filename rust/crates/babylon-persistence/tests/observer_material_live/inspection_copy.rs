//! The exact predecessor survives transport unchanged and current admission stays strict.
use super::{
    CampaignId, DisposableTarget, DurableMaterialRuntime, MichiganContentPreset, NoTls, Uuid,
};
use babylon_material_circuit::SiteId;
use babylon_persistence::inspection_copy::{self, InspectionCopyError};
use babylon_persistence::money_journal::{JournalError, MoneyJournalWriter};
use babylon_persistence::observer_reader::{self, ObserverEconomyReader, ObserverVisibility};
use babylon_persistence::CurrentSchemaError;
use postgres::Client;

fn markers(client: &mut Client, id: CampaignId) -> Vec<Vec<u8>> {
    client.query("SELECT pg_catalog.sha256(t.tick_content_hash||t.envelope_digest||m.identity_bytes||pg_catalog.sha256(m.register_storage_bytes)||pg_catalog.sha256(m.receipt_storage_bytes)||pg_catalog.sha256(m.lookup_delta_bytes)||a.action_batch_digest) FROM babylon_state.tick_commit t JOIN babylon_state.material_tick_v3 m USING(campaign_id,resolve_tick) JOIN babylon_state.tick_action_batch_v1 a USING(campaign_id,resolve_tick) WHERE t.campaign_id=$1 ORDER BY resolve_tick",&[id.as_uuid()]).expect("captured tick evidence").into_iter().map(|r|r.get(0)).collect()
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime"]
fn predecessor_inspection_copies_only_the_named_campaign_without_adopting_its_database() {
    let from = DisposableTarget::create();
    let mut to = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x29355));
    let extra = CampaignId::from_uuid(Uuid::from_u128(0x29356));
    let input = || {
        MichiganContentPreset::FourWeekStandard
            .create_foundation(&crate::test_support::catalog())
            .expect("captured Michigan foundation")
    };
    let mut run =
        DurableMaterialRuntime::create(&from.writer, campaign, input()).expect("fund the source");
    // Every predecessor layout predates history checkpoints, so its saves have none.
    run.stop_storing_history_checkpoints();
    super::advance_material_period(&mut run);
    super::advance_material_period(&mut run);
    let site = run
        .session()
        .material()
        .state()
        .inventory
        .first()
        .expect("physical control closing stock")
        .site_id;
    drop(run);
    DurableMaterialRuntime::create(&from.writer, extra, input()).expect("unrelated campaign");
    let mut source = from.writer.connect(NoTls).expect("disposable source");
    let raw = markers(&mut source, campaign);
    assert_eq!(raw.len(), 2);
    check_predecessor_history_checkpoint(&from, &mut source, campaign, &raw);
    check_predecessor_membership_money(&from, &mut source, campaign, &raw);
    check_predecessor_event_store_tables(&from, &mut source, campaign, &raw);
    check_predecessor_wear_receipt_bound(&from, &mut source, campaign, &raw);
    check_predecessor_membership_values(&from, &mut source, campaign, &raw);
    check_predecessor_labor_indexes(&from, &mut source, campaign, &raw);
    source
        .batch_execute(include_str!("predecessor_2824cf38e.sql"))
        .expect("restore exact predecessor in the disposable clone");
    assert!(matches!(
        babylon_persistence::preflight_current_schema(&from.writer),
        Err(CurrentSchemaError::CurrentCensusMismatch)
    ));
    let report = inspection_copy::copy_campaign(&from.writer, &to.writer, campaign)
        .expect("row-only inspection copy");
    assert_eq!(
        report.source_schema,
        "f984e7ee59fa650fc470f884b4663a6fc773c44ed4494254727273e50093d071"
    );
    assert_eq!(report.committed_periods, 2);
    let mut target = to.writer.connect(NoTls).expect("destination");
    assert_eq!(markers(&mut target, campaign), raw);
    assert_eq!(markers(&mut source, campaign), raw);
    let count: i64 = target
        .query_one("SELECT count(*) FROM babylon_state.campaign", &[])
        .expect("one campaign")
        .get(0);
    assert_eq!(count, 1);
    inspect_copied_history(&mut to, campaign, site);
    assert_eq!(markers(&mut source, campaign), raw);
    assert_eq!(
        inspection_copy::copy_campaign(&from.writer, &to.writer, campaign)
            .expect_err("an occupied target refuses another import"),
        InspectionCopyError::DestinationOccupied
    );
    source
        .batch_execute("CREATE TABLE public.unrecognized(x bigint)")
        .expect("incompatible neighboring schema");
    assert_eq!(
        inspection_copy::copy_campaign(&from.writer, &to.writer, campaign)
            .expect_err("the source schema differs from the recorded predecessor"),
        InspectionCopyError::SourceSchema
    );
}

/// The layout before observer history checkpoints lacks their table and its observer view. It is
/// the last predecessor, so the source reaches it first.
fn check_predecessor_history_checkpoint(
    source_db: &DisposableTarget,
    source: &mut Client,
    campaign: CampaignId,
    expected: &[Vec<u8>],
) {
    let marker = "16d8d8ba760695a9dccc557a3d0daaffcbe0c178cce4498abbfed8fd68b94647";
    source
        .batch_execute(
            "DROP VIEW public.v_observer_history_checkpoint_v1;
            DROP TABLE babylon_state.history_checkpoint_v1",
        )
        .expect("restore the layout before history checkpoints in the private source");
    source
        .execute(
            "UPDATE babylon_meta.current_schema SET schema_sha256=decode($1,'hex')",
            &[&marker],
        )
        .expect("restore the marker before history checkpoints");
    let target = DisposableTarget::create();
    let report = inspection_copy::copy_campaign(&source_db.writer, &target.writer, campaign)
        .expect("copy original committed rows from the layout before history checkpoints");
    assert_eq!(report.source_schema, marker);
    assert_eq!(report.committed_periods, 2);
    let mut copied = target.writer.connect(NoTls).expect("copied campaign");
    assert_eq!(markers(&mut copied, campaign), expected);
    assert_eq!(markers(source, campaign), expected);
}

/// The layout before membership money lacks the money table and its observer view, and bounds a
/// stored checkpoint section at 64 MiB; the copied rows are valid under both bounds. The source
/// reaches it from the layout before history checkpoints, which the step above restored.
fn check_predecessor_membership_money(
    source_db: &DisposableTarget,
    source: &mut Client,
    campaign: CampaignId,
    expected: &[Vec<u8>],
) {
    let marker = "b7ea01e5ed0d203c1d686cee4ede541077325dd628bf59d4b0995c97c45addb9";
    source
        .batch_execute(
            "DROP VIEW public.v_observer_graph_hyperedge_member_currency_v1;
            DROP TABLE babylon_state.graph_hyperedge_member_currency_v1;
            ALTER TABLE babylon_state.checkpoint_section_v1
                DROP CONSTRAINT checkpoint_section_v1_decoded_length_check,
                ADD CONSTRAINT checkpoint_section_v1_decoded_length_check
                    CHECK (decoded_length BETWEEN 0 AND 67108864)",
        )
        .expect("restore the layout before membership money in the private source");
    source
        .execute(
            "UPDATE babylon_meta.current_schema SET schema_sha256=decode($1,'hex')",
            &[&marker],
        )
        .expect("restore the marker before membership money");
    let target = DisposableTarget::create();
    let report = inspection_copy::copy_campaign(&source_db.writer, &target.writer, campaign)
        .expect("copy original committed rows from the layout before membership money");
    assert_eq!(report.source_schema, marker);
    assert_eq!(report.committed_periods, 2);
    let mut copied = target.writer.connect(NoTls).expect("copied campaign");
    assert_eq!(markers(&mut copied, campaign), expected);
    assert_eq!(markers(source, campaign), expected);
}

/// The layout before the causal event store lacks its two tables and their observer views.
fn check_predecessor_event_store_tables(
    source_db: &DisposableTarget,
    source: &mut Client,
    campaign: CampaignId,
    expected: &[Vec<u8>],
) {
    let marker = "054466c710ca4a34b98c33b3b677ceed72e622775d612753a916cc58fb95b942";
    source
        .batch_execute(
            "DROP VIEW public.v_observer_causal_event_v1, public.v_observer_event_decision_v1;
            DROP TABLE babylon_state.causal_event_v1, babylon_state.event_decision_v1",
        )
        .expect("restore the layout before the causal event store in the private source");
    source
        .execute(
            "UPDATE babylon_meta.current_schema SET schema_sha256=decode($1,'hex')",
            &[&marker],
        )
        .expect("restore the marker before the causal event store");
    let target = DisposableTarget::create();
    let report = inspection_copy::copy_campaign(&source_db.writer, &target.writer, campaign)
        .expect("copy original committed rows from the layout before the causal event store");
    assert_eq!(report.source_schema, marker);
    assert_eq!(report.committed_periods, 2);
    let mut copied = target.writer.connect(NoTls).expect("copied campaign");
    assert_eq!(markers(&mut copied, campaign), expected);
    assert_eq!(markers(source, campaign), expected);
}

/// The layout before every installed cohort's wear receipts were stored differs only in the
/// bound on the stored receipt package; its rows are valid under both bounds. The source reaches
/// it from the layout before the causal event store, which the step above restored.
fn check_predecessor_wear_receipt_bound(
    source_db: &DisposableTarget,
    source: &mut Client,
    campaign: CampaignId,
    expected: &[Vec<u8>],
) {
    let marker = "39e625875539577ccce7d0768d20f01c6084aa08d56df890dcd26486369afedb";
    source
        .batch_execute(
            "ALTER TABLE babylon_state.material_tick_v3
            DROP CONSTRAINT material_tick_v3_receipt_storage_bytes_check,
            ADD CONSTRAINT material_tick_v3_receipt_storage_bytes_check
                CHECK (octet_length(receipt_storage_bytes) <= 947588276)",
        )
        .expect("restore the preceding receipt package bound in the private source");
    source
        .execute(
            "UPDATE babylon_meta.current_schema SET schema_sha256=decode($1,'hex')",
            &[&marker],
        )
        .expect("restore the marker before the wear receipt bound");
    let target = DisposableTarget::create();
    let report = inspection_copy::copy_campaign(&source_db.writer, &target.writer, campaign)
        .expect("copy original committed rows from the layout before the wear receipt bound");
    assert_eq!(report.source_schema, marker);
    assert_eq!(report.committed_periods, 2);
    let mut copied = target.writer.connect(NoTls).expect("copied campaign");
    assert_eq!(markers(&mut copied, campaign), expected);
    assert_eq!(markers(source, campaign), expected);
}

/// The layout before membership values lacks the value table and its observer view; the source
/// reaches it from the layout before the wear receipt bound, which the step above restored.
fn check_predecessor_membership_values(
    source_db: &DisposableTarget,
    source: &mut Client,
    campaign: CampaignId,
    expected: &[Vec<u8>],
) {
    let marker = "928796a327c81ef7b0bb716a2afddfd8cb761b1a4adf69e8edff3dbf11aa3f7b";
    source
        .batch_execute(
            "DROP VIEW public.v_observer_graph_hyperedge_member_f64_v1;
            DROP TABLE babylon_state.graph_hyperedge_member_f64_v1",
        )
        .expect("restore the layout before membership values in the private source");
    source
        .execute(
            "UPDATE babylon_meta.current_schema SET schema_sha256=decode($1,'hex')",
            &[&marker],
        )
        .expect("restore the marker before membership values");
    let target = DisposableTarget::create();
    let report = inspection_copy::copy_campaign(&source_db.writer, &target.writer, campaign)
        .expect("copy original committed rows from the layout before membership values");
    assert_eq!(report.source_schema, marker);
    assert_eq!(report.committed_periods, 2);
    let mut copied = target.writer.connect(NoTls).expect("copied campaign");
    assert_eq!(markers(&mut copied, campaign), expected);
    assert_eq!(markers(source, campaign), expected);
}

/// The layout before this one differs only in the physical indexes over derived labor rows; the
/// source reaches it from the layout before membership values, which the step above restored.
fn check_predecessor_labor_indexes(
    source_db: &DisposableTarget,
    source: &mut Client,
    campaign: CampaignId,
    expected: &[Vec<u8>],
) {
    let marker = "85346ef39af0c28ce6455ab60fb2f2abb2f39b7f23bbbf07ad5ab4afd1013ba3";
    source.batch_execute("ALTER TABLE babylon_state.labor_node_identity_v1
        DROP CONSTRAINT labor_node_campaign_digest_v1, ADD UNIQUE (campaign_id,descriptor_sha256);
        CREATE INDEX labor_node_block_descriptors_v1 ON babylon_state.labor_node_block_v1 USING gin(descriptor_keys) WITH (fastupdate=off)")
        .expect("restore the preceding physical indexes in the private source");
    source
        .execute(
            "UPDATE babylon_meta.current_schema SET schema_sha256=decode($1,'hex')",
            &[&marker],
        )
        .expect("restore the preceding marker");
    let target = DisposableTarget::create();
    let report = inspection_copy::copy_campaign(&source_db.writer, &target.writer, campaign)
        .expect("copy original committed rows from the preceding catalog");
    assert_eq!(report.source_schema, marker);
    assert_eq!(report.committed_periods, 2);
    let mut copied = target.writer.connect(NoTls).expect("copied campaign");
    assert_eq!(markers(&mut copied, campaign), expected);
    assert_eq!(markers(source, campaign), expected);
}

fn inspect_copied_history(to: &mut DisposableTarget, campaign: CampaignId, site: SiteId) {
    observer_reader::provision_observer_role(&to.writer)
        .expect("grant full observer on the destination");
    let reader = ObserverEconomyReader::connect(
        &to.login("babylon_observer", "inspection"),
        ObserverVisibility::FullObserver,
    )
    .expect("copied campaign observer");
    let journal = MoneyJournalWriter::connect(&to.writer).expect("destination publisher");
    for tick in 1..=2 {
        let admitted = reader
            .committed_material_receipts(campaign, tick)
            .expect("original material period");
        journal
            .publish(&reader, campaign, tick)
            .expect("derive journal on destination");
        let site = reader
            .published_site_period(campaign, tick, site)
            .expect("original stock owner");
        assert_eq!(
            &site.tick_content_hash,
            admitted.identity.tick_content_hash().as_bytes()
        );
        assert!(site.statement.is_none());
        assert_eq!(
            reader.published_company_period_statements(campaign, tick),
            Err(JournalError::CompanyBooksNotCaptured)
        );
    }
}
