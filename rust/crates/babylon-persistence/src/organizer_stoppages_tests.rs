//! Verify the actor and close against the exact signals the organizer publisher emits.

use super::OrganizerStoppage;
use crate::archive_revision::{
    ArchiveChangePage, ArchiveDossierPage, ArchiveDossierPending, ArchiveDossierRead,
    ArchiveDossierState, ArchiveReadScope,
};
use crate::identity::CampaignId;
use crate::{ArchivePageRef, ArchiveSignal, ArchiveSubjectKind};
use babylon_practice_contract::{
    OrganizerChoice, OrganizerOutcome, OrganizerPartnerResponse, OrganizerReceipt,
};
use std::slice;
use uuid::Uuid;

fn practice(actor: u64, period: u64, outcome: OrganizerOutcome) -> ArchiveSignal {
    let choice = if outcome == OrganizerOutcome::StrikeWithdrawn {
        OrganizerChoice::WithdrawStrike
    } else {
        OrganizerChoice::CallStrike {
            asked_steps: 1,
            workplace: None,
        }
    };
    resolved(actor, period, choice, outcome)
}

fn resolved(
    actor: u64,
    period: u64,
    choice: OrganizerChoice,
    outcome: OrganizerOutcome,
) -> ArchiveSignal {
    let hours = match outcome {
        OrganizerOutcome::StrikeCalled | OrganizerOutcome::RentStrikeCalled => 2,
        _ => 0,
    };
    let receipt = OrganizerReceipt {
        receipt_id: [u8::try_from(period).expect("a short game"); 32],
        commitment_id: Some([9; 32]),
        actor_id: actor,
        period,
        choice,
        standing_work: false,
        outcome,
        hours_spent: hours,
        partner_actor_id: None,
        partner_response: OrganizerPartnerResponse::NotRequested,
        observation_ids: vec![],
        contact_product_id: None,
        time_use: if hours == 0 {
            vec![]
        } else {
            vec![babylon_practice_contract::OrganizerTimeUse {
                contributor_id: 9,
                actor_id: actor,
                hours,
            }]
        },
    };
    super::practice_signal(&receipt).expect("admitted practice")
}

fn read(signals: Vec<ArchiveSignal>) -> ArchiveDossierRead {
    let campaign = CampaignId::from_uuid(Uuid::from_u128(11));
    let page = ArchiveDossierPage {
        revision_id: [8; 32],
        effective_tick: 54,
        content_source: ArchiveReadScope::committed(campaign, 53, [5; 32]).expect("source"),
        title: String::new(),
        question: String::new(),
        citations: signals
            .iter()
            .map(|signal| signal.citation().clone())
            .collect(),
        signals,
        markdown: String::new(),
        content_sha256: [6; 32],
        atoms: vec![],
        links: vec![],
        changes: ArchiveChangePage {
            coverage_from_tick: 1,
            changes: vec![],
            next_cursor: None,
        },
    };
    ArchiveDossierRead {
        scope: ArchiveReadScope::committed(campaign, 62, [7; 32]).expect("viewed close"),
        subject: ArchivePageRef::try_new(ArchiveSubjectKind::Organization, "101".into())
            .expect("actor"),
        durable_tick: 67,
        processed_tick: 64,
        state: ArchiveDossierState::Ready {
            page,
            verified_through_tick: 62,
        },
    }
}

#[test]
fn retained_receipts_keep_their_own_periods_and_citations_without_pairing() {
    let call = practice(101, 44, OrganizerOutcome::StrikeCalled);
    let withdrawal = practice(101, 52, OrganizerOutcome::StrikeWithdrawn);
    let failed = practice(101, 43, OrganizerOutcome::InsufficientTime);
    let page = read(vec![withdrawal.clone(), failed, call.clone()]);
    let events = page
        .organizer_stoppages(&page.scope, 101)
        .expect("verified");
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].action, OrganizerStoppage::Called);
    assert_eq!(events[0].observed_period, 44);
    assert_eq!(events[0].acquired_period, 44);
    assert_eq!(events[0].published_period, 54);
    assert_eq!(events[0].grant_key, call.grant_key());
    assert_eq!(&events[0].citation, call.citation());
    assert_eq!(events[1].action, OrganizerStoppage::Withdrawn);
    assert_eq!(events[1].observed_period, 52);
    for (signal, expected) in [(call, &events[0]), (withdrawal, &events[1])] {
        let single = read(vec![signal]);
        assert_eq!(
            single.organizer_stoppages(&single.scope, 101).as_deref(),
            Some(slice::from_ref(expected))
        );
    }
}

#[test]
fn a_rent_action_needs_its_own_granted_choice_and_outcome() {
    let call = OrganizerChoice::CallRentStrike { landlord: 17 };
    let end = OrganizerChoice::EndRentStrike { landlord: 21 };
    for (choice, outcome, expected) in [
        (
            call,
            OrganizerOutcome::RentStrikeCalled,
            OrganizerStoppage::RentCalled,
        ),
        (
            end,
            OrganizerOutcome::RentStrikeEnded,
            OrganizerStoppage::RentEnded,
        ),
    ] {
        let signal = resolved(101, 44, choice, outcome);
        let page = read(vec![
            resolved(101, 41, call, OrganizerOutcome::InsufficientTime),
            resolved(101, 42, end, OrganizerOutcome::RentStrikeCalled),
            resolved(101, 43, call, OrganizerOutcome::StrikeCalled),
            signal.clone(),
        ]);
        let events = page
            .organizer_stoppages(&page.scope, 101)
            .expect("verified");
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].action, expected);
        assert_eq!(events[0].grant_key, signal.grant_key());
        assert_eq!(&events[0].citation, signal.citation());
    }
}

#[test]
fn wrong_actor_foreign_or_future_receipts_and_duplicate_evidence_are_refused() {
    let call = practice(101, 44, OrganizerOutcome::StrikeCalled);
    let other = practice(101, 45, OrganizerOutcome::StrikeCalled);
    let changed = ArchiveSignal::try_new(
        other.grant_key().into(),
        call.label().into(),
        call.value().into(),
        call.citation().clone(),
    )
    .expect("well-formed signal with the wrong grant");
    for rows in [
        vec![changed],
        vec![practice(102, 44, OrganizerOutcome::StrikeCalled)],
        vec![practice(101, 54, OrganizerOutcome::StrikeCalled)],
        vec![call.clone(), call],
    ] {
        let page = read(rows);
        assert_eq!(page.organizer_stoppages(&page.scope, 101), None);
    }
    let page = read(vec![]);
    assert_eq!(page.organizer_stoppages(&page.scope, 102), None);
    assert_eq!(page.organizer_stoppages(&page.scope, 101), Some(vec![]));
}

#[test]
fn pending_pages_changed_commit_hashes_and_missing_grants_do_not_supply_history() {
    let mut read = read(vec![practice(101, 44, OrganizerOutcome::StrikeCalled)]);
    let other = ArchiveReadScope::committed(read.scope.campaign_id(), 62, [0; 32]).expect("marker");
    assert_eq!(read.organizer_stoppages(&other, 101), None);
    let ArchiveDossierState::Ready { page, .. } = &mut read.state else {
        panic!("fixture starts ready");
    };
    let pending = page.clone();
    page.citations.clear();
    assert_eq!(read.organizer_stoppages(&read.scope, 101), None);
    read.state = ArchiveDossierState::Pending {
        page: Some(pending),
        reason: ArchiveDossierPending::ReceiptProcessing,
    };
    assert_eq!(read.organizer_stoppages(&read.scope, 101), None);
}
