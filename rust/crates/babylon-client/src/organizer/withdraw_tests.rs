use super::super::{tests, withdraw, OrganizerClient};
use crate::observer::ObserverSession;
use babylon_persistence::runtime_session::{
    OrganizerChoice, OrganizerCommitment, RuntimeSessionRequest,
};

/// The ready fixture with an accepted ruling for period 4, the period after the live one.
fn accepted() -> (OrganizerClient, ObserverSession, OrganizerCommitment) {
    let (mut client, session) = tests::ready();
    let ruling = OrganizerCommitment {
        command: client
            .make_command(&session, OrganizerChoice::Reinforce)
            .expect("the fixture command builds"),
        resolves_period: 4,
        commitment_id: [4; 32],
    };
    client.commitment = Some(ruling.clone());
    (client, session, ruling)
}

/// Withdraw and return the request's identity, as the runtime would read it.
fn withdraw(client: &mut OrganizerClient, session: &mut ObserverSession) -> u64 {
    withdraw::request(client, session);
    let Some(RuntimeSessionRequest::WithdrawOrganizer {
        request_id,
        commitment_id,
        ..
    }) = client.outbox.take()
    else {
        panic!("a withdrawal request is queued");
    };
    assert_eq!(commitment_id, [4; 32], "the request names the ruling shown");
    request_id
}

#[test]
fn an_accepted_ruling_is_withdrawn_and_the_player_may_confirm_another() {
    let (client, session) = tests::ready();
    assert!(
        !withdraw::enabled(&client, &session),
        "no ruling waits, so none withdraws"
    );
    let (mut client, mut session, ruling) = accepted();
    assert!(
        !client.available(&session),
        "an accepted ruling blocks another"
    );
    assert!(withdraw::enabled(&client, &session));

    let request_id = withdraw(&mut client, &mut session);
    assert!(
        !withdraw::enabled(&client, &session),
        "one organizer request at a time"
    );
    client
        .withdrawn(request_id, &ruling, &mut session)
        .expect("the runtime withdrew the ruling shown");
    assert_eq!(client.commitment, None);
    assert!(client.pending.is_none());
    assert_eq!(
        client.message,
        "Ruling withdrawn · choose and confirm another to resolve P4"
    );
    assert!(
        client.available(&session),
        "the player may review and confirm another ruling"
    );
}

#[test]
fn the_runtime_withdrawing_another_ruling_is_refused() {
    let (mut client, mut session, ruling) = accepted();
    let request_id = withdraw(&mut client, &mut session);
    let other = OrganizerCommitment {
        commitment_id: [5; 32],
        ..ruling.clone()
    };
    assert!(client.withdrawn(request_id, &other, &mut session).is_err());
    assert_eq!(client.commitment, Some(ruling), "the ruling shown stays");
}

#[test]
fn a_ruling_for_another_period_is_not_offered_for_withdrawal() {
    let (mut client, mut session, mut ruling) = accepted();
    ruling.resolves_period = 5;
    client.commitment = Some(ruling);
    assert!(!withdraw::enabled(&client, &session));
    withdraw::request(&mut client, &mut session);
    assert!(client.outbox.is_none() && client.pending.is_none());
}
