//! A waiting organizer ruling is withdrawn before its period, on the real PostgreSQL runtime.
//!
//! Run against a database of its own, bootstrapped with `babylon-runtime bootstrap`:
//! `BABYLON_RUNTIME_DSN=... cargo test -p babylon-persistence --lib withdraw_live -- --ignored`.

use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::replay::{ReplaySeed, ReplaySessionId};
use babylon_practice_contract::{
    OrganizerAllocation, OrganizerChoice, OrganizerCommand, OrganizerMeetingOrder,
};
use postgres::{Config, NoTls};
use uuid::Uuid;

use super::DurableMaterialRuntime;
use crate::economic_catalog::{self, CapturedEconomicCatalog};
use crate::identity::CampaignId;
use crate::runtime_session::RuntimeSessionErrorCode;

/// The campaign of the run: the database is the run's own.
const CAMPAIGN: u128 = 0x0026_1631_7037;

fn command(
    runtime: &DurableMaterialRuntime,
    choice: OrganizerChoice,
    nonce: u8,
) -> OrganizerCommand {
    let snapshot = runtime
        .organizer_snapshot()
        .expect("the organizer's status");
    OrganizerCommand {
        meeting: OrganizerMeetingOrder::default(),
        allocation: OrganizerAllocation::None,
        campaign_id: *runtime.campaign_id().canonical_bytes(),
        actor_id: snapshot.view.actor_id,
        authority_id: snapshot.view.authority_id,
        expected_period: snapshot.view.period,
        content_digest: snapshot.view.content_digest,
        resource_digest: snapshot.view.resource_digest,
        nonce: [nonce; 16],
        choice,
    }
}

/// The stored command rows of the campaign: each nonce's first byte and its consumed period.
fn command_rows(config: &Config, campaign: CampaignId) -> Vec<(u8, Option<i64>)> {
    let mut client = config.connect(NoTls).expect("the runtime database");
    client
        .query(
            "SELECT nonce,consumed_period FROM babylon_state.organizer_command_v1
             WHERE campaign_id=$1 ORDER BY resolves_period",
            &[campaign.as_uuid()],
        )
        .expect("the command rows")
        .iter()
        .map(|row| (row.get::<_, Vec<u8>>(0)[0], row.get(1)))
        .collect()
}

#[test]
#[ignore = "needs a bootstrapped BABYLON_RUNTIME_DSN of its own"]
fn a_waiting_ruling_is_withdrawn_and_another_takes_its_place_before_the_period_commits() {
    let config: Config = std::env::var("BABYLON_RUNTIME_DSN")
        .expect("a bootstrapped runtime database")
        .parse()
        .expect("the runtime DSN");
    crate::install_reader_role(&config).expect("the reader role");
    crate::observer_reader::provision_observer_role(&config).expect("the observer role");
    let campaign = CampaignId::from_uuid(Uuid::from_u128(CAMPAIGN));
    let foundation = CapturedEconomicCatalog::capture_national_campaign(
        economic_catalog::national_game_catalog_input(),
        campaign,
    )
    .expect("the national game captures")
    .create_foundation(
        ReplaySessionId::try_from("national-world").expect("the session name"),
        ReplaySeed::new(319),
    )
    .expect("the national game founds");
    let digest = foundation.digest();
    let mut runtime =
        DurableMaterialRuntime::create_new(&config, campaign, foundation).expect("a new campaign");

    let hold = command(&runtime, OrganizerChoice::Hold, 1);
    let accepted = runtime.submit_organizer_command(&hold).expect("hold");
    let reinforce = command(&runtime, OrganizerChoice::Reinforce, 2);
    assert_eq!(
        runtime.submit_organizer_command(&reinforce),
        Err(RuntimeSessionErrorCode::OrganizerAlreadyCommitted),
        "one ruling waits for the period at a time"
    );

    // Only the waiting ruling, named exactly, is withdrawn, and it leaves no row.
    assert_eq!(
        runtime.withdraw_organizer_command(&[9; 32]),
        Err(RuntimeSessionErrorCode::OrganizerNotPending)
    );
    assert_eq!(command_rows(&config, campaign), [(1, None)]);
    assert_eq!(
        runtime.withdraw_organizer_command(&accepted.commitment_id),
        Ok(accepted.clone())
    );
    assert_eq!(command_rows(&config, campaign), []);
    assert_eq!(runtime.organizer_snapshot().expect("status").pending, None);
    assert_eq!(
        runtime.withdraw_organizer_command(&accepted.commitment_id),
        Err(RuntimeSessionErrorCode::OrganizerNotPending),
        "a withdrawn ruling is gone"
    );

    // Another ruling takes its place, and the period consumes it.
    let replacement = runtime
        .submit_organizer_command(&reinforce)
        .expect("the replacement is admitted");
    assert_eq!(replacement.resolves_period, 1);
    assert_eq!(
        runtime.organizer_snapshot().expect("status").pending,
        Some(replacement.clone())
    );
    let actions = runtime.next_action_batch().expect("the period's actions");
    runtime
        .advance_and_commit(&mut CollectingSink::default(), &actions)
        .expect("the period commits on the replacement");
    assert_eq!(command_rows(&config, campaign), [(2, Some(1))]);
    let journal = runtime
        .session()
        .material()
        .organizer_journal()
        .and_then(|journal| journal.latest())
        .expect("the period's entries")
        .clone();
    assert!(
        journal
            .receipts
            .iter()
            .any(|receipt| receipt.choice == OrganizerChoice::Reinforce),
        "the period resolved the replacement: {:?}",
        journal.receipts
    );

    // The consumed ruling is committed history: it is not withdrawn, and its row stays.
    assert_eq!(
        runtime.withdraw_organizer_command(&replacement.commitment_id),
        Err(RuntimeSessionErrorCode::OrganizerNotPending)
    );
    assert_eq!(command_rows(&config, campaign), [(2, Some(1))]);
    let saved = runtime.session().material().canonical_bytes().to_vec();
    drop(runtime);
    let reopened =
        DurableMaterialRuntime::open(&config, campaign, digest).expect("the campaign reopens");
    assert_eq!(reopened.session().material().canonical_bytes(), saved);
}
