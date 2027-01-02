//! Stored membership values write into the keyframe and read back (AG clause i, #653).
//! This test commits no period: the product's commit and reopen are in
//! `material_open.rs`.
use super::{CampaignId, NoTls, TestDatabase};
use crate::graph_keyframe::{GraphComponentDigests, GraphKeyframe, GraphSectionReference};
use crate::material_runtime::DurableMaterialRuntime;
use crate::michigan_content::MichiganContentPreset;
use crate::runtime::session;
use crate::stored_tick::{CapturedGraphState, StoredTickReadSource};
use babylon_graph::stable_state::{self, StableGraphState, StableGraphStateRowsInput};
use babylon_kernel::content_digest;
use uuid::Uuid;

const SCOPE: &str = "membership/proof";
const TICK: i64 = 9_001;

/// Two nations over the same two groups, a value on three of the four memberships.
fn nations_with_values() -> StableGraphState {
    let members = vec!["group-a".to_owned(), "group-b".to_owned()];
    stable_state::compose_stable_graph_state_from_rows(
        SCOPE,
        StableGraphStateRowsInput {
            nodes: vec![
                ("group-a".to_owned(), "group".to_owned()),
                ("group-b".to_owned(), "group".to_owned()),
            ],
            node_f64: Vec::new(),
            edges: Vec::new(),
            hyperedges: vec![
                ("nation-1".to_owned(), "nation".to_owned(), members.clone()),
                ("nation-2".to_owned(), "nation".to_owned(), members),
            ],
            edge_f64: Vec::new(),
            node_currency: Vec::new(),
            hyperedge_f64: Vec::new(),
            membership_f64: [
                ("nation-1", "group-a", 3.0_f64),
                ("nation-1", "group-b", -0.5),
                ("nation-2", "group-a", 7.0),
            ]
            .into_iter()
            .map(|(edge, member, value)| {
                (
                    edge.to_owned(),
                    member.to_owned(),
                    "nation/households".to_owned(),
                    value.to_bits(),
                )
            })
            .collect(),
            membership_currency: Vec::new(),
            cursors: None,
        },
    )
    .expect("the authored rows compose a stable graph state")
}

#[test]
#[ignore = "requires the task-owned disposable PostgreSQL runtime"]
fn stored_membership_rows_read_back_inside_one_transaction() {
    let base = super::validated_base_config();
    let database = TestDatabase::create_from_template(
        &base,
        &super::validated_template_name(),
        "membervalues",
    );
    let config = database.config(&base);
    let campaign = CampaignId::from_uuid(Uuid::from_u128(0x653_0a01));
    let foundation = MichiganContentPreset::FourWeekStandard
        .create_foundation_for_campaign(&crate::test_support::catalog(), campaign)
        .expect("the authored catalog builds the campaign foundation");
    drop(
        DurableMaterialRuntime::create(&config, campaign, foundation)
            .expect("the test database creates the fixture campaign"),
    );
    let written = nations_with_values();
    assert_eq!(written.rows().membership_f64().len(), 3);

    let digests = GraphComponentDigests::compose(written.rows())
        .expect("the fixture graph composes its component digests");
    let keyframe = GraphKeyframe::compose(&written).expect("the fixture graph compresses");
    let reference = GraphSectionReference {
        decoded_length: written.stored_bytes().len(),
        sha256: content_digest::sha256_of(written.stored_bytes()),
    };

    // The whole exchange stays inside one transaction that is rolled back: the
    // graph rows' marker constraints are deferred, and no tick is committed here.
    let mut client = config
        .connect(NoTls)
        .expect("the test database accepts the connection");
    let mut tx = client
        .transaction()
        .expect("the test database opens a transaction");
    session::insert_typed_graph_rows(
        &mut tx,
        campaign,
        TICK,
        &written,
        &session::PeriodGraphStorage {
            digests: &digests,
            keyframe: &keyframe,
        },
    )
    .expect("the fixture graph writes its digests and keyframe");

    // Reload: the keyframe admits against the reference and the stored digests,
    // and gives back the whole graph, every membership value included.
    let reloaded = reload(&mut tx, campaign, reference);
    assert_eq!(reloaded, written);
    assert_eq!(
        reloaded.rows().membership_f64(),
        written.rows().membership_f64()
    );
    let stored: i64 = tx
        .query_one(
            "SELECT row_count FROM babylon_state.graph_component_digest_v1 \
             WHERE campaign_id = $1::uuid AND resolve_tick = $2 AND component_tag = 8",
            &[campaign.as_uuid(), &TICK],
        )
        .expect("the membership-value digest is stored once")
        .get(0);
    assert_eq!(stored, 3);

    // A second keyframe for the same period is refused by the table itself.
    let mut attempt = tx
        .transaction()
        .expect("the open transaction opens a savepoint");
    let refused = attempt
        .execute(
            "INSERT INTO babylon_state.graph_keyframe_v1 \
             SELECT campaign_id, resolve_tick, codec, decoded_length, decoded_sha256, frame \
             FROM babylon_state.graph_keyframe_v1 WHERE campaign_id = $1::uuid AND resolve_tick = $2",
            &[campaign.as_uuid(), &TICK],
        )
        .expect_err("the primary key refuses a second keyframe");
    assert_eq!(
        refused.code(),
        Some(&postgres::error::SqlState::UNIQUE_VIOLATION)
    );
    attempt.rollback().expect("the savepoint rolls back");

    // A reference that names other bytes refuses the stored keyframe.
    let other = GraphSectionReference {
        decoded_length: reference.decoded_length,
        sha256: [0; 32],
    };
    assert!(
        CapturedGraphState::capture(&mut tx, StoredTickReadSource::Runtime, campaign, TICK)
            .expect("the stored rows are readable")
            .admit(SCOPE, other)
            .is_err()
    );
    tx.rollback().expect("the open transaction rolls back");
    drop(client);
    database.cleanup();
}

fn reload(
    client: &mut impl postgres::GenericClient,
    campaign: CampaignId,
    reference: GraphSectionReference,
) -> StableGraphState {
    CapturedGraphState::capture(client, StoredTickReadSource::Runtime, campaign, TICK)
        .expect("the stored rows are readable")
        .admit(SCOPE, reference)
        .expect("the stored keyframe admits as a stable graph state")
        .whole()
        .expect("a period with a keyframe admits its whole graph")
        .clone()
}
