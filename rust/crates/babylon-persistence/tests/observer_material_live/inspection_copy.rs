//! A current (version 4) campaign database is not a predecessor, and no predecessor period
//! crosses: a predecessor period holds no graph keyframe (`committed_material_tick_v4`).
use super::{
    CampaignId, DisposableTarget, DurableMaterialRuntime, MichiganContentPreset, NoTls, Uuid,
};
use babylon_persistence::inspection_copy::{self, InspectionCopyError};
use postgres::Client;

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime"]
fn a_current_campaign_database_is_not_a_predecessor_and_is_left_unchanged() {
    let from = DisposableTarget::create();
    let to = DisposableTarget::create();
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x29355));
    let foundation = MichiganContentPreset::FourWeekStandard
        .create_foundation(&crate::test_support::catalog())
        .expect("captured Michigan foundation");
    let mut run = DurableMaterialRuntime::create(&from.writer, campaign, foundation)
        .expect("fund the source");
    super::advance_material_period(&mut run);
    super::advance_material_period(&mut run);
    drop(run);
    let mut source = from.writer.connect(NoTls).expect("disposable source");
    let before = periods(&mut source, campaign);
    assert_eq!(
        inspection_copy::copy_campaign(&from.writer, &to.writer, campaign)
            .expect_err("the current layout is not a recorded predecessor"),
        InspectionCopyError::SourceSchema
    );
    assert_eq!(periods(&mut source, campaign), before);
    let mut target = to.writer.connect(NoTls).expect("destination");
    let count: i64 = target
        .query_one("SELECT count(*) FROM babylon_state.campaign", &[])
        .expect("the campaign count is readable")
        .get(0);
    assert_eq!(count, 0);
}

fn periods(client: &mut Client, id: CampaignId) -> Vec<(i64, Vec<u8>)> {
    client
        .query(
            "SELECT resolve_tick, envelope_digest FROM babylon_state.tick_commit \
             WHERE campaign_id=$1 ORDER BY resolve_tick",
            &[id.as_uuid()],
        )
        .expect("the committed periods are readable")
        .into_iter()
        .map(|row| (row.get(0), row.get(1)))
        .collect()
}
