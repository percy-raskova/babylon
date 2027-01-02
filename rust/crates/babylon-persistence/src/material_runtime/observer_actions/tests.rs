use super::cursor;
use crate::organizer_aid_fixture as fixture;
use babylon_bsl::structural_verbs::CollectingSink;
use babylon_kernel::content_digest;
use babylon_kernel::replay::ReplaySessionId;
use babylon_practice_contract::OrganizerAllocation;
use babylon_practice_contract::PracticeId;
use babylon_practice_contract::{
    Detention, DetentionAgendaItem, DetentionAnswer, OrganizationMemberId,
    OrganizerDetentionAnswerBasis, OrganizerDetentionAnswerRow, OrganizerMeetingReceipt,
    OrganizerMembersGive, OrganizerOrganizationTerms,
};
use babylon_practice_contract::{
    InputAuthorityId, OrganizerAidKind, OrganizerChoice, OrganizerInquiry, ProposalNonce,
};
use babylon_practice_contract::{
    OrganizerConfig, OrganizerPeriodJournal, OrganizerPeriodJournalEntries, OrganizerState,
    PracticeIntent, ORDERED_PRACTICE_ACTION_BATCH_DOMAIN_BYTES,
};
use fixture::Session;

fn authored(routed: bool) -> Session {
    let mut config = fixture::config();
    if routed {
        config.aid_bindings[0].kind = OrganizerAidKind::Remote;
        config.aid_bindings[0].coordination_hours = 1;
    }
    fixture::authored_session(
        crate::michigan_dynamic_hex_foundation().expect("the Michigan hex foundation builds"),
        config,
        false,
        routed,
    )
}

fn collection_session() -> Session {
    use babylon_material_circuit::AccountId;
    use babylon_practice_contract::{OrganizerCollectionMandate, OrganizerGiftConsent};
    let base = authored(false);
    let mut config = fixture::config();
    let mandate = &base.catalog().aid_mandates[0];
    let AccountId::Organization(account) = mandate.payer else {
        panic!("organization payer")
    };
    config.collection = Some(OrganizerCollectionMandate {
        mandate_id: [93; 32],
        source_hash: [94; 32],
        actor_id: config.controlled_actor_id,
        contributor_id: mandate.donor_contributor_id,
        household_principal_id: mandate.donor.as_bytes(),
        organization_account_id: account.as_bytes(),
        social_class_target: config.aid_bindings[0].social_class_target,
        labor_unit_id: mandate.labor_unit_id.as_bytes(),
        cash_consent: OrganizerGiftConsent::Accept,
        initial_cash_micros: 2,
        maximum_cash_micros: 8,
        protected_cash_floor_micros: 0,
        collection_hours: 2,
    });
    fixture::try_session(
        crate::michigan_dynamic_hex_foundation().expect("foundation"),
        &format!(
            "{}\n{}\n{}",
            fixture::MATERIAL,
            fixture::PRODUCTS,
            fixture::PRACTICE
        ),
        fixture::Materials {
            catalog: base.catalog().clone().into_definition(),
            state: base.material().state().clone(),
        },
        config,
    )
    .expect("collection session")
}

#[test]
fn collection_restart_reconstructs_selected_target_only_from_the_original_resolution() {
    use babylon_practice_contract::OrganizerAllocation;
    let mut session = collection_session();
    let config = session
        .material()
        .organizer_config()
        .expect("config")
        .clone();
    let prior = session
        .material()
        .organizer_state()
        .expect("organizer")
        .clone();
    let mut command = fixture::commitment(&session, OrganizerChoice::Collect).command;
    command.allocation = OrganizerAllocation::Collection {
        target_cash_micros: 2,
    };
    let accepted = babylon_practice_contract::admit_organizer(&config, &prior, &command)
        .expect("selected target");
    let identity = session.graph_session().session_identity().clone();
    let batch = babylon_practice_contract::organizer_action_batch(
        &config,
        &prior,
        Some(&accepted),
        identity.clone(),
    )
    .expect("selected action");
    let candidate = fixture::prepare(&session, Some(&accepted));
    fixture::commit(&mut session, &mut CollectingSink::default(), candidate);
    let current = session.material().organizer_state().expect("organizer");
    let journal = session.material().organizer_journal().expect("journal");
    assert_eq!(
        cursor::reconstruct(
            &config,
            &prior,
            current,
            journal,
            &identity,
            1,
            batch.canonical_bytes()
        )
        .expect("exact reconstruction"),
        batch
    );
    let mut missing = journal.clone();
    missing.periods[0].collection_receipts.clear();
    assert!(cursor::reconstruct(
        &config,
        &prior,
        current,
        &missing,
        &identity,
        1,
        batch.canonical_bytes()
    )
    .is_err());
    let mut changed = journal.clone();
    changed.periods[0].collection_receipts[0]
        .commitment
        .command
        .allocation = OrganizerAllocation::Collection {
        target_cash_micros: 8,
    };
    assert!(cursor::reconstruct(
        &config,
        &prior,
        current,
        &changed,
        &identity,
        1,
        batch.canonical_bytes()
    )
    .is_err());
}

fn verify_advance(session: &mut Session, choice: Option<OrganizerChoice>) {
    let config = session
        .material()
        .organizer_config()
        .expect("the fixture register carries organizer config")
        .clone();
    let prior = session
        .material()
        .organizer_state()
        .expect("the fixture register carries organizer state")
        .clone();
    let identity = session.graph_session().session_identity().clone();
    let accepted = choice.map(|choice| {
        let mut command = fixture::commitment(session, choice).command;
        command.nonce =
            [u8::try_from(prior.period + 7).expect("the fixture value fits the target range"); 16];
        babylon_practice_contract::admit_organizer(&config, &prior, &command)
            .expect("the fixture admits the organizer actor")
    });
    let batch = babylon_practice_contract::organizer_action_batch(
        &config,
        &prior,
        accepted.as_ref(),
        identity.clone(),
    )
    .expect("the authored action batch builds");
    let candidate = fixture::prepare(session, accepted.as_ref());
    fixture::commit(session, &mut CollectingSink::default(), candidate);
    let current = session
        .material()
        .organizer_state()
        .expect("the fixture register carries organizer state");
    let journal = session
        .material()
        .organizer_journal()
        .expect("the fixture register carries organizer journal");
    let entries = journal.latest().expect("the fixture resolved one period");
    let tick = current.period;
    let bytes = batch.canonical_bytes();
    if prior.period == 1 && choice == Some(OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost)) {
        assert_mixed_batch(&config, &prior, current, journal, &identity, tick, bytes);
    }
    assert_eq!(
        cursor::reconstruct(&config, &prior, current, journal, &identity, tick, bytes)
            .expect("the fixture call `reconstruct` succeeds for the authored inputs"),
        batch
    );
    assert!(
        cursor::reconstruct(&config, current, current, journal, &identity, tick, bytes).is_err()
    );
    let mut changed = entries.clone();
    let receipt = changed
        .receipts
        .iter_mut()
        .find(|row| row.period == tick && row.actor_id == config.controlled_actor_id)
        .expect("the fixture holds the searched element");
    receipt.choice = OrganizerChoice::PauseStanding;
    let changed = window(changed);
    assert!(
        cursor::reconstruct(&config, &prior, current, &changed, &identity, tick, bytes).is_err()
    );
    let mut changed = entries.clone();
    changed
        .receipts
        .retain(|row| row.period != tick || row.actor_id != config.controlled_actor_id);
    let changed = window(changed);
    assert!(
        cursor::reconstruct(&config, &prior, current, &changed, &identity, tick, bytes).is_err()
    );
    let mut changed = entries.clone();
    let receipt = changed
        .receipts
        .iter()
        .find(|row| row.period == tick && row.actor_id == config.controlled_actor_id)
        .expect("the fixture holds the searched element")
        .clone();
    changed.receipts.push(receipt);
    let changed = window(changed);
    assert!(
        cursor::reconstruct(&config, &prior, current, &changed, &identity, tick, bytes).is_err()
    );
    assert!(cursor::reconstruct(
        &config,
        &prior,
        current,
        journal,
        &identity,
        tick,
        &bytes[..bytes.len() - 1]
    )
    .is_err());
    let mut trailing = bytes.to_vec();
    trailing.push(0);
    assert!(
        cursor::reconstruct(&config, &prior, current, journal, &identity, tick, &trailing).is_err()
    );
}

#[test]
fn observer_local_accepted_and_standing_batches_are_exact() {
    let mut session = authored(false);
    verify_advance(&mut session, Some(OrganizerChoice::LocalAid));
    verify_advance(&mut session, None);
}

#[test]
fn observer_routed_delayed_and_fresh_batches_are_exact() {
    let mut session = authored(true);
    verify_advance(&mut session, Some(OrganizerChoice::RemoteAid));
    verify_advance(
        &mut session,
        Some(OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost)),
    );
    verify_advance(&mut session, None);
}

#[test]
fn observer_checked_action_identity_nonce_and_authority_refuse() {
    let session = authored(false);
    let config = session
        .material()
        .organizer_config()
        .expect("the fixture register carries organizer config");
    let prior = session
        .material()
        .organizer_state()
        .expect("the fixture register carries organizer state");
    let identity = session.graph_session().session_identity();
    let commitment = fixture::commitment_with_allocation(
        &session,
        OrganizerChoice::LocalAid,
        OrganizerAllocation::Aid {
            food_quantity: 0,
            cash_micros: 5,
        },
    );
    let batch = babylon_practice_contract::organizer_action_batch(
        config,
        prior,
        Some(&commitment),
        identity.clone(),
    )
    .expect("the authored action batch builds");
    let intents = cursor::parse(identity, batch.resolve_tick(), batch.canonical_bytes())
        .expect("the authored literal parses as the declared type");
    for field in 0..3 {
        let mut changed = intents.clone();
        let intent = changed
            .iter_mut()
            .find(|row| row.actor_org_id.to_bytes() == config.controlled_actor_id.to_be_bytes())
            .expect("the fixture holds the searched element");
        match field {
            0 => intent.proposal_nonce = ProposalNonce::from_bytes([99; 16]),
            1 => intent.input_authority_id = InputAuthorityId::from_bytes([99; 16]),
            _ => intent.quoted_content_digest = [99; 32],
        }
        let bytes = encoded(identity, batch.resolve_tick(), &changed);
        let candidate = fixture::prepare(&session, Some(&commitment));
        // Real close creates the current commitment witness; modified public intents must not match it.
        let mut actual = authored(false);
        fixture::commit(&mut actual, &mut CollectingSink::default(), candidate);
        assert!(cursor::reconstruct(
            config,
            prior,
            actual
                .material()
                .organizer_state()
                .expect("the fixture register carries organizer state"),
            actual
                .material()
                .organizer_journal()
                .expect("the fixture register carries organizer journal"),
            identity,
            batch.resolve_tick(),
            &bytes
        )
        .is_err());
    }
    let mut duplicate = intents.clone();
    duplicate.extend(intents);
    let bytes = encoded(identity, batch.resolve_tick(), &duplicate);
    let candidate = fixture::prepare(&session, Some(&commitment));
    let mut actual = authored(false);
    fixture::commit(&mut actual, &mut CollectingSink::default(), candidate);
    assert!(cursor::reconstruct(
        config,
        prior,
        actual
            .material()
            .organizer_state()
            .expect("the fixture register carries organizer state"),
        actual
            .material()
            .organizer_journal()
            .expect("the fixture register carries organizer journal"),
        identity,
        batch.resolve_tick(),
        &bytes
    )
    .is_err());
    assert!(cursor::reconstruct(
        config,
        prior,
        actual
            .material()
            .organizer_state()
            .expect("the fixture register carries organizer state"),
        actual
            .material()
            .organizer_journal()
            .expect("the fixture register carries organizer journal"),
        identity,
        batch.resolve_tick(),
        &encoded(identity, batch.resolve_tick(), &[])
    )
    .is_err());
}

fn encoded(session: &ReplaySessionId, tick: u64, intents: &[PracticeIntent]) -> Vec<u8> {
    let mut bytes = ORDERED_PRACTICE_ACTION_BATCH_DOMAIN_BYTES.to_vec();
    bytes.push(0);
    bytes.extend(1_u16.to_be_bytes());
    bytes.extend(
        session
            .canonical_bytes()
            .expect("the graph value exposes canonical bytes"),
    );
    bytes.extend(tick.to_be_bytes());
    bytes.extend(
        u16::try_from(intents.len())
            .expect("the fixture value fits the target range")
            .to_be_bytes(),
    );
    for (ordinal, intent) in intents.iter().enumerate() {
        bytes.extend(
            u16::try_from(ordinal)
                .expect("the fixture value fits the target range")
                .to_be_bytes(),
        );
        bytes.extend(content_digest::sha256_of(
            &babylon_practice_contract::encode_practice_action_id_preimage(session, intent)
                .expect("the fixture value encodes to its canonical bytes"),
        ));
        let value = babylon_practice_contract::encode_practice_intent(intent)
            .expect("the practice intent encodes canonically");
        bytes.extend(
            u16::try_from(value.len())
                .expect("the fixture value fits the target range")
                .to_be_bytes(),
        );
        bytes.extend(value);
    }
    bytes
}

fn window(entries: OrganizerPeriodJournalEntries) -> OrganizerPeriodJournal {
    OrganizerPeriodJournal {
        periods: vec![entries],
    }
}

fn assert_mixed_batch(
    config: &OrganizerConfig,
    prior: &OrganizerState,
    current: &OrganizerState,
    journal: &OrganizerPeriodJournal,
    identity: &ReplaySessionId,
    tick: u64,
    bytes: &[u8],
) {
    let intents = cursor::parse(identity, tick, bytes)
        .expect("the authored literal parses as the declared type");
    assert_eq!(
        intents.len(),
        2,
        "only the fresh inquiry and its independent partner response are consumed"
    );
    let controlled = intents
        .iter()
        .find(|row| row.actor_org_id.to_bytes() == config.controlled_actor_id.to_be_bytes())
        .expect("fresh controlled inquiry");
    assert_eq!(controlled.proposal_nonce.as_bytes(), [8; 16]);
    assert!(
        intents
            .iter()
            .all(|row| row.practice_id != PracticeId::MutualAid),
        "later food creates no retimed Aid input"
    );
    let partner = intents
        .iter()
        .find(|row| row.actor_org_id != controlled.actor_org_id)
        .expect("fresh inquiry response");
    assert_eq!(
        partner.actor_org_id.to_bytes(),
        config.workplace_partner.actor_id.to_be_bytes()
    );
    assert_eq!(
        partner.input_authority_id.as_bytes(),
        config.workplace_partner.authority_id
    );
    assert_ne!(partner.proposal_nonce, controlled.proposal_nonce);
    let mut injected = intents.clone();
    let mut replayed = controlled.clone();
    replayed.proposal_nonce = ProposalNonce::from_bytes([7; 16]);
    injected.push(replayed);
    assert!(
        cursor::reconstruct(
            config,
            prior,
            current,
            journal,
            identity,
            tick,
            &encoded(identity, tick, &injected)
        )
        .is_err(),
        "an extra retimed input is refused"
    );
    assert!(
        cursor::reconstruct(
            config,
            prior,
            current,
            journal,
            identity,
            tick,
            &encoded(identity, tick, &[])
        )
        .is_err(),
        "the fresh inquiry remains required"
    );
}

/// The session's organizer, in a campaign whose organization keeps a book.
fn with_a_book(session: &Session) -> OrganizerConfig {
    OrganizerConfig {
        organization: Some(OrganizerOrganizationTerms {
            care: None,
            member_hours_cap: 16,
            member_assignment_hours: 2,
            struggle_hours_per_item: 1,
            split_threshold: 3,
            member_contact_hours: 1,
            member_hours_most: 3,
            member_contact_cost_hours: 2,
            common_land_hours: 0,
        }),
        ..session
            .material()
            .organizer_config()
            .expect("the fixture register carries organizer config")
            .clone()
    }
}

/// A member taken in `period`, whom the next period's meeting takes up.
fn held(config: &OrganizerConfig, period: u64) -> DetentionAgendaItem {
    DetentionAgendaItem {
        detention: Detention {
            participant_id: [0xa1; 32],
            organization_id: config.controlled_actor_id,
            from_period: period,
            periods: 3,
            supported_at: None,
            force: None,
        },
        meeting_period: period + 1,
        support_micros: 40,
    }
}

/// The receipt of a meeting that answered one detention and did nothing else.
fn met(period: u64, answered: OrganizerDetentionAnswerRow) -> OrganizerMeetingReceipt {
    OrganizerMeetingReceipt {
        members_give: Vec::new(),
        hours_left_over: 0,
        receipt_id: [1; 32],
        period,
        decision_digest: [2; 32],
        first_ordinal: 0,
        choices: vec![],
        hours_spent: 0,
        time_use: vec![],
        leads: vec![],
        split_pressures: vec![],
        membership: vec![],
        invitations: vec![],
        assigned_work: vec![],
        acts: vec![],
        detentions: vec![answered],
        member_contacts: vec![],
        learners: vec![],
        full_time: vec![],
    }
}

/// The full view read no page of a turn whose order spoke to the meeting: the command was rebuilt with an empty order,
/// so its identity never matched the receipt's.
#[test]
fn an_order_for_the_meeting_is_read_back_with_the_command() {
    let session = authored(false);
    let config = with_a_book(&session);
    let mut prior =
        babylon_practice_contract::initial_organizer_state(&config).expect("the opening state");
    // The opening keeps the opening's book, so the detention stands a period later.
    prior.period = 1;
    let item = held(&config, prior.period);
    prior
        .organization
        .as_mut()
        .expect("the terms open a book")
        .detentions = vec![item];
    let mut command = fixture::commitment(
        &session,
        OrganizerChoice::Inquiry(OrganizerInquiry::WorkLost),
    )
    .command;
    command.expected_period = prior.period;
    command
        .meeting
        .support
        .insert(OrganizationMemberId::from_bytes(
            item.detention.participant_id,
        ));
    let asks = vec![OrganizerMembersGive {
        to: None,
        hours: 2,
        left_over_to_doors: true,
    }];
    command.meeting.members_give.clone_from(&asks);
    let accepted = babylon_practice_contract::admit_organizer(&config, &prior, &command)
        .expect("the order pays the support");
    let identity = session.graph_session().session_identity().clone();
    let batch = babylon_practice_contract::organizer_action_batch(
        &config,
        &prior,
        Some(&accepted),
        identity.clone(),
    )
    .expect("the batch of the order");

    // The close of the same act without an order, with the receipt and the meeting this order leaves.
    let mut closed = authored(false);
    let plain = fixture::commitment(&closed, command.choice);
    let candidate = fixture::prepare(&closed, Some(&plain));
    fixture::commit(&mut closed, &mut CollectingSink::default(), candidate);
    let mut entries = closed
        .material()
        .organizer_journal()
        .and_then(OrganizerPeriodJournal::latest)
        .expect("one period resolved")
        .clone();
    for receipt in &mut entries.receipts {
        if receipt.actor_id == config.controlled_actor_id {
            receipt.period = 2;
            receipt.commitment_id = Some(accepted.commitment_id);
        }
    }
    let answered = |basis| {
        let mut entries = entries.clone();
        let row = OrganizerDetentionAnswerRow {
            item,
            answer: DetentionAnswer::Absorb,
            basis,
        };
        let mut meeting = met(2, row);
        meeting.members_give.clone_from(&asks);
        entries.meeting = Some(meeting);
        window(entries)
    };
    let mut current = prior.clone();
    current.period = 2;
    current
        .organization
        .as_mut()
        .expect("the book")
        .detentions
        .clear();
    let read = |journal: &OrganizerPeriodJournal| {
        cursor::reconstruct(
            &config,
            &prior,
            &current,
            journal,
            &identity,
            2,
            batch.canonical_bytes(),
        )
    };
    // Support ordered and not paid is an order all the same.
    for basis in [
        OrganizerDetentionAnswerBasis::Ordered,
        OrganizerDetentionAnswerBasis::FundsShort,
        OrganizerDetentionAnswerBasis::NotHeld,
    ] {
        assert_eq!(
            read(&answered(basis)).expect("the order is read back"),
            batch
        );
    }
    // The command is still proved: a meeting that says nothing was ordered is refused.
    assert!(read(&answered(OrganizerDetentionAnswerBasis::NotOrdered)).is_err());
}
